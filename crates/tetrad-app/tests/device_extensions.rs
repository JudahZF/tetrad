//! Extensions end to end on the simulated device: a signed GitHub-style repository served by a
//! fake fetcher, the trust flow, install, a real QuickJS runner on a thread, MIDI on a reserved
//! channel turning into a stored preset edit, persistence, and an offline restart. The bridge
//! alone: declared triggers and the firings it hands to the device.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use common::{Media, STOCK, Sim, light_preset};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;
use tetrad_app::device::actions::Action;
use tetrad_app::device::extensions::{
    Capabilities, Extensions, FiredTrigger, Installation, LocalBackend, RunState,
};
use tetrad_app::device::platform::{Input, TouchSample};
use tetrad_app::device::ui::UiInput;
use tetrad_app::device::{Device, Event};
use tetrad_engine::{Column, Row, Site, Slot};
use tetrad_extensions::catalog::sha256_hex;
use tetrad_extensions::package::{AppFile, Package};
use tetrad_extensions::repository::{Fetch, FetchError};
use tetrad_hal::hal::Event as HalEvent;
use tetrad_hal::node::Element;
use tetrad_midi::{Channel, MidiMessage, U7};
use tetrad_services::fake::MemFiles;
use tetrad_settings::controls::FootswitchMode;
use tetrad_ui::{
    Control, ExtensionCommand, ExtensionState, ExtensionsView, GridPosition, InputEvent,
    ParamControl,
};

const SOURCE: &str = "tester/exts";
const KEY: &str = "tester/exts:test.mapper";

/// Maps CC on its configured channel to GAIN of the Light block in row 1, column 3, and
/// remembers the last value in its storage. Reports native control changes on its status line.
const MODULE: &str = r#"
export default {
  setup({ settings, midi }) {
    midi.reserveChannel(settings.channel);
  },
  on: {
    async midiMessage({ event, controls, storage, ui }) {
      if (event.kind !== "cc") return;
      const blocks = await controls.blocks({ limit: 32 });
      const light = blocks.find((b) => b.site === "slot" && b.row === 0 && b.column === 2 && b.model === 1);
      await light.parameters.find((p) => p.index === 0).setNormalized(event.value / 127);
      await storage.set("last", event.value);
      await ui.status(`CC ${event.controller} = ${event.value}`);
    },
    async controlChanged({ event, ui }) {
      await ui.status(`${event.binding.control.kind} = ${event.value}`);
    },
  },
};
"#;

/// URL → body, shared with the worker thread.
#[derive(Clone, Default)]
struct Web(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl Fetch for Web {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Vec<u8>, FetchError> {
        match self.0.lock().unwrap().get(url) {
            Some(body) if body.len() > max_bytes => Err(FetchError::TooLarge(max_bytes)),
            Some(body) => Ok(body.clone()),
            None => Err(FetchError::NotFound),
        }
    }
}

/// A signed repository at `SOURCE` with one release of `test.mapper` ([`MODULE`]).
fn repository() -> Web {
    repository_with(
        MODULE,
        &["midiReceive", "controlsRead", "controlsEdit", "storage"],
    )
}

/// [`repository`] with another module and capabilities.
fn repository_with(module: &str, capabilities: &[&str]) -> Web {
    repository_of(
        json!({
        "id": "test.mapper",
        "name": "Test Mapper",
        "version": "1.0.0",
        "description": "Maps CC to gain.",
        "api": 10,
        "capabilities": capabilities,
        "triggers":if capabilities.contains(&"triggers"){json!([{"id":"midi","label":"Ch 3"}])}else{json!([])},
        "settings": [{
            "key": "channel",
            "label": "MIDI channel",
            "kind": "choice",
            "options": [{ "value": 2, "label": "2" }, { "value": 3, "label": "3" }],
            "default": 0
        }]
        }),
        Some(module),
    )
}

/// A signed repository at `SOURCE` with one release of `test.mapper` 1.0.0: `manifest` (its
/// ID, name, version and description as above) and `module`.
fn repository_of(manifest: serde_json::Value, module: Option<&str>) -> Web {
    repository_of_page(manifest, module, None)
}

/// [`repository_of`] with the HTML of a Remote tab in the package.
fn repository_of_page(
    manifest: serde_json::Value,
    module: Option<&str>,
    page: Option<&str>,
) -> Web {
    repository_of_files(manifest, module, page, &[])
}

/// [`repository_of_page`] with program files, served as release assets next to the package.
fn repository_of_files(
    manifest: serde_json::Value,
    module: Option<&str>,
    page: Option<&str>,
    app_files: &[(&str, &[u8])],
) -> Web {
    let api = manifest["api"].clone();
    let app = manifest.get("app").is_some();
    let package = Package {
        manifest: serde_json::from_value(manifest).unwrap(),
        module: module.map(Into::into),
        blocks: Default::default(),
        remote_page: page.map(Into::into),
        app_files: (app_files.iter())
            .map(|(name, bytes)| AppFile {
                name: (*name).into(),
                size: bytes.len() as u64,
                sha256: sha256_hex(bytes),
            })
            .collect(),
    }
    .encode()
    .unwrap();
    let catalog = serde_json::to_vec(&json!({
        "format": 1,
        "extensions": [{
            "id": "test.mapper",
            "name": "Test Mapper",
            "version": "1.0.0",
            "description": "Maps CC to gain.",
            "api": api,
            "asset": {
                "tag": "v1",
                "name": "test.mapper-1.0.0.tetradext",
                "size": package.len(),
                "sha256": sha256_hex(&package),
            },
            "app": app,
        }]
    }))
    .unwrap();
    let key = SigningKey::from_bytes(&[7; 32]);
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let raw = |file: &str| format!("https://raw.githubusercontent.com/{SOURCE}/HEAD/{file}");
    let web = Web::default();
    let mut files = web.0.lock().unwrap();
    files.insert(raw("tetrad-extensions.json"), catalog.clone());
    let signature = key.sign(&catalog).to_bytes();
    files.insert(raw("tetrad-extensions.sig"), b64(&signature).into_bytes());
    files.insert(
        raw("tetrad-extensions.pub"),
        b64(key.verifying_key().as_bytes()).into_bytes(),
    );
    files.insert(
        format!("https://github.com/{SOURCE}/releases/download/v1/test.mapper-1.0.0.tetradext"),
        package,
    );
    for (name, bytes) in app_files {
        files.insert(
            format!("https://github.com/{SOURCE}/releases/download/v1/test.mapper-1.0.0.{name}"),
            bytes.to_vec(),
        );
    }
    drop(files);
    web
}

/// Serves every file of `SOURCE` in `web` again under `to`.
fn mirror(web: &Web, to: &str) {
    let mut files = web.0.lock().unwrap();
    let copies: Vec<_> = (files.iter())
        .map(|(url, body)| (url.replace(SOURCE, to), body.clone()))
        .collect();
    files.extend(copies);
}

fn boot(media: Media, web: Web) -> (Device<Sim>, Media) {
    boot_over(media, web, MemFiles::default())
}

/// [`boot`] over the service files `files`.
fn boot_over(media: Media, web: Web, files: MemFiles) -> (Device<Sim>, Media) {
    let root = media.0.join("tetrad/extensions");
    let backend = LocalBackend::threads().with_worker(root, web);
    let (mut device, _log, media) = common::boot_extensions(media, backend, files);
    while !device.state().splash_dismissed {
        assert!(device.step().is_none());
    }
    (device, media)
}

fn view(device: &Device<Sim>) -> ExtensionsView {
    device.bridges().extensions.view(device.state())
}

/// Steps the device (runners and the store worker are real threads) until `done` holds.
fn pump(device: &mut Device<Sim>, what: &str, done: impl Fn(&Device<Sim>) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(device) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {:#?}",
            view(device)
        );
        assert!(device.step().is_none());
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn state_of(device: &Device<Sim>) -> Option<ExtensionState> {
    let view = view(device);
    let installed = view.installed.iter().find(|e| e.key == KEY)?;
    Some(installed.state.clone())
}

fn gain(device: &Device<Sim>) -> f32 {
    let current = device.state().current.as_ref().unwrap();
    let site = Site::Slot(Slot {
        row: Row::new(0).unwrap(),
        column: Column::new(2).unwrap(),
    });
    let block = current.deployment.layout().instance(site).unwrap();
    block.params[0].at(current.deployment.scene())
}

fn midi(device: &Device<Sim>, bytes: &[u8]) {
    let inputs = device.platform().inputs.clone();
    inputs
        .borrow_mut()
        .extend((bytes.iter()).map(|&byte| Input::MidiByte {
            byte,
            at: Duration::ZERO,
        }));
}

/// Approves the access that the fresh install of `key` asks for, on the unit. Nothing of it runs
/// before.
fn approve(device: &mut Device<Sim>, key: &str) {
    pump(device, "the review", |d| {
        view(d)
            .pending_review
            .is_some_and(|review| review.key == key)
    });
    let review = view(device).pending_review.unwrap();
    assert!(!review.permissions.is_empty());
    assert!(
        (view(device).installed.iter())
            .filter(|e| e.key == key)
            .all(|e| e.state != ExtensionState::Running),
        "it ran before the review"
    );
    device.push(Event::Extensions(ExtensionCommand::Review {
        key: review.key,
        digest: review.digest,
        approve: true,
    }));
}

/// Adds and trusts `SOURCE`, installs `test.mapper`, approves its access and waits until it runs.
fn install(device: &mut Device<Sim>) {
    install_id(device, "test.mapper");
}

fn install_id(device: &mut Device<Sim>, id: &str) {
    let key = format!("{SOURCE}:{id}");
    pump(device, "the store load", |d| !view(d).sources.is_empty());
    device.push(Event::Extensions(ExtensionCommand::AddSource {
        repository: format!("https://github.com/{SOURCE}"),
    }));
    pump(device, "the key", |d| view(d).pending_trust.is_some());
    let trust = view(device).pending_trust.unwrap();
    assert_eq!(trust.repository, SOURCE);
    device.push(Event::Extensions(ExtensionCommand::TrustSource {
        repository: trust.repository,
        trust: true,
    }));
    pump(device, "the catalog", |d| !view(d).available.is_empty());
    let available = view(device)
        .available
        .into_iter()
        .find(|e| e.id == id)
        .expect("missing catalog entry");
    assert_eq!(
        (available.source.as_str(), available.id.as_str()),
        (SOURCE, id)
    );
    device.push(Event::Extensions(ExtensionCommand::Install {
        source: SOURCE.into(),
        id: id.into(),
    }));
    approve(device, &key);
    pump(device, "a running extension", |d| {
        view(d)
            .installed
            .iter()
            .any(|e| e.key == key && e.state == ExtensionState::Running)
    });
}

/// (O) A data-only `modelNames` pack renames a block on the Grid and on a Custom mode
/// switch while it is enabled. The preset keeps the catalog model, and the catalog name comes
/// back when the pack is off.
#[test]
fn a_model_names_pack_renames_grid_blocks_while_enabled() {
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let manifest = json!({
        "id": "test.mapper", "name": "Test Mapper", "version": "1.0.0",
        "description": "Maps CC to gain.", "api": 10, "modelNames": { "1": "Real Light" }
    });
    let (mut device, _media) = boot(media, repository_of(manifest, None));
    // Switch B of ALL PRESETS bypasses the block; its tile shows the block's name.
    device.push(Event::Custom(tetrad_ui::CustomCommand::Slot {
        scope: tetrad_ui::LayoutScope::Global,
        page: 0,
        slot: 1,
        gesture: tetrad_ui::Gesture::Press,
        edit: tetrad_ui::SlotEdit::Action {
            index: 0,
            edit: tetrad_ui::ActionEdit::Set(tetrad_ui::SlotAction::Block {
                position: GridPosition::new(0, 2).unwrap(),
                target: tetrad_ui::BlockTarget::Bypass,
            }),
        },
    }));
    let label = |d: &Device<Sim>| {
        let snapshot = d.bridges().ui.view().snapshot();
        let custom = snapshot
            .custom
            .as_ref()
            .map(|view| view.slots[0].slots[1].label.clone());
        (snapshot.grid[2].label.clone(), custom.unwrap_or_default())
    };
    let named = |name: &str| (name.to_owned(), name.to_owned());
    pump(&mut device, "the Custom tile", |d| {
        label(d) == named("Light")
    });

    pump(&mut device, "the store load", |d| {
        !view(d).sources.is_empty()
    });
    device.push(Event::Extensions(ExtensionCommand::AddSource {
        repository: format!("https://github.com/{SOURCE}"),
    }));
    pump(&mut device, "the key", |d| view(d).pending_trust.is_some());
    device.push(Event::Extensions(ExtensionCommand::TrustSource {
        repository: SOURCE.into(),
        trust: true,
    }));
    pump(&mut device, "the catalog", |d| {
        !view(d).available.is_empty()
    });
    device.push(Event::Extensions(ExtensionCommand::Install {
        source: SOURCE.into(),
        id: "test.mapper".into(),
    }));
    pump(&mut device, "the new name", |d| {
        label(d) == named("Real Light")
    });
    let current = device.state().current.as_ref().unwrap();
    let block = (current.deployment.layout())
        .instance(Site::Slot(Slot {
            row: Row::new(0).unwrap(),
            column: Column::new(2).unwrap(),
        }))
        .unwrap();
    assert_eq!(block.model.0, 1, "the preset keeps the catalog model");

    device.push(Event::Extensions(ExtensionCommand::SetEnabled {
        key: KEY.into(),
        enabled: false,
    }));
    pump(&mut device, "the catalog name", |d| {
        label(d) == named("Light")
    });
}

#[test]
fn install_from_a_trusted_repository_then_map_midi_to_a_block() {
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, media) = boot(media, repository());
    install(&mut device);
    assert_eq!(device.bridges().extensions.reserved_channels(), 1 << 1);

    // CC 20 = 127 on channel 2 reaches the extension, not native dispatch, and becomes a
    // native stored edit of GAIN.
    assert_eq!(gain(&device), 0.5);
    midi(&device, &[0xb1, 20, 127]);
    pump(&mut device, "the mapped edit", |d| gain(d) == 1.0);
    pump(&mut device, "the status line", |d| {
        view(d).installed[0].status_lines == ["CC 20 = 127"]
    });
    // The pages draw from the synced copy, which is rebuilt only after extension steps.
    assert_eq!(device.state().views.extensions, view(&device));
    let storage = media.0.join("tetrad/extensions/kv");
    pump(&mut device, "the saved storage", |_| {
        std::fs::read_dir(&storage).is_ok_and(|mut files| {
            files.any(|f| {
                std::fs::read_to_string(f.unwrap().path()).is_ok_and(|t| t.contains("127"))
            })
        })
    });

    // Channel 3 is not reserved: the extension never hears it.
    midi(&device, &[0xb2, 20, 0]);
    for _ in 0..50 {
        assert!(device.step().is_none());
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(gain(&device), 1.0);

    // A restart with no network runs the installed extension from the local store.
    drop(device);
    let (mut device, _media) = boot(media, Web::default());
    pump(&mut device, "the offline start", |d| {
        state_of(d) == Some(ExtensionState::Running)
    });
    assert_eq!(view(&device).installed[0].version, "1.0.0");
}

/// The same extension on from two sources doubles its blocks and handlers: its Available row,
/// the install message and both Installed rows say so until one is off.
#[test]
fn a_second_source_of_an_installed_extension_warns() {
    const MIRROR: &str = "tester/mirror";
    let web = repository();
    mirror(&web, MIRROR);
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, web);
    install(&mut device);
    assert_eq!(
        view(&device).status.as_deref(),
        Some("Installed Test Mapper 1.0.0")
    );
    device.push(Event::Extensions(ExtensionCommand::AddSource {
        repository: format!("https://github.com/{MIRROR}"),
    }));
    pump(&mut device, "the key", |d| view(d).pending_trust.is_some());
    device.push(Event::Extensions(ExtensionCommand::TrustSource {
        repository: MIRROR.into(),
        trust: true,
    }));
    pump(&mut device, "the catalog", |d| {
        !view(d).available.is_empty()
    });
    let available = &view(&device).available[0];
    assert_eq!(available.source, MIRROR);
    assert_eq!(available.duplicates, [SOURCE]);
    device.push(Event::Extensions(ExtensionCommand::Install {
        source: MIRROR.into(),
        id: "test.mapper".into(),
    }));
    approve(&mut device, &format!("{MIRROR}:test.mapper"));
    pump(&mut device, "the second install", |d| {
        view(d).installed.len() == 2
    });
    assert_eq!(
        view(&device).status.as_deref(),
        Some("Also installed from tester/exts: keep one on (Test Mapper 1.0.0)")
    );
    let duplicates = |d: &Device<Sim>| -> Vec<Vec<String>> {
        (view(d).installed.iter())
            .map(|e| e.duplicates.clone())
            .collect()
    };
    assert_eq!(duplicates(&device), [[MIRROR], [SOURCE]]);
    device.push(Event::Extensions(ExtensionCommand::SetEnabled {
        key: format!("{MIRROR}:test.mapper"),
        enabled: false,
    }));
    pump(&mut device, "the cleared warnings", |d| {
        duplicates(d).iter().all(Vec::is_empty)
    });
}

#[test]
fn a_new_setting_restarts_the_extension_on_the_new_channel() {
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, repository());
    install(&mut device);

    device.push(Event::Extensions(ExtensionCommand::SetSetting {
        key: KEY.into(),
        setting: "channel".into(),
        value: tetrad_ui::ExtensionSettingInput::Choice(1),
    }));
    pump(&mut device, "the channel 3 reservation", |d| {
        d.bridges().extensions.reserved_channels() == 1 << 2
            && state_of(d) == Some(ExtensionState::Running)
    });
    midi(&device, &[0xb2, 20, 0]);
    pump(&mut device, "the edit from channel 3", |d| gain(d) == 0.0);

    device.push(Event::Extensions(ExtensionCommand::SetEnabled {
        key: KEY.into(),
        enabled: false,
    }));
    pump(&mut device, "the disabled extension", |d| {
        state_of(d) == Some(ExtensionState::Disabled)
            && d.bridges().extensions.reserved_channels() == 0
    });
}

/// An edit made on the screen (wrapped for undo) reaches the extension's control watcher.
#[test]
fn a_touch_edit_reaches_control_watchers() {
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, repository());
    install(&mut device);

    for control in [
        Control::SelectCell(GridPosition::new(0, 2).unwrap()),
        Control::Param(ParamControl::Bypass),
    ] {
        device.push(Event::UiInput(UiInput::View(InputEvent::Activate(control))));
        assert!(device.step().is_none());
    }
    pump(&mut device, "the reported bypass", |d| {
        view(d).installed[0].status_lines == ["bypass = 1"]
    });
}

/// Declares one trigger on its reserved channel and fires it for each CC.
const TRIGGERS: &str = r#"
export default {
  triggers: { midi: { label: "Ch 3" } },
  setup({ midi }) {
    midi.reserveChannel(3);
  },
  on: {
    midiMessage: ({ event, triggers }) => triggers.midi.fire({
      source: `cc:${event.controller}`, label: `CC ${event.controller}`,
      value: event.value / 127, continuous: true }),
  },
};
"#;

/// The extensions bridge on its own, with thread runners. The device only lends its state.
struct Bridge {
    device: Device<Sim>,
    media: Media,
    extensions: Extensions,
    backend: LocalBackend,
}

impl Bridge {
    fn new() -> Self {
        let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
        let (device, _log, media) = common::boot(media);
        Self {
            device,
            media,
            extensions: Extensions::new(),
            backend: LocalBackend::threads(),
        }
    }

    /// Runs [`TRIGGERS`] as installation `tester/exts:<id>`.
    fn install(&mut self, id: &str, name: &str, triggers: bool) -> String {
        let module = self.media.0.join(format!("{id}.mjs"));
        std::fs::write(&module, TRIGGERS).unwrap();
        let installation = Installation {
            key: format!("{SOURCE}:{id}"),
            id: id.into(),
            name: name.into(),
            version: "1.0.0".into(),
            description: String::new(),
            source: SOURCE.into(),
            module: Some(module),
            blocks: Vec::new(),
            block_irs: Default::default(),
            generated: Default::default(),
            capabilities: Capabilities {
                midi_receive: true,
                triggers,
                ..Capabilities::default()
            },
            config: json!({}),
            storage: Default::default(),
            enabled: true,
            remote: None,
            app: None,
        };
        let key = installation.key.clone();
        let mut installations: Vec<Installation> = (self.extensions.keys())
            .filter_map(|k| self.extensions.installation(k).cloned())
            .collect();
        installations.push(installation);
        self.extensions
            .set_installations(installations, &mut self.backend);
        key
    }

    /// Feeds runner output to the bridge until `done` holds; returns the firings on the way.
    fn pump(
        &mut self,
        what: &str,
        done: impl Fn(&Extensions, &[FiredTrigger]) -> bool,
    ) -> Vec<FiredTrigger> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut fired = Vec::new();
        while !done(&self.extensions, &fired) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            let mut inputs = Vec::new();
            self.backend.drain(&mut inputs);
            for input in inputs {
                let Input::Extension(input) = input else {
                    continue;
                };
                let state = self.device.state();
                let outcome = self
                    .extensions
                    .on_input(input, state, None, &mut self.backend);
                fired.extend(outcome.triggers);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        fired
    }
}

#[test]
fn running_extensions_offer_their_declared_triggers() {
    let mut bridge = Bridge::new();
    let key = bridge.install("test.pads", "Pads", true);
    bridge.pump("the running extension", |e, _| {
        e.state(&key) == Some(&RunState::Running)
    });
    assert_eq!(
        bridge.extensions.declared_triggers(),
        [tetrad_ui::ExtensionTriggerChoice {
            key: key.clone(),
            trigger: "midi".into(),
            label: "Pads · Ch 3".into(),
        }]
    );

    // Without the triggers capability the activation is refused and nothing is offered.
    let other = bridge.install("test.other", "Other", false);
    bridge.pump("the refused activation", |e, _| {
        matches!(e.state(&other), Some(RunState::Faulted(_)))
    });
    let Some(RunState::Faulted(reason)) = bridge.extensions.state(&other) else {
        unreachable!()
    };
    assert!(reason.contains("triggers capability"), "{reason}");
    assert_eq!(bridge.extensions.declared_triggers().len(), 1);
}

#[test]
fn midi_on_a_reserved_channel_fires_the_declared_trigger() {
    let mut bridge = Bridge::new();
    let key = bridge.install("test.pads", "Pads", true);
    bridge.pump("the running extension", |e, _| {
        e.state(&key) == Some(&RunState::Running)
    });
    let message = MidiMessage::ControlChange {
        channel: Channel::from_number(3).unwrap(),
        controller: U7::new(20).unwrap(),
        value: U7::new(127).unwrap(),
    };
    let outcome = bridge.extensions.on_midi(&message, &mut bridge.backend);
    assert!(outcome.triggers.is_empty(), "firings come from the runner");
    let fired = bridge.pump("the firing", |_, fired| !fired.is_empty());
    assert_eq!(
        fired,
        [FiredTrigger {
            key,
            trigger: "midi".into(),
            source: "cc:20".into(),
            label: "CC 20".into(),
            value: 1.0,
            continuous: true,
            pressed: true,
        }]
    );
}

/// The whole chain on the device: MIDI on the extension's channel fires its trigger, LEARN puts
/// the firing on a preset mapping, and the next firing edits the block.
#[test]
fn an_extension_trigger_runs_a_mapping() {
    use tetrad_ui::{BlockTarget, GridPosition, MappingAction, MappingCommand, MappingScope};
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(
        media,
        repository_with(TRIGGERS, &["midiReceive", "triggers"]),
    );
    install(&mut device);
    let scope = MappingScope::Preset;
    let focus = |d: &Device<Sim>| d.state().views.mappings.focus.clone();
    device.push(Event::Mappings(MappingCommand::Add(scope)));
    pump(&mut device, "the new mapping", |d| focus(d).is_some());
    let (_, id) = focus(&device).unwrap();
    device.push(Event::Mappings(MappingCommand::Learn {
        scope,
        id,
        on: true,
    }));
    pump(&mut device, "LEARN", |d| {
        d.state().views.mappings.learning.is_some()
    });
    midi(&device, &[0xb2, 20, 127]);
    pump(&mut device, "the learned trigger", |d| {
        d.state()
            .views
            .mappings
            .preset
            .iter()
            .any(|row| row.trigger_label == "CC 20")
    });
    let row = (device.state().views.mappings.preset.iter())
        .find(|row| row.trigger_label == "CC 20")
        .cloned()
        .unwrap();
    assert_eq!(row.trigger_detail, "Test Mapper · Ch 3");
    let action = MappingAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Parameter(0),
    };
    device.push(Event::Mappings(MappingCommand::SetAction {
        scope,
        id: row.id,
        action,
    }));
    midi(&device, &[0xb2, 20, 0]);
    pump(&mut device, "the mapped edit", |d| gain(d) == 0.0);
}

/// Choosing an extension's channel as the QC's own MIDI channel faults the extension and gives
/// the channel back to native MIDI.
#[test]
fn the_native_channel_takes_a_reserved_channel_back() {
    use tetrad_app::device::Action;
    use tetrad_ui::{SettingId, SettingValue};
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, repository());
    install(&mut device);
    assert_eq!(device.bridges().extensions.reserved_channels(), 1 << 1);
    device.push(Event::Action(Action::ChangeSetting {
        id: SettingId::MidiChannel,
        value: SettingValue::Choice(1),
    }));
    pump(&mut device, "the fault", |d| {
        matches!(state_of(d), Some(ExtensionState::Faulted(_)))
            && d.bridges().extensions.reserved_channels() == 0
    });
}

/// Builds a `tanh` shaper from each `.curve` asset (its text is the drive); throws on "bad" and
/// never returns on "loop".
const SHAPER: &str = r#"
export default {
  blocks: {
    shape: {
      build({ asset, builder: dsp }) {
        if (asset.text.trim() === "bad") throw new Error("bad curve");
        if (asset.text.trim() === "loop") for (;;) {}
        const out = dsp.tanh(dsp.mul(dsp.input(), dsp.constant(Number(asset.text))));
        return dsp.finish(out);
      },
    },
  },
};
"#;

/// The DSP blocks of an installation: its static block, one generated block per asset file
/// (other files are left out), a logged build error for a file the provider refuses, and a
/// block that goes when its file goes.
#[test]
fn installations_offer_static_blocks_and_one_block_per_asset() {
    use tetrad_extensions::manifest::{AssetSpec, BlockSpec};
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (device, _log, media) = common::boot(media);
    let root = media.0.join("tetrad/extensions");
    let mut backend = LocalBackend::threads().with_worker(root, Web::default());
    let mut extensions = Extensions::new();
    let assets = media.0.join("tetrad/assets/test.shaper");
    std::fs::create_dir_all(&assets).unwrap();
    for (file, text) in [
        ("soft.curve", "2"),
        ("hard.curve", "8"),
        ("broken.curve", "bad"),
        ("loop.curve", "loop"),
        ("notes.txt", "1"),
    ] {
        std::fs::write(assets.join(file), text).unwrap();
    }
    let module = media.0.join("shaper.mjs");
    std::fs::write(&module, SHAPER).unwrap();
    let block = |id: &str, name: &str, generated: bool| BlockSpec {
        id: id.into(),
        name: name.into(),
        category: qcdsp::Category::GuitarOverdrive,
        generated,
        asset: generated.then(|| AssetSpec {
            label: "Curve".into(),
            extensions: vec![".curve".into()],
        }),
        placeholder: None,
    };
    let key = format!("{SOURCE}:test.shaper");
    let installation = Installation {
        key: key.clone(),
        id: "test.shaper".into(),
        name: "Shaper".into(),
        version: "1.0.0".into(),
        description: String::new(),
        source: SOURCE.into(),
        module: Some(module),
        blocks: vec![block("gain", "Gain", false), block("shape", "Shaper", true)],
        block_irs: [("gain".to_string(), qcdsp::examples::gain().unwrap())].into(),
        generated: Default::default(),
        capabilities: Capabilities {
            blocks: true,
            ..Capabilities::default()
        },
        config: json!({}),
        storage: Default::default(),
        enabled: true,
        remote: None,
        app: None,
    };
    let outcome = extensions.set_installations(vec![installation], &mut backend);
    assert!(outcome.community_changed);
    let pump = |extensions: &mut Extensions,
                backend: &mut LocalBackend,
                what: &str,
                done: &dyn Fn(&Extensions) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(extensions) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            let mut inputs = Vec::new();
            backend.drain(&mut inputs);
            for input in inputs {
                if let Input::Extension(input) = input {
                    extensions.on_input(input, device.state(), None, backend);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let keys = |extensions: &Extensions| {
        let mut keys: Vec<String> = (extensions.community_sources().into_iter())
            .map(|source| format!("{} = {}", source.key, source.name))
            .collect();
        keys.sort();
        keys
    };
    let error = |extensions: &Extensions| {
        (extensions.log(&key).into_iter()).find(|line| line.contains("bad curve"))
    };
    // "loop" runs past the build time limit: the runner faults once, and after RETRY that file
    // is not built again while the others are.
    pump(&mut extensions, &mut backend, "the build fault", &|e| {
        matches!(e.state(&key), Some(RunState::Faulted(_)))
    });
    extensions.retry(&key, &mut backend);
    pump(
        &mut extensions,
        &mut backend,
        "both asset blocks and the error",
        &|e| keys(e).len() == 3 && error(e).is_some(),
    );
    assert_eq!(
        extensions.state(&key),
        Some(&RunState::Running),
        "loop.curve did not run again"
    );
    assert_eq!(
        keys(&extensions),
        [
            format!("{key}/gain = Gain"),
            format!("{key}/shape#hard = Shaper hard"),
            format!("{key}/shape#soft = Shaper soft"),
        ]
    );
    let soft = (extensions.community_sources().into_iter())
        .find(|source| source.key.ends_with("#soft"))
        .unwrap();
    let mut processor = qcdsp::Processor::new(soft.ir).unwrap();
    assert!((processor.process_sample(0.25) - 0.5_f32.tanh()).abs() < 1e-4);
    let line = error(&extensions).unwrap();
    assert!(line.contains("shape (broken)"), "{line}");

    // A file that goes takes its block with it at the next start.
    std::fs::remove_file(assets.join("hard.curve")).unwrap();
    assert!(
        extensions
            .set_enabled(&key, false, &mut backend)
            .community_changed
    );
    assert!(
        extensions.community_sources().is_empty(),
        "a disabled package offers no block"
    );
    extensions.set_enabled(&key, true, &mut backend);
    pump(&mut extensions, &mut backend, "the removed asset", &|e| {
        keys(e).len() == 2
    });
    assert!(keys(&extensions).iter().all(|key| !key.contains("#hard")));
}

/// Remote offers the file page and the tab of an enabled extension only: turning an extension
/// off takes both away, and turning it on brings them back.
#[test]
fn remote_shows_only_enabled_extensions() {
    use tetrad_app::device::extensions::RemoteTab;
    use tetrad_extensions::manifest::{AssetSpec, BlockSpec};
    let mut backend = LocalBackend::threads();
    let mut extensions = Extensions::new();
    let installation = |id: &str, enabled: bool| Installation {
        key: format!("{SOURCE}:{id}"),
        id: id.into(),
        name: id.into(),
        version: "1.0.0".into(),
        description: String::new(),
        source: SOURCE.into(),
        module: None,
        blocks: vec![BlockSpec {
            id: "amp".into(),
            name: "Amp".into(),
            category: qcdsp::Category::GuitarAmplifier,
            generated: true,
            asset: Some(AssetSpec {
                label: "model".into(),
                extensions: vec![".nam".into()],
            }),
            placeholder: None,
        }],
        block_irs: Default::default(),
        generated: Default::default(),
        capabilities: Capabilities::default(),
        config: json!({}),
        storage: Default::default(),
        enabled,
        remote: Some(RemoteTab {
            title: id.into(),
            page: "<p>x</p>".into(),
        }),
        app: None,
    };
    let ids = |extensions: &Extensions| -> (Vec<String>, Vec<String>) {
        (
            extensions.asset_kinds().into_iter().map(|k| k.id).collect(),
            (extensions.remote_tabs().into_iter())
                .map(|(_, installation)| installation.id.clone())
                .collect(),
        )
    };
    extensions.set_installations(
        vec![
            installation("test.on", true),
            installation("test.off", false),
        ],
        &mut backend,
    );
    assert_eq!(
        ids(&extensions),
        (vec!["test.on".into()], vec!["test.on".into()])
    );
    // Both on, then the first off.
    extensions.set_installations(
        vec![
            installation("test.on", true),
            installation("test.off", true),
        ],
        &mut backend,
    );
    assert_eq!(ids(&extensions).0, ["test.off", "test.on"]);
    extensions.set_installations(
        vec![
            installation("test.on", false),
            installation("test.off", true),
        ],
        &mut backend,
    );
    assert_eq!(
        ids(&extensions),
        (vec!["test.off".into()], vec!["test.off".into()])
    );
}

/// A computer's message over USB (`tetrad-usb ext`) reaches the extension's
/// `usb.request`; the handler's return value is the reply. An extension that is not
/// installed gets an error reply. A message near the USB request limit (72 KiB) fits in one
/// runner frame (4 MiB), so its large reply comes back too.
#[test]
fn a_usb_message_is_answered_by_the_extension() {
    use tetrad_dsp_protocol::hid::{HEADER_BYTES, REPORT_BYTES};
    use tetrad_dsp_protocol::responses::{ResponseType, encode};
    use tetrad_dsp_protocol::{CoreId, DspCore};
    use tetrad_usb::{Answer, Op, Reassembler, Reply, Request};

    const PONG: &str = r#"export default { usb: {
        request: ({ message }) => ({ pong: message.ping }),
    } };"#;
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let root = media.0.join("tetrad/extensions");
    let backend = LocalBackend::threads().with_worker(root, repository_with(PONG, &["usb"]));
    let (mut device, log, _media) = common::boot_extensions(media, backend, MemFiles::default());
    while !device.state().splash_dismissed {
        assert!(device.step().is_none());
    }
    install(&mut device);

    let ask = |device: &mut Device<Sim>, id, extension: &str, ping: serde_json::Value| {
        let op = Op::Extension {
            extension: extension.into(),
            message: json!({ "ping": ping }),
        };
        let reports = tetrad_usb::reports(0, &tetrad_usb::encode(&Request { id, op }, &[]));
        // Fewer reports per step than the response ring's 14 slots, so none is overwritten.
        for batch in reports.chunks(12) {
            let rings = &device.platform().clock.rings;
            for report in batch {
                common::publish(
                    &mut rings.0.borrow_mut(),
                    CoreId::Dsp(DspCore::Core3),
                    &encode(ResponseType::HidReport, 0, report),
                );
            }
            assert!(device.step().is_none());
        }
    };
    let replies = |log: &common::Log| -> Vec<Reply> {
        let mut reassembler = Reassembler::new(1 << 20);
        (log.requests.iter())
            .filter(|sent| sent.kind() == 0x27)
            .map(|sent| &sent.frame[HEADER_BYTES..HEADER_BYTES + REPORT_BYTES])
            .filter(|report| tetrad_usb::is_tetrad(report))
            .filter_map(|report| reassembler.push(report).unwrap())
            .map(|(_, message)| tetrad_usb::decode::<Reply>(&message).unwrap().0)
            .collect()
    };
    ask(&mut device, 1, "test.mapper", json!(7));
    ask(&mut device, 2, "test.missing", json!(7));
    ask(&mut device, 3, "test.mapper", json!("x".repeat(66_000)));
    ask(&mut device, 4, "test.mapper", json!(8));
    pump(&mut device, "four USB replies", |_| {
        replies(&log.borrow()).len() == 4
    });
    let replies = replies(&log.borrow());
    let answer = |id| &replies.iter().find(|reply| reply.id == id).unwrap().answer;
    assert_eq!(
        answer(1),
        &Answer::Extension {
            value: json!({ "pong": 7 })
        }
    );
    assert!(
        matches!(answer(2), Answer::Error { message } if message.contains("test.missing")),
        "{:?}",
        answer(2)
    );
    assert_eq!(
        answer(3),
        &Answer::Extension {
            value: json!({ "pong": "x".repeat(66_000) })
        }
    );
    assert_eq!(
        answer(4),
        &Answer::Extension {
            value: json!({ "pong": 8 })
        }
    );
}

/// A tab of an extension on the Remote page: it is listed, its page is served, and the messages
/// of the page reach `remote.request`; the handler's return value (or its error) is the
/// reply, which arrives later than the request. A wrong PIN or an unknown extension gets none.
#[test]
fn a_remote_tab_is_listed_served_and_answered_by_the_extension() {
    use common::FakeRemote;
    use tetrad_app::device::platform::TouchSample;
    use tetrad_remote::{Call, Reply as RemoteReply, Request as RemoteRequest, TabInfo};
    use tetrad_ui::{Screen, SettingsPage};

    const TAB: &str = r#"export default { remote: {
        request({ message }) {
            if (message.op === "boom") throw new Error("it broke");
            return { echo: message };
        },
    } };"#;
    let web = repository_of_page(
        json!({
            "id": "test.mapper", "name": "Test Mapper", "version": "1.0.0",
            "description": "Maps CC to gain.", "api": 10,
            "capabilities": ["remote"], "remote": { "title": "Models" }
        }),
        Some(TAB),
        Some("<p>models</p>"),
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let root = media.0.join("tetrad/extensions");
    let backend = LocalBackend::threads().with_worker(root, web);
    let (mut device, _log, _media) =
        common::boot_extensions_remote(media, backend, MemFiles::default(), FakeRemote::default());
    while !device.state().splash_dismissed {
        assert!(device.step().is_none());
    }
    install(&mut device);

    // Remote on: a PIN.
    let page = Screen::Settings(SettingsPage::Remote);
    device.push(Event::UiInput(UiInput::Show(page)));
    device.step();
    let tap = common::target(&device.bridges().ui, Control::RemoteToggle);
    for pressed in [true, false] {
        device.push(Event::UiInput(UiInput::Touch(TouchSample {
            pressed,
            ..tap
        })));
        device.step();
    }

    let replies = |device: &Device<Sim>| device.platform().remote.as_ref().unwrap().replies.clone();
    let send = |device: &mut Device<Sim>, id: u64, request| {
        device.push(Event::Remote(Call { id, request }));
        device.step();
    };
    let reply_to = |device: &mut Device<Sim>, id: u64| -> RemoteReply {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some((_, reply)) = replies(device).into_iter().find(|(at, _)| *at == id) {
                return reply;
            }
            assert!(Instant::now() < deadline, "no reply to call {id}");
            assert!(device.step().is_none());
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let pin = "0001";

    send(&mut device, 1, RemoteRequest::Tabs { pin: pin.into() });
    assert_eq!(
        reply_to(&mut device, 1),
        RemoteReply::Tabs {
            tabs: vec![TabInfo {
                id: "test.mapper".into(),
                title: "Models".into()
            }]
        }
    );
    let page = |id: &str| RemoteRequest::TabPage {
        pin: pin.into(),
        id: id.into(),
    };
    send(&mut device, 2, page("test.mapper"));
    assert_eq!(
        reply_to(&mut device, 2),
        RemoteReply::TabPage {
            html: "<p>models</p>".into()
        }
    );
    send(&mut device, 3, page("test.missing"));
    assert!(matches!(reply_to(&mut device, 3), RemoteReply::Refused(_)));

    let call = |pin: &str, id: &str, message: &str| RemoteRequest::TabCall {
        pin: pin.into(),
        id: id.into(),
        message: message.as_bytes().to_vec(),
    };
    send(
        &mut device,
        4,
        call(pin, "test.mapper", r#"{"op":"list","n":[1,2]}"#),
    );
    let RemoteReply::TabReply { json: answer } = reply_to(&mut device, 4) else {
        panic!("the extension's answer");
    };
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&answer).unwrap(),
        json!({ "echo": { "op": "list", "n": [1, 2] } })
    );
    send(&mut device, 5, call(pin, "test.mapper", r#"{"op":"boom"}"#));
    let RemoteReply::Refused(reason) = reply_to(&mut device, 5) else {
        panic!("the error of the handler");
    };
    assert!(reason.contains("it broke"), "{reason}");
    // The extension still answers after an error.
    send(&mut device, 6, call(pin, "test.mapper", "7"));
    assert!(matches!(
        reply_to(&mut device, 6),
        RemoteReply::TabReply { .. }
    ));
    // Refused at once: a wrong PIN, text that is not JSON, an extension without a tab.
    send(&mut device, 7, call("9999", "test.mapper", "1"));
    assert_eq!(reply_to(&mut device, 7), RemoteReply::WrongPin);
    send(&mut device, 8, call(pin, "test.mapper", "{not json"));
    assert!(matches!(reply_to(&mut device, 8), RemoteReply::Refused(_)));
    send(&mut device, 9, call(pin, "test.missing", "1"));
    assert!(matches!(reply_to(&mut device, 9), RemoteReply::Refused(_)));
}

/// The Custom footswitch mode of a data-only package, end to end: the mode follows the stock
/// cycle, a momentary bypass held across a page change comes back on its release, a Bank Up
/// tap turns the page and a Bank Up hold leaves the mode, and the layout and the mode come back after a restart.
#[test]
fn a_custom_footswitch_mode_plays_pages_and_survives_a_restart() {
    use tetrad_app::device::Action;
    use tetrad_app::device::custom;
    use tetrad_hal::hal::Event as HalEvent;
    use tetrad_hal::node::Element;
    use tetrad_ui::{
        BlockTarget, CustomCommand, LayoutScope, PageStep, SlotAction, SlotEdit, SystemAction,
    };

    let web = repository_of(
        json!({
            "id": "test.mapper", "name": "Test Mapper", "version": "1.0.0",
            "description": "Maps CC to gain.", "api": 10,
            "footswitchMode": { "name": "Custom", "pages": 2 }
        }),
        None,
    );
    let files = MemFiles::default();
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, media) = boot_over(media, web, files.clone());
    let light = GridPosition::new(0, 2).unwrap();
    let edit = |scope, page, slot, edit| CustomCommand::Slot {
        scope,
        page,
        slot,
        gesture: tetrad_ui::Gesture::Press,
        edit,
    };
    let all = LayoutScope::Global;
    let bypass = SlotAction::Block {
        position: light,
        target: BlockTarget::Bypass,
    };
    for command in [
        edit(all, 0, 0, first_action(bypass.clone())),
        edit(
            all,
            0,
            0,
            SlotEdit::Action {
                index: 0,
                edit: tetrad_ui::ActionEdit::Mode(tetrad_ui::ModeKind::Momentary),
            },
        ),
        edit(all, 0, 0, SlotEdit::CopyTo { page: 0, slot: 1 }),
        edit(
            all,
            0,
            8,
            first_action(SlotAction::System(SystemAction::CustomPage(PageStep::Next))),
        ),
        edit(
            all,
            1,
            0,
            first_action(SlotAction::System(SystemAction::Scene(2))),
        ),
    ] {
        device.push(Event::Custom(command));
        assert!(device.step().is_none());
    }
    let custom = |d: &Device<Sim>| d.state().performance.footswitch.custom;
    let bypassed = |d: &Device<Sim>| {
        let current = d.state().current.as_ref().unwrap();
        let site = Site::Slot(Slot {
            row: Row::new(0).unwrap(),
            column: Column::new(2).unwrap(),
        });
        let block = current.deployment.layout().instance(site).unwrap();
        block.bypass.at(current.deployment.scene())
    };
    let scene = |d: &Device<Sim>| {
        d.state()
            .current
            .as_ref()
            .unwrap()
            .deployment
            .scene()
            .index()
    };
    let switch = |d: &mut Device<Sim>, index: u8, value: i32| {
        let element = Element::all().nth(usize::from(index)).unwrap();
        d.push(Event::Hal(HalEvent::Stomp { element, value }));
        for _ in 0..4 {
            assert!(d.step().is_none());
        }
    };

    // A new unit has Fixed Controls on: this test plays Down and Up as Custom switches.
    device.push(Event::Action(Action::ChangeSetting {
        id: tetrad_ui::SettingId::CustomFixedControls,
        value: tetrad_ui::SettingValue::Bool(false),
    }));
    assert!(device.step().is_none());
    // Preset → Scene → Custom.
    for _ in 0..2 {
        device.push(Event::Action(Action::CycleMode));
        assert!(device.step().is_none());
    }
    assert!(custom(&device));
    let before = bypassed(&device);
    // Two momentary switches of one block, overlapping: the block ends where it started.
    switch(&mut device, 0, 1);
    switch(&mut device, 1, 1);
    switch(&mut device, 0, 0);
    switch(&mut device, 1, 0);
    assert_eq!(bypassed(&device), before);
    // A (hardware 0) held, Down (hardware 4) turns the page, then A's release still ends
    // the momentary bypass of page 1.
    switch(&mut device, 0, 1);
    assert_eq!(bypassed(&device), !before);
    // A refused mode change (CC#47 to a slot the cycle does not have) keeps the mode and the
    // held switch.
    device.push(Event::Action(Action::ModeSlot(7)));
    assert!(device.step().is_none());
    assert!(custom(&device));
    switch(&mut device, 4, 1);
    switch(&mut device, 4, 0);
    assert_eq!(device.state().custom.page(), 1);
    switch(&mut device, 0, 0);
    assert_eq!(bypassed(&device), before);
    // Page 2's A selects scene C.
    switch(&mut device, 0, 1);
    switch(&mut device, 0, 0);
    assert_eq!(scene(&device), 2);

    // A Bank Up (hardware 10) tap goes to the next page.
    switch(&mut device, 10, 1);
    switch(&mut device, 10, 0);
    assert!(custom(&device));
    assert_eq!(device.state().custom.page(), 2);
    // A Bank Up hold goes back to the first stock mode; the cycle comes back to Custom.
    switch(&mut device, 10, 1);
    for _ in 0..1000 {
        if !custom(&device) {
            break;
        }
        assert!(device.step().is_none());
    }
    assert!(!custom(&device));
    switch(&mut device, 10, 0);
    assert!(!custom(&device));
    // A switch held while the mode ends releases quietly: no stock action from Custom's press.
    for _ in 0..2 {
        device.push(Event::Action(Action::CycleMode));
        assert!(device.step().is_none());
    }
    switch(&mut device, 4, 1);
    device.push(Event::Action(Action::CycleMode));
    assert!(device.step().is_none());
    assert!(!custom(&device));
    let preset = device.state().performance.footswitch.current_preset;
    switch(&mut device, 4, 0);
    let footswitch = &device.state().performance.footswitch;
    assert_eq!(
        (footswitch.current_preset, footswitch.overlay),
        (preset, None)
    );
    for _ in 0..2 {
        device.push(Event::Action(Action::CycleMode));
        assert!(device.step().is_none());
    }
    assert!(custom(&device));

    // A restart keeps the layout. (The mode is the stock Stomp mode setting; this harness
    // starts each boot with new settings.)
    drop(device);
    let (mut device, _media) = boot_over(media, Web::default(), files);
    device.push(Event::Action(Action::SetMode(
        tetrad_settings::controls::FootswitchMode::Stomp,
    )));
    assert!(device.step().is_none());
    assert!(custom(&device));
    assert_eq!(device.state().custom.page(), 0);
    let before = bypassed(&device);
    switch(&mut device, 0, 1);
    assert_eq!(bypassed(&device), !before);
    switch(&mut device, 0, 0);
    assert_eq!(bypassed(&device), before);

    // Copy page 2's A to C of page 1: C selects scene C.
    let send = |d: &mut Device<Sim>, command| {
        d.push(Event::Custom(command));
        assert!(d.step().is_none());
    };
    send(
        &mut device,
        edit(all, 1, 0, SlotEdit::CopyTo { page: 0, slot: 2 }),
    );
    switch(&mut device, 2, 1);
    switch(&mut device, 2, 0);
    assert_eq!(scene(&device), 2);

    // THIS PRESET: its own A (scene D) plays instead, switch by switch.
    send(
        &mut device,
        edit(
            LayoutScope::Preset,
            0,
            0,
            first_action(SlotAction::System(SystemAction::Scene(3))),
        ),
    );
    switch(&mut device, 0, 1);
    switch(&mut device, 0, 0);
    assert_eq!(scene(&device), 3);
    assert!(device.state().preset_dirty(), "the preset holds its layout");
    // Without it, A is the ALL PRESETS momentary bypass again.
    send(
        &mut device,
        edit(LayoutScope::Preset, 0, 0, SlotEdit::Clear),
    );
    let before = bypassed(&device);
    switch(&mut device, 0, 1);
    assert_eq!(bypassed(&device), !before);
    switch(&mut device, 0, 0);

    // Choose a preset: a slot of the browsed setlist becomes a Load preset action.
    send(
        &mut device,
        edit(all, 0, 9, first_action(SlotAction::PresetSlot(0))),
    );
    let view = custom::view(device.state()).unwrap();
    let tap = &view.slots[0].slots[9];
    assert_eq!(
        (tap.action.clone(), tap.label.as_str(), tap.detail.as_str()),
        (Some(SlotAction::LoadPreset), "Light", "Load preset")
    );

    // A scene slot shows the scene's name from the loaded preset, if it has one.
    let scene_text = |d: &Device<Sim>| {
        let slot = &custom::view(d.state()).unwrap().slots[1].slots[0];
        (slot.label.clone(), slot.detail.clone())
    };
    assert_eq!(scene_text(&device), ("Scene C".into(), "Scene".into()));
    device.push(Event::Action(Action::SceneLabel {
        scene: tetrad_engine::SceneIndex::new(2).unwrap(),
        label: "Lead".into(),
    }));
    assert!(device.step().is_none());
    assert_eq!(scene_text(&device), ("Lead".into(), "Scene C".into()));
}

/// A switch runs its actions in order, each in its Mappings mode: a momentary bypass comes
/// back on the release, and a parameter in Toggle swaps between its A and B on each press.
#[test]
fn a_custom_switch_runs_several_actions_in_their_modes() {
    use tetrad_app::device::Action;
    use tetrad_app::device::custom;
    use tetrad_ui::{
        ActionEdit, BlockTarget, CustomCommand, FieldId, Gesture, LayoutScope, ModeKind,
        SlotAction, SlotEdit,
    };

    let web = repository_of(
        json!({
            "id": "test.mapper", "name": "Test Mapper", "version": "1.0.0",
            "description": "Maps CC to gain.", "api": 10,
            "footswitchMode": { "name": "Custom", "pages": 1 }
        }),
        None,
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot_over(media, web, MemFiles::default());
    let light = GridPosition::new(0, 2).unwrap();
    let action = |index, edit| CustomCommand::Slot {
        scope: LayoutScope::Global,
        page: 0,
        slot: 0,
        gesture: Gesture::Press,
        edit: SlotEdit::Action { index, edit },
    };
    let bypass = SlotAction::Block {
        position: light,
        target: BlockTarget::Bypass,
    };
    let level = SlotAction::Block {
        position: light,
        target: BlockTarget::Parameter(0),
    };
    for command in [
        action(0, ActionEdit::Set(bypass)),
        action(0, ActionEdit::Mode(ModeKind::Momentary)),
        action(1, ActionEdit::Set(level)),
        action(1, ActionEdit::Mode(ModeKind::Toggle)),
    ] {
        device.push(Event::Custom(command));
        assert!(device.step().is_none());
    }
    let view = custom::view(device.state()).unwrap();
    let shown = &view.slots[0].slots[0].actions;
    assert_eq!(shown.len(), 2);
    let ids: Vec<_> = shown[1].fields.iter().map(|field| field.id).collect();
    assert_eq!(ids, [FieldId::A, FieldId::B, FieldId::Fade]);
    assert_eq!(
        shown[1].mode.as_ref().map(|mode| mode.kind),
        Some(ModeKind::Toggle)
    );

    let site = Site::Slot(Slot {
        row: Row::new(0).unwrap(),
        column: Column::new(2).unwrap(),
    });
    let block = |d: &Device<Sim>| {
        let current = d.state().current.as_ref().unwrap();
        let block = current.deployment.layout().instance(site).unwrap();
        let scene = current.deployment.scene();
        (block.bypass.at(scene), block.params[0].at(scene))
    };
    let switch = |d: &mut Device<Sim>, value: i32| {
        let element = tetrad_hal::node::Element::all().next().unwrap();
        d.push(Event::Hal(tetrad_hal::hal::Event::Stomp { element, value }));
        for _ in 0..4 {
            assert!(d.step().is_none());
        }
    };
    for _ in 0..2 {
        device.push(Event::Action(Action::CycleMode));
        assert!(device.step().is_none());
    }
    assert!(device.state().performance.footswitch.custom);
    let (bypassed, start) = block(&device);
    switch(&mut device, 1);
    let (held, toggled) = block(&device);
    assert_eq!(
        held, !bypassed,
        "the bypass changes while the switch is down"
    );
    assert!((toggled - start).abs() > 0.01, "the press sets B");
    switch(&mut device, 0);
    assert_eq!(
        block(&device),
        (bypassed, toggled),
        "the release ends only the bypass"
    );
    switch(&mut device, 1);
    switch(&mut device, 0);
    assert_eq!(block(&device), (bypassed, start), "the next press sets A");

    // With a Fade time, a press moves the value in steps. A press during a fade turns it back,
    // also when the fade goes to A.
    let fade = ActionEdit::Field {
        field: FieldId::Fade,
        ticks: 20,
    };
    device.push(Event::Custom(action(1, fade)));
    assert!(device.step().is_none());
    let view = custom::view(device.state()).unwrap();
    assert_eq!(view.slots[0].slots[0].actions[1].fields[2].text, "1 s");
    let at = |value: f32| move |d: &Device<Sim>| (block(d).1 - value).abs() < 1e-4;
    let tap = |d: &mut Device<Sim>| {
        switch(d, 1);
        switch(d, 0);
    };
    let aim = |d: &Device<Sim>| d.state().fades.target(site, 0);
    let (low, high) = (start.min(toggled), start.max(toggled));
    tap(&mut device);
    assert!(!at(toggled)(&device), "the press does not jump to B");
    pump(&mut device, "a value between A and B", |d| {
        (low + 1e-4..high - 1e-4).contains(&block(d).1)
    });
    tap(&mut device);
    assert_eq!(aim(&device), Some(start), "the second press turns to A");
    tap(&mut device);
    assert_eq!(aim(&device), Some(toggled), "the third press turns to B");
    pump(&mut device, "the end of the fade at B", at(toggled));
    assert_eq!(aim(&device), None);

    // Each action reads what the one before left: two momentary bypasses of one block flip it
    // twice, and the release leaves it where it started.
    let bypass = SlotAction::Block {
        position: light,
        target: BlockTarget::Bypass,
    };
    for command in [
        action(1, ActionEdit::Set(bypass)),
        action(1, ActionEdit::Mode(ModeKind::Momentary)),
    ] {
        device.push(Event::Custom(command));
        assert!(device.step().is_none());
    }
    switch(&mut device, 1);
    assert_eq!(block(&device).0, bypassed, "flipped twice while held");
    switch(&mut device, 0);
    assert_eq!(
        block(&device).0,
        bypassed,
        "and where it started after the release"
    );
}

/// Footswitch presses of a switch with a double press wait for a second press, and two
/// adjacent switches pressed together run their combo instead of their presses.
#[test]
fn custom_mode_footswitches_run_double_presses_and_combos() {
    use tetrad_app::device::Action;
    use tetrad_hal::hal::Event as HalEvent;
    use tetrad_hal::node::Element;
    use tetrad_ui::{
        BlockTarget, COMBO_PRESS, CustomCommand, DOUBLE_PRESS, Gesture, LayoutScope, SettingId,
        SettingValue, SlotAction, SlotEdit, SystemAction,
    };

    let web = repository_of(
        json!({
            "id": "test.mapper", "name": "Test Mapper", "version": "1.0.0",
            "description": "Maps CC to gain.", "api": 10,
            "footswitchMode": { "name": "Custom", "pages": 1 }
        }),
        None,
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let files = MemFiles::default();
    let (mut device, media) = boot_over(media, web, files.clone());
    let scene = |action| first_action(SlotAction::System(SystemAction::Scene(action)));
    let bypass = first_action(SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    });
    for (slot, gesture, edit) in [
        (0, Gesture::Press, scene(1)),
        (0, Gesture::Double, scene(2)),
        (0, Gesture::Combo(1), scene(3)),
        (1, Gesture::Press, scene(0)),
        (2, Gesture::Press, bypass.clone()),
        (
            2,
            Gesture::Press,
            SlotEdit::Action {
                index: 0,
                edit: tetrad_ui::ActionEdit::Mode(tetrad_ui::ModeKind::Momentary),
            },
        ),
        (2, Gesture::Double, scene(2)),
        (6, Gesture::Press, bypass),
        (
            6,
            Gesture::Press,
            SlotEdit::Action {
                index: 0,
                edit: tetrad_ui::ActionEdit::Mode(tetrad_ui::ModeKind::Momentary),
            },
        ),
        (6, Gesture::Double, scene(2)),
    ] {
        device.push(Event::Custom(CustomCommand::Slot {
            scope: LayoutScope::Global,
            page: 0,
            slot,
            gesture,
            edit,
        }));
        assert!(device.step().is_none());
    }
    for _ in 0..2 {
        device.push(Event::Action(Action::CycleMode));
        assert!(device.step().is_none());
    }
    assert!(device.state().performance.footswitch.custom);
    let scene = |d: &Device<Sim>| {
        let current = d.state().current.as_ref().unwrap();
        current.deployment.scene().index()
    };
    // Edges by hardware switch (A–D are 0–3), pushed together, reach the device at one time.
    let edges = |d: &mut Device<Sim>, edges: &[(u8, i32)]| {
        for &(index, value) in edges {
            let element = Element::all().nth(usize::from(index)).unwrap();
            d.push(Event::Hal(HalEvent::Stomp { element, value }));
        }
        assert!(d.step().is_none());
    };
    let clock = |d: &Device<Sim>| {
        use tetrad_dsp_host::session::Clock;
        d.platform().clock.now()
    };

    // One tap of A: its press waits for a second press, then runs.
    let tapped = clock(&device);
    edges(&mut device, &[(0, 1), (0, 0)]);
    assert_eq!(scene(&device), 0, "the press waits");
    pump(&mut device, "the press after the wait", |d| scene(d) == 1);
    assert!(clock(&device) >= tapped + DOUBLE_PRESS);
    // Two taps of A: the double press; the press never runs.
    edges(&mut device, &[(0, 1), (0, 0), (0, 1), (0, 0)]);
    assert_eq!(scene(&device), 2);
    // A and B together: the combo.
    edges(&mut device, &[(0, 1), (1, 1)]);
    assert_eq!(scene(&device), 3);
    edges(&mut device, &[(1, 0), (0, 0)]);
    // B alone: its press after the combo window.
    let pressed = clock(&device);
    edges(&mut device, &[(1, 1)]);
    pump(&mut device, "B's press", |d| scene(d) == 0);
    assert!(clock(&device) >= pressed + COMBO_PRESS);
    edges(&mut device, &[(1, 0)]);
    assert_eq!(device.state().custom.deadline(), None);

    // A tap of C's momentary bypass that waited: the press and its release run together at the
    // end of the wait, and the block ends where it started.
    let bypassed = |d: &Device<Sim>| {
        let current = d.state().current.as_ref().unwrap();
        let site = Site::Slot(Slot {
            row: Row::new(0).unwrap(),
            column: Column::new(2).unwrap(),
        });
        let block = current.deployment.layout().instance(site).unwrap();
        block.bypass.at(current.deployment.scene())
    };
    let before = bypassed(&device);
    edges(&mut device, &[(2, 1), (2, 0)]);
    pump(&mut device, "the tap after the wait", |d| {
        d.state().custom.deadline().is_none()
    });
    for _ in 0..4 {
        assert!(device.step().is_none());
    }
    assert_eq!(bypassed(&device), before);
    // C and G (one block, both momentary) held together past the wait: their presses run one
    // after the other, and their releases bring the block back.
    // G is hardware switch 7 (hardware 4 is Down).
    edges(&mut device, &[(2, 1), (7, 1)]);
    pump(&mut device, "the held presses", |d| {
        d.state().custom.deadline().is_none()
    });
    edges(&mut device, &[(2, 0)]);
    edges(&mut device, &[(7, 0)]);
    assert_eq!(bypassed(&device), before);

    // Settings › Double Press & Combo: 500 ms. A's press waits that long, and the time is
    // saved and read again after a restart.
    let longest = SettingValue::Choice(4);
    device.push(Event::Action(Action::ChangeSetting {
        id: SettingId::DoublePressTime,
        value: longest.clone(),
    }));
    assert!(device.step().is_none());
    let tapped = clock(&device);
    edges(&mut device, &[(0, 1), (0, 0)]);
    pump(&mut device, "the press after 500 ms", |d| scene(d) == 1);
    assert!(clock(&device) >= tapped + Duration::from_millis(500));
    drop(device);
    let (device, _media) = boot_over(media, Web::default(), files);
    let settings = tetrad_app::device::custom::settings(device.state());
    assert_eq!(settings[0], (SettingId::DoublePressTime, longest));
}

/// A program installs with its files and starts from its page with `{app}` resolved. While it
/// runs it has the screen and the footswitches: Tetrad presents no frame and ignores a
/// footswitch. A touch held for 2 s ends it, and Tetrad draws the screen again.
#[test]
fn a_program_takes_the_screen_until_a_held_touch_ends_it() {
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let manifest = json!({
        "id": "test.mapper", "name": "Test Mapper", "version": "1.0.0", "api": 10,
        "app": {"label": "Play", "exec": "game", "args": ["-iwad", "{app}/game.wad"]}
    });
    let files: [(&str, &[u8]); 2] = [("game", b"\x7fELF"), ("game.wad", b"IWAD")];
    let web = repository_of_files(manifest, None, None, &files);
    let (mut device, _media) = boot(media, web);
    pump(&mut device, "the store load", |d| {
        !view(d).sources.is_empty()
    });
    device.push(Event::Extensions(ExtensionCommand::AddSource {
        repository: SOURCE.into(),
    }));
    pump(&mut device, "the key", |d| view(d).pending_trust.is_some());
    device.push(Event::Extensions(ExtensionCommand::TrustSource {
        repository: SOURCE.into(),
        trust: true,
    }));
    pump(&mut device, "the catalog", |d| {
        !view(d).available.is_empty()
    });
    assert!(view(&device).available[0].app, "the Available row warns");
    device.push(Event::Extensions(ExtensionCommand::Install {
        source: SOURCE.into(),
        id: "test.mapper".into(),
    }));
    approve(&mut device, KEY);
    pump(&mut device, "the install", |d| {
        view(d)
            .installed
            .first()
            .is_some_and(|e| e.app.as_deref() == Some("Play"))
    });

    let apps = device.platform().apps.clone();
    device.push(Event::Extensions(ExtensionCommand::Launch {
        key: KEY.into(),
    }));
    pump(&mut device, "the start", |_| apps.borrow().running);
    let launch = apps.borrow().started[0].clone();
    assert_eq!(std::fs::read(&launch.program).unwrap(), b"\x7fELF");
    let folder = launch.program.parent().unwrap().display().to_string();
    assert_eq!(launch.args, ["-iwad", &format!("{folder}/game.wad")]);
    assert!(launch.dir.ends_with("tetrad/program-data/test.mapper"));

    // In Scene mode, footswitch B would select scene 2.
    device.push(Event::Action(Action::SetMode(FootswitchMode::Scene)));
    assert!(device.step().is_none());
    let shown = device.platform().presented();
    let scene = |d: &Device<Sim>| {
        d.state()
            .current
            .as_ref()
            .unwrap()
            .deployment
            .scene()
            .index()
    };
    let switch_b = Element::all().nth(1).unwrap();
    for value in [1, 0] {
        device.push(Event::Hal(HalEvent::Stomp {
            element: switch_b,
            value,
        }));
    }
    device.push(Event::UiInput(UiInput::Touch(TouchSample {
        x: 400,
        y: 240,
        pressed: true,
    })));
    for _ in 0..50 {
        assert!(device.step().is_none());
    }
    assert!(apps.borrow().running, "a short touch does not end it");
    assert_eq!(scene(&device), 0, "Tetrad ignores the footswitch");
    pump(&mut device, "the held touch", |_| !apps.borrow().running);
    // The rest of the quit touch, here a move to the ⋮ button and the release, reaches no
    // page: it would tap whatever is under the finger.
    for pressed in [true, false] {
        device.push(Event::UiInput(UiInput::Touch(TouchSample {
            x: 764,
            y: 22,
            pressed,
        })));
        assert!(device.step().is_none());
    }
    assert!(
        !device.bridges().ui.view().overlay_open(),
        "the touch opened a menu"
    );
    pump(&mut device, "the whole frame", |d| {
        d.platform().presented() > shown
    });
    assert_eq!(
        device.platform().presented(),
        shown + 1,
        "no frame while it ran, one after"
    );
}

/// The first action of a slot.
fn first_action(action: tetrad_ui::SlotAction) -> tetrad_ui::SlotEdit {
    tetrad_ui::SlotEdit::Action {
        index: 0,
        edit: tetrad_ui::ActionEdit::Set(action),
    }
}

/// The package has no broad control permissions. Assign, save and recall the target, then
/// revoke it while the module still holds an old handle.
#[test]
fn a_target_grants_one_control_and_survives_offline_recall() {
    let web = repository_of(
        json!({
            "id":"test.mapper","name":"Test Mapper","version":"1.0.0","api":10,
            "description":"Maps CC to gain.",
            "targets":[{"id":"mix","label":"Delay mix","kind":"parameter"}],
            "commands":[{"id":"accent","label":"Accent"}],
            "capabilities":["presetsRead","presetsSave","scenesRead"]
        }),
        Some(
            r#"
    let previous;
    export default {
      commands: { accent: { async run({targets, presets, ui}) {
        if (!targets.mix) {
          try { await previous?.setNormalized(0.1); }
          catch (error) { return ui.status(error.code); }
          return ui.status("unassigned");
        }
        previous = targets.mix;
        await targets.mix.setNormalized(0.75);
        const preset = await presets.current();
        if (!preset.dirty) throw new Error("edit was not applied");
        await presets.save({revision:preset.revision});
        await ui.status("saved");
      }}},
      on:{async sceneChanged({targets,event,ui}) {
        previous=targets.mix;
        await ui.status(event.previous + event.current);
      }}
    };"#,
        ),
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, media) = boot(media, web);
    device.platform().wall_clock.set(Some(
        std::time::UNIX_EPOCH + Duration::from_secs(1_791_635_696),
    ));
    install(&mut device);
    let accent = || {
        Event::Extensions(ExtensionCommand::Run {
            key: KEY.into(),
            command: "accent".into(),
        })
    };
    let status = |device: &mut Device<Sim>, text: &str| {
        pump(device, text, |d| {
            view(d).installed[0].status_lines == [text]
        })
    };
    device.push(accent());
    status(&mut device, "unassigned");
    let blocks = view(&device).target_blocks;
    let block = blocks.iter().find(|b| b.location == "Row 1 · 3").unwrap();
    let assign = |binding| {
        Event::Extensions(ExtensionCommand::SetTarget {
            key: KEY.into(),
            target: "mix".into(),
            binding,
        })
    };
    device.push(assign(Some((
        block.id.clone(),
        tetrad_ui::BlockTarget::Parameter(0),
    ))));
    pump(&mut device, "the assigned target", |d| {
        view(d).installed[0].targets[0].assigned.is_some() && !view(d).busy
    });
    device.push(accent());
    status(&mut device, "saved");
    assert_eq!(gain(&device), 0.75);
    drop(device);
    let (mut device, _media) = boot(media, Web::default());
    pump(&mut device, "the offline target", |d| {
        state_of(d) == Some(ExtensionState::Running)
    });
    assert!(view(&device).installed[0].targets[0].assigned.is_some());
    assert_eq!(gain(&device), 0.75);
    device.push(Event::Action(Action::SelectScene(
        tetrad_engine::SceneIndex::new(3).unwrap(),
    )));
    status(&mut device, "AD");
    device.push(assign(None));
    device.push(accent());
    status(&mut device, "scopeClosed");
    assert_ne!(gain(&device), 0.1);
    assert!(view(&device).installed[0].targets[0].assigned.is_none());
}

/// Edits are acknowledged after the reducer commits. A retained snapshot cannot overwrite
/// the newer value, even if both writes came from the same handler.
#[test]
fn a_control_write_returns_the_applied_revision_before_the_next_call() {
    let web = repository_with(
        r#"export default { on:{ async ready({controls,ui}) {
        const read=async()=> (await controls.blocks({limit:32})).find(b=>b.row===0&&b.column===2).parameters[0];
        const old=await read();
        await old.setNormalized(0.25);
        const now=await read();
        try { await old.setNormalized(0.9); }
        catch(error) { return ui.status(now.normalized+" "+error.code); }
        throw new Error("stale edit succeeded");
    }}};"#,
        &["controlsRead", "controlsEdit"],
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, web);
    install(&mut device);
    pump(&mut device, "a stale edit error", |d| {
        view(d).installed[0].status_lines == ["0.25 conflict"]
    });
    assert_eq!(gain(&device), 0.25);
}

#[test]
fn a_runner_fault_does_not_redirect_reserved_messages_to_native_midi() {
    let web = repository_with(
        r#"export default {
            setup({midi}) { midi.reserveChannel(2); },
            on: { midiMessage() { while (true) {} } }
        };"#,
        &["midiReceive"],
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, web);
    install(&mut device);
    midi(&device, &[0xb1, 20, 127]);
    pump(&mut device, "a runner fault", |d| {
        matches!(state_of(d), Some(ExtensionState::Faulted(_)))
    });
    assert_eq!(device.bridges().extensions.reserved_channels(), 1 << 1);
    device.push(Event::Extensions(ExtensionCommand::SetEnabled {
        key: KEY.into(),
        enabled: false,
    }));
    pump(&mut device, "the released channel", |d| {
        d.bridges().extensions.reserved_channels() == 0
    });
}

/// Run the packaged page commands through the same approval and reducer paths as on the unit.
#[test]
fn custom_page_commands_leave_the_native_layout_in_place_when_disabled() {
    let Some(dir) = std::env::var_os("TETRAD_EXTENSIONS_DIR") else {
        eprintln!("skipped: set TETRAD_EXTENSIONS_DIR (scripts/stage-extensions.sh)");
        return;
    };
    const ID: &str = "tetrad.custom-footswitch";
    let key = format!("{SOURCE}:{ID}");
    let dir = std::path::Path::new(&dir);
    let web = Web::default();
    let catalog = std::fs::read(dir.join("tetrad-extensions.json")).unwrap();
    let entry = serde_json::from_slice::<tetrad_extensions::catalog::Catalog>(&catalog)
        .unwrap()
        .latest(ID)
        .expect("missing Custom Footswitch package")
        .clone();
    {
        let mut files = web.0.lock().unwrap();
        for file in [
            "tetrad-extensions.json",
            "tetrad-extensions.sig",
            "tetrad-extensions.pub",
        ] {
            files.insert(
                format!("https://raw.githubusercontent.com/{SOURCE}/HEAD/{file}"),
                std::fs::read(dir.join(file)).unwrap(),
            );
        }
        files.insert(
            format!(
                "https://github.com/{SOURCE}/releases/download/{}/{}",
                entry.asset.tag, entry.asset.name
            ),
            std::fs::read(dir.join("packages").join(entry.asset.name)).unwrap(),
        );
    }
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _media) = boot(media, web);
    install_id(&mut device, ID);
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    pump(&mut device, "Custom mode", |d| {
        d.state().performance.footswitch.custom
    });
    for page in [2, 3, 4, 1, 2] {
        device.push(Event::Extensions(ExtensionCommand::Run {
            key: key.clone(),
            command: format!("page-{page}"),
        }));
        pump(&mut device, "Custom page", |d| {
            d.state().custom.page() == page - 1
        });
    }
    device.push(Event::Extensions(ExtensionCommand::SetEnabled {
        key: key.clone(),
        enabled: false,
    }));
    pump(&mut device, "the disabled extension", |d| {
        view(d)
            .installed
            .iter()
            .any(|e| e.key == key && e.state == ExtensionState::Disabled)
    });
    assert!(device.state().performance.footswitch.custom);
    assert_eq!(device.state().custom.page(), 1);
}
