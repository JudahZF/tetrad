//! (O) The Free Grid canvas: the Grid screen of a Free Grid preset ([`crate::free_grid`]).
//!
//! The 100 % view shows 9 × 4 of the 12 × 6 cells at the stock slot pitch and tile size, so a
//! block looks as it does on the stock Grid; a drag on the canvas pans it. Fit shows all cells
//! at a smaller size. The Input and Output blocks of the lanes sit in cells too, as dark tiles
//! with an outline and the lane name ("IN 1", "OUT 2"); the user adds, moves and removes them
//! as blocks. Cables run in the stock Splitter/Mixer cable style (2 px legs with rounded bends)
//! from the right edge of their source to the left edge of their target, behind the tiles.
//!
//! Each pan or drag move changes only the canvas items, all clipped to the canvas viewport, so
//! a move repaints that region at most ([`UiState::canvas_drag`]).

use tetrad_assets::{TextSize, Weight};

use super::grid::{
    BEND, CLIP_FILL, GRAY_BLOCK, PANEL_TOP, SLOT, block_look, gate_meter, input_text, output_text,
    rounded_cable, tile_marks,
};
use super::model_editor::ModelEditor;
use crate::free_grid::level_text;
use crate::layout::{BODY_BOLD, ButtonStyle, CAPTION, Layout, Look, MEDIUM};
use crate::render::{Align, Font, HEIGHT, WIDTH, fit};
use crate::state::{Gesture, HEADER};
use crate::*;
use tetrad_assets::{Icon, IconSize, Rgb};

/// The canvas: the screen width less 8 px margins (the I/O blocks are on the canvas, so there
/// are no edge rails).
const VIEW_X: i32 = 8;
const VIEW_WIDTH: u32 = WIDTH - 16;
/// The 100 % view: the stock column and row pitch (`SLOT_X`, `ROW_Y`); the columns that show
/// at once are centred in the viewport, the rows start at the stock row 0.
const PITCH: (i32, i32) = (86, 94);
const VIEW_COLUMNS: i32 = 9;
const ORIGIN: (i32, i32) = (
    VIEW_X + (VIEW_WIDTH as i32 - VIEW_COLUMNS * PITCH.0) / 2,
    HEADER + 4,
);
/// Fit: 12 × 57 and 6 × 63 px fill the viewport; tiles are 46 px slots (40 px visible).
const FIT_PITCH: (i32, i32) = (57, 63);
const FIT_SLOT: u32 = 46;
/// How far the 100 % view scrolls: the 3 columns and 2 rows that do not show at once.
pub(crate) const MAX_PAN: (i32, i32) = (
    (CANVAS_COLUMNS as i32 - VIEW_COLUMNS) * PITCH.0,
    (CANVAS_ROWS as i32 - GRID_ROWS as i32) * PITCH.1,
);
/// Top of the wire panel: one 107 px row of parameter cells with 8 px margins.
pub(crate) const WIRE_PANEL_TOP: i32 = HEIGHT as i32 - 8 - 107 - 8;
/// A tap selects the nearest cable this close to it (about a fingertip either side).
const CABLE_REACH: f32 = 12.0;
/// The space between the vertical legs of cables that share a gap.
const TRUNK_GAP: f32 = 4.0;
/// The port handle: an 18 px disc with a hole, in a 44 px touch area.
const HANDLE: u32 = 18;
const HANDLE_TOUCH: u32 = 44;
/// The latency line in an Output block, under its label lines.
const LATENCY: Font = Font::new(TextSize::Px11, Weight::Bold);
/// How much a cable at level 0 keeps of its colour (over the canvas).
const DIM_CABLE: u8 = 170;
/// How much of a block with no path to an output the dimming veil hides.
const DIM_BLOCK: u8 = 150;

/// The toast of an add into a full preset.
pub(crate) const FULL: &str = "The preset has 32 blocks. Remove a block first.";

/// The UI-local state of the canvas. A preset load resets it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CanvasUi {
    /// Pixels the 100 % view shows right of and below cell (0, 0), in `0..=MAX_PAN`.
    pub pan: (i32, i32),
    pub fit: bool,
    /// The selected wire or Input block. A selected block is the device's
    /// ([`UiSnapshot::selected_block`]).
    pub selection: Option<Selection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selection {
    /// An Input block: it shows its handle.
    Input(Row),
    /// A block whose full-screen editor closed: it shows its handle.
    Block(GridPosition),
    /// A wire by its ends (ids move when a wire before it goes): its panel shows.
    Wire { from: WireEnd, to: WireEnd },
}

/// Where the cells of the canvas are on the screen now.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Geometry {
    origin: (i32, i32),
    pitch: (i32, i32),
    slot: u32,
    /// The canvas region on the screen; the cells and cables are clipped to it.
    pub viewport: Rect,
}

impl Geometry {
    /// The full pitch area of a cell: its touch area.
    pub fn cell(self, cell: CanvasCell) -> Rect {
        Rect::new(
            self.origin.0 + i32::from(cell.column()) * self.pitch.0,
            self.origin.1 + i32::from(cell.row()) * self.pitch.1,
            self.pitch.0 as u32,
            self.pitch.1 as u32,
        )
    }

    /// The slot of a cell (70 px at 100 %): the block tile is 3 px inside it.
    pub fn slot(self, cell: CanvasCell) -> Rect {
        let area = self.cell(cell);
        let inset = |pitch: i32| ((pitch - self.slot as i32) / 2) as u32;
        Rect::new(
            area.x + inset(self.pitch.0) as i32,
            area.y + inset(self.pitch.1) as i32,
            self.slot,
            self.slot,
        )
    }

    /// The half gap between two slots of a row: where a vertical cable leg runs.
    fn gap(self) -> f32 {
        (self.pitch.0 - self.slot as i32) as f32 / 2.0
    }

    /// The cell under a point of the viewport.
    pub fn cell_at(self, x: i32, y: i32) -> Option<CanvasCell> {
        if !self.viewport.contains(x, y) {
            return None;
        }
        let column = (x - self.origin.0).div_euclid(self.pitch.0);
        let row = (y - self.origin.1).div_euclid(self.pitch.1);
        CanvasCell::new(u8::try_from(column).ok()?, u8::try_from(row).ok()?).ok()
    }

    fn shown(self, cell: CanvasCell) -> bool {
        self.cell(cell).intersect(self.viewport).is_some()
    }
}

impl UiState {
    /// The wire drag in progress: its source.
    pub(crate) fn wire_drag(&self) -> Option<WireEnd> {
        match self.gesture {
            Gesture::DragWire { from } => Some(from),
            _ => None,
        }
    }

    /// The first slot that holds no block: the storage ID of a new canvas block.
    pub(crate) fn free_slot(&self) -> Option<GridPosition> {
        let s = &self.snapshot;
        GridPosition::all().find(|&slot| {
            !s.occupied(slot)
                && s.free_grid
                    .as_ref()
                    .is_none_or(|view| view.block(slot).is_none())
        })
    }

    /// A pan, a block or I/O block drag or a wire drag on the canvas: each move repaints the
    /// canvas region in place ([`crate::Renderer`] keeps no frame for it).
    pub(crate) fn canvas_drag(&self) -> bool {
        self.snapshot.free_grid.as_ref().is_some()
            && matches!(
                self.gesture,
                Gesture::PanCanvas { .. }
                    | Gesture::DragWire { .. }
                    | Gesture::DragBlock { .. }
                    | Gesture::DragIo { .. }
            )
    }

    /// The I/O block drag in progress.
    pub(crate) fn dragging_io(&self) -> Option<WireEnd> {
        match self.gesture {
            Gesture::DragIo { end } => Some(end),
            _ => None,
        }
    }

    /// The wire end whose port handle shows: the selected Input block, else the selected
    /// block. A full-screen model editor covers the canvas, so its block has no handle until
    /// the editor closes.
    pub(crate) fn wire_source(&self) -> Option<WireEnd> {
        let view = self.snapshot.free_grid.as_ref()?;
        match self.free_grid.selection {
            Some(Selection::Input(row)) => {
                Some(WireEnd::Input(row)).filter(|end| view.io(*end).is_some())
            }
            Some(Selection::Block(slot)) => view.block(slot).map(|_| WireEnd::Block(slot)),
            _ => (self.editing_block())
                .filter(|slot| view.block(*slot).is_some())
                .filter(|_| !self.model_editor().is_some_and(ModelEditor::full_screen))
                .map(WireEnd::Block),
        }
    }

    /// The selected wire, if it is still in the view.
    pub(crate) fn selected_wire(&self) -> Option<&WireView> {
        let Some(Selection::Wire { from, to }) = self.free_grid.selection else {
            return None;
        };
        (self.snapshot.free_grid.as_ref()?.wires.iter())
            .find(|wire| (wire.from, wire.to) == (from, to))
    }

    /// The docked block editor shows: a wire drag hides it, so the whole canvas is a target.
    pub(crate) fn canvas_editor(&self) -> bool {
        (self.editing_block().is_some() || self.editing_site().is_some())
            && self.wire_drag().is_none()
    }

    /// The canvas shows all 12 × 6 cells: the user chose Fit, or a wire drag is in progress.
    /// (O) A wire drag shows every cell, so each row and column is a target without a pan.
    pub(crate) fn canvas_fit(&self) -> bool {
        self.free_grid.fit || self.wire_drag().is_some()
    }

    pub(crate) fn canvas_geometry(&self) -> Geometry {
        self.geometry(self.canvas_editor(), self.wire_drag().is_some())
    }

    /// The canvas with the docked editor shown (`editor`) or hidden, during a wire drag
    /// (`wiring`) or not.
    fn geometry(&self, editor: bool, wiring: bool) -> Geometry {
        let bottom = if editor {
            PANEL_TOP
        } else if self.selected_wire().is_some() {
            WIRE_PANEL_TOP
        } else {
            HEIGHT as i32
        };
        let viewport = Rect::new(VIEW_X, HEADER, VIEW_WIDTH, (bottom - HEADER) as u32);
        let ui = self.free_grid;
        let mut geometry = if ui.fit || wiring {
            // Above the wire panel the rows sit closer, so every cell shows.
            let height = if editor { HEIGHT as i32 } else { bottom } - HEADER;
            let rows = i32::from(CANVAS_ROWS);
            let pitch = (FIT_PITCH.0, FIT_PITCH.1.min(height / rows));
            let size = (i32::from(CANVAS_COLUMNS) * pitch.0, rows * pitch.1);
            let origin = (
                VIEW_X + (VIEW_WIDTH as i32 - size.0) / 2,
                HEADER + (height - size.1) / 2,
            );
            Geometry {
                origin,
                pitch,
                slot: FIT_SLOT,
                viewport,
            }
        } else {
            Geometry {
                origin: (ORIGIN.0 - ui.pan.0, ORIGIN.1 - ui.pan.1),
                pitch: PITCH,
                slot: SLOT,
                viewport,
            }
        };
        // Keep the selected block in view above the editor, as the stock Grid keeps its row
        // (SceneGraph scroll). A wire drag shows the whole canvas, so it has no shift.
        let selected = (self.editing_block())
            .filter(|_| !wiring)
            .and_then(|slot| self.snapshot.free_grid.as_ref()?.block(slot))
            .map(|block| geometry.slot(block.cell));
        if let Some(slot) = selected {
            let shift =
                (slot.bottom() + 8 - (PANEL_TOP - 6)).max(0) + (slot.y - (HEADER + 8)).min(0);
            geometry.origin.1 -= shift;
        }
        geometry
    }

    /// The nearest cable within [`CABLE_REACH`] of a point of the canvas. Cables can share a
    /// line: then the one after the selected cable, so taps go through all of them.
    pub(crate) fn wire_at(&self, x: i32, y: i32) -> Option<WireView> {
        let view = self.snapshot.free_grid.as_ref()?;
        let geometry = self.canvas_geometry();
        if !geometry.viewport.contains(x, y) {
            return None;
        }
        let point = (x as f32 + 0.5, y as f32 + 0.5);
        let mut near: Vec<(WireView, f32)> = (view.wires.iter().zip(paths(geometry, view)))
            .filter_map(|(wire, path)| Some((*wire, path?.distance(point))))
            .filter(|(_, distance)| *distance <= CABLE_REACH)
            .collect();
        let nearest = near.iter().map(|near| near.1).min_by(f32::total_cmp)?;
        near.retain(|(_, distance)| distance - nearest < 0.5);
        let selected = self.selected_wire().map(|wire| wire.id);
        let after = near.iter().position(|(wire, _)| Some(wire.id) == selected);
        let next = after.map_or(0, |index| (index + 1) % near.len());
        near.get(next).map(|(wire, _)| *wire)
    }

    /// The wire end under a point during a wire drag: the block or I/O block of the cell. The
    /// drag hides the docked editor and shows the whole canvas, also at the release (when the
    /// gesture already ended).
    pub(crate) fn wire_target_at(&self, x: i32, y: i32) -> Option<WireEnd> {
        let view = self.snapshot.free_grid.as_ref()?;
        view.end_at(self.geometry(false, true).cell_at(x, y)?)
    }

    /// The release of a wire drag: an add when it ends on a valid target.
    pub(crate) fn drop_wire(&self, from: WireEnd, x: i32, y: i32) -> Vec<UiCommand> {
        let target = self.wire_target_at(x, y);
        match (target, self.snapshot.free_grid.as_ref()) {
            (Some(to), Some(view)) if view.can_wire(from, to) => {
                vec![UiCommand::FreeGrid(FreeGridCommand::AddWire { from, to })]
            }
            _ => Vec::new(),
        }
    }

    /// The release of a block or I/O block drag on the canvas: a move to an empty cell, after
    /// a confirmation when the move removes wires. An occupied cell takes no drop (O).
    pub(crate) fn drop_on_canvas(&mut self, end: WireEnd, x: i32, y: i32) -> Vec<UiCommand> {
        let Some(view) = self.snapshot.free_grid.as_ref() else {
            return Vec::new();
        };
        let Some(cell) = self.canvas_geometry().cell_at(x, y) else {
            return Vec::new();
        };
        if view.end_at(cell).is_some() || view.cell(end).is_none() {
            return Vec::new();
        }
        match view.moved_wires(end, cell) {
            0 => vec![UiCommand::FreeGrid(move_command(end, cell))],
            wires => {
                let wires = u8::try_from(wires).unwrap_or(u8::MAX);
                let confirm = crate::state::Confirm::MoveCanvasBlock { end, cell, wires };
                self.overlay = Some(crate::state::Overlay::Confirm(confirm));
                Vec::new()
            }
        }
    }

    /// A pan move: the view follows the finger, inside the canvas. Fit does not pan.
    pub(crate) fn pan_canvas(&mut self, origin: (i32, i32), start: (i32, i32), x: i32, y: i32) {
        if self.free_grid.fit {
            return;
        }
        let clamp = |value: i32, max: i32| value.clamp(0, max);
        self.free_grid.pan = (
            clamp(start.0 - (x - origin.0), MAX_PAN.0),
            clamp(start.1 - (y - origin.1), MAX_PAN.1),
        );
    }

    /// The wire level as the encoder turns it: 1 % of the range per step.
    pub(crate) fn nudge_wire(&self, delta: i32) -> Vec<UiCommand> {
        let Some(wire) = self.selected_wire() else {
            return Vec::new();
        };
        let level = wire.level + delta as f32 / 100.0;
        vec![set_level(wire.id, level)]
    }

    /// What a Free Grid control does.
    pub(crate) fn free_grid_control(&mut self, control: FreeGridControl) -> Vec<UiCommand> {
        match control {
            FreeGridControl::Cell(cell) => {
                let Some(view) = self.snapshot.free_grid.as_ref() else {
                    return Vec::new();
                };
                // Add to Grid (a Directory capture or IR): a block takes the media in place,
                // an empty cell gets a new block in the first empty slot. An I/O block takes
                // no media.
                if let Some(media) = self.add_to_grid.take() {
                    match view.end_at(cell) {
                        Some(WireEnd::Block(position)) => {
                            return vec![UiCommand::AddToGrid { position, media }];
                        }
                        Some(_) => {
                            self.add_to_grid = Some(media);
                            return Vec::new();
                        }
                        None => {}
                    }
                    let Some(position) = self.free_slot() else {
                        self.show_toast(FULL);
                        return vec![UiCommand::CancelAddToGrid];
                    };
                    return vec![
                        UiCommand::FreeGrid(FreeGridCommand::Place { position, cell }),
                        UiCommand::AddToGrid { position, media },
                    ];
                }
                // The margin of a block's cell acts as the block.
                match view.end_at(cell) {
                    Some(WireEnd::Block(slot)) => return self.apply(Control::SelectCell(slot)),
                    Some(end) => return port_control(end).map_or_else(Vec::new, |c| self.apply(c)),
                    None => {}
                }
                // A tap beside a selection first clears it (O).
                if self.free_grid.selection.take().is_some() {
                    return Vec::new();
                }
                self.open_canvas_add(cell);
            }
            FreeGridControl::Handle => {}
            FreeGridControl::Zoom => self.free_grid.fit = !self.free_grid.fit,
            FreeGridControl::Level => {}
            FreeGridControl::SceneMode => {
                if let Some(wire) = self.selected_wire() {
                    let (wire, enabled) = (wire.id, !wire.scene_mode);
                    return vec![UiCommand::FreeGrid(FreeGridCommand::SetWireSceneMode {
                        wire,
                        enabled,
                    })];
                }
            }
            FreeGridControl::RemoveWire => {
                if let Some(wire) = self.selected_wire() {
                    let wire = wire.id;
                    self.free_grid.selection = None;
                    return vec![UiCommand::FreeGrid(FreeGridCommand::RemoveWire { wire })];
                }
            }
            FreeGridControl::CloseWire => self.free_grid.selection = None,
        }
        Vec::new()
    }

    /// A tap on an empty cell (O): while an Input or Output block is not on the canvas, a list
    /// offers "Add device" and those I/O blocks; else the device list opens at once.
    fn open_canvas_add(&mut self, cell: CanvasCell) {
        if self.canvas_add_options().len() > 1 {
            self.open_choice(crate::state::ChoicePurpose::CanvasAdd(cell), 0);
        } else {
            self.open_canvas_picker(cell);
        }
    }

    /// The rows of the add list of an empty cell: `None` is "Add device", then each Input and
    /// Output block that is not on the canvas, in lane order.
    pub(crate) fn canvas_add_options(&self) -> Vec<Option<WireEnd>> {
        let Some(view) = self.snapshot.free_grid.as_ref() else {
            return Vec::new();
        };
        let lanes = || (0..GRID_ROWS as u8).map(Row);
        let ends = (lanes().map(WireEnd::Input)).chain(lanes().map(WireEnd::Output));
        let missing = ends.filter(|end| view.io(*end).is_none()).map(Some);
        std::iter::once(None).chain(missing).collect()
    }

    /// The choice of a row of the add list of `cell`.
    pub(crate) fn choose_canvas_add(&mut self, cell: CanvasCell, index: usize) -> Vec<UiCommand> {
        match self.canvas_add_options().get(index) {
            Some(None) => self.open_canvas_picker(cell),
            Some(Some(end)) => {
                let end = *end;
                return vec![UiCommand::FreeGrid(FreeGridCommand::AddIo { end, cell })];
            }
            None => {}
        }
        Vec::new()
    }

    /// Selects a wire or an Input block; the block editor closes first.
    pub(crate) fn select_on_canvas(&mut self, selection: Selection) -> Vec<UiCommand> {
        self.free_grid.selection = Some(selection);
        let s = &self.snapshot;
        if s.selected_block.is_some() || s.selected_site.is_some() {
            vec![UiCommand::ClearBlockSelection]
        } else {
            Vec::new()
        }
    }

    /// Keeps the canvas state true to a new snapshot: a load or a stock preset resets it, a
    /// selected wire, Input block or block that went is dropped, and a block selection replaces
    /// the canvas one. A block whose full-screen editor closed stays selected on the canvas.
    pub(crate) fn follow_free_grid(&mut self, old: &UiSnapshot) {
        let s = &self.snapshot;
        if s.free_grid.is_none() || s.preset_load != old.preset_load || s.preset_id != old.preset_id
        {
            self.free_grid = CanvasUi {
                fit: self.free_grid.fit,
                ..CanvasUi::default()
            };
            return;
        }
        let selected = s.selected_block.is_some() || s.selected_site.is_some();
        let was = old.selected_block.is_some() || old.selected_site.is_some();
        if !selected && self.free_grid.selection.is_none() {
            self.free_grid.selection = (old.selected_block)
                .filter(|slot| {
                    ModelEditor::of(old.blocks[slot.index()]).is_some_and(ModelEditor::full_screen)
                })
                .map(Selection::Block);
        }
        if (selected && !was)
            || matches!(self.free_grid.selection, Some(Selection::Wire { .. }) if self.selected_wire().is_none())
            || matches!(self.free_grid.selection, Some(Selection::Input(_) | Selection::Block(_)) if self.wire_source().is_none())
        {
            self.free_grid.selection = None;
        }
    }
}

/// The move of a block or an I/O block to `cell`.
pub(crate) fn move_command(end: WireEnd, cell: CanvasCell) -> FreeGridCommand {
    match end {
        WireEnd::Block(position) => FreeGridCommand::MoveBlock { position, cell },
        end => FreeGridCommand::MoveIo { end, cell },
    }
}

/// The control of an I/O block: the [`Control::Port`] of its lane, as the stock row I/O tile.
pub(crate) fn port_control(end: WireEnd) -> Option<Control> {
    match end {
        WireEnd::Input(row) => Some(Control::Port { row, output: false }),
        WireEnd::Output(row) => Some(Control::Port { row, output: true }),
        WireEnd::Block(_) => None,
    }
}

/// The request that sets a wire to a normalized level.
pub(crate) fn set_level(wire: WireId, level: f32) -> UiCommand {
    UiCommand::FreeGrid(FreeGridCommand::SetWireLevel {
        wire,
        level: crate::widgets::position_value(level),
    })
}

/// A cable path: 2, 4 or 6 corners (each leg horizontal or vertical, or one straight leg) and
/// the radius of its bends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Path {
    corners: [(f32, f32); 6],
    len: usize,
    radius: f32,
}

impl Path {
    fn corners(&self) -> &[(f32, f32)] {
        &self.corners[..self.len]
    }

    /// The distance from a point to the nearest leg.
    fn distance(&self, (px, py): (f32, f32)) -> f32 {
        (self.corners().windows(2))
            .map(|leg| {
                let ((ax, ay), (bx, by)) = (leg[0], leg[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let length = dx * dx + dy * dy;
                let t = if length == 0.0 {
                    0.0
                } else {
                    (((px - ax) * dx + (py - ay) * dy) / length).clamp(0.0, 1.0)
                };
                ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
            })
            .fold(f32::MAX, f32::min)
    }

    fn straight(start: (f32, f32), end: (f32, f32)) -> Self {
        Self {
            corners: [start, end, end, end, end, end],
            len: 2,
            radius: 0.0,
        }
    }

    /// From `start` to `end` through one vertical leg at `turn`, or a straight leg when the
    /// ends share a row or a leg would have no length. An end that the pan took past the other
    /// (a block beyond the right edge wired to an output) keeps `turn`: the clip shows the rest.
    fn new(start: (f32, f32), end: (f32, f32), turn: f32) -> Self {
        let ((x0, y0), (x1, y1)) = (start, end);
        let turn = if x1 - x0 >= 4.0 {
            turn.clamp(x0 + 2.0, x1 - 2.0)
        } else {
            turn
        };
        let (first, last) = ((turn - x0).abs(), (x1 - turn).abs());
        if (y1 - y0).abs() < 0.5 || first < 1.0 || last < 1.0 {
            return Self::straight(start, end);
        }
        let radius = BEND
            .min((y1 - y0).abs() / 2.0)
            .min(first)
            .min(last)
            .max(1.0);
        Self {
            corners: [start, (turn, y0), (turn, y1), end, end, end],
            len: 4,
            radius,
        }
    }

    /// Between two ends in one row with tiles between them: up into the gap above the row at
    /// `out`, along it at `lane`, and down again at `back`, so the cable does not pass behind
    /// the tiles.
    fn detour(start: (f32, f32), end: (f32, f32), (out, back): (f32, f32), lane: f32) -> Self {
        let ((x0, y0), (x1, y1)) = (start, end);
        if out - x0 < 1.0 || x1 - back < 1.0 || back - out < 2.0 {
            return Self::straight(start, end);
        }
        let radius = BEND
            .min((lane - y0).abs() / 2.0)
            .min(out - x0)
            .min(x1 - back)
            .min((back - out) / 2.0)
            .max(1.0);
        Self {
            corners: [start, (out, y0), (out, lane), (back, lane), (back, y1), end],
            len: 6,
            radius,
        }
    }
}

/// Where a wire leaves its source (the right edge of its slot) and enters its target (the left
/// edge).
fn anchor(
    geometry: Geometry,
    view: &FreeGridView,
    end: WireEnd,
    source: bool,
) -> Option<(f32, f32)> {
    let slot = geometry.slot(view.cell(end)?);
    let x = if source { slot.right() } else { slot.x };
    Some((x as f32, (slot.y + slot.height as i32 / 2) as f32))
}

/// How one cable runs.
#[derive(Debug, Clone, Copy)]
enum Route {
    Straight,
    /// One vertical leg at this x.
    Turn(f32),
    /// Up into the row gap and back ([`Path::detour`]).
    Detour {
        legs: (f32, f32),
        lane: f32,
    },
}

struct Plan {
    start: (f32, f32),
    end: (f32, f32),
    ends: [WireEnd; 2],
    route: Route,
}

/// The path of each wire of `view`, in wire order (`None`: an end is not on the canvas).
///
/// A cable turns in the gap just before its target, so the wires into one block share a
/// vertical leg there, as the stock Mixer cable does. When its run along the source row would
/// pass behind another tile and a turn just after the source avoids that, it turns there. A
/// cable between two blocks of one row with tiles between them runs through the gap above the
/// row. Cables share a vertical leg only when all of them have the same source or all have the
/// same target; other legs in that gap sit [`TRUNK_GAP`] apart.
pub(crate) fn paths(geometry: Geometry, view: &FreeGridView) -> Vec<Option<Path>> {
    let gap = geometry.gap();
    let tiles: Vec<(WireEnd, Rect)> = (view.blocks.iter())
        .map(|block| (WireEnd::Block(block.slot), block.cell))
        .chain(view.io.iter().map(|io| (io.end, io.cell)))
        .map(|(end, cell)| (end, geometry.slot(cell)))
        .collect();
    let blocked = |y: f32, (xa, xb): (f32, f32), ends: [WireEnd; 2]| {
        tiles.iter().any(|&(end, tile)| {
            !ends.contains(&end)
                && (tile.y as f32) < y
                && y < tile.bottom() as f32
                && xa.max(tile.x as f32) < xb.min(tile.right() as f32)
        })
    };
    let plans: Vec<Option<Plan>> = (view.wires.iter())
        .map(|wire| {
            let start = anchor(geometry, view, wire.from, true)?;
            let end = anchor(geometry, view, wire.to, false)?;
            let before_target = end.0 - gap;
            let after_source = start.0 + gap;
            let ends = [wire.from, wire.to];
            let route = if (end.1 - start.1).abs() < 0.5 {
                if blocked(start.1, (start.0, end.0), ends) {
                    let lane = start.1 - geometry.pitch.1 as f32 / 2.0;
                    Route::Detour {
                        legs: (after_source, before_target),
                        lane,
                    }
                } else {
                    Route::Straight
                }
            } else if blocked(start.1, (start.0, before_target), ends)
                && !blocked(end.1, (after_source, end.0), ends)
            {
                Route::Turn(after_source)
            } else {
                Route::Turn(before_target)
            };
            Some(Plan {
                start,
                end,
                ends,
                route,
            })
        })
        .collect();
    // The trunk of each turning cable: its gap (x) and its group in that gap.
    let mut trunks: Vec<Option<(i32, usize)>> = Vec::with_capacity(plans.len());
    for plan in &plans {
        let trunk = plan.as_ref().and_then(|plan| {
            let Route::Turn(x) = plan.route else {
                return None;
            };
            let x = x.round() as i32;
            // The end that all cables of the group have in common.
            let joins = |group: &usize| {
                (0..2).any(|end| {
                    (plans.iter().zip(&trunks))
                        .filter(|(_, trunk)| **trunk == Some((x, *group)))
                        .all(|(other, _)| {
                            matches!(other, Some(other) if other.ends[end] == plan.ends[end])
                        })
                })
            };
            let next = (trunks.iter().flatten())
                .filter(|(other_x, _)| *other_x == x)
                .map(|(_, group)| group + 1)
                .max()
                .unwrap_or(0);
            Some((x, (0..next).find(joins).unwrap_or(next)))
        });
        trunks.push(trunk);
    }
    let spread = (gap - 2.0).max(0.0);
    (plans.iter().zip(&trunks))
        .map(|(plan, trunk)| {
            let plan = plan.as_ref()?;
            Some(match plan.route {
                Route::Straight => Path::straight(plan.start, plan.end),
                Route::Detour { legs, lane } => Path::detour(plan.start, plan.end, legs, lane),
                Route::Turn(x) => {
                    let offset = trunk.map_or(0.0, |(at, group)| {
                        let groups = (trunks.iter().flatten())
                            .filter(|(other, _)| *other == at)
                            .map(|(_, group)| group + 1)
                            .max()
                            .unwrap_or(1);
                        (group as f32 - (groups as f32 - 1.0) / 2.0) * TRUNK_GAP
                    });
                    Path::new(plan.start, plan.end, x + offset.clamp(-spread, spread))
                }
            })
        })
        .collect()
}

/// The canvas: cells, cables, blocks and the rails, under the docked editor or wire panel.
pub(super) fn canvas(ui: &UiState, l: &mut Layout, view: &FreeGridView) {
    let p = l.palette;
    let s = &ui.snapshot;
    let geometry = ui.canvas_geometry();
    let enabled = !s.bank_preview_active;
    let wiring = ui.wire_drag();
    let target = |end: WireEnd| wiring.is_some_and(|from| view.can_wire(from, end));
    let dragged = match ui.gesture {
        Gesture::DragBlock { from } => Some(WireEnd::Block(from)),
        Gesture::DragIo { end } => Some(end),
        _ => None,
    };
    let hover = dragged.and_then(|end| {
        geometry
            .cell_at(ui.pointer.0, ui.pointer.1)
            .filter(|cell| view.end_at(*cell).is_none() && view.cell(end).is_some())
    });
    let fit = ui.canvas_fit();
    l.clipped(geometry.viewport, |l| {
        // Every cell is a touch area for taps and pans; an empty one shows a faint outline.
        for cell in CanvasCell::all().filter(|cell| geometry.shown(*cell)) {
            let control = Control::FreeGrid(FreeGridControl::Cell(cell));
            l.control(geometry.cell(cell), control, enabled, "", Look::Area);
            if view.end_at(cell).is_none() {
                let tile = geometry.slot(cell).inset(3, 3);
                let outline = Look::Panel {
                    fill: p.canvas,
                    radius: 14.0,
                    border: Some(p.surface),
                };
                l.push(tile, "", outline);
            }
        }
        let paths = paths(geometry, view);
        let selected = ui.selected_wire().map(|wire| wire.id);
        let selection = ui.free_grid.selection;
        let cables = view.wires.iter().zip(&paths);
        for (wire, path) in cables.clone().filter(|(wire, _)| Some(wire.id) != selected) {
            if let Some(path) = path {
                // A cable at level 0, or from a block that is not connected (no input reaches
                // it, or it reaches no output), carries nothing: dimmed.
                let silent = wire.level <= 0.0
                    || matches!(wire.from, WireEnd::Block(slot)
                        if view.block(slot).is_some_and(|block| !block.connected));
                let color = if silent {
                    p.cable.mix(p.canvas, DIM_CABLE)
                } else {
                    p.cable
                };
                rounded_cable(l, path.corners(), path.radius, color, 2.0);
            }
        }
        // The selected cable on top, wider and in the accent colour.
        for (_, path) in cables.filter(|(wire, _)| Some(wire.id) == selected) {
            if let Some(path) = path {
                rounded_cable(l, path.corners(), path.radius, p.accent, 4.0);
            }
        }
        for block in &view.blocks {
            if !geometry.shown(block.cell) {
                continue;
            }
            let (slot, at) = (block.slot, geometry.slot(block.cell));
            let look = block_look(
                &p,
                s,
                slot,
                s.selected_block == Some(slot) || selection == Some(Selection::Block(slot)),
                target(WireEnd::Block(slot)),
                false,
            );
            let label = s.cell(slot).label.clone();
            l.control(at, Control::SelectCell(slot), enabled, label, look);
            // Fit drops the marks, as their places fit the 70 px slot only, but keeps the lock
            // of a plugin block that does not play (no licence).
            if !fit {
                tile_marks(l, s, slot, at);
            } else if locked(s, slot) {
                let size = IconSize::Small;
                let px = size.px() as i32;
                let lock = Rect::new(at.x - 2, at.bottom() - px + 2, px as u32, px as u32);
                l.push(
                    lock,
                    "",
                    Look::Glyph {
                        icon: Icon::Lock,
                        size,
                        color: p.text,
                    },
                );
            }
            if !block.connected {
                let veil = Look::Veil {
                    color: p.canvas,
                    alpha: DIM_BLOCK,
                };
                l.push(at.inset(2, 2), "", veil);
            }
        }
        for io in view.io.iter().filter(|io| geometry.shown(io.cell)) {
            let at = geometry.slot(io.cell);
            let marked = target(io.end)
                || matches!((selection, io.end), (Some(Selection::Input(a)), WireEnd::Input(b)) if a == b);
            if marked {
                l.panel(at.inset(1, 1), p.accent, 16.0, None);
            }
            io_tile(ui, l, view, io.end, at, fit, enabled);
        }
        if let Some(cell) = hover {
            let look = Look::Block {
                hue: None,
                fill: p.canvas,
                icon: None,
                bypassed: false,
                selected: false,
                drop_target: true,
                ghost: false,
                capture_two: false,
            };
            l.push(geometry.slot(cell), "+", look);
        }
    });
}

/// The block of `slot` is a plugin without an active licence: it deploys bypassed.
fn locked(s: &UiSnapshot, slot: GridPosition) -> bool {
    (s.blocks[slot.index()].model_id).is_some_and(|id| s.locked_models.contains(&id))
}

/// Add to Grid on the canvas (O): the stock overlay look over the canvas cells, a gray block
/// with a plus on an empty cell and the change mark on a block. A tap on a cell places the
/// media there; a tap outside the cells cancels.
pub(super) fn add_to_grid(ui: &UiState, l: &mut Layout, view: &FreeGridView) {
    let p = l.palette;
    let geometry = ui.canvas_geometry();
    l.veil((p.tone(Rgb(0, 0, 0)), 128));
    l.clipped(geometry.viewport, |l| {
        for cell in CanvasCell::all().filter(|cell| geometry.shown(*cell)) {
            let at = geometry.slot(cell);
            let (icon, size, label) = match view.end_at(cell) {
                // An I/O block takes no media: it stays under the veil.
                Some(WireEnd::Input(_) | WireEnd::Output(_)) => {
                    let control = Control::FreeGrid(FreeGridControl::Cell(cell));
                    l.control(geometry.cell(cell), control, true, "", Look::Area);
                    continue;
                }
                Some(WireEnd::Block(_)) => {
                    let disc = at.inset(at.width / 5, at.height / 5);
                    l.push(disc, "", Look::Dot { color: p.text });
                    (Icon::Swap, IconSize::Large, "replace")
                }
                None => {
                    let block = Look::Panel {
                        fill: p.tone(GRAY_BLOCK),
                        radius: 8.0,
                        border: None,
                    };
                    l.push(at.inset(3, 3), "", block);
                    (Icon::Plus, IconSize::Medium, "add")
                }
            };
            let px = size.px().min(at.width);
            let mark = Rect::new(
                at.x + (at.width - px) as i32 / 2,
                at.y + (at.height - px) as i32 / 2,
                px,
                px,
            );
            let color = if label == "replace" { p.canvas } else { p.text };
            l.push(mark, "", Look::Glyph { icon, size, color });
            let control = Control::FreeGrid(FreeGridControl::Cell(cell));
            l.control(geometry.cell(cell), control, true, label, Look::Area);
        }
    });
    let Geometry { origin, pitch, .. } = geometry;
    let cells = Rect::new(
        origin.0,
        origin.1,
        (i32::from(CANVAS_COLUMNS) * pitch.0) as u32,
        (i32::from(CANVAS_ROWS) * pitch.1) as u32,
    );
    let viewport = (cells.intersect(geometry.viewport)).unwrap_or(geometry.viewport);
    for zone in [
        Rect::new(0, 0, WIDTH, viewport.y.max(0) as u32),
        Rect::new(0, viewport.y, viewport.x.max(0) as u32, viewport.height),
        Rect::new(
            viewport.right(),
            viewport.y,
            (WIDTH as i32 - viewport.right()).max(0) as u32,
            viewport.height,
        ),
        Rect::new(
            0,
            viewport.bottom(),
            WIDTH,
            HEIGHT - viewport.bottom() as u32,
        ),
    ] {
        l.control(zone, Control::AddToGrid(None), true, "", Look::Area);
    }
}

/// The tile of an I/O block in its slot `at`: a dark tile with an outline (a DSP block is
/// filled with its colour), the lane name and the port of the lane; at 100 % also the Input
/// Gate meter of an Input block, and with the CPU Monitor the latency of an Output block. It is
/// the [`Control::Port`] of its lane (O).
fn io_tile(
    ui: &UiState,
    l: &mut Layout,
    view: &FreeGridView,
    end: WireEnd,
    at: Rect,
    fit: bool,
    enabled: bool,
) {
    let p = l.palette;
    let s = &ui.snapshot;
    let (row, output) = match end {
        WireEnd::Input(row) => (row, false),
        WireEnd::Output(row) => (row, true),
        WireEnd::Block(_) => return,
    };
    let lane = usize::from(row.0);
    let tile = at.inset(3, 3);
    let clipping = if output {
        s.grid_clips.outputs[lane]
    } else {
        s.grid_clips.inputs[lane]
    };
    let (fill, border) = if clipping {
        (p.tone(CLIP_FILL), p.danger)
    } else {
        (p.background, p.muted)
    };
    let radius = if fit { 10.0 } else { 14.0 };
    l.panel(tile, fill, radius, Some(border));
    let control = Control::Port { row, output };
    l.control(tile.inset(1, 1), control, enabled, "", Look::Area);
    let name = if output {
        format!("OUT {}", row.0 + 1)
    } else {
        format!("IN {}", row.0 + 1)
    };
    let port = if output {
        output_text(s.rows[lane].output)
    } else {
        input_text(s.rows[lane].input)
    };
    let latency = (output && ui.show_cpu)
        .then_some(view.latency[lane])
        .flatten()
        .map(|samples| format!("{:.1} ms", samples as f32 * 1000.0 / SAMPLE_RATE as f32));
    let line = |y: i32, height: u32| Rect::new(tile.x, tile.y + y, tile.width, height);
    if fit {
        let name_y = if latency.is_some() { 4 } else { 11 };
        l.text(line(name_y, 18), name, CAPTION, p.text, Align::Center);
        if let Some(latency) = latency {
            l.text(line(22, 14), latency, LATENCY, p.muted, Align::Center);
        }
        return;
    }
    let top = if output {
        6
    } else {
        if let Some(meter) = s.gate_meters[lane] {
            gate_meter(l, tile, meter);
        }
        14
    };
    l.text(line(top, 20), name, BODY_BOLD, p.text, Align::Center);
    l.text(line(top + 21, 18), port, CAPTION, p.muted, Align::Center);
    if let Some(latency) = latency {
        l.text(line(top + 39, 14), latency, LATENCY, p.muted, Align::Center);
    }
}

/// The I/O block that a drag moves, under the finger.
pub(super) fn io_ghost(ui: &UiState, l: &mut Layout, view: &FreeGridView, end: WireEnd) {
    let (x, y) = ui.pointer;
    let at = Rect::new(x - SLOT as i32 / 2, y - SLOT as i32 / 2, SLOT, SLOT);
    io_tile(ui, l, view, end, at, false, false);
}

/// Over the editor veil: the port handle of the selection, the rubber band of a wire drag.
pub(super) fn overlay(ui: &UiState, l: &mut Layout, view: &FreeGridView) {
    let p = l.palette;
    let geometry = ui.canvas_geometry();
    let Some(source) = ui.wire_drag().or_else(|| ui.wire_source()) else {
        return;
    };
    let Some(start) = anchor(geometry, view, source, true) else {
        return;
    };
    // The handle sits on the right edge of the tile.
    let center = (start.0 as i32 - 3, start.1 as i32);
    if !geometry.viewport.contains(center.0, center.1) && ui.wire_drag().is_none() {
        return;
    }
    let touch = Rect::new(
        center.0 - HANDLE_TOUCH as i32 / 2,
        center.1 - HANDLE_TOUCH as i32 / 2,
        HANDLE_TOUCH,
        HANDLE_TOUCH,
    );
    let control = Control::FreeGrid(FreeGridControl::Handle);
    l.control(touch, control, true, "PORT", Look::Area);
    let disc = |size: u32| {
        Rect::new(
            center.0 - size as i32 / 2,
            center.1 - size as i32 / 2,
            size,
            size,
        )
    };
    l.push(disc(HANDLE), "", Look::Dot { color: p.accent });
    l.push(disc(8), "", Look::Dot { color: p.canvas });
    let Some(from) = ui.wire_drag() else {
        return;
    };
    // The rubber band: to the target's input edge when the finger is on a valid target, else
    // to the finger.
    let (x, y) = ui.pointer;
    let snapped = (ui.wire_target_at(x, y))
        .filter(|to| view.can_wire(from, *to))
        .and_then(|to| anchor(geometry, view, to, false));
    // On a valid target the band runs as the cable will; to the finger it turns half way.
    let routed = (ui.wire_target_at(x, y))
        .filter(|to| view.can_wire(from, *to))
        .and_then(|to| {
            let mut planned = view.clone();
            let id = WireId::new(planned.wires.len())?;
            let level = WIRE_UNITY;
            let scene_mode = false;
            planned.wires.push(WireView {
                id,
                from,
                to,
                level,
                scene_mode,
            });
            paths(geometry, &planned).pop().flatten()
        });
    let end = snapped.unwrap_or((x as f32, y as f32));
    let band = routed.unwrap_or_else(|| Path::new(start, end, (start.0 + end.0) / 2.0));
    rounded_cable(l, band.corners(), band.radius, p.accent, 2.0);
    if snapped.is_none() {
        l.push(
            Rect::new(x - 7, y - 7, 14, 14),
            "",
            Look::Dot { color: p.accent },
        );
    }
}

/// The name of a wire end in the wire panel.
fn end_name(s: &UiSnapshot, end: WireEnd) -> String {
    match end {
        WireEnd::Input(row) => match input_text(s.rows[usize::from(row.0)].input) {
            "" => format!("Input {}", row.0 + 1),
            text => text.to_owned(),
        },
        WireEnd::Output(row) => match output_text(s.rows[usize::from(row.0)].output) {
            "" => format!("Output {}", row.0 + 1),
            text => text.to_owned(),
        },
        WireEnd::Block(slot) => match s.cell(slot).label.as_str() {
            "" => "Block".to_owned(),
            label => label.to_owned(),
        },
    }
}

/// The panel of the selected wire: its ends, the Level knob, the scene mode switch, REMOVE and
/// ✓, in one row of stock parameter cells.
pub(super) fn wire_panel(ui: &UiState, l: &mut Layout) {
    let p = l.palette;
    let s = &ui.snapshot;
    let Some(wire) = ui.selected_wire().copied() else {
        return;
    };
    let top = WIRE_PANEL_TOP;
    l.push(
        Rect::new(0, top, WIDTH, HEIGHT - top as u32),
        "",
        Look::Fill(p.background),
    );
    let card = Rect::new(8, top + 8, WIDTH - 16, 107);
    let cells = crate::widgets::panel_cells(l, card, 1, p.divider, p.divider, &[]);
    let names = cells[0].inset(12, 12);
    l.text(
        Rect::new(names.x, names.y, names.width, 18),
        "CONNECTION",
        CAPTION,
        p.muted,
        Align::Left,
    );
    for (line, text) in [
        end_name(s, wire.from),
        format!("to {}", end_name(s, wire.to)),
    ]
    .into_iter()
    .enumerate()
    {
        let text = fit(&text, MEDIUM, names.width as f32);
        let row = Rect::new(names.x, names.y + 24 + line as i32 * 28, names.width, 24);
        l.text(row, text, MEDIUM, p.text, Align::Left);
    }
    // Stock arcs: white for a scene-assigned control, else the colour of its owner.
    let arc = if wire.scene_mode { p.text } else { p.accent };
    l.control(
        cells[1],
        Control::FreeGrid(FreeGridControl::Level),
        true,
        "LEVEL",
        Look::Knob {
            value: level_text(wire.level),
            kind: ParameterKind::Continuous {
                position: wire.level,
            },
            color: arc,
            focused: false,
        },
    );
    l.control(
        cells[2],
        Control::FreeGrid(FreeGridControl::SceneMode),
        true,
        "SCENE MODE",
        Look::Knob {
            value: if wire.scene_mode { "On" } else { "Off" }.into(),
            kind: ParameterKind::Toggle {
                on: wire.scene_mode,
            },
            color: p.accent,
            focused: false,
        },
    );
    let middle = |cell: Rect, width: u32| {
        Rect::new(
            cell.x + (cell.width - width) as i32 / 2,
            cell.y + (cell.height as i32 - 44) / 2,
            width,
            44,
        )
    };
    l.button(
        middle(cells[3], 132),
        Control::FreeGrid(FreeGridControl::RemoveWire),
        true,
        "REMOVE",
        ButtonStyle::Danger,
    );
    l.control(
        middle(cells[4], 66),
        Control::FreeGrid(FreeGridControl::CloseWire),
        true,
        "CLOSE",
        Look::IconButton {
            icon: tetrad_assets::Icon::Check,
            fill: p.panel,
        },
    );
}

/// The header button that switches the zoom: it names the view a tap gives.
pub(super) fn zoom_button(ui: &UiState, l: &mut Layout, right: i32, y: i32) -> i32 {
    let p = l.palette;
    let label = if ui.free_grid.fit { "100%" } else { "FIT" };
    let button = Rect::new(right - 64, y, 64, 44);
    l.panel(button, p.surface, 8.0, None);
    l.control(
        button,
        Control::FreeGrid(FreeGridControl::Zoom),
        true,
        label,
        Look::Area,
    );
    l.text(
        button,
        label,
        crate::layout::BODY_BOLD,
        p.text,
        Align::Center,
    );
    button.x
}
