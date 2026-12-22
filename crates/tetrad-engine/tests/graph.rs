//! Free Grid contracts on a small synthetic catalog (no stock data).
//!
//! The main proof: a stock layout converted to a graph and compiled with the stock cores gives
//! the stock plan. The only differences are deliberate: no 10003 crossover heads (a Free Grid
//! has no crossover), wire endpoints for the junction routers, and no stock junction tables.

use std::collections::BTreeMap;

use tetrad_catalog::{Catalog, Specs};
use tetrad_engine::graph::{
    CANVAS_COLUMNS, Cell, ConvertError, Graph, GraphError, GraphFit, MAX_WIRES, Node as GraphNode,
    WIRE_UNITY, Wire, WireId, compile_graph, compile_graph_with, convert_layout, fit_graph,
};
use tetrad_engine::{
    CompileError, CompileOptions, DeploymentPlan, DspCore, Endpoint, Globals, InputPort, Layout,
    ModelId, Node, OutputPort, Pair, Placement, Row, SceneIndex, Scened, Site, Slot, compile,
};

const MODELS: &str = "<Models>\
<Category id='0' name='Drive'>\
<Model id='1' name='Light' blob='light'><Parameter name='GAIN' type='float' min='0' max='10' defaultValue='5'/></Model>\
<Model id='2' name='Heavy' blob='heavy'><Parameter name='GAIN' type='float' min='0' max='10' defaultValue='5'/></Model>\
<Model id='3' name='Big' blob='big'><Parameter name='GAIN' type='float' min='0' max='10' defaultValue='5'/></Model>\
</Category>\
<Category id='5' name='Compressor'>\
<Model id='5018' name='Comp' blob='comp' sidechain='1'><Parameter name='THRESHOLD' type='float' min='-48' max='0' defaultValue='-40'/><Parameter name='SOURCE' type='rotarySwitch' min='0' max='44' defaultValue='0' dynamic='true' stepNames='Off'/></Model>\
</Category>\
<Category id='13' name='FX Loop'><Model id='13004' name='FX Loop 1'><Parameter name='SEND' type='float' min='0' max='10' defaultValue='5'/></Model></Category>\
<Category id='10' name='Splitter' hidden='true'><Model id='10004' name='Splitter'><Parameter name='TYPE' type='switch' min='0' max='2' steps='3' defaultValue='0'/><Parameter name='STEREO' type='switch' min='0' max='1' defaultValue='0'/><Parameter name='BALANCE' type='float' min='0' max='10' defaultValue='5'/><Parameter name='LEVEL TO A' type='float' min='MIN_MIXER_DB' max='MAX_MIXER_DB' defaultValue='0'/><Parameter name='LEVEL TO B' type='float' min='MIN_MIXER_DB' max='MAX_MIXER_DB' defaultValue='0'/><Parameter name='FREQUENCY' type='float' min='20' max='20000' defaultValue='400'/><Parameter name='MODE' type='switch' min='0' max='1' defaultValue='0'/></Model><Model id='10003' name='LR Crossover' blob='lr' hidden='true'><Parameter name='FREQ' type='float' min='20' max='20000' defaultValue='20'/><Parameter name='MODE' type='switch' min='0' max='1' defaultValue='0'/></Model></Category>\
<Category id='11' name='Mixer' hidden='true'><Model id='11000' name='Mixer'><Parameter name='LEVEL A' type='float' min='MIN_MIXER_DB' max='MAX_MIXER_DB' defaultValue='0'/><Parameter name='PAN A' type='float' min='0' max='10' defaultValue='5'/><Parameter name='LEVEL B' type='float' min='MIN_MIXER_DB' max='MAX_MIXER_DB' defaultValue='0'/></Model></Category>\
<Category id='23' name='Lane Output' hidden='true'><Model id='23000' name='Lane Output'><Parameter name='VOLUME' type='float' min='0' max='1' defaultValue='0.76923'/><Parameter name='PAN' type='float' min='0' max='1' defaultValue='0.5'/><Parameter name='MUTE' type='switch' min='0' max='1' defaultValue='0'/><Parameter name='SOLO' type='switch' min='0' max='1' defaultValue='0'/></Model></Category>\
<Category id='28' name='InputGateControl'><Model id='28000' name='Input Gate Control' internal='true'><Parameter name='NOISE REDUCTION' type='float' min='0' max='100' defaultValue='30'/><Parameter name='BYPASS' type='switch' min='0' max='1' steps='2' defaultValue='1'/><Parameter name='GAIN REDUCTION' type='grMeter' min='-40' max='0' defaultValue='-40'/><Parameter name='INPUT GAIN' type='float' min='-24' max='24' defaultValue='0'/></Model></Category>\
</Models>";

const REPORT: &str = "<ModuleReport>\
<Kernel core='0' cpu='0' dm_heap='0' pm_heap='0' sd_heap='0'/>\
<Kernel core='1' cpu='2' dm_heap='0' pm_heap='0' sd_heap='0'/>\
<Kernel core='2' cpu='0' dm_heap='0' pm_heap='0' sd_heap='0'/>\
<Kernel core='3' cpu='0' dm_heap='0' pm_heap='0' sd_heap='0'/>\
<Module id='1' name='Light' blob_name='light' category='0' dm_heap='100' pm_heap='10' sd_heap='0' dma='0' dm='10' pm='0' sw='100' nw='0' Latency='16'><Test name='Stimulus High' avg='10'/></Module>\
<Module id='2' name='Heavy' blob_name='heavy' category='0' dm_heap='100' pm_heap='10' sd_heap='0' dma='0' dm='10' pm='0' sw='100' nw='0' Latency='0'><Test name='Stimulus High' avg='95'/></Module>\
<Module id='3' name='Big' blob_name='big' category='0' dm_heap='100' pm_heap='10' sd_heap='0' dma='0' dm='10' pm='0' sw='100' nw='0' Latency='0'><Test name='Stimulus High' avg='80'/></Module>\
<Module id='5018' name='Comp' blob_name='comp' category='5' dm_heap='100' pm_heap='10' sd_heap='0' dma='0' dm='10' pm='0' sw='100' nw='0' Latency='0'><Test name='Stimulus High' avg='5'/></Module>\
<Module id='10003' name='LR Crossover' blob_name='lr' category='10' dm_heap='100' pm_heap='10' sd_heap='0' dma='0' dm='10' pm='0' sw='100' nw='0' Latency='0'><Test name='Stimulus High' avg='1'/></Module>\
</ModuleReport>";

const LIGHT: ModelId = ModelId(1);
const HEAVY: ModelId = ModelId(2);
const BIG: ModelId = ModelId(3);
const COMP: ModelId = ModelId(5018);
const FX_LOOP: ModelId = ModelId(13_004);

fn specs() -> Specs {
    Specs::resolve(&Catalog::parse(MODELS, REPORT).unwrap()).unwrap()
}

fn slot(row: u8, column: u8) -> Slot {
    Slot {
        row: Row::new(row).unwrap(),
        column: tetrad_engine::Column::new(column).unwrap(),
    }
}

fn row(index: u8) -> Row {
    Row::new(index).unwrap()
}

fn options(input_gate: bool, global_eq: bool) -> CompileOptions {
    CompileOptions {
        globals: Globals {
            input_gate,
            global_eq,
        },
        ddc: true,
    }
}

/// Row `row` reads Input 1 and writes XLR 1/2, with `blocks` in its columns.
fn layout(specs: &Specs, rows: &[(u8, &[(u8, ModelId)])]) -> Layout {
    let mut layout = Layout::default();
    for &(row, blocks) in rows {
        let lane = layout.lane_mut(Row::new(row).unwrap());
        lane.input = InputPort::Input1;
        lane.output = OutputPort::Xlr1And2;
        for &(column, model) in blocks {
            layout.add_block(slot(row, column), model, specs).unwrap();
        }
    }
    layout
}

fn junctions(layout: &mut Layout, specs: &Specs, pair: Pair, split: Option<u8>, mix: Option<u8>) {
    let column = |c: u8| tetrad_engine::Column::new(c).unwrap();
    let junctions = layout.pair_mut(pair);
    junctions.split = split.map(column);
    junctions.merge = mix.map(column);
    junctions.splitter = Some(tetrad_engine::new_instance(specs.model(10_004).unwrap()));
    junctions.mixer = Some(tetrad_engine::new_instance(specs.model(11_000).unwrap()));
}

/// The stock layouts of `tests/deploy.rs` and the shapes the stock router builder covers.
fn stock_layouts(specs: &Specs) -> Vec<(&'static str, Layout)> {
    let mut split_pair = layout(specs, &[(0, &[(1, LIGHT)])]);
    junctions(&mut split_pair, specs, Pair::Upper, Some(0), Some(3));
    let mut parallel = layout(specs, &[(0, &[(0, LIGHT)]), (1, &[(2, COMP)])]);
    parallel.lane_mut(row(1)).input = InputPort::Empty;
    parallel.lane_mut(row(1)).output = OutputPort::Empty;
    junctions(&mut parallel, specs, Pair::Upper, Some(0), Some(7));
    let mut split_only = layout(
        specs,
        &[
            (0, &[(0, LIGHT), (2, LIGHT)]),
            (1, &[(3, LIGHT), (5, LIGHT)]),
        ],
    );
    split_only.lane_mut(row(1)).input = InputPort::Empty;
    junctions(&mut split_only, specs, Pair::Upper, Some(1), None);
    let mut merge_only = layout(specs, &[(0, &[(0, LIGHT)]), (1, &[(1, LIGHT)])]);
    merge_only.lane_mut(row(1)).output = OutputPort::Empty;
    junctions(&mut merge_only, specs, Pair::Upper, None, Some(7));
    let mut lower_split = layout(
        specs,
        &[
            (2, &[(0, LIGHT), (3, LIGHT)]),
            (3, &[(1, COMP), (2, LIGHT)]),
        ],
    );
    lower_split.lane_mut(row(3)).input = InputPort::Empty;
    lower_split.lane_mut(row(3)).output = OutputPort::Empty;
    junctions(&mut lower_split, specs, Pair::Lower, Some(1), Some(4));
    let mut sidechain = layout(specs, &[(0, &[(1, LIGHT), (3, COMP)])]);
    sidechain
        .instance_mut(Site::Slot(slot(0, 3)))
        .unwrap()
        .params[1] = Scened::Fixed(1.0);
    vec![
        (
            "light upper row",
            layout(specs, &[(0, &[(2, LIGHT), (3, LIGHT)])]),
        ),
        (
            "heavy pair",
            layout(specs, &[(0, &[(0, HEAVY), (1, HEAVY)])]),
        ),
        (
            "full SOC1",
            layout(specs, &[(0, &[(0, HEAVY)]), (1, &[(0, HEAVY)])]),
        ),
        ("SOC2 row", layout(specs, &[(2, &[(0, LIGHT)])])),
        (
            "two SOCs",
            layout(specs, &[(0, &[(2, LIGHT), (3, LIGHT)]), (2, &[(2, LIGHT)])]),
        ),
        (
            "sidechains on both SOCs",
            layout(specs, &[(0, &[(1, COMP)]), (2, &[(1, COMP)])]),
        ),
        ("sidechain from a block", sidechain),
        (
            "FX loops",
            layout(
                specs,
                &[(0, &[(0, LIGHT), (1, FX_LOOP)]), (2, &[(0, FX_LOOP)])],
            ),
        ),
        ("split and mix, empty path B", split_pair),
        ("parallel path B", parallel),
        ("split only", split_only),
        ("mix only", merge_only),
        ("lower pair split and mix", lower_split),
        (
            "level-one best score",
            layout(specs, &[(0, &[(0, BIG), (1, LIGHT)])]),
        ),
    ]
}

/// Placements of a plan, renumbered with `map`.
fn remap(plan: &mut DeploymentPlan, map: impl Fn(Placement) -> Placement) {
    let at = |p: &mut Placement| *p = map(*p);
    let opt = |p: &mut Option<Placement>| {
        if let Some(p) = p {
            *p = map(*p);
        }
    };
    for core in &mut plan.cores {
        for deployed in &mut core.slots {
            at(&mut deployed.placement);
            deployed.setup.iter_mut().for_each(|w| at(&mut w.at));
        }
    }
    for link in &mut plan.links {
        at(&mut link.from);
        at(&mut link.to);
    }
    for sidechain in &mut plan.sidechains {
        at(&mut sidechain.sink);
        opt(&mut sidechain.router);
        opt(&mut sidechain.source_router);
        for scene in &mut sidechain.scenes {
            if let Some((p, _)) = &mut scene.route {
                at(p);
            }
        }
    }
    let r = &mut plan.routers;
    for p in r
        .lane_input
        .iter_mut()
        .chain(&mut r.lane_output)
        .chain(&mut r.output_delay)
    {
        opt(p);
    }
    r.split.iter_mut().chain(&mut r.merge).for_each(opt);
    r.merge_delay.iter_mut().flatten().for_each(opt);
    r.heads.iter_mut().for_each(opt);
    plan.blocks.values_mut().for_each(at);
    plan.delay_writes
        .iter_mut()
        .flatten()
        .for_each(|w| at(&mut w.at));
    plan.lane_routes.iter_mut().for_each(|w| at(&mut w.at));
}

/// The junction endpoints of both compilers as one class each.
fn junction_classes(plan: &mut DeploymentPlan) {
    let copy = Endpoint::WireCopy(WireId::new(0).unwrap());
    let mix = Endpoint::WireMix(WireId::new(0).unwrap());
    let delay = Endpoint::WireDelay(WireId::new(0).unwrap());
    let class = |endpoint: Endpoint| match endpoint {
        Endpoint::Split(_) | Endpoint::WireCopy(_) => copy,
        Endpoint::Merge(_) | Endpoint::WireMix(_) => mix,
        Endpoint::MergeDelay { .. } | Endpoint::WireDelay(_) => delay,
        other => other,
    };
    for deployed in plan.cores.iter_mut().flat_map(|core| &mut core.slots) {
        deployed.node = match deployed.node {
            Node::Send(e) => Node::Send(class(e)),
            Node::Receive(e) => Node::Receive(class(e)),
            Node::Delay(e) => Node::Delay(class(e)),
            other => other,
        };
    }
}

/// The stock plan as the Free Grid gives it: (O) without the 10003 crossover heads and their
/// blob loads, without the junction tables, with junction endpoints as classes, and with no
/// lane latency for a row that has no output in the graph (a mixed path B).
fn normalized_stock(stock: DeploymentPlan, graph: &Graph, free: &DeploymentPlan) -> DeploymentPlan {
    // The stock in-place bypass terms; a Free Grid bypass compiles again.
    let mut stock = stock.without_stock_latency();
    let mut kept: Vec<Vec<Option<u8>>> = Vec::new();
    for core in &mut stock.cores {
        let mut next = 0u8;
        let mut map = Vec::new();
        let mut dropped_blobs = Vec::new();
        for deployed in &core.slots {
            if matches!(deployed.node, Node::PathHead { .. }) {
                map.push(None);
                dropped_blobs.extend(deployed.blob);
            } else {
                map.push(Some(next));
                next += 1;
            }
        }
        core.slots
            .retain(|deployed| !matches!(deployed.node, Node::PathHead { .. }));
        let blob_map: Vec<Option<usize>> = {
            let mut next = 0;
            (0..core.blobs.len())
                .map(|index| {
                    if dropped_blobs.contains(&index) {
                        None
                    } else {
                        next += 1;
                        Some(next - 1)
                    }
                })
                .collect()
        };
        let mut index = 0;
        core.blobs.retain(|_| {
            index += 1;
            !dropped_blobs.contains(&(index - 1))
        });
        for deployed in &mut core.slots {
            deployed.blob = deployed.blob.and_then(|blob| blob_map[blob]);
        }
        kept.push(map);
    }
    stock.routers.heads = [None; 4];
    remap(&mut stock, |p| {
        let new = kept[p.core.index()][p.slot.index()].expect("a head is not referenced");
        renumber(free, p, new)
    });
    stock.routers.split = [None; 2];
    stock.routers.merge = [None; 2];
    stock.routers.merge_delay = [[None; 2]; 2];
    stock.routers.heads = [None; 4];
    stock.delays = Default::default();
    for lane in 0..4 {
        if graph
            .wires_into(GraphNode::Output(row(lane as u8)))
            .next()
            .is_none()
        {
            stock.lane_latency[lane] = [0; 8];
        }
    }
    stock.assignment = free.assignment.clone();
    stock.wire_gains = free.wire_gains.clone();
    junction_classes(&mut stock);
    stock
}

/// A placement with a new slot index: placements have no public constructor, so take the
/// placement of that index from a plan that holds it.
fn renumber(plan: &DeploymentPlan, at: Placement, slot: u8) -> Placement {
    plan.cores[at.core.index()]
        .slots
        .get(usize::from(slot))
        .map_or(at, |deployed| deployed.placement)
}

/// THE MAIN PROOF (spec phase 2): each stock layout as a graph, with the cores the stock fit
/// chose, gives the stock plan: the same slots in the same order, the same router setup writes,
/// buffers (layout words), links and channels, sidechain plans, lane routes, gate plan and
/// alignment writes in each scene.
#[test]
fn converted_stock_layouts_compile_to_the_stock_plan() {
    let specs = specs();
    for (name, layout) in stock_layouts(&specs) {
        for options in [options(false, false), options(true, true)] {
            let stock = compile(&layout, &specs, options).unwrap();
            let converted = convert_layout(&layout, &specs).unwrap();
            let fit = GraphFit::from_plan(&stock);
            let mut free =
                compile_graph_with(&converted.layout, &converted.graph, &specs, options, &fit)
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
            let expected = normalized_stock(stock, &converted.graph, &free);
            junction_classes(&mut free);
            assert_eq!(free.cores, expected.cores, "{name}: run lists");
            assert_eq!(free, expected, "{name}: plan");
        }
    }
}

/// Phase 4: Balance and A/B splitter levels and the Mixer levels become wire levels per scene.
/// Each wire drives the gain the stock junction push writes: the split router's thru (5) and
/// output (3) gains, the merge router's thru (7) and return (9) gains. (The law itself is the
/// sender's; tetrad-dsp-host compares the writes.)
#[test]
fn junction_levels_become_wire_gains_on_the_junction_routers() {
    let specs = specs();
    let mut layout = layout(
        &specs,
        &[(0, &[(0, LIGHT), (2, LIGHT)]), (1, &[(3, LIGHT)])],
    );
    layout.lane_mut(row(1)).input = InputPort::Empty;
    layout.lane_mut(row(1)).output = OutputPort::Empty;
    junctions(&mut layout, &specs, Pair::Upper, Some(1), Some(5));
    let pair = layout.pair_mut(Pair::Upper);
    let splitter = pair.splitter.as_mut().unwrap();
    // A/B in scene 1, Balance at 0.25 elsewhere.
    let mut kind = [0.0; 8];
    kind[1] = 0.5;
    splitter.params[0] = Scened::PerScene(kind);
    splitter.params[2] = Scened::Fixed(0.25);
    splitter.params[3] = Scened::Fixed(0.6);
    splitter.params[4] = Scened::Fixed(0.0);
    let mixer = pair.mixer.as_mut().unwrap();
    mixer.params[0] = Scened::Fixed(0.5);
    let mut bypass = [false; 8];
    bypass[2] = true;
    mixer.bypass = Scened::PerScene(bypass);
    let stock = compile(&layout, &specs, options(false, false)).unwrap();
    let converted = convert_layout(&layout, &specs).unwrap();
    let free = compile_graph_with(
        &converted.layout,
        &converted.graph,
        &specs,
        options(false, false),
        &GraphFit::from_plan(&stock),
    )
    .unwrap();
    let gains: Vec<(u32, Scened<f32>)> =
        free.wire_gains.iter().map(|g| (g.index, g.level)).collect();
    let indices: Vec<u32> = gains.iter().map(|&(index, _)| index).collect();
    assert_eq!(
        indices,
        [5, 3, 7, 9],
        "split thru, split copy, mix thru, mix return"
    );
    let scene = |s: u8| SceneIndex::new(s).unwrap();
    // A/B in scene 1: the stored levels; Balance elsewhere: the inverse law of balance(x).
    assert_eq!(gains[0].1.at(scene(1)), 0.6);
    assert_eq!(gains[1].1.at(scene(1)), 0.0);
    assert!(gains[1].1.at(scene(0)) > 0.0 && gains[1].1.at(scene(0)) < WIRE_UNITY);
    assert_eq!(gains[2].1, Scened::Fixed(0.5));
    // The bypassed Mixer mutes path B in scene 2 only.
    assert_eq!(gains[3].1.at(scene(2)), 0.0);
    assert_eq!(gains[3].1.at(scene(0)), WIRE_UNITY);
    // The gains sit on the routers in the stock junction positions: the split copy and the
    // mix receive (the equivalence test pins their places in the run list).
    let nodes: Vec<Node> = (free.wire_gains.iter())
        .map(|g| free.slot(g.at).unwrap().node)
        .collect();
    assert!(matches!(nodes[0], Node::Send(Endpoint::WireCopy(_))) && nodes[0] == nodes[1]);
    assert!(matches!(nodes[2], Node::Receive(Endpoint::WireMix(_))) && nodes[2] == nodes[3]);
    let merge = free.wire_gains[3].at;
    // A scene change pushes them before the blocks.
    let ops = tetrad_engine::push_ops(&free, &converted.layout, scene(2));
    let _ = stock;
    assert_eq!(
        ops[3],
        tetrad_engine::PlanOp::WireGain {
            at: merge,
            index: 9,
            level: 0.0
        }
    );
}

fn block(graph: &mut Graph, slot: Slot, column: u8, row: u8) {
    graph
        .add_node(GraphNode::Block(slot), Cell::new(column, row).unwrap())
        .unwrap();
}

/// The Input and Output blocks of `lane` at the left and right edges, in canvas row `lane`.
fn io(graph: &mut Graph, lane: u8) {
    let last = CANVAS_COLUMNS - 1;
    let at = |column| Cell::new(column, lane).unwrap();
    graph.add_node(GraphNode::Input(row(lane)), at(0)).unwrap();
    graph
        .add_node(GraphNode::Output(row(lane)), at(last))
        .unwrap();
}

fn wire(graph: &mut Graph, from: GraphNode, to: GraphNode, level: f32) -> WireId {
    graph
        .add_wire(Wire {
            level: Scened::Fixed(level),
            ..Wire::unity(from, to)
        })
        .unwrap()
}

/// A shape stock cannot express: a 3-way split from the input and a 3-way mix (U1, U2). Each
/// extra target is a local send; the last send carries the thru level, because a thru gain
/// scales the buffer that later sends read. Each extra source is a delay and a receive; the
/// first receive carries the thru level. A level in series on one core is a send to a new
/// buffer (U7); an unconnected block is not deployed.
#[test]
fn three_way_split_and_mix_on_one_core() {
    let specs = specs();
    let blocks = [slot(0, 0), slot(1, 0), slot(2, 0), slot(3, 0), slot(0, 1)];
    let mut layout = Layout::default();
    layout.lane_mut(row(0)).input = InputPort::Input1;
    layout.lane_mut(row(0)).output = OutputPort::Xlr1And2;
    for &at in &blocks {
        layout.add_block(at, LIGHT, &specs).unwrap();
    }
    let mut graph = Graph::default();
    for (index, &at) in blocks[..3].iter().enumerate() {
        block(&mut graph, at, 1, index as u8);
    }
    block(&mut graph, blocks[3], 2, 0);
    block(&mut graph, blocks[4], 5, 5);
    io(&mut graph, 0);
    let input = GraphNode::Input(row(0));
    let [a, b, c, mix] = [0, 1, 2, 3].map(|i| GraphNode::Block(blocks[i]));
    let thru = wire(&mut graph, input, a, 0.5);
    wire(&mut graph, input, b, 0.6);
    let last = wire(&mut graph, input, c, 0.7);
    for source in [a, b, c] {
        wire(&mut graph, source, mix, WIRE_UNITY);
    }
    let series = wire(&mut graph, mix, GraphNode::Output(row(0)), 0.4);
    let plan = compile_graph(&layout, &graph, &specs, options(false, false)).unwrap();
    assert!(
        plan.block(blocks[4]).is_none(),
        "an unconnected block is not deployed"
    );
    assert!(plan.links.is_empty());
    let core = plan.block(blocks[0]).unwrap().core;
    let nodes: Vec<Node> = plan.cores[core.index()]
        .slots
        .iter()
        .map(|s| s.node)
        .collect();
    let count = |f: fn(&Node) -> bool| nodes.iter().filter(|n| f(n)).count();
    assert_eq!(count(|n| matches!(n, Node::Send(Endpoint::WireCopy(_)))), 3);
    assert_eq!(
        count(|n| matches!(n, Node::Receive(Endpoint::WireMix(_)))),
        2
    );
    assert_eq!(
        count(|n| matches!(n, Node::Delay(Endpoint::WireDelay(_)))),
        3
    );
    let gain = |id: WireId, index: u32| {
        plan.wire_gains
            .iter()
            .find(|g| g.wire == id && g.index == index)
            .map(|g| plan.slot(g.at).unwrap().node)
    };
    let last_copy = Some(Node::Send(Endpoint::WireCopy(last)));
    assert_eq!(
        [gain(thru, 5), gain(last, 3)],
        [last_copy, last_copy],
        "the last send has the thru gain"
    );
    assert_eq!(
        gain(series, 3),
        Some(Node::Send(Endpoint::WireCopy(series)))
    );
    // All paths have one block of 16 samples: no mix delay in any scene.
    assert!(
        plan.delay_writes[0]
            .iter()
            .all(|w| w.value == tetrad_engine::RouterValue::Int(0))
    );
    assert_eq!(plan.lane_latency[0][0], 32);
}

/// The graph check: left to right only, ends on the canvas, one node per cell (blocks and
/// Input and Output blocks), no duplicate wire, levels in 0..=1, the wire limit; a move of a
/// block or of an Input block removes the wires that would go right to left.
#[test]
fn the_graph_check_refuses_what_cannot_deploy() {
    let specs = specs();
    let mut layout = Layout::default();
    layout.add_block(slot(0, 0), LIGHT, &specs).unwrap();
    layout.add_block(slot(0, 1), LIGHT, &specs).unwrap();
    let mut graph = Graph::default();
    block(&mut graph, slot(0, 0), 3, 0);
    assert_eq!(graph.check(&layout), Err(GraphError::NoCell(slot(0, 1))));
    let (b_node, taken) = (GraphNode::Block(slot(0, 1)), Cell::new(3, 0).unwrap());
    assert_eq!(
        graph.add_node(b_node, taken),
        Err(GraphError::CellTaken(taken))
    );
    let input = GraphNode::Input(row(0));
    assert_eq!(
        graph.add_node(input, taken),
        Err(GraphError::CellTaken(taken))
    );
    block(&mut graph, slot(0, 1), 4, 0);
    let (a, b) = (GraphNode::Block(slot(0, 0)), GraphNode::Block(slot(0, 1)));
    assert!(matches!(
        graph.add_wire(Wire::unity(b, a)),
        Err(GraphError::RightToLeft { .. })
    ));
    assert!(matches!(
        graph.add_wire(Wire::unity(GraphNode::Output(row(0)), a)),
        Err(GraphError::Direction { .. })
    ));
    // A wire to an Input or Output block that is not on the canvas.
    assert_eq!(
        graph.add_wire(Wire::unity(input, a)),
        Err(GraphError::NoIo(input))
    );
    let id = wire(&mut graph, a, b, WIRE_UNITY);
    assert!(matches!(
        graph.add_wire(Wire::unity(a, b)),
        Err(GraphError::Duplicate { .. })
    ));
    assert!(
        graph
            .set_wire_level(id, SceneIndex::new(0).unwrap(), 1.5)
            .is_err()
    );
    assert_eq!(graph.check(&layout), Ok(()));
    // The public fit takes an unchecked graph: a block with no model is an error, no panic.
    let globals = options(false, false).globals;
    assert!(fit_graph(&Layout::default(), &graph, &specs, globals).is_err());
    assert!(Cell::new(12, 0).is_err() && Cell::new(0, 6).is_err());
    assert_eq!(graph.moved_wires(b_node, Cell::new(2, 1).unwrap()), [id]);
    let removed = graph.move_node(b_node, Cell::new(2, 1).unwrap()).unwrap();
    assert_eq!(removed.len(), 1);
    assert!(graph.wires.is_empty());
    // An Input block moved to the column of a target (b, column 2) loses that wire only; its
    // wire to a (column 3) stays.
    graph.add_node(input, Cell::new(0, 0).unwrap()).unwrap();
    wire(&mut graph, input, a, WIRE_UNITY);
    let to_b = wire(&mut graph, input, b, WIRE_UNITY);
    let at_b = Cell::new(2, 0).unwrap();
    assert_eq!(graph.moved_wires(input, at_b), [to_b]);
    let removed = graph.move_node(input, at_b).unwrap();
    assert_eq!(removed.iter().map(|w| w.to).collect::<Vec<_>>(), [b]);
    assert_eq!(graph.column(input), Some(2));
    assert_eq!(graph.remove_node(input).len(), 1);
    assert_eq!((graph.cell(input), graph.wires.len()), (None, 0));
    let mut full = Graph {
        wires: vec![
            Wire::unity(GraphNode::Input(row(0)), GraphNode::Output(row(0)));
            MAX_WIRES + 1
        ],
        ..Graph::default()
    };
    assert_eq!(
        full.check(&Layout::default()),
        Err(GraphError::Wires(MAX_WIRES + 1))
    );
    full.wires.truncate(1);
    assert_eq!(
        full.check(&Layout::default()),
        Err(GraphError::NoIo(GraphNode::Input(row(0))))
    );
}

/// (O) The cells are view data: a move of the Input and Output blocks and of a block compiles to
/// the same plan, and the edit is no redeploy.
#[test]
fn a_move_to_other_cells_does_not_change_the_plan() {
    let specs = specs();
    let a = slot(0, 0);
    let layout = lane_layout(&specs, &[a]);
    let mut graph = Graph::default();
    io(&mut graph, 0);
    block(&mut graph, a, 5, 2);
    let (input, output) = (GraphNode::Input(row(0)), GraphNode::Output(row(0)));
    wire(&mut graph, input, GraphNode::Block(a), WIRE_UNITY);
    wire(&mut graph, GraphNode::Block(a), output, 0.5);
    let plan = compile_graph(&layout, &graph, &specs, options(true, true)).unwrap();
    let mut moved = graph.clone();
    moved.move_node(input, Cell::new(4, 5).unwrap()).unwrap();
    moved.move_node(output, Cell::new(6, 0).unwrap()).unwrap();
    let cell = Cell::new(5, 4).unwrap();
    moved.move_node(GraphNode::Block(a), cell).unwrap();
    assert_eq!(moved.wires, graph.wires);
    let moved_plan = compile_graph(&layout, &moved, &specs, options(true, true)).unwrap();
    assert_eq!(moved_plan, plan);
    let scene = SceneIndex::new(0).unwrap();
    let (mut deployment, _) = tetrad_engine::Deployment::new_free(
        layout,
        graph,
        &specs,
        options(true, true),
        scene,
        Default::default(),
    )
    .unwrap();
    let update = deployment
        .edit_graph(&specs, |_, graph| {
            *graph = moved.clone();
            Ok(())
        })
        .unwrap();
    assert_eq!(update, tetrad_engine::Update::Ops(Vec::new()));
    assert_eq!(deployment.graph(), Some(&moved));
    assert_eq!(deployment.plan(), &plan);
}

/// (O) A converted path takes at most 10 blocks: the first and last canvas columns hold the
/// Input and Output blocks.
#[test]
fn a_layout_too_wide_for_the_canvas_is_refused() {
    let specs = specs();
    let row_of = |count: u8| (0..count).map(|column| (column, LIGHT)).collect::<Vec<_>>();
    for (lower, fits) in [(2, true), (3, false)] {
        let (upper, lower_row) = (row_of(8), row_of(lower));
        let mut layout = layout(&specs, &[(0, &upper), (2, &lower_row)]);
        layout.lane_mut(row(0)).output = OutputPort::NextRow3;
        let converted = convert_layout(&layout, &specs);
        match fits {
            true => {
                let graph = converted.unwrap().graph;
                assert_eq!(graph.column(GraphNode::Block(slot(2, 1))), Some(10));
                assert_eq!(
                    graph.cell(GraphNode::Output(row(2))),
                    Some(Cell::new(CANVAS_COLUMNS - 1, 2).unwrap())
                );
            }
            false => assert_eq!(converted, Err(ConvertError::TooWide)),
        }
    }
}

/// Phase 3: the owned fit is deterministic and, on each stock-expressible layout, needs no
/// more core crossings (links) than the stock fit, unless it keeps a global feature that stock
/// turns off. A chain that fits on core 1 only without the Global EQ keeps the EQ on two cores.
#[test]
fn the_owned_fit_is_deterministic_and_no_worse_than_stock() {
    let specs = specs();
    for (name, layout) in stock_layouts(&specs) {
        let options = options(true, true);
        let stock = compile(&layout, &specs, options).unwrap();
        let converted = convert_layout(&layout, &specs).unwrap();
        let first = fit_graph(&converted.layout, &converted.graph, &specs, options.globals);
        let second = fit_graph(&converted.layout, &converted.graph, &specs, options.globals);
        assert_eq!(first, second, "{name}");
        let plan = compile_graph(&converted.layout, &converted.graph, &specs, options).unwrap();
        assert!(
            plan.links.len() <= stock.links.len() || plan.inhibited != stock.inhibited,
            "{name}: {} links, stock {}",
            plan.links.len(),
            stock.links.len()
        );
        for core in &plan.cores {
            assert!(core.usage.fits(&core.budget), "{name}: {core:?}");
        }
    }
    let (layout, graph) = parallel(&specs, 1, 9);
    let fit = fit_graph(&layout, &graph, &specs, options(true, true).globals).unwrap();
    assert_eq!(fit.inhibited, Default::default());
}

/// `paths` parallel chains of `length` LIGHT blocks between Input 1 and Output 1.
fn parallel(specs: &Specs, paths: u8, length: u8) -> (Layout, Graph) {
    let slots: Vec<Slot> = (0..paths * length).map(|i| slot(i / 8, i % 8)).collect();
    let mut graph = Graph::default();
    io(&mut graph, 0);
    for (path, chain) in (0u8..).zip(slots.chunks(length.into())) {
        let mut from = GraphNode::Input(row(0));
        for (step, &at) in (0u8..).zip(chain) {
            block(&mut graph, at, 1 + path / 6 * length + step, path % 6);
            wire(&mut graph, from, GraphNode::Block(at), WIRE_UNITY);
            from = GraphNode::Block(at);
        }
        wire(&mut graph, from, GraphNode::Output(row(0)), WIRE_UNITY);
    }
    (lane_layout(specs, &slots), graph)
}

/// The routers of a wide split and mix fill the 30 slots of a core before its CPU is full: the
/// fit then moves blocks to other cores. 16 paths fit on no cores.
#[test]
fn parallel_paths_spread_over_the_cores() {
    let specs = specs();
    for (paths, length) in [(8, 1), (10, 1), (4, 4)] {
        let (layout, graph) = parallel(&specs, paths, length);
        let plan = compile_graph(&layout, &graph, &specs, options(true, true)).unwrap();
        assert_eq!(signal_errors(&plan, &graph), Vec::<String>::new());
    }
    let (layout, graph) = parallel(&specs, 16, 1);
    let refused = compile_graph(&layout, &graph, &specs, options(true, true));
    assert!(matches!(refused, Err(CompileError::Slots { .. })));
}

/// Four light sidechain sinks in series fit on one core, but a SOC has two sidechain channels:
/// the fit puts two sinks on each SOC.
#[test]
fn four_sidechain_sinks_use_both_socs() {
    let specs = specs();
    let sinks = [(0, COMP), (1, COMP), (2, COMP), (3, COMP)];
    let converted = convert_layout(&layout(&specs, &[(0, &sinks)]), &specs).unwrap();
    let options = options(true, true);
    let plan = compile_graph(&converted.layout, &converted.graph, &specs, options).unwrap();
    let upper = (plan.blocks.values()).filter(|at| at.core.soc() == Pair::Upper);
    assert_eq!((plan.blocks.len(), upper.count()), (4, 2));
}

/// A converted preset keeps its cores through field 7004: a save stores them and a load
/// with the stored cores gives the same plan.
#[test]
fn stored_cores_survive_a_save_and_a_load() {
    let specs = specs();
    let layout = layout(
        &specs,
        &[(0, &[(0, HEAVY), (1, HEAVY)]), (2, &[(0, LIGHT)])],
    );
    let converted = convert_layout(&layout, &specs).unwrap();
    let scene = SceneIndex::new(0).unwrap();
    let (deployment, _) = tetrad_engine::Deployment::new_free(
        converted.layout.clone(),
        converted.graph.clone(),
        &specs,
        options(false, false),
        scene,
        Default::default(),
    )
    .unwrap();
    let saved = deployment.graph_to_save().unwrap();
    let mut preset = tetrad_preset::Preset::default();
    tetrad_preset::graph::write(&mut preset, &saved.to_record()).unwrap();
    let loaded = tetrad_engine::import_graph(&preset, &converted.layout)
        .unwrap()
        .unwrap();
    assert_eq!(loaded, saved);
    let cores: BTreeMap<Slot, DspCore> = loaded.stored_cores();
    assert_eq!(cores.len(), 3);
    let (reloaded, _) = tetrad_engine::Deployment::new_free(
        converted.layout,
        loaded,
        &specs,
        options(false, false),
        scene,
        Default::default(),
    )
    .unwrap();
    assert_eq!(reloaded.plan(), deployment.plan());
}

/// Timing bench (target: well under one 32-bit ARM frame budget of the device loop): the
/// full fit of a 32-block graph with splits and mixes.
#[test]
#[ignore = "timing bench"]
fn bench_fit_of_a_32_block_graph() {
    let specs = specs();
    let mut layout = Layout::default();
    layout.lane_mut(row(0)).input = InputPort::Input1;
    layout.lane_mut(row(0)).output = OutputPort::Xlr1And2;
    // Four chains of 8 blocks between the Input and Output blocks: a 4-way split at the
    // input, a 4-way mix at the output, and three cross wires.
    let mut graph = Graph::default();
    io(&mut graph, 0);
    let at = |index: u8| slot(index / 8, index % 8);
    let chain = |index: u8| (index % 4 + 1, index / 4 + 1);
    for index in 0..32u8 {
        layout.add_block(at(index), LIGHT, &specs).unwrap();
        let (canvas_row, column) = chain(index);
        block(&mut graph, at(index), column, canvas_row);
    }
    for index in 0..32u8 {
        let node = GraphNode::Block(at(index));
        let from = if index < 4 {
            GraphNode::Input(row(0))
        } else {
            GraphNode::Block(at(index - 4))
        };
        wire(&mut graph, from, node, WIRE_UNITY);
        if index + 4 >= 32 {
            wire(&mut graph, node, GraphNode::Output(row(0)), WIRE_UNITY);
        }
    }
    for index in [4u8, 13, 23] {
        let next = index + 5;
        wire(
            &mut graph,
            GraphNode::Block(at(index)),
            GraphNode::Block(at(next)),
            WIRE_UNITY,
        );
    }
    let started = std::time::Instant::now();
    let fit = fit_graph(&layout, &graph, &specs, options(true, true).globals).unwrap();
    eprintln!(
        "fit of 32 blocks: {:?} ({} placed)",
        started.elapsed(),
        fit.cores.len()
    );
}

/// A level edit at a split is the wire's gain writes in the current scene, with the
/// scene-mode rule; a series wire that leaves 0 dB gets a router, so it redeploys (U7); a
/// scene change pushes the levels of the new scene.
#[test]
fn wire_level_edits_are_incremental_until_the_routers_change() {
    let specs = specs();
    let mut layout = Layout::default();
    layout.lane_mut(row(0)).input = InputPort::Input1;
    layout.lane_mut(row(0)).output = OutputPort::Xlr1And2;
    let mut graph = Graph::default();
    for (index, at) in [slot(0, 0), slot(0, 1), slot(0, 2)].into_iter().enumerate() {
        layout.add_block(at, LIGHT, &specs).unwrap();
        block(&mut graph, at, 1 + index as u8 / 2, index as u8 % 2);
    }
    io(&mut graph, 0);
    let input = GraphNode::Input(row(0));
    let [a, b, c] = [0, 1, 2].map(|column| GraphNode::Block(slot(0, column)));
    let output = GraphNode::Output(row(0));
    wire(&mut graph, input, a, WIRE_UNITY);
    let copy = wire(&mut graph, input, b, WIRE_UNITY);
    let series = wire(&mut graph, a, c, WIRE_UNITY);
    wire(&mut graph, c, output, WIRE_UNITY);
    wire(&mut graph, b, output, WIRE_UNITY);
    graph.wires[copy.index()].scene_mode = true;
    let (scene0, scene3) = (SceneIndex::new(0).unwrap(), SceneIndex::new(3).unwrap());
    let (mut deployment, _) = tetrad_engine::Deployment::new_free(
        layout,
        graph,
        &specs,
        options(false, false),
        scene0,
        Default::default(),
    )
    .unwrap();
    let tetrad_engine::Update::Ops(ops) = deployment.set_wire_level(&specs, copy, 0.25).unwrap()
    else {
        panic!("a split level keeps the routers");
    };
    let at = deployment
        .plan()
        .wire_gains
        .iter()
        .find(|g| g.wire == copy)
        .unwrap()
        .at;
    assert_eq!(
        ops,
        [tetrad_engine::PlanOp::WireGain {
            at,
            index: 3,
            level: 0.25
        }]
    );
    let level = deployment.graph().unwrap().wires[copy.index()].level;
    assert_eq!((level.at(scene0), level.at(scene3)), (0.25, WIRE_UNITY));
    let tetrad_engine::Update::Ops(ops) = deployment.select_scene(scene3) else {
        panic!("a scene change is incremental");
    };
    assert!(ops.contains(&tetrad_engine::PlanOp::WireGain {
        at,
        index: 3,
        level: WIRE_UNITY
    }));
    let update = deployment.set_wire_level(&specs, series, 0.5).unwrap();
    assert!(matches!(update, tetrad_engine::Update::Redeploy { .. }));
}

/// (O) A row that feeds the next row (`NEXT_ROW_3`) converts to a wire from its last block to
/// the fed row's first block, so the lower row gets no lane input and the upper row no output.
/// The owned compiler lowers that wire as a direct link, not through the stock next-row
/// channel on core 1: this is the one stock shape whose plan differs by design.
#[test]
fn a_next_row_feed_converts_to_a_direct_wire() {
    let specs = specs();
    let mut layout = layout(&specs, &[(0, &[(0, LIGHT)]), (2, &[(1, LIGHT)])]);
    layout.lane_mut(row(0)).output = OutputPort::NextRow3;
    let converted = convert_layout(&layout, &specs).unwrap();
    let ends: Vec<(GraphNode, GraphNode)> = converted
        .graph
        .wires
        .iter()
        .map(|w| (w.from, w.to))
        .collect();
    let (upper, lower) = (GraphNode::Block(slot(0, 0)), GraphNode::Block(slot(2, 1)));
    assert_eq!(
        ends,
        [
            (GraphNode::Input(row(0)), upper),
            (GraphNode::Input(row(1)), GraphNode::Output(row(1))),
            (upper, lower),
            (lower, GraphNode::Output(row(2))),
            (GraphNode::Input(row(3)), GraphNode::Output(row(3))),
        ]
    );
    assert_eq!(converted.layout.lane(row(0)).output, OutputPort::Empty);
    let plan = compile_graph(
        &converted.layout,
        &converted.graph,
        &specs,
        options(true, true),
    );
    assert!(plan.is_ok(), "{plan:?}");
    // A lane control that stock applies on the feed, and the wire does not, is refused.
    let (output, input) = (Site::OutputControl(row(0)), Site::InputControl(row(2)));
    let controls = [(output, 0), (output, 1), (output, 3), (input, 3)];
    for (site, index) in controls {
        let model = if site == output { 23_000 } else { 28_000 };
        let mut layout = layout.clone();
        let mut control = tetrad_engine::new_instance(specs.model(model).unwrap());
        layout.set_instance(site, Some(control.clone()));
        assert!(convert_layout(&layout, &specs).is_ok(), "neutral {site:?}");
        control.params[index as usize].set(SceneIndex::new(3).unwrap(), 0.6);
        layout.set_instance(site, Some(control));
        assert_eq!(
            convert_layout(&layout, &specs),
            Err(ConvertError::Unsupported { site, index })
        );
    }
}

/// The signal of a buffer in the checker: the graph nodes whose output it holds.
type Signal = std::collections::BTreeSet<GraphNode>;

/// The nodes whose signal the live wires bring to `node`, through the dormant blocks.
fn sources(graph: &Graph, live: &[bool], node: GraphNode) -> Signal {
    (graph.wires.iter().zip(live))
        .filter(|&(wire, &live)| live && wire.to == node)
        .flat_map(|(wire, _)| match wire.from {
            GraphNode::Block(slot) if graph.dormant.contains(&slot) => {
                sources(graph, live, wire.from)
            }
            from => Signal::from([from]),
        })
        .collect()
}

/// The plan checker: simulates the run lists of a compiled Free Grid plan (router setup
/// writes, local copies, links) with symbolic buffers and proves, for each deployed wire, that
/// the signal arrives: each block and output reads exactly the nodes its deployed wires come
/// from, so the right source buffer reached the right destination buffer, the producer ran
/// first, and no node overwrote the buffer before the read. A router that reads a buffer that
/// nothing wrote is an error, and so is a block that runs but is not on a path from an input
/// to an output. It also checks that each deployed wire with a level other than 0 dB has
/// exactly one gain, that a wire that is not deployed has none, and that a sidechain source on
/// the sink's core runs first. Links carry the value of the previous pass (one frame later).
fn signal_errors(plan: &DeploymentPlan, graph: &Graph) -> Vec<String> {
    use std::collections::{BTreeMap as Map, BTreeSet as Set};
    let live = graph.live_wires();
    let expected = |node: GraphNode| sources(graph, &live, node);
    let consumers: Set<GraphNode> = (graph.wires.iter().zip(&live))
        .filter(|&(_, &live)| live)
        .map(|(wire, _)| wire.to)
        .filter(|node| !matches!(node, GraphNode::Block(s) if graph.dormant.contains(s)))
        .collect();
    let link_from: Map<Placement, Placement> =
        plan.links.iter().map(|link| (link.to, link.from)).collect();
    let int = |deployed: &tetrad_engine::Deployed, index: u32| {
        deployed.setup.iter().find_map(|write| match write.value {
            tetrad_engine::RouterValue::Int(value) if write.index == index => Some(value),
            _ => None,
        })
    };
    let thru = |deployed: &tetrad_engine::Deployed| deployed.setup.iter().any(|w| w.index == 7);
    let local = tetrad_engine::Channel::Local as i32;
    let mut channels: Map<Placement, Signal> = Map::new();
    let mut errors = Vec::new();
    let passes = 12;
    for pass in 0..=passes {
        let last = pass == passes;
        let mut buffers: Map<(usize, u16), Signal> = Map::new();
        let mut sent: Map<Placement, Signal> = Map::new();
        let mut checked: Set<GraphNode> = Set::new();
        let mut fx_seen: Set<Slot> = Set::new();
        let mut error = |text: String| {
            if last {
                errors.push(text);
            }
        };
        for core in &plan.cores {
            let c = core.core.index();
            for deployed in &core.slots {
                let at = deployed.placement;
                let own = (c, deployed.layout);
                let read = |buffers: &Map<(usize, u16), Signal>, key| buffers.get(&key).cloned();
                let mut check = |node: GraphNode, value: Option<Signal>, checked: &mut Set<_>| {
                    if !checked.insert(node) {
                        error(format!("{node:?} runs twice"));
                    }
                    if !consumers.contains(&node) {
                        error(format!("{node:?} runs but is not connected"));
                    } else if value.as_ref() != Some(&expected(node)) {
                        error(format!(
                            "{node:?} reads {value:?}, wants {:?}",
                            expected(node)
                        ));
                    }
                };
                let incoming = |buffers: &Map<(usize, u16), Signal>| match int(deployed, 0) {
                    Some(channel) if channel == local => {
                        read(buffers, (c, int(deployed, 1).unwrap_or(-1) as u16))
                    }
                    _ => link_from
                        .get(&at)
                        .and_then(|from| channels.get(from).cloned()),
                };
                match deployed.node {
                    Node::Model(Site::Slot(slot)) => {
                        check(GraphNode::Block(slot), read(&buffers, own), &mut checked);
                        buffers.insert(own, Signal::from([GraphNode::Block(slot)]));
                    }
                    Node::Receive(Endpoint::LaneInput(row)) => {
                        buffers.insert(own, Signal::from([GraphNode::Input(row)]));
                    }
                    Node::Receive(
                        Endpoint::FxReturn { slot, .. } | Endpoint::Looper { slot, .. },
                    )
                    | Node::Send(Endpoint::FxSend { slot, .. } | Endpoint::Looper { slot, .. }) => {
                        if fx_seen.insert(slot) {
                            check(GraphNode::Block(slot), read(&buffers, own), &mut checked);
                        }
                        buffers.insert(own, Signal::from([GraphNode::Block(slot)]));
                    }
                    Node::Receive(Endpoint::Sidechain(_)) => {}
                    Node::Receive(_) => {
                        let Some(value) = incoming(&buffers) else {
                            error(format!("{at:?} receives nothing"));
                            continue;
                        };
                        if thru(deployed) {
                            match buffers.get_mut(&own) {
                                Some(held) if held.is_disjoint(&value) => held.extend(value),
                                Some(_) => error(format!("{at:?} mixes a source twice")),
                                None => error(format!("{at:?} mixes into an unwritten buffer")),
                            }
                        } else {
                            buffers.insert(own, value);
                        }
                    }
                    Node::Send(endpoint) => {
                        let Some(value) = read(&buffers, own) else {
                            error(format!("{at:?} sends an unwritten buffer"));
                            continue;
                        };
                        match (endpoint, int(deployed, 0)) {
                            (Endpoint::LaneOutput(row), _) => {
                                check(GraphNode::Output(row), Some(value), &mut checked);
                            }
                            (_, Some(channel)) if channel == local => {
                                let to = int(deployed, 1).unwrap_or(-1) as u16;
                                buffers.insert((c, to), value);
                            }
                            _ => {
                                sent.insert(at, value);
                            }
                        }
                    }
                    Node::Forward(Endpoint::LaneInput(row)) => {
                        sent.insert(at, Signal::from([GraphNode::Input(row)]));
                    }
                    Node::Forward(Endpoint::LaneOutput(row)) => {
                        let value = link_from
                            .get(&at)
                            .and_then(|from| channels.get(from).cloned());
                        check(GraphNode::Output(row), value, &mut checked);
                    }
                    Node::Forward(Endpoint::LaneThrough(row)) => {
                        let input = (plan.routers.lane_input.iter())
                            .position(|router| *router == Some(at))
                            .and_then(|lane| Row::new(lane as u8).ok());
                        let value = input.map(|input| Signal::from([GraphNode::Input(input)]));
                        check(GraphNode::Output(row), value, &mut checked);
                    }
                    Node::Forward(_) => {}
                    Node::Delay(_) => {
                        if !buffers.contains_key(&own) {
                            error(format!("{at:?} delays an unwritten buffer"));
                        }
                    }
                    other => error(format!("{other:?} in a Free Grid plan")),
                }
            }
        }
        if last {
            for node in consumers.difference(&checked) {
                errors.push(format!("{node:?} never reads its wires"));
            }
        }
        channels = sent;
    }
    for (index, (wire, &live)) in graph.wires.iter().zip(&live).enumerate() {
        let gains = (plan.wire_gains.iter())
            .filter(|gain| gain.wire.index() == index)
            .count();
        let wanted = match (live, wire.is_unity()) {
            (false, _) => 0..=0,
            (true, false) => 1..=1,
            (true, true) => 0..=1,
        };
        if !wanted.contains(&gains) {
            errors.push(format!("wire {index} has {gains} gains"));
        }
    }
    for sidechain in &plan.sidechains {
        for scene in &sidechain.scenes {
            if let Some((source, tetrad_engine::SidechainPath::SameCore)) = scene.route
                && source.slot >= sidechain.sink.slot
            {
                errors.push(format!("sidechain source {source:?} runs after its sink"));
            }
        }
    }
    errors
}

/// A fit with the given cores and no global features.
fn cores_fit(specs: &Specs, cores: &[(Slot, usize)]) -> GraphFit {
    GraphFit {
        cores: (cores.iter())
            .map(|&(slot, core)| (slot, DspCore::ALL[core]))
            .collect(),
        gate_core: None,
        inhibited: Default::default(),
        usage: Default::default(),
        budgets: tetrad_engine::budgets(specs),
    }
}

/// A one-lane layout (Input 1 to XLR 1/2) with LIGHT blocks in `slots`.
fn lane_layout(specs: &Specs, slots: &[Slot]) -> Layout {
    let mut layout = Layout::default();
    layout.lane_mut(row(0)).input = InputPort::Input1;
    layout.lane_mut(row(0)).output = OutputPort::Xlr1And2;
    for &at in slots {
        layout.add_block(at, LIGHT, specs).unwrap();
    }
    layout
}

/// Compiles with the given cores and returns the checker's errors; `None` when the plan does
/// not compile (a link or slot limit).
fn checked(
    specs: &Specs,
    layout: &Layout,
    graph: &Graph,
    cores: &[(Slot, usize)],
) -> Option<Vec<String>> {
    let fit = cores_fit(specs, cores);
    match compile_graph_with(layout, graph, specs, options(false, false), &fit) {
        Ok(plan) => Some(signal_errors(&plan, graph)),
        Err(CompileError::Links { .. } | CompileError::Slots { .. }) => None,
        Err(error) => panic!("{cores:?}: {error}"),
    }
}

/// Finding 1: a mix source on another core reaches the mix, for a block and an output target,
/// with every core of the two branches and the mix. Checked by the plan checker.
#[test]
fn a_mix_receives_its_sources_from_any_core() {
    let specs = specs();
    let [a, b, m] = [slot(0, 0), slot(0, 1), slot(0, 2)];
    let input = GraphNode::Input(row(0));
    let output = GraphNode::Output(row(0));
    for target_is_block in [true, false] {
        let slots: &[Slot] = if target_is_block { &[a, b, m] } else { &[a, b] };
        let layout = lane_layout(&specs, slots);
        let mut graph = Graph::default();
        io(&mut graph, 0);
        block(&mut graph, a, 1, 0);
        block(&mut graph, b, 1, 1);
        let target = if target_is_block {
            block(&mut graph, m, 2, 0);
            GraphNode::Block(m)
        } else {
            output
        };
        wire(&mut graph, input, GraphNode::Block(a), WIRE_UNITY);
        wire(&mut graph, input, GraphNode::Block(b), 0.6);
        wire(&mut graph, GraphNode::Block(a), target, 0.5);
        wire(&mut graph, GraphNode::Block(b), target, WIRE_UNITY);
        if target_is_block {
            wire(&mut graph, target, output, WIRE_UNITY);
        }
        let mut compiled = 0;
        for cores in 0..64usize {
            let assign = [(a, cores % 4), (b, cores / 4 % 4), (m, cores / 16)];
            let used = if target_is_block {
                &assign[..]
            } else {
                &assign[..2]
            };
            if !target_is_block && cores >= 16 {
                break;
            }
            if let Some(errors) = checked(&specs, &layout, &graph, used) {
                compiled += 1;
                assert!(errors.is_empty(), "cores {used:?}: {errors:#?}");
            }
        }
        assert!(compiled > 0);
    }
}

/// 3-way splits and 3-way mixes with every combination of same-core and cross-core sides,
/// also across the two SOCs, from an input and from a block, into a block and an output.
#[test]
fn three_way_splits_and_mixes_on_any_cores_carry_every_signal() {
    let specs = specs();
    let source = slot(1, 0);
    let branches = [slot(0, 0), slot(0, 1), slot(0, 2)];
    let mix = slot(0, 3);
    for (from_block, into_block) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut slots = branches.to_vec();
        if from_block {
            slots.push(source);
        }
        if into_block {
            slots.push(mix);
        }
        let layout = lane_layout(&specs, &slots);
        let mut graph = Graph::default();
        io(&mut graph, 0);
        let mut from = GraphNode::Input(row(0));
        if from_block {
            block(&mut graph, source, 1, 0);
            wire(&mut graph, from, GraphNode::Block(source), WIRE_UNITY);
            from = GraphNode::Block(source);
        }
        let mut to = GraphNode::Output(row(0));
        if into_block {
            block(&mut graph, mix, 3, 0);
            wire(&mut graph, GraphNode::Block(mix), to, 0.3);
            to = GraphNode::Block(mix);
        }
        for (index, &branch) in branches.iter().enumerate() {
            block(&mut graph, branch, 2, index as u8);
            let level = [WIRE_UNITY, 0.5, 0.0][index];
            wire(&mut graph, from, GraphNode::Block(branch), level);
            wire(
                &mut graph,
                GraphNode::Block(branch),
                to,
                [0.4, WIRE_UNITY, 0.9][index],
            );
        }
        let mut compiled = 0;
        for combination in 0..3usize.pow(5) {
            let core = |digit: u32| [0, 1, 2][combination / 3usize.pow(digit) % 3];
            let mut cores: Vec<(Slot, usize)> = (branches.iter().enumerate())
                .map(|(i, &b)| (b, core(i as u32)))
                .collect();
            if from_block {
                cores.push((source, core(3)));
            } else if core(3) != 0 {
                continue;
            }
            if into_block {
                cores.push((mix, core(4)));
            } else if core(4) != 0 {
                continue;
            }
            if let Some(errors) = checked(&specs, &layout, &graph, &cores) {
                compiled += 1;
                assert!(
                    errors.is_empty(),
                    "{from_block} {into_block} {cores:?}: {errors:#?}"
                );
            }
        }
        assert!(compiled > 0, "{from_block} {into_block}");
    }
}

/// The checker over the converted stock layouts, with the stock cores and with the owned fit.
#[test]
fn converted_stock_layouts_carry_every_signal() {
    let specs = specs();
    for (name, layout) in stock_layouts(&specs) {
        let stock = compile(&layout, &specs, options(true, true)).unwrap();
        let converted = convert_layout(&layout, &specs).unwrap();
        let (graph, layout) = (&converted.graph, &converted.layout);
        let kept = compile_graph_with(
            layout,
            graph,
            &specs,
            options(true, true),
            &GraphFit::from_plan(&stock),
        )
        .unwrap();
        assert_eq!(
            signal_errors(&kept, graph),
            Vec::<String>::new(),
            "{name}: stock cores"
        );
        let fitted = compile_graph(layout, graph, &specs, options(true, true)).unwrap();
        assert_eq!(
            signal_errors(&fitted, graph),
            Vec::<String>::new(),
            "{name}: owned fit"
        );
    }
}

/// Finding 3 (O): a block runs only on a path from an input to an output. A block wired to an
/// output before its input is wired, a block with no path to an output, a wire from such a
/// block into a connected mix, an output fed only by such a block, an input wired to a dead
/// end, and a graph with no wires: none of them deploys, and the rest carries its signal.
#[test]
fn only_blocks_between_an_input_and_an_output_run() {
    let specs = specs();
    let [a, b, orphan, dead] = [slot(0, 0), slot(0, 1), slot(1, 0), slot(1, 1)];
    let layout = lane_layout(&specs, &[a, b, orphan, dead]);
    let mut graph = Graph::default();
    block(&mut graph, a, 1, 0);
    block(&mut graph, b, 2, 0);
    block(&mut graph, orphan, 1, 1);
    block(&mut graph, dead, 2, 2);
    io(&mut graph, 0);
    io(&mut graph, 1);
    let (input, output) = (GraphNode::Input(row(0)), GraphNode::Output(row(0)));
    let no_wires = compile_graph(&layout, &graph, &specs, options(false, false)).unwrap();
    assert!(no_wires.blocks.is_empty() && no_wires.wire_gains.is_empty());
    assert!(no_wires.cores.iter().all(|core| core.slots.is_empty()));
    // An output fed only by a block with no input.
    wire(
        &mut graph,
        GraphNode::Block(orphan),
        GraphNode::Output(row(1)),
        0.5,
    );
    // An input wired to a block that goes nowhere.
    wire(
        &mut graph,
        GraphNode::Input(row(1)),
        GraphNode::Block(dead),
        WIRE_UNITY,
    );
    // The connected path, with a mix at b that also takes the orphan.
    wire(&mut graph, input, GraphNode::Block(a), WIRE_UNITY);
    wire(
        &mut graph,
        GraphNode::Block(a),
        GraphNode::Block(b),
        WIRE_UNITY,
    );
    wire(
        &mut graph,
        GraphNode::Block(orphan),
        GraphNode::Block(b),
        0.4,
    );
    wire(&mut graph, GraphNode::Block(b), output, WIRE_UNITY);
    assert_eq!(graph.deployed_blocks(), [a, b].into());
    for cores in [
        &[(a, 1), (b, 1), (orphan, 1), (dead, 1)][..],
        &[(a, 0), (b, 2)],
    ] {
        let errors = checked(&specs, &layout, &graph, cores).unwrap();
        assert!(errors.is_empty(), "{cores:?}: {errors:#?}");
    }
    let plan = compile_graph(&layout, &graph, &specs, options(false, false)).unwrap();
    assert_eq!(plan.blocks.keys().copied().collect::<Vec<_>>(), [a, b]);
    assert!(plan.routers.lane_output[1].is_none() && plan.routers.lane_input[1].is_none());
    let fit = fit_graph(&layout, &graph, &specs, options(false, false).globals).unwrap();
    assert_eq!(fit.cores.keys().copied().collect::<Vec<_>>(), [a, b]);
    // An edit of a block that does not run is saved, with nothing for the DSP.
    let scene = SceneIndex::new(0).unwrap();
    let options = options(false, false);
    let (mut deployment, _) =
        tetrad_engine::Deployment::new_free(layout, graph, &specs, options, scene, [].into())
            .unwrap();
    let site = Site::Slot(orphan);
    let update = deployment.set_parameter(&specs, site, 0, 0.9).unwrap();
    assert_eq!(update, tetrad_engine::Update::Ops(Vec::new()));
    let saved = deployment.layout().instance(site).unwrap();
    assert_eq!(saved.params[0].at(scene), 0.9);
}

/// Finding 2: a direct Input to Output wire at 0 dB is the stock empty-row forward; at another
/// level it is a copy with the level, and a level edit across 0 dB redeploys.
#[test]
fn a_direct_input_to_output_wire_applies_its_level() {
    let specs = specs();
    let layout = lane_layout(&specs, &[]);
    let mut graph = Graph::default();
    io(&mut graph, 0);
    let id = wire(
        &mut graph,
        GraphNode::Input(row(0)),
        GraphNode::Output(row(0)),
        WIRE_UNITY,
    );
    let plan = compile_graph(&layout, &graph, &specs, options(false, false)).unwrap();
    assert!(matches!(
        plan.slot(plan.routers.lane_output[0].unwrap())
            .unwrap()
            .node,
        Node::Forward(Endpoint::LaneThrough(_))
    ));
    // Eight stored levels of 0 dB are the same wire.
    let mut scenes = graph.clone();
    scenes.wires[id.index()].level = Scened::PerScene([WIRE_UNITY; 8]);
    assert_eq!(
        compile_graph(&layout, &scenes, &specs, options(false, false)).unwrap(),
        plan
    );
    let scene = SceneIndex::new(0).unwrap();
    let (mut deployment, _) = tetrad_engine::Deployment::new_free(
        layout,
        graph,
        &specs,
        options(false, false),
        scene,
        Default::default(),
    )
    .unwrap();
    let update = deployment.set_wire_level(&specs, id, 0.0).unwrap();
    assert!(matches!(update, tetrad_engine::Update::Redeploy { .. }));
    let plan = deployment.plan();
    let gain = *plan.wire_gains.iter().find(|gain| gain.wire == id).unwrap();
    assert_eq!(gain.level, Scened::Fixed(0.0));
    assert_eq!(
        signal_errors(plan, deployment.graph().unwrap()),
        Vec::<String>::new()
    );
    let tetrad_engine::Update::Ops(ops) = deployment.set_wire_level(&specs, id, 0.5).unwrap()
    else {
        panic!("a level that stays off 0 dB keeps the routers");
    };
    assert_eq!(
        ops,
        [tetrad_engine::PlanOp::WireGain {
            at: gain.at,
            index: 3,
            level: 0.5
        }]
    );
}

/// Finding 4: a sidechain source in a lower column but a higher canvas row runs before its
/// sink on the same core, in every scene that selects it.
#[test]
fn a_sidechain_source_runs_before_its_sink() {
    let specs = specs();
    let [sink, source, other] = [slot(0, 0), slot(1, 0), slot(2, 0)];
    let mut layout = Layout::default();
    layout.lane_mut(row(0)).input = InputPort::Input1;
    layout.lane_mut(row(0)).output = OutputPort::Xlr1And2;
    layout.add_block(sink, COMP, &specs).unwrap();
    layout.add_block(source, LIGHT, &specs).unwrap();
    layout.add_block(other, LIGHT, &specs).unwrap();
    let mut graph = Graph::default();
    block(&mut graph, sink, 3, 0);
    block(&mut graph, source, 2, 4);
    block(&mut graph, other, 1, 5);
    io(&mut graph, 0);
    let (input, output) = (GraphNode::Input(row(0)), GraphNode::Output(row(0)));
    wire(&mut graph, input, GraphNode::Block(sink), WIRE_UNITY);
    wire(&mut graph, GraphNode::Block(sink), output, WIRE_UNITY);
    wire(&mut graph, input, GraphNode::Block(other), WIRE_UNITY);
    wire(
        &mut graph,
        GraphNode::Block(other),
        GraphNode::Block(source),
        WIRE_UNITY,
    );
    wire(&mut graph, GraphNode::Block(source), output, WIRE_UNITY);
    // Sources at the sink: `other` (column 1) then `source` (column 2); scene 3 selects
    // `source`, the others select `other`.
    assert_eq!(graph.sidechain_sources(sink), [other, source]);
    let steps = 14.0 + 2.0 - 1.0;
    let mut selector = [14.0 / steps; 8];
    selector[3] = 15.0 / steps;
    layout.instance_mut(Site::Slot(sink)).unwrap().params[1] = Scened::PerScene(selector);
    let cores = [(sink, 1), (source, 1), (other, 1)];
    let errors = checked(&specs, &layout, &graph, &cores).unwrap();
    assert!(errors.is_empty(), "{errors:#?}");
    let plan = compile_graph_with(
        &layout,
        &graph,
        &specs,
        options(false, false),
        &cores_fit(&specs, &cores),
    )
    .unwrap();
    let sink_at = plan.block(sink).unwrap();
    assert!(plan.block(source).unwrap().slot < sink_at.slot);
    assert!(plan.block(other).unwrap().slot < sink_at.slot);
    // A sink on SOC1 cannot hear a source on SOC2: those cores are good while the selector is
    // Off, and the edit that selects the source moves a block, so it redeploys.
    layout.instance_mut(Site::Slot(sink)).unwrap().params[1] = Scened::Fixed(0.0);
    graph.store_cores(&cores_fit(&specs, &[(sink, 1), (source, 2), (other, 1)]).cores);
    let (scene, options) = (SceneIndex::new(0).unwrap(), options(false, false));
    let (mut deployment, _) =
        tetrad_engine::Deployment::new_free(layout, graph, &specs, options, scene, [].into())
            .unwrap();
    let socs = |plan: &DeploymentPlan| [sink, source].map(|at| plan.blocks[&at].core.soc());
    assert_eq!(socs(deployment.plan()), [Pair::Upper, Pair::Lower]);
    // A move that changes the length of the source list of the sink keeps the plan, but the
    // drivers are built again: they keep the step count of the selector.
    let mut shift = |column, canvas_row| {
        let cell = Cell::new(column, canvas_row).unwrap();
        let edit = |_: &mut Layout, graph: &mut Graph| {
            graph.move_node(GraphNode::Block(source), cell)?;
            Ok(())
        };
        deployment.edit_graph(&specs, edit).unwrap()
    };
    assert!(matches!(shift(4, 4), tetrad_engine::Update::Reuse(_)));
    assert!(matches!(shift(2, 4), tetrad_engine::Update::Reuse(_)));
    assert_eq!(shift(2, 3), tetrad_engine::Update::Ops(Vec::new()));
    let update = (deployment.set_parameter(&specs, Site::Slot(sink), 1, 1.0)).unwrap();
    assert!(matches!(update, tetrad_engine::Update::Redeploy { .. }));
    assert_ne!(socs(deployment.plan()), [Pair::Upper, Pair::Lower]);
}

/// (O) The signal passes through the dormant blocks: two in series, the first a mix and the
/// second a split. They load nothing, and each wire keeps its level and its index, so a level
/// edit next to a dormant block is a gain write.
#[test]
fn a_dormant_block_passes_its_signal() {
    let specs = specs();
    let [a, first, second, b, c] = [0, 1, 2, 3, 4].map(|column| slot(0, column));
    let mut layout = lane_layout(&specs, &[a, b, c]);
    let mut graph = Graph::default();
    io(&mut graph, 0);
    for (at, column, canvas_row) in [
        (a, 1, 1),
        (first, 2, 0),
        (second, 3, 0),
        (b, 4, 0),
        (c, 4, 1),
    ] {
        block(&mut graph, at, column, canvas_row);
    }
    for at in [first, second] {
        layout.add_block(at, BIG, &specs).unwrap();
    }
    let (input, output) = (GraphNode::Input(row(0)), GraphNode::Output(row(0)));
    let [a_node, first_node, second_node, b_node, c_node] =
        [a, first, second, b, c].map(GraphNode::Block);
    wire(&mut graph, input, a_node, WIRE_UNITY);
    let edited = wire(&mut graph, input, first_node, 0.5);
    wire(&mut graph, a_node, first_node, 0.6);
    wire(&mut graph, first_node, second_node, 0.4);
    wire(&mut graph, second_node, b_node, WIRE_UNITY);
    wire(&mut graph, second_node, c_node, 0.3);
    wire(&mut graph, b_node, output, WIRE_UNITY);
    wire(&mut graph, c_node, output, WIRE_UNITY);
    let dsp_graph = graph.without(&[first, second].into());
    let (scene, options) = (SceneIndex::new(0).unwrap(), options(true, true));
    let (mut deployment, _) =
        tetrad_engine::Deployment::new_free(layout, graph, &specs, options, scene, [BIG].into())
            .unwrap();
    let plan = deployment.plan();
    assert_eq!(signal_errors(plan, &dsp_graph), Vec::<String>::new());
    assert_eq!(plan.blocks.keys().copied().collect::<Vec<_>>(), [a, b, c]);
    assert!(plan.deployed().all(|deployed| deployed.model != BIG));
    let update = deployment.set_wire_level(&specs, edited, 0.7).unwrap();
    let gain = (deployment.plan().wire_gains.iter()).find(|gain| gain.wire == edited);
    let &tetrad_engine::WireGain { at, index, .. } = gain.unwrap();
    let write = tetrad_engine::PlanOp::WireGain {
        at,
        index,
        level: 0.7,
    };
    assert_eq!(update, tetrad_engine::Update::Ops(vec![write]));
}

/// A unity wire from Input 3 to Output 1 makes one forward router both the lane 3 input and
/// the Output 1 delay. The lower lane reset must not clear the delay that aligns Output 1 with
/// a later Output 3.
#[test]
fn a_forward_router_keeps_its_output_delay() {
    let specs = specs();
    let light = slot(0, 0);
    let mut layout = lane_layout(&specs, &[light]);
    layout.lane_mut(row(2)).input = InputPort::Input2;
    layout.lane_mut(row(2)).output = OutputPort::Output3And4;
    let mut graph = Graph::default();
    io(&mut graph, 0);
    io(&mut graph, 2);
    block(&mut graph, light, 3, 0);
    let (in1, in3) = (GraphNode::Input(row(0)), GraphNode::Input(row(2)));
    let (out1, out3) = (GraphNode::Output(row(0)), GraphNode::Output(row(2)));
    wire(&mut graph, in3, out1, WIRE_UNITY);
    wire(&mut graph, in1, GraphNode::Block(light), WIRE_UNITY);
    wire(&mut graph, GraphNode::Block(light), out3, WIRE_UNITY);
    let plan = compile_graph(&layout, &graph, &specs, options(false, false)).unwrap();
    let shared = plan.routers.output_delay[0];
    assert!(shared.is_some());
    assert_eq!(plan.routers.lane_input[2], shared);
    let last = (plan.delay_writes[0].iter().rev())
        .find(|write| Some(write.at) == shared)
        .expect("a delay write on the shared router");
    assert!(
        !matches!(last.value, tetrad_engine::RouterValue::Int(0)),
        "{last:?}"
    );
}
