//! Main Menu state (CorOS 4.2.0; `tetrad_ui::MainMenuView`): the device side keeps the last
//! category and the shortcuts in [`SETTINGS_FILE`] (O), so that both survive a restart.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tetrad_ui::{MainMenuView, MenuCategory, MenuItem, Shortcuts};

use super::platform::{Platform, ServiceBackends};
use super::{Device, Subsystem};

pub const SETTINGS_FILE: &str = "/media/p4/tetrad/main-menu.json";
const MAX_SETTINGS_BYTES: u64 = 4 * 1024;

/// The file. Only known names appear on screen. Keep the rest for newer builds.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    category: String,
    #[serde(default)]
    shortcuts: Vec<String>,
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

impl Stored {
    fn view(&self) -> MainMenuView {
        MainMenuView {
            category: MenuCategory::from_key(&self.category).unwrap_or_default(),
            shortcuts: Shortcuts::new(
                (self.shortcuts.iter()).filter_map(|key| MenuItem::from_key(key)),
            ),
        }
    }
}

#[derive(Debug, Default)]
pub struct MainMenu {
    /// [`SETTINGS_FILE`] was read (at the first preset load).
    loaded: bool,
    view: MainMenuView,
    /// Preserve unknown shortcut names, category and fields across edits.
    /// A file we could not read stays untouched.
    stored: Option<Stored>,
}

impl MainMenu {
    pub fn view(&self) -> &MainMenuView {
        &self.view
    }
}

impl<P: Platform> Device<P> {
    /// Reads [`SETTINGS_FILE`] once, at the first preset load, as `load_remote` does. A missing
    /// or bad file leaves the first category and no shortcuts.
    pub(super) fn load_main_menu(&mut self) {
        if std::mem::replace(&mut self.bridges.main_menu.loaded, true) {
            return;
        }
        use tetrad_services::exec::Files;
        let path = Path::new(SETTINGS_FILE);
        let stored = match (self.platform.services().files()).read_bounded(path, MAX_SETTINGS_BYTES)
        {
            Ok(None) => Stored::default(),
            Ok(Some(bytes)) => match serde_json::from_slice::<Stored>(&bytes) {
                Ok(stored) => stored,
                Err(error) => {
                    self.notice(Subsystem::Settings, format!("{SETTINGS_FILE}: {error}"));
                    return;
                }
            },
            Err(error) => {
                self.notice(Subsystem::Settings, format!("{SETTINGS_FILE}: {error}"));
                return;
            }
        };
        let menu = &mut self.bridges.main_menu;
        menu.view = stored.view();
        menu.stored = Some(stored);
    }

    /// The menu changed its category or shortcuts: keep and save them.
    pub(super) fn set_main_menu(&mut self, view: MainMenuView) {
        let menu = &mut self.bridges.main_menu;
        if menu.view == view {
            return;
        }
        let previous = std::mem::replace(&mut menu.view, view);
        let Some(stored) = &mut menu.stored else {
            return;
        };
        if previous.category != menu.view.category {
            stored.category = menu.view.category.key().to_owned();
        }
        if previous.shortcuts != menu.view.shortcuts {
            stored
                .shortcuts
                .retain(|key| MenuItem::from_key(key).is_none());
            stored.shortcuts.extend(
                menu.view
                    .shortcuts
                    .items()
                    .iter()
                    .map(|item| item.key().to_owned()),
            );
        }
        let Ok(bytes) = serde_json::to_vec(stored) else {
            return;
        };
        if bytes.len() as u64 > MAX_SETTINGS_BYTES {
            self.notice(
                Subsystem::Settings,
                "Main Menu not saved: file too large".into(),
            );
            return;
        }
        if let Err(error) = self.save_owned(Path::new(SETTINGS_FILE), &bytes) {
            self.notice(Subsystem::Settings, format!("Main Menu not saved: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file keeps fields it does not know and drops names it does not know from the menu.
    #[test]
    fn stored_menu_keeps_unknown_fields() {
        let bytes =
            br#"{"category":"system","shortcuts":["tempo","future","tempo","settings"],"theme":7}"#;
        let stored: Stored = serde_json::from_slice(bytes).unwrap();
        let view = stored.view();
        assert_eq!(view.category, MenuCategory::System);
        assert_eq!(
            view.shortcuts.items(),
            [MenuItem::Tempo, MenuItem::Settings]
        );
        let written = serde_json::to_value(&stored).unwrap();
        assert_eq!(written["theme"], 7);
        let bad: Stored = serde_json::from_slice(br#"{"category":"gone"}"#).unwrap();
        assert_eq!(bad.view(), MainMenuView::default());
    }
}
