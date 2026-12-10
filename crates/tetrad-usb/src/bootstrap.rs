//! Verified release loading and synthetic `update.bin` archive builder for stock USB bootstrap
//! (Option A1).
//!
//! No stock bytes are included. The archive is a gzipped `ustar` tar that stages the verified
//! Tetrad release files, selected update channel (`stable` or `nightly`), and optional SSH
//! credentials (keys and/or salted `$6$` password hash) under `/media/p4/tetrad/bootstrap/` and
//! installs the self-deleting one-shot installer `/etc/init.d/S79tetrad-install`
//! (`scripts/launcher/tetrad-bootstrap.sh`).

use std::collections::BTreeMap;
#[cfg(feature = "stock-bootstrap")]
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(feature = "stock-bootstrap")]
use flate2::Compression;
#[cfg(feature = "stock-bootstrap")]
use flate2::write::GzEncoder;
#[cfg(feature = "stock-bootstrap")]
use md5::Md5;
use sha2::Sha256;
#[cfg(feature = "stock-bootstrap")]
use tetrad_services::ssh::{SshError, validate_password_hash, validate_public_key};
use tetrad_services::updater::tetrad::{
    Channel, FILES, MANIFEST, MAX_BINARY_BYTES, Manifest, SIGNATURE, TRUSTED_KEY, TetradUpdateError,
};
use thiserror::Error;

/// The pure-POSIX one-shot boot installer staged as `/etc/init.d/S79tetrad-install`.
#[cfg(feature = "stock-bootstrap")]
pub const BOOTSTRAP_SCRIPT: &str = include_str!("../../../scripts/launcher/tetrad-bootstrap.sh");

#[cfg(feature = "stock-bootstrap")]
const TAR_BLOCK: usize = 512;
pub(crate) const MAX_SCRIPT_BYTES: u64 = 256 << 10;
pub(crate) const MAX_MANIFEST_BYTES: u64 = 64 << 10;
/// Hard cap on `.pub` key files read by CLI or desktop installer (64 KiB).
#[cfg(feature = "stock-bootstrap")]
pub const MAX_SSH_KEY_FILE_BYTES: u64 = 64 << 10;

#[derive(Debug, Error)]
pub enum BootstrapError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error(transparent)]
    Update(#[from] TetradUpdateError),
    #[cfg(feature = "stock-bootstrap")]
    #[error(transparent)]
    Ssh(#[from] SshError),
    #[error("invalid manifest: {0}")]
    Manifest(String),
    #[error("file {0} size {1} does not match manifest {2}")]
    SizeMismatch(String, u64, u64),
    #[error("file {0} SHA-256 does not match manifest")]
    HashMismatch(String),
    #[error("{0} is not a 32-bit ARM Linux ELF binary (build with qc-dev/build-arm.sh)")]
    NotArmElf(PathBuf),
    #[cfg(feature = "stock-bootstrap")]
    #[error("tar entry path `{0}` is too long for ustar")]
    PathTooLong(String),
    #[cfg(feature = "stock-bootstrap")]
    #[error("gzip encode failed: {0}")]
    Gzip(std::io::Error),
    #[error("no installable {0} release found on GitHub")]
    NoRelease(&'static str),
    #[cfg(feature = "stock-bootstrap")]
    #[error("OS random number generator failed: {0}")]
    Random(String),
}

/// Generates 12 cryptographically random salt bytes from the operating system CSPRNG on all
/// platforms (Linux, macOS and Windows).
#[cfg(feature = "stock-bootstrap")]
pub fn random_salt() -> Result<[u8; 12], BootstrapError> {
    let mut salt = [0u8; 12];
    getrandom::fill(&mut salt).map_err(|e| BootstrapError::Random(e.to_string()))?;
    Ok(salt)
}

/// Optional SSH credentials pre-staged during USB bootstrap. SSH remains OFF after install until
/// the user enables it in Settings > Tetrad > SSH.
#[cfg(feature = "stock-bootstrap")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BootstrapCredentials {
    /// Validated single-line OpenSSH public keys.
    pub authorized_keys: Vec<String>,
    /// Validated salted SHA-512 crypt (`$6$...`) root password hash (never plaintext).
    pub password_hash: Option<String>,
}

#[cfg(feature = "stock-bootstrap")]
impl BootstrapCredentials {
    pub fn add_public_key(&mut self, raw: &str) -> Result<(), BootstrapError> {
        let info = validate_public_key(raw)?;
        if !self.authorized_keys.iter().any(|k| k == &info.line) {
            self.authorized_keys.push(info.line);
        }
        Ok(())
    }

    pub fn set_password_hash(&mut self, hash: &str) -> Result<(), BootstrapError> {
        self.password_hash = Some(validate_password_hash(hash)?);
        Ok(())
    }
}

/// A verified (or CLI-explicitly-unsigned) Tetrad release ready to be packed into `update.bin` or
/// sent over the Tetrad USB update link.
#[derive(Debug, Clone)]
pub struct VerifiedRelease {
    pub version: String,
    pub channel: Channel,
    /// `true` only when loaded via the CLI-only `--dangerously-use-unsigned-release` path.
    pub unsigned: bool,
    pub binary: Vec<u8>,
    pub launch_sh: Vec<u8>,
    pub launcher_sh: Vec<u8>,
    pub update_sh: Vec<u8>,
    /// Exact `tetrad-update.json` bytes (present for all signed releases; used by `install`).
    pub manifest_bytes: Option<Vec<u8>>,
    /// Exact `tetrad-update.json.sig` bytes (present for all signed releases; used by `install`).
    pub signature_bytes: Option<Vec<u8>>,
}

impl VerifiedRelease {
    /// Returns the file bytes for a manifest path (`bin/tetrad` or `launcher/tetrad-*.sh`).
    pub fn file_bytes(&self, path: &str) -> Option<&[u8]> {
        match path {
            "bin/tetrad" => Some(&self.binary),
            "launcher/tetrad-launch.sh" => Some(&self.launch_sh),
            "launcher/tetrad-launcher.sh" => Some(&self.launcher_sh),
            "launcher/tetrad-update.sh" => Some(&self.update_sh),
            _ => None,
        }
    }
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, BootstrapError> {
    let meta = std::fs::metadata(path).map_err(|e| BootstrapError::Io(path.to_owned(), e))?;
    if meta.len() == 0 || meta.len() > limit {
        return Err(BootstrapError::Io(
            path.to_owned(),
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("file size {} is outside 1..={limit} bytes", meta.len()),
            ),
        ));
    }
    std::fs::read(path).map_err(|e| BootstrapError::Io(path.to_owned(), e))
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Checks ELF magic, 32-bit class (1), little-endian (1), and ARM machine (0x28).
pub fn is_arm32_linux_elf(bytes: &[u8]) -> bool {
    bytes.len() >= 20
        && bytes[0..4] == [0x7f, b'E', b'L', b'F']
        && bytes[4] == 1
        && bytes[5] == 1
        && u16::from_le_bytes([bytes[18], bytes[19]]) == 0x0028
}

/// Loads and verifies a signed Tetrad release folder against [`TRUSTED_KEY`].
pub fn load_and_verify_release(dir: &Path) -> Result<VerifiedRelease, BootstrapError> {
    load_and_verify_release_with_key(dir, TRUSTED_KEY)
}

/// Loads and verifies a signed Tetrad release folder against an explicit base64 Ed25519 key.
pub fn load_and_verify_release_with_key(
    dir: &Path,
    public_key: &str,
) -> Result<VerifiedRelease, BootstrapError> {
    let manifest_bytes = read_bounded(&dir.join(MANIFEST), MAX_MANIFEST_BYTES)?;
    let sig_bytes = read_bounded(&dir.join(SIGNATURE), 1024)?;
    let manifest = Manifest::verify(&manifest_bytes, &sig_bytes, public_key, None)?;

    let mut loaded = BTreeMap::new();
    for rel in FILES {
        let entry = manifest
            .files
            .get(rel)
            .ok_or_else(|| BootstrapError::Manifest(format!("missing `{rel}`")))?;
        let limit = if rel == "bin/tetrad" {
            MAX_BINARY_BYTES
        } else {
            MAX_SCRIPT_BYTES
        };
        let filename = rel.rsplit('/').next().unwrap_or(rel);
        let path = dir.join(filename);
        let bytes = read_bounded(&path, limit)?;
        if bytes.len() as u64 != entry.size {
            return Err(BootstrapError::SizeMismatch(
                rel.into(),
                bytes.len() as u64,
                entry.size,
            ));
        }
        let digest = hex_lower(&<Sha256 as sha2::Digest>::digest(&bytes));
        if digest != entry.sha256 {
            return Err(BootstrapError::HashMismatch(rel.into()));
        }
        if rel == "bin/tetrad" && !is_arm32_linux_elf(&bytes) {
            return Err(BootstrapError::NotArmElf(path));
        }
        loaded.insert(rel, bytes);
    }

    Ok(VerifiedRelease {
        version: manifest.version.to_string(),
        channel: manifest.channel,
        unsigned: false,
        binary: loaded.remove("bin/tetrad").expect("checked above"),
        launch_sh: loaded
            .remove("launcher/tetrad-launch.sh")
            .expect("checked above"),
        launcher_sh: loaded
            .remove("launcher/tetrad-launcher.sh")
            .expect("checked above"),
        update_sh: loaded
            .remove("launcher/tetrad-update.sh")
            .expect("checked above"),
        manifest_bytes: Some(manifest_bytes),
        signature_bytes: Some(sig_bytes),
    })
}

/// **CLI-only** (`--dangerously-use-unsigned-release`): loads a local unsigned Tetrad build
/// folder without checking `tetrad-update.json.sig`.
///
/// Still checks file size limits, ARMv7 32-bit ELF header on `tetrad`, and (when
/// `tetrad-update.json` is present) manifest file sizes and SHA-256 digests. Never exposed in
/// the GUI.
pub fn load_unsigned_release(
    dir: &Path,
    default_channel: Channel,
) -> Result<VerifiedRelease, BootstrapError> {
    let manifest_opt: Option<Manifest> = match std::fs::metadata(dir.join(MANIFEST)) {
        Ok(_) => {
            let bytes = read_bounded(&dir.join(MANIFEST), MAX_MANIFEST_BYTES)?;
            let parsed: Manifest = serde_json::from_slice(&bytes)
                .map_err(|e| BootstrapError::Manifest(e.to_string()))?;
            Some(parsed)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(BootstrapError::Io(dir.join(MANIFEST), err)),
    };

    let find_file = |rel: &str| -> Result<PathBuf, BootstrapError> {
        let filename = rel.rsplit('/').next().unwrap_or(rel);
        let candidates = [
            dir.join(filename),
            dir.join(rel),
            dir.join("scripts").join(rel),
        ];
        for candidate in &candidates {
            if candidate.is_file() {
                return Ok(candidate.clone());
            }
        }
        Err(BootstrapError::Io(
            dir.join(filename),
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("not found at `{filename}` or `{rel}`"),
            ),
        ))
    };

    let mut loaded = BTreeMap::new();
    for rel in FILES {
        let limit = if rel == "bin/tetrad" {
            MAX_BINARY_BYTES
        } else {
            MAX_SCRIPT_BYTES
        };
        let path = find_file(rel)?;
        let bytes = read_bounded(&path, limit)?;
        if let Some(manifest) = &manifest_opt
            && let Some(entry) = manifest.files.get(rel)
        {
            if bytes.len() as u64 != entry.size {
                return Err(BootstrapError::SizeMismatch(
                    rel.into(),
                    bytes.len() as u64,
                    entry.size,
                ));
            }
            let digest = hex_lower(&<Sha256 as sha2::Digest>::digest(&bytes));
            if digest != entry.sha256 {
                return Err(BootstrapError::HashMismatch(rel.into()));
            }
        }
        if rel == "bin/tetrad" && !is_arm32_linux_elf(&bytes) {
            return Err(BootstrapError::NotArmElf(path));
        }
        loaded.insert(rel, bytes);
    }

    let (version, channel) = match manifest_opt {
        Some(m) => (m.version.to_string(), m.channel),
        None => ("0.0.0-unsigned".into(), default_channel),
    };

    Ok(VerifiedRelease {
        version,
        channel,
        unsigned: true,
        binary: loaded.remove("bin/tetrad").expect("checked above"),
        launch_sh: loaded
            .remove("launcher/tetrad-launch.sh")
            .expect("checked above"),
        launcher_sh: loaded
            .remove("launcher/tetrad-launcher.sh")
            .expect("checked above"),
        update_sh: loaded
            .remove("launcher/tetrad-update.sh")
            .expect("checked above"),
        manifest_bytes: None,
        signature_bytes: None,
    })
}

/// Builds the gzipped `ustar` `update.bin` archive for stock `sysupdate_run.sh` Step 5.
///
/// The archive contains no rootfs image so `sysupdate_run.sh` stops at Step 6 (exit 212) before
/// formatting the inactive partition or flipping `p3`.
#[cfg(feature = "stock-bootstrap")]
pub fn build_update_bin(
    release: &VerifiedRelease,
    creds: &BootstrapCredentials,
) -> Result<Vec<u8>, BootstrapError> {
    let mut tar = TarBuilder::new();
    let mut manifest_lines = String::new();

    let mut stage_file =
        |tar: &mut TarBuilder, rel: &str, mode: u32, data: &[u8]| -> Result<(), BootstrapError> {
            let md5 = hex_lower(&<Md5 as md5::Digest>::digest(data));
            manifest_lines.push_str(&format!("{md5}  {rel}\n"));
            tar.file(&format!("p4/tetrad/bootstrap/{rel}"), mode, data)
        };

    // Symlink into /media/p4 for staging Tetrad files, channel, and optional SSH credentials.
    tar.symlink("p4", "/media/p4")?;
    tar.dir("p4/tetrad", 0o755)?;
    tar.dir("p4/tetrad/bootstrap", 0o755)?;

    stage_file(&mut tar, "tetrad", 0o755, &release.binary)?;
    stage_file(&mut tar, "tetrad-launch.sh", 0o755, &release.launch_sh)?;
    stage_file(&mut tar, "tetrad-launcher.sh", 0o755, &release.launcher_sh)?;
    stage_file(&mut tar, "tetrad-update.sh", 0o755, &release.update_sh)?;
    stage_file(
        &mut tar,
        "channel",
        0o644,
        format!("{}\n", release.channel.name()).as_bytes(),
    )?;

    if !creds.authorized_keys.is_empty() || creds.password_hash.is_some() {
        tar.dir("p4/tetrad/bootstrap/ssh", 0o700)?;
        if !creds.authorized_keys.is_empty() {
            let mut body = String::new();
            for key in &creds.authorized_keys {
                let valid = validate_public_key(key)?;
                body.push_str(&valid.line);
                body.push('\n');
            }
            stage_file(&mut tar, "ssh/authorized_keys", 0o600, body.as_bytes())?;
        }
        if let Some(hash) = &creds.password_hash {
            let valid = validate_password_hash(hash)?;
            stage_file(
                &mut tar,
                "ssh/root.hash",
                0o600,
                format!("{valid}\n").as_bytes(),
            )?;
        }
    }

    tar.file(
        "p4/tetrad/bootstrap/manifest.md5",
        0o644,
        manifest_lines.as_bytes(),
    )?;

    // Symlink into /etc/init.d for the self-deleting one-shot boot installer.
    tar.symlink("initd", "/etc/init.d")?;
    tar.file(
        "initd/S79tetrad-install",
        0o755,
        BOOTSTRAP_SCRIPT.as_bytes(),
    )?;

    tar.finish_gzip()
}

/// Minimal `ustar` writer supporting regular files, directories and symlinks with BusyBox 1.23.1.
#[cfg(feature = "stock-bootstrap")]
struct TarBuilder {
    buf: Vec<u8>,
}

#[cfg(feature = "stock-bootstrap")]
impl TarBuilder {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn dir(&mut self, path: &str, mode: u32) -> Result<(), BootstrapError> {
        self.entry(path, b'5', mode, &[], None)
    }

    fn symlink(&mut self, path: &str, target: &str) -> Result<(), BootstrapError> {
        self.entry(path, b'2', 0o777, &[], Some(target))
    }

    fn file(&mut self, path: &str, mode: u32, data: &[u8]) -> Result<(), BootstrapError> {
        self.entry(path, b'0', mode, data, None)
    }

    fn entry(
        &mut self,
        path: &str,
        kind: u8,
        mode: u32,
        data: &[u8],
        linkname: Option<&str>,
    ) -> Result<(), BootstrapError> {
        if path.len() > 99 {
            return Err(BootstrapError::PathTooLong(path.into()));
        }
        if let Some(target) = linkname
            && target.len() > 99
        {
            return Err(BootstrapError::PathTooLong(target.into()));
        }
        let mut header = [0u8; TAR_BLOCK];
        header[..path.len()].copy_from_slice(path.as_bytes());
        write_field(&mut header, 100, format!("{mode:07o}\0").as_bytes());
        write_field(&mut header, 108, b"0000000\0");
        write_field(&mut header, 116, b"0000000\0");
        write_field(
            &mut header,
            124,
            format!("{:011o}\0", data.len()).as_bytes(),
        );
        write_field(&mut header, 136, b"00000000000\0");
        header[148..156].fill(b' ');
        header[156] = kind;
        if let Some(target) = linkname {
            header[157..157 + target.len()].copy_from_slice(target.as_bytes());
        }
        write_field(&mut header, 257, b"ustar\0");
        write_field(&mut header, 263, b"00");
        write_field(&mut header, 265, b"root\0");
        write_field(&mut header, 297, b"root\0");
        write_field(&mut header, 329, b"0000000\0");
        write_field(&mut header, 337, b"0000000\0");
        let sum: u32 = header.iter().map(|&b| u32::from(b)).sum();
        write_field(&mut header, 148, format!("{sum:06o}\0 ").as_bytes());

        self.buf.extend_from_slice(&header);
        if !data.is_empty() {
            self.buf.extend_from_slice(data);
            let rem = data.len() % TAR_BLOCK;
            if rem != 0 {
                self.buf.resize(self.buf.len() + (TAR_BLOCK - rem), 0);
            }
        }
        Ok(())
    }

    fn finish_gzip(mut self) -> Result<Vec<u8>, BootstrapError> {
        // Two zero blocks end a ustar archive.
        self.buf.resize(self.buf.len() + 2 * TAR_BLOCK, 0);
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&self.buf)
            .and_then(|()| encoder.finish())
            .map_err(BootstrapError::Gzip)
    }
}

#[cfg(feature = "stock-bootstrap")]
fn write_field(header: &mut [u8; TAR_BLOCK], offset: usize, bytes: &[u8]) {
    header[offset..offset + bytes.len()].copy_from_slice(bytes);
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "stock-bootstrap")]
    use std::io::Read;

    #[cfg(feature = "stock-bootstrap")]
    use flate2::read::GzDecoder;
    #[cfg(feature = "stock-bootstrap")]
    use tetrad_services::ssh::hash_password;

    use super::*;

    fn synthetic_arm_elf() -> Vec<u8> {
        let mut elf = vec![0u8; 64];
        elf[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        elf[4] = 1; // 32-bit
        elf[5] = 1; // little-endian
        elf[18..20].copy_from_slice(&0x0028u16.to_le_bytes()); // EM_ARM
        elf
    }

    #[test]
    fn arm32_elf_check_distinguishes_arm_and_host() {
        assert!(is_arm32_linux_elf(&synthetic_arm_elf()));
        let mut x86 = synthetic_arm_elf();
        x86[4] = 2; // 64-bit
        assert!(!is_arm32_linux_elf(&x86));
    }

    #[test]
    fn load_unsigned_release_checks_arm_elf_and_loads_scripts() {
        let dir =
            std::env::temp_dir().join(format!("tetrad-usb-unsigned-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tetrad-launch.sh"), b"#!/bin/sh\n").unwrap();
        std::fs::write(dir.join("tetrad-launcher.sh"), b"#!/bin/sh\n").unwrap();
        std::fs::write(dir.join("tetrad-update.sh"), b"#!/bin/sh\n").unwrap();

        // Rejects non-ARM binary even in unsigned mode.
        std::fs::write(dir.join("tetrad"), b"not an arm elf").unwrap();
        assert!(matches!(
            load_unsigned_release(&dir, Channel::Nightly),
            Err(BootstrapError::NotArmElf(_))
        ));

        // Accepts valid ARMv7 binary without signature.
        std::fs::write(dir.join("tetrad"), synthetic_arm_elf()).unwrap();
        let rel = load_unsigned_release(&dir, Channel::Nightly).unwrap();
        assert!(rel.unsigned);
        assert_eq!(rel.channel, Channel::Nightly);
        assert_eq!(rel.version, "0.0.0-unsigned");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "stock-bootstrap")]
    #[test]
    fn build_update_bin_produces_valid_gzip_tar_with_symlinks_channel_and_manifest() {
        let release = VerifiedRelease {
            version: "0.1.0".into(),
            channel: Channel::Nightly,
            unsigned: false,
            binary: synthetic_arm_elf(),
            launch_sh: b"#!/bin/sh\necho launch\n".to_vec(),
            launcher_sh: b"#!/bin/sh\necho launcher\n".to_vec(),
            update_sh: b"#!/bin/sh\necho update\n".to_vec(),
            manifest_bytes: None,
            signature_bytes: None,
        };
        let mut creds = BootstrapCredentials::default();
        let hash = hash_password("correct horse", &[5; 12]).unwrap();
        creds.set_password_hash(&hash).unwrap();

        let gz = build_update_bin(&release, &creds).unwrap();
        assert_eq!(&gz[..2], &[0x1f, 0x8b]);

        let mut tar = Vec::new();
        GzDecoder::new(&gz[..]).read_to_end(&mut tar).unwrap();
        assert_eq!(tar.len() % TAR_BLOCK, 0);

        let mut entries = Vec::new();
        let mut offset = 0;
        while offset + TAR_BLOCK <= tar.len() {
            let hdr = &tar[offset..offset + TAR_BLOCK];
            if hdr.iter().all(|&b| b == 0) {
                break;
            }
            let name_end = hdr[..100].iter().position(|&b| b == 0).unwrap_or(100);
            let name = std::str::from_utf8(&hdr[..name_end]).unwrap().to_owned();
            let kind = hdr[156];
            let link_end = hdr[157..257].iter().position(|&b| b == 0).unwrap_or(100);
            let link = std::str::from_utf8(&hdr[157..157 + link_end])
                .unwrap()
                .to_owned();
            let size_end = hdr[124..136].iter().position(|&b| b == 0).unwrap_or(12);
            let size = usize::from_str_radix(
                std::str::from_utf8(&hdr[124..124 + size_end])
                    .unwrap()
                    .trim(),
                8,
            )
            .unwrap();
            entries.push((name, kind, link, size));
            offset += TAR_BLOCK + size.div_ceil(TAR_BLOCK) * TAR_BLOCK;
        }

        assert!(
            entries
                .iter()
                .any(|(n, k, l, _)| n == "p4" && *k == b'2' && l == "/media/p4")
        );
        assert!(
            entries
                .iter()
                .any(|(n, k, l, _)| n == "initd" && *k == b'2' && l == "/etc/init.d")
        );
        assert!(
            entries
                .iter()
                .any(|(n, k, _, _)| n == "initd/S79tetrad-install" && *k == b'0')
        );
        assert!(
            entries
                .iter()
                .any(|(n, k, _, _)| n == "p4/tetrad/bootstrap/channel" && *k == b'0')
        );
        assert!(
            entries
                .iter()
                .any(|(n, k, _, _)| n == "p4/tetrad/bootstrap/ssh/root.hash" && *k == b'0')
        );
        assert!(
            entries
                .iter()
                .any(|(n, k, _, _)| n == "p4/tetrad/bootstrap/manifest.md5" && *k == b'0')
        );
    }
}
