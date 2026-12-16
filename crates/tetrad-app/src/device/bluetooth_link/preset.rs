//! Link preset protocol 2 (O). A phone edits the live deployment only after negotiating
//! this protocol, authenticating and reading that exact revision.
use std::time::Duration;
use tetrad_extensions::protocol::Operation;

use serde_json::{Value as Json, json};
use tetrad_catalog::{ModelSpec, ParamSpec, ParameterType};
use tetrad_dsp_host::session::Clock;
use tetrad_engine::{Column, Instance, Row, SCENES, SceneIndex, Scened, Site, Slot};
use tetrad_extensions::protocol::CallResult;
use tetrad_ui::{BankSlot, ModelCategory};

use super::{Device, Op, Platform};
use crate::device::{
    Effect, State,
    actions::Action,
    extensions::domains::{self, grid},
    preset::{PresetEdit, UndoPath},
};

pub(super) const VERSION: u32 = 2;
const CHANGED: &str = "The preset changed on the unit. Read it again.";
const INVALID: &str = "Invalid preset edit";
const PAGE_SIZE: usize = 32;
const MAX_PARAMS: usize = 128;
type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Default)]
pub(super) struct Session {
    negotiated: bool,
    shown: Option<u64>,
    next_push: Duration,
}

impl Session {
    pub(super) fn new(negotiated: bool) -> Self {
        Self {
            negotiated,
            ..Self::default()
        }
    }
}

/// Both counters only increase. A save can change the baseline without changing the sound.
fn load_id(state: &State) -> Result<u64> {
    state
        .current
        .revision()
        .checked_add(state.clean.revision())
        .filter(|id| *id < (1 << 53))
        .ok_or_else(|| "Preset revision exceeds the Link limit".into())
}

fn category(model: u32) -> &'static str {
    use ModelCategory::*;
    match ModelCategory::of_model(model).unwrap_or(Utility) {
        GuitarAmp | BassAmp => "amp",
        GuitarOverdrive | BassOverdrive => "drive",
        GuitarCabMono | GuitarCabStereo | BassCabMono | BassCabStereo => "cab",
        IrLoader => "irLoader",
        Compressor => "dynamics",
        Eq => "eq",
        Delay => "delay",
        Reverb => "reverb",
        Modulation => "modulation",
        Pitch => "pitch",
        Filter => "filter",
        Synth => "synth",
        Wah => "wah",
        NeuralCapture => "capture",
        FxLoop => "fxLoop",
        Looper => "looper",
        _ => "utility",
    }
}

fn editable(p: &ParamSpec) -> bool {
    use ParameterType::*;
    !p.hidden
        && !p.dynamic
        && !p.scale.disabled
        && (p.index as usize) < MAX_PARAMS
        && matches!(
            p.kind,
            Float | FloatWithLed | Int | Switch | RotarySwitch | ComboBox | ToggleButton | Fader
        )
}

/// Use the normalized percentage for all models, including non-linear and stepped scales.
fn step(p: &ParamSpec) -> f32 {
    let size = p.scale.step_size();
    if size > 0.0 { size * 100.0 } else { 0.1 }
}

fn model_info(spec: &ModelSpec) -> Json {
    let mut block = json!({
        "model": spec.id.to_string(),
        "name": spec.name,
        "category": category(spec.id),
    });
    if let Some(community) = &spec.community {
        block["extension"] = json!(community.key);
    }
    block
}

/// The picker needs names only. Parameter controls arrive with the accepted add or replace,
/// so loading the catalog does not transfer every model's parameters over BLE.
fn blocks(state: &State, cursor: Option<u32>) -> Result<Json> {
    let specs = state.specs.as_ref().ok_or("No model catalog")?;
    let mut available = specs
        .models
        .range(cursor.unwrap_or_default()..)
        .filter(|(id, _)| {
            ModelCategory::of_model(**id).is_some_and(|c| ModelCategory::PICKER.contains(&c))
                && grid::check_model(state, **id).is_ok()
        });
    let items: Vec<_> = available
        .by_ref()
        .take(PAGE_SIZE)
        .map(|(_, model)| model_info(model))
        .collect();
    Ok(json!({"blocks": items, "nextCursor":available.next().map(|(&id,_)| id)}))
}

fn scene_values<T: Copy>(values: Scened<T>) -> [T; SCENES] {
    match values {
        Scened::Fixed(value) => [value; SCENES],
        Scened::PerScene(values) => values,
    }
}

fn block_view(spec: &ModelSpec, block: &Instance, scene: SceneIndex) -> Json {
    let mut view = model_info(spec);
    view["bypass"] = json!(block.bypass.at(scene));
    if block.bypass_scene_mode {
        view["sceneBypass"] = json!(scene_values(block.bypass));
    }
    let percent = |v: f32| v.clamp(0.0, 1.0) * 100.0;
    let mut params = Vec::new();
    for p in spec
        .parameters
        .iter()
        .take(MAX_PARAMS)
        .filter(|p| editable(p))
    {
        let at = p.index as usize;
        let Some(value) = block.params.get(at) else {
            continue;
        };
        let mut param = json!({
            "id": p.index.to_string(),
            "name": p.name,
            "min": 0, "max": 100, "step": step(p), "unit": "%",
            "value": percent(value.at(scene)),
        });
        if block.scene_mode.get(at) == Some(&true) {
            param["scenes"] = json!(scene_values(*value).map(percent));
        }
        params.push(param);
    }
    view["params"] = Json::Array(params);
    view
}

fn preset(state: &State, load_id: u64) -> Result<Json> {
    let current = state.current.as_ref().ok_or("No loaded preset")?;
    let specs = state.specs.as_ref().ok_or("No model catalog")?;
    let scene = current.deployment.scene();
    let mut rows = vec![vec![Json::Null; tetrad_engine::COLUMNS]; tetrad_engine::ROWS];
    for (site, block) in current.deployment.layout().sites() {
        let Site::Slot(slot) = site else { continue };
        let spec = specs.model(block.model.0).ok_or("Missing model")?;
        rows[slot.row.index()][slot.column.index()] = block_view(spec, block, scene);
    }
    let preset = &current.preset;
    let scenes: Vec<_> = (0..SCENES)
        .map(|i| {
            let rgb = preset.scene_colors.get(i).copied().unwrap_or_default() & 0xff_ffff;
            json!({
                "name": preset.scene_display_name(i).unwrap_or_default(),
                "colour": format!("#{rgb:06x}"),
            })
        })
        .collect();
    let index = state.performance.footswitch.current_preset;
    let place = BankSlot {
        bank: (index / 8) as u16,
        slot: (index % 8) as u8,
    }
    .label();
    let mut data = json!({
        "loadId": load_id,
        "name": preset.name.as_deref().unwrap_or_default(),
        "place": place, "edited": state.preset_dirty(),
        "scene": scene.index(), "scenes": scenes,
    });
    // Move the parameter trees instead of copying every block on the unit.
    data["grid"] = Json::Array(rows.into_iter().map(Json::Array).collect());
    Ok(data)
}

fn slot(value: &Json) -> Result<Slot> {
    let index = |key: &str| {
        value[key]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .ok_or(INVALID)
    };
    Ok(Slot {
        row: Row::new(index("row")?).map_err(|_| INVALID)?,
        column: Column::new(index("column")?).map_err(|_| INVALID)?,
    })
}

fn refusal(error: CallResult) -> String {
    match error {
        CallResult::Error(error) => error.message,
        CallResult::Ok(_) => INVALID.to_owned(),
    }
}

fn edit_action(state: &State, edit: &Json) -> Result<Action> {
    let kind = edit["kind"].as_str().ok_or(INVALID)?;
    let current = state.current.as_ref().ok_or("No loaded preset")?;
    let layout = current.deployment.layout();
    let revision = state.current.revision().to_string();
    let numeric_id = |key: &str| {
        edit[key]
            .as_str()
            .and_then(|text| text.parse::<u32>().ok())
            .ok_or(INVALID)
    };
    let occupied =
        |key: &str| Ok::<_, String>(layout.instance(Site::Slot(slot(&edit[key])?)).is_some());
    match kind {
        "scene" => {
            let scene = edit["scene"]
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .and_then(|n| SceneIndex::new(n).ok())
                .ok_or(INVALID)?;
            return Ok(Action::SelectScene(scene));
        }
        "add" | "remove" | "copy" | "move" => {
            let (method, mut args) = match kind {
                "add" => {
                    let method = if occupied("to")? {
                        Operation::GridReplace
                    } else {
                        Operation::GridAdd
                    };
                    (
                        method,
                        json!({"at":edit["to"],"model":numeric_id("model")?}),
                    )
                }
                "remove" => (Operation::GridRemove, json!({"at":edit["at"]})),
                "copy" => (Operation::GridCopy, edit.clone()),
                _ if occupied("to")? => (Operation::GridSwap, edit.clone()),
                _ => (Operation::GridMove, edit.clone()),
            };
            args["revision"] = json!(revision);
            return grid::edit(state, method, &args).map_err(refusal);
        }
        _ => {}
    }
    let at = slot(&edit["at"])?;
    let site = Site::Slot(at);
    let block = layout.instance(site).ok_or("Empty slot")?;
    grid::check_model(state, block.model.0).map_err(refusal)?;
    let enabled = || edit["on"].as_bool().ok_or(INVALID);
    let action = match kind {
        "bypass" => Action::SetBypass {
            site,
            bypassed: edit["bypass"].as_bool().ok_or(INVALID)?,
        },
        "bypass-scenes" => {
            if !state.perform.bypass.is_empty() {
                return Err("Finish temporary bypass changes first".into());
            }
            Action::PresetEdit(PresetEdit::BlockBypassMode {
                slot: at,
                enabled: enabled()?,
            })
        }
        "param" | "param-scenes" => {
            let index = numeric_id("param")?;
            let p = state
                .specs
                .as_ref()
                .and_then(|specs| specs.model(block.model.0))
                .and_then(|model| model.parameter(index))
                .filter(|p| editable(p) && (index as usize) < block.params.len())
                .ok_or("Unavailable parameter")?;
            if kind == "param-scenes" {
                Action::PresetEdit(PresetEdit::SceneMode {
                    site,
                    index,
                    enabled: enabled()?,
                })
            } else {
                let percent = edit["value"].as_f64().ok_or(INVALID)?.clamp(0.0, 100.0) as f32;
                let value = ((percent / step(p)).round() * step(p) / 100.0).clamp(0.0, 1.0);
                Action::SetParameter { site, index, value }
            }
        }
        _ => return Err(INVALID.into()),
    };
    let path = if kind == "param" {
        UndoPath::View
    } else {
        UndoPath::Direct
    };
    Ok(Action::Undoable(path, Box::new(action)))
}

impl<P: Platform> Device<P> {
    pub(super) fn link_preset_request(&mut self, op: Op) -> Result<Json> {
        let session = &self.bridges.bluetooth.link.presets;
        if !session.negotiated {
            return Err("Negotiate preset protocol 2 first".into());
        }
        if let Op::Blocks { cursor } = op {
            return blocks(&self.state, cursor);
        }
        if let Op::PresetEdit { load_id: shown, .. } | Op::PresetSave { load_id: shown } = &op {
            if session.shown != Some(*shown)
                || *shown != load_id(&self.state)?
                || self.held_load.is_some()
            {
                return Err(CHANGED.into());
            }
            if self.restore_hold() || self.bridges.services.inputs_masked() || self.app.is_some() {
                return Err("Preset edits are unavailable now".into());
            }
            if let Op::PresetEdit { edit, .. } = op {
                let action = edit_action(&self.state, &edit)?;
                // Use the touch path for undo, native feedback and Cortex Control echoes.
                self.extension_result = Some(Ok(()));
                self.execute(Effect::Action(action));
                self.extension_result.take().ok_or("No edit result")??;
            } else {
                let args = json!({"revision":self.state.current.revision().to_string()});
                if let error @ CallResult::Error(_) =
                    domains::run(self, Operation::PresetsSave, &args)
                {
                    return Err(refusal(error));
                }
            }
        }
        let id = load_id(&self.state)?;
        let value = preset(&self.state, id)?;
        self.bridges.bluetooth.link.presets.shown = Some(id);
        let mut answer = Json::Null;
        answer["preset"] = value;
        Ok(answer)
    }

    /// Coalesce unit changes while the last snapshot is in flight. A successful edit
    /// reply already carries its full snapshot, so it needs no second transmission.
    pub(in crate::device) fn push_link_preset(&mut self) {
        let link = &self.bridges.bluetooth.link;
        let Some(shown) = link.presets.shown else {
            return;
        };
        let now = self.clock.now();
        if !link.authorized
            || !link.listening
            || link.connection.is_none()
            || now < link.presets.next_push
        {
            return;
        }
        let Ok(id) = load_id(&self.state) else { return };
        if id == shown {
            return;
        }
        let Ok(value) = preset(&self.state, id) else {
            return;
        };
        let mut event = json!({"event":"preset"});
        event["value"] = value;
        let message = tetrad_usb::encode(&event, &[]);
        let session = &mut self.bridges.bluetooth.link.presets;
        session.shown = Some(id);
        session.next_push = now + Duration::from_millis((message.len() as u64 / 8).max(250));
        self.link_send(message);
    }
}
