//! (O) Convert to Free Grid: a stock layout as a graph with the connections its rows give.
//!
//! Rows run in series; a pair splits at its split column and mixes at its mix column; a row
//! that feeds the next row (`NEXT_ROW_*`) wires its last block to the first block of the fed
//! row. Splitter (Balance, A/B) and Mixer levels become wire levels per scene, and a bypassed
//! Mixer mutes path B (`0x514378`; in a pair with no mix, the B output, `0x5147cc`). A wire that
//! passes a split and a mix with no block between them takes both levels (the dB values add);
//! a sum above the top wire level, or at or below −40 dB, is refused. A Crossover splitter is
//! refused, and so are a Balance side at or below −40 dB that is not silent (no wire level holds
//! it), a sidechain selector whose source the canvas columns would put after its sink, and a
//! next-row feed with a lane control that a wire loses ([`check_feeds`]).
//!
//! Each wired lane gets its Input block in canvas column 0 and its Output block in the last
//! column, both in the lane's canvas row. A block's canvas column is its depth on the longest
//! path from an input (1 for a block next to an input); its canvas row is its stock row. So the
//! blocks have columns 1..=10 and no two things share a cell. The converted layout has no split
//! or mix point and no next-row output.

use tetrad_catalog::{ModelSpec, Specs};

use super::{CANVAS_COLUMNS, Cell, Graph, Node, WIRE_UNITY, Wire};
use crate::gate::INPUT_GAIN;
use crate::junction::{SplitterType, check_models, splitter_type};
use crate::plan::CompileError;
use crate::routing::{
    LaneSink, LaneSource, RouteError, RoutingGraph, all_slots, remap_sidechain_sources,
};
use crate::{
    COLUMNS, Column, Instance, Layout, ModelId, OutputPort, Pair, PairLayout, ROWS, Row, SCENES,
    SceneIndex, Site, Slot, route,
};

/// A converted preset: the layout without junctions, and its graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    pub layout: Layout,
    pub graph: Graph,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ConvertError {
    #[error(transparent)]
    Route(#[from] RouteError),
    #[error("{0:?} pair has a Crossover splitter; a wire cannot split by frequency")]
    Crossover(Pair),
    #[error("{site:?} model {model:?} has no recovered junction mapping")]
    Junction { site: Site, model: ModelId },
    #[error("{site:?} parameter {index} has a value that a wire level cannot hold")]
    Unsupported { site: Site, index: u32 },
    #[error("The preset is too wide for the canvas with its Input and Output blocks.")]
    TooWide,
    #[error("two paths go from {from:?} to {to:?}")]
    Parallel { from: Node, to: Node },
    #[error("the Splitter and Mixer levels of the {0:?} pair add up to a level no wire can hold")]
    LevelRange(Pair),
    #[error("the sidechain source {from:?} of {sink:?} would no longer be selectable")]
    SidechainSource { sink: Slot, from: Slot },
}

/// The stock Mixer level law of the sender (tetrad-dsp-host `preblock`, `0x582450`): 0 is
/// silence, else `10^((52·v − 40)/20)`.
fn router_level(value: f32) -> f32 {
    if value == 0.0 {
        0.0
    } else {
        10_f32.powf(value.mul_add(52.0, -40.0) * 0.05)
    }
}

/// The stock Balance law (`0x582278`): `fma(x, x·−0.8317831, x·1.831783)`.
fn balance(x: f32) -> f32 {
    x.mul_add(x * -0.831_783_1, x * 1.831_783)
}

/// The wire level whose [`router_level`] is nearest to `gain`: the inverse law, then a search
/// of the nearest floats. `None` at or below −40 dB, except silence: no wire level holds it.
fn level_of(gain: f32) -> Option<f32> {
    if gain <= 0.0 || !gain.is_finite() {
        return Some(0.0);
    }
    let estimate = ((20.0 * gain.log10() + 40.0) / 52.0).clamp(0.0, 1.0);
    if estimate == 0.0 {
        return None;
    }
    let mut best = estimate;
    let mut candidate = estimate;
    for _ in 0..8 {
        candidate = f32::from_bits(candidate.to_bits() - 1);
        if (router_level(candidate) - gain).abs() < (router_level(best) - gain).abs() {
            best = candidate;
        }
    }
    candidate = estimate;
    for _ in 0..8 {
        candidate = f32::from_bits(candidate.to_bits() + 1);
        if candidate > 1.0 {
            break;
        }
        if (router_level(candidate) - gain).abs() < (router_level(best) - gain).abs() {
            best = candidate;
        }
    }
    Some(best)
}

/// Two levels in series: their dB values add. `None` when no wire level holds the sum: above
/// the top, or at or below −40 dB (a wire level of 0 is silence).
fn combine(a: f32, b: f32) -> Option<f32> {
    if a == WIRE_UNITY {
        Some(b)
    } else if b == WIRE_UNITY {
        Some(a)
    } else if a == 0.0 || b == 0.0 {
        Some(0.0)
    } else {
        let sum = a + b - WIRE_UNITY;
        (sum > 0.0 && sum <= 1.0).then_some(sum)
    }
}

/// A source on its way to the next node, with the levels of the junctions it passed.
#[derive(Debug, Clone, Copy)]
struct Source {
    node: Node,
    level: [f32; SCENES],
    scene_mode: bool,
}

impl Source {
    fn of(node: Node) -> Self {
        Self {
            node,
            level: [WIRE_UNITY; SCENES],
            scene_mode: false,
        }
    }
}

/// The two levels of a junction per scene, and its scene mode.
#[derive(Debug, Clone, Copy)]
struct Sides {
    a: [f32; SCENES],
    b: [f32; SCENES],
    scene_mode: bool,
}

/// `sources` through a junction side of `pair` with `level`; refused when two levels in
/// series cannot be one wire level.
fn apply(
    pair: Pair,
    sources: &[Source],
    level: &[f32; SCENES],
    scene_mode: bool,
) -> Result<Vec<Source>, ConvertError> {
    (sources.iter())
        .map(|source| {
            let mut combined = [WIRE_UNITY; SCENES];
            for (scene, out) in combined.iter_mut().enumerate() {
                *out = combine(source.level[scene], level[scene])
                    .ok_or(ConvertError::LevelRange(pair))?;
            }
            Ok(Source {
                level: combined,
                scene_mode: source.scene_mode || scene_mode,
                ..*source
            })
        })
        .collect()
}

fn scenes() -> impl Iterator<Item = SceneIndex> {
    (0..SCENES as u8).filter_map(|scene| SceneIndex::new(scene).ok())
}

/// Parameters a wire cannot hold must stay at their defaults.
fn defaults_only(
    site: Site,
    instance: &Instance,
    spec: Option<&ModelSpec>,
    held: &[u32],
) -> Result<(), ConvertError> {
    for (index, value) in instance.params.iter().enumerate() {
        let index = index as u32;
        if held.contains(&index) {
            continue;
        }
        let default = (spec.and_then(|spec| spec.parameter(index)))
            .map(|parameter| parameter.default_normalized());
        if scenes().any(|scene| Some(value.at(scene)) != default) {
            return Err(ConvertError::Unsupported { site, index });
        }
    }
    Ok(())
}

fn splitter_sides(specs: &Specs, pair: Pair, splitter: &Instance) -> Result<Sides, ConvertError> {
    let site = Site::Splitter(pair);
    let spec = specs.model(splitter.model.0);
    // TYPE, BALANCE and the two levels are held; FREQUENCY and MODE only act on a crossover.
    defaults_only(site, splitter, spec, &[0, 2, 3, 4, 5, 6])?;
    let param = |index: usize, scene| splitter.params.get(index).map_or(0.0, |v| v.at(scene));
    let mut sides = Sides {
        a: [WIRE_UNITY; SCENES],
        b: [WIRE_UNITY; SCENES],
        scene_mode: (splitter.scene_mode.iter().take(5)).any(|&mode| mode),
    };
    for scene in scenes() {
        let (a, b) = match splitter_type(specs, splitter, scene) {
            Some(SplitterType::Balance) => {
                let x = param(2, scene);
                let level =
                    |x| level_of(balance(x)).ok_or(ConvertError::Unsupported { site, index: 2 });
                (level(1.0 - x)?, level(x)?)
            }
            Some(SplitterType::AB) => (param(3, scene), param(4, scene)),
            Some(SplitterType::Crossover) => return Err(ConvertError::Crossover(pair)),
            None => return Err(ConvertError::Unsupported { site, index: 0 }),
        };
        sides.a[scene.index()] = a;
        sides.b[scene.index()] = b;
    }
    sides.scene_mode |= varies(&sides.a) || varies(&sides.b);
    Ok(sides)
}

fn varies(levels: &[f32; SCENES]) -> bool {
    levels.iter().any(|&level| level != levels[0])
}

fn mixer_sides(specs: &Specs, pair: Pair, mixer: &Instance) -> Result<Sides, ConvertError> {
    let site = Site::Mixer(pair);
    defaults_only(site, mixer, specs.model(mixer.model.0), &[0, 2])?;
    let param = |index: usize, scene| mixer.params.get(index).map_or(0.0, |v| v.at(scene));
    let mut sides = Sides {
        a: [WIRE_UNITY; SCENES],
        b: [WIRE_UNITY; SCENES],
        scene_mode: mixer.bypass_scene_mode
            || (mixer.scene_mode.iter().enumerate())
                .any(|(index, &mode)| mode && (index == 0 || index == 2)),
    };
    for scene in scenes() {
        sides.a[scene.index()] = param(0, scene);
        sides.b[scene.index()] = if mixer.bypass.at(scene) {
            0.0
        } else {
            param(2, scene)
        };
    }
    sides.scene_mode |= varies(&sides.a) || varies(&sides.b);
    Ok(sides)
}

/// The lane controls that stock applies on a next-row feed and a wire does not hold must be
/// neutral in each scene: VOLUME (0 dB) and PAN (center) of the feeding lane (`0x581de0`), its
/// SOLO (off: it silences the other lanes, `0x2e1ab0`) and INPUT GAIN (0 dB) of the fed lane
/// (`0x581a78`). Stock ignores MUTE of a feeding lane and the gate of a fed lane.
fn check_feeds(layout: &Layout, routing: &RoutingGraph) -> Result<(), ConvertError> {
    for row in (0..ROWS as u8).filter_map(|row| Row::new(row).ok()) {
        let feeds = matches!(routing.sinks[row.index()], LaneSink::NextRow { .. });
        let fed = matches!(routing.sources[row.index()], LaneSource::NextRow { .. });
        for (applied, site, index, neutral) in [
            (feeds, Site::OutputControl(row), 0, WIRE_UNITY),
            (feeds, Site::OutputControl(row), 1, 0.5),
            (feeds, Site::OutputControl(row), 3, 0.0),
            (fed, Site::InputControl(row), INPUT_GAIN, 0.5),
        ] {
            let value = (layout.instance(site)).and_then(|i| i.params.get(index as usize));
            // 0.0001 is 0.005 dB: the rounding of a stored value.
            let changed = |at: f32| (at - neutral).abs() > 1e-4;
            if applied && value.is_some_and(|value| scenes().any(|s| changed(value.at(s)))) {
                return Err(ConvertError::Unsupported { site, index });
            }
        }
    }
    Ok(())
}

struct Builder<'a> {
    layout: &'a Layout,
    graph: Graph,
    /// Per block its canvas column (inputs are column 0).
    column: std::collections::BTreeMap<Node, u8>,
}

impl Builder<'_> {
    fn connect(&mut self, sources: &[Source], to: Node) -> Result<(), ConvertError> {
        for source in sources {
            if self
                .graph
                .wires
                .iter()
                .any(|wire| (wire.from, wire.to) == (source.node, to))
            {
                return Err(ConvertError::Parallel {
                    from: source.node,
                    to,
                });
            }
            let level = crate::layout::collapse(source.level);
            self.graph.wires.push(Wire {
                from: source.node,
                to,
                scene_mode: source.scene_mode,
                level,
            });
        }
        if let Node::Block(slot) = to {
            let column = (sources.iter())
                .map(|source| self.column.get(&source.node).copied().unwrap_or(0))
                .max()
                .unwrap_or(0)
                + 1;
            // The last column is for the Output blocks.
            if column >= CANVAS_COLUMNS - 1 {
                return Err(ConvertError::TooWide);
            }
            let cell =
                Cell::new(column, slot.row.index() as u8).map_err(|_| ConvertError::TooWide)?;
            self.column.insert(to, column);
            self.graph
                .blocks
                .insert(slot, super::BlockNode { cell, core: None });
        }
        Ok(())
    }

    /// Wires the blocks of `row` in column order from `sources`; returns the row's end.
    fn row(&mut self, row: Row, mut sources: Vec<Source>) -> Result<Vec<Source>, ConvertError> {
        for column in 0..COLUMNS as u8 {
            let Ok(column) = Column::new(column) else {
                continue;
            };
            let slot = Slot { row, column };
            if self.layout.instance(Site::Slot(slot)).is_some() {
                let node = Node::Block(slot);
                self.connect(&sources, node)?;
                sources = vec![Source::of(node)];
            }
        }
        Ok(sources)
    }
}

/// Converts a stock layout to a Free Grid. The result compiles with [`super::compile_graph`];
/// [`super::GraphFit::from_plan`] of the stock plan keeps the stock cores.
pub fn convert_layout(layout: &Layout, specs: &Specs) -> Result<Converted, ConvertError> {
    let routing = route(layout, specs)?;
    check_feeds(layout, &routing)?;
    check_models(layout).map_err(|error| match error {
        CompileError::Junction { site, model } => ConvertError::Junction { site, model },
        _ => ConvertError::Unsupported {
            site: Site::Splitter(Pair::Upper),
            index: 0,
        },
    })?;
    let mut builder = Builder {
        layout,
        graph: Graph::default(),
        column: std::collections::BTreeMap::new(),
    };
    let mut ends: [Vec<Source>; ROWS] = Default::default();
    for pair in Pair::ALL {
        let (master, slave) = (pair.master(), pair.slave());
        let junctions = layout.pair(pair);
        let split = match (junctions.split, &junctions.splitter) {
            (Some(column), Some(splitter)) => {
                Some((column, splitter_sides(specs, pair, splitter)?))
            }
            _ => None,
        };
        let merge = match (junctions.merge, &junctions.mixer) {
            (Some(column), Some(mixer)) => Some((column, mixer_sides(specs, pair, mixer)?)),
            _ => None,
        };
        let lane_sources = |row: Row, ends: &[Vec<Source>; ROWS]| match routing.sources[row.index()]
        {
            LaneSource::NextRow { upper, lower } => {
                let mut sources = Vec::new();
                if upper {
                    sources.extend(ends[0].iter().copied());
                }
                if lower {
                    sources.extend(ends[1].iter().copied());
                }
                sources
            }
            _ => vec![Source::of(Node::Input(row))],
        };
        let mut sources = lane_sources(master, &ends);
        let mut slave_sources = lane_sources(slave, &ends);
        let mut slave_end = None;
        for column in 0..COLUMNS as u8 {
            let Ok(column) = Column::new(column) else {
                continue;
            };
            if let Some((at, sides)) = split
                && at == column
            {
                slave_sources = apply(pair, &sources, &sides.b, sides.scene_mode)?;
                sources = apply(pair, &sources, &sides.a, sides.scene_mode)?;
            }
            let slot = Slot {
                row: master,
                column,
            };
            if layout.instance(Site::Slot(slot)).is_some() {
                let node = Node::Block(slot);
                builder.connect(&sources, node)?;
                sources = vec![Source::of(node)];
            }
            if let Some((at, sides)) = merge
                && at == column
            {
                let end = builder.row(slave, std::mem::take(&mut slave_sources))?;
                sources = apply(pair, &sources, &sides.a, sides.scene_mode)?;
                sources.extend(apply(pair, &end, &sides.b, sides.scene_mode)?);
                slave_end = Some(Vec::new());
            }
        }
        let slave_end = match slave_end {
            Some(merged) => merged,
            None => {
                let end = builder.row(slave, slave_sources)?;
                // A split-only pair: its stored Mixer's bypass mutes the B output
                // (`0x5147cc`), so the B blocks still run.
                match (split, &junctions.mixer) {
                    (Some(_), Some(mixer)) => {
                        let mut mute = [WIRE_UNITY; SCENES];
                        for scene in scenes() {
                            if mixer.bypass.at(scene) {
                                mute[scene.index()] = 0.0;
                            }
                        }
                        apply(pair, &end, &mute, mixer.bypass_scene_mode)?
                    }
                    _ => end,
                }
            }
        };
        for (row, end) in [(master, sources), (slave, slave_end)] {
            match routing.sinks[row.index()] {
                LaneSink::Merge(_) => {}
                LaneSink::NextRow { .. } => ends[row.index()] = end,
                LaneSink::Port(_) | LaneSink::Discard => {
                    builder.connect(&end, Node::Output(row))?;
                }
            }
        }
    }
    let mut graph = builder.graph;
    let at = |row: Row, column| Cell::new(column, row.index() as u8).ok();
    for wire in &graph.wires {
        if let Node::Input(row) = wire.from {
            graph.inputs[row.index()] = at(row, 0);
        }
        if let Node::Output(row) = wire.to {
            graph.outputs[row.index()] = at(row, CANVAS_COLUMNS - 1);
        }
    }
    let mut converted = layout.clone();
    converted.pairs = [PairLayout::default(), PairLayout::default()];
    for lane in &mut converted.lanes {
        if lane.output.is_next_row() {
            lane.output = OutputPort::Empty;
        }
    }
    // A selector keeps naming the same block over the Free Grid source list.
    let lists: Vec<(Slot, Vec<Slot>, Vec<Slot>)> = all_slots()
        .filter(|&slot| layout.instance(Site::Slot(slot)).is_some())
        .map(|slot| {
            let before = layout.sidechain_sources(slot);
            (slot, before, graph.sidechain_sources(slot))
        })
        .collect();
    // A source that the canvas columns put after its sink is refused, not turned Off.
    if let Some(&(sink, from)) = remap_sidechain_sources(&mut converted, specs, &lists).first() {
        return Err(ConvertError::SidechainSource { sink, from });
    }
    Ok(Converted {
        layout: converted,
        graph,
    })
}
