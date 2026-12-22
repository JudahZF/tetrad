//! Free Grid canvas (O): frame goldens of the canvas and its gestures. Set `TETRAD_FRAME_DIR`
//! to an absolute directory to write each golden frame there as PNG.

use crate::screens::free_grid::{MAX_PAN, Selection};
use crate::tests::{cell, rich};
use crate::*;

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn at(column: u8, row: u8) -> CanvasCell {
    CanvasCell::new(column, row).unwrap()
}

fn lane(row: u8) -> Row {
    Row::new(row).unwrap()
}

/// The slots of the example graph.
const COMP: (u8, u8) = (0, 0);
const DRIVE: (u8, u8) = (0, 1);
const AMP_A: (u8, u8) = (0, 2);
const CAB_A: (u8, u8) = (0, 3);
const DELAY: (u8, u8) = (0, 4);
const VERB: (u8, u8) = (0, 5);
const AMP_B: (u8, u8) = (1, 0);
const SYNTH: (u8, u8) = (1, 1);
const CAB_B: (u8, u8) = (1, 2);
const EQ: (u8, u8) = (2, 0);
const IR: (u8, u8) = (3, 0);

fn slot((row, column): (u8, u8)) -> GridPosition {
    cell(row, column)
}

fn block(position: (u8, u8)) -> WireEnd {
    WireEnd::Block(slot(position))
}

fn io(end: WireEnd, cell: CanvasCell) -> IoBlock {
    IoBlock { end, cell }
}

/// A canvas with a 3-way split (DRIVE), a 3-way mix (DELAY), a cable at level 0 (SYNTH into
/// DELAY), a block with no path to an output (IR), a block and an Output block beyond the 100 %
/// view (EQ, OUT 1), and I/O blocks in four columns (IN 1, IN 2, OUT 2, OUT 1).
fn fixture() -> UiSnapshot {
    let mut s = rich();
    s.grid = Default::default();
    s.blocks = Default::default();
    let blocks = [
        (COMP, at(1, 1), ModelCategory::Compressor, 5001, "COMP"),
        (
            DRIVE,
            at(2, 1),
            ModelCategory::GuitarOverdrive,
            3001,
            "DRIVE",
        ),
        (AMP_A, at(4, 0), ModelCategory::GuitarAmp, 1001, "AMP A"),
        (AMP_B, at(4, 1), ModelCategory::GuitarAmp, 1001, "AMP B"),
        (SYNTH, at(4, 2), ModelCategory::Synth, 30001, "SYNTH"),
        (
            CAB_A,
            at(5, 0),
            ModelCategory::GuitarCabMono,
            12001,
            "CAB A",
        ),
        (
            CAB_B,
            at(5, 1),
            ModelCategory::GuitarCabMono,
            12001,
            "CAB B",
        ),
        (DELAY, at(7, 1), ModelCategory::Delay, 6002, "DELAY"),
        (VERB, at(8, 1), ModelCategory::Reverb, 8001, "VERB"),
        (EQ, at(10, 1), ModelCategory::Eq, 4001, "EQ"),
        (IR, at(2, 3), ModelCategory::IrLoader, 29001, "IR"),
    ];
    let mut canvas = Vec::new();
    for (position, cell, category, model, label) in blocks {
        let position = slot(position);
        s.blocks[position.index()] = BlockInfo {
            category: Some(category),
            model_id: Some(model),
            plugin: None,
        };
        s.grid[position.index()] = GridCell {
            label: label.into(),
            bypassed: false,
        };
        canvas.push(CanvasBlock {
            slot: position,
            cell,
            connected: position != slot(IR),
        });
    }
    let wires = [
        (WireEnd::Input(lane(0)), block(COMP)),
        (block(COMP), block(DRIVE)),
        (block(DRIVE), block(AMP_A)),
        (block(DRIVE), block(AMP_B)),
        (block(DRIVE), block(SYNTH)),
        (block(AMP_A), block(CAB_A)),
        (block(AMP_B), block(CAB_B)),
        (block(CAB_A), block(DELAY)),
        (block(CAB_B), block(DELAY)),
        (block(SYNTH), block(DELAY)),
        (block(DELAY), block(VERB)),
        (block(VERB), block(EQ)),
        (block(EQ), WireEnd::Output(lane(0))),
        (block(VERB), WireEnd::Output(lane(1))),
        (WireEnd::Input(lane(1)), block(IR)),
    ];
    let wires = (wires.into_iter().enumerate())
        .map(|(index, (from, to))| WireView {
            id: WireId::new(index).unwrap(),
            from,
            to,
            level: if from == block(SYNTH) {
                0.0
            } else {
                WIRE_UNITY
            },
            scene_mode: false,
        })
        .collect();
    s.rows[0].input = InputPort::Input1;
    s.rows[1].input = InputPort::Input2;
    s.rows[0].output = OutputPort::Xlr1And2;
    s.rows[1].output = OutputPort::Output3And4;
    // The SYNTH plugin has no licence: its lock shows at 100 % and in Fit.
    s.locked_models.insert(30001);
    s.free_grid = Some(FreeGridView {
        blocks: canvas,
        io: vec![
            io(WireEnd::Input(lane(0)), at(0, 1)),
            io(WireEnd::Input(lane(1)), at(1, 3)),
            io(WireEnd::Output(lane(1)), at(9, 2)),
            io(WireEnd::Output(lane(0)), at(11, 1)),
        ],
        wires,
        latency: [Some(32), Some(64), None, None],
    });
    s
}

fn start() -> UiState {
    let mut ui = UiState::new();
    ui.set_snapshot(fixture()).unwrap();
    ui
}

fn down(ui: &mut UiState, (x, y): (i32, i32)) -> Vec<UiCommand> {
    ui.handle_input(InputEvent::PointerDown { x, y })
}

fn moved(ui: &mut UiState, (x, y): (i32, i32)) -> Vec<UiCommand> {
    ui.handle_input(InputEvent::PointerMove { x, y })
}

fn up(ui: &mut UiState, (x, y): (i32, i32)) -> Vec<UiCommand> {
    ui.handle_input(InputEvent::PointerUp { x, y })
}

/// The centre of the slot of a canvas cell now.
fn center(ui: &UiState, cell: CanvasCell) -> (i32, i32) {
    ui.canvas_geometry().slot(cell).center()
}

fn handle(ui: &UiState) -> (i32, i32) {
    let control = Control::FreeGrid(FreeGridControl::Handle);
    (ui.hit_regions().into_iter())
        .find(|region| region.control == control)
        .expect("a port handle")
        .bounds
        .center()
}

fn select(ui: &mut UiState, position: (u8, u8)) {
    let mut s = ui.snapshot().clone();
    s.selected_block = Some(slot(position));
    ui.set_snapshot(s).unwrap();
}

type Step = (&'static str, fn(&mut UiState));

/// The walk of the five golden frames, each drawn after the step as the device does.
const STEPS: [Step; 5] = [
    ("canvas", |_| {}),
    // With the CPU Monitor on: the output latency.
    ("fit", |ui| {
        ui.show_cpu = true;
        ui.handle_input(InputEvent::Activate(Control::FreeGrid(
            FreeGridControl::Zoom,
        )));
    }),
    ("cable panel", |ui| {
        ui.show_cpu = false;
        ui.handle_input(InputEvent::Activate(Control::FreeGrid(
            FreeGridControl::Zoom,
        )));
        // On the CAB A → DELAY cable, between the two tiles.
        let (x, _) = center(ui, at(6, 0));
        crate::tests::tap(ui, x, center(ui, at(6, 0)).1 + 3);
    }),
    ("rubber band", |ui| {
        ui.handle_input(InputEvent::Activate(Control::FreeGrid(
            FreeGridControl::CloseWire,
        )));
        select(ui, DRIVE);
        let from = handle(ui);
        down(ui, from);
        moved(ui, (from.0 + 30, from.1));
        let target = center(ui, at(5, 1));
        moved(ui, (target.0 - 20, target.1 + 30));
    }),
    // Panned to the right edge, OUT 2 dragged over an empty cell: the trash zone, the ghost
    // under the finger and the drop mark.
    ("io blocks", |ui| {
        let end = ui.pointer;
        up(ui, end);
        let mut s = ui.snapshot().clone();
        s.selected_block = None;
        ui.set_snapshot(s).unwrap();
        let from = center(ui, at(3, 3));
        down(ui, from);
        moved(ui, (from.0 - 2000, from.1));
        up(ui, (from.0 - 2000, from.1));
        let from = center(ui, at(9, 2));
        down(ui, from);
        moved(ui, (from.0 + 30, from.1));
        moved(ui, center(ui, at(10, 3)));
    }),
];

const GOLDEN: [u64; 5] = [
    0x80eef3a5e99284e5,
    0x48517f14e9aca753,
    0x30336ded0f2d31c8,
    0xd5ce752fb29ca17f,
    0x147818ea3f1a7652,
];

/// The canvas at 100 % and in Fit, a selected cable with its panel, a wire drag with its
/// highlighted targets and an I/O block drag: each partial frame equals the full render and the golden hash.
#[test]
fn canvas_frames_match_the_golden_hashes() {
    let mut renderer = Renderer::new();
    let mut ui = start();
    let mut hashes = Vec::new();
    for (name, step) in STEPS {
        step(&mut ui);
        renderer.render(&ui);
        let full = ui.render();
        assert!(renderer.frame() == &full, "{name}: partial frame differs");
        hashes.push(fnv(full.rgb()));
        if let Some(dir) = std::env::var_os("TETRAD_FRAME_DIR") {
            let image = png(WIDTH, HEIGHT, PngColour::Rgb, full.rgb()).unwrap();
            let file = format!("free-grid-{}.png", name.replace(' ', "-"));
            std::fs::write(std::path::Path::new(&dir).join(file), image).unwrap();
        }
    }
    let named: Vec<_> = STEPS.iter().map(|(name, _)| *name).zip(&hashes).collect();
    assert_eq!(hashes, GOLDEN, "{named:#x?}");
}

/// A pan follows the finger from an empty cell and stops at the canvas edges; each move
/// repaints the canvas region only.
#[test]
fn a_drag_on_an_empty_cell_pans_inside_the_canvas() {
    let mut ui = start();
    let mut renderer = Renderer::new();
    renderer.render(&ui);
    let from = center(&ui, at(5, 3));
    down(&mut ui, from);
    moved(&mut ui, (from.0 - 40, from.1 - 30));
    assert_eq!(ui.free_grid.pan, (40, 30));
    let rects = renderer.render(&ui);
    let viewport = ui.canvas_geometry().viewport;
    assert!(
        rects
            .iter()
            .all(|rect| rect.intersect(viewport) == Some(*rect)),
        "{rects:?}"
    );
    assert!(renderer.frame() == &ui.render());
    moved(&mut ui, (from.0 - 2000, from.1 - 2000));
    assert_eq!(ui.free_grid.pan, MAX_PAN);
    moved(&mut ui, (from.0 + 2000, from.1 + 2000));
    assert_eq!(ui.free_grid.pan, (0, 0));
    assert!(up(&mut ui, (from.0 + 2000, from.1 + 2000)).is_empty());
    // Fit shows every cell, also above the wire panel, and keeps the pan of the 100 % view.
    ui.free_grid.fit = true;
    let wire = ui.snapshot().free_grid.as_ref().unwrap().wires[0];
    ui.select_on_canvas(Selection::Wire {
        from: wire.from,
        to: wire.to,
    });
    let geometry = ui.canvas_geometry();
    assert!(CanvasCell::all().all(|cell| {
        geometry.cell(cell).intersect(geometry.viewport) == Some(geometry.cell(cell))
    }));
    let from = center(&ui, at(5, 3));
    down(&mut ui, from);
    moved(&mut ui, (from.0 - 100, from.1));
    assert_eq!(ui.free_grid.pan, (0, 0));
}

/// Wires go left to right only: a drag from the handle to a block in a lower column adds
/// nothing, one to a block in a higher column adds one wire.
#[test]
fn a_handle_drag_adds_a_wire_only_to_the_right() {
    let mut ui = start();
    select(&mut ui, DRIVE);
    let drag = |ui: &mut UiState, to: CanvasCell| {
        let from = handle(ui);
        down(ui, from);
        let mut commands = moved(ui, (from.0 + 20, from.1));
        let target = center(ui, to);
        commands.extend(moved(ui, target));
        commands.extend(up(ui, target));
        commands
    };
    assert_eq!(drag(&mut ui, at(1, 1)), Vec::new());
    assert_eq!(
        drag(&mut ui, at(5, 1)),
        vec![UiCommand::FreeGrid(FreeGridCommand::AddWire {
            from: block(DRIVE),
            to: block(CAB_B),
        })]
    );
}

/// A wire drag shows the whole canvas, so a block in any row or column is a target: from IR in
/// canvas row 3 to AMP A in row 0 and to EQ in column 10, which the 100 % view does not show.
/// The editor of IR fills the screen, so its handle shows after the editor closes.
#[test]
fn a_handle_drag_reaches_every_row_and_column() {
    for (target, to) in [(at(4, 0), AMP_A), (at(10, 1), EQ)] {
        let mut ui = start();
        select(&mut ui, IR);
        assert_eq!(ui.wire_source(), None);
        let mut s = ui.snapshot().clone();
        s.selected_block = None;
        ui.set_snapshot(s).unwrap();
        let from = handle(&ui);
        down(&mut ui, from);
        moved(&mut ui, (from.0 + 20, from.1));
        let target = center(&ui, target);
        moved(&mut ui, target);
        assert_eq!(
            up(&mut ui, target),
            vec![UiCommand::FreeGrid(FreeGridCommand::AddWire {
                from: block(IR),
                to: block(to),
            })]
        );
    }
}

/// A tap between two cables in reach selects the nearer one. Cables with no end in common have
/// their own vertical legs, also when a third cable shares an end with each of them.
#[test]
fn a_tap_selects_the_nearest_cable() {
    let mut s = fixture();
    // Two cables of different groups that turn in the gap before column 2: their vertical
    // legs run side by side from row 1 to row 2.
    let view = s.free_grid.as_mut().unwrap();
    view.io.clear();
    view.blocks
        .retain(|b| [slot(COMP), slot(DRIVE), slot(AMP_A), slot(AMP_B)].contains(&b.slot));
    for (position, cell) in [
        (COMP, at(0, 0)),
        (DRIVE, at(0, 1)),
        (AMP_A, at(2, 2)),
        (AMP_B, at(2, 3)),
    ] {
        let block = view
            .blocks
            .iter_mut()
            .find(|b| b.slot == slot(position))
            .unwrap();
        block.cell = cell;
    }
    view.wires = [(COMP, AMP_A), (COMP, AMP_B), (DRIVE, AMP_A)]
        .into_iter()
        .enumerate()
        .map(|(index, (from, to))| WireView {
            id: WireId::new(index).unwrap(),
            from: block(from),
            to: block(to),
            level: WIRE_UNITY,
            scene_mode: false,
        })
        .collect();
    let mut ui = UiState::new();
    ui.set_snapshot(s).unwrap();
    let geometry = ui.canvas_geometry();
    // The gap between columns 1 and 2, at the height of row 2's top.
    let gap = (geometry.slot(at(1, 2)).right() + geometry.slot(at(2, 2)).x) / 2;
    let y = geometry.slot(at(1, 2)).y + 10;
    for (dx, nearer) in [(-3, (COMP, AMP_A)), (3, (DRIVE, AMP_A))] {
        crate::tests::tap(&mut ui, gap + dx, y);
        let wire = ui.selected_wire().expect("a selected cable");
        assert_eq!(
            (wire.from, wire.to),
            (block(nearer.0), block(nearer.1)),
            "{dx}"
        );
    }
    // A release on another control, still in reach of a cable, selects nothing.
    let mut ui = start();
    let tile = ui.canvas_geometry().slot(at(5, 0));
    down(&mut ui, (tile.right() + 3, tile.center().1));
    up(&mut ui, (tile.right() - 3, tile.center().1));
    assert!(ui.selected_wire().is_none());
}

/// A block move that would make wires go right to left asks first: the drop sends nothing,
/// CANCEL sends nothing, and only MOVE sends the [`FreeGridCommand::MoveBlock`].
#[test]
fn a_move_that_removes_wires_sends_the_move_only_after_the_confirmation() {
    let drop_drive = |ui: &mut UiState| {
        let from = center(ui, at(2, 1));
        let to = center(ui, at(6, 3));
        let mut commands = down(ui, from);
        commands.extend(moved(ui, (from.0 + 30, from.1)));
        commands.extend(moved(ui, to));
        commands.extend(up(ui, to));
        commands
    };
    let mut ui = start();
    // DRIVE → AMP A, AMP B and SYNTH would go right to left.
    assert_eq!(drop_drive(&mut ui), Vec::new());
    let cancel = Control::Dialog(DialogButton::Cancel);
    assert_eq!(crate::tests::activate(&mut ui, cancel), Vec::new());
    assert!(!ui.overlay_open());
    assert_eq!(drop_drive(&mut ui), Vec::new());
    let confirm = Control::Dialog(DialogButton::Primary);
    assert_eq!(
        crate::tests::activate(&mut ui, confirm),
        vec![UiCommand::FreeGrid(FreeGridCommand::MoveBlock {
            position: slot(DRIVE),
            cell: at(6, 3),
        })]
    );
}

/// The ⋮ menu offers "New Free Grid preset" and "Convert to Free Grid" only when the device
/// sets `free_grid_menu` (dev builds).
#[test]
fn the_free_grid_menu_entries_show_only_when_the_device_offers_them() {
    let entries = [MenuAction::NewFreeGrid, MenuAction::ConvertToFreeGrid];
    let shown = |offered: bool| {
        let mut s = rich();
        s.free_grid_menu = offered;
        let mut ui = UiState::new();
        ui.set_snapshot(s).unwrap();
        crate::tests::activate(&mut ui, Control::OpenMainMenu);
        let regions = ui.hit_regions();
        entries.map(|entry| (regions.iter()).any(|region| region.control == Control::Menu(entry)))
    };
    assert_eq!(shown(false), [false, false]);
    assert_eq!(shown(true), [true, true]);
}

/// Add to Grid on a Free Grid preset: a tap on an empty canvas cell sends the cell
/// ([`FreeGridCommand::Place`]) with the add into the first empty slot; a tap on a block puts
/// the media in that block. The stock 4 × 8 cells do not show.
#[test]
fn add_to_grid_on_the_canvas_places_the_media_on_the_tapped_cell() {
    let media = GridMedia::Ir("Room".into());
    let start_mode = || {
        let mut s = fixture();
        s.add_to_grid = Some([[CellFit::Add; GRID_COLUMNS]; GRID_ROWS]);
        let mut ui = UiState::new();
        ui.set_snapshot(s).unwrap();
        ui.add_to_grid = Some(media.clone());
        let stock = (ui.hit_regions().into_iter())
            .any(|region| matches!(region.control, Control::AddToGrid(Some(_))));
        assert!(!stock, "no stock cells on the canvas");
        ui
    };
    let mut ui = start_mode();
    let (x, y) = center(&ui, at(3, 0));
    assert_eq!(
        crate::tests::tap(&mut ui, x, y),
        vec![
            UiCommand::FreeGrid(FreeGridCommand::Place {
                position: cell(0, 6),
                cell: at(3, 0),
            }),
            UiCommand::AddToGrid {
                position: cell(0, 6),
                media: media.clone(),
            },
        ]
    );
    // An I/O block takes no media; the mode stays.
    let mut ui = start_mode();
    let (x, y) = center(&ui, at(0, 1));
    assert_eq!(crate::tests::tap(&mut ui, x, y), Vec::new());
    assert!(ui.add_to_grid.is_some());
    let (x, y) = center(&ui, at(2, 1));
    assert_eq!(
        crate::tests::tap(&mut ui, x, y),
        vec![UiCommand::AddToGrid {
            position: slot(DRIVE),
            media: media.clone(),
        }]
    );
    // The margin beside the cells of Fit cancels.
    let mut ui = start_mode();
    ui.free_grid.fit = true;
    assert_eq!(
        crate::tests::tap(&mut ui, 10, 300),
        vec![UiCommand::CancelAddToGrid]
    );
}

/// The I/O blocks share the cells of the blocks, one for each lane input and output.
#[test]
fn validate_refuses_a_cell_or_a_lane_end_used_twice() {
    let check = |change: fn(&mut FreeGridView)| {
        let mut view = fixture().free_grid.unwrap();
        change(&mut view);
        view.validate()
    };
    assert_eq!(check(|_| {}), Ok(()));
    // IN 1 on the cell of COMP.
    assert_eq!(
        check(|v| v.io[0].cell = at(1, 1)),
        Err(UiError::DuplicateId)
    );
    assert_eq!(
        check(|v| v.io[1].end = WireEnd::Input(lane(0))),
        Err(UiError::DuplicateId)
    );
    assert_eq!(
        check(|v| v.io[0].end = block(COMP)),
        Err(UiError::InvalidGridPosition)
    );
}

/// A wire from an Input block goes only to a higher column than the Input block's, and a wire
/// to an Output block only from a lower one; an I/O block that is not on the canvas takes none.
#[test]
fn can_wire_uses_the_columns_of_the_io_blocks() {
    let mut view = fixture().free_grid.unwrap();
    let (input, output) = (WireEnd::Input(lane(1)), WireEnd::Output(lane(1)));
    // IN 2 in column 1, OUT 2 in column 9.
    assert!(!view.can_wire(input, block(COMP)));
    assert!(view.can_wire(input, block(DRIVE)));
    assert!(view.can_wire(block(DELAY), output));
    assert!(!view.can_wire(block(EQ), output));
    // A move of IN 1 past COMP removes the IN 1 → COMP wire.
    assert_eq!(view.moved_wires(WireEnd::Input(lane(0)), at(3, 3)), 1);
    view.io.retain(|io| io.end != output);
    assert!(!view.can_wire(block(DELAY), output));
}

/// A tap on an empty cell lists "Add device" and the I/O blocks that are not on the canvas,
/// also when the preset holds 32 blocks; a row adds that I/O block on the cell.
#[test]
fn a_tap_on_an_empty_cell_adds_an_io_block() {
    let mut s = fixture();
    for position in GridPosition::all() {
        s.grid[position.index()].label = "FULL".into();
    }
    let mut ui = UiState::new();
    ui.set_snapshot(s).unwrap();
    let (x, y) = center(&ui, at(3, 0));
    assert_eq!(crate::tests::tap(&mut ui, x, y), Vec::new());
    let rows = |ui: &UiState| {
        (ui.hit_regions().into_iter())
            .filter(|region| matches!(region.control, Control::Choose(_)))
            .count()
    };
    // Add device, Input 3, Input 4, Output 3, Output 4.
    assert_eq!(rows(&ui), 5);
    assert_eq!(
        crate::tests::activate(&mut ui, Control::Choose(3)),
        vec![UiCommand::FreeGrid(FreeGridCommand::AddIo {
            end: WireEnd::Output(lane(2)),
            cell: at(3, 0),
        })]
    );
    // Input 3 arrives during a press on "Add Input 3": its row is now "Add Input 4".
    crate::tests::tap(&mut ui, x, y);
    let row = (ui.hit_regions().into_iter())
        .find(|region| region.control == Control::Choose(1))
        .unwrap()
        .bounds
        .center();
    down(&mut ui, row);
    let mut s = ui.snapshot().clone();
    let view = s.free_grid.as_mut().unwrap();
    view.io.push(io(WireEnd::Input(lane(2)), at(0, 5)));
    ui.set_snapshot(s).unwrap();
    assert_eq!(up(&mut ui, row), Vec::new());
    // "Add device" in a full preset: the toast, no device list.
    assert_eq!(
        crate::tests::activate(&mut ui, Control::Choose(0)),
        Vec::new()
    );
    assert_eq!(ui.screen(), Screen::Grid);
    assert!(ui.toast.is_some());
}

/// An I/O block moves and goes as a block does: a drag to an empty cell moves it (after the
/// confirmation when wires would go right to left), a drag to the trash zone or "Remove block
/// from the grid" in its menu removes it.
#[test]
fn io_blocks_move_and_go_with_the_block_gestures() {
    let drag = |ui: &mut UiState, from: CanvasCell, to: (i32, i32)| {
        let from = center(ui, from);
        let mut commands = down(ui, from);
        commands.extend(moved(ui, (from.0 + 30, from.1)));
        commands.extend(moved(ui, to));
        commands.extend(up(ui, to));
        commands
    };
    let in2 = WireEnd::Input(lane(1));
    let mut ui = start();
    let to = center(&ui, at(0, 3));
    assert_eq!(
        drag(&mut ui, at(1, 3), to),
        vec![UiCommand::FreeGrid(FreeGridCommand::MoveIo {
            end: in2,
            cell: at(0, 3),
        })]
    );
    // Past IR: IN 2 → IR would go right to left.
    let to = center(&ui, at(3, 3));
    assert_eq!(drag(&mut ui, at(1, 3), to), Vec::new());
    assert_eq!(
        crate::tests::activate(&mut ui, Control::Dialog(DialogButton::Primary)),
        vec![UiCommand::FreeGrid(FreeGridCommand::MoveIo {
            end: in2,
            cell: at(3, 3),
        })]
    );
    let trash = crate::screens::grid::trash_zone().center();
    assert_eq!(
        drag(&mut ui, at(1, 3), trash),
        vec![UiCommand::FreeGrid(FreeGridCommand::RemoveIo { end: in2 })]
    );
    // A device notice that opens during the drag: the drop does nothing.
    for from in [at(1, 3), at(2, 1)] {
        let mut ui = start();
        let from = center(&ui, from);
        down(&mut ui, from);
        moved(&mut ui, (from.0 + 30, from.1));
        let mut s = ui.snapshot().clone();
        s.notice = Some(NoticeView {
            id: 1,
            title: "Notice".into(),
            body: "Body".into(),
            button: "OK",
        });
        ui.set_snapshot(s).unwrap();
        assert_eq!(up(&mut ui, trash), Vec::new());
    }
    // IN 1: a first tap selects it, a second opens its menu.
    let (x, y) = center(&ui, at(0, 1));
    crate::tests::tap(&mut ui, x, y);
    crate::tests::tap(&mut ui, x, y);
    assert_eq!(
        crate::tests::activate(&mut ui, Control::Menu(MenuAction::RemoveBlock)),
        vec![UiCommand::FreeGrid(FreeGridCommand::RemoveIo {
            end: WireEnd::Input(lane(0)),
        })]
    );
}
