//! Background USB, GitHub release, and SSH credential worker for the GPUI desktop installer.
//!
//! Strictly verifies all releases against `TRUSTED_KEY` (Ed25519 + SHA-256 + ARMv7 ELF). Unsigned
//! builds are intentionally CLI-only (`tetrad-usb bootstrap --dangerously-use-unsigned-release`)
//! and are never exposed in the GUI.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use tetrad_services::ssh::{PublicKeyInfo, hash_password, validate_public_key};
use tetrad_services::updater::tetrad::Channel;
use tetrad_usb::bootstrap::{
    BootstrapCredentials, VerifiedRelease, build_update_bin, load_and_verify_release,
};
use tetrad_usb::host::Link;
use tetrad_usb::release::{
    HostCurl, ReleaseSummary, download_verified_release, fetch_release_summary,
};
use tetrad_usb::stock::{
    BootstrapOptions, BootstrapOutcome, HidApiTransport, SUPPORTED_COROS, StockClient,
};
use tetrad_usb::{Answer, MAX_CHUNK_BYTES, Op};
use zeroize::Zeroizing;

const MAX_LOG_LINES: usize = 200;
const TETRAD_PROBE_TIMEOUT: Duration = Duration::from_millis(600);
const SHORT: Duration = Duration::from_secs(10);
const CHUNK: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceKind {
    None,
    Probing,
    Stock,
    Tetrad,
}

#[derive(Debug, Clone)]
pub struct DeviceStatus {
    pub kind: DeviceKind,
    pub coros_version: Option<String>,
    pub tetrad_version: Option<String>,
    pub hardware: Option<String>,
    pub unsupported_reason: Option<String>,
    pub allow_untested_possible: bool,
    pub error: Option<String>,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self {
            kind: DeviceKind::None,
            coros_version: None,
            tetrad_version: None,
            hardware: None,
            unsupported_reason: None,
            allow_untested_possible: false,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReleasesStatus {
    pub checking: bool,
    pub stable: Option<ReleaseSummary>,
    pub nightly: Option<ReleaseSummary>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobPhase {
    Idle,
    Running,
    Done,
    Error,
}

#[derive(Debug, Clone)]
pub struct JobStatus {
    pub phase: JobPhase,
    pub step: String,
    pub step_index: u8,
    pub bytes_sent: u64,
    pub bytes_total: u64,
    pub result: Option<String>,
    pub error: Option<String>,
    pub logs: Vec<String>,
}

impl Default for JobStatus {
    fn default() -> Self {
        Self {
            phase: JobPhase::Idle,
            step: "Idle".into(),
            step_index: 0,
            bytes_sent: 0,
            bytes_total: 0,
            result: None,
            error: None,
            logs: vec!["Ready. Connect your Quad Cortex over USB and close Cortex Control.".into()],
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SharedState {
    pub device: DeviceStatus,
    pub releases: ReleasesStatus,
    pub job: JobStatus,
}

impl SharedState {
    pub fn log(&mut self, msg: impl Into<String>) {
        if self.job.logs.len() >= MAX_LOG_LINES {
            self.job.logs.remove(0);
        }
        self.job.logs.push(msg.into());
    }
}

pub struct InstallRequest {
    pub channel: Channel,
    pub local_dir: Option<PathBuf>,
    pub ssh_keys: Vec<PublicKeyInfo>,
    pub ssh_password: Option<Zeroizing<String>>,
    pub allow_untested: bool,
    pub auto_install: bool,
}

/// Validates and parses SSH public keys from a `.pub` file.
pub fn parse_keys_from_file(path: &Path) -> Result<Vec<PublicKeyInfo>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut keys = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let info = validate_public_key(trimmed).map_err(|e| e.to_string())?;
        if !keys.iter().any(|k: &PublicKeyInfo| k.line == info.line) {
            keys.push(info);
        }
    }
    if keys.is_empty() {
        return Err(format!("{} contains no SSH public keys", path.display()));
    }
    Ok(keys)
}

/// Prepares validated SSH credentials (hashing any password immediately with OS randomness).
pub fn prepare_credentials(
    keys: &[PublicKeyInfo],
    password: Option<Zeroizing<String>>,
) -> Result<BootstrapCredentials, String> {
    let mut creds = BootstrapCredentials::default();
    for key in keys {
        creds
            .add_public_key(&key.line)
            .map_err(|e| format!("SSH key: {e}"))?;
    }
    if let Some(pw) = password {
        let mut salt = [0u8; 12];
        read_os_random(&mut salt).map_err(|e| format!("random salt: {e}"))?;
        let hash = hash_password(&pw, &salt).map_err(|e| format!("SSH password: {e}"))?;
        creds
            .set_password_hash(&hash)
            .map_err(|e| format!("SSH password hash: {e}"))?;
    }
    Ok(creds)
}

pub fn spawn_probe(shared: Arc<Mutex<SharedState>>) {
    {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if g.job.phase == JobPhase::Running {
            return;
        }
        g.device.kind = DeviceKind::Probing;
        g.device.error = None;
    }
    thread::spawn(move || {
        let probed = probe_usb_now();
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if g.job.phase != JobPhase::Running {
            match probed.kind {
                DeviceKind::Stock => {
                    if let Some(ver) = &probed.coros_version {
                        g.log(format!("Detected stock CorOS {ver} over USB HID."));
                    }
                }
                DeviceKind::Tetrad => {
                    if let Some(ver) = &probed.tetrad_version {
                        g.log(format!("Detected running Tetrad {ver} over USB (TTRD)."));
                    }
                }
                _ => {}
            }
            g.device = probed;
        }
    });
}

fn probe_usb_now() -> DeviceStatus {
    if let Ok(mut link) = Link::open()
        && let Ok((Answer::Hello { tetrad, .. }, _)) =
            link.call(Op::Hello, &[], TETRAD_PROBE_TIMEOUT)
    {
        return DeviceStatus {
            kind: DeviceKind::Tetrad,
            tetrad_version: Some(tetrad),
            hardware: Some("Quad Cortex".into()),
            ..DeviceStatus::default()
        };
    }

    let transport = match HidApiTransport::open() {
        Ok(t) => t,
        Err(e) => {
            return DeviceStatus {
                kind: DeviceKind::None,
                error: Some(e.to_string()),
                ..DeviceStatus::default()
            };
        }
    };
    let mut client = StockClient::new(transport);
    match client.connect() {
        Ok(info) => {
            let hardware = format!(
                "{}{}",
                if info.is_atma {
                    "Quad Cortex mini"
                } else {
                    "Quad Cortex"
                },
                if info.is_ess { " (ESS)" } else { "" }
            );
            let mut unsupported_reason = None;
            let mut allow_untested_possible = false;
            if !SUPPORTED_COROS.contains(&info.coros_version.as_str()) {
                unsupported_reason = Some(format!(
                    "CorOS {} is not supported (supported: {}).",
                    info.coros_version,
                    SUPPORTED_COROS.join(", ")
                ));
            } else if info.is_atma || info.is_ess {
                unsupported_reason = Some(format!(
                    "{hardware} is untested. Check the box below only if you want to continue."
                ));
                allow_untested_possible = true;
            }
            DeviceStatus {
                kind: DeviceKind::Stock,
                coros_version: Some(info.coros_version),
                hardware: Some(hardware),
                unsupported_reason,
                allow_untested_possible,
                ..DeviceStatus::default()
            }
        }
        Err(e) => DeviceStatus {
            kind: DeviceKind::None,
            error: Some(e.to_string()),
            ..DeviceStatus::default()
        },
    }
}

pub fn spawn_release_refresh(shared: Arc<Mutex<SharedState>>) {
    {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if g.releases.checking {
            return;
        }
        g.releases.checking = true;
        g.releases.error = None;
    }
    thread::spawn(move || {
        let mut http = HostCurl::new();
        let stable = fetch_release_summary(&mut http, Channel::Stable);
        let nightly = fetch_release_summary(&mut http, Channel::Nightly);

        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        g.releases.checking = false;
        let mut errs = Vec::new();
        match stable {
            Ok(s) => {
                g.log(format!("GitHub Stable: v{} (Ed25519 verified).", s.version));
                g.releases.stable = Some(s);
            }
            Err(e) => errs.push(format!("stable: {e}")),
        }
        match nightly {
            Ok(n) => {
                g.log(format!("GitHub Nightly: {} (Ed25519 verified).", n.version));
                g.releases.nightly = Some(n);
            }
            Err(e) => errs.push(format!("nightly: {e}")),
        }
        if g.releases.stable.is_none() && g.releases.nightly.is_none() {
            g.releases.error = Some(errs.join("; "));
        }
    });
}

pub fn spawn_install(shared: Arc<Mutex<SharedState>>, req: InstallRequest) -> Result<(), String> {
    let creds = prepare_credentials(&req.ssh_keys, req.ssh_password)?;

    let cached = {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if g.job.phase == JobPhase::Running {
            return Err("An install is already running.".into());
        }
        g.job = JobStatus {
            phase: JobPhase::Running,
            step: "Starting...".into(),
            step_index: 1,
            bytes_sent: 0,
            bytes_total: 0,
            result: None,
            error: None,
            logs: vec![format!("Starting {} install...", req.channel.name())],
        };
        match req.channel {
            Channel::Stable => g.releases.stable.clone(),
            Channel::Nightly => g.releases.nightly.clone(),
        }
    };

    thread::spawn(move || {
        let res = run_install_worker(
            &shared,
            req.channel,
            req.local_dir.as_deref(),
            cached,
            &creds,
            req.allow_untested,
            req.auto_install,
        );
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        match res {
            Ok(msg) => {
                g.job.phase = JobPhase::Done;
                g.job.step = "Complete".into();
                g.job.step_index = 4;
                g.job.result = Some(msg.clone());
                g.log(msg);
            }
            Err(err) => {
                g.job.phase = JobPhase::Error;
                g.job.step = "Failed".into();
                g.job.error = Some(err.clone());
                g.log(format!("Error: {err}"));
            }
        }
    });

    Ok(())
}

fn run_install_worker(
    shared: &Arc<Mutex<SharedState>>,
    channel: Channel,
    local_dir: Option<&Path>,
    cached: Option<ReleaseSummary>,
    creds: &BootstrapCredentials,
    allow_untested: bool,
    auto_install: bool,
) -> Result<String, String> {
    let set_step = |idx: u8, text: &str| {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        g.job.step_index = idx;
        g.job.step = text.into();
        g.log(text);
    };

    // Step 1: Strictly Ed25519-verified release (GUI never allows unsigned builds).
    let release: VerifiedRelease = if let Some(dir) = local_dir {
        set_step(
            1,
            &format!("Verifying signed release in {}...", dir.display()),
        );
        load_and_verify_release(dir).map_err(|e| e.to_string())?
    } else {
        let mut http = HostCurl::new();
        let summary = match cached {
            Some(s) => s,
            None => {
                set_step(
                    1,
                    &format!(
                        "Fetching latest signed {} release from GitHub...",
                        channel.name()
                    ),
                );
                fetch_release_summary(&mut http, channel).map_err(|e| e.to_string())?
            }
        };
        set_step(
            1,
            &format!(
                "Downloading signed Tetrad {} ({})...",
                summary.version,
                summary.channel.name()
            ),
        );
        download_verified_release(&mut http, &summary, |name, idx, total| {
            let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
            g.log(format!("  Downloading {name} ({}/{total})...", idx + 1));
        })
        .map_err(|e| e.to_string())?
    };

    {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        g.log(format!(
            "Verified Tetrad {} ({}, Ed25519 + SHA-256 + ARMv7 ELF).",
            release.version,
            release.channel.name()
        ));
    }

    // If unit already runs Tetrad, use TTRD USB update protocol.
    if let Ok(mut link) = Link::open()
        && let Ok((Answer::Hello { tetrad, .. }, _)) =
            link.call(Op::Hello, &[], TETRAD_PROBE_TIMEOUT)
    {
        set_step(
            2,
            &format!("Detected running Tetrad {tetrad}; preparing TTRD USB update..."),
        );
        let manifest_bytes = release
            .manifest_bytes
            .as_ref()
            .ok_or_else(|| "missing signed manifest".to_owned())?;
        let signature_bytes = release
            .signature_bytes
            .as_ref()
            .ok_or_else(|| "missing signed signature".to_owned())?;
        let begin = Op::InstallBegin {
            manifest: String::from_utf8(manifest_bytes.clone())
                .map_err(|_| "manifest is not UTF-8".to_owned())?,
            signature: String::from_utf8(signature_bytes.clone())
                .map_err(|_| "signature is not UTF-8".to_owned())?,
        };
        let (Answer::InstallBegin { version, files }, _) =
            link.call(begin, &[], SHORT).map_err(|e| e.to_string())?
        else {
            return Err("unit did not return an install file list".into());
        };
        let total_bytes: u64 = files.iter().map(|f| f.size).sum();
        let mut sent_total: u64 = 0;
        set_step(3, &format!("Sending Tetrad {version} over USB..."));
        for file in files {
            let bytes = release
                .file_bytes(&file.path)
                .ok_or_else(|| format!("missing file {}", file.path))?;
            let mut offset = 0u64;
            for chunk in bytes.chunks(MAX_CHUNK_BYTES) {
                let op = Op::InstallChunk {
                    path: file.path.clone(),
                    offset,
                };
                match link.call(op, chunk, CHUNK).map_err(|e| e.to_string())? {
                    (Answer::InstallChunk { received, .. }, _) => {
                        sent_total = sent_total.saturating_add(received.saturating_sub(offset));
                        offset = received;
                    }
                    (other, _) => return Err(format!("unexpected reply: {other:?}")),
                }
                let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
                g.job.bytes_sent = sent_total;
                g.job.bytes_total = total_bytes;
            }
        }
        set_step(4, "Finalizing staged update on unit...");
        link.call(Op::InstallReady, &[], SHORT)
            .map_err(|e| e.to_string())?;
        return Ok(format!(
            "Tetrad {version} is staged on your Quad Cortex. Open Settings > Tetrad > Tetrad Updates on the unit and tap UPDATE TETRAD."
        ));
    }

    // Otherwise run Stock CorOS Option A1 USB bootstrap.
    set_step(2, "Building bootstrap update.bin package...");
    let update_bin = build_update_bin(&release, creds).map_err(|e| e.to_string())?;
    {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        g.job.bytes_total = update_bin.len() as u64;
        g.log(format!(
            "Built bootstrap package: {} bytes ({:.2} MiB).",
            update_bin.len(),
            update_bin.len() as f64 / (1024.0 * 1024.0)
        ));
    }

    set_step(3, "Connecting to stock Quad Cortex over USB HID...");
    let transport = HidApiTransport::open().map_err(|e| e.to_string())?;
    let mut client = StockClient::new(transport);
    let info = client.connect().map_err(|e| e.to_string())?;
    {
        let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
        g.log(format!(
            "Connected to stock CorOS {}. Transferring over USB...",
            info.coros_version
        ));
        g.job.step = format!("Transferring Tetrad {} over USB...", release.version);
    }

    let outcome = client
        .bootstrap(
            &info,
            &release.version,
            &update_bin,
            BootstrapOptions {
                allow_untested,
                auto_install,
            },
            |sent, total| {
                let mut g = shared.lock().unwrap_or_else(PoisonError::into_inner);
                g.job.bytes_sent = sent as u64;
                g.job.bytes_total = total as u64;
            },
        )
        .map_err(|e| e.to_string())?;

    set_step(4, "Staging finished on unit.");
    let ssh_note = if !creds.authorized_keys.is_empty() || creds.password_hash.is_some() {
        " Your SSH credentials are staged and OFF; enable SSH in Settings > Tetrad > SSH after Tetrad starts."
    } else {
        ""
    };
    match outcome {
        BootstrapOutcome::ReadyOnUnit => Ok(format!(
            "Package verified on the unit. Tap UPDATE on the Quad Cortex touchscreen. Error code 212 at the end is expected — then restart the unit to launch Tetrad.{ssh_note}"
        )),
        BootstrapOutcome::StagedRebootRequired => Ok(format!(
            "Tetrad {} ({}) is staged on your Quad Cortex. Error code 212 on the stock updater screen is expected — restart the unit now to launch Tetrad.{ssh_note}",
            release.version,
            release.channel.name()
        )),
    }
}

fn read_os_random(buf: &mut [u8]) -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut f = std::fs::File::open("/dev/urandom")?;
        f.read_exact(buf)
    }
    #[cfg(not(unix))]
    {
        use sha2::{Digest as _, Sha256};
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let digest = Sha256::digest(format!("{now}:{}", std::process::id()).as_bytes());
        for (idx, byte) in buf.iter_mut().enumerate() {
            *byte = digest[idx % digest.len()];
        }
        Ok(())
    }
}

pub fn fmt_bytes(n: u64) -> String {
    if n >= 1_048_576 {
        format!("{:.2} MiB", n as f64 / 1_048_576.0)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_credentials_hashes_password_and_rejects_short() {
        assert!(prepare_credentials(&[], Some(Zeroizing::new("short".into()))).is_err());
        let creds =
            prepare_credentials(&[], Some(Zeroizing::new("valid-pass-123".into()))).unwrap();
        let hash = creds.password_hash.unwrap();
        assert!(hash.starts_with("$6$"));
        assert!(!hash.contains("valid-pass-123"));
    }
}
