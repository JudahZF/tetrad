//! Main Menu (CorOS 4.2.0): the last category and the shortcuts are read from and saved to
//! `main-menu.json`, so that they survive a restart.

mod common;

use common::{FakeRemote, Media, STOCK, boot_remote, light_preset};
use tetrad_app::device::Event;
use tetrad_app::device::main_menu::SETTINGS_FILE;
use tetrad_app::device::ui::UiInput;
use tetrad_services::fake::MemFiles;
use tetrad_ui::{Control, InputEvent, MainMenuView, MenuCategory, MenuItem, Shortcuts};

#[test]
fn the_main_menu_keeps_its_category_and_shortcuts_in_a_file() {
    let files = MemFiles::default();
    files.put(
        SETTINGS_FILE,
        r#"{"category":"system","shortcuts":["tempo","future"],"later":1}"#,
    );
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 0))]);
    let (mut device, _media) = boot_remote(media, files.clone(), FakeRemote::default());
    device.step();
    let shown = |device: &tetrad_app::device::Device<_>| {
        device.bridges().ui.view().snapshot().main_menu.clone()
    };
    assert_eq!(
        shown(&device),
        MainMenuView {
            category: MenuCategory::System,
            shortcuts: Shortcuts::new([MenuItem::Tempo]),
        }
    );

    for control in [
        Control::OpenMainMenu,
        Control::MenuCategory(MenuCategory::General),
    ] {
        let input = InputEvent::Activate(control);
        device.push(Event::UiInput(UiInput::View(input)));
        device.step();
    }
    assert_eq!(shown(&device).category, MenuCategory::General);
    assert_eq!(
        files.get(SETTINGS_FILE).unwrap(),
        br#"{"category":"general","shortcuts":["tempo","future"],"later":1}"#,
        "unknown fields stay"
    );
}
