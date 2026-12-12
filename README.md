<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/tetrad-lockup.svg">
    <img src="docs/brand/tetrad-lockup-light.svg" width="300" alt="Tetrad">
  </picture>
</h1>

<p align="center">An open, community-built touch UI for the Neural DSP Quad Cortex.</p>

<p align="center">
  <a href="https://github.com/JudahZF/tetrad/releases"><img alt="Release" src="https://img.shields.io/github/v/release/JudahZF/tetrad?include_prereleases&sort=semver&filter=v*&label=release"></a>
  <img alt="CorOS 4.1.0, 4.1.1 and 4.2.0" src="https://img.shields.io/badge/CorOS-4.1.0%20%C2%B7%204.1.1%20%C2%B7%204.2.0-007ec6">
  <a href="LICENSE"><img alt="Licence: GPL-3.0-or-later" src="https://img.shields.io/badge/licence-GPL--3.0--or--later-4c1"></a>
  <a href="https://discord.gg/m8qP7RnuP"><img alt="Discord" src="https://img.shields.io/badge/chat-Discord-5865F2?logo=discord&logoColor=white"></a>
</p>

<p align="center">
  <img src="docs/images/grid.png" width="800" alt="The Tetrad Grid view: a preset with its signal chain on two rows">
</p>

Tetrad replaces the touch UI of your Quad Cortex with a new one, written from scratch in Rust.
The stock UI program (ZenUI) stays installed. Tetrad keeps the stock Linux kernel, drivers,
bootloader and DSP firmware, and it reads the stock data files from your own unit at run time.
Your presets sound the same. At every boot you choose Tetrad or stock CorOS.

> [!WARNING]
> Tetrad comes with no warranty. You use it at your own risk. It is not made, endorsed or
> supported by Neural DSP Technologies. Read [Before you install](#before-you-install) first.

## What it looks like

<table>
  <tr>
    <td width="50%"><img src="docs/images/block-editor.png" alt="The block editor of an amp, with its knobs"><br>Edit each block with the screen or the knobs.</td>
    <td width="50%"><img src="docs/images/gig.png" alt="Gig view with eight named scenes"><br>Gig view: large scene buttons for the stage.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/presets.png" alt="The preset browser with setlists"><br>Presets, setlists, downloads and cloud presets.</td>
    <td width="50%"><img src="docs/images/looper.png" alt="The Looper"><br>The Looper, with overdub, reverse and half speed.</td>
  </tr>
</table>

## What works

- **Your sound, unchanged.** Tetrad starts the stock DSP firmware and loads presets as stock
  does. It has a driver for every stock model except the Looper block.
- **The touch UI.** The Grid, Gig and Stomp views, the preset and capture browsers, the
  block editors, settings, dialogs and keypads, in the stock look.
- **Play live.** Footswitches, stomp and scene modes, scene copy, bank changes, expression
  pedals, tempo and tap tempo, the tuner, the metronome and the Looper.
- **Presets and scenes.** Save as into any slot of any setlist, or into a new setlist. Choose
  a scene from the Grid or Gig View, and give each scene a name and a colour. See
  [docs/presets.md](docs/presets.md).
- **Pedal Tuner.** Rock an expression pedal to the heel to open the tuner, and forward to close
  it. See [docs/pedal-tuner.md](docs/pedal-tuner.md).
- **MIDI.** DIN and USB MIDI in and out, program changes, MIDI clock and Preset MIDI Out. Set
  the pedal on each MIDI channel, and Send MIDI says what a CC does on it
  ([docs/mappings.md](docs/mappings.md#pedals-on-your-midi-channels)).
- **Mappings.** One page (⋮ → Mappings and MIDI Out) for what pedals, MIDI messages and extensions do:
  scenes, presets, tuner, tap tempo, Looper, block bypass and parameters, and Send MIDI. See
  [docs/mappings.md](docs/mappings.md).
- **Custom footswitch mode.** Custom takes the place of Stomp mode: four pages of ten switches
  (A–D, Down, E–H, Tap). Each switch runs up to eight actions on a press, and it can also run a
  double press and a combo with a switch next to it. An action is a scene, preset, block, MIDI
  message, system command, page change or extension command, with a mode as on the Mappings
  page. Page 1 plays the preset's Stomp assignments, so stock presets work as before. See
  [docs/footswitch-modes.md](docs/footswitch-modes.md).
- **Themes.** Choose the colours of the UI in Settings → Tetrad → Appearance: Stock, Stage
  High Contrast, Slate, Ember, or your own theme files and extension themes. See
  [docs/themes.md](docs/themes.md).
- **Extensions.** Install extensions from signed GitHub repositories
  (Settings → Tetrad → Extensions). A TypeScript program, such as MIDI Mapper, adds a second
  MIDI channel. A native program, such as DOOM, can take the screen. You allow the access of
  each extension on the unit. Extensions use SDK v2 (extension API 10). See
  [docs/extensions.md](docs/extensions.md).
- **DSP blocks (experimental).** Extensions can add DSP blocks that Tetrad compiles for the
  DSP, such as Neural Amp Modeler A1 for NAM LSTM and WaveNet models (up to the trainer's lite
  size) and Neural Amp Modeler A2 for NAM A2 models (A2-Lite). Presets keep a stock block in
  their slot,
  so stock CorOS still loads them. See [DSP blocks](docs/extensions.md#dsp-blocks).
- **Cortex Control.** Connect the desktop app over USB to change settings and the Global EQ,
  browse files, make backups and update CorOS.
- **Wi-Fi and cloud.** Sign in, download and upload presets, and back up to the cloud or to the
  unit.
- **Remote.** Use a browser on the same Wi-Fi to manage IRs, mappings, Custom footswitch
  layouts, backups, themes, notices and extensions. Open the address that the unit shows
  (Settings → Tetrad → Remote) and enter the PIN, or scan the QR code. See
  [docs/remote.md](docs/remote.md).
- **Tetrad app.** The app in `mobile/` does what Remote does. Wi-Fi is tested on a unit.
  Bluetooth is experimental and is not tested on a unit. Preset editing needs a later link
  on the unit. The demo unit in the app has it. See [mobile/README.md](mobile/README.md).
- **Support file.** For a bug report, download a `.zip` with versions, licence states, the
  loaded preset's blocks and recent logs from the Remote page. It holds no passwords, tokens,
  presets or Bluetooth pairing keys. See [docs/support.md](docs/support.md).
- **Bluetooth MIDI (experimental).** The unit's own Bluetooth radio, which stock CorOS does not use, works as a
  BLE MIDI device (Settings → Tetrad → Bluetooth). Only one Linux computer is tested. See
  [docs/bluetooth.md](docs/bluetooth.md).
- **Tetrad over USB.** The `tetrad-usb` tool installs Tetrad on a stock unit, sends a Tetrad
  release to a unit that runs Tetrad and takes screenshots, all over the USB cable. See
  [docs/usb.md](docs/usb.md).
- **Tetrad updates.** Update Tetrad from the touchscreen (Settings → Tetrad → Tetrad Updates).
  CorOS does not change. See [docs/updates.md](docs/updates.md#tetrad-updates). Stable
  releases have `v` tags; the untested `nightly` build of `main` is for testers
  ([docs/releases.md](docs/releases.md)).
- **CorOS updates.** Update CorOS from the touchscreen (Settings → System → CorOS Updates). Tetrad
  stays installed. See [docs/updates.md](docs/updates.md).
- **Neural Capture.** The capture screens and steps are there. Capture training on the unit is
  not tested.

Tested on one original Quad Cortex with CorOS 4.1.0, 4.1.1 and 4.2.0, including a 61 minute
session with Cortex Control on 4.1.x. See [Known gaps](#known-gaps) for what is not tested.

## Install

You need an original Quad Cortex with CorOS 4.1.0, 4.1.1 or 4.2.0
([4.2.0 compatibility](docs/coros-4.2.md)). Only the unit without the ESS codec
is tested, so install only on that unit. The USB install stops when the unit reports the ESS
codec or a Quad Cortex mini. Read [Before you install](#before-you-install) first. There are
two ways to install.

### Over USB

You do not open the unit and you do not need SSH. You build the `tetrad-usb` tool on a computer
with Rust 1.95 or later.

1. **Build the tool.** Get the repository with its submodules and build `tetrad-usb`:

   ```sh
   git clone --recurse-submodules https://github.com/JudahZF/tetrad
   cd tetrad
   cargo build --locked --release -p tetrad-usb --features stock-bootstrap
   ```

   On Linux the build needs `libudev`, and your user needs access to the `/dev/hidraw*` node of
   the unit ([docs/usb.md](docs/usb.md#the-tetrad-usb-tool)).
2. **Install.** Connect the unit with the USB cable, close Cortex Control and run:

   ```sh
   target/release/tetrad-usb bootstrap
   ```

   It downloads the latest stable release, checks its signature and sends it to the unit (about
   8 minutes). The stock updater on the unit then stops with **error code 212**. This is
   expected.
3. **Restart and choose.** Restart the unit and touch **Tetrad** on the boot screen.

The full guide is [docs/usb.md](docs/usb.md#install-tetrad-on-a-stock-unit-over-usb). It also
has the desktop app `tetrad-installer`, which does the same steps in a window.

### Over SSH

1. **Check your unit.** You need root SSH access to it. Tetrad does not give you this access.
2. **Download and install.** Download `tetrad-<version>-armv7.tar.gz` of a `v` release (not
   `nightly`) from [Releases](https://github.com/JudahZF/tetrad/releases) and unpack it. In its folder, run:

   ```sh
   scripts/install.sh --host qc install
   ```

   `qc` is the SSH host of your unit (see [Set up SSH](docs/install.md#2-set-up-ssh)).
3. **Restart and choose.** Touch **Tetrad** on the boot screen.

The full guide is [docs/install.md](docs/install.md). It also tells you how to update, turn off
and remove Tetrad. A unit with zen-rs (the old working name of Tetrad): see
[Migrating from zen-rs](docs/install.md#migrating-from-zen-rs).

## Go back to CorOS at any time

<table>
  <tr>
    <td width="50%"><img src="docs/images/boot-selector.png" alt="The boot selector with two buttons, CorOS and Tetrad"></td>
    <td>At every boot this screen shows for 5 seconds. Touch <b>CorOS</b> to start the stock UI.
    Without a touch, your last choice starts. If Tetrad fails to start three times in a row, the
    unit starts CorOS by itself.</td>
  </tr>
</table>

Each of these steps puts stock CorOS back. Use the first one that works.

1. **Pick CorOS on the boot selector.** Touch "CorOS" during the 5 second countdown. Tetrad
   saves the choice, so the next boots also start CorOS.
2. **Disarm over SSH.** Run `sh /media/p4/tetrad/launcher/tetrad-launcher.sh disarm` on the unit
   and restart it. The hook stays, but it starts stock ZenUI. After a USB install, first turn
   on SSH in Settings → Tetrad → SSH.
3. **Let the start counter act.** When Tetrad fails before its start-up ends three times in a
   row, the next boot starts stock and stays stock. A power cut during the start-up also counts.
4. **Remove the hook.** Run `tetrad-launcher.sh disarm`, then `tetrad-launcher.sh remove-hook`. The
   init script is then the CorOS original again.
5. **Use the SD card.** On a computer, open partition 4 (ext4) and delete
   `tetrad/launcher/select`. The hook then starts stock ZenUI.
6. **Roll back a CorOS update.** The unit keeps the previous CorOS on the other root partition.
   The boot partition (p3) holds one empty file, `one` or `two`, that selects the root
   partition. Change that file to the other name and restart. This step is not tested on a unit.
   See [docs/updates.md](docs/updates.md#roll-back).

Details: [docs/launcher.md](docs/launcher.md#recovery).

## Before you install

- **It changes the boot.** The installer changes one line in `/etc/init.d/S80drvinit` on the
  unit. Removing the hook puts back the original file byte for byte.
- **The SSH install needs root SSH access** to the unit. Tetrad does not give you this access.
  The USB install does not need it.
- **It can void your warranty.** Neural DSP does not support modified units.
- **There is no warranty.** Tetrad is free software, provided "as is". You use it at your own
  risk. The authors are not liable for a damaged or unusable unit, lost presets or other loss.
  See sections 15 and 16 of the [LICENSE](LICENSE).
- **A bug can still happen.** It can stop audio, lose a setting or need a recovery from the SD
  card. Make a backup first: [docs/backup.md](docs/backup.md) tells you how to back up and
  recover your unit.
- **No stock files are included.** Tetrad reads the stock firmware files, data and device keys
  from your unit at run time. This repository contains no Neural DSP code, firmware, assets or
  keys.
- **A bad CorOS update needs manual steps.** No automatic fall-back is known if a CorOS update
  writes a bad root partition. Only step 6 of the recovery steps above brings the unit back.

## Plugin licences

Tetrad respects the plugin licences of Neural DSP, as stock CorOS does. A plugin's blocks play
only when the unit reports a licence and an activation for that plugin. A block of a plugin
without a licence stays on the grid with a lock and plays bypassed, and Tetrad loads no DSP code
for it. The block list hides the plugins that the unit has no licence for, and says how many it
hid. To get a licence, get the plugin on your Neural DSP account, sign in on the unit
(Settings → My Account), then update the licences in Cortex Control.

We do not help anyone bypass these licences:

- We close pull requests and issues that bypass, disable or weaken a licence check.
- We remove extensions that do so from the default repository, and a release revokes the
  signing key of a repository that ships one ([rules](docs/extensions.md#rules)).
- We remove posts that share bypass builds or patches from the issues, discussions and Discord.
- We give no support to builds that bypass licences ([release builds only](docs/support.md#release-builds-only)).
- A build that bypasses licences must not use the name Tetrad or its logo
  ([TRADEMARKS.md](TRADEMARKS.md)).

To report a bypass build or package, open an issue or write to us on Discord.

## Known gaps

- Only one unit type is tested: the original Quad Cortex without the ESS codec. The ESS codec
  and the Quad Cortex mini paths exist in code but have no hardware test.
- CorOS 4.1.0 and 4.1.1 are tested on hardware. CorOS 4.2.0 boot, USB, DSP pack loading
  and user preset loading are tested on an original non-ESS unit; audio listening parity
  and the 18 added models on 4.2.0 are not yet tested ([docs/coros-4.2.md](docs/coros-4.2.md)).
- Not tested on the unit: Neural Capture training, loading a user Neural Capture 2 capture,
  capture over Cortex Control, the Global EQ and limiter toggles with audio, DIN MIDI, the panel
  controls one by one, cable pulls and shutdown.
- Tetrad uploads no support reports: Settings → Support → Support File shows how to get the
  support file instead ([docs/support.md](docs/support.md)), and the Cortex Control log request
  is refused.
- Cortex Control gain calibration is refused, because stock writes the U-Boot environment there.
- Tetrad writes only the stock library database schema of CorOS 4.1.x (410.1).
- Mappings cannot yet load a chosen preset, set a tempo value, send MIDI from a MIDI trigger
  or a global mapping, or run system actions from an expression pedal.
- Remote was tested on one unit for IRs (upload, rename and delete), a theme, one extension
  setting, one global mapping, a backup download (the file was discarded, not restored), the
  support file and the QR code. A restore, the Footswitch page and the Notices page were not
  in that test.
- Bluetooth MIDI is experimental. One Linux computer has paired with a unit. Phones, Macs and
  tablets are not tested. There is no MIDI clock, and only one phone or computer connects at
  a time.
- The Tetrad app was tested over Wi-Fi from a computer, not from a phone. Its Bluetooth link
  is not tested on a unit. The unit cannot edit a preset from the app yet.
- Double presses and combos of the Custom footswitch mode are not tested on a unit.
- DOOM started on a unit from a staged dev build and quit on a 2 second hold. An install from
  the published repository, play with the footswitches, and the power-button stop are not
  tested.

The changes in each release are in [CHANGELOG.md](CHANGELOG.md).

## Contribute

To build Tetrad, run the tests or find your way in the code, see
[docs/development.md](docs/development.md). A build for the unit needs the ARM toolchain in
`qc-dev/` ([Device (ARM) build](docs/development.md#device-arm-build)); `cargo build` alone
builds for your computer.

To ask a question, share a preset or talk about Tetrad, join the
[Discord server](https://discord.gg/m8qP7RnuP). Contributions must follow the
[plugin licence rules](#plugin-licences).

## Licence

Tetrad is licensed under the GNU General Public License v3.0 or later. See [LICENSE](LICENSE).
The name "Tetrad" and the logo have their own terms: see [TRADEMARKS.md](TRADEMARKS.md).

The IBM Plex Sans fonts in `crates/tetrad-assets/fonts/ibm-plex-sans/` keep their own licence, the
SIL Open Font License 1.1. See `OFL.txt` in that folder.

The pedal library in `crates/tetrad-openmidi/data/` comes from
[OpenMIDI](https://github.com/Morningstar-Engineering/openmidi) by Morningstar Engineering and
its contributors. It keeps its own licence, the Apache License 2.0. See `NOTICE` and `LICENSE`
in that folder.

Tetrad is an independent, unofficial project. It is not affiliated with, endorsed by or
supported by Neural DSP Technologies. "Neural DSP", "Quad Cortex", "CorOS" and "Cortex Control"
are trademarks of their owners.
