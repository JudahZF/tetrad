//! Free Grid view contract (owned, Tetrad). A Free Grid preset keeps its blocks in the stock
//! slots ([`GridPosition`] stays the block's identity) and places each one in a cell of a
//! 12 × 6 canvas. The input and the output of each lane are I/O blocks ([`IoBlock`]) that the
//! user also places on a cell; a lane input or output that is not on the canvas is not used.
//! Wires go from an Input block, or a block, to a block or an Output block in a higher canvas
//! column. The Grid screen shows such a preset as a canvas instead of the stock 4 × 8 grid
//! ([`crate::UiSnapshot::free_grid`]).
//!
//! The application fills [`FreeGridView`] from the device graph (`tetrad_engine::Graph`) and
//! applies each [`FreeGridCommand`]. The tile of a block (model, colour, label, bypass, plugin
//! tag, capture badge, sidechain marks) comes from the stock per-slot fields of the snapshot
//! (`blocks`, `grid`, `captures`, `sidechain`) at the block's [`CanvasBlock::slot`]. The labels,
//! clip lights and gate meters of the I/O blocks come from `rows`, `grid_clips` and
//! `gate_meters`: the I/O blocks of lane `n` use stock row `n`.
//!
//! The pan, the zoom, the selected wire or Input block and the drags are UI state; they are not
//! in the snapshot.

use crate::{GridPosition, Row, UiError};

/// Canvas columns (`tetrad_engine::graph::CANVAS_COLUMNS`).
pub const CANVAS_COLUMNS: u8 = 12;
/// Canvas rows (`tetrad_engine::graph::CANVAS_ROWS`).
pub const CANVAS_ROWS: u8 = 6;
/// Blocks on one canvas: every stock slot.
pub const MAX_CANVAS_BLOCKS: usize = crate::GRID_CELLS;
/// Wires in one preset (`tetrad_engine::graph::MAX_WIRES`).
pub const MAX_WIRES: usize = 96;
/// The normalized wire level of 0 dB under the stock Mixer level law
/// (`10^((52·v − 40)/20)`; `tetrad_engine::graph::WIRE_UNITY`).
pub const WIRE_UNITY: f32 = 40.0 / 52.0;
/// The sample rate of [`FreeGridView::latency`].
pub const SAMPLE_RATE: u32 = 48_000;

/// A cell of the canvas: column 0..12, row 0..6. View data, not an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanvasCell {
    column: u8,
    row: u8,
}

impl CanvasCell {
    pub fn new(column: u8, row: u8) -> Result<Self, UiError> {
        if column < CANVAS_COLUMNS && row < CANVAS_ROWS {
            Ok(Self { column, row })
        } else {
            Err(UiError::InvalidGridPosition)
        }
    }

    pub fn column(self) -> u8 {
        self.column
    }

    pub fn row(self) -> u8 {
        self.row
    }

    pub(crate) fn all() -> impl Iterator<Item = Self> {
        (0..CANVAS_ROWS).flat_map(|row| (0..CANVAS_COLUMNS).map(move |column| Self { column, row }))
    }
}

/// A wire end (`tetrad_engine::graph::Node`): lane input `n`, a block by its slot, or lane
/// output `n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WireEnd {
    Input(Row),
    Block(GridPosition),
    Output(Row),
}

/// The index of a wire in the device graph (`tetrad_engine::graph::WireId`). A removal moves
/// the later wires down one index, so a command names the wire by the id of the snapshot that
/// was shown.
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

/// A block on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasBlock {
    /// The stock slot that holds the block: its tile data, selection and edits use it.
    pub slot: GridPosition,
    pub cell: CanvasCell,
    /// The block is on a path from an input to an output. A block that is not is not
    /// deployed and is drawn dimmed, with its outgoing cables.
    pub connected: bool,
}

/// An Input or Output block on the canvas. `end` is `WireEnd::Input(row)` or
/// `WireEnd::Output(row)`. It is not a DSP block: it has no slot and does not count in
/// [`MAX_CANVAS_BLOCKS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoBlock {
    pub end: WireEnd,
    pub cell: CanvasCell,
}

/// I/O blocks on one canvas: the input and the output of each of the 4 lanes.
pub const MAX_IO_BLOCKS: usize = 2 * crate::GRID_ROWS;

/// A wire as the current scene plays it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WireView {
    pub id: WireId,
    pub from: WireEnd,
    pub to: WireEnd,
    /// The normalized level in the selected scene, 0..=1 ([`WIRE_UNITY`] is 0 dB, 0 is
    /// silence). A wire at 0 is drawn dimmed.
    pub level: f32,
    /// An edit of the level changes the selected scene only.
    pub scene_mode: bool,
}

/// The canvas of a Free Grid preset.
///
/// A block move that would make a wire go right to left removes that wire after a
/// confirmation. The UI finds those wires itself from `blocks` and `wires` (the rule of
/// `tetrad_engine::Graph::moved_wires`), so the confirmation needs no device answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FreeGridView {
    /// At most [`MAX_CANVAS_BLOCKS`], one per slot and one per cell.
    pub blocks: Vec<CanvasBlock>,
    /// At most [`MAX_IO_BLOCKS`], one per lane input or output. Their cells and the cells of
    /// `blocks` are all different.
    pub io: Vec<IoBlock>,
    /// At most [`MAX_WIRES`], in graph order, ids unique.
    pub wires: Vec<WireView>,
    /// The latency of each lane output in the selected scene, in samples at [`SAMPLE_RATE`];
    /// `None` for an output that no path from an input reaches. The CPU Monitor shows it.
    pub latency: [Option<u32>; 4],
}

impl FreeGridView {
    pub(crate) fn block(&self, slot: GridPosition) -> Option<&CanvasBlock> {
        self.blocks.iter().find(|block| block.slot == slot)
    }

    pub(crate) fn block_at(&self, cell: CanvasCell) -> Option<&CanvasBlock> {
        self.blocks.iter().find(|block| block.cell == cell)
    }

    /// The I/O block of a lane input or output, if it is on the canvas.
    pub(crate) fn io(&self, end: WireEnd) -> Option<&IoBlock> {
        self.io.iter().find(|io| io.end == end)
    }

    /// The block or I/O block on `cell`.
    pub(crate) fn end_at(&self, cell: CanvasCell) -> Option<WireEnd> {
        (self.block_at(cell).map(|block| WireEnd::Block(block.slot)))
            .or_else(|| self.io.iter().find(|io| io.cell == cell).map(|io| io.end))
    }

    /// The cell of a wire end; `None` when it is not on the canvas.
    pub(crate) fn cell(&self, end: WireEnd) -> Option<CanvasCell> {
        match end {
            WireEnd::Block(slot) => self.block(slot).map(|block| block.cell),
            io => self.io(io).map(|io| io.cell),
        }
    }

    /// The canvas column of a wire end; `None` when it is not on the canvas.
    pub(crate) fn column(&self, end: WireEnd) -> Option<u8> {
        self.cell(end).map(CanvasCell::column)
    }

    /// A new wire from `from` to `to` is allowed: left to right, from an input or a block, to
    /// a block or an output, and not a wire that exists.
    pub(crate) fn can_wire(&self, from: WireEnd, to: WireEnd) -> bool {
        !matches!(from, WireEnd::Output(_))
            && !matches!(to, WireEnd::Input(_))
            && matches!((self.column(from), self.column(to)), (Some(a), Some(b)) if a < b)
            && !self
                .wires
                .iter()
                .any(|wire| (wire.from, wire.to) == (from, to))
    }

    /// The wires that a move of `moved` (a block or an I/O block) to `cell` removes: those
    /// that would then go right to left (`tetrad_engine::Graph::moved_wires`).
    pub(crate) fn moved_wires(&self, moved: WireEnd, cell: CanvasCell) -> usize {
        let column = |end: WireEnd| {
            if end == moved {
                Some(cell.column)
            } else {
                self.column(end)
            }
        };
        (self.wires.iter())
            .filter(
                |wire| matches!((column(wire.from), column(wire.to)), (Some(a), Some(b)) if a >= b),
            )
            .count()
    }

    pub(crate) fn validate(&self) -> Result<(), UiError> {
        if self.blocks.len() > MAX_CANVAS_BLOCKS
            || self.io.len() > MAX_IO_BLOCKS
            || self.wires.len() > MAX_WIRES
        {
            return Err(UiError::ListTooLong);
        }
        if (self.io.iter()).any(|io| matches!(io.end, WireEnd::Block(_))) {
            return Err(UiError::InvalidGridPosition);
        }
        fn unique<T: Ord>(keys: impl Iterator<Item = T>) -> bool {
            let mut seen = std::collections::BTreeSet::new();
            keys.into_iter().all(|key| seen.insert(key))
        }
        if !unique(self.blocks.iter().map(|block| block.slot))
            || !unique(self.io.iter().map(|io| io.end))
            || !unique(
                (self.blocks.iter().map(|block| block.cell))
                    .chain(self.io.iter().map(|io| io.cell)),
            )
            || !unique(self.wires.iter().map(|wire| wire.id))
        {
            return Err(UiError::DuplicateId);
        }
        if (self.wires.iter()).any(|wire| !(0.0..=1.0).contains(&wire.level)) {
            return Err(UiError::InvalidNumber);
        }
        Ok(())
    }
}

/// Free Grid requests ([`crate::UiCommand::FreeGrid`]). Each edit is one undo step, as a stock
/// structural edit is. None is an acknowledgement: the application answers with a new snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeGridCommand {
    /// Comes right before the [`crate::UiCommand::AddBlock`], [`crate::UiCommand::AddCapture`]
    /// or [`crate::UiCommand::PasteBlock`] that adds a block into the empty slot `position`
    /// (in the same batch): that block goes on `cell`. A tap on an empty cell opens the stock
    /// device list for the first empty slot; this request carries the cell.
    Place {
        position: GridPosition,
        cell: CanvasCell,
    },
    /// Move block `position` to the empty `cell`. The application removes the wires that then
    /// go right to left; the user confirmed that before.
    MoveBlock {
        position: GridPosition,
        cell: CanvasCell,
    },
    /// Put the Input or Output block of a lane on the empty `cell`. The UI sends it only for
    /// an I/O block that is not on the canvas.
    AddIo {
        end: WireEnd,
        cell: CanvasCell,
    },
    /// Move the Input or Output block `end` to the empty `cell`. The application removes the
    /// wires that then go right to left; the user confirmed that before.
    MoveIo {
        end: WireEnd,
        cell: CanvasCell,
    },
    /// Remove the Input or Output block `end` and its wires.
    RemoveIo {
        end: WireEnd,
    },
    /// A new wire at 0 dB in every scene. The UI sends only a wire that
    /// [`FreeGridView`] allows (left to right, not a duplicate).
    AddWire {
        from: WireEnd,
        to: WireEnd,
    },
    RemoveWire {
        wire: WireId,
    },
    /// Set the level of a wire, normalized as [`crate::UiCommand::SetPosition`]
    /// ([`crate::POSITION_SCALE`] is 1.0; [`WIRE_UNITY`] is 0 dB). In scene mode only the
    /// selected scene changes.
    SetWireLevel {
        wire: WireId,
        level: u16,
    },
    SetWireSceneMode {
        wire: WireId,
        enabled: bool,
    },
    /// ⋮ menu "New Free Grid preset" ([`crate::UiSnapshot::free_grid_menu`]).
    NewPreset,
    /// ⋮ menu "Convert to Free Grid": a new Free Grid preset from the loaded stock preset.
    Convert,
}

/// The display text of a normalized wire level: "Off" at 0 (silence), else dB with one
/// decimal under the stock Mixer law.
pub(crate) fn level_text(level: f32) -> String {
    if level <= 0.0 {
        "Off".into()
    } else {
        format!("{:.1} dB", level.mul_add(52.0, -40.0))
    }
}
