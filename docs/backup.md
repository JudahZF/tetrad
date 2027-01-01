# Back up and recover your unit

Make a backup before you install Tetrad, and again before each update. Tetrad comes with no
warranty ([README](../README.md#before-you-install)).

## What to back up

| Data | Where it is | How to back it up |
| --- | --- | --- |
| The stock library and settings (see below) | The stock folders in `/media/p4` | A cloud backup, a Remote backup, the Tetrad app or Cortex Control (below) |
| Tetrad's own settings, pairings and keys | `/media/p4/tetrad` | `scripts/install.sh export-settings` over SSH (below) |
| Everything, with CorOS | The SD card in the unit | A full image of the card (below) |

## What a library backup holds

A cloud backup, a Remote backup, a backup in the Tetrad app and a Cortex Control backup are the
same stock backup set.

| In the backup | Not in the backup |
| --- | --- |
| Presets and setlists. A preset keeps its own **THIS PRESET** mappings and its own Custom switches and pages. | Tetrad's settings: themes, **GLOBAL** mappings, the **ALL PRESETS** Custom switches, footswitch settings, extensions and their files, Bluetooth pairings, Remote keys, SSH keys and the SSH password |
| IRs and captures (in the library database), plugin presets and favourites | Wi-Fi networks |
| The stock settings (`ZenjackConfig.ini`: I/O, MIDI and the other device settings) | The Cortex Cloud sign-in and plugin licences |

A restore replaces everything in the left column with the backup. The right column stays as it
is.

## Back up your library

Use one of these:

- **Cloud.** Sign in on the unit, then open **Settings → Account → Backups**.
- **Remote page.** Open **Backup** and touch **Download backup**. The browser saves
  `QC-Backup-YYYYMMDD-HHMM.tar.gz`. See [remote.md](remote.md#backup).
- **Tetrad app.** Open **Backup**, touch **Back up now**, then **Save to the phone**.
- **Cortex Control.** Connect the desktop app over USB and make a backup there.

The unit keeps the packed backup of the Remote page and the Tetrad app until you touch
**Discard**. A browser or the phone's share sheet does not tell Tetrad if you kept the file. So
check that the file is saved, then discard the unit's copy. If it is not saved, touch **Save**
(Remote) or **Share again** (app). The unit does not pack it again. The copy also goes when both
Remote and Bluetooth are off, and when Tetrad restarts.

To restore, use the same tool:

- A cloud restore asks first. The question names the backup and its date.
- For a [stock CorOS 4.2.0 backup](coros-4.2.md#what-was-checked), keep the
  original file and use Cortex Control with stock CorOS. Tetrad cannot restore the
  4.2.0 file we tested.
- A Remote or app restore asks you to touch **RESTORE** on the unit. The question names the file
  and its size. If the upload stops, touch **Discard** to clear the partial file and try again.

## Back up Tetrad's settings

Turn on SSH (**Settings → Tetrad → SSH**). Then run on your computer, in a folder of the
[release](install.md):

```sh
scripts/install.sh --host 192.168.1.20 export-settings
```

It saves `tetrad-settings-YYYYMMDD-HHMMSS.tar` in the folder you run it from. The file holds
everything in `/media/p4/tetrad` except the Tetrad binary and the launcher (`bin` and
`launcher`). Each run makes a new file, so an earlier copy stays. The command changes nothing on
the unit.

The file holds your Bluetooth pairing keys, Remote keys and SSH keys. Only you can read it. Keep
it private. The Remote page and the Tetrad app never send these files.

## Erase Tetrad's settings

A **Factory Reset** on the unit removes the stock data only. Tetrad's own settings, pairings and
keys in `/media/p4/tetrad` stay. To erase them too, turn on SSH and run on your computer:

```sh
scripts/install.sh --host 192.168.1.20 export-settings   # a copy first
scripts/install.sh --host 192.168.1.20 erase-settings
```

`erase-settings` asks you to type `erase`. (Add `--yes` to skip the question.) Then it stops the
UI, so that Tetrad writes nothing meanwhile, and restarts the unit at the end.

| Erased | Kept |
| --- | --- |
| Themes, appearance, mappings, footswitch layouts and settings | The Tetrad binary and the `launcher` folder (boot hook, boot selector state, `launch.log`) |
| Bluetooth pairings, Remote keys and the Remote and Bluetooth switches | SSH access: your keys, the password and the SSH switch |
| Extension files and program data (`assets`, `program-data`), the update channel and every other file in the folder | The installed extensions, their sources, their settings and their stored data (`extensions`) |

The boot selection does not change: after the restart the unit starts what it started before.
If that is Tetrad, it starts with its default settings. Stock data (presets, IRs, captures,
stock settings, plugin licences) does not change. To turn SSH off, use **Settings → Tetrad →
SSH**. To remove Tetrad and its folder, use `scripts/install.sh uninstall`
([install.md](install.md#8-uninstall)).

## Full backup of the SD card

A full image of the SD card is the only backup of everything, CorOS too. To make it you must open
the unit and take out the card. This can void your warranty.

## Recover your unit

Tetrad keeps stock CorOS on the unit, and you can go back to it at any time:

- [Go back to CorOS at any time](../README.md#go-back-to-coros-at-any-time): the short list,
  from the boot selector to the SD card.
- [install.md, Recovery](install.md#9-recovery): what to do for each problem.
- [updates.md, Roll back](updates.md#roll-back): a CorOS update that went wrong.
