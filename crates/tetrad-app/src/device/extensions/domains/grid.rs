//! Structural edits share the native deployment, undo and preset-record machinery.
use serde_json::{Value as Json, json};
use tetrad_engine::{Column, InputPort, OutputPort, Pair, Row, Site, Slot};
use tetrad_extensions::protocol::Operation as Op;

use super::{Action, Result, State, check_revision, current, field, invalid, preset, unavailable};
use crate::device::{actions::LayoutEdit, services::PluginStatus};

pub(in crate::device) fn view(state: &State) -> Result<Json> {
    let deployment = &current(state)?.deployment;
    let layout = deployment.layout();
    let blocks: Vec<_> = layout
        .sites()
        .filter_map(|(site, instance)| {
            let Site::Slot(slot) = site else { return None };
            Some(json!({
                "row":slot.row.index(), "column":slot.column.index(),
                "model":instance.model.0, "bypassed":instance.bypass.at(deployment.scene()),
            }))
        })
        .collect();
    Ok(json!({
        "revision":state.current.revision().to_string(),
        "blocks":blocks,
        "lanes":layout.lanes.each_ref().map(|lane| json!({"input":lane.input.id().0, "output":lane.output.id().0})),
        "pairs":layout.pairs.each_ref().map(|pair| json!({"split":pair.split.map(Column::index), "mix":pair.merge.map(Column::index)})),
    }))
}

fn row(params: &Json) -> Result<Row> {
    Row::new(field(params, "row")?).map_err(|_| invalid("row must be 0 to 3"))
}

fn column(params: &Json) -> Result<Column> {
    Column::new(field(params, "column")?).map_err(|_| invalid("column must be 0 to 7"))
}

fn slot(position: &Json) -> Result<Slot> {
    Ok(Slot {
        row: row(position)?,
        column: column(position)?,
    })
}

pub(in crate::device) fn check_model(state: &State, model: u32) -> Result<()> {
    let allowed = state
        .specs
        .as_ref()
        .and_then(|specs| specs.model(model))
        .is_some_and(|spec| {
            spec.role == tetrad_catalog::ModelRole::Block
                && !spec.internal
                && !spec.hidden
                && spec
                    .plugin_id
                    .is_none_or(|id| state.licences.status(id) == PluginStatus::Active)
        });
    if !allowed {
        return Err(unavailable("model unavailable"));
    }
    Ok(())
}

pub(in crate::device) fn edit(state: &State, method: Op, params: &Json) -> Result<Action> {
    check_revision(state, params)?;
    let layout = current(state)?.deployment.layout();
    let at = |slot| layout.instance(Site::Slot(slot));
    let edit = match method {
        Op::GridAdd | Op::GridReplace => {
            let slot = slot(&params["at"])?;
            let model = field(params, "model")?;
            check_model(state, model)?;
            let replace = method == Op::GridReplace;
            if at(slot).is_some() != replace {
                return Err(unavailable(if replace {
                    "slot is empty"
                } else {
                    "slot is occupied"
                }));
            }
            if replace {
                LayoutEdit::Replace { slot, model }
            } else {
                LayoutEdit::Add { slot, model }
            }
        }
        Op::GridRemove => {
            let slot = slot(&params["at"])?;
            if at(slot).is_none() {
                return Err(unavailable("slot is empty"));
            }
            LayoutEdit::Remove(slot)
        }
        Op::GridMove | Op::GridSwap | Op::GridCopy => {
            let from = slot(&params["from"])?;
            let to = slot(&params["to"])?;
            if from == to {
                return Err(invalid("source and destination must differ"));
            }
            let block = at(from).ok_or_else(|| unavailable("source is empty"))?;
            if at(to).is_some() != (method == Op::GridSwap) {
                return Err(unavailable(if method == Op::GridSwap {
                    "destination is empty"
                } else {
                    "destination is occupied"
                }));
            }
            match method {
                Op::GridSwap => LayoutEdit::Moves(vec![(from, to), (to, from)]),
                Op::GridCopy => {
                    check_model(state, block.model.0)?;
                    LayoutEdit::Paste {
                        slot: to,
                        block: Box::new(block.clone()),
                    }
                }
                _ => LayoutEdit::Moves(vec![(from, to)]),
            }
        }
        Op::GridInput => LayoutEdit::Input {
            row: row(params)?,
            port: InputPort::from_raw(field(params, "port")?)
                .filter(|port| *port != InputPort::SidechainBuffer)
                .ok_or_else(|| invalid("unknown input port"))?,
        },
        Op::GridOutput => LayoutEdit::Output {
            row: row(params)?,
            port: OutputPort::from_raw(field(params, "port")?)
                .ok_or_else(|| invalid("unknown output port"))?,
        },
        Op::GridSplit | Op::GridMix => {
            let pair = match field::<&str>(params, "pair")? {
                "upper" => Pair::Upper,
                "lower" => Pair::Lower,
                _ => return Err(invalid("pair must be upper or lower")),
            };
            let column = match params.get("column") {
                Some(Json::Null) => None,
                _ => Some(column(params)?),
            };
            if method == Op::GridSplit {
                LayoutEdit::Split { pair, column }
            } else {
                LayoutEdit::Mix { pair, column }
            }
        }
        _ => return Err(invalid("unknown grid edit")),
    };
    Ok(Action::Undoable(
        preset::UndoPath::Direct,
        Box::new(Action::EditLayout(edit)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_bounds_are_checked_before_any_grid_access() {
        let last = slot(&json!({"row":3,"column":7})).unwrap();
        assert_eq!((last.row.index(), last.column.index()), (3, 7));
        for pos in [
            json!({"row":4,"column":0}),
            json!({"row":0,"column":8}),
            json!({"row":-1,"column":1}),
            json!({"row":1,"column":256}),
            json!({"row":0}),
        ] {
            assert!(slot(&pos).is_err());
        }
    }
}
