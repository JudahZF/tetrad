//! CorOS Updates page (manual §10 System › Updates). Titles, texts and buttons follow the stock
//! page: state view `0x42522c`, status view `0x426034`, offline view `0x42501c`, buttons
//! `0x426e08`, download confirmation `0x42483c`. "%1" is the product name, "Quad Cortex".
//! Owned: the CorOS buttons name CorOS, so they differ from the Tetrad Updates page
//! ([`tetrad_layout`]), which updates Tetrad only.

use tetrad_assets::Rgb;

use crate::layout::{ButtonStyle, CAPTION, LARGE, Layout, Look, MEDIUM};
use crate::render::Align;
use crate::settings::DeviceAction;
use crate::*;

/// `_INIT_334` (`0xa3e2f4`, `0xa3e314`); shown while installing (I: placement).
const DURING_UPDATE: &str = "DURING THE UPDATE:\n· The touchscreen and footswitches will be temporarily disabled.\n· Audio will be unavailable.\n· Do not remove the power cable or shut down your Quad Cortex.";

#[derive(Debug, PartialEq)]
pub(super) struct Page {
    pub title: &'static str,
    pub body: String,
    pub progress: Option<f32>,
    pub button: Option<(&'static str, Control)>,
    pub changelog: bool,
}

/// What the page shows for one updater projection.
pub(super) fn page(u: &UpdaterView) -> Page {
    let version = if u.current_version.is_empty() {
        "-"
    } else {
        u.current_version.as_str()
    };
    let check = Some(("CHECK FOR UPDATES", Control::Updater(UpdaterCommand::Check)));
    let page = |title, body: &str, button| Page {
        title,
        body: body.to_owned(),
        progress: None,
        button,
        changelog: false,
    };
    let offline = !u.online
        && u.status != UpdaterStatus::NewVersionDownloaded
        && u.state != UpdaterState::Reboot;
    if offline {
        return page(
            "No Internet connection",
            "Your Quad Cortex is currently offline. Connect to Wi-Fi\nand try again.",
            None,
        );
    }
    match (u.state, u.status) {
        (UpdaterState::Idle, UpdaterStatus::NewVersionDownloaded) => page(
            "Update ready",
            "The latest update is ready to install.\nWe recommend you backup your Quad Cortex before\ninstalling.",
            Some(("UPDATE COROS", Control::Updater(UpdaterCommand::Install))),
        ),
        (UpdaterState::Idle, UpdaterStatus::NoNewVersion) => page(
            "Up to date",
            "Your Quad Cortex is running the most recent version of CorOS, no updates are available",
            check,
        ),
        (UpdaterState::Idle, status) => {
            let mut body = format!("Your Quad Cortex is currently running\nCorOS: {version}");
            let available = status == UpdaterStatus::NewVersionAvailable;
            if available {
                let next = u.available_version.as_deref().unwrap_or("-");
                body.push_str(&format!("\n\nA new version is available:\nCorOS: {next}"));
            }
            Page {
                changelog: available,
                ..page(
                    "CorOS Updates",
                    &body,
                    if available {
                        Some((
                            "DOWNLOAD COROS",
                            Control::Updater(UpdaterCommand::CheckAndDownload),
                        ))
                    } else {
                        check
                    },
                )
            }
        }
        (UpdaterState::RequestingData, _) => {
            page("Checking for updates", "Checking for new updates...", None)
        }
        (UpdaterState::DownloadingData, _) => Page {
            progress: Some(u.progress.unwrap_or(0.0)),
            ..page(
                "Downloading latest update",
                "Downloading an update while performing is not\nrecommended. Make sure you have enough time to\ncomplete the update.",
                Some(("CANCEL", Control::Updater(UpdaterCommand::CancelDownload))),
            )
        },
        (UpdaterState::Updating, _) => Page {
            progress: Some(u.progress.unwrap_or(0.0)),
            ..page("Update in progress", DURING_UPDATE, None)
        },
        (UpdaterState::Reboot, _) => page(
            "Please restart your Quad Cortex",
            "Your Quad Cortex needs to be restarted to finalize updates.\nPlease restart your device as soon as possible to finish the\ninstallation.",
            Some(("REBOOT", Control::Action(DeviceAction::Reboot))),
        ),
        (UpdaterState::Failed, _) => page(
            "The update procedure has failed.",
            "Please try again. If the problem persists, please contact support@neuraldsp.com",
            check,
        ),
    }
}

/// The whole page panel: the state title replaces the page name, as in stock. Settings
/// frame look (settings spec §1): 20 px regular title, white help text, inset buttons.
/// Owned: a note above the buttons names the Tetrad that stays and what the next boots start.
pub(super) fn layout(ui: &UiState, l: &mut Layout, pane: Rect) {
    let page = page(&ui.snapshot.updater);
    let (x, y) = draw(l, pane, &page, ButtonStyle::Inset);
    let p = l.palette;
    l.paragraph(
        Rect::new(pane.x, y - 62, pane.width, 56),
        coros_note(&ui.snapshot.tetrad_update.current_version),
        CAPTION,
        p.muted,
    );
    if page.changelog {
        l.button(
            Rect::new(x, y, 219, 45),
            Control::ShowChangelog,
            !ui.snapshot.updater.changelog.is_empty(),
            "SEE WHAT'S NEW",
            ButtonStyle::Inset,
        );
    }
}

/// Title, text, progress and button of `page`. Returns where a second button goes.
fn draw(l: &mut Layout, pane: Rect, page: &Page, style: ButtonStyle) -> (i32, i32) {
    let p = l.palette;
    l.text(
        Rect::new(pane.x, pane.y, pane.width, 32),
        page.title,
        LARGE,
        p.text,
        Align::Left,
    );
    l.paragraph(
        Rect::new(pane.x, pane.y + 44, pane.width, 150),
        page.body.as_str(),
        MEDIUM,
        p.text,
    );
    let mut y = pane.y + 200;
    if let Some(fraction) = page.progress {
        l.text(
            Rect::new(pane.x, y, pane.width, 24),
            format!("{:.0}%", fraction * 100.0),
            MEDIUM,
            p.text,
            Align::Left,
        );
        l.push(
            Rect::new(pane.x, y + 30, pane.width, 16),
            "",
            Look::Progress {
                fraction,
                color: p.accent,
            },
        );
        y += 60;
    }
    let y = (pane.bottom() - 45).max(y);
    if let Some((label, control)) = page.button {
        l.button(Rect::new(pane.x, y, 219, 45), control, true, label, style);
    }
    (pane.x + 235, y)
}

/// Owned (Tetrad): what a CorOS update does to Tetrad and to the next boots
/// (docs/updates.md "First boot of the new CorOS").
fn coros_note(tetrad: &str) -> String {
    let tetrad = match tetrad {
        "" => "Tetrad".to_owned(),
        version => format!("Tetrad {version}"),
    };
    format!(
        "Updates CorOS only. {tetrad} stays. After the install the unit restarts and starts \
         stock CorOS once, then Tetrad if Tetrad supports the new CorOS."
    )
}

/// Owned (Tetrad): what the Update channel buttons say. Shown on the page, under the text.
const CHANNEL_HELP: &str = "Update channel. Stable: tested releases. Nightly: the newest \
    build of main, not tested. A nightly can have bugs that stop the sound.";

/// Owned (Tetrad): what the Tetrad Updates page shows. It names Tetrad in every title and
/// button, and says that CorOS (`coros`, the running version) does not change.
pub(super) fn tetrad_page(u: &TetradUpdateView, coros: &str) -> Page {
    use TetradUpdateState as S;
    let current = if u.current_version.is_empty() {
        "-"
    } else {
        u.current_version.as_str()
    };
    let coros = if coros.is_empty() { "-" } else { coros };
    let check = Some((
        "CHECK TETRAD",
        Control::TetradUpdate(TetradUpdateCommand::Check),
    ));
    let install = Some((
        "UPDATE TETRAD",
        Control::TetradUpdate(TetradUpdateCommand::Install),
    ));
    let page = |title, body: String, button| Page {
        title,
        body,
        progress: None,
        button,
        changelog: false,
    };
    let local = matches!(
        u.state,
        S::Installing { .. } | S::Available { usb: true, .. } | S::Failed { usb: true, .. }
    );
    if !u.online && !local {
        return page(
            "No Internet connection",
            "Your Quad Cortex is currently offline. Connect to Wi-Fi\nand try again.".into(),
            None,
        );
    }
    let only_tetrad = "A Tetrad update changes only Tetrad. CorOS does not change.";
    match &u.state {
        S::Idle => page(
            "Tetrad Updates",
            format!(
                "Your Quad Cortex is currently running\nTetrad: {current}\nCorOS: {coros}\n\n{only_tetrad}"
            ),
            check,
        ),
        S::Checking => page(
            "Checking for Tetrad updates",
            "Checking for a new Tetrad release...".into(),
            None,
        ),
        S::UpToDate => page(
            "Tetrad is up to date",
            format!("Tetrad {current} is the newest release.\nCorOS: {coros}\n\n{only_tetrad}"),
            check,
        ),
        S::Available { version, usb } => page(
            "Tetrad update available",
            format!(
                "Tetrad: {current} → {version}\n\n{} the update, checks it and restarts\nyour Quad Cortex. CorOS does not change.",
                if *usb {
                    "The update came over USB. Tetrad"
                } else {
                    "Tetrad downloads"
                }
            ),
            install,
        ),
        // (O) Back from Nightly to Stable is never automatic: the older release is offered by
        // name, and the unit waits for a newer stable when nobody taps.
        S::Older { version } => page(
            "Tetrad is newer than stable",
            format!(
                "Tetrad: {current} (nightly)\nNewest stable release: {version}\n\nTetrad updates to stable when a stable release is\nnewer than this build. INSTALL STABLE goes back to\n{version} now. It can lose settings that this build added."
            ),
            Some((
                "INSTALL STABLE",
                Control::TetradUpdate(TetradUpdateCommand::Install),
            )),
        ),
        S::Installing { version, progress } => Page {
            progress: Some(progress.unwrap_or(0.0)),
            ..page(
                "Updating Tetrad",
                format!(
                    "Installing Tetrad {version}. Do not turn off your\nQuad Cortex. It restarts when the update is installed."
                ),
                None,
            )
        },
        S::Failed {
            error, usb: true, ..
        } => page(
            "The Tetrad update has failed.",
            format!("{error}\n\nSend the release again over USB (tetrad-usb install)."),
            None,
        ),
        S::Failed { error, retry, .. } => page(
            "The Tetrad update has failed.",
            format!("{error}\n\nPlease try again."),
            if retry.is_some() { install } else { check },
        ),
    }
}

/// Owned (Tetrad): the Tetrad Updates page. Its button is the blue primary button; the CorOS
/// page keeps the stock black buttons. The Update channel buttons are at its right, with their
/// help above them.
pub(super) fn tetrad_layout(ui: &UiState, l: &mut Layout, pane: Rect) {
    let view = &ui.snapshot.tetrad_update;
    let coros = &ui.snapshot.updater.current_version;
    let (x, y) = draw(l, pane, &tetrad_page(view, coros), ButtonStyle::Primary);
    let p = l.palette;
    l.paragraph(
        Rect::new(pane.x, y - 50, pane.width, 44),
        CHANNEL_HELP,
        CAPTION,
        p.muted,
    );
    let installing = matches!(view.state, TetradUpdateState::Installing { .. });
    let channels = [
        (ReleaseChannel::Stable, "STABLE"),
        (ReleaseChannel::Nightly, "NIGHTLY"),
    ];
    for (i, (channel, label)) in channels.into_iter().enumerate() {
        l.button(
            Rect::new(x + i as i32 * 128, y, 120, 45),
            Control::TetradUpdate(TetradUpdateCommand::Channel(channel)),
            !installing,
            label,
            ButtonStyle::Tab {
                selected: view.channel == channel,
            },
        );
    }
}

/// Stock "Download update" title colour (`#FE5948`, string table).
const CONFIRM_TITLE: Rgb = Rgb(0xfe, 0x59, 0x48);

/// "Download update" (`0x42483c`): asked only off the official channel.
pub(super) fn download_confirm(ui: &UiState, l: &mut Layout) {
    let body = match &ui.snapshot.updater.channel {
        UpdateChannel::Suffix(suffix) => {
            format!("You have set updater suffix to {suffix}. This will download unofficial update")
        }
        _ => "You are in a beta tester group. This will download a beta update".to_owned(),
    };
    confirm_panel(l, "Download update", body, "PROCEED");
}

/// Owned (Tetrad): UPDATE of a CorOS version without a Tetrad profile. The update keeps the
/// Tetrad boot hook, but stock CorOS starts until Tetrad supports the version.
pub(super) fn install_confirm(ui: &UiState, l: &mut Layout) {
    let version = match ui.snapshot.updater.available_version.as_deref() {
        Some(version) => format!("CorOS {version}"),
        None => "this CorOS version".to_owned(),
    };
    let body = format!(
        "Tetrad does not support {version} yet. The update keeps Tetrad, but the Quad Cortex \
         starts stock CorOS until Tetrad supports {version}."
    );
    confirm_panel(l, "Install update", body, "INSTALL");
}

/// The panel of the updater questions: title, text, CANCEL and the `primary` answer.
fn confirm_panel(l: &mut Layout, title: &'static str, body: String, primary: &'static str) {
    let p = l.palette;
    let panel = Rect::new(160, 120, 480, 240);
    l.panel(panel, p.panel, 8.0, None);
    l.text(
        Rect::new(panel.x + 24, panel.y + 16, panel.width - 48, 28),
        title,
        LARGE,
        p.tone(CONFIRM_TITLE),
        Align::Left,
    );
    l.paragraph(
        Rect::new(panel.x + 24, panel.y + 60, panel.width - 48, 90),
        body,
        MEDIUM,
        p.text,
    );
    l.button(
        Rect::new(panel.x + 24, panel.bottom() - 68, 200, 45),
        Control::Dialog(DialogButton::Cancel),
        true,
        "CANCEL",
        ButtonStyle::Inset,
    );
    l.button(
        Rect::new(panel.right() - 224, panel.bottom() - 68, 200, 45),
        Control::Dialog(DialogButton::Primary),
        true,
        primary,
        ButtonStyle::Primary,
    );
}

/// The CorOS release notes as text for the What's New card. The cloud sends them as a small
/// HTML subset (4.2.0: `h2`, `h3`, `p`, `strong`, `em`, `ul`, `li` and `&amp;`); stock shows
/// them as rich text (I). Owned (O): a heading, paragraph or list ends in a blank line, `li`
/// starts a "• " line, `br` breaks the line, other tags go (their text stays), the five XML
/// entities, common symbols and numeric entities are decoded, and runs of whitespace are one space.
/// Notes without these tags are plain text and stay as they are. A tag cut off at the end
/// goes; a `<` or `&` that starts no tag or entity stays. One pass with no look-back. Only
/// the card shows this text: the stored notes and Cortex Control keep the original bytes.
pub(crate) fn release_notes_text(notes: &str) -> String {
    const BLOCKS: [&str; 10] = ["p", "div", "ul", "ol", "h1", "h2", "h3", "h4", "h5", "h6"];
    const INLINE: [&str; 6] = ["strong", "b", "em", "i", "u", "span"];
    let mut text = NotesText {
        out: String::with_capacity(notes.len()),
        breaks: 0,
        space: false,
    };
    let mut html = false;
    let mut rest = notes;
    while let Some(ch) = rest.chars().next() {
        let mut len = ch.len_utf8();
        match ch {
            '<' if rest[1..]
                .starts_with(|c: char| matches!(c, '/' | '!') || c.is_ascii_alphabetic()) =>
            {
                let Some(end) = rest.find('>') else { break };
                len = end + 1;
                let tag = &rest[1..end];
                let opening = !tag.starts_with('/');
                let name = tag.trim_start_matches('/');
                let name = &name[..name
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(name.len())];
                let is = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name));
                if name.eq_ignore_ascii_case("br") {
                    text.breaks = (text.breaks + 1).min(2);
                } else if name.eq_ignore_ascii_case("li") {
                    text.breaks = text.breaks.max(1);
                    if opening {
                        text.push("• ");
                    }
                } else if is(&BLOCKS) {
                    text.breaks = 2;
                } else if !is(&INLINE) {
                    rest = &rest[len..];
                    continue;
                }
                html = true;
            }
            '&' => {
                let entity = rest[1..]
                    .bytes()
                    .take(10)
                    .position(|b| b == b';')
                    .and_then(|end| Some((entity(&rest[1..=end])?, end + 2)));
                match entity {
                    Some((decoded, entity_len)) => {
                        len = entity_len;
                        text.push(decoded.encode_utf8(&mut [0; 4]));
                    }
                    None => text.push("&"),
                }
            }
            c if c.is_whitespace() => text.space = true,
            _ => text.push(&rest[..len]),
        }
        rest = &rest[len..];
    }
    if html { text.out } else { notes.to_owned() }
}

/// [`release_notes_text`] output: the line breaks (at most 2) and the space that wait for the
/// next text, so none is left at the start or end.
struct NotesText {
    out: String,
    breaks: u8,
    space: bool,
}

impl NotesText {
    fn push(&mut self, text: &str) {
        if !self.out.is_empty() {
            if self.breaks > 0 {
                self.out.extend((0..self.breaks).map(|_| '\n'));
            } else if self.space && !self.out.ends_with(' ') {
                self.out.push(' ');
            }
        }
        self.breaks = 0;
        self.space = false;
        self.out.push_str(text);
    }
}

/// One HTML entity name (between `&` and `;`); `None` if it is not one Tetrad decodes.
fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        "reg" => Some('®'),
        "copy" => Some('©'),
        "trade" => Some('™'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?).filter(|c| !c.is_control())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Confirm, Overlay};

    fn view(state: UpdaterState, status: UpdaterStatus, online: bool) -> UpdaterView {
        UpdaterView {
            current_version: "4.1.0".into(),
            available_version: Some("4.2.0".into()),
            state,
            status,
            online,
            ..UpdaterView::default()
        }
    }

    /// Stock `0x42522c`: offline shows the offline page, except with a downloaded update
    /// or a reboot due; every state has its stock title and button.
    #[test]
    fn page_follows_stock_state_and_status() {
        use UpdaterState as S;
        use UpdaterStatus as T;
        let title = |state, status, online| page(&view(state, status, online)).title;
        assert_eq!(title(S::Idle, T::None, false), "No Internet connection");
        assert_eq!(
            title(S::Idle, T::NewVersionDownloaded, false),
            "Update ready"
        );
        assert_eq!(
            title(S::Reboot, T::None, false),
            "Please restart your Quad Cortex"
        );
        assert_eq!(title(S::Idle, T::NoNewVersion, true), "Up to date");
        assert_eq!(
            title(S::RequestingData, T::None, true),
            "Checking for updates"
        );
        assert_eq!(
            title(S::Failed, T::None, true),
            "The update procedure has failed."
        );
        let available = page(&view(S::Idle, T::NewVersionAvailable, true));
        assert_eq!(available.title, "CorOS Updates");
        assert!(available.body.contains("CorOS: 4.2.0") && available.changelog);
        assert_eq!(
            available.button,
            Some((
                "DOWNLOAD COROS",
                Control::Updater(UpdaterCommand::CheckAndDownload)
            ))
        );
        let downloading = page(&view(S::DownloadingData, T::NewVersionAvailable, true));
        assert_eq!(downloading.progress, Some(0.0));
        assert_eq!(downloading.button.map(|(label, _)| label), Some("CANCEL"));
        assert_eq!(
            page(&view(S::Idle, T::NewVersionDownloaded, true)).button,
            Some(("UPDATE COROS", Control::Updater(UpdaterCommand::Install)))
        );
    }

    /// The Tetrad page names Tetrad in every title and button, so it never reads as the CorOS
    /// page; an offline unit still shows a running install.
    #[test]
    fn tetrad_page_names_tetrad_not_coros() {
        use TetradUpdateState as S;
        let view = |state, online| TetradUpdateView {
            current_version: "0.1.0".into(),
            state,
            online,
            channel: ReleaseChannel::Stable,
        };
        let installing = S::Installing {
            version: "0.2.0".into(),
            progress: Some(0.5),
        };
        let states = [
            S::Idle,
            S::UpToDate,
            S::Available {
                version: "0.2.0".into(),
                usb: false,
            },
            installing.clone(),
            S::Failed {
                error: "HTTP 404".into(),
                retry: Some("0.2.0".into()),
                usb: false,
            },
        ];
        for state in states {
            let page = tetrad_page(&view(state.clone(), true), "4.1.1");
            assert!(page.title.contains("Tetrad"), "{state:?}");
            if let Some((label, _)) = page.button {
                assert!(label.ends_with("TETRAD"), "{state:?}");
            }
            let coros = page.button.map(|(_, c)| matches!(c, Control::Updater(_)));
            assert_ne!(coros, Some(true), "{state:?}");
        }
        let available = tetrad_page(
            &view(
                S::Available {
                    version: "0.2.0".into(),
                    usb: false,
                },
                true,
            ),
            "4.1.1",
        );
        assert_eq!(
            available.button,
            Some((
                "UPDATE TETRAD",
                Control::TetradUpdate(TetradUpdateCommand::Install)
            ))
        );
        assert_eq!(
            tetrad_page(&view(installing, false), "4.1.1").progress,
            Some(0.5)
        );
        // Each page names the other system's version, so the two never read as one.
        assert!(
            tetrad_page(&view(S::Idle, true), "4.1.1")
                .body
                .contains("CorOS: 4.1.1")
        );
        let note = coros_note("0.1.3");
        assert!(note.contains("Tetrad 0.1.3 stays") && note.contains("stock CorOS once"));
        assert_eq!(
            tetrad_page(&view(S::Idle, false), "4.1.1").title,
            "No Internet connection"
        );
        // A release that came over USB is on the unit already: it installs offline.
        let usb = |usb| S::Available {
            version: "0.2.0".into(),
            usb,
        };
        assert_eq!(tetrad_page(&view(usb(false), false), "4.1.1").button, None);
        assert_eq!(
            tetrad_page(&view(usb(true), false), "4.1.1").button,
            available.button
        );
        // A failed USB install shows its error offline too, with no retry.
        let failed = tetrad_page(
            &view(
                S::Failed {
                    error: "bin/tetrad: the SHA-256 does not match".into(),
                    retry: None,
                    usb: true,
                },
                false,
            ),
            "4.1.1",
        );
        assert_eq!(failed.title, "The Tetrad update has failed.");
        assert!(failed.body.contains("SHA-256") && failed.body.contains("over USB"));
        assert_eq!(failed.button, None);
    }

    /// A nightly on the stable channel: the page names the older stable release and installs
    /// it only from INSTALL STABLE. The channel buttons send the channel, and are off while an
    /// install runs.
    #[test]
    fn tetrad_page_offers_the_older_stable_only_by_name() {
        let older = TetradUpdateView {
            current_version: "0.1.1-nightly.20261112".into(),
            state: TetradUpdateState::Older {
                version: "0.1.0".into(),
            },
            online: true,
            channel: ReleaseChannel::Stable,
        };
        let page = tetrad_page(&older, "4.1.1");
        assert!(page.title.contains("Tetrad"));
        assert!(
            page.body.contains("0.1.1-nightly.20261112 (nightly)") && page.body.contains("0.1.0")
        );
        assert_eq!(
            page.button,
            Some((
                "INSTALL STABLE",
                Control::TetradUpdate(TetradUpdateCommand::Install)
            ))
        );

        let open = |state| {
            let mut ui = UiState::new();
            let mut snapshot = ui.snapshot().clone();
            snapshot.tetrad_update = TetradUpdateView {
                state,
                ..older.clone()
            };
            ui.set_snapshot(snapshot).unwrap();
            ui.navigate(Screen::Settings(crate::SettingsPage::TetradUpdates));
            ui
        };
        let nightly = Control::TetradUpdate(TetradUpdateCommand::Channel(ReleaseChannel::Nightly));
        let mut ui = open(TetradUpdateState::Idle);
        assert_eq!(
            ui.handle_input(InputEvent::Activate(nightly)),
            vec![UiCommand::TetradUpdate {
                command: TetradUpdateCommand::Channel(ReleaseChannel::Nightly)
            }]
        );
        let installing = TetradUpdateState::Installing {
            version: "0.1.0".into(),
            progress: None,
        };
        let ui = open(installing);
        let region = (ui.hit_regions().into_iter()).find(|region| region.control == nightly);
        assert_eq!(region.map(|region| region.enabled), Some(false));
    }

    /// `0x42483c`: DOWNLOAD UPDATE asks first only off the official channel; PROCEED sends
    /// the download, CANCEL nothing.
    #[test]
    fn download_asks_only_off_the_official_channel() {
        let download = Control::Updater(UpdaterCommand::CheckAndDownload);
        let request = vec![UiCommand::Updater {
            command: UpdaterCommand::CheckAndDownload,
        }];
        let open = |channel| {
            let mut ui = UiState::new();
            let mut snapshot = ui.snapshot().clone();
            snapshot.updater = UpdaterView {
                channel,
                ..view(UpdaterState::Idle, UpdaterStatus::NewVersionAvailable, true)
            };
            ui.set_snapshot(snapshot).unwrap();
            ui.navigate(Screen::Settings(crate::SettingsPage::Updates));
            ui
        };
        let mut ui = open(UpdateChannel::Official);
        assert_eq!(ui.handle_input(InputEvent::Activate(download)), request);
        let mut ui = open(UpdateChannel::Suffix("rc".into()));
        assert!(ui.handle_input(InputEvent::Activate(download)).is_empty());
        let cancel = Control::Dialog(DialogButton::Cancel);
        assert!(ui.handle_input(InputEvent::Activate(cancel)).is_empty());
        ui.handle_input(InputEvent::Activate(download));
        let proceed = Control::Dialog(DialogButton::Primary);
        assert_eq!(ui.handle_input(InputEvent::Activate(proceed)), request);
    }

    /// Synthetic notes in the stock HTML subset (CorOS 4.2.0 showed its tags as text).
    const HTML_NOTES: &str = "<h2 align=\"left\">CorOS 9.9.9</h2>\n\n<h3 align=\"left\">ADDED</h3>\n\
        <p><strong>New devices</strong></p>\n<p>Presets &amp; settings, <em>(Sample&#174; A)</em>.</p>\n\
        <ul>\n  <li>One &lt;mk2&gt;</li>\n  <li>Line one<br>line two</li>\n</ul>\n<p>After</p>\n";

    /// What's New reads as text: headings and paragraphs, "• " list lines, `br` line breaks
    /// and decoded entities. Plain-text notes stay as they are.
    #[test]
    fn release_notes_html_reads_as_text() {
        assert_eq!(
            release_notes_text(HTML_NOTES),
            "CorOS 9.9.9\n\nADDED\n\nNew devices\n\nPresets & settings, (Sample® A).\n\n\
             • One <mk2>\n• Line one\nline two\n\nAfter"
        );
        let plain = "New Features\n- One &amp; two.\n  - <guitar> amp";
        assert_eq!(release_notes_text(plain), plain);
        assert_eq!(release_notes_text("<p>&reg; &copy; &trade;</p>"), "® © ™");
    }

    /// Cut-off or hostile notes (up to the 64 KB bound) never panic and stay bounded: a cut tag
    /// at the end goes, and text that is no tag or known entity stays.
    #[test]
    fn release_notes_survive_cut_and_hostile_html() {
        assert_eq!(release_notes_text("<p>Cut é <stro"), "Cut é");
        let odd = "a < b && c &bogus; &#0; &#xD800; &#99999999999; &";
        assert_eq!(release_notes_text(&format!("<p>{odd}")), odd);
        let open = format!("<p>x{}", "<a".repeat(MAX_NOTES_BYTES / 2));
        assert_eq!(release_notes_text(&open), "x");
        let items = "<li>".repeat(MAX_NOTES_BYTES / 4);
        assert!(release_notes_text(&items).len() <= items.len() * 5 / 4);
        let amps = format!("<br>{}", "&".repeat(MAX_NOTES_BYTES));
        assert_eq!(release_notes_text(&amps).len(), MAX_NOTES_BYTES);
    }

    /// SEE WHAT'S NEW and the first-boot card show the notes as text; the snapshot (stored and
    /// sent to Cortex Control) keeps the original HTML.
    #[test]
    fn whats_new_shows_text_and_keeps_the_html() {
        let mut ui = UiState::new();
        let mut snapshot = ui.snapshot().clone();
        snapshot.updater = UpdaterView {
            changelog: HTML_NOTES.into(),
            ..view(UpdaterState::Idle, UpdaterStatus::NewVersionAvailable, true)
        };
        ui.set_snapshot(snapshot).unwrap();
        ui.navigate(Screen::Settings(crate::SettingsPage::Updates));
        ui.handle_input(InputEvent::Activate(Control::ShowChangelog));
        let text = release_notes_text(HTML_NOTES);
        assert!(matches!(&ui.overlay, Some(Overlay::Info { body, .. }) if *body == text));
        assert_eq!(ui.snapshot().updater.changelog, HTML_NOTES);
        ui.show_update_notes("9.9.9", HTML_NOTES.into());
        assert!(matches!(&ui.overlay, Some(Overlay::Info { body, .. }) if *body == text));
    }

    /// The Tetrad version guard: UPDATE installs at once for a version Tetrad supports. For
    /// another version it asks first; CANCEL closes the question and sends nothing, INSTALL
    /// sends the install.
    #[test]
    fn update_asks_first_only_for_a_version_tetrad_does_not_support() {
        let update = Control::Updater(UpdaterCommand::Install);
        let request = vec![UiCommand::Updater {
            command: UpdaterCommand::Install,
        }];
        let open = |stock_after_install| {
            let mut ui = UiState::new();
            let mut snapshot = ui.snapshot().clone();
            snapshot.updater = UpdaterView {
                stock_after_install,
                ..view(
                    UpdaterState::Idle,
                    UpdaterStatus::NewVersionDownloaded,
                    true,
                )
            };
            ui.set_snapshot(snapshot).unwrap();
            ui.navigate(Screen::Settings(crate::SettingsPage::Updates));
            ui
        };
        let mut ui = open(false);
        assert_eq!(ui.handle_input(InputEvent::Activate(update)), request);
        assert!(ui.overlay.is_none());

        let mut ui = open(true);
        assert!(ui.handle_input(InputEvent::Activate(update)).is_empty());
        assert_eq!(ui.overlay, Some(Overlay::Confirm(Confirm::InstallUpdate)));
        let cancel = Control::Dialog(DialogButton::Cancel);
        assert!(ui.handle_input(InputEvent::Activate(cancel)).is_empty());
        assert!(ui.overlay.is_none());
        ui.handle_input(InputEvent::Activate(update));
        let install = Control::Dialog(DialogButton::Primary);
        assert_eq!(ui.handle_input(InputEvent::Activate(install)), request);
        assert!(ui.overlay.is_none());
    }
}
