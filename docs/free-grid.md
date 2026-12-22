# Free Grid

A **Free Grid** preset is a preset type of Tetrad. Its blocks sit on a canvas of 12 × 6 cells,
and you connect them as you want: a connection goes from any block to any block to its right.
A block can feed more than one block (a split), and more than one block can feed a block (a
mix). Each connection has a level, and the level can change with the scene. Tetrad chooses
the DSP cores and the routers.

Stock presets do not change. Stock CorOS does not see a Free Grid preset.

> **Not tested on a unit.** Free Grid works in the simulator and in host tests only. Its DSP
> routing is not tested on a Quad Cortex yet, so it can sound wrong or stop the audio, in every
> build. For this reason only a dev build (`--features dev`) can make or convert a Free Grid
> preset. A release build can load, play and edit one. Do not use it on stage.

- [Make a Free Grid preset](#make-a-free-grid-preset)
- [The canvas](#the-canvas)
- [Blocks](#blocks)
- [Input and Output blocks](#input-and-output-blocks)
- [Connections](#connections)
- [Levels and scenes](#levels-and-scenes)
- [Limits](#limits)
- [Latency](#latency)
- [Edits that stop the sound](#edits-that-stop-the-sound)
- [Stock CorOS and Cortex Control](#stock-coros-and-cortex-control)
- [Files](#files)
- [Not in this version](#not-in-this-version)

## Make a Free Grid preset

In a dev build, the Grid **⋮** menu has two more rows. A release build does not show them.

| Row | What it does |
| --- | --- |
| **New Free Grid preset** | Makes a new Free Grid preset named "Free Grid" in the first empty slot of the setlist, and loads it. It has Input 1 in the first column and Output 1 in the last column, and no connection: draw the first connection yourself. |
| **Convert to Free Grid** | Makes a new Free Grid preset from the loaded stock preset, in the first empty slot. The rows become connections, and the Splitter and Mixer levels become connection levels for each scene. Each block keeps its values. The stock preset does not change. |

When a Factory preset is loaded, the new preset goes in the first setlist.

Convert puts the blocks on the canvas again:

- Each Input that the preset uses goes in the first column, and each Output that it uses goes
  in the last column, in the canvas row of its lane.
- The blocks go in the 10 columns between them, by their depth from the input: a block next to
  an input goes in the second column, the block after it in the third column, and so on. A
  block stays in the canvas row of its stock row.

Convert refuses some presets. The message tells you why, for example "This preset has a
Crossover split. Free Grid cannot convert it." Convert also refuses a preset with a path of
more than 10 blocks, because the canvas has 10 columns between the Input and Output blocks.
It refuses a split and a mix with no block between them whose levels add up to more than
+12 dB, or to −40 dB or less, because one connection cannot hold that level. It refuses a row
that feeds the next row when the volume, pan or solo of that row, or the input gain of the next
row, is not neutral in a scene, because a connection does not have these controls. An
expression pedal on one of these controls is not checked, and it has no effect after Convert.
It refuses a sidechain source that the new columns put after its block, because the block could
no longer select it. It refuses a Balance split with a side at or below −40 dB that is not
silent, because a connection level cannot hold it.

A Mixer bypass in a pair with a split and no mix mutes the B output in those scenes, as in
the stock preset. Convert keeps this as a level of Off on the connection to that output.

A Free Grid preset shows a **FREE GRID** mark in the preset lists. You load, rename, copy,
move and delete it as a stock preset.

**Save as**, a copy and a move to another setlist put a Free Grid preset only into an empty
slot. For a stock preset, they do not replace a Free Grid preset, also with **OVERWRITE**:
Tetrad changes nothing and tells you to select another slot.

## The canvas

The Grid shows a Free Grid preset as a canvas. The blocks and the Input and Output blocks are
in its cells. Input 1 and Output 1 use lane 1 (the ports, the Input Gate and the output
controls of stock row 1), and so on.

<p align="center">
  <img src="images/free-grid-canvas.png" width="600" alt="The canvas of a Free Grid preset: Input 1 and Input 2 as blocks, a split into three paths and a mix">
</p>

- The canvas shows 9 × 4 cells at the stock block size. Drag an empty cell to see the other
  cells.
- **FIT**, in the header, shows all 12 × 6 cells at a smaller size. **100%** goes back.
  While the panel of a connection is open, the rows are closer together, so all cells still show.
- A block that is not on a path from an input to an output is dimmed. It is not on the DSP
  and uses no DSP power. Its outgoing cables are dimmed too: they carry no signal.
- A plugin block without an active licence shows its lock, also in Fit. It plays bypassed:
  the signal passes through it, and the levels of its connections still apply.
- With the CPU Monitor on (**⋮ → CPU Monitor**), each Output block on a path from an input
  shows its latency in milliseconds.

## Blocks

| To do this | Do this |
| --- | --- |
| Add a block | Tap an empty cell. The device list opens. Choose a device: it goes in that cell. If an Input or Output block is not on the canvas, a list opens first: choose **Add device**. |
| Add a capture or an IR from the Directory | Tap the capture or the IR in the Directory. On the canvas, tap an empty cell to add a block, or a block to put the capture or IR in it. Tap outside the cells to stop. |
| Edit a block | Tap it. The block editor opens, as on the stock Grid. |
| Move a block | Drag it to an empty cell. If a connection must then go from right to left, Tetrad asks first and removes that connection. |
| Remove a block | Drag it to the top of the screen, or use **Remove block from the grid** in its menu. Its connections go too. |
| Copy a block | **Copy device** in its menu, then **Paste device** in the device list of an empty cell, or in the menu of a block to replace it. |

Change device, Reset, bypass, the stomp switch, the expression pedal and Virtual Device
Presets work as on the stock Grid.

In the sidechain **SOURCE** of a block, **Follow Input** uses the first Input block, from **IN 1**
to **IN 4**, that has a path to the block.

## Input and Output blocks

The input and the output of each lane are blocks on the canvas too: **IN 1** to **IN 4** and
**OUT 1** to **OUT 4**. A lane input or output that is not on the canvas is not used.

| To do this | Do this |
| --- | --- |
| Add an Input or Output block | Tap an empty cell. A list opens: choose **Add Input n** or **Add Output n**. The list shows only the Input and Output blocks that are not on the canvas. |
| Move an Input or Output block | Drag it to an empty cell. If a connection must then go from right to left, Tetrad asks first and removes that connection. |
| Remove an Input or Output block | Drag it to the top of the screen, or use **Remove block from the grid** in its menu. Its connections go too. |

- The canvas has one Input block and one Output block for each lane, at most.
- Input and Output blocks are not in the limit of 32 blocks.
- Each change is one step of **UNDO**. A move that removes no connection does not change the
  audio.

<p align="center">
  <img src="images/free-grid-io-blocks.png" width="600" alt="An Output block during a drag: the delete zone at the top, and Output blocks in different columns">
</p>

## Connections

To connect two points:

1. Tap a block, or an Input block. A round handle shows on its right edge. If the
   editor of the block fills the screen, close the editor first: the handle shows then.
2. Drag the handle to a block in a column more to the right, or to an Output block. During
   the drag, the canvas shows all 12 × 6 cells, so each block is in reach. The cells that you
   can connect to are marked. The line shows where the cable will go.

<p align="center">
  <img src="images/free-grid-rubber-band.png" width="600" alt="A connection drag: the canvas shows all 12 × 6 cells, the possible targets are marked and a line goes from the handle to the finger">
</p>

A second tap on an Input block opens its menu (**CHANGE INPUT**, **Remove block from the
grid**). An Output block opens its menu (**CHANGE OUTPUT**, **Remove block from the grid**) at
the first tap. A Free Grid preset has no **Split / Mix**: connections do that.

Tap a cable to select it. A panel shows:

- the two ends of the connection,
- **LEVEL**: drag the knob, or turn knob 1,
- **SCENE MODE**: on, a level change is for the current scene only,
- **REMOVE**: removes the connection,
- **✓**: closes the panel.

Each change is one step of **UNDO**. Knob changes less than 0.5 seconds apart are one step, as
for the knobs of a block.

## Levels and scenes

The level of a connection uses the level law of the stock Mixer: the knob goes from **Off**
(silence) to +12 dB, and 0 dB is the default. A cable at Off in the current scene is dimmed.

With **SCENE MODE** on, each scene has its own level. A scene can thus select a path, or set a
balance between two paths. Tetrad writes the levels of a scene when the scene changes, as stock
does for the Splitter and the Mixer. With **SCENE MODE** off, all scenes have the level of the
current scene.

Block parameters, bypass and scenes work as in a stock preset.

## Limits

| Item | Limit |
| --- | --- |
| Blocks | 32, as in a stock preset |
| Connections | 96 |
| Input and Output blocks | One Input block and one Output block for each of the 4 lanes. They are not in the 32 blocks. |
| Direction | Left to right only: the target is in a column more to the right |
| Feedback | None: a connection cannot go back to an earlier column |

When an edit does not fit on the DSP (the cores, their slots or the links between them),
Tetrad does not change the preset and tells you what to remove.

## Latency

- A split or a mix on one DSP core adds no latency.
- Each connection from one core to another adds 32 samples (0.67 ms at 48 kHz).
- Tetrad aligns the paths of a mix, so that they arrive at the same time.

Tetrad puts the blocks on the cores so that the Input Gate and the Global EQ stay on when
possible. Then it selects the fewest core changes on the longest path. Thus a long chain can use
two cores, and have more latency, to keep the Global EQ on. An edit keeps each block on its core
while the result fits. If a new block would turn off the Input Gate or the Global EQ, Tetrad can
move the other blocks to different cores, but only when this keeps more of the two on.

## Edits that stop the sound

These edits load all blocks on the DSP again, and the sound stops for a moment:

- You add, remove, replace or reset a block.
- You change the port of an Input or Output block.
- You add or remove a connection on a path from an input to an output. The removal of a different
  connection can also do this.
- You move a block, and the move removes such a connection, changes the order in which the blocks
  run, or changes the list of a sidechain **SOURCE** that is not Off.
- You change a sidechain **SOURCE**, and the blocks must run in a different order or on different
  cores.
- You change the level of a connection with no split or mix at its ends from 0 dB to a different
  level, or back to 0 dB in all scenes.

A move that changes the number of blocks in the list of a sidechain **SOURCE** that is Off also
stops the sound for a moment, but it does not load the blocks again. This applies only when the
block with that **SOURCE** is on a path from an input to an output.

A Looper block loads again too, and its playback stops. It is not known yet if its recording
stays. Other moves and level changes do not stop the sound.

## Stock CorOS and Cortex Control

- **Stock CorOS** does not see a Free Grid preset. It shows its slot as empty.
- If stock CorOS saves a preset into that slot, the stock preset keeps the slot. When Tetrad
  starts or shows the setlist, it moves the Free Grid preset to the first empty slot of the
  setlist and shows a message. If the setlist is full, the Free Grid preset has no slot, and
  its file stays in the setlist folder.
- Tetrad remembers the last Free Grid preset in its own file, also when the preset moved to
  another slot or setlist. The stock last-preset setting keeps the last stock preset, so a start
  of stock CorOS loads a stock preset. If the Free Grid preset does not load when Tetrad starts, the
  last stock preset plays, and Tetrad tries the Free Grid preset again at the next start. If a
  Free Grid preset now has the slot of the last stock preset, an empty preset loads instead.
- After you answer the DSP error dialog, the next start does not load the Free Grid preset,
  unless you load it again first.
- **Cortex Control** lists a Free Grid preset and shows its blocks in their stock slots,
  without the connections. Value and bypass edits work. Edits of the structure (add, change,
  move or delete a block, the ports, a split or a mix, a recall of a whole preset) are
  refused. Load, rename, delete and move inside a setlist work.
- A Free Grid preset never leaves its `.tfg` file. Tetrad refuses a copy or a move into a
  plugin folder (Cortex Control) and an upload to the cloud (Directory and Cortex Control),
  because stock CorOS and other units would play it as a stock preset.
- A stock preset file (`.pb`) is always a stock preset. If it holds field 7004 (for example a
  copy that another tool made), Tetrad plays it as a stock preset and keeps the field
  unchanged.
- The **phone app** has a list view for Free Grid presets, with no connection edits. It shows
  nothing from a unit yet: the unit does not send presets to the phone today.

## Files

| File | What it holds |
| --- | --- |
| `Presets/<setlist>/<name>.tfg` | The preset, in the stock preset format, with the canvas and the connections in field 7004 |
| `Presets/<setlist>/<name>.tfj` | Its sidecar (name, author, date), in the stock sidecar format |
| `Presets/<setlist>/tetrad-setlist` | The slot of each Free Grid preset of the setlist, in the format of the stock `setlist` file |
| `/media/p4/tetrad/free-grid.ini` | The last Free Grid preset |

Field 7004 holds the cell of each block and of each Input and Output block, the connections
with their levels, and the core of each block at the last save. A load uses the stored cores when they fit, so a preset sounds the
same after each load. A save without a change keeps the same bytes. If field 7004 is not
valid, Tetrad does not load or change the preset and shows a message.

If `tetrad-setlist` is damaged, the setlist shows its stock presets only, and they work as
before. Tetrad shows a message once, never changes or deletes the damaged file, and refuses
to save or copy a Free Grid preset into that setlist, or to swap one with a preset of that
setlist, until you restore a good copy of the file or remove it. A file that names a preset outside the
user storage is damaged too. If you remove the file, the Free Grid presets lose their slots, but their `.tfg`
files stay. If the sidecar of a Free Grid preset is damaged, the preset lists show its file
name.

The stock `setlist`, favorites, recents and search files never name a `.tfg` file. The search
in the Directory on the unit finds Free Grid presets. The Tetrad backup (Remote, Bluetooth)
holds the whole `Presets` folder, so it has the Free Grid presets. If a stock backup keeps them is not known yet.

## Not in this version

- A release build that makes or converts a Free Grid preset.
- A Crossover split.
- Pan on a connection.
- An expression pedal or a stomp switch on a connection level.
- An expression pedal on a sidechain **SOURCE** cannot select a source that needs the blocks to
  run in a different order or on different cores. The source in the preset plays then.
- A conversion of a Free Grid preset back to a stock preset.
- Connection edits from Cortex Control and the phone app.
- Free Grid presets in favorites and recents.
- A way to give a slot back to a Free Grid preset that lost its slot in a full setlist.
