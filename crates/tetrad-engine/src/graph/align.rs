//! (O) Free Grid latency alignment per scene: the delays at each mix and at the outputs.
//!
//! The terms follow the stock alignment (`0x87c11c`, `0x87c958`): a block adds its hops and
//! its module latency, which Dynamic Delay Compensation drops while the block is bypassed; a
//! lane input that does not pass the Input Gate core is one hop later. At a mix the earlier
//! sources wait for the latest one. Then every output waits for the latest output, as stock
//! aligns every row output when no row feeds the next. The writes go out in the stock order:
//! the mixes in run order, each with the delayed sources first (a tie delays the thru source),
//! then the outputs by lane, then the delays of the lane 3 and 4 input forwards, which are 0.

use std::collections::BTreeMap;

use super::Node;
use super::build::Lowered;
use crate::align::delay_index;
use crate::plan::{HOP_LATENCY, Placement, RouterValue, RouterWrite};
use crate::{DspCore, Layout, ROWS, SCENES, SceneIndex, Site};

pub(crate) struct GraphAlignment {
    pub writes: [Vec<RouterWrite>; SCENES],
    /// Latency of each lane output per scene; 0 for a lane without an output.
    pub lanes: [[u32; SCENES]; ROWS],
}

pub(crate) fn align(
    layout: &Layout,
    lowered: &Lowered,
    gate: Option<DspCore>,
    ddc: bool,
) -> GraphAlignment {
    let mut alignment = GraphAlignment {
        writes: Default::default(),
        lanes: [[0; SCENES]; ROWS],
    };
    for scene in 0..SCENES {
        let Ok(index) = SceneIndex::new(scene as u8) else {
            continue;
        };
        let (writes, totals) = scene_writes(layout, lowered, gate, ddc, index);
        alignment.writes[scene] = writes;
        for (lane, total) in totals.iter().enumerate() {
            alignment.lanes[lane][scene] = total.unwrap_or(0);
        }
    }
    alignment
}

fn scene_writes(
    layout: &Layout,
    lowered: &Lowered,
    gate: Option<DspCore>,
    ddc: bool,
    scene: SceneIndex,
) -> (Vec<RouterWrite>, [Option<u32>; ROWS]) {
    let timing = &lowered.timing;
    let routers = &lowered.built.routers;
    let mut writes = Vec::new();
    let mut delay = |at: Option<Placement>, samples: u32| {
        let Some(at) = at else { return };
        if let Some(index) = lowered.built.model(at).and_then(delay_index) {
            writes.push(RouterWrite {
                at,
                index,
                value: RouterValue::Int(samples as i32),
            });
        }
    };
    let mut latency: BTreeMap<Node, u32> = BTreeMap::new();
    for (lane, router) in routers.lane_input.iter().enumerate() {
        let Some(at) = router else { continue };
        let off_gate = gate.is_some_and(|gate| at.core != gate);
        let hop = timing.input_hop[lane] + if off_gate { HOP_LATENCY } else { 0 };
        if let Ok(row) = crate::Row::new(lane as u8) {
            latency.insert(Node::Input(row), hop);
        }
    }
    let mixes: BTreeMap<Node, &super::build::Mix> =
        (timing.mixes.iter()).map(|mix| (mix.target, mix)).collect();
    let mut totals = [None; ROWS];
    for &node in &timing.order {
        let arrival = |id: super::WireId, from: Node| {
            latency.get(&from).copied().unwrap_or(0) + timing.wire_hop[id.index()]
        };
        let arrived = match mixes.get(&node) {
            Some(mix) => {
                let arrivals: Vec<(Placement, u32)> = (mix.sources.iter())
                    .map(|&(id, at)| (at, arrival(id, lowered_wire_from(lowered, id))))
                    .collect();
                let latest = arrivals.iter().map(|&(_, a)| a).max().unwrap_or(0);
                let mut delays: Vec<(Placement, u32)> =
                    arrivals.iter().map(|&(at, a)| (at, latest - a)).collect();
                // Stable: on a tie the thru source (first) is written first.
                delays.sort_by_key(|&(_, samples)| std::cmp::Reverse(samples));
                for (at, samples) in delays {
                    delay(Some(at), samples);
                }
                latest
            }
            None => (timing.live.iter().enumerate())
                .filter(|&(_, &live)| live)
                .filter_map(|(index, _)| {
                    let wire = lowered_wire(lowered, index)?;
                    (wire.1 == node).then(|| {
                        let id = super::WireId::new(index).unwrap_or(super::WireId(0));
                        arrival(id, wire.0)
                    })
                })
                .next()
                .unwrap_or(0),
        };
        match node {
            Node::Block(slot) => {
                let bypassed = (layout.instance(Site::Slot(slot)))
                    .is_some_and(|instance| instance.bypass.at(scene));
                let module = match timing.module.get(&slot) {
                    Some(_) if ddc && bypassed => 0,
                    Some(&module) => module,
                    None => 0,
                };
                let hop = timing.node_hop.get(&slot).copied().unwrap_or(0);
                latency.insert(node, arrived + hop + module);
            }
            Node::Output(row) => {
                totals[row.index()] = Some(arrived + timing.output_hop[row.index()]);
            }
            Node::Input(_) => {}
        }
    }
    let latest = totals.iter().flatten().copied().max().unwrap_or(0);
    for (lane, total) in totals.iter().enumerate() {
        if let Some(total) = total {
            delay(routers.output_delay[lane], latest - total);
        }
    }
    // A lower lane input router that no output delay shares is reset. One that holds an output
    // delay (a forward router of a unity wire to any output) keeps the delay written above.
    for lane in [2, 3] {
        let input = routers.lane_input[lane];
        if input.is_some() && !routers.output_delay.contains(&input) {
            delay(input, 0);
        }
    }
    (writes, totals)
}

/// The ends of wire `index` as the lowering saw them.
fn lowered_wire(lowered: &Lowered, index: usize) -> Option<(Node, Node)> {
    lowered.wires.get(index).copied()
}

fn lowered_wire_from(lowered: &Lowered, id: super::WireId) -> Node {
    lowered
        .wires
        .get(id.index())
        .map_or(Node::Input(crate::Row(0)), |&(from, _)| from)
}
