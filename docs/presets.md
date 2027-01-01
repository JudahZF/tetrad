# Presets and scenes

How to manage presets and edit scenes.

- [Save](#save)
- [Save as](#save-as)
- [Delete a preset](#delete-a-preset)
- [Directory](#directory)
- [Favorites](#favorites)
- [Choose a scene](#choose-a-scene)
- [Edit scenes](#edit-scenes)

When a preset comes from a newer CorOS, Tetrad checks what the installed catalog can
load. It refuses the preset if it would lose a block, extra parameters, extra lane controls
or tempo models. It also refuses incomplete version information from a newer build.
The source file stays unchanged. Unknown fields in scene values survive conversion,
parameter edits and changes to scene mode. Each scene also keeps its unknown fields
when you change block bypass or move a sidechain source. Block meters are read-only.

## Save

Tap the save button at the top right of the Grid. Tetrad writes your changes into the preset's
file. Saving in place keeps unknown fields in the preset's JSON file. The cloud ID and
description still clear on save.

The button shows a green tick for 2 seconds after the file is written. It shows the tick only
after a save that wrote the file. An undo back to the saved preset, a load or a failed save
does not show it. A new edit or a load removes a tick that still shows.

A preset in **Factory Presets** cannot change. Its save button shows the Save As icon, and Save
opens [Save as](#save-as), so you keep a copy in your own setlist. **Edit Details** and
**Delete Preset** are grey for these presets.

## Save as

1. Open the ⋮ menu and tap **Save as...**.
2. Type a name. You can also choose the preferred instrument. Tap the forward button.
3. Choose where the copy goes. The page shows your setlists and the slots of the chosen
   setlist. At first it shows the preset's setlist, and its first empty slot is chosen. For a
   Factory preset, it shows the setlist you browse, or else your first setlist. The title
   names the setlist and slot.
   - Tap another setlist or slot to change it. **Factory Presets** is not in the list, because
     it is read-only. The slot of the preset you save from is green, and you cannot choose it.
   - Tap **New Setlist** to make a setlist. When it shows, it is chosen with its first empty
     slot.
4. Tap **SAVE**.

If the slot holds a preset, Tetrad asks first. **OVERWRITE** replaces that preset; **CANCEL**
keeps it. If a preset gets into the slot after you chose it, Tetrad does not save, and tells
you why.

**CANCEL** on the page goes back to your name. If a save does not finish, the next Save As
starts with the name you typed.

A preset that has no file yet saves into its own slot after you type the name.

## Delete a preset

The Delete Preset question names the slot, the preset and its setlist, for example: "Are you
sure you want to delete 1A Clean from Live?".

## Directory

The Directory marks the playing slot only in its own setlist. Switching presets in that
setlist reuses the listing until it needs a refresh. Tetrad records saved setlist presets in
Recents at load time. The list refreshes when you open the Directory or view preset Recents.
The Directory also refreshes when Cortex Control imports a plugin preset or changes a
plugin folder.

Search counts matches in all three tabs. It sorts each tab when you open it and reuses the
order while you scroll. It lays out only the rows in view.

## Favorites

- In the Directory, open a preset row's ⋮ menu. Tap **Add to Favorites** to add that file
  or **In your favorites** to remove it. The file belongs to the setlist you are browsing.
- On the Grid, **Add to favorites** in the ⋮ menu targets the loaded preset.

## Choose a scene

Tap the scene letter at the top right of the Grid or Gig View. A list of the eight scenes
opens, in every footswitch mode. Tap a scene to play it. Tap the letter again, or outside the
list, to close it. During a bank preview, the letter does nothing.

## Edit scenes

In Gig View, in Scene mode, tap **EDIT SCENE** on a scene. The editor shows the eight scenes.
Choose a scene, then:

- Tap the name field to type its name.
- Tap a colour swatch to give it a colour.

Tap **SAVE**. Tetrad changes only the names and colours you edited. The other scenes keep their
stored names and colours. **CLOSE** discards your edits.
