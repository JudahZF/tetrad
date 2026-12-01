//! SSH view model (owned, Tetrad): the application fills [`SshView`]; the Settings › Tetrad › SSH
//! page shows it and answers with [`crate::UiCommand::SetSsh`], [`crate::UiCommand::SetSshPassword`]
//! and [`crate::UiCommand::ClearSshPassword`].

/// Summary of one authorized OpenSSH public key (no private material).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshKeyView {
    pub algorithm: String,
    pub fingerprint: String,
    pub comment: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshView {
    /// Whether the application has loaded the persisted SSH state yet.
    pub loaded: bool,
    /// Saved SSH switch (`enabled` in `/media/p4/tetrad/ssh.json`).
    pub enabled: bool,
    /// Saved password login switch (`password_auth` in `/media/p4/tetrad/ssh.json`).
    pub password_auth: bool,
    /// Whether a salted root SSH password hash is stored on partition 4.
    pub password_set: bool,
    /// Whether `sshd` is currently running.
    pub running: bool,
    /// Whether an SSH apply/password job is running on the service worker.
    pub busy: bool,
    /// Wi-Fi IPv4 lease address when connected, shown as `ssh root@<address>`.
    pub address: Option<String>,
    /// Authorized SSH public keys on the unit.
    pub keys: Vec<SshKeyView>,
    /// Last error or status message, if any.
    pub status: Option<String>,
}

impl SshView {
    /// Whether at least one login method is configured and usable.
    pub fn can_enable(&self) -> bool {
        self.loaded
            && !self.busy
            && (!self.keys.is_empty() || (self.password_set && self.password_auth))
    }
}
