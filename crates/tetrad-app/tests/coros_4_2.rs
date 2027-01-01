//! (O) CorOS 4.2.0 in a separate process so the firmware selection stays
//! local to these tests. The ignored test uses a private stock Control
//! catalog and resource report. No audio model or stock data is included.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tetrad_app::device::control::Control;
use tetrad_app::device::services::Licences;
use tetrad_app::device::{Current, Effect, State, preset};
use tetrad_catalog::{Catalog, KernelCost, ModuleStats, Specs};
use tetrad_control::codecs::{
    ConnectionMessage, ControlMessage, CortexMessageType, KeepAliveMessage, MessageAction,
    ModelRepoMessage, ModuleStatsItem, ModuleStatsMessage,
};
use tetrad_control::link::LinkLimits;
use tetrad_control::{Envelope, Reassembler};
use tetrad_engine::{
    CORE_TEMPLATE, Column, ModelId, PlanOp, Row, SceneIndex, SidechainSource, Site, Update,
};
use tetrad_firmware::Firmware;
use tetrad_hal::platform::{Platform, Product};
use tetrad_preset::{Limits, Model, ModelCatalog, Preset, PresetDocument, Slot};
use tetrad_settings::device::{DeviceSettings, Hardware};

mod common;

/// (C) IDs present in the 4.2.0 catalog and absent in 4.1.1.
const NEW_MODELS: [u32; 18] = [
    1195, 1198, 1199, 1200, 3009, 4009, 5031, 5032, 5033, 5034, 7048, 7049, 8042, 8043, 9023,
    16015, 18021, 30002,
];

fn select_42() -> &'static tetrad_firmware::Profile {
    let profile = Firmware::V4_2_0.profile().unwrap();
    tetrad_dsp_host::setup::tables::check_zenui_vas(profile).unwrap();
    tetrad_firmware::select(profile).unwrap();
    profile
}

/// (C) ModuleStats reports module costs and the capacity *after* the kernel.
/// The planner takes the cost of the kernel and subtracts it from its template.
fn resources(row: &ModuleStatsItem) -> ModuleStats {
    ModuleStats {
        cpu: row.cpu_percent.unwrap_or_default(),
        dm_heap: row.dm_heap_bytes.unwrap_or_default(),
        pm_heap: row.pm_heap_bytes.unwrap_or_default(),
        sd_heap: row.sd_heap_bytes.unwrap_or_default(),
        dmda: row.dmda_bytes.unwrap_or_default(),
        pmda: row.pmda_bytes.unwrap_or_default(),
        pmco: row.pmco_bytes.unwrap_or_default(),
        edma: row.edma_percent.unwrap_or_default(),
        singletons: row.singletons.unwrap_or_default().try_into().unwrap(),
        latency: row.latency.unwrap_or_default().try_into().unwrap(),
        reuse_pmco: row.reuse_pmco.unwrap_or_default(),
        has_sidechain: row.has_sidechain.unwrap_or_default(),
    }
}

/// Send a simulated READ through Tetrad's device link. Rebuild the valid IDs
/// and size comparisons from the catalog and costs, without using the stock
/// reply's valid IDs or comparisons as inputs.
fn reported_stats(specs: Specs) -> (Specs, ModuleStatsMessage) {
    let limits = LinkLimits::default().payload;
    let (settings, _) =
        DeviceSettings::load(&common::Settings::default(), Hardware::QuadCortex).unwrap();
    let mut state = State::new(Product::QuadCortex, Platform::QcOriginal, settings);
    state.specs = Some(specs);
    let mut control = Control::new();
    control.set_model_repo(b"<Models/>").unwrap();
    let reports = |message: ControlMessage| {
        Envelope {
            message_type: message.message_type() as u32,
            transform: 0,
            decompress: 0,
            opaque: [0; 2],
            payload: message.encode(limits).unwrap(),
        }
        .reports(tetrad_control::Limits::default())
        .unwrap()
    };
    for message in [
        ControlMessage::KeepAlive(KeepAliveMessage {
            action: Some(MessageAction::Update.into()),
            is_online: Some(true),
            ..Default::default()
        }),
        ControlMessage::ModelRepo(ModelRepoMessage {
            action: Some(MessageAction::Read.into()),
            ..Default::default()
        }),
        ControlMessage::Connection(ConnectionMessage {
            connected: Some(true),
            ..Default::default()
        }),
    ] {
        for report in reports(message) {
            control
                .on_report(&report, &mut state, Duration::ZERO)
                .unwrap();
        }
    }
    assert!(control.connected());
    let read = ControlMessage::ModuleStats(ModuleStatsMessage {
        action: Some(MessageAction::Read.into()),
        ..Default::default()
    });
    let mut output = Reassembler::new(tetrad_control::Limits::default());
    let mut reply = None;
    for report in reports(read) {
        for effect in control
            .on_report(&report, &mut state, Duration::ZERO)
            .unwrap()
        {
            if let Effect::ControlReport(report) = effect
                && let Some(frame) = output.push(&report[..]).unwrap()
            {
                assert_eq!(frame.message_type, CortexMessageType::ModuleStats as u32);
                let payload = if frame.decompress == 0 {
                    frame.payload
                } else {
                    let mut plain = Vec::new();
                    flate2::read::GzDecoder::new(&frame.payload[..])
                        .take(limits.max_payload_bytes as u64 + 1)
                        .read_to_end(&mut plain)
                        .unwrap();
                    plain
                };
                let message = ModuleStatsMessage::decode(&payload, limits)
                    .unwrap()
                    .message;
                assert!(reply.replace(message).is_none());
            }
        }
    }
    (
        state.specs.take().unwrap(),
        reply.expect("ModuleStats reply"),
    )
}

#[test]
fn size_comparisons_include_replaced_models_but_skip_hidden_models() {
    select_42();
    let models = "<Models><Category id='7' name='Test'>\
        <Model id='7001' name='First' blob='a'/>\
        <Model id='7002' name='Second' blob='b' replaces='7001'/>\
        <Model id='7003' name='Third' blob='c' hidden='true'/>\
    </Category></Models>";
    let mut report = String::from("<ModuleReport>");
    for id in 7001..=7003 {
        report.push_str(&format!(
            "<Module id='{id}' name='Test' category='7'>\
            <Test name='Stimulus High' avg='{cpu}'/></Module>",
            cpu = id - 7000
        ));
    }
    report.push_str("</ModuleReport>");
    let specs = Specs::resolve(&Catalog::parse(models, &report).unwrap()).unwrap();
    let (_, reply) = reported_stats(specs);
    let [first, second] = reply.size_relations.as_slice() else {
        panic!("unexpected comparisons: {:?}", reply.size_relations);
    };
    assert_eq!((first.id, second.id), (Some(7001), Some(7002)));
    assert_eq!(first.relations.as_ref().unwrap().larger_models, [7002]);
    assert_eq!(second.relations.as_ref().unwrap().smaller_models, [7001]);
}

fn specs(root: &Path) -> Specs {
    let xml = fs::read_to_string(root.join("ModelRepo.xml")).unwrap();
    let mut specs = Specs::resolve(&Catalog::parse(&xml, "<ModuleReport/>").unwrap()).unwrap();
    let bytes = fs::read(root.join("ModuleStats.pb")).unwrap();
    let limits = LinkLimits::default().payload;
    let mut reply = ModuleStatsMessage::decode(&bytes, limits).unwrap().message;
    assert_eq!(reply.action, Some(MessageAction::Update.into()));
    assert!(reply.encode(limits).unwrap() == bytes);
    assert_eq!(specs.models.len(), 651);
    assert_eq!(
        reply
            .valid_id
            .iter()
            .filter(|r| r.valid == Some(true))
            .count(),
        636
    );
    assert_eq!(reply.core_stats.len(), 4);
    for row in &reply.core_stats {
        let core = row.id.unwrap_or_default();
        let cap = resources(row);
        let cost = KernelCost {
            core,
            cpu: CORE_TEMPLATE.cpu - cap.cpu,
            dm_heap: CORE_TEMPLATE.dm_heap - cap.dm_heap,
            pm_heap: CORE_TEMPLATE.pm_heap - cap.pm_heap,
            sd_heap: CORE_TEMPLATE.sd_heap - cap.sd_heap,
        };
        assert!(core < 4 && specs.kernels.insert(core, cost).is_none());
    }
    let budgets = tetrad_engine::budgets(&specs);
    for row in &reply.core_stats {
        let budget = budgets[row.id.unwrap_or_default() as usize];
        assert_eq!(
            ModuleStats {
                reuse_pmco: true,
                ..budget
            },
            resources(row)
        );
    }
    let mut costs = BTreeMap::new();
    for row in &reply.stats {
        let id = row.id.unwrap();
        let spec = specs.model(id).unwrap();
        assert_eq!(
            row.has_internal_sidechain.unwrap_or_default(),
            spec.has_internal_sidechain(),
            "model {id}"
        );
        assert!(costs.insert(id, resources(row)).is_none());
    }
    for id in NEW_MODELS {
        assert!(costs.contains_key(&id));
        assert!(
            reply
                .valid_id
                .iter()
                .any(|row| row.id == Some(id) && row.valid == Some(true))
        );
    }
    for model in specs.models.values_mut() {
        model.report_row = costs.contains_key(&model.id);
        // Match Specs::resolve. Some clones have their own CPU and heap
        // measurements, even when there is no measurement for the base.
        let cost = costs
            .get(&model.id)
            .or_else(|| model.clones.first().and_then(|id| costs.get(id)));
        if let Some(cost) = cost {
            model.stats = Some(*cost);
        }
    }
    let (specs, produced) = reported_stats(specs);
    assert_eq!(reply.size_relations.len(), 394);
    reply.stats.sort_by_key(|row| row.id);
    reply.size_relations.sort_by_key(|row| row.id);
    reply.valid_id.sort_by_key(|row| row.id);
    assert_eq!(produced.core_stats, reply.core_stats);
    assert_eq!(produced.stats.len(), reply.stats.len());
    for (ours, stock) in produced.stats.iter().zip(&reply.stats) {
        assert_eq!(ours, stock);
    }
    assert_eq!(produced.valid_id.len(), reply.valid_id.len());
    assert_eq!(produced.size_relations.len(), reply.size_relations.len());
    for (ours, stock) in produced.valid_id.iter().zip(&reply.valid_id) {
        assert_eq!(ours, stock);
    }
    for (ours, stock) in produced.size_relations.iter().zip(&reply.size_relations) {
        assert_eq!(ours, stock);
    }
    specs
}

/// A fresh preset for one model, including the catalog's own defaults.
fn single_block(specs: &Specs, id: u32) -> Preset {
    let catalog = preset::DeviceCatalog(specs);
    let mut fresh = Preset::new_default(tetrad_firmware::running().version, &catalog).unwrap();
    let params = catalog.model(id).unwrap().params;
    let block = Model::block(id, params.into_iter().map(|p| p.default));
    fresh
        .insert_block(Slot { row: 0, column: 1 }, block, &catalog)
        .unwrap();
    fresh
}

/// (O) The stock catalog can list a plugin even when the unit has no licence.
/// A locked block must survive export, but contribute no DSP model or sidechain.
fn check_locked_blocks(specs: &Specs) {
    let dormant = preset::dormant_models(specs, &Licences::default());
    let mut count = 0;
    for model in specs.models.values().filter(|m| m.plugin_id.is_some()) {
        let id = model.id;
        assert!(dormant.contains(&ModelId(id)), "model {id} stayed active");
        let fresh = single_block(specs, id);
        let ready = preset::prepare(fresh, specs, true, None, dormant.clone())
            .unwrap_or_else(|error| panic!("locked model {id}: {error}"));
        let plan = ready.deployment.plan();
        assert!(plan.blocks.is_empty() && plan.sidechains.is_empty());
        assert!(plan.cores.iter().all(|core| core.blobs.is_empty()));
        let exported = preset::exported(&ready.preset, specs).unwrap();
        assert_eq!(exported.chains[0].models[1].hash, Some(id));
        count += 1;
    }
    assert_eq!(count, 181);
}

/// Exercise the device's preset editor with the QC's catalog. The last scene
/// gets edits and bypass, while the other seven must keep the original values.
fn check_additions(specs: &Specs) {
    let dormant = preset::dormant_models(specs, &Licences::default());
    let slot = tetrad_engine::Slot {
        row: Row::new(0).unwrap(),
        column: Column::new(1).unwrap(),
    };
    let site = Site::Slot(slot);
    let stored = Slot { row: 0, column: 1 };
    let last = SceneIndex::new(7).unwrap();
    let (mut writes, mut meters, mut internal) = (0, 0, 0);
    for id in NEW_MODELS {
        let spec = specs.model(id).unwrap();
        let mut fresh = single_block(specs, id);
        let block = fresh.block_mut(stored).unwrap();
        for (param, info) in block.params.iter_mut().zip(&spec.parameters) {
            if !info.kind.is_meter() {
                param.set_scene_mode(true, 0).unwrap();
            }
        }
        fresh
            .block_bypass_mut(stored)
            .unwrap()
            .set_scene_mode(true, 0)
            .unwrap();
        let ready = preset::prepare(fresh, specs, true, None, dormant.clone())
            .unwrap_or_else(|error| panic!("model {id}: {error}"));
        let plan = ready.deployment.plan();
        assert!(
            plan.cores
                .iter()
                .flat_map(|core| &core.blobs)
                .any(|load| load.model.0 == id),
            "model {id} missing from plan"
        );
        let at = plan.block(slot).unwrap();
        let initial = plan.slot(at).unwrap().values.clone();
        let mut current = Current {
            path: None,
            preset: ready.preset,
            migration: ready.migration,
            deployment: ready.deployment,
        };
        current.deployment.select_scene(last);
        for p in &spec.parameters {
            let index = p.index;
            if p.kind.is_meter() {
                meters += 1;
                assert!(
                    preset::set_parameter(&mut current, specs, site, index, 0.5).is_err(),
                    "model {id} meter {index} accepted a write"
                );
                continue;
            }
            let selector = spec.sidechain.is_some_and(|s| s.source_param == index);
            let value = if selector {
                // Follow Input, the first nonzero step in an empty lane.
                1.0 / 13.0
            } else if p.default_normalized() > 0.5 {
                0.0
            } else {
                1.0
            };
            let Update::Ops(ops) =
                preset::set_parameter(&mut current, specs, site, index, value).unwrap()
            else {
                panic!("model {id} parameter {index} triggered a recompile");
            };
            assert!(
                ops.contains(&PlanOp::SetParam { at, index, value }),
                "model {id} parameter {index}"
            );
            writes += 1;
            if selector {
                assert!(spec.has_internal_sidechain());
                let [sink] = current.deployment.plan().sidechains.as_slice() else {
                    panic!("expected one sidechain for model {id}");
                };
                assert_eq!(sink.router, None);
                assert_eq!(
                    sink.scenes[last.index()].source,
                    SidechainSource::FollowInput
                );
                assert!(ops.contains(&PlanOp::Sidechain {
                    sink: at,
                    scene: sink.scenes[last.index()]
                }));
                internal += 1;
            }
        }
        preset::set_bypass(&mut current, specs, site, true).unwrap();
        let saved = preset::exported(&current.preset, specs).unwrap().to_bytes();
        let document = PresetDocument::parse(&saved, Limits::default()).unwrap();
        let read = Preset::try_from(&document).unwrap();
        let mut loaded = preset::prepare(read, specs, true, None, dormant.clone())
            .unwrap()
            .deployment;
        assert!(
            current.deployment.plan() == loaded.plan(),
            "model {id} changed on reload"
        );
        for scene in 0..8 {
            let scene = SceneIndex::new(scene).unwrap();
            let Update::Ops(ops) = loaded.select_scene(scene) else {
                panic!("scene change recompiled model {id}");
            };
            assert!(ops.contains(&PlanOp::SetBypass {
                at,
                bypassed: scene == last
            }));
            assert!(
                !ops.iter()
                    .any(|op| matches!(op, PlanOp::SidechainActive { .. }))
            );
            for p in &spec.parameters {
                let value = preset::stored_parameter(&current.preset, site, p.index, scene.index())
                    .unwrap();
                if scene != last || p.kind.is_meter() {
                    assert_eq!(value, initial[p.index as usize].at(scene));
                }
                let planned = ops.iter().find_map(|op| match *op {
                    PlanOp::SetParam {
                        at: target,
                        index,
                        value,
                    } if target == at && index == p.index => Some(value),
                    _ => None,
                });
                assert_eq!(
                    planned,
                    (!p.kind.is_meter()).then_some(value),
                    "model {id}, scene {scene:?}, parameter {}",
                    p.index
                );
            }
        }
    }
    assert_eq!((writes, meters, internal), (172, 4, 7));
}

#[test]
#[ignore = "needs TETRAD_COROS_420_CORPUS with stock Control exports and factory presets"]
fn stock_42_presets_round_trip_and_fit_the_reported_cores() {
    let root = PathBuf::from(std::env::var_os("TETRAD_COROS_420_CORPUS").unwrap());
    select_42();
    let specs = specs(&root);
    let dormant = preset::dormant_models(&specs, &Licences::default());
    // Factory presets need not use every new model or licensed plugin.
    check_additions(&specs);
    check_locked_blocks(&specs);
    let mut files: Vec<_> = fs::read_dir(root.join("Factory Library"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pb"))
        .collect();
    assert_eq!(files.len(), 262);
    files.sort();
    if root.join("current.pb").is_file() {
        files.push(root.join("current.pb"));
    }
    let mut previous = None;
    let mut failures = BTreeMap::new();
    for path in &files {
        let bytes = fs::read(path).unwrap();
        let document = PresetDocument::parse(&bytes, Limits::default()).unwrap();
        let preset = Preset::try_from(&document).unwrap();
        assert!(document.to_bytes() == bytes);
        assert!(
            preset.to_bytes() == bytes,
            "typed re-encoding changed a preset"
        );
        match preset::prepare(preset, &specs, true, previous.as_ref(), dormant.clone()) {
            Ok(ready) => {
                assert!(ready.migration.unknown_blocks.is_empty());
                assert!(ready.missing.is_empty());
                for (site, instance) in ready.deployment.layout().sites() {
                    if dormant.contains(&instance.model) {
                        assert!(ready.deployment.dsp_layout().instance(site).is_none());
                    }
                }
                previous = Some(ready.deployment);
            }
            Err(error) => *failures.entry(error.to_string()).or_insert(0) += 1,
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
