//! (O) Free Grid lowering: a checked [`Graph`], its [`Layout`] and a core per block to the
//! stock [`DeploymentPlan`], with the router emitters of the stock layout builder.
//!
//! Rules (spec section 03):
//!
//! - Run order: depth first from the sources, over the blocks by SOC, then canvas row, then
//!   column; the outputs of a SOC after its blocks. This is a topological order, and for a stock
//!   layout it is the stock item order (`0x5fd284`). Column order would interleave the rows.
//! - Blocks in series on one core share a buffer. Of the wires out of a node, the first whose
//!   target is on the node's core continues in place ("thru"); each other wire gets a send
//!   (ZenLinkTx) to a new buffer, as the stock split router (`0x87ebc4`).
//! - A node with 2 or more wires in mixes them on its core: an alignment delay per source and a
//!   receive with thru (ZenLinkRx) per extra source, as the stock merge (`0x87ddd0`).
//! - A wire across cores is a send and a receive with link channels (`0x87dc8c`, 32 samples).
//! - Lane inputs and outputs, FX loops, the looper and sidechains keep the stock lowering.
//! - A block runs only on a path from an input to an output ([`Graph::live_wires`]).
//! - A dormant block ([`Graph::without`]) has its mix and its copies, but no model.
//! - A sidechain source that a scene selects runs before its sink.
//!
//! Buffers count as the stock fit does (`0x5fb108`): a copy takes a new buffer on its source's
//! core also when its target runs on another core, and each source from another core of a mix
//! takes one on the mix core. Stock does this; the equivalence with stock plans needs it.

use std::collections::{BTreeMap, BTreeSet};

use tetrad_catalog::Specs;

use super::{Graph, Node, Wire, WireId};
use crate::fit::{CabRemap, Item, ItemNode, item};
use crate::plan::{
    CompileError, CompileOptions, CorePlan, DeploymentPlan, Endpoint, HOP_LATENCY, LinkKind,
    Placement, WireGain, fed_rows,
};
use crate::routers::{Builder, Built, module};
use crate::routing::{SidechainRoute, SidechainSource, check_instance, sidechains};
use crate::{Assignment, DspCore, GatePlan, Group, Layout, Pair, ROWS, Row, Scened, Site, Slot};

use super::fit::{GraphFit, fit_graph, fit_graph_keeping, with_dormant};

/// SlaveLink channels per sending SOC that a Free Grid plan may use (owned limit, from the
/// stock fit's limit of 8, `0x5fb108`).
const SLAVE_LINK_CHANNELS: u32 = 8;

/// Where a wire's level is applied (exactly one router per wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GainSite {
    /// The source splits: the copy's output gain (3), or the thru gain (5) of the last copy.
    Split,
    /// The target mixes: the thru gain (7) of the first receive, or a receive's return gain (9).
    Mix,
    /// In series, not at unity: the output gain (3) of a copy or of the link send.
    Series,
    /// In series at unity: no router.
    None,
}

/// How a wire leaves its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carrier {
    /// The target reads the source's buffer, in place or over a link.
    Thru,
    /// A send copies the source's buffer at the source.
    Copy,
}

/// One mix: its target and per source wire its alignment delay router, thru first.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mix {
    pub target: Node,
    pub sources: Vec<(WireId, Placement)>,
}

/// Latency terms of a lowering, for the alignment.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Timing {
    /// Deployed blocks and outputs in run order.
    pub order: Vec<Node>,
    /// Module latency per block (DDC drops it for a bypassed block).
    pub module: BTreeMap<Slot, u32>,
    /// Latency of a block that DDC keeps (an FX loop's return).
    pub node_hop: BTreeMap<Slot, u32>,
    /// Hops per wire index; 0 for a wire that is not deployed.
    pub wire_hop: Vec<u32>,
    pub input_hop: [u32; ROWS],
    pub output_hop: [u32; ROWS],
    pub mixes: Vec<Mix>,
    /// Deployed wires, by index.
    pub live: Vec<bool>,
}

pub(crate) struct Lowered {
    pub built: Built,
    pub gains: Vec<WireGain>,
    pub timing: Timing,
    /// Stats item of each deployed block (the fit charges them).
    pub items: BTreeMap<Slot, Item>,
    /// The ends of each wire, by index.
    pub wires: Vec<(Node, Node)>,
}

/// The wires of each node and the per-wire decisions.
struct Shape<'a> {
    graph: &'a Graph,
    cores: &'a BTreeMap<Slot, DspCore>,
    live: Vec<bool>,
    carrier: Vec<Carrier>,
    gain: Vec<GainSite>,
    /// Per source with 2 or more wires out: its thru wire, if any.
    thru: BTreeMap<Node, WireId>,
}

impl Shape<'_> {
    fn incoming(&self, node: Node) -> Vec<WireId> {
        (self.graph.wires_into(node))
            .filter(|(id, _)| self.live[id.index()])
            .map(|(id, _)| id)
            .collect()
    }

    fn outgoing(&self, node: Node) -> Vec<WireId> {
        (self.graph.wires_from(node))
            .filter(|(id, _)| self.live[id.index()])
            .map(|(id, _)| id)
            .collect()
    }

    fn wire(&self, id: WireId) -> &Wire {
        &self.graph.wires[id.index()]
    }

    fn core(&self, slot: Slot) -> Result<DspCore, CompileError> {
        self.cores
            .get(&slot)
            .copied()
            .ok_or(CompileError::Unassigned(slot))
    }

    /// The core of an input: the core of its first target, or core 1 for an output.
    fn input_core(&self, row: Row) -> Result<DspCore, CompileError> {
        match self
            .outgoing(Node::Input(row))
            .first()
            .map(|&id| self.wire(id).to)
        {
            Some(Node::Block(slot)) => self.core(slot),
            _ => Ok(DspCore::IO),
        }
    }

    fn node_core(&self, node: Node) -> Result<DspCore, CompileError> {
        match node {
            Node::Block(slot) => self.core(slot),
            Node::Input(row) => self.input_core(row),
            Node::Output(_) => Ok(DspCore::IO),
        }
    }

    /// The copies a source sends, in wire order.
    fn copies(&self, node: Node) -> Vec<WireId> {
        (self.outgoing(node).into_iter())
            .filter(|id| self.carrier[id.index()] == Carrier::Copy)
            .collect()
    }

    /// An input that passes to an output alone at 0 dB: the stock empty-row forward. A wire
    /// with another level is a copy with its output gain, as a series wire.
    fn through(&self, output: Row) -> Option<Row> {
        match self.incoming(Node::Output(output)).as_slice() {
            &[id] if self.wire(id).is_unity() => match self.wire(id).from {
                Node::Input(row) if self.outgoing(Node::Input(row)).len() == 1 => Some(row),
                _ => None,
            },
            _ => None,
        }
    }
}

fn shape<'a>(
    graph: &'a Graph,
    cores: &'a BTreeMap<Slot, DspCore>,
) -> Result<Shape<'a>, CompileError> {
    let live = graph.live_wires();
    let live_nodes: BTreeSet<Node> = (graph.wires.iter().zip(&live))
        .filter(|&(_, &live)| live)
        .flat_map(|(wire, _)| [wire.from, wire.to])
        .collect();
    let mut shape = Shape {
        graph,
        cores,
        carrier: vec![Carrier::Thru; graph.wires.len()],
        gain: vec![GainSite::None; graph.wires.len()],
        live,
        thru: BTreeMap::new(),
    };
    for &node in &live_nodes {
        let out = shape.outgoing(node);
        if out.is_empty() || matches!(node, Node::Output(_)) {
            continue;
        }
        let core = shape.node_core(node)?;
        let mut co_located = Vec::with_capacity(out.len());
        for &id in &out {
            co_located.push(match shape.wire(id).to {
                Node::Block(slot) => shape.core(slot)? == core,
                _ => true,
            });
        }
        if out.len() >= 2 {
            let thru = (out.iter().zip(&co_located))
                .find(|&(_, &co_located)| co_located)
                .map_or(out[0], |(&id, _)| id);
            shape.thru.insert(node, thru);
            for &id in &out {
                shape.gain[id.index()] = GainSite::Split;
                if id != thru {
                    shape.carrier[id.index()] = Carrier::Copy;
                }
            }
            continue;
        }
        let id = out[0];
        let wire = *shape.wire(id);
        let site = if shape.incoming(wire.to).len() >= 2 {
            GainSite::Mix
        } else if wire.is_unity() {
            GainSite::None
        } else {
            GainSite::Series
        };
        shape.gain[id.index()] = site;
        // A level in series on one core is a copy to a new buffer (U7).
        if site == GainSite::Series && co_located[0] {
            shape.carrier[id.index()] = Carrier::Copy;
        }
    }
    Ok(shape)
}

/// Run order: depth first from the sources over the blocks of SOC1, its outputs, then SOC2.
/// A sidechain source that any scene selects counts as a source of its sink, so it runs first
/// (it is in a lower column, so this adds no loop).
fn order(shape: &Shape, routes: &[SidechainRoute]) -> Result<Vec<Node>, CompileError> {
    let graph = shape.graph;
    let band = |node: Node| -> Result<usize, CompileError> {
        Ok(match node {
            Node::Block(slot) => shape.core(slot)?.soc() as usize,
            Node::Output(row) => {
                match shape.incoming(node).first().map(|&id| shape.wire(id).from) {
                    Some(Node::Block(slot)) => shape.core(slot)?.soc() as usize,
                    _ => row.pair() as usize,
                }
            }
            Node::Input(row) => row.pair() as usize,
        })
    };
    let mut base: [Vec<(u8, u8, Node)>; 2] = Default::default();
    let mut outputs: [Vec<Node>; 2] = Default::default();
    for (&slot, block) in &graph.blocks {
        let node = Node::Block(slot);
        if !shape.outgoing(node).is_empty() {
            base[band(node)?].push((block.cell.row(), block.cell.column(), node));
        }
    }
    for row in (0..ROWS as u8).filter_map(|row| Row::new(row).ok()) {
        let node = Node::Output(row);
        if !shape.incoming(node).is_empty() {
            outputs[band(node)?].push(node);
        }
    }
    let mut sidechains: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    for route in routes {
        for source in route.scenes {
            if let SidechainSource::Block(slot) = source {
                let sources = sidechains.entry(Node::Block(route.sink)).or_default();
                sources.push(Node::Block(slot));
            }
        }
    }
    struct Visit<'s, 'g> {
        shape: &'s Shape<'g>,
        sidechains: BTreeMap<Node, Vec<Node>>,
        done: BTreeSet<Node>,
        out: Vec<Node>,
    }
    impl Visit<'_, '_> {
        fn visit(&mut self, node: Node) {
            if !self.done.insert(node) {
                return;
            }
            let mut sources: Vec<Node> = (self.shape.incoming(node).into_iter())
                .map(|id| self.shape.wire(id).from)
                .collect();
            sources.extend(self.sidechains.get(&node).into_iter().flatten().copied());
            for from in sources {
                // A sidechain source that does not run is no dependency.
                let deployed = !self.shape.outgoing(from).is_empty();
                if matches!(from, Node::Block(_)) && deployed {
                    self.visit(from);
                }
            }
            self.out.push(node);
        }
    }
    let mut visit = Visit {
        shape,
        sidechains,
        done: BTreeSet::new(),
        out: Vec::new(),
    };
    for band in 0..2 {
        base[band].sort();
        for &(_, _, node) in &base[band] {
            visit.visit(node);
        }
        for &node in &outputs[band] {
            visit.visit(node);
        }
    }
    Ok(visit.out)
}

/// Buffers of the lowering, counted in run order before any router is placed.
#[derive(Default)]
struct Buffers {
    /// The buffer a source holds after its slots (a mix target: its mix buffer).
    main: BTreeMap<Node, (DspCore, u16)>,
    /// A copy's new buffer on its source's core.
    copy: BTreeMap<WireId, u16>,
    /// A wire that arrives in a new buffer on its target's core (over a link).
    arrive: BTreeMap<WireId, (DspCore, u16)>,
    next: [u16; 4],
}

impl Buffers {
    fn new_buffer(&mut self, core: DspCore) -> u16 {
        self.next[core.index()] += 1;
        self.next[core.index()]
    }

    /// The buffer that carries `id` at its source.
    fn source(&self, shape: &Shape, id: WireId) -> Option<(DspCore, u16)> {
        let from = shape.wire(id).from;
        let (core, main) = *self.main.get(&from)?;
        Some(match shape.carrier[id.index()] {
            Carrier::Thru => (core, main),
            Carrier::Copy => (core, *self.copy.get(&id)?),
        })
    }

    fn input(&mut self, shape: &Shape, row: Row) -> Result<(), CompileError> {
        let node = Node::Input(row);
        if self.main.contains_key(&node) {
            return Ok(());
        }
        let core = shape.input_core(row)?;
        let own = self.new_buffer(core);
        self.main.insert(node, (core, own));
        self.copies(shape, node, core);
        Ok(())
    }

    fn copies(&mut self, shape: &Shape, node: Node, core: DspCore) {
        for id in shape.copies(node) {
            let buffer = self.new_buffer(core);
            self.copy.insert(id, buffer);
        }
    }

    /// The buffer a wire has on the target core `core`: shared when its source buffer is on
    /// that core, else a new one.
    fn arrival(
        &mut self,
        shape: &Shape,
        id: WireId,
        core: DspCore,
    ) -> Result<(DspCore, u16), CompileError> {
        if let Node::Input(row) = shape.wire(id).from {
            self.input(shape, row)?;
        }
        if let Some(&arrived) = self.arrive.get(&id) {
            return Ok(arrived);
        }
        match self.source(shape, id) {
            Some((source, buffer)) if source == core => Ok((core, buffer)),
            _ => {
                let buffer = (core, self.new_buffer(core));
                self.arrive.insert(id, buffer);
                Ok(buffer)
            }
        }
    }

    fn count(shape: &Shape, order: &[Node]) -> Result<Self, CompileError> {
        let mut buffers = Self::default();
        for &node in order {
            let into = shape.incoming(node);
            let core = match node {
                Node::Output(row) => {
                    if shape.through(row).is_some() {
                        continue;
                    }
                    let first = into[0];
                    if let Node::Input(row) = shape.wire(first).from {
                        buffers.input(shape, row)?;
                    }
                    match buffers.source(shape, first) {
                        Some((core, _)) => core,
                        None => DspCore::IO,
                    }
                }
                node => shape.node_core(node)?,
            };
            let mut arrivals = Vec::with_capacity(into.len());
            for &id in &into {
                arrivals.push(buffers.arrival(shape, id, core)?);
            }
            let thru = mix_thru(shape, &buffers, &into, core);
            let own = into
                .iter()
                .position(|&id| id == thru)
                .map_or((core, 0), |index| arrivals[index]);
            buffers.main.insert(node, own);
            if let Node::Block(_) = node {
                buffers.copies(shape, node, core);
            }
        }
        Ok(buffers)
    }
}

/// The wire a mix continues in place: the first whose source buffer is on the mix core.
fn mix_thru(shape: &Shape, buffers: &Buffers, into: &[WireId], core: DspCore) -> WireId {
    let on_core = |id: &&WireId| {
        !buffers.arrive.contains_key(*id)
            && buffers
                .source(shape, **id)
                .is_some_and(|(source, _)| source == core)
    };
    into.iter()
        .find(on_core)
        .or(into.first())
        .copied()
        .unwrap_or(WireId(0))
}

struct Lowering<'a, 'b> {
    shape: &'b Shape<'a>,
    buffers: &'b Buffers,
    builder: Builder<'a>,
    layout: &'a Layout,
    gains: Vec<WireGain>,
    timing: Timing,
    emitted: BTreeSet<Row>,
}

impl Lowering<'_, '_> {
    fn level(&self, id: WireId) -> Scened<f32> {
        self.shape.wire(id).level
    }

    fn gain(&mut self, id: WireId, at: Placement, index: u32) {
        self.gains.push(WireGain {
            wire: id,
            at,
            index,
            level: self.level(id),
        });
    }

    fn main(&self, node: Node) -> (DspCore, u16) {
        self.buffers
            .main
            .get(&node)
            .copied()
            .unwrap_or((DspCore::IO, 0))
    }

    fn input(&mut self, row: Row) {
        if !self.emitted.insert(row) {
            return;
        }
        let (core, own) = self.main(Node::Input(row));
        let hop = self.builder.lane_input(row, core, own);
        self.timing.input_hop[row.index()] += hop;
        self.copies(Node::Input(row), core, own);
    }

    /// The copies of a source after its slots; the last copy takes the thru level.
    fn copies(&mut self, node: Node, core: DspCore, own: u16) {
        let copies = self.shape.copies(node);
        let thru = self.shape.thru.get(&node).copied();
        for (index, &id) in copies.iter().enumerate() {
            let (to_core, to) = match self.buffers.arrive.get(&id) {
                Some(&remote) => remote,
                None => (core, self.buffers.copy.get(&id).copied().unwrap_or(0)),
            };
            let (at, hop) = self
                .builder
                .split(Endpoint::WireCopy(id), core, own, to_core, to);
            self.timing.wire_hop[id.index()] += hop;
            // A thru gain scales the buffer that later copies read (spec section 07).
            if index + 1 == copies.len()
                && let Some(thru) = thru
            {
                self.gain(thru, at, 5);
            }
            if matches!(
                self.shape.gain[id.index()],
                GainSite::Split | GainSite::Series
            ) {
                self.gain(id, at, 3);
            }
        }
    }

    /// Lane inputs that feed `node` and are not placed yet.
    fn inputs(&mut self, into: &[WireId]) {
        for &id in into {
            if let Node::Input(row) = self.shape.wire(id).from {
                self.input(row);
            }
        }
    }

    /// One wire into a node that has no other: a link when it arrives from another core.
    fn single(&mut self, id: WireId) {
        let Some(&to) = self.buffers.arrive.get(&id) else {
            return;
        };
        if self.shape.carrier[id.index()] == Carrier::Copy {
            return;
        }
        let from = self.buffers.source(self.shape, id).unwrap_or(to);
        let tx = self.builder.link_send(false, from, to);
        self.timing.wire_hop[id.index()] += HOP_LATENCY;
        if self.shape.gain[id.index()] == GainSite::Series {
            self.gain(id, tx, 3);
        }
    }

    /// A mix into the target's buffer: the thru source's link when it is on another core,
    /// its delay, then a delay and a receive per other source (`0x87ddd0`).
    fn mix(&mut self, target: Node, into: &[WireId], (core, own): (DspCore, u16)) {
        let thru = mix_thru(self.shape, self.buffers, into, core);
        if let Some(&arrived) = self.buffers.arrive.get(&thru)
            && self.shape.carrier[thru.index()] == Carrier::Thru
        {
            let from = self.buffers.source(self.shape, thru).unwrap_or(arrived);
            self.builder.link_send(true, from, arrived);
            self.timing.wire_hop[thru.index()] += HOP_LATENCY;
        }
        let delay = self.builder.delay(core, Endpoint::WireDelay(thru), own, 0);
        let mut sources = vec![(thru, delay)];
        for &id in into.iter().filter(|&&id| id != thru) {
            // A copy from another core arrives in its own buffer here (the split's receive);
            // any other wire is sent from its source's buffer on the source's core.
            let arrived = (self.buffers.arrive.get(&id))
                .filter(|_| self.shape.carrier[id.index()] == Carrier::Copy);
            let from = match arrived {
                Some(&arrived) => arrived,
                None => self.buffers.source(self.shape, id).unwrap_or((core, own)),
            };
            let delay_at = Endpoint::WireDelay(id);
            let (delay, rx, hop) =
                self.builder
                    .mix_source((core, own), from, delay_at, Endpoint::WireMix(id));
            self.timing.wire_hop[id.index()] += hop;
            if sources.len() == 1 && self.shape.gain[thru.index()] == GainSite::Mix {
                self.gain(thru, rx, 7);
            }
            if self.shape.gain[id.index()] == GainSite::Mix {
                self.gain(id, rx, 9);
            }
            sources.push((id, delay));
        }
        self.timing.mixes.push(Mix { target, sources });
    }

    /// `item` is `None` for a dormant block.
    fn block(&mut self, slot: Slot, item: Option<&Item>) -> Result<(), CompileError> {
        let node = Node::Block(slot);
        let into = self.shape.incoming(node);
        let (core, own) = self.main(node);
        self.inputs(&into);
        match into.as_slice() {
            &[id] => self.single(id),
            _ => self.mix(node, &into, (core, own)),
        }
        if let Some(item) = item {
            let instance = self.layout.instance(Site::Slot(slot));
            let (model, latency) = module(item, instance.map(|instance| instance.model));
            let hop = self.builder.block(slot, item, model, latency, core, own)?;
            self.timing.module.insert(slot, latency);
            self.timing.node_hop.insert(slot, hop);
        }
        self.copies(node, core, own);
        Ok(())
    }

    fn output(&mut self, row: Row) {
        if let Some(input) = self.shape.through(row) {
            self.emitted.insert(input);
            self.builder.lane_through(input, row);
            return;
        }
        let node = Node::Output(row);
        let into = self.shape.incoming(node);
        self.inputs(&into);
        let (core, own) = self.main(node);
        if into.len() >= 2 {
            self.mix(node, &into, (core, own));
        }
        self.builder.lane_output(row, core, own);
        if core != DspCore::IO {
            self.timing.output_hop[row.index()] += HOP_LATENCY;
        }
    }
}

/// The stats items of the deployed blocks: cab engines remapped per SOC in canvas order, as
/// stock remaps them per row pair (`0x5ed844`).
fn items(
    shape: &Shape,
    layout: &Layout,
    specs: &Specs,
) -> Result<BTreeMap<Slot, Item>, CompileError> {
    let mut blocks: Vec<(usize, u8, u8, Slot)> = Vec::new();
    for (&slot, block) in &shape.graph.blocks {
        if !shape.outgoing(Node::Block(slot)).is_empty() && !shape.graph.dormant.contains(&slot) {
            let soc = shape.core(slot)?.soc() as usize;
            blocks.push((soc, block.cell.row(), block.cell.column(), slot));
        }
    }
    blocks.sort();
    let mut cabs: [CabRemap; 2] = Default::default();
    let mut items = BTreeMap::new();
    for (soc, _, _, slot) in blocks {
        let Some(instance) = layout.instance(Site::Slot(slot)) else {
            return Err(super::GraphError::EmptySlot(slot).into());
        };
        let item = item(
            specs,
            &mut cabs[soc],
            ItemNode::Block(slot),
            instance.model,
            Vec::new(),
        )?;
        items.insert(slot, item);
    }
    Ok(items)
}

/// The sidechain routes of the graph's sinks: each selector over the blocks to its left. The
/// app reads them where the stock path reads [`crate::route`] (a live SOURCE, the Cortex
/// Control source flags).
pub fn sidechain_routes(
    layout: &Layout,
    graph: &Graph,
    specs: &Specs,
) -> Result<Vec<SidechainRoute>, CompileError> {
    let mut order: Vec<(super::Cell, Slot)> = (graph.blocks.iter())
        .filter(|(slot, _)| !graph.dormant.contains(slot))
        .map(|(&slot, block)| (block.cell, slot))
        .collect();
    order.sort();
    let order: Vec<Slot> = order.into_iter().map(|(_, slot)| slot).collect();
    // `sidechains` needs a model in every slot; the public callers can pass an unchecked graph.
    if let Some(&slot) = (order.iter()).find(|&&slot| layout.instance(Site::Slot(slot)).is_none()) {
        return Err(super::GraphError::EmptySlot(slot).into());
    }
    Ok(sidechains(layout, specs, &order, |sink| {
        graph.sidechain_sources(sink)
    })?)
}

/// Lowers the graph for one core per block. The graph must be checked.
pub(crate) fn lower<'a>(
    layout: &'a Layout,
    graph: &'a Graph,
    specs: &'a Specs,
    cores: &BTreeMap<Slot, DspCore>,
    routes: &[SidechainRoute],
) -> Result<Lowered, CompileError> {
    let cores = with_dormant(graph, cores);
    let shape = shape(graph, &cores)?;
    let order = order(&shape, routes)?;
    let items = items(&shape, layout, specs)?;
    let buffers = Buffers::count(&shape, &order)?;
    let mut lowering = Lowering {
        shape: &shape,
        buffers: &buffers,
        builder: Builder::new(layout, specs),
        layout,
        gains: Vec::new(),
        timing: Timing {
            wire_hop: vec![0; graph.wires.len()],
            live: shape.live.clone(),
            ..Timing::default()
        },
        emitted: BTreeSet::new(),
    };
    for &node in &order {
        match node {
            Node::Block(slot) => lowering.block(slot, items.get(&slot))?,
            Node::Output(row) => lowering.output(row),
            Node::Input(_) => {}
        }
    }
    // Sidechain plans exist only for deployed sinks, in run order (the stock source order,
    // `0x52e390`, for a stock layout).
    let mut routes: Vec<(usize, SidechainRoute)> = (routes.iter())
        .filter_map(|route| {
            let position = order.iter().position(|&n| n == Node::Block(route.sink))?;
            Some((position, *route))
        })
        .collect();
    routes.sort_by_key(|&(position, _)| position);
    let routes: Vec<SidechainRoute> = routes.into_iter().map(|(_, route)| route).collect();
    let built = lowering.builder.finish(&routes)?;
    for soc in Pair::ALL {
        let count = built.slave[soc as usize];
        if count > SLAVE_LINK_CHANNELS {
            return Err(CompileError::Links {
                kind: LinkKind::SlaveLink,
                soc,
                count: count as usize,
                limit: SLAVE_LINK_CHANNELS as usize,
            });
        }
    }
    // (O) A sink on SOC1 cannot hear a block on SOC2: stock never needs that route, and only a
    // SOC2 sink has a forward from the other SOC (`0x87e90c`). The fit then tries other cores.
    let unheard = (built.sidechains.iter())
        .filter(|sidechain| sidechain.sink.core.soc() == Pair::Upper)
        .flat_map(|sidechain| sidechain.scenes.iter().filter_map(|scene| scene.route))
        .any(|(source, _)| source.core.soc() == Pair::Lower);
    if unheard {
        return Err(CompileError::NoFit);
    }
    let mut timing = lowering.timing;
    timing.order = order;
    Ok(Lowered {
        built,
        gains: lowering.gains,
        timing,
        items,
        wires: graph
            .wires
            .iter()
            .map(|wire| (wire.from, wire.to))
            .collect(),
    })
}

/// The graph checks and the stock model checks of every site.
fn check(layout: &Layout, graph: &Graph, specs: &Specs) -> Result<(), CompileError> {
    graph.check(layout)?;
    for (site, instance) in layout.sites() {
        check_instance(site, instance, specs)?;
    }
    Ok(())
}

/// Compiles a Free Grid preset with a given fit: the core of each block and the global
/// placement. Blocks that are not on a path from an input to an output are not deployed.
pub fn compile_graph_with(
    layout: &Layout,
    graph: &Graph,
    specs: &Specs,
    options: CompileOptions,
    fit: &GraphFit,
) -> Result<DeploymentPlan, CompileError> {
    check(layout, graph, specs)?;
    let routes = sidechain_routes(layout, graph, specs)?;
    let lowered = lower(layout, graph, specs, &fit.cores, &routes)?;
    let alignment = super::align::align(layout, &lowered, fit.gate_core, options.ddc);
    let gate = fit
        .gate_core
        .map(|core| GatePlan::new(layout, specs, core, fed_rows(layout)));
    let built = lowered.built;
    let lane_routes = crate::gate::lane_routes(layout, &built.routers, gate.as_ref(), &built);
    let mut slots = built.slots.into_iter();
    let mut blobs = built.blobs.into_iter();
    let cores = DspCore::ALL.map(|core| CorePlan {
        core,
        slots: slots.next().unwrap_or_default(),
        blobs: blobs.next().unwrap_or_default(),
        usage: fit.usage[core.index()],
        budget: fit.budgets[core.index()],
    });
    let empty = |pair| Group {
        pair,
        items: Vec::new(),
        outputs: Vec::new(),
    };
    Ok(DeploymentPlan {
        cores,
        links: built.links,
        sidechains: built.sidechains,
        delays: Default::default(),
        lane_latency: alignment.lanes,
        gate_core: fit.gate_core,
        inhibited: fit.inhibited,
        ddc: options.ddc,
        // (O) A Free Grid plan keeps its cores in `blocks`; the stock masks do not apply.
        assignment: Assignment {
            groups: [empty(Pair::Upper), empty(Pair::Lower)],
            masks: [0; 2],
        },
        routers: built.routers,
        blocks: built.blocks,
        delay_writes: alignment.writes,
        lane_routes,
        gate,
        // (O) A Free Grid bypass compiles the graph again, so the plan keeps no stock latency
        // terms ([`DeploymentPlan::without_stock_latency`]).
        latency: Default::default(),
        wire_gains: lowered.gains,
    })
}

/// Compiles a Free Grid preset with the owned fit over all four cores.
pub fn compile_graph(
    layout: &Layout,
    graph: &Graph,
    specs: &Specs,
    options: CompileOptions,
) -> Result<DeploymentPlan, CompileError> {
    check(layout, graph, specs)?;
    let fit = fit_graph(layout, graph, specs, options.globals)?;
    compile_graph_with(layout, graph, specs, options, &fit)
}

/// [`compile_graph`] that keeps the cores of `kept` while the result fits (an edit, or the
/// stored cores of field 7004); a block without a kept core goes to the core of its source.
/// The full fit runs when the kept assignment does not fit or `kept` is empty.
pub fn compile_graph_keeping(
    layout: &Layout,
    graph: &Graph,
    specs: &Specs,
    options: CompileOptions,
    kept: &BTreeMap<Slot, DspCore>,
) -> Result<DeploymentPlan, CompileError> {
    check(layout, graph, specs)?;
    let fit = fit_graph_keeping(layout, graph, specs, options.globals, kept)?;
    compile_graph_with(layout, graph, specs, options, &fit)
}
