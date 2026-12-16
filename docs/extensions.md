# Extensions

Extensions add programs and DSP blocks to Tetrad. You install them on the unit from a
repository on GitHub. Most extensions are written in TypeScript and run in their own process,
so a slow or broken extension cannot stop your sound or the touch UI. A program extension,
such as DOOM, runs a native program as its own user: it can read the unit's files but not
change Tetrad or the settings ([Ship a program](#ship-a-program)). A DSP block is a graph that
Tetrad itself compiles for the DSP: a package never brings DSP machine code.

Tetrad runs extensions of extension API 10 (SDK v2) only. An extension of an older API shows
**Update required** until its repository publishes an API 10 release ([Update
required](#update-required)).

- **Custom Footswitch** adds commands for pages 1 to 4. A command works only when
  [Custom mode](footswitch-modes.md) is active and the page is on for this preset.
- **MIDI Mapper** reserves a second MIDI channel and offers it as a trigger on the
  [Mappings](mappings.md) page.
- **Neural Amp Modeler A1** plays Neural Amp Modeler (NAM) LSTM and WaveNet models, including
  the NAM trainer's nano, feather and lite sizes, as amp blocks.
- **Neural Amp Modeler A2** plays NAM A2 models (A2-Lite) as amp blocks.
- **Sweep Synth** adds two synth blocks, one for guitar and one for bass, with a filter that
  sweeps on each note.
- **DOOM** plays the shareware episode of DOOM on the screen. The footswitches are the
  controls. See [DOOM](#doom).

- [Use extensions](#use-extensions)
- [DSP blocks](#dsp-blocks)
- [Write an extension](#write-an-extension)
- [Write a DSP block](#write-a-dsp-block)
- [Publish a repository](#publish-a-repository)
- [Rules](#rules)

## Use extensions

Open **Settings → Tetrad → Extensions**.

### Install

1. Tap **REFRESH**. Tetrad reads the catalog of every trusted repository.
2. Under **Available**, tap an extension, then **INSTALL**.
3. If the extension asks for access, Tetrad shows **Review permissions** ([Review
   access](#review-access)).

Keep each extension on from one repository only. Two installations that are on add the same
blocks and themes twice, and both run their code. Tetrad warns: an Available row says **Also
installed from** the other repository, and while both are on, each Installed row says **Also on
from** the other one. Turn one off, or remove it.

Installed extensions start at every boot. They do not need the network after they are
installed.

### Repositories

The default repository is [JudahZF/tetrad-extensions](https://github.com/JudahZF/tetrad-extensions).
Its signing key is built into Tetrad (fingerprint `c702 baa2 2830 5c13 b3e6 e9a1 bda9 277a`).

To add another repository, tap **REPOSITORIES → ADD REPOSITORY** and type its `owner/repo`.
Tetrad shows the fingerprint of the repository's signing key and asks you to trust it. Trust
only repositories that you know: an extension runs code on your unit. After you trust a key,
Tetrad installs only packages that this key signed, and it refuses a catalog if the key
changes. Tetrad also refuses a repository whose key a Tetrad release has revoked (see
[Rules](#rules)).

### Review access

A first install that requests permissions, targets or a program needs approval. An update
needs approval if it adds access or changes a target or program declaration. **Review
permissions** shows the extension name, version, repository and requested access.

- **ALLOW** installs this exact package.
- **DECLINE** installs nothing. The installed version, if any, stays as it was.

You review on the unit only. The Remote page shows what waits for review, and it does nothing
else until you review on the unit. If the repository, its catalog or the installed extension
changed while the review was open, Tetrad installs nothing, and you review again.

### Update required

Tetrad runs API 10 extensions only. An installed extension of an older API stays on the unit,
but it does not run. Its row says **Update**, and its page says **Update required**. Its
settings and stored data stay.

- When its repository has an API 10 release, update it. **UPDATE ALL** updates every
  extension that has an update.
- When there is no API 10 release, the page says **No compatible release. Refresh the
  repositories.** Tap **REFRESH** later, or remove the extension.

After the update, the extension is on again if it was on before. A restart restores pending
reviews from verified packages. Retry any downloads that did not finish.

Before you update Tetrad, [back up the library and the Tetrad folder](backup.md) separately.
Check for compatible versions of the extensions you use. A missing DSP block can play its
stock placeholder. A disabled or incompatible MIDI Mapper leaves its channel available to the native MIDI
map. Check the channel, the assets and the sound of each preset before a show. Keep the
previous host and its matching data together if you need to restore them.

### Controls for a preset

Some extensions control blocks that you choose. On the extension's page, **Controls in this
preset** lists them. Each one controls a parameter or the bypass of a block.

1. Tap a control. Tetrad lists the blocks of the loaded preset that fit it.
2. Tap a block. For a parameter, tap the parameter too.
3. **CLEAR** removes the choice.

Save a new preset before you assign a target. Save again to keep the choice. Preset field
7004 holds the binding. A separate local approval applies to this preset path, extension,
signing key, target, block position, model and control. Moving the block or copying the
preset to another path can require a fresh choice. Importing a preset cannot grant access.

### Settings, commands and faults

Tap an installed extension to see its page:

- **Enabled** starts or stops it. Disabling an extension frees its MIDI channel.
- **Settings** come from the extension (for example MIDI Mapper's channel). A change restarts
  the extension. While the extension is on, its settings are also in the Settings menu: open
  the **Tetrad** group and tap the row with the extension's name.
- **Commands** are buttons that the extension adds.
- **Permissions** lists the access that you allowed.
- **Controls in this preset** are the blocks that the extension controls ([Controls for a
  preset](#controls-for-a-preset)).
- **Status** and **Log** show what the extension reports.
- **Faulted** means that Tetrad stopped the extension. The page shows the reason; tap **RETRY**
  to start it again. Common reasons: the extension used too much memory or CPU time, or it
  asked for a MIDI channel that the QC itself uses.
- **REMOVE** deletes the extension. Its settings and stored data stay, so a new install keeps them.

### MIDI Mapper

MIDI Mapper takes one MIDI channel (default channel 2). Messages on that channel go only to
MIDI Mapper, not to the QC's own MIDI map. It sends each CC, note and program change to
Mappings as a trigger, for example "MIDI Mapper · Ch 3 / CC 21". Choose what each one does on
the Mappings page. From version 0.3.0 a note-off releases its note, so a Momentary mapping on a
note holds its value while the key is down.

Choose a channel that is not the QC's own MIDI channel (Settings → Device → MIDI). If they are
the same, the extension faults with that reason. The QC always gets its own channel.
If an enabled runner crashes after startup, Tetrad drops messages on its reserved channels
until you retry or disable it. This prevents an unexpected preset or scene change.

### Sweep Synth

Sweep Synth and Bass Sweep Synth are in the Synth list. Each makes four voices from the note
you play: SUB OCTAVE (one octave down), GUITAR or BASS (the dry signal), OCTAVE (one octave up)
and SQUARE WAVE. Each note louder than TRIGGER restarts the filter: it moves from START FREQ to
STOP FREQ, as fast as RATE sets. RESONANCE gives the filter a peak, and ATTACK DELAY fades each
note in. The blocks play one note at a time, so play single notes and put them early in the
chain, before drive and modulation. They are mono: a stereo signal into them comes out with
its left channel on both sides.

DSP Examples 0.2.0 had a stereo copy of the guitar block, "qcdsp Micro Synth". DSP Examples
0.3.0 does not have it. After you update, a preset that uses it plays the stock Gain block
(0 dB) in that slot. Put Sweep Synth in the slot, set its controls again and save the preset.

### DOOM

DOOM is a [program](#ship-a-program): the original qcDOOM binary by Thomas Van Iseghem, with the
shareware WAD. Its Available row says **Runs a program that can read the unit's files**. The
program is not confined as tightly as the TypeScript extensions are, so install it only from a
repository that you trust.

1. Install **DOOM** from the default repository and open its page. Tetrad asks you to allow
   the program first ([Review access](#review-access)).
2. Tap **Play DOOM**. DOOM takes the screen and the footswitches. Tetrad keeps the sound, MIDI,
   the volume knob and the expression pedals.
3. To quit, hold the screen for 2 seconds (or push the power button). Tetrad comes back.

| Switch | Action | Switch | Action |
| --- | --- | --- | --- |
| A | Turn left | E | Strafe left |
| B | Forward | F | Back |
| C | Turn right | G | Strafe right |
| D | Fire | H | Use |
| TEMPO | Menu | DOWN | Enter |

In the menu, A, B, C and F move and DOWN chooses. Saved games are in `.qcdoom.tar/` in
`/media/p4/tetrad/program-data/tetrad.doom/`.

### Limits

Each extension runs in a separate low-priority process with a 128 MiB address-space limit, a
32 MiB JavaScript heap, 50 ms of CPU time for each piece of work, 1 s for an event handler and
3 s to start. When it builds a DSP block from a file, the limits are 2 s of CPU time and 5 s.
Tetrad stops an extension that goes past a limit. A [program](#ship-a-program) has none of
these limits. It runs at nice 10.

Runner protocol 2 uses a 4 MiB frame limit. Ordinary calls fit in 64 KiB. Storage writes and
DSP graphs have separate budgets. A runner can have 32 calls in flight. The host holds up
to 256 waiting events or 512 KiB per session. Adjacent continuous samples can replace one
another. Switch and note edges stay in order. An overflow stops the session and releases
its active notes.

## DSP blocks

> [!WARNING]
> DSP blocks are experimental. On the test unit, the output of the example and NAM blocks is
> within 2e-6 of their host references, but each new block is new code on the DSP. Try it at a
> low volume.

A package can bring DSP blocks. When the extension is installed and **Enabled**, Tetrad
compiles its blocks for the DSP, and each block shows in the block list of its category, like a
stock model. The **Extensions** row at the end of the block list also shows all blocks from
extensions, with the category of each. You edit a block with the knobs and the screen, and you
can use it in scenes, stomps and [Mappings](mappings.md).

- The extension's page lists its **DSP blocks**, with the CPU that each one uses on a DSP core,
  or the reason that a block is not ready.
- **Presets.** When Tetrad saves a preset, a DSP block becomes a stock block in its slot (the
  package chooses which; the default is the stock Gain block at 0 dB). Tetrad also writes a
  record of the DSP block into the preset. Stock CorOS loads the preset and plays the stock
  block. Tetrad loads the preset and plays the DSP block again.
- **Missing blocks.** If a preset uses a DSP block that is not installed (or its extension is
  off), the stock block plays. When the preset loads, a message names the slot and what to
  do, for example "Row 1 slot 3 plays the stock block: turn on DSP Examples in Extensions".
  The Notices page lists each slot and block. Install or enable the extension: the DSP block
  comes back at once. If you replace or remove the stock block in that slot first, the record
  goes at the next save. A block of an extension that is on but not ready gets no message: the
  extension's page shows why.
- **CPU.** A DSP block uses DSP CPU like any other block. If a preset does not fit, Tetrad tells
  you, as for stock blocks. The CPU figures are estimates until they are measured on a unit.
- Cortex Control gets the stock block when it reads the whole preset. A block edit on the
  unit while Cortex Control is connected can show there as an unknown block.

### Neural Amp Modeler

Two extensions play [NAM](https://www.neuralampmodeler.com/) models. Both are `.nam` files, so
look at the model's page (for example on TONE3000) to see which one you have:

| Extension | Plays | Asset folder | Blocks |
| --- | --- | --- | --- |
| **Neural Amp Modeler A1** | LSTM and WaveNet models, up to the NAM trainer's **lite** size | `/media/p4/tetrad/assets/tetrad.nam/` | **NAM A1 …** |
| **Neural Amp Modeler A2** | A2 models (NAM's default since June 2026) | `/media/p4/tetrad/assets/tetrad.nam-a2/` | **NAM A2 …** |

An A2 file holds two sizes of the same model: A2-Full and A2-Lite. Neural Amp Modeler A2 plays
A2-Lite. A2-Full needs more DSP memory and CPU than one core has. A file in the wrong folder
does not load, and the extension's page says which extension plays it.

1. Install the extension from the default repository: on a Tetrad build with DSP blocks, open
   Settings → Tetrad → Extensions, push **REFRESH** and install it.
2. Copy your `.nam` files to the extension's asset folder on the unit. The easy way is the
   [Remote page](remote.md#extension-files): drop the files on it. Or copy them yourself, for example with
   `scp "Plexi.nam" qc:/media/p4/tetrad/assets/tetrad.nam-a2/`. Tetrad makes the folder at
   the first start. A file name can have letters, digits, spaces, `.`, `_` and `-`.
3. Turn the extension off and on (or restart Tetrad). Each file becomes a block, such as
   **NAM A2 Plexi**, in the **Guitar Amplifier** list.

Each block has the controls of the [Neural Amp Modeler plugin](https://github.com/sdatkinson/NeuralAmpModelerPlugin):

| Control | What it does |
| --- | --- |
| **Input** | A gain from 0 to 10 (1 is unchanged; the plugin's -20 to +20 dB is 0.1 to 10). |
| **Bass**, **Mid**, **Treble** | The plugin's tone stack, 0 to 10 with 5 flat: a low shelf at 150 Hz (4 dB per step), a peak at 425 Hz (3 dB per step; a cut is wider) and a high shelf at 1800 Hz (2 dB per step). |
| **Output** | -40 to +40 dB. |

The block plays the smallest size of an A2 file, A2-Lite: A2-Full needs more DSP memory and CPU
than one core has. The plugin's noise gate, loudness normalisation, calibration modes and EQ
switch, and its cab IR, are not in the block. The A1 extension has the same knobs.
NAM A1 0.5.0 and NAM A2 0.2.0 changed the knobs: in a preset saved with an older version, set
the knobs of each NAM block again.

The model runs in mono: both channels get its output. The page of the extension says why a file did not load.
Models must be for 48 kHz. Each block runs on one DSP core, so a model must fit in one core's
CPU and memory. On the test unit:

| Model | CPU of one core | DSP memory |
| --- | --- | --- |
| LSTM, 2 layers of 6 | about 60% | small |
| WaveNet nano | below 25% | 57 KB |
| WaveNet feather | about 48% | 115 KB |
| WaveNet lite | about 75% | 129 KB |
| A2-Lite | about 20% (estimate) | 92 KB |

Lite needs most of a core: put it in a row whose core is otherwise light, or the preset does not
fit (as with a heavy stock amp). The trainer's **standard** size needs more DSP memory than one
core has, so Tetrad refuses it; its page says so. Gated WaveNets (not made by the trainer) play
only when they are small.

## Write an extension

Tetrad runs extensions made with SDK v2 only: the npm package `@tetrad/extensions` 2.0.0, which
makes packages of extension API 10. An extension of an older API does not run (see
[Move to SDK v2](#move-to-sdk-v2)).

Requirements: Node.js with npm (not for a data project), and the `tetrad-ext` command
(`cargo install --locked --path crates/tetrad-extension-cli`, or `cargo run --locked -p tetrad-extension-cli
--bin tetrad-ext -- …`).

A project is one of two kinds:

| Project | Files | For |
| --- | --- | --- |
| **TypeScript** | `src/index.ts`, no `tetrad-extension.json` | Code: permissions, settings, targets, triggers, commands, events, generated blocks |
| **Data** | `tetrad-extension.json`, no `src/` | Themes, model names, static DSP blocks and programs |

A project with both `src/index.ts` and `tetrad-extension.json` is an error.

```sh
tetrad-ext sdk --out ./local-sdk
tetrad-ext init --sdk ./local-sdk --name "My Extension" --id my.extension my-extension
cd my-extension && npm install
tetrad-ext build .               # tsc, esbuild, then dist/tetrad-extension.json
tetrad-ext package --out ../packages/my.extension-0.1.0.tetradext .
```

`tetrad-ext build` type-checks with `tsc`, bundles `src/index.ts` with esbuild into
`dist/index.mjs`, and writes the manifest `dist/tetrad-extension.json` from the definition.
Packaging checks both outputs against the source and its imports. Rebuild after any change.
The local SDK includes the helpers, declarations, wire types and manifest schema. Without
`--sdk`, the scaffold requests `@tetrad/extensions` from npm. Use the local copy until
2.0.0 is published.

### The definition

`src/index.ts` exports `defineExtension({ ... })` as its default export:

```ts
import { defineExtension, setting, target } from "@tetrad/extensions";

export default defineExtension({
  id: "my.extension",
  name: "My Extension",
  version: "0.1.0",
  description: "What it does, in one sentence.",
  permissions: ["midi.receive", "storage"],
  settings: {
    channel: setting.midiChannel("MIDI channel", 2),
  },
  targets: {
    tone: target.parameter("Tone"),
  },
  triggers: {
    midi: { label: "MIDI" },
  },
  setup({ settings, midi }) {
    midi.reserveChannel(settings.channel);
  },
  on: {
    async midiMessage({ event, triggers, targets }) {
      if (event.kind !== "cc") return;
      await triggers.midi.fire({
        source: `cc:${event.controller}`,
        label: `CC ${event.controller}`,
        value: event.value / 127,
        continuous: true,
      });
      await targets.tone?.setNormalized(event.value / 127);
    },
  },
  commands: {
    reset: {
      label: "Reset",
      async run({ storage, ui }) {
        await storage.delete("count");
        await ui.status("Reset");
      },
    },
  },
});
```

`tetrad-ext build` reads the definition as text. It never runs your code. So the metadata must be
literals in the `defineExtension` call: strings, numbers, booleans, arrays and objects of them,
and `setting.*` and `target.*` calls with literal arguments. Handlers (`run`, `request`,
`build`, `setup` and `on`) are skipped. Anything else stops the build, with the key path.

| Field | Rules |
| --- | --- |
| `id` | Two or more dot-separated parts of `[a-z0-9-]`, at most 64 characters |
| `name` | 1 to 48 characters |
| `version` | A semantic version, such as `1.2.0` |
| `description` | At most 280 characters |
| `settings` | At most 16. A key has 1 to 32 characters of `[A-Za-z0-9_]` and starts with a letter |
| `targets` | At most 16. Labels have 1 to 32 characters |
| `triggers` | At most 8. Labels have 1 to 48 characters. Mappings shows "<name> · <label>" |
| `commands` | At most 16 buttons. IDs have 1 to 32 characters of `[a-z0-9-]` |

Setting kinds:

| Helper | The handler gets |
| --- | --- |
| `setting.percent(label, initial)` | A whole number 0 to 100 |
| `setting.number(label, initial, { min, max })` | A whole number `min` to `max` |
| `setting.toggle(label, initial)` | `true` or `false` |
| `setting.choice(label, initial, options)` | The `value` of an option (at most 32) |
| `setting.scene(label, initial)` | `"A"` to `"H"` |
| `setting.midiChannel(label, initial)` | 1 to 16 |

The settings show on the extension's page and, while the extension is on, in Settings → Tetrad
under the extension's `name`. A change restarts the extension.

`setup` runs once before `ready`, with the settings. It cannot call the host. It is the only
place to reserve a MIDI channel, and it needs `midi.receive`.

`midi.send` uses the unit's MIDI outputs. The DSP port accepts CC and program changes.
Notes need a DIN or Bluetooth MIDI output. The call fails if no output supports the message.

### Permissions

An extension lists what it uses in `permissions`. The user allows them on the unit before the
extension is installed ([Review access](#review-access)). The host refuses each call that needs
a permission the extension does not have, and the types refuse it at build time. Permissions do
not include each other: to rename the scene that you read, list `scenes.read` and `scenes.edit`.

| Permission | Manifest | Adds |
| --- | --- | --- |
| `midi.receive` | `midiReceive` | `setup` and `on.midiMessage` |
| `midi.send` | `midiSend` | `midi.send(message)` |
| `controls.read` | `controlsRead` | `controls.parameters({ limit })`, `controls.blocks({ limit })`, `on.controlChanged` |
| `controls.edit` | `controlsEdit` | `setNormalized` on parameters, and `setBypassed` and `toggleBypass` on blocks, that `controls.*` returns |
| `storage` | `storage` | `storage.get`, `set`, `delete` |
| `scenes.read` | `scenesRead` | `scenes.current()`, `scenes.list()`, `on.sceneChanged` |
| `scenes.select` | `scenesSelect` | `scenes.select(scene)` |
| `scenes.edit` | `scenesEdit` | `rename(name)` and `setColor(color)` on the scenes that `scenes.*` returns |
| `presets.read` | `presetsRead` | `presets.current()` |
| `presets.load` | `presetsLoad` | `presets.load({ setlist, index })`, `presets.step(1 \| -1)` |
| `presets.save` | `presetsSave` | `presets.save({ revision })` saves the current user preset |
| `performance.read` | `performanceRead` | `tempo`, `tuner`, `looper` and `performance` `.current()`, `performance.status()`, `on.tempoChanged`, `on.modeChanged` |
| `performance.write` | `performanceWrite` | `tempo.set`, `tempo.tap`, `metronome.setEnabled`, `tuner.open`, `tuner.close`, `looper.press`, `performance.setMode`, `setPage`, `setGigView`, `setLed` |
| `grid.read` | `gridRead` | `grid.current()` |
| `grid.edit` | `gridEdit` | `grid.add`, `replace`, `remove`, `move`, `swap`, `copy`, `split`, `mix`, `input`, `output` |
| `library.read` | `libraryRead` | `library.setlists`, `presets`, `captures`, `irs` (pages) |
| `library.edit` | `libraryEdit` | `library.renamePreset`, `library.copyPreset` |
| `meters.read` | `metersRead` | `meters.current()`, `on.meters` |
| `mappings.read` | `mappingsRead` | `mappings.list()`, `custom.page({ page })` |
| `mappings.edit` | `mappingsEdit` | `mappings.assignScene`, `custom.assignScene` ([scenes](#select-scenes-from-mappings)) |
| `inputs.read` | `inputsRead` | `on.footswitch`, `on.knob`, `on.expression` |
| `blocks` | `blocks` | `blocks` in the definition |
| `remote` | `remote` | `remote` in the definition ([Remote tab](#add-a-tab-to-the-remote-page)) |
| `usb` | `usb` | `usb` in the definition ([usb.md](usb.md#custom-features-extensions-over-usb)) |
| `ble` | `ble` | `ble` in the definition, and `ble.notify(value)` ([the Tetrad app](#answer-the-tetrad-app)) |

You do not list triggers: the build adds the `triggers` capability when `triggers` is not empty.

Every handler also gets `settings`, `targets`, `triggers`, `ui.status(text)`,
`ui.setStatus(lines)`, `ui.notice(text)` and `log`, `warn` and `error`. The full API, with
comments, is in `index.d.ts` of the SDK package.

- `ui.page(widgets)` replaces the extension controls on the unit. Send up to 16 labels,
  buttons or percentage sliders, at most 20 times per second. Each button or slider needs
  a distinct ID.
- `ui.confirm(message)` returns a request token. The user answers on the unit. Match that
  token in `on.confirmed` before you act. A pending question closes on a scene or preset
  change. A confirmation never adds a permission.
- `scenes.values(block)` needs both read permissions for scenes and controls. It returns
  values in A–H order. With both edit permissions, use `scenes.setParameterMode` or
  `scenes.setBypassMode` to turn scene mode on or off. Include the block site, model,
  revision and `enabled`. A parameter also needs its index.
- `performance.setLed({ slot: 0, color: [0, 80, 0] })` hints at a colour for an empty
  Custom switch on Quad Cortex. Use slots 0–7 and RGB bytes, or `null` to clear. Native
  lights take priority. A scene change, preset change or runner stop clears the hints.
- A preset load, step or library edit refuses unsaved changes. Save works on an existing
  user preset. Library pages default to 20 items and accept 1–64. Captures and IRs come
  from the user collections. Restart a query if its cursor is stale.
- Grid copy uses the native paste operation with the current scene values. Edits use
  the device's normal model, licence and DSP checks.

### Handlers and events

A handler gets one context object. It is valid while the handler runs. A call after the handler
settles fails with `scopeClosed`. A write after a scene or preset change fails with `staleContext`. A host
call that fails rejects with an error that has a `code` (test `code`, not `instanceof`).

| `on.` | When | `event` | Needs |
| --- | --- | --- | --- |
| `ready` | Once, after the extension starts | | |
| `widget` | The user presses a button or moves a slider | `{ id, value? }` | |
| `confirmed` | The user answers a question | `{ request, accept }` | |
| `presetLoaded` | A different preset is loaded | | |
| `sceneChanged` | The scene changed | `{ current, previous }` | `scenes.read` |
| `midiMessage` | A message on a channel from `setup` | the message | `midi.receive` |
| `controlChanged` | A native edit (touch, footswitch, Cortex Control) | `{ block, parameter, normalized }` | `controls.read` |
| `tempoChanged` | The tempo changed | the tempo | `performance.read` |
| `modeChanged` | The footswitch mode or Custom page changed | the performance state | `performance.read` |
| `meters` | New meter readings, up to 10 Hz | the meters | `meters.read` |
| `footswitch` | A footswitch press or release | `{ switch, pressed }` | `inputs.read` |
| `knob` | A knob turned | `{ knob, delta }` | `inputs.read` |
| `expression` | An expression pedal moved | `{ pedal, value }` | `inputs.read` |

Control writes from an extension do not trigger `controlChanged`. Scene, mode and tempo
subscriptions follow the resulting state. A successful edit means that the device accepted
the change to its working state. It does not mean that a preset was saved or that an audio
buffer has played. Storage writes are saved in the background.

Reads of a preset, a scene, the Grid and the mappings give a `revision`. An edit takes it back,
and fails when the preset changed since the read. Then read again.

There is no module loader: bundle everything into one file (`tetrad-ext build` does this).

### Targets

A target is a control that the user chooses for the extension on the unit, per preset
([Controls for a preset](#controls-for-a-preset)). It needs no permission, and the extension
sees only what the user chose:

```ts
targets: {
  tone: target.parameter("Tone"),   // targets.tone.setNormalized(0..1)
  boost: target.bypass("Boost"),    // targets.boost.setBypassed(true)
},
```

A target is `null` in a preset that has no control for it.

### Select scenes from mappings

With `mappings.read` and `mappings.edit`, an extension can make a control select a scene:

- `mappings.list()` gives the mappings of the loaded preset and a `revision`.
  `mappings.assignScene({ revision, id, scene })` makes mapping `id` select `scene`.
- `custom.page({ page })` gives the ten switches of a Custom page (1 to 4) of the loaded preset and a
  `revision`. `custom.assignScene({ revision, page, slot, scene })` makes a press of `slot` (0 to
  9: A–D, Down, E–H, Tap) select `scene`, in the loaded preset.

### Trigger firings

A firing with `continuous: false` is a press. To release it, fire the same `source` again with
`pressed: false` (MIDI Mapper does this on a note-off). A mapping in Momentary mode holds its
value until the release; a second press does nothing. If an extension never sends a release, the
value stays held.

### Answer the Tetrad app

With the `ble` permission an extension talks with the Tetrad app over Bluetooth
([bluetooth.md](bluetooth.md#the-tetrad-app-link)):

```ts
permissions: ["ble", "storage"],
ble: {
  async request({ message, storage }) {
    return { models: await storage.get("models") }; // the reply to the app
  },
},
// In any handler: push a value to the app, if one is connected and gave the PIN.
// const sent = await ble.notify({ tuned: true }); // false when no app listens
```

`request` has the usual limits. Its return value is the reply, and a throw replies with an
error. The app reaches it with its `extension` request.

### Add a tab to the Remote page

An extension can put its own page on the [Remote](remote.md#extension-tabs) page of the unit: a
tab with HTML that you write, and a handler that answers it.

1. Add the `remote` permission and `remote` with a title of at most 20 characters:

   ```ts
   permissions: ["remote"],
   remote: {
     title: "Notes",
     async request({ message }) {
       return { echo: message }; // any JSON; a throw replies with an error
     },
   },
   ```

2. Write the page as `remote.html` in the project folder. `tetrad-ext package` puts it in the
   package (at most 256 KiB). It is a piece of HTML with its own `<style>` and `<script>`, not a
   whole document (Remote adds the doctype and the bridge below).
3. `request` runs as every handler does: the same limits, and the same permissions (for example
   `storage`). A message is JSON of at most 64 KiB. It works while the extension runs: a
   stopped extension answers with an error.
4. In the page, `tetrad.send(message)` returns a promise with what `request` returned, or
   rejects with its error text. That is the only way out of the page: it runs in a frame without
   access to the Remote page, its PIN, its storage or the network (the frame is sandboxed and its
   content policy has `connect-src 'none'`). The page can use inline styles and scripts and
   `data:` images, nothing else.

`extensions/fixtures/remote-tab` is a complete example (a note that the unit keeps). A call that
takes longer than 5 seconds gets "The unit did not answer" on the page, and the handler's answer
is dropped. Keep the handler quick, and for slow work answer at once and let the page ask again.

### Move to SDK v2

Tetrad 0.2.0 runs extension API 10 only. On a unit, an extension of an older API shows
**Update required** and does not run until you publish an API 10 release. To move a TypeScript
extension:

1. Depend on the SDK package (`tetrad-ext sdk --out DIR` writes it), for example
   `"@tetrad/extensions": "file:./sdk"`. Delete `tetrad.d.ts` and the `paths` entry for it in
   `tsconfig.json`.
2. Delete `tetrad-extension.json`. Move its fields into `defineExtension`: capabilities become
   `permissions` (`midiReceive` is `"midi.receive"`; see [Permissions](#permissions)), and drop
   `triggers` and `api`.
3. Keep the same setting keys. The unit keeps the saved value of each key, also of a key that
   the new version no longer has.
4. Replace the old API:

   | Before (API 9 and older) | SDK v2 |
   | --- | --- |
   | `export default { activate(ctx) { … } }` | `export default defineExtension({ … })` |
   | `ctx.config` | `settings` |
   | `ctx.midi.reserveChannel(ch)` | `setup({ settings, midi }) { midi.reserveChannel(ch) }` |
   | `ctx.midi.onMessage(fn)` | `on.midiMessage({ event })` |
   | `ctx.triggers.declare({ id, label })` | `triggers: { id: { label } }` |
   | `scope.triggers.fire({ trigger: id, … })` | `triggers.id.fire({ … })` |
   | `ctx.commands.register(id, fn)` | `commands: { id: { label, run } }` |
   | `ctx.lifecycle.onRunning`, `onPresetLoaded` | `on.ready`, `on.presetLoaded` |
   | `ctx.controls.onChange` | `on.controlChanged` |
   | `ctx.controls.list`, `scope.controls.list` | `controls.blocks({ limit })` |
   | `scope.controls.set(binding, value)` | a [target](#targets), or `setNormalized` on a parameter from `controls.*` |
   | `scope.controls.setBypass`, `toggleBypass` | a bypass target, or `setBypassed`, `toggleBypass` on a block from `controls.blocks` |
   | `scope.ui.setStatus(lines)` | `ui.setStatus(lines)` or `ui.status(text)` |
   | `ctx.storage.get`, `scope.storage.*` | `storage.*` in any handler |
   | `ctx.usb.onMessage`, `ctx.remote.onMessage`, `ctx.ble.onMessage` | `usb`, `remote`, `ble`: `{ request({ message }) }` |
   | `scope.ble.notify` | `ble.notify` |
   | `ctx.blocks.provide(id, fn)`, `ctx.blocks.builder()` | `blocks: { id: { name, category, asset, build({ asset, builder }) } }` |
   | `ctx.log`, `warn`, `error` | `log`, `warn`, `error` |

   A handler cannot write a raw binding any more. It writes only the targets that the user
   chose, and the controls that `controls.*` returns with `controls.edit`.
5. Run `tetrad-ext build` and `tetrad-ext package`, and publish the package as a new, higher
   version ([Publish a repository](#publish-a-repository)).

A data project needs only `"api": 10` in `tetrad-extension.json`, and a new package and version.
Every API 10 package is format 4.

When the new version asks for access, each user allows it on the unit at the update
([Review access](#review-access)). An extension of an older API stays off until then.

### Ship themes

An extension can add up to 8 [themes](themes.md) to Settings → Appearance. List them in
`themes` in the manifest, in the same format as a theme file but without `version`:

```json
{
  "id": "my.theme-pack",
  "name": "My Themes",
  "version": "0.1.0",
  "api": 10,
  "themes": [
    { "id": "dusk", "name": "Dusk", "base": "slate",
      "colors": { "background": "#15111c", "accent": "#ff8fab" } }
  ]
}
```

A manifest with themes and no capabilities, targets, settings or commands is
**data only**:

- It needs no `src/` and no build. `tetrad-ext package` packs it without a module.
- Tetrad runs no code for it.
- It asks for no access.

An extension with code can add themes too.

`tetrad-ext package` checks the themes in the same way as the unit does. A theme that fails
(for example, a light background or text that is too hard to read) stops the package, and the
unit refuses it at install.

Themes show in Appearance while the extension is installed and enabled. The extension's page
lists them. See `extensions/fixtures/theme-pack` for a complete example.

### Ship a program

A package can bring a native program, such as a game, and start it from the extension's page.
The program runs outside the limits of the TypeScript extensions, but not as root. Tetrad
starts it as its own user and group (ID 2000), with no other groups and no new privileges
(`PR_SET_NO_NEW_PRIVS`):

- It runs in its data folder, `/media/p4/tetrad/program-data/<id>/`, which Tetrad gives to that
  user, and it can write only there and in its own `/tmp` and `/dev/shm`: two empty folders
  that only the program sees, and that go when it ends. The program also sees its data folder
  at `/mnt`, for programs made for the stock unit that keep their files there. It cannot change
  Tetrad, the stock files, the settings or the installed extensions. All programs run as the
  same user, so a program can also write the data folders of other programs.
- It can read the extension's asset folder (`/media/p4/tetrad/assets/<id>/`), with the files
  from the Remote page, but not change it. Tetrad writes there, so it stays Tetrad's.
- It can read the files that every user can read, and it can use the network. Tetrad shows
  **Runs a program that can read the unit's files** on the Available row, before the install.
- Tetrad lets it use the screen and the footswitches (below). Every other device node keeps its
  stock permissions; the touch screen node, for example, is for root only.
- When it ends, every process that it started ends too.

The unit runs Linux 4.0, which has known local privilege escalations, so this keeps honest
programs from damage, not a determined attacker. The [rules](#rules) cover the rest.

While the program runs:

- Tetrad draws nothing on the screen; the program can write `/dev/fb0` (800×480, RGB565).
- Tetrad does not act on the footswitches, the knobs and TEMPO. The program can read them from
  `/dev/zencoder/knob_stomp1` to `knob_stomp11` (evdev): each reader gets every event.
- The sound, MIDI, the volume knob and the expression pedals stay with Tetrad.
- A touch held for 2 seconds, or the power button, stops the program (SIGKILL). The program
  should not need the touch screen. When it ends, Tetrad draws the screen again.

Declare it in the manifest of a data project and put its files in `app/`, next to the manifest:

```json
{
  "api": 10,
  "app": { "label": "Play DOOM", "exec": "qcdoom", "args": ["-iwad", "{app}/doom1.wad"] }
}
```

- `label` is the button on the extension's page (at most 32 characters).
- `exec` is the file in `app/` that runs: a 32-bit ARM Linux program. A static binary is the
  safest; the unit runs Linux 4.0.
- `args` are at most 16 arguments. `{app}` in an argument becomes the folder of the program
  files. The program runs in its data folder (`/media/p4/tetrad/program-data/<id>/`), where
  it can write its saves.

`tetrad-ext package` pins each file of `app/` in the package by size and SHA-256 and
copies it next to the package as `<package name without .tetradext>.<file>`. Publish these files
as assets of the same release as the package. Tetrad downloads them at the install and refuses
a file that differs. A file can be up to 32 MiB, and all files together up to 64 MiB. A package
with only a program needs no module. The user allows a program on the unit before it installs
([Review access](#review-access)). `extensions/doom` is a complete example.

## Write a DSP block

A DSP block is a [qcdsp](../qcdsp/README.md) graph: an expression of the input sample,
parameters, constants, states and delay lines that runs once per sample. Operations: add,
subtract, multiply, divide, minimum, maximum, negate, absolute value, reciprocal, `tanh` and
sigmoid. The graph has no loops and no branches, so Tetrad knows its CPU and memory before it
loads it, and the block can only change the audio in its own slot. Tetrad compiles it on the
unit for the stock block framework of your CorOS build.

In a data project, declare each block in the manifest:

```json
"blocks": [
  { "id": "drive", "name": "Drive", "category": "guitar_overdrive", "placeholder": 3 }
]
```

`category` is one of `guitar_overdrive`, `guitar_amplifier`, `bass_amplifier`,
`bass_overdrive`, `equalizer`, `compressor`, `delay`, `modulation`, `reverb`, `wah`,
`utility`, `pitch`, `filter` and `synth`. `placeholder` is the stock model ID that presets
store for stock CorOS (default: the stock Gain block, 16005). It must be a stock grid block that
is not part of a paid plugin; for any other model Tetrad uses the stock Gain block. A package has
at most 16 blocks.

In a TypeScript project, declare blocks in `blocks` of the definition, with the `blocks`
permission. Each TypeScript block needs `build` and `asset`. The definition has
no `placeholder`, so presets store the stock Gain block.

**A static block** has its graph in `blocks/<id>.qcdsp.json`. Make it with qcdsp's
`BlockBuilder` in Rust (`block.to_json()`), or start from the example that
`tetrad-ext init --blocks` writes. A package of static blocks only needs no TypeScript.

**A generated block** (a block with `build`) is built by the extension from a file. Its `asset`
says which files, such as `{ label: "NAM model", extensions: [".nam"] }`. Tetrad reads each such
file from `/media/p4/tetrad/assets/<extension id>/` and asks the extension for its graph. Each
file becomes a block named after the block and the file. A file is UTF-8 text of 3 MiB at most,
and at most 4 MiB less 16 KiB as a JSON string (a control character takes 6 bytes there). A file
whose name matches the extensions of more than one block builds each of these blocks.
A scan accepts at most 1,024 directory entries, 64 builds and 8 MiB of asset text. Cached
graphs are checked against the installed provider and asset bytes.

```ts
permissions: ["blocks"],
blocks: {
  drive: {
    name: "Drive",
    category: "guitar_overdrive",
    asset: { label: "Drive file", extensions: [".txt"] },
    build({ asset, builder: dsp }) {
      const gain = dsp.parameter("Gain", 1, 40, 8);
      const out = dsp.tanh(dsp.mul(dsp.input(), gain));
      return dsp.finish(out);
    },
  },
},
```

The builder has the operations above, plus `state(initial)`, `delay(samples)`,
`updateState`, `updateDelay` and `mono()` (compute one channel and copy it: half the CPU).
Tetrad validates every graph and replaces its name and category from the manifest. `build` has
5 s in all and 2 s of CPU time for each piece of synchronous work. A throw shows as a failed
build.

For convolutional models, `dsp.network()` starts a **network** (qcdsp IR 3): vector operations
on channel buffers that run before the graph, over a whole 32-sample call on the DSP. `input()`
is the block input; `buffer(channels)`, `gain(buffer, parameter)`, `conv(input, output, {kernel,
dilation, weights, bias, accumulate})` (a causal dilated convolution; kernel 1 is a dense layer),
`activation(buffer, "tanh" | "hardtanh" | "relu" | { leakyRelu: slope })` (a leaky ReLU,
`max(x, slope · x)`, slope 0 to 1), `add` and `copy` build it, and
`output(buffer)` returns its output as a signal for the graph. A block with a network is mono.
The DSP code computes two output channels per instruction (SIMD); Neural Amp Modeler's WaveNets
use it (`extensions/nam/src/wavenet.ts`, which Neural Amp Modeler A2 shares).

Limits of one block: 65 536 nodes (24 576 after `tanh` and the other approximations expand),
256 parameters, and 4096 states and delay lines. Up to 32 KB of state and delay memory lives in
the block itself; a block that needs more gets it from a DSP core heap when it starts: the fast
DM heap (about 150 KB per core, shared with the other blocks on that core) when the block fits
it, else the SD heap (16 MiB of DDR per core). Each load or store in the SD heap costs about 40
cycles, and the CPU estimate includes it, so the SD heap suits long delay lines with few taps.
The preset fit refuses a layout whose heaps or CPU do not fit, as for stock blocks; that check is
the only guard, because the DSP kernel does not refuse a request larger than its heap.
`tetrad-ext check <package>` shows each block's state size and CPU estimate. `tetrad-ext preview
--package <file> --block <id> --input in.wav --output out.wav --set Gain=12` runs a static
block on your computer.

### Try it on a unit

`tetrad-ext stage --repo-dir <repository> --source <owner/repo> --store <dir>/extensions`
builds an on-device store through the same verified install path the unit uses. Copy
`<dir>/extensions` to `/media/p4/tetrad/extensions` on the unit and restart Tetrad.

With `--offline`, `stage` does not install. It writes the signed catalog to `catalogs/` and each
verified package to `pending/`, and it does not change the trusted repositories or the installed
extensions. Copy these two folders into `/media/p4/tetrad/extensions` on a unit that already
trusts the repository. The unit then asks you to review each package, as for an install from
the network.

### Ship model names

An extension can give catalog models the names that you want to see, such as the name of the
real amp or pedal. List them in `modelNames` in a data project: the model ID, then the name.

```json
{
  "id": "my.model-names",
  "name": "My Model Names",
  "version": "0.1.0",
  "api": 10,
  "modelNames": { "1001": "My Amp", "6001": "My Delay" }
}
```

- A name has 1 to 32 characters. A package can name up to 1024 models, and all its names
  together can use up to 16 KiB (UTF-8).
- A manifest with only model names (and themes) is data only, as a theme pack is: Tetrad runs
  no code for it and it asks for no access.
- While the extension is installed and enabled, the Grid, the block list, Mappings and the
  Custom mode show these names. Search in the block list finds a model by either name.
- Presets, Cortex Control, the support file and the extension API keep the stock names. So a
  preset that you save shows the stock names on stock CorOS, and nothing breaks when you turn
  the extension off.
- When two enabled extensions name the same model, the name from one of them shows. Keep one
  names extension on at a time.

See `extensions/fixtures/model-names` for a complete example.

## Publish a repository

A repository is a GitHub repository with three files at the root of the default branch and the
packages as release assets:

| File | What it is |
| --- | --- |
| `tetrad-extensions.json` | The catalog: each package with its release tag, asset name, size and SHA-256. |
| `tetrad-extensions.sig` | The Ed25519 signature of the exact catalog bytes (base64). |
| `tetrad-extensions.pub` | The public key (base64). Units show its fingerprint when a user adds the repository. |
| Release `<tag>` assets | The `.tetradext` packages. |

```sh
tetrad-ext keygen --out keys     # once; keep keys/signing.key private and out of every repository
tetrad-ext package --out repo/packages/my.extension-0.1.0.tetradext my-extension
tetrad-ext catalog --repo-dir repo --key keys/signing.key --tag v1
```

Commit the three files, create the release `v1`, and attach the new packages. A unit
downloads `https://github.com/<owner>/<repo>/releases/download/<tag>/<asset>` and refuses a
package whose size or SHA-256 differs from the signed catalog. Never change a published
package: give each change a new version.

`tetrad-ext catalog` keeps every entry of the catalog that is already in the repository, with its
tag, as it was signed. It does not read those packages again, so the repository can keep
packages of an older API that this `tetrad-ext` cannot read. It adds only the new files in
`packages/`. A file with the name of a published package but other bytes stops it.

Units take the newest version of each extension that their Tetrad runs. Tetrad 0.2.0 takes
API 10 packages only. Tetrad 0.1.3 and older skip API 10 packages, and they keep the older
releases from the same catalog. So publish an API 10 release with a higher version, and leave
the older releases in the catalog.

If you lose the signing key, units that trust your repository cannot verify a new catalog.
Users must remove the repository and trust a new key.

## Rules

These rules apply to every package in the default repository, and to every repository that
we talk about in the Tetrad issues, discussions and Discord. A package must not:

- Bypass, disable or weaken the plugin licences of Neural DSP, or any other licence check of
  the unit. This includes a block or program that loads the code of a plugin that the unit has
  no licence for.
- Change the Tetrad program, the stock files or the settings of the unit, or install another
  program without the user's choice.
- Read or send the user's account, Wi-Fi or licence data.

When a package breaks a rule, we remove it from the default repository. When a repository
ships such a package, the next Tetrad release adds its signing key to `REVOKED_KEYS`
(`crates/tetrad-extensions/src/repository.rs`). Tetrad then refuses to add, refresh or install
from that repository, and it does not load the extensions installed from it. Their files stay
on the unit until the user removes them.

To report a package, open an issue or write to us on Discord.
