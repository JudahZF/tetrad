//! Free Grid (O): a preset as a graph of blocks and wires.
//!
//! A Free Grid preset keeps its blocks in the stock slots ([`Slot`] is a storage ID) and adds a
//! [`Graph`]: a canvas cell per block, a cell per Input and Output block on the canvas (one of
//! each per lane at most), and wires between them. A wire goes to a higher canvas column only,
//! so a loop cannot form. Each wire has a level per scene with the stock Mixer level law (0 is
//! silence). The cells are view data: the same wires compile to the same plan.
//!
//! The owned compiler ([`compile_graph`]) lowers a graph to the stock [`DeploymentPlan`], so
//! tetrad-dsp-host pushes it with the same code. It reuses the router emitters of the stock
//! layout builder. Stock presets keep the stock compiler.
//!
//! [`DeploymentPlan`]: crate::DeploymentPlan

mod align;
mod build;
mod convert;
mod fit;

use std::collections::{BTreeMap, BTreeSet};

use tetrad_preset::graph::{BlockRecord, EndRecord, GridRecord, IoRecord, WireRecord};

use crate::{
    COLUMNS, Column, DspCore, InputPort, Layout, ROWS, Row, SCENES, SceneIndex, Scened, Site, Slot,
};

pub use build::{compile_graph, compile_graph_keeping, compile_graph_with, sidechain_routes};
pub use convert::{ConvertError, Converted, convert_layout};
pub use fit::{GraphFit, fit_graph, fit_graph_keeping};

/// Canvas columns.
pub const CANVAS_COLUMNS: u8 = 12;
/// Canvas rows.
pub const CANVAS_ROWS: u8 = 6;
/// Blocks in one preset, as in stock: every slot of the 4×8 grid. Input and Output blocks do
/// not count.
pub const MAX_BLOCKS: usize = ROWS * COLUMNS;
/// Wires in one preset (owned limit).
pub const MAX_WIRES: usize = 96;
/// The normalized wire level of 0 dB under the stock Mixer level law
/// (`10^((52·v − 40)/20)`, tetrad-dsp-host `preblock`).
pub const WIRE_UNITY: f32 = 40.0 / 52.0;

/// A canvas cell: view data, not an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cell {
    column: u8,
    row: u8,
}

impl Cell {
    pub fn new(column: u8, row: u8) -> Result<Self, GraphError> {
        if column < CANVAS_COLUMNS && row < CANVAS_ROWS {
            Ok(Self { column, row })
        } else {
            Err(GraphError::Cell { column, row })
        }
    }

    pub fn column(self) -> u8 {
        self.column
    }

    pub fn row(self) -> u8 {
        self.row
    }
}

/// A wire end: one of the 4 lane inputs, a block, or one of the 4 lane outputs. The lane of an
/// input or output node is the stock row whose ports, Input Gate and output control it uses.
/// On the canvas an input or output node is an Input or Output block ([`Graph::inputs`],
/// [`Graph::outputs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node {
    Input(Row),
    Block(Slot),
    Output(Row),
}

/// The index of a wire in [`Graph::wires`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WireId(u8);

impl WireId {
    pub fn new(index: usize) -> Option<Self> {
        (index < MAX_WIRES).then_some(Self(index as u8))
    }

    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

/// A connection with its level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wire {
    pub from: Node,
    pub to: Node,
    /// Normalized level per scene ([`WIRE_UNITY`] is 0 dB, 0 is silence).
    pub level: Scened<f32>,
    /// An edit changes the current scene only, as a block parameter in scene mode.
    pub scene_mode: bool,
}

impl Wire {
    /// A wire at 0 dB in every scene.
    pub fn unity(from: Node, to: Node) -> Self {
        Self {
            from,
            to,
            level: Scened::Fixed(WIRE_UNITY),
            scene_mode: false,
        }
    }

    /// The stock edit rule of a parameter (`0x51e4d8`): in scene mode only `scene` changes.
    pub fn set_level(&mut self, scene: SceneIndex, level: f32) {
        if self.scene_mode {
            self.level.set(scene, level);
        } else {
            self.level = Scened::Fixed(level);
        }
    }

    /// The wire is 0 dB in every scene: in series it needs no router.
    pub fn is_unity(&self) -> bool {
        (0..SCENES as u8).all(|scene| self.level.at(SceneIndex(scene)) == WIRE_UNITY)
    }
}

/// A block on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockNode {
    pub cell: Cell,
    /// The stored core of the last fit. A load keeps it when it fits.
    pub core: Option<DspCore>,
}

/// The Free Grid of a preset. The models, parameters and scenes stay in the [`Layout`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Graph {
    pub blocks: BTreeMap<Slot, BlockNode>,
    /// The cell of the Input block of each lane (by [`Row`] index); `None` when it is not on
    /// the canvas.
    pub inputs: [Option<Cell>; ROWS],
    /// The cell of the Output block of each lane, as [`Self::inputs`].
    pub outputs: [Option<Cell>; ROWS],
    pub wires: Vec<Wire>,
    /// Blocks with no model on the DSP ([`Self::without`]); empty in a preset.
    pub dormant: BTreeSet<Slot>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GraphError {
    #[error("cell ({column}, {row}) is outside the 12 × 6 canvas")]
    Cell { column: u8, row: u8 },
    #[error("cell ({}, {}) holds two blocks", .0.column, .0.row)]
    CellTaken(Cell),
    #[error("the graph has {0} wires; the limit is 96")]
    Wires(usize),
    #[error("slot {0:?} is in the graph but holds no block")]
    EmptySlot(Slot),
    #[error("slot {0:?} holds a block that has no cell")]
    NoCell(Slot),
    #[error("{0:?} is not on the canvas")]
    NoIo(Node),
    #[error("{0:?} is already on the canvas")]
    Placed(Node),
    #[error("a wire goes from {from:?} to {to:?}: from an output or to an input")]
    Direction { from: Node, to: Node },
    #[error("a wire goes from {from:?} to {to:?}, which is not to its right")]
    RightToLeft { from: Node, to: Node },
    #[error("two wires go from {from:?} to {to:?}")]
    Duplicate { from: Node, to: Node },
    #[error("wire {0:?} does not exist")]
    NoWire(WireId),
    #[error("wire {wire:?} has level {level}, outside 0..=1")]
    Level { wire: WireId, level: f32 },
    #[error("row {} pair has a split or mix point; a Free Grid preset has none", .0.index())]
    Junctions(Row),
    #[error("lane {} uses port {port:?}, which a Free Grid wire replaces", .row.index())]
    Port { row: Row, port: String },
    #[error("the preset field {0}")]
    Record(String),
}

impl Graph {
    /// (O) A new Free Grid preset: the Input block of lane 1 at the left edge and its Output
    /// block at the right edge, with no wire, so the user draws the first path.
    pub fn new_preset() -> Self {
        let mut graph = Self::default();
        graph.inputs[0] = Some(Cell { column: 0, row: 0 });
        graph.outputs[0] = Some(Cell {
            column: CANVAS_COLUMNS - 1,
            row: 0,
        });
        graph
    }

    /// The canvas cell of a node; `None` when it is not on the canvas.
    pub fn cell(&self, node: Node) -> Option<Cell> {
        match node {
            Node::Input(row) => self.inputs[row.index()],
            Node::Output(row) => self.outputs[row.index()],
            Node::Block(slot) => self.blocks.get(&slot).map(|block| block.cell),
        }
    }

    /// The canvas column of a node; `None` when it is not on the canvas.
    pub fn column(&self, node: Node) -> Option<u8> {
        self.cell(node).map(Cell::column)
    }

    fn cell_mut(&mut self, node: Node) -> Option<&mut Cell> {
        match node {
            Node::Input(row) => self.inputs[row.index()].as_mut(),
            Node::Output(row) => self.outputs[row.index()].as_mut(),
            Node::Block(slot) => self.blocks.get_mut(&slot).map(|block| &mut block.cell),
        }
    }

    /// Every node on the canvas with its cell: blocks in slot order, then the Input and the
    /// Output blocks in lane order.
    pub fn placed(&self) -> impl Iterator<Item = (Node, Cell)> + '_ {
        let lanes = || (0..ROWS as u8).filter_map(|row| Row::new(row).ok());
        let blocks = (self.blocks.iter()).map(|(&slot, block)| (Node::Block(slot), block.cell));
        let inputs =
            (lanes().zip(self.inputs)).filter_map(|(row, cell)| Some((Node::Input(row), cell?)));
        let outputs =
            (lanes().zip(self.outputs)).filter_map(|(row, cell)| Some((Node::Output(row), cell?)));
        blocks.chain(inputs).chain(outputs)
    }

    /// `CellTaken` when a node other than `node` holds `cell`.
    fn free(&self, cell: Cell, node: Node) -> Result<(), GraphError> {
        if self.placed().any(|(other, at)| other != node && at == cell) {
            return Err(GraphError::CellTaken(cell));
        }
        Ok(())
    }

    pub fn wire(&self, id: WireId) -> Option<&Wire> {
        self.wires.get(id.index())
    }

    /// The wires into `node`, in wire order.
    pub fn wires_into(&self, node: Node) -> impl Iterator<Item = (WireId, &Wire)> {
        self.ids().filter(move |(_, wire)| wire.to == node)
    }

    /// The wires out of `node`, in wire order.
    pub fn wires_from(&self, node: Node) -> impl Iterator<Item = (WireId, &Wire)> {
        self.ids().filter(move |(_, wire)| wire.from == node)
    }

    fn ids(&self) -> impl Iterator<Item = (WireId, &Wire)> {
        (self.wires.iter().enumerate()).map(|(index, wire)| (WireId(index as u8), wire))
    }

    /// Checks the graph against the layout that holds its models: limits, a cell for each
    /// block and one node (block, Input or Output block) for each cell, wire ends on the
    /// canvas, left to right, no duplicate wire, levels in 0..=1, no stock split or mix point,
    /// and no next-row port on a wired lane.
    pub fn check(&self, layout: &Layout) -> Result<(), GraphError> {
        if self.wires.len() > MAX_WIRES {
            return Err(GraphError::Wires(self.wires.len()));
        }
        if let Some(&slot) = (self.blocks.keys()).find(|&slot| {
            !self.dormant.contains(slot) && layout.instance(Site::Slot(*slot)).is_none()
        }) {
            return Err(GraphError::EmptySlot(slot));
        }
        let mut cells = BTreeSet::new();
        if let Some((_, cell)) = self.placed().find(|&(_, cell)| !cells.insert(cell)) {
            return Err(GraphError::CellTaken(cell));
        }
        if let Some((site, _)) = layout
            .sites()
            .find(|(site, _)| matches!(site, Site::Slot(slot) if !self.blocks.contains_key(slot)))
            && let Site::Slot(slot) = site
        {
            return Err(GraphError::NoCell(slot));
        }
        for (index, wire) in self.wires.iter().enumerate() {
            self.check_wire(WireId(index as u8), wire)?;
            if self.wires[..index]
                .iter()
                .any(|earlier| (earlier.from, earlier.to) == (wire.from, wire.to))
            {
                return Err(GraphError::Duplicate {
                    from: wire.from,
                    to: wire.to,
                });
            }
        }
        for pair in crate::Pair::ALL {
            let junctions = layout.pair(pair);
            if junctions.split.is_some() || junctions.merge.is_some() {
                return Err(GraphError::Junctions(pair.master()));
            }
        }
        for row in (0..ROWS as u8).filter_map(|row| Row::new(row).ok()) {
            let lane = layout.lane(row);
            let wired = |node| self.wires.iter().any(|w| w.from == node || w.to == node);
            if wired(Node::Input(row))
                && matches!(lane.input, InputPort::PrevRow | InputPort::SidechainBuffer)
            {
                let port = format!("{:?}", lane.input);
                return Err(GraphError::Port { row, port });
            }
            // A stock row feed is refused even when its Output block is not wired: the
            // compiler still counts it and would point the fed lane's input at a channel that
            // no lane sends.
            if lane.output.is_next_row() {
                let port = format!("{:?}", lane.output);
                return Err(GraphError::Port { row, port });
            }
        }
        Ok(())
    }

    fn check_wire(&self, id: WireId, wire: &Wire) -> Result<(), GraphError> {
        let (from, to) = (wire.from, wire.to);
        if matches!(from, Node::Output(_)) || matches!(to, Node::Input(_)) {
            return Err(GraphError::Direction { from, to });
        }
        for node in [from, to] {
            if self.cell(node).is_none() {
                return Err(match node {
                    Node::Block(slot) => GraphError::EmptySlot(slot),
                    node => GraphError::NoIo(node),
                });
            }
        }
        if self.column(from) >= self.column(to) {
            return Err(GraphError::RightToLeft { from, to });
        }
        for scene in 0..SCENES as u8 {
            let level = wire.level.at(SceneIndex(scene));
            if !(0.0..=1.0).contains(&level) {
                return Err(GraphError::Level { wire: id, level });
            }
        }
        Ok(())
    }

    /// Adds a wire after a check of its ends, direction, level and the limits.
    pub fn add_wire(&mut self, wire: Wire) -> Result<WireId, GraphError> {
        let id = WireId::new(self.wires.len()).ok_or(GraphError::Wires(self.wires.len() + 1))?;
        self.check_wire(id, &wire)?;
        if self
            .wires
            .iter()
            .any(|other| (other.from, other.to) == (wire.from, wire.to))
        {
            return Err(GraphError::Duplicate {
                from: wire.from,
                to: wire.to,
            });
        }
        self.wires.push(wire);
        Ok(id)
    }

    /// Removes a wire. The later wires move down one index.
    pub fn remove_wire(&mut self, id: WireId) -> Result<Wire, GraphError> {
        if id.index() >= self.wires.len() {
            return Err(GraphError::NoWire(id));
        }
        Ok(self.wires.remove(id.index()))
    }

    /// Sets a wire level with the scene-mode rule ([`Wire::set_level`]).
    pub fn set_wire_level(
        &mut self,
        id: WireId,
        scene: SceneIndex,
        level: f32,
    ) -> Result<(), GraphError> {
        if !(0.0..=1.0).contains(&level) {
            return Err(GraphError::Level { wire: id, level });
        }
        let wire = self
            .wires
            .get_mut(id.index())
            .ok_or(GraphError::NoWire(id))?;
        wire.set_level(scene, level);
        Ok(())
    }

    /// Puts a node that is not on the canvas on a free cell: a block (the layout gets its
    /// model separately) or an Input or Output block.
    pub fn add_node(&mut self, node: Node, cell: Cell) -> Result<(), GraphError> {
        if self.cell(node).is_some() {
            return Err(GraphError::Placed(node));
        }
        self.free(cell, node)?;
        match node {
            Node::Input(row) => self.inputs[row.index()] = Some(cell),
            Node::Output(row) => self.outputs[row.index()] = Some(cell),
            Node::Block(slot) => {
                self.blocks.insert(slot, BlockNode { cell, core: None });
            }
        }
        Ok(())
    }

    /// Takes a node and its wires off the canvas; returns the removed wires.
    pub fn remove_node(&mut self, node: Node) -> Vec<Wire> {
        match node {
            Node::Input(row) => self.inputs[row.index()] = None,
            Node::Output(row) => self.outputs[row.index()] = None,
            Node::Block(slot) => {
                self.blocks.remove(&slot);
            }
        }
        let (removed, kept) = std::mem::take(&mut self.wires)
            .into_iter()
            .partition(|wire| wire.from == node || wire.to == node);
        self.wires = kept;
        removed
    }

    /// Moves a node on the canvas to a free cell and removes the wires that would then go right
    /// to left; returns them. [`Graph::moved_wires`] lists them first for a confirmation.
    pub fn move_node(&mut self, node: Node, cell: Cell) -> Result<Vec<Wire>, GraphError> {
        self.free(cell, node)?;
        let absent = match node {
            Node::Block(slot) => GraphError::NoCell(slot),
            node => GraphError::NoIo(node),
        };
        *self.cell_mut(node).ok_or(absent)? = cell;
        let (removed, kept) = std::mem::take(&mut self.wires)
            .into_iter()
            .partition(|wire| self.column(wire.from) >= self.column(wire.to));
        self.wires = kept;
        Ok(removed)
    }

    /// The wires that [`Graph::move_node`] would remove.
    pub fn moved_wires(&self, moved: Node, cell: Cell) -> Vec<WireId> {
        let column = |node: Node| match node {
            node if node == moved => Some(cell.column),
            node => self.column(node),
        };
        self.ids()
            .filter(|(_, wire)| column(wire.from) >= column(wire.to))
            .map(|(id, _)| id)
            .collect()
    }

    /// (O) The deployed wires, by index: a wire is deployed when it is on a path from an input
    /// node to an output node. This is the one rule of what runs: a block with no path from an
    /// input or no path to an output is not connected, uses no DSP, and its wires carry nothing.
    pub fn live_wires(&self) -> Vec<bool> {
        // Wires go to a higher column: one pass in each column order settles every node.
        let mut order: Vec<&Wire> = self.wires.iter().collect();
        order.sort_by_key(|wire| self.column(wire.from));
        let mut from_input: BTreeSet<Node> = BTreeSet::new();
        for wire in &order {
            if matches!(wire.from, Node::Input(_)) || from_input.contains(&wire.from) {
                from_input.insert(wire.to);
            }
        }
        order.sort_by_key(|wire| std::cmp::Reverse(self.column(wire.to)));
        let mut to_output: BTreeSet<Node> = BTreeSet::new();
        for wire in &order {
            if matches!(wire.to, Node::Output(_)) || to_output.contains(&wire.to) {
                to_output.insert(wire.from);
            }
        }
        (self.wires.iter())
            .map(|wire| {
                (matches!(wire.from, Node::Input(_)) || from_input.contains(&wire.from))
                    && (matches!(wire.to, Node::Output(_)) || to_output.contains(&wire.to))
            })
            .collect()
    }

    /// (O) The blocks that run: each on a path from an input to an output ([`Self::live_wires`]).
    pub fn deployed_blocks(&self) -> BTreeSet<Slot> {
        (self.wires.iter().zip(self.live_wires()))
            .filter(|&(_, live)| live)
            .flat_map(|(wire, _)| [wire.from, wire.to])
            .filter_map(|node| match node {
                Node::Block(slot) => Some(slot),
                _ => None,
            })
            .collect()
    }

    /// The blocks a sidechain selector at `sink` lists after its 14 fixed steps: every block
    /// in a lower canvas column, by column, then row. (O) Stock lists the preceding slots.
    pub fn sidechain_sources(&self, sink: Slot) -> Vec<Slot> {
        let Some(column) = self.blocks.get(&sink).map(|block| block.cell.column) else {
            return Vec::new();
        };
        let mut sources: Vec<(Cell, Slot)> = (self.blocks.iter())
            .filter(|(slot, block)| block.cell.column < column && !self.dormant.contains(slot))
            .map(|(&slot, block)| (block.cell, slot))
            .collect();
        sources.sort();
        sources.into_iter().map(|(_, slot)| slot).collect()
    }

    /// (O) The lane of a Follow Input selector at `slot`: the first lane input, in lane order,
    /// that has a path to the block over wires.
    pub fn followed_input(&self, slot: Slot) -> Option<Row> {
        let mut seen = BTreeSet::from([Node::Block(slot)]);
        let mut open = vec![Node::Block(slot)];
        while let Some(node) = open.pop() {
            open.extend(
                (self.wires_into(node)).filter_map(|(_, w)| seen.insert(w.from).then_some(w.from)),
            );
        }
        seen.into_iter().find_map(|node| match node {
            Node::Input(row) => Some(row),
            _ => None,
        })
    }

    /// Re-encodes each sidechain selector of `layout` after an edit changed the graph from
    /// `before` to `self`, so that it names the same source over its new source list
    /// ([`Self::sidechain_sources`]). A selector whose source left the list becomes Off. A block
    /// that is not in `before` (a paste) keeps its selector: it has no old list to decode it.
    pub fn remap_sidechains(
        &self,
        before: &Graph,
        layout: &mut Layout,
        specs: &tetrad_catalog::Specs,
    ) {
        let lists: Vec<(Slot, Vec<Slot>, Vec<Slot>)> = (self.blocks.keys())
            .filter(|slot| before.blocks.contains_key(slot))
            .map(|&slot| {
                let old = before.sidechain_sources(slot);
                (slot, old, self.sidechain_sources(slot))
            })
            .collect();
        crate::routing::remap_sidechain_sources(layout, specs, &lists);
    }

    /// The graph without the models of `slots` (the dormant blocks of a deployment). The blocks
    /// and all wires stay, with their levels and indices: the signal passes through each block,
    /// but the block loads nothing and no sidechain selector lists it.
    pub fn without(&self, slots: &BTreeSet<Slot>) -> Self {
        Self {
            dormant: slots.clone(),
            ..self.clone()
        }
    }

    /// The stored core of each block that has one. Empty: no stored assignment.
    pub fn stored_cores(&self) -> BTreeMap<Slot, DspCore> {
        (self.blocks.iter())
            .filter_map(|(&slot, block)| block.core.map(|core| (slot, core)))
            .collect()
    }

    /// Stores the cores of an assignment, for the save of field 7004.
    pub fn store_cores(&mut self, cores: &BTreeMap<Slot, DspCore>) {
        for (slot, block) in &mut self.blocks {
            block.core = cores.get(slot).copied();
        }
    }

    /// The graph of a stored field 7004 record, checked against `layout`.
    pub fn from_record(record: &GridRecord, layout: &Layout) -> Result<Self, GraphError> {
        let invalid = |reason: String| GraphError::Record(reason);
        let slot = |row: u8, column: u8| -> Result<Slot, GraphError> {
            Ok(Slot {
                row: Row::new(row).map_err(|_| invalid(format!("row {row}")))?,
                column: Column::new(column).map_err(|_| invalid(format!("column {column}")))?,
            })
        };
        let lane = |index: u8| Row::new(index).map_err(|_| invalid(format!("lane {index}")));
        let mut graph = Self::default();
        for (records, cells) in [
            (&record.inputs, &mut graph.inputs),
            (&record.outputs, &mut graph.outputs),
        ] {
            for io in records {
                let at = &mut cells[lane(io.lane)?.index()];
                if at.is_some() {
                    return Err(invalid(format!("lane {} twice", io.lane)));
                }
                *at = Some(Cell::new(io.cell[0], io.cell[1])?);
            }
        }
        for block in &record.blocks {
            let at = slot(block.row, block.column)?;
            let cell = Cell::new(block.cell[0], block.cell[1])?;
            let core = match block.core {
                Some(core) => {
                    Some(DspCore::new(core).ok_or_else(|| invalid(format!("core {core}")))?)
                }
                None => None,
            };
            if graph.blocks.insert(at, BlockNode { cell, core }).is_some() {
                return Err(invalid(format!(
                    "slot ({}, {}) twice",
                    block.row, block.column
                )));
            }
        }
        let node = |end: &EndRecord| -> Result<Node, GraphError> {
            Ok(match *end {
                EndRecord::Input { input } => Node::Input(lane(input)?),
                EndRecord::Output { output } => Node::Output(lane(output)?),
                EndRecord::Block { row, column } => Node::Block(slot(row, column)?),
            })
        };
        for wire in &record.wires {
            let level = match wire.level.as_slice() {
                &[level] => Scened::Fixed(level),
                levels => Scened::PerScene(
                    <[f32; SCENES]>::try_from(levels)
                        .map_err(|_| invalid(format!("{} levels", levels.len())))?,
                ),
            };
            graph.wires.push(Wire {
                from: node(&wire.from)?,
                to: node(&wire.to)?,
                level,
                scene_mode: wire.scene_mode,
            });
        }
        graph.check(layout)?;
        Ok(graph)
    }

    /// The field 7004 record of this graph: blocks in slot order, Input and Output blocks in
    /// lane order, wires in wire order.
    pub fn to_record(&self) -> GridRecord {
        let io = |cells: &[Option<Cell>; ROWS]| -> Vec<IoRecord> {
            (cells.iter().zip(0u8..))
                .filter_map(|(cell, lane)| {
                    cell.map(|cell| IoRecord {
                        lane,
                        cell: [cell.column, cell.row],
                    })
                })
                .collect()
        };
        let end = |node: Node| match node {
            Node::Input(row) => EndRecord::Input {
                input: row.index() as u8,
            },
            Node::Output(row) => EndRecord::Output {
                output: row.index() as u8,
            },
            Node::Block(slot) => EndRecord::Block {
                row: slot.row.index() as u8,
                column: slot.column.index() as u8,
            },
        };
        GridRecord {
            blocks: (self.blocks.iter())
                .map(|(slot, block)| BlockRecord {
                    row: slot.row.index() as u8,
                    column: slot.column.index() as u8,
                    cell: [block.cell.column, block.cell.row],
                    core: block.core.map(|core| core.index() as u8),
                })
                .collect(),
            inputs: io(&self.inputs),
            outputs: io(&self.outputs),
            wires: (self.wires.iter())
                .map(|wire| WireRecord {
                    from: end(wire.from),
                    to: end(wire.to),
                    level: match wire.level {
                        Scened::Fixed(level) => vec![level],
                        Scened::PerScene(levels) => levels.to_vec(),
                    },
                    scene_mode: wire.scene_mode,
                })
                .collect(),
        }
    }
}
