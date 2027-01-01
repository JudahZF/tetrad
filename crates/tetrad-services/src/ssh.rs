//! SSH access on the unit (owned, Tetrad): key and password credential helpers, atomic
//! `/etc/shadow` updates, and `sshd` start/stop through injected [`Files`] and [`CommandRunner`].
//!
//! All credentials are stored on persistent partition 4 under [`HOME`]:
//! - [`AUTHORIZED_KEYS_P4`]: canonical OpenSSH public keys (synced to [`ROOT_AUTHORIZED_KEYS`]).
//! - [`ROOT_HASH_P4`]: salted SHA-512 crypt (`$6$`) hash of the root SSH password (never plaintext).
//! - [`SHADOW_ORIG_P4`]: local backup of the unit's original `root:` field from `/etc/shadow` so
//!   clearing the password restores it cleanly.
//! - [`SETTINGS_FILE`]: persisted UI switches (`enabled`, `password_auth`).
//!
//! OpenSSH on stock CorOS is version 6.7 (`docs/install.md`), so key-only mode passes
//! `PermitRootLogin=without-password` (`prohibit-password` was added in OpenSSH 7.0).

use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::exec::{Command, CommandError, CommandRunner, FileError, Files};

/// Persistent SSH state folder on partition 4.
pub const HOME: &str = "/media/p4/tetrad/ssh";
/// Persisted switch state (`{"enabled":false,"password_auth":false}`).
pub const SETTINGS_FILE: &str = "/media/p4/tetrad/ssh.json";
/// Canonical authorized keys on partition 4 (survives CorOS A/B updates).
pub const AUTHORIZED_KEYS_P4: &str = "/media/p4/tetrad/ssh/authorized_keys";
/// Root's OpenSSH authorized keys on the active root partition.
pub const ROOT_AUTHORIZED_KEYS: &str = "/root/.ssh/authorized_keys";
/// Root's `.ssh` directory on the active root partition.
pub const ROOT_SSH_DIR: &str = "/root/.ssh";
/// Salted SHA-512 crypt hash (`$6$...`) of the root SSH password on partition 4.
pub const ROOT_HASH_P4: &str = "/media/p4/tetrad/ssh/root.hash";
/// Local backup of the unit's original `root:` hash field from `/etc/shadow`.
pub const SHADOW_ORIG_P4: &str = "/media/p4/tetrad/ssh/shadow.orig";
/// System shadow password file on the active root partition.
pub const SHADOW_PATH: &str = "/etc/shadow";
/// Dedicated PID file for Tetrad-managed `sshd` so stop targets only our daemon.
pub const PID_FILE: &str = "/var/run/tetrad-sshd.pid";
/// Stock OpenSSH daemon path on CorOS.
pub const SSHD_BIN: &str = "/usr/sbin/sshd";
/// Stock `ssh-keygen` binary used to generate missing host keys once.
pub const SSH_KEYGEN_BIN: &str = "/usr/bin/ssh-keygen";

/// Minimum password length enforced on both host bootstrap and on-device keyboard.
pub const MIN_PASSWORD_LEN: usize = 8;
/// Maximum password length enforced on both host bootstrap and on-device keyboard.
pub const MAX_PASSWORD_LEN: usize = 64;
/// Bound on settings JSON and hash files read into memory.
const MAX_SMALL_FILE_BYTES: u64 = 4 * 1024;
/// Bound on `authorized_keys` and `/etc/shadow` reads.
const MAX_TEXT_FILE_BYTES: u64 = 64 * 1024;
/// Maximum number of authorized keys reported to the UI.
const MAX_KEYS: usize = 32;
/// Standard glibc SHA-512 crypt default round count.
const CRYPT_ROUNDS: usize = 5000;
/// OpenSSH crypt base64 alphabet (`./0-9A-Za-z`).
const CRYPT_B64: &[u8; 64] = b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Allowed OpenSSH key algorithm prefixes.
const ALLOWED_KEY_TYPES: &[&str] = &[
    "ssh-ed25519",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "ssh-rsa",
];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SshError {
    #[error("password must be {MIN_PASSWORD_LEN} to {MAX_PASSWORD_LEN} characters")]
    PasswordLength,
    #[error("password cannot contain control characters")]
    PasswordChars,
    #[error("invalid SSH public key: {0}")]
    InvalidPublicKey(&'static str),
    #[error("invalid password hash")]
    InvalidHash,
    #[error("invalid /etc/shadow: {0}")]
    InvalidShadow(&'static str),
    #[error("add an SSH key or set a password before enabling SSH")]
    NoCredentials,
    #[error("set a password before enabling password login")]
    NoPassword,
    #[error("file {0} exceeds size limit")]
    FileTooLarge(&'static str),
    #[error("command `{0}` failed: {1}")]
    CommandFailed(&'static str, String),
    #[error("kernel SSH filter update failed: {0}")]
    Firewall(String),
    #[error(transparent)]
    File(#[from] FileError),
    #[error(transparent)]
    Command(#[from] CommandError),
}

/// Controls the CorOS kernel `zenwall` IPv4 packet filter (C: CorOS 4.1.0 & 4.2.0).
///
/// CorOS boots with `zenwall` enabled, dropping TCP streams starting with `SSH-` (and on 4.2.0
/// reassembling the first 4 bytes of both inbound and outbound directions via `nf_conntrack`).
/// Passing `allowed = true` disables `zenwall`; passing `allowed = false` re-enables it.
pub trait SshFirewall {
    fn set_ssh_allowed(&mut self, allowed: bool) -> Result<(), String>;
}

/// No-op [`SshFirewall`] for host tests and platforms without `/dev/zendisplay`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopFirewall;

impl SshFirewall for NoopFirewall {
    fn set_ssh_allowed(&mut self, _allowed: bool) -> Result<(), String> {
        Ok(())
    }
}

/// Persisted SSH settings in [`SETTINGS_FILE`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub password_auth: bool,
}

/// Parsed metadata of one OpenSSH public key line (never carries private material).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKeyInfo {
    /// Algorithm name (e.g., `ssh-ed25519`).
    pub algorithm: String,
    /// OpenSSH SHA-256 fingerprint (`SHA256:...`).
    pub fingerprint: String,
    /// Optional trailing comment (e.g., `user@laptop`), sanitized to single line.
    pub comment: String,
    /// Canonical single-line entry (`<alg> <base64>[ <comment>]`).
    pub line: String,
}

/// Complete on-device SSH status reported back to the UI and support bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshState {
    pub config: SshConfig,
    pub running: bool,
    pub password_set: bool,
    pub keys: Vec<PublicKeyInfo>,
}

impl SshState {
    /// Whether at least one login method is configured and usable.
    pub fn has_usable_credentials(&self, password_auth: bool) -> bool {
        !self.keys.is_empty() || (self.password_set && password_auth)
    }
}

/// Validates a plaintext password against Tetrad's length and character rules.
pub fn validate_password(password: &str) -> Result<(), SshError> {
    let chars = password.chars().count();
    if !(MIN_PASSWORD_LEN..=MAX_PASSWORD_LEN).contains(&chars) {
        return Err(SshError::PasswordLength);
    }
    if password.chars().any(char::is_control) {
        return Err(SshError::PasswordChars);
    }
    Ok(())
}

/// Encodes 12 random bytes into 16 characters from the POSIX crypt salt alphabet.
pub fn encode_salt(random: &[u8; 12]) -> String {
    let mut out = String::with_capacity(16);
    for chunk in random.chunks_exact(3) {
        let v = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        for shift in [0, 6, 12, 18] {
            out.push(CRYPT_B64[((v >> shift) & 0x3f) as usize] as char);
        }
    }
    out
}

/// Computes a glibc-compatible SHA-512 crypt (`$6$<salt>$<digest>`) hash for `password`.
///
/// Uses the standard 5,000-round Ulrich Drepper SHA-512-crypt specification so `/etc/shadow`
/// accepts it directly on CorOS's glibc without spawning `passwd` or `chpasswd`.
pub fn hash_password(password: &str, random_salt: &[u8; 12]) -> Result<String, SshError> {
    validate_password(password)?;
    let salt = encode_salt(random_salt);
    Ok(sha512_crypt(password.as_bytes(), salt.as_bytes()))
}

/// Validates that `hash` is a well-formed `$6$` SHA-512 crypt string (single line, no `:` or
/// whitespace) before writing it into `/etc/shadow` or packing it into `update.bin`.
pub fn validate_password_hash(hash: &str) -> Result<String, SshError> {
    let trimmed = hash.trim();
    let Some(rest) = trimmed.strip_prefix("$6$") else {
        return Err(SshError::InvalidHash);
    };
    let (salt, digest) = rest.split_once('$').ok_or(SshError::InvalidHash)?;
    if !(1..=16).contains(&salt.len()) || digest.len() != 86 {
        return Err(SshError::InvalidHash);
    }
    if !salt.bytes().all(is_crypt_b64) || !digest.bytes().all(is_crypt_b64) {
        return Err(SshError::InvalidHash);
    }
    Ok(trimmed.to_owned())
}

fn is_crypt_b64(byte: u8) -> bool {
    CRYPT_B64.contains(&byte)
}

fn finish_sha512(ctx: Sha512) -> Zeroizing<[u8; 64]> {
    let digest: [u8; 64] = ctx.finalize().into();
    Zeroizing::new(digest)
}

/// Standard Ulrich Drepper SHA-512-crypt (5,000 rounds, glibc `$6$`).
fn sha512_crypt(password: &[u8], salt: &[u8]) -> String {
    let salt = &salt[..salt.len().min(16)];

    // Step 4-8: Digest B = SHA512(password || salt || password).
    let mut b_ctx = Sha512::new();
    b_ctx.update(password);
    b_ctx.update(salt);
    b_ctx.update(password);
    let b = finish_sha512(b_ctx);

    // Step 1-3, 9-12: Digest A.
    let mut a_ctx = Sha512::new();
    a_ctx.update(password);
    a_ctx.update(salt);
    let mut rem = password.len();
    while rem > 64 {
        a_ctx.update(b.as_slice());
        rem -= 64;
    }
    a_ctx.update(&b[..rem]);

    let mut cnt = password.len();
    while cnt > 0 {
        if cnt & 1 != 0 {
            a_ctx.update(b.as_slice());
        } else {
            a_ctx.update(password);
        }
        cnt >>= 1;
    }
    let mut a = finish_sha512(a_ctx);

    // Step 13-16: Digest DP and byte sequence P of length password.len().
    let mut dp_ctx = Sha512::new();
    for _ in 0..password.len() {
        dp_ctx.update(password);
    }
    let dp = finish_sha512(dp_ctx);
    let mut p = Zeroizing::new(Vec::with_capacity(password.len()));
    let mut rem = password.len();
    while rem > 64 {
        p.extend_from_slice(dp.as_slice());
        rem -= 64;
    }
    p.extend_from_slice(&dp[..rem]);

    // Step 17-20: Digest DS and byte sequence S of length salt.len().
    let mut ds_ctx = Sha512::new();
    for _ in 0..(16 + usize::from(a[0])) {
        ds_ctx.update(salt);
    }
    let ds = finish_sha512(ds_ctx);
    let s = &ds[..salt.len()];

    // Step 21: 5,000 rounds.
    for round in 0..CRYPT_ROUNDS {
        let mut c_ctx = Sha512::new();
        if round & 1 != 0 {
            c_ctx.update(p.as_slice());
        } else {
            c_ctx.update(a.as_slice());
        }
        if round % 3 != 0 {
            c_ctx.update(s);
        }
        if round % 7 != 0 {
            c_ctx.update(p.as_slice());
        }
        if round & 1 != 0 {
            c_ctx.update(a.as_slice());
        } else {
            c_ctx.update(p.as_slice());
        }
        a = finish_sha512(c_ctx);
    }

    // Step 22: Permuted base64 encoding (86 characters).
    let mut out = String::with_capacity(4 + salt.len() + 86);
    out.push_str("$6$");
    out.push_str(std::str::from_utf8(salt).expect("crypt salt is ASCII"));
    out.push('$');

    const GROUPS: [(usize, usize, usize); 21] = [
        (0, 21, 42),
        (22, 43, 1),
        (44, 2, 23),
        (3, 24, 45),
        (25, 46, 4),
        (47, 5, 26),
        (6, 27, 48),
        (28, 49, 7),
        (50, 8, 29),
        (9, 30, 51),
        (31, 52, 10),
        (53, 11, 32),
        (12, 33, 54),
        (34, 55, 13),
        (56, 14, 35),
        (15, 36, 57),
        (37, 58, 16),
        (59, 17, 38),
        (18, 39, 60),
        (40, 61, 19),
        (62, 20, 41),
    ];

    for (b2, b1, b0) in GROUPS {
        push_b64_24(&mut out, a[b2], a[b1], a[b0], 4);
    }
    push_b64_24(&mut out, 0, 0, a[63], 2);
    out
}

fn push_b64_24(out: &mut String, b2: u8, b1: u8, b0: u8, count: usize) {
    let mut w = (u32::from(b2) << 16) | (u32::from(b1) << 8) | u32::from(b0);
    for _ in 0..count {
        out.push(CRYPT_B64[(w & 0x3f) as usize] as char);
        w >>= 6;
    }
}

/// Validates a single OpenSSH public key line (no options prefix, no control chars) and returns
/// its algorithm, SHA-256 fingerprint, comment, and canonicalized line.
pub fn validate_public_key(raw: &str) -> Result<PublicKeyInfo, SshError> {
    let line = raw.trim();
    if line.is_empty() {
        return Err(SshError::InvalidPublicKey("empty line"));
    }
    if line.chars().any(char::is_control) {
        return Err(SshError::InvalidPublicKey("control character in key"));
    }
    let mut parts = line.splitn(3, [' ', '\t']);
    let alg = parts
        .next()
        .ok_or(SshError::InvalidPublicKey("missing algorithm"))?;
    if !ALLOWED_KEY_TYPES.contains(&alg) {
        return Err(SshError::InvalidPublicKey("unsupported key type"));
    }
    let key_b64 = parts
        .next()
        .map(str::trim_start)
        .filter(|s| !s.is_empty())
        .ok_or(SshError::InvalidPublicKey("missing key body"))?;
    // Reject extra fields inside key_b64 when comment had leading tabs/spaces.
    let (key_b64, comment) = match (key_b64.split_once([' ', '\t']), parts.next()) {
        (Some((k, rest)), Some(tail)) => (k, format!("{} {}", rest.trim(), tail.trim())),
        (Some((k, rest)), None) => (k, rest.trim().to_owned()),
        (None, Some(tail)) => (key_b64, tail.trim().to_owned()),
        (None, None) => (key_b64, String::new()),
    };
    if key_b64.len() > 8192 {
        return Err(SshError::InvalidPublicKey("key body too large"));
    }
    let blob = STANDARD
        .decode(key_b64)
        .map_err(|_| SshError::InvalidPublicKey("key body is not valid base64"))?;
    if blob.len() < 16 {
        return Err(SshError::InvalidPublicKey("key blob is too short"));
    }
    // Check that the SSH wire string prefix matches the declared algorithm.
    let alg_len = u32::from_be_bytes([blob[0], blob[1], blob[2], blob[3]]);
    let end = usize::try_from(alg_len)
        .ok()
        .and_then(|n| 4usize.checked_add(n))
        .ok_or(SshError::InvalidPublicKey("invalid key blob length"))?;
    let wire_alg = blob
        .get(4..end)
        .and_then(|bytes| std::str::from_utf8(bytes).ok());
    if wire_alg != Some(alg) {
        return Err(SshError::InvalidPublicKey(
            "key blob algorithm does not match line prefix",
        ));
    }
    let digest = Sha256::digest(&blob);
    let fingerprint = format!("SHA256:{}", STANDARD_NO_PAD.encode(digest));
    let comment: String = comment.chars().take(64).collect();
    let canonical = if comment.is_empty() {
        format!("{alg} {key_b64}")
    } else {
        format!("{alg} {key_b64} {comment}")
    };
    Ok(PublicKeyInfo {
        algorithm: alg.to_owned(),
        fingerprint,
        comment,
        line: canonical,
    })
}

/// Parses valid OpenSSH public key lines from an `authorized_keys` file, skipping blank lines,
/// comments and duplicates, up to 32 keys.
pub fn parse_authorized_keys(bytes: &[u8]) -> Vec<PublicKeyInfo> {
    let text = String::from_utf8_lossy(bytes);
    let mut keys = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Ok(info) = validate_public_key(trimmed)
            && !keys
                .iter()
                .any(|existing: &PublicKeyInfo| existing.fingerprint == info.fingerprint)
        {
            keys.push(info);
            if keys.len() >= MAX_KEYS {
                break;
            }
        }
    }
    keys
}

/// Rewrites only the password hash (field 2) of the `root:` line in `/etc/shadow`, preserving
/// every other field and every other line unchanged. Returns `(new_shadow_bytes, old_root_hash)`.
pub fn rewrite_shadow_root(
    shadow: &[u8],
    new_hash: &str,
) -> Result<(Vec<u8>, Option<String>), SshError> {
    if new_hash.contains(':') || new_hash.chars().any(char::is_control) {
        return Err(SshError::InvalidHash);
    }
    let text = std::str::from_utf8(shadow).map_err(|_| SshError::InvalidShadow("not UTF-8"))?;
    let mut out = String::with_capacity(text.len() + new_hash.len() + 16);
    let mut found = false;
    let mut previous = None;
    for raw_line in text.split_inclusive('\n') {
        let (line, nl) = match raw_line.strip_suffix('\n') {
            Some(stripped) => (stripped, "\n"),
            None => (raw_line, ""),
        };
        if let Some(rest) = line.strip_prefix("root:") {
            let (old_hash, tail) = rest
                .split_once(':')
                .ok_or(SshError::InvalidShadow("malformed root entry"))?;
            if found {
                return Err(SshError::InvalidShadow("duplicate root entry"));
            }
            found = true;
            previous = Some(old_hash.to_owned());
            out.push_str("root:");
            out.push_str(new_hash);
            out.push(':');
            out.push_str(tail);
            out.push_str(nl);
        } else {
            out.push_str(raw_line);
        }
    }
    if !found {
        return Err(SshError::InvalidShadow("no root entry"));
    }
    Ok((out.into_bytes(), previous))
}

fn read_bounded_checked(
    files: &mut impl Files,
    path: &'static str,
    limit: u64,
) -> Result<Option<Vec<u8>>, SshError> {
    let Some(bytes) = files.read_bounded(Path::new(path), limit)? else {
        return Ok(None);
    };
    if bytes.len() as u64 > limit {
        return Err(SshError::FileTooLarge(path));
    }
    Ok(Some(bytes))
}

/// Reads the persisted [`SshConfig`] from [`SETTINGS_FILE`]. Missing or invalid file gives default
/// (`enabled: false, password_auth: false`).
pub fn read_config(files: &mut impl Files) -> Result<SshConfig, SshError> {
    let Some(bytes) = read_bounded_checked(files, SETTINGS_FILE, MAX_SMALL_FILE_BYTES)? else {
        return Ok(SshConfig::default());
    };
    Ok(serde_json::from_slice(&bytes).unwrap_or_default())
}

/// Persists [`SshConfig`] atomically to [`SETTINGS_FILE`].
pub fn write_config(files: &mut impl Files, config: SshConfig) -> Result<(), SshError> {
    let path = Path::new(SETTINGS_FILE);
    if let Some(parent) = path.parent() {
        files.create_dirs(parent)?;
    }
    let bytes = serde_json::to_vec(&config).expect("SshConfig always serializes");
    files.write_atomic(path, &bytes)?;
    Ok(())
}

/// Reads the current SSH credentials, settings, and running state.
pub fn load_state(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
) -> Result<SshState, SshError> {
    let config = read_config(files)?;
    let mut keys = Vec::new();
    for path in [AUTHORIZED_KEYS_P4, ROOT_AUTHORIZED_KEYS] {
        if let Some(bytes) = read_bounded_checked(files, path, MAX_TEXT_FILE_BYTES)? {
            for key in parse_authorized_keys(&bytes) {
                if !keys
                    .iter()
                    .any(|existing: &PublicKeyInfo| existing.fingerprint == key.fingerprint)
                    && keys.len() < MAX_KEYS
                {
                    keys.push(key);
                }
            }
        }
    }
    let password_set = read_bounded_checked(files, ROOT_HASH_P4, MAX_SMALL_FILE_BYTES)?
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .is_some_and(|text| validate_password_hash(&text).is_ok());
    let running = is_running(files, runner)?;
    Ok(SshState {
        config,
        running,
        password_set,
        keys,
    })
}

/// Checks whether the Tetrad-managed `sshd` PID is alive and still refers to `sshd`.
fn is_running(files: &mut impl Files, runner: &mut impl CommandRunner) -> Result<bool, SshError> {
    let Some(pid) = read_pid(files)? else {
        return Ok(false);
    };
    if !pid_is_sshd(files, pid)? {
        return Ok(false);
    }
    let check = runner.run(&Command::new("kill", ["-0", &pid.to_string()]))?;
    Ok(check.status.success())
}

fn read_pid(files: &mut impl Files) -> Result<Option<u32>, SshError> {
    let Some(bytes) = read_bounded_checked(files, PID_FILE, 64)? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.trim().parse::<u32>().ok().filter(|&pid| pid > 1))
}

fn pid_is_sshd(files: &mut impl Files, pid: u32) -> Result<bool, SshError> {
    let comm_path = format!("/proc/{pid}/comm");
    let Some(bytes) = files.read_bounded(Path::new(&comm_path), 64)? else {
        return Ok(false);
    };
    Ok(String::from_utf8_lossy(&bytes).trim() == "sshd")
}

fn stop_daemon(files: &mut impl Files, runner: &mut impl CommandRunner) -> Result<(), SshError> {
    stop_daemon_with_sleep(files, runner, std::thread::sleep)
}

fn stop_daemon_with_sleep(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
    mut sleep: impl FnMut(std::time::Duration),
) -> Result<(), SshError> {
    let Some(pid) = read_pid(files)? else {
        return Ok(());
    };
    if pid_is_sshd(files, pid)? {
        let pid_str = pid.to_string();
        let _ = runner.run(&Command::new("kill", [pid_str.as_str()]))?;
        // Wait briefly for the exiting sshd to release port 22 and clean up its PidFile
        // before a restart binds port 22 or writes a new PidFile.
        for _ in 0..20 {
            let alive = runner.run(&Command::new("kill", ["-0", pid_str.as_str()]))?;
            if !alive.status.success() {
                break;
            }
            sleep(std::time::Duration::from_millis(50));
        }
    }
    files.remove(Path::new(PID_FILE))?;
    Ok(())
}

fn ensure_ssh_home(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
) -> Result<(), SshError> {
    files.create_dirs(Path::new(HOME))?;
    run_checked(runner, "chmod", &Command::new("chmod", ["700", HOME]))
}

fn run_checked(
    runner: &mut impl CommandRunner,
    label: &'static str,
    cmd: &Command,
) -> Result<(), SshError> {
    let output = runner.run(cmd)?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let detail = if detail.is_empty() {
        format!("{:?}", output.status)
    } else {
        detail
    };
    Err(SshError::CommandFailed(label, detail))
}

/// Merges canonical keys from [`AUTHORIZED_KEYS_P4`] into [`ROOT_AUTHORIZED_KEYS`] without losing
/// existing keys on the root partition, and sets strict OpenSSH permissions (`0700`/`0600`).
fn sync_authorized_keys(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
) -> Result<(), SshError> {
    let Some(p4_bytes) = read_bounded_checked(files, AUTHORIZED_KEYS_P4, MAX_TEXT_FILE_BYTES)?
    else {
        return Ok(());
    };
    let p4_keys = parse_authorized_keys(&p4_bytes);
    if p4_keys.is_empty() {
        return Ok(());
    }
    let mut merged = match read_bounded_checked(files, ROOT_AUTHORIZED_KEYS, MAX_TEXT_FILE_BYTES)? {
        Some(existing) => String::from_utf8_lossy(&existing).into_owned(),
        None => String::new(),
    };
    if !merged.is_empty() && !merged.ends_with('\n') {
        merged.push('\n');
    }
    let mut added = false;
    for key in p4_keys {
        if !merged.lines().any(|line| line.trim() == key.line) {
            merged.push_str(&key.line);
            merged.push('\n');
            added = true;
        }
    }
    files.create_dirs(Path::new(ROOT_SSH_DIR))?;
    if added || files.size(Path::new(ROOT_AUTHORIZED_KEYS))?.is_none() {
        files.write_atomic_mode(Path::new(ROOT_AUTHORIZED_KEYS), merged.as_bytes(), 0o600)?;
    }
    run_checked(
        runner,
        "chmod",
        &Command::new("chmod", ["700", ROOT_SSH_DIR]),
    )?;
    run_checked(
        runner,
        "chmod",
        &Command::new("chmod", ["600", ROOT_AUTHORIZED_KEYS]),
    )?;
    Ok(())
}

/// Applies the stored `$6$` password hash from [`ROOT_HASH_P4`] to `/etc/shadow`, backing up the
/// unit's original `root:` hash field locally on first write.
fn apply_shadow_password(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
) -> Result<(), SshError> {
    let hash_bytes = read_bounded_checked(files, ROOT_HASH_P4, MAX_SMALL_FILE_BYTES)?
        .ok_or(SshError::NoPassword)?;
    let hash_text = String::from_utf8(hash_bytes).map_err(|_| SshError::InvalidHash)?;
    let hash = validate_password_hash(&hash_text)?;
    let shadow = read_bounded_checked(files, SHADOW_PATH, MAX_TEXT_FILE_BYTES)?
        .ok_or(SshError::InvalidShadow("missing /etc/shadow"))?;
    let (updated, previous) = rewrite_shadow_root(&shadow, &hash)?;
    if files.size(Path::new(SHADOW_ORIG_P4))?.is_none()
        && let Some(prev) = previous
        && prev != hash
    {
        ensure_ssh_home(files, runner)?;
        files.write_atomic_mode(Path::new(SHADOW_ORIG_P4), prev.as_bytes(), 0o600)?;
    }
    files.write_atomic_mode(Path::new(SHADOW_PATH), &updated, 0o600)?;
    Ok(())
}

/// Restores the unit's original `root:` hash from [`SHADOW_ORIG_P4`] when the user clears the
/// SSH password. If [`SHADOW_ORIG_P4`] does not exist, `/etc/shadow` is only locked (`!`) when its
/// current `root:` hash matches `previous_hash` (meaning Tetrad previously wrote it), so clearing a
/// staged password that was never applied never clobbers a pre-existing root password.
fn restore_shadow_password(
    files: &mut impl Files,
    previous_hash: Option<&str>,
) -> Result<(), SshError> {
    let Some(shadow) = read_bounded_checked(files, SHADOW_PATH, MAX_TEXT_FILE_BYTES)? else {
        return Ok(());
    };
    let orig = read_bounded_checked(files, SHADOW_ORIG_P4, MAX_SMALL_FILE_BYTES)?;
    let restore_hash = match orig {
        Some(bytes) => String::from_utf8(bytes)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty() && !s.contains(':'))
            .unwrap_or_else(|| "!".to_owned()),
        None => {
            // Only lock `/etc/shadow` if its current `root:` hash matches what Tetrad staged.
            let (_, current_root) = rewrite_shadow_root(&shadow, "!")?;
            if previous_hash.is_some() && current_root.as_deref() == previous_hash {
                "!".to_owned()
            } else {
                return Ok(());
            }
        }
    };
    let (updated, _) = rewrite_shadow_root(&shadow, &restore_hash)?;
    files.write_atomic_mode(Path::new(SHADOW_PATH), &updated, 0o600)?;
    files.remove(Path::new(SHADOW_ORIG_P4))?;
    files.sync()?;
    Ok(())
}

/// Builds the explicit OpenSSH 6.7 daemon arguments for `password_auth`.
///
/// Uses `-f /dev/null` so custom settings in `/etc/ssh/sshd_config` (such as an existing
/// non-default `Port`) are never inherited alongside port 22.
pub fn sshd_args(password_auth: bool) -> Vec<String> {
    let (pw_opt, root_opt) = if password_auth {
        ("PasswordAuthentication=yes", "PermitRootLogin=yes")
    } else {
        // OpenSSH 6.7 uses `without-password` (`prohibit-password` was added in OpenSSH 7.0).
        (
            "PasswordAuthentication=no",
            "PermitRootLogin=without-password",
        )
    };
    vec![
        "-f".into(),
        "/dev/null".into(),
        "-o".into(),
        "Port=22".into(),
        "-o".into(),
        format!("PidFile={PID_FILE}"),
        "-o".into(),
        "HostKey=/etc/ssh/ssh_host_ed25519_key".into(),
        "-o".into(),
        "HostKey=/etc/ssh/ssh_host_rsa_key".into(),
        "-o".into(),
        "PubkeyAuthentication=yes".into(),
        "-o".into(),
        format!("AuthorizedKeysFile={ROOT_AUTHORIZED_KEYS}"),
        "-o".into(),
        "UseDNS=no".into(),
        "-o".into(),
        pw_opt.into(),
        "-o".into(),
        root_opt.into(),
    ]
}

/// Loads persisted SSH state at boot/reload and aligns both `sshd` and the kernel `zenwall`
/// packet filter with the saved `enabled` switch.
pub fn load_and_reconcile(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
    firewall: &mut impl SshFirewall,
) -> Result<SshState, SshError> {
    let state = load_state(files, runner)?;
    if state.config.enabled && !state.running {
        return apply(files, runner, firewall, state.config);
    }
    firewall
        .set_ssh_allowed(state.config.enabled)
        .map_err(SshError::Firewall)?;
    Ok(state)
}

/// Applies `config`, starting or stopping `sshd`, updating the kernel `zenwall` filter to match
/// `config.enabled`, and persisting [`SETTINGS_FILE`].
pub fn apply(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
    firewall: &mut impl SshFirewall,
    mut config: SshConfig,
) -> Result<SshState, SshError> {
    let current = load_state(files, runner)?;
    if !current.password_set {
        if config.enabled && config.password_auth {
            return Err(SshError::NoPassword);
        }
        // Disabling SSH must never be blocked by a stale `password_auth: true` when no hash exists.
        config.password_auth = false;
    }
    if config.enabled && !current.has_usable_credentials(config.password_auth) {
        return Err(SshError::NoCredentials);
    }

    stop_daemon(files, runner)?;

    if config.enabled {
        let start_result = (|| -> Result<(), SshError> {
            sync_authorized_keys(files, runner)?;
            if config.password_auth {
                apply_shadow_password(files, runner)?;
            }
            // Generate host keys once if missing on a fresh rootfs; `ssh-keygen -A` is a no-op when
            // host keys already exist.
            run_checked(runner, "ssh-keygen", &Command::new(SSH_KEYGEN_BIN, ["-A"]))?;
            // Open the kernel `zenwall` filter right before launching `sshd` so a filter error
            // never spawns a daemon, and roll back to closed if `sshd` fails to start.
            firewall.set_ssh_allowed(true).map_err(SshError::Firewall)?;
            run_checked(
                runner,
                "sshd",
                &Command::new(SSHD_BIN, sshd_args(config.password_auth)),
            )?;
            Ok(())
        })();
        if let Err(err) = start_result {
            let _ = firewall.set_ssh_allowed(false);
            return Err(err);
        }
        if let Err(err) = write_config(files, config) {
            let _ = stop_daemon(files, runner);
            let _ = firewall.set_ssh_allowed(false);
            return Err(err);
        }
    } else {
        // Persist `enabled: false` before toggling the kernel filter so a filter error cannot
        // leave `ssh.json` claiming SSH is enabled after `sshd` has already stopped; still
        // re-enable the filter if saving fails so the unit fails closed.
        let save = write_config(files, config);
        let filter = firewall.set_ssh_allowed(false).map_err(SshError::Firewall);
        save?;
        filter?;
    }

    let mut next = load_state(files, runner)?;
    next.config = config;
    // OpenSSH daemonizes and writes `PidFile` in the forked child a few ms after the parent exits,
    // so reflect the just-applied state directly rather than racing `PidFile` creation.
    next.running = config.enabled;
    Ok(next)
}

/// Hashes `password` with `random_salt`, persists the `$6$` hash on `p4`, enables `password_auth`,
/// and reloads `sshd` if SSH is currently enabled.
pub fn set_password(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
    firewall: &mut impl SshFirewall,
    password: &str,
    random_salt: &[u8; 12],
) -> Result<SshState, SshError> {
    let hash = hash_password(password, random_salt)?;
    ensure_ssh_home(files, runner)?;
    files.write_atomic_mode(
        Path::new(ROOT_HASH_P4),
        format!("{hash}\n").as_bytes(),
        0o600,
    )?;
    let mut config = read_config(files)?;
    config.password_auth = true;
    apply(files, runner, firewall, config)
}

/// Removes the stored password hash, restores `/etc/shadow`, turns off `password_auth`, and
/// restarts or stops `sshd` (stopping it if no SSH keys remain).
pub fn clear_password(
    files: &mut impl Files,
    runner: &mut impl CommandRunner,
    firewall: &mut impl SshFirewall,
) -> Result<SshState, SshError> {
    let previous_hash = read_bounded_checked(files, ROOT_HASH_P4, MAX_SMALL_FILE_BYTES)?
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| validate_password_hash(&text).ok());
    files.remove(Path::new(ROOT_HASH_P4))?;
    restore_shadow_password(files, previous_hash.as_deref())?;
    let current = load_state(files, runner)?;
    let mut config = current.config;
    config.password_auth = false;
    if config.enabled && current.keys.is_empty() {
        config.enabled = false;
    }
    // Persist the cleared `password_auth` before restarting `sshd` so `ssh.json` never keeps
    // `password_auth: true` after `root.hash` is gone if `sshd` fails to start.
    write_config(files, config)?;
    apply(files, runner, firewall, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::Output;
    use crate::fake::{MemFiles, ScriptedRunner};

    /// Official Ulrich Drepper SHA-512-crypt reference vector (glibc `crypt(3)`).
    #[test]
    fn sha512_crypt_matches_glibc_reference_vector() {
        assert_eq!(
            sha512_crypt(b"Hello world!", b"saltstring"),
            "$6$saltstring$svn8UoSVapNtMuq1ukKS4tPQd8iKwSMHWjl/O817G3uBnIFNjnQJuesI68u4OTLiBFdcbYEdFCoEOfaS35inz1"
        );
        let hashed = hash_password("correct horse", &[7; 12]).unwrap();
        assert!(validate_password_hash(&hashed).is_ok());
        assert_eq!(validate_password("short"), Err(SshError::PasswordLength));
        assert_eq!(
            validate_password("has\nnewline"),
            Err(SshError::PasswordChars)
        );
    }

    /// Valid OpenSSH ed25519 key parses with a standard SHA-256 fingerprint; bad keys are refused.
    #[test]
    fn public_key_validation_and_fingerprint() {
        // Minimal valid ed25519 wire blob: length 11 + "ssh-ed25519" + length 32 + 32 zero bytes.
        let mut blob = Vec::new();
        blob.extend_from_slice(&11u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32u32.to_be_bytes());
        blob.extend_from_slice(&[0x42; 32]);
        let line = format!("ssh-ed25519 {} user@laptop", STANDARD.encode(&blob));
        let info = validate_public_key(&line).unwrap();
        assert_eq!(info.algorithm, "ssh-ed25519");
        assert_eq!(info.comment, "user@laptop");
        assert!(info.fingerprint.starts_with("SHA256:"));

        assert!(validate_public_key("command=\"/bin/sh\" ssh-ed25519 AAAA").is_err());
        assert!(validate_public_key("ssh-ed25519 not-base64!").is_err());
        assert!(validate_public_key("ssh-ed25519 AAAA\ninjected").is_err());

        // Malformed wire length near u32::MAX must not overflow on 32-bit targets.
        let mut overflow_blob = Vec::new();
        overflow_blob.extend_from_slice(&u32::MAX.to_be_bytes());
        overflow_blob.extend_from_slice(&[0x00; 16]);
        let bad_line = format!("ssh-ed25519 {}", STANDARD.encode(&overflow_blob));
        assert!(validate_public_key(&bad_line).is_err());
    }

    #[test]
    fn shadow_rewrite_touches_only_root_hash_field() {
        let shadow = b"root:!:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n";
        let (updated, prev) = rewrite_shadow_root(shadow, "$6$salt$hash").unwrap();
        assert_eq!(prev.as_deref(), Some("!"));
        assert_eq!(
            String::from_utf8(updated).unwrap(),
            "root:$6$salt$hash:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n"
        );
    }

    #[derive(Default)]
    struct RecordingFirewall {
        calls: Vec<bool>,
        fail_next: Option<String>,
    }

    impl SshFirewall for RecordingFirewall {
        fn set_ssh_allowed(&mut self, allowed: bool) -> Result<(), String> {
            self.calls.push(allowed);
            if let Some(error) = self.fail_next.take() {
                return Err(error);
            }
            Ok(())
        }
    }

    #[test]
    fn password_lifecycle_and_sshd_start_stop() {
        let mut files = MemFiles::default();
        files.put(
            SHADOW_PATH,
            "root:!:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n",
        );
        let mut runner = ScriptedRunner::default();
        let mut firewall = RecordingFirewall::default();

        // Cannot enable SSH with no credentials (must not touch firewall).
        assert_eq!(
            apply(
                &mut files,
                &mut runner,
                &mut firewall,
                SshConfig {
                    enabled: true,
                    password_auth: false,
                },
            ),
            Err(SshError::NoCredentials)
        );
        assert!(firewall.calls.is_empty());

        // Set a password (SSH stays off, hash stored on p4, password_auth turns on, zenwall stays on).
        runner.expect_ok("chmod 700 /media/p4/tetrad/ssh");
        let state = set_password(
            &mut files,
            &mut runner,
            &mut firewall,
            "my-strong-pw",
            &[3; 12],
        )
        .unwrap();
        assert!(state.password_set);
        assert!(state.config.password_auth);
        assert!(!state.config.enabled);
        assert!(!state.running);
        assert_eq!(firewall.calls, vec![false]);

        // Enable SSH with password login: backs up shadow.orig, updates /etc/shadow, opens zenwall, starts sshd.
        runner.expect_ok("chmod 700 /media/p4/tetrad/ssh");
        runner.expect_ok("/usr/bin/ssh-keygen -A");
        runner.expect_ok(
            "/usr/sbin/sshd -f /dev/null -o Port=22 -o PidFile=/var/run/tetrad-sshd.pid \
             -o HostKey=/etc/ssh/ssh_host_ed25519_key -o HostKey=/etc/ssh/ssh_host_rsa_key \
             -o PubkeyAuthentication=yes -o AuthorizedKeysFile=/root/.ssh/authorized_keys \
             -o UseDNS=no -o PasswordAuthentication=yes -o PermitRootLogin=yes",
        );
        let state = apply(
            &mut files,
            &mut runner,
            &mut firewall,
            SshConfig {
                enabled: true,
                password_auth: true,
            },
        )
        .unwrap();
        assert!(state.config.enabled);
        assert_eq!(firewall.calls, vec![false, true]);
        assert_eq!(files.get(SHADOW_ORIG_P4).unwrap(), b"!");
        let shadow = String::from_utf8(files.get(SHADOW_PATH).unwrap()).unwrap();
        assert!(shadow.starts_with("root:$6$"));

        // Clear password with no keys: restores shadow, turns off SSH and password_auth, waits for
        // sshd exit after verifying /proc/<pid>/comm, and re-enables zenwall.
        files.put(PID_FILE, "4321\n");
        files.put("/proc/4321/comm", "sshd\n");
        runner.expect("kill -0 4321", Ok(Output::code(0)));
        runner.expect("kill -0 4321", Ok(Output::code(0)));
        runner.expect_ok("kill 4321");
        runner.expect("kill -0 4321", Ok(Output::code(1)));
        let state = clear_password(&mut files, &mut runner, &mut firewall).unwrap();
        assert!(!state.password_set);
        assert!(!state.config.password_auth);
        assert!(!state.config.enabled);
        assert_eq!(firewall.calls, vec![false, true, false]);
        assert_eq!(
            String::from_utf8(files.get(SHADOW_PATH).unwrap()).unwrap(),
            "root:!:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n"
        );
        assert!(runner.is_done());
    }

    #[test]
    fn clear_password_while_ssh_off_preserves_preexisting_shadow_and_ignores_recycled_pid() {
        let mut files = MemFiles::default();
        let original_shadow =
            "root:$6$existing$preservedhash:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n";
        files.put(SHADOW_PATH, original_shadow);
        // Stale PID file pointing at a recycled non-sshd process must not be killed.
        files.put(PID_FILE, "9999\n");
        files.put("/proc/9999/comm", "unrelated\n");
        let mut runner = ScriptedRunner::default();
        let mut firewall = RecordingFirewall::default();

        runner.expect_ok("chmod 700 /media/p4/tetrad/ssh");
        let state = set_password(
            &mut files,
            &mut runner,
            &mut firewall,
            "staged-only-pw",
            &[9; 12],
        )
        .unwrap();
        assert!(state.password_set);
        assert!(!state.config.enabled);
        assert!(!state.running);
        assert!(files.get(PID_FILE).is_none());

        // Clearing password before SSH was ever enabled must leave /etc/shadow untouched.
        let state = clear_password(&mut files, &mut runner, &mut firewall).unwrap();
        assert!(!state.password_set);
        assert!(!state.config.password_auth);
        assert_eq!(
            String::from_utf8(files.get(SHADOW_PATH).unwrap()).unwrap(),
            original_shadow
        );

        // Stale `password_auth: true` with no stored hash must never block disabling SSH.
        write_config(
            &mut files,
            SshConfig {
                enabled: true,
                password_auth: true,
            },
        )
        .unwrap();
        let disabled = apply(
            &mut files,
            &mut runner,
            &mut firewall,
            SshConfig {
                enabled: false,
                password_auth: true,
            },
        )
        .unwrap();
        assert!(!disabled.config.enabled);
        assert!(!disabled.config.password_auth);
        assert_eq!(firewall.calls, vec![false, false, false]);
        assert!(runner.is_done());
    }

    #[test]
    fn firewall_fails_closed_on_sshd_error_and_reconciles_on_load() {
        let mut files = MemFiles::default();
        let mut blob = Vec::new();
        blob.extend_from_slice(&11u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32u32.to_be_bytes());
        blob.extend_from_slice(&[0x11; 32]);
        let key = format!("ssh-ed25519 {} user@host\n", STANDARD.encode(&blob));
        files.put(ROOT_AUTHORIZED_KEYS, key);

        let mut runner = ScriptedRunner::default();
        let mut firewall = RecordingFirewall::default();

        // Boot with SSH disabled keeps zenwall enabled.
        let state = load_and_reconcile(&mut files, &mut runner, &mut firewall).unwrap();
        assert!(!state.config.enabled);
        assert_eq!(firewall.calls, vec![false]);

        // If the firewall ioctl fails while enabling SSH, sshd is never launched.
        firewall.calls.clear();
        firewall.fail_next = Some("ioctl denied".into());
        runner.expect_ok("/usr/bin/ssh-keygen -A");
        assert!(matches!(
            apply(
                &mut files,
                &mut runner,
                &mut firewall,
                SshConfig {
                    enabled: true,
                    password_auth: false,
                },
            ),
            Err(SshError::Firewall(_))
        ));
        assert_eq!(firewall.calls, vec![true, false]);
        assert!(runner.is_done());

        // If sshd fails to start after opening zenwall, zenwall is closed again.
        firewall.calls.clear();
        runner.expect_ok("/usr/bin/ssh-keygen -A");
        runner.expect(
            "/usr/sbin/sshd -f /dev/null -o Port=22 -o PidFile=/var/run/tetrad-sshd.pid \
             -o HostKey=/etc/ssh/ssh_host_ed25519_key -o HostKey=/etc/ssh/ssh_host_rsa_key \
             -o PubkeyAuthentication=yes -o AuthorizedKeysFile=/root/.ssh/authorized_keys \
             -o UseDNS=no -o PasswordAuthentication=no -o PermitRootLogin=without-password",
            Ok(Output::code(1)),
        );
        assert!(matches!(
            apply(
                &mut files,
                &mut runner,
                &mut firewall,
                SshConfig {
                    enabled: true,
                    password_auth: false,
                },
            ),
            Err(SshError::CommandFailed("sshd", _))
        ));
        assert_eq!(firewall.calls, vec![true, false]);
        assert!(runner.is_done());

        // Reload while sshd is already running with enabled=true still ensures zenwall is open.
        firewall.calls.clear();
        write_config(
            &mut files,
            SshConfig {
                enabled: true,
                password_auth: false,
            },
        )
        .unwrap();
        files.put(PID_FILE, "5555\n");
        files.put("/proc/5555/comm", "sshd\n");
        runner.expect("kill -0 5555", Ok(Output::code(0)));
        let state = load_and_reconcile(&mut files, &mut runner, &mut firewall).unwrap();
        assert!(state.config.enabled);
        assert!(state.running);
        assert_eq!(firewall.calls, vec![true]);
        assert!(runner.is_done());
    }
}
