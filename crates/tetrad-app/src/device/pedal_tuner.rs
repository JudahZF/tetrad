//! Pedal Tuner (owned, Tetrad): an expression pedal rocked back to the heel opens the tuner,
//! and rocked forward again closes it (Settings › Device › Pedal Tuner). Stock has no such
//! setting: players got it with a MIDI cable from MIDI OUT to MIDI IN and the pedal's Preset
//! MIDI Out sending CC#45. The pedal keeps its expression links, so a volume pedal still mutes.
//!
//! Only a crossing of the heel zone acts: the first reading after boot, a setting change or a
//! calibration only records where the pedal is. Only the pedal on the EXP jack counts (the input
//! bridge feeds it), not MIDI expression. Leaving the heel closes the tuner only when the heel
//! opened it, so a tuner opened from a footswitch stays when the pedal moves. An unplugged jack
//! counts as calibrating: its readings float.
//!
//! A crossing does not decide at once. It goes to the back of the device queue as
//! `UiInput::PedalHeel`, behind every tuner show and hide from earlier events (a footswitch, an
//! earlier crossing), and `Device::on_ui` resolves it ([`resolve`]). The UI applies inputs in
//! order and reports each new top screen before the next event, so `State::screen` is current
//! there: one batch of HAL events with heel, toe and heel, or a footswitch press and a heel,
//! ends as the pedal moved.

use serde::{Deserialize, Serialize};
use tetrad_hal::node::Pedal;
use tetrad_ui::{PEDAL_TUNER_THRESHOLDS, Screen, SettingId, SettingValue};

use super::actions::ActionError;
use super::ui::UiInput;
use super::{Effect, State};

/// The stored setting.
pub const FILE: &str = "/media/p4/tetrad/pedal-tuner.json";
/// Largest [`FILE`]. Read it with `read_bounded(.., MAX_FILE)`.
pub const MAX_FILE: u64 = 4096;
const FORMAT: u32 = 1;
/// The default heel zone, in percent: stock's `HEEL_ZONE` of the emulated pedal switch.
const DEFAULT_THRESHOLD: u8 = 5;
/// Travel past the heel zone that the pedal needs to leave it, so a pedal that rests on the
/// edge does not open and close the tuner.
const HYSTERESIS: f32 = 0.03;

/// [`FILE`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    format: u32,
    /// 1 or 2; none: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pedal: Option<u8>,
    /// One of [`PEDAL_TUNER_THRESHOLDS`]; another value reads as the default.
    #[serde(default)]
    threshold_percent: u8,
}

#[derive(Debug)]
pub struct PedalTuner {
    pedal: Option<Pedal>,
    /// Percent of the pedal's travel; one of [`PEDAL_TUNER_THRESHOLDS`].
    threshold: u8,
    /// The pedal was in the heel zone at its last reading; `None` before the first.
    at_heel: Option<bool>,
    /// The heel opened the tuner that shows.
    opened: bool,
}

impl Default for PedalTuner {
    fn default() -> Self {
        Self {
            pedal: None,
            threshold: DEFAULT_THRESHOLD,
            at_heel: None,
            opened: false,
        }
    }
}

impl PedalTuner {
    /// [`FILE`] at start-up. A bad file is reported and ignored.
    pub fn load(&mut self, bytes: Option<&[u8]>) -> Option<String> {
        let stored = match serde_json::from_slice::<Stored>(bytes?) {
            Ok(stored) if stored.format == FORMAT => stored,
            Ok(stored) => return Some(format!("{FILE}: format {} is unknown", stored.format)),
            Err(error) => return Some(format!("{FILE}: {error}")),
        };
        self.pedal = match stored.pedal {
            Some(1) => Some(Pedal::One),
            Some(2) => Some(Pedal::Two),
            _ => None,
        };
        self.threshold = Some(stored.threshold_percent)
            .filter(|percent| PEDAL_TUNER_THRESHOLDS.contains(percent))
            .unwrap_or(DEFAULT_THRESHOLD);
        None
    }

    /// The contents of [`FILE`].
    pub fn file(&self) -> Vec<u8> {
        let stored = Stored {
            format: FORMAT,
            pedal: self.pedal.map(|pedal| match pedal {
                Pedal::One => 1,
                Pedal::Two => 2,
            }),
            threshold_percent: self.threshold,
        };
        serde_json::to_vec_pretty(&stored).expect("the pedal tuner file encodes")
    }

    /// The screen on top changed. Any other screen than the tuner ends a tuner that the heel
    /// opened: it was closed (or covered) another way.
    pub fn screen_shown(&mut self, shown: Screen) {
        if shown != Screen::Tuner {
            self.opened = false;
        }
    }

    /// A new position (0..=1) of `pedal`, `None` while it calibrates: `Some(true)` when it
    /// enters the heel zone, `Some(false)` when it leaves it.
    fn crossed(&mut self, pedal: Pedal, position: Option<f32>) -> Option<bool> {
        if self.pedal != Some(pedal) {
            return None;
        }
        // A calibration sweeps the pedal through the heel: it must not open the tuner.
        let Some(position) = position.filter(|position| position.is_finite()) else {
            self.at_heel = None;
            return None;
        };
        let heel = f32::from(self.threshold) / 100.0;
        let at_heel = match self.at_heel {
            Some(true) => position <= heel + HYSTERESIS,
            _ => position <= heel,
        };
        let before = self.at_heel.replace(at_heel)?;
        (before != at_heel).then_some(at_heel)
    }

    /// A crossing in queue order, with the tuner as it shows now: `Some(shown)` when the tuner
    /// must open or close. The heel opens only a hidden tuner; the toe closes only that one.
    fn heel(&mut self, heel: bool, tuner_shown: bool) -> Option<bool> {
        match heel {
            true if !tuner_shown => {
                self.opened = true;
                Some(true)
            }
            true => None,
            false => (std::mem::take(&mut self.opened) && tuner_shown).then_some(false),
        }
    }
}

/// An expression pedal on its jack moved (`position` is `None` while it calibrates): a
/// crossing of the setting's pedal goes into the queue, for [`resolve`].
pub fn on_expression(state: &mut State, pedal: Pedal, position: Option<f32>) -> Option<Effect> {
    let plugged = state.pedals[super::features::pedal_index(pedal)].plugged;
    let position = position.filter(|_| plugged);
    (state.pedal_tuner.crossed(pedal, position))
        .map(|heel| Effect::UiInput(UiInput::PedalHeel(heel)))
}

/// A queued crossing (`UiInput::PedalHeel`): the tuner show or hide it makes, if any.
pub fn resolve(state: &mut State, heel: bool) -> Option<UiInput> {
    let shown = state.screen == Screen::Tuner;
    (state.pedal_tuner.heel(heel, shown)).map(|show| match show {
        true => UiInput::Show(Screen::Tuner),
        false => UiInput::Hide(Screen::Tuner),
    })
}

/// Settings › Device › Pedal Tuner, as the settings view shows them.
pub fn settings(tuner: &PedalTuner) -> [(SettingId, SettingValue); 2] {
    let pedal = match tuner.pedal {
        None => 0,
        Some(Pedal::One) => 1,
        Some(Pedal::Two) => 2,
    };
    let threshold = (PEDAL_TUNER_THRESHOLDS.iter())
        .position(|&percent| percent == tuner.threshold)
        .unwrap_or_default();
    [
        (SettingId::PedalTuner, SettingValue::Choice(pedal)),
        (
            SettingId::PedalTunerThreshold,
            SettingValue::Choice(threshold as u16),
        ),
    ]
}

/// A change of Settings › Device › Pedal Tuner: it applies at once and is saved in [`FILE`].
/// `None` for any other setting.
pub fn change_setting(
    state: &mut State,
    id: SettingId,
    value: &SettingValue,
) -> Option<Result<Vec<Effect>, ActionError>> {
    if !matches!(id, SettingId::PedalTuner | SettingId::PedalTunerThreshold) {
        return None;
    }
    let SettingValue::Choice(index) = *value else {
        return Some(Err(ActionError::Unsupported("that value is not a choice")));
    };
    let tuner = &mut state.pedal_tuner;
    match (id, index) {
        (SettingId::PedalTuner, 0) => tuner.pedal = None,
        (SettingId::PedalTuner, 1) => tuner.pedal = Some(Pedal::One),
        (SettingId::PedalTuner, 2) => tuner.pedal = Some(Pedal::Two),
        (SettingId::PedalTunerThreshold, index) => {
            match PEDAL_TUNER_THRESHOLDS.get(usize::from(index)) {
                Some(&percent) => tuner.threshold = percent,
                None => return Some(Err(ActionError::Unsupported("that heel zone"))),
            }
        }
        _ => return Some(Err(ActionError::Unsupported("that pedal"))),
    }
    // The next reading decides again where the pedal is.
    tuner.at_heel = None;
    tuner.opened = false;
    Some(Ok(vec![Effect::PedalTunerChanged]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(pedal: Pedal) -> PedalTuner {
        PedalTuner {
            pedal: Some(pedal),
            ..PedalTuner::default()
        }
    }

    #[test]
    fn crossings_have_hysteresis_and_skip_the_first_reading() {
        let mut tuner = on(Pedal::One);
        // The first reading only records: a boot with the pedal down opens nothing.
        assert_eq!(tuner.crossed(Pedal::One, Some(0.0)), None);
        assert_eq!(tuner.crossed(Pedal::One, Some(0.5)), Some(false));
        assert_eq!(tuner.crossed(Pedal::One, Some(0.04)), Some(true));
        // Inside the hysteresis it stays at the heel.
        assert_eq!(tuner.crossed(Pedal::One, Some(0.07)), None);
        assert_eq!(tuner.crossed(Pedal::One, Some(0.09)), Some(false));
        // The other pedal does nothing.
        assert_eq!(tuner.crossed(Pedal::Two, Some(0.0)), None);
        // A calibration forgets where the pedal was: its sweep through the heel is no crossing.
        assert_eq!(tuner.crossed(Pedal::One, None), None);
        assert_eq!(tuner.crossed(Pedal::One, Some(0.0)), None);
    }

    #[test]
    fn the_toe_closes_only_a_tuner_that_the_heel_opened() {
        let mut tuner = on(Pedal::Two);
        assert_eq!(tuner.heel(true, false), Some(true));
        assert_eq!(tuner.heel(false, true), Some(false));
        // Already shown at the heel (a footswitch opened it): the toe leaves it.
        assert_eq!(tuner.heel(true, true), None);
        assert_eq!(tuner.heel(false, true), None);
        // Opened by the heel, then closed (or covered) another way: the toe does nothing.
        assert_eq!(tuner.heel(true, false), Some(true));
        tuner.screen_shown(Screen::Grid);
        assert_eq!(tuner.heel(false, false), None);
    }

    #[test]
    fn the_file_keeps_the_setting_and_refuses_bad_values() {
        let mut tuner = on(Pedal::Two);
        tuner.threshold = 15;
        let mut read = PedalTuner::default();
        assert_eq!(read.load(Some(&tuner.file())), None);
        assert_eq!((read.pedal, read.threshold), (Some(Pedal::Two), 15));

        let odd = br#"{"format":1,"pedal":3,"thresholdPercent":7}"#;
        assert_eq!(read.load(Some(odd)), None);
        assert_eq!((read.pedal, read.threshold), (None, DEFAULT_THRESHOLD));
        assert!(read.load(Some(br#"{"format":2}"#)).is_some());
    }
}
