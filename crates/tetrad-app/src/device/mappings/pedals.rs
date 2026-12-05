//! Pedals (owned, Tetrad): which device of the pedal library (`tetrad_openmidi`) listens on
//! each MIDI channel. Kept in the global mappings file; Send MIDI rows and the message editor
//! use it to say what a message does.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tetrad_openmidi::{Control, Device};
use tetrad_ui::{MidiMessageKind, MidiOutMessage};

/// Longest library ID kept: OpenMIDI IDs are short `brand/model` keys.
const MAX_ID: usize = 96;

/// Channel (1..=16) → library ID. An ID the library does not have is kept, so a pedal comes
/// back when a later Tetrad has it again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(in crate::device) struct Pedals(BTreeMap<u8, String>);

fn valid(channel: u8, id: &str) -> bool {
    (1..=16).contains(&channel) && !id.is_empty() && id.len() <= MAX_ID
}

impl Pedals {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Drops entries that no edit could make (from a hand-edited or damaged file).
    pub fn checked(mut self) -> Self {
        self.0.retain(|channel, id| valid(*channel, id));
        self
    }

    pub fn set(&mut self, channel: u8, id: Option<String>) -> Result<(), String> {
        match id {
            None => {
                self.0.remove(&channel);
            }
            Some(id) if valid(channel, &id) => {
                self.0.insert(channel, id);
            }
            Some(_) => return Err(format!("Channel {channel} cannot take that pedal")),
        }
        Ok(())
    }

    /// One entry per channel, channel 1 first.
    pub fn view(&self) -> [Option<String>; 16] {
        std::array::from_fn(|index| self.0.get(&(index as u8 + 1)).cloned())
    }

    /// The pedal on `message`'s channel and the library entry that says what the message
    /// does. Program changes have no entry.
    pub fn entry(
        &self,
        message: &MidiOutMessage,
    ) -> Option<(&'static Device<'static>, Control<'static>)> {
        let device = tetrad_openmidi::bundled().device(self.0.get(&message.channel)?)?;
        let cc = message.values[0]?;
        let entry = match (message.kind, message.values) {
            (MidiMessageKind::Cc, [_, Some(value), _]) => device.describe(cc, value, value),
            (MidiMessageKind::CcToggle, [_, Some(a), Some(b)]) => device.describe(cc, a, b),
            _ => None,
        }?;
        Some((device, entry))
    }

    /// What `message` does on the pedal of its channel: "Timeline: Pattern".
    pub fn describe(&self, message: &MidiOutMessage) -> Option<String> {
        let (device, entry) = self.entry(message)?;
        Some(format!("{}: {}", device.model, entry.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(channel: u8, cc: u8, value: u8) -> MidiOutMessage {
        MidiOutMessage {
            kind: MidiMessageKind::Cc,
            channel,
            values: [Some(cc), Some(value), None],
        }
    }

    /// A bad file entry is dropped; only channels 1–16 take a pedal; unknown IDs are kept.
    #[test]
    fn channels_and_ids_are_checked() {
        let stored: Pedals =
            serde_json::from_str(r#"{"0":"x/y","3":"chasebliss/ayahuasca","9":"gone/pedal"}"#)
                .unwrap();
        let mut pedals = stored.checked();
        let view = pedals.view();
        assert_eq!(view[0], None);
        assert_eq!(view[2].as_deref(), Some("chasebliss/ayahuasca"));
        assert_eq!(view[8].as_deref(), Some("gone/pedal"));
        assert!(pedals.set(17, Some("a/b".into())).is_err());
        pedals.set(9, None).unwrap();
        assert_eq!(pedals.view()[8], None);
    }

    /// The pedal on a message's channel names it; another channel or a PC says nothing.
    #[test]
    fn messages_are_described_by_their_channel_pedal() {
        let mut pedals = Pedals::default();
        pedals.set(3, Some("chasebliss/ayahuasca".into())).unwrap();
        assert_eq!(
            pedals.describe(&cc(3, 21, 3)).as_deref(),
            Some("Ayahuasca: 1/4")
        );
        assert_eq!(pedals.describe(&cc(4, 21, 3)), None);
        // No entry holds CC 21 = 127, so no name, not the CC's first entry.
        assert_eq!(pedals.describe(&cc(3, 21, 127)), None);
        // A toggle is named only by an entry that holds both of its values.
        let toggle = |a, b| MidiOutMessage {
            kind: MidiMessageKind::CcToggle,
            channel: 3,
            values: [Some(21), Some(a), Some(b)],
        };
        assert_eq!(
            pedals.describe(&toggle(3, 3)).as_deref(),
            Some("Ayahuasca: 1/4")
        );
        assert_eq!(pedals.describe(&toggle(3, 4)), None);
        let pc = MidiOutMessage {
            kind: MidiMessageKind::Pc,
            channel: 3,
            values: [None, None, Some(1)],
        };
        assert_eq!(pedals.describe(&pc), None);
    }
}
