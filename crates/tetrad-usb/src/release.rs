//! GitHub release resolution and signed download for Stable and Nightly channels.
//!
//! All remote releases are strictly Ed25519-verified against [`TRUSTED_KEY`] (and SHA-256 +
//! ARMv7 ELF checked) before returning a [`VerifiedRelease`]. Uses the injected [`HttpClient`]
//! trait so tests run offline with synthetic responses; [`HostCurl`] adapts system `curl` on
//! Linux, macOS and Windows with zero extra dependencies.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tetrad_services::http::{HttpClient, HttpError, HttpRequest, HttpResponse, Method, Route};
use tetrad_services::updater::tetrad::{
    Channel, FILES, MANIFEST, MAX_BINARY_BYTES, Manifest, NIGHTLY_TAG, REPOSITORY, SIGNATURE,
    TRUSTED_KEY, TetradUpdateError, asset_name, is_nightly,
};

use crate::bootstrap::{
    BootstrapError, MAX_MANIFEST_BYTES, MAX_SCRIPT_BYTES, VerifiedRelease, hex_lower,
    is_arm32_linux_elf,
};

const RELEASES_PER_PAGE: u8 = 30;
const MAX_RELEASES_BYTES: usize = 4 << 20;
const MAX_SIGNATURE_BYTES: usize = 1 << 10;
const API_TIMEOUT: Duration = Duration::from_secs(30);
const FILE_TIMEOUT: Duration = Duration::from_secs(600);

/// Metadata of a signed GitHub release (manifest already Ed25519-verified against [`TRUSTED_KEY`]).
#[derive(Debug, Clone)]
pub struct ReleaseSummary {
    pub tag: String,
    pub version: String,
    pub channel: Channel,
    /// `true` when the stable channel fell back to a `v*` pre-release (e.g. `0.1.0-alpha.N`)
    /// because no plain stable release exists yet.
    pub is_prerelease: bool,
    pub total_bytes: u64,
    pub manifest: Manifest,
    pub manifest_bytes: Vec<u8>,
    pub signature_bytes: Vec<u8>,
}

/// JSON-serializable summary for the GUI.
#[derive(Debug, Clone, Serialize)]
pub struct ReleaseInfoJson {
    pub tag: String,
    pub version: String,
    pub channel: String,
    pub is_prerelease: bool,
    pub total_bytes: u64,
}

impl From<&ReleaseSummary> for ReleaseInfoJson {
    fn from(s: &ReleaseSummary) -> Self {
        Self {
            tag: s.tag.clone(),
            version: s.version.clone(),
            channel: s.channel.name().to_owned(),
            is_prerelease: s.is_prerelease,
            total_bytes: s.total_bytes,
        }
    }
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
}

impl GitHubRelease {
    fn installable(&self) -> bool {
        !self.draft && self.assets.iter().any(|a| a.name == MANIFEST)
    }
}

fn asset_url(tag: &str, name: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}")
}

fn get_bounded(
    http: &mut impl HttpClient,
    url: String,
    timeout: Duration,
    max: usize,
) -> Result<Vec<u8>, BootstrapError> {
    let req = HttpRequest::new(Method::Get, url.as_str(), Route::Product, timeout)
        .header("User-Agent", "Tetrad-USB")
        .header("Accept", "application/vnd.github+json")
        .follow_redirects();
    match http.send(&req) {
        Err(error) => Err(TetradUpdateError::Http { url, error }.into()),
        Ok(resp) if !resp.is_success() => Err(TetradUpdateError::Status {
            url,
            status: resp.status,
        }
        .into()),
        Ok(resp) if resp.body.len() > max => Err(TetradUpdateError::TooLarge { url, max }.into()),
        Ok(resp) => Ok(resp.body),
    }
}

/// Picks the newest installable stable release from GitHub. Prefers plain stable (`vX.Y.Z`);
/// falls back to the newest non-nightly `vX.Y.Z-alpha/beta/rc` pre-release when no plain stable
/// release exists yet.
fn pick_stable(releases: &[GitHubRelease]) -> Option<(String, Version, bool)> {
    let candidates: Vec<(String, Version)> = releases
        .iter()
        .filter(|r| r.installable())
        .filter_map(|r| {
            let v = r.tag_name.strip_prefix('v')?.parse::<Version>().ok()?;
            (!is_nightly(&v)).then(|| (r.tag_name.clone(), v))
        })
        .collect();

    if let Some((tag, ver)) = candidates
        .iter()
        .filter(|(_, v)| v.pre.is_empty())
        .max_by(|a, b| a.1.cmp_precedence(&b.1))
    {
        return Some((tag.clone(), ver.clone(), false));
    }

    candidates
        .into_iter()
        .max_by(|a, b| a.1.cmp_precedence(&b.1))
        .map(|(tag, ver)| (tag, ver, true))
}

fn has_nightly(releases: &[GitHubRelease]) -> bool {
    releases
        .iter()
        .any(|r| r.installable() && r.tag_name == NIGHTLY_TAG)
}

/// Queries GitHub Releases and verifies the Ed25519 manifest signature for `channel` against
/// [`TRUSTED_KEY`].
pub fn fetch_release_summary(
    http: &mut impl HttpClient,
    channel: Channel,
) -> Result<ReleaseSummary, BootstrapError> {
    fetch_release_summary_with_key(http, TRUSTED_KEY, channel)
}

/// Queries GitHub Releases and verifies the Ed25519 manifest signature against `public_key`.
pub fn fetch_release_summary_with_key(
    http: &mut impl HttpClient,
    public_key: &str,
    channel: Channel,
) -> Result<ReleaseSummary, BootstrapError> {
    let list_url =
        format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page={RELEASES_PER_PAGE}");
    let list_bytes = get_bounded(http, list_url, API_TIMEOUT, MAX_RELEASES_BYTES)?;
    let releases: Vec<GitHubRelease> = serde_json::from_slice(&list_bytes)
        .map_err(|e| TetradUpdateError::Releases(e.to_string()))?;

    let (tag, expected_version, is_prerelease) = match channel {
        Channel::Stable => {
            let (tag, ver, pre) =
                pick_stable(&releases).ok_or(BootstrapError::NoRelease("stable"))?;
            (tag, Some(ver), pre)
        }
        Channel::Nightly => {
            if !has_nightly(&releases) {
                return Err(BootstrapError::NoRelease("nightly"));
            }
            (NIGHTLY_TAG.to_owned(), None, true)
        }
    };

    let manifest_bytes = get_bounded(
        http,
        asset_url(&tag, MANIFEST),
        API_TIMEOUT,
        MAX_MANIFEST_BYTES as usize,
    )?;
    let signature_bytes = get_bounded(
        http,
        asset_url(&tag, SIGNATURE),
        API_TIMEOUT,
        MAX_SIGNATURE_BYTES,
    )?;

    let manifest = Manifest::verify(
        &manifest_bytes,
        &signature_bytes,
        public_key,
        expected_version.as_ref(),
    )?;
    if manifest.channel != channel {
        return Err(BootstrapError::Manifest(format!(
            "release {tag} is on the {} channel, not {}",
            manifest.channel.name(),
            channel.name()
        )));
    }
    if channel == Channel::Nightly && !is_nightly(&manifest.version) {
        return Err(BootstrapError::Manifest(format!(
            "version {} is not a nightly version",
            manifest.version
        )));
    }

    let total_bytes: u64 = manifest
        .files
        .values()
        .map(|entry| entry.size)
        .fold(0u64, u64::saturating_add);

    Ok(ReleaseSummary {
        tag,
        version: manifest.version.to_string(),
        channel,
        is_prerelease,
        total_bytes,
        manifest,
        manifest_bytes,
        signature_bytes,
    })
}

/// Downloads the 4 release files for an already-verified [`ReleaseSummary`], checking every file's
/// size, SHA-256 digest and the ARMv7 32-bit ELF header on `tetrad`.
pub fn download_verified_release(
    http: &mut impl HttpClient,
    summary: &ReleaseSummary,
    mut on_file: impl FnMut(&str, usize, usize),
) -> Result<VerifiedRelease, BootstrapError> {
    let mut loaded = BTreeMap::new();
    for (idx, rel) in FILES.iter().enumerate() {
        let entry = summary
            .manifest
            .files
            .get(*rel)
            .ok_or_else(|| BootstrapError::Manifest(format!("missing `{rel}`")))?;
        let limit = if *rel == "bin/tetrad" {
            MAX_BINARY_BYTES
        } else {
            MAX_SCRIPT_BYTES
        };
        let name = asset_name(rel);
        on_file(name, idx, FILES.len());
        let bytes = get_bounded(
            http,
            asset_url(&summary.tag, name),
            FILE_TIMEOUT,
            limit as usize,
        )?;
        if bytes.len() as u64 != entry.size {
            return Err(BootstrapError::SizeMismatch(
                (*rel).into(),
                bytes.len() as u64,
                entry.size,
            ));
        }
        let digest = hex_lower(&<Sha256 as sha2::Digest>::digest(&bytes));
        if digest != entry.sha256 {
            return Err(BootstrapError::HashMismatch((*rel).into()));
        }
        if *rel == "bin/tetrad" && !is_arm32_linux_elf(&bytes) {
            return Err(BootstrapError::NotArmElf(PathBuf::from(name)));
        }
        loaded.insert(*rel, bytes);
    }

    Ok(VerifiedRelease {
        version: summary.version.clone(),
        channel: summary.channel,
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
        manifest_bytes: Some(summary.manifest_bytes.clone()),
        signature_bytes: Some(summary.signature_bytes.clone()),
    })
}

/// Host `HttpClient` backed by the system `curl` binary (present on Linux, macOS and Windows 10+).
/// Uses system TLS certificates and enforces a hard cap on response bytes.
#[derive(Debug)]
pub struct HostCurl {
    max_body_bytes: usize,
}

impl Default for HostCurl {
    fn default() -> Self {
        Self::new()
    }
}

impl HostCurl {
    pub fn new() -> Self {
        Self {
            max_body_bytes: (MAX_BINARY_BYTES as usize).saturating_add(1024),
        }
    }
}

impl HttpClient for HostCurl {
    fn send(&mut self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let mut cmd = Command::new("curl");
        cmd.arg("--silent")
            .arg("--show-error")
            .arg("--proto")
            .arg("=https")
            .arg("--proto-redir")
            .arg("=https")
            .arg("--tlsv1.2")
            .arg("--max-time")
            .arg(request.timeout.as_secs().max(1).to_string())
            .arg("--request")
            .arg(request.method.as_str())
            .arg("--write-out")
            .arg("\n%{http_code}");
        if request.follow_redirects {
            cmd.arg("--location").arg("--max-redirs").arg("3");
        }
        for (name, value) in &request.headers {
            cmd.arg("--header").arg(format!("{name}: {value}"));
        }
        cmd.arg("--").arg(&request.url);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| HttpError::Transport(format!("failed to run curl: {e}")))?;

        let mut stdout_buf = Vec::new();
        let cap = self.max_body_bytes.saturating_add(16);
        if let Some(out) = child.stdout.take() {
            out.take(cap as u64)
                .read_to_end(&mut stdout_buf)
                .map_err(|e| HttpError::Transport(format!("reading curl stdout: {e}")))?;
        }
        let mut stderr_buf = Vec::new();
        if let Some(err) = child.stderr.take() {
            let _ = err.take(4096).read_to_end(&mut stderr_buf);
        }
        let status = child
            .wait()
            .map_err(|e| HttpError::Transport(format!("waiting for curl: {e}")))?;
        if !status.success() {
            let msg = String::from_utf8_lossy(&stderr_buf).trim().to_owned();
            return Err(HttpError::Transport(if msg.is_empty() {
                format!("curl exited with {status}")
            } else {
                msg
            }));
        }
        if stdout_buf.len() >= cap {
            return Err(HttpError::Transport("response exceeded size limit".into()));
        }

        let split = stdout_buf
            .iter()
            .rposition(|&b| b == b'\n')
            .ok_or_else(|| HttpError::Transport("missing HTTP status from curl".into()))?;
        let code_str = std::str::from_utf8(&stdout_buf[split + 1..])
            .map_err(|_| HttpError::Transport("non-UTF-8 HTTP status from curl".into()))?
            .trim();
        let http_status: u16 = code_str
            .parse()
            .map_err(|_| HttpError::Transport(format!("invalid HTTP status `{code_str}`")))?;
        stdout_buf.truncate(split);

        Ok(HttpResponse {
            status: http_status,
            body: stdout_buf,
        })
    }

    fn download(&mut self, request: &HttpRequest, to: &Path) -> Result<u16, HttpError> {
        let resp = self.send(request)?;
        if resp.is_success() {
            std::fs::write(to, &resp.body)
                .map_err(|e| HttpError::Transport(format!("writing {}: {e}", to.display())))?;
        }
        Ok(resp.status)
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use ed25519_dalek::{Signer as _, SigningKey};

    use super::*;

    struct FakeHttp {
        routes: BTreeMap<String, (u16, Vec<u8>)>,
    }

    impl HttpClient for FakeHttp {
        fn send(&mut self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            match self.routes.get(&request.url) {
                Some((status, body)) => Ok(HttpResponse {
                    status: *status,
                    body: body.clone(),
                }),
                None => Ok(HttpResponse {
                    status: 404,
                    body: Vec::new(),
                }),
            }
        }

        fn download(&mut self, request: &HttpRequest, to: &Path) -> Result<u16, HttpError> {
            let resp = self.send(request)?;
            if resp.is_success() {
                std::fs::write(to, &resp.body)
                    .map_err(|e| HttpError::Transport(format!("writing {}: {e}", to.display())))?;
            }
            Ok(resp.status)
        }
    }

    fn synthetic_arm_elf() -> Vec<u8> {
        let mut elf = vec![0u8; 64];
        elf[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        elf[4] = 1;
        elf[5] = 1;
        elf[18..20].copy_from_slice(&0x0028u16.to_le_bytes());
        elf
    }

    struct SignedAssets {
        manifest: Vec<u8>,
        signature: Vec<u8>,
        files: Vec<(&'static str, Vec<u8>)>,
    }

    fn signed_release_assets(
        key: &SigningKey,
        version: &str,
        channel: Option<&str>,
        binary: &[u8],
    ) -> SignedAssets {
        let scripts = [
            ("tetrad-launch.sh", b"#!/bin/sh\necho launch\n".to_vec()),
            ("tetrad-launcher.sh", b"#!/bin/sh\necho launcher\n".to_vec()),
            ("tetrad-update.sh", b"#!/bin/sh\necho update\n".to_vec()),
        ];
        let mut files = serde_json::Map::new();
        let entry = |bytes: &[u8]| {
            serde_json::json!({
                "size": bytes.len(),
                "sha256": hex_lower(&<Sha256 as sha2::Digest>::digest(bytes)),
            })
        };
        files.insert("bin/tetrad".into(), entry(binary));
        for (name, bytes) in &scripts {
            files.insert(format!("launcher/{name}"), entry(bytes));
        }
        let mut root = serde_json::Map::new();
        root.insert("version".into(), version.into());
        if let Some(ch) = channel {
            root.insert("channel".into(), ch.into());
        }
        root.insert("files".into(), serde_json::Value::Object(files));
        let manifest = serde_json::to_vec(&root).unwrap();
        let sig = key.sign(&manifest);
        let signature = BASE64.encode(sig.to_bytes()).into_bytes();

        let mut assets = vec![("tetrad", binary.to_vec())];
        assets.extend(scripts);
        SignedAssets {
            manifest,
            signature,
            files: assets,
        }
    }

    #[test]
    fn stable_and_nightly_fetch_verify_signature_and_hashes() {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let pub_b64 = BASE64.encode(signing.verifying_key().to_bytes());
        let elf = synthetic_arm_elf();

        let stable = signed_release_assets(&signing, "0.1.0-alpha.10", None, &elf);
        let nightly = signed_release_assets(
            &signing,
            "0.1.0-nightly.20261130.1200+abcdef1",
            Some("nightly"),
            &elf,
        );

        let releases_json = serde_json::json!([
            {
                "tag_name": "nightly",
                "draft": false,
                "assets": [{ "name": "tetrad-update.json" }]
            },
            {
                "tag_name": "v0.1.0-alpha.10",
                "draft": false,
                "assets": [{ "name": "tetrad-update.json" }]
            }
        ]);

        let mut routes = BTreeMap::new();
        routes.insert(
            format!(
                "https://api.github.com/repos/{REPOSITORY}/releases?per_page={RELEASES_PER_PAGE}"
            ),
            (200, serde_json::to_vec(&releases_json).unwrap()),
        );
        routes.insert(
            asset_url("v0.1.0-alpha.10", MANIFEST),
            (200, stable.manifest),
        );
        routes.insert(
            asset_url("v0.1.0-alpha.10", SIGNATURE),
            (200, stable.signature),
        );
        for (name, data) in stable.files {
            routes.insert(asset_url("v0.1.0-alpha.10", name), (200, data));
        }
        routes.insert(asset_url("nightly", MANIFEST), (200, nightly.manifest));
        routes.insert(asset_url("nightly", SIGNATURE), (200, nightly.signature));
        for (name, data) in nightly.files {
            routes.insert(asset_url("nightly", name), (200, data));
        }

        let mut http = FakeHttp { routes };

        // Stable falls back to pre-release when no plain stable exists yet.
        let s = fetch_release_summary_with_key(&mut http, &pub_b64, Channel::Stable).unwrap();
        assert_eq!(s.version, "0.1.0-alpha.10");
        assert!(s.is_prerelease);
        let rel_s = download_verified_release(&mut http, &s, |_, _, _| {}).unwrap();
        assert_eq!(rel_s.channel, Channel::Stable);
        assert!(!rel_s.unsigned);

        // Nightly resolves nightly tag and checks channel + version.
        let n = fetch_release_summary_with_key(&mut http, &pub_b64, Channel::Nightly).unwrap();
        assert_eq!(n.version, "0.1.0-nightly.20261130.1200+abcdef1");
        let rel_n = download_verified_release(&mut http, &n, |_, _, _| {}).unwrap();
        assert_eq!(rel_n.channel, Channel::Nightly);

        // Tampered binary SHA-256 is refused.
        http.routes
            .get_mut(&asset_url("nightly", "tetrad"))
            .unwrap()
            .1[32] ^= 0xff;
        assert!(matches!(
            download_verified_release(&mut http, &n, |_, _, _| {}),
            Err(BootstrapError::HashMismatch(_))
        ));
    }
}
