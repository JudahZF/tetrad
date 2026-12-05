//! Settings → MIDI Pedals (owned, Tetrad): the pedal on each MIDI channel, chosen from the
//! pedal library (`tetrad_openmidi`, Morningstar's OpenMIDI). The message editor and the
//! Send MIDI rows of Mappings use it to say what a message does on that pedal.
//!
//! The page lists the 16 channels. A tap opens the library for that channel: a search
//! field, "No pedal", then every device that matches, by brand and model.

use tetrad_assets::Icon;
use tetrad_openmidi::Device;

use super::extensions::divider;
use crate::layout::{BODY, CAPTION, Layout, ListId, Look};
use crate::render::Align;
use crate::state::TextTarget;
use crate::*;

const ROW: u32 = 60;
const SEARCH: u32 = 52;
const NOTE: u32 = 44;
const CREDIT: &str = "Pedal data: OpenMIDI by Morningstar Engineering and contributors \
    (Apache License 2.0).";

/// The library device on MIDI channel 1..=16, if the library has it.
pub(super) fn pedal(ui: &UiState, channel: u8) -> Option<&'static Device<'static>> {
    let id = ui
        .snapshot
        .mappings
        .pedals
        .get(usize::from(channel).checked_sub(1)?)?;
    tetrad_openmidi::bundled().device(id.as_deref()?)
}

pub(super) fn layout(ui: &UiState, l: &mut Layout, body: Rect) {
    match ui.pedal_channel {
        Some(channel) => library(ui, l, body, channel),
        None => channels(ui, l, body),
    }
}

/// A row with a title and a second line under it.
fn row(l: &mut Layout, row: Rect, control: Control, title: &str, detail: &str, selected: bool) {
    let p = l.palette;
    if selected {
        l.push(row, "", Look::Fill(p.row_selected));
    }
    l.control(row, control, true, title, Look::Area);
    let text = Rect::new(row.x + 16, row.y, row.width.saturating_sub(32), row.height);
    l.text(
        Rect::new(text.x, row.y + 8, text.width, 22),
        title,
        BODY,
        if selected { p.accent } else { p.text },
        Align::Left,
    );
    l.text(
        Rect::new(text.x, row.y + 32, text.width, 18),
        detail,
        CAPTION,
        p.muted,
        Align::Left,
    );
    divider(l, row);
}

fn channels(ui: &UiState, l: &mut Layout, body: Rect) {
    let p = l.palette;
    let area = Rect::new(body.x, body.y, body.width + 8, body.height - NOTE);
    let offset = ui.offset(ListId::PedalChannels);
    l.scroll(ListId::PedalChannels, area, 16 * ROW, offset, |l, top| {
        for channel in 1..=16u8 {
            let id = &ui.snapshot.mappings.pedals[usize::from(channel - 1)];
            let detail = match (id, pedal(ui, channel)) {
                (_, Some(device)) => device.name(),
                // A pedal a later library dropped stays stored; say so.
                (Some(id), None) => format!("{id} (not in this version's library)"),
                (None, None) => "No pedal".into(),
            };
            let bounds = Rect::new(
                area.x,
                top + i32::from(channel - 1) * ROW as i32,
                area.width,
                ROW,
            );
            row(
                l,
                bounds,
                Control::Pedals(PedalsControl::Channel(channel)),
                &format!("Channel {channel}"),
                &detail,
                false,
            );
        }
    });
    l.paragraph(
        Rect::new(
            body.x,
            body.bottom() - NOTE as i32 + 6,
            body.width,
            NOTE - 6,
        ),
        CREDIT,
        CAPTION,
        p.muted,
    );
}

fn library(ui: &UiState, l: &mut Layout, body: Rect, channel: u8) {
    let p = l.palette;
    let field = Rect::new(body.x, body.y, body.width - 52, SEARCH - 8);
    let query = &ui.pedal_query;
    l.control(
        field,
        Control::Pedals(PedalsControl::Search),
        true,
        "SEARCH",
        Look::Panel {
            fill: p.panel,
            radius: 8.0,
            border: None,
        },
    );
    let (hint, ink) = match query.is_empty() {
        true => (
            format!("Channel {channel}: search by brand or model"),
            p.muted,
        ),
        false => (format!("\"{query}\""), p.text),
    };
    l.text(field.inset(16, 0), hint, BODY, ink, Align::Left);
    l.icon_button(
        Rect::new(field.right() + 8, body.y, 44, 44),
        Control::Pedals(if query.is_empty() {
            PedalsControl::Search
        } else {
            PedalsControl::ClearSearch
        }),
        true,
        if query.is_empty() { "SEARCH" } else { "CLEAR" },
        if query.is_empty() {
            Icon::Search
        } else {
            Icon::Close
        },
    );
    let current = ui.snapshot.mappings.pedals[usize::from(channel - 1)].as_deref();
    let found: Vec<(usize, &Device)> = tetrad_openmidi::bundled().search(query).collect();
    let area = Rect::new(
        body.x,
        body.y + SEARCH as i32,
        body.width + 8,
        body.height - SEARCH,
    );
    // Row 0 is "No pedal"; row n + 1 is found device n.
    let count = found.len() + 1;
    let offset = ui.offset(ListId::PedalLibrary);
    l.scroll(
        ListId::PedalLibrary,
        area,
        count as u32 * ROW,
        offset,
        |l, top| {
            for index in l.shown_rows(top, ROW, count) {
                let bounds = Rect::new(area.x, top + (index as u32 * ROW) as i32, area.width, ROW);
                match index.checked_sub(1).map(|n| found[n]) {
                    None => row(
                        l,
                        bounds,
                        Control::Pedals(PedalsControl::Pick(None)),
                        "No pedal",
                        "Messages on this channel show only their numbers",
                        current.is_none(),
                    ),
                    Some((library_index, device)) => row(
                        l,
                        bounds,
                        Control::Pedals(PedalsControl::Pick(u16::try_from(library_index).ok())),
                        device.model,
                        device.brand,
                        current == Some(device.id),
                    ),
                }
            }
        },
    );
}

impl UiState {
    pub(crate) fn pedals_control(&mut self, control: PedalsControl) -> Vec<UiCommand> {
        match control {
            PedalsControl::Channel(channel) if (1..=16).contains(&channel) => {
                self.pedal_channel = Some(channel);
                self.pedal_query.clear();
                self.reset_scroll(ListId::PedalLibrary);
            }
            PedalsControl::Search => {
                let query = self.pedal_query.clone();
                self.open_keyboard(TextTarget::PedalSearch, query);
            }
            PedalsControl::ClearSearch => {
                self.pedal_query.clear();
                self.reset_scroll(ListId::PedalLibrary);
            }
            PedalsControl::Pick(index) => {
                let Some(channel) = self.pedal_channel.take() else {
                    return Vec::new();
                };
                let devices = tetrad_openmidi::bundled().devices();
                let pedal = match index {
                    None => None,
                    Some(index) => match devices.get(usize::from(index)) {
                        Some(device) => Some(device.id.to_owned()),
                        None => return Vec::new(),
                    },
                };
                return vec![UiCommand::Mapping(MappingCommand::SetPedal {
                    channel,
                    pedal,
                })];
            }
            PedalsControl::Channel(_) => {}
        }
        Vec::new()
    }

    pub(crate) fn search_pedals(&mut self, query: String) {
        self.pedal_query = query;
        self.reset_scroll(ListId::PedalLibrary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Choose a channel, search, pick: one SetPedal with the library ID; Back closes the list.
    #[test]
    fn picking_a_pedal_sends_its_library_id() {
        let mut ui = UiState::new();
        ui.set_snapshot(UiSnapshot::default())
            .expect("valid snapshot");
        ui.navigate(Screen::Settings(SettingsPage::MidiPedals));
        let open = Control::Pedals(PedalsControl::Channel(3));
        assert!(ui.handle_input(InputEvent::Activate(open)).is_empty());
        ui.search_pedals("chase bliss ayahuasca".into());
        let (index, device) = tetrad_openmidi::bundled()
            .search(&ui.pedal_query)
            .next()
            .expect("the library has the Ayahuasca");
        let pick = Control::Pedals(PedalsControl::Pick(Some(index as u16)));
        let commands = ui.handle_input(InputEvent::Activate(pick));
        assert_eq!(
            commands,
            [UiCommand::Mapping(MappingCommand::SetPedal {
                channel: 3,
                pedal: Some(device.id.to_owned()),
            })]
        );
        assert_eq!(ui.pedal_channel, None);
        ui.handle_input(InputEvent::Activate(open));
        ui.handle_input(InputEvent::Back);
        assert_eq!(
            (ui.screen(), ui.pedal_channel),
            (Screen::Settings(SettingsPage::MidiPedals), None)
        );
    }

    /// (O) The pedal chooser belongs to the MIDI Pedals page: when another screen replaces
    /// the page without Back, the page opens on its channels next time.
    #[test]
    fn the_pedal_chooser_closes_with_its_page() {
        let mut ui = UiState::new();
        ui.set_snapshot(UiSnapshot::default())
            .expect("valid snapshot");
        let page = Screen::Settings(SettingsPage::MidiPedals);
        ui.navigate(page);
        let open = Control::Pedals(PedalsControl::Channel(3));
        ui.handle_input(InputEvent::Activate(open));
        assert_eq!(ui.pedal_channel, Some(3));
        ui.show(Screen::Gig);
        ui.navigate(page);
        assert_eq!(ui.pedal_channel, None);
        // Back from the channels leaves the page.
        ui.handle_input(InputEvent::Back);
        assert_ne!(ui.screen(), page);
    }
}
