//! (O) Parameter fades: a Toggle with a Fade time moves its parameter from the value it has to
//! the new one in steps on the device loop, not in one jump. Stock has no fade.
//!
//! A fade stops when its parameter changes from another source (any
//! [`super::Action::SetParameter`], or a value that is not the one of the last step), on a
//! scene change or a preset load, and when its block is gone or replaced.

use std::time::Duration;

use tetrad_engine::{Site, Slot};

use super::mappings::{self, mode::Param};
use super::{Effect, State, Subsystem, actions};

/// Time between two steps of a fade: about the rate of a turned encoder.
pub const STEP: Duration = Duration::from_millis(20);
/// Fades at one time. A fade past this jumps to its value.
const MAX_FADES: usize = 16;

#[derive(Debug, Clone)]
struct Fade {
    slot: Slot,
    /// The block's model at the start: another block in the slot stops the fade.
    model: u32,
    index: u32,
    from: f32,
    to: f32,
    start: Duration,
    length: Duration,
    /// The value of the last step.
    last: f32,
}

impl Fade {
    fn site(&self) -> Site {
        Site::Slot(self.slot)
    }
}

/// The running fades. [`super::State::fades`].
#[derive(Debug, Default)]
pub struct Fades {
    list: Vec<Fade>,
    /// When the next step is due; `None` while no fade runs.
    next: Option<Duration>,
}

impl Fades {
    /// The value a fade of the parameter moves to. A Toggle press decides from it, so a press
    /// during a fade turns the fade back.
    pub fn target(&self, site: Site, index: u32) -> Option<f32> {
        (self.list.iter())
            .find(|fade| fade.site() == site && fade.index == index)
            .map(|fade| fade.to)
    }

    /// Each running fade as [`Self::target`] sees it: the parameter and the bits of its end
    /// value.
    pub fn targets(&self) -> impl Iterator<Item = (Site, u32, u32)> + '_ {
        (self.list.iter()).map(|fade| (fade.site(), fade.index, fade.to.to_bits()))
    }

    pub fn deadline(&self) -> Option<Duration> {
        self.next
    }

    /// Stops the fade of a parameter that another source sets.
    pub fn cancel(&mut self, site: Site, index: u32) {
        self.list
            .retain(|fade| fade.site() != site || fade.index != index);
        if self.list.is_empty() {
            self.next = None;
        }
    }

    /// A scene change or a preset load: the fades stop where they are.
    pub fn clear(&mut self) {
        self.list.clear();
        self.next = None;
    }
}

/// `param` as a Toggle press sees it: at the value its fade moves to, if one runs.
pub(super) fn aimed<'a>(state: &State, site: Site, index: u32, param: Param<'a>) -> Param<'a> {
    match state.fades.target(site, index) {
        Some(current) => Param { current, ..param },
        None => param,
    }
}

/// Starts a fade of a parameter to `to` over `ms`. A parameter that is not a block's, a fade
/// of 0 ms and a fade past [`MAX_FADES`] set the value at once.
pub(super) fn start(
    state: &mut State,
    site: Site,
    index: u32,
    to: f32,
    ms: u16,
) -> Result<Vec<Effect>, actions::ActionError> {
    state.fades.cancel(site, index);
    let fade = match site {
        Site::Slot(slot) if ms > 0 && state.fades.list.len() < MAX_FADES => {
            let model = (state.current.as_ref())
                .and_then(|current| current.deployment.layout().instance(site))
                .map(|instance| instance.model.0);
            model.and_then(|model| {
                let from = mappings::param_at(state, slot, model, index)?.current;
                // Already there: nothing to fade.
                if (from - to).abs() <= f32::EPSILON {
                    return None;
                }
                Some(Fade {
                    slot,
                    model,
                    index,
                    from,
                    to: to.clamp(0.0, 1.0),
                    start: state.now,
                    length: Duration::from_millis(ms.into()),
                    last: from,
                })
            })
        }
        _ => None,
    };
    let Some(fade) = fade else {
        return Ok(vec![actions::set_parameter(state, site, index, to)?]);
    };
    state.fades.list.push(fade);
    // A running cadence keeps its time.
    state.fades.next.get_or_insert(state.now + STEP);
    Ok(Vec::new())
}

/// One step of each fade ([`super::Timer::ParameterFade`]).
pub(super) fn step(state: &mut State) -> Vec<Effect> {
    let now = state.now;
    let mut effects = Vec::new();
    let fades = std::mem::take(&mut state.fades.list);
    // The block editor, the LEDs and Gig View follow each step and the end of a fade.
    if !fades.is_empty() {
        effects.push(Effect::Present);
    }
    let mut fades = fades.into_iter();
    for mut fade in fades.by_ref() {
        let moved = mappings::param_at(state, fade.slot, fade.model, fade.index)
            .is_none_or(|param| !param.near(param.current, fade.last));
        if moved {
            continue;
        }
        let elapsed = now.saturating_sub(fade.start);
        let t = (elapsed.as_secs_f32() / fade.length.as_secs_f32()).min(1.0);
        let value = fade.from + (fade.to - fade.from) * t;
        let effect = match actions::set_parameter(state, fade.site(), fade.index, value) {
            Ok(effect) => effect,
            Err(error) => {
                effects.push(Effect::Notice(Subsystem::Preset, format!("fade: {error}")));
                continue;
            }
        };
        let redeploys = matches!(effect, Effect::DeployLayout(_));
        effects.push(effect);
        fade.last = value;
        if t < 1.0 {
            state.fades.list.push(fade);
        }
        // (O) Its commit replaces the whole preset: the other fades go on at the next step.
        if redeploys {
            break;
        }
    }
    state.fades.list.extend(fades);
    state.fades.next = (!state.fades.list.is_empty()).then(|| now + STEP);
    effects
}
