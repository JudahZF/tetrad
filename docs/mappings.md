# Mappings

Mappings is one page for everything that a pedal, a MIDI message or an extension does on your
Quad Cortex. Open it from the Grid: **⋮ → Preset → Mappings and MIDI Out**. In Tetrad it replaces the
stock **Preset MIDI Out** item. The footswitches are on the [Custom mode](footswitch-modes.md)
page: the **Footswitches and their MIDI Out** row at the top of THIS PRESET opens THIS PRESET,
page 1, where the preset's Stomp blocks and footswitch MIDI Out lists are.

| Stock Preset MIDI Out | In Tetrad |
| --- | --- |
| ON PRESET LOAD MESSAGE | Mappings: a **Preset loaded → Send MIDI** row in THIS PRESET |
| EXP 1, EXP 2 | Mappings: an **EXP → Send MIDI** row in THIS PRESET |
| Footswitches A–H | Custom mode, THIS PRESET, page 1: a **Send MIDI** action on the switch |

<p align="center">
  <img src="images/mappings.png" width="600" alt="The Mappings page: the footswitch and expression pedal assignments of a preset">
</p>

Each row is one mapping: a **trigger** on the left and an **action** on the right.

## This preset and Global

The page has two tabs:

| Tab | Saved in | Triggers | Actions |
| --- | --- | --- | --- |
| **THIS PRESET** | The loaded preset | Preset loaded, EXP 1 and 2, MIDI, extension triggers | System, blocks, Send MIDI |
| **GLOBAL** | The unit (`/media/p4/tetrad/mappings.json`) | MIDI, extension triggers | System |

- Block actions are always saved in the preset, because each preset has its own blocks.
- When a preset mapping and a global mapping have the same trigger, only the preset mapping runs.
- A preset mapping is part of the preset. Save the preset to keep it, as for any other edit.
  Global mappings are saved on the unit at once. The caption under the tabs and the note under
  a mapping say which one applies.

## Add or change a mapping

1. Tap **+**, or tap a row.
2. Choose the **Type** of the trigger and its details (a pedal, a MIDI message or an extension
   source). For MIDI and extension triggers, tap **LEARN** and send the
   message: the next free message becomes the trigger.
3. Tap the **Action** row. The action menu has three parts:
   - **SYSTEM**: next or previous preset, a scene (or next/previous scene), the tuner, tap
     tempo, a footswitch mode, Gig View, and the Looper buttons, and the
     [Custom mode](footswitch-modes.md#control-it-with-midi)'s pages and a press of each of its
     switches.
   - **BLOCKS** (This preset only): a block of the preset, then its bypass or one of its
     parameters.
   - **MIDI OUT** (This preset only): Send MIDI. Tap **Edit messages** to set the messages in
     the stock message editor.
4. Choose the **Mode** (see below) and set its values.
5. Tap ✓. To delete the mapping, tap the trash button.

<p align="center">
  <img src="images/mapping-edit.png" width="600" alt="Footswitch B toggles the Mix of a Plate Verb block between 25 % and 60 %">
</p>

## Modes

The **Mode** says what the trigger's value does to the action. The menu shows only the modes
that fit the trigger and the action. A new mapping starts in the first one.

| Mode | Block parameter | Bypass, tuner, Gig View |
| --- | --- | --- |
| **Set** | Each press sets the value. | Each press switches on, or off (choose which). |
| **Toggle** | Each press swaps between A and B, at once or over the [Fade](#fade) time. | Each press switches on and off. |
| **Momentary** | Held: the value. Released: the value from before the press. | Switched while held. |
| **Step** | Each press moves the value by an amount (negative goes down). At the ends it stops or wraps. | |
| **Follow** | The CC sets the value: its window (Low…High) maps to Min…Max. Min above Max inverts. | On while the CC is in its window. |
| **Relative** | An endless encoder steps the value. Choose how it codes its steps: two's complement (1 up, 127 down), offset 64 (65 up, 63 down) or sign bit (1 up, 65 down). | |

- Values show in the parameter's own units ("12.0 dB", "Plate"). The − and + buttons move by
  the parameter's own step.
- Follow and Relative are for CC triggers. Notes and extension presses use Set, Toggle,
  Momentary and Step. Preset loaded uses Set, or Toggle for bypass, tuner and Gig View. The
  switches of the Custom mode use the same modes.
- A note releases on its note-off. Extensions say when a press ends (MIDI Mapper 0.3.0 and
  later does).
- **On press** runs an action once on each press: scene, preset, mode and tap tempo actions
  always, a Looper button as a tap. A Looper button can also be **Momentary** (held while you
  hold).
- A press of a [Custom mode](footswitch-modes.md#control-it-with-midi) switch works as a Looper
  button: **On press** taps the switch, **Momentary** holds it while you hold.
- An EXP pedal on a block is the stock expression link: set its range and switch in the block's
  ⋮ menu.

## CC window and Values page

Each CC mapping (QC channel or an extension CC) has a **window**: Low and High, 0–127.

- In Set, Toggle, Momentary, Step and On press, the CC **presses when it enters the window**
  and releases when it leaves. The default window is 64–127. A higher Low is a higher
  threshold; a window of 0–20 presses on low values.
- The same value twice in a row is a new press. So a button that sends only 127 works, and a
  knob that moves inside the window presses only once.
- In Follow, Low…High maps to Min…Max, and values outside the window stay at the nearer end.
  CC 0–64 → 0–100 % does the whole range on half of the pedal travel.
- To map CC values to exact values, add one row for each value on the same CC, each in Set
  with its own window. For example, a 3-way switch that sends 0, 64 or 127 can choose the
  reverb type with windows 0–42, 43–85 and 86–127.

With more than two values, the Values row opens the **Values page**. Its graph shows the window,
the map and the last value that the CC sent.

<p align="center">
  <img src="images/mapping-values.png" width="600" alt="The Values page of a CC in Follow with Pickup: the window 10–110 maps to 2.0–8.0, and the knob has not picked up the value yet">
</p>

**Pickup** (Follow only): the parameter waits until the knob reaches its value, then follows.
Without it (**Jump**), the first move of the knob sets the value at once. After a preset load,
a scene change or a touch edit, the knob waits again.

## Fade

A block parameter in **Toggle** has a **Fade** time: Off, or 50 ms to 10 s in 50 ms steps.
Set it on the Values page.

- With a Fade time, a press moves the value from where it is to A or B in small steps over that
  time, as a turned knob does.
- A press during a fade turns it back to the other value.
- A fade stops where it is when the parameter changes in another way (a touch edit, another
  mapping, MIDI), on a scene change and on a preset load.
- Up to 16 fades run at one time. A press past that sets the value at once.

## Pedals on your MIDI channels

Tetrad can say what a Send MIDI message does on your pedals. It uses the pedal library from
[OpenMIDI](https://github.com/Morningstar-Engineering/openmidi) by Morningstar Engineering and
its contributors. The library has more than 600 pedals, amps and synths.

1. Open **Settings → Device → MIDI Pedals**.
2. Tap a channel. Search by brand or model, then tap your pedal. Tap **No pedal** to clear it.

<p align="center">
  <img src="images/midi-pedals.png" width="600" alt="Settings → MIDI Pedals: a Strymon Timeline on channel 1, a Chase Bliss Ayahuasca on channel 2 and a Boss DD-500 on channel 4">
</p>

Then:

- The Send MIDI row of a mapping shows what its first message does, for example
  "Timeline: Pattern".
- A [Custom mode](footswitch-modes.md#choose-the-actions) switch whose first action is Send
  MIDI shows the parameter name, such as "Pattern", when it has no label.
- A message with a value that no library entry holds shows only its numbers.
- The message editor shows what the selected message does, above the list.
- **PEDAL** in the message editor lists the CCs of the pedal on the message's channel. Tap one
  to set the message's CC and value. Tap PEDAL again or Back to close the list.
  A screen that replaces the editor also closes the list.

<p align="center">
  <img src="images/midi-pedal-list.png" width="600" alt="The message editor with PEDAL open: the CCs of a Strymon Timeline, with Pattern (CC 19 = 4) selected">
</p>

- The pedals are saved on the unit with the global mappings, not in presets.
- The library comes with Tetrad. Its data can have errors or gaps: check your pedal's manual.
  To fix an entry, send a change to OpenMIDI.

## Stock data shows as mappings

Some rows are stock preset data. Tetrad shows them in the list and edits the stock data, so
stock CorOS still reads them:

- **EXP 1 or 2 → block** is the block's expression link.
- **Preset loaded or EXP → Send MIDI** is the preset's Preset MIDI Out list.

The preset's Stomp-mode assignments and the footswitch MIDI Out lists show on page 1 of the
[Custom mode](footswitch-modes.md#stomp-mode-data-on-page-1). A footswitch mapping from Tetrad
0.1.0-alpha.10 or earlier shows there too, and moves to the Custom mode with the next edit of
the preset's switches.

Every other mapping is Tetrad data. In a preset it is kept in one extra field that stock CorOS
ignores and keeps when it saves the preset.

## MIDI

- MIDI triggers on the **QC's own MIDI channel** (Settings → Device → MIDI) can use any CC or
  note outside the fixed CorOS 4.1 map. That map keeps CC 0–2, 32, 35–62, 64, 120,
  123 and program changes; Tetrad refuses those for a mapping.
- To use **another MIDI channel**, install the MIDI Mapper extension (see
  [extensions.md](extensions.md)). It reserves its channel and offers it as a trigger type.

### CorOS 4.2 commands

On the unit's MIDI channel, **CC 63** with value 0 loads the previous preset in the
current setlist. Value 1 loads the next one. It wraps at the ends.

**CC 65, 66, 67 and 68** control rows 1, 2, 3 and 4. Use the value to choose the action.

| Target | Off | On |
| --- | --- | --- |
| Input gate | 0–4 | 5–9 |
| Block in slot 1 | 10–14 (bypass) | 15–19 (enable) |
| Blocks in slots 2–8 | Add 10 per slot, up to 80–84 | Add 10 per slot, up to 85–89 |
| Output mute | 90–94 | 95–99 |
| Output solo | 100–104 | 105–109 |

Empty slots do nothing. Mute and solo need an output destination. A mapping on
CC 63 or 65–68 takes priority for all values. LEARN also takes priority.

**Looper X changed direction.** On both supported builds, Tetrad now uses the
CorOS 4.2 values for **CC 48**. Values 0–63 close the editor and 64–127 open it.
Reverse the values on a controller set up for CorOS 4.1. The OpenMIDI pedal list
for a Quad Cortex still describes the older values.

Settings → Device → MIDI groups input and output controls. Tap a MIDI jack in
I/O Settings to change the same channel, duplicate PC, clock, Thru and USB settings.

### Send relative CC

Open **Footswitches and their MIDI Out**. Add **Send MIDI** to the press of A–H.
In its first list, choose **CC Relative**, the channel and the CC number. Save the
preset. Turn MIDI Thru off. Turn the switch without pressing it on the Grid or in
Gig View, with editors closed.

Scene, Stomp and Hybrid use the preset's footswitch list. Custom uses the playing
page. A turn sends a value below 64 for a decrease or above 64 for an increase.
Faster turns give bigger steps. Tetrad skips 64. A press sends no relative CC.
Use **CC Absolute** for a fixed value on press. Stock CorOS 4.1 predates the relative
message type.

<p align="center">
  <img src="images/midi-relative.png" width="600" alt="Footswitch A sends CC 21 on channel 3 when turned">
</p>

## Not built yet

- Load a chosen preset and set the tempo to a value.
- Send MIDI from a MIDI trigger or from a global mapping.
- System actions from an expression pedal.
