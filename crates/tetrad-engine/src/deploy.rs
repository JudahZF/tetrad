//! Incremental deployment: the stock DSPController update rules in plan terms.
//!
//! | Change | Stock behaviour | Here |
//! | --- | --- | --- |
//! | Parameter (`0x51e4d8`) | ParameterChange to the slot, no recompile; all 8 scenes unless the parameter is in scene mode | [`Deployment::set_parameter`] |
//! | String parameter (`0x51e4d8` → driver `+0x34`) | the driver reloads the IR or capture it names | [`Deployment::set_text`] |
//! | Junction parameter (cases 0x2714, 0x2af8) | split/merge router and head writes (`0x582278`, `0x581f98`) | [`Deployment::set_parameter`]: [`PlanOp::Junction`] |
//! | Lane output control (case 0x59d8) | send-router gain and pan (`0x581de0`) | [`Deployment::set_parameter`]: [`PlanOp::Lane`] |
//! | Input gate (case 0x6d60) | gate message 0x31, or the input router's return gain | [`Deployment::set_input_gate`] |
//! | Bypass (`0x521514`) | ModelBypass, sidechain router active flag, latency recompute; same scene rule | [`Deployment::set_bypass`] |
//! | Scene (`0x527248`) | every value of the push, not diffed; latency | [`Deployment::select_scene`] |
//! | Add / replace / remove / move / split-mix | full recompile, unchanged pairs keep their cores (`0x5efa08`); a failed fit keeps the previous preset (`0x585464`) | [`Deployment::edit`] |
//! | Preset change | recompile; reuse only when the whole preset is equal (`0x2e2490`) | [`Deployment::load`] |
//! | Dormant model (O) | stock loads it | its blocks stay in the layout but leave the plan ([`Deployment::dsp_layout`]) |
//!
//! Every change works on a copy and commits only after it compiles. Ops name
//! plan placements; typed router writes, alignment delays and gate messages are
//! plan data ([`DeploymentPlan::delay_writes`], [`crate::Deployed::setup`],
//! [`DeploymentPlan::gate_messages`]). Junction and lane output values stay
//! normalized: the sender converts them with the stock fused laws.

use std::collections::{BTreeMap, BTreeSet};

use tetrad_catalog::{Specs, ids};

use crate::gate::{GateMessage, INPUT_GAIN, input_gain, input_gain_index, stored_input_gain};
use crate::graph::{Graph, GraphError, WireId, compile_graph_keeping};
use crate::plan::{ROUTERLESS_SIDECHAIN, SidechainScene, compile_keeping, compile_stored};
use crate::{
    COLUMNS, CompileError, CompileOptions, DeploymentPlan, DspCore, Endpoint, Layout, ModelId,
    Node, Pair, PairDelay, Placement, ROWS, Row, SceneIndex, Scened, Site, Slot, StoredMasks,
};

/// One incremental DSP change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlanOp {
    /// ParameterChange (0x02) of a float value.
    SetParam {
        at: Placement,
        index: u32,
        value: f32,
    },
    /// ModelBypass (0x0c), batched as BulkModelBypass (0x3d) in pushes.
    SetBypass { at: Placement, bypassed: bool },
    /// Sidechain receive router `SidechainActive` = not bypassed (`0x517228`);
    /// skipped for 16008, 16013, 18012 and 30001. `router` is the sink's
    /// receive router in the plan.
    SidechainActive {
        sink: Placement,
        router: Option<Placement>,
        active: bool,
    },
    /// RouteToSidechainBuffer (0x48) or …SameCore (0x49) plus router ports.
    Sidechain {
        sink: Placement,
        scene: SidechainScene,
    },
    /// The alignment of one pair changed (`0x87c11c`): send the scene's
    /// [`DeploymentPlan::delay_writes`].
    PairDelay { pair: Pair, delay: PairDelay },
    /// A string parameter changed (cab `ir selector`, IR Loader `IR PATH`,
    /// capture `file_name`): the block's text hook reloads the scene text of
    /// [`crate::Deployed::texts`]. Stock never sends the string itself.
    Text { at: Placement, index: u32 },
    /// Push-all step of one row pair (`0x583078`): the splitter (`0x51e2b8`)
    /// then the mixer (`0x511548`) from their scene values, written to the
    /// pair's split and merge routers and crossover heads.
    PushJunctions { pair: Pair },
    /// One splitter or mixer value changed (`0x51e4d8` cases 0x2714,
    /// 0x2af8; the mixer's BYPASS index for its bypass, `0x514378`): the
    /// sender re-reads the scene values from the layout.
    Junction { site: Site, index: u32 },
    /// One LaneOutputControl (23000) value of a row changed (`0x51e4d8`
    /// case 0x59d8); the sender re-reads the lanes. The push's lane values
    /// come from the sender's lane I/O step, not from ops.
    Lane { row: Row, index: u32 },
    /// (O) A Free Grid wire level of the current scene for one router gain
    /// ([`crate::WireGain`]): a ParameterChange with the stock Mixer level law, which
    /// the sender applies (tetrad-dsp-host `preblock::wire_gain`). Pushed at a deploy and
    /// a scene change, before the blocks, as the stock junction step; and at a level edit.
    WireGain {
        at: Placement,
        index: u32,
        level: f32,
    },
}

/// What a change requires of the DSP.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// Values only, in stock push order.
    Ops(Vec<PlanOp>),
    /// The preset is unchanged: stop the cores, re-push all values, restart
    /// (`0x5848b0` result 1). No model is reloaded and no router setup is sent.
    Reuse(Vec<PlanOp>),
    /// Full recompile: DeleteAllModels on `clear`, then load `plan`, send its
    /// router setup and push `ops` (`0x582570`, `0x879100`, `0x583078`).
    Redeploy {
        clear: Vec<DspCore>,
        plan: Box<DeploymentPlan>,
        ops: Vec<PlanOp>,
    },
}

/// An input gate edit (`0x51e4d8` case 0x6d60).
#[derive(Debug, Clone, PartialEq)]
pub struct GateUpdate {
    /// INPUT GAIN: the lane input router's return gain (`0x581a78`).
    pub ops: Vec<PlanOp>,
    /// Gate messages: the parameter (0x31) or, for INPUT GAIN, the trim (0x32).
    pub gate: Vec<GateMessage>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum DeployError {
    #[error(transparent)]
    Compile(#[from] CompileError),
    #[error(transparent)]
    Edit(#[from] crate::EditError),
    #[error(transparent)]
    Graph(#[from] GraphError),
    /// (O) A Free Grid edit on a stock preset.
    #[error("the deployed preset is not a Free Grid preset")]
    NotFreeGrid,
    #[error("{0:?} holds no deployed model")]
    NotDeployed(Site),
    #[error("{site:?} has no parameter {index}")]
    Parameter { site: Site, index: u32 },
    #[error("{site:?} parameter {index}: {what} is not supported")]
    Unsupported {
        site: Site,
        index: u32,
        what: &'static str,
    },
}

/// LaneOutputControl parameters (model 23000).
const VOLUME: u32 = 0;

/// The deployed preset: layout, plan and selected scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Deployment {
    layout: Layout,
    /// (O) Models whose grid blocks load no DSP code (the app's unlicensed plugin models;
    /// issue #17: the DSP never acknowledges the run-list clear of some of them). Their
    /// blocks stay in `layout`, and edits to them are stored, but they leave `dsp_layout`.
    dormant: BTreeSet<ModelId>,
    /// `layout` without the dormant blocks: the layout `plan` was compiled from.
    dsp_layout: Layout,
    plan: DeploymentPlan,
    scene: SceneIndex,
    options: CompileOptions,
    /// (O) The Free Grid of a Free Grid preset; `None` for a stock preset.
    free: Option<FreeGrid>,
}

/// (O) The graph of a Free Grid deployment, whole and without the models of the dormant blocks
/// ([`Graph::without`]).
#[derive(Debug, Clone, PartialEq)]
struct FreeGrid {
    graph: Graph,
    dsp_graph: Graph,
}

/// What a recompile keeps.
enum Keep<'a> {
    /// A stock edit: unchanged pairs keep their masks.
    Assignment(&'a crate::Assignment),
    /// A stock load: the preset's stored masks.
    Stored(StoredMasks),
    /// A Free Grid: these cores while they fit.
    Cores(BTreeMap<Slot, DspCore>),
}

impl Deployment {
    /// Compiles a preset for an empty DSP. The update lists no cores to clear.
    pub fn new(
        layout: Layout,
        specs: &Specs,
        options: CompileOptions,
        scene: SceneIndex,
    ) -> Result<(Self, Update), DeployError> {
        let stored = StoredMasks::default();
        Self::new_stored(layout, specs, options, scene, stored, BTreeSet::new())
    }

    /// [`Deployment::new`] with the preset's stored core masks (stock load) and the
    /// dormant models.
    pub fn new_stored(
        layout: Layout,
        specs: &Specs,
        options: CompileOptions,
        scene: SceneIndex,
        stored: StoredMasks,
        dormant: BTreeSet<ModelId>,
    ) -> Result<(Self, Update), DeployError> {
        let dsp_layout = without_dormant(&layout, &dormant, specs);
        let plan = compile_stored(&dsp_layout, specs, options, stored)?;
        let ops = push_ops(&plan, &dsp_layout, scene);
        let update = Update::Redeploy {
            clear: Vec::new(),
            plan: Box::new(plan.clone()),
            ops,
        };
        Ok((
            Self {
                layout,
                dormant,
                dsp_layout,
                plan,
                scene,
                options,
                free: None,
            },
            update,
        ))
    }

    /// (O) Compiles a Free Grid preset for an empty DSP. The stored cores of the graph are kept
    /// when they fit, as a stock load keeps its stored masks.
    pub fn new_free(
        layout: Layout,
        graph: Graph,
        specs: &Specs,
        options: CompileOptions,
        scene: SceneIndex,
        dormant: BTreeSet<ModelId>,
    ) -> Result<(Self, Update), DeployError> {
        let kept = graph.stored_cores();
        let compiled = compile(
            &layout,
            Some(&graph),
            &dormant,
            specs,
            options,
            Keep::Cores(kept),
        )?;
        let ops = push_ops(&compiled.plan, &compiled.dsp_layout, scene);
        let update = Update::Redeploy {
            clear: Vec::new(),
            plan: Box::new(compiled.plan.clone()),
            ops,
        };
        let free = compiled
            .dsp_graph
            .map(|dsp_graph| FreeGrid { graph, dsp_graph });
        Ok((
            Self {
                layout,
                dormant,
                dsp_layout: compiled.dsp_layout,
                plan: compiled.plan,
                scene,
                options,
                free,
            },
            update,
        ))
    }

    /// (O) The Free Grid of a Free Grid preset, dormant blocks included.
    pub fn graph(&self) -> Option<&Graph> {
        self.free.as_ref().map(|free| &free.graph)
    }

    /// (O) The Free Grid with the core of each deployed block stored, for the save of field
    /// 7004: the next load keeps these cores.
    pub fn graph_to_save(&self) -> Option<Graph> {
        let mut graph = self.graph()?.clone();
        let cores = (self.plan.blocks.iter())
            .map(|(&slot, at)| (slot, at.core))
            .collect();
        graph.store_cores(&cores);
        Some(graph)
    }

    /// What a recompile of a value edit keeps: the cores, or the stock masks.
    fn keep(&self) -> Keep<'_> {
        match self.free {
            Some(_) => Keep::Cores(plan_cores(&self.plan)),
            None => Keep::Assignment(&self.plan.assignment),
        }
    }

    /// The whole layout, dormant blocks included: what the grid shows and a save writes.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The layout the DSP runs: [`Self::layout`] without the dormant blocks.
    pub fn dsp_layout(&self) -> &Layout {
        &self.dsp_layout
    }

    pub fn plan(&self) -> &DeploymentPlan {
        &self.plan
    }

    pub fn scene(&self) -> SceneIndex {
        self.scene
    }

    /// Compiles an edited layout for a value edit: the DSP layout and its plan.
    fn recompile(&self, layout: &Layout, specs: &Specs) -> Result<Compiled, DeployError> {
        compile(
            layout,
            self.graph(),
            &self.dormant,
            specs,
            self.options,
            self.keep(),
        )
    }

    /// The plan placement of a grid block. `None` for a block that does not run: a dormant
    /// block, or (O) a Free Grid block on no path from an input to an output.
    fn placement(
        &self,
        plan: &DeploymentPlan,
        layout: &Layout,
        site: Site,
    ) -> Result<Option<Placement>, DeployError> {
        let Site::Slot(slot) = site else {
            return Err(DeployError::NotDeployed(site));
        };
        match plan.block(slot) {
            Some(at) => Ok(Some(at)),
            None if layout
                .instance(site)
                .is_some_and(|i| self.free.is_some() || self.dormant.contains(&i.model)) =>
            {
                Ok(None)
            }
            None => Err(DeployError::NotDeployed(site)),
        }
    }

    /// Sets one parameter with the stock scene rule (all scenes unless the
    /// parameter is in scene mode). A sidechain selector or input parameter
    /// re-routes its sink (`0x585b2c` → `0x5843a4`). Junction and lane output
    /// edits are normalized ops ([`PlanOp::Junction`], [`PlanOp::Lane`]).
    /// Input gates take [`Deployment::set_input_gate`]: their gate messages
    /// are not ops. (O) In a Free Grid a selector can change the run list (a sidechain source
    /// runs before its sink): then the edit redeploys with the running cores.
    pub fn set_parameter(
        &mut self,
        specs: &Specs,
        site: Site,
        index: u32,
        value: f32,
    ) -> Result<Update, DeployError> {
        if let Site::InputControl(_) = site {
            return Err(DeployError::Unsupported {
                site,
                index,
                what: "input gate edits through set_parameter (use set_input_gate)",
            });
        }
        let mut layout = self.layout.clone();
        let instance = layout
            .instance_mut(site)
            .ok_or(DeployError::NotDeployed(site))?;
        if !instance.set_param(index, self.scene, value) {
            return Err(DeployError::Parameter { site, index });
        }
        let compiled = self.recompile(&layout, specs)?;
        if self.free.is_some() && !same_run_lists(&self.plan, &compiled.plan) {
            let (graph, dormant) = (self.graph().cloned(), self.dormant.clone());
            let keep = Keep::Cores(plan_cores(&self.plan));
            return self.redeploy(specs, layout, graph, dormant, keep);
        }
        let ops = match site {
            Site::Splitter(_) | Site::Mixer(_) => vec![PlanOp::Junction { site, index }],
            Site::OutputControl(row) => vec![PlanOp::Lane { row, index }],
            _ => self.block_ops(&compiled.plan, &layout, specs, site, index)?,
        };
        self.commit(layout, compiled);
        Ok(Update::Ops(ops))
    }

    fn block_ops(
        &self,
        plan: &DeploymentPlan,
        layout: &Layout,
        specs: &Specs,
        site: Site,
        index: u32,
    ) -> Result<Vec<PlanOp>, DeployError> {
        let Some(at) = self.placement(plan, layout, site)? else {
            return Ok(Vec::new());
        };
        let model = layout
            .instance(site)
            .ok_or(DeployError::NotDeployed(site))?
            .model;
        let sidechain = specs.model(model.0).and_then(|spec| spec.sidechain);
        let selector = sidechain.is_some_and(|s| s.source_param == index);
        let input = sidechain.is_some_and(|s| s.input_param == Some(index));
        let mut ops = Vec::new();
        // Freeze MOMENTARY (26001 parameter 1) takes the footswitch path, not
        // a ParameterChange (`0x51e4d8` category 0x1a branch).
        if !(model.0 == 26_001 && index == 1)
            && let Some(value) = plan
                .slot(at)
                .and_then(|slot| slot.values.get(index as usize))
        {
            ops.push(PlanOp::SetParam {
                at,
                index,
                value: value.at(self.scene),
            });
        }
        // A selector re-route realigns between its two routes (`0x583028`);
        // the bridge sends that alignment inside the `Sidechain` op.
        if let Site::Slot(slot) = site
            && (selector || input)
        {
            ops.extend(sidechain_ops(plan, slot, self.scene));
        }
        Ok(ops)
    }

    /// Sets one string parameter (cab `ir selector`, IR Loader `IR PATH`,
    /// capture `file_name`) with the stock scene rule. The DSP gets no value:
    /// the op tells the bridge to reload the block's IR or capture.
    pub fn set_text(
        &mut self,
        specs: &Specs,
        site: Site,
        index: u32,
        text: &str,
    ) -> Result<Update, DeployError> {
        let Site::Slot(slot) = site else {
            return Err(DeployError::Unsupported {
                site,
                index,
                what: "string parameters outside the grid",
            });
        };
        let mut layout = self.layout.clone();
        let instance = layout
            .instance_mut(site)
            .ok_or(DeployError::NotDeployed(site))?;
        if !instance.set_text(index, self.scene, text) {
            return Err(DeployError::Parameter { site, index });
        }
        let compiled = self.recompile(&layout, specs)?;
        let at = self.placement(&compiled.plan, &layout, Site::Slot(slot))?;
        self.commit(layout, compiled);
        Ok(Update::Ops(
            at.map(|at| PlanOp::Text { at, index })
                .into_iter()
                .collect(),
        ))
    }

    /// An input gate edit: INPUT GAIN writes the lane input router's return
    /// gain (and the gate's trim when the gate runs); the other parameters go
    /// to the gate core as message 0x31, or nowhere without a gate (stock
    /// tests the gate core, `0x51e4d8`).
    pub fn set_input_gate(
        &mut self,
        specs: &Specs,
        row: Row,
        index: u32,
        value: f32,
    ) -> Result<GateUpdate, DeployError> {
        let site = Site::InputControl(row);
        let mut layout = self.layout.clone();
        let lane = layout.lane_mut(row);
        let control = lane.input_control.get_or_insert_with(|| {
            specs.model(ids::INPUT_GATE_CONTROL).map_or_else(
                || crate::Instance::new(crate::ModelId(0), Vec::new()),
                crate::new_instance,
            )
        });
        if !control.set_param(index, self.scene, value) {
            return Err(DeployError::Parameter { site, index });
        }
        let compiled = self.recompile(&layout, specs)?;
        let plan = &compiled.plan;
        let mut update = GateUpdate {
            ops: Vec::new(),
            gate: Vec::new(),
        };
        let gate = plan.gate.as_ref();
        if index == INPUT_GAIN {
            update
                .ops
                .extend(input_gain_op(plan, &layout, row, self.scene));
            if let Some(gate) = gate {
                update.gate.push(GateMessage::InputGain {
                    core: gate.core,
                    row,
                    value: gate.rows[row.index()].trim,
                });
            }
        } else if let Some(gate) = gate {
            update.gate.push(GateMessage::Parameter {
                core: gate.core,
                row,
                index,
                value,
            });
        }
        self.commit(layout, compiled);
        Ok(update)
    }

    /// Bypasses or enables a model with the stock scene rule. A mixer has no
    /// slot: its bypass mutes LEVEL B (`0x514378`) and the slave output of a
    /// split-only pair (`0x5147cc`); re-writing them at once is inferred.
    pub fn set_bypass(
        &mut self,
        specs: &Specs,
        site: Site,
        bypassed: bool,
    ) -> Result<Update, DeployError> {
        match site {
            Site::Splitter(_) => {
                return Err(DeployError::Unsupported {
                    site,
                    index: 0,
                    what: "splitter bypass",
                });
            }
            Site::Slot(slot) => return self.set_block_bypass(specs, slot, bypassed),
            Site::Mixer(_) => {}
            _ => return Err(DeployError::NotDeployed(site)),
        }
        let mut layout = self.layout.clone();
        let instance = layout
            .instance_mut(site)
            .ok_or(DeployError::NotDeployed(site))?;
        instance.set_bypass(self.scene, bypassed);
        // The mixer's BYPASS mutes LEVEL B (`0x514378`) and the slave output of a split-only
        // pair (`0x5147cc`); re-writing every lane VOLUME at once is inferred.
        let index = instance.bypass_index();
        let compiled = self.recompile(&layout, specs)?;
        let plan = &compiled.plan;
        let mut ops = vec![PlanOp::Junction { site, index }];
        ops.extend((0..ROWS).map(|row| PlanOp::Lane {
            row: Row::new(row as u8).expect("row in range"),
            index: VOLUME,
        }));
        ops.extend(delay_ops(plan, self.scene));
        self.commit(layout, compiled);
        Ok(Update::Ops(ops))
    }

    /// [`Self::set_bypass`] of a grid block. The plan takes the bypass in place
    /// ([`DeploymentPlan::bypass_block`]): a footswitch that toggles many blocks does not
    /// compile the whole preset once per block (issue #99). Debug builds check the result
    /// against a full compile. (O) A Free Grid block compiles the graph again: its delays
    /// come from the graph alignment, not the stock one that `bypass_block` runs.
    fn set_block_bypass(
        &mut self,
        specs: &Specs,
        slot: Slot,
        bypassed: bool,
    ) -> Result<Update, DeployError> {
        let site = Site::Slot(slot);
        if self.free.is_some() {
            return self.set_block_bypass_compiled(specs, site, bypassed);
        }
        // A bypass changes no placement: the current plan's is the new one.
        let at = self.placement(&self.plan, &self.layout, site)?;
        let instance = self
            .layout
            .instance_mut(site)
            .ok_or(DeployError::NotDeployed(site))?;
        instance.set_bypass(self.scene, bypassed);
        let (model, bypass) = (instance.model, instance.bypass);
        let Some(at) = at else {
            // A dormant block is not in `dsp_layout` or the plan.
            return Ok(Update::Ops(Vec::new()));
        };
        if let Some(deployed) = self.dsp_layout.instance_mut(site) {
            deployed.bypass = bypass;
        }
        self.plan.bypass_block(&self.dsp_layout, at, bypass);
        #[cfg(debug_assertions)]
        {
            let compiled = self
                .recompile(&self.layout, specs)
                .expect("a bypass keeps the preset compilable");
            assert_eq!(compiled.dsp_layout, self.dsp_layout);
            assert_eq!(
                compiled.plan, self.plan,
                "in-place bypass differs from a compile"
            );
        }
        let plan = &self.plan;
        let mut ops = vec![PlanOp::SetBypass { at, bypassed }];
        ops.extend(sidechain_active(
            plan,
            specs.model(model.0),
            site,
            at,
            bypassed,
        ));
        ops.extend(delay_ops(plan, self.scene));
        Ok(Update::Ops(ops))
    }

    /// [`Self::set_block_bypass`] by a full compile: the path of a Free Grid block.
    fn set_block_bypass_compiled(
        &mut self,
        specs: &Specs,
        site: Site,
        bypassed: bool,
    ) -> Result<Update, DeployError> {
        let mut layout = self.layout.clone();
        let instance = layout
            .instance_mut(site)
            .ok_or(DeployError::NotDeployed(site))?;
        instance.set_bypass(self.scene, bypassed);
        let model = instance.model;
        let compiled = self.recompile(&layout, specs)?;
        let Some(at) = self.placement(&compiled.plan, &layout, site)? else {
            self.commit(layout, compiled);
            return Ok(Update::Ops(Vec::new()));
        };
        let plan = &compiled.plan;
        let mut ops = vec![PlanOp::SetBypass { at, bypassed }];
        ops.extend(sidechain_active(
            plan,
            specs.model(model.0),
            site,
            at,
            bypassed,
        ));
        ops.extend(delay_ops(plan, self.scene));
        self.commit(layout, compiled);
        Ok(Update::Ops(ops))
    }

    /// A block MUTE edit (`0x51e4d8` at the MUTE index, from `0x521dbc`): in scene mode the
    /// current scene changes, else all eight. The DSP takes MUTE in the block's bypass
    /// record, so the op re-sends the bypass of the current scene, and only when MUTE at the
    /// current scene changed (`0x51e4d8` compares the old `0x2ec478` value before `0x517228`).
    pub fn set_mute(
        &mut self,
        specs: &Specs,
        slot: Slot,
        muted: bool,
        scene_mode: bool,
    ) -> Result<Update, DeployError> {
        let site = Site::Slot(slot);
        let mut layout = self.layout.clone();
        let instance = layout
            .instance_mut(site)
            .ok_or(DeployError::NotDeployed(site))?;
        let changed = instance.mute.at(self.scene) != muted;
        if scene_mode {
            instance.mute.set(self.scene, muted);
        } else {
            instance.mute = Scened::Fixed(muted);
        }
        let bypassed = instance.bypass.at(self.scene);
        let compiled = self.recompile(&layout, specs)?;
        let at = self.placement(&compiled.plan, &layout, site)?;
        self.commit(layout, compiled);
        Ok(Update::Ops(match at {
            Some(at) if changed => vec![PlanOp::SetBypass { at, bypassed }],
            _ => Vec::new(),
        }))
    }

    fn commit(&mut self, layout: Layout, compiled: Compiled) {
        self.layout = layout;
        self.dsp_layout = compiled.dsp_layout;
        self.plan = compiled.plan;
        if let (Some(free), Some(dsp_graph)) = (&mut self.free, compiled.dsp_graph) {
            free.dsp_graph = dsp_graph;
        }
    }

    /// Selects a scene: stock pushes every value of the new scene, undiffed.
    pub fn select_scene(&mut self, scene: SceneIndex) -> Update {
        self.scene = scene;
        Update::Ops(push_ops(&self.plan, &self.dsp_layout, scene))
    }

    /// Applies a structural edit (add, remove, move, replace, split/mix, ports).
    /// Pairs whose items did not change keep their cores. When the result does
    /// not compile, the previous layout stays deployed and the error is
    /// returned, as stock restores the previous preset.
    pub fn edit(
        &mut self,
        specs: &Specs,
        edit: impl FnOnce(&mut Layout) -> Result<(), crate::EditError>,
    ) -> Result<Update, DeployError> {
        let mut layout = self.layout.clone();
        edit(&mut layout)?;
        let previous = self.plan.assignment.clone();
        let dormant = self.dormant.clone();
        let (graph, keep) = match self.graph() {
            Some(graph) => (Some(graph.clone()), Keep::Cores(plan_cores(&self.plan))),
            None => (None, Keep::Assignment(&previous)),
        };
        self.redeploy(specs, layout, graph, dormant, keep)
    }

    /// (O) A structural Free Grid edit (blocks, Input and Output blocks, cells, wires): the edit
    /// gets the layout and the graph ([`Graph::add_node`], [`Graph::move_node`],
    /// [`Graph::remove_node`], wires). Each block keeps its core while the result fits; a new block goes to the core of
    /// its source. When the result does not compile, the deployed preset stays. When the DSP
    /// already runs the result (a move to another cell), the update has no op: no audio gap.
    /// When the source list of a deployed sidechain sink then has another length, the update is
    /// [`Update::Reuse`]: the driver of the block keeps the step count of its SOURCE.
    pub fn edit_graph(
        &mut self,
        specs: &Specs,
        edit: impl FnOnce(&mut Layout, &mut Graph) -> Result<(), DeployError>,
    ) -> Result<Update, DeployError> {
        let running = self.graph().ok_or(DeployError::NotFreeGrid)?;
        let mut graph = running.clone();
        let mut layout = self.layout.clone();
        edit(&mut layout, &mut graph)?;
        // An edit that changes wire levels or scene modes only (the undo of a level edit) is
        // gain writes while the routers stay, as the level edit itself was: no audio gap.
        if layout == self.layout && same_shape(running, &graph) {
            return self.change_levels(specs, graph);
        }
        let keep = Keep::Cores(plan_cores(&self.plan));
        let dormant = self.dormant.clone();
        let lengths = self.source_list_lengths();
        match self.redeploy(specs, layout, Some(graph), dormant, keep)? {
            Update::Reuse(_) if self.source_list_lengths() == lengths => {
                Ok(Update::Ops(Vec::new()))
            }
            update => Ok(update),
        }
    }

    /// The length of the source list of each deployed sidechain sink of a Free Grid.
    fn source_list_lengths(&self) -> Vec<usize> {
        let Some(free) = &self.free else {
            return Vec::new();
        };
        (self.plan.sidechains.iter())
            .map(|sink| free.dsp_graph.sidechain_sources(sink.site).len())
            .collect()
    }

    /// (O) Sets a wire level with the scene-mode rule of the wire. When the plan keeps its
    /// routers, the update is the wire's gain writes of the current scene; a series wire that
    /// leaves or reaches 0 dB changes its routers and redeploys.
    pub fn set_wire_level(
        &mut self,
        specs: &Specs,
        wire: WireId,
        level: f32,
    ) -> Result<Update, DeployError> {
        let mut graph = self.graph().ok_or(DeployError::NotFreeGrid)?.clone();
        graph.set_wire_level(wire, self.scene, level)?;
        self.change_levels(specs, graph)
    }

    /// (O) Turns the scene mode of a wire on or off. Off keeps the level of the current scene
    /// in every scene, as a parameter does (`0x00522674`). The update follows
    /// [`Self::set_wire_level`]: gain writes while the routers stay.
    pub fn set_wire_scene_mode(
        &mut self,
        specs: &Specs,
        wire: WireId,
        scene_mode: bool,
    ) -> Result<Update, DeployError> {
        let mut graph = self.graph().ok_or(DeployError::NotFreeGrid)?.clone();
        let edited = (graph.wires.get_mut(wire.index())).ok_or(GraphError::NoWire(wire))?;
        if !scene_mode {
            edited.level = Scened::Fixed(edited.level.at(self.scene));
        }
        edited.scene_mode = scene_mode;
        self.change_levels(specs, graph)
    }

    /// `graph` is the running graph with other wire levels or scene modes: the gain writes of
    /// the changed wires in the current scene when the plan keeps its routers, else a redeploy
    /// that keeps the cores.
    fn change_levels(&mut self, specs: &Specs, graph: Graph) -> Result<Update, DeployError> {
        let running = self.graph().ok_or(DeployError::NotFreeGrid)?;
        let changed: Vec<WireId> = (running.wires.iter().zip(&graph.wires).enumerate())
            .filter(|(_, (old, new))| old != new)
            .filter_map(|(index, _)| WireId::new(index))
            .collect();
        let keep = Keep::Cores(plan_cores(&self.plan));
        let compiled = compile(
            &self.layout,
            Some(&graph),
            &self.dormant,
            specs,
            self.options,
            keep,
        )?;
        let same_routers = DeploymentPlan {
            wire_gains: self.plan.wire_gains.clone(),
            ..compiled.plan.clone()
        } == self.plan
            && (compiled
                .plan
                .wire_gains
                .iter()
                .map(|g| (g.wire, g.at, g.index)))
            .eq(self.plan.wire_gains.iter().map(|g| (g.wire, g.at, g.index)));
        if !same_routers {
            let dormant = self.dormant.clone();
            let layout = self.layout.clone();
            let keep = Keep::Cores(plan_cores(&self.plan));
            return self.redeploy(specs, layout, Some(graph), dormant, keep);
        }
        let ops = (compiled.plan.wire_gains.iter())
            .filter(|gain| changed.contains(&gain.wire))
            .map(|gain| PlanOp::WireGain {
                at: gain.at,
                index: gain.index,
                level: gain.level.at(self.scene),
            })
            .collect();
        if let Some(free) = &mut self.free {
            free.graph = graph;
        }
        let layout = self.layout.clone();
        self.commit(layout, compiled);
        Ok(Update::Ops(ops))
    }

    /// Loads another preset with the same dormant models. A layout the DSP already runs
    /// reuses the loaded models.
    pub fn load(&mut self, specs: &Specs, layout: Layout) -> Result<Update, DeployError> {
        let dormant = self.dormant.clone();
        self.load_stored(specs, layout, StoredMasks::default(), dormant)
    }

    /// (O) Loads a Free Grid preset. Its stored cores are kept when they fit.
    pub fn load_free(
        &mut self,
        specs: &Specs,
        layout: Layout,
        graph: Graph,
        dormant: BTreeSet<ModelId>,
    ) -> Result<Update, DeployError> {
        let keep = Keep::Cores(graph.stored_cores());
        self.redeploy(specs, layout, Some(graph), dormant, keep)
    }

    /// [`Deployment::load`] with the preset's stored core masks and the dormant models now.
    pub fn load_stored(
        &mut self,
        specs: &Specs,
        layout: Layout,
        stored: StoredMasks,
        dormant: BTreeSet<ModelId>,
    ) -> Result<Update, DeployError> {
        self.redeploy(specs, layout, None, dormant, Keep::Stored(stored))
    }

    /// Reuses the loaded models when the DSP layout (and the DSP graph of a Free Grid) is the
    /// one it runs (a layout that only differs in dormant blocks included), else compiles it.
    /// Clears the cores unless the DSP layout and the compiled plan are the running ones.
    fn redeploy(
        &mut self,
        specs: &Specs,
        layout: Layout,
        graph: Option<Graph>,
        dormant: BTreeSet<ModelId>,
        keep: Keep,
    ) -> Result<Update, DeployError> {
        let dsp_graph = graph
            .as_ref()
            .map(|graph| graph.without(&dormant_slots(&layout, &dormant)));
        let running = self.free.as_ref().map(|free| &free.dsp_graph);
        let dsp_layout = match &graph {
            Some(graph) => graph_dsp_layout(&layout, graph, &dormant, specs),
            None => without_dormant(&layout, &dormant, specs),
        };
        // A wire level change alone keeps the routers: the push carries the new levels.
        if dsp_layout == self.dsp_layout && dsp_graph.as_ref() == running {
            self.layout = layout;
            self.dormant = dormant;
            self.free = graph
                .zip(dsp_graph)
                .map(|(graph, dsp_graph)| FreeGrid { graph, dsp_graph });
            return Ok(Update::Reuse(push_ops(
                &self.plan,
                &self.dsp_layout,
                self.scene,
            )));
        }
        let compiled = compile(&layout, graph.as_ref(), &dormant, specs, self.options, keep)?;
        let plan = compiled.plan;
        // Stock clears every core that holds models (`0x582570`).
        let clear = self
            .plan
            .cores
            .iter()
            .filter(|core| !core.slots.is_empty())
            .map(|core| core.core)
            .collect();
        let ops = push_ops(&plan, &dsp_layout, self.scene);
        let running = dsp_layout == self.dsp_layout && plan == self.plan;
        self.layout = layout;
        self.dormant = dormant;
        self.dsp_layout = dsp_layout;
        self.plan = plan.clone();
        self.free = graph
            .zip(compiled.dsp_graph)
            .map(|(graph, dsp_graph)| FreeGrid { graph, dsp_graph });
        if running {
            return Ok(Update::Reuse(ops));
        }
        Ok(Update::Redeploy {
            clear,
            plan: Box::new(plan),
            ops,
        })
    }
}

/// (O) The DSP runs the same lists: the same models in the same slots of each core, with the
/// same links. Values, router writes and sidechain routes can differ; ops carry those.
fn same_run_lists(a: &DeploymentPlan, b: &DeploymentPlan) -> bool {
    let run = |plan: &DeploymentPlan| {
        (plan.cores.iter())
            .flat_map(|core| core.slots.iter())
            .map(|slot| (slot.placement, slot.node, slot.model, slot.layout))
            .collect::<Vec<_>>()
    };
    a.links == b.links && run(a) == run(b)
}

/// A recompiled DSP layout and its plan.
struct Compiled {
    dsp_layout: Layout,
    plan: DeploymentPlan,
    /// The DSP graph of a Free Grid.
    dsp_graph: Option<Graph>,
}

/// Compiles the DSP layout (and graph) of a preset with what it keeps.
fn compile(
    layout: &Layout,
    graph: Option<&Graph>,
    dormant: &BTreeSet<ModelId>,
    specs: &Specs,
    options: CompileOptions,
    keep: Keep,
) -> Result<Compiled, DeployError> {
    let Some(graph) = graph else {
        let dsp_layout = without_dormant(layout, dormant, specs);
        let plan = match keep {
            Keep::Stored(stored) => compile_stored(&dsp_layout, specs, options, stored),
            Keep::Assignment(previous) => {
                compile_keeping(&dsp_layout, specs, options, Some(previous))
            }
            Keep::Cores(_) => compile_keeping(&dsp_layout, specs, options, None),
        }?;
        return Ok(Compiled {
            dsp_layout,
            plan,
            dsp_graph: None,
        });
    };
    let dsp_graph = graph.without(&dormant_slots(layout, dormant));
    let dsp_layout = graph_dsp_layout(layout, graph, dormant, specs);
    let kept = match keep {
        Keep::Cores(cores) => cores,
        _ => BTreeMap::new(),
    };
    let plan = compile_graph_keeping(&dsp_layout, &dsp_graph, specs, options, &kept)?;
    Ok(Compiled {
        dsp_layout,
        plan,
        dsp_graph: Some(dsp_graph),
    })
}

/// The core of each deployed block of a plan.
fn plan_cores(plan: &DeploymentPlan) -> BTreeMap<Slot, DspCore> {
    (plan.blocks.iter())
        .map(|(&slot, at)| (slot, at.core))
        .collect()
}

/// The slots that hold a dormant model.
fn dormant_slots(layout: &Layout, dormant: &BTreeSet<ModelId>) -> BTreeSet<Slot> {
    (layout.sites())
        .filter_map(|(site, instance)| match site {
            Site::Slot(slot) if dormant.contains(&instance.model) => Some(slot),
            _ => None,
        })
        .collect()
}

/// (O) A Free Grid layout without its dormant blocks; sidechain selectors keep their sources
/// over the graph's source lists.
fn graph_dsp_layout(
    layout: &Layout,
    graph: &Graph,
    dormant: &BTreeSet<ModelId>,
    specs: &Specs,
) -> Layout {
    let slots = dormant_slots(layout, dormant);
    if slots.is_empty() {
        return layout.clone();
    }
    let mut stripped = layout.clone();
    for &slot in &slots {
        stripped.set_instance(Site::Slot(slot), None);
    }
    let dsp_graph = graph.without(&slots);
    let lists: Vec<(Slot, Vec<Slot>, Vec<Slot>)> = (dsp_graph.blocks.keys())
        .map(|&slot| {
            let before = graph.sidechain_sources(slot);
            (slot, before, dsp_graph.sidechain_sources(slot))
        })
        .collect();
    crate::routing::remap_sidechain_sources(&mut stripped, specs, &lists);
    stripped
}

/// The same blocks on the same cells and cores, and the same wire ends in the same order:
/// the two graphs differ at most in wire levels, scene modes and the cells of the Input and
/// Output blocks. Those cells are view data, so such an edit keeps the routers.
fn same_shape(a: &Graph, b: &Graph) -> bool {
    a.blocks == b.blocks
        && (a.wires.iter().map(|wire| (wire.from, wire.to)))
            .eq(b.wires.iter().map(|wire| (wire.from, wire.to)))
}

/// `layout` without the grid blocks of `dormant` models; sidechain selectors keep their
/// sources.
fn without_dormant(layout: &Layout, dormant: &BTreeSet<ModelId>, specs: &Specs) -> Layout {
    let mut stripped = layout.clone();
    for slot in stripped.lanes.iter_mut().flat_map(|lane| &mut lane.slots) {
        if slot
            .as_ref()
            .is_some_and(|instance| dormant.contains(&instance.model))
        {
            *slot = None;
        }
    }
    crate::routing::keep_sidechain_sources(layout, &mut stripped, specs);
    stripped
}

fn sidechain_ops(plan: &DeploymentPlan, slot: Slot, scene: SceneIndex) -> Vec<PlanOp> {
    plan.sidechains
        .iter()
        .filter(|sidechain| sidechain.site == slot)
        .map(|sidechain| PlanOp::Sidechain {
            sink: sidechain.sink,
            scene: sidechain.scenes[scene.index()],
        })
        .collect()
}

/// `0x517228`: a sidechain model with a receive router gets its active flag.
fn sidechain_active(
    plan: &DeploymentPlan,
    spec: Option<&tetrad_catalog::ModelSpec>,
    site: Site,
    at: Placement,
    bypassed: bool,
) -> Option<PlanOp> {
    let spec = spec.filter(|spec| spec.sidechain.is_some())?;
    if ROUTERLESS_SIDECHAIN.contains(&spec.id) {
        return None;
    }
    let Site::Slot(slot) = site else { return None };
    Some(PlanOp::SidechainActive {
        sink: at,
        router: plan.placement(Node::Receive(Endpoint::Sidechain(slot))),
        active: !bypassed,
    })
}

/// The stock value push (`0x583078`) of one scene: per pair with a junction
/// the splitter and mixer push ([`PlanOp::PushJunctions`]), every grid block
/// row by row (bypass, sidechain flag, then values except meters, strings and
/// the MUTE/BYPASS pair, `0x5174a8`), the sidechain routes (`0x585f04`) and the
/// alignment. The lane I/O step (`0x5205e8`) is the sender's. Router setup,
/// lane routes, delay writes and gate messages are plan data.
pub fn push_ops(plan: &DeploymentPlan, layout: &Layout, scene: SceneIndex) -> Vec<PlanOp> {
    let mut ops = Vec::new();
    for pair in Pair::ALL {
        let junctions = layout.pair(pair);
        if junctions.split.is_some() || junctions.merge.is_some() {
            ops.push(PlanOp::PushJunctions { pair });
        }
    }
    ops.extend(plan.wire_gains.iter().map(|gain| PlanOp::WireGain {
        at: gain.at,
        index: gain.index,
        level: gain.level.at(scene),
    }));
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let slot = Slot {
                row: Row::new(row as u8).expect("row in range"),
                column: crate::Column::new(column as u8).expect("column in range"),
            };
            let (Some(at), Some(instance)) = (plan.block(slot), layout.instance(Site::Slot(slot)))
            else {
                continue;
            };
            let Some(deployed) = plan.slot(at) else {
                continue;
            };
            let bypassed = instance.bypass.at(scene);
            ops.push(PlanOp::SetBypass { at, bypassed });
            if let Some(router) = plan.placement(Node::Receive(Endpoint::Sidechain(slot))) {
                ops.push(PlanOp::SidechainActive {
                    sink: at,
                    router: Some(router),
                    active: !bypassed,
                });
            }
            for (index, value) in deployed.values.iter().enumerate() {
                if !deployed.skipped.contains(&(index as u32)) {
                    ops.push(PlanOp::SetParam {
                        at,
                        index: index as u32,
                        value: value.at(scene),
                    });
                }
            }
        }
    }
    for sidechain in &plan.sidechains {
        ops.push(PlanOp::Sidechain {
            sink: sidechain.sink,
            scene: sidechain.scenes[scene.index()],
        });
    }
    ops.extend(delay_ops(plan, scene));
    ops
}

/// `0x581a78`: INPUT GAIN as the lane input router's return gain.
fn input_gain_op(
    plan: &DeploymentPlan,
    layout: &Layout,
    row: Row,
    scene: SceneIndex,
) -> Option<PlanOp> {
    let at = plan.routers.lane_input[row.index()]?;
    let index = input_gain_index(plan.slot(at)?.model.0)?;
    let fed = crate::plan::fed_rows(layout)[row.index()];
    let value = input_gain(
        stored_input_gain(layout, row, scene),
        crate::gate::input_trim(fed),
        plan.gate.is_some(),
    );
    Some(PlanOp::SetParam { at, index, value })
}

fn delay_ops(plan: &DeploymentPlan, scene: SceneIndex) -> Vec<PlanOp> {
    Pair::ALL
        .into_iter()
        .map(|pair| PlanOp::PairDelay {
            pair,
            delay: plan.delays[pair as usize][scene.index()],
        })
        .collect()
}
