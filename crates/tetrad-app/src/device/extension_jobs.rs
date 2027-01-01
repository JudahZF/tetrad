//! Blocking extension work: the store on `/media/p4/tetrad/extensions` and the GitHub
//! repositories. It runs on the extensions worker thread ([`super::extensions::LocalBackend`]),
//! never on the device loop; results come back as [`super::extensions::ExtensionInput::Job`].

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use serde_json::{Map, Value};
use tetrad_extensions::catalog::{Catalog, CatalogEntry, PublicKey, sha256_hex};
use tetrad_extensions::manifest::{BlockSpec, Manifest};
use tetrad_extensions::package::Package;
use tetrad_extensions::repository::{self, Fetch, FetchError, SourceId};
use tetrad_extensions::store::{
    self, AppFiles, GeneratedIr, InstallKey, Installed, MAX_DIRECTORY_ENTRIES, Source, Store,
};
use tetrad_services::http::{HttpClient, HttpError, HttpRequest, Method, Route};

/// The store root under the user partition.
pub const STORE_DIR: &str = "tetrad/extensions";
/// (O) Asset files of an extension are in `<store root>/../assets/<extension id>/`, that is
/// `/media/p4/tetrad/assets/<id>` on the unit. The user copies them there.
pub const ASSETS_DIR: &str = "assets";
/// (O) A program (`app`) runs in `<store root>/../program-data/<extension id>/`, which belongs
/// to the program user. Tetrad never writes into it, so nothing that the program puts there
/// can redirect a write of Tetrad. The asset folder stays Tetrad's.
pub const PROGRAM_DATA_DIR: &str = "program-data";
/// The largest asset file.
pub const MAX_ASSET_BYTES: usize = 3 * 1024 * 1024;
/// The largest asset text as a JSON string. It goes to the runner in one frame, and escaping
/// can make it up to 6 times larger (`\u00XX`); 16 KiB stay for the rest of the event.
pub const MAX_ASSET_JSON: usize = tetrad_extensions::protocol::MAX_FRAME - (16 << 10);
/// Asset builds one scan asks for (a file can build more than one block).
pub const MAX_ASSETS: usize = store::MAX_GENERATED_BUILDS;
/// The queue owns a copy per build, including files used by multiple blocks.
const MAX_SCAN_BYTES: usize = 8 * 1024 * 1024;
/// Keep room for new storage snapshots while network work waits on the server.
const MAX_JOBS: usize = 64;
const MAX_STORAGE_JOBS: usize = 16;
const MAX_IR_JOBS: usize = 4;
const STORAGE_HOLD: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq)]
pub enum ExtensionJob {
    Load,
    /// Fetch and verify the catalogs of these sources against their pinned keys.
    Refresh(Vec<Source>),
    /// Fetch a new source's published key for the trust question.
    FetchKey(SourceId),
    Install {
        source: Box<Source>,
        entry: Box<CatalogEntry>,
    },
    /// A local confirmation, bound to the package digest and the old record.
    Approve {
        source: Box<Source>,
        entry: Box<CatalogEntry>,
        previous: Option<String>,
    },
    Discard {
        key: InstallKey,
    },
    SaveGrants(Vec<String>),
    SaveSources(Vec<Source>),
    SetEnabled {
        key: InstallKey,
        enabled: bool,
    },
    Remove(InstallKey),
    SaveConfig {
        key: InstallKey,
        config: Value,
    },
    SaveStorage {
        key: InstallKey,
        storage: Map<String, Value>,
    },
    /// List and read the asset files of an extension's generated blocks.
    ScanAssets {
        key: InstallKey,
        /// The extension ID: the name of its asset folder.
        id: String,
        /// Each generated block with its asset file extensions (such as `.nam`).
        blocks: Vec<(String, Vec<String>)>,
    },
    /// Cache the IR an extension built for one asset.
    SaveGenerated {
        key: InstallKey,
        block: String,
        variant: String,
        ir: Box<qcdsp::Block>,
        provider_sha256: String,
        asset_name: String,
        asset_sha256: String,
    },
    RemoveGenerated {
        key: InstallKey,
        block: String,
        variant: String,
    },
}

/// Coalesce while the producer still owns the new snapshot. A channel of
/// snapshots would keep every discarded copy during a slow repository fetch.
#[derive(Default)]
struct Pending {
    jobs: VecDeque<ExtensionJob>,
}

impl Pending {
    /// True for a new job. A replacement inherits the existing result slot.
    fn push(&mut self, job: ExtensionJob) -> Result<bool, &'static str> {
        use ExtensionJob::*;
        if let Some(index) = self.jobs.iter().position(|old| match (old, &job) {
            (SaveStorage { key: a, .. }, SaveStorage { key: b, .. })
            | (SaveConfig { key: a, .. }, SaveConfig { key: b, .. })
            | (ScanAssets { key: a, .. }, ScanAssets { key: b, .. }) => a == b,
            (SaveGrants(_), SaveGrants(_)) => true,
            _ => false,
        }) {
            self.jobs[index] = job;
            return Ok(false);
        }

        let saves = self
            .jobs
            .iter()
            .filter(|j| matches!(j, SaveStorage { .. }))
            .count();
        if matches!(job, SaveStorage { .. }) {
            if saves == MAX_STORAGE_JOBS {
                return Err("Extension storage queue full");
            }
        } else if self.jobs.len() - saves == MAX_JOBS {
            return Err("Extension worker queue full");
        }
        if matches!(job, SaveGenerated { .. })
            && self
                .jobs
                .iter()
                .filter(|j| matches!(j, SaveGenerated { .. }))
                .count()
                == MAX_IR_JOBS
        {
            return Err("DSP cache queue full");
        }
        self.jobs.push_back(job);
        Ok(true)
    }
}

pub(super) struct Worker {
    pending: Arc<Mutex<Pending>>,
    wake: mpsc::SyncSender<()>,
    pub(super) results: mpsc::Receiver<JobResult>,
}

impl Worker {
    pub(super) fn spawn(root: PathBuf, mut fetch: impl Fetch + Send + 'static) -> Self {
        let (wake, ready) = mpsc::sync_channel(1);
        let (sender, results) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(Pending::default()));
        let queue = pending.clone();
        std::thread::spawn(move || {
            let store = Store::open(root);
            while ready.recv().is_ok() {
                // Keep the first save replaceable during the debounce time.
                if matches!(
                    queue.lock().unwrap().jobs.front(),
                    Some(ExtensionJob::SaveStorage { .. })
                ) {
                    // Wake early for a second job or shutdown. Drain the queue in either case.
                    let _ = ready.recv_timeout(STORAGE_HOLD);
                }
                loop {
                    // Never hold the queue lock across I/O or a blocking send.
                    let job = queue.lock().unwrap().jobs.pop_front();
                    let Some(job) = job else { break };
                    let result = match &store {
                        Ok(store) => run(store, &mut fetch, job),
                        Err(error) => JobResult::Saved(Err(format!("extension store: {error}"))),
                    };
                    if sender.send(result).is_err() {
                        return;
                    }
                }
            }
        });
        Self {
            pending,
            wake,
            results,
        }
    }

    pub(super) fn submit(&self, job: ExtensionJob) -> Result<bool, &'static str> {
        let added = self.pending.lock().unwrap().push(job)?;
        match self.wake.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(added),
            Err(mpsc::TrySendError::Disconnected(())) => Err("Extension worker stopped"),
        }
    }
}

/// What one asset scan found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetScan {
    /// The files that read, in name order.
    pub files: Vec<AssetFile>,
    /// Every matching file as (block, variant), also the ones that did not read: a cached
    /// block of a file that is still there but did not read this time is kept.
    pub present: Vec<(String, String)>,
    /// The folder listed without an error. Without it nothing counts as removed.
    pub complete: bool,
    pub problems: Vec<String>,
}

/// One asset file for a generated block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetFile {
    pub block: String,
    /// The file stem: the variant name of the block it builds.
    pub variant: String,
    pub name: String,
    pub text: String,
}

/// One installation with everything the bridge needs to run it.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub installed: Installed,
    /// `None` for a package of DSP blocks only: it has no runner.
    pub module: Option<PathBuf>,
    pub config: Value,
    pub storage: Map<String, Value>,
    /// The IR of the package's static blocks, by block ID.
    pub blocks: BTreeMap<String, qcdsp::Block>,
    /// The cached IR the extension built from assets.
    pub generated: Vec<GeneratedIr>,
    /// The HTML of the extension's Remote tab, when it has one.
    pub remote_page: Option<String>,
    /// How to start the package's program, when it has one.
    pub app: Option<super::app::AppLaunch>,
}

impl Loaded {
    pub fn update_required(&self) -> bool {
        self.installed.update_required()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum JobResult {
    Loaded {
        grants: Vec<String>,
        pending: Vec<JobResult>,
        sources: Vec<Source>,
        installed: Vec<Loaded>,
        catalogs: Vec<(SourceId, Catalog)>,
        problems: Vec<String>,
    },
    Refreshed(Vec<(SourceId, Result<Catalog, String>)>),
    Key(SourceId, Result<Box<PublicKey>, String>),
    Review {
        source: Box<Source>,
        entry: Box<CatalogEntry>,
        manifest: Box<Manifest>,
        previous: Option<String>,
    },
    Installed(Result<Box<Loaded>, String>),
    Removed(InstallKey, Result<(), String>),
    Assets {
        key: InstallKey,
        scan: AssetScan,
    },
    /// A write that answers nothing but its failure.
    Saved(Result<(), String>),
}

pub fn run<F: Fetch>(store: &Store, fetch: &mut F, job: ExtensionJob) -> JobResult {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    match job {
        ExtensionJob::Load => {
            let mut state = store.load();
            let mut problems = Vec::new();
            let installed = (state.installed.iter())
                .map(|installed| {
                    if installed.update_required() {
                        return Loaded {
                            installed: installed.clone(),
                            module: None,
                            config: Value::Null,
                            storage: Map::new(),
                            blocks: BTreeMap::new(),
                            generated: Vec::new(),
                            remote_page: None,
                            app: None,
                        };
                    }
                    // The load read and checked the package already: no second decode.
                    let package = (state.packages.remove(&installed.key))
                        .map_or_else(|| store.package(&installed.key, &installed.current), Ok);
                    let (static_blocks, remote_page) = package_parts(package);
                    let (blocks, generated) =
                        block_irs(store, installed, static_blocks, &mut problems);
                    let remote_page = remote_page.unwrap_or_else(|error| {
                        problems.push(format!("{}: remote page: {error}", installed.key));
                        None
                    });
                    Loaded {
                        remote_page,
                        app: app_launch(store, installed),
                        module: store.module_path(installed),
                        config: (state.configs.remove(&installed.key))
                            .unwrap_or_else(|| installed.current.manifest.default_config()),
                        storage: state.kv.remove(&installed.key).unwrap_or_default(),
                        installed: installed.clone(),
                        blocks,
                        generated,
                    }
                })
                .collect();
            let mut pending = Vec::new();
            for source in state.sources.iter().filter(|s| s.enabled) {
                let Some(catalog) = state.catalogs.get(&source.source) else {
                    continue;
                };
                for entry in &catalog.extensions {
                    if catalog.latest(&entry.id) != Some(entry) {
                        continue;
                    }
                    let request = store.pending(source, entry).and_then(|pending| {
                        pending
                            .map(|manifest| review(store, source, entry, manifest))
                            .transpose()
                    });
                    match request {
                        Ok(Some(request)) => pending.push(request),
                        Ok(None) => (),
                        Err(error) => {
                            problems.push(format!("{}: pending update: {error}", entry.id))
                        }
                    }
                }
            }
            state.problems.extend(problems);
            JobResult::Loaded {
                grants: state.grants,
                pending,
                sources: state.sources,
                installed,
                catalogs: state.catalogs.into_iter().collect(),
                problems: state.problems,
            }
        }
        ExtensionJob::Refresh(sources) => JobResult::Refreshed(
            (sources.into_iter())
                .map(|source| {
                    let refreshed = repository::refresh(fetch, &source.source, &source.key)
                        .map_err(|e| text(&e))
                        .and_then(|refreshed| {
                            store
                                .save_catalog(&source.source, &refreshed.json, &refreshed.signature)
                                .map_err(|e| text(&e))?;
                            Ok(refreshed.catalog)
                        });
                    (source.source, refreshed)
                })
                .collect(),
        ),
        ExtensionJob::FetchKey(source) => {
            let key = repository::fetch_key(fetch, &source)
                .map(Box::new)
                .map_err(|e| text(&e));
            JobResult::Key(source, key)
        }
        ExtensionJob::Install { source, entry } => install(store, fetch, &source, &entry)
            .unwrap_or_else(|error| JobResult::Installed(Err(error))),
        ExtensionJob::Approve {
            source,
            entry,
            previous,
        } => JobResult::Installed(
            store
                .approve(&source, &entry, previous.as_deref())
                .map_err(|e| text(&e))
                .and_then(|installed| loaded(store, installed).map(Box::new)),
        ),
        ExtensionJob::Discard { key } => {
            JobResult::Saved(store.discard(&key).map_err(|e| text(&e)))
        }
        ExtensionJob::SaveGrants(grants) => {
            JobResult::Saved(store.save_grants(&grants).map_err(|e| text(&e)))
        }
        ExtensionJob::SaveSources(sources) => {
            JobResult::Saved(store.save_sources(&sources).map_err(|e| text(&e)))
        }
        ExtensionJob::SetEnabled { key, enabled } => JobResult::Saved(
            store
                .set_enabled(&key, enabled)
                .map(drop)
                .map_err(|e| text(&e)),
        ),
        ExtensionJob::Remove(key) => {
            let removed = store.remove(&key).map_err(|e| text(&e));
            JobResult::Removed(key, removed)
        }
        ExtensionJob::SaveConfig { key, config } => {
            JobResult::Saved(store.save_config(&key, &config).map_err(|e| text(&e)))
        }
        ExtensionJob::SaveStorage { key, storage } => {
            JobResult::Saved(store.save_kv(&key, &storage).map_err(|e| text(&e)))
        }
        ExtensionJob::ScanAssets { key, id, blocks } => {
            let dir = assets_dir(store.root(), &id);
            JobResult::Assets {
                key,
                scan: scan_assets(&dir, &blocks),
            }
        }
        ExtensionJob::SaveGenerated {
            key,
            block,
            variant,
            ir,
            asset_name,
            asset_sha256,
            provider_sha256,
        } => JobResult::Saved(
            store
                .save_generated(
                    &key,
                    &block,
                    &variant,
                    &ir,
                    &store::BuildInputs {
                        asset_name,
                        asset_sha256,
                        provider_sha256,
                    },
                )
                .map_err(|e| text(&e)),
        ),
        ExtensionJob::RemoveGenerated {
            key,
            block,
            variant,
        } => {
            JobResult::Saved((store.remove_generated(&key, &block, &variant)).map_err(|e| text(&e)))
        }
    }
}

/// The program of `installed`: its file, its arguments with the program folder for `{app}`,
/// and the extension's program data folder to run in.
fn app_launch(store: &Store, installed: &Installed) -> Option<super::app::AppLaunch> {
    use tetrad_extensions::manifest::APP_DIR_PLACEHOLDER;
    let manifest = &installed.current.manifest;
    let spec = manifest.app.as_ref()?;
    let files = store.app_dir(installed)?;
    let folder = files.to_string_lossy();
    Some(super::app::AppLaunch {
        name: manifest.name.clone(),
        label: spec.label.clone(),
        program: files.join(&spec.exec),
        args: (spec.args.iter())
            .map(|arg| arg.replace(APP_DIR_PLACEHOLDER, &folder))
            .collect(),
        dir: extension_dir(store.root(), PROGRAM_DATA_DIR, &manifest.id),
    })
}

/// Journal entries never grant access. A restart repeats the local review.
fn review(
    store: &Store,
    source: &Source,
    entry: &CatalogEntry,
    manifest: Manifest,
) -> Result<JobResult, store::StoreError> {
    let key = InstallKey {
        source: source.source.clone(),
        id: entry.id.clone(),
    };
    Ok(JobResult::Review {
        source: Box::new(source.clone()),
        entry: Box::new(entry.clone()),
        manifest: Box::new(manifest),
        previous: store.record_hash(&key)?,
    })
}

/// A new signing key cannot inherit grants. The first upgrade from a
/// pre-v2 host also requires a review of every requested permission.
fn needs_review(old: Option<&Installed>, source: &Source, manifest: &Manifest) -> bool {
    let prior = old
        .filter(|i| !i.update_required() && i.current.signer == source.key.fingerprint())
        .map(|i| &i.current.manifest);
    manifest
        .capabilities
        .iter()
        .any(|&cap| prior.is_none_or(|old| !old.has(cap)))
        || manifest
            .targets
            .iter()
            .any(|t| prior.is_none_or(|old| !old.targets.contains(t)))
        || (manifest.app.is_some() && prior.is_none_or(|old| old.app != manifest.app))
}

/// Verify the package and all pinned files before asking for approval.
fn install<F: Fetch>(
    store: &Store,
    fetch: &mut F,
    source: &Source,
    entry: &CatalogEntry,
) -> Result<JobResult, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let bytes = repository::download(fetch, &source.source, entry).map_err(|e| text(&e))?;
    let package = Package::decode(&bytes).map_err(|e| text(&e))?;
    let files = (package.app_files.iter())
        .map(|file| {
            let bytes = repository::download_app_file(fetch, &source.source, entry, file);
            Ok((file.name.clone(), bytes.map_err(|e| text(&e))?))
        })
        .collect::<Result<AppFiles, String>>()?;
    let key = InstallKey {
        source: source.source.clone(),
        id: entry.id.clone(),
    };
    let old = store.installed(&key).map_err(|e| text(&e))?;
    if needs_review(old.as_ref(), source, &package.manifest) {
        drop(package);
        let manifest = store
            .stage(&source.source, &source.key, entry, &bytes, &files)
            .map_err(|e| text(&e))?;
        return review(store, source, entry, manifest).map_err(|e| text(&e));
    }
    drop(package);
    let installed = store
        .install(&source.source, &source.key, entry, &bytes, &files)
        .map_err(|e| text(&e))?;
    Ok(JobResult::Installed(loaded(store, installed).map(Box::new)))
}

/// The static block IR and the Remote page of a package read once ([`Store::package`]), or
/// its read error for each.
type PackageParts = (
    Result<BTreeMap<String, qcdsp::Block>, String>,
    Result<Option<String>, String>,
);

fn package_parts(package: Result<Package, store::StoreError>) -> PackageParts {
    match package {
        Ok(package) => (Ok(package.blocks), Ok(package.remote_page)),
        Err(error) => (Err(error.to_string()), Err(error.to_string())),
    }
}

/// The static block IR of the package (`static_blocks`) and the cached generated IR. A
/// package that no longer reads keeps its runner; its blocks are left out with a problem line.
fn block_irs(
    store: &Store,
    installed: &Installed,
    static_blocks: Result<BTreeMap<String, qcdsp::Block>, String>,
    problems: &mut Vec<String>,
) -> (BTreeMap<String, qcdsp::Block>, Vec<GeneratedIr>) {
    let key = &installed.key;
    let manifest = &installed.current.manifest;
    let blocks = match manifest.blocks.iter().any(|block| !block.generated) {
        false => BTreeMap::new(),
        true => static_blocks.unwrap_or_else(|error| {
            problems.push(format!("{key}: DSP blocks: {error}"));
            BTreeMap::new()
        }),
    };
    let generated = match manifest.blocks.iter().any(|block| block.generated) {
        false => Vec::new(),
        true => store
            .generated(key, |id, variant, inputs| {
                inputs.provider_sha256 == installed.current.sha256
                    && manifest.block(id).is_some_and(|block| {
                        cache_matches(&assets_dir(store.root(), &key.id), block, variant, inputs)
                    })
            })
            .unwrap_or_else(|error| {
                problems.push(format!("{key}: built DSP blocks: {error}"));
                Vec::new()
            }),
    };
    (blocks, generated)
}

fn cache_matches(
    dir: &Path,
    block: &BlockSpec,
    variant: &str,
    inputs: &store::BuildInputs,
) -> bool {
    if !block.generated {
        return false;
    }
    let name = &inputs.asset_name;
    let Some(asset) = &block.asset else {
        return variant == "default" && name.is_empty() && inputs.asset_sha256 == sha256_hex(b"");
    };
    // A cache filename must describe this exact variant and declared suffix.
    let Some(ext) = name.strip_prefix(variant) else {
        return false;
    };
    asset.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
        && read_asset(&dir.join(name))
            .is_ok_and(|text| sha256_hex(text.as_bytes()) == inputs.asset_sha256)
}

/// `<store root>/../assets/<id>`.
pub fn assets_dir(store_root: &Path, id: &str) -> PathBuf {
    extension_dir(store_root, ASSETS_DIR, id)
}

/// `<store root>/../<folder>/<id>`.
fn extension_dir(store_root: &Path, folder: &str, id: &str) -> PathBuf {
    store_root
        .parent()
        .unwrap_or(store_root)
        .join(folder)
        .join(id)
}

/// Reads every asset file of `blocks` in `dir`, sorted by name. A file builds every block whose
/// extensions match it (the lists may overlap). The folder is made when it is missing, so the
/// user sees where to copy files. A file with another extension is skipped quietly; a file that
/// is too large, not UTF-8 or badly named gives a problem line.
fn scan_assets(dir: &Path, blocks: &[(String, Vec<String>)]) -> AssetScan {
    let mut scan = AssetScan::default();
    let listed = std::fs::create_dir_all(dir).and_then(|()| std::fs::read_dir(dir));
    let paths = listed.and_then(|entries| {
        entries
            .take(MAX_DIRECTORY_ENTRIES + 1)
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()
    });
    let mut paths = match paths {
        Ok(paths) if paths.len() <= MAX_DIRECTORY_ENTRIES => paths,
        Ok(_) => {
            scan.problems.push(format!(
                "{}: more than {MAX_DIRECTORY_ENTRIES} directory entries",
                dir.display()
            ));
            return scan;
        }
        Err(error) => {
            scan.problems.push(format!("{}: {error}", dir.display()));
            return scan;
        }
    };
    scan.complete = true;
    let mut bytes = 0;
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        // Read once, for the first block that matches.
        let mut read = None;
        for (block, extensions) in blocks {
            let Some(extension) = extensions.iter().find(|e| lower.ends_with(e.as_str())) else {
                continue;
            };
            let variant = &name[..name.len() - extension.len()];
            if !store::variant_ok(variant) {
                let problem = format!(
                    "{name}: use only letters, digits, spaces, '.', '_' and '-' (48 at most)"
                );
                if !scan.problems.contains(&problem) {
                    scan.problems.push(problem);
                }
                continue;
            }
            if scan.present.len() == MAX_ASSETS {
                scan.complete = false;
                scan.problems.push(format!(
                    "More than {MAX_ASSETS} asset builds. Remaining files skipped."
                ));
                return scan;
            }
            scan.present.push((block.clone(), variant.to_owned()));
            if let Ok(text) = read.get_or_insert_with(|| read_asset(&path)) {
                if text.len() > MAX_SCAN_BYTES - bytes {
                    scan.problems
                        .push(format!("{name} for {block}: over the 8 MiB scan limit"));
                    continue;
                }
                bytes += text.len();
                scan.files.push(AssetFile {
                    block: block.clone(),
                    variant: variant.to_owned(),
                    name: name.to_owned(),
                    text: text.clone(),
                });
            }
        }
        if let Some(Err(problem)) = read {
            scan.problems.push(format!("{name}: {problem}"));
        }
    }
    scan
}

/// A regular file of at most [`MAX_ASSET_BYTES`] of UTF-8 text that fits a runner frame
/// ([`MAX_ASSET_JSON`]). The open does not block on a FIFO and the read is bounded, so no file
/// can stop the worker.
fn read_asset(path: &Path) -> Result<String, String> {
    use crate::offline::{FileError, read_limited};
    let bytes = read_limited(path, MAX_ASSET_BYTES).map_err(|error| match error {
        FileError::NotRegular(_) => "not a regular file".to_string(),
        FileError::Limit { .. } => format!("larger than {} MiB", MAX_ASSET_BYTES >> 20),
        FileError::Io { source, .. } => source.to_string(),
        error => error.to_string(),
    })?;
    let text = String::from_utf8(bytes).map_err(|_| "not UTF-8 text")?;
    let json = json_len(&text);
    if json > MAX_ASSET_JSON {
        return Err(format!(
            "{json} bytes as JSON text; the runner takes {MAX_ASSET_JSON} at most"
        ));
    }
    Ok(text)
}

/// The length of `text` as a JSON string, counted as serde_json writes it.
fn json_len(text: &str) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, text).expect("a string always serializes");
    count.0
}

fn loaded(store: &Store, installed: Installed) -> Result<Loaded, String> {
    let manifest = &installed.current.manifest;
    let mut problems = Vec::new();
    let (static_blocks, remote_page) =
        package_parts(store.package(&installed.key, &installed.current));
    let (blocks, generated) = block_irs(store, &installed, static_blocks, &mut problems);
    if let Some(problem) = problems.into_iter().next() {
        return Err(problem);
    }
    let remote_page = remote_page?;
    Ok(Loaded {
        app: app_launch(store, &installed),
        module: store.module_path(&installed),
        blocks,
        generated,
        remote_page,
        // An update can make the saved settings invalid; the package is installed already, so
        // the defaults take over, as when the store loads.
        config: store
            .config(&installed.key, manifest)
            .unwrap_or_else(|_| manifest.default_config()),
        storage: store.kv(&installed.key).map_err(|e| e.to_string())?,
        installed,
    })
}

/// The most curl output the extension fetcher takes (O): the largest file of a package
/// (`MAX_APP_FILE`; a package itself is smaller) and curl's status trailer. The services
/// runner's 1 MiB default refused every larger file.
pub const FETCH_OUTPUT_LIMIT: usize = tetrad_extensions::package::MAX_APP_FILE as usize + 16;

// A larger file limit in the package format must raise the fetcher's limit with it.
const _: () = assert!(
    FETCH_OUTPUT_LIMIT > tetrad_extensions::package::MAX_PACKAGE
        && FETCH_OUTPUT_LIMIT as u64 > tetrad_extensions::package::MAX_APP_FILE
);

/// [`Fetch`] over the device's direct HTTP client: GET, HTTPS redirects followed.
pub struct HttpFetch<H>(pub H);

impl<H: HttpClient> Fetch for HttpFetch<H> {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Vec<u8>, FetchError> {
        let request = HttpRequest::new(Method::Get, url, Route::Product, Duration::from_secs(60))
            .header("User-Agent", "Tetrad")
            .follow_redirects();
        let response = self.0.send(&request).map_err(|error| match error {
            HttpError::Timeout => FetchError::Failed("timed out".into()),
            error => FetchError::Failed(error.to_string()),
        })?;
        match response.status {
            404 => Err(FetchError::NotFound),
            status if !(200..300).contains(&status) => {
                Err(FetchError::Failed(format!("HTTP {status}")))
            }
            _ if response.body.len() > max_bytes => Err(FetchError::TooLarge(max_bytes)),
            _ => Ok(response.body),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_worker_queue_keeps_the_last_storage_snapshot() {
        let mut pending = Pending::default();
        for _ in 0..MAX_JOBS {
            assert_eq!(pending.push(ExtensionJob::Load), Ok(true));
        }
        assert!(pending.push(ExtensionJob::Load).is_err());
        let key: InstallKey = "owner/repo:test.ext".parse().unwrap();
        for i in 0..1000 {
            let save = ExtensionJob::SaveStorage {
                key: key.clone(),
                storage: Map::from_iter([("value".to_owned(), Value::from(i))]),
            };
            assert_eq!(pending.push(save), Ok(i == 0));
        }
        assert_eq!(pending.jobs.len(), MAX_JOBS + 1);
        let Some(ExtensionJob::SaveStorage { storage, .. }) = pending.jobs.back() else {
            panic!("lost the pending save");
        };
        assert_eq!(storage["value"], 999);
    }

    #[test]
    fn scan_bounds_all_copies_and_preserves_unread_assets() {
        let dir = std::env::temp_dir().join(format!("tetrad-assets-cap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.nam"), vec![b'x'; MAX_ASSET_BYTES]).unwrap();
        let blocks: Vec<_> = ["first", "second", "third"]
            .into_iter()
            .map(|name| (name.to_owned(), vec![".nam".to_owned()]))
            .collect();
        let scan = scan_assets(&dir, &blocks);
        assert!(scan.complete);
        assert_eq!(scan.present.len(), 3);
        assert_eq!(scan.files.len(), MAX_SCAN_BYTES / MAX_ASSET_BYTES);
        assert!(scan.problems[0].contains("scan limit"));
        for i in 0..MAX_ASSETS {
            std::fs::write(dir.join(format!("tiny{i}.nam")), b"1").unwrap();
        }
        let scan = scan_assets(&dir, &blocks[..1]);
        assert!(
            !scan.complete,
            "an incomplete listing must not prune cached builds"
        );
        assert_eq!(scan.files.len(), MAX_ASSETS);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn review_is_scoped_to_signed_permissions_and_targets() {
        let source = Source::default_source();
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "id":"test.ext", "name":"Test", "version":"1.0.0", "api":10,
            "capabilities":["storage"]
        }))
        .unwrap();
        let mut old = Installed {
            key: InstallKey {
                source: source.source.clone(),
                id: manifest.id.clone(),
            },
            enabled: true,
            current: store::Release {
                version: manifest.version.clone(),
                sha256: sha256_hex(b"old package"),
                signer: source.key.fingerprint(),
                manifest: manifest.clone(),
                has_module: true,
            },
            previous: None,
        };
        assert!(needs_review(None, &source, &manifest));
        assert!(!needs_review(Some(&old), &source, &manifest));
        let mut update = manifest.clone();
        update.targets = serde_json::from_value(serde_json::json!([
            { "id": "tone", "label": "Tone", "kind": "parameter" }
        ]))
        .unwrap();
        assert!(needs_review(Some(&old), &source, &update));
        old.current.signer = "old signer".into();
        assert!(needs_review(Some(&old), &source, &manifest));
    }

    #[test]
    fn cached_build_requires_the_same_variant_and_asset_bytes() {
        let dir = std::env::temp_dir().join(format!("tetrad-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let block: BlockSpec = serde_json::from_value(serde_json::json!({
            "id":"amp", "name":"Amp", "category":"utility", "generated":true,
            "asset":{"label":"Model", "extensions":[".nam"]}
        }))
        .unwrap();
        let inputs = store::BuildInputs {
            asset_name: "Clean.NAM".into(),
            asset_sha256: sha256_hex(b"model"),
            provider_sha256: sha256_hex(b"provider"),
        };
        let path = dir.join(&inputs.asset_name);
        std::fs::write(&path, b"model").unwrap();
        assert!(cache_matches(&dir, &block, "Clean", &inputs));
        assert!(!cache_matches(&dir, &block, "Other", &inputs));
        std::fs::write(path, b"updated model").unwrap();
        assert!(!cache_matches(&dir, &block, "Clean", &inputs));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file builds every block whose extensions match it; a file that would not fit a runner
    /// frame once escaped, or a FIFO, is one problem line and stops nothing.
    #[test]
    fn scan_builds_every_matching_block_and_refuses_bad_files() {
        let dir = std::env::temp_dir().join(format!("tetrad-assets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("soft.curve"), "2").unwrap();
        // 700 000 control characters: under 3 MiB raw, 4.2 MB as JSON (`\u0001` each).
        std::fs::write(dir.join("escaped.curve"), "\u{1}".repeat(700_000)).unwrap();
        #[cfg(unix)]
        assert!(
            std::process::Command::new("mkfifo")
                .arg(dir.join("pipe.curve"))
                .status()
                .unwrap()
                .success()
        );
        let blocks = [
            ("shape".to_string(), vec![".curve".to_string()]),
            ("drive".to_string(), vec![".txt".into(), ".curve".into()]),
        ];
        let scan = scan_assets(&dir, &blocks);
        std::fs::remove_dir_all(&dir).unwrap();
        let built: Vec<_> = (scan.files.iter())
            .map(|file| (file.block.as_str(), file.variant.as_str()))
            .collect();
        assert_eq!(built, [("shape", "soft"), ("drive", "soft")]);
        let problem = |name: &str| {
            let lines: Vec<_> = (scan.problems.iter())
                .filter(|line| line.starts_with(name))
                .collect();
            assert_eq!(lines.len(), 1, "{name}: {:?}", scan.problems);
            lines[0].clone()
        };
        assert!(problem("escaped.curve").contains("as JSON text"));
        #[cfg(unix)]
        assert!(problem("pipe.curve").contains("not a regular file"));
    }
}
