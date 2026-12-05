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
//! `State::screen` follows a `ShowTuner` only after the UI bridge runs, and many pedal readings
//! can come first. So the pedal closes from its own record (`PedalTuner::opened`), never from
//! the screen; a hide of a tuner that is not open does nothing. The record follows each screen
//! change ([`PedalTuner::screen_shown`]), not the pedal, which can rest for a long time.

use serde::{Deserialize, Serialize};
use tetrad_hal::node::Pedal;
use tetrad_ui::{PEDAL_TUNER_THRESHOLDS, SettingId, SettingValue};

use super::actions::ActionError;
use super::{Action, Effect, State};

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
    /// The heel opened the tuner that may still show.
    opened: bool,
    /// The pedal closed the tuner, and the screen may not show that yet.
    closed: bool,
}

impl Default for PedalTuner {
    fn default() -> Self {
        Self {
            pedal: None,
            threshold: DEFAULT_THRESHOLD,
            at_heel: None,
            opened: false,
            closed: false,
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

    /// The screen on top changed. Any other screen than the tuner ends what the pedal knows:
    /// its last close has shown, and a tuner it opened was closed (or covered) another way.
    pub fn screen_shown(&mut self, shown: tetrad_ui::Screen) {
        if shown != tetrad_ui::Screen::Tuner {
            (self.opened, self.closed) = (false, false);
        }
    }

    /// A new position (0..=1) of `pedal`, `None` while it calibrates: `Some(shown)` when the
    /// tuner must open or close.
    fn moved(&mut self, pedal: Pedal, position: Option<f32>, tuner_shown: bool) -> Option<bool> {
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
        match (self.at_heel.replace(at_heel), at_heel) {
            // A tuner that shows and that the pedal did not close was opened elsewhere.
            (Some(false), true) if !tuner_shown || self.closed => {
                (self.opened, self.closed) = (true, false);
                Some(true)
            }
            (Some(true), false) if std::mem::take(&mut self.opened) => {
                self.closed = true;
                Some(false)
            }
            _ => None,
        }
    }
}

/// An expression pedal on its jack moved (`position` is `None` while it calibrates): the tuner
/// opens or closes when the setting's pedal crosses the heel zone.
pub fn on_expression(state: &mut State, pedal: Pedal, position: Option<f32>) -> Option<Effect> {
    let plugged = state.pedals[super::features::pedal_index(pedal)].plugged;
    let position = position.filter(|_| plugged);
    let shown = state.screen == tetrad_ui::Screen::Tuner;
    (state.pedal_tuner.moved(pedal, position, shown))
        .map(|show| Effect::Action(Action::ShowTuner(show)))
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
    (tuner.opened, tuner.closed) = (false, false);
    Some(Ok(vec![Effect::PedalTunerChanged]))
}

#[cfg(test)]
mod tests {
    use tetrad_ui::Screen;

    use super::*;

    fn on(pedal: Pedal) -> PedalTuner {
        PedalTuner {
            pedal: Some(pedal),
            ..PedalTuner::default()
        }
    }

    #[test]
    fn the_heel_opens_the_tuner_and_the_toe_closes_it() {
        let mut tuner = on(Pedal::One);
        // The first reading only records: a boot with the pedal down opens nothing.
        assert_eq!(tuner.moved(Pedal::One, Some(0.0), false), None);
        assert_eq!(tuner.moved(Pedal::One, Some(0.5), false), None);
        assert_eq!(tuner.moved(Pedal::One, Some(0.04), false), Some(true));
        // Inside the hysteresis it stays open.
        assert_eq!(tuner.moved(Pedal::One, Some(0.07), true), None);
        assert_eq!(tuner.moved(Pedal::One, Some(0.09), true), Some(false));
        // The other pedal does nothing.
        assert_eq!(tuner.moved(Pedal::Two, Some(0.0), false), None);
        // A calibration forgets where the pedal was: its sweep through the heel opens nothing.
        assert_eq!(tuner.moved(Pedal::One, None, false), None);
        assert_eq!(tuner.moved(Pedal::One, Some(0.0), false), None);
    }

    #[test]
    fn the_toe_closes_only_a_tuner_that_the_heel_opened() {
        let mut tuner = on(Pedal::Two);
        tuner.moved(Pedal::Two, Some(0.0), false);
        // Opened from a footswitch while the pedal is down: rocking forward leaves it.
        assert_eq!(tuner.moved(Pedal::Two, Some(0.6), true), None);
        // Already shown when the pedal reaches the heel: the heel did not open it.
        assert_eq!(tuner.moved(Pedal::Two, Some(0.0), true), None);
        assert_eq!(tuner.moved(Pedal::Two, Some(0.6), true), None);
        // Opened by the heel, closed elsewhere: rocking forward does nothing.
        assert_eq!(tuner.moved(Pedal::Two, Some(0.0), false), Some(true));
        tuner.screen_shown(Screen::Grid);
        assert_eq!(tuner.moved(Pedal::Two, Some(0.6), false), None);
    }

    #[test]
    fn a_resting_pedal_leaves_a_footswitch_tuner_alone() {
        let mut tuner = on(Pedal::One);
        tuner.moved(Pedal::One, Some(0.5), false);
        assert_eq!(tuner.moved(Pedal::One, Some(0.0), false), Some(true));
        tuner.screen_shown(Screen::Tuner);
        assert_eq!(tuner.moved(Pedal::One, Some(0.5), true), Some(false));
        // The close shows while the pedal rests; then a footswitch opens the tuner.
        tuner.screen_shown(Screen::Grid);
        tuner.screen_shown(Screen::Tuner);
        assert_eq!(tuner.moved(Pedal::One, Some(0.0), true), None);
        assert_eq!(tuner.moved(Pedal::One, Some(0.5), true), None);
    }

    #[test]
    fn the_pedal_does_not_wait_for_the_screen() {
        let mut tuner = on(Pedal::One);
        tuner.moved(Pedal::One, Some(0.5), false);
        // A fast rock: the screen still shows no tuner when the toe comes back.
        assert_eq!(tuner.moved(Pedal::One, Some(0.0), false), Some(true));
        assert_eq!(tuner.moved(Pedal::One, Some(0.5), false), Some(false));
        // And back to the heel before the screen hid the tuner: it opens again.
        assert_eq!(tuner.moved(Pedal::One, Some(0.0), true), Some(true));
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
