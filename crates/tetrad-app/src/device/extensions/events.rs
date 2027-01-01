//! Observe native changes after reduction. Never replace an edge, cross a generation,
//! or move a continuous sample past another event.
use super::*;
use crate::device::{Event as Input, HalEvent, features};
use std::time::Duration;
use tetrad_extensions::protocol::Operation as Op;

#[derive(Default)]
pub(super) struct Observations {
    scene: Option<usize>,
    mode: Option<(&'static str, usize, bool)>,
    tempo: Option<Json>,
    meters: Option<Duration>,
    revision: u64,
}

pub(super) fn replaceable(last: &Event, new: &Event) -> bool {
    match (last, new) {
        (
            Event::Midi {
                message:
                    MidiEvent::ControlChange {
                        channel: a,
                        controller: b,
                        ..
                    },
            },
            Event::Midi {
                message:
                    MidiEvent::ControlChange {
                        channel: c,
                        controller: d,
                        ..
                    },
            },
        ) => a == c && b == d,
        (
            Event::Change {
                subscription: a,
                value: x,
            },
            Event::Change {
                subscription: b,
                value: y,
            },
        ) if a == b => match a {
            Subscription::Meters | Subscription::TempoChanged => true,
            Subscription::Expression => x["pedal"] == y["pedal"],
            _ => false,
        },
        _ => false,
    }
}

impl Extensions {
    pub(super) fn clear_confirmations(&mut self) {
        for session in self.slots.values_mut().filter_map(|s| s.session.as_mut()) {
            self.view_stale |= session.confirm.take().is_some();
        }
    }
    pub(super) fn notify_one(
        &mut self,
        key: &str,
        subscription: Subscription,
        value: Json,
        backend: &mut dyn ExtensionBackend,
        outcome: &mut Outcome,
    ) {
        if self
            .slots
            .get(key)
            .is_some_and(|s| s.registrations.subscriptions.contains(&subscription))
        {
            self.deliver(
                key,
                Event::Change {
                    subscription,
                    value,
                },
                backend,
                outcome,
            );
        }
    }
    fn interested(&self, event: Subscription) -> bool {
        self.slots
            .values()
            .any(|s| s.session.is_some() && s.registrations.subscriptions.contains(&event))
    }
    fn notify(
        &mut self,
        subscription: Subscription,
        value: Json,
        backend: &mut dyn ExtensionBackend,
        out: &mut Outcome,
    ) {
        let keys = self
            .slots
            .iter()
            .filter(|(_, s)| s.registrations.subscriptions.contains(&subscription))
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        for key in keys {
            self.deliver(
                &key,
                Event::Change {
                    subscription,
                    value: value.clone(),
                },
                backend,
                out,
            );
        }
    }
    pub(in crate::device) fn observe(
        &mut self,
        input: Option<HalEvent>,
        state: &State,
        backend: &mut dyn ExtensionBackend,
    ) -> Outcome {
        use Subscription::*;
        let mut out = Outcome::default();
        if self.slots.is_empty() {
            return out;
        }
        if self.observations.revision != state.current.revision() {
            self.observations.revision = state.current.revision();
            self.view_stale |= self.has_targets();
        }
        let scene = state.current.as_ref().map(|c| c.deployment.scene().index());
        if let (Some(previous), Some(current)) = (self.observations.scene, scene)
            && previous != current
        {
            self.generation += 1;
            // A button or prompt shown for the old scene must not authorize a new one.
            self.clear_confirmations();
            if self.interested(SceneChanged) {
                let letter = |i: usize| char::from(b'A' + i as u8);
                self.notify(
                    SceneChanged,
                    json!({"previous":letter(previous),"current":letter(current)}),
                    backend,
                    &mut out,
                );
            }
        }
        self.observations.scene = scene;
        if self.interested(ModeChanged) {
            let mode = (
                domains::mode(state),
                state.custom.page() as usize,
                state.screen == tetrad_ui::Screen::Gig,
            );
            if self
                .observations
                .mode
                .replace(mode)
                .is_some_and(|old| old != mode)
            {
                self.notify(
                    ModeChanged,
                    domains::performance_info(state),
                    backend,
                    &mut out,
                );
            }
        }
        if self.interested(TempoChanged)
            && let Ok((tempo, _)) = domains::call(Op::TempoCurrent, &Json::Null, state, &mut None)
            && self
                .observations
                .tempo
                .replace(tempo.clone())
                .is_some_and(|old| old != tempo)
        {
            self.notify(TempoChanged, tempo, backend, &mut out);
        }
        if self.interested(Meters)
            && self
                .observations
                .meters
                .is_none_or(|last| state.now.saturating_sub(last) >= Duration::from_millis(100))
        {
            self.observations.meters = Some(state.now);
            self.notify(Meters, domains::meters(state), backend, &mut out);
        }
        match input {
            Some(HalEvent::Stomp { element, value })
                if self.interested(Footswitch) && matches!(value, 0 | 1) =>
            {
                self.notify(
                    Footswitch,
                    json!({"switch":element.index(),"pressed":value==1}),
                    backend,
                    &mut out,
                )
            }
            Some(HalEvent::Knob { element, delta }) if self.interested(Knob) => self.notify(
                Knob,
                json!({"knob":element.index(),"delta":delta}),
                backend,
                &mut out,
            ),
            Some(HalEvent::Expression { pedal, .. }) if self.interested(Expression) => {
                let i = features::pedal_index(pedal);
                if let Some(value) = state.pedals[i]
                    .position
                    .filter(|_| state.pedals[i].is_active())
                {
                    self.notify(
                        Expression,
                        json!({"pedal":i+1,"value":value}),
                        backend,
                        &mut out,
                    );
                }
            }
            _ => {}
        }
        out
    }
}

pub(in crate::device) fn input(event: &Input) -> Option<HalEvent> {
    match event {
        Input::Hal(input) => Some(*input),
        _ => None,
    }
}
