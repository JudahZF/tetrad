# Back up and recover your unit

Make a backup before you install Tetrad, and again before each update. Tetrad comes with no
warranty ([README](../README.md#before-you-install)).

## What to back up

| Data | Where it is | How to back it up |
| --- | --- | --- |
| Presets, setlists, IRs, captures, plugin presets, favourites | The stock library | A cloud backup, a Remote backup or Cortex Control (below) |
| Tetrad's own settings: themes, mappings, footswitch layouts, extensions, Bluetooth pairings, Remote keys | `/media/p4/tetrad` | A copy over SSH (below) |
| Everything, with CorOS | The SD card in the unit | A full image of the card (below) |

The cloud, Remote and Cortex Control backups hold only the stock library. They do not hold
Tetrad's own settings.

## Back up your library

Use one of these. Each makes the same stock backup set.

- **Cloud.** Sign in on the unit, then open **Settings → Account → Backups**.
- **Remote page or Tetrad app.** Open **Backup** and touch **Download backup**. The browser
  saves `QC-Backup-YYYYMMDD-HHMM.tar.gz`. See [remote.md](remote.md#backup).
- **Cortex Control.** Connect the desktop app over USB and make a backup there.

To restore, use the same tool. A Remote restore asks you to touch **RESTORE** on the unit first.

## Back up Tetrad's settings

Turn on SSH (**Settings → Tetrad → SSH**), then run on your computer (use your unit's address):

```sh
(umask 077; ssh root@192.168.1.20 'tar -C /media/p4 -cf - tetrad' > "tetrad-settings-$(date +%Y%m%d-%H%M).tar")
```

The file holds your Bluetooth pairing keys and Remote keys. Only you can read it. Keep it
private. Each run makes a new file, so an earlier backup stays.

## Full backup of the SD card

A full image of the SD card is the only backup of everything, CorOS too. To make it you must open
the unit and take out the card. This can void your warranty.

## Recover your unit

Tetrad keeps stock CorOS on the unit, and you can go back to it at any time:

- [Go back to CorOS at any time](../README.md#go-back-to-coros-at-any-time): the short list,
  from the boot selector to the SD card.
- [install.md, Recovery](install.md#9-recovery): what to do for each problem.
- [updates.md, Roll back](updates.md#roll-back): a CorOS update that went wrong.
