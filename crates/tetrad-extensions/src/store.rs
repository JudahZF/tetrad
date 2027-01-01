//! The on-device extension store. Every write is atomic: a temporary file in the same
//! directory, fsync, rename, fsync of the directory.
//!
//! Layout under the root:
//!
//! ```text
//! grants.json                                  local target approval hashes
//! sources.json                                 [{ source, key, default, enabled }]
//! catalogs/<source>.json, <source>.sig         verified catalog bytes, re-verified on load
//! packages/<source>/<id>/<version>.tetradext   immutable package
//! packages/<source>/<id>/<version>.mjs         its module, the file the runner starts
//!                                              (a blocks-only package has none)
//! packages/<source>/<id>/<version>.app/<file>  program files of a package with `app`
//! pending/<source>~<id>/                      unapproved files and a ready marker
//! installed/<source>~<id>.json                 installation record
//! config/<source>~<id>.json                    settings object
//! kv/<source>~<id>.json                        extension storage object
//! blocks/<source>~<id>/<block>/<variant>.json  generated block IR (a cache)
//! ```
//!
//! `<source>` is [`SourceId::dir_name`]. A removed installation keeps its config and storage;
//! its generated IR is deleted.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::catalog::{Catalog, CatalogEntry, PublicKey, sha256_hex};
use crate::manifest::{self, Manifest};
use crate::package::{Package, PackageError};
use crate::repository::{self, AssetMismatch, DEFAULT_KEY, DEFAULT_SOURCE, SourceId};

/// Program files by name, as downloaded for [`Store::install`].
pub type AppFiles = BTreeMap<String, Vec<u8>>;

/// Largest storage object of one installation, serialized.
pub const MAX_KV_BYTES: usize = 256 * 1024;
pub const MAX_KV_KEY: usize = 128;
/// Largest config file; a config is at most 16 small settings.
const MAX_CONFIG_BYTES: usize = 16 * 1024;
/// SHA-256 hashes of target grants approved locally. An imported preset
/// carries the target, but cannot add its hash to this file.
pub const MAX_GRANTS: usize = 1024;
const MAX_GRANT_BYTES: usize = MAX_GRANTS * 67 + 1;
/// Largest installation record. It holds the current and the previous manifest: two
/// manifests with the most model names fit ([`crate::manifest::MAX_MODEL_NAME_BYTES`]).
const MAX_RECORD_BYTES: usize = 128 * 1024;
/// Largest generated IR file. The IR arrives in one protocol frame.
const MAX_IR_BYTES: usize = crate::protocol::MAX_FRAME;
/// Generated variants retained on a cold load. A rescan rebuilds missing entries.
pub const MAX_GENERATED_BUILDS: usize = 64;
const MAX_CACHE_BYTES: usize = 8 * 1024 * 1024;
/// Maximum number of paths held before sorting an asset or cache directory.
pub const MAX_DIRECTORY_ENTRIES: usize = 1024;

/// The most bytes of one kind of store file, and the error a bigger write gets. A file is read
/// and written with the same `Limit` ([`read_bounded`], [`write_atomic`]), so the store never
/// writes a file that a later read refuses (an install that reports success, then disappears
/// at the next load).
#[derive(Debug, Clone, Copy)]
struct Limit {
    max: usize,
    over: &'static str,
}

const SOURCES: Limit = Limit {
    max: 64 * 1024,
    over: "the source list is over 64 KiB",
};
const CATALOG: Limit = Limit {
    max: crate::catalog::MAX_CATALOG,
    over: "the catalog is over 256 KiB",
};
const SIGNATURE: Limit = Limit {
    max: crate::catalog::MAX_KEY_FILE,
    over: "the catalog signature is over 1 KiB",
};
const RECORD: Limit = Limit {
    max: MAX_RECORD_BYTES,
    over: "the installation record is over 128 KiB",
};
const PACKAGE: Limit = Limit {
    max: crate::package::MAX_PACKAGE,
    over: "the package is over 4 MiB",
};
/// The module comes from the package; tetrad-app reads it back with the package limit.
const MODULE: Limit = Limit {
    max: crate::package::MAX_PACKAGE,
    over: "the module is over 4 MiB",
};
/// Program files are run, not read back by the store; the package bounds each one.
const APP_FILE: Limit = Limit {
    max: crate::package::MAX_APP_FILE as usize,
    over: "a program file is over 32 MiB",
};
const _: () = assert!(crate::package::MAX_APP_FILE <= u32::MAX as u64);
const IR: Limit = Limit {
    max: MAX_IR_BYTES,
    over: "block IR is over 4 MiB",
};
const CONFIG: Limit = Limit {
    max: MAX_CONFIG_BYTES,
    over: "config",
};
const KV: Limit = Limit {
    max: MAX_KV_BYTES,
    over: "storage is over 256 KiB",
};
const GRANTS: Limit = Limit {
    max: MAX_GRANT_BYTES,
    over: "at most 1024 SHA-256 target approvals",
};
/// Longest variant name of generated IR.
pub const MAX_VARIANT: usize = 48;
const TEMP_SUFFIX: &str = ".tmp";

/// One installation: an extension ID from one source.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InstallKey {
    pub source: SourceId,
    pub id: String,
}

impl InstallKey {
    /// `<source dir>~<id>`; neither part can contain `~`.
    pub fn file_stem(&self) -> String {
        format!("{}~{}", self.source.dir_name(), self.id)
    }
}

impl fmt::Display for InstallKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.source, self.id)
    }
}

impl FromStr for InstallKey {
    type Err = StoreError;

    /// Parses `owner/repo:id`.
    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        let bad = || StoreError::BadKey(text.to_owned());
        let (source, id) = text.split_once(':').ok_or_else(bad)?;
        manifest::validate_id(id).map_err(|_| bad())?;
        Ok(Self {
            source: source.parse().map_err(|_| bad())?,
            id: id.to_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub source: SourceId,
    /// The pinned signing key.
    pub key: PublicKey,
    /// The bundled default repository.
    pub default: bool,
    pub enabled: bool,
}

impl Source {
    pub fn default_source() -> Self {
        Self {
            source: DEFAULT_SOURCE.parse().expect("DEFAULT_SOURCE parses"),
            key: PublicKey::from_base64(DEFAULT_KEY).expect("DEFAULT_KEY parses"),
            default: true,
            enabled: true,
        }
    }
}

/// One installed version of an extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: Version,
    /// SHA-256 of the package bytes.
    pub sha256: String,
    /// Fingerprint of the key that signed the catalog it came from.
    pub signer: String,
    pub manifest: Manifest,
    /// The package has a module to run. A data-only package has none.
    pub has_module: bool,
}

/// An IR cache hit requires both the provider package and the original asset bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildInputs {
    pub provider_sha256: String,
    pub asset_name: String,
    pub asset_sha256: String,
}

#[derive(Deserialize)]
struct CacheEntry {
    inputs: BuildInputs,
    ir: qcdsp::Block,
}

/// One cached result of a generated block.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedIr {
    pub block: String,
    pub variant: String,
    pub ir: qcdsp::Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub key: InstallKey,
    pub enabled: bool,
    pub current: Release,
    /// The version before the last update, kept on disk for [`Store::rollback`].
    pub previous: Option<Release>,
}

/// Read only identity and display metadata for an unsupported release. Do not
/// interpret its grants, settings, commands or executable paths.
#[derive(Deserialize)]
struct RecordHeader {
    key: InstallKey,
    enabled: bool,
    current: ReleaseHeader,
}

#[derive(Deserialize)]
struct ReleaseHeader {
    version: Version,
    signer: String,
    sha256: String,
    manifest: ManifestHeader,
}

#[derive(Deserialize, Serialize)]
struct ManifestHeader {
    id: String,
    name: String,
    version: Version,
    api: u32,
}

impl Installed {
    pub fn update_required(&self) -> bool {
        self.current.manifest.api != manifest::API_VERSION
    }
}

/// Everything the store holds, as read by [`Store::load`].
#[derive(Debug, Default)]
pub struct StoreState {
    pub grants: Vec<String>,
    pub sources: Vec<Source>,
    pub installed: Vec<Installed>,
    /// The checked package of each installation, so a caller decodes it only once.
    pub packages: HashMap<InstallKey, Package>,
    pub catalogs: HashMap<SourceId, Catalog>,
    /// Validated config of each installation, defaults filled in.
    pub configs: HashMap<InstallKey, Value>,
    pub kv: HashMap<InstallKey, Map<String, Value>>,
    /// Files that were skipped or repaired, for the log. Loading never fails on bad files.
    pub problems: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{path}: {error}")]
    Io { path: PathBuf, error: io::Error },
    #[error("{path}: {reason}")]
    Corrupt { path: PathBuf, reason: String },
    #[error("{0:?} is not an installation key (owner/repo:id)")]
    BadKey(String),
    #[error("update required for extension API {0}")]
    UpdateRequired(u32),
    #[error("review the package again: {0}")]
    Review(&'static str),
    #[error("package: {0}")]
    Package(#[from] PackageError),
    #[error("package does not match the signed catalog: {0}")]
    Mismatch(&'static str),
    #[error("{0} already exists with different contents")]
    Conflict(PathBuf),
    #[error("{0} is not installed")]
    NotInstalled(InstallKey),
    #[error("{0} has no previous version")]
    NoPrevious(InstallKey),
    #[error("{installed} is installed; {offered} is older (use rollback to go back)")]
    Downgrade {
        installed: Version,
        offered: Version,
    },
    #[error("storage is over its limit: {0}")]
    Limit(&'static str),
    #[error(
        "{0:?} is not a block ID ([a-z0-9-]{{1,32}}) or a variant name ([A-Za-z0-9 ._-]{{1,48}}, not starting with '.')"
    )]
    BadName(String),
    #[error("block IR: {0}")]
    Ir(#[from] qcdsp::Error),
    #[error("{0}: its signing key is revoked (docs/extensions.md#rules)")]
    Revoked(SourceId),
}

type Result<T> = std::result::Result<T, StoreError>;

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> StoreError + '_ {
    move |error| StoreError::Io {
        path: path.to_owned(),
        error,
    }
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    /// Creates the root if needed. Nothing else is read until [`Store::load`].
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        create_dirs(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn grants(&self) -> Result<Vec<String>> {
        let path = self.root.join("grants.json");
        let Some(bytes) = read_bounded(&path, GRANTS)? else {
            return Ok(Vec::new());
        };
        let grants: Vec<String> =
            serde_json::from_slice(&bytes).map_err(|e| StoreError::Corrupt {
                path,
                reason: e.to_string(),
            })?;
        check_grants(&grants)?;
        Ok(grants)
    }

    pub fn save_grants(&self, grants: &[String]) -> Result<()> {
        check_grants(grants)?;
        let bytes = serde_json::to_vec(grants).expect("hashes serialize");
        write_atomic(&self.root.join("grants.json"), &bytes, GRANTS)
    }

    fn sources_path(&self) -> PathBuf {
        self.root.join("sources.json")
    }

    fn catalog_paths(&self, source: &SourceId) -> (PathBuf, PathBuf) {
        let dir = self.root.join("catalogs");
        let name = source.dir_name();
        (
            dir.join(format!("{name}.json")),
            dir.join(format!("{name}.sig")),
        )
    }

    fn package_dir(&self, key: &InstallKey) -> PathBuf {
        self.root
            .join("packages")
            .join(key.source.dir_name())
            .join(&key.id)
    }

    fn package_path(&self, key: &InstallKey, version: &Version) -> PathBuf {
        self.package_dir(key).join(format!("{version}.tetradext"))
    }

    fn module_file(&self, key: &InstallKey, version: &Version) -> PathBuf {
        self.package_dir(key).join(format!("{version}.mjs"))
    }

    fn app_files_dir(&self, key: &InstallKey, version: &Version) -> PathBuf {
        self.package_dir(key).join(format!("{version}.app"))
    }

    /// The folder of the program files of the current version; `None` without `app`.
    pub fn app_dir(&self, installed: &Installed) -> Option<PathBuf> {
        let release = &installed.current;
        (!installed.update_required() && release.manifest.app.is_some())
            .then(|| self.app_files_dir(&installed.key, &release.version))
    }

    fn record_path(&self, key: &InstallKey) -> PathBuf {
        self.root
            .join("installed")
            .join(format!("{}.json", key.file_stem()))
    }

    fn config_path(&self, key: &InstallKey) -> PathBuf {
        self.root
            .join("config")
            .join(format!("{}.json", key.file_stem()))
    }

    fn kv_path(&self, key: &InstallKey) -> PathBuf {
        self.root
            .join("kv")
            .join(format!("{}.json", key.file_stem()))
    }

    fn generated_dir(&self, key: &InstallKey) -> PathBuf {
        self.root.join("blocks").join(key.file_stem())
    }

    /// Only a supported package can supply an executable module.
    pub fn module_path(&self, installed: &Installed) -> Option<PathBuf> {
        let release = &installed.current;
        (!installed.update_required() && release.has_module)
            .then(|| self.module_file(&installed.key, &release.version))
    }

    /// Reads everything, re-verifying cached catalogs against pinned keys and installed
    /// packages against their recorded SHA-256. Bad files are skipped and reported in
    /// [`StoreState::problems`]; stale temporary files are deleted. A source whose pinned key is
    /// revoked ([`repository::is_revoked`]) keeps its files, but its catalog does not load; nor
    /// does an installation whose release a revoked key signed, even after its source is removed.
    pub fn load(&self) -> StoreState {
        let mut state = StoreState::default();
        remove_temp_files(&self.root, 4, &mut state.problems);

        match self.grants() {
            Ok(grants) => state.grants = grants,
            Err(e) => state
                .problems
                .push(format!("target approvals disabled: {e}")),
        }
        state.sources = match read_bounded(&self.sources_path(), SOURCES) {
            Ok(None) => vec![Source::default_source()],
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(sources) => sources,
                Err(e) => {
                    state
                        .problems
                        .push(format!("sources.json: {e}; using the default source"));
                    vec![Source::default_source()]
                }
            },
            Err(e) => {
                state
                    .problems
                    .push(format!("{e}; using the default source"));
                vec![Source::default_source()]
            }
        };

        for source in &state.sources {
            if repository::is_revoked(&source.key) {
                let error = StoreError::Revoked(source.source.clone());
                state
                    .problems
                    .push(format!("{error}; nothing from it loads"));
                continue;
            }
            let (json_path, sig_path) = self.catalog_paths(&source.source);
            let read = read_bounded(&json_path, CATALOG)
                .and_then(|json| Ok((json, read_bounded(&sig_path, SIGNATURE)?)));
            match read {
                Ok((None, _)) => {}
                Ok((Some(json), Some(sig))) => match Catalog::verify(&json, &sig, &source.key) {
                    Ok(catalog) => {
                        state.catalogs.insert(source.source.clone(), catalog);
                    }
                    Err(e) => state.problems.push(format!(
                        "{}: cached catalog skipped: {e}",
                        json_path.display()
                    )),
                },
                Ok((Some(_), None)) => state
                    .problems
                    .push(format!("{}: no signature", json_path.display())),
                Err(e) => state.problems.push(e.to_string()),
            }
        }

        for path in json_files(&self.root.join("installed"), &mut state.problems) {
            match self.load_installed(&path) {
                Ok((installed, package)) => {
                    if let Some(package) = package {
                        state.packages.insert(installed.key.clone(), package);
                    }
                    state.installed.push(installed);
                }
                Err(e) => state.problems.push(format!("installation skipped: {e}")),
            }
        }

        for installed in &state.installed {
            if installed.update_required() {
                continue;
            }
            let key = &installed.key;
            match self.config(key, &installed.current.manifest) {
                Ok(config) => {
                    state.configs.insert(key.clone(), config);
                }
                Err(e) => {
                    state.problems.push(format!("{e}; using default settings"));
                    state
                        .configs
                        .insert(key.clone(), installed.current.manifest.default_config());
                }
            }
            match self.kv(key) {
                Ok(kv) => {
                    state.kv.insert(key.clone(), kv);
                }
                Err(e) => {
                    state.problems.push(format!("{e}; storage starts empty"));
                    state.kv.insert(key.clone(), Map::new());
                }
            }
        }
        state
    }

    fn decode_record(&self, path: &Path, bytes: &[u8]) -> Result<Installed> {
        let corrupt = |reason| StoreError::Corrupt {
            path: path.to_owned(),
            reason,
        };
        let invalid = |error: serde_json::Error| corrupt(error.to_string());
        let RecordHeader {
            key,
            enabled,
            current,
        } = serde_json::from_slice(bytes).map_err(invalid)?;
        if manifest::validate_id(&key.id).is_err()
            || self.record_path(&key) != path
            || current.manifest.id != key.id
            || current.manifest.version != current.version
            || current.manifest.name.chars().count() > manifest::MAX_NAME
        {
            return Err(corrupt("record does not match its key or version".into()));
        }
        if current.manifest.api == manifest::API_VERSION {
            return serde_json::from_slice(bytes).map_err(invalid);
        }
        let manifest =
            serde_json::from_value(serde_json::to_value(current.manifest).map_err(invalid)?)
                .map_err(invalid)?;
        Ok(Installed {
            key,
            enabled,
            current: Release {
                version: current.version,
                signer: current.signer,
                sha256: current.sha256,
                manifest,
                has_module: false,
            },
            previous: None,
        })
    }

    fn load_installed(&self, path: &Path) -> Result<(Installed, Option<Package>)> {
        let bytes = read_bounded(path, RECORD)?.ok_or_else(|| StoreError::Corrupt {
            path: path.to_owned(),
            reason: "vanished".into(),
        })?;
        let mut installed = self.decode_record(path, &bytes)?;
        if repository::is_revoked_signer(&installed.current.signer) {
            return Err(StoreError::Revoked(installed.key.source));
        }
        if installed.update_required() {
            // Keep the saved enabled flag untouched for a replacement.
            installed.enabled = false;
            return Ok((installed, None));
        }
        let package = self.check_release(&installed.key, &installed.current)?;
        Ok((installed, Some(package)))
    }

    /// The package of `release` ([`Self::package`]). A missing or changed module file is
    /// rewritten from it.
    fn check_release(&self, key: &InstallKey, release: &Release) -> Result<Package> {
        let package = self.package(key, release)?;
        check_program_files(&self.app_files_dir(key, &release.version), &package)?;
        if let Some(module) = &package.module {
            self.write_module(key, &release.version, module)?;
        }
        Ok(package)
    }

    /// The static block IR of the current version, by block ID.
    pub fn blocks(&self, installed: &Installed) -> Result<BTreeMap<String, qcdsp::Block>> {
        Ok(self.package(&installed.key, &installed.current)?.blocks)
    }

    /// Reads a release's package and checks it against the recorded SHA-256.
    pub fn package(&self, key: &InstallKey, release: &Release) -> Result<Package> {
        let path = self.package_path(key, &release.version);
        let bytes = read_bounded(&path, PACKAGE)?.ok_or_else(|| StoreError::Corrupt {
            path: path.clone(),
            reason: "package file is missing".into(),
        })?;
        if sha256_hex(&bytes) != release.sha256 {
            return Err(StoreError::Corrupt {
                path,
                reason: "package SHA-256 does not match the record".into(),
            });
        }
        let package = Package::decode(&bytes)?;
        if package.manifest != release.manifest
            || package.manifest.id != key.id
            || package.manifest.version != release.version
            || package.module.is_some() != release.has_module
        {
            return Err(StoreError::Mismatch("installed manifest"));
        }
        Ok(package)
    }

    /// Writes the module file unless it already holds `module`.
    fn write_module(&self, key: &InstallKey, version: &Version, module: &str) -> Result<()> {
        let path = self.module_file(key, version);
        match read_bounded(&path, MODULE) {
            Ok(Some(existing)) if existing == module.as_bytes() => Ok(()),
            _ => write_atomic(&path, module.as_bytes(), MODULE),
        }
    }

    /// Writes the source list and drops cached catalogs of sources no longer in it.
    pub fn save_sources(&self, sources: &[Source]) -> Result<()> {
        let json = serde_json::to_vec_pretty(sources).expect("sources serialize");
        write_atomic(&self.sources_path(), &json, SOURCES)?;
        let dir = self.root.join("catalogs");
        let keep: Vec<String> = sources.iter().map(|s| s.source.dir_name()).collect();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_error(&dir)(e)),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if !keep.iter().any(|k| k == stem) {
                remove_file(&path)?;
            }
        }
        Ok(())
    }

    /// Caches the exact verified bytes so [`Store::load`] can verify them again.
    pub fn save_catalog(&self, source: &SourceId, json: &[u8], signature: &[u8]) -> Result<()> {
        let (json_path, sig_path) = self.catalog_paths(source);
        write_atomic(&sig_path, signature, SIGNATURE)?;
        write_atomic(&json_path, json, CATALOG)
    }

    pub fn installed(&self, key: &InstallKey) -> Result<Option<Installed>> {
        let path = self.record_path(key);
        let Some(bytes) = read_bounded(&path, RECORD)? else {
            return Ok(None);
        };
        self.decode_record(&path, &bytes).map(Some)
    }

    /// Used as an optimistic lock across the user confirmation.
    pub fn record_hash(&self, key: &InstallKey) -> Result<Option<String>> {
        Ok(read_bounded(&self.record_path(key), RECORD)?.map(|bytes| sha256_hex(&bytes)))
    }

    fn require(&self, key: &InstallKey) -> Result<Installed> {
        self.installed(key)?
            .ok_or_else(|| StoreError::NotInstalled(key.clone()))
    }

    fn save_record(&self, installed: &Installed) -> Result<()> {
        if installed.update_required() {
            return Err(StoreError::UpdateRequired(installed.current.manifest.api));
        }
        let json = serde_json::to_vec_pretty(installed).expect("record serializes");
        write_atomic(&self.record_path(&installed.key), &json, RECORD)
    }

    fn verify_package(
        source: &SourceId,
        signer: &PublicKey,
        entry: &CatalogEntry,
        package_bytes: &[u8],
    ) -> Result<Package> {
        if repository::is_revoked(signer) {
            return Err(StoreError::Revoked(source.clone()));
        }
        repository::check_asset(package_bytes, entry).map_err(|e| {
            StoreError::Mismatch(match e {
                AssetMismatch::Size => "size",
                AssetMismatch::Hash => "SHA-256",
            })
        })?;
        let package = Package::decode(package_bytes)?;
        let manifest = &package.manifest;
        if manifest.id != entry.id || manifest.version != entry.version || manifest.api != entry.api
        {
            return Err(StoreError::Mismatch("manifest ID, version or API"));
        }
        if manifest.app.is_some() != entry.app {
            return Err(StoreError::Mismatch("program"));
        }
        Ok(package)
    }

    fn verify_program(package: &Package, files: &AppFiles) -> Result<()> {
        for file in &package.app_files {
            let bytes = files
                .get(&file.name)
                .ok_or(StoreError::Mismatch("a program file is missing"))?;
            repository::check_bytes(bytes, file.size, &file.sha256).map_err(|e| {
                StoreError::Mismatch(match e {
                    AssetMismatch::Size => "program file size",
                    AssetMismatch::Hash => "program file SHA-256",
                })
            })?;
        }
        Ok(())
    }

    fn pending_dir(&self, key: &InstallKey) -> PathBuf {
        self.root.join("pending").join(key.file_stem())
    }

    /// An interrupted batch is a set of separately recoverable reviews. The
    /// package is written last and acts as the ready marker for its files.
    pub fn stage(
        &self,
        source: &SourceId,
        signer: &PublicKey,
        entry: &CatalogEntry,
        bytes: &[u8],
        files: &AppFiles,
    ) -> Result<Manifest> {
        let package = Self::verify_package(source, signer, entry, bytes)?;
        Self::verify_program(&package, files)?;
        let key = InstallKey {
            source: source.clone(),
            id: entry.id.clone(),
        };
        let dir = self.pending_dir(&key);
        for file in &package.app_files {
            write_atomic(
                &dir.join("files").join(&file.name),
                &files[&file.name],
                APP_FILE,
            )?;
        }
        write_atomic(&dir.join("package.tetradext"), bytes, PACKAGE)?;
        Ok(package.manifest)
    }

    /// Read an unapproved package only through the matching verified catalog.
    pub fn pending(&self, source: &Source, entry: &CatalogEntry) -> Result<Option<Manifest>> {
        let key = InstallKey {
            source: source.source.clone(),
            id: entry.id.clone(),
        };
        let path = self.pending_dir(&key).join("package.tetradext");
        let Some(bytes) = read_bounded(&path, PACKAGE)? else {
            return Ok(None);
        };
        if self
            .installed(&key)?
            .is_some_and(|old| old.current.version >= entry.version)
        {
            return Ok(None);
        }
        let package = Self::verify_package(&source.source, &source.key, entry, &bytes)?;
        check_program_files(&self.pending_dir(&key).join("files"), &package)?;
        Ok(Some(package.manifest))
    }

    /// Only the source and the exact package the player reviewed can commit.
    /// Trust, catalog and installation may have changed during the prompt.
    pub fn approve(
        &self,
        source: &Source,
        entry: &CatalogEntry,
        previous: Option<&str>,
    ) -> Result<Installed> {
        let key = InstallKey {
            source: source.source.clone(),
            id: entry.id.clone(),
        };
        let sources: Vec<Source> = match read_bounded(&self.sources_path(), SOURCES)? {
            Some(json) => {
                serde_json::from_slice(&json).map_err(|_| StoreError::Review("invalid sources"))?
            }
            None => vec![Source::default_source()],
        };
        if !sources
            .iter()
            .any(|s| s.enabled && s.source == source.source && s.key == source.key)
        {
            return Err(StoreError::Review("source trust changed"));
        }
        let (json, signature) = self.catalog_paths(&source.source);
        let changed = || StoreError::Review("catalog changed");
        let catalog = Catalog::verify(
            &read_bounded(&json, CATALOG)?.ok_or_else(changed)?,
            &read_bounded(&signature, SIGNATURE)?.ok_or_else(changed)?,
            &source.key,
        )
        .map_err(|_| changed())?;
        if catalog.latest(&entry.id) != Some(entry) {
            return Err(changed());
        }
        if self.record_hash(&key)?.as_deref() != previous {
            return Err(StoreError::Review("installation changed"));
        }
        let dir = self.pending_dir(&key);
        let bytes = read_bounded(&dir.join("package.tetradext"), PACKAGE)?
            .ok_or(StoreError::Review("package missing"))?;
        let package = Self::verify_package(&source.source, &source.key, entry, &bytes)?;
        let mut files = AppFiles::new();
        for file in &package.app_files {
            // Package::decode caps each program file at 32 MiB, including on armv7.
            let data = read_bounded(
                &dir.join("files").join(&file.name),
                Limit {
                    max: file.size as usize,
                    ..APP_FILE
                },
            )?
            .ok_or(StoreError::Mismatch("missing program file"))?;
            files.insert(file.name.clone(), data);
        }
        drop(package);
        let installed = self.install(&source.source, &source.key, entry, &bytes, &files)?;
        // The record has committed. An interrupted cleanup is harmless: pending()
        // ignores an already-installed version.
        let _ = self.discard(&key);
        Ok(installed)
    }

    pub fn discard(&self, key: &InstallKey) -> Result<()> {
        remove_dir(&self.pending_dir(key))
    }

    /// Installs or updates to the package of `entry`, verified against that signed entry, with
    /// the program files that the package pins (`files`; empty without `app`). An update keeps
    /// a replaced v2 version as `previous`; the version before that is deleted. A fresh install
    /// is enabled; an update keeps the enabled flag.
    pub fn install(
        &self,
        source: &SourceId,
        signer: &PublicKey,
        entry: &CatalogEntry,
        package_bytes: &[u8],
        files: &AppFiles,
    ) -> Result<Installed> {
        let package = Self::verify_package(source, signer, entry, package_bytes)?;
        Self::verify_program(&package, files)?;
        let manifest = &package.manifest;
        let key = InstallKey {
            source: source.clone(),
            id: entry.id.clone(),
        };
        let path = self.package_path(&key, &entry.version);
        let old = self.installed(&key)?;
        if let Some(installed) = &old {
            if entry.version < installed.current.version {
                return Err(StoreError::Downgrade {
                    installed: installed.current.version.clone(),
                    offered: entry.version.clone(),
                });
            }
            if entry.version == installed.current.version
                && entry.asset.sha256 != installed.current.sha256
            {
                return Err(StoreError::Conflict(path));
            }
        }
        match read_bounded(&path, PACKAGE)? {
            Some(existing) if existing != package_bytes => return Err(StoreError::Conflict(path)),
            Some(_) => {}
            None => write_atomic(&path, package_bytes, PACKAGE)?,
        }
        if let Some(module) = &package.module {
            self.write_module(&key, &entry.version, module)?;
        }
        if let Some(app) = &manifest.app {
            let dir = self.app_files_dir(&key, &entry.version);
            for file in &package.app_files {
                let path = dir.join(&file.name);
                write_atomic(&path, &files[&file.name], APP_FILE)?;
                set_executable(&path, file.name == app.exec)?;
            }
        }

        let release = Release {
            version: entry.version.clone(),
            sha256: entry.asset.sha256.clone(),
            signer: signer.fingerprint(),
            has_module: package.module.is_some(),
            manifest: package.manifest,
        };
        let installed = match old {
            None => Installed {
                key,
                enabled: true,
                current: release,
                previous: None,
            },
            Some(old) if old.update_required() => Installed {
                key,
                enabled: old.enabled,
                current: release,
                previous: None,
            },
            Some(old) if old.current.version == release.version => Installed {
                current: release,
                ..old
            },
            Some(old) => {
                let dropped = old
                    .previous
                    .filter(|p| p.version != release.version)
                    .map(|p| p.version);
                let installed = Installed {
                    key,
                    enabled: old.enabled,
                    current: release,
                    previous: Some(old.current),
                };
                self.save_record(&installed)?;
                if let Some(version) = dropped {
                    self.remove_release_files(&installed.key, &version)?;
                }
                return Ok(installed);
            }
        };
        self.save_record(&installed)?;
        Ok(installed)
    }

    /// Swaps the current and previous versions.
    pub fn rollback(&self, key: &InstallKey) -> Result<Installed> {
        let old = self.require(key)?;
        if old.update_required() {
            return Err(StoreError::UpdateRequired(old.current.manifest.api));
        }
        let previous = old
            .previous
            .ok_or_else(|| StoreError::NoPrevious(key.clone()))?;
        if repository::is_revoked_signer(&previous.signer) {
            return Err(StoreError::Revoked(key.source.clone()));
        }
        if previous.manifest.api != manifest::API_VERSION {
            return Err(StoreError::UpdateRequired(previous.manifest.api));
        }
        self.check_release(key, &previous)?;
        let installed = Installed {
            key: old.key,
            enabled: old.enabled,
            current: previous,
            previous: Some(old.current),
        };
        self.save_record(&installed)?;
        Ok(installed)
    }

    pub fn set_enabled(&self, key: &InstallKey, enabled: bool) -> Result<Installed> {
        let installed = Installed {
            enabled,
            ..self.require(key)?
        };
        self.save_record(&installed)?;
        Ok(installed)
    }

    /// Removes the record, every package and the generated IR of the installation. Config
    /// and storage stay.
    pub fn remove(&self, key: &InstallKey) -> Result<()> {
        let record = self.record_path(key);
        if !record.exists() {
            return Err(StoreError::NotInstalled(key.clone()));
        }
        self.discard(key)?;
        remove_file(&record)?;
        remove_dir(&self.package_dir(key))?;
        remove_dir(&self.generated_dir(key))
    }

    fn generated_path(&self, key: &InstallKey, block: &str, variant: &str) -> Result<PathBuf> {
        if !manifest::short_id_ok(block) {
            return Err(StoreError::BadName(block.to_owned()));
        }
        if !variant_ok(variant) {
            return Err(StoreError::BadName(variant.to_owned()));
        }
        Ok(self
            .generated_dir(key)
            .join(block)
            .join(format!("{variant}.json")))
    }

    /// Caches the IR an extension built for `block` from the asset named `variant`.
    pub fn save_generated(
        &self,
        key: &InstallKey,
        block: &str,
        variant: &str,
        ir: &qcdsp::Block,
        inputs: &BuildInputs,
    ) -> Result<()> {
        #[derive(Serialize)]
        struct Entry<'a> {
            inputs: &'a BuildInputs,
            ir: &'a qcdsp::Block,
        }
        let path = self.generated_path(key, block, variant)?;
        ir.validate()?;
        let json = serde_json::to_vec(&Entry { inputs, ir }).expect("valid IR is JSON");
        write_atomic(&path, &json, IR)
    }

    /// Read at most 8 MiB of valid cached IR per installation in block and
    /// variant order. A missed cache entry can be built again from its asset.
    pub fn generated(
        &self,
        key: &InstallKey,
        mut current: impl FnMut(&str, &str, &BuildInputs) -> bool,
    ) -> Result<Vec<GeneratedIr>> {
        let mut entries = Vec::new();
        let mut remaining = MAX_CACHE_BYTES;
        for block_dir in sorted_entries(&self.generated_dir(key))? {
            let block = block_dir.file_name().and_then(|n| n.to_str());
            let Some(block) = block.filter(|b| manifest::short_id_ok(b)) else {
                continue;
            };
            for path in sorted_entries(&block_dir)? {
                if entries.len() == MAX_GENERATED_BUILDS || remaining == 0 {
                    return Ok(entries);
                }
                let variant = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_suffix(".json"))
                    .filter(|v| variant_ok(v));
                let Some(variant) = variant else {
                    continue;
                };
                if let Ok(Some(bytes)) = read_bounded(
                    &path,
                    Limit {
                        max: IR.max.min(remaining),
                        ..IR
                    },
                ) && let Ok(CacheEntry { inputs, ir }) = serde_json::from_slice(&bytes)
                    && current(block, variant, &inputs)
                    && ir.validate().is_ok()
                {
                    remaining -= bytes.len();
                    entries.push(GeneratedIr {
                        block: block.to_owned(),
                        variant: variant.to_owned(),
                        ir,
                    });
                }
            }
        }
        Ok(entries)
    }

    /// Deletes one cached IR. A missing entry is not an error.
    pub fn remove_generated(&self, key: &InstallKey, block: &str, variant: &str) -> Result<()> {
        remove_file(&self.generated_path(key, block, variant)?)
    }

    fn remove_release_files(&self, key: &InstallKey, version: &Version) -> Result<()> {
        remove_file(&self.package_path(key, version))?;
        remove_file(&self.module_file(key, version))?;
        remove_dir(&self.app_files_dir(key, version))
    }

    /// The saved config checked against `manifest`, defaults filled in. No file means all
    /// defaults.
    pub fn config(&self, key: &InstallKey, manifest: &Manifest) -> Result<Value> {
        let path = self.config_path(key);
        let Some(bytes) = read_bounded(&path, CONFIG)? else {
            return Ok(manifest.default_config());
        };
        let corrupt = |reason: String| StoreError::Corrupt {
            path: path.clone(),
            reason,
        };
        let value: Value = serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
        manifest
            .validate_config(&value)
            .map_err(|e| corrupt(e.to_string()))
    }

    /// Writes a config; validate it with [`Manifest::validate_config`] first.
    pub fn save_config(&self, key: &InstallKey, config: &Value) -> Result<()> {
        // A v2 update may know only a subset of the settings stored on this unit.
        let mut config = config.clone();
        let path = self.config_path(key);
        if let Some(bytes) = read_bounded(&path, CONFIG)?
            && let Some(settings) = config.as_object_mut()
        {
            let saved: Map<String, Value> =
                serde_json::from_slice(&bytes).map_err(|e| StoreError::Corrupt {
                    path,
                    reason: e.to_string(),
                })?;
            for (name, value) in saved {
                settings.entry(name).or_insert(value);
            }
        }
        let json = serde_json::to_vec(&config).expect("JSON value serializes");
        write_atomic(&self.config_path(key), &json, CONFIG)
    }

    pub fn kv(&self, key: &InstallKey) -> Result<Map<String, Value>> {
        let path = self.kv_path(key);
        let Some(bytes) = read_bounded(&path, KV)? else {
            return Ok(Map::new());
        };
        let kv: Map<String, Value> =
            serde_json::from_slice(&bytes).map_err(|e| StoreError::Corrupt {
                path: path.clone(),
                reason: e.to_string(),
            })?;
        check_kv(&kv)?;
        Ok(kv)
    }

    /// Writes the whole storage object of one installation. Fails without writing when it is
    /// over [`MAX_KV_BYTES`] or a key is empty or over [`MAX_KV_KEY`] characters.
    pub fn save_kv(&self, key: &InstallKey, kv: &Map<String, Value>) -> Result<()> {
        check_kv(kv)?;
        let json = serde_json::to_vec(kv).expect("JSON value serializes");
        write_atomic(&self.kv_path(key), &json, KV)
    }
}

/// Hash installed and offline program files in chunks. One file can be 32 MiB.
fn check_program_files(dir: &Path, package: &Package) -> Result<()> {
    for file in &package.app_files {
        let path = dir.join(&file.name);
        let mut input = File::open(&path)
            .map_err(io_error(&path))?
            .take(file.size + 1);
        let mut hash = Sha256::new();
        let mut chunk = [0; 8192];
        loop {
            let n = input.read(&mut chunk).map_err(io_error(&path))?;
            if n == 0 {
                break;
            }
            hash.update(&chunk[..n]);
        }
        // A complete file leaves exactly the one extra byte of oversize allowance.
        if input.limit() != 1 || crate::catalog::hex(&hash.finalize()) != file.sha256 {
            return Err(StoreError::Mismatch("program file changed"));
        }
    }
    Ok(())
}

fn check_grants(grants: &[String]) -> Result<()> {
    if grants.len() > MAX_GRANTS
        || grants
            .iter()
            .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(StoreError::Limit("at most 1024 SHA-256 target approvals"));
    }
    Ok(())
}

fn check_kv(kv: &Map<String, Value>) -> Result<()> {
    if kv
        .keys()
        .any(|k| k.is_empty() || k.chars().count() > MAX_KV_KEY)
    {
        return Err(StoreError::Limit("storage keys must be 1..=128 characters"));
    }
    Ok(())
}

/// `None` when the file does not exist.
fn read_bounded(path: &Path, limit: Limit) -> Result<Option<Vec<u8>>> {
    let max = limit.max;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_error(path)(e)),
    };
    let mut bytes = Vec::new();
    io::Read::read_to_end(&mut io::Read::take(file, max as u64 + 1), &mut bytes)
        .map_err(io_error(path))?;
    if bytes.len() > max {
        return Err(StoreError::Corrupt {
            path: path.to_owned(),
            reason: format!("over {max} bytes"),
        });
    }
    Ok(Some(bytes))
}

/// Creates missing directories and fsyncs the parent of each one created.
fn create_dirs(dir: &Path) -> Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dirs(parent)?;
    }
    match fs::create_dir(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        Err(e) => return Err(io_error(dir)(e)),
    }
    match dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => sync_dir(parent),
        None => Ok(()),
    }
}

fn sync_dir(dir: &Path) -> Result<()> {
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(io_error(dir))
}

/// Refuses, without writing, `bytes` that [`read_bounded`] with the same `limit` would refuse.
fn write_atomic(path: &Path, bytes: &[u8], limit: Limit) -> Result<()> {
    if bytes.len() > limit.max {
        return Err(StoreError::Limit(limit.over));
    }
    let dir = path.parent().expect("store paths have a parent");
    create_dirs(dir)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .expect("store file names are UTF-8");
    let temp = dir.join(format!(".{name}{TEMP_SUFFIX}"));
    let write = || -> io::Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    };
    write().map_err(io_error(&temp))?;
    fs::rename(&temp, path).map_err(io_error(path))?;
    sync_dir(dir)
}

/// Mode 755 for the program file that runs, 644 for the others.
fn set_executable(path: &Path, executable: bool) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if executable { 0o755 } else { 0o644 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(io_error(path))?;
    }
    #[cfg(not(unix))]
    let _ = (path, executable);
    Ok(())
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => sync_dir(path.parent().expect("store paths have a parent")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_error(path)(e)),
    }
}

fn remove_dir(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Ok(()) => sync_dir(dir.parent().expect("store paths have a parent")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_error(dir)(e)),
    }
}

/// `[A-Za-z0-9 ._-]{1,48}`, not starting with `.`: no hidden, temporary or `..` names.
pub fn variant_ok(variant: &str) -> bool {
    (1..=MAX_VARIANT).contains(&variant.len())
        && !variant.starts_with('.')
        && variant
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'.' | b'_' | b'-'))
}

/// Ignore an absent or oversized cache directory. It holds no user data.
fn sorted_entries(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error(dir)(e)),
    };
    let mut paths: Vec<PathBuf> = entries
        .take(MAX_DIRECTORY_ENTRIES + 1)
        .flatten()
        .map(|e| e.path())
        .collect();
    if paths.len() > MAX_DIRECTORY_ENTRIES {
        return Ok(Vec::new());
    }
    paths.sort();
    Ok(paths)
}

fn json_files(dir: &Path, problems: &mut Vec<String>) -> Vec<PathBuf> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            problems.push(format!("{}: {e}", dir.display()));
            return Vec::new();
        }
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
}

/// Deletes `.<name>.tmp` files left by an interrupted write, down to `depth` levels.
fn remove_temp_files(dir: &Path, depth: u32, problems: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            remove_temp_files(&path, depth - 1, problems);
        } else if kind.is_file()
            && name.starts_with('.')
            && name.ends_with(TEMP_SUFFIX)
            && let Err(e) = remove_file(&path)
        {
            problems.push(e.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Asset;
    use serde_json::json;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "tetrad-store-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn source() -> SourceId {
        "Owner/repo".parse().unwrap()
    }

    fn key() -> PublicKey {
        Source::default_source().key
    }

    fn release(version: &str) -> (CatalogEntry, Vec<u8>) {
        entry_for(&Package {
            manifest: serde_json::from_value(json!({
                "id": "tetrad.test", "name": "Test", "version": version, "api": 10,
                "settings": [{"key": "on", "label": "On", "kind": "toggle", "default": true}]
            }))
            .unwrap(),
            module: Some(format!("export default {{}}; // {version}")),
            blocks: BTreeMap::new(),
            remote_page: None,
            app_files: Vec::new(),
        })
    }

    fn entry_for(package: &Package) -> (CatalogEntry, Vec<u8>) {
        let bytes = package.encode().unwrap();
        let m = &package.manifest;
        let entry = CatalogEntry {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            description: String::new(),
            api: m.api,
            asset: Asset {
                tag: "t".into(),
                name: package.file_name(),
                size: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            },
            app: package.manifest.app.is_some(),
        };
        (entry, bytes)
    }

    #[test]
    fn empty_store_has_the_default_source() {
        let dir = TempDir::new();
        let state = Store::open(&dir.0).unwrap().load();
        assert_eq!(state.sources, [Source::default_source()]);
        assert!(state.installed.is_empty() && state.problems.is_empty());
    }

    /// A source list that `load` could not read back is refused, and the saved list stays.
    /// Before, it was written, and the next load fell back to the default source.
    #[test]
    fn a_source_list_over_the_read_limit_is_refused() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let one = Source {
            source: source(),
            key: key(),
            default: false,
            enabled: true,
        };
        store.save_sources(std::slice::from_ref(&one)).unwrap();
        let many: Vec<Source> = (0..1000)
            .map(|i| Source {
                source: format!("Owner{i}/repo").parse().unwrap(),
                ..one.clone()
            })
            .collect();
        assert!(matches!(
            store.save_sources(&many),
            Err(StoreError::Limit(_))
        ));
        let state = store.load();
        assert!(state.problems.is_empty(), "{:?}", state.problems);
        assert_eq!(state.sources, [one]);
    }

    /// A names pack at the manifest limits installs, updates and still loads: the record keeps
    /// two such manifests.
    #[test]
    fn the_largest_model_names_pack_loads_after_an_update() {
        let pack = |version: &str| {
            // 1024 names of 16 bytes: the whole MAX_MODEL_NAME_BYTES.
            let names: BTreeMap<u32, String> = (0..1024)
                .map(|id| (id + 100_000, "アンプアン1".into()))
                .collect();
            entry_for(&Package {
                manifest: serde_json::from_value(json!({
                    "id": "tetrad.names", "name": "Names", "version": version, "api": 10,
                    "modelNames": names
                }))
                .unwrap(),
                module: None,
                blocks: BTreeMap::new(),
                remote_page: None,
                app_files: Vec::new(),
            })
        };
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        for version in ["1.0.0", "1.1.0"] {
            let (entry, bytes) = pack(version);
            store
                .install(&source(), &key(), &entry, &bytes, &AppFiles::new())
                .unwrap();
        }
        let state = store.load();
        assert!(state.problems.is_empty(), "{:?}", state.problems);
        assert_eq!(state.installed.len(), 1);
    }

    #[test]
    fn incompatible_records_stay_inert_and_upgrade_preserves_user_data() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (entry, bytes) = release("1.0.0");
        let installed = store
            .install(&source(), &key(), &entry, &bytes, &AppFiles::new())
            .unwrap();
        let id = &installed.key;
        let mut legacy = serde_json::to_value(&installed).unwrap();
        legacy["enabled"] = json!(false);
        legacy["current"]["manifest"]["api"] = json!(8);
        legacy["current"]["manifest"]["capabilities"] = json!(["obsolete"]);
        let path = store.record_path(id);
        let original = serde_json::to_vec(&legacy).unwrap();
        write_atomic(&path, &original, RECORD).unwrap();
        fs::remove_file(store.module_path(&installed).unwrap()).unwrap();
        store
            .save_config(id, &json!({"on":false, "retired":"saved"}))
            .unwrap();
        store
            .save_kv(id, &Map::from_iter([("note".into(), json!("concert"))]))
            .unwrap();
        let state = store.load();
        assert!(state.problems.is_empty(), "{:?}", state.problems);
        assert_eq!(state.installed.len(), 1);
        let inactive = &state.installed[0];
        assert!(inactive.update_required());
        assert!(!inactive.enabled && !inactive.current.has_module);
        assert!(!store.module_file(id, &entry.version).exists());
        assert!(state.packages.is_empty() && state.configs.is_empty() && state.kv.is_empty());
        assert!(matches!(
            store.set_enabled(id, true),
            Err(StoreError::UpdateRequired(8))
        ));
        assert_eq!(fs::read(&path).unwrap(), original);
        let (entry, bytes) = release("2.0.0");
        let updated = store
            .install(&source(), &key(), &entry, &bytes, &AppFiles::new())
            .unwrap();
        assert!(!updated.enabled && !updated.update_required());
        assert!(matches!(store.rollback(id), Err(StoreError::NoPrevious(_))));
        assert_eq!(store.load().configs[id], json!({"on":false}));
        assert_eq!(store.load().kv[id]["note"], "concert");
        store.save_config(id, &json!({"on":true})).unwrap();
        let config: Value =
            serde_json::from_slice(&fs::read(store.config_path(id)).unwrap()).unwrap();
        assert_eq!(config, json!({"on":true, "retired":"saved"}));
    }

    /// A staging directory may have been copied onto the unit while it was offline.
    /// It must never activate until the reviewed bytes, trust and prior record agree.
    #[test]
    fn approval_rechecks_the_staged_upgrade_after_restart() {
        use base64::Engine;
        use ed25519_dalek::{Signer, SigningKey};
        let dir = TempDir::new();
        let signing = SigningKey::from_bytes(&[11; 32]);
        let source = Source {
            source: source(),
            key: PublicKey::from_bytes(signing.verifying_key().as_bytes()).unwrap(),
            enabled: true,
            default: false,
        };
        let store = Store::open(&dir.0).unwrap();
        let (v1, b1) = release("1.0.0");
        let (v2, b2) = release("2.0.0");
        let json = serde_json::to_vec(&Catalog {
            format: 1,
            extensions: vec![v1.clone(), v2.clone()],
        })
        .unwrap();
        let signature =
            base64::engine::general_purpose::STANDARD.encode(signing.sign(&json).to_bytes());
        store
            .save_catalog(&source.source, &json, signature.as_bytes())
            .unwrap();
        let old = store
            .install(&source.source, &source.key, &v1, &b1, &AppFiles::new())
            .unwrap();
        let prior = store.record_hash(&old.key).unwrap();
        store
            .stage(&source.source, &source.key, &v2, &b2, &AppFiles::new())
            .unwrap();
        let store = Store::open(&dir.0).unwrap();
        let pending = store.pending(&source, &v2).unwrap().unwrap();
        assert_eq!(pending.version, v2.version);
        let approve = || store.approve(&source, &v2, prior.as_deref());
        assert!(
            matches!(approve(), Err(StoreError::Review(_))),
            "no source trust"
        );
        store.save_sources(std::slice::from_ref(&source)).unwrap();
        store.set_enabled(&old.key, false).unwrap();
        assert!(
            matches!(approve(), Err(StoreError::Review(_))),
            "record changed"
        );
        let prior = store.record_hash(&old.key).unwrap();
        let approve = || store.approve(&source, &v2, prior.as_deref());
        let path = store.pending_dir(&old.key).join("package.tetradext");
        write_atomic(&path, b"truncated", PACKAGE).unwrap();
        assert!(matches!(approve(), Err(StoreError::Mismatch(_))));
        assert_eq!(store.require(&old.key).unwrap().current.version, v1.version);
        write_atomic(&path, &b2, PACKAGE).unwrap();
        let updated = approve().unwrap();
        assert_eq!(updated.current.version, v2.version);
        assert!(!updated.enabled);
        assert!(!path.exists());
        assert!(approve().is_err());
    }

    #[test]
    fn local_target_grants_are_bounded_and_fail_closed() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let grants = vec![sha256_hex(b"target"); MAX_GRANTS];
        store.save_grants(&grants).unwrap();
        assert_eq!(store.load().grants, grants);
        assert!(
            store
                .save_grants(&vec![grants[0].clone(); MAX_GRANTS + 1])
                .is_err()
        );
        fs::write(dir.0.join("grants.json"), br#"["not a grant"]"#).unwrap();
        let state = store.load();
        assert!(state.grants.is_empty() && !state.problems.is_empty());
    }

    #[test]
    fn install_update_rollback_remove() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (v1, b1) = release("1.0.0");
        let (v2, b2) = release("1.1.0");
        let (v3, b3) = release("1.2.0");

        let installed = store
            .install(&source(), &key(), &v1, &b1, &AppFiles::new())
            .unwrap();
        assert!(installed.enabled && installed.previous.is_none());
        let module = fs::read_to_string(store.module_path(&installed).unwrap()).unwrap();
        assert!(module.ends_with("// 1.0.0"));

        store.set_enabled(&installed.key, false).unwrap();
        store
            .install(&source(), &key(), &v2, &b2, &AppFiles::new())
            .unwrap();
        let installed = store
            .install(&source(), &key(), &v3, &b3, &AppFiles::new())
            .unwrap();
        assert!(!installed.enabled, "an update keeps the enabled flag");
        assert_eq!(installed.previous.as_ref().unwrap().version, v2.version);
        assert!(
            !store.package_path(&installed.key, &v1.version).exists(),
            "the version before previous is deleted"
        );

        let rolled = store.rollback(&installed.key).unwrap();
        assert_eq!(rolled.current.version, v2.version);
        assert_eq!(rolled.previous.unwrap().version, v3.version);
        let older = store.install(&source(), &key(), &v1, &b1, &AppFiles::new());
        assert!(
            matches!(older, Err(StoreError::Downgrade { .. })),
            "only rollback goes back"
        );

        let key = installed.key.clone();
        store.save_config(&key, &json!({"on": false})).unwrap();
        let state = store.load();
        assert!(state.problems.is_empty(), "{:?}", state.problems);
        assert_eq!(state.installed.len(), 1);
        assert_eq!(state.configs[&key], json!({"on": false}));

        store.remove(&key).unwrap();
        assert!(store.installed(&key).unwrap().is_none());
        assert!(!store.package_dir(&key).exists());
        assert!(store.config_path(&key).exists(), "config outlives removal");
    }

    #[test]
    fn install_refuses_mismatches_and_never_overwrites() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (entry, bytes) = release("1.0.0");
        let mut tampered = bytes.clone();
        *tampered.last_mut().unwrap() = b' ';
        assert!(matches!(
            store.install(&source(), &key(), &entry, &tampered, &AppFiles::new()),
            Err(StoreError::Mismatch(_))
        ));

        // A signed entry whose package claims another version.
        let (other, other_bytes) = release("2.0.0");
        let lying = CatalogEntry {
            asset: other.asset.clone(),
            ..entry.clone()
        };
        assert!(matches!(
            store.install(&source(), &key(), &lying, &other_bytes, &AppFiles::new()),
            Err(StoreError::Mismatch(_))
        ));

        // A different file already at the immutable path.
        let install_key = InstallKey {
            source: source(),
            id: entry.id.clone(),
        };
        write_atomic(
            &store.package_path(&install_key, &entry.version),
            b"other",
            PACKAGE,
        )
        .unwrap();
        assert!(matches!(
            store.install(&source(), &key(), &entry, &bytes, &AppFiles::new()),
            Err(StoreError::Conflict(_))
        ));
    }

    /// Once a key is revoked, nothing installs with it, and a release that it signed earlier
    /// stays on disk but does not load, also after the user removes its source, and is no
    /// rollback target.
    #[test]
    fn a_revoked_key_installs_and_loads_nothing() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (entry, bytes) = release("1.0.0");
        let revoked = PublicKey::from_base64(repository::tests::REVOKED_KEY).unwrap();
        assert!(matches!(
            store.install(&source(), &revoked, &entry, &bytes, &AppFiles::new()),
            Err(StoreError::Revoked(_))
        ));
        // As if the key signed the release before its revocation.
        let mut installed = store
            .install(&source(), &key(), &entry, &bytes, &AppFiles::new())
            .unwrap();
        installed.current.signer = revoked.fingerprint();
        let record = serde_json::to_vec(&installed).unwrap();
        write_atomic(&store.record_path(&installed.key), &record, RECORD).unwrap();
        let state = store.load();
        assert!(state.installed.is_empty());
        assert_eq!(state.problems.len(), 1, "{:?}", state.problems);
        assert!(store.installed(&installed.key).unwrap().is_some());
        // A source that pins the key loads no catalog either.
        let pinned = Source {
            source: source(),
            key: revoked,
            default: false,
            enabled: true,
        };
        store.save_sources(&[pinned]).unwrap();
        store.save_catalog(&source(), b"{}", b"AAAA").unwrap();
        let state = store.load();
        assert!(state.catalogs.is_empty());
        assert_eq!(state.problems.len(), 2, "{:?}", state.problems);
        // A trusted update over a release that a revoked key signed cannot roll back to it.
        let (update, update_bytes) = release("1.1.0");
        let updated = store
            .install(&source(), &key(), &update, &update_bytes, &AppFiles::new())
            .unwrap();
        assert!(matches!(
            store.rollback(&updated.key),
            Err(StoreError::Revoked(_))
        ));
    }

    #[test]
    fn load_repairs_and_skips_bad_files() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (entry, bytes) = release("1.0.0");
        let installed = store
            .install(&source(), &key(), &entry, &bytes, &AppFiles::new())
            .unwrap();

        // A lost module file is rewritten; a stale temp file is deleted.
        fs::remove_file(store.module_path(&installed).unwrap()).unwrap();
        let temp = dir.0.join("installed").join(".x.json.tmp");
        fs::write(&temp, b"partial").unwrap();
        // A corrupt kv file starts empty; an unverifiable catalog is skipped.
        fs::create_dir_all(dir.0.join("kv")).unwrap();
        fs::write(store.kv_path(&installed.key), b"{").unwrap();
        store
            .save_catalog(&Source::default_source().source, b"{}", b"AAAA")
            .unwrap();

        let state = store.load();
        assert_eq!(state.installed.len(), 1);
        assert!(store.module_path(&installed).unwrap().exists());
        assert!(!temp.exists());
        assert!(state.kv[&installed.key].is_empty());
        assert!(state.catalogs.is_empty());
        assert_eq!(state.problems.len(), 2, "{:?}", state.problems);

        // A changed package fails its recorded SHA-256 and is not loaded.
        fs::write(store.package_path(&installed.key, &entry.version), b"x").unwrap();
        assert!(store.load().installed.is_empty());
    }

    #[test]
    fn blocks_only_install_and_generated_cache() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (entry, bytes) = entry_for(&Package {
            manifest: serde_json::from_value(json!({
                "id": "tetrad.blocks", "name": "Blocks", "version": "1.0.0", "api": 10,
                "blocks": [{"id": "gain", "name": "Gain", "category": "utility"}]
            }))
            .unwrap(),
            module: None,
            blocks: BTreeMap::from([("gain".into(), qcdsp::examples::gain().unwrap())]),
            remote_page: None,
            app_files: Vec::new(),
        });
        let installed = store
            .install(&source(), &key(), &entry, &bytes, &AppFiles::new())
            .unwrap();
        assert_eq!(store.module_path(&installed), None, "nothing to run");
        assert_eq!(
            store.blocks(&installed).unwrap().keys().collect::<Vec<_>>(),
            ["gain"]
        );
        let state = store.load();
        assert!(state.problems.is_empty(), "{:?}", state.problems);
        assert_eq!(state.installed, std::slice::from_ref(&installed));

        let key = &installed.key;
        let ir = qcdsp::examples::saturator().unwrap();
        let inputs = BuildInputs {
            provider_sha256: entry.asset.sha256.clone(),
            asset_name: String::new(),
            asset_sha256: sha256_hex(b""),
        };
        store
            .save_generated(key, "nam", "Plexi Crunch_2.1", &ir, &inputs)
            .unwrap();
        store
            .save_generated(key, "nam", "Clean", &ir, &inputs)
            .unwrap();
        for (block, variant) in [
            ("nam", "../x"),
            ("nam", ".hidden"),
            ("nam", ""),
            ("../x", "a"),
        ] {
            assert!(
                matches!(
                    store.save_generated(key, block, variant, &ir, &inputs),
                    Err(StoreError::BadName(_))
                ),
                "{block}/{variant}"
            );
        }
        // An entry that no longer validates is skipped, not fatal.
        fs::write(store.generated_dir(key).join("nam/Broken.json"), b"{").unwrap();
        let names = |store: &Store| -> Vec<String> {
            let generated = store.generated(key, |_, _, i| i == &inputs).unwrap();
            generated
                .iter()
                .map(|g| format!("{}/{}", g.block, g.variant))
                .collect()
        };
        assert_eq!(names(&store), ["nam/Clean", "nam/Plexi Crunch_2.1"]);
        assert!(
            store
                .generated(key, |_, _, i| i.provider_sha256 == "stale")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            store.generated(key, |_, _, i| i == &inputs).unwrap()[0]
                .ir
                .channels(),
            qcdsp::Channels::Mono
        );

        store.remove_generated(key, "nam", "Clean").unwrap();
        assert_eq!(names(&store), ["nam/Plexi Crunch_2.1"]);
        store.remove(key).unwrap();
        assert!(
            !store.generated_dir(key).exists(),
            "remove deletes generated IR"
        );
    }

    #[test]
    fn kv_bounds() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let key: InstallKey = "owner/repo:tetrad.test".parse().unwrap();
        assert_eq!(key.to_string(), "owner/repo:tetrad.test");
        let mut kv = Map::new();
        kv.insert("k".repeat(MAX_KV_KEY + 1), json!(1));
        assert!(matches!(
            store.save_kv(&key, &kv),
            Err(StoreError::Limit(_))
        ));
        let mut kv = Map::new();
        kv.insert("big".into(), json!("x".repeat(MAX_KV_BYTES)));
        assert!(matches!(
            store.save_kv(&key, &kv),
            Err(StoreError::Limit(_))
        ));
        let mut kv = Map::new();
        kv.insert("mappings".into(), json!([1, 2]));
        store.save_kv(&key, &kv).unwrap();
        assert_eq!(store.kv(&key).unwrap(), kv);
    }

    fn doom(version: &str, elf: &[u8]) -> (CatalogEntry, Vec<u8>, AppFiles) {
        let package = Package {
            manifest: serde_json::from_value(json!({
                "id": "tetrad.doom", "name": "DOOM", "version": version, "api": 10,
                "app": {"label": "Play DOOM", "exec": "qcdoom"}
            }))
            .unwrap(),
            module: None,
            blocks: BTreeMap::new(),
            remote_page: None,
            app_files: [("qcdoom", elf), ("doom1.wad", b"IWAD".as_slice())]
                .map(|(name, bytes)| crate::package::AppFile {
                    name: name.into(),
                    size: bytes.len() as u64,
                    sha256: sha256_hex(bytes),
                })
                .into(),
        };
        let (entry, bytes) = entry_for(&package);
        let files = AppFiles::from([
            ("qcdoom".to_owned(), elf.to_vec()),
            ("doom1.wad".to_owned(), b"IWAD".to_vec()),
        ]);
        (entry, bytes, files)
    }

    /// The store writes only files that match the package, makes the program executable, and
    /// an update drops the files of the version before the previous one.
    #[test]
    fn a_program_installs_with_its_pinned_files() {
        let dir = TempDir::new();
        let store = Store::open(&dir.0).unwrap();
        let (entry, bytes, files) = doom("0.1.0", b"elf 1");

        let mut changed = files.clone();
        changed.insert("doom1.wad".into(), b"PWAD".to_vec());
        let mut missing = files.clone();
        missing.remove("qcdoom");
        let unflagged = CatalogEntry {
            app: false,
            ..entry.clone()
        };
        for (entry, files) in [(&entry, &changed), (&entry, &missing), (&unflagged, &files)] {
            assert!(
                matches!(
                    store.install(&source(), &key(), entry, &bytes, files),
                    Err(StoreError::Mismatch(_))
                ),
                "{entry:?}"
            );
        }
        assert!(
            store.load().installed.is_empty(),
            "a refused install leaves no record"
        );

        let installed = store
            .install(&source(), &key(), &entry, &bytes, &files)
            .unwrap();
        let app = store.app_dir(&installed).unwrap();
        assert_eq!(fs::read(app.join("qcdoom")).unwrap(), b"elf 1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode =
                |name: &str| fs::metadata(app.join(name)).unwrap().permissions().mode() & 0o777;
            assert_eq!((mode("qcdoom"), mode("doom1.wad")), (0o755, 0o644));
        }
        assert_eq!(
            store.module_path(&installed),
            None,
            "no runner for a program only"
        );

        assert_eq!(store.load().installed.len(), 1);
        fs::write(app.join("qcdoom"), b"elf X").unwrap();
        assert!(store.load().installed.is_empty(), "changed program");

        for version in ["0.2.0", "0.3.0"] {
            let (entry, bytes, files) = doom(version, version.as_bytes());
            store
                .install(&source(), &key(), &entry, &bytes, &files)
                .unwrap();
        }
        assert!(
            !app.exists(),
            "the version before previous goes with its files"
        );
    }
}
