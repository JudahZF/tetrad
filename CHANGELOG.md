# Changelog

All notable changes to Tetrad are in this file. The version numbers follow
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- The phone app can read and edit the current preset over Bluetooth Link 2. The unit checks
  the PIN, protocol and preset revision before edits and saves
  ([preset protocol](mobile/docs/preset-protocol.md)).
- Extensions can show buttons, sliders and questions on the unit. They can watch physical
  inputs with permission and suggest colours for unused Custom switches.
- Extension SDK v2: the npm package `@tetrad/extensions` 2.0.0, for extension API 10. An
  extension is one `defineExtension({ ... })`, and `tetrad-ext build` writes its manifest from
  it. Extensions can read and select scenes, read and load presets, use the tempo, tuner,
  looper and meters, edit the Grid, read the library, and make a mapping or a Custom switch
  select a scene. Each needs a permission
  ([docs/extensions.md](docs/extensions.md#write-an-extension)).
- Extensions: **Review permissions**. When an install or an update asks for access, you allow it
  on the unit first. The Remote page shows what waits, but only the unit can allow it
  ([docs/extensions.md](docs/extensions.md#review-access)).
- Extensions: **Controls in this preset**. An extension can ask for a parameter or a bypass to
  control. You choose the block on the unit, for each preset
  ([docs/extensions.md](docs/extensions.md#controls-for-a-preset)).
- Custom Footswitch 0.2.0 adds four commands to select a page in Custom mode. Tetrad
  keeps the layouts when you disable the extension.
- Extensions: **UPDATE ALL** updates every extension that has an update.
- `tetrad-ext stage --offline` puts the catalog and packages on a unit for review, without
  installing them ([docs/extensions.md](docs/extensions.md#try-it-on-a-unit)).

### Changed

- When an enabled extension crashes, Tetrad keeps its MIDI channel reserved until you
  retry or disable it. Selecting the channel as the QC's own channel still takes it back.
- **Breaking:** Tetrad runs extensions of extension API 10 (SDK v2) only, in package format 4.
  An installed extension of an older API stays on the unit with its settings and data, but it
  shows **Update required** and does not run until you update it to an API 10 release. You
  cannot roll back to a release of an older API. Tetrad 0.1.4 and older skip API 10 packages.
  Authors: see [Move to SDK v2](docs/extensions.md#move-to-sdk-v2).
- `tetrad-ext catalog` keeps the entries of the existing catalog as they were signed, and does
  not read their packages again. A new file with the name of a published package but other
  bytes stops it.

## [0.1.4](https://github.com/JudahZF/tetrad/releases/tag/v0.1.4) (2027-01-01)

A unit on 0.1.0, 0.1.1, 0.1.2 or 0.1.3 gets this release from its own Tetrad Updates (Settings →
Tetrad → Tetrad Updates, CHECK TETRAD).

### Added

- `tetrad-usb info` reads the CorOS version, model and ESS status over USB. It reports
  whether the USB installer supports the unit ([docs/usb.md](docs/usb.md#check-a-stock-unit)).
- Tetrad supports CorOS 4.2.0, including loading DSP models from the four `coreN.blob`
  packs using metadata read at boot from the unit's own verified `/opt/neuraldsp/ZenUI`
  and translating the permuted ARM → DSP wire opcodes. It handles the 18 added models,
  new synth controls, internal sidechain flags, and Cortex Control 4.2 catalogs and
  resource reports. On-unit boot, USB and preset loading are verified on an original
  non-ESS Quad Cortex; audio listening and the 18 new models on hardware are still
  untested ([docs/coros-4.2.md](docs/coros-4.2.md)).
- Extension API 9: `modelNames` in the manifest. An extension can give catalog models other
  names, such as the names of the real amps and pedals. The Grid, the block list, Mappings and
  the Custom mode show them, and search finds a model by either name. Presets, Cortex Control
  and the support file keep the stock names. A package with only names is data only: it runs
  no code. Hosts before API 9 skip these packages
  ([docs/extensions.md](docs/extensions.md#ship-model-names)).
- Settings → Device → **Up and Down Switches** has two settings
  ([docs/footswitch-modes.md](docs/footswitch-modes.md#up-and-down-switches)):
  - **Invert Up and Down**: Up goes to the previous bank or preset, and Down goes to the next.
    Use it when Up and Down move the wrong way on your unit (#96).
  - **Fixed Controls in Custom Mode**: in the Custom mode, Down, Tap and Up work as in the other
    modes: Up and Down change the preset (#97), Tap is tap tempo and the tuner, and Down + Tap
    changes the mode. Only A–H are switches of the page; the Down and Tap tiles show
    **Touch only**.
  - Invert Up and Down is off at first. Fixed Controls is on for a new unit. A unit that already
    has an ALL PRESETS layout or a saved Custom setting keeps it off, so its Down, Tap and Up
    work as before. If you only have THIS PRESET layouts and no saved Custom settings,
    Fixed Controls starts on.
- Custom mode: the editor shows how to leave the mode under its name (hold Up, or Down + Tap).
  Its tiles show **Inherited**, **Off in preset**, **Touch only** and **+2 more** (more actions
  after the one that the tile names). Double press and combo hints say that only the footswitch
  does them, and mark an unchanged time **(default)**. Gig View shows a double press as
  **Foot 2×** ([docs/footswitch-modes.md](docs/footswitch-modes.md)).

### Changed

- Cortex Control 4.2 uses the new expression pedal and MIDI Thru fields. Tetrad accepts
  MIDI Thru Off and On. It refuses Merge and leaves the setting unchanged.
- Clearer status and help:
  - Settings → Support → **Send Report** is now **Support File**. The page says that Tetrad
    sends no reports, and that Cortex Control cannot get the logs or calibrate the gain
    ([docs/support.md](docs/support.md)). The phone app's Unit row is **Support file** too.
  - The DSP error dialog no longer asks for a crash report. It names Settings → Support →
    Support File. In the Corrupt Neural Capture dialog, the disabled SEND REPORT is now
    **SUPPORT FILE**, which opens that page.
  - CorOS Updates names the Tetrad version that stays. Stock CorOS starts first. Tetrad
    follows only on supported builds. Tetrad Updates shows the running CorOS version
    ([docs/updates.md](docs/updates.md)).
  - The Grid ⋮ item is **Mappings and MIDI Out**. Its Footswitches row opens the Custom mode on
    THIS PRESET, page 1, where the footswitch MIDI Out lists are. The caption and the note of a
    mapping say if you must save the preset or if the unit saved it at once
    ([docs/mappings.md](docs/mappings.md)).
  - The block list says how many plugin models it hid because the unit has no licence for
    them, and how to get one. The models stay hidden.
  - When a preset loads, a message names each slot that plays the stock block because its
    extension DSP block is not installed or its extension is off, and the extension to install
    or turn on ([docs/extensions.md](docs/extensions.md#dsp-blocks)).
  - Danger buttons, such as REMOVE and PAGE OFF, draw their label lighter, so it reads 4.5:1 on
    their grey. Themes and their colours do not change ([docs/themes.md](docs/themes.md#rules)).
  - Phone app: Connect says what Wi-Fi and the demo can do. Rig and Unit show the unit, the
    transport and whether the Grid edits the unit live. The demo shows as the demo.
- **Neural Amp Modeler A2** blocks (A2-Lite) use about a third less DSP CPU and less DSP memory:
  an estimated 20% of a core (was 29%) and 92 KB (was 112 KB). More of them fit on a core, and
  next to heavier blocks. They sound the same. The new DSP code is not yet measured on a unit.
  Neural Amp Modeler A1 blocks do not change.
- Device blocks now use original Tetrad vector icons on a 24 px grid instead of stock-matched
  redraws.
- Modes configuration: the help text says that only Preset and Scene make a Hybrid Mode. A drop
  that makes no hybrid (such as Custom onto Preset) shows an amber frame and a message that says
  why. The REMOVE target no longer covers the instructions during a drag.
- Settings → Scene Bypass Behavior and Stomp Mode Bypass say where the Stomp switches play in
  Tetrad: A–H on page 1 of the Custom mode, the Stomp row of a Hybrid Mode, and MIDI CC#35 to
  42.
- A Stomp Hybrid Mode that stock CorOS stored (such as Scene over Stomp) plays its two rows as
  stock again, with the stock tiles and LEDs. Before, it played the Custom mode on every switch.
  An edit of the Modes page keeps it. To play the Custom mode instead, break it apart with a
  long press on the Modes page: its Stomp row becomes Custom
  ([docs/footswitch-modes.md](docs/footswitch-modes.md#turn-it-on)).
- `tetrad-usb bootstrap` (first-time stock CorOS USB install) is now behind the optional
  `stock-bootstrap` Cargo feature. `--features host` builds only the Tetrad USB link (`hello`,
  `screenshot`, `log`, `install`, `ext`).

### Fixed

- Settings → Tetrad → SSH, Boot Selector, Remote and Bluetooth now load at boot instead
  of waiting for the first preset load, so SSH keys and switches work even if DSP boot or
  a preset load fails ([docs/launcher.md](docs/launcher.md)).
- The launcher, SSH installer (`scripts/install.sh`) and USB bootstrap (`tetrad-usb bootstrap`)
  support CorOS 4.2.0 and give stock ZenUI its private libraries (`/lib/zenui`) on fallback.
  Enabling an installed binary and starting a bring-up stage check the firmware first
  ([docs/install.md](docs/install.md)).
- Tetrad refuses newer presets when loading them would drop blocks or extra parameters.
  In-place saves keep unknown JSON fields. Parameter, bypass and scene mode edits keep
  each scene's unknown fields, as does moving a sidechain source. Block meters refuse
  live edits.
  Database upgrades leave unrecognised schemas alone
  ([docs/presets.md](docs/presets.md), [docs/updates.md](docs/updates.md)).
- The extension store no longer writes a file that it cannot read back. Before, a very long
  list of extension repositories saved, and at the next start Tetrad used only the default
  repository. Now the change shows an error, and the saved list stays.
- Saving presets and editing scenes ([docs/presets.md](docs/presets.md)):
  - The save tick shows only after a save that wrote the file. Before, it also showed after an
    undo back to the saved preset, and it did not show after a Save As into a new slot. A new
    edit or a load now removes it.
  - Save As no longer offers Factory Presets, which cannot take a preset. It now shows the
    setlist and the first empty slot it saves to. You can choose another setlist or slot, or
    make a new setlist. It asks before it replaces a preset, and it keeps your typed name when
    you go back or the save fails.
  - A Factory preset is saved as a copy: Save opens Save As, and Edit Details and Delete Preset
    are grey.
  - The Delete Preset question names the slot, the preset and its setlist.
  - The scene letter in Gig View opens the scene list, as on the Grid, in every mode.
  - The scene editor has colour swatches. It saves only the names and colours you changed, so
    the other scenes keep their stored data.
- `tetrad-usb bootstrap` and the desktop installer work from Windows. Before, Windows sent the
  package about four times faster than the unit takes it, and the unit's updater refused it
  ("unit reported update failure before staging completed"). Now `tetrad-usb` sends at most
  one report every 6 ms on every system, so a bootstrap takes about 8 minutes
  ([docs/usb.md](docs/usb.md)).
- The desktop installer builds again with `--locked`, as in
  [docs/usb.md](docs/usb.md#desktop-gui-installer). In 0.1.1, 0.1.2 and 0.1.3,
  `installer/Cargo.lock` had the Tetrad crates at an earlier version, and Cargo stopped.
- A fast run of preset changes no longer hangs the unit. Before, each footswitch press loaded
  its preset in turn, and the unit stopped until it had loaded all of them. Now, when presses
  come in faster than a preset loads, only the last preset loads.
- Backup, restore and reset say what they do
  ([docs/backup.md](docs/backup.md#what-a-library-backup-holds)):
  - The Remote page and the Tetrad app no longer drop the unit's backup after a download. A
    browser or share sheet cannot tell if you kept the file, and before, they said "Saved" even
    after a cancel. Now the unit keeps the backup until you touch **Discard**, until both Remote
    and Bluetooth are off, or until Tetrad restarts. **Save** (Remote) or **Share again** (app)
    gives the same file again, with no new pack. The unit refuses new backups and uploads
    while a download waits. If an upload stops, touch **Discard** to clear the partial file and
    try again.
  - Remote and the app say what a backup holds and what it does not: each preset's own
    mappings and Custom switches are in it; Tetrad's settings, Global mappings, the ALL PRESETS
    switches, pairings, keys and Wi-Fi networks are not. The cloud Backups page says that a
    backup holds the library and stock settings, not Tetrad's settings or Wi-Fi.
  - The restore question names the cloud backup (name and date) or the file (name and size),
    and says what the restore replaces and keeps.
  - Factory Reset no longer says it removes all data. It removes the stock data; Tetrad's own
    settings, Bluetooth pairings and keys stay. The screen and its question now say so.
  - `scripts/install.sh export-settings` copies Tetrad's settings, pairings and keys to a
    private file on your computer. `erase-settings` erases them on the unit and keeps the
    binary, the launcher, SSH access and the installed extensions with their settings and data
    ([docs/backup.md](docs/backup.md#erase-tetrads-settings)).

## [0.1.3](https://github.com/JudahZF/tetrad/releases/tag/v0.1.3) (2026-12-08)

A unit on 0.1.0, 0.1.1 or 0.1.2 gets this release from its own Tetrad Updates (Settings →
Tetrad → Tetrad Updates, CHECK TETRAD).

### Added

- Custom mode: turn a page off for one preset. In THIS PRESET, tap **PAGE ON** to make it
  **PAGE OFF**. While the preset is loaded, page changes skip that page. One page at least
  stays on ([docs/footswitch-modes.md](docs/footswitch-modes.md#pages-for-one-preset)).
- Custom mode: Send MIDI has a **Toggle** mode with two message lists. The first press sends
  list A, the next press sends list B, and so on. Each list can hold any CC and PC messages
  ([docs/footswitch-modes.md](docs/footswitch-modes.md#send-midi-toggle)).
- Custom mode: a switch that toggles MIDI shows its state. The tile and the LED are on after
  list A (or the high value of a CC Toggle), and off after list B.

### Changed

- The device build uses NEON, the SIMD unit of the unit's CPU. Screen drawing code can now
  do many pixels in one step.
- Scrolling: a flick is less sensitive. A calm drag no longer keeps the list moving, and a quick
  flick goes less far.
- Custom mode: a Send MIDI with CC Toggle messages becomes a Send MIDI Toggle. It sends the
  same messages as before: list A has each MAX VALUE and list B each MIN VALUE. The stock
  Send MIDI of A–H on page 1 of THIS PRESET stays a CC Toggle, so stock CorOS can still play
  it.

### Fixed

- The JSON library (`serde_json`) is now 1.0.157. It fixes two advisories of 2026-12-06: JSON
  text with very deep nesting could overflow the stack (RUSTSEC-2026-0650), and a raw value
  from a map was not checked as JSON (RUSTSEC-2026-0649).
- A footswitch or mapping that turns many blocks on or off at once is faster. Each
  block no longer rebuilds the whole preset plan. The DSP gets the same messages as before.
- Grid: a preset that loads while you drag a block ends the drag. The drop no longer moves or
  removes a block of the new preset.
- A scene change while you turn a block knob on the screen ends the drag. The new scene no
  longer gets the old scene's value.
- Send MIDI: the PEDAL list of the message editor closes when another screen replaces the
  editor. The next editor opens on its messages.
- Settings → MIDI Pedals: the pedal chooser closes when another screen replaces the page. The
  page opens on its channels next time.
- Bring-up: a run without `--persist` no longer saves Tetrad's own settings files. Before, a
  change to Custom mode, Mappings, Bluetooth, Remote or Appearance wrote its file under
  `/media/p4/tetrad`. The run log now says each write that it refused.
- Presets: in the bank view, the preset list scrolls from one bank into the next, as in
  CorOS. The bank buttons still go to a bank. The lit bank follows the list. The bank view
  now shows all 32 banks of a setlist. Before, it showed only the 16 banks around the
  current bank.

## [0.1.2](https://github.com/JudahZF/tetrad/releases/tag/v0.1.2) (2026-12-05)

A unit on 0.1.0 or 0.1.1 gets this release from its own Tetrad Updates (Settings → Tetrad →
Tetrad Updates, CHECK TETRAD).

### Added

- Pedal Tuner: rock an expression pedal back to the heel to open the tuner, and forward to
  close it. Turn it on in Settings → Device → Pedal Tuner and choose EXP 1 or EXP 2. You no
  longer need a MIDI cable loop for this ([docs/pedal-tuner.md](docs/pedal-tuner.md)).
- **MIDI Pedals** (Settings → Device): set the pedal on each MIDI channel from a library of
  more than 600 pedals, amps and synths (OpenMIDI by Morningstar Engineering). Send MIDI rows
  and the message editor then say what a message does, such as "Timeline: Pattern". A Custom
  mode switch whose first action is Send MIDI shows the parameter name ("Pattern") when it
  has no label. **PEDAL** in the message editor lists the pedal's CCs to pick from
  ([docs/mappings.md](docs/mappings.md#pedals-on-your-midi-channels)).

### Changed

- Custom mode: a short press of Bank Up goes to the next page. Hold Bank Up to go to the next
  mode. Bank Up no longer opens the tuner: use a switch action, the screen or the Pedal Tuner
  ([docs/footswitch-modes.md](docs/footswitch-modes.md)).
- Tetrad does less work for each frame, touch and preset change. The screen, the sound and the
  files stay the same. In the host timing tests with a full library (eight setlists, 64
  recents, 20 favorites), a preset change is 2.8 times faster and uses 7 times fewer
  instructions. A touch and its frame are 2 times faster.
- At start, Tetrad hashes the stock ZenUI file while it reads it, not after.

## [0.1.1](https://github.com/JudahZF/tetrad/releases/tag/v0.1.1) (2026-12-04)

A unit on 0.1.0 gets this release from its own Tetrad Updates (Settings → Tetrad → Tetrad
Updates, CHECK TETRAD).

### Added

- Custom mode: in the action editor, the encoders change the values of the action. Encoder A
  changes the first value, encoder B the second, and so on
  ([docs/footswitch-modes.md](docs/footswitch-modes.md#choose-the-actions)).
- A parameter in **Toggle** mode has a **Fade** time, 0–10 s. With a time, a press moves the
  value from A to B in steps over that time, not in one jump. A press during a fade turns it
  back. This works on Custom mode switches and on Mappings
  ([docs/footswitch-modes.md](docs/footswitch-modes.md#choose-the-actions),
  [docs/mappings.md](docs/mappings.md#modes)). Tetrad 0.1.0 ignores the Fade time and jumps.

### Fixed

- Custom mode: the block Toggle actions of a switch (bypasses and parameters) stay in line. A
  press sets each to the opposite of the state of the first block Toggle, so a switch with two
  or more of them no longer turns one block on and one off. The stock bypasses of A–H on page 1
  of THIS PRESET still flip each block, as in stock Stomp mode.
- Custom mode: a switch whose first action is a parameter Toggle lights its LED and its tile
  while the parameter is away from A. Before, they lit only while the switch was down.
- Bluetooth: the unit asks a phone to pair as soon as the phone connects. Before, a phone
  showed no pairing prompt, because phones pair only when the other device asks.
- Bluetooth: a phone that waits for you to accept the pairing is not disconnected 30 s after
  it connected. The pairing gets its own 30 s.
- Phone app: when Bluetooth cannot scan (in Expo Go, with no Bluetooth permission, or on a phone
  without Bluetooth Low Energy), the Connect screen says why. Before, it looked for units with
  no end.

## [0.1.0](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0) (2026-12-01)

The first stable release. It has all the changes since 0.1.0-alpha.10. From this release, a
stable release has a `v` tag and the untested `nightly` build of `main` is for testers
([docs/releases.md](docs/releases.md)).

### Upgrade notes

- A unit on 0.1.0-alpha.5 to 0.1.0-alpha.10 gets 0.1.0 from its own Tetrad Updates
  (Settings → Tetrad → Tetrad Updates, CHECK TETRAD; on 0.1.0-alpha.8 and earlier, Settings →
  System → Tetrad Updates). You do not need to install again. After
  this update, the unit offers only stable releases until you set the Update channel to Nightly.
- A unit on 0.1.0-alpha.10 or earlier refuses a Nightly, also over USB (`tetrad-usb install
  --channel nightly` or the desktop installer). Install 0.1.0 first, then change to Nightly.
- 0.1.x releases keep extension API 8 and footswitch layout format 2. An extension for API 8
  and a layout that 0.1.0 writes work with each later 0.1.x release.
- Tetrad 0.1.0-alpha.10 and earlier do not read footswitch layout format 2. 0.1.0 writes the
  Custom mode layout in this format, so make a backup before the update if you can go back to
  an alpha.
- Bluetooth (BLE MIDI and the Tetrad Link, on Tetrad's own BLE host) is still experimental.

### Added

- Native GPUI desktop installer (`installer/`, binary `tetrad-installer`) for installing or
  updating Tetrad over USB with signed **Stable** or **Nightly** releases and optional SSH
  pre-setup ([docs/usb.md](docs/usb.md#desktop-gui-installer)).
- `tetrad-usb bootstrap` and `tetrad-usb install` support `--channel stable|nightly` to download
  and verify signed GitHub releases directly, and `bootstrap` stages the chosen channel into
  `updates.json` on the unit. For local developer testing, the CLI-only flag
  `tetrad-usb bootstrap DIR --dangerously-use-unsigned-release` bypasses Ed25519 signature
  verification for a local ARMv7 build folder (never available in the GPUI app).
- `tetrad-usb bootstrap` installs Tetrad onto a stock CorOS 4.1.0 or 4.1.1 Quad Cortex over the
  USB cable, without opening the unit or needing root SSH first
  ([docs/usb.md](docs/usb.md#install-tetrad-on-a-stock-unit-over-usb)). It can also pre-stage
  SSH public keys (`--ssh-key`) and a salted SHA-512 root password hash (`--ssh-password`). SSH
  starts off.
- **Settings → Tetrad → SSH** lets you turn root SSH access on or off on the unit, turn password
  login on or off, and set, change or clear the root SSH password from the touchscreen.
- Tetrad Updates has an **Update channel**: Stable (the default, tested releases) or Nightly
  (the newest build of `main`, not tested). The phone app can set it on the Unit tab, and the
  Remote API has `GET /api/updates` and `POST /api/updates/channel`. Both channels have the
  same signature, SHA-256 and `tetrad run --check` checks. When a nightly runs and you go back
  to Stable, Tetrad does not install the older stable release by itself: the page shows it,
  and **INSTALL STABLE** installs it
  ([docs/updates.md](docs/updates.md#update-channel)).
- Plugin licences: the README says how the project treats licence bypasses, `TRADEMARKS.md`
  keeps the name and logo from builds that bypass them, and docs/extensions.md has
  [rules](docs/extensions.md#rules) for packages. `REVOKED_KEYS` lists repository signing keys
  that Tetrad no longer trusts: it refuses to add, refresh or install from such a repository and
  does not load what it installed. The list is empty.
- Releases have `tetrad.md5`, the md5 that a support file shows, to tell release builds from
  others ([docs/support.md](docs/support.md#release-builds-only)).
- Nightly builds: each night, `main` is built, signed and published as the rolling pre-release
  `nightly`, with a version such as `0.1.1-nightly.20261112.317+61697fa`. A nightly is not tested
  on a unit and can break. Units up to 0.1.0-alpha.10 never offer it. Stable releases stay on
  `v*` tags. [docs/releases.md](docs/releases.md) has the channels, the update contract, how to
  roll back and how to cut a stable release.

### Changed

- The Custom footswitch mode is part of Tetrad and takes the place of Stomp mode: the cycle is
  Preset → Scene → Custom, and the unit stores it as Stomp mode, so stock CorOS and Cortex
  Control show Stomp mode. You do not need the Custom Footswitch Mode extension; its switches
  move to `/media/p4/tetrad/footswitch-layout.json` at the first start
  ([docs/footswitch-modes.md](docs/footswitch-modes.md)).
  - Page 1's A–H of each preset play its Stomp-mode assignments, footswitch Preset MIDI Out
    lists and Stomp labels through the stock Stomp path, and edits there go back to that stock
    data. **Assign footswitch** in the block editor still works.
  - THIS PRESET plays switch by switch: a preset switch with actions plays them, an empty one
    plays the ALL PRESETS switch. The new **Nothing** action keeps a switch empty in one preset.
    GIVE IT ITS OWN LAYOUT and REMOVE are gone.
  - Hybrid modes with Stomp are gone (Preset and Scene hybrids stay); a stored one plays the
    Custom mode. The Gig View stomp tiles and EDIT STOMP give way to the Custom tiles.
  - Mappings has no footswitch trigger. Its **Footswitches** row opens the Custom mode, where
    the footswitch mappings of a preset show and move with its next edit.
  - A Cortex Control Gig View stomp tile presses that switch of the current page.
  - The Remote Footswitch page and the phone app follow: no `presetLayout` command, and a
    `nothing` action.

- Extension programs (API 7) no longer run as root. A program runs as its own user (ID 2000)
  with no new privileges, in its data folder (`/media/p4/tetrad/program-data/<id>/`): it can
  write only there and in its own empty `/tmp` and `/dev/shm`, can read the unit's files (the
  Available row now says **Runs a program that can read the unit's files**), and cannot change
  Tetrad, the stock files or the settings. When it ends, every process that it started ends too
  ([docs/extensions.md](docs/extensions.md#ship-a-program)). The program also finds its data
  folder at `/mnt`, where qcDOOM keeps its saves and settings (`/mnt/.qcdoom.tar/`). With
  0.1.0-alpha.10, DOOM wrote them to the real `/mnt/.qcdoom.tar/` when the root partition let
  it; to keep them, copy that folder to `/media/p4/tetrad/program-data/tetrad.doom/`.
- Plugin licences fail closed: until the DSP reports the licences at boot, every plugin block
  deploys bypassed. Before, a deploy in that window had no licence gate.
- A DSP block's `placeholder` cannot be a plugin model: Tetrad uses the stock Gain block instead.
- Custom footswitch mode: a switch (its press, double press or combo) runs up to eight actions,
  in order. Each action has a mode with its values, as a mapping has: Set, Toggle, Momentary or
  Step for a parameter (values in the parameter's own units), Toggle, Momentary or Set for a
  bypass, the Tuner and Gig View, On press or Momentary for a Looper button. The editor lists the
  switch's actions under the switches; an action opens the Mappings Action, Mode and Values rows
  ([docs/footswitch-modes.md](docs/footswitch-modes.md#choose-the-actions)). The Remote
  Footswitch page and the phone app edit the actions the same way. Layouts from before read as
  before and are written in a new format (2) that older Tetrad builds do not read.
- Custom footswitch mode: a switch that selects a scene shows the scene's name from the loaded
  preset, with **Scene A** under it. A scene without a name shows **Scene A**, as before. A
  label that you type still comes first.

### Fixed

- In Scene mode, a press of footswitch A–H sends the switch's Preset MIDI Out messages again,
  so external MIDI gear follows the scene change. It sends nothing on the Tuner screen or with
  an overlay open.
- Extensions: a package or a program file larger than 1 MiB now downloads from a repository.
  Before, the install failed with "output of curl is larger than 1048576 bytes"
  ([docs/extensions.md](docs/extensions.md)).
- The Tuner flashed when there was no input: the last note came back for a moment about twice a
  second. With no input the DSP repeats its last pitch, and each repeat after the 500 ms idle
  timeout showed that note again. Now the note goes away after 500 ms and stays away until a new
  pitch comes in. Gig View with LIVE TUNER on had the same flash.
- Extensions (`controls.list`), the Mappings pages and Custom mode switch labels named every
  Neural Capture block "Eltron 30", the catalog name of the capture player. They now show the
  capture name, as the Grid does. A Stomp switch with no label also shows the capture name.
- Bluetooth (experimental): a device that pairs without LE Secure Connections no longer keeps
  the Tetrad app's PIN between connections ([docs/bluetooth.md](docs/bluetooth.md)).
- Overlord Synth editor: the ARPEGGIATOR note buttons and the OSCILLATOR on and wave buttons
  work, and they show the values of a loaded preset (for example the factory preset "Arp 1").
  The Parallax LOW, MID and HIGH buttons work too. The catalog hides these parameters, and the
  editors did not get them. Hidden parameters stay off the knob pages and the expression pedal
  targets (#41).
- Block parameter drop-downs (such as Arpeggio Delay SCALE) open a list of their options, as on
  stock. A tap on a row selects that option. Before, a tap only moved the parameter to its next
  option. This works on the parameter pages, the I/O and junction editors and the model editors.
  A sidechain **SOURCE** lists Off, Follow Input, the inputs and then the blocks before it, such
  as **Light (R1 C1)** (#39).
- Remote: a correct PIN no longer resets the count of wrong PINs, so an open Remote page does
  not keep the PIN from changing. After 30 wrong PINs Remote stops until you turn it off and on
  ([docs/remote.md](docs/remote.md#the-pin-and-your-network)).
- Boot: a read error on a stock firmware file at start-up no longer turns Tetrad off until a
  manual `arm`. It counts as one failed start, as other failures do
  ([docs/launcher.md](docs/launcher.md#exit-codes-of-tetrad-run)).
- Boot selector: a touched choice starts also when the boot splash could not be put back.
- Tetrad app: after the unit makes a new Remote PIN, the app stops its requests with the old
  PIN and asks for the new one. Edits that wait stop when the connection ends, a lost link no
  longer leaves the unit's preset and theme in the app, and a Bluetooth message over 64 KiB
  fails at once ([mobile/README.md](mobile/README.md)).
- Tetrad app: a reply that the app does not know, for example from another Tetrad version,
  gives the message "Update the app or Tetrad" and no longer a blank screen
  ([mobile/README.md](mobile/README.md)).
- Preset library: when a rename or a save fails part way, the library stays consistent. The
  stock files have the same bytes and are written in the same order as before.
- Backups: a restore of a large backup no longer reads the whole archive into memory, so it
  does not run out of memory on the unit.
- DSP: one DSP response ring with a bad record no longer stops the responses of the other
  rings.
- Settings: a small settings save no longer waits for every file system to sync, so the screen
  does not stop for it.
- Wi-Fi: when the first start of the Wi-Fi services fails, the next start works. Before, a
  second `wpa_supplicant` started and every later start failed.
- Wi-Fi: on a network with no internet, the internet recovery each 10 minutes no longer
  freezes the screen and the footswitches.
- Releases: a manual run of the release workflow no longer signs a build with the release key.
  Only a `v` tag and the nightly of `main` are signed ([docs/releases.md](docs/releases.md)).
- rusqlite is 0.41.1 (libsqlite3-sys 0.39.1), which fixes the advisory RUSTSEC-2026-0459.

## [0.1.0-alpha.10](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.10) (2026-11-02)

### Added

- Custom footswitch mode: a switch can have a double press (two presses within 300 ms by
  default), and two adjacent switches a combo (both pressed within 80 ms by default). **PRESS**,
  **DOUBLE** and **COMBO** in the editor, and **Runs on** on the Remote Footswitch page, choose
  which action you edit. Only a switch with a double press or a combo waits before its press
  runs. Settings → Device → **Double Press & Combo** chooses both times
  ([docs/footswitch-modes.md](docs/footswitch-modes.md)).
- Extension API 7: a package can bring a native program (`app` in the manifest), such as a game.
  Its page has a button that starts it. While it runs, the program has the screen and the
  footswitches, and Tetrad keeps the sound. Hold the screen for 2 seconds to quit. The program
  files are release assets that the package pins by SHA-256 (package format 4). Programs run
  with full access to the unit: the Available row says so before the install.
- DOOM 0.1.0 in the default extension repository (`extensions/doom`): the original qcDOOM binary
  by Thomas Van Iseghem with the shareware WAD, played with the footswitches.
- Bluetooth (experimental): Settings → Tetrad → Bluetooth turns on the Bluetooth radio of the unit's Wi-Fi chip,
  which stock CorOS does not use. A Mac, phone or tablet pairs with the unit (new devices only
  while the page is open) and uses it as a BLE MIDI device: notes, CCs, program changes and
  SysEx in, and the unit's MIDI out, but no MIDI clock. Host mode and MIDI over Bluetooth are
  switches on the page; FORGET removes a pairing. The support file has a `bluetooth.txt` with
  the switches, the state and the name of each paired device (or its address when it has no
  name). It never has the keys ([docs/bluetooth.md](docs/bluetooth.md)).
- Remote has new pages ([docs/remote.md](docs/remote.md)), in a sidebar with the groups Library,
  Controls, Unit and Extensions:
  - **IRs**: the IR library under the upload box. Search, folders, rename, delete, put an IR in
    a folder or take it out, the folder that new IRs go to, and new folders.
  - **Mappings**: the mappings of the loaded preset and the global ones, edited as on the unit,
    with Learn.
  - **Footswitch**: the layouts of the Custom footswitch mode, edited as in Gig View.
  - **Backup**: download a backup of the user data (the stock backup set), or send one to
    restore. The restore starts only from a touch on RESTORE on the unit.
  - **Themes**: every theme with its colours, **Use**, and an editor for theme files with a
    preview. The unit checks a theme with the rules of a file on the card.
  - **Notices**: the recent notices of the unit, without the serial, tokens or account names.
  - **Manage**: the extensions as on Settings → Tetrad → Extensions: on and off, settings,
    commands, updates, retry, remove, and installs from the trusted repositories.
- Remote: **Support file** and **Change PIN** are at the top of every page.
- Settings → Tetrad → Remote (and Send Report) shows a QR code. A phone that scans it opens the
  page with the PIN.
- Tetrad Link: a Bluetooth service for the Tetrad app, with every request of the Remote page's
  API, behind an App PIN that the Bluetooth page shows. The unit remembers each phone that gave
  it ([docs/bluetooth.md](docs/bluetooth.md)).
- The Tetrad phone app (`mobile/`): the Rig, Library, Control and Unit tabs. Over Wi-Fi it does
  what the Remote page does (tested on a unit). Over Bluetooth it uses the Tetrad Link
  (experimental; not tested on a unit). The Rig editor needs Link protocol 2, which the unit
  does not have yet. The demo unit in the app has every feature
  ([mobile/README.md](mobile/README.md)).
- Extension API 8: the `ble` capability. `ctx.ble.onMessage` answers the Tetrad app over
  Bluetooth, and `scope.ble.notify` pushes a value to it. Hosts before API 8 skip these packages.

### Changed

- Tetrad starts sooner and draws faster. On the test unit, the time from `tetrad run` to the
  first loop pass went from 35.0 s to 27.2 s. A frame in a touch tour went from 21.9 ms to
  11.3 ms. The screen, the sound and the files stay the same.
- The README shows the Tetrad logo and a link to the Discord server.
- The default extension repository has one home, `JudahZF/tetrad-extensions`: this repository no
  longer keeps a copy of its catalog and packages. `scripts/fetch-extensions.sh` downloads them,
  for the tests (CI checks that the published packages still decode and run) and for a publish.
- `tetrad-ext catalog` checks the program files of new packages only, so a checkout without the
  files of a published program can sign the catalog.
- `scripts/install.sh`: when the binary is not the 32-bit ARM build (for example from a plain
  `cargo build --release`), the error now gives the `qc-dev/build-arm.sh` command. The build
  guides tell the host build and the device build apart.

### Fixed

- Tuner: the ring stays in the middle of the line. Only the dot moves with the pitch. The dot
  is red, and it turns green when the note is in tune. At -50 and +50 cents the dot stays
  whole on the screen (#47, thanks Rick Peters).

## [0.1.0-alpha.9](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.9) (2026-10-28)

### Added

- Neural Amp Modeler A2 0.1.0: a new extension that plays NAM A2 models from
  `/media/p4/tetrad/assets/tetrad.nam-a2/` as Guitar Amplifier blocks ("NAM A2 …"). An A2 file
  holds two sizes; it plays A2-Lite (an estimated 29% of a DSP core, 112 KB of DSP memory).
  A2-Full needs more DSP memory and CPU than one core has. Its blocks match NeuralAmpModelerCore
  v0.6.0 within 2e-6 of the peak.
- qcdsp networks: a leaky ReLU activation (`{ leakyRelu: slope }` in the extension SDK, slope
  0 to 1).
- Extension API 5: the leaky ReLU activation. Hosts before API 5 do not offer API 5 packages, so
  they keep Neural Amp Modeler 0.3.1 and do not see Neural Amp Modeler A2.
- Block list: an Extensions row after the stock categories lists every block from an
  extension, with its category. The row shows when an extension block is installed. The blocks
  also stay in the list of their own category.
- Support file: the Remote page has a Download button for a `.zip` with versions, licence
  states, the loaded preset's blocks, extensions, recent notices and the last 5 boot logs, for
  bug reports. It holds no passwords, tokens or presets. Settings → Support → Send Report shows
  how to get it ([docs/support.md](docs/support.md)).
- Notices in the boot log start with the time of day (UTC) once the clock is set.
- Settings has a Tetrad group. An extension that is on and has settings adds a row with its
  name there; the row opens the extension's settings.
- Remote: a **Show PIN in menu** switch (off by default). While Remote runs and the switch is
  on, the first row of the ⋮ menu shows the PIN as `Remote #1234`; a tap opens the Remote page.
  The switch is saved in `remote.json`. The Remote page now scrolls (#22, thanks Rick Peters).
- Settings → Tetrad → Boot Selector: a **Show at boot** switch turns the boot selector on or
  off from the next boot, as `tetrad-launcher.sh chooser on|off` does.
- Remote: an extension that makes blocks from asset files (the NAM models) has a Files page.
  It uploads and deletes files and shows what the extension made of each file. A new block
  shows without a restart (#23, thanks Rick Peters).
- Extension API 6: the `remote` capability. An extension packs `remote.html` (package format 3)
  and gets its own page on the Remote page, in a sandboxed frame
  ([docs/extensions.md](docs/extensions.md)) (#24, thanks Rick Peters).
- Dev builds (the `dev` feature, never in a release): a **Tetrad dev** boot entry and a perf
  log line (#25). A dev build updates over Wi-Fi from the Remote page or with
  `scripts/dev-update.sh`, and `TETRAD_RELEASE_PUBKEY` gives a build its own signing key
  ([docs/development.md](docs/development.md#your-own-updates)) (#26, thanks Rick Peters).

### Changed

- Remote: the pages are in a sidebar (Library, Extensions, Developer). On a narrow screen the
  sidebar is a row of buttons (#24, thanks Rick Peters).
- Scrolling: a drag draws up to 50 frames per second (about 25 before), a quick flick keeps a
  list moving, and the idle loop uses less CPU (#19, thanks Rick Peters).
- The block picker and Plugin Presets hide the plugins that you have no licence for. A plugin
  that waits for activation stays (#28).
- Tetrad Updates, Appearance, Extensions and Remote moved from Settings → System to the new
  Settings → Tetrad group.
- Settings → Support → Send Report shows the Remote switch, address and PIN to get the support
  file. Before, SEND REPORT showed "Sending report..." and then was refused.
- Neural Amp Modeler is now Neural Amp Modeler A1 (0.4.0), with blocks named "NAM A1 …". It
  reads per-layer kernel sizes and activations, LeakyReLU and convolutional heads, and points
  A2 files to Neural Amp Modeler A2.
- Neural Amp Modeler A1 0.5.0 and Neural Amp Modeler A2 0.2.0: each block has the controls of
  the NAM plugin: Input (0 to 10), Bass, Mid and Treble (the plugin's tone stack, 5 is flat)
  and Output (-40 to +40 dB). Before, a block had only Input and Output (0 to 4). A preset
  saved with an older version loads wrong values for these knobs: set the knobs of its NAM
  blocks again (#21, thanks Rick Peters).
- The default extension repository has Neural Amp Modeler A1 0.5.0 and A2 0.2.0 (API 5, tag
  `extensions-2026-10-27`). A1 0.4.0 and A2 0.1.0 were not published.

### Fixed

- A preset with a Petrucci Wah you do not own made the unit restart ("Something went wrong")
  at the next block edit or preset change: the DSP never finished clearing that block. Stock
  CorOS 4.1.1 does the same. A block of a plugin you have no licence for now stays on the grid
  with its lock but loads nothing on the DSP; it loads when you get the licence. Edits to it
  are kept in the preset (#17, thanks Rick Peters).
- Some factory plugin presets did not load ("model ID 4294967295 is not in the catalog"). They
  load now (#29).
- With LIVE TUNER on, the outputs stayed muted after you closed the Tuner (or a MIDI message
  turned it off), until the setting changed. Now the mute follows the Tuner screen (#30, thanks
  Rick Peters).

## [0.1.0-alpha.8](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.8) (2026-10-25)

### Fixed

- The touch screen did nothing on units with the ILI2130 touch controller, while the
  footswitches and knobs worked. This controller sends only positions, with no touch, pressure
  or tracking id events, so every touch read as a lift. Tetrad now reads such a frame with a
  position as a press and an empty frame as the release (#16, thanks Rick Peters).

## [0.1.0-alpha.7](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.7) (2026-10-24)

### Added

- Presets: the preset ⋮ menu has Copy, and Copy and Move open one page with every setlist you
  can write and all slots of the chosen one. An empty slot takes the preset at once; an
  occupied slot asks to OVERWRITE it (or SWAP, for a move inside the same setlist). Move
  before only changed the slot inside the open setlist.
- Mapping modes: each mapping chooses how its trigger's value drives the action. A parameter
  can be Set, Toggle (between two values), Momentary (held, then back to the value from before),
  Step (up or down by an amount, stop or wrap), Follow (a CC sets the value) or Relative (an
  endless encoder steps it). Bypass, the tuner and Gig View can toggle, switch while held, be
  set on or off, or follow a CC. Values show in the parameter's own units (docs/mappings.md).
- CC window: every CC mapping has a Low and a High (0–127). A press mode presses when the CC
  enters the window and releases when it leaves; Follow maps the window to its Min and Max.
  Several rows on one CC with their own windows map CC values to exact values.
- Pickup for Follow: the parameter waits until the knob reaches its value, then follows.
- The Values page of a CC mapping shows the window, the map and the CC's last value.
- Footswitch releases, note-offs and extension releases (`pressed: false`) reach Mappings.
  MIDI Mapper 0.3.0 sends note-offs as releases.
- Extension API 3: trigger firings can carry `pressed: false` (a release). Builds before API 3
  do not install API 3 packages, so they keep MIDI Mapper 0.2.0.
- Custom footswitch mode (docs/footswitch-modes.md): an extension can add a fourth footswitch
  mode with 1 to 4 pages of ten switches (A–D and Down over E–H and Tap). Each switch runs one
  action: a Mappings system action, a page change, a block bypass (toggle or momentary) or
  parameter, Load preset, its own Send MIDI messages, or a command of a running extension.
  Tetrad runs the switches, paints their LEDs and shows the page in Gig View; an editor (Gig
  View → EDIT) sets the actions, labels and colours. In the mode, Bank Up goes to the next mode
  (a hold opens the tuner). The mode joins the end of the mode cycle, comes back after a
  restart and is saved in `/media/p4/tetrad/footswitch-modes/` and
  `/media/p4/tetrad/footswitch-mode.json`. COPY, MOVE and COPY PAGE copy or swap switches and
  pages; Preset → Choose a preset picks any preset of a setlist; THIS PRESET gives a preset its
  own layout, saved in the preset (field 7003) and played while it is loaded.
- Extension API 4: `footswitchMode` in the manifest (data only, no capability). Hosts before API
  4 do not offer such packages.
- The Custom Footswitch Mode extension (`extensions/custom-footswitch`, 0.1.0): a 4-page Custom
  mode, no code.
- Mappings: the SYSTEM actions Mode → Custom mode, the Custom mode's pages, and a press of each
  of its switches, so MIDI controls the mode.

### Changed

- A CC mapped to a scene, preset, mode or tap tempo runs once when it enters its window, not on
  every message of 64 or more.

## [0.1.0-alpha.6](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.6) (2026-10-24)

### Added

- Sweep Synth extension (`tetrad.sweep-synth` 0.1.0): two mono DSP blocks in the Synth list,
  Sweep Synth and Bass Sweep Synth, at about half the CPU of the stereo synth. DSP Examples
  0.3.0 drops its synth, so a unit with both extensions does not show it twice.

### Fixed

- Analog inputs were silent when the unit booted straight into Tetrad: the tuner showed no
  signal and nothing played. Stock ZenUI loads the codec kernel module itself
  (`zencodec_cs4385_cs5364`, or `zencodec_es9017_es9826` on QC-007 and the mini), and that module
  sets up the ADC and DAC. Tetrad now loads it at start. Earlier hardware tests passed only because
  stock had booted first and loaded it.

## [0.1.0-alpha.5](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.5) (2026-10-23)

### Added

- Settings → System → Extensions warns when one extension is on from two repositories: its
  Available row says "Also installed from …", the install message asks to keep one on, and both
  Installed rows say "Also on from …" until one is off. Two installations add the same blocks
  and themes twice.
- Themes (Settings → System → Appearance): pick the UI colours. The built-in themes are Stock
  (the default, pixel for pixel the old look), Stage High Contrast, Slate and Ember. Tetrad
  also reads theme files from `/media/p4/tetrad/themes/`, and extensions can add themes in
  their manifest. Themes are dark only and must pass contrast checks. Block colours, scene
  colours, LEDs, the boot menu and Recovery do not change (docs/themes.md).
- Theme-only extensions: a manifest with `themes` and no capabilities, settings or commands
  packs without a module, and Tetrad runs nothing for it (docs/extensions.md#ship-themes).
- Remote (Settings → System → Remote): a web page on the unit to add IRs from a browser on the
  same Wi-Fi, behind a 4-digit PIN that the page shows. The browser converts each WAV or AIFF to
  the stock IR format (mono, 48 kHz, first 1,024 samples); the unit imports it into the IR
  saving destination as Cortex Control does. The on/off setting is in
  `/media/p4/tetrad/remote.json` (docs/remote.md).
- The application can show a toast (`UiSnapshot::toast`); Remote shows "IR added" with it.
- DSP blocks in extensions (experimental): a package can bring qcdsp graphs. Tetrad validates
  each graph, compiles it on the unit against the stock Volume framework of the unit's own
  firmware and deploys it like a stock model, on any DSP core. The blocks show in the block
  list of their category and on the extension's page with their CPU. A package never brings DSP
  machine code (docs/extensions.md, "DSP blocks").
- Presets with DSP blocks: a save writes the package's stock placeholder in the slot (default:
  Gain at 0 dB) and a record in the Tetrad field 7002. Stock CorOS loads and plays the
  placeholder; Tetrad puts the DSP block back when it is installed.
- Extension API 2: `blocks` in the manifest, the `blocks` capability, `ctx.blocks.provide` and
  `ctx.blocks.builder()` to build a block from an asset file, package format 2 (up to 4 MiB),
  a 32 MiB JavaScript heap. `tetrad-ext init --blocks`, `check` (block CPU and memory) and
  `preview` (run a block on a WAV file).
- Neural Amp Modeler 0.3.1: plays NAM LSTM and WaveNet models from
  `/media/p4/tetrad/assets/tetrad.nam/` as Guitar Amplifier blocks, including the NAM trainer's
  nano, feather and lite sizes (on the test unit below 25%, about 48% and 75% of a DSP core). Its
  blocks match NeuralAmpModelerCore (within 2e-3 of the peak). The trainer's standard size needs
  more DSP memory than one core has and is refused.
- qcdsp IR 3 networks: channel buffers with gain, dilated convolution, tanh/hardtanh/relu, add and
  copy, before the graph (`dsp.network()` in the extension SDK). The DSP runs them over each
  32-sample call in SIMD kernels: two output channels per instruction, weights in the PM heap,
  convolution history in circular rings. On the unit a lite WaveNet matched its host reference
  within 1e-5.
- DSP Examples 0.2.0: eight qcdsp example blocks (gain, two drives, tremolo, slapback, a 187 ms
  echo from the DSP heap, envelope filter, micro synth) to try DSP blocks on a unit.
- DSP blocks larger than 32 KB get their memory from the DSP core's heap when they start
  (qcdsp arenas): the DM heap when the block fits it, else the SD heap (DDR). The catalogue
  charges the exact heap figures, and the CPU estimate charges the measured cost of DDR access.
- Tested on a unit over USB audio: the blocks match their host references, a preset with a DSP
  block loads in stock CorOS with its placeholder and comes back in Tetrad, and 100 redeploys of
  an arena block leave the heap unchanged. A 512 KB SD arena block starts on cores 2, 3 and 4
  and matches its host reference.
- qcdsp IR 2: `div`, `recip`, `tanh`, `sigmoid` and mono blocks.
- Tetrad over USB (docs/usb.md): the `tetrad-usb` tool shows the Tetrad version, saves a
  screenshot, prints the recent notices and sends a signed Tetrad release to the unit over the
  USB cable. UPDATE TETRAD on the unit then installs it, also without the internet. The link
  shares the HID interface with Cortex Control; both run at the same time.
- Extensions: the `usb` capability and `ctx.usb.onMessage` answer JSON messages from a computer
  (`tetrad-usb ext`), so an extension can add its own USB features.
- USB MIDI sends and receives every MIDI kind, SysEx included. Before, only CC, PC and the clock
  went out over USB.

### Changed

- qcdsp's CPU estimate counts instructions (one per cycle) instead of 16-bit parcels; the
  catalogue figure still doubles it.

### Fixed

- DSP Diagnostics: the heap cell (`DM:a/PM:b/SD:c`) was cut off. The DM, PM and SD heaps now
  have one row each.

## [0.1.0-alpha.4](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.4) (2026-10-22)

### Added

- Tetrad Updates (Settings → System → Tetrad Updates): CHECK TETRAD finds the newest Tetrad
  release on GitHub, and UPDATE TETRAD downloads it, checks the Ed25519 signature of its
  manifest, the SHA-256 values and the CorOS support, arms it and restarts the unit. CorOS does
  not change. The page follows CorOS Updates in Settings → System (docs/updates.md).
- Releases publish `tetrad-update.json`, its signature (secret `TETRAD_RELEASE_KEY`) and the
  three launcher scripts for Tetrad Updates. The release workflow stops when the tag is not the
  version in `Cargo.toml` or the secret is not the pinned release key.

### Changed

- The stock Updates page is now CorOS Updates, and its buttons are DOWNLOAD COROS and UPDATE
  COROS, so they differ from UPDATE TETRAD.

## [0.1.0-alpha.3](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.3) (2026-10-20)

### Added

- Mappings (Grid ⋮ → Mappings, replacing Preset MIDI Out): one page for what footswitches,
  expression pedals, MIDI CCs and notes, preset loads and extensions do. Actions: preset and
  scene steps, tuner, tap tempo, footswitch modes, Gig View, Looper buttons, block bypass and
  parameters, and Send MIDI. THIS PRESET mappings are saved in the preset; GLOBAL mappings in
  `/media/p4/tetrad/mappings.json`. Stomp assignments, expression links and Preset MIDI Out
  lists show as rows and stay stock data. LEARN takes the next free MIDI message
  (docs/mappings.md).
- Extensions (Settings → System → Extensions): TypeScript extensions in a confined runner
  process, installed from Ed25519-signed GitHub repositories with trust on first use. The
  default repository is JudahZF/tetrad-extensions. An SDK (`tetrad.d.ts`) and the `tetrad-ext`
  command build, package, sign and stage extensions (docs/extensions.md).
- MIDI Mapper 0.2.0, the first extension: reserves a second MIDI channel and offers its CCs,
  notes and program changes as Mappings triggers.

### Changed

- README: written for players, with images of the UI. The build, test, corpus and project
  layout sections moved to docs/development.md.
- `render_owned readme <dir>` writes the README images (`docs/images/`) as PNG. The PNG encoder
  moved from `tetrad-app` to `tetrad-ui` (`tetrad_ui::png`).
- The release archive has the README images (`docs/images/`).

### Fixed

- `render_owned`: the `gig`, `gigpreset`, `stomp`, `account`, `picker` and `draft` views rendered
  the Grid or the scene menu. They used controls that do nothing on that screen. The `block`
  view released its press before the long press, and now shows the block menu.

## [0.1.0-alpha.2](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.2) (2026-10-18)

### Added

- Wi-Fi recovery: when the internet probe finds the internet lost on a link that had it, Tetrad
  renews the DHCP lease after 60 s, sends `REASSOCIATE` after 120 s, and resets the interface
  after 180 s and then every 10 min, until a probe connects (docs/architecture.md). Before, a
  link that stayed associated but passed no traffic needed a restart.
- The DHCP log line has the lease time.
- The `qcdsp` submodule accepts CorOS 4.1.0 and 4.1.1 for custom blocks (`qc-deploy --pin` now takes
  only the two per-unit kernel hashes).

### Changed

- `scripts/bringup/tetrad-host.sh`: `TD_SETLIST` selects the setlist that `presets` copies from
  (default "Tetrad Test").
- CI runs rustdoc with `-D warnings` and caches the Cargo build (`Swatinem/rust-cache`).
- README: the corpus tests of the `qcdsp` submodule use the same `QC_CORPUS_DIR` layout. The
  README and docs/install.md link to the GitHub releases.

### Fixed

- `tetrad bringup` takes the process name `ZenUI` before it hashes the stock firmware, as
  `tetrad run` does. Before, the hash took about 6 s on the unit and ZenWatchdog restarted the
  unit during every bring-up stage.
- Rustdoc warnings: links from public docs to private items, and a string that rustdoc read as
  an HTML tag.

## [0.1.0-alpha.1](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0-alpha.1) (2026-10-18)

The first public alpha. Tested on one original (non-ESS) Quad Cortex with CorOS 4.1.0 and 4.1.1.

### Added

- `tetrad run`: the device program. It boots the stock SHARC firmware, deploys presets in the
  stock order and runs the touch UI, footswitches, expression pedals, MIDI, Cortex Control, Wi-Fi
  and cloud services.
- A block driver for every stock model except the Looper. The drivers read their tables from
  the stock files on the unit.
- The boot launcher with a one-line boot hook, a start counter that falls back to stock CorOS
  after three failed starts, and `tetrad-launcher.sh` commands to arm, disarm and remove it.
- The boot selector: CorOS or Tetrad on the screen at each boot, with a saved default.
- On-device CorOS updates that keep the boot hook and the SSH keys (`tetrad-update.sh`), and the
  first-boot rule for a new CorOS root.
- Firmware profiles for CorOS 4.1.0 and 4.1.1.
- Five owned SHARC DSP blocks (experimental, bring-up mode only).
- The `tetrad-cli` command-line tool for offline inspection of local files.
- `scripts/install.sh`: install, update, status, disable, enable and uninstall over root SSH,
  and `scripts/qc-ssh-proxy.py` for the unit's OpenSSH 6.7.
- Host test suite with synthetic data, and the device build with the public toolchain in
  `qc-dev` ([tetrad-toolchain](https://github.com/JudahZF/tetrad-toolchain): Rust, zig and
  cargo-zigbuild, glibc 2.18 symbols).
- GitHub workflows: host checks (`ci.yml`) and the release build (`release.yml`).

### Changed

- The project name is Tetrad. The old working name was zen-rs: the crates are now `tetrad-*`,
  the device binary `tetrad`, the folder on the unit `/media/p4/tetrad` and the launcher
  scripts `tetrad-*.sh`. The UI process keeps the stock name `ZenUI` (see docs/launcher.md).
- `install` and `update` move a zen-rs installation to Tetrad (docs/install.md, "Migrating from
  zen-rs").
- The names that Tetrad writes on the unit: the `zenui.db` table `tetrad_capture_quarantine`,
  the capture copy suffixes `.tetrad-local` and `.tetrad-converted`, and the temporary marker
  `.tetrad-tmp-`. Tetrad renames the zen-rs names at its first start.
