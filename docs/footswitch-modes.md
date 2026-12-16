# Custom footswitch mode

Tetrad's **Custom** mode takes the place of stock Stomp mode, next to Preset and Scene. The
mode has four pages. On each page, ten footswitches are yours: A, B, C, D and Down on the top
row, and E, F, G, H and Tap on the bottom row. Each footswitch runs up to eight actions that
you choose, such as a scene, a preset, a block, MIDI, a system action, a page change or a
command of an extension. Each action has a mode, as on the [Mappings](mappings.md#modes) page.

Page 1 of each preset plays the preset's Stomp-mode assignments on A–H, so your presets work as
they did in Stomp mode ([Stomp-mode data on page 1](#stomp-mode-data-on-page-1)).

- [Turn it on](#turn-it-on)
- [Choose the actions](#choose-the-actions)
- [Copy and move switches](#copy-and-move-switches)
- [Switches for one preset](#switches-for-one-preset)
- [Pages for one preset](#pages-for-one-preset)
- [Stomp-mode data on page 1](#stomp-mode-data-on-page-1)
- [Bank Up and the other switches](#bank-up-and-the-other-switches)
- [Up and Down switches](#up-and-down-switches)
- [Control it with MIDI](#control-it-with-midi)
- [Where it is saved](#where-it-is-saved)

## Turn it on

Go to the next mode until the mode button shows **CUSTOM**: tap the mode button of the Grid or
Gig View, or press **Down** and **Tap** together. The cycle is Preset → Scene → Custom → Preset
(Settings › Modes changes it, as in stock). To leave the Custom mode with your feet, press
**Down** and **Tap** together. When **Fixed Controls in Custom Mode** is off, hold **Bank Up**
instead ([Up and Down switches](#up-and-down-switches)). While the mode is on, the editor shows
which one applies under the mode's name.

The unit stores the mode as Stomp mode, so stock CorOS and Cortex Control show Stomp mode. The
mode starts on page 1.

Custom has no hybrid mode. On the Modes page, only Preset and Scene make a hybrid: drag one onto
the other. During a drag, the tip stays to the left of **REMOVE**. A mode that cannot
make a hybrid shows an amber frame. A message says why when you drop it.

A Stomp hybrid saved by stock CorOS (such as Scene over Stomp) keeps both rows. Its Stomp row
plays the preset's Stomp switches with the stock tiles and LEDs. A long press breaks the hybrid
apart and turns its Stomp row into Custom.

You do not need the Custom Footswitch Mode extension of Tetrad 0.1.0-alpha.10 and earlier. Its
switches move to Tetrad the first time Tetrad starts, and you can remove the extension.

The optional **Custom Footswitch** extension for SDK v2 adds four commands to select a page.
You can use them in Mappings when Custom mode is active. A page must be on for the current
preset. Disabling the extension leaves Custom mode and its layouts in place.

## Choose the actions

Open the editor with **EDIT** in Gig View, or with the **Footswitches** row of the
[Mappings](mappings.md) page.

<p align="center">
  <img src="images/custom-edit.png" width="600" alt="The editor of the Custom mode: four page tabs, PRESS, DOUBLE and COMBO, the ten switches of page 1, and the label, colour and two actions of switch D">
</p>

1. Tap a page tab (**PAGE 1** to **PAGE 4**).
2. Tap a switch. Its label, colour and actions show below the switches. Scroll the actions to
   see more.
3. Tap **Add action**, or an action to change it. The action editor opens: it has the
   **Action**, **Mode** and **Values** rows of a mapping (see [mappings.md](mappings.md#modes)).
4. Tap the **Action** row and choose the action:

   | Action | What a press does |
   | --- | --- |
   | Preset → Next or Previous | Loads the next or previous preset. |
   | Preset → Load *name* | Loads the preset that is loaded now. If you move the preset to another slot, the switch finds it there. |
   | Preset → Choose a preset | Loads a preset that you choose: tap a setlist, then a preset. If you move the preset to another slot, the switch finds it there. |
   | Scene | Selects a scene, or the next or previous scene. A scene with a name in the loaded preset shows that name, with **Scene A** under it. |
   | Tuner, Gig View | Opens or closes it. |
   | Tempo → Tap tempo | A tap tempo. |
   | Mode | Goes to another footswitch mode. |
   | Looper | A Looper button: a tap, or (**Momentary**) held while the switch is held. |
   | Page | The next page, the previous page or page 1 to 4. The pages wrap. |
   | BLOCKS → a block → Bypass | Turns the block on or off: **Toggle**, **Momentary** (only while the switch is down) or **Set** (always on, or always off). |
   | BLOCKS → a block → a parameter | **Set** a value, **Toggle** between A and B (with an optional **Fade** time), **Momentary** (the value while the switch is down) or **Step** (move the value on each press). Values show in the parameter's own units. |
   | MIDI OUT → Send MIDI | Sends up to 12 messages (CC, CC Toggle or PC). Tap **Edit messages**. In **Toggle**, it sends list A, then list B on the next press (see [Send MIDI Toggle](#send-midi-toggle)). |
   | EXTENSIONS → Commands | Runs a command of a running extension. |

5. **Mode**: how the press drives the action, as on the Mappings page. A block bypass, the Tuner
   and Gig View have Toggle, Momentary and Set. A parameter has Set, Toggle, Momentary and Step.
   A Looper button has On press and Momentary. Send MIDI has On press and Toggle. The other
   actions run on each press.
   **Values**: tap **−** or **+**, or turn an encoder. Encoder A changes the first value,
   encoder B the second, and so on. When a mode has more than two values, open the **Values**
   page first.
6. The trash button of the action editor removes the action. Back returns to the switches.
7. **Label**: the text of the switch in Gig View. Leave it empty to show the name of the first
   action. For Send MIDI, the name is what the first message does on the pedal of its channel,
   such as "Pattern" ([MIDI Pedals](mappings.md#pedals-on-your-midi-channels)). It is "MIDI"
   when the channel has no pedal, for a program change, and when the library has no entry for
   the message.
8. **Colour**: the colour of the switch LED and its Gig View tile. **A** (Auto) takes a colour
   from the first action, such as the scene colour or the block colour.
9. The trash button above the switches clears the switch.

A press runs the actions in their order. A release ends the Momentary actions. The tile, the
LED and Gig View show the first action.

The block Toggle actions of a switch (bypasses and parameters) stay in line. A press sets each
to the opposite of the state of the first block Toggle when it runs. A bypass Toggle then turns
its block on when a parameter Toggle goes to B, and off when it goes to A. This is also true
when you changed one of the blocks on the screen. A Tuner or Gig View Toggle is not in line.
The stock bypasses of A–H on page 1 of THIS PRESET are an exception: as in stock Stomp mode,
each of their blocks changes to its opposite state.

<p align="center">
  <img src="images/custom-action.png" width="600" alt="The action editor of switch D: the Plate Verb Mix in Toggle mode between 25 % and 60 %, with a fade of 1 s">
</p>

### Send MIDI Toggle

A Send MIDI in **Toggle** has two lists of up to 12 messages each. The first press sends
**Messages A**, the next press sends **Messages B**, and so on. Use it to turn a pedal on and
off, or to go between two presets of a synth.

1. Set the **Mode** of the Send MIDI action to **Toggle**.
2. Tap **Messages A (first press)** and add the messages.
3. Tap **Messages B (next press)** and add the messages.

<p align="center">
  <img src="images/custom-midi-toggle.png" width="600" alt="The action editor of switch F: a Send MIDI in Toggle mode, with the Messages A and Messages B rows">
</p>

- The tile and the LED show the state: on after A, off after B. A held press also shows on.
- Each Send MIDI Toggle keeps its own state. It is not in line with the block Toggles.
- A preset load sets every MIDI toggle back to off: the next press sends A.
- A Send MIDI with CC Toggle messages from an older Tetrad is now a Toggle. It sends the same
  messages: A has each CC at its MAX VALUE, B at its MIN VALUE.
- A Send MIDI Toggle is Tetrad data. The stock Send MIDI of A–H on page 1 of THIS PRESET is
  the preset's Preset MIDI Out list. It stays On press, and its CC Toggle messages still work.
  When it is the first action of the switch, its tile also shows their state.

A parameter in Toggle has three values: **A**, **B** and **Fade**. Tap **Values** to set them.
**Fade** is the time to move between A and B: Off (a jump), or 50 ms to 10 s in 50 ms steps.
See [Fade](mappings.md#fade).

<p align="center">
  <img src="images/custom-values.png" width="600" alt="The Values page of switch D: A 25 %, B 60 % and Fade 1 s">
</p>

### Double press and combos

A switch can do a second action when you press it two times, and two switches next to each
other can do a third action when you press them together. **PRESS**, **DOUBLE** and **COMBO**
(right of the page tabs) choose which action of the selected switch the editor shows. Set it
as you set the press: its actions and its label. The colour belongs to the switch.

- **DOUBLE**: runs when you press the switch two times within the double press time (300 ms
  unless you change it). Its press does not run. The tile shows **2×**, and Gig View shows
  **Foot 2×** and the action's name. When the switch has no press, its Gig View tile shows
  **Tap does nothing**.
- **COMBO**: runs when you press two adjacent switches within the combo time of each other
  (80 ms unless you change it): side by side
  in a row (such as C and D, or D and Down) or one above the other (such as D and H). Their
  presses do not run. In COMBO, tap a bright tile to choose the other switch. A **+** between two
  tiles shows a combo.

A switch with a double press waits up to the double press time before its press runs, so that
a second press can come. A switch in a combo waits up to the combo time. A switch with neither
runs at once, as before. The editor shows the time, with **(default)** when you did not change
it.

To change the times, open Settings → Device → **Double Press & Combo**. Double Press is 200,
250, 300, 400 or 500 ms; Combo is 50, 80, 120 or 160 ms. A longer time is easier to hit, and a
shorter one makes the press of the switch come sooner.
When you hold a switch that waits, its press runs at the end of the wait and stays on until you
release the switch, so Momentary still works.

Use the footswitches for double presses and combos. When **Fixed Controls in Custom Mode** is
on, Down and Tap keep their stock controls. Their Custom double presses and combos do not run.
Gig View and the editor show **Touch only** in place of a double press.

MIDI CC#35 to 42 press the switches too. Two messages for one switch within the double press
time are a double press. Each message presses and releases its switch at once, so two messages
cannot make a combo. On page 1, a Momentary switch that plays the preset's Stomp data gets the
press from one message and the release from the next, as in Stomp mode. A Gig View tap and the
**Press** actions of Mappings run the press at once. A page change drops a press that waits.

The trash button clears the action that shows. In PRESS, it clears the whole switch, its double
press too. COPY and MOVE take the whole switch (its press, double press and colour); combos
stay where they are. COPY PAGE copies the combos of the page too.

### Copy and move switches

- **COPY** (the two squares): tap it, then tap another switch. That switch gets a copy of the
  selected one: its actions, label and colour.
- **MOVE** (the two arrows): tap it, then tap another switch. The two switches swap.
- **COPY PAGE**: tap it, then tap a page tab. That page gets a copy of the page that shows.

To put a switch on another page, tap COPY or MOVE, then the page tab, then the switch. Tap the
button again, or ✓, to cancel.

### Switches for one preset

The **ALL PRESETS** layout plays in every preset. **THIS PRESET** holds the loaded preset's own
switches, and they play instead, switch by switch:

- A switch of THIS PRESET with actions plays them. A switch without actions plays the ALL
  PRESETS switch. The editor shows that one dimmed, with **Inherited** on the tile.
- To make a switch play nothing in this preset, give it the **Nothing** action (THIS PRESET in
  the action menu). Its tile shows **Off in preset**.
- The same rule applies to a double press and to a combo.

Save the preset to keep its switches, as for any other edit of the preset. Stock CorOS ignores
them and keeps them when it saves the preset.

<p align="center">
  <img src="images/custom-preset.png" width="600" alt="THIS PRESET: E plays a scene and H plays nothing in this preset; the other switches are the ALL PRESETS ones, dimmed. Page 3 is off in this preset">
</p>

A block action is for the block in that grid position, in each preset. If a preset has no block
there, the switch does nothing in that preset. A parameter action also needs the same block
model as when you chose it.

### Pages for one preset

A preset can turn off pages that it does not use:

1. Tap **THIS PRESET**, then the page tab.
2. Tap **PAGE ON**. It changes to **PAGE OFF**, and the page tab shows dimmed. Tap it again to
   turn the page on.

While the preset is loaded:

- Bank Up, the Gig View page button and the Next page and Previous page actions skip the page.
- A **Page 1** to **Page 4** action for the page does nothing.
- When the preset loads on a page that is off, the mode goes to the next page that is on.

One page at least stays on. The other presets play all four pages. Save the preset to keep
the change.

### Stomp-mode data on page 1

Switches A–H on page 1 of THIS PRESET show the preset's Stomp-mode data, which stock CorOS
reads:

- each block that the switch toggles in Stomp mode, as a bypass action: **Toggle**, or
  **Momentary** when the switch is momentary in Stomp mode;
- the switch's Preset MIDI Out list, as a **Send MIDI** action;
- the switch's Stomp label, as its label.

A press of the switch runs them as stock Stomp mode does (with the secondary block toggles and
the Scene Bypass Behaviour). An edit goes back to the stock data, so stock CorOS and Cortex
Control see it:

- A bypass action in Toggle or Momentary on A–H of page 1 assigns its block to the switch.
  Stock has one Toggle or Momentary for each switch: the bypasses in the mode of the first one
  are stock data, and a bypass in the other mode is Tetrad data. A block can be on one of these
  switches only: for a second switch, use **Set**.
- **Nothing** on one of these switches stops its Stomp-mode data too.
- A press plays the Stomp-mode data first. So only the first actions of a switch can be
  Stomp-mode data. A bypass after another action stays Tetrad data, so the order of the
  actions does not change.
- A bypass in **Set** mode, a bypass of a block that is not there, a Send MIDI without
  messages, a second Send MIDI and every other action are Tetrad data.
- **Assign footswitch** in the block editor still assigns a block to a switch.

The footswitch mappings of Tetrad 0.1.0-alpha.10 and earlier (a footswitch trigger on the
Mappings page) show here too, after the Stomp-mode data. The next edit of the preset's switches
moves them from the Mappings data to the preset's switches.

### LEDs and Gig View

Gig View shows the ten switches of the current page, the page number and **EDIT**. Tap a tile to
press its switch. Tap the page number to go to the next page. A tile names its first action;
**+2 more** in its detail line means that two more actions run after it. When **Fixed Controls
in Custom Mode** is on, the Down and Tap tiles show **Touch only**: a tap and the Mappings
page (also from MIDI) press them, but their footswitches keep the stock controls.

The LED of a switch is at full brightness when its first action is on: its scene is the active scene,
its block is on, its parameter Toggle is away from A, the tuner or Gig View shows, or the
switch is held. It is dimmed when the
action is off, and off when the switch has no action. Bank Up is dimmed white when **Fixed
Controls in Custom Mode** is off.

## Bank Up and the other switches

**Fixed Controls in Custom Mode** decides what Down, Tap and Bank Up do
([Up and Down switches](#up-and-down-switches)). It is on for a new unit.

- **On**: Down, Tap and Bank Up work as in the other modes. Only A–H are switches of the page.
  Press Down and Tap together for the next mode. Use a **Page** action on a switch, or tap the
  page number in Gig View, to change the page.
- **Off**: **Bank Up** belongs to Tetrad. A short press goes to the next page (after page 4,
  page 1). A long press goes to the next mode. While the tuner or the tempo page shows, Bank Up
  closes it. **Down** and **Tap** are switches of the page: the Down + Tap mode chord, tap tempo
  on Tap and the tuner on a Tap hold do not work. Use a switch action or the screen for tap
  tempo and the tuner.
- A switch that you hold while the page changes stays on its action: its release ends what its
  press started. When the mode ends, Tetrad releases the switches that are held.
- MIDI CC#35 to 42 press switches A to H of the current page, as in the other modes.

## Up and Down switches

Settings → Device → **Up and Down Switches** has two settings.

- **Invert Up and Down**: Up goes to the previous bank or preset, and Down goes to the next.
  This applies to a short press and to a hold. In the Custom mode, Up and Down step presets
  only when **Fixed Controls in Custom Mode** is on. When it is off, Bank Up changes the page
  and the mode, and Down is a switch of the page, so the setting does not change them.
- **Fixed Controls in Custom Mode**: in the Custom mode, Down, Tap and Up work as in the other
  modes. It is on for a new unit. A unit that already had an ALL PRESETS layout or a saved Custom
  setting (such as the double press time) keeps it off, so its Down, Tap and Up work as before.
  If you only saved THIS PRESET layouts and never saved a Custom setting, it starts on.
  Turn it off to use Down and Tap for your assigned actions.
  When it is on:
  - A short press of Up or Down loads the next or previous preset. A hold opens the bank.
    While the bank shows, A–H choose a preset from it, as in Preset mode.
  - Tap is tap tempo and the tuner, as in the other modes (Settings › Swap Tempo and Tuner
    applies).
  - Press **Down** and **Tap** together to go to the next mode.
  - Bank Up no longer changes the page. Use a **Page** action on a switch, or tap the page
    number in Gig View.
  - Only A–H are switches of the page. The Down and Tap switches of the layout stay in the
    editor with **Touch only** on their tiles, and Gig View and Mappings (also from MIDI) can
    press them. Their double presses and combos do not run. Their LEDs and the Bank Up LED show
    no Custom colour.

## Control it with MIDI

Use the [Mappings](mappings.md) page. A MIDI CC or note, or a MIDI Mapper trigger, can run these
SYSTEM actions:

- **Mode → Custom mode**: turns the Custom mode on.
- **Custom** (the mode's name) → **Next page**, **Previous page**, **Page 1** to **Page 4**.
- **Custom** → **Press A** to **Press Tap**: presses that switch of the current page, as a
  Looper button works in Mappings. **On press** taps the switch (a press, then a release).
  **Momentary** holds it from the press to the release: a note-off, a CC that leaves its window
  or the release of a MIDI Mapper key. Use Momentary for a switch with Momentary actions.

These actions do nothing while the Custom mode is off.

## Where it is saved

- The ALL PRESETS switches: `/media/p4/tetrad/footswitch-layout.json`. When the file is missing,
  Tetrad reads the switches of the Custom Footswitch Mode extension of Tetrad 0.1.0-alpha.10
  and earlier (`/media/p4/tetrad/footswitch-modes/`) once and writes them there.
- The switches and the pages that are off of one preset: in the preset (a Tetrad field that
  stock CorOS keeps), with the Stomp-mode data in the stock fields.
- A layout from Tetrad 0.1.0-alpha.10 or earlier (one action per switch) reads as before: a
  parameter's value becomes Set, a momentary bypass and a Looper button become Momentary. Tetrad
  writes it in the new format (format 2), which older Tetrad builds do not read. Tetrad 0.1.x
  stays on format 2: each 0.1.x release reads a layout that 0.1.0 writes.
- The double press and combo times and the Up and Down Switches settings:
  `/media/p4/tetrad/footswitch-mode.json`. When the file is missing at the start, Tetrad writes
  it with the Fixed Controls choice: off when the unit has an ALL PRESETS layout, else on.
- The mode: the stock footswitch mode setting (Stomp).


## Extension controls

With permission, an [SDK v2 extension](extensions.md#permissions) can select a Custom page
or change the first press action of a preset switch to select a scene. Save the preset to
keep the assignment. An extension can suggest a light colour for an empty A–H switch on
Quad Cortex. Native indicators take priority.
