# CorOS 4.2.0

**Stay on CorOS 4.1.0 or 4.1.1 to run Tetrad.** These are the two supported builds.
Tetrad checks the files on the unit before it starts the DSPs. An unknown build starts
stock CorOS. A change to the stock install scripts can also stop an update.

The [release notes](https://neuraldsp.com/quad-cortex-updates/coros-and-quad-cortex-control-4-2-0-are-now-available)
and [Quad Cortex manual](https://www.neuraldsp.com/manual/quad-cortex) describe the new
features. You can use some of them in Tetrad on either supported build.

## Main Menu

Tap **⋮** on the Grid. Choose **Preset**, **General** or **System**. Hold an item to pin
it at the top. Tap a shortcut to use it. Hold it to remove it. You can pin nine items.
Tetrad keeps the shortcuts and last category in `/media/p4/tetrad/main-menu.json`.
The [Remote PIN](remote.md#use-remote) can appear in the title bar.

<p align="center">
  <img src="images/menu-shortcuts.png" width="600" alt="The System tab with nine shortcuts above the menu">
</p>

## MIDI

See [MIDI commands](mappings.md#midi) for the new defaults and the change to Looper X.
Tetrad already let you map a controller to preset steps or a block's bypass. It could
also receive relative steps from an encoder. Now it can send them from A–H.
Neural DSP also offers [MIDI clips for a DAW](https://ndsp.co/midi-command-clips).

## Presets and Quad Cortex Control

- (C) The preset message definitions in Quad Cortex Control 4.2.0 match those in CorOS
  4.1.1. This says nothing about the unit's database schema or the models in a preset.
- (O) When loading a newer preset would erase an unknown block, drop extra parameters,
  or replace extra lane controls or tempo models, Tetrad refuses the import. Keep a
  backup before moving presets between versions.
- (C) Control 4.2 moves the expression port from field 6 to field 5 in PortSettings.
  MIDI Thru moves to GeneralSettings field 42. (O) Tetrad uses that layout once the
  desktop reports version 4.2.0 or later. Earlier clients keep the old layout.
  Tetrad accepts Off and On. It cannot apply Merge.
- (I) Tetrad uses message type 11 for CC Relative, based on the desktop selector. The rotary messages
  and settings have host tests. A live session with the 4.2 desktop still needs a test.
  New remote switch and encoder events and internal sidechain reporting are unverified.

## What needs the firmware

The 18 new devices, stereo Transparent Blend, the combined US Tweed Basslad Reissue
and changes to DSP behaviour all need the stock 4.2.0 files. A model name alone
cannot identify its driver or its parameter tables.

To inspect an update offline, use a trusted copy of the original 4.1.0 ZenUI and a
downloaded `update.bin`. Keep both outside the repository. The script needs Python
3.11 or later and `debugfs`. It reads the root image in a temporary directory. It
does not mount the image, run its programs or change the unit.

```sh
python3 scripts/bringup/coros-sites.py /path/to/4.1.0/ZenUI /path/to/update.bin > /tmp/coros-sites.tsv
```

The report gives file hashes and candidate addresses for the existing ZenUI reads.
A table match is unique by itself. A context match also uses up to the stated number
of bytes on either side. Check each candidate against the code that reads the table.
Resolve ambiguous and missing sites by hand. The report cannot certify a package or enable a profile.

Before enabling a build, verify the SHARC loader, driver and media tables, model
catalog, library schema and [update scripts](updates.md). Check the boot fallback,
preset and Control round trips, and audio on a unit.
