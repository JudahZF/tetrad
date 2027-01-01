// MIDI Mapper: sends MIDI on one reserved channel to Mappings as triggers.
//
// It declares one trigger, `midi`. Each message fires one source of it:
// - CC n: `cc:n`, continuous, value / 127.
// - note-on k with velocity > 0: `note:k`, a press with velocity / 127.
// - note-off k (or note-on with velocity 0): `note:k`, the release of that press.
// - program change p: `pc:p`, a press with value 1.
// Mappings decide what each source does.

import { defineExtension, setting, type Firing, type MidiMessage } from "@tetrad/extensions";

export default defineExtension({
  id: "tetrad.midi-mapper",
  name: "MIDI Mapper",
  version: "0.4.0",
  description:
    "Sends MIDI CCs, notes and program changes on one channel to Mappings as triggers. Choose what each one does on the Mappings page.",
  permissions: ["midi.receive"],
  settings: { channel: setting.midiChannel("MIDI channel", 2) },
  triggers: { midi: { label: "Ch {channel}" } },
  setup({ settings, midi }) {
    midi.reserveChannel(settings.channel);
  },
  on: {
    ready({ settings, ui }) {
      return ui.status(`Channel ${settings.channel} · sends triggers to Mappings`);
    },
    midiMessage({ event, triggers }) {
      return triggers.midi.fire(toFiring(event));
    },
  },
});

function toFiring(message: MidiMessage): Firing {
  switch (message.kind) {
    case "cc": {
      const { controller, value } = message;
      return { source: `cc:${controller}`, label: `CC ${controller}`, value: value / 127, continuous: true };
    }
    case "noteOn":
    case "noteOff": {
      // Velocity 0 is a note-off by MIDI convention.
      const { key, velocity } = message;
      const pressed = message.kind === "noteOn" && velocity > 0;
      return { source: `note:${key}`, label: `Note ${key}`, value: velocity / 127, continuous: false, pressed };
    }
    case "pc": {
      const { program } = message;
      return { source: `pc:${program}`, label: `PC ${program + 1}`, value: 1, continuous: false };
    }
  }
}
