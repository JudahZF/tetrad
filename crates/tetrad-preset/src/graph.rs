//! Free Grid records in presets (owned format, (O)).
//!
//! A Free Grid preset keeps its models, parameters, scenes, bypass records, stomps and ports in
//! their stock fields. [`TETRAD_GRID_FIELD`] adds the canvas cell and the stored core of each
//! block, the canvas cell of each Input and Output block and the wires. Stock CorOS never lists a Free Grid preset, so it does not read the
//! field. The field is UTF-8 JSON:
//!
//! ```json
//! {"version":1,
//!  "blocks":[{"row":0,"column":0,"cell":[1,2],"core":1}],
//!  "inputs":[{"lane":0,"cell":[0,0]}],
//!  "outputs":[{"lane":0,"cell":[11,0]}],
//!  "wires":[{"from":{"in":0},"to":{"row":0,"column":0},"level":[0.7692308]},
//!           {"from":{"row":0,"column":0},"to":{"out":0},"level":[…8 values…],"scene_mode":true}]}
//! ```
//!
//! `row` and `column` are the stock slot of a block; `cell` is `[column, row]` on the 12 × 6
//! canvas. `inputs` and `outputs` hold the Input and Output blocks on the canvas: at most one
//! per lane (0..=3); a lane without one has no wire to that end. A level is normalized with the stock Mixer level law (0.7692308 is 0 dB, 0 is
//! silence): one value for all scenes, or eight. This module checks the shape and the limits;
//! the engine checks the graph against the preset's blocks.

use serde::{Deserialize, Serialize};

pub use crate::model::TETRAD_GRID_FIELD;
use crate::{Error, Limits, Result, model::Preset, wire};

const VERSION: u32 = 1;
/// Largest field Tetrad reads: 32 blocks and 96 wires with eight levels each take about 16 KiB.
pub const MAX_FIELD_BYTES: usize = 64 * 1024;
const MAX_BLOCKS: usize = 32;
const MAX_WIRES: usize = 96;
const SCENES: usize = 8;
/// Lanes: one Input and one Output block each at most.
const LANES: usize = 4;

/// The Free Grid of one preset.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GridRecord {
    pub blocks: Vec<BlockRecord>,
    pub inputs: Vec<IoRecord>,
    pub outputs: Vec<IoRecord>,
    pub wires: Vec<WireRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockRecord {
    pub row: u8,
    pub column: u8,
    /// `[column, row]` on the canvas.
    pub cell: [u8; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<u8>,
}

/// An Input or Output block of a lane on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IoRecord {
    pub lane: u8,
    /// `[column, row]` on the canvas.
    pub cell: [u8; 2],
}

/// A wire end: `{"in":0}`, `{"out":0}` or a block's slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum EndRecord {
    Input {
        #[serde(rename = "in")]
        input: u8,
    },
    Output {
        #[serde(rename = "out")]
        output: u8,
    },
    Block {
        row: u8,
        column: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireRecord {
    pub from: EndRecord,
    pub to: EndRecord,
    /// One level for all scenes, or eight.
    pub level: Vec<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scene_mode: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    version: u32,
    blocks: Vec<BlockRecord>,
    inputs: Vec<IoRecord>,
    outputs: Vec<IoRecord>,
    wires: Vec<WireRecord>,
}

fn invalid(reason: impl std::fmt::Display) -> Error {
    Error::GridRecord(reason.to_string())
}

/// True when the preset holds a Free Grid field, readable or not.
pub fn is_free_grid(preset: &Preset) -> bool {
    wire::parse(preset.unknown.as_bytes(), Limits::default())
        .is_ok_and(|unknown| (unknown.fields.iter()).any(|f| f.number == TETRAD_GRID_FIELD))
}

/// The stored Free Grid, or `None` when the preset is a stock preset. A field that is too
/// large, malformed, of another version or wire type or over a limit gives
/// [`Error::GridRecord`].
pub fn read(preset: &Preset) -> Result<Option<GridRecord>> {
    if !is_free_grid(preset) {
        return Ok(None);
    }
    let bytes = (preset.unknown.bytes_field(TETRAD_GRID_FIELD))
        .ok_or_else(|| invalid("the field does not hold bytes"))?;
    decode(&bytes).map(Some)
}

fn decode(bytes: &[u8]) -> Result<GridRecord> {
    if bytes.len() > MAX_FIELD_BYTES {
        return Err(invalid(format!("{} bytes is above the limit", bytes.len())));
    }
    let field: Field = serde_json::from_slice(bytes).map_err(invalid)?;
    if field.version != VERSION {
        return Err(invalid(format!("version {} is not known", field.version)));
    }
    if field.blocks.len() > MAX_BLOCKS || field.wires.len() > MAX_WIRES {
        return Err(invalid("more than 32 blocks or 96 wires"));
    }
    for ios in [&field.inputs, &field.outputs] {
        // A known lane at most once also bounds the list to 4.
        let mut seen = [false; LANES];
        for io in ios {
            match seen.get_mut(usize::from(io.lane)) {
                Some(seen) if !*seen => *seen = true,
                _ => return Err(invalid(format!("lane {} is unknown or twice", io.lane))),
            }
        }
    }
    for wire in &field.wires {
        let count = wire.level.len();
        if count != 1 && count != SCENES {
            return Err(invalid(format!("a wire has {count} levels")));
        }
        if let Some(level) = wire.level.iter().find(|l| !(0.0..=1.0).contains(*l)) {
            return Err(invalid(format!("level {level} is outside 0..=1")));
        }
    }
    Ok(GridRecord {
        blocks: field.blocks,
        inputs: field.inputs,
        outputs: field.outputs,
        wires: field.wires,
    })
}

/// Writes the Free Grid. A stored field that already decodes to `record` keeps its bytes, so a
/// save without a change gives the same bytes. A record that [`read`] would refuse is not
/// written.
pub fn write(preset: &mut Preset, record: &GridRecord) -> Result<()> {
    if let Some(bytes) = preset.unknown.bytes_field(TETRAD_GRID_FIELD)
        && decode(&bytes).is_ok_and(|stored| stored == *record)
    {
        return Ok(());
    }
    let field = Field {
        version: VERSION,
        blocks: record.blocks.clone(),
        inputs: record.inputs.clone(),
        outputs: record.outputs.clone(),
        wires: record.wires.clone(),
    };
    let bytes = serde_json::to_vec(&field).map_err(invalid)?;
    decode(&bytes)?;
    preset
        .unknown
        .set_bytes_field(TETRAD_GRID_FIELD, Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset_with(json: &str) -> Preset {
        let mut preset = Preset::default();
        let bytes = json.as_bytes().to_vec();
        preset
            .unknown
            .set_bytes_field(TETRAD_GRID_FIELD, Some(bytes))
            .unwrap();
        preset
    }

    /// Lossless: a read and a write without a change keep the stored bytes, also when they
    /// are not in the form Tetrad writes (spaces, key order, a short float).
    #[test]
    fn a_save_without_a_change_gives_the_same_bytes() {
        let json = r#"{ "wires": [{"to": {"out": 0}, "from": {"row": 0, "column": 1},
            "level": [0.5, 0, 1, 1, 1, 1, 1, 1], "scene_mode": true},
            {"from": {"in": 0}, "to": {"row": 0, "column": 1}, "level": [0.7692308]}],
            "version": 1, "outputs": [{"cell": [11, 0], "lane": 0}],
            "inputs": [{"lane": 0, "cell": [0, 0]}],
            "blocks": [{"row": 0, "column": 1, "cell": [3, 2], "core": 1}] }"#;
        let mut preset = preset_with(json);
        let before = preset.to_bytes();
        let record = read(&preset).unwrap().unwrap();
        assert!(is_free_grid(&preset));
        assert_eq!(
            record.wires[1].from,
            EndRecord::Input { input: 0 },
            "an end with `in` is an input"
        );
        write(&mut preset, &record).unwrap();
        assert_eq!(preset.to_bytes(), before);
        // A changed record is written in Tetrad's form and reads back equal.
        let mut changed = record.clone();
        changed.blocks[0].core = Some(0);
        changed.inputs[0].cell = [0, 3];
        write(&mut preset, &changed).unwrap();
        assert_eq!(read(&preset).unwrap(), Some(changed.clone()));
        // A record that would not read back is refused and the stored one stays.
        let mut bad = changed.clone();
        bad.wires[1].level = vec![1.0, 1.0];
        assert!(write(&mut preset, &bad).is_err());
        assert_eq!(read(&preset).unwrap(), Some(changed));
    }

    /// A field that fails its check is an error, not a stock preset: Tetrad does not load it.
    #[test]
    fn a_bad_field_is_refused() {
        let io = r#""inputs":[{"lane":0,"cell":[0,0]}],"outputs":[{"lane":0,"cell":[11,0]}]"#;
        for json in [
            format!(r#"{{"version":2,"blocks":[],{io},"wires":[]}}"#),
            format!(
                r#"{{"version":1,"blocks":[],{io},"wires":[{{"from":{{"in":0}},"to":{{"out":0}},"level":[1,1]}}]}}"#
            ),
            format!(
                r#"{{"version":1,"blocks":[],{io},"wires":[{{"from":{{"in":0}},"to":{{"out":0}},"level":[1.5]}}]}}"#
            ),
            format!(r#"{{"version":1,"blocks":[{{"row":0,"column":0,"cell":[0,0],"x":1}}],{io},"wires":[]}}"#),
            // A wire end of two kinds.
            format!(
                r#"{{"version":1,"blocks":[],{io},"wires":[{{"from":{{"in":0,"row":0,"column":0}},"to":{{"out":0}},"level":[1]}}]}}"#
            ),
            // The Input and Output blocks: required, a known lane, each lane once.
            r#"{"version":1,"blocks":[],"wires":[]}"#.to_owned(),
            r#"{"version":1,"blocks":[],"inputs":[{"lane":4,"cell":[0,0]}],"outputs":[],"wires":[]}"#.to_owned(),
            r#"{"version":1,"blocks":[],"inputs":[],"outputs":[{"lane":1,"cell":[11,0]},{"lane":1,"cell":[11,1]}],"wires":[]}"#.to_owned(),
            r#"{"version":1,"blocks":[],"inputs":[{"lane":0,"cell":[0,0],"x":1}],"outputs":[],"wires":[]}"#.to_owned(),
        ] {
            assert!(
                matches!(read(&preset_with(&json)), Err(Error::GridRecord(_))),
                "{json}"
            );
        }
        let big = format!(
            r#"{{"version":1,"blocks":[],"inputs":[],"outputs":[],"wires":[],"pad":"{}"}}"#,
            " ".repeat(MAX_FIELD_BYTES)
        );
        assert!(read(&preset_with(&big)).is_err());
        // Field 7004 as a varint: present, so not a stock preset.
        let varint = Preset::decode(&[0xe0, 0xb5, 0x03, 0x01], Limits::default()).unwrap();
        assert!(matches!(read(&varint), Err(Error::GridRecord(_))));
        assert_eq!(read(&Preset::default()).unwrap(), None);
    }
}
