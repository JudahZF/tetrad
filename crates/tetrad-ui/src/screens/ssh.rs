//! Owned Settings › Tetrad › SSH page (Tetrad; stock has none): switches for SSH access and
//! password login, Set/Change/Clear password buttons (opening Tetrad's masked keyboard), Wi-Fi
//! login address and installed key fingerprints. All colours come from `l.palette`.

use super::extensions::{divider, label, switch_row};
use super::settings::rich_height;
use crate::layout::{ButtonStyle, CAPTION, Layout, ListId, Look, MEDIUM};
use crate::render::Align;
use crate::*;

const ROW: u32 = 60;
const HELP: &str = "SSH starts off after a USB install. Set a password here or stage an ed25519 \
    key over USB, then turn SSH access on. Turning SSH off stops sshd at once and keeps your \
    credentials for later.";

pub(super) fn layout(ui: &UiState, l: &mut Layout, body: Rect) {
    let p = l.palette;
    let view = &ui.snapshot.ssh;
    let area = Rect::new(body.x, body.y, body.width + 8, body.height);
    let help_width = body.width - 16;

    let mut info_rows: Vec<(&str, String)> = Vec::new();
    if view.enabled {
        let addr = match &view.address {
            Some(ip) => format!("ssh root@{ip}"),
            None => "Connect to Wi-Fi first".into(),
        };
        info_rows.push(("Login", addr));
        let auth = match (
            !view.keys.is_empty(),
            view.password_set && view.password_auth,
        ) {
            (true, true) => "Key + password",
            (true, false) => "Key only",
            (false, true) => "Password",
            (false, false) => "None",
        };
        info_rows.push(("Auth", auth.into()));
    }
    let key_summary = if view.keys.is_empty() {
        "None".into()
    } else if view.keys.len() == 1 {
        let k = &view.keys[0];
        if k.comment.is_empty() {
            k.fingerprint.clone()
        } else {
            format!("{} ({})", k.comment, k.algorithm)
        }
    } else {
        format!("{} installed", view.keys.len())
    };
    info_rows.push(("Keys", key_summary));
    if let Some(status) = &view.status {
        info_rows.push(("Status", status.clone()));
    }

    // Top rows: SSH access switch, Password login switch, Password actions row.
    let top_rows = 3u32;
    let content =
        (top_rows + info_rows.len() as u32) * ROW + 16 + rich_height(HELP, MEDIUM, help_width);
    let offset = ui.offset(ListId::SettingsPage);

    l.scroll(ListId::SettingsPage, area, content, offset, |l, top| {
        let mut row = Rect::new(area.x, top, area.width, ROW);

        // Row 1: SSH access switch.
        let ssh_enabled = if view.enabled {
            view.loaded && !view.busy
        } else {
            view.can_enable()
        };
        l.control(
            row,
            Control::SshToggle,
            ssh_enabled,
            "SSH access",
            Look::Area,
        );
        switch_row(l, row, "SSH access", view.loaded.then_some(view.enabled));

        // Row 2: Password login switch.
        row.y += ROW as i32;
        let pw_switch_enabled = view.loaded && !view.busy && view.password_set;
        l.control(
            row,
            Control::SshPasswordAuthToggle,
            pw_switch_enabled,
            "Password login",
            Look::Area,
        );
        switch_row(
            l,
            row,
            "Password login",
            view.loaded
                .then_some(view.password_set && view.password_auth),
        );

        // Row 3: Password status + Set/Change & Clear buttons.
        row.y += ROW as i32;
        let set_label = if view.password_set {
            "CHANGE"
        } else {
            "SET PASSWORD"
        };
        let clear_w = if view.password_set { 104 } else { 0 };
        let set_w = if view.password_set { 116 } else { 164 };
        let gap = if view.password_set { 8 } else { 0 };
        let buttons_left = row.right() - 16 - set_w as i32 - clear_w as i32 - gap;
        label(l, row, buttons_left, "Password");
        let state_text = if view.password_set {
            "Set on p4"
        } else {
            "Not set"
        };
        let state_x = row.x + 128;
        let state_w = (buttons_left - 8 - state_x).max(0) as u32;
        if state_w > 24 {
            l.text(
                Rect::new(state_x, row.y, state_w, ROW),
                state_text,
                CAPTION,
                p.muted,
                Align::Left,
            );
        }
        let set_rect = Rect::new(buttons_left, row.y + 10, set_w, 40);
        l.button(
            set_rect,
            Control::SshSetPassword,
            view.loaded && !view.busy,
            set_label,
            ButtonStyle::Primary,
        );
        if view.password_set {
            let clear_rect = Rect::new(set_rect.right() + gap, row.y + 10, clear_w, 40);
            l.button(
                clear_rect,
                Control::SshClearPassword,
                view.loaded && !view.busy,
                "CLEAR",
                ButtonStyle::Danger,
            );
        }
        divider(l, row);

        // Info rows: Login command, Auth mode, Keys, Status.
        for (name, value) in info_rows {
            row.y = row.bottom();
            row.height = ROW;
            let value_x = row.x + 120;
            label(l, row, value_x, name);
            l.text(
                Rect::new(
                    value_x,
                    row.y,
                    (row.right() - 16 - value_x).max(0) as u32,
                    ROW,
                ),
                value,
                MEDIUM,
                p.text,
                Align::Right,
            );
            divider(l, row);
        }

        let help_top = row.bottom() + 16;
        l.paragraph(
            Rect::new(body.x + 16, help_top, help_width, content),
            HELP,
            MEDIUM,
            p.muted,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::activate;

    fn type_text(ui: &mut UiState, text: &str) {
        for ch in text.chars() {
            activate(ui, Control::Key(Key::Char(ch)));
        }
    }

    fn ssh_ui(ssh: SshView) -> UiState {
        let mut ui = UiState::new();
        let snapshot = UiSnapshot {
            ssh,
            ..ui.snapshot().clone()
        };
        ui.set_snapshot(snapshot).expect("valid snapshot");
        activate(&mut ui, Control::OpenMainMenu);
        activate(&mut ui, Control::Menu(MenuAction::Settings));
        activate(&mut ui, Control::Setting(SettingControl::Groups));
        activate(&mut ui, Control::Choose(4));
        activate(
            &mut ui,
            Control::Setting(SettingControl::Page(SettingsPage::Ssh)),
        );
        assert_eq!(ui.screen(), Screen::Settings(SettingsPage::Ssh));
        ui
    }

    #[test]
    fn ssh_password_keyboard_enforces_length_redacts_debug_and_emits_commands() {
        let mut ui = ssh_ui(SshView {
            loaded: true,
            ..SshView::default()
        });
        // Cannot enable SSH when neither key nor password is set.
        assert!(activate(&mut ui, Control::SshToggle).is_empty());

        // Set password opens masked keyboard; short passwords are refused.
        activate(&mut ui, Control::SshSetPassword);
        type_text(&mut ui, "short");
        assert!(activate(&mut ui, Control::Key(Key::Done)).is_empty());

        // 8+ char password commits SetSshPassword, whose Debug redacts the secret.
        activate(&mut ui, Control::Key(Key::Layer(KeyLayer::Digits)));
        type_text(&mut ui, "12345");
        let sent = activate(&mut ui, Control::Key(Key::Done));
        assert_eq!(
            sent,
            vec![UiCommand::SetSshPassword {
                password: "short12345".into()
            }]
        );
        assert!(!format!("{sent:?}").contains("short12345"));

        // With password set and password_auth on, SSH toggle enables SSH and Clear emits clear.
        let mut ui = ssh_ui(SshView {
            loaded: true,
            password_set: true,
            password_auth: true,
            ..SshView::default()
        });
        assert_eq!(
            activate(&mut ui, Control::SshToggle),
            vec![UiCommand::SetSsh {
                enabled: true,
                password_auth: true,
            }]
        );
        assert_eq!(
            activate(&mut ui, Control::SshClearPassword),
            vec![UiCommand::ClearSshPassword]
        );
    }
}
