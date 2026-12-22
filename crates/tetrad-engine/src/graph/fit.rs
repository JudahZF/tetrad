//! (O) Free Grid core assignment over all four cores.
//!
//! Goals, in order (spec section 03): every core within its CPU, memory and 30-slot budget and
//! the link channels within their limits; (O) the Input Gate and Global EQ kept; the fewest
//! crossings on the longest path (the latency the user hears); the fewest links in total;
//! equal load. As in stock, a global feature that does not fit is switched off. The cost model is the stock fit's: the per-core budgets ([`budgets`] of
//! [`crate::CORE_TEMPLATE`]), the module
//! stats with code reuse, and the fixed routing costs ([`costs`]) charged per placed router.
//!
//! Method: blocks in series form segments; the blocks go on cores in canvas column order, a
//! segment on one core while it has room; then a fixed number of rounds tries each move of a
//! segment, and of each block of a longer segment, to another core, and a bounded number of
//! swaps of two of these. When the first round finds no fit, the next rounds follow the tries
//! with less excess of slots or link channels. Each try lowers the graph once. The result is the same for the same preset
//! and the time is bounded: at most [`ROUNDS`] × (3 × 64 + [`SWAPS`]) lowerings for 32 blocks.

use std::collections::BTreeMap;

use tetrad_catalog::{ModuleStats, Specs};

use super::build::{Lowered, lower, sidechain_routes};
use super::{Graph, Node};
use crate::fit::costs;
use crate::plan::{CompileError, DeploymentPlan, Endpoint};
use crate::routing::{SidechainRoute, SidechainSource};
use crate::{
    DspCore, FitError, Globals, Inhibited, Layout, Pair, SLOTS_PER_CORE, Site, Slot, budgets,
    utilisation,
};

/// Improvement rounds; a round without a better result ends the search.
pub const ROUNDS: usize = 3;
/// Swaps tried per round.
pub const SWAPS: usize = 64;
/// Share of a core's CPU that the first placement fills with blocks; the rest is for routers.
const FIRST_FILL: f32 = 0.9;

/// A core assignment of a Free Grid and its global placement.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphFit {
    pub cores: BTreeMap<Slot, DspCore>,
    pub gate_core: Option<DspCore>,
    pub inhibited: Inhibited,
    /// Usage per core with the routing and global costs.
    pub usage: [ModuleStats; 4],
    pub budgets: [ModuleStats; 4],
}

impl GraphFit {
    /// The assignment a plan runs: the core of each deployed block, its global placement and
    /// its usage. Convert to Free Grid keeps the stock cores this way.
    pub fn from_plan(plan: &DeploymentPlan) -> Self {
        Self {
            cores: (plan.blocks.iter())
                .map(|(&slot, at)| (slot, at.core))
                .collect(),
            gate_core: plan.gate_core,
            inhibited: plan.inhibited,
            usage: plan.cores.each_ref().map(|core| core.usage),
            budgets: plan.cores.each_ref().map(|core| core.budget),
        }
    }
}

/// The score of a feasible assignment; lower is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// Global features switched off.
    drops: u8,
    /// Hop latency of the longest path, in samples.
    worst: u32,
    links: usize,
    /// The largest core utilisation, in thousandths.
    load: u32,
}

struct Search<'a> {
    layout: &'a Layout,
    graph: &'a Graph,
    specs: &'a Specs,
    globals: Globals,
    routes: Vec<SidechainRoute>,
    budgets: [ModuleStats; 4],
    /// Module CPU of each block.
    cpu: BTreeMap<Slot, f32>,
}

impl Search<'_> {
    /// An assignment that does not fit gives its excess of slots or link channels on the first
    /// core or link over its limit, and `usize::MAX` for each other reason.
    fn evaluate(&self, cores: &BTreeMap<Slot, DspCore>) -> Result<(Key, GraphFit), usize> {
        // Quick pass, as stock scores items before routing (`0x5fe5c4`): the blocks' CPU alone
        // must fit each core.
        let mut cpu = [0.0f32; 4];
        for (&slot, core) in cores {
            cpu[core.index()] += self.cpu.get(&slot).copied().unwrap_or(0.0);
        }
        if (0..4).any(|core| cpu[core] > self.budgets[core].cpu) {
            return Err(usize::MAX);
        }
        let lowered =
            lower(self.layout, self.graph, self.specs, cores, &self.routes).map_err(|error| {
                match error {
                    CompileError::Slots { count, .. } => count - SLOTS_PER_CORE,
                    CompileError::Links { count, limit, .. } => count - limit,
                    _ => usize::MAX,
                }
            })?;
        let usage = usage(&lowered);
        let (gate_core, eq, usage) = self.globals(usage).ok_or(usize::MAX)?;
        let inhibited = Inhibited {
            input_gate: self.globals.input_gate && gate_core.is_none(),
            global_eq: self.globals.global_eq && !eq,
        };
        let load = usage.iter().map(utilisation).fold(0.0, f32::max);
        let key = Key {
            drops: u8::from(inhibited.input_gate) + u8::from(inhibited.global_eq),
            worst: worst_path(&lowered),
            links: lowered.built.links.len(),
            load: (load * 1000.0) as u32,
        };
        let fit = GraphFit {
            cores: cores.clone(),
            gate_core,
            inhibited,
            usage,
            budgets: self.budgets,
        };
        Ok((key, fit))
    }

    /// The stock global placement order (`0x601ac8`): gate on core 1 then 0 with the EQ, then
    /// without it, then neither. The first that fits wins.
    fn globals(
        &self,
        usage: [ModuleStats; 4],
    ) -> Option<(Option<DspCore>, bool, [ModuleStats; 4])> {
        let Globals {
            input_gate,
            global_eq,
        } = self.globals;
        let gates = if input_gate {
            vec![Some(DspCore::IO), Some(DspCore::ALL[0])]
        } else {
            vec![None]
        };
        let mut tries: Vec<(Option<DspCore>, bool)> =
            gates.iter().map(|&gate| (gate, global_eq)).collect();
        if global_eq {
            tries.extend(gates.iter().map(|&gate| (gate, false)));
            tries.push((None, false));
        }
        tries.into_iter().find_map(|(gate, eq)| {
            let mut usage = usage;
            if let Some(gate) = gate {
                usage[gate.index()].add(&costs::INPUT_GATE, false);
            }
            if eq {
                usage[DspCore::IO.index()].add(&costs::GLOBAL_EQ, false);
            }
            let fits = (0..4).all(|core| usage[core].fits(&self.budgets[core]));
            fits.then_some((gate, eq, usage))
        })
    }
}

/// Block stats with code reuse per core, then the fixed cost of each placed router.
fn usage(lowered: &Lowered) -> [ModuleStats; 4] {
    let mut usage = [ModuleStats::default(); 4];
    let mut models: [Vec<crate::ModelId>; 4] = Default::default();
    for (slot, item) in &lowered.items {
        let Some(at) = lowered.built.blocks.get(slot) else {
            continue;
        };
        let core = at.core.index();
        let shared = item.stats.reuse_pmco && models[core].contains(&item.stats_model);
        usage[core].add(&item.stats, shared);
        models[core].push(item.stats_model);
        if item.stats_model.0 == 27_000 {
            usage[DspCore::IO.index()].add(&costs::LOOPER_X, false);
        }
    }
    for (core, slots) in lowered.built.slots.iter().enumerate() {
        for deployed in slots {
            for cost in router_costs(deployed.node, core == DspCore::IO.index()) {
                usage[core].add(cost, false);
            }
        }
    }
    usage
}

/// (O) The stock fixed costs (`0x5fb108`) by the router they pay for.
fn router_costs(node: crate::Node, on_io: bool) -> &'static [ModuleStats] {
    use crate::Node as N;
    match node {
        N::Receive(Endpoint::FxReturn { .. } | Endpoint::Sidechain(_)) => {
            &[costs::LINK_RECEIVE, costs::MIX_PORT]
        }
        N::Receive(_) => &[costs::LINK_RECEIVE],
        N::Send(Endpoint::LaneOutput(_) | Endpoint::FxSend { .. }) if on_io => &[costs::IO_PORT],
        N::Send(_) => &[costs::LINK_SEND],
        N::Forward(Endpoint::FxSend { .. } | Endpoint::FxReturn { .. })
        | N::Forward(Endpoint::SidechainSource(_)) => &[costs::SOC2_ENDPOINT],
        N::Forward(_) => &[costs::IO_TRANSFER],
        N::Delay(_) => &[costs::MIX_PORT],
        N::Model(_) | N::PathHead { .. } => &[],
    }
}

/// The hop latency of the longest path from a lane input to a lane output.
fn worst_path(lowered: &Lowered) -> u32 {
    let timing = &lowered.timing;
    let mut hops: BTreeMap<Node, u32> = BTreeMap::new();
    for (lane, &hop) in timing.input_hop.iter().enumerate() {
        if let Ok(row) = crate::Row::new(lane as u8) {
            hops.insert(Node::Input(row), hop);
        }
    }
    let mut worst = 0;
    for &node in &timing.order {
        let arrived = (lowered.wires.iter().enumerate())
            .filter(|&(index, &(_, to))| to == node && timing.live[index])
            .map(|(index, &(from, _))| {
                hops.get(&from).copied().unwrap_or(0) + timing.wire_hop[index]
            })
            .max()
            .unwrap_or(0);
        match node {
            Node::Block(slot) => {
                let hop = timing.node_hop.get(&slot).copied().unwrap_or(0);
                hops.insert(node, arrived + hop);
            }
            Node::Output(row) => worst = worst.max(arrived + timing.output_hop[row.index()]),
            Node::Input(_) => {}
        }
    }
    worst
}

/// The deployed blocks joined by series wires (one deployed wire out of the source, one into
/// the target), in canvas column order of their first block. A block that is not deployed
/// takes no core; a dormant block joins its segment but is not in it.
fn segments(graph: &Graph) -> Vec<Vec<Slot>> {
    let slots: Vec<Slot> = graph.deployed_blocks().into_iter().collect();
    let live = graph.live_wires();
    let wires: Vec<&super::Wire> = (graph.wires.iter().zip(&live))
        .filter(|&(_, &live)| live)
        .map(|(wire, _)| wire)
        .collect();
    let index = |slot: Slot| slots.iter().position(|&s| s == slot);
    let mut parent: Vec<usize> = (0..slots.len()).collect();
    fn root(parent: &mut [usize], mut at: usize) -> usize {
        while parent[at] != at {
            parent[at] = parent[parent[at]];
            at = parent[at];
        }
        at
    }
    for wire in &wires {
        let (Node::Block(from), Node::Block(to)) = (wire.from, wire.to) else {
            continue;
        };
        let series = wires.iter().filter(|w| w.from == wire.from).count() == 1
            && wires.iter().filter(|w| w.to == wire.to).count() == 1;
        if let (true, Some(a), Some(b)) = (series, index(from), index(to)) {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[b] = a;
        }
    }
    let mut groups: BTreeMap<usize, Vec<Slot>> = BTreeMap::new();
    for (at, &slot) in slots.iter().enumerate() {
        groups.entry(root(&mut parent, at)).or_default().push(slot);
    }
    let cell = |slot: &Slot| graph.blocks.get(slot).map(|block| block.cell);
    let mut segments: Vec<Vec<Slot>> = groups.into_values().collect();
    for segment in &mut segments {
        segment.retain(|slot| !graph.dormant.contains(slot));
        segment.sort_by_key(cell);
    }
    segments.retain(|segment| !segment.is_empty());
    segments.sort_by_key(|segment| segment.first().and_then(cell));
    segments
}

/// The model stats of a block, for the first placement.
fn stats(layout: &Layout, specs: &Specs, slot: Slot) -> ModuleStats {
    (layout.instance(Site::Slot(slot)))
        .and_then(|instance| specs.model(instance.model.0))
        .and_then(|spec| spec.stats)
        .unwrap_or_default()
}

/// The core of the block that feeds `slot`, when it has one.
fn source_core(graph: &Graph, cores: &BTreeMap<Slot, DspCore>, slot: Slot) -> Option<DspCore> {
    graph
        .wires_into(Node::Block(slot))
        .find_map(|(_, wire)| match wire.from {
            Node::Block(from) => cores.get(&from).copied(),
            _ => None,
        })
}

/// `cores` with a core for each dormant block: the core of a block that feeds it, else of a
/// block that it feeds, else core 1. The other cores decide it, so a plan does not store it.
pub(super) fn with_dormant(
    graph: &Graph,
    cores: &BTreeMap<Slot, DspCore>,
) -> BTreeMap<Slot, DspCore> {
    let mut cores = cores.clone();
    let mut dormant: Vec<Slot> = graph.dormant.iter().copied().collect();
    dormant.sort_by_key(|&slot| graph.column(Node::Block(slot)));
    for &slot in &dormant {
        if let Some(core) = source_core(graph, &cores, slot) {
            cores.insert(slot, core);
        }
    }
    for &slot in dormant.iter().rev() {
        let target = (graph.wires_from(Node::Block(slot))).find_map(|(_, wire)| match wire.to {
            Node::Block(to) => cores.get(&to).copied(),
            _ => None,
        });
        (cores.entry(slot)).or_insert(target.unwrap_or(DspCore::IO));
    }
    cores
}

/// With `slot` on `core`, each SOC has at most two sidechain sinks and no SOC1 sink has a
/// block source on SOC2 (the limits of the lowering), over the blocks placed so far.
fn sidechains_fit(
    routes: &[SidechainRoute],
    cores: &BTreeMap<Slot, DspCore>,
    slot: Slot,
    core: DspCore,
) -> bool {
    let soc = |at: Slot| match at == slot {
        true => Some(core.soc()),
        false => cores.get(&at).map(|core| core.soc()),
    };
    let sinks = (routes.iter()).filter(|route| soc(route.sink) == Some(core.soc()));
    let unheard = |route: &SidechainRoute| {
        soc(route.sink) == Some(Pair::Upper)
            && (route.scenes.iter()).any(|source| {
                matches!(source, SidechainSource::Block(from) if soc(*from) == Some(Pair::Lower))
            })
    };
    sinks.count() <= 2 && !routes.iter().any(unheard)
}

fn search<'a>(
    layout: &'a Layout,
    graph: &'a Graph,
    specs: &'a Specs,
    globals: Globals,
) -> Result<Search<'a>, CompileError> {
    let loopers = (layout.sites())
        .filter(|(site, _)| matches!(site, Site::Slot(_)))
        .filter(|(_, instance)| {
            specs
                .model(instance.model.0)
                .is_some_and(|spec| spec.category_id == 27)
        })
        .count();
    if loopers > 1 {
        return Err(FitError::Loopers.into());
    }
    Ok(Search {
        layout,
        graph,
        specs,
        globals,
        routes: sidechain_routes(layout, graph, specs)?,
        budgets: budgets(specs),
        cpu: (graph.blocks.keys())
            .map(|&slot| (slot, stats(layout, specs, slot).cpu))
            .collect(),
    })
}

/// The owned fit: a first placement in column order, then bounded moves and swaps.
pub fn fit_graph(
    layout: &Layout,
    graph: &Graph,
    specs: &Specs,
    globals: Globals,
) -> Result<GraphFit, CompileError> {
    let search = search(layout, graph, specs, globals)?;
    let segments = segments(graph);
    let mut cores: BTreeMap<Slot, DspCore> = BTreeMap::new();
    let mut load = [ModuleStats::default(); 4];
    // Block by block in segment order; a block stays on the core of the block before it while
    // that core has room, so a segment splits only when it must.
    for segment in &segments {
        let mut previous = None;
        for &slot in segment {
            let stats = stats(layout, specs, slot);
            let first = previous.or_else(|| source_core(graph, &with_dormant(graph, &cores), slot));
            let mut preference: Vec<DspCore> = first.into_iter().collect();
            for core in [1, 0, 3, 2].map(|core| DspCore::ALL[core]) {
                if !preference.contains(&core) {
                    preference.push(core);
                }
            }
            let room = |core: &DspCore| {
                let mut budget = search.budgets[core.index()];
                budget.cpu *= FIRST_FILL;
                let mut after = load[core.index()];
                after.add(&stats, false);
                after.fits(&budget) && sidechains_fit(&search.routes, &cores, slot, *core)
            };
            let core = (preference.iter().find(|core| room(core)).copied()).unwrap_or_else(|| {
                *preference
                    .iter()
                    .min_by(|a, b| load[a.index()].cpu.total_cmp(&load[b.index()].cpu))
                    .unwrap_or(&DspCore::IO)
            });
            load[core.index()].add(&stats, false);
            cores.insert(slot, core);
            previous = Some(core);
        }
    }
    // The move units: each segment, and each block of a longer segment.
    let units: Vec<Vec<Slot>> = (segments.iter().cloned())
        .chain(
            (segments.iter())
                .filter(|segment| segment.len() > 1)
                .flat_map(|segment| segment.iter().map(|&slot| vec![slot])),
        )
        .collect();
    let mut best = search.evaluate(&cores);
    for round in 0..ROUNDS {
        // The first round looks for a fit one try away from the first placement. Without one,
        // the later rounds follow a smaller excess.
        let better = |candidate: &Result<(Key, GraphFit), usize>, best: &Result<_, usize>| match (
            candidate, best,
        ) {
            (Ok((a, _)), Ok((b, _))) => a < b,
            (Ok(_), Err(_)) => true,
            (Err(a), Err(b)) => round > 0 && a < b,
            (Err(_), Ok(_)) => false,
        };
        let mut improved = false;
        for segment in &units {
            for core in DspCore::ALL {
                if segment.iter().all(|slot| cores.get(slot) == Some(&core)) {
                    continue;
                }
                let mut moved = cores.clone();
                for &slot in segment {
                    moved.insert(slot, core);
                }
                let candidate = search.evaluate(&moved);
                if better(&candidate, &best) {
                    best = candidate;
                    cores = moved;
                    improved = true;
                }
            }
        }
        let mut swaps = 0;
        'swaps: for (a, first) in units.iter().enumerate() {
            for second in &units[a + 1..] {
                let (Some(&x), Some(&y)) = (
                    first.first().and_then(|slot| cores.get(slot)),
                    second.first().and_then(|slot| cores.get(slot)),
                ) else {
                    continue;
                };
                if x == y {
                    continue;
                }
                if swaps == SWAPS {
                    break 'swaps;
                }
                swaps += 1;
                let mut swapped = cores.clone();
                for &slot in first {
                    swapped.insert(slot, y);
                }
                for &slot in second {
                    swapped.insert(slot, x);
                }
                let candidate = search.evaluate(&swapped);
                if better(&candidate, &best) {
                    best = candidate;
                    cores = swapped;
                    improved = true;
                }
            }
        }
        if !improved && (round > 0 || best.is_ok()) {
            break;
        }
    }
    match best {
        Ok((_, fit)) => Ok(fit),
        // Report why the last placement does not lower, when it does not.
        Err(_) => match lower(layout, graph, specs, &cores, &search.routes) {
            Err(error) => Err(error),
            Ok(_) => Err(CompileError::NoFit),
        },
    }
}

/// Keeps the cores of `kept` while the result fits; a block without a kept core goes to the
/// core of the block that feeds it, else core 1. Falls back to [`fit_graph`] when that does
/// not fit, or when `kept` is empty (no stored assignment). When a new block costs a global
/// feature, [`fit_graph`] runs too, and its result is used only when it keeps more global
/// features: an edit never moves all blocks for latency alone.
pub fn fit_graph_keeping(
    layout: &Layout,
    graph: &Graph,
    specs: &Specs,
    globals: Globals,
    kept: &BTreeMap<Slot, DspCore>,
) -> Result<GraphFit, CompileError> {
    if kept.is_empty() {
        return fit_graph(layout, graph, specs, globals);
    }
    let search = search(layout, graph, specs, globals)?;
    let deployed = graph.deployed_blocks();
    let mut blocks: Vec<(super::Cell, Slot)> = (graph.blocks.iter())
        .filter(|(slot, _)| deployed.contains(slot) && !graph.dormant.contains(slot))
        .map(|(&slot, block)| (block.cell, slot))
        .collect();
    blocks.sort();
    let mut cores = BTreeMap::new();
    for (_, slot) in blocks {
        let core = (kept.get(&slot).copied())
            .or_else(|| source_core(graph, &with_dormant(graph, &cores), slot))
            .unwrap_or(DspCore::IO);
        cores.insert(slot, core);
    }
    match search.evaluate(&cores) {
        Ok((key, fit)) if key.drops > 0 && cores.keys().any(|slot| !kept.contains_key(slot)) => {
            let full = fit_graph(layout, graph, specs, globals).ok();
            let better = full.and_then(|full| search.evaluate(&full.cores).ok());
            Ok(better
                .filter(|(other, _)| other.drops < key.drops)
                .map_or(fit, |(_, full)| full))
        }
        Ok((_, fit)) => Ok(fit),
        Err(_) => fit_graph(layout, graph, specs, globals),
    }
}
