//! (O) Public device operations for SDK v2. All arguments from a runner are untrusted.
//! Domain edits use native actions. Only operations needing a Device borrow are deferred.
use std::time::Duration;
use tetrad_extensions::protocol::Operation as Op;

use serde::Deserialize;
use serde_json::{Value as Json, json};
use tetrad_engine::SceneIndex;
use tetrad_extensions::manifest::Capability;
use tetrad_extensions::protocol::{CallResult, ErrorCode};
use tetrad_settings::controls::FootswitchMode;
use tetrad_ui::{PageStep, Screen, SystemAction};

use crate::device::{
    Current, Device, State,
    actions::{self, Action},
    custom, features, leds, mappings,
    platform::Platform,
    preset,
};
use crate::tempo::TempoParam;

mod assignments;
pub(in crate::device) mod grid;
mod library;
mod scenes;

type Result<T> = std::result::Result<T, CallResult>;

/// An operation outside this table cannot be requested by a runner. The flag marks
/// a write (requires an open handler scope, even if a permission also allows reads).
pub(super) fn permission(method: Op) -> Option<(Capability, bool)> {
    use Capability::*;
    Some(match method {
        Op::ScenesCurrent | Op::ScenesList | Op::ScenesValues => (ScenesRead, false),
        Op::ScenesSelect => (ScenesSelect, true),
        Op::ScenesRename
        | Op::ScenesSetColor
        | Op::ScenesSetParameterMode
        | Op::ScenesSetBypassMode => (ScenesEdit, true),
        Op::TempoCurrent
        | Op::TunerCurrent
        | Op::LooperCurrent
        | Op::PerformanceCurrent
        | Op::PerformanceStatus => (PerformanceRead, false),
        Op::TempoTap
        | Op::TempoSet
        | Op::MetronomeSetEnabled
        | Op::TunerOpen
        | Op::TunerClose
        | Op::LooperPress
        | Op::PerformanceSetMode
        | Op::PerformanceSetPage
        | Op::PerformanceSetGigView
        | Op::PerformanceSetLed => (PerformanceWrite, true),
        Op::PresetsCurrent => (PresetsRead, false),
        Op::PresetsLoad | Op::PresetsStep => (PresetsLoad, true),
        Op::PresetsSave => (PresetsSave, true),
        Op::GridCurrent => (GridRead, false),
        Op::GridAdd
        | Op::GridReplace
        | Op::GridRemove
        | Op::GridMove
        | Op::GridSwap
        | Op::GridCopy
        | Op::GridSplit
        | Op::GridMix
        | Op::GridInput
        | Op::GridOutput => (GridEdit, true),
        Op::LibrarySetlists | Op::LibraryPresets | Op::LibraryCaptures | Op::LibraryIrs => {
            (LibraryRead, false)
        }
        Op::LibraryRenamePreset | Op::LibraryCopyPreset => (LibraryEdit, true),
        Op::MetersCurrent => (MetersRead, false),
        Op::MappingsList | Op::CustomPage => (MappingsRead, false),
        Op::MappingsAssignScene | Op::CustomAssignScene => (MappingsEdit, true),
        Op::BleNotify
        | Op::BlocksPublish
        | Op::ControlsList
        | Op::ControlsSet
        | Op::ControlsSetBypass
        | Op::ControlsToggleBypass
        | Op::MidiSend
        | Op::StorageDelete
        | Op::StorageGet
        | Op::StorageSet
        | Op::TargetsAssigned
        | Op::TargetsSet
        | Op::TriggersFire
        | Op::UiConfirm
        | Op::UiNotice
        | Op::UiPage
        | Op::UiSetStatus => return None,
    })
}

/// (O) Each runner owns eight optional colours. Leaving the preset or scene
/// expires the hints and stopping the runner drops them with its session.
#[derive(Debug, Default)]
pub(super) struct LedHints {
    generation: u64,
    slots: leds::Hints,
}

impl LedHints {
    fn merge(&self, generation: u64, frame: &mut leds::Hints) {
        if self.generation == generation {
            for (current, hint) in frame.iter_mut().zip(self.slots) {
                *current = current.or(hint);
            }
        }
    }
}

impl super::Extensions {
    pub(in crate::device) fn led_hints(&self) -> leds::Hints {
        let mut frame = [None; 8];
        // Installation key order breaks ties, independent of event timing.
        for entry in self.slots.values() {
            if entry.state == super::RunState::Running
                && let Some(session) = &entry.session
            {
                session.leds.merge(self.generation, &mut frame);
            }
        }
        frame
    }
}

pub(super) fn set_led(hints: &mut LedHints, generation: u64, params: &Json) -> CallResult {
    let Ok(slot @ 0..=7) = field::<u8>(params, "slot") else {
        return invalid("LED slot must be 0 to 7");
    };
    let color = match params.get("color") {
        Some(Json::Null) => None,
        _ => match field::<[u8; 3]>(params, "color") {
            Ok(color) => Some(color),
            Err(error) => return error,
        },
    };
    if hints.generation != generation {
        hints.generation = generation;
        hints.slots = [None; 8];
    }
    hints.slots[usize::from(slot)] = color;
    CallResult::Ok(Json::Null)
}

pub(in crate::device) fn deferred(method: Op) -> bool {
    matches!(
        method,
        Op::PresetsLoad
            | Op::PresetsStep
            | Op::PresetsSave
            | Op::LibraryIrs
            | Op::LibraryCaptures
            | Op::MappingsList
            | Op::CustomPage
            | Op::MappingsAssignScene
            | Op::CustomAssignScene
    )
}

/// Invoked on the device after checking caller identity, grants and handler lifetime.
pub(in crate::device) fn run<P: Platform>(
    device: &mut Device<P>,
    method: Op,
    params: &Json,
) -> CallResult {
    let result = match method {
        Op::PresetsLoad | Op::PresetsStep | Op::PresetsSave => {
            library::recall_or_save(device, method, params)
        }
        Op::LibraryIrs | Op::LibraryCaptures => {
            library::media(device.bridges.ui.media(), method, params)
        }
        Op::MappingsList | Op::CustomPage | Op::MappingsAssignScene | Op::CustomAssignScene => {
            assignments::run(device, method, params)
        }
        _ => return CallResult::error(ErrorCode::UnknownMethod, "unknown device operation"),
    };
    result.map_or_else(|error| error, CallResult::Ok)
}

fn invalid(message: &str) -> CallResult {
    CallResult::error(ErrorCode::InvalidParams, message)
}

fn unavailable(message: &str) -> CallResult {
    CallResult::error(ErrorCode::Unresolved, message)
}

fn field<'a, T: Deserialize<'a>>(params: &'a Json, key: &str) -> Result<T> {
    T::deserialize(&params[key]).map_err(|_| invalid(&format!("missing or invalid {key}")))
}

fn current(state: &State) -> Result<&Current> {
    state
        .current
        .as_ref()
        .ok_or_else(|| unavailable("no preset loaded"))
}

/// JSON numbers cannot hold all revision values. Require the exact string returned
/// by the snapshot, even for edits with the same model at the same grid position.
fn check_revision(state: &State, params: &Json) -> Result<()> {
    current(state)?;
    if field::<&str>(params, "revision")? != state.current.revision().to_string() {
        return Err(CallResult::error(
            ErrorCode::Conflict,
            "preset changed, read it again",
        ));
    }
    Ok(())
}

fn scene(params: &Json) -> Result<SceneIndex> {
    let scene: &str = field(params, "scene")?;
    match *scene.as_bytes() {
        [letter @ b'A'..=b'H'] => Ok(SceneIndex::new(letter - b'A').expect("scene A to H")),
        _ => Err(invalid("scene must be A to H")),
    }
}

fn page(params: &Json) -> Result<u8> {
    match field::<u8>(params, "page")? {
        value @ 1..=tetrad_ui::CUSTOM_PAGES => Ok(value - 1),
        _ => Err(invalid("page must be 1 to 4")),
    }
}

fn letter(index: usize) -> char {
    "ABCDEFGH".as_bytes()[index].into()
}

fn scene_info(state: &State, list: bool) -> Result<Json> {
    let loaded = current(state)?;
    let preset = &loaded.preset;
    let info = |index| {
        json!({
            "letter": letter(index),
            "name": preset.scene_display_name(index).unwrap_or_default(),
            "color": preset.scene_colors.get(index).copied().unwrap_or_default(),
            "revision": state.current.revision().to_string(),
        })
    };
    Ok(if list {
        (0..tetrad_engine::SCENES).map(info).collect()
    } else {
        info(loaded.deployment.scene().index())
    })
}

fn scene_edit(state: &State, params: &Json, method: Op) -> Result<Action> {
    check_revision(state, params)?;
    let scene = scene(params)?;
    if method == Op::ScenesSetColor {
        return Ok(Action::SceneColor {
            scene,
            raw_color: field(params, "color")?,
        });
    }
    let name: &str = field(params, "name")?;
    if name.chars().take(21).count() > 20 || name.chars().any(char::is_control) {
        return Err(invalid("a scene name is at most 20 printable characters"));
    }
    Ok(Action::SceneLabel {
        scene,
        label: name.to_owned(),
    })
}

pub(in crate::device) fn mode(state: &State) -> &'static str {
    match state.settings.settings().mode.mode() {
        FootswitchMode::Preset => "preset",
        FootswitchMode::Scene => "scene",
        FootswitchMode::PresetScene => "presetScene",
        FootswitchMode::ScenePreset => "scenePreset",
        FootswitchMode::Stomp => "custom",
        FootswitchMode::PresetStomp => "presetCustom",
        FootswitchMode::SceneStomp => "sceneCustom",
        FootswitchMode::StompPreset => "customPreset",
        FootswitchMode::StompScene => "customScene",
    }
}

pub(in crate::device) fn performance_info(state: &State) -> Json {
    json!({
        "mode": mode(state), "customPage": state.custom.page() + 1, "gigView": state.screen == Screen::Gig,
        "pedals": state.pedals.map(|pedal| pedal.position.filter(|_| pedal.is_active())),
    })
}

pub(in crate::device) fn meters(state: &State) -> Json {
    let clips = state.grid_clips.view(state.now);
    json!({
        "cpuPercent": state.cpu.percent(),
        "inputs": state.io_meters.inputs, "outputs": state.io_meters.outputs,
        "rowMeters": state.row_meters,
        "inputClips": clips.inputs, "outputClips": clips.outputs,
    })
}

fn performance(
    method: Op,
    params: &Json,
    state: &State,
    last_tap: &mut Option<Duration>,
) -> Result<Vec<Action>> {
    let action = match method {
        Op::TempoTap | Op::TempoSet => {
            if state.clock_bpm.is_some() {
                return Err(unavailable("tempo follows MIDI clock"));
            }
            if method == Op::TempoTap {
                return Ok(mappings::press(
                    SystemAction::TapTempo,
                    state,
                    state.now,
                    last_tap,
                ));
            }
            let bpm: f32 = field(params, "bpm")?;
            if !(40.0..=240.0).contains(&bpm) {
                return Err(invalid("BPM must be 40 to 240"));
            }
            Action::SetTempo(bpm)
        }
        Op::MetronomeSetEnabled => Action::SetTempoParameter {
            index: TempoParam::Enabled.index() as u32,
            value: f32::from(field::<bool>(params, "enabled")?),
            remote: false,
        },
        Op::TunerOpen | Op::TunerClose => Action::ShowTuner(method == Op::TunerOpen),
        Op::LooperPress => {
            use tetrad_ui::LooperButton::*;
            let button = match field::<&str>(params, "button")? {
                "recordOverdub" => RecordOverdub,
                "playStop" => PlayStop,
                "undo" => Undo,
                "reverse" => Reverse,
                "halfSpeed" => HalfSpeed,
                "oneShot" => OneShot,
                "punchIn" => PunchIn,
                "duplicate" => Duplicate,
                _ => return Err(invalid("unknown looper button")),
            };
            return Ok(mappings::press(
                SystemAction::Looper(button),
                state,
                state.now,
                last_tap,
            ));
        }
        Op::PerformanceSetMode => {
            let mode = match field::<&str>(params, "mode")? {
                "preset" => FootswitchMode::Preset,
                "scene" => FootswitchMode::Scene,
                "custom" => FootswitchMode::Stomp,
                _ => return Err(invalid("unknown footswitch mode")),
            };
            Action::SetMode(mode)
        }
        Op::PerformanceSetPage => {
            let page = page(params)?;
            if !state.performance.footswitch.custom
                || custom::view(state)
                    .and_then(|v| v.playing.get(usize::from(page)).map(|p| p.off))
                    .unwrap_or(true)
            {
                return Err(unavailable("Custom mode or page unavailable"));
            }
            Action::CustomPage(PageStep::Go(page))
        }
        Op::PerformanceSetGigView => Action::ShowGigView(field(params, "open")?),
        _ => {
            return Err(CallResult::error(
                ErrorCode::UnknownMethod,
                "unknown device operation",
            ));
        }
    };
    Ok(vec![action])
}

pub(super) fn call(
    method: Op,
    params: &Json,
    state: &State,
    last_tap: &mut Option<Duration>,
) -> Result<(Json, Vec<Action>)> {
    let mut actions = Vec::new();
    let value = match method {
        Op::ScenesCurrent | Op::ScenesList => scene_info(state, method == Op::ScenesList)?,
        Op::ScenesValues => scenes::values(state, params)?,
        Op::ScenesSetParameterMode | Op::ScenesSetBypassMode => {
            actions.push(scenes::edit(state, method, params)?);
            Json::Null
        }
        Op::ScenesSelect => {
            current(state)?;
            actions.push(Action::SelectScene(scene(params)?));
            Json::Null
        }
        Op::ScenesRename | Op::ScenesSetColor => {
            let action = scene_edit(state, params, method)?;
            actions.push(Action::Undoable(preset::UndoPath::Direct, Box::new(action)));
            Json::Null
        }
        Op::TempoCurrent => json!({
            "bpm": actions::tempo_bpm(state), "clockBpm": state.clock_bpm,
            "metronome": features::scoped_value(state, TempoParam::Enabled.index()).is_some_and(|v| v >= 0.5),
        }),
        Op::TunerCurrent => json!({
            "open": state.screen == Screen::Tuner, "muted": state.tuner_muted,
            "referenceHz": state.settings.settings().tuner.reference_hz(),
            "reading": (state.tuner_hz > 0.0).then_some(state.tuner_hz),
        }),
        Op::LooperCurrent => state.looper.map_or(Json::Null, |status| {
            json!({
                "state": state.looper_playback.cached_state, "reverse": status.in_reverse != 0,
                "halfSpeed": status.half_speed != 0, "oneShot": status.one_shot != 0,
                "armed": status.armed != 0,
            })
        }),
        Op::PerformanceCurrent => performance_info(state),
        Op::PerformanceStatus => json!({
            "device": if state.platform.is_atma() {"quadCortexMini"} else {"quadCortex"},
            "version":env!("CARGO_PKG_VERSION"), "presetLoaded":state.current.is_some(),
            "dspFault":state.dsp_fault.is_some(),"standby":state.ui_leds.standby,
            "clock":{"usb":state.midi_clock.usb_running,"din":state.midi_clock.din_running},
        }),
        Op::MetersCurrent => meters(state),
        Op::PresetsCurrent => library::summary(state),
        Op::GridCurrent => grid::view(state)?,
        Op::GridAdd
        | Op::GridReplace
        | Op::GridRemove
        | Op::GridMove
        | Op::GridSwap
        | Op::GridCopy
        | Op::GridSplit
        | Op::GridMix
        | Op::GridInput
        | Op::GridOutput => {
            actions.push(grid::edit(state, method, params)?);
            Json::Null
        }
        Op::LibrarySetlists | Op::LibraryPresets => library::list(state, method, params)?,
        Op::LibraryRenamePreset | Op::LibraryCopyPreset => {
            actions.push(library::edit(state, method, params)?);
            Json::Null
        }
        _ => return Ok((Json::Null, performance(method, params, state, last_tap)?)),
    };
    Ok((value, actions))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{MODELS, NoFiles, REPORT};
    use super::*;
    use tetrad_catalog::{Catalog, Specs};
    use tetrad_hal::platform::{Platform as HardwarePlatform, Product};
    use tetrad_preset::Preset;
    use tetrad_settings::device::{DeviceSettings, Hardware};

    pub(super) fn loaded() -> State {
        let specs = Specs::resolve(&Catalog::parse(MODELS, REPORT).unwrap()).unwrap();
        let preset = Preset::new_default(
            tetrad_firmware::running().version,
            &preset::SpecsCatalog(&specs),
        )
        .unwrap();
        let prepared = preset::prepare(preset, &specs, false, None, Default::default()).unwrap();
        let (settings, _) = DeviceSettings::load(&NoFiles, Hardware::QuadCortex).unwrap();
        let mut state = State::new(Product::QuadCortex, HardwarePlatform::QcOriginal, settings);
        state.specs = Some(specs);
        *state.current.get_mut() = Some(Current {
            path: None,
            preset: prepared.preset,
            migration: prepared.migration,
            deployment: prepared.deployment,
        });
        state
    }

    #[test]
    fn scene_write_invalidates_both_scene_and_grid_edits_from_old_snapshot() {
        let mut state = loaded();
        let scenes = scene_info(&state, true).unwrap();
        let grid = grid::view(&state).unwrap();
        assert_eq!(scenes[7]["letter"], "H");
        let params = json!({"scene":"H","revision":scenes[7]["revision"],"name":"Lead"});
        let (_, mut actions) = call(Op::ScenesRename, &params, &state, &mut None).unwrap();
        let action = actions.pop().unwrap();
        assert!(matches!(action, Action::Undoable(..)));
        actions::reduce(action, &mut state).unwrap();
        assert_eq!(scene_info(&state, true).unwrap()[7]["name"], "Lead");
        for (method, request) in [
            (Op::ScenesRename, params),
            (
                Op::GridInput,
                json!({"revision":grid["revision"],"row":0,"port":0}),
            ),
        ] {
            let Err(CallResult::Error(error)) = call(method, &request, &state, &mut None) else {
                panic!("stale write accepted")
            };
            assert_eq!(error.code, ErrorCode::Conflict);
        }
    }

    fn prepare_change(state: &mut State, action: Action) -> preset::LayoutChange {
        let effects = actions::reduce(action, state).unwrap();
        let mut change = effects
            .into_iter()
            .find_map(|effect| match effect {
                crate::device::Effect::DeployLayout(change) => Some(change),
                _ => None,
            })
            .unwrap();
        assert!(change.take_undo().is_some());
        change
    }

    #[test]
    fn scene_modes_follow_the_block_and_hide_non_numeric_parameters() {
        let mut state = loaded();
        let add = json!({"at":{"row":0,"column":0},"model":14001,"revision":state.current.revision().to_string()});
        let action = grid::edit(&state, Op::GridAdd, &add).unwrap();
        prepare_change(&mut state, action).commit(state.current.get_mut().as_mut().unwrap());
        let mut args = json!({"site":"slot","row":0,"column":0,"revision":state.current.revision().to_string(),"model":14001,"index":0,"enabled":true});
        let before = scenes::values(&state, &args).unwrap();
        assert_eq!(before["parameters"].as_array().unwrap().len(), 5);
        assert_eq!(
            before["parameters"][0]["values"].as_array().unwrap().len(),
            8
        );
        for method in [Op::ScenesSetParameterMode, Op::ScenesSetBypassMode] {
            let (_, mut actions) = call(method, &args, &state, &mut None).unwrap();
            prepare_change(&mut state, actions.pop().unwrap())
                .commit(state.current.get_mut().as_mut().unwrap());
            assert!(scenes::values(&state, &args).is_err());
            args["revision"] = json!(state.current.revision().to_string());
        }
        let after = scenes::values(&state, &args).unwrap();
        assert_eq!(after["parameters"][0]["sceneMode"], true);
        assert_eq!(after["bypassMode"], true);
        args["index"] = json!(5);
        assert!(scenes::edit(&state, Op::ScenesSetParameterMode, &args).is_err());
        args["model"] = json!(1);
        assert!(scenes::edit(&state, Op::ScenesSetBypassMode, &args).is_err());
    }

    #[test]
    fn grid_add_prepares_an_undoable_deploy_and_cannot_overwrite_a_block() {
        let mut state = loaded();
        let at = json!({"row":0,"column":0});
        let mut params =
            json!({"at":at, "model":14001, "revision":grid::view(&state).unwrap()["revision"]});
        let action = grid::edit(&state, Op::GridAdd, &params).unwrap();
        let change = prepare_change(&mut state, action);
        assert_eq!(grid::view(&state).unwrap()["blocks"], json!([]));
        change.commit(state.current.get_mut().as_mut().unwrap());
        let view = grid::view(&state).unwrap();
        assert_eq!(view["blocks"][0]["model"], 14001);
        params["revision"] = view["revision"].clone();
        assert!(grid::edit(&state, Op::GridAdd, &params).is_err());
        params["model"] = json!(25000);
        assert!(grid::edit(&state, Op::GridReplace, &params).is_err());
    }

    #[test]
    fn led_hints_obey_session_priority_and_native_views() {
        use crate::device::Effect;
        use tetrad_hal::hal::Command;
        let mut first = LedHints::default();
        let mut second = LedHints::default();
        for (session, color) in [(&mut first, [255, 0, 0]), (&mut second, [0, 255, 0])] {
            let result = set_led(session, 1, &json!({"slot":4,"color":color}));
            assert!(matches!(result, CallResult::Ok(_)));
        }
        assert!(matches!(
            set_led(&mut first, 1, &json!({"slot":4,"color":[0,256,0]})),
            CallResult::Error(_)
        ));
        let merge = |a: &LedHints, generation| {
            let mut hints = [None; 8];
            a.merge(generation, &mut hints);
            second.merge(generation, &mut hints);
            hints
        };
        let hints = merge(&first, 1);
        assert_eq!(hints[4], Some([255, 0, 0]));
        set_led(&mut first, 1, &json!({"slot":4,"color":null}));
        assert_eq!(merge(&first, 1)[4], Some([0, 255, 0]));
        assert_eq!(merge(&first, 2), [None; 8]);

        let mut state = loaded();
        state.performance.footswitch.custom = true;
        let mut leds = leds::Leds::default();
        let slot_e = |effects: Vec<Effect>| {
            effects.into_iter().find_map(|effect| match effect {
                Effect::Hal(Command::ElementLed(led)) if led.index == 5 => {
                    Some([led.red, led.green, led.blue])
                }
                _ => None,
            })
        };
        assert_eq!(
            slot_e(leds.update_with_hints(&state, hints)),
            Some([255, 0, 0])
        );
        state.ui_leds.editor = true;
        assert_eq!(
            slot_e(leds.update_with_hints(&state, hints)),
            Some([0, 0, 0])
        );
        state.ui_leds.editor = false;
        assert_eq!(
            slot_e(leds.update_with_hints(&state, hints)),
            Some([255, 0, 0])
        );
        assert_eq!(slot_e(leds.update(&state)), Some([0, 0, 0]));
    }

    #[test]
    fn deferred_media_pages_only_return_the_requested_user_collection() {
        use tetrad_ui::{MediaEntry, MediaFolder};
        let entries = [
            MediaEntry {
                folder: MediaFolder::FactoryIrs,
                name: "Factory".into(),
                value: "0".into(),
            },
            MediaEntry {
                folder: MediaFolder::MyIrs,
                name: "Cab".into(),
                value: "1".into(),
            },
            MediaEntry {
                folder: MediaFolder::MyCaptures,
                name: "Amp".into(),
                value: "2".into(),
            },
        ];
        for (method, id, name) in [
            (Op::LibraryIrs, "1", "Cab"),
            (Op::LibraryCaptures, "2", "Amp"),
        ] {
            assert!(deferred(method));
            assert_eq!(permission(method), Some((Capability::LibraryRead, false)));
            let value = library::media(&entries, method, &json!({})).unwrap();
            assert_eq!(
                value,
                json!({"items":[{"id":id,"name":name}],"nextCursor":null})
            );
            assert!(library::media(&entries, method, &json!({"cursor":"bogus"})).is_err());
        }
    }

    #[test]
    fn status_omits_device_identifiers_and_a_timed_out_note_stays_hidden() {
        let mut state = loaded();
        state.info.mac = Some("private".into());
        let read =
            |method: Op, state: &State| call(method, &Json::Null, state, &mut None).unwrap().0;
        assert_eq!(
            read(Op::PerformanceStatus, &state),
            json!({
                "device":"quadCortex","version":env!("CARGO_PKG_VERSION"),"presetLoaded":true,
                "dspFault":false,"standby":false,"clock":{"usb":false,"din":false},
            })
        );
        features::tuner_reading(&mut state, Some(220.0));
        let tuner = read(Op::TunerCurrent, &state);
        assert_eq!(tuner["referenceHz"], 440.0);
        assert_eq!(tuner["reading"], 220.0);
        features::tuner_reading(&mut state, None);
        assert_eq!(read(Op::TunerCurrent, &state)["reading"], Json::Null);
    }

    #[test]
    fn tap_uses_native_interval_and_external_clock_blocks_writes() {
        let mut state = loaded();
        let mut last_tap = None;
        let tap = |state: &State, last: &mut Option<Duration>| {
            performance(Op::TempoTap, &Json::Null, state, last)
        };
        assert!(tap(&state, &mut last_tap).unwrap().is_empty());
        state.now += Duration::from_millis(500);
        assert_eq!(
            tap(&state, &mut last_tap).unwrap(),
            [Action::SetTempo(120.0)]
        );
        state.clock_bpm = Some(100);
        assert!(tap(&state, &mut last_tap).is_err());
        assert!(performance(Op::TempoSet, &json!({"bpm": 120}), &state, &mut last_tap).is_err());
    }
}
