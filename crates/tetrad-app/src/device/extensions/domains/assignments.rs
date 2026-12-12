//! (O) Preset assignments use the same command checks as touch edits.
use super::{Result, check_revision, current, field, invalid, page, scene, unavailable};
use crate::device::{Device, DeviceError, custom, platform::Platform, ui::Handoff};
use serde_json::{Value as Json, json};
use tetrad_extensions::protocol::Operation as Op;
use tetrad_ui::{
    ActionEdit, CUSTOM_SLOTS, CustomCommand, Gesture, LayoutScope, MappingAction, MappingCommand,
    MappingScope, MappingsView, SlotAction, SlotEdit, SystemAction,
};

fn mappings<P: Platform>(device: &mut Device<P>) -> MappingsView {
    let triggers = device.bridges.extensions.declared_triggers();
    let bridge = &mut device.bridges.mappings;
    bridge.sync(&device.state);
    bridge.view(&device.state, triggers)
}

pub(super) fn run<P: Platform>(device: &mut Device<P>, method: Op, params: &Json) -> Result<Json> {
    current(&device.state)?;
    let revision = device.state.current.revision().to_string();
    let handoff = match method {
        Op::MappingsList | Op::MappingsAssignScene => {
            let view = mappings(device);
            if method == Op::MappingsList {
                let rows: Vec<_> = view
                    .preset
                    .iter()
                    .map(|row| {
                        json!({
                            "id": format!("{:?}",row.id), "trigger":row.trigger_label,
                            "action":row.action_label, "summary":row.summary,
                        })
                    })
                    .collect();
                return Ok(json!({"revision":revision,"rows":rows}));
            }
            check_revision(&device.state, params)?;
            let id = field::<&str>(params, "id")?;
            let row = view
                .preset
                .iter()
                .find(|row| format!("{:?}", row.id) == id)
                .ok_or_else(|| invalid("unknown preset mapping"))?;
            let action = MappingAction::System(SystemAction::Scene(scene(params)?.index() as u8));
            if row.action.as_ref() == Some(&action) {
                return Ok(Json::Null);
            }
            Handoff::Mappings(MappingCommand::SetAction {
                scope: MappingScope::Preset,
                id: row.id.clone(),
                action,
            })
        }
        Op::CustomPage | Op::CustomAssignScene => {
            let page = page(params)?;
            custom::sync(&mut device.state);
            let view = custom::view(&device.state).ok_or_else(|| unavailable("no Custom mode"))?;
            let page_view = view
                .preset_slots
                .as_ref()
                .and_then(|pages| pages.get(usize::from(page)))
                .ok_or_else(|| unavailable("no Custom layout for this preset"))?;
            if method == Op::CustomPage {
                let slots: Vec<_> = page_view
                    .slots
                    .iter()
                    .enumerate()
                    .map(|(slot, info)| {
                        json!({
                            "slot":slot, "label":info.label, "detail":info.detail,
                        })
                    })
                    .collect();
                return Ok(json!({"revision":revision,"slots":slots}));
            }
            check_revision(&device.state, params)?;
            let slot: u8 = field(params, "slot")?;
            if usize::from(slot) >= CUSTOM_SLOTS {
                return Err(invalid("slot must be 0 to 9"));
            }
            let action = SlotAction::System(SystemAction::Scene(scene(params)?.index() as u8));
            Handoff::Custom(CustomCommand::Slot {
                scope: LayoutScope::Preset,
                page,
                slot,
                gesture: Gesture::Press,
                edit: SlotEdit::Action {
                    index: 0,
                    edit: ActionEdit::Set(action),
                },
            })
        }
        _ => return Err(invalid("unknown assignment operation")),
    };
    let effects = device
        .handoff(handoff, device.state.now)
        .map_err(|_| unavailable("assignment disabled"))?;
    device.apply(Ok::<_, DeviceError>(effects));
    let notice = if method == Op::CustomAssignScene {
        custom::view(&device.state).and_then(|view| view.notice)
    } else {
        mappings(device).notice
    };
    if notice.is_some() {
        return Err(unavailable("assignment refused"));
    }
    Ok(Json::Null)
}
