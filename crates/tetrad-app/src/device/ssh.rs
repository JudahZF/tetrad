//! Settings › Tetrad › SSH (owned, Tetrad; docs/usb.md): the device side of root SSH access,
//! authorized keys and password authentication.
//!
//! All filesystem and `sshd` work runs off the device loop on the system service worker
//! ([`ServiceJob::Ssh`]). Passwords cross threads only inside [`Secret`], are hashed with salted
//! SHA-512 crypt (`$6$`) before touching disk, and never appear in logs or support files.

use tetrad_services::exec::Secret;
use tetrad_services::ssh::{SshConfig, SshState};
use tetrad_ui::{SshKeyView, SshView};

use super::platform::Platform;
use super::services::{ServiceJob, SshJob, SshNotice};
use super::{Device, Effect, Subsystem};

#[derive(Debug, Default)]
pub struct Ssh {
    /// Initial load was dispatched (at the first preset load, as `Remote` and `BootSelector`).
    started: bool,
    /// First worker result arrived.
    loaded: bool,
    /// A worker job is in flight.
    busy: bool,
    state: SshState,
    status: Option<String>,
}

impl Ssh {
    pub fn view(&self, address: Option<&str>) -> SshView {
        SshView {
            loaded: self.loaded,
            enabled: self.state.config.enabled,
            password_auth: self.state.config.password_auth,
            password_set: self.state.password_set,
            running: self.state.running,
            busy: self.busy,
            address: address.map(str::to_owned),
            keys: self
                .state
                .keys
                .iter()
                .map(|k| SshKeyView {
                    algorithm: k.algorithm.clone(),
                    fingerprint: k.fingerprint.clone(),
                    comment: k.comment.clone(),
                })
                .collect(),
            status: self.status.clone(),
        }
    }

    /// Redacted summary for the support file (never includes passwords, hashes or keys).
    pub fn support_lines(&self) -> Vec<String> {
        vec![
            format!("loaded: {}", self.loaded),
            format!("enabled: {}", self.state.config.enabled),
            format!("running: {}", self.state.running),
            format!("password_auth: {}", self.state.config.password_auth),
            format!("password_set: {}", self.state.password_set),
            format!("keys: {}", self.state.keys.len()),
        ]
    }
}

impl<P: Platform> Device<P> {
    /// Dispatches the initial SSH state load once at the first preset load. If persisted
    /// `ssh.json` has `enabled: true`, the worker starts `sshd` automatically.
    pub(super) fn load_ssh(&mut self) -> Vec<Effect> {
        if self.options.is_bringup() || std::mem::replace(&mut self.bridges.ssh.started, true) {
            return Vec::new();
        }
        self.bridges.ssh.busy = true;
        vec![Effect::Service(ServiceJob::Ssh(SshJob::Load))]
    }

    pub(super) fn set_ssh(&mut self, enabled: bool, password_auth: bool) -> Vec<Effect> {
        if self.bridges.ssh.busy {
            return Vec::new();
        }
        self.bridges.ssh.busy = true;
        self.bridges.ssh.status = None;
        vec![Effect::Service(ServiceJob::Ssh(SshJob::Apply(SshConfig {
            enabled,
            password_auth,
        })))]
    }

    pub(super) fn set_ssh_password(&mut self, password: Secret) -> Vec<Effect> {
        if self.bridges.ssh.busy {
            return Vec::new();
        }
        self.bridges.ssh.busy = true;
        self.bridges.ssh.status = None;
        vec![Effect::Service(ServiceJob::Ssh(SshJob::SetPassword(
            password,
        )))]
    }

    pub(super) fn clear_ssh_password(&mut self) -> Vec<Effect> {
        if self.bridges.ssh.busy {
            return Vec::new();
        }
        self.bridges.ssh.busy = true;
        self.bridges.ssh.status = None;
        vec![Effect::Service(ServiceJob::Ssh(SshJob::ClearPassword))]
    }

    pub(super) fn on_ssh_notice(&mut self, notice: SshNotice) {
        self.bridges.ssh.loaded = true;
        self.bridges.ssh.busy = false;
        if let Some(state) = notice.state {
            self.bridges.ssh.state = state;
        }
        match notice.error {
            None => {
                self.bridges.ssh.status = None;
            }
            Some(error) => {
                self.bridges.ssh.status = Some(error.clone());
                self.notice(Subsystem::Settings, format!("SSH: {error}"));
            }
        }
    }
}
