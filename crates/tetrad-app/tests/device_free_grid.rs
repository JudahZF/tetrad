//! Free Grid presets on the device (plan 2026-11-19, phase 6) over the shared simulated
//! platform (`common`): the push order and the scene recall of the wire levels, a wire edit
//! with its undo, the save of field 7004, the owned last-preset record across a boot, and
//! the dev gate of the creation actions. All data is synthetic.

mod common;

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use common::{Log, Media, SETLIST, STOCK, Sim, light_preset};
use tetrad_app::device::actions::{Action, ActionError, reduce};
use tetrad_app::device::dsp::{self, Context};
use tetrad_app::device::free_grid::{self, GridEdit};
use tetrad_app::device::platform::{DspFile, Platform};
use tetrad_app::device::preset::{self, SaveRequest, SpecsCatalog, UndoPath};
use tetrad_app::device::{Current, Device, Effect, Event, PresetRef, State};
use tetrad_catalog::Specs;
use tetrad_dsp_host::session::Clock as _;
use tetrad_dsp_host::setup::DspWrite;
use tetrad_dsp_host::setup::drivers::preblock;
use tetrad_dsp_protocol::{DeploymentTarget, DspCore, ModuleSlot};
use tetrad_engine::graph::{Graph, Node as GridNode, WIRE_UNITY, WireId};
use tetrad_engine::{DeployError, Deployment, Placement, SceneIndex, Update};
use tetrad_hal::platform::{Platform as HalPlatform, Product};
use tetrad_library::sidecar::Creator;
use tetrad_library::stock::{StockLibrary, StockLimits};
use tetrad_loader::plan::Variant;
use tetrad_preset::graph::{BlockRecord, EndRecord, GridRecord, IoRecord, WireRecord};
use tetrad_preset::{Model, ParamValue, Preset, Slot as PresetSlot};
use tetrad_services::fake::MemFiles;
use tetrad_settings::free_grid::FILE as LAST_FREE_GRID;
use tetrad_storage::media::{MediaRoot, PresetKind, SETLIST_SLOTS, encode_slots};

/// The kind of a `.tfg` file: [`preset::prepare`] takes the owned compiler.
const FREE_GRID: PresetKind = PresetKind::FreeGrid;

/// Wire 2 (A → C) is in scene mode: 0 dB in scene 1, about −24 dB in scene 2.
const C_LEVELS: [f32; 8] = [WIRE_UNITY, 0.3, WIRE_UNITY, WIRE_UNITY, 1.0, 0.0, 0.5, 0.6];

/// Input 1 at cell (0, 0) feeds three Light blocks in row 1: A at (1, 0) splits to B (2, 0)
/// and C (2, 1), which mix into Output 1 at (8, 2), in the last column the 100 % view shows.
/// The split and the mix have router gains.
fn grid_preset(specs: &Specs) -> Preset {
    let catalog = SpecsCatalog(specs);
    let mut preset = Preset::new_default("4.1.0", &catalog).unwrap();
    for column in 0..3 {
        let block = Model::block(1, [ParamValue::Float(0.5), ParamValue::Float(0.0)]);
        (preset.insert_block(PresetSlot { row: 0, column }, block, &catalog)).unwrap();
    }
    let block = |column: u8, cell| BlockRecord {
        row: 0,
        column,
        cell,
        core: None,
    };
    let at = |column| EndRecord::Block { row: 0, column };
    let wire = |from, to, level: Vec<f32>| WireRecord {
        from,
        to,
        scene_mode: level.len() > 1,
        level,
    };
    let record = GridRecord {
        blocks: vec![block(0, [1, 0]), block(1, [2, 0]), block(2, [2, 1])],
        inputs: vec![IoRecord {
            lane: 0,
            cell: [0, 0],
        }],
        outputs: vec![IoRecord {
            lane: 0,
            cell: [8, 2],
        }],
        wires: vec![
            wire(EndRecord::Input { input: 0 }, at(0), vec![WIRE_UNITY]),
            wire(at(0), at(1), vec![WIRE_UNITY]),
            wire(at(0), at(2), C_LEVELS.to_vec()),
            wire(at(1), EndRecord::Output { output: 0 }, vec![WIRE_UNITY]),
            wire(at(2), EndRecord::Output { output: 0 }, vec![WIRE_UNITY]),
        ],
    };
    tetrad_preset::graph::write(&mut preset, &record).unwrap();
    preset
}

/// A booted simulated DSP with the grid preset deployed through `Dsp::apply`.
struct Rig {
    sim: Sim,
    dsp: dsp::Dsp<Sim>,
    specs: Specs,
    current: Current,
    log: Rc<RefCell<Log>>,
    _media: Media,
}

impl Rig {
    fn deploy() -> Self {
        Self::with(grid_preset(&STOCK.specs()))
    }

    fn with(preset: Preset) -> Self {
        let specs = STOCK.specs();
        let media = Media::new([("Grid", preset.clone())]);
        let log = Rc::new(RefCell::new(Log::default()));
        let mut sim = Sim::new(STOCK, &media, &log);
        let booted = dsp::boot(&mut sim, Variant::QuadCortex).unwrap();
        let repo = sim.dsp_file(DspFile::ModelRepo).unwrap();
        let report = sim.dsp_file(DspFile::ModuleReport).unwrap();
        preset::load_catalog(&repo, &report, booted.repo_key.as_ref().unwrap()).unwrap();
        let prepared =
            preset::prepare(preset, FREE_GRID, &specs, false, None, Default::default()).unwrap();
        assert!(prepared.deployment.graph().is_some());
        assert!(matches!(prepared.update, Update::Redeploy { .. }));
        let mut dsp = booted.dsp;
        let context = context(&specs, &prepared.deployment);
        let pending = dsp.apply(&mut sim, &prepared.update, &context).unwrap();
        assert!(pending.0.is_empty(), "{pending:?}");
        let current = Current {
            path: None,
            preset: prepared.preset,
            migration: prepared.migration,
            deployment: prepared.deployment,
        };
        Self {
            sim,
            dsp,
            specs,
            current,
            log,
            _media: media,
        }
    }

    /// Frames the DSP consumed since `mark`, after 1 ms for the sends without a wait.
    fn since(&self, mark: usize) -> Vec<Vec<u8>> {
        self.sim.clock.clone().sleep(Duration::from_millis(1));
        Self::frames(&self.log, mark)
    }

    /// The frames of `log` from `mark` on; run [`settle`] first.
    fn frames(log: &Rc<RefCell<Log>>, mark: usize) -> Vec<Vec<u8>> {
        log.borrow().requests[mark..]
            .iter()
            .map(|sent| sent.frame.clone())
            .collect()
    }
}

fn context<'a>(specs: &'a Specs, deployment: &'a Deployment) -> Context<'a> {
    let settings =
        tetrad_settings::device::Settings::defaults(tetrad_settings::device::Hardware::QuadCortex);
    Context {
        tuner_input: 0,
        ..Context::new(specs, deployment, &settings)
    }
}

fn word(frame: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(frame[at..at + 4].try_into().unwrap())
}

/// The `(slot, index, value bits)` records of the bulk parameter frames (`0x1d`) to `core`,
/// in send order.
fn bulk_records(frames: &[Vec<u8>], core: usize) -> Vec<(u32, u32, u32)> {
    (frames.iter())
        .filter(|frame| frame[0] == 0x1d && usize::from(frame[1]) == core)
        .flat_map(|frame| {
            frame[16..]
                .chunks_exact(12)
                .map(|record| (word(record, 0), word(record, 4), word(record, 8)))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The `(slot, index, value bits)` of the single parameter frames (`0x02`) to `core`, in send
/// order: a live edit.
fn parameter_writes(frames: &[Vec<u8>], core: usize) -> Vec<(u32, u32, u32)> {
    (frames.iter())
        .filter(|frame| frame[0] == 0x02 && usize::from(frame[1]) == core)
        .map(|frame| (u32::from(frame[2]), word(frame, 4), word(frame, 16)))
        .collect()
}

/// The record the sender writes for one wire gain at `level` (the stock Mixer level law,
/// `preblock::wire_gain`).
fn gain_record(at: Placement, index: u32, level: f32) -> (u32, u32, u32) {
    let target = DeploymentTarget {
        core: DspCore::try_from(at.core.index() as u8).unwrap(),
        slot: ModuleSlot::try_from(at.slot.index() as u32).unwrap(),
    };
    let DspWrite::Parameter { value_bits, .. } = preblock::wire_gain(target, index, level) else {
        panic!("a wire gain is a parameter write");
    };
    (at.slot.index() as u32, index, value_bits)
}

/// Spec phase 6: a Free Grid deployment pushes in the stock order (mute, run-list start,
/// then the bulk push), and on each core its wire gains go after the junction step and
/// before the first block value, as the stock splitter and mixer push (`0x583078`).
#[test]
fn a_free_grid_push_puts_the_wire_gains_before_the_blocks() {
    let rig = Rig::deploy();
    let frames = rig.since(0);
    let first = |predicate: &dyn Fn(&Vec<u8>) -> bool| frames.iter().position(predicate).unwrap();
    let mute = first(&|f| f[0] == 0x20 && word(f, 16) == 1);
    let start = first(&|f| f[0] == 0x1c);
    let push = first(&|f| f[0] == 0x1d);
    assert!(mute < start && start < push);
    let plan = rig.current.deployment.plan();
    assert!(
        !plan.wire_gains.is_empty(),
        "the split and the mix have gains"
    );
    let scene = rig.current.deployment.scene();
    let mut compared = 0;
    for gain in &plan.wire_gains {
        let core = gain.at.core.index();
        let records = bulk_records(&frames, core);
        let written = gain_record(gain.at, gain.index, gain.level.at(scene));
        let at = (records.iter().position(|record| *record == written))
            .unwrap_or_else(|| panic!("{gain:?} not pushed: {records:?}"));
        let blocks: Vec<u32> = (plan.blocks.values())
            .filter(|placed| placed.core.index() == core)
            .map(|placed| placed.slot.index() as u32)
            .collect();
        if let Some(block) = records.iter().position(|(slot, ..)| blocks.contains(slot)) {
            assert!(at < block, "{gain:?} after a block value: {records:?}");
            compared += 1;
        }
    }
    assert!(compared > 0, "a core with wire gains and blocks");
}

/// Block A, in a slot of row 1, is an Adaptive Gate that Input 2 feeds: its Follow Input is the
/// port of lane 2. Lane 2 is soloed but has no Output block: Output 1 keeps its volume.
#[test]
fn follow_input_uses_the_wires_and_a_solo_without_an_output_is_ignored() {
    let specs = STOCK.specs();
    let catalog = SpecsCatalog(&specs);
    let mut preset = grid_preset(&specs);
    let slot = PresetSlot { row: 0, column: 0 };
    preset.remove_block(slot, &catalog).unwrap();
    // SOURCE step 1 of 14: no block is to the left.
    let gate = Model::block(16007, [0.5, 1.0 / 13.0, 0.0].map(ParamValue::Float));
    preset.insert_block(slot, gate, &catalog).unwrap();
    let mut record = tetrad_preset::graph::read(&preset).unwrap().unwrap();
    record.inputs[0].lane = 1;
    record.wires[0].from = EndRecord::Input { input: 1 };
    tetrad_preset::graph::write(&mut preset, &record).unwrap();
    preset.chains[1].in_portid = Some(tetrad_engine::InputPort::Return1 as u32);
    let solo = preset.chains[1].output_control[0].param_mut(3).unwrap();
    solo.set_value(0, ParamValue::Float(1.0)).unwrap();
    let rig = Rig::with(preset);
    let frames = rig.since(0);
    let plan = rig.current.deployment.plan();
    let sink = plan.sidechains[0].router.unwrap();
    let at = [0x03, sink.core.index() as u8, sink.slot.index() as u8];
    let routed = (frames.iter()).any(|f| f[..3] == at && (word(f, 4), word(f, 16)) == (1, 4));
    assert!(routed, "router channel 4: Return 1");
    let output = plan.routers.lane_output[0].unwrap();
    let volume = (bulk_records(&frames, output.core.index()).into_iter())
        .rfind(|&(slot, index, _)| slot == output.slot.index() as u32 && matches!(index, 3 | 5))
        .unwrap();
    assert!(f32::from_bits(volume.2) > 0.0);
}

/// Spec section 02: a scene change writes the wire levels of the new scene to the router
/// gains, as stock writes the Splitter and Mixer levels (`0x527248`).
#[test]
fn a_scene_change_writes_the_wire_levels_of_the_new_scene() {
    let mut rig = Rig::deploy();
    let scene = SceneIndex::new(1).unwrap();
    let mark = rig.log.borrow().requests.len();
    let _ = rig.current.deployment.select_scene(scene);
    let context = context(&rig.specs, &rig.current.deployment);
    rig.dsp.recall_scene(&context, None).unwrap();
    let frames = rig.since(mark);
    let plan = rig.current.deployment.plan();
    let mut differs = false;
    for gain in &plan.wire_gains {
        let records = bulk_records(&frames, gain.at.core.index());
        let written = gain_record(gain.at, gain.index, gain.level.at(scene));
        assert!(
            records.contains(&written),
            "{gain:?} not written: {records:?}"
        );
        differs |= gain.level.at(scene) != gain.level.at(SceneIndex::new(0).unwrap());
    }
    assert!(differs, "scene 2 has a level of its own");
}

/// A [`State`] with the grid preset loaded and no DSP.
fn grid_state() -> State {
    state_with(grid_preset(&STOCK.specs()), &[])
}

/// A [`State`] with `preset` loaded, the blocks of the `locked` models dormant, and no DSP.
fn state_with(preset: Preset, locked: &[u32]) -> State {
    let specs = STOCK.specs();
    let dormant = locked
        .iter()
        .map(|&id| tetrad_engine::ModelId(id))
        .collect();
    let prepared = preset::prepare(preset, FREE_GRID, &specs, false, None, dormant).unwrap();
    let settings = tetrad_settings::device::DeviceSettings::load(
        &NoFiles,
        tetrad_settings::device::Hardware::QuadCortex,
    )
    .unwrap()
    .0;
    let mut state = State::new(Product::QuadCortex, HalPlatform::QcOriginal, settings);
    state.specs = Some(specs);
    *state.current.get_mut() = Some(Current {
        path: None,
        preset: prepared.preset,
        migration: prepared.migration,
        deployment: prepared.deployment,
    });
    state
}

struct NoFiles;

impl tetrad_settings::SettingsStorage for NoFiles {
    fn read(&self, _: tetrad_settings::SettingsFileId) -> std::io::Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn write(&mut self, _: tetrad_settings::SettingsFileId, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn remove(&mut self, _: tetrad_settings::SettingsFileId) -> std::io::Result<()> {
        Ok(())
    }
}

/// Commits the layout change of `effects` as the device does after a good deploy: the frame
/// of an edit, or the history step of an undo.
fn commit(state: &mut State, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::DeployLayout(mut change) => {
                let frame = change.take_undo();
                change.commit(state.current.get_mut().as_mut().unwrap());
                if let Some(frame) = frame {
                    state.history.commit(frame);
                }
            }
            Effect::RestoreLayout { change, redo } => {
                state.history.step(state.current.as_ref().unwrap(), redo);
                change.commit(state.current.get_mut().as_mut().unwrap());
            }
            _ => {}
        }
    }
}

fn graph(state: &State) -> Graph {
    state
        .current
        .as_ref()
        .unwrap()
        .deployment
        .graph()
        .unwrap()
        .clone()
}

/// Spec section 06: a wire edit is one undo frame, as a structural edit, and its undo gives
/// back the graph, the stored field and the plan with its wire gains.
#[test]
fn undo_of_a_wire_edit_restores_the_graph_and_the_deployment() {
    let mut state = grid_state();
    let (graph_before, plan_before, preset_before) = {
        let current = state.current.as_ref().unwrap();
        let deployment = &current.deployment;
        (
            graph(&state),
            deployment.plan().clone(),
            current.preset.clone(),
        )
    };
    let wire = WireId::new(2).unwrap();
    let edit = Action::FreeGrid(GridEdit::SetWireLevel { wire, level: 0.2 });
    let effects = reduce(
        Action::Undoable(UndoPath::Direct, Box::new(edit)),
        &mut state,
    )
    .unwrap();
    commit(&mut state, effects);
    assert_eq!(state.history.depths(), (1, 0));
    let scene = state.current.as_ref().unwrap().deployment.scene();
    assert_eq!(graph(&state).wire(wire).unwrap().level.at(scene), 0.2);
    let stored = tetrad_preset::graph::read(&state.current.as_ref().unwrap().preset).unwrap();
    assert_eq!(stored.unwrap().wires[2].level[scene.index()], 0.2);

    let effects = reduce(Action::Undo, &mut state).unwrap();
    commit(&mut state, effects);
    let current = state.current.as_ref().unwrap();
    assert_eq!(graph(&state).wires, graph_before.wires);
    assert_eq!(current.deployment.plan(), &plan_before);
    assert_eq!(current.preset, preset_before);
    assert!(state.history.can_redo());
}

/// A sidechain SOURCE that must run before its block loads the blocks again: the edit changes
/// the preset and adds its undo frame only when the deploy is good. A pedal does not control it.
#[test]
fn a_source_that_needs_a_redeploy_changes_nothing_before_the_deploy() {
    let specs = STOCK.specs();
    let catalog = SpecsCatalog(&specs);
    let mut preset = grid_preset(&specs);
    // B is a gate in column 3, over A (column 1) and C (column 2); C runs after B.
    let slot = PresetSlot { row: 0, column: 1 };
    preset.remove_block(slot, &catalog).unwrap();
    let mut gate = Model::block(16007, [0.5, 0.0, 0.0].map(ParamValue::Float));
    gate.params[1].set_expression(1, 0.0, 1.0).unwrap();
    preset.insert_block(slot, gate, &catalog).unwrap();
    let mut record = tetrad_preset::graph::read(&preset).unwrap().unwrap();
    record.blocks[1].cell = [3, 0];
    tetrad_preset::graph::write(&mut preset, &record).unwrap();
    let mut state = state_with(preset, &[]);
    let site = tetrad_engine::Site::Slot(engine_slot(0, 1));
    let source = |state: &State| {
        let current = state.current.as_ref().unwrap();
        let stored = preset::stored_parameter(&current.preset, site, 1, 0);
        let plan = current.deployment.plan().sidechains[0].scenes[0].source;
        (stored, plan)
    };
    let before = source(&state);
    state.pedals[0].plugged = true;
    let sweep = tetrad_app::device::features::expression_event(
        &mut state,
        tetrad_hal::node::Pedal::One,
        1.0,
        false,
        Duration::ZERO,
    );
    assert!(!sweep.iter().any(|e| matches!(e, Effect::Deploy(_))));
    assert!(state.expression.values.is_empty());

    let edit = Action::SetParameter {
        site,
        index: 1,
        value: 1.0,
    };
    let edit = Action::Undoable(UndoPath::View, Box::new(edit));
    let effects = reduce(edit, &mut state).unwrap();
    assert_eq!((source(&state), state.history.depths()), (before, (0, 0)));
    commit(&mut state, effects);
    let block = tetrad_engine::SidechainSource::Block(engine_slot(0, 2));
    assert_eq!(source(&state), (Some(1.0), block));
    assert_eq!(state.history.depths(), (1, 0));
}

/// Spec section 07: an edit that a rule refuses (a wire right to left) is a typed error and
/// changes neither the preset nor the deployment.
#[test]
fn a_refused_grid_edit_changes_nothing() {
    let mut state = grid_state();
    let before = (
        state.current.as_ref().unwrap().preset.clone(),
        graph(&state),
    );
    let back = Action::FreeGrid(GridEdit::AddWire {
        from: GridNode::Block(tetrad_engine::Slot {
            row: tetrad_engine::Row::new(0).unwrap(),
            column: tetrad_engine::Column::new(1).unwrap(),
        }),
        to: GridNode::Block(tetrad_engine::Slot {
            row: tetrad_engine::Row::new(0).unwrap(),
            column: tetrad_engine::Column::new(0).unwrap(),
        }),
    });
    let refused = reduce(back, &mut state).unwrap_err();
    assert!(
        matches!(
            refused,
            ActionError::Deploy(DeployError::Graph(
                tetrad_engine::graph::GraphError::RightToLeft { .. }
            ))
        ),
        "{refused:?}"
    );
    let row_edit = Action::EditLayout(tetrad_app::device::actions::LayoutEdit::Remove(
        tetrad_engine::Slot {
            row: tetrad_engine::Row::new(0).unwrap(),
            column: tetrad_engine::Column::new(0).unwrap(),
        },
    ));
    assert!(matches!(
        reduce(row_edit, &mut state),
        Err(ActionError::FreeGrid(free_grid::FreeGridError::RowEdit(_)))
    ));
    // One Input and one Output block for each lane, on a free cell of the canvas.
    let lane = |index| tetrad_engine::Row::new(index).unwrap();
    let at = |column, row| tetrad_engine::graph::Cell::new(column, row).unwrap();
    for (edit, message) in [
        (
            GridEdit::AddIo {
                node: GridNode::Input(lane(0)),
                cell: at(5, 5),
            },
            "Input 1 is on the canvas already.",
        ),
        (
            GridEdit::AddIo {
                node: GridNode::Output(lane(1)),
                cell: at(1, 0),
            },
            "That cell has a block. Select an empty cell.",
        ),
        (
            GridEdit::RemoveNode(GridNode::Input(lane(2))),
            "Input 3 is not on the canvas. Add it from the menu of an empty cell first.",
        ),
    ] {
        let refused = reduce(Action::FreeGrid(edit), &mut state).unwrap_err();
        assert_eq!(refused.to_string(), message);
    }
    assert_eq!(state.current.as_ref().unwrap().preset, before.0);
    assert_eq!(graph(&state), before.1);
}

/// Writes `preset` as `<name>.tfg` in slot `slot` of the [`Media`] setlist, listed by the
/// owned `tetrad-setlist`.
fn put_free_grid(media: &Media, slot: usize, name: &str, preset: &Preset) -> String {
    let directory = media.0.join("Presets/My Presets");
    fs::write(directory.join(format!("{name}.tfg")), preset.to_bytes()).unwrap();
    let path = format!("{SETLIST}/{name}.tfg");
    let mut slots = vec![None; SETLIST_SLOTS];
    slots[slot] = Some(path.clone());
    let lines = encode_slots(PresetKind::FreeGrid, &slots).unwrap();
    fs::write(directory.join(PresetKind::FreeGrid.slot_file()), lines).unwrap();
    path
}

/// Every library file that stock owns names no `.tfg` file (spec section 04): all files of
/// the media root but the owned `.tfg`, `.tfj` and `tetrad-setlist` files.
fn assert_stock_files_hide(root: &Path) {
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let owned = name.ends_with(".tfg")
                || name.ends_with(".tfj")
                || name == PresetKind::FreeGrid.slot_file();
            let bytes = fs::read(&path).unwrap();
            let names = bytes.windows(4).any(|window| window == b".tfg");
            assert!(owned || !names, "{} names a .tfg file", path.display());
        }
    }
}

/// Spec sections 04 and 07: a load, a wire edit, an Output block move and a save keep the
/// graph and the I/O cells through the next load; a save without a change keeps the bytes of field 7004; no stock file names the
/// `.tfg` file.
#[test]
fn a_saved_wire_edit_loads_again_and_an_unchanged_save_keeps_the_field() {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let path = put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let mut library = StockLibrary::open(MediaRoot::new(&media.0), StockLimits::default()).unwrap();
    let load = |library: &StockLibrary| {
        let found = preset::last_preset_path(library, None, 1).unwrap();
        assert_eq!(found.as_deref(), Some(path.as_str()));
        let read = preset::read(library, found.as_deref(), &specs).unwrap();
        let prepared =
            preset::prepare(read, FREE_GRID, &specs, false, None, Default::default()).unwrap();
        Current {
            path: found,
            preset: prepared.preset,
            migration: prepared.migration,
            deployment: prepared.deployment,
        }
    };
    let mut current = load(&library);
    let wire = WireId::new(2).unwrap();
    let change = free_grid::prepare(
        &current,
        &specs,
        GridEdit::SetWireLevel { wire, level: 0.4 },
    )
    .unwrap();
    change.commit(&mut current);
    let output = GridNode::Output(tetrad_engine::Row::new(0).unwrap());
    let cell = tetrad_engine::graph::Cell::new(10, 3).unwrap();
    let change =
        free_grid::prepare(&current, &specs, GridEdit::MoveNode { node: output, cell }).unwrap();
    change.commit(&mut current);
    let edited = current.deployment.graph().unwrap().clone();
    let slot = PresetRef {
        setlist: None,
        index: 1,
    };
    let request = SaveRequest {
        slot: &slot,
        name: "Grid",
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(1_760_000_000),
        account_name: "",
        account_id: "",
        creator: Creator::Quad,
    };
    let saved = preset::save(&mut library, &mut current, &specs, &request).unwrap();
    assert_eq!(saved.path, path, "the save stays in the .tfg file");
    let field = |library: &StockLibrary| {
        let stored = library.load(&path).unwrap();
        let preset = Preset::try_from(&stored.document).unwrap();
        (preset.unknown)
            .bytes_field(tetrad_preset::graph::TETRAD_GRID_FIELD)
            .unwrap()
            .to_vec()
    };
    let first = field(&library);

    let mut reloaded = load(&library);
    let graph = reloaded.deployment.graph().unwrap();
    assert_eq!(graph.wires, edited.wires);
    assert_eq!(
        (graph.inputs, graph.outputs),
        (edited.inputs, edited.outputs)
    );
    assert_eq!(graph.cell(output), Some(cell));
    assert_eq!(
        graph.blocks.keys().collect::<Vec<_>>(),
        edited.blocks.keys().collect::<Vec<_>>()
    );
    assert!(
        graph.blocks.values().all(|block| block.core.is_some()),
        "the save stores the cores"
    );
    preset::save(&mut library, &mut reloaded, &specs, &request).unwrap();
    assert_eq!(
        field(&library),
        first,
        "an unchanged save keeps the field bytes"
    );
    assert_stock_files_hide(&media.0);
}

/// Runs one pass with `event` queued, then idles one pass.
fn drive(device: &mut Device<Sim>, event: Event) {
    device.push(event);
    assert!(device.step().is_none());
    assert!(device.step().is_none());
}

/// Spec section 04: a Free Grid load leaves the stock `LastPreset` on the last stock preset
/// and names the `.tfg` file in the owned record; the next boot loads it again. A record whose
/// slot no longer names its file falls back to `LastPreset`.
#[test]
fn a_boot_loads_the_last_free_grid_preset_and_last_preset_stays_stock() {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let path = put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let files = MemFiles::default();
    let (mut device, _, media) = common::boot_with_files(media, files.clone());
    let last = device.state().settings.settings().last_preset.clone();
    let loaded = |device: &Device<Sim>| device.state().current.as_ref().unwrap().path.clone();
    assert_eq!(loaded(&device).unwrap(), format!("{SETLIST}/Light.pb"));
    drive(
        &mut device,
        Event::Action(Action::LoadPreset {
            target: PresetRef {
                setlist: None,
                index: 1,
            },
            reload: false,
        }),
    );
    assert_eq!(loaded(&device), Some(path.clone()));
    assert!(free_grid::view(device.state()).is_some());
    assert_eq!(device.state().settings.settings().last_preset, last);
    assert_eq!(device.state().selected_slot().index, Some(1));
    let record = String::from_utf8(files.get(LAST_FREE_GRID).unwrap()).unwrap();
    assert!(record.contains(&path), "{record}");
    drop(device);

    let (device, _, media) = common::boot_with_files(media, files.clone());
    assert_eq!(loaded(&device), Some(path.clone()));
    assert_eq!(device.state().settings.settings().last_preset, last);
    drop(device);

    // Stock CorOS saved into the slot it saw as empty: the boot moves the Free Grid preset to
    // the first free slot with a message, and (review E) the record follows the file, so the
    // moved Free Grid preset still plays from its new slot.
    let directory = media.0.join("Presets/My Presets");
    fs::write(
        directory.join("Taken.pb"),
        light_preset(&specs, 3).to_bytes(),
    )
    .unwrap();
    let mut slots = vec![None; SETLIST_SLOTS];
    slots[0] = Some(format!("{SETLIST}/Light.pb"));
    slots[1] = Some(format!("{SETLIST}/Taken.pb"));
    fs::write(
        directory.join("setlist"),
        encode_slots(PresetKind::Stock, &slots).unwrap(),
    )
    .unwrap();
    let (device, _, media) = common::boot_with_files(media, files.clone());
    assert_eq!(loaded(&device), Some(path.clone()));
    assert_eq!(device.state().selected_slot().index, Some(2));
    assert_eq!(device.state().settings.settings().last_preset, last);
    let displaced: Vec<_> = device.state().free_grid.displaced().cloned().collect();
    assert_eq!(
        displaced,
        [tetrad_library::stock::Displaced::Moved {
            path: path.clone(),
            from: 1,
            to: 2
        }]
    );
    assert_stock_files_hide(&media.0);
    drop(device);

    // Review E: the Free Grid preset fails to load at boot (its field is gone): the stock
    // `LastPreset` plays, and the record stays for the next boot.
    let record = files.get(LAST_FREE_GRID).unwrap();
    let directory = media.0.join("Presets/My Presets");
    fs::write(
        directory.join("Grid.tfg"),
        light_preset(&specs, 2).to_bytes(),
    )
    .unwrap();
    let (mut device, _, media) = common::boot_with_files(media, files.clone());
    assert_eq!(loaded(&device).unwrap(), format!("{SETLIST}/Light.pb"));
    // Also after a move of another preset.
    let taken = |from, to| {
        Event::Action(Action::Directory(tetrad_ui::DirectoryRequest::MovePreset {
            setlist: "My Presets".into(),
            from,
            to,
            overwrite: false,
        }))
    };
    drive(&mut device, taken(1, 5));
    drive(&mut device, taken(5, 1));
    assert_eq!(
        files.get(LAST_FREE_GRID).unwrap(),
        record,
        "the record stays"
    );
    drop(device);

    // The same preset in the `LastPreset` slot (a swap), and no record: that slot loads as empty.
    slots[0] = None;
    fs::write(
        media.0.join("Presets/My Presets/setlist"),
        encode_slots(PresetKind::Stock, &slots).unwrap(),
    )
    .unwrap();
    put_free_grid(&media, 0, "Grid", &light_preset(&specs, 2));
    let (device, _, _media) = common::boot_with_files(media, MemFiles::default());
    assert_eq!(loaded(&device), None);
}

/// The answer to the DSP error dialog keeps the faulting preset out of the next boot, also a
/// Free Grid preset. After CANCEL it plays on, and its save stays in its own file.
#[test]
fn a_dsp_error_answer_clears_the_free_grid_record() {
    use tetrad_app::device::actions::DspErrorChoice;
    use tetrad_dsp_host::responses::{CrashCause, Event as DspEvent};
    use tetrad_dsp_protocol::CoreId;
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let path = put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let files = MemFiles::default();
    let (mut device, _, media) = common::boot_with_files(media, files.clone());
    let target = PresetRef {
        setlist: None,
        index: 1,
    };
    let reload = false;
    drive(
        &mut device,
        Event::Action(Action::LoadPreset { target, reload }),
    );
    let recorded = || {
        let record = files.get(LAST_FREE_GRID).unwrap();
        String::from_utf8(record).unwrap().contains(&path)
    };
    assert!(recorded());
    let core = CoreId::Dsp(DspCore::Core2);
    let crash = DspEvent::Crash(CrashCause::SendTimeouts { core });
    drive(&mut device, Event::Dsp(core, crash));
    let cancel = Action::DspErrorDialog(DspErrorChoice::Cancel);
    drive(&mut device, Event::Action(cancel));
    // A move of another preset does not record it again.
    let other = Action::Directory(tetrad_ui::DirectoryRequest::MovePreset {
        setlist: "My Presets".into(),
        from: 0,
        to: 5,
        overwrite: false,
    });
    drive(&mut device, Event::Action(other));
    assert!(!recorded());
    assert!(free_grid::view(device.state()).is_some());
    assert!(!device.bridges().ui.view().snapshot().preset_read_only);
    drop(device);
    let (device, _, _media) = common::boot_with_files(media, files.clone());
    assert!(free_grid::view(device.state()).is_none());
}

/// The record follows its file through both renames and a move, so the next boot finds the
/// preset.
#[test]
fn the_free_grid_record_follows_a_rename_and_a_move() {
    use tetrad_ui::{MenuAction, PresetMetadataControl};
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let files = MemFiles::default();
    let (mut device, _, _media) = common::boot_with_files(media, files.clone());
    let now = SystemTime::UNIX_EPOCH;
    device.platform().wall_clock.set(Some(now));
    let target = PresetRef {
        setlist: None,
        index: 1,
    };
    let reload = false;
    drive(
        &mut device,
        Event::Action(Action::LoadPreset { target, reload }),
    );
    let names = |name: &str| {
        let record = String::from_utf8(files.get(LAST_FREE_GRID).unwrap()).unwrap();
        record.contains(&format!("{SETLIST}/{name}.tfg"))
    };
    assert!(names("Grid"));
    let view = |event| Event::UiInput(UiInput::View(event));
    for event in [
        InputEvent::Activate(Control::OpenMainMenu),
        InputEvent::Activate(Control::Menu(MenuAction::EditDetails)),
        InputEvent::TextChanged("Edited".into()),
        InputEvent::Activate(Control::PresetMetadata(PresetMetadataControl::Open)),
        InputEvent::Activate(Control::PresetMetadata(PresetMetadataControl::Save)),
    ] {
        drive(&mut device, view(event));
    }
    assert!(names("Edited"));
    let rename = Action::RenamePreset {
        setlist: "My Presets".into(),
        slot: 1,
        name: "Listed".into(),
    };
    drive(&mut device, Event::Action(rename));
    assert!(names("Listed"));

    let moved = Action::CopyPresetTo {
        from: "My Presets".into(),
        slot: 1,
        to: "Gig".into(),
        to_slot: Some(3),
        remove: true,
    };
    let step = |redo| Action::StepLibraryFrame { redo };
    let gig = Action::CreateSetlist("Gig".into());
    drive(&mut device, Event::Action(gig));
    for (action, setlist, slot) in [
        (moved, "Gig", 3),
        (step(false), "My Presets", 1),
        (step(true), "Gig", 3),
    ] {
        drive(&mut device, Event::Action(action));
        let record = String::from_utf8(files.get(LAST_FREE_GRID).unwrap()).unwrap();
        assert!(record.contains(&format!("/{setlist}/Listed")), "{record}");
        assert_eq!(device.state().selected_slot().index, Some(slot));
    }
}

/// A paste with one pair that the slot rules of Free Grid presets refuse writes nothing. A move
/// may use a slot that an earlier pair empties.
#[test]
fn a_paste_checks_the_free_grid_slots_before_it_writes() {
    let (mut device, _, media, _) = grid_device();
    let setlist = || "My Presets".to_owned();
    let name = |slot, name: &str| Action::RenamePreset {
        setlist: setlist(),
        slot,
        name: name.into(),
    };
    // An empty slot is loaded: no pair touches the loaded preset.
    let load = Action::LoadPreset {
        target: PresetRef {
            setlist: None,
            index: 9,
        },
        reload: false,
    };
    for action in [name(0, "One"), name(1, "Two"), load] {
        drive(&mut device, Event::Action(action));
    }
    let mut paste = |pairs: [(usize, usize); 2], remove| {
        let (from, to, pairs) = (setlist(), setlist(), pairs.into());
        let paste = Action::PastePresets {
            from,
            to,
            pairs,
            remove,
        };
        drive(&mut device, Event::Action(paste));
        let library = &device.state().library.as_ref().unwrap().presets;
        let slots = library.merged_slots("My Presets").unwrap();
        (slots.iter().enumerate())
            .filter_map(|(slot, held)| Some((slot, held.as_ref()?.kind())))
            .collect::<Vec<_>>()
    };
    let stock = PresetKind::Stock;
    // The Free Grid preset onto the stock preset.
    assert_eq!(paste([(0, 5), (1, 0)], false), [(0, stock), (1, FREE_GRID)]);
    assert_eq!(paste([(0, 5), (1, 0)], true), [(0, FREE_GRID), (5, stock)]);
    // The stock preset onto the Free Grid preset.
    assert_eq!(paste([(0, 7), (5, 0)], false), [(0, FREE_GRID), (5, stock)]);

    // A setlist with a damaged `tetrad-setlist` takes no pair, also not the stock one.
    drive(
        &mut device,
        Event::Action(Action::CreateSetlist("Gig".into())),
    );
    fs::write(media.0.join("Presets/Gig/tetrad-setlist"), "damaged").unwrap();
    let paste = Action::PastePresets {
        from: setlist(),
        to: "Gig".into(),
        pairs: vec![(5, 0), (0, 1)],
        remove: false,
    };
    drive(&mut device, Event::Action(paste));
    let library = &device.state().library.as_ref().unwrap().presets;
    let slots = library.merged_slots("Gig").unwrap();
    assert!(slots.iter().all(Option::is_none));
}

/// A deleted setlist that holds the loaded Free Grid preset, while `LastPreset` names another
/// one: the selection goes back to `LastPreset`, which stays.
#[test]
fn a_deleted_setlist_drops_its_free_grid_selection() {
    let (mut device, _, _media, _) = grid_device();
    let last = device.state().settings.settings().last_preset.clone();
    let copy = Action::CopyPresetTo {
        from: "My Presets".into(),
        slot: 1,
        to: "Gig".into(),
        to_slot: Some(3),
        remove: false,
    };
    let load = Action::LoadPreset {
        target: PresetRef {
            setlist: Some("Gig".into()),
            index: 3,
        },
        reload: false,
    };
    let delete =
        Action::Directory(tetrad_ui::DirectoryRequest::DeleteSetlist { name: "Gig".into() });
    // A copy needs a stored name.
    let rename = Action::RenamePreset {
        setlist: "My Presets".into(),
        slot: 1,
        name: "Named".into(),
    };
    for action in [rename, Action::CreateSetlist("Gig".into()), copy, load] {
        drive(&mut device, Event::Action(action));
    }
    assert!(free_grid::view(device.state()).is_some());
    assert_eq!(device.state().selected_slot().index, Some(3));
    drive(&mut device, Event::Action(delete));
    let state = device.state();
    assert_eq!(state.settings.settings().last_preset, last);
    assert_eq!(state.selected_slot().setlist, last.setlist);
    assert_eq!(state.selected_slot().index, Some(0));

    // The deleted preset plays on. After a load, UNDO gives it back as a Free Grid preset, and
    // REDO the stock preset.
    let playing = graph(device.state());
    let light = Action::LoadPreset {
        target: PresetRef {
            setlist: None,
            index: 0,
        },
        reload: true,
    };
    for (action, grid) in [
        (light, false),
        (Action::Undo, true),
        (Action::Redo, false),
        (Action::Undo, true),
    ] {
        drive(&mut device, Event::Action(action));
        let current = device.state().current.as_ref().unwrap();
        assert_eq!(current.path.is_none(), grid);
        assert_eq!(current.deployment.graph().is_some(), grid);
    }
    assert_eq!(graph(device.state()).wires, playing.wires);
}

/// UNDO never puts a stock preset under a `.tfg` path: its next save would destroy the file. The
/// stock preset plays, the Free Grid preset of another slot goes, and a MIDI program change (no
/// undo frame) selects that empty slot. UNDO then loads the Free Grid preset as its file has it.
#[test]
fn undo_of_a_delete_keeps_a_free_grid_file_a_free_grid_preset() {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let files = MemFiles::default();
    let (mut device, _log, _media) = common::boot_with_files(media, files.clone());
    let target = |index| PresetRef {
        setlist: None,
        index,
    };
    let load = Action::LoadPreset {
        target: target(0),
        reload: false,
    };
    let delete = Action::DeletePreset {
        setlist: "My Presets".into(),
        slot: 1,
    };
    let change = Action::ProgramChange {
        target: target(1),
        reload: false,
    };
    // A delete keeps an undo frame only for a preset with a stored name.
    let name = Action::RenamePreset {
        setlist: "My Presets".into(),
        slot: 1,
        name: "Named".into(),
    };
    for action in [load, name, delete, change, Action::Undo] {
        drive(&mut device, Event::Action(action));
    }
    let current = device.state().current.as_ref().unwrap();
    let path = current.path.as_deref().unwrap();
    assert_eq!(PresetKind::of(path), Some(FREE_GRID), "{path}");
    assert!(current.deployment.graph().is_some());
    // The next boot loads it again.
    let record = files.get(LAST_FREE_GRID).unwrap();
    assert!(String::from_utf8(record).unwrap().contains("/Named.tfg"));
}

/// OVERWRITE never replaces a Free Grid preset: the save is refused with the user text.
#[test]
fn a_stock_save_as_onto_a_free_grid_preset_is_refused() {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let path = put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let mut library = StockLibrary::open(MediaRoot::new(&media.0), StockLimits::default()).unwrap();
    let light = light_preset(&specs, 2);
    let stock = PresetKind::Stock;
    let prepared = preset::prepare(light, stock, &specs, false, None, Default::default()).unwrap();
    let mut current = Current {
        path: None,
        preset: prepared.preset,
        migration: prepared.migration,
        deployment: prepared.deployment,
    };
    let request = SaveRequest {
        slot: &PresetRef {
            setlist: None,
            index: 0,
        },
        name: "Copy",
        now: SystemTime::UNIX_EPOCH,
        account_name: "",
        account_id: "",
        creator: Creator::Quad,
    };
    let refused = preset::save_as(&mut library, &mut current, &specs, &request, None, Some(1));
    assert!(matches!(
        refused,
        Err(preset::PresetError::FreeGridEdit(
            free_grid::FreeGridError::SlotHeld
        ))
    ));
    let held = preset::last_preset_path(&library, None, 1).unwrap();
    assert_eq!(held, Some(path));
}

/// Spec decision 6 (release): without `--features dev` a build cannot make a Free Grid preset.
#[cfg(not(feature = "dev"))]
#[test]
fn a_stable_build_refuses_to_make_a_free_grid_preset() {
    let mut state = grid_state();
    for action in [
        Action::NewFreeGrid {
            setlist: None,
            name: "New".into(),
        },
        Action::ConvertToFreeGrid {
            setlist: None,
            name: "Converted".into(),
        },
    ] {
        assert!(matches!(
            reduce(action, &mut state),
            Err(ActionError::Unsupported(_))
        ));
    }
}

/// Spec phase 7 (`--features dev`): "Convert to Free Grid" stores a new `.tfg` preset that
/// keeps the blocks and loads; the stock preset stays, and no stock file names the new one.
#[cfg(feature = "dev")]
#[test]
fn a_dev_build_converts_a_stock_preset_into_a_new_free_grid_preset() {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let (mut device, _, media) = common::boot(media);
    device
        .platform()
        .wall_clock
        .set(Some(SystemTime::UNIX_EPOCH));
    let stock = fs::read(media.0.join("Presets/My Presets/Light.pb")).unwrap();
    drive(
        &mut device,
        Event::Action(Action::ConvertToFreeGrid {
            setlist: None,
            name: "Light Grid".into(),
        }),
    );
    let state = device.state();
    let current = state.current.as_ref().unwrap();
    assert_eq!(
        current.path.as_deref(),
        Some(&*format!("{SETLIST}/Light Grid.tfg"))
    );
    let view = free_grid::view(state).unwrap();
    assert_eq!(view.blocks.len(), 1);
    assert!(view.blocks.iter().all(|block| block.deployed));
    assert_eq!(
        fs::read(media.0.join("Presets/My Presets/Light.pb")).unwrap(),
        stock
    );
    // "New Free Grid preset", in the next free slot: Input 1 and Output 1 on the canvas and no
    // connection, so the user draws the first path.
    drive(
        &mut device,
        Event::Action(Action::NewFreeGrid {
            setlist: None,
            name: "Empty".into(),
        }),
    );
    let state = device.state();
    let current = state.current.as_ref().unwrap();
    assert_eq!(
        current.path.as_deref(),
        Some(&*format!("{SETLIST}/Empty.tfg"))
    );
    assert_eq!(state.selected_slot().index, Some(2));
    let view = free_grid::view(state).unwrap();
    let lane = tetrad_engine::Row::new(0).unwrap();
    let at = |column, row| tetrad_engine::graph::Cell::new(column, row).unwrap();
    assert_eq!(
        view.io,
        [
            (GridNode::Input(lane), at(0, 0)),
            (GridNode::Output(lane), at(11, 0))
        ]
    );
    assert!(view.blocks.is_empty() && view.wires.is_empty());
    assert_stock_files_hide(&media.0);
}

// The touch UI end to end (plan phase 7): touch input through the UI bridge and the reducer to
// the DSP writes of the simulated device.

use tetrad_app::device::platform::TouchSample;
use tetrad_app::device::ui::UiInput;
use tetrad_ui::{CanvasCell, Control, FreeGridControl, GridPosition, InputEvent, PickerControl};

/// Boots with "Light" in slot 1 and the Free Grid preset "Grid" in slot 2, then loads slot 2.
fn grid_device() -> (Device<Sim>, Rc<RefCell<Log>>, Media, String) {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let path = put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let (mut device, log, media) = common::boot(media);
    drive(
        &mut device,
        Event::Action(Action::LoadPreset {
            target: PresetRef {
                setlist: None,
                index: 1,
            },
            reload: false,
        }),
    );
    assert!(free_grid::view(device.state()).is_some());
    (device, log, media, path)
}

/// The centre of the enabled hit region of `control`.
fn center_of(device: &Device<Sim>, control: Control) -> (i32, i32) {
    (device.bridges().ui.view().hit_regions().into_iter())
        .find(|region| region.enabled && region.control == control)
        .unwrap_or_else(|| panic!("{control:?} is not on screen"))
        .bounds
        .center()
}

/// 1 ms of device time, for the DSP sends without a wait.
fn settle(device: &Device<Sim>) {
    device
        .platform()
        .clock
        .clone()
        .sleep(Duration::from_millis(1));
}

fn touch(device: &mut Device<Sim>, (x, y): (i32, i32), pressed: bool) {
    let (x, y) = (x as u16, y as u16);
    device.push(Event::UiInput(UiInput::Touch(TouchSample {
        x,
        y,
        pressed,
    })));
    device.step();
}

/// Press at `from`, move past the drag slop and on to `to`, release there.
fn drag(device: &mut Device<Sim>, from: (i32, i32), to: (i32, i32)) {
    touch(device, from, true);
    touch(device, (from.0 + 30, from.1), true);
    touch(device, to, true);
    touch(device, to, false);
}

fn tap_control(device: &mut Device<Sim>, control: Control) {
    let at = center_of(device, control);
    touch(device, at, true);
    touch(device, at, false);
}

fn cell(column: u8, row: u8) -> CanvasCell {
    CanvasCell::new(column, row).unwrap()
}

fn position(row: u8, column: u8) -> GridPosition {
    GridPosition::new(row, column).unwrap()
}

fn engine_slot(row: u8, column: u8) -> tetrad_engine::Slot {
    tetrad_engine::Slot {
        row: tetrad_engine::Row::new(row).unwrap(),
        column: tetrad_engine::Column::new(column).unwrap(),
    }
}

/// A tap on the empty cell `at` (away from the cables) and "Add device" in its add list (the
/// preset has I/O blocks that are not on the canvas) open the device list; "Light" goes there.
fn add_light(device: &mut Device<Sim>, at: CanvasCell) {
    tap_control(device, Control::FreeGrid(FreeGridControl::Cell(at)));
    tap_control(device, Control::Choose(0));
    let model = Control::Picker(PickerControl::Model(1));
    let groups: Vec<Control> = (device.bridges().ui.view().hit_regions().into_iter())
        .map(|region| region.control)
        .filter(|control| matches!(control, Control::Picker(PickerControl::Group(_))))
        .collect();
    for group in groups {
        let regions = device.bridges().ui.view().hit_regions();
        if regions.iter().any(|region| region.control == model) {
            break;
        }
        device.push(Event::UiInput(UiInput::View(InputEvent::Activate(group))));
        device.step();
    }
    tap_control(device, model);
}

/// Selects the block in `slot`, then drags its port handle to `target`. A wire drag shows the
/// whole canvas, so the place of the target is read after the drag started.
fn wire_from(device: &mut Device<Sim>, slot: GridPosition, target: Control) {
    tap_control(device, Control::SelectCell(slot));
    let handle = center_of(device, Control::FreeGrid(FreeGridControl::Handle));
    touch(device, handle, true);
    touch(device, (handle.0 + 30, handle.1), true);
    let to = center_of(device, target);
    touch(device, to, true);
    touch(device, to, false);
}

/// Spec section 05 "Add a block": a tap on an empty cell and a pick from the device list put
/// the block on that cell, in the first empty slot, with one undo frame. It plays only once a
/// wire path reaches an output: then the device deploys it.
#[test]
fn a_block_picked_for_an_empty_cell_goes_there_and_plays_once_wired() {
    let (mut device, log, _media, _) = grid_device();
    let undo = device.state().history.depths().0;
    add_light(&mut device, cell(3, 2));
    let added = engine_slot(0, 3);
    let view = free_grid::view(device.state()).unwrap();
    let block = view
        .blocks
        .iter()
        .find(|block| block.slot == added)
        .unwrap();
    assert_eq!((block.cell.column(), block.cell.row()), (3, 2));
    assert!(!block.deployed, "no wire reaches it yet");
    assert_eq!(device.state().history.depths().0, undo + 1);

    wire_from(
        &mut device,
        position(0, 1),
        Control::SelectCell(position(0, 3)),
    );
    tap_control(&mut device, Control::Param(tetrad_ui::ParamControl::Close));
    let mark = log.borrow().requests.len();
    let output = Control::Port {
        row: tetrad_ui::Row::new(0).unwrap(),
        output: true,
    };
    wire_from(&mut device, position(0, 3), output);
    settle(&device);
    let current = device.state().current.as_ref().unwrap();
    let placed = current.deployment.plan().block(added).expect("deployed");
    let view = free_grid::view(device.state()).unwrap();
    assert!(view.blocks.iter().all(|block| block.deployed));
    // The redeploy loads the new block on its core.
    let frames = Rig::frames(&log, mark);
    let core = placed.core.index();
    assert!(
        bulk_records(&frames, core)
            .iter()
            .any(|(slot, ..)| *slot == placed.slot.index() as u32),
        "no value push to the new block"
    );
}

/// Spec section 05 "Draw a connection": a drag from the port handle to a block in a higher
/// column adds one wire; one UNDO gives back the graph and the plan before it.
#[test]
fn a_handle_drag_to_a_block_on_the_right_adds_a_wire_and_one_undo_removes_it() {
    let (mut device, _log, _media, _) = grid_device();
    add_light(&mut device, cell(3, 2));
    let before = graph(device.state());
    let plan = device
        .state()
        .current
        .as_ref()
        .unwrap()
        .deployment
        .plan()
        .clone();
    wire_from(
        &mut device,
        position(0, 1),
        Control::SelectCell(position(0, 3)),
    );
    let after = graph(device.state());
    assert_eq!(after.wires.len(), before.wires.len() + 1);
    let added = after.wires.last().unwrap();
    assert_eq!(
        (added.from, added.to),
        (
            GridNode::Block(engine_slot(0, 1)),
            GridNode::Block(engine_slot(0, 3))
        )
    );
    tap_control(&mut device, Control::Param(tetrad_ui::ParamControl::Close));
    tap_control(&mut device, Control::Undo);
    assert_eq!(graph(device.state()).wires, before.wires);
    let current = device.state().current.as_ref().unwrap();
    assert_eq!(current.deployment.plan(), &plan);
}

/// Spec section 05 "Input and Output blocks": a drag moves Input 1 as one undo step that sends
/// nothing to the DSP (the plan is the same), yet the preset is changed and field 7004 holds
/// the new cell. "Remove block from the grid" of Output 1 removes it and its wires. Each UNDO
/// gives one back.
#[test]
fn an_io_block_moves_and_goes_as_one_undo_step_each() {
    let (mut device, log, _media, _) = grid_device();
    let before = graph(device.state());
    let undo = device.state().history.depths().0;
    assert!(!device.state().preset_dirty());
    let lane = tetrad_ui::Row::new(0).unwrap();
    let input = Control::Port {
        row: lane,
        output: false,
    };
    let output = Control::Port {
        row: lane,
        output: true,
    };
    let mark = log.borrow().requests.len();
    let to = center_of(
        &device,
        Control::FreeGrid(FreeGridControl::Cell(cell(0, 3))),
    );
    let from = center_of(&device, input);
    drag(&mut device, from, to);
    settle(&device);
    let row = tetrad_engine::Row::new(0).unwrap();
    let moved = tetrad_engine::graph::Cell::new(0, 3).unwrap();
    assert_eq!(graph(device.state()).inputs[0], Some(moved));
    assert_eq!(graph(device.state()).wires, before.wires);
    let frames = Rig::frames(&log, mark);
    assert!(
        !(frames.iter()).any(|frame| matches!(frame[0], 0x1c | 0x1d | 0x02)),
        "no DSP change"
    );
    assert!(device.state().preset_dirty());
    assert_eq!(device.state().history.depths().0, undo + 1);
    let stored = tetrad_preset::graph::read(&device.state().current.as_ref().unwrap().preset);
    assert_eq!(
        stored.unwrap().unwrap().inputs,
        [IoRecord {
            lane: 0,
            cell: [0, 3]
        }]
    );

    // A tap on Output 1 opens its menu (it has no handle to select).
    tap_control(&mut device, output);
    tap_control(
        &mut device,
        Control::Menu(tetrad_ui::MenuAction::RemoveBlock),
    );
    let removed = graph(device.state());
    assert_eq!(removed.outputs[0], None);
    assert!(!(removed.wires.iter()).any(|wire| wire.to == GridNode::Output(row)));
    let view = free_grid::view(device.state()).unwrap();
    assert!(view.blocks.iter().all(|block| !block.deployed));
    assert_eq!(device.state().history.depths().0, undo + 2);

    tap_control(&mut device, Control::Undo);
    let back = graph(device.state());
    assert_eq!((back.outputs, &back.wires), (before.outputs, &before.wires));
    assert_eq!(back.inputs[0], Some(moved));
    tap_control(&mut device, Control::Undo);
    assert_eq!(graph(device.state()).inputs, before.inputs);
}

/// Spec section 05 "Set the level of a connection": a drag on the Level knob of a selected
/// cable writes the router gain of the wire, with no redeploy, and the whole drag is one undo
/// frame. Its UNDO is gain writes too (no audio gap).
#[test]
fn a_level_drag_writes_wire_gains_and_is_one_undo_frame() {
    let (mut device, log, _media, _) = grid_device();
    // The A → B cable runs straight between the two tiles of row 1.
    let a = center_of(&device, Control::SelectCell(position(0, 0)));
    let b = center_of(&device, Control::SelectCell(position(0, 1)));
    touch(&mut device, ((a.0 + b.0) / 2, a.1), true);
    touch(&mut device, ((a.0 + b.0) / 2, a.1), false);
    let wire = WireId::new(1).unwrap();
    let scene = device.state().current.as_ref().unwrap().deployment.scene();
    let level = |device: &Device<Sim>| graph(device.state()).wire(wire).unwrap().level.at(scene);
    assert_eq!(level(&device), WIRE_UNITY);
    let undo = device.state().history.depths().0;
    let mark = log.borrow().requests.len();
    let knob = center_of(&device, Control::FreeGrid(FreeGridControl::Level));
    touch(&mut device, knob, true);
    for step in 1..=4 {
        touch(&mut device, (knob.0, knob.1 + 10 * step), true);
    }
    touch(&mut device, knob, true);
    assert_eq!(level(&device), WIRE_UNITY, "back to 0 dB exactly");
    touch(&mut device, (knob.0, knob.1 + 40), true);
    touch(&mut device, (knob.0, knob.1 + 40), false);
    let dragged = level(&device);
    assert!(dragged < WIRE_UNITY, "{dragged}");
    settle(&device);
    assert_eq!(device.state().history.depths().0, undo + 1, "one frame");
    let gain = |device: &Device<Sim>| {
        let plan = device.state().current.as_ref().unwrap().deployment.plan();
        *plan
            .wire_gains
            .iter()
            .find(|gain| gain.wire == wire)
            .unwrap()
    };
    let at = gain(&device);
    let frames = Rig::frames(&log, mark);
    let written = gain_record(at.at, at.index, dragged);
    assert_eq!(
        parameter_writes(&frames, at.at.core.index()).last(),
        Some(&written)
    );
    assert!(!frames.iter().any(|frame| frame[0] == 0x1c), "no redeploy");

    let mark = log.borrow().requests.len();
    tap_control(&mut device, Control::FreeGrid(FreeGridControl::CloseWire));
    tap_control(&mut device, Control::Undo);
    assert_eq!(level(&device), WIRE_UNITY);
    settle(&device);
    let frames = Rig::frames(&log, mark);
    let restored = gain_record(at.at, at.index, WIRE_UNITY);
    assert_eq!(parameter_writes(&frames, at.at.core.index()), [restored]);
    assert!(!frames.iter().any(|frame| frame[0] == 0x1c), "no redeploy");
}

/// Spec section 04 "Library": the Presets screen lists the Free Grid preset of a setlist in its
/// slot, with its mark, and a tap on it loads it as a Free Grid preset.
#[test]
fn a_setlist_lists_its_free_grid_preset_and_a_tap_loads_it() {
    let specs = STOCK.specs();
    let media = Media::new([("Light", light_preset(&specs, 2))]);
    let path = put_free_grid(&media, 1, "Grid", &grid_preset(&specs));
    let (mut device, _log, media) = common::boot(media);
    let navigate = Control::Navigate(tetrad_ui::Screen::Presets);
    device.push(Event::UiInput(UiInput::View(InputEvent::Activate(
        navigate,
    ))));
    device.step();
    let snapshot = device.bridges().ui.view().snapshot();
    let listed = (snapshot.presets.iter()).find(|preset| preset.id == 1);
    assert_eq!(listed.map(|preset| preset.title.as_str()), Some("Grid"));
    assert_eq!(snapshot.directory.free_grid_slots, [1]);
    tap_control(&mut device, Control::SelectPreset(1));
    let current = device.state().current.as_ref().unwrap();
    assert_eq!(current.path.as_deref(), Some(path.as_str()));
    let snapshot = device.bridges().ui.view().snapshot();
    assert_eq!(
        snapshot.free_grid.as_ref().map(|view| view.blocks.len()),
        Some(3)
    );

    // Another program puts a stock preset in the slot: the setlist view moves the Free Grid
    // preset, and its search row follows.
    let directory = media.0.join("Presets/My Presets");
    fs::copy(directory.join("Light.pb"), directory.join("Taken.pb")).unwrap();
    let mut slots = vec![None; SETLIST_SLOTS];
    slots[0] = Some(format!("{SETLIST}/Light.pb"));
    slots[1] = Some(format!("{SETLIST}/Taken.pb"));
    let lines = encode_slots(PresetKind::Stock, &slots).unwrap();
    fs::write(directory.join("setlist"), lines).unwrap();
    let open = Control::Library(tetrad_ui::LibraryControl::Setlist(0));
    drive(
        &mut device,
        Event::UiInput(UiInput::View(InputEvent::Activate(open))),
    );
    let rows = &device.bridges().ui.view().snapshot().directory.presets;
    let row = rows.iter().find(|row| row.title == "Grid").unwrap();
    assert_eq!(row.slot, 2);
}

/// Review A: the file kind decides, not the field. A stock `.pb` that holds field 7004 loads as
/// a stock preset (the stock compiler, no canvas), and a save keeps the field bytes as the
/// unknown bytes they are.
#[test]
fn a_stock_file_with_field_7004_is_a_stock_preset_and_keeps_the_field() {
    let specs = STOCK.specs();
    let carried = grid_preset(&specs);
    let field = (carried.unknown)
        .bytes_field(tetrad_preset::graph::TETRAD_GRID_FIELD)
        .unwrap()
        .to_vec();
    let media = Media::new([("Carried", carried)]);
    let (device, _, media) = common::boot(media);
    let state = device.state();
    let current = state.current.as_ref().unwrap();
    assert_eq!(
        current.path.as_deref(),
        Some(&*format!("{SETLIST}/Carried.pb"))
    );
    assert!(
        current.deployment.graph().is_none(),
        "a .pb never plays as a Free Grid"
    );
    assert!(free_grid::view(state).is_none());
    drop(device);

    let mut library = StockLibrary::open(MediaRoot::new(&media.0), StockLimits::default()).unwrap();
    let path = preset::last_preset_path(&library, None, 0)
        .unwrap()
        .unwrap();
    let read = preset::read(&library, Some(&path), &specs).unwrap();
    let kind = PresetKind::of(&path).unwrap();
    let prepared = preset::prepare(read, kind, &specs, false, None, Default::default()).unwrap();
    assert!(prepared.deployment.graph().is_none());
    let mut current = Current {
        path: Some(path.clone()),
        preset: prepared.preset,
        migration: prepared.migration,
        deployment: prepared.deployment,
    };
    let request = SaveRequest {
        slot: &PresetRef {
            setlist: None,
            index: 0,
        },
        name: "Carried",
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(1_760_000_000),
        account_name: "",
        account_id: "",
        creator: Creator::Quad,
    };
    let saved = preset::save(&mut library, &mut current, &specs, &request).unwrap();
    assert_eq!(saved.path, path, "it stays a .pb");
    let stored = Preset::try_from(&library.load(&path).unwrap().document).unwrap();
    assert_eq!(
        stored
            .unknown
            .bytes_field(tetrad_preset::graph::TETRAD_GRID_FIELD),
        Some(field)
    );
}

/// Review A: a Free Grid preset is never uploaded; the cloud and other units would play it
/// as a stock preset.
#[test]
fn a_free_grid_preset_is_not_uploaded() {
    let (mut device, _log, _media, path) = grid_device();
    let refused = device.prepare_upload(&path).unwrap_err();
    assert_eq!(
        refused.reason,
        tetrad_library::Error::FreeGridExport.to_string()
    );
    assert_eq!(refused.name, "Grid");
}

/// Review D: a negative stock `LastPreset` index selects no slot (`None`), never slot 0.
#[test]
fn a_negative_last_preset_index_selects_no_slot() {
    let mut state = grid_state();
    state.settings.update(|settings| {
        settings.last_preset.preset_index = -1;
    });
    let selected = state.selected_slot();
    assert_eq!(selected.index, None);
    assert_eq!(selected.slot(), None);
    state.settings.update(|settings| {
        settings.last_preset.preset_index = 4;
    });
    assert_eq!(state.selected_slot().index, Some(4));
}
