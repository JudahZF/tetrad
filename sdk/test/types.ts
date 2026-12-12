// Type tests: `npm test` in sdk/ passes only when every `@ts-expect-error` below is an error.
// Each one is a mistake the SDK must refuse at compile time.

import { defineExtension, setting, target } from "@tetrad/extensions";

defineExtension({
  id: "test.negative",
  name: "Refused",
  version: "1.0.0",
  permissions: ["midi.send"],
  settings: { amount: setting.percent("Level", 35) },
  targets: { mix: target.parameter("Mix") },
  triggers: { pedal: { label: "Pedal" } },
  commands: {
    test: {
      label: "Test",
      async run(ctx) {
        // @ts-expect-error a target can be unassigned
        await ctx.targets.mix.setNormalized(0);
        // @ts-expect-error not declared
        await ctx.targets.output?.setNormalized(0);
        // @ts-expect-error a parameter target has no bypass
        await ctx.targets.mix?.setBypassed(true);
        // @ts-expect-error controls need controls.read
        await ctx.controls.parameters({ limit: 1 });
        // @ts-expect-error not declared
        ctx.settings.level;
        // @ts-expect-error settings are read-only
        ctx.settings.amount = 1;
        // @ts-expect-error not declared
        await ctx.triggers.nope.fire({ source: "x", label: "X", value: 1, continuous: false });
        // @ts-expect-error storage needs the storage permission
        await ctx.storage.get("key");
        await ctx.midi.send({ kind: "pc", channel: 1, program: 5 });
        await ctx.triggers.pedal.fire({ source: "cc:11", label: "CC 11", value: 1, continuous: true });
      },
    },
  },
  on: {
    // @ts-expect-error sceneChanged needs scenes.read
    sceneChanged() {},
  },
  // @ts-expect-error remote needs the remote permission
  remote: { title: "Tab", request: () => null },
  // @ts-expect-error setup needs midi.receive
  setup() {},
});

// @ts-expect-error channels are 1..16
setting.midiChannel("Channel", 17);
// @ts-expect-error scenes are A..H
setting.scene("Scene", "I");
// @ts-expect-error the initial value is one of the options
setting.choice("Mode", "c", [{ value: "a", label: "A" }]);

defineExtension({
  id: "test.read",
  name: "Read only",
  version: "1.0.0",
  permissions: ["controls.read", "scenes.read"],
  on: {
    async ready({ controls, scenes }) {
      const [parameter] = await controls.parameters({ limit: 1 });
      // @ts-expect-error read-only parameter
      await parameter?.setNormalized(1);
      // @ts-expect-error read-only scene
      await (await scenes.current()).rename("Solo");
      // @ts-expect-error selecting needs scenes.select
      await scenes.select("A");
    },
  },
});

defineExtension({
  id: "test.edit",
  name: "Edit",
  version: "1.0.0",
  permissions: ["controls.read", "controls.edit", "scenes.read", "scenes.edit", "scenes.select", "midi.receive"],
  settings: { channel: setting.midiChannel("Channel", 2), scene: setting.scene("Scene", "D") },
  triggers: { midi: { label: "Ch {channel}" } },
  setup({ settings, midi }) {
    midi.reserveChannel(settings.channel);
  },
  on: {
    async ready({ controls, scenes, settings }) {
      const [parameter] = await controls.parameters({ limit: 1 });
      await parameter?.setNormalized(1);
      const [block] = await controls.blocks({ limit: 1 });
      await block?.toggleBypass();
      await (await scenes.current()).rename("Solo");
      await scenes.select(settings.scene);
    },
    async midiMessage({ event, triggers }) {
      if (event.kind === "cc") {
        await triggers.midi.fire({ source: `cc:${event.controller}`, label: "CC", value: event.value / 127, continuous: true });
      }
    },
  },
});

defineExtension({
  id: "test.blocks",
  name: "Blocks",
  version: "1.0.0",
  permissions: ["blocks"],
  blocks: {
    gain: {
      name: "Trim",
      category: "utility",
      asset: { label: "Gain value", extensions: [".txt"] },
      build({ asset, builder }) {
        return builder.finish(builder.mul(builder.input(), builder.constant(Number(asset.text))));
      },
    },
    // @ts-expect-error a block in a definition is built from an asset
    fixed: { name: "Fixed", category: "utility" },
  },
});
