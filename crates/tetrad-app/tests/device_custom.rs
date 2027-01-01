//! The Custom mode in the place of stock Stomp mode, on the simulated device: page 1's A–H of
//! THIS PRESET are the preset's stock Stomp data, edits go back to it, and the preset's old
//! footswitch mappings move to the Custom mode.

mod common;

use common::{Media, STOCK, Sim, boot_with_files, light_preset};
use tetrad_app::device::custom;
use tetrad_app::device::preset::PresetEdit;
use tetrad_app::device::ui::UiInput;
use tetrad_app::device::{Action, Device, Event};
use tetrad_engine::{Column, Row, Site, Slot};
use tetrad_hal::hal::Event as HalEvent;
use tetrad_hal::node::Element;
use tetrad_preset::model::{TETRAD_FOOTSWITCH_FIELD, TETRAD_MAPPINGS_FIELD};
use tetrad_services::fake::MemFiles;
use tetrad_settings::controls::FootswitchMode;
use tetrad_ui::{
    ActionEdit, BlockTarget, Control, CustomCommand, Gesture, GridPosition, InputEvent,
    LayoutScope, MappingCommand, MappingScope, MenuAction, MidiMessageKind, MidiOutMessage,
    ModeKind, PageStep, Screen, SlotAction, SlotEdit, SystemAction, Trigger,
};

fn boot() -> (Device<Sim>, Media) {
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _log, media) = boot_with_files(media, MemFiles::default());
    settle(&mut device);
    (device, media)
}

fn settle(device: &mut Device<Sim>) {
    for _ in 0..40 {
        assert!(device.step().is_none());
    }
}

/// An action edit of switch A on page 1 of THIS PRESET.
fn edit_a(device: &mut Device<Sim>, index: u8, edit: ActionEdit) {
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 0,
        gesture: Gesture::Press,
        edit: SlotEdit::Action { index, edit },
    }));
    settle(device);
}

fn preset(device: &Device<Sim>) -> &tetrad_preset::model::Preset {
    &device.state().current.as_ref().unwrap().preset
}

fn bypassed(device: &Device<Sim>) -> bool {
    let current = device.state().current.as_ref().unwrap();
    let site = Site::Slot(Slot {
        row: Row::new(0).unwrap(),
        column: Column::new(2).unwrap(),
    });
    let block = current.deployment.layout().instance(site).unwrap();
    block.bypass.at(current.deployment.scene())
}

fn switch_a(device: &mut Device<Sim>, value: i32) {
    let element = Element::all().next().unwrap();
    device.push(Event::Hal(HalEvent::Stomp { element, value }));
    settle(device);
}

/// The actions of A on page 1 of THIS PRESET.
fn preset_a(device: &Device<Sim>) -> Vec<(SlotAction, Option<ModeKind>)> {
    let view = custom::view(device.state()).unwrap();
    let preset = view.preset_slots.expect("a preset is loaded");
    (preset[0].slots[0].actions.iter())
        .map(|action| (action.action.clone(), action.mode.as_ref().map(|m| m.kind)))
        .collect()
}

/// Stored Stomp mode is the Custom mode. A bypass on A of THIS PRESET is the preset's stock
/// Stomp assignment, its Momentary is the stock momentary flag, and a press plays it through
/// the stock stomp path. The layout field keeps nothing of it.
#[test]
fn page_1_of_this_preset_is_the_stock_stomp_data() {
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    assert!(device.state().performance.footswitch.custom);
    let bypass = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(bypass.clone()));
    let assignments = |device: &Device<Sim>| {
        (preset(device).stomp_mode_assignments.iter())
            .map(|a| (a.row, a.column, a.stomp_index))
            .collect::<Vec<_>>()
    };
    assert_eq!(assignments(&device), [(0, 2, 0)]);
    assert_eq!(
        preset_a(&device),
        [(bypass.clone(), Some(ModeKind::Toggle))]
    );
    let field = |device: &Device<Sim>| preset(device).unknown.bytes_field(TETRAD_FOOTSWITCH_FIELD);
    assert_eq!(field(&device), None, "stock holds it all");

    // A toggle, through the stock stomp path.
    let start = bypassed(&device);
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert_eq!(bypassed(&device), !start);

    // Momentary is the stock flag: the block changes while A is down.
    edit_a(&mut device, 0, ActionEdit::Mode(ModeKind::Momentary));
    let flag = preset(&device).stomp_is_momentary.get(0).copied();
    assert_eq!(flag, Some(true));
    assert_eq!(preset_a(&device), [(bypass, Some(ModeKind::Momentary))]);
    let start = bypassed(&device);
    switch_a(&mut device, 1);
    assert_eq!(bypassed(&device), !start, "held");
    switch_a(&mut device, 0);
    assert_eq!(bypassed(&device), start, "released");

    // Another action goes to the layout field; removing the bypass unassigns the block.
    let scene = SlotAction::System(SystemAction::Scene(2));
    edit_a(&mut device, 1, ActionEdit::Set(scene.clone()));
    assert!(field(&device).is_some());
    edit_a(&mut device, 0, ActionEdit::Remove);
    assert!(assignments(&device).is_empty());
    assert_eq!(preset_a(&device), [(scene, Some(ModeKind::OnPress))]);
}

/// The Mappings page no longer takes footswitch triggers. An old footswitch mapping of the
/// preset plays as an action of A on page 1, and the next edit of THIS PRESET moves it from the
/// Mappings field to the layout field.
#[test]
fn old_footswitch_mappings_move_to_the_custom_mode() {
    let (mut device, _media) = boot();
    let scope = MappingScope::Preset;
    device.push(Event::Mappings(MappingCommand::Add(scope)));
    settle(&mut device);
    let id = device.state().views.mappings.focus.clone().unwrap().1;
    let row = device
        .state()
        .views
        .mappings
        .row(scope, &id)
        .cloned()
        .unwrap();
    assert_eq!(row.trigger, Trigger::PresetLoaded);
    let trigger = Trigger::Stomp(0);
    device.push(Event::Mappings(MappingCommand::SetTrigger {
        scope,
        id,
        trigger,
    }));
    settle(&mut device);
    assert_eq!(
        device.state().views.mappings.notice.as_deref(),
        Some("The footswitches are on the Custom mode page")
    );
    device.push(Event::Mappings(MappingCommand::Remove {
        scope,
        id: tetrad_ui::MappingId::Tetrad(0),
    }));
    settle(&mut device);

    let old = br#"{"format":1,"mappings":[
        {"trigger":{"kind":"stomp","stomp":0},"action":{"kind":"system","action":{"scene":3}}}
    ]}"#;
    device.push(Event::Action(Action::PresetEdit(PresetEdit::Mappings(
        Some(old.to_vec()),
    ))));
    settle(&mut device);
    assert!(
        device.state().views.mappings.preset.is_empty(),
        "not a Mappings row"
    );
    let scene = SlotAction::System(SystemAction::Scene(3));
    assert_eq!(
        preset_a(&device),
        [(scene.clone(), Some(ModeKind::OnPress))]
    );
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    let current = device.state().current.as_ref().unwrap();
    assert_eq!(current.deployment.scene().index(), 3);

    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 0,
        gesture: Gesture::Press,
        edit: SlotEdit::SetColour(Some(2)),
    }));
    settle(&mut device);
    assert_eq!(
        preset(&device).unknown.bytes_field(TETRAD_MAPPINGS_FIELD),
        None
    );
    assert!(
        preset(&device)
            .unknown
            .bytes_field(TETRAD_FOOTSWITCH_FIELD)
            .is_some()
    );
    assert_eq!(preset_a(&device), [(scene, Some(ModeKind::OnPress))]);
}

/// Fixed Controls in Custom Mode: on for a new unit, which then keeps the choice. A unit with a
/// Custom layout but no mode file, or a mode file from before the setting, keeps them off: its
/// Down, Tap and Up play as before. A stored choice stays, and an older file is not rewritten.
#[test]
fn fixed_controls_are_on_for_a_new_unit_only() {
    let start = |files: &MemFiles| {
        let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
        let (mut device, _log, _media) = boot_with_files(media, files.clone());
        settle(&mut device);
        device.state().performance.footswitch.custom_fixed
    };
    let stored = |files: &MemFiles| {
        let bytes = files.get(custom::ACTIVE_FILE).expect("the mode file");
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["customFixedControls"].clone()
    };
    let layout = r#"{"format":2,"slots":[
        {"page":0,"slot":8,"actions":[{"action":{"kind":"system","action":"tuner"}}]}
    ]}"#;

    let new = MemFiles::default();
    assert!(start(&new));
    assert_eq!(stored(&new), true);
    // The layout that a new unit saves later does not change the choice.
    new.put(custom::LAYOUT_FILE, layout);
    assert!(start(&new));

    let laid_out = MemFiles::default();
    laid_out.put(custom::LAYOUT_FILE, layout);
    assert!(!start(&laid_out));
    assert_eq!(stored(&laid_out), false);

    let older = MemFiles::default();
    let file = r#"{"format":1,"doublePressMs":250}"#;
    older.put(custom::ACTIVE_FILE, file);
    assert!(!start(&older));
    assert_eq!(older.get(custom::ACTIVE_FILE).unwrap(), file.as_bytes());

    let chosen = MemFiles::default();
    chosen.put(custom::LAYOUT_FILE, layout);
    chosen.put(
        custom::ACTIVE_FILE,
        r#"{"format":1,"customFixedControls":true}"#,
    );
    assert!(start(&chosen));
}

/// A stored Stomp hybrid from stock CorOS plays its rows as stock: A–D toggle the preset's
/// Stomp assignments, E–H select scenes, and the UI shows the hybrid with its Stomp row. Only
/// stock Stomp mode is the Custom mode.
#[test]
fn a_stored_stomp_hybrid_plays_its_stock_rows() {
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let bypass = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(bypass));
    device.push(Event::Action(Action::SetAllowedModes(vec![
        FootswitchMode::StompScene,
        FootswitchMode::Preset,
    ])));
    settle(&mut device);
    assert!(!device.state().performance.footswitch.custom);
    let start = bypassed(&device);
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert_eq!(bypassed(&device), !start, "A plays the stock stomp");
    let e = Element::all().nth(5).unwrap();
    for value in [1, 0] {
        device.push(Event::Hal(HalEvent::Stomp { element: e, value }));
        settle(&mut device);
    }
    let scene = device.state().current.as_ref().unwrap().deployment.scene();
    assert_eq!(scene.index(), 4, "E selects scene E");
    let snapshot = device.bridges().ui.view().snapshot();
    assert_eq!(
        snapshot.footswitch_mode,
        Some(tetrad_ui::FootswitchMode::Hybrid)
    );
    assert_eq!(
        (snapshot.hybrid.upper, snapshot.hybrid.lower),
        (
            tetrad_ui::FootswitchMode::Stomp,
            tetrad_ui::FootswitchMode::Scene
        )
    );
}

/// Without the layout file, the layout of the old Custom Footswitch Mode extension (the one
/// the old mode file names) moves to it at the start, and plays.
#[test]
fn the_old_extension_layout_moves_to_the_layout_file() {
    let files = MemFiles::default();
    let old = br#"{"format":1,"slots":[
        {"page":0,"slot":9,"action":{"kind":"system","action":"tuner"},"label":"Tune"}
    ]}"#;
    let other = br#"{"format":1,"slots":[]}"#;
    files.put(
        "/media/p4/tetrad/footswitch-modes/A~other.json",
        std::str::from_utf8(other).unwrap(),
    );
    files.put(
        "/media/p4/tetrad/footswitch-modes/judahzf_tetrad-extensions~tetrad.custom-footswitch.json",
        std::str::from_utf8(old).unwrap(),
    );
    files.put(
        custom::ACTIVE_FILE,
        r#"{"format":1,"active":"JudahZF/tetrad-extensions:tetrad.custom-footswitch"}"#,
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _log, _media) = boot_with_files(media, files.clone());
    settle(&mut device);
    let view = custom::view(device.state()).unwrap();
    assert_eq!(view.slots[0].slots[9].label, "Tune");
    let moved = files.get(custom::LAYOUT_FILE).expect("the layout file");
    let moved: serde_json::Value = serde_json::from_slice(&moved).unwrap();
    assert_eq!(moved["format"], 2);
}

/// A bypass that moves from B to A stays assigned (the old switch's unassignment goes first),
/// and a page 1 bypass from an older layout field plays and moves to the stock data with the
/// next edit.
#[test]
fn stock_bypasses_move_and_older_layouts_keep_theirs() {
    let (mut device, _media) = boot();
    let light = GridPosition::new(0, 2).unwrap();
    let bypass = SlotAction::Block {
        position: light,
        target: BlockTarget::Bypass,
    };
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 1,
        gesture: Gesture::Press,
        edit: SlotEdit::Action {
            index: 0,
            edit: ActionEdit::Set(bypass.clone()),
        },
    }));
    settle(&mut device);
    let assignments = |device: &Device<Sim>| {
        (preset(device).stomp_mode_assignments.iter())
            .map(|a| (a.row, a.column, a.stomp_index))
            .collect::<Vec<_>>()
    };
    assert_eq!(assignments(&device), [(0, 2, 1)]);
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 1,
        gesture: Gesture::Press,
        edit: SlotEdit::MoveTo { page: 0, slot: 0 },
    }));
    settle(&mut device);
    assert_eq!(assignments(&device), [(0, 2, 0)]);

    // An older layout field with a bypass on C: it shows and plays as a Custom action. (A
    // lets the block go first: stock holds a block on one switch.)
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 0,
        gesture: Gesture::Press,
        edit: SlotEdit::Clear,
    }));
    settle(&mut device);
    let old = br#"{"format":2,"slots":[{"page":0,"slot":2,"actions":[
        {"action":{"kind":"block","row":0,"column":2,"target":{"kind":"bypass"}}}]}]}"#;
    device.push(Event::Action(Action::PresetEdit(PresetEdit::CustomLayout(
        Some(old.to_vec()),
    ))));
    settle(&mut device);
    let view = custom::view(device.state()).unwrap();
    let c = &view.preset_slots.unwrap()[0].slots[2];
    assert_eq!(c.action, Some(bypass));
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 2,
        gesture: Gesture::Press,
        edit: SlotEdit::SetColour(Some(1)),
    }));
    settle(&mut device);
    assert_eq!(assignments(&device), [(0, 2, 2)], "moved to the stock data");
}

/// A stock switch with more actions than a stored switch holds cannot move to one: the edit is
/// refused and its assignments stay.
#[test]
fn a_stock_switch_too_big_to_store_does_not_move() {
    use tetrad_preset::{Model, ParamValue, StompAssignment};
    let specs = STOCK.specs();
    let catalog = tetrad_app::device::preset::SpecsCatalog(&specs);
    let mut stored = light_preset(&specs, 2);
    let columns: Vec<usize> = (0..8).filter(|&column| column != 2).collect();
    for &column in &columns {
        let block = Model::block(1, [ParamValue::Float(0.5), ParamValue::Float(0.0)]);
        let slot = tetrad_preset::Slot { row: 0, column };
        stored.insert_block(slot, block, &catalog).unwrap();
    }
    let block = Model::block(1, [ParamValue::Float(0.5), ParamValue::Float(0.0)]);
    let slot = tetrad_preset::Slot { row: 1, column: 0 };
    stored.insert_block(slot, block, &catalog).unwrap();
    for (row, column) in (0..8).map(|column| (0, column)).chain([(1, 0)]) {
        stored.stomp_mode_assignments.push(StompAssignment {
            row,
            column,
            stomp_index: 0,
            ..StompAssignment::default()
        });
    }
    let media = Media::new([("Many", stored)]);
    let (mut device, _log, _media) = boot_with_files(media, MemFiles::default());
    settle(&mut device);
    assert_eq!(preset_a(&device).len(), 9);
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 0,
        gesture: Gesture::Press,
        edit: SlotEdit::MoveTo { page: 1, slot: 0 },
    }));
    settle(&mut device);
    let view = custom::view(device.state()).unwrap();
    assert_eq!(
        view.notice.as_deref(),
        Some("A switch runs at most 8 actions")
    );
    assert_eq!(preset(&device).stomp_mode_assignments.len(), 9);

    // A bypass in Set mode leaves the stock data for the layout field (from the last one, so
    // the stock ones still run first): eight fit, the ninth is refused.
    for _ in 0..9 {
        let at = (preset_a(&device).iter())
            .rposition(|(_, mode)| *mode != Some(ModeKind::Set))
            .unwrap() as u8;
        edit_a(&mut device, at, ActionEdit::Mode(ModeKind::Set));
    }
    let view = custom::view(device.state()).unwrap();
    assert_eq!(
        view.notice.as_deref(),
        Some("A switch runs at most 8 actions")
    );
    assert_eq!(preset(&device).stomp_mode_assignments.len(), 1);
    assert_eq!(preset_a(&device).len(), 9, "nothing is lost");
}

/// A copy that puts one block's toggle on two of A–H is refused (stock holds a block on one
/// switch), and Nothing stops a switch whose only stock data is a secondary assignment.
#[test]
fn stock_limits_copies_and_nothing_stops_hidden_stock_data() {
    use tetrad_preset::{StompAssignment, StompRole};
    let mut stored = light_preset(&STOCK.specs(), 2);
    stored.stomp_mode_assignments.push(StompAssignment {
        row: 0,
        column: 2,
        stomp_index: 1,
        role: Some(StompRole::Secondary),
        ..StompAssignment::default()
    });
    let media = Media::new([("Light", stored)]);
    let (mut device, _log, _media) = boot_with_files(media, MemFiles::default());
    settle(&mut device);
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let slot = |slot, edit| {
        Event::Custom(CustomCommand::Slot {
            scope: LayoutScope::Preset,
            page: 0,
            slot,
            gesture: Gesture::Press,
            edit,
        })
    };
    let bypass = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    let set = |action| SlotEdit::Action {
        index: 0,
        edit: ActionEdit::Set(action),
    };
    device.push(slot(0, set(bypass)));
    settle(&mut device);
    device.push(slot(0, SlotEdit::CopyTo { page: 0, slot: 3 }));
    settle(&mut device);
    let view = custom::view(device.state()).unwrap();
    assert_eq!(
        view.notice.as_deref(),
        Some("A block can toggle on one of A–H of page 1: use Set on the other")
    );
}

/// Nothing stops the stock data of a switch, which a press would play otherwise.
#[test]
fn nothing_stops_the_stock_data() {
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let bypass = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(bypass));
    edit_a(&mut device, 1, ActionEdit::Set(SlotAction::Nothing));
    let start = bypassed(&device);
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert_eq!(bypassed(&device), start, "Nothing plays nothing");
}

/// An old layout that does not decode is not replaced by an empty layout file: the next start
/// reads it again.
#[test]
fn an_old_layout_that_does_not_decode_stays() {
    let files = MemFiles::default();
    files.put("/media/p4/tetrad/footswitch-modes/a~b.json", "{not json");
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 2))]);
    let (mut device, _log, _media) = boot_with_files(media, files.clone());
    settle(&mut device);
    assert_eq!(files.get(custom::LAYOUT_FILE), None);
}

/// MIDI CC#35 presses A: on a momentary stock stomp, one message is the press and the next
/// the release, as in stock Stomp mode.
#[test]
fn midi_cc_holds_a_momentary_stock_stomp() {
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let bypass = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(bypass));
    edit_a(&mut device, 0, ActionEdit::Mode(ModeKind::Momentary));
    let start = bypassed(&device);
    let cc35 = |device: &mut Device<Sim>| {
        let inputs = device.platform().inputs.clone();
        inputs.borrow_mut().extend([0xb0, 35, 127].map(|byte| {
            tetrad_app::device::platform::Input::MidiByte {
                byte,
                at: std::time::Duration::ZERO,
            }
        }));
        settle(device);
    };
    cc35(&mut device);
    assert_eq!(bypassed(&device), !start, "held");
    cc35(&mut device);
    assert_eq!(bypassed(&device), start, "released");
}

/// Stock holds one momentary flag per switch: a second bypass in another mode stays a Tetrad
/// action and keeps its mode. A bypass from an old mapping keeps its block model guard.
#[test]
fn bypasses_keep_their_own_mode_and_model() {
    use tetrad_preset::{Model, ParamValue};
    let specs = STOCK.specs();
    let catalog = tetrad_app::device::preset::SpecsCatalog(&specs);
    let mut stored = light_preset(&specs, 2);
    let block = Model::block(1, [ParamValue::Float(0.5), ParamValue::Float(0.0)]);
    let slot = tetrad_preset::Slot { row: 0, column: 3 };
    stored.insert_block(slot, block, &catalog).unwrap();
    let media = Media::new([("Two", stored)]);
    let (mut device, _log, _media) = boot_with_files(media, MemFiles::default());
    settle(&mut device);
    let bypass = |column| SlotAction::Block {
        position: GridPosition::new(0, column).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(bypass(2)));
    edit_a(&mut device, 1, ActionEdit::Set(bypass(3)));
    edit_a(&mut device, 1, ActionEdit::Mode(ModeKind::Momentary));
    assert_eq!(
        preset_a(&device),
        [
            (bypass(2), Some(ModeKind::Toggle)),
            (bypass(3), Some(ModeKind::Momentary)),
        ]
    );
    let assigned: Vec<_> = (preset(&device).stomp_mode_assignments.iter())
        .map(|a| (a.column, a.stomp_index))
        .collect();
    assert_eq!(assigned, [(2, 0)], "only the Toggle bypass is stock");
    assert_ne!(
        preset(&device).stomp_is_momentary.get(0).copied(),
        Some(true)
    );

    // An old mapping's bypass names its block model: it stays a Tetrad action.
    let old = br#"{"format":1,"mappings":[{"trigger":{"kind":"stomp","stomp":5},
        "action":{"kind":"block","row":0,"column":3,"model":1,"target":{"kind":"bypass"}}}]}"#;
    device.push(Event::Action(Action::PresetEdit(PresetEdit::Mappings(
        Some(old.to_vec()),
    ))));
    settle(&mut device);
    edit_a(&mut device, 0, ActionEdit::Mode(ModeKind::Toggle));
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 1,
        gesture: Gesture::Press,
        edit: SlotEdit::SetColour(Some(2)),
    }));
    settle(&mut device);
    let stomps: Vec<_> = (preset(&device).stomp_mode_assignments.iter())
        .map(|a| a.stomp_index)
        .collect();
    assert_eq!(stomps, [0], "no assignment for F");
    let view = custom::view(device.state()).unwrap();
    let f = &view.preset_slots.unwrap()[0].slots[5];
    assert_eq!(f.action, Some(bypass(3)));
}

/// Only what stock can hold, in the order a press plays it, goes to the stock data: a new Send
/// MIDI without messages, a bypass after another action and a bypass of a missing block stay
/// Tetrad actions.
#[test]
fn only_leading_stock_actions_go_to_the_stock_data() {
    let (mut device, _media) = boot();
    edit_a(&mut device, 0, ActionEdit::Set(SlotAction::SendMidi));
    assert_eq!(preset_a(&device).len(), 1, "a new Send MIDI stays");

    let scene = SlotAction::System(SystemAction::Scene(1));
    let light = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(scene.clone()));
    edit_a(&mut device, 1, ActionEdit::Set(light.clone()));
    let actions: Vec<_> = preset_a(&device)
        .into_iter()
        .map(|(action, _)| action)
        .collect();
    assert_eq!(actions, [scene, light], "the scene still runs first");
    assert!(preset(&device).stomp_mode_assignments.is_empty());

    let missing = br#"{"format":2,"slots":[{"page":0,"slot":1,"actions":[
        {"action":{"kind":"block","row":2,"column":5,"target":{"kind":"bypass"}}}]}]}"#;
    device.push(Event::Action(Action::PresetEdit(PresetEdit::CustomLayout(
        Some(missing.to_vec()),
    ))));
    settle(&mut device);
    device.push(Event::Custom(CustomCommand::Slot {
        scope: LayoutScope::Preset,
        page: 0,
        slot: 7,
        gesture: Gesture::Press,
        edit: SlotEdit::SetColour(Some(2)),
    }));
    settle(&mut device);
    let view = custom::view(device.state()).unwrap();
    let b = &view.preset_slots.unwrap()[0].slots[1];
    assert_eq!(b.actions.len(), 1, "the missing block's bypass stays");
}

/// A stock momentary bypass on A of THIS PRESET and a momentary bypass of the same block on B
/// of ALL PRESETS, both held: leaving the mode leaves the block where it started.
#[test]
fn leaving_the_mode_releases_stock_and_custom_holds_together() {
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let light = SlotAction::Block {
        position: GridPosition::new(0, 2).unwrap(),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(light.clone()));
    edit_a(&mut device, 0, ActionEdit::Mode(ModeKind::Momentary));
    for edit in [
        ActionEdit::Set(light),
        ActionEdit::Mode(ModeKind::Momentary),
    ] {
        device.push(Event::Custom(CustomCommand::Slot {
            scope: LayoutScope::Global,
            page: 0,
            slot: 1,
            gesture: Gesture::Press,
            edit: SlotEdit::Action { index: 0, edit },
        }));
        settle(&mut device);
    }
    let start = bypassed(&device);
    for element in Element::all().take(2) {
        device.push(Event::Hal(HalEvent::Stomp { element, value: 1 }));
        settle(&mut device);
    }
    assert_eq!(bypassed(&device), start, "two flips while held");
    device.push(Event::Action(Action::SetMode(FootswitchMode::Preset)));
    settle(&mut device);
    assert_eq!(bypassed(&device), start, "both releases cancel out");
}

/// The Toggle actions of one switch stay in line: a press sets each to the opposite of the
/// first one's state, also when another block changed elsewhere. A parameter Toggle shows its
/// state on the tile and the LED, not only while held.
#[test]
fn the_toggles_of_one_switch_stay_in_line() {
    use tetrad_preset::{Model, ParamValue};
    let specs = STOCK.specs();
    let catalog = tetrad_app::device::preset::SpecsCatalog(&specs);
    let mut stored = light_preset(&specs, 2);
    let block = Model::block(1, [ParamValue::Float(0.5), ParamValue::Float(0.0)]);
    let slot = tetrad_preset::Slot { row: 0, column: 3 };
    stored.insert_block(slot, block, &catalog).unwrap();
    let media = Media::new([("Two", stored)]);
    let (mut device, _log, _media) = boot_with_files(media, MemFiles::default());
    settle(&mut device);
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let at = |column| GridPosition::new(0, column).unwrap();
    let mix = SlotAction::Block {
        position: at(3),
        target: BlockTarget::Parameter(0),
    };
    let bypass = |column| SlotAction::Block {
        position: at(column),
        target: BlockTarget::Bypass,
    };
    edit_a(&mut device, 0, ActionEdit::Set(mix.clone()));
    edit_a(&mut device, 0, ActionEdit::Mode(ModeKind::Toggle));
    edit_a(&mut device, 1, ActionEdit::Set(bypass(2)));
    let site = |column| {
        Site::Slot(Slot {
            row: Row::new(0).unwrap(),
            column: Column::new(column).unwrap(),
        })
    };
    let plays = |device: &Device<Sim>, column| {
        let current = device.state().current.as_ref().unwrap();
        let block = current.deployment.layout().instance(site(column)).unwrap();
        !block.bypass.at(current.deployment.scene())
    };
    let engaged = |device: &Device<Sim>| {
        let view = custom::view(device.state()).unwrap();
        let tile = view.preset_slots.unwrap()[0].slots[0].engaged;
        let led = custom::leds(device.state())[0].unwrap().engaged;
        assert_eq!(tile, led, "the tile and the LED agree");
        tile
    };
    // The block plays, the parameter is at its first value: out of line.
    device.push(Event::Action(Action::SetBypass {
        site: site(2),
        bypassed: false,
    }));
    settle(&mut device);
    assert!(plays(&device, 2));
    assert!(!engaged(&device));

    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert!(engaged(&device), "the parameter Toggle shows on");
    assert!(plays(&device, 2), "the bypass follows the first Toggle");

    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert!(!engaged(&device));
    assert!(!plays(&device, 2), "both off together");

    // A stock bypass first: the parameter Toggle after it follows the block.
    edit_a(&mut device, 0, ActionEdit::Remove);
    edit_a(&mut device, 1, ActionEdit::Set(mix));
    edit_a(&mut device, 1, ActionEdit::Mode(ModeKind::Toggle));
    assert_eq!(preset(&device).stomp_mode_assignments.len(), 1, "stock");
    let value = |device: &Device<Sim>| {
        let current = device.state().current.as_ref().unwrap();
        let block = current.deployment.layout().instance(site(3)).unwrap();
        block.params[0].at(current.deployment.scene())
    };
    let a = value(&device);
    device.push(Event::Action(Action::SetBypass {
        site: site(2),
        bypassed: false,
    }));
    settle(&mut device);
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert!(!plays(&device, 2));
    assert_eq!(value(&device), a, "off with the block");
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert!(plays(&device, 2));
    assert_ne!(value(&device), a, "on with the block");
}

/// A Send MIDI switch is named after what its first message does on the pedal of its channel
/// (Settings → MIDI Pedals); without a pedal it stays "MIDI". A typed label still wins.
#[test]
fn send_midi_switches_take_the_pedal_parameter_name() {
    let (mut device, _media) = boot();
    let edit = |device: &mut Device<Sim>, edit| {
        device.push(Event::Custom(CustomCommand::Slot {
            scope: LayoutScope::Global,
            page: 0,
            slot: 1,
            gesture: Gesture::Press,
            edit,
        }));
        settle(device);
    };
    let action = |edit| SlotEdit::Action { index: 0, edit };
    edit(&mut device, action(ActionEdit::Set(SlotAction::SendMidi)));
    let pattern = MidiOutMessage {
        kind: MidiMessageKind::Cc,
        channel: 1,
        values: [Some(19), Some(4), None],
    };
    edit(&mut device, action(ActionEdit::Messages(vec![pattern])));
    let b = |device: &Device<Sim>| custom::view(device.state()).unwrap().slots[0].slots[1].clone();
    assert_eq!(b(&device).label, "MIDI");

    device.push(Event::Mappings(MappingCommand::SetPedal {
        channel: 1,
        pedal: Some("strymon/timeline".into()),
    }));
    settle(&mut device);
    let tile = b(&device);
    assert_eq!(tile.label, "Pattern");
    assert_eq!(tile.detail, "Timeline · CC 19 = 4 · Ch 1");
}

/// A page that is off in THIS PRESET is saved in the preset's field, page changes skip it, a
/// Go to it does nothing, and the last page that is on stays on.
#[test]
fn this_preset_skips_its_pages_that_are_off() {
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let page_on = |device: &mut Device<Sim>, page, on| {
        device.push(Event::Custom(CustomCommand::PresetPage { page, on }));
        settle(device);
    };
    let turn = |device: &mut Device<Sim>, step| {
        device.push(Event::Action(Action::CustomPage(step)));
        settle(device);
        device.state().custom.page()
    };
    page_on(&mut device, 1, false);
    let field = preset(&device).unknown.bytes_field(TETRAD_FOOTSWITCH_FIELD);
    let field = String::from_utf8(field.expect("the preset has its own layout")).unwrap();
    assert!(field.contains(r#""offPages": ["#), "{field}");
    assert_eq!(turn(&mut device, PageStep::Next), 2, "page 2 is skipped");
    assert_eq!(turn(&mut device, PageStep::Previous), 0);
    assert_eq!(
        turn(&mut device, PageStep::Go(1)),
        0,
        "a Go to it does nothing"
    );

    // The current page goes off: the next page that is on plays.
    page_on(&mut device, 0, false);
    assert_eq!(device.state().custom.page(), 2);
    page_on(&mut device, 2, false);
    assert_eq!(device.state().custom.page(), 3);
    page_on(&mut device, 3, false);
    let view = custom::view(device.state()).unwrap();
    assert_eq!(view.notice.as_deref(), Some("One page at least stays on"));
    assert!(!view.playing[3].off);
    assert_eq!(turn(&mut device, PageStep::Next), 3, "the only page on");

    page_on(&mut device, 1, true);
    assert_eq!(turn(&mut device, PageStep::Next), 1);
}

/// The stock Send MIDI of A (Preset MIDI Out) keeps its CC Toggle, and its tile and LED show
/// the toggle: on after the first press, off after the second.
#[test]
fn a_stock_cc_toggle_shows_its_state() {
    use tetrad_ui::{Footswitch, MidiOutTarget};
    let (mut device, _media) = boot();
    device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
    settle(&mut device);
    let toggle = MidiOutMessage {
        kind: MidiMessageKind::CcToggle,
        channel: 1,
        values: [Some(20), Some(0), Some(127)],
    };
    device.push(Event::Action(Action::SetPresetMidi {
        target: MidiOutTarget::Footswitch(Footswitch::A),
        messages: vec![toggle],
    }));
    settle(&mut device);
    assert_eq!(
        preset_a(&device)[0],
        (SlotAction::SendMidi, Some(ModeKind::OnPress))
    );
    let engaged = |device: &Device<Sim>| {
        let view = custom::view(device.state()).unwrap();
        let tile = view.preset_slots.unwrap()[0].slots[0].engaged;
        let led = custom::leds(device.state())[0].unwrap().engaged;
        assert_eq!(tile, led, "the tile and the LED agree");
        tile
    };
    assert!(!engaged(&device));
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert!(engaged(&device), "on after the first press");
    switch_a(&mut device, 1);
    switch_a(&mut device, 0);
    assert!(!engaged(&device), "off after the second press");
}

/// Touches `control`, which must be on screen.
fn activate(device: &mut Device<Sim>, control: Control) {
    let regions = device.bridges().ui.view().hit_regions();
    let shown = (regions.iter()).any(|region| region.enabled && region.control == control);
    assert!(shown, "{control:?} is not on screen");
    device.push(Event::UiInput(UiInput::View(InputEvent::Activate(control))));
    settle(device);
}

/// A is held in Momentary when Copy Scene, Swap Scene or the Looper view opens: its release
/// still ends the press, once, and does nothing else there. After the view closes, A plays as
/// before. So do a stock Stomp hybrid (A is a stomp, the stock path) and an action of ALL
/// PRESETS (the Custom path).
#[test]
fn a_held_momentary_switch_ends_under_scene_copy_and_the_looper() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Plays {
        Stock,
        Hybrid,
        Custom,
    }
    #[derive(Debug, Clone, Copy)]
    enum View {
        Scenes(MenuAction),
        Looper,
    }
    for plays in [Plays::Stock, Plays::Hybrid, Plays::Custom] {
        for view in [
            View::Scenes(MenuAction::CopyScene),
            View::Scenes(MenuAction::SwapScene),
            View::Looper,
        ] {
            let case = format!("{plays:?}, {view:?}");
            let (mut device, _media) = boot();
            device.push(Event::Action(Action::SetMode(FootswitchMode::Stomp)));
            settle(&mut device);
            let bypass = SlotAction::Block {
                position: GridPosition::new(0, 2).unwrap(),
                target: BlockTarget::Bypass,
            };
            for edit in [
                ActionEdit::Set(bypass),
                ActionEdit::Mode(ModeKind::Momentary),
            ] {
                device.push(Event::Custom(CustomCommand::Slot {
                    scope: match plays {
                        Plays::Custom => LayoutScope::Global,
                        _ => LayoutScope::Preset,
                    },
                    page: 0,
                    slot: 0,
                    gesture: Gesture::Press,
                    edit: SlotEdit::Action { index: 0, edit },
                }));
                settle(&mut device);
            }
            if plays == Plays::Hybrid {
                let modes = vec![FootswitchMode::StompScene, FootswitchMode::Preset];
                device.push(Event::Action(Action::SetAllowedModes(modes)));
                settle(&mut device);
            }
            let custom = device.state().performance.footswitch.custom;
            assert_eq!(custom, plays != Plays::Hybrid, "{case}");

            let scene = |device: &Device<Sim>| {
                let current = device.state().current.as_ref().unwrap();
                current.deployment.scene()
            };
            let (start, playing) = (bypassed(&device), scene(&device));
            switch_a(&mut device, 1);
            assert_eq!(bypassed(&device), !start, "{case}: held");
            match view {
                View::Scenes(action) => {
                    activate(&mut device, Control::OpenMainMenu);
                    activate(&mut device, Control::Menu(action));
                }
                View::Looper => {
                    device.push(Event::UiInput(UiInput::Show(Screen::Looper)));
                    settle(&mut device);
                    assert!(device.state().looper_view, "{case}");
                }
            }
            assert_eq!(bypassed(&device), !start, "{case}: the view opened");
            let clipboard = device.state().perform.scene_clipboard;
            assert_eq!(clipboard.is_some(), matches!(view, View::Scenes(_)));
            switch_a(&mut device, 0);
            assert_eq!(bypassed(&device), start, "{case}: released");
            assert_eq!(device.state().performance.held, 0, "{case}");
            assert!(device.state().perform.held.is_empty(), "{case}");
            assert_eq!(device.state().perform.scene_clipboard, clipboard, "{case}");
            assert_eq!(scene(&device), playing, "{case}");

            match view {
                View::Scenes(_) => {
                    device.push(Event::Action(Action::SceneCopyMode(None)));
                    device.push(Event::UiInput(UiInput::Show(Screen::Grid)));
                }
                View::Looper => device.push(Event::UiInput(UiInput::Hide(Screen::Looper))),
            }
            settle(&mut device);
            assert_eq!(bypassed(&device), start, "{case}: closed");
            switch_a(&mut device, 1);
            assert_eq!(bypassed(&device), !start, "{case}: pressed again");
            switch_a(&mut device, 0);
            assert_eq!(bypassed(&device), start, "{case}: released again");
        }
    }
}
