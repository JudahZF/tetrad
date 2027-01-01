//! Stock CorOS Cortex Control USB HID host client for device info and USB bootstrap.
//!
//! Speaks the untransformed subset of the Cortex Control protocol (`KeepAlive`, `Version`,
//! `ModelRepo`, `Connection`, `Updater`, `UpdaterForward`) over the Quad Cortex HID interface
//! (`152a:880a`, interface 5). No stock cryptographic keys or stock bytes are used.

use std::io::Read;
use std::time::{Duration, Instant};

use flate2::read::{GzDecoder, ZlibDecoder};
use hidapi::{HidApi, HidDevice};
use tetrad_control::codecs::{
    CodecError, CodecLimits, ControlMessage, CortexMessageType, EnumValue, MessageAction,
    VersionDeviceType, VersionMessage,
};
#[cfg(feature = "stock-bootstrap")]
use tetrad_control::codecs::{
    ConnectionMessage, KeepAliveMessage, ModelRepoMessage, ResetCommsBuffersMessage,
    UpdaterForwardResponse,
};
#[cfg(any(feature = "stock-bootstrap", test))]
use tetrad_control::codecs::{
    UpdaterCommand, UpdaterForwardMessage, UpdaterForwardRequestType, UpdaterMessage, UpdaterState,
    UpdaterStatus,
};
use tetrad_control::{Envelope, Limits, REPORT_BYTES, Reassembler};
use thiserror::Error;

use crate::host::{INTERFACE, PRODUCT_ID, VENDOR_ID};
use crate::is_tetrad;
use crate::pace::Pacer;

const IN_REPORT: u8 = 1;
const OUT_REPORT: u8 = 2;
/// Stock keep-alive expires after 10 s (`session::KEEP_ALIVE_INTERVAL`); renew every 4 s.
#[cfg(feature = "stock-bootstrap")]
const KEEP_ALIVE_PERIOD: Duration = Duration::from_secs(4);
/// Handshake response deadline.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
/// Timeout waiting for `UpdaterForward` requests or install completion.
#[cfg(feature = "stock-bootstrap")]
const UPDATER_TIMEOUT: Duration = Duration::from_secs(120);
/// Chunk size per `UpdaterForwardResponse` message (~0.8 s at the paced ~21 KiB/s, keeping
/// keep-alive fresh).
#[cfg(feature = "stock-bootstrap")]
const DOWNLOAD_CHUNK_BYTES: usize = 16 * 1024;
/// Upper bound on inflated inbound Cortex Control payloads (ModelRepo can be a few MiB).
const MAX_INFLATED_BYTES: usize = 16 * 1024 * 1024;

/// CorOS versions supported by the stock USB bootstrap.
pub const SUPPORTED_COROS: &[&str] = &["4.1.0", "4.1.1", "4.2.0"];

#[derive(Debug, Error)]
pub enum StockError {
    #[error(transparent)]
    Hid(#[from] hidapi::HidError),
    #[error(
        "no Quad Cortex HID interface ({VENDOR_ID:04x}:{PRODUCT_ID:04x}, interface {INTERFACE}); \
         connect the USB cable and close Cortex Control"
    )]
    NotFound,
    #[error("timed out waiting for {0} from stock CorOS (close Cortex Control and try again)")]
    Timeout(&'static str),
    #[error(transparent)]
    Frame(#[from] tetrad_control::Error),
    #[error(transparent)]
    Codec(#[from] CodecError),
    #[error("failed to decompress device message: {0}")]
    Inflate(String),
    #[cfg(feature = "stock-bootstrap")]
    #[error("unsupported CorOS version `{0}` (supported: 4.1.0, 4.1.1, 4.2.0)")]
    UnsupportedCorOs(String),
    #[cfg(feature = "stock-bootstrap")]
    #[error("untested hardware ({0}); pass --allow-untested to continue anyway")]
    UntestedHardware(String),
    #[cfg(feature = "stock-bootstrap")]
    #[error("unit reported update failure before staging completed")]
    UpdateFailed,
}

/// Abstract 128-byte HID report transport for testing without hardware.
pub trait HidTransport {
    fn write_report(&mut self, report: &[u8; REPORT_BYTES]) -> Result<(), StockError>;
    fn read_report(&mut self, timeout: Duration) -> Result<Option<[u8; REPORT_BYTES]>, StockError>;
}

/// Real `hidapi` transport for the Quad Cortex HID interface.
pub struct HidApiTransport {
    device: HidDevice,
    pacer: Pacer,
}

impl HidApiTransport {
    pub fn open() -> Result<Self, StockError> {
        let api = HidApi::new()?;
        let info = api
            .device_list()
            .find(|info| {
                info.vendor_id() == VENDOR_ID
                    && info.product_id() == PRODUCT_ID
                    && info.interface_number() == INTERFACE
            })
            .ok_or(StockError::NotFound)?;
        Ok(Self {
            device: info.open_device(&api)?,
            pacer: Pacer::default(),
        })
    }
}

impl HidTransport for HidApiTransport {
    fn write_report(&mut self, report: &[u8; REPORT_BYTES]) -> Result<(), StockError> {
        let mut out = [0u8; 1 + REPORT_BYTES];
        out[0] = OUT_REPORT;
        out[1..].copy_from_slice(report);
        // Stock SOC2 firmware stalls the status stage of every SET_REPORT while still delivering
        // the report (C, USB probe 2026-10-22; Cortex Control gets the same stall). The stall
        // does not slow every host down, so the pacer keeps the reports within the unit's rate.
        self.pacer.wait();
        let _ = self.device.write(&out);
        Ok(())
    }

    fn read_report(&mut self, timeout: Duration) -> Result<Option<[u8; REPORT_BYTES]>, StockError> {
        let mut buf = [0u8; 1 + REPORT_BYTES];
        let millis = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        let read = self.device.read_timeout(&mut buf, millis)?;
        if read == 0 {
            return Ok(None);
        }
        let slice = match read {
            n if n == 1 + REPORT_BYTES && buf[0] == IN_REPORT => &buf[1..],
            REPORT_BYTES => &buf[..REPORT_BYTES],
            _ => return Ok(None),
        };
        let mut report = [0u8; REPORT_BYTES];
        report.copy_from_slice(slice);
        Ok(Some(report))
    }
}

/// (O) The nonidentifying fields of a stock Version reply. An omitted hardware
/// field is distinct from an explicit QC or non-ESS value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockInfo {
    coros_version: Option<String>,
    device_type: Option<VersionDeviceType>,
    is_ess: Option<bool>,
}

impl StockInfo {
    fn from_version(reply: &VersionMessage) -> Self {
        // Only print a numeric release triple. A device can supply arbitrary
        // text here, including terminal controls, names and build identifiers.
        let coros_version = reply
            .zenos_git_hash
            .as_deref()
            .map(str::trim)
            .filter(|s| s.len() <= 32 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
            .filter(|s| semver::Version::parse(s).is_ok())
            .map(str::to_owned);
        Self {
            coros_version,
            device_type: match reply.device_type {
                Some(EnumValue::Known(device)) => Some(device),
                _ => None,
            },
            is_ess: reply.is_ess,
        }
    }
}

impl std::fmt::Display for StockInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hardware = match self.device_type {
            Some(VersionDeviceType::Qc) => "Quad Cortex",
            Some(VersionDeviceType::Atma) => "Quad Cortex mini",
            None => "unknown",
        };
        let ess = match self.is_ess {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        let bootstrap = match (self.coros_version.as_deref(), self.device_type, self.is_ess) {
            (None, ..) => "unknown CorOS version",
            (Some(v), ..) if !SUPPORTED_COROS.contains(&v) => "unsupported on this CorOS version",
            (_, Some(VersionDeviceType::Atma), _) | (_, _, Some(true)) => "untested hardware",
            (_, Some(VersionDeviceType::Qc), Some(false)) => "supported",
            _ => "supported CorOS, hardware unconfirmed",
        };
        let version = self.coros_version.as_deref().unwrap_or("unknown");
        write!(
            f,
            "CorOS {version}\nHardware: {hardware}\nESS codec: {ess}\nUSB bootstrap: {bootstrap}"
        )
    }
}

/// Pre-flight device identity returned by stock `Version (10)` `READ`.
#[cfg(feature = "stock-bootstrap")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub coros_version: String,
    pub is_atma: bool,
    pub is_ess: bool,
    pub serial: Option<String>,
    pub kernel: Option<String>,
}

#[cfg(feature = "stock-bootstrap")]
impl DeviceInfo {
    fn from_version(msg: &VersionMessage) -> Self {
        Self {
            coros_version: msg.zenos_git_hash.clone().unwrap_or_default(),
            is_atma: msg.device_type == Some(EnumValue::Known(VersionDeviceType::Atma)),
            is_ess: msg.is_ess.unwrap_or(false),
            serial: msg.device_serial_number.clone(),
            kernel: msg.linux_kernel_version.clone(),
        }
    }

    /// Checks whether this unit is on a supported CorOS build and tested hardware.
    pub fn check_supported(&self, allow_untested: bool) -> Result<(), StockError> {
        let ver = self.coros_version.trim();
        if !SUPPORTED_COROS.contains(&ver) {
            return Err(StockError::UnsupportedCorOs(ver.to_owned()));
        }
        if !allow_untested {
            if self.is_atma {
                return Err(StockError::UntestedHardware("Quad Cortex mini".into()));
            }
            if self.is_ess {
                return Err(StockError::UntestedHardware("ESS codec revision".into()));
            }
        }
        Ok(())
    }
}

/// Options controlling the stock USB bootstrap session.
#[cfg(feature = "stock-bootstrap")]
#[derive(Debug, Clone, Copy)]
pub struct BootstrapOptions {
    /// Proceed even on untested hardware revisions (ESS codec / Quad Cortex mini).
    pub allow_untested: bool,
    /// Send `Updater(Install)` automatically once `update.bin` passes `gzip -t` on the unit.
    pub auto_install: bool,
}

#[cfg(feature = "stock-bootstrap")]
impl Default for BootstrapOptions {
    fn default() -> Self {
        Self {
            allow_untested: false,
            auto_install: true,
        }
    }
}

/// Outcome of a stock USB bootstrap transfer.
#[cfg(feature = "stock-bootstrap")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootstrapOutcome {
    /// `update.bin` passed `gzip -t` and is waiting on the unit (user chose `--no-auto-install`).
    ReadyOnUnit,
    /// `sysupdate_run.sh` extracted Step 5 and exited at Step 6; rebooting completes the install.
    StagedRebootRequired,
}

/// Minimal Cortex Control host client for stock CorOS units over USB HID.
pub struct StockClient<T> {
    transport: T,
    reassembler: Reassembler,
    next_request_id: u64,
    #[cfg(feature = "stock-bootstrap")]
    last_keep_alive: Instant,
}

impl<T: HidTransport> StockClient<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            reassembler: Reassembler::new(Limits::default()),
            next_request_id: 1,
            #[cfg(feature = "stock-bootstrap")]
            last_keep_alive: Instant::now() - KEEP_ALIVE_PERIOD,
        }
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);
        id
    }

    /// Encodes and writes one untransformed Cortex Control message over HID.
    #[cfg(feature = "stock-bootstrap")]
    pub fn send(&mut self, message: ControlMessage) -> Result<(), StockError> {
        self.send_message(message).map(|_| ())
    }

    fn send_message(&mut self, mut message: ControlMessage) -> Result<u64, StockError> {
        let request_id = *message
            .request_id_mut()
            .get_or_insert_with(|| self.next_id());
        let limits = CodecLimits {
            max_payload_bytes: 16 * 1024 * 1024,
            ..CodecLimits::default()
        };
        let payload = message.encode(limits)?;
        let envelope = Envelope {
            message_type: message.message_type() as u32,
            transform: 0,
            decompress: 0,
            opaque: [0; 2],
            payload,
        };
        let trace = std::env::var_os("TETRAD_USB_TRACE").is_some();
        if trace {
            eprintln!(
                "[trace] TX type={} ({:?}) len={}",
                envelope.message_type,
                message.message_type(),
                envelope.payload.len()
            );
        }
        for report in envelope.reports(Limits::default())? {
            self.transport.write_report(&report)?;
        }
        Ok(request_id)
    }

    /// Sends an online `KeepAlive (32)` if the periodic renewal interval has elapsed.
    #[cfg(feature = "stock-bootstrap")]
    pub fn maybe_keep_alive(&mut self) -> Result<(), StockError> {
        if self.last_keep_alive.elapsed() >= KEEP_ALIVE_PERIOD {
            self.send_keep_alive()?;
        }
        Ok(())
    }

    #[cfg(feature = "stock-bootstrap")]
    fn send_keep_alive(&mut self) -> Result<(), StockError> {
        self.last_keep_alive = Instant::now();
        self.send(ControlMessage::KeepAlive(KeepAliveMessage {
            action: Some(MessageAction::Update.into()),
            is_online: Some(true),
            ..Default::default()
        }))
    }

    /// Reads the next complete Cortex Control message within `timeout`, ignoring Tetrad `TTRD`
    /// reports and unknown/transformed messages.
    #[cfg(feature = "stock-bootstrap")]
    pub fn recv(&mut self, timeout: Duration) -> Result<Option<ControlMessage>, StockError> {
        let Some(envelope) = self.recv_envelope(timeout, None)? else {
            return Ok(None);
        };
        let limits = CodecLimits {
            max_payload_bytes: MAX_INFLATED_BYTES,
            ..CodecLimits::default()
        };
        Ok(Some(ControlMessage::decode(&envelope, limits)?.message))
    }

    /// Ignore unrelated notifications before decompression or payload decoding.
    fn recv_envelope(
        &mut self,
        timeout: Duration,
        wanted: Option<CortexMessageType>,
    ) -> Result<Option<Envelope>, StockError> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            let wait = left.min(Duration::from_millis(250));
            let Some(report) = self.transport.read_report(wait)? else {
                continue;
            };
            if is_tetrad(&report) {
                continue;
            }
            let envelope = match self.reassembler.push(&report) {
                Ok(Some(env)) => env,
                Ok(None) => continue,
                Err(_) => continue,
            };
            let trace = std::env::var_os("TETRAD_USB_TRACE").is_some();
            if trace {
                eprintln!(
                    "[trace] RX type={} transform={} decompress={} len={}",
                    envelope.message_type,
                    envelope.transform,
                    envelope.decompress,
                    envelope.payload.len()
                );
            }
            if envelope.transform != 0 {
                continue;
            }
            let Ok(kind) = CortexMessageType::try_from(envelope.message_type) else {
                continue;
            };
            if wanted.is_some_and(|wanted| wanted != kind) {
                continue;
            }
            let payload = if envelope.decompress != 0
                && !matches!(
                    kind,
                    CortexMessageType::Version | CortexMessageType::ResetCommsBuffers
                )
                && !envelope.payload.is_empty()
            {
                inflate_bounded(&envelope.payload, MAX_INFLATED_BYTES)?
            } else {
                envelope.payload
            };
            let plain = Envelope {
                message_type: kind as u32,
                transform: 0,
                decompress: 0,
                opaque: envelope.opaque,
                payload,
            };
            return Ok(Some(plain));
        }
    }

    /// (O) Request only the CorOS and hardware fields. This uses one Version READ
    /// without the session setup or keep-alive writes in `connect` and `wait_for`.
    pub fn info(&mut self, timeout: Duration) -> Result<StockInfo, StockError> {
        let request_id = self.send_message(ControlMessage::Version(VersionMessage {
            action: Some(MessageAction::Read.into()),
            // (C) Field presence selects which values to return (`0x2a36d0`).
            zenos_git_hash: Some(String::new()),
            device_type: Some(VersionDeviceType::Qc.into()),
            is_ess: Some(false),
            ..Default::default()
        }))?;
        let deadline = Instant::now() + timeout.min(HANDSHAKE_TIMEOUT);
        while let Some(envelope) = self.recv_envelope(
            deadline.saturating_duration_since(Instant::now()),
            Some(CortexMessageType::Version),
        )? {
            let reply = VersionMessage::decode(&envelope.payload, CodecLimits::default())?.message;
            if reply.action == Some(MessageAction::Update.into())
                // A delayed stock Version reply can omit the request ID.
                && reply.request_id.is_none_or(|id| id == request_id)
                && (reply.zenos_git_hash.is_some() || reply.device_type.is_some() || reply.is_ess.is_some())
            {
                return Ok(StockInfo::from_version(&reply));
            }
        }
        Err(StockError::Timeout("Version reply"))
    }
}

#[cfg(feature = "stock-bootstrap")]
impl<T: HidTransport> StockClient<T> {
    /// Runs the minimal untransformed Cortex Control handshake and returns the unit's
    /// [`DeviceInfo`].
    pub fn connect(&mut self) -> Result<DeviceInfo, StockError> {
        self.send(ControlMessage::ResetCommsBuffers(
            ResetCommsBuffersMessage {
                session_id: Some("tetrad-usb-bootstrap".into()),
                ..Default::default()
            },
        ))?;
        self.send_keep_alive()?;

        // Request Version (10) first for pre-flight hardware & CorOS check.
        self.send(ControlMessage::Version(VersionMessage {
            action: Some(MessageAction::Read.into()),
            ..Default::default()
        }))?;
        let info = self.wait_for(HANDSHAKE_TIMEOUT, "Version reply", |msg| match msg {
            ControlMessage::Version(v) if v.zenos_git_hash.is_some() => {
                Some(DeviceInfo::from_version(&v))
            }
            _ => None,
        })?;

        // ModelRepo (51) READ sets the stock `version` handshake flag (`receivers.rs:558`).
        self.send(ControlMessage::ModelRepo(ModelRepoMessage {
            action: Some(MessageAction::Read.into()),
            ..Default::default()
        }))?;
        self.wait_for(HANDSHAKE_TIMEOUT, "ModelRepo reply", |msg| match msg {
            ControlMessage::ModelRepo(_) => Some(()),
            _ => None,
        })?;

        // Connection (49) completes the 3-flag handshake (`keep_alive && version && connection`).
        self.send(ControlMessage::Connection(ConnectionMessage {
            connected: Some(true),
            ..Default::default()
        }))?;
        self.send_keep_alive()?;
        Ok(info)
    }

    fn wait_for<R>(
        &mut self,
        timeout: Duration,
        label: &'static str,
        mut pick: impl FnMut(ControlMessage) -> Option<R>,
    ) -> Result<R, StockError> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(StockError::Timeout(label));
            }
            self.maybe_keep_alive()?;
            if let Some(msg) = self.recv(left.min(Duration::from_secs(1)))?
                && let Some(found) = pick(msg)
            {
                return Ok(found);
            }
        }
    }

    /// Drives stock `Updater (60)` + `UpdaterForward (61)` to deliver `update_bin` and trigger
    /// `sysupdate_run.sh` Step 5 staging.
    pub fn bootstrap(
        &mut self,
        info: &DeviceInfo,
        version: &str,
        update_bin: &[u8],
        options: BootstrapOptions,
        mut on_progress: impl FnMut(usize, usize),
    ) -> Result<BootstrapOutcome, StockError> {
        info.check_supported(options.allow_untested)?;

        // Clear any stale stock download and force the USB forward transport.
        self.send(ControlMessage::Updater(UpdaterMessage {
            action: Some(MessageAction::Update.into()),
            command: Some(UpdaterCommand::RestartDownloadViaControl.into()),
            ..Default::default()
        }))?;

        let mut download_requested = false;
        let mut downloaded_sent = false;
        let mut install_sent = false;
        let mut last_activity = Instant::now();

        loop {
            if last_activity.elapsed() > UPDATER_TIMEOUT {
                return Err(StockError::Timeout("updater progress"));
            }
            self.maybe_keep_alive()?;
            let Some(msg) = self.recv(Duration::from_millis(500))? else {
                continue;
            };
            match msg {
                ControlMessage::UpdaterForward(fwd) => {
                    last_activity = Instant::now();
                    let req_id = fwd.updater_request_id;
                    let Some(req) = fwd.request else {
                        continue;
                    };
                    // Proto3 omits enum value 0 (`Check`) on the wire.
                    let req_type = req
                        .request_type
                        .unwrap_or(EnumValue::Known(UpdaterForwardRequestType::Check));
                    if std::env::var_os("TETRAD_USB_TRACE").is_some() {
                        eprintln!(
                            "[trace] UpdaterForward id={req_id:?} type={req_type:?} url={:?}",
                            req.url
                        );
                    }
                    match req_type {
                        EnumValue::Known(UpdaterForwardRequestType::Check) => {
                            let body = serde_json::json!({
                                "url": "https://tetrad.local/update.bin",
                                "versionId": format!("Tetrad {version}"),
                                "changelogUrl": "https://tetrad.local/changelog.txt",
                            })
                            .to_string();
                            self.send_updater_chunk(req_id, body.into_bytes(), true, None)?;
                        }
                        EnumValue::Known(UpdaterForwardRequestType::DownloadChangelog) => {
                            let notes = format!(
                                "Tetrad {version}\n\n\
                                 This package stages Tetrad on partition 4 and installs the boot \
                                 hook on the next restart. CorOS and your presets stay untouched.\n\n\
                                 The stock updater screen will show error code 212 at the end — \
                                 that is expected. Restart the unit to start Tetrad."
                            );
                            self.send_updater_chunk(req_id, notes.into_bytes(), true, None)?;
                        }
                        EnumValue::Known(UpdaterForwardRequestType::DownloadUpdateHeader) => {
                            let header = format!(r#"{{"Content-Length":"{}"}}"#, update_bin.len());
                            self.send_updater_chunk(req_id, header.into_bytes(), true, None)?;
                        }
                        EnumValue::Known(UpdaterForwardRequestType::DownloadUpdate) => {
                            let total = update_bin.len();
                            let mut sent = 0usize;
                            let chunks: Vec<&[u8]> = if update_bin.is_empty() {
                                vec![&[]]
                            } else {
                                update_bin.chunks(DOWNLOAD_CHUNK_BYTES).collect()
                            };
                            let last_idx = chunks.len() - 1;
                            for (idx, chunk) in chunks.into_iter().enumerate() {
                                self.maybe_keep_alive()?;
                                let last = idx == last_idx;
                                self.send_updater_chunk(req_id, chunk.to_vec(), last, None)?;
                                sent += chunk.len();
                                on_progress(sent, total);
                                last_activity = Instant::now();
                            }
                            downloaded_sent = true;
                        }
                        _ => {}
                    }
                }
                ControlMessage::Updater(upd) => {
                    last_activity = Instant::now();
                    if std::env::var_os("TETRAD_USB_TRACE").is_some() {
                        eprintln!(
                            "[trace] Updater state={:?} status={:?}",
                            upd.state, upd.status
                        );
                    }
                    if upd.status
                        == Some(EnumValue::Known(
                            UpdaterStatus::NewVersionAvailableToDownload,
                        ))
                        && !download_requested
                        && !downloaded_sent
                    {
                        self.send(ControlMessage::Updater(UpdaterMessage {
                            action: Some(MessageAction::Update.into()),
                            command: Some(UpdaterCommand::CheckAndDownload.into()),
                            ..Default::default()
                        }))?;
                        download_requested = true;
                    } else if upd.status
                        == Some(EnumValue::Known(UpdaterStatus::NewVersionDownloaded))
                        && downloaded_sent
                        && !install_sent
                    {
                        if !options.auto_install {
                            return Ok(BootstrapOutcome::ReadyOnUnit);
                        }
                        self.send(ControlMessage::Updater(UpdaterMessage {
                            action: Some(MessageAction::Update.into()),
                            command: Some(UpdaterCommand::Install.into()),
                            ..Default::default()
                        }))?;
                        install_sent = true;
                    } else if install_sent
                        && matches!(
                            upd.state,
                            Some(EnumValue::Known(
                                UpdaterState::Failed | UpdaterState::Reboot
                            ))
                        )
                    {
                        // Step 6 (RootfsImageMount) exits 212 cleanly after Step 5 staged our
                        // files without touching p1/p2/p3.
                        return Ok(BootstrapOutcome::StagedRebootRequired);
                    } else if !install_sent
                        && upd.state == Some(EnumValue::Known(UpdaterState::Failed))
                    {
                        return Err(StockError::UpdateFailed);
                    }
                }
                _ => {}
            }
        }
    }

    fn send_updater_chunk(
        &mut self,
        updater_request_id: Option<u64>,
        payload: Vec<u8>,
        is_last_chunk: bool,
        error_code: Option<i32>,
    ) -> Result<(), StockError> {
        self.send(ControlMessage::UpdaterForward(UpdaterForwardMessage {
            action: Some(MessageAction::Update.into()),
            updater_request_id,
            response: Some(UpdaterForwardResponse {
                payload: Some(payload),
                is_last_chunk: Some(is_last_chunk),
                error_code,
            }),
            ..Default::default()
        }))
    }
}

fn inflate_bounded(input: &[u8], limit: usize) -> Result<Vec<u8>, StockError> {
    let reader: Box<dyn Read + '_> = if input.starts_with(&[0x1f, 0x8b]) {
        Box::new(GzDecoder::new(input))
    } else {
        Box::new(ZlibDecoder::new(input))
    };
    let mut out = Vec::new();
    let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    reader
        .take(cap)
        .read_to_end(&mut out)
        .map_err(|e| StockError::Inflate(e.to_string()))?;
    if out.len() > limit {
        return Err(StockError::Inflate(format!("exceeds {limit} bytes")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use tetrad_control::codecs::UpdaterForwardRequest;
    use tetrad_control::device::{DeviceModel, DeviceResult, VersionExchange};
    use tetrad_control::link::{ControlLink, LinkLimits, Notification};
    use tetrad_control::pipeline::Stages;
    use tetrad_control::session::{KEEP_ALIVE_INTERVAL, Session};

    use super::*;

    /// In-memory HID transport backed directly by `tetrad_control::link::ControlLink`, proving
    /// wire-level compatibility with the real stock Cortex Control state machine.
    struct FakeStockUnit {
        link: ControlLink,
        model: FakeDeviceModel,
        to_host: VecDeque<[u8; REPORT_BYTES]>,
        from_host: Vec<[u8; REPORT_BYTES]>,
        now: Duration,
        expected_len: usize,
        received_bin: Vec<u8>,
        forward_stage: u8,
    }

    #[derive(Default)]
    struct FakeDeviceModel {
        restart_requested: bool,
        download_requested: bool,
        install_requested: bool,
        last_forward_payload: Vec<u8>,
        last_forward_done: bool,
    }

    impl DeviceModel for FakeDeviceModel {
        fn version_info(&mut self) -> DeviceResult<VersionMessage> {
            Ok(VersionMessage {
                zenos_git_hash: Some("4.1.1".into()),
                device_type: Some(VersionDeviceType::Qc.into()),
                is_ess: Some(false),
                device_serial_number: Some("QC-TEST-01".into()),
                ..Default::default()
            })
        }

        fn begin_version_exchange(
            &mut self,
            _request: &VersionMessage,
        ) -> DeviceResult<VersionExchange> {
            Ok(VersionExchange::Ready)
        }

        fn model_repo(&mut self) -> DeviceResult<Vec<u8>> {
            Ok(b"<ModelRepo/>".to_vec())
        }

        fn updater(&mut self, request: &UpdaterMessage) -> DeviceResult<Option<UpdaterMessage>> {
            match request.command {
                Some(EnumValue::Known(UpdaterCommand::RestartDownloadViaControl)) => {
                    self.restart_requested = true;
                }
                Some(EnumValue::Known(UpdaterCommand::CheckAndDownload)) => {
                    self.download_requested = true;
                }
                Some(EnumValue::Known(UpdaterCommand::Install)) => {
                    self.install_requested = true;
                }
                _ => {}
            }
            Ok(None)
        }

        fn forward_response(&mut self, message: ControlMessage, last: bool) -> DeviceResult<()> {
            if let ControlMessage::UpdaterForward(m) = message
                && let Some(resp) = m.response
            {
                assert!(
                    resp.error_code.unwrap_or(0) == 0,
                    "stock Qt expects error_code 0/None on success, got {:?}",
                    resp.error_code
                );
                if let Some(chunk) = resp.payload {
                    self.last_forward_payload.extend_from_slice(&chunk);
                }
                self.last_forward_done = last;
            }
            Ok(())
        }
    }

    impl FakeStockUnit {
        fn new() -> Self {
            let session = Session::new(Duration::ZERO, KEEP_ALIVE_INTERVAL).unwrap();
            let link = ControlLink::new(session, LinkLimits::default());
            Self {
                link,
                model: FakeDeviceModel::default(),
                to_host: VecDeque::new(),
                from_host: Vec::new(),
                now: Duration::from_secs(1),
                expected_len: 0,
                received_bin: Vec::new(),
                forward_stage: 0,
            }
        }

        fn push_notify(&mut self, msg: ControlMessage) {
            let out = self
                .link
                .notify(
                    Notification::Update(msg),
                    self.now,
                    &mut self.model,
                    Stages::default(),
                )
                .unwrap();
            self.to_host.extend(out.reports);
        }

        fn drive_updater(&mut self) {
            if self.model.restart_requested && self.forward_stage == 0 {
                self.model.restart_requested = false;
                self.forward_stage = 1;
                self.send_forward(1, UpdaterForwardRequestType::Check);
            }
            if self.model.last_forward_done {
                self.model.last_forward_done = false;
                let data = std::mem::take(&mut self.model.last_forward_payload);
                match self.forward_stage {
                    1 => {
                        let json: serde_json::Value = serde_json::from_slice(&data).unwrap();
                        assert!(json.get("url").is_some());
                        self.forward_stage = 2;
                        self.send_forward(2, UpdaterForwardRequestType::DownloadChangelog);
                    }
                    2 => {
                        assert!(String::from_utf8_lossy(&data).contains("Tetrad"));
                        self.forward_stage = 20;
                        // Stock CorOS 4.1.1 notifies NewVersionAvailableToDownload after check and
                        // waits for CheckAndDownload before requesting the update header.
                        self.push_notify(ControlMessage::Updater(UpdaterMessage {
                            action: Some(MessageAction::Update.into()),
                            status: Some(UpdaterStatus::NewVersionAvailableToDownload.into()),
                            state: Some(UpdaterState::Idle.into()),
                            ..Default::default()
                        }));
                    }
                    3 => {
                        let json: serde_json::Value = serde_json::from_slice(&data).unwrap();
                        self.expected_len = json["Content-Length"]
                            .as_str()
                            .expect("stock Qt parses Content-Length as a JSON string")
                            .parse()
                            .unwrap();
                        self.forward_stage = 4;
                        self.send_forward(4, UpdaterForwardRequestType::DownloadUpdate);
                    }
                    4 => {
                        self.received_bin = data;
                        assert_eq!(self.received_bin.len(), self.expected_len);
                        self.forward_stage = 5;
                        self.push_notify(ControlMessage::Updater(UpdaterMessage {
                            action: Some(MessageAction::Update.into()),
                            status: Some(UpdaterStatus::NewVersionDownloaded.into()),
                            state: Some(UpdaterState::Idle.into()),
                            ..Default::default()
                        }));
                    }
                    _ => {}
                }
            }
            if self.model.download_requested && self.forward_stage == 20 {
                self.model.download_requested = false;
                self.forward_stage = 3;
                self.send_forward(3, UpdaterForwardRequestType::DownloadUpdateHeader);
            }
            if self.model.install_requested {
                self.model.install_requested = false;
                // Emulate sysupdate_run.sh Step 6 exit 212 -> UpdaterState::Failed.
                self.push_notify(ControlMessage::Updater(UpdaterMessage {
                    action: Some(MessageAction::Update.into()),
                    state: Some(UpdaterState::Failed.into()),
                    ..Default::default()
                }));
            }
        }

        fn send_forward(&mut self, id: u64, req_type: UpdaterForwardRequestType) {
            // Proto3 omits enum value 0 (`Check`) on the wire.
            let wire_type = if req_type == UpdaterForwardRequestType::Check {
                None
            } else {
                Some(req_type.into())
            };
            let msg = ControlMessage::UpdaterForward(UpdaterForwardMessage {
                action: Some(MessageAction::Update.into()),
                updater_request_id: Some(id),
                request: Some(UpdaterForwardRequest {
                    request_type: wire_type,
                    url: Some("https://tetrad.local/update.bin".into()),
                    timeout: Some(60_000),
                    ..Default::default()
                }),
                ..Default::default()
            });
            let out = self
                .link
                .notify(
                    Notification::Forward(msg),
                    self.now,
                    &mut self.model,
                    Stages::default(),
                )
                .unwrap();
            self.to_host.extend(out.reports);
        }
    }

    impl HidTransport for FakeStockUnit {
        fn write_report(&mut self, report: &[u8; REPORT_BYTES]) -> Result<(), StockError> {
            self.from_host.push(*report);
            self.now += Duration::from_millis(5);
            let out = self
                .link
                .receive_report(report, self.now, &mut self.model, Stages::default())
                .unwrap();
            self.to_host.extend(out.reports);
            self.drive_updater();
            Ok(())
        }

        fn read_report(
            &mut self,
            _timeout: Duration,
        ) -> Result<Option<[u8; REPORT_BYTES]>, StockError> {
            Ok(self.to_host.pop_front())
        }
    }

    #[test]
    fn info_writes_one_version_read_without_a_session() {
        let mut client = StockClient::new(FakeStockUnit::new());
        let info = client.info(Duration::from_secs(1)).unwrap();
        assert_eq!(
            info.to_string(),
            "CorOS 4.1.1\nHardware: Quad Cortex\nESS codec: no\nUSB bootstrap: supported"
        );
        assert!(!client.transport.link.session().connected());
        let [report] = client.transport.from_host.as_slice() else {
            panic!("expected exactly one outgoing report");
        };
        let envelope = Reassembler::new(Limits::default())
            .push(report)
            .unwrap()
            .unwrap();
        let decoded = ControlMessage::decode(&envelope, CodecLimits::default()).unwrap();
        assert_eq!(
            decoded.message,
            ControlMessage::Version(VersionMessage {
                action: Some(MessageAction::Read.into()),
                request_id: Some(1),
                zenos_git_hash: Some(String::new()),
                device_type: Some(VersionDeviceType::Qc.into()),
                is_ess: Some(false),
                ..Default::default()
            })
        );
    }

    #[test]
    fn info_accepts_an_unnumbered_4_2_reply_without_guessing_default_hardware() {
        let mut unit = FakeStockUnit::new();
        let reply = VersionMessage {
            action: Some(MessageAction::Update.into()),
            zenos_git_hash: Some("4.2.0".into()),
            device_serial_number: Some("PRIVATE".into()),
            custom_name: Some("PRIVATE".into()),
            mac_address: Some("PRIVATE".into()),
            ..Default::default()
        };
        for message in [
            VersionMessage {
                request_id: Some(2),
                zenos_git_hash: Some("4.1.0".into()),
                ..reply.clone()
            },
            VersionMessage {
                action: Some(MessageAction::Read.into()),
                zenos_git_hash: Some("4.1.0".into()),
                ..reply.clone()
            },
            reply,
        ] {
            let envelope = Envelope {
                message_type: CortexMessageType::Version as u32,
                transform: 0,
                decompress: 0,
                opaque: [0; 2],
                payload: message.encode(CodecLimits::default()).unwrap(),
            };
            unit.to_host
                .extend(envelope.reports(Limits::default()).unwrap());
        }
        let mut client = StockClient::new(unit);
        let info = client.info(Duration::from_secs(1)).unwrap();
        assert_eq!(
            info.to_string(),
            "CorOS 4.2.0\nHardware: unknown\nESS codec: unknown\nUSB bootstrap: supported CorOS, hardware unconfirmed"
        );
        assert!(!format!("{info:?}").contains("PRIVATE"));
        assert_eq!(client.transport.from_host.len(), 1);
    }

    #[test]
    fn info_never_prints_arbitrary_version_text_or_assumes_unknown_devices_are_qc() {
        for text in ["4.2.0\x1b[2J", "4.2.0\nPRIVATE", "4.2.0+PRIVATE", "PRIVATE"] {
            let info = StockInfo::from_version(&VersionMessage {
                zenos_git_hash: Some(text.into()),
                device_type: Some(EnumValue::Unknown(17)),
                is_ess: Some(true),
                ..Default::default()
            });
            assert_eq!(
                info.to_string(),
                "CorOS unknown\nHardware: unknown\nESS codec: yes\nUSB bootstrap: unknown CorOS version"
            );
        }
    }

    #[test]
    fn a_supported_coros_version_alone_does_not_confirm_the_hardware() {
        let mut reply = VersionMessage {
            zenos_git_hash: Some("4.1.1".into()),
            ..Default::default()
        };
        let info = StockInfo::from_version(&reply);
        assert!(
            info.to_string()
                .ends_with("supported CorOS, hardware unconfirmed")
        );
        reply.device_type = Some(VersionDeviceType::Atma.into());
        assert_eq!(
            StockInfo::from_version(&reply).to_string(),
            "CorOS 4.1.1\nHardware: Quad Cortex mini\nESS codec: unknown\nUSB bootstrap: untested hardware"
        );
    }

    #[test]
    fn an_info_timeout_does_not_retry_or_send_a_keep_alive() {
        let mut client = StockClient::new(FakeStockUnit::new());
        assert!(matches!(
            client.info(Duration::ZERO),
            Err(StockError::Timeout(_))
        ));
        assert_eq!(client.transport.from_host.len(), 1);
    }

    #[test]
    #[cfg(feature = "stock-bootstrap")]
    fn full_handshake_and_chunked_updater_bootstrap_round_trip() {
        let unit = FakeStockUnit::new();
        let mut client = StockClient::new(unit);

        let info = client.connect().unwrap();
        assert_eq!(info.coros_version, "4.1.1");
        assert!(!info.is_atma);
        assert!(!info.is_ess);
        assert!(client.transport.link.session().connected());

        // Multi-chunk synthetic payload (> DOWNLOAD_CHUNK_BYTES).
        let payload: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
        let mut seen_progress = Vec::new();
        let outcome = client
            .bootstrap(
                &info,
                "0.1.0",
                &payload,
                BootstrapOptions::default(),
                |sent, total| seen_progress.push((sent, total)),
            )
            .unwrap();

        assert_eq!(outcome, BootstrapOutcome::StagedRebootRequired);
        assert_eq!(client.transport.received_bin, payload);
        assert_eq!(seen_progress.last(), Some(&(payload.len(), payload.len())));
        assert!(seen_progress.len() >= 3);
    }

    #[test]
    #[cfg(feature = "stock-bootstrap")]
    fn preflight_rejects_unsupported_coros_and_untested_hardware() {
        let ok_420 = DeviceInfo {
            coros_version: "4.2.0".into(),
            is_atma: false,
            is_ess: false,
            serial: None,
            kernel: None,
        };
        assert!(ok_420.check_supported(false).is_ok());

        let bad_os = DeviceInfo {
            coros_version: "4.3.0".into(),
            is_atma: false,
            is_ess: false,
            serial: None,
            kernel: None,
        };
        assert!(matches!(
            bad_os.check_supported(true),
            Err(StockError::UnsupportedCorOs(_))
        ));

        let ess = DeviceInfo {
            coros_version: "4.1.1".into(),
            is_atma: false,
            is_ess: true,
            serial: None,
            kernel: None,
        };
        assert!(matches!(
            ess.check_supported(false),
            Err(StockError::UntestedHardware(_))
        ));
        assert!(ess.check_supported(true).is_ok());
    }
}
