//! (O) Scene values of one block, bounded to eight scenes per numeric control.
//! These methods require both scene and control access in the caller.
use serde::Deserialize;
use serde_json::{Value as Json, json};
use tetrad_catalog::{ModelSpec, ParameterType};
use tetrad_engine::{Instance, SCENES, Scened, Site};
use tetrad_extensions::protocol::Operation as Op;
use tetrad_extensions::protocol::{CallResult, ErrorCode, Site as PublicSite};

use super::{
    Action, Result, State, check_revision, current, field, grid, invalid, preset, unavailable,
};
use crate::device::extensions::engine_site;

fn block<'a>(state: &'a State, params: &Json) -> Result<(Site, &'a Instance, &'a ModelSpec)> {
    check_revision(state, params)?;
    let site = PublicSite::deserialize(params)
        .ok()
        .and_then(engine_site)
        .ok_or_else(|| invalid("invalid block site"))?;
    let block = current(state)?
        .deployment
        .layout()
        .instance(site)
        .ok_or_else(|| unavailable("the site is empty"))?;
    if block.model.0 != field::<u32>(params, "model")? {
        return Err(CallResult::error(
            ErrorCode::Conflict,
            "model changed, read the block again",
        ));
    }
    let spec = state
        .specs
        .as_ref()
        .and_then(|specs| specs.model(block.model.0))
        .ok_or_else(|| unavailable("unknown model"))?;
    Ok((site, block, spec))
}

fn numeric(spec: &ModelSpec, index: u32) -> bool {
    use ParameterType::*;
    spec.parameter(index).is_some_and(|parameter| {
        !parameter.hidden
            && !parameter.dynamic
            && !parameter.scale.disabled
            && matches!(
                parameter.kind,
                Float
                    | FloatWithLed
                    | Int
                    | Switch
                    | RotarySwitch
                    | ComboBox
                    | ToggleButton
                    | Fader
            )
    })
}

fn expanded<T: Copy>(value: Scened<T>) -> [T; SCENES] {
    match value {
        Scened::Fixed(value) => [value; SCENES],
        Scened::PerScene(values) => values,
    }
}

pub(super) fn values(state: &State, params: &Json) -> Result<Json> {
    let (_, block, spec) = block(state, params)?;
    let parameters = block.params.iter().zip(&block.scene_mode).enumerate()
        .filter(|(index,_)|numeric(spec, *index as u32))
        .map(|(index,(value,mode))|json!({"index":index,"sceneMode":mode,"values":expanded(*value)}))
        .collect::<Vec<_>>();
    Ok(json!({
        "revision":state.current.revision().to_string(),
        "bypassMode":block.bypass_scene_mode,
        "bypassed":expanded(block.bypass),
        "parameters":parameters,
    }))
}

pub(super) fn edit(state: &State, method: Op, params: &Json) -> Result<Action> {
    let (site, block, spec) = block(state, params)?;
    if matches!(site, Site::Slot(_)) {
        grid::check_model(state, block.model.0)?;
    }
    let enabled = field(params, "enabled")?;
    let edit = if method == Op::ScenesSetBypassMode {
        let Site::Slot(slot) = site else {
            return Err(CallResult::error(
                ErrorCode::Unsupported,
                "bypass mode requires a grid block",
            ));
        };
        preset::PresetEdit::BlockBypassMode { slot, enabled }
    } else {
        let index: u32 = field(params, "index")?;
        if block.scene_mode.get(index as usize).is_none() || !numeric(spec, index) {
            return Err(invalid("unknown or non-editable parameter"));
        }
        preset::PresetEdit::SceneMode {
            site,
            index,
            enabled,
        }
    };
    Ok(Action::Undoable(
        preset::UndoPath::Direct,
        Box::new(Action::PresetEdit(edit)),
    ))
}
