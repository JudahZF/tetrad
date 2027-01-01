//! (O) Check Tetrad's generic setup for the 4.2 additions with synthetic
//! values. This does not establish which hooks the stock firmware runs.

use tetrad_dsp_host::setup::drivers::media::{CabIrs, CaptureData};
use tetrad_dsp_host::setup::{
    Block, BlockBypass, DspWrite, Factory, MediaLibrary, ModelIdentity, ParamSetMode, SetupValue,
};
use tetrad_dsp_protocol::{DeploymentTarget, DspCore, ModuleSlot};
use tetrad_media::ir::IrSamples;

struct NoMedia;

impl MediaLibrary for NoMedia {
    fn plugin_id(&self, _: u32) -> Option<u32> {
        None
    }
    fn cab_irs(&self, _: &str) -> CabIrs {
        CabIrs::Missing
    }
    fn ir_product(&self, _: &str) -> Option<IrSamples> {
        None
    }
    fn capture(&self, _: &str) -> Option<CaptureData> {
        None
    }
}

/// (C) Model ID, category, parameter count and optional meter index from the
/// 4.2.0 Control catalog. These are the additions still using generic setup.
const GENERIC: [(u32, u32, u32, Option<u32>); 18] = [
    (1195, 1, 8, None),
    (1198, 1, 8, None),
    (1199, 1, 7, None),
    (1200, 1, 5, None),
    (3009, 3, 4, None),
    (4009, 4, 13, None),
    (5031, 5, 8, Some(7)),
    (5032, 5, 8, Some(7)),
    (5033, 5, 8, Some(7)),
    (5034, 5, 8, Some(7)),
    (7048, 7, 8, None),
    (7049, 7, 10, None),
    (8042, 8, 9, None),
    (8043, 8, 26, None),
    (9023, 9, 4, None),
    (16015, 16, 2, None),
    (18021, 18, 12, None),
    (30002, 30, 28, None),
];

#[test]
fn new_models_push_and_edit_their_writable_values_without_driver_tables() {
    let factory = Factory {
        tables: None,
        library: &NoMedia,
        mini: false,
    };
    let target = DeploymentTarget {
        core: DspCore::Core1,
        slot: ModuleSlot::try_from(2u32).unwrap(),
    };
    for (model_id, category, count, meter) in GENERIC {
        let identity = ModelIdentity {
            target,
            model_id,
            category,
            fx_loop_send: None,
        };
        let mut out = Vec::new();
        let mut block = Block::build(identity, &[], &factory, &mut out).unwrap();
        assert!(
            out.is_empty() && block.driver_kind().is_none(),
            "model {model_id}"
        );
        let bypass = BlockBypass::default();
        let mut expected = vec![DspWrite::Bypass {
            target,
            state: bypass.state(),
        }];
        let mut values = Vec::new();
        for index in 0..count {
            if Some(index) == meter {
                values.push(SetupValue::Meter);
                continue;
            }
            let value_bits = ((index + 1) as f32 / 32.0).to_bits();
            values.push(SetupValue::Float(value_bits));
            expected.push(DspWrite::Parameter {
                target,
                index,
                value_bits,
            });
        }
        // The engine appends MUTE and BYPASS. (I) It gives none of these
        // models a separate sidechain receive router.
        values.extend([SetupValue::Float(0); 2]);
        block.push(&values, bypass, None, &mut out).unwrap();
        assert_eq!(out, expected, "push for model {model_id}");
        out.clear();
        for (index, &value) in (0..count).zip(&values) {
            block
                .edit(index, value, ParamSetMode::Live, &mut out)
                .unwrap();
        }
        assert_eq!(out, expected[1..], "edits for model {model_id}");
    }
}
