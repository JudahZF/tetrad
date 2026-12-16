//! The full-screen Main Menu (CorOS 4.2.0, `crate::main_menu`). (C) It fills the screen, keeps
//! its items in categories, opens on the last category and shows up to nine shortcuts. (O) The
//! layout is Tetrad's, in the stock Settings frame: the title and ✕ at the top, the shortcut
//! strip under them, three tabs and up to eight items in two columns.

use tetrad_assets::{Icon, IconSize};

use crate::layout::{BODY, CAPTION, Layout, Look, MEDIUM};
use crate::render::{Align, HEIGHT, WIDTH};
use crate::*;

const MARGIN: i32 = 8;
const SHORTCUTS: Rect = Rect::new(8, 60, 784, 92);
const TILE: u32 = 80;
const TILE_GAP: u32 = 6;
const CATEGORIES: Rect = Rect::new(8, 160, 784, 56);

/// An item can run now. `0x003bbb90`: without a file, Save as, Edit Details, favorites and
/// Delete are grey. (O) A read-only file (Factory Presets) cannot be renamed or deleted; Save
/// as copies it. Copy and Swap Scene wait for the end of a bank preview.
pub(crate) fn item_enabled(s: &UiSnapshot, item: MenuItem) -> bool {
    let loaded = s.preset_id.is_some() && s.preset_file;
    match item {
        MenuItem::SaveAs | MenuItem::ToggleFavorite => loaded,
        MenuItem::EditDetails | MenuItem::DeletePreset => loaded && !s.preset_read_only,
        MenuItem::CopyScene | MenuItem::SwapScene => !s.bank_preview_active,
        MenuItem::CreateNew
        | MenuItem::NewNeuralCapture
        | MenuItem::ModesConfiguration
        | MenuItem::Tempo
        | MenuItem::CpuMonitor
        | MenuItem::Mappings
        | MenuItem::Settings
        | MenuItem::Io
        | MenuItem::Tuner
        | MenuItem::Gig
        | MenuItem::Connection
        | MenuItem::Backups
        | MenuItem::Updates
        | MenuItem::TetradUpdates => true,
    }
}

/// The row label: the stock 4.1.0 menu labels.
fn label(s: &UiSnapshot, item: MenuItem) -> String {
    let scene = s.selected_scene.letter();
    match item {
        MenuItem::CreateNew => "Create New".into(),
        MenuItem::SaveAs => "Save as...".into(),
        MenuItem::EditDetails => "Edit Details".into(),
        // The runtime label (`0x003bb9a0`, `0xa35818`), not the populate default.
        MenuItem::ToggleFavorite if s.favorite => "In your favorites".into(),
        MenuItem::ToggleFavorite => "Add to favorites".into(),
        MenuItem::DeletePreset => "Delete Preset".into(),
        MenuItem::CopyScene => format!("Copy Scene {scene}"),
        MenuItem::SwapScene => format!("Swap Scene {scene}"),
        MenuItem::NewNeuralCapture => "New Neural Capture".into(),
        MenuItem::ModesConfiguration => "Modes Configuration".into(),
        MenuItem::Tempo => "Tempo".into(),
        MenuItem::CpuMonitor => "CPU Monitor".into(),
        // Owned (Tetrad): Mappings in place of stock Preset MIDI Out. The label names MIDI Out
        // so that a stock user finds it.
        MenuItem::Mappings => "Mappings and MIDI Out".into(),
        MenuItem::Settings => "Settings".into(),
        MenuItem::Io => "I/O Settings".into(),
        MenuItem::Tuner => "Tuner".into(),
        MenuItem::Gig => "Gig View".into(),
        MenuItem::Connection => "Connection".into(),
        MenuItem::Backups => "Backups".into(),
        MenuItem::Updates => "CorOS Updates".into(),
        MenuItem::TetradUpdates => "Tetrad Updates".into(),
    }
}

/// (O) The shortcut tile label: short enough for an 80 px tile.
fn short_label(s: &UiSnapshot, item: MenuItem) -> String {
    let scene = s.selected_scene.letter();
    match item {
        MenuItem::CreateNew => "New".into(),
        MenuItem::SaveAs => "Save as".into(),
        MenuItem::EditDetails => "Details".into(),
        MenuItem::ToggleFavorite => "Favorite".into(),
        MenuItem::DeletePreset => "Delete".into(),
        MenuItem::CopyScene => format!("Copy {scene}"),
        MenuItem::SwapScene => format!("Swap {scene}"),
        MenuItem::NewNeuralCapture => "Capture".into(),
        MenuItem::ModesConfiguration => "Modes".into(),
        MenuItem::Tempo => "Tempo".into(),
        MenuItem::CpuMonitor => "CPU".into(),
        MenuItem::Mappings => "Mappings".into(),
        MenuItem::Settings => "Settings".into(),
        MenuItem::Io => "I/O".into(),
        MenuItem::Tuner => "Tuner".into(),
        MenuItem::Gig => "Gig".into(),
        MenuItem::Connection => "Wi-Fi".into(),
        MenuItem::Backups => "Backups".into(),
        MenuItem::Updates => "CorOS".into(),
        MenuItem::TetradUpdates => "Tetrad".into(),
    }
}

fn icon(item: MenuItem) -> Icon {
    match item {
        MenuItem::CreateNew => Icon::Spark,
        MenuItem::SaveAs => Icon::SaveArrow,
        MenuItem::EditDetails => Icon::Edit,
        MenuItem::ToggleFavorite => Icon::Star,
        MenuItem::DeletePreset => Icon::TrashCross,
        MenuItem::CopyScene => Icon::Copy,
        MenuItem::SwapScene => Icon::Swap,
        MenuItem::NewNeuralCapture => Icon::NeuralCaptureMenu,
        MenuItem::ModesConfiguration => Icon::Footswitch,
        MenuItem::Tempo => Icon::Metronome,
        MenuItem::CpuMonitor => Icon::Chip,
        MenuItem::Mappings => Icon::Midi,
        MenuItem::Settings => Icon::Gear,
        MenuItem::Io => Icon::Device,
        MenuItem::Tuner => Icon::Tuner,
        MenuItem::Gig => Icon::Gig,
        MenuItem::Connection => Icon::Wifi,
        MenuItem::Backups => Icon::CloudSync,
        MenuItem::Updates => Icon::Sync,
        MenuItem::TetradUpdates => Icon::Download,
    }
}

fn category_icon(category: MenuCategory) -> Icon {
    match category {
        MenuCategory::Preset => Icon::ModePreset,
        MenuCategory::General => Icon::Device,
        MenuCategory::System => Icon::Gear,
    }
}

pub(super) fn layout(ui: &UiState, l: &mut Layout) {
    let p = l.palette;
    let s = &ui.snapshot;
    let menu = &ui.main_menu;
    // An available update puts a green dot on CorOS Updates and on
    // its category or shortcut.
    let update = s.updater.available_version.is_some();
    l.panel(Rect::new(0, 0, WIDTH, HEIGHT), p.background, 0.0, None);
    let free = crate::widgets::page_header(l, "Main Menu", Control::Back, Icon::Close);
    // Owned (Tetrad): while Remote runs and its "Show PIN in menu" switch is on, the PIN shows
    // in the title row as soon as the menu opens. A tap opens Settings → Tetrad → Remote.
    if let Some(pin) = s.remote.pin.as_ref().filter(|_| s.remote.pin_in_menu) {
        let width = 200.min(free.width);
        l.control(
            Rect::new(free.right() - width as i32, free.y, width, free.height),
            Control::Menu(MenuAction::Remote),
            true,
            format!("Remote #{pin}"),
            Look::Button {
                style: crate::layout::ButtonStyle::Tab { selected: false },
                icon: Some(Icon::Wifi),
                font: None,
            },
        );
    }

    l.panel(SHORTCUTS, p.panel, 8.0, None);
    let shortcuts = menu.shortcuts.items();
    if shortcuts.is_empty() {
        l.text(
            SHORTCUTS.inset(16, 0),
            format!("Hold an item to add it here as a shortcut (up to {MAX_SHORTCUTS})."),
            BODY,
            p.muted,
            Align::Center,
        );
    }
    for (index, item) in shortcuts.iter().enumerate() {
        let tile = Rect::new(
            SHORTCUTS.x + MARGIN + (index as u32 * (TILE + TILE_GAP)) as i32,
            SHORTCUTS.y + MARGIN,
            TILE,
            SHORTCUTS.height - 2 * MARGIN as u32,
        );
        let color = if item_enabled(s, *item) {
            p.text
        } else {
            p.faint
        };
        l.panel(tile, p.surface, 6.0, None);
        l.push(
            Rect::new(tile.x, tile.y + 10, tile.width, 28),
            "",
            Look::Glyph {
                icon: icon(*item),
                size: IconSize::Medium,
                color,
            },
        );
        l.text(
            Rect::new(tile.x + 2, tile.y + 44, tile.width - 4, 24),
            short_label(s, *item),
            CAPTION,
            color,
            Align::Center,
        );
        if update && *item == MenuItem::Updates {
            let dot = Rect::new(tile.right() - 14, tile.y + 6, 8, 8);
            l.push(dot, "", Look::Dot { color: p.accent });
        }
        // (O) Always live, so that a hold removes a shortcut that cannot run now; a tap on
        // it does nothing then (`UiState::menu_shortcut`).
        l.control(
            tile,
            Control::MenuShortcut(*item),
            true,
            label(s, *item),
            Look::Area,
        );
    }

    l.panel(CATEGORIES, p.panel, 8.0, None);
    for (index, category) in MenuCategory::ALL.into_iter().enumerate() {
        let row = Rect::new(
            CATEGORIES.x + index as i32 * 261,
            CATEGORIES.y,
            261,
            CATEGORIES.height,
        );
        let current = category == menu.category;
        crate::widgets::list_row(
            l,
            row,
            Control::MenuCategory(category),
            true,
            category.title(),
            Some(category_icon(category)),
            current,
            None,
        );
        let settings = MenuItem::Settings.category();
        if update && !current && category == settings {
            let dot = Rect::new(row.right() - 22, row.y + (row.height as i32 - 8) / 2, 8, 8);
            l.push(dot, "", Look::Dot { color: p.accent });
        }
    }

    for (index, item) in menu.category.items().enumerate() {
        let bounds = Rect::new(
            8 + (index as i32 / 4) * 396,
            224 + (index as i32 % 4) * 64,
            388,
            56,
        );
        l.panel(bounds, p.panel, 8.0, None);
        let on = item == MenuItem::CpuMonitor && ui.show_cpu;
        let pinned = menu.shortcuts.contains(item);
        let value = match (on, pinned) {
            (true, true) => "On · Shortcut",
            (true, false) => "On",
            (false, true) => "Shortcut",
            (false, false) => "",
        };
        let text = label(s, item);
        // The stock place (4.1.0), or after the label when a value fills it.
        let dot_x = if value.is_empty() {
            bounds.right() - 43
        } else {
            bounds.x + 54 + MEDIUM.width(&text).ceil() as i32 + 12
        };
        l.control(
            bounds,
            Control::Menu(item.action()),
            item_enabled(s, item),
            text,
            Look::ListRow {
                icon: Some(icon(item)),
                value: value.into(),
                selected: false,
                divider: false,
                menu: false,
                font: MEDIUM,
            },
        );
        if update && item == MenuItem::Updates {
            let dot = Rect::new(dot_x, bounds.y + (bounds.height as i32 - 16) / 2, 16, 16);
            l.push(dot, "", Look::Dot { color: p.accent });
        }
    }
}
