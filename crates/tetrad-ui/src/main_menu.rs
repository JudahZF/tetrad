//! (C) Main Menu categories, pinning and last category from the CorOS 4.2 manual §4.
//! (O) Tetrad stores the menu separately from stock settings.

use crate::{IoTab, MenuAction, Screen, SettingsPage};

/// (C) "Pin up to nine items as shortcuts" (CorOS 4.2.0 release notes).
pub const MAX_SHORTCUTS: usize = 9;

/// A Main Menu category, in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuCategory {
    #[default]
    Preset,
    General,
    System,
}

impl MenuCategory {
    pub const ALL: [Self; 3] = [Self::Preset, Self::General, Self::System];

    /// The stored name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Preset => "preset",
            Self::General => "general",
            Self::System => "system",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.key() == key)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Preset => "Preset",
            Self::General => "General",
            Self::System => "System",
        }
    }

    /// The items of the category, in menu order.
    pub fn items(self) -> impl Iterator<Item = MenuItem> {
        MenuItem::ALL
            .into_iter()
            .filter(move |item| item.category() == self)
    }
}

/// An item of the Main Menu that can be a shortcut. (O) The Remote PIN row is not one: it
/// shows only while Remote runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    CreateNew,
    SaveAs,
    EditDetails,
    ToggleFavorite,
    DeletePreset,
    CopyScene,
    SwapScene,
    NewNeuralCapture,
    ModesConfiguration,
    Tempo,
    CpuMonitor,
    Mappings,
    Settings,
    Io,
    Tuner,
    Gig,
    Connection,
    Backups,
    Updates,
    TetradUpdates,
}

impl MenuItem {
    /// Menu order.
    pub const ALL: [Self; 20] = [
        Self::CreateNew,
        Self::SaveAs,
        Self::EditDetails,
        Self::ToggleFavorite,
        Self::DeletePreset,
        Self::CopyScene,
        Self::SwapScene,
        Self::NewNeuralCapture,
        Self::ModesConfiguration,
        Self::Tempo,
        Self::CpuMonitor,
        Self::Mappings,
        Self::Settings,
        Self::Io,
        Self::Tuner,
        Self::Gig,
        Self::Connection,
        Self::Backups,
        Self::Updates,
        Self::TetradUpdates,
    ];

    /// The stored name.
    pub fn key(self) -> &'static str {
        match self {
            Self::CreateNew => "create_new",
            Self::SaveAs => "save_as",
            Self::EditDetails => "edit_details",
            Self::ToggleFavorite => "favorite",
            Self::DeletePreset => "delete_preset",
            Self::CopyScene => "copy_scene",
            Self::SwapScene => "swap_scene",
            Self::NewNeuralCapture => "new_neural_capture",
            Self::ModesConfiguration => "modes_configuration",
            Self::Tempo => "tempo",
            Self::CpuMonitor => "cpu_monitor",
            Self::Mappings => "mappings",
            Self::Settings => "settings",
            Self::Io => "io",
            Self::Tuner => "tuner",
            Self::Gig => "gig",
            Self::Connection => "connection",
            Self::Backups => "backups",
            Self::Updates => "updates",
            Self::TetradUpdates => "tetrad_updates",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.key() == key)
    }

    pub fn category(self) -> MenuCategory {
        match self {
            Self::CreateNew
            | Self::SaveAs
            | Self::EditDetails
            | Self::ToggleFavorite
            | Self::DeletePreset
            | Self::CopyScene
            | Self::SwapScene
            | Self::Mappings => MenuCategory::Preset,
            Self::NewNeuralCapture
            | Self::ModesConfiguration
            | Self::Tempo
            | Self::CpuMonitor
            | Self::Io
            | Self::Tuner
            | Self::Gig => MenuCategory::General,
            Self::Settings
            | Self::Connection
            | Self::Backups
            | Self::Updates
            | Self::TetradUpdates => MenuCategory::System,
        }
    }

    pub fn action(self) -> MenuAction {
        match self {
            Self::CreateNew => MenuAction::CreateNew,
            Self::SaveAs => MenuAction::SaveAs,
            Self::EditDetails => MenuAction::EditDetails,
            Self::ToggleFavorite => MenuAction::ToggleFavorite,
            Self::DeletePreset => MenuAction::DeletePreset,
            Self::CopyScene => MenuAction::CopyScene,
            Self::SwapScene => MenuAction::SwapScene,
            Self::NewNeuralCapture => MenuAction::NewNeuralCapture,
            Self::ModesConfiguration => MenuAction::ModesConfiguration,
            Self::Tempo => MenuAction::Tempo,
            Self::CpuMonitor => MenuAction::CpuMonitor,
            Self::Mappings => MenuAction::Mappings,
            Self::Settings => MenuAction::Settings,
            Self::Io => MenuAction::OpenPage(Screen::Io(IoTab::Input1)),
            Self::Tuner => MenuAction::OpenPage(Screen::Tuner),
            Self::Gig => MenuAction::OpenPage(Screen::Gig),
            Self::Connection => MenuAction::OpenPage(Screen::Settings(SettingsPage::Connection)),
            Self::Backups => MenuAction::OpenPage(Screen::Settings(SettingsPage::Backups)),
            Self::Updates => MenuAction::OpenPage(Screen::Settings(SettingsPage::Updates)),
            Self::TetradUpdates => {
                MenuAction::OpenPage(Screen::Settings(SettingsPage::TetradUpdates))
            }
        }
    }

    pub fn from_action(action: MenuAction) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.action() == action)
    }
}

/// Pinned items in pin order: at most [`MAX_SHORTCUTS`], each once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shortcuts(Vec<MenuItem>);

/// Pinning failed: [`MAX_SHORTCUTS`] items are pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutsFull;

impl Shortcuts {
    /// The first [`MAX_SHORTCUTS`] distinct items.
    pub fn new(items: impl IntoIterator<Item = MenuItem>) -> Self {
        let mut shortcuts = Self::default();
        for item in items {
            // Repeats and items past the limit are dropped.
            _ = shortcuts.pin(item);
        }
        shortcuts
    }

    pub fn items(&self) -> &[MenuItem] {
        &self.0
    }

    pub fn contains(&self, item: MenuItem) -> bool {
        self.0.contains(&item)
    }

    /// Adds `item` at the end. A pinned item stays where it is.
    pub fn pin(&mut self, item: MenuItem) -> Result<(), ShortcutsFull> {
        if self.contains(item) {
            return Ok(());
        }
        if self.0.len() >= MAX_SHORTCUTS {
            return Err(ShortcutsFull);
        }
        self.0.push(item);
        Ok(())
    }

    pub fn unpin(&mut self, item: MenuItem) {
        self.0.retain(|pinned| *pinned != item);
    }
}

/// The stored Main Menu state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MainMenuView {
    /// (C) The menu opens on the last category visited.
    pub category: MenuCategory,
    pub shortcuts: Shortcuts,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_hold_nine_distinct_items_in_pin_order() {
        let shortcuts = Shortcuts::new([MenuItem::Tempo, MenuItem::Tempo, MenuItem::SaveAs]);
        assert_eq!(shortcuts.items(), [MenuItem::Tempo, MenuItem::SaveAs]);
        let all = Shortcuts::new(MenuItem::ALL);
        assert_eq!(all.items(), &MenuItem::ALL[..MAX_SHORTCUTS]);
        let mut shortcuts = all;
        assert_eq!(shortcuts.pin(MenuItem::Settings), Err(ShortcutsFull));
        assert_eq!(shortcuts.pin(MenuItem::CreateNew), Ok(()), "already pinned");
        shortcuts.unpin(MenuItem::CopyScene);
        shortcuts.pin(MenuItem::Settings).unwrap();
        assert_eq!(shortcuts.items().last(), Some(&MenuItem::Settings));
    }

    /// Stored names are a file format: each name reads back as its item, and every item has a
    /// category and the menu action it stands for.
    #[test]
    fn stored_names_round_trip() {
        for item in MenuItem::ALL {
            assert_eq!(MenuItem::from_key(item.key()), Some(item));
            assert_eq!(MenuItem::from_action(item.action()), Some(item));
        }
        for category in MenuCategory::ALL {
            assert_eq!(MenuCategory::from_key(category.key()), Some(category));
        }
        let listed: usize = MenuCategory::ALL
            .iter()
            .map(|c| {
                let count = c.items().count();
                assert!(count <= 8, "{c:?} exceeds the two columns of four");
                count
            })
            .sum();
        assert_eq!(listed, MenuItem::ALL.len());
    }
}
