// Fixture: a control macro with no MIDI. It proves the platform has no MIDI coupling.

import { defineExtension } from "@tetrad/extensions";

export default defineExtension({
  id: "tetrad.control-macro",
  name: "Control Macro",
  version: "0.2.0",
  description: "Test fixture without MIDI: one command sets the first parameter of the first block to 50%.",
  permissions: ["controls.read", "controls.edit"],
  commands: {
    "set-first": {
      label: "Set first block to 50%",
      async run({ controls, ui }) {
        const [parameter] = await controls.parameters({ limit: 1 });
        if (parameter === undefined) {
          await ui.status("No block with parameters in this preset");
          return;
        }
        await parameter.setNormalized(0.5);
        await ui.status(`${parameter.block}: ${parameter.name} set to 50%`);
      },
    },
  },
});
