//! `tetrad-usb`: talk to Tetrad or stock CorOS on a Quad Cortex over its USB cable
//! (`docs/usb.md`).

use std::io::Write;
#[cfg(feature = "stock-bootstrap")]
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
#[cfg(feature = "stock-bootstrap")]
use tetrad_services::ssh::{SshError, hash_password};
use tetrad_services::updater::tetrad::Channel;
#[cfg(feature = "stock-bootstrap")]
use tetrad_usb::bootstrap::{
    BootstrapCredentials, MAX_SSH_KEY_FILE_BYTES, build_update_bin, load_unsigned_release,
    random_salt,
};
use tetrad_usb::bootstrap::{BootstrapError, VerifiedRelease, load_and_verify_release};
use tetrad_usb::host::{Link, LinkError};
use tetrad_usb::release::{HostCurl, download_verified_release, fetch_release_summary};
#[cfg(feature = "stock-bootstrap")]
use tetrad_usb::stock::{BootstrapOptions, BootstrapOutcome};
#[cfg(feature = "stock-control")]
use tetrad_usb::stock::{HidApiTransport, StockClient, StockError};
use tetrad_usb::{Answer, MAX_CHUNK_BYTES, Op};
#[cfg(feature = "stock-bootstrap")]
use zeroize::Zeroizing;

const SHORT: Duration = Duration::from_secs(10);
/// A full chunk at the paced ~21 KiB/s host-to-unit rate (`pace::REPORT_INTERVAL`) takes about
/// 3.5 s.
const CHUNK: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
enum CliChannel {
    /// Tested releases (`v*` tags) for stage use.
    #[default]
    Stable,
    /// Daily untested build of `main` (`nightly` tag).
    Nightly,
}

impl From<CliChannel> for Channel {
    fn from(c: CliChannel) -> Self {
        match c {
            CliChannel::Stable => Channel::Stable,
            CliChannel::Nightly => Channel::Nightly,
        }
    }
}

#[derive(Parser)]
#[command(version, about = "Talk to Tetrad on a Quad Cortex over USB")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the Tetrad version on the unit.
    Hello,
    /// Read the CorOS version, hardware and USB bootstrap status. Close Cortex Control first.
    #[cfg(feature = "stock-control")]
    Info,
    /// Save the screen of the unit as a PNG.
    Screenshot {
        #[arg(short, long, default_value = "tetrad-screenshot.png")]
        output: PathBuf,
    },
    /// Print the recent notices of the unit.
    Log,
    /// Send a signed Tetrad release to a unit already running Tetrad. Pass a local release folder
    /// `DIR`, or omit `DIR` to download the latest signed release for `--channel` from GitHub.
    /// Then tap UPDATE TETRAD on the unit.
    Install {
        /// Optional local folder holding signed release assets (`tetrad`, `tetrad-*.sh`,
        /// `tetrad-update.json`, `tetrad-update.json.sig`). Omit to download from GitHub.
        dir: Option<PathBuf>,
        /// Release channel to download when `DIR` is omitted.
        #[arg(long, value_enum, default_value_t = CliChannel::Stable)]
        channel: CliChannel,
    },
    /// Install Tetrad onto a stock CorOS 4.1.0/4.1.1/4.2.0 Quad Cortex over USB without opening the
    /// unit or needing SSH first. Close Cortex Control before running this command.
    #[cfg(feature = "stock-bootstrap")]
    Bootstrap {
        /// Optional local folder holding Tetrad release assets (`tetrad`, `tetrad-*.sh`,
        /// `tetrad-update.json`, `tetrad-update.json.sig`). Omit to download the latest signed
        /// release for `--channel` from GitHub.
        dir: Option<PathBuf>,
        /// Release channel (`stable` or `nightly`) to download when `DIR` is omitted, and to
        /// configure on the unit.
        #[arg(long, value_enum, default_value_t = CliChannel::Stable)]
        channel: CliChannel,
        /// Optional SSH public key file (e.g. `~/.ssh/id_ed25519.pub`) to pre-stage on the unit.
        /// Repeat to stage more than one key. SSH stays off until you enable it in Tetrad.
        #[arg(long = "ssh-key")]
        ssh_keys: Vec<PathBuf>,
        /// Prompt for an SSH root password and pre-stage its salted SHA-512 hash on the unit.
        /// SSH stays off until you enable it in Settings > Tetrad > SSH.
        #[arg(long)]
        ssh_password: bool,
        /// Continue on untested hardware revisions (ESS codec or Quad Cortex mini).
        #[arg(long)]
        allow_untested: bool,
        /// Transfer the package to the unit but let you tap UPDATE on the touchscreen yourself.
        #[arg(long)]
        no_auto_install: bool,
        /// Write the built `update.bin` archive to this path and exit without talking to USB.
        #[arg(long)]
        output_archive: Option<PathBuf>,
        /// CLI-ONLY: bypass Ed25519 signature verification for a local unsigned build folder
        /// (`DIR` is required). Never use with untrusted files; still checks ARMv7 ELF header.
        #[arg(long = "dangerously-use-unsigned-release")]
        dangerously_use_unsigned_release: bool,
    },
    /// Send a JSON message to an installed extension with the `usb` capability and print its
    /// reply.
    Ext {
        /// The extension's manifest ID, such as `my.extension`.
        extension: String,
        /// A JSON value; default `null`.
        #[arg(default_value = "null")]
        message: String,
    },
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Link(#[from] LinkError),
    #[cfg(feature = "stock-control")]
    #[error(transparent)]
    Stock(#[from] StockError),
    #[error(transparent)]
    Bootstrap(#[from] BootstrapError),
    #[cfg(feature = "stock-bootstrap")]
    #[error(transparent)]
    Ssh(#[from] SshError),
    #[error("{0}: {1}")]
    File(PathBuf, std::io::Error),
    #[error("unexpected reply: {0:?}")]
    Reply(Answer),
    #[error("the message is not JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Prompt(String),
}

#[cfg(feature = "stock-bootstrap")]
fn read_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, Error> {
    let file = std::fs::File::open(path).map_err(|error| Error::File(path.to_owned(), error))?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| Error::File(path.to_owned(), error))?;
    if bytes.len() as u64 > max_bytes {
        return Err(Error::Prompt(format!(
            "{} is larger than {} KiB",
            path.display(),
            max_bytes >> 10
        )));
    }
    Ok(bytes)
}

fn run(command: Command) -> Result<(), Error> {
    match command {
        #[cfg(feature = "stock-control")]
        Command::Info => {
            let mut client = StockClient::new(HidApiTransport::open()?);
            println!("{}", client.info(SHORT)?);
            Ok(())
        }
        #[cfg(feature = "stock-bootstrap")]
        Command::Bootstrap {
            dir,
            channel,
            ssh_keys,
            ssh_password,
            allow_untested,
            no_auto_install,
            output_archive,
            dangerously_use_unsigned_release,
        } => bootstrap(
            dir.as_deref(),
            channel.into(),
            &ssh_keys,
            ssh_password,
            allow_untested,
            !no_auto_install,
            output_archive.as_deref(),
            dangerously_use_unsigned_release,
        ),
        other => {
            let mut link = Link::open()?;
            match other {
                Command::Hello => match link.call(Op::Hello, &[], SHORT)? {
                    (Answer::Hello { tetrad, protocol }, _) => {
                        println!("Tetrad {tetrad} (USB protocol {protocol})");
                    }
                    (other, _) => return Err(Error::Reply(other)),
                },
                Command::Screenshot { output } => {
                    let (_, png) = link.call(Op::Screenshot, &[], SHORT)?;
                    std::fs::write(&output, png)
                        .map_err(|error| Error::File(output.clone(), error))?;
                    println!("{}", output.display());
                }
                Command::Log => {
                    let (_, text) = link.call(Op::Log, &[], SHORT)?;
                    println!("{}", String::from_utf8_lossy(&text));
                }
                Command::Install { dir, channel } => {
                    install(&mut link, dir.as_deref(), channel.into())?
                }
                Command::Ext { extension, message } => {
                    let op = Op::Extension {
                        extension,
                        message: serde_json::from_str(&message)?,
                    };
                    match link.call(op, &[], SHORT)? {
                        (Answer::Extension { value }, _) => println!("{value:#}"),
                        (other, _) => return Err(Error::Reply(other)),
                    }
                }
                #[cfg(feature = "stock-control")]
                Command::Info => unreachable!(),
                #[cfg(feature = "stock-bootstrap")]
                Command::Bootstrap { .. } => unreachable!(),
            }
            Ok(())
        }
    }
}

fn fetch_signed_from_github(channel: Channel) -> Result<VerifiedRelease, Error> {
    let mut http = HostCurl::new();
    println!(
        "Checking latest signed {} release on GitHub...",
        channel.name()
    );
    let summary = fetch_release_summary(&mut http, channel)?;
    println!(
        "Found Tetrad {} (tag {}, {} channel, {:.2} MiB).",
        summary.version,
        summary.tag,
        summary.channel.name(),
        summary.total_bytes as f64 / (1024.0 * 1024.0)
    );
    let release = download_verified_release(&mut http, &summary, |name, idx, total| {
        println!("  Downloading {name} ({}/{total})...", idx + 1);
    })?;
    println!(
        "Verified Tetrad {} (ARMv7 ELF + Ed25519 signature + SHA-256).",
        release.version
    );
    Ok(release)
}

#[cfg(feature = "stock-bootstrap")]
#[allow(clippy::too_many_arguments)]
fn bootstrap(
    dir: Option<&Path>,
    channel: Channel,
    ssh_keys: &[PathBuf],
    ssh_password: bool,
    allow_untested: bool,
    auto_install: bool,
    output_archive: Option<&Path>,
    dangerously_use_unsigned: bool,
) -> Result<(), Error> {
    let release = match (dir, dangerously_use_unsigned) {
        (Some(path), true) => {
            eprintln!("==================================================================");
            eprintln!("WARNING: --dangerously-use-unsigned-release is active (CLI only).");
            eprintln!(
                "Ed25519 signature verification is BYPASSED for {}",
                path.display()
            );
            eprintln!("Only continue with a local ARMv7 build that you built yourself.");
            eprintln!("==================================================================");
            let rel = load_unsigned_release(path, channel)?;
            println!(
                "Loaded UNSIGNED local build {} ({} channel, ARMv7 ELF checked).",
                rel.version,
                rel.channel.name()
            );
            rel
        }
        (None, true) => {
            return Err(Error::Prompt(
                "--dangerously-use-unsigned-release requires a local DIR (never allowed for remote downloads)".into(),
            ));
        }
        (Some(path), false) => {
            println!("Verifying signed Tetrad release in {}...", path.display());
            let rel = load_and_verify_release(path)?;
            println!(
                "Verified Tetrad {} ({} channel, ARMv7 ELF + Ed25519 signature + SHA-256).",
                rel.version,
                rel.channel.name()
            );
            rel
        }
        (None, false) => fetch_signed_from_github(channel)?,
    };

    if release.channel == Channel::Nightly {
        println!("Note: Nightly builds are untested builds of main. Do not use on stage.");
    }

    let mut creds = BootstrapCredentials::default();
    for key_path in ssh_keys {
        let text =
            String::from_utf8(read_bounded(key_path, MAX_SSH_KEY_FILE_BYTES)?).map_err(|_| {
                Error::File(
                    key_path.clone(),
                    io::Error::new(io::ErrorKind::InvalidData, "not UTF-8"),
                )
            })?;
        let mut added = 0usize;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            creds.add_public_key(trimmed)?;
            added += 1;
        }
        if added == 0 {
            return Err(Error::Prompt(format!(
                "{} contains no SSH public keys",
                key_path.display()
            )));
        }
        println!(
            "Staged {added} SSH public key(s) from {}.",
            key_path.display()
        );
    }

    if ssh_password {
        let pw = prompt_ssh_password()?;
        let salt = random_salt()?;
        let hash = hash_password(&pw, &salt)?;
        creds.set_password_hash(&hash)?;
        println!(
            "Staged salted SHA-512 SSH password hash (SSH starts off until enabled in Tetrad)."
        );
    }

    let update_bin = build_update_bin(&release, &creds)?;
    println!(
        "Built bootstrap package: {} bytes ({:.2} MiB).",
        update_bin.len(),
        update_bin.len() as f64 / (1024.0 * 1024.0)
    );

    if let Some(out_path) = output_archive {
        std::fs::write(out_path, &update_bin).map_err(|e| Error::File(out_path.to_owned(), e))?;
        println!("Wrote {}.", out_path.display());
        return Ok(());
    }

    println!("Connecting to stock Quad Cortex over USB HID (close Cortex Control first)...");
    let transport = HidApiTransport::open()?;
    let mut client = StockClient::new(transport);
    let info = client.connect()?;
    println!(
        "Connected: CorOS {} ({}{})",
        info.coros_version,
        if info.is_atma {
            "Quad Cortex mini"
        } else {
            "Quad Cortex"
        },
        if info.is_ess { ", ESS" } else { "" },
    );

    println!(
        "Sending Tetrad {} over USB (~21 KiB/s, takes a few minutes)...",
        release.version
    );
    let outcome = client.bootstrap(
        &info,
        &release.version,
        &update_bin,
        BootstrapOptions {
            allow_untested,
            auto_install,
        },
        |sent, total| {
            let pct = sent.saturating_mul(100).checked_div(total).unwrap_or(100);
            print!("\r  Transfer: {sent} / {total} bytes ({pct}%)");
            let _ = io::stdout().flush();
        },
    )?;
    println!();

    match outcome {
        BootstrapOutcome::ReadyOnUnit => {
            println!(
                "Package verified on the unit. Tap UPDATE on the Quad Cortex touchscreen. \
                 Error code 212 at the end is expected — then restart the unit to start Tetrad."
            );
        }
        BootstrapOutcome::StagedRebootRequired => {
            println!(
                "Tetrad {} ({} channel) is staged on the unit (error code 212 on the stock updater \
                 screen is expected). Restart your Quad Cortex now to launch Tetrad.",
                release.version,
                release.channel.name()
            );
            if !creds.authorized_keys.is_empty() || creds.password_hash.is_some() {
                println!(
                    "Your SSH credentials are staged and OFF. Enable SSH in Settings > Tetrad > SSH \
                     after Tetrad starts."
                );
            }
        }
    }
    Ok(())
}

/// Prompts for an SSH root password with hidden echo on a TTY (or reads one line when piped).
#[cfg(feature = "stock-bootstrap")]
fn prompt_ssh_password() -> Result<Zeroizing<String>, Error> {
    if !io::stdin().is_terminal() {
        let mut line = Zeroizing::new(String::new());
        io::stdin()
            .read_line(&mut line)
            .map_err(|e| Error::Prompt(format!("reading password: {e}")))?;
        let trimmed = Zeroizing::new(line.trim_end_matches(['\r', '\n']).to_owned());
        return Ok(trimmed);
    }
    let first = read_hidden("New SSH root password (8-64 chars): ")?;
    let second = read_hidden("Confirm SSH root password: ")?;
    if *first != *second {
        return Err(Error::Prompt("passwords do not match".into()));
    }
    Ok(first)
}

#[cfg(feature = "stock-bootstrap")]
fn read_hidden(prompt: &str) -> Result<Zeroizing<String>, Error> {
    #[cfg(unix)]
    {
        struct EchoRestore;
        impl Drop for EchoRestore {
            fn drop(&mut self) {
                let _ = std::process::Command::new("stty").arg("echo").status();
            }
        }
        eprint!("{prompt}");
        let _ = io::stderr().flush();
        let status = std::process::Command::new("stty")
            .arg("-echo")
            .status()
            .map_err(|e| {
                Error::Prompt(format!(
                    "cannot hide terminal echo (`stty -echo` failed: {e}); pipe the password on stdin instead"
                ))
            })?;
        if !status.success() {
            return Err(Error::Prompt(
                "cannot hide terminal echo (`stty -echo` failed); pipe the password on stdin instead"
                    .into(),
            ));
        }
        let _guard = EchoRestore;
        let mut line = Zeroizing::new(String::new());
        let read = io::stdin().read_line(&mut line);
        drop(_guard);
        eprintln!();
        read.map_err(|e| Error::Prompt(format!("reading password: {e}")))?;
        Ok(Zeroizing::new(
            line.trim_end_matches(['\r', '\n']).to_owned(),
        ))
    }
    #[cfg(not(unix))]
    {
        let _ = prompt;
        Err(Error::Prompt(
            "interactive hidden password prompt is not supported on this platform; pipe the password on stdin or use the desktop installer"
                .into(),
        ))
    }
}

fn install(link: &mut Link, dir: Option<&Path>, channel: Channel) -> Result<(), Error> {
    let release = match dir {
        Some(path) => load_and_verify_release(path)?,
        None => fetch_signed_from_github(channel)?,
    };
    let manifest_bytes = release
        .manifest_bytes
        .as_ref()
        .ok_or_else(|| Error::Prompt("missing signed manifest".into()))?;
    let signature_bytes = release
        .signature_bytes
        .as_ref()
        .ok_or_else(|| Error::Prompt("missing signed signature".into()))?;
    let begin = Op::InstallBegin {
        manifest: String::from_utf8(manifest_bytes.clone())
            .map_err(|_| Error::Prompt("manifest is not UTF-8".into()))?,
        signature: String::from_utf8(signature_bytes.clone())
            .map_err(|_| Error::Prompt("signature is not UTF-8".into()))?,
    };
    let (Answer::InstallBegin { version, files }, _) = link.call(begin, &[], SHORT)? else {
        return Err(Error::Reply(Answer::Error {
            message: "no file list".into(),
        }));
    };
    println!("Sending Tetrad {version}");
    for file in files {
        let bytes = release
            .file_bytes(&file.path)
            .ok_or_else(|| Error::Prompt(format!("missing file {}", file.path)))?;
        let mut offset = 0;
        for chunk in bytes.chunks(MAX_CHUNK_BYTES) {
            let op = Op::InstallChunk {
                path: file.path.clone(),
                offset,
            };
            match link.call(op, chunk, CHUNK)? {
                (Answer::InstallChunk { received, .. }, _) => offset = received,
                (other, _) => return Err(Error::Reply(other)),
            }
            print!("\r  {}: {offset} / {} bytes", file.path, file.size);
            let _ = std::io::stdout().flush();
        }
        println!();
    }
    link.call(Op::InstallReady, &[], SHORT)?;
    println!(
        "Tetrad {version} is on the unit. To install it, open Settings > Tetrad > Tetrad Updates \
         (Settings > System on 0.1.0-alpha.8 and earlier) on the unit and tap UPDATE TETRAD."
    );
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tetrad-usb: {error}");
            ExitCode::FAILURE
        }
    }
}
