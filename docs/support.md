# Support file

The support file is a `.zip` with what we need to look into a bug report: versions, licence
states, the blocks of the loaded preset, extensions and recent logs. Tetrad never sends it
anywhere. You download it and send it with your report.

Tetrad sends no crash reports. When the unit shows "Something went wrong" (a DSP error) or
"Corrupt Neural Capture", get the support file as below. In the Corrupt Neural Capture
dialog, **SUPPORT FILE** opens the page.

## Get the support file

1. Connect the unit to Wi-Fi (**Settings → System → Connection**).
2. Open **Settings → Support → Support File** (stock: Send Report). Turn on **Remote** if it is
   off. The page shows
   the address, for example `http://192.168.1.20`, a 4-digit PIN and a QR code.
3. On a phone, scan the code. Or open the address in a browser on a computer or phone on the
   same network and enter the PIN.
4. Tap **Support file** at the top of the page. The browser saves
   `tetrad-support-<date>-<time>.zip` (UTC).

The file is usually smaller than 100 KB. See [remote.md](remote.md) for the Remote page and its
PIN.

The phone app gets it too: **Unit → Support file**.

Cortex Control cannot get the logs from a unit with Tetrad: its log request is refused. Its
gain calibration is refused too. Use the support file for a report.

From a computer you can also use `curl`:

```sh
curl -H 'x-tetrad-pin: 4821' -o support.zip http://192.168.1.20/api/support
```

## What is in it

| File | Content |
| --- | --- |
| `summary.txt` | Tetrad version and binary md5, CorOS build, unit type, a unit id (see below), kernel and U-Boot versions, boot number, uptime, Wi-Fi state, online, signed in, Cortex Control connected, free storage, DSP fault, loaded preset path |
| `licences.txt` | Each plugin id: Unlicensed, Inactive or Active, its model count and one model name; the activation bit; the stored and new plugin ids; whether licence data is stored (not the data) |
| `catalog.txt` | Model counts: all, hidden, internal, plugin and extension models |
| `preset.txt` | Path, name and scene of the loaded preset; each block's row, column, model id, plugin id, bypass and name. No parameter values |
| `extensions.txt` | Installed extensions with version, source and state, their DSP blocks (category and CPU, or why a block is off) and their 40 newest log lines. No extension settings |
| `bluetooth.txt` | The Bluetooth switches, the state, and the name of each paired device (or its address when it has no name). No pairing keys |
| `dsp.txt` | DSP load, and per core the CPU, heap use, dropped messages and FP exceptions (as DSP Diagnostics shows them) |
| `notices.txt` | The last 256 notices (warnings and errors) of this boot, with the time of day once the clock is set |
| `logs/boot-<n>.log` | The 5 newest stock boot logs (this boot and the 4 before it), the last 256 KiB of each. `n` is the log's own number |
| `logs/launch.log`, `logs/launch.log.1` | The boot launcher log: boot choices, unconfirmed starts and why Tetrad was turned off |

## Release builds only

We look into reports from release builds only. The `binary md5` line of `summary.txt` is the md5
of the Tetrad program that the launcher starts. Each
[release](https://github.com/JudahZF/tetrad/releases) after 0.1.0-alpha.10 has the md5 of its
program in `tetrad.md5`. A program with another md5 is a build of your own or someone else's,
and we cannot tell what it changed. We give no help with builds that bypass plugin licences
([README](../README.md#plugin-licences)).

## What is never in it

- Cloud and Cortex Control sign-in tokens, account names and email.
- The plugin licence data (`PluginLicenses.ini`), activation codes and signing material.
- Wi-Fi network names and passwords, the Remote PIN, and the Bluetooth pairing keys.
- The serial number. `summary.txt` has a unit id instead: the first 8 hex digits of the SHA-256
  of the serial. It tells us that two reports come from the same unit. The stock boot log
  prints the serial; each copy becomes `<serial>`.
- Presets, Neural Captures, IRs and parameter values. `preset.txt` lists block models only.

In every file, each copy of the serial, a sign-in token or the account name is replaced with
`<serial>`, `<token>` or `<account>`. The logs are otherwise as they are. Tetrad's own lines
carry no secrets. Extensions also write to the boot log and to `extensions.txt`, and an
extension can write any text. If you use an extension that may print something private, look
at those files before you send the zip.
