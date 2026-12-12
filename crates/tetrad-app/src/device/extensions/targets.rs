//! A preset describes a target. Only a local picker decision grants access to it.
use super::*;
use tetrad_extensions::catalog::sha256_hex;
use tetrad_extensions::manifest::{TargetKind, TargetSpec};
use tetrad_preset::model::TETRAD_TARGETS_FIELD;
use tetrad_ui::{BlockTarget, ExtensionTargetBlock, MappingParameter};

const MAX_BINDINGS: usize = 64;
const MAX_BYTES: usize = 32 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assignments {
    version: u8,
    // Keep entries owned by other extensions intact.
    bindings: BTreeMap<String, Box<serde_json::value::RawValue>>,
}

impl Assignments {
    pub(super) fn read(state: &State) -> Option<Self> {
        let Some(raw) = state
            .current
            .as_ref()?
            .preset
            .unknown
            .bytes_field(TETRAD_TARGETS_FIELD)
        else {
            return Some(Self {
                version: 1,
                bindings: BTreeMap::new(),
            });
        };
        if raw.len() > MAX_BYTES {
            return None;
        }
        let saved: Self = serde_json::from_slice(&raw).ok()?;
        (saved.version == 1 && saved.bindings.len() <= MAX_BINDINGS).then_some(saved)
    }

    fn grant(record: &Loaded, id: &str, binding: &Binding, state: &State) -> String {
        // Replaying an imported assignment cannot grant a new site, model, parameter,
        // signer, or preset path. Never send the allowlist to a runner.
        let bytes = serde_json::to_vec(&(
            record.installed.key.to_string(),
            &record.installed.current.signer,
            state.current.as_ref().and_then(|c| c.path.as_deref()),
            id,
            binding,
        ))
        .expect("binding");
        sha256_hex(&bytes)
    }

    pub(super) fn resolve(
        &self,
        spec: &TargetSpec,
        record: &Loaded,
        grants: &[String],
        state: &State,
    ) -> Option<Binding> {
        let raw = self
            .bindings
            .get(&format!("{}/{}", record.installed.key, spec.id))?;
        let binding: Binding = serde_json::from_str(raw.get()).ok()?;
        if !grants.contains(&Self::grant(record, &spec.id, &binding, state)) {
            return None;
        }
        let (method, params) = match (spec.kind, binding.control) {
            (TargetKind::Parameter, ControlKind::Parameter { .. }) => {
                (Op::ControlsSet, json!({"value":0}))
            }
            (TargetKind::Bypass, ControlKind::Bypass) => {
                (Op::ControlsSetBypass, json!({"bypassed":false}))
            }
            _ => return None,
        };
        edit(method, &binding, &params, state).ok()?;
        Some(binding)
    }
}

struct Choice {
    site: Site,
    model: u32,
    view: ExtensionTargetBlock,
}

fn location(site: Site) -> String {
    match site {
        Site::Slot { row, column } => format!("Row {} · {}", row + 1, column + 1),
        Site::Input { row } => format!("Input {}", row + 1),
        Site::Output { row } => format!("Output {}", row + 1),
        Site::Mixer { pair } => format!("{pair:?} mixer"),
        Site::Splitter { pair } => format!("{pair:?} splitter"),
    }
}

fn choices(state: &State, generation: u64) -> Vec<Choice> {
    let blocks = controls_list(state);
    let Some(blocks) = blocks.as_array() else {
        return vec![];
    };
    blocks
        .iter()
        .enumerate()
        .filter_map(|(position, block)| {
            let site: Site = serde_json::from_value(block.clone()).ok()?;
            let model = u32::try_from(block["model"].as_u64()?).ok()?;
            let parameters = block["parameters"]
                .as_array()?
                .iter()
                .filter_map(|p| {
                    Some(MappingParameter {
                        index: u32::try_from(p["index"].as_u64()?).ok()?,
                        name: p["name"].as_str()?.into(),
                    })
                })
                .collect();
            Some(Choice {
                site,
                model,
                view: ExtensionTargetBlock {
                    id: format!(
                        "{}-{}-{position}-{model}",
                        generation,
                        state.current.revision()
                    ),
                    name: block["name"].as_str()?.into(),
                    location: location(site),
                    bypass: matches!(site, Site::Slot { .. }),
                    parameters,
                },
            })
        })
        .collect()
}

pub(super) fn blocks(state: &State, generation: u64) -> Vec<ExtensionTargetBlock> {
    choices(state, generation)
        .into_iter()
        .map(|c| c.view)
        .collect()
}

pub(super) fn display(binding: Binding, state: &State) -> String {
    let name = match binding.control {
        ControlKind::Parameter { index } => state
            .specs
            .as_ref()
            .and_then(|s| s.model(binding.model))
            .and_then(|m| m.parameter(index))
            .map_or("Parameter", |p| p.name.as_str()),
        ControlKind::Bypass => "Bypass",
    };
    format!("{} · {name}", location(binding.site))
}

impl Extensions {
    pub(super) fn set_target(
        &mut self,
        key: &str,
        id: &str,
        choice: Option<(String, BlockTarget)>,
        state: &State,
        backend: &mut dyn ExtensionBackend,
    ) -> Result<Effect, &'static str> {
        let record = self
            .repositories
            .records
            .get(key)
            .ok_or("Extension removed")?;
        let spec = record
            .installed
            .current
            .manifest
            .targets
            .iter()
            .find(|s| s.id == id)
            .ok_or("Target unavailable")?;
        let mut data = Assignments::read(state).ok_or("No preset or unsupported target data")?;
        let entry = format!("{key}/{id}");
        let mut grants = self.grants.clone();
        if let Some(old) = data.bindings.remove(&entry)
            && let Ok(binding) = serde_json::from_str(old.get())
        {
            let previous = Assignments::grant(record, id, &binding, state);
            grants.retain(|g| g != &previous);
        }
        if let Some((block, control)) = choice {
            if state
                .current
                .as_ref()
                .and_then(|c| c.path.as_ref())
                .is_none()
            {
                return Err("Save the preset before assigning a target");
            }
            let item = choices(state, self.generation)
                .into_iter()
                .find(|c| c.view.id == block)
                .ok_or("The preset changed. Choose again.")?;
            let control = match (control, spec.kind) {
                (BlockTarget::Bypass, TargetKind::Bypass) if item.view.bypass => {
                    ControlKind::Bypass
                }
                (BlockTarget::Parameter(index), TargetKind::Parameter)
                    if item.view.parameters.iter().any(|p| p.index == index) =>
                {
                    ControlKind::Parameter { index }
                }
                _ => return Err("The control does not match this target"),
            };
            let binding = Binding {
                site: item.site,
                model: item.model,
                control,
            };
            let grant = Assignments::grant(record, id, &binding, state);
            if !grants.contains(&grant) {
                grants.push(grant);
            }
            data.bindings.insert(
                entry,
                serde_json::value::to_raw_value(&binding).map_err(|_| "Invalid binding")?,
            );
        }
        let bytes = serde_json::to_vec(&data).map_err(|_| "Invalid target data")?;
        if bytes.len() > MAX_BYTES
            || data.bindings.len() > MAX_BINDINGS
            || grants.len() > tetrad_extensions::store::MAX_GRANTS
        {
            return Err("Too many assignments");
        }
        self.grants = grants;
        self.submit(ExtensionJob::SaveGrants(self.grants.clone()), backend);
        self.generation += 1;
        self.clear_confirmations();
        Ok(Effect::Action(Action::PresetEdit(
            crate::device::preset::PresetEdit::ExtensionTargets(
                (!data.bindings.is_empty()).then_some(bytes),
            ),
        )))
    }
}
