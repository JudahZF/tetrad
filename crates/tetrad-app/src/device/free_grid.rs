//! (O) Free Grid presets on the device (plan 2026-11-19, phase 6).
//!
//! A Free Grid preset keeps its blocks in the stock slots, so scenes, bypass, parameter edits,
//! stomps, expression, MIDI, meters, the tuner and the looper take the stock paths through
//! [`Slot`]. This module holds what is new:
//!
//! - the graph edits ([`GridEdit`]): each is one [`preset::LayoutChange`], so the undo frame,
//!   the deploy and the commit are the ones of a structural edit, and each keeps the running
//!   core assignment (`Deployment::edit_graph`, `Deployment::set_wire_level`);
//! - the graph in field 7004 of the working preset (`sync_record`): the undo frames, the
//!   dirty flag and the save read it there;
//! - the slot conflict messages ([`FreeGridState::displaced`]) and the last Free Grid preset
//!   ([`FreeGridSettings`], file [`free_grid::FILE`]);
//! - the read accessors of the canvas ([`view`], [`moved_wires`]).
//!
//! The owned compile runs on the device loop, as the stock compile does (`preset::prepare`).
//! A load keeps the stored cores of field 7004 and an edit keeps the running cores, so the
//! full fit runs there only for a preset without stored cores that fit; its search has a
//! fixed step count.

use std::collections::VecDeque;

use tetrad_catalog::Specs;
use tetrad_engine::SceneIndex;
use tetrad_engine::graph::{Cell, ConvertError, Graph, GraphError, Node as GridNode, Wire, WireId};
use tetrad_engine::{DeployError, Deployment, Instance, Layout, ModelId, ROWS, SCENES};
use tetrad_engine::{Site, Slot};
use tetrad_library::stock::{Displaced, PresetKind, StockLibrary};
use tetrad_preset::{ParamValue, Preset};
use tetrad_settings::free_grid::{self, FreeGridSettings, LastFreeGrid};

use super::actions::{ActionError, LayoutEdit};
use super::preset::{self, DeviceCatalog, LayoutChange, PresetError};
use super::{Current, Effect, PresetRef, State, Subsystem};

/// Slot conflict messages kept for the UI; the oldest drops first.
pub const DISPLACED_LIMIT: usize = 32;

/// One edit of the graph of the loaded Free Grid preset. Port, lane level and pan edits of
/// the 4 lane inputs and 4 lane outputs are the stock edits ([`LayoutEdit::Input`],
/// [`LayoutEdit::Output`], [`super::Action::SetParameter`] on the lane controls); the edits
/// here place their Input and Output blocks on the canvas.
///
/// Callers wrap it in [`super::Action::Undoable`] with [`preset::UndoPath::Direct`], as a
/// structural edit: the frame stays only when the deploy commits.
#[derive(Debug, Clone, PartialEq)]
pub enum GridEdit {
    /// A wire at 0 dB in every scene.
    AddWire { from: GridNode, to: GridNode },
    /// The later wires move down one index.
    RemoveWire(WireId),
    /// A normalized level (0 is silence, [`tetrad_engine::graph::WIRE_UNITY`] is 0 dB) with
    /// the scene-mode rule of the wire.
    SetWireLevel { wire: WireId, level: f32 },
    /// Off keeps the level of the current scene in every scene.
    SetWireSceneMode { wire: WireId, scene_mode: bool },
    /// A new block at its catalog defaults in the empty slot `slot` (its storage ID) on `cell`.
    AddBlock { slot: Slot, cell: Cell, model: u32 },
    /// A block built elsewhere (a paste, a capture or an IR from the Directory, a model with
    /// its user defaults) in the empty slot `slot` on `cell`.
    PlaceBlock {
        slot: Slot,
        cell: Cell,
        block: Box<Instance>,
    },
    /// The Input or Output block `node` (`GridNode::Input` or `GridNode::Output`) on the empty
    /// `cell`; one block for each lane input and lane output.
    AddIo { node: GridNode, cell: Cell },
    /// A block or an Input or Output block to the empty `cell`. The wires that would then go
    /// right to left are removed ([`moved_wires`] lists them first for a confirmation).
    MoveNode { node: GridNode, cell: Cell },
    /// A block (its slot becomes empty) or an Input or Output block, with its wires.
    RemoveNode(GridNode),
}

/// (O) A refused Free Grid edit, copy or conversion. The text of each is the message the user
/// sees (Simplified Technical English); the variant keeps the cause for the log.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum FreeGridError {
    #[error("The loaded preset is not a Free Grid preset.")]
    NotFreeGrid,
    /// A row edit (add, move or remove a block in a slot, a split or mix point) on a Free
    /// Grid preset: its signal flow is the graph. The text names the refused edit for the log.
    #[error("A Free Grid preset has no rows. Make this change on the canvas.")]
    RowEdit(&'static str),
    #[error("The preset has 32 blocks. Remove a block first.")]
    Full,
    #[error("That block is not in the preset any more.")]
    NoBlock(Slot),
    /// [`GridEdit::AddIo`] named a block: only an Input or Output block is added that way.
    #[error("That is not an Input or Output block.")]
    NotIo(GridNode),
    /// The slot an add names holds a block: the view the add came from was old.
    #[error("The preset changed. Try again.")]
    SlotTaken(Slot),
    #[error("{}", graph_message(.0))]
    Graph(#[from] GraphError),
    /// Convert to Free Grid refused the layout (a Crossover split and the other cases).
    #[error("{}", convert_message(.0))]
    Convert(#[from] ConvertError),
    #[error("This preset is a Free Grid preset already.")]
    ConvertFreeGrid,
    #[error("A Free Grid preset can go only into an empty slot. Select an empty slot.")]
    CopyTarget,
    /// A save or a copy of a stock preset would overwrite a Free Grid preset.
    #[error("That slot has a Free Grid preset. Select another slot.")]
    SlotHeld,
    /// A live value (a pedal) or a driver write that would load the blocks again: only an edit
    /// of the preset does that.
    #[error("This value needs a new order of the blocks. Set it in the block editor.")]
    NeedsRedeploy,
    /// A DSP limit refused a Free Grid edit.
    #[error("{}", edit_message(.0))]
    Edit(DeployError),
    /// A DSP limit refused the load of a Free Grid preset.
    #[error("{}", load_message(.0))]
    Load(DeployError),
}

/// (O) The user message of a refused graph: what is wrong and what to do.
pub fn graph_message(error: &GraphError) -> String {
    match error {
        GraphError::Cell { .. } => "That cell is not on the canvas.".into(),
        GraphError::CellTaken(_) => "That cell has a block. Select an empty cell.".into(),
        GraphError::Wires(_) => {
            "A preset can have 96 connections. Remove a connection first.".into()
        }
        GraphError::Direction { .. } => {
            "A connection goes from an input or a block to a block or an output.".into()
        }
        GraphError::RightToLeft { .. } => {
            "A connection must go from left to right. Connect to a block in a column more to the \
             right."
                .into()
        }
        GraphError::Duplicate { .. } => "These two points have a connection already.".into(),
        GraphError::NoWire(_) => "That connection is not in the preset any more.".into(),
        GraphError::Level { .. } => "That connection level is not valid.".into(),
        GraphError::Placed(node) => format!("{} is on the canvas already.", node_name(*node)),
        GraphError::NoIo(node) => format!(
            "{} is not on the canvas. Add it from the menu of an empty cell first.",
            node_name(*node)
        ),
        GraphError::Junctions(_) => "A Free Grid preset cannot have a split or mix point.".into(),
        GraphError::Port { row, .. } => format!(
            "Lane {} uses a Prev. Row or Next Row port. A Free Grid preset cannot use a Next \
             Row port, or a Prev. Row port on a connected lane.",
            row.index() + 1
        ),
        GraphError::EmptySlot(_) | GraphError::NoCell(_) | GraphError::Record(_) => {
            "The Free Grid data of this preset is not valid.".into()
        }
    }
}

/// The name of a node in a message: "Input 2", "Output 1" or "That block".
fn node_name(node: GridNode) -> String {
    match node {
        GridNode::Input(row) => format!("Input {}", row.index() + 1),
        GridNode::Output(row) => format!("Output {}", row.index() + 1),
        GridNode::Block(_) => "That block".into(),
    }
}

/// (O) The user message of a refused Convert to Free Grid.
pub fn convert_message(error: &ConvertError) -> String {
    match error {
        ConvertError::Crossover(_) => "This preset has a Crossover split. Free Grid cannot \
                                       convert it."
            .into(),
        ConvertError::Unsupported {
            site: tetrad_engine::Site::OutputControl(_) | tetrad_engine::Site::InputControl(_),
            ..
        } => "A row of this preset feeds the next row, and its volume, pan, solo or input gain is \
              not neutral. Free Grid cannot convert it."
            .into(),
        ConvertError::Junction { .. } | ConvertError::Unsupported { .. } => {
            "This preset has a split or a mix that Free Grid cannot convert.".into()
        }
        ConvertError::TooWide => "A path of this preset has more than 10 blocks. Free Grid \
                                  cannot convert it."
            .into(),
        ConvertError::Parallel { .. } => {
            "Two paths of this preset connect the same two points. Free Grid cannot convert it."
                .into()
        }
        ConvertError::Route(_) => {
            "The routing of this preset is not valid. Free Grid cannot convert it.".into()
        }
        ConvertError::LevelRange(_) => "A split and a mix of this preset add up to a level \
                                        that a connection cannot have. Free Grid cannot \
                                        convert it."
            .into(),
        ConvertError::SidechainSource { .. } => "A sidechain source of this preset would come \
                                                 after its block. Free Grid cannot convert it."
            .into(),
    }
}

/// (O) The user message of a refused deploy, for [`ActionError::Deploy`] and
/// `PresetError::Deploy`. Only the owned Free Grid errors (a graph rule, no core assignment)
/// get new texts; every error a stock preset can give keeps its text. A DSP limit of a Free
/// Grid edit or load is [`FreeGridError::Edit`] or [`FreeGridError::Load`].
pub fn deploy_message(error: &DeployError) -> String {
    use tetrad_engine::CompileError;
    match error {
        DeployError::Graph(error) | DeployError::Compile(CompileError::Graph(error)) => {
            graph_message(error)
        }
        DeployError::Compile(CompileError::NoFit | CompileError::Unassigned(_)) => {
            EDIT_NO_FIT.into()
        }
        DeployError::NotFreeGrid => FreeGridError::NotFreeGrid.to_string(),
        error => error.to_string(),
    }
}

const EDIT_NO_FIT: &str =
    "This change does not fit on the DSP. Remove a block or a connection, then try again.";

/// The user message of a DSP limit that refuses a Free Grid edit.
fn edit_message(error: &DeployError) -> String {
    use tetrad_engine::CompileError;
    match error {
        DeployError::Compile(CompileError::Slots { .. }) => "A DSP core has no free slot for \
                                                             this change. Remove a block or a \
                                                             connection, then try again."
            .into(),
        DeployError::Compile(CompileError::Links { .. }) => "This change needs too many links \
                                                             between the DSP cores. Remove a \
                                                             connection, then try again."
            .into(),
        DeployError::Compile(CompileError::SidechainChannels(_)) => "This change needs too many \
                                                                     sidechain channels. Set a \
                                                                     sidechain to Off, then \
                                                                     try again."
            .into(),
        error => deploy_message(error),
    }
}

/// The user message of a DSP limit that refuses the load of a Free Grid preset.
fn load_message(error: &DeployError) -> String {
    use tetrad_engine::CompileError;
    match error {
        DeployError::Compile(
            CompileError::Slots { .. }
            | CompileError::Links { .. }
            | CompileError::SidechainChannels(_)
            | CompileError::NoFit
            | CompileError::Unassigned(_),
        ) => "This preset does not fit on the DSP.".into(),
        error => deploy_message(error),
    }
}

/// A refused deploy of a Free Grid edit: a DSP limit gets the edit text
/// ([`FreeGridError::Edit`]); the others stay [`ActionError::Deploy`].
fn edit_error(error: DeployError) -> ActionError {
    use tetrad_engine::CompileError;
    match error {
        DeployError::Compile(
            CompileError::Slots { .. }
            | CompileError::Links { .. }
            | CompileError::SidechainChannels(_),
        ) => FreeGridError::Edit(error).into(),
        error => ActionError::Deploy(error),
    }
}

/// A refused deploy of a Free Grid preset load ([`FreeGridError::Load`]).
pub(super) fn load_error(error: DeployError) -> PresetError {
    FreeGridError::Load(error).into()
}

/// The Free Grid part of [`State`].
#[derive(Debug, Default)]
pub struct FreeGridState {
    /// The owned last-preset record ([`free_grid::FILE`]).
    pub(crate) settings: FreeGridSettings,
    /// The slot of the loaded Free Grid preset. The stock `LastPreset` keeps the last stock
    /// preset ([`State::selected_slot`]).
    pub(crate) selected: Option<PresetRef>,
    displaced: VecDeque<Displaced>,
    /// The boot falls back to the stock `LastPreset` after a failed Free Grid load: that stock
    /// load keeps the record, so the next boot tries the Free Grid preset again. Only a stock
    /// preset that the user loads clears it.
    pub(crate) keep_record: bool,
    /// The setlists whose damaged `tetrad-setlist` was reported: each one is shown once.
    reported: std::collections::BTreeSet<String>,
}

impl FreeGridState {
    /// The slot conflict moves not yet dismissed ([`super::Action::DismissDisplaced`]),
    /// oldest first.
    pub fn displaced(&self) -> impl Iterator<Item = &Displaced> {
        self.displaced.iter()
    }

    pub(super) fn dismiss(&mut self) {
        self.displaced.clear();
    }

    fn note(&mut self, displaced: Displaced) {
        if self.displaced.len() == DISPLACED_LIMIT {
            self.displaced.pop_front();
        }
        self.displaced.push_back(displaced);
    }

    /// The record a load of `path` from `slot` writes: the Free Grid preset, or `None` for a
    /// stock preset. Returns whether the file must be written.
    pub(crate) fn select(&mut self, slot: &PresetRef, setlist: String, path: Option<&str>) -> bool {
        let last = path
            .filter(|path| PresetKind::of(path) == Some(PresetKind::FreeGrid))
            .and_then(|path| {
                let index = u16::try_from(slot.index).ok()?;
                LastFreeGrid::new(setlist, index, path.to_owned())
            });
        self.selected = last.is_some().then(|| slot.clone());
        let keep = self.keep_record && (last.is_none() || self.settings.last().is_none());
        if !keep && self.settings.last() != last.as_ref() {
            self.settings.set_last(last);
        }
        self.settings.is_dirty()
    }

    /// The record names its file, so it follows a rename from `old` to `new`. The caller runs
    /// the returned effect.
    pub(crate) fn follow_file(&mut self, old: Option<&str>, new: &str) -> Option<Effect> {
        let last = (self.settings.last()).filter(|last| Some(last.path()) == old)?;
        let renamed = LastFreeGrid::new(last.setlist().to_owned(), last.slot(), new.to_owned())?;
        self.settings.set_last(Some(renamed));
        Some(Effect::FreeGridFile)
    }
}

/// (O) The preset path in each slot of a setlist, from both slot files
/// ([`StockLibrary::merged_slots`]): what a device caller means by "the preset in slot n".
/// `StockLibrary::slots` stays stock-only for the stock files.
pub(crate) trait SlotPaths {
    fn slot_paths(&self, setlist: &str) -> tetrad_library::Result<Vec<Option<String>>>;
}

impl SlotPaths for StockLibrary {
    fn slot_paths(&self, setlist: &str) -> tetrad_library::Result<Vec<Option<String>>> {
        Ok((self.merged_slots(setlist)?.into_iter())
            .map(|slot| slot.map(|slot| slot.path().to_owned()))
            .collect())
    }
}

/// Applies `edit` to a copy of the loaded Free Grid preset and its deployment. Nothing
/// changes when a limit refuses it (32 blocks, 96 wires, the cell, the direction, no fit,
/// the slot and link channel budgets): the caller deploys and commits the change.
pub fn prepare(
    current: &Current,
    specs: &Specs,
    edit: GridEdit,
) -> Result<LayoutChange, ActionError> {
    let before = (current.deployment.graph())
        .ok_or(FreeGridError::NotFreeGrid)?
        .clone();
    let catalog = DeviceCatalog(specs);
    let mut deployment = current.deployment.clone();
    let mut preset = current.preset.clone();
    let scene = deployment.scene();
    let remap = |graph: &Graph, layout: &mut Layout| graph.remap_sidechains(&before, layout, specs);
    let update = match edit {
        GridEdit::AddWire { from, to } => deployment
            .edit_graph(specs, |_, graph| {
                graph.add_wire(Wire::unity(from, to))?;
                Ok(())
            })
            .map_err(edit_error)?,
        GridEdit::RemoveWire(wire) => deployment
            .edit_graph(specs, |_, graph| {
                graph.remove_wire(wire)?;
                Ok(())
            })
            .map_err(edit_error)?,
        GridEdit::SetWireLevel { wire, level } => deployment
            .set_wire_level(specs, wire, level)
            .map_err(edit_error)?,
        GridEdit::SetWireSceneMode { wire, scene_mode } => deployment
            .set_wire_scene_mode(specs, wire, scene_mode)
            .map_err(edit_error)?,
        GridEdit::AddBlock { slot, cell, model } => {
            check_free(deployment.layout(), slot)?;
            let update = deployment
                .edit_graph(specs, |layout, graph| {
                    layout.add_block(slot, ModelId(model), specs)?;
                    graph.add_node(GridNode::Block(slot), cell)?;
                    remap(graph, layout);
                    Ok(())
                })
                .map_err(edit_error)?;
            let instance = (deployment.layout().instance(Site::Slot(slot)))
                .ok_or(FreeGridError::NoBlock(slot))?;
            preset::store_instance(&mut preset, &catalog, slot, instance, scene)?;
            update
        }
        GridEdit::PlaceBlock { slot, cell, block } => {
            check_free(deployment.layout(), slot)?;
            let update = deployment
                .edit_graph(specs, |layout, graph| {
                    layout.set_instance(Site::Slot(slot), Some(*block));
                    graph.add_node(GridNode::Block(slot), cell)?;
                    remap(graph, layout);
                    Ok(())
                })
                .map_err(edit_error)?;
            let instance = (deployment.layout().instance(Site::Slot(slot)))
                .ok_or(FreeGridError::NoBlock(slot))?;
            preset::store_instance(&mut preset, &catalog, slot, instance, scene)?;
            update
        }
        GridEdit::AddIo { node, cell } => {
            if matches!(node, GridNode::Block(_)) {
                return Err(FreeGridError::NotIo(node).into());
            }
            deployment
                .edit_graph(specs, |_, graph| Ok(graph.add_node(node, cell)?))
                .map_err(edit_error)?
        }
        GridEdit::MoveNode { node, cell } => deployment
            .edit_graph(specs, |layout, graph| {
                graph.move_node(node, cell)?;
                remap(graph, layout);
                Ok(())
            })
            .map_err(edit_error)?,
        GridEdit::RemoveNode(node) => {
            // A block that is gone fails in `Layout::remove_block`; an I/O block that is gone
            // would be a change with nothing in it.
            if !matches!(node, GridNode::Block(_)) && before.cell(node).is_none() {
                return Err(edit_error(GraphError::NoIo(node).into()));
            }
            let update = deployment
                .edit_graph(specs, |layout, graph| {
                    if let GridNode::Block(slot) = node {
                        layout.remove_block(slot)?;
                    }
                    graph.remove_node(node);
                    remap(graph, layout);
                    Ok(())
                })
                .map_err(edit_error)?;
            if let GridNode::Block(slot) = node {
                preset.remove_block(preset::stored_slot(slot), &catalog)?;
            }
            update
        }
    };
    // The stock preset edits re-encode the selectors over the stock source lists; the
    // deployed layout holds them over the graph's lists.
    sync_selectors(&mut preset, deployment.layout(), specs)?;
    sync_record(&mut preset, &deployment)?;
    Ok(LayoutChange::new(update, preset, deployment))
}

/// An add into `slot`: refused when the preset is full or the slot holds a block.
fn check_free(layout: &Layout, slot: Slot) -> Result<(), FreeGridError> {
    let blocks = (layout.sites()).filter(|(site, _)| matches!(site, Site::Slot(_)));
    if blocks.count() >= tetrad_engine::graph::MAX_BLOCKS {
        return Err(FreeGridError::Full);
    }
    match layout.instance(Site::Slot(slot)) {
        Some(_) => Err(FreeGridError::SlotTaken(slot)),
        None => Ok(()),
    }
}

/// Refuses the row edits on a Free Grid preset. A block in place (replace, reset, paste over
/// a block) and the lane ports stay allowed: they do not change the graph.
pub(super) fn check_layout_edits(state: &State, edits: &[LayoutEdit]) -> Result<(), FreeGridError> {
    let Some(current) = state
        .current
        .as_ref()
        .filter(|c| c.deployment.graph().is_some())
    else {
        return Ok(());
    };
    let layout = current.deployment.layout();
    for edit in edits {
        let refused = match edit {
            LayoutEdit::Add { .. } => "a block added to a slot",
            LayoutEdit::Move { .. } | LayoutEdit::Moves(_) => "a block moved to another slot",
            LayoutEdit::Remove(_) => "a block removed from a slot",
            LayoutEdit::Split { .. } | LayoutEdit::Mix { .. } => "a split or mix point",
            LayoutEdit::Paste { slot, .. } if layout.instance(Site::Slot(*slot)).is_none() => {
                "a block pasted into an empty slot"
            }
            LayoutEdit::Replace { .. }
            | LayoutEdit::Reset(_)
            | LayoutEdit::Paste { .. }
            | LayoutEdit::Input { .. }
            | LayoutEdit::Output { .. } => continue,
        };
        return Err(FreeGridError::RowEdit(refused));
    }
    Ok(())
}

/// True when the loaded preset is a Free Grid preset.
pub fn is_loaded(state: &State) -> bool {
    (state.current.as_ref()).is_some_and(|current| current.deployment.graph().is_some())
}

/// Writes the graph of `deployment` to field 7004 of `preset`, with the core of each
/// deployed block, so the next load keeps them. An unchanged graph keeps the stored bytes
/// (`tetrad_preset::graph::write`). A stock deployment writes nothing.
pub(super) fn sync_record(preset: &mut Preset, deployment: &Deployment) -> Result<(), PresetError> {
    if let Some(graph) = deployment.graph_to_save() {
        tetrad_preset::graph::write(preset, &graph.to_record())?;
    }
    Ok(())
}

/// Stores the sidechain selector values of `layout` in `preset` where they differ.
pub(super) fn sync_selectors(
    preset: &mut Preset,
    layout: &Layout,
    specs: &Specs,
) -> Result<(), PresetError> {
    for (site, instance) in layout.sites() {
        let Site::Slot(slot) = site else { continue };
        let Some(sidechain) = specs
            .model(instance.model.0)
            .and_then(|spec| spec.sidechain)
        else {
            continue;
        };
        let index = sidechain.source_param;
        let Some(value) = instance.params.get(index as usize) else {
            continue;
        };
        let stored = preset.block_mut(preset::stored_slot(slot))?;
        let param = stored.param_mut(index as usize)?;
        for scene in 0..SCENES {
            let wanted = value.at(SceneIndex::new(scene as u8).expect("scene in range"));
            let held = param
                .values
                .get(scene)
                .and_then(|value| value.value.as_ref());
            if held != Some(&ParamValue::Float(wanted)) {
                param.set_value(scene, ParamValue::Float(wanted))?;
            }
        }
    }
    Ok(())
}

/// The canvas of the loaded Free Grid preset.
#[derive(Debug, Clone, PartialEq)]
pub struct GridView {
    /// In slot order.
    pub blocks: Vec<BlockView>,
    /// The Input blocks, then the Output blocks, in lane order; a lane input or output that is
    /// not on the canvas has none.
    pub io: Vec<(GridNode, Cell)>,
    /// In wire order: the index is the [`WireId`].
    pub wires: Vec<WireView>,
    /// The latency of each lane output in the current scene, in samples (48 kHz); `None` for
    /// an output that no path from an input reaches.
    pub latency: [Option<u32>; ROWS],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockView {
    /// The storage ID: scenes, bypass, stomps, MIDI and the editors address the block by it.
    pub slot: Slot,
    pub cell: Cell,
    pub model: ModelId,
    /// False for a block that is not on a path from an input to an output (the engine does
    /// not deploy it; the UI dims it). True for a block of an unlicensed plugin on a path: it
    /// loads no DSP code, but the signal passes through it.
    pub deployed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WireView {
    pub id: WireId,
    pub from: GridNode,
    pub to: GridNode,
    /// The normalized level in the current scene (0 is silence; the UI dims the cable).
    pub level: f32,
    pub scene_mode: bool,
}

/// The canvas of the loaded preset; `None` for a stock preset.
pub fn view(state: &State) -> Option<GridView> {
    let current = state.current.as_ref()?;
    let deployment = &current.deployment;
    let graph = deployment.graph()?;
    let plan = deployment.plan();
    let scene = deployment.scene();
    let layout = deployment.layout();
    let deployed = graph.deployed_blocks();
    let blocks = (graph.blocks.iter())
        .filter_map(|(&slot, block)| {
            Some(BlockView {
                slot,
                cell: block.cell,
                model: layout.instance(Site::Slot(slot))?.model,
                deployed: deployed.contains(&slot),
            })
        })
        .collect();
    let io = (graph.placed())
        .filter(|(node, _)| !matches!(node, GridNode::Block(_)))
        .collect();
    let wires = (graph.wires.iter().enumerate())
        .filter_map(|(index, wire)| {
            Some(WireView {
                id: WireId::new(index)?,
                from: wire.from,
                to: wire.to,
                level: wire.level.at(scene),
                scene_mode: wire.scene_mode,
            })
        })
        .collect();
    let latency = std::array::from_fn(|lane| {
        plan.routers.lane_output[lane].map(|_| plan.lane_latency[lane][scene.index()])
    });
    Some(GridView {
        blocks,
        io,
        wires,
        latency,
    })
}

/// The wires a move of `node` (a block or an Input or Output block) to `cell` would remove,
/// for the confirmation; empty for a stock preset.
pub fn moved_wires(state: &State, node: GridNode, cell: Cell) -> Vec<WireId> {
    (state.current.as_ref())
        .and_then(|current| current.deployment.graph())
        .map_or_else(Vec::new, |graph| graph.moved_wires(node, cell))
}

/// The sidechain source list of the selector at `sink` (after its 14 fixed steps): the graph
/// list of a Free Grid preset, else the stock list of the preceding slots.
pub fn sidechain_sources(deployment: &Deployment, sink: Slot) -> Vec<Slot> {
    match deployment.graph() {
        Some(graph) => graph.sidechain_sources(sink),
        None => deployment.layout().sidechain_sources(sink),
    }
}

/// Applies the slot conflict rule to `setlist` ([`StockLibrary::repair_free_grid`]): each
/// Free Grid preset that moved or lost its slot becomes a message in [`FreeGridState`] and
/// a notice. Run it when the library opens and before a setlist is shown.
pub(super) fn repair(state: &mut State, setlist: &str) -> Vec<Effect> {
    let Some(library) = state.library.as_mut() else {
        return Vec::new();
    };
    let key = preset::setlist(&library.presets, Some(setlist)).map(|found| found.path);
    let displaced = match library.presets.repair_free_grid(setlist) {
        Ok(displaced) => displaced,
        // A damaged `tetrad-setlist`: its message once per setlist, not at each repair.
        Err(error @ tetrad_library::Error::FreeGridSlotsInvalid(_)) => {
            return match state.free_grid.reported.insert(setlist.to_owned()) {
                true => vec![Effect::Notice(Subsystem::Library, error.to_string())],
                false => Vec::new(),
            };
        }
        Err(error) => {
            let detail = format!("Free Grid slots of {setlist}: {error}");
            return vec![Effect::Notice(Subsystem::Library, detail)];
        }
    };
    let mut effects = Vec::with_capacity(displaced.len());
    for displaced in displaced {
        effects.push(Effect::Notice(Subsystem::Library, message(&displaced)));
        // The last-preset record follows its file, so the next boot loads it.
        if let Displaced::Moved { path, to, .. } = &displaced
            && let Some(moved) = (state.free_grid.settings.last())
                .filter(|last| last.path() == path)
                .and_then(|last| {
                    let slot = u16::try_from(*to).ok()?;
                    LastFreeGrid::new(last.setlist().to_owned(), slot, path.clone())
                })
        {
            state.free_grid.settings.set_last(Some(moved));
            effects.push(Effect::FreeGridFile);
        }
        // The loaded preset follows its file to its new slot.
        if let Displaced::Moved { path, to, .. } = &displaced
            && state.current.as_ref().and_then(|c| c.path.as_deref()) == Some(path)
        {
            let slot = PresetRef {
                setlist: key.as_ref().ok().cloned(),
                index: *to as u32,
            };
            effects.extend(state.follow_slot(&slot));
        }
        state.free_grid.note(displaced);
    }
    effects
}

/// [`repair`] of every user setlist.
pub(super) fn repair_all(state: &mut State) -> Vec<Effect> {
    let setlists = (state.library.as_ref())
        .map(|library| library.presets.setlists())
        .transpose();
    match setlists {
        Ok(setlists) => {
            let effects = (setlists.into_iter().flatten())
                .flat_map(|setlist| repair(state, &setlist.name))
                .collect();
            // The start-up shows no notice on the screen: the first view of the setlist does.
            state.free_grid.reported.clear();
            effects
        }
        Err(error) => vec![Effect::Notice(
            Subsystem::Library,
            format!("Free Grid slots: {error}"),
        )],
    }
}

/// The user message of a slot conflict move.
pub fn message(displaced: &Displaced) -> String {
    match displaced {
        Displaced::Moved { path, from, to } => format!(
            "A stock preset took slot {}. Tetrad moved the Free Grid preset \"{}\" to slot {}.",
            from + 1,
            super::ui::project::preset_title(path),
            to + 1
        ),
        Displaced::Unplaced { path, from } => format!(
            "A stock preset took slot {} and the setlist is full. The Free Grid preset \"{}\" \
             has no slot now. Its file stays in the setlist folder.",
            from + 1,
            super::ui::project::preset_title(path)
        ),
    }
}

/// The slot the boot loads for the owned record `stored` (read at most
/// [`free_grid::MAX_BYTES`]): the Free Grid preset when a slot of its setlist still names its
/// file (the file is its identity: a slot conflict repair can have moved it, and the record
/// then follows), else `None` (the stock `LastPreset` applies). The parsed record stays in
/// [`FreeGridState`].
pub(super) fn boot_slot(state: &mut State, stored: Option<&[u8]>) -> Option<PresetRef> {
    let bytes = stored?;
    if bytes.len() as u64 > free_grid::MAX_BYTES {
        return None;
    }
    let (settings, _) = FreeGridSettings::parse(bytes);
    state.free_grid.settings = settings;
    let last = state.free_grid.settings.last()?;
    let library = state.library.as_ref()?;
    let setlist = preset::setlist(&library.presets, Some(last.setlist())).ok()?;
    let slots = library.presets.merged_slots(&setlist.name).ok()?;
    let names = |slot: &Option<tetrad_library::stock::SlotPreset>| {
        (slot.as_ref())
            .is_some_and(|slot| slot.kind() == PresetKind::FreeGrid && slot.path() == last.path())
    };
    let index = match slots.get(usize::from(last.slot())) {
        Some(slot) if names(slot) => last.slot(),
        _ => u16::try_from(slots.iter().position(names)?).ok()?,
    };
    if index != last.slot() {
        let moved = LastFreeGrid::new(last.setlist().to_owned(), index, last.path().to_owned());
        state.free_grid.settings.set_last(moved);
    }
    let last = state.free_grid.settings.last()?;
    Some(PresetRef {
        setlist: Some(last.setlist().to_owned()),
        index: u32::from(last.slot()),
    })
}

/// "New Free Grid preset" (`--features dev` only): the new-preset shape with the graph of
/// [`Graph::new_preset`] (Input 1 and Output 1 on the canvas, no wire).
#[cfg(feature = "dev")]
pub(super) fn new_preset(specs: &Specs) -> Result<Preset, ActionError> {
    let mut preset = Preset::new_default(tetrad_firmware::running().version, &DeviceCatalog(specs))
        .map_err(PresetError::from)?;
    tetrad_preset::graph::write(&mut preset, &Graph::new_preset().to_record())?;
    Ok(preset)
}

/// "Convert to Free Grid" (`--features dev` only) of the loaded stock preset: the rows become
/// wires (`convert_layout`: each used Input block in column 0, each used Output block in
/// column 11, the blocks by their depth from the input), each block keeps its stock core, the split and mix points go and
/// a next-row output becomes empty. The result is a new preset; the stock preset stays.
#[cfg(feature = "dev")]
pub(super) fn converted_preset(current: &Current, specs: &Specs) -> Result<Preset, ActionError> {
    use tetrad_engine::graph::{GraphFit, convert_layout};
    use tetrad_engine::{OutputPort, Row};
    if current.deployment.graph().is_some() {
        return Err(FreeGridError::ConvertFreeGrid.into());
    }
    let converted =
        convert_layout(current.deployment.layout(), specs).map_err(FreeGridError::from)?;
    let mut graph = converted.graph;
    graph.store_cores(&GraphFit::from_plan(current.deployment.plan()).cores);
    let mut preset = current.preset.clone();
    for (index, chain) in preset.chains.iter_mut().enumerate() {
        for points in &mut chain.split_control_points {
            points.split = -1;
            points.mix = -1;
        }
        let row = Row::new(index as u8).map_err(|_| PresetError::Unsupported("a fifth chain"))?;
        if converted.layout.lane(row).output == OutputPort::Empty
            && current.deployment.layout().lane(row).output.is_next_row()
        {
            chain.out_portid = Some(OutputPort::Empty as u32);
        }
    }
    sync_selectors(&mut preset, &converted.layout, specs)?;
    tetrad_preset::graph::write(&mut preset, &graph.to_record())?;
    Ok(preset)
}
