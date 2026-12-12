//! Extensions view models and commands. The application fills [`ExtensionsView`]; the
//! Extensions settings pages show it and answer with [`ExtensionCommand`]s. The UI never
//! decides trust, installation or extension state; it shows what the host reports.

/// Everything the Extensions pages show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExtensionsView {
    pub installed: Vec<InstalledExtension>,
    /// Catalog entries from every enabled source that are not installed, source-labelled.
    pub available: Vec<AvailableExtension>,
    pub sources: Vec<ExtensionSource>,
    /// A repository waiting for the user to trust its signing key.
    pub pending_trust: Option<PendingTrust>,
    /// Only the unit can approve new access, for the exact package shown here.
    pub pending_review: Option<ExtensionReview>,
    /// A host action that needs consent on the unit.
    pub pending_confirm: Option<ExtensionConfirmation>,
    /// Eligible blocks in the working preset, shared by all extension pickers.
    pub target_blocks: Vec<ExtensionTargetBlock>,
    /// The running job or the last result, such as "Installing MIDI Mapper…".
    pub status: Option<String>,
    /// A repository job (refresh, install, update, trust) is running.
    pub busy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionConfirmation {
    pub key: String,
    pub name: String,
    pub message: String,
    pub request: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionReview {
    pub key: String,
    pub name: String,
    pub version: String,
    pub permissions: Vec<String>,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionTargetBlock {
    /// Opaque host handle for the current site and model.
    pub id: String,
    pub name: String,
    pub location: String,
    pub bypass: bool,
    pub parameters: Vec<crate::MappingParameter>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionTarget {
    pub id: String,
    pub label: String,
    /// True for a bypass target. Otherwise the player chooses a parameter.
    pub bypass: bool,
    pub assigned: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstalledExtension {
    /// Stable host key of the installation, `owner/repo:extension.id`.
    pub key: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// `owner/repo`; the default repository is labelled by the host, not the catalog.
    pub source: String,
    pub enabled: bool,
    pub state: ExtensionState,
    /// A newer version in the source's catalog.
    pub update: Option<String>,
    /// While this installation is on: the other repositories ("Default" or `owner/repo`) whose
    /// installation of the same extension is on too. Each adds the same blocks twice.
    pub duplicates: Vec<String>,
    /// Command buttons the extension registered.
    pub commands: Vec<ExtensionButton>,
    pub widgets: Vec<ExtensionWidget>,
    pub permissions: Vec<String>,
    pub targets: Vec<ExtensionTarget>,
    pub settings: Vec<ExtensionSetting>,
    /// Bounded text lines the extension set with `ui.status`.
    pub status_lines: Vec<String>,
    /// The DSP blocks of the package and whether each one is ready to play.
    pub blocks: Vec<ExtensionBlock>,
    /// The newest log lines, oldest first.
    pub log: Vec<String>,
    /// Names of the themes it adds to Settings → Appearance.
    pub themes: Vec<String>,
    /// The footswitch mode it adds.
    pub footswitch_mode: Option<ExtensionMode>,
    /// The button label of its program, such as "Play DOOM".
    pub app: Option<String>,
}

/// The footswitch mode of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionMode {
    /// "Custom".
    pub name: String,
    /// "4 pages · Bank Up switches to it", or why the mode is not used.
    pub detail: String,
    /// This installation provides the Custom mode now: its EDIT button opens the editor.
    pub provides: bool,
}

/// One community DSP block of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionBlock {
    /// The picker name, such as "Saturator".
    pub name: String,
    /// "Guitar Overdrive · 4% DSP" when it is ready, or why it is not.
    pub detail: String,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionState {
    /// This version cannot run on the current host.
    UpdateRequired,
    Disabled,
    Starting,
    Running,
    /// Stopped after a fault; RETRY starts a new session.
    Faulted(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionButton {
    pub id: String,
    pub label: String,
}

/// A small, host-rendered control on the extension detail page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionWidget {
    Label(String),
    Button {
        id: String,
        label: String,
    },
    Slider {
        id: String,
        label: String,
        value: u8,
    },
}

/// One manifest-declared setting with its current value.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionSetting {
    pub key: String,
    pub label: String,
    pub value: ExtensionSettingValue,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExtensionSettingValue {
    /// Pick one of `options` (labels); `selected` indexes them.
    Choice {
        options: Vec<String>,
        selected: usize,
    },
    Toggle(bool),
    Number {
        value: i64,
        min: i64,
        max: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableExtension {
    /// `owner/repo`.
    pub source: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// The repositories ("Default" or `owner/repo`) that have this extension installed and on.
    /// Installed from here too, it would add the same blocks, themes and handlers twice.
    pub duplicates: Vec<String>,
    /// It brings a program. The program runs as its own user: it can read the unit's files but
    /// not change Tetrad, the stock files or the settings.
    pub app: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionSource {
    /// `owner/repo`.
    pub repository: String,
    /// The bundled default repository (host-labelled).
    pub default: bool,
    pub enabled: bool,
    /// Key fingerprint shown to the user, such as `3f2a 9c01 …`.
    pub fingerprint: String,
    /// "Up to date", "Not refreshed", "Refresh failed: …".
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTrust {
    pub repository: String,
    pub fingerprint: String,
}

/// A user request from the Extensions pages. The host validates every one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionCommand {
    /// Fetch every enabled source's catalog.
    Refresh,
    Install {
        source: String,
        id: String,
    },
    Update {
        key: String,
    },
    UpdateAll,
    Review {
        key: String,
        digest: String,
        approve: bool,
    },
    Confirm {
        key: String,
        request: u64,
        accept: bool,
    },
    Widget {
        key: String,
        id: String,
        /// Slider percent on release or 100 for a button press.
        value: u8,
    },
    SetTarget {
        key: String,
        target: String,
        /// Opaque block handle and control. None clears this assignment.
        binding: Option<(String, crate::BlockTarget)>,
    },
    SetEnabled {
        key: String,
        enabled: bool,
    },
    /// Remove the installation; its settings and storage stay.
    Remove {
        key: String,
    },
    /// Start a faulted extension again.
    Retry {
        key: String,
    },
    Run {
        key: String,
        command: String,
    },
    /// Start the extension's program.
    Launch {
        key: String,
    },
    SetSetting {
        key: String,
        setting: String,
        value: ExtensionSettingInput,
    },
    /// `owner/repo` or its GitHub HTTPS URL; the host fetches its key and asks for trust.
    AddSource {
        repository: String,
    },
    /// The answer to [`ExtensionsView::pending_trust`].
    TrustSource {
        repository: String,
        trust: bool,
    },
    SetSourceEnabled {
        repository: String,
        enabled: bool,
    },
    RemoveSource {
        repository: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionSettingInput {
    Choice(usize),
    Toggle(bool),
    Number(i64),
}
