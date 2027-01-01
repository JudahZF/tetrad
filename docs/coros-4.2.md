# CorOS 4.2.0 compatibility

Tetrad supports CorOS 4.2.0, including loading DSP models from the four
`coreN.blob` packs, translating the permuted ARM → DSP wire opcodes, the boot
launcher hook, the SSH installer and USB bootstrap. On-unit boot, USB and preset
loading have been verified on an original non-ESS Quad Cortex; audio listening
parity and the 18 added models on hardware are not yet tested.
Make a backup before installing ([backup.md](backup.md)), and you can
[check the firmware over USB](usb.md#check-a-stock-unit) without changing the unit.

## How 4.2.0 model packs work

CorOS 4.2.0 stores model code in four packs under `/opt/neuraldsp/blobs/`:
`core1/core1.blob` (all base model blobs) and `core{2,3,4}/core{2,3,4}.blob`
(the per-core diff packs for transport cores 1 to 3).

No stock tables or model entries are committed in Tetrad. At boot, after checking
the SHA-256 of `/opt/neuraldsp/ZenUI` and `/usr/bin/loadsharc_SC589`, Tetrad
reads the 128-byte decode table, the `core2..4` diff pack entries and the
386-entry `core1` index directly from the unit's own `ZenUI` image (C).

When deploying a preset:

- Tetrad reads only the needed model slice from `core1.blob` (and the needed
  `core2..4.blob` diff pack) with bounded seeks rather than loading the 13.6 MB
  `core1.blob` into RAM (O).
- Each slice is decoded in place with the runtime table and rolling checksum,
  then decrypted with the DSP-delivered `0x25` blob key (`NdspCipher`), keeping
  all plugin licence checks intact (C).
- `tetrad run --check` validates the pinned hashes, all 701 driver table
  relocations and the `core1..4` pack index extraction before any hardware opens.

## Permuted DSP wire opcodes

CorOS 4.2.0 permutes the outgoing ARM → DSP `MessageType` wire enum while
keeping `RingLayout`, incoming `ResponseType` (`0x00..=0x27`) and packet bodies
unchanged (C). `tetrad-firmware` holds the 79-entry map for 4.2.0 (leaving the
13 unused or sentinel slots unmapped), and `DspTransport::publish` translates
byte 0 of each outgoing ring message according to the running firmware profile.

## What was checked

- **On-unit boot on an original non-ESS Quad Cortex (C).** Installed over USB
  via `tetrad-usb bootstrap`, booted Tetrad on CorOS 4.2.0 with SOC1 and SOC2
  online, verified `tetrad-usb hello`, `log` and `screenshot`, loaded a user
  preset with plugin amps and cabs, captures and effects with no DSP errors, and
  verified read-only Cortex Control 4.2 over USB HID (I/O, General Settings,
  ModuleStats with all 11 internal-sidechain models, CPU load, Diagnostics,
  I/O meters, tuner/library queries and screenshot), USB Audio streaming and
  DSP meter response (USB 5/6 at −20 dBFS), USB MIDI input, Wi-Fi/NTP/update
  check, Tetrad Remote HTTP, Bluetooth BLE advertising and community extensions.
  Analog audio listening parity and the 18 added models have not been checked
  on hardware.

- **Pack extraction and decoding (C).** Against the stock CorOS 4.2.0 `ZenUI`
  and `core{1..4}.blob` files, Tetrad extracted all 386 `core1.blob` entries
  (covering all 13,642,418 bytes with no gaps or overlaps) and all three
  `core2..4.blob` diff entries, and every entry passed decode checksum
  verification.
- **USB on an original non-ESS Quad Cortex (C).** The stock unit reported 4.2.0.
  The catalog contained 651 models, including 18 additions. The resource report
  listed 636 valid IDs. Its internal sidechain flag matched all 11 flagged models.
  Tetrad decoded and re-encoded the I/O, General Settings and resource replies
  byte for byte.
- **Backup (C).** The unit returned a local backup over USB. Its payload matched
  the checksum in the file. The payload did not have the gzip header that Tetrad's
  restore code expects. Keep the original file for Cortex Control on stock CorOS.
  No restore was tested.
- **Offline tests (O).** Tetrad calculated the same 636 valid IDs and 394 size
  comparisons as the unit. The comparisons include 24 replaced models. All 701
  existing driver reads matched across 4.1.0, 4.1.1 and 4.2.0.
  All 262 factory presets re-encoded byte for byte and loaded in sequence in the
  planner. They and fresh presets for each addition fit the four reported core
  budgets.
- **Plugin licences (O).** With no licences, all 181 plugin models stayed in
  exported presets. None entered the DSP plan.
- **Preset edits (O).** Tests edit all 172 writable parameters across the 18 new
  models in scene H. They check bypass, seven internal sidechains and four
  read-only meters. After export and reload, all eight scenes produce the
  expected values. These tests do not start the DSP.
  See [development.md](development.md#coros-420).
- **Controls and routing (I).** Tetrad treats vertical sliders as faders and
  horizontal switches as switches. A model marked with an internal sidechain
  uses no separate receive router. The 18 new models use the generic parameter
  driver. Their sound and any model-specific setup remain unverified on hardware.

## SSH on CorOS 4.2.0

CorOS boots with a kernel Netfilter hook (`zenwall`) that blocks IPv4 TCP
streams starting with `SSH-` (C). On CorOS 4.1.x it checked each incoming
segment on its own, so `scripts/qc-ssh-proxy.py` (one byte per segment) worked.
CorOS 4.2.0 adds `nf_conntrack`, hooks both inbound and outbound traffic, and
reassembles the first 4 bytes of each direction, so `sshd`'s own banner is
dropped and `scripts/qc-ssh-proxy.py` no longer works (C).

When **Settings → Tetrad → SSH** is turned on (and at boot when saved on),
Tetrad disables `zenwall` through `/dev/zendisplay/fd` (`ioctl 0xe302`) and
re-enables it (`ioctl 0xe301`) when SSH is turned off (C/O). Plain `ssh` then
works without a proxy on CorOS 4.1.0, 4.1.1 and 4.2.0. If you previously used
stock port-57284 SSH without enabling Tetrad's SSH switch, turn
**Settings → Tetrad → SSH** on once after updating to 4.2.0 (it detects plain
keys in `/root/.ssh/authorized_keys`; if your keys use leading OpenSSH options
and no keys appear, set a password on that page first).

## Other limits

Tetrad keeps the catalog's replacement order and switch index. It does not infer
how a replacement switch should change an older preset. The six new MIDI rows
in I/O presets are left alone when other rows are overwritten. Tetrad does not
apply them. [Cortex Control](usb.md#cortex-control-versions) MIDI Thru supports
Off and On. Merge is unavailable. The writable library schema remains 410.1.
