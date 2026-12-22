//! The Copy and Move page (owned; preset ⋮ → Copy or Move). Stock moves a preset only inside
//! its setlist and copies one to another setlist only with Multi Select. This page lists the
//! writable setlists and every slot of the chosen one, so one preset goes to any slot of any
//! setlist. An occupied slot asks before it is replaced.
//!
//! The Save As page (owned) uses the same lists: stock opens the Directory in a save mode
//! (`0x7900c4`, not recovered), with the active setlist chosen (manual "Save As").

use tetrad_assets::Icon;

use super::directory::{SETLIST_SLOTS, bank_size, slot_label};
use super::directory_glyph::Glyph;
use super::directory_lists::{CONTENT, Mark, SIDE_ROW, SIDEBAR, SideRow, sidebar_row};
use crate::layout::{
    BODY, BODY_BOLD, ButtonStyle, CAPTION, LARGE_BOLD, Layout, ListId, Look, MEDIUM,
};
use crate::render::{Align, HEIGHT, WIDTH};
use crate::state::TextTarget;
use crate::*;

const ROW: u32 = 51;

/// The open Copy and Move page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PresetTarget {
    /// The slot of the browsed setlist that is copied or moved.
    pub slot: u64,
    /// Move: the source slot is emptied.
    pub remove: bool,
    /// The setlist whose slots show (`SetlistItem::id`).
    pub setlist: u64,
    /// The occupied slot of `setlist` whose question is open.
    pub conflict: Option<u64>,
}

/// The read-only factory setlist, by its title as the setlist ⋮ menu finds it (the
/// application lists it first only when the factory library can be read).
const FACTORY: &str = "Factory Presets";

/// Setlists a preset can go to, with their sidebar index: all but Factory Presets.
pub(crate) fn writable(snapshot: &UiSnapshot) -> impl Iterator<Item = (usize, &SetlistItem)> {
    (snapshot.setlists.iter().enumerate()).filter(|(_, setlist)| setlist.title != FACTORY)
}

/// The writable setlists whose slots were read: only there is an "Empty" slot known to be
/// empty, so only they can be chosen.
pub(crate) fn targets(snapshot: &UiSnapshot) -> impl Iterator<Item = (usize, &SetlistItem)> {
    let unread = &snapshot.directory.unread_setlists;
    writable(snapshot).filter(|(_, setlist)| !unread.contains(&setlist.id))
}

pub(crate) fn is_target(snapshot: &UiSnapshot, id: u64) -> bool {
    targets(snapshot).any(|(_, setlist)| setlist.id == id)
}

/// The title of slot `slot` of setlist `setlist`; `None` when the slot is empty.
pub(crate) fn slot_title(snapshot: &UiSnapshot, setlist: u64, slot: u64) -> Option<&str> {
    (snapshot.directory.presets.iter())
        .find(|preset| preset.setlist == setlist && preset.slot == slot)
        .map(|preset| preset.title.as_str())
}

impl PresetTarget {
    /// SWAP is only for a move inside the browsed setlist (`DirectoryRequest::MovePreset`).
    fn swaps(&self, snapshot: &UiSnapshot) -> bool {
        self.remove && snapshot.active_setlist == Some(self.setlist)
    }
}

impl UiState {
    /// Preset ⋮ Copy or Move: the page opens on the browsed setlist, or on the first
    /// target when the browsed one is not a target (Factory Presets).
    pub(crate) fn open_target(&mut self, slot: u64, remove: bool) {
        let s = &self.snapshot;
        let setlist = (targets(s).find(|(_, setlist)| s.active_setlist == Some(setlist.id)))
            .or_else(|| targets(s).next())
            .map(|(_, setlist)| setlist.id);
        let Some(setlist) = setlist else {
            return;
        };
        self.reset_scroll(ListId::TargetSetlists);
        self.reset_scroll(ListId::TargetSlots);
        self.directory.target = Some(PresetTarget {
            slot,
            remove,
            setlist,
            conflict: None,
        });
    }

    pub(crate) fn target_setlist(&mut self, id: u64) {
        let chosen = is_target(&self.snapshot, id);
        if let Some(target) = &mut self.directory.target
            && chosen
        {
            target.setlist = id;
            target.conflict = None;
            self.reset_scroll(ListId::TargetSlots);
        }
    }

    /// A slot row: an empty slot takes the preset at once, an occupied one asks first.
    pub(crate) fn target_slot(&mut self, slot: u64) -> Vec<UiCommand> {
        let Some(target) = &mut self.directory.target else {
            return Vec::new();
        };
        let own = self.snapshot.active_setlist == Some(target.setlist) && slot == target.slot;
        if own || slot >= SETLIST_SLOTS || !is_target(&self.snapshot, target.setlist) {
            return Vec::new();
        }
        if slot_title(&self.snapshot, target.setlist, slot).is_some() {
            target.conflict = Some(slot);
            return Vec::new();
        }
        self.send_target(slot, false)
    }

    /// SWAP (`overwrite` false) or OVERWRITE of the occupied-slot question.
    pub(crate) fn confirm_target(&mut self, overwrite: bool) -> Vec<UiCommand> {
        let Some(target) = &mut self.directory.target else {
            return Vec::new();
        };
        if !overwrite && !target.swaps(&self.snapshot) {
            return Vec::new();
        }
        match target.conflict.take() {
            Some(slot) => self.send_target(slot, overwrite),
            None => Vec::new(),
        }
    }

    /// The page closes. A move inside the browsed setlist is the Directory move (SWAP or
    /// OVERWRITE onto an occupied slot); every other copy or move is a one-preset PASTE,
    /// which overwrites an occupied slot.
    fn send_target(&mut self, to: u64, overwrite: bool) -> Vec<UiCommand> {
        let Some(target) = self.directory.target.take() else {
            return Vec::new();
        };
        if target.swaps(&self.snapshot) {
            return self.move_preset(target.slot, to, overwrite);
        }
        let Some(from) = self.snapshot.active_setlist_name() else {
            return Vec::new();
        };
        vec![UiCommand::CopyPresets {
            ids: vec![target.slot],
            from: from.to_owned(),
            setlist: target.setlist,
            remove: target.remove,
            to: PasteTarget::Slots(vec![to]),
        }]
    }
}

/// (O) The open Save As page: the typed name waits for a setlist and a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SaveTarget {
    pub name: String,
    pub instrument: PreferredInstrument,
    /// The setlist whose slots show (`SetlistItem::id`); `None` when no setlist can take a
    /// preset (only New Setlist is offered).
    pub setlist: Option<u64>,
    /// The chosen slot: at first the setlist's first empty slot; `None` when it is full.
    pub slot: Option<u64>,
    /// "This slot is not empty" is open for `slot`.
    pub conflict: bool,
    /// New Setlist was sent: the next setlist that appears is chosen.
    pub new_setlist: bool,
}

/// The first empty slot of setlist `setlist`.
fn first_free(snapshot: &UiSnapshot, setlist: u64) -> Option<u64> {
    (0..SETLIST_SLOTS).find(|&slot| slot_title(snapshot, setlist, slot).is_none())
}

/// The setlist and slot of the loaded preset's writable file: a Save As there is refused
/// (its file is the save source).
fn own_slot(snapshot: &UiSnapshot) -> Option<(u64, u64)> {
    let writable = snapshot.preset_file && !snapshot.preset_read_only;
    (snapshot.preset_setlist.zip(snapshot.preset_id)).filter(|_| writable)
}

impl UiState {
    /// Save as...: the name keyboard. It starts on the name of a Save As of this preset that
    /// did not save yet (backed out or failed), else on the preset's name.
    pub(crate) fn open_save_as(&mut self) {
        let s = &self.snapshot;
        let text = (self.save_as_name.clone()).unwrap_or_else(|| s.preset_title.clone());
        self.open_keyboard(TextTarget::PresetSaveAs, text);
    }

    /// The Save As page after the name: the loaded preset's setlist, else the browsed one,
    /// else the first writable one, with its first empty slot chosen.
    pub(crate) fn open_save_target(&mut self, name: String, instrument: PreferredInstrument) {
        let s = &self.snapshot;
        let setlist = [
            s.preset_setlist.filter(|_| !s.preset_read_only),
            s.active_setlist,
        ]
        .into_iter()
        .flatten()
        .find(|&id| is_target(s, id))
        .or_else(|| targets(s).next().map(|(_, setlist)| setlist.id));
        self.save_as_name = Some(name.clone());
        self.reset_scroll(ListId::TargetSetlists);
        self.save_target = Some(SaveTarget {
            name,
            instrument,
            setlist: None,
            slot: None,
            conflict: false,
            new_setlist: false,
        });
        if let Some(setlist) = setlist {
            self.save_target_setlist(setlist);
        }
    }

    /// Show setlist `id` and choose its first empty slot, scrolled into view.
    fn save_target_setlist(&mut self, id: u64) {
        if !is_target(&self.snapshot, id) {
            return;
        }
        let slot = first_free(&self.snapshot, id);
        if let Some(target) = &mut self.save_target {
            target.setlist = Some(id);
            target.slot = slot;
            target.conflict = false;
        }
        let offset = slot.unwrap_or(0).saturating_sub(2) as i32 * ROW as i32;
        self.reset_scroll(ListId::TargetSlots);
        self.scroll.insert(ListId::TargetSlots, offset);
    }

    pub(crate) fn save_target_control(&mut self, control: SaveTargetControl) -> Vec<UiCommand> {
        let own = own_slot(&self.snapshot);
        let Some(target) = &mut self.save_target else {
            return Vec::new();
        };
        match control {
            SaveTargetControl::Setlist(id) => self.save_target_setlist(id),
            SaveTargetControl::Slot(slot) => {
                if slot < SETLIST_SLOTS && target.setlist.zip(Some(slot)) != own {
                    target.slot = Some(slot);
                    target.conflict = false;
                }
            }
            SaveTargetControl::NewSetlist => {
                target.new_setlist = true;
                self.open_keyboard(TextTarget::SetlistName, String::new());
            }
            SaveTargetControl::Save => {
                let (Some(setlist), Some(slot)) = (target.setlist, target.slot) else {
                    return Vec::new();
                };
                // A Free Grid save into a slot that filled up goes to the application, which
                // refuses it with a message.
                if self.snapshot.free_grid.is_none()
                    && slot_title(&self.snapshot, setlist, slot).is_some()
                {
                    target.conflict = true;
                    return Vec::new();
                }
                return self.send_save_as(false);
            }
            SaveTargetControl::Overwrite if target.conflict => return self.send_save_as(true),
            SaveTargetControl::Overwrite => {}
        }
        Vec::new()
    }

    /// The page closes and the save goes to the chosen slot; the typed name stays in
    /// `save_as_name` until the application confirms the save.
    fn send_save_as(&mut self, overwrite: bool) -> Vec<UiCommand> {
        let Some(target) = self.save_target.take() else {
            return Vec::new();
        };
        let (Some(setlist), Some(slot)) = (target.setlist, target.slot) else {
            return Vec::new();
        };
        vec![UiCommand::SavePresetAs {
            name: target.name,
            target: Some(SaveSlot {
                setlist,
                slot,
                overwrite,
            }),
            instrument: target.instrument,
        }]
    }

    /// Back on the page: the question closes, else the page goes back to the name keyboard
    /// with the typed name and instrument.
    pub(crate) fn save_target_back(&mut self) {
        if let Some(target) = &mut self.save_target
            && std::mem::take(&mut target.conflict)
        {
            return;
        }
        let Some(target) = self.save_target.take() else {
            return;
        };
        self.open_keyboard(TextTarget::PresetSaveAs, target.name);
        if let Some(keyboard) = &mut self.keyboard {
            keyboard.instrument = target.instrument;
        }
    }

    /// A new setlist list: a setlist made from the page is chosen; else the page keeps its
    /// setlist by title (ids are list positions), and a setlist that is gone shows no slots.
    pub(crate) fn follow_save_target(&mut self, old: &[SetlistItem]) {
        let s = &self.snapshot;
        let Some(target) = &mut self.save_target else {
            return;
        };
        let added = (s.setlists.iter())
            .find(|item| !old.iter().any(|before| before.title == item.title))
            .map(|item| item.id);
        if target.new_setlist
            && let Some(id) = added
        {
            target.new_setlist = false;
            return self.save_target_setlist(id);
        }
        let kept = (target.setlist)
            .and_then(|id| old.iter().find(|before| before.id == id))
            .and_then(|before| s.setlists.iter().find(|item| item.title == before.title))
            .map(|item| item.id);
        target.setlist = kept;
        if kept.is_none() {
            target.slot = None;
            target.conflict = false;
        }
    }
}

/// The Save As page: CANCEL, "Save <name> to:", the chosen setlist and slot, SAVE; the
/// writable setlists with New Setlist, then the slots of the chosen one.
pub(super) fn save_page(ui: &UiState, l: &mut Layout, target: &SaveTarget) {
    let p = l.palette;
    let s = &ui.snapshot;
    let size = bank_size(s);
    l.push(Rect::new(0, 0, WIDTH, HEIGHT), "", Look::Fill(p.background));
    l.control(
        Rect::new(8, 8, 66, 44),
        Control::Back,
        true,
        "CANCEL",
        Look::IconButton {
            icon: Icon::Close,
            fill: p.surface,
        },
    );
    l.text(
        Rect::new(86, 6, 580, 24),
        format!("Save {} to:", target.name),
        BODY_BOLD,
        p.text,
        Align::Left,
    );
    let setlist = (target.setlist)
        .and_then(|id| s.setlists.iter().find(|setlist| setlist.id == id))
        .map(|setlist| setlist.title.as_str());
    let caption = match (setlist, target.slot) {
        (Some(setlist), Some(slot)) => format!("{setlist}, slot {}", slot_label(slot, size)),
        (Some(setlist), None) if s.free_grid.is_some() => format!("{setlist} is full"),
        (Some(setlist), None) => format!("{setlist} is full: choose a slot to replace"),
        (None, _) => "Choose a setlist, then a slot".to_owned(),
    };
    l.text(
        Rect::new(86, 30, 580, 22),
        caption,
        CAPTION,
        p.muted,
        Align::Left,
    );
    l.button(
        Rect::new(680, 8, 112, 44),
        Control::SaveTarget(SaveTargetControl::Save),
        target.setlist.is_some() && target.slot.is_some(),
        "SAVE",
        ButtonStyle::Primary,
    );
    let control = |id| Control::SaveTarget(SaveTargetControl::Setlist(id));
    let new_setlist = SideRow {
        dim: true,
        ..SideRow::new(
            Control::SaveTarget(SaveTargetControl::NewSetlist),
            "New Setlist",
            Mark::Glyph(Glyph::FolderPlus),
        )
    };
    setlist_rows(ui, l, target.setlist, control, Some(new_setlist));
    if let Some(setlist) = target.setlist {
        let own = own_slot(s)
            .filter(|(id, _)| *id == setlist)
            .map(|(_, slot)| slot);
        let control = |slot| Control::SaveTarget(SaveTargetControl::Slot(slot));
        slot_rows(
            ui,
            l,
            setlist,
            own,
            target.slot,
            s.free_grid.is_some(),
            control,
        );
    } else {
        l.panel(CONTENT, p.panel, 8.0, None);
    }
    if let (true, Some(setlist), Some(slot)) = (target.conflict, target.setlist, target.slot) {
        let name = slot_title(s, setlist, slot).unwrap_or_default();
        let body = format!(
            "{} holds {name}.\nOverwrite - {name} is deleted and {} takes its slot.",
            slot_label(slot, size),
            target.name
        );
        let overwrite = Control::SaveTarget(SaveTargetControl::Overwrite);
        slot_question(l, body, None, overwrite);
    }
}

/// The page: CANCEL and the title, the writable setlists (an unread one dimmed), then the
/// slots of the chosen one.
pub(super) fn page(ui: &UiState, l: &mut Layout, target: &PresetTarget) {
    let p = l.palette;
    let s = &ui.snapshot;
    let size = bank_size(s);
    l.control(
        Rect::new(8, 8, 66, 44),
        Control::Back,
        true,
        "CANCEL",
        Look::IconButton {
            icon: Icon::Close,
            fill: p.surface,
        },
    );
    let title = (s.presets.iter())
        .find(|preset| preset.id == target.slot)
        .map_or("", |preset| preset.title.as_str());
    let verb = if target.remove { "Move" } else { "Copy" };
    l.text(
        Rect::new(86, 6, 700, 24),
        format!("{verb} {} {title} to:", slot_label(target.slot, size)),
        BODY_BOLD,
        p.text,
        Align::Left,
    );
    l.text(
        Rect::new(86, 30, 700, 22),
        "Choose a setlist, then a slot",
        CAPTION,
        p.muted,
        Align::Left,
    );
    setlists(ui, l, target);
    slots(ui, l, target);
    if let Some(slot) = target.conflict {
        conflict(ui, l, target, slot);
    }
}

/// The writable setlists (an unread one disabled), `extra` last.
fn setlist_rows(
    ui: &UiState,
    l: &mut Layout,
    chosen: Option<u64>,
    control: impl Fn(u64) -> Control,
    extra: Option<SideRow>,
) {
    let p = l.palette;
    l.panel(SIDEBAR, p.panel, 8.0, None);
    let rows: Vec<SideRow> = writable(&ui.snapshot)
        .map(|(index, setlist)| SideRow {
            selected: Some(setlist.id) == chosen,
            enabled: is_target(&ui.snapshot, setlist.id),
            ..SideRow::new(
                control(setlist.id),
                setlist.title.clone(),
                Mark::Setlist(index),
            )
        })
        .chain(extra)
        .collect();
    l.scroll(
        ListId::TargetSetlists,
        SIDEBAR,
        rows.len() as u32 * SIDE_ROW,
        ui.offset(ListId::TargetSetlists),
        |l, top| {
            for (index, row) in rows.into_iter().enumerate() {
                let y = top + (index as u32 * SIDE_ROW) as i32;
                sidebar_row(l, Rect::new(SIDEBAR.x, y, SIDEBAR.width, SIDE_ROW), row);
            }
        },
    );
}

/// Every slot of setlist `setlist`: "1A Name", or a faint "Empty". `own` (the preset's own
/// slot) is green and cannot be chosen; `chosen` is highlighted. With `empty_only` (O: a
/// Free Grid preset does not replace a preset) an occupied slot is dimmed and cannot be chosen.
fn slot_rows(
    ui: &UiState,
    l: &mut Layout,
    setlist: u64,
    own: Option<u64>,
    chosen: Option<u64>,
    empty_only: bool,
    control: impl Fn(u64) -> Control,
) {
    let p = l.palette;
    let s = &ui.snapshot;
    let size = bank_size(s);
    l.panel(CONTENT, p.panel, 8.0, None);
    let mut titles = vec![None; SETLIST_SLOTS as usize];
    for preset in (s.directory.presets.iter()).filter(|preset| preset.setlist == setlist) {
        if let Some(title) = titles.get_mut(preset.slot as usize) {
            *title = Some(preset.title.as_str());
        }
    }
    l.scroll(
        ListId::TargetSlots,
        CONTENT,
        SETLIST_SLOTS as u32 * ROW,
        ui.offset(ListId::TargetSlots),
        |l, top| {
            for (slot, title) in (0u64..).zip(titles) {
                let b = Rect::new(
                    CONTENT.x,
                    top + (slot as u32 * ROW) as i32,
                    CONTENT.width,
                    ROW,
                );
                let is_own = own == Some(slot);
                if chosen == Some(slot) {
                    l.push(b, "", Look::Fill(p.surface));
                }
                let label = slot_label(slot, size);
                let name = title.unwrap_or("Empty");
                l.control(
                    b,
                    control(slot),
                    !(is_own || empty_only && title.is_some()),
                    format!("{label} {name}"),
                    Look::Area,
                );
                let color = match title {
                    _ if is_own => p.accent,
                    Some(_) if empty_only => p.muted,
                    Some(_) => p.text,
                    None => p.faint,
                };
                l.text(
                    Rect::new(b.x + 16, b.y, 48, b.height),
                    label,
                    BODY,
                    p.muted,
                    Align::Left,
                );
                l.text(
                    Rect::new(b.x + 72, b.y, b.width - 88, b.height),
                    name,
                    BODY,
                    color,
                    Align::Left,
                );
            }
        },
    );
}

/// "This slot is not empty": CANCEL, SWAP when `swap` is given, and OVERWRITE.
fn slot_question(l: &mut Layout, body: String, swap: Option<Control>, overwrite: Control) {
    let p = l.palette;
    l.overlay();
    let panel = Rect::new(120, 110, 560, 260);
    l.panel(panel, p.panel, 8.0, None);
    l.text(
        Rect::new(144, 126, 512, 28),
        "This slot is not empty",
        LARGE_BOLD,
        p.text,
        Align::Left,
    );
    l.paragraph(Rect::new(144, 166, 512, 110), body, MEDIUM, p.muted);
    l.button(
        Rect::new(144, 294, 160, 48),
        Control::Back,
        true,
        "CANCEL",
        ButtonStyle::Secondary,
    );
    if let Some(swap) = swap {
        l.button(
            Rect::new(320, 294, 160, 48),
            swap,
            true,
            "SWAP",
            ButtonStyle::Primary,
        );
    }
    l.button(
        Rect::new(496, 294, 160, 48),
        overwrite,
        true,
        "OVERWRITE",
        ButtonStyle::Danger,
    );
}

fn setlists(ui: &UiState, l: &mut Layout, target: &PresetTarget) {
    let control = |id| Control::Library(LibraryControl::TargetSetlist(id));
    setlist_rows(ui, l, Some(target.setlist), control, None);
}

/// The browsed setlist shows the preset's own slot green; it cannot be chosen.
fn slots(ui: &UiState, l: &mut Layout, target: &PresetTarget) {
    let s = &ui.snapshot;
    let own = (s.active_setlist == Some(target.setlist)).then_some(target.slot);
    let control = |slot| Control::Library(LibraryControl::TargetSlot(slot));
    slot_rows(ui, l, target.setlist, own, None, false, control);
}

/// "This slot is not empty": CANCEL, SWAP (a move inside the browsed setlist) and OVERWRITE.
fn conflict(ui: &UiState, l: &mut Layout, target: &PresetTarget, slot: u64) {
    let s = &ui.snapshot;
    let name = slot_title(s, target.setlist, slot).unwrap_or_default();
    let swaps = target.swaps(s);
    let slot = slot_label(slot, bank_size(s));
    let body = if swaps {
        format!(
            "{slot} holds {name}.\nSwap - the two presets change places.\nOverwrite - {name} \
             is deleted."
        )
    } else {
        format!("{slot} holds {name}.\nOverwrite - {name} is deleted.")
    };
    let answer = |overwrite| Control::Library(LibraryControl::ConfirmMove { overwrite });
    slot_question(l, body, swaps.then(|| answer(false)), answer(true));
}
