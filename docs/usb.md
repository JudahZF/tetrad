# Tetrad over USB

Tetrad has its own link over the USB cable of the Quad Cortex. A computer can ask Tetrad for
its version, a screenshot and its recent notices, and it can send a Tetrad release to the unit.
The link uses the same USB cable and HID interface as Cortex Control. Both can run at the same
time.

## How it works

The USB port of the Quad Cortex belongs to the stock firmware of the second chip (SOC2). Tetrad
cannot change the USB device: the audio interface, USB MIDI and the HID interface stay as stock
makes them. The HID interface carries 128-byte reports in both directions. The stock firmware
passes every report between the computer and Tetrad unchanged. This was measured on a unit on
2026-10-22.

Tetrad reports start with two zero bytes. A Cortex Control receiver reads them as a report with
no FIRST flag, no LAST flag and no bytes, so it ignores them. Tetrad takes its own reports
before they reach its Cortex Control link.

| Direction | Measured speed |
| --- | --- |
| Unit to computer | about 186 KiB/s |
| Computer to unit | about 24 KiB/s (tetrad-usb sends at about 21 KiB/s) |
| One request and its reply | about 8 ms |

The computer-to-unit direction is slow because the unit stalls the status stage of every HID
SET_REPORT request, so each report is one control transfer. The data still arrives. Cortex
Control gets the same stall.

The stall does not slow every computer down. On Windows each write returns at once, and a
bootstrap sent at about 103 KiB/s failed: the unit's updater refused the package. So
`tetrad-usb` and the desktop installer send at most one report every 6 ms (about 21 KiB/s) on
every system.

## The tetrad-usb tool

`tetrad-usb` runs on the computer. Build it from the Tetrad repository with Rust 1.95 or later.
The repository has submodules, so a clone without them does not build:

```sh
git clone --recurse-submodules https://github.com/JudahZF/tetrad
cd tetrad
cargo build --locked --release -p tetrad-usb --features host
```

The `stock-control` feature includes `host` and adds `info`. The `stock-bootstrap` feature
includes both and adds `bootstrap` for installing Tetrad on a supported stock unit.

```sh
cargo build --locked --release -p tetrad-usb --features stock-bootstrap
```

The tool is then `target/release/tetrad-usb`.

It uses [hidapi](https://github.com/libusb/hidapi). On Linux it needs `libudev` (on NixOS:
`nix-shell -p pkg-config udev`), and your user needs read and write access to the
`/dev/hidraw*` node of the unit.

| Command | What it does |
| --- | --- |
| `tetrad-usb info` | Reads the stock CorOS version, model and ESS status. Requires `stock-control` or `stock-bootstrap`. |
| `tetrad-usb hello` | Shows the Tetrad version on the unit. |
| `tetrad-usb screenshot -o screen.png` | Saves the screen of the unit as a PNG. |
| `tetrad-usb log` | Prints the recent notices of the unit. |
| `tetrad-usb install [DIR]` | Sends a signed Tetrad release (local folder or `--channel stable|nightly` from GitHub) to a unit that already runs Tetrad. |
| `tetrad-usb bootstrap [DIR]` | Installs Tetrad onto a stock CorOS 4.1.0/4.1.1/4.2.0 unit over USB (local folder or `--channel stable|nightly` from GitHub), with optional pre-staged SSH key or password. Requires `--features stock-bootstrap`. |
| `tetrad-usb ext ID JSON` | Sends a JSON message to an extension and prints its reply (see below). |

### Check a stock unit

Close Cortex Control, connect the USB cable and run this from the Tetrad repository.

```sh
cargo run --locked -p tetrad-usb --features stock-control -- info
```

The tool sends one Cortex Control `Version READ`. It prints the firmware version, hardware
type, ESS status and whether USB bootstrap supports the unit. It omits the serial number.
This check does not start an update or change settings. [CorOS 4.2.0](coros-4.2.md)
answers this request and is accepted by `tetrad-usb bootstrap`.

### Cortex Control versions

The device uses its own CorOS settings layout until the desktop sends a `Version UPDATE`.
The desktop version then selects the layout for that session. A disconnect resets it.

With Control 4.2, I/O Settings carries the expression pedal ports in field 5. General
Settings carries MIDI Thru in field 42. Tetrad accepts Off and On. Merge and unknown modes
show a notice and leave the setting alone. The model resource report includes the internal
sidechain flag. Control 4.1 keeps its original fields. The firmware determines which
models take part in size comparisons. CorOS 4.2.0 includes replaced models.

### Desktop GUI (`installer/`)

`installer/` is a native GPU-accelerated desktop app (`tetrad-installer`, built with GPUI) that
wraps the same signed USB install and bootstrap flow with no terminal needed:

```sh
# Linux / NixOS (needs Wayland/X11, Vulkan, Fontconfig, xkbcommon and libudev)
nix-shell -p pkg-config udev libxkbcommon wayland vulkan-loader fontconfig freetype libxcb openssl \
  --run "cargo run --locked --release --manifest-path installer/Cargo.toml"

# macOS / Windows
cargo run --locked --release --manifest-path installer/Cargo.toml
```

The desktop app:

- Detects whether the connected Quad Cortex runs stock CorOS or Tetrad.
- Lets you choose **Stable** or **Nightly** (or browse for a local signed release folder) and
  checks the Ed25519 signature, SHA-256 digests and ARMv7 ELF header before sending anything.
- Lets you pre-stage SSH public keys (paste or pick `.pub` files with the native file dialog) and
  an optional root SSH password during stock CorOS install (SSH stays off until you turn it on in
  **Settings → Tetrad → SSH**).
- Never accepts unsigned builds; `--dangerously-use-unsigned-release` is CLI-only.

### Install a release over USB

1. Either omit `DIR` to download the latest signed release from GitHub (`tetrad-usb install` for
   Stable, or `tetrad-usb install --channel nightly` for Nightly), or download the signed release
   assets into one folder (`tetrad`, `tetrad-launch.sh`, `tetrad-launcher.sh`, `tetrad-update.sh`,
   `tetrad-update.json`, `tetrad-update.json.sig`) and run `tetrad-usb install release`.
2. The unit checks the signature of `tetrad-update.json` with the Tetrad release key first, so
   only a real Tetrad release is accepted. Then the files go to the unit. The binary takes some
   minutes at about 21 KiB/s.
3. On the unit, open Settings → Tetrad → Tetrad Updates (Settings → System on 0.1.0-alpha.8 and earlier) and touch UPDATE TETRAD. The unit
   checks the size and the SHA-256 value of each file, checks that the scripts parse and that
   the new binary supports the CorOS build, arms it and restarts. These are the same steps as
   an update from GitHub ([updates.md](updates.md#tetrad-updates)).

A build with its own key ([development.md](development.md#your-own-updates)) takes the files that
`scripts/dev-update.sh pack` signs with that key, and a release build takes only the release key.
Over USB, any signed version installs, an older one too. Nothing installs until you touch
UPDATE TETRAD on the unit. During a Tetrad or CorOS install, the unit refuses a USB install.

### Install Tetrad on a stock unit over USB

`tetrad-usb bootstrap` installs Tetrad on a stock CorOS 4.1.0, 4.1.1 or 4.2.0 Quad Cortex over the USB
cable, without opening the unit or setting up SSH first. This install is tested from start to
end on the stock test unit (one original Quad Cortex without the ESS codec).

Tetrad comes with no warranty. Before you start, read
[Before you install](../README.md#before-you-install): make a backup
([backup.md](backup.md)), and a modified unit can lose its warranty. Install only on an original Quad Cortex without the ESS
codec.

1. Close Cortex Control on your computer so it does not compete for the USB HID interface.
2. Run `tetrad-usb bootstrap` (downloads the latest signed **Stable** release from GitHub),
   `tetrad-usb bootstrap --channel nightly` (downloads the latest signed **Nightly** release), or
   `tetrad-usb bootstrap release` (uses a local signed release folder). To pre-stage SSH
   credentials (SSH stays off until you turn it on in Tetrad), add `--ssh-key ~/.ssh/id_ed25519.pub`
   and/or `--ssh-password`:

   ```sh
   tetrad-usb bootstrap --channel stable --ssh-key ~/.ssh/id_ed25519.pub --ssh-password
   ```

3. `tetrad-usb` checks the Ed25519 signature, the SHA-256 of each file, the ARMv7 ELF header and
   the unit's CorOS version before it sends anything. It then streams a small gzipped bootstrap
   package (~9 MiB, about 8 minutes at 21 KiB/s) through the stock USB updater.
4. The stock updater stages Tetrad on partition 4 and places a self-deleting one-shot script at
   `/etc/init.d/S79tetrad-install`, then stops at Step 6 with error code 212 before any partition
   is formatted or flipped. Error code 212 on the stock updater screen is expected.
5. Restart the Quad Cortex. `S79tetrad-install` checks every MD5 sum, checks `S80drvinit`, runs
   `tetrad run --check`, installs the boot hook, arms Tetrad, writes the selected update channel
   (`updates.json`), stages any SSH key or salted SHA-512 password hash (with SSH off), removes
   itself and hands off to the boot selector.
6. After Tetrad starts, open **Settings → Tetrad → SSH** to turn SSH access on or off, turn
   password login on or off, or set, change or clear the root SSH password on the touchscreen.

Options:

- `--channel stable|nightly`: choose which signed GitHub release channel to download when `DIR` is
  omitted, and set the unit's update channel (`updates.json`) to match. Default: `stable`.
- `--ssh-key PATH`: stage an OpenSSH public key (repeat for more keys). Prefer `ed25519` keys;
  OpenSSH 6.7 on the unit refuses `rsa-sha2`.
- `--ssh-password`: prompt with hidden input and stage only a salted SHA-512 crypt (`$6$`) hash.
- `--no-auto-install`: send and verify the package, then let you tap UPDATE on the touchscreen.
- `--allow-untested`: continue on untested hardware revisions (ESS codec or Quad Cortex mini).
- `--output-archive PATH`: build and write `update.bin` locally without opening USB.
- `--dangerously-use-unsigned-release`: **CLI-only** developer flag. Requires a local `DIR` and
  bypasses the Ed25519 signature check for your own local ARMv7 builds (still checks the ARMv7 ELF
  header and file size limits). Never available in `tetrad-installer` or for remote downloads.

## Custom features: extensions over USB

An [extension](extensions.md) with the `usb` permission can answer messages from a computer.
This is how you add your own USB features without changing Tetrad:

```ts
permissions: ["usb"],
targets: { boost: target.bypass("Boost") },
usb: {
  async request({ message, targets }) {
    if (message === "boost") await targets.boost?.setBypassed(false);
    return { ok: true };
  },
},
```

```sh
tetrad-usb ext my.extension '"boost"'
```

`request` gets the JSON message with the usual handler context, and its return value is the
reply. A handler that throws replies with an error. The handler has the extension limits: 1 s, then the
host stops the extension.

## Both at once

Cortex Control and `tetrad-usb` can run at the same time. This was tested on a unit on
2026-10-22: Cortex Control stayed connected through a 12-minute USB install and changed scenes
during it. Tetrad sends its reports only between Cortex Control messages. Run one `tetrad-usb`
at a time: two at once mix their requests.

## Protocol

Other tools (a script, or a web page with WebHID) can use the link. The `tetrad-usb` crate is
the reference.

### Reports

Each report is 128 bytes. On the computer, output reports have report ID 2 and input reports
have report ID 1.

| Bytes | Content |
| --- | --- |
| 0–1 | `00 00` |
| 2–5 | `TTRD` |
| 6 | Protocol version: 1 |
| 7 | Flags: 1 = START, 2 = END |
| 8 | Channel: 0 |
| 9 | Payload length: 0 to 118 |
| 10–127 | Payload |

A message is the payload of the reports from the START report to the END report on one
channel. An empty message is one report with both flags.

### Messages

A message is: the length of a JSON header (u32, little-endian), the JSON header, then a binary
body. Each request has an `id`, and its reply has the same `id`.

| Request | Body | Reply | Reply body |
| --- | --- | --- | --- |
| `{"id":1,"op":"hello"}` | — | `{"id":1,"reply":"hello","tetrad":"0.1.0","protocol":1}` | — |
| `{"id":2,"op":"screenshot"}` | — | `{"id":2,"reply":"screenshot","width":800,"height":480}` | PNG |
| `{"id":3,"op":"log"}` | — | `{"id":3,"reply":"log","lines":12}` | UTF-8 text, one notice per line |
| `{"id":4,"op":"install-begin","manifest":"…","signature":"…"}` | — | `{"id":4,"reply":"install-begin","version":"…","files":[{"path":"bin/tetrad","size":…},…]}` | — |
| `{"id":5,"op":"install-chunk","path":"bin/tetrad","offset":0}` | up to 64 KiB of the file | `{"id":5,"reply":"install-chunk","path":"bin/tetrad","received":65536}` | — |
| `{"id":6,"op":"install-ready"}` | — | `{"id":6,"reply":"install-ready","version":"…"}` | — |
| `{"id":7,"op":"extension","extension":"my.extension","message":…}` | — | `{"id":7,"reply":"extension","value":…}` | — |

`manifest` and `signature` are the exact text of `tetrad-update.json` and
`tetrad-update.json.sig`. The chunks of a file must follow on: `offset` is the `received` value
of the last reply. A refused request gets `{"id":…,"reply":"error","message":"…"}`.
