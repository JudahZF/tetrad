//! The pedal library (owned, Tetrad): what each MIDI CC does on hundreds of pedals, amps and
//! synths, from Morningstar's OpenMIDI database (Apache-2.0, `data/NOTICE`).
//!
//! `tetrad-cli openmidi` turns an OpenMIDI checkout into `data/openmidi.tsv`. The file is
//! compiled in, so the library costs no RAM until it is used: [`bundled`] builds an index of
//! the devices (about 20 KiB) once, and each device parses its controls on demand.
//!
//! The file has one record per line, fields split by tabs, and no tab or line break inside a
//! field. Lines that start with `#` are comments.
//!
//! ```text
//! D  <id>  <brand>  <model>                    a device; the records below it are its own
//! C  <cc>  <min>  <max>  <name>  <description>  a CC; `min == max` names one value
//! P  <notes>                                   how the device takes program changes
//! ```
#![forbid(unsafe_code)]

use std::sync::OnceLock;

const BUNDLED: &str = include_str!("../data/openmidi.tsv");

/// The compiled-in library.
pub fn bundled() -> &'static Library<'static> {
    static LIBRARY: OnceLock<Library<'static>> = OnceLock::new();
    LIBRARY.get_or_init(|| Library::parse(BUNDLED))
}

/// Devices in file order: by brand, then model.
#[derive(Debug, Clone)]
pub struct Library<'a> {
    devices: Vec<Device<'a>>,
}

impl<'a> Library<'a> {
    /// Indexes `text`. A bad record is skipped, so one bad line costs one entry only.
    pub fn parse(text: &'a str) -> Self {
        let mut devices = Vec::new();
        let mut open: Option<(Device<'a>, usize)> = None;
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            let start = at;
            at += line.len();
            let mut fields = line.trim_end_matches(['\n', '\r']).split('\t');
            if fields.next() != Some("D") {
                continue;
            }
            if let Some((device, body)) = open.take() {
                devices.push(Device {
                    body: &text[body..start],
                    ..device
                });
            }
            if let (Some(id), Some(brand), Some(model)) =
                (fields.next(), fields.next(), fields.next())
            {
                let device = Device {
                    id,
                    brand,
                    model,
                    body: "",
                };
                open = Some((device, at));
            }
        }
        if let Some((device, body)) = open {
            devices.push(Device {
                body: &text[body..],
                ..device
            });
        }
        Self { devices }
    }

    pub fn devices(&self) -> &[Device<'a>] {
        &self.devices
    }

    pub fn device(&self, id: &str) -> Option<&Device<'a>> {
        self.devices.iter().find(|device| device.id == id)
    }

    /// Devices whose brand and model hold every word of `query`, ignoring case, with their
    /// index in [`Self::devices`].
    pub fn search<'s>(&'s self, query: &str) -> impl Iterator<Item = (usize, &'s Device<'a>)> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.devices.iter().enumerate().filter(move |(_, device)| {
            let name = format!("{} {}", device.brand, device.model).to_lowercase();
            words.iter().all(|word| name.contains(word.as_str()))
        })
    }
}

/// One pedal, amp or synth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device<'a> {
    /// OpenMIDI's `brand/model` key ("chasebliss/ayahuasca"). Stored in settings.
    pub id: &'a str,
    pub brand: &'a str,
    pub model: &'a str,
    body: &'a str,
}

/// What one CC (or one value of it) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control<'a> {
    pub cc: u8,
    pub min: u8,
    pub max: u8,
    pub name: &'a str,
    /// Often empty.
    pub description: &'a str,
}

impl Control<'_> {
    /// The entry names one value ("Pattern"), not a range.
    pub fn is_value(&self) -> bool {
        self.min == self.max
    }
}

impl<'a> Device<'a> {
    /// "Chase Bliss Audio Ayahuasca".
    pub fn name(&self) -> String {
        format!("{} {}", self.brand, self.model)
    }

    /// The CCs in CC order; the entries of one CC keep their source order.
    pub fn controls(&self) -> impl Iterator<Item = Control<'a>> + use<'a> {
        self.records('C').filter_map(|mut fields| {
            let mut number = || fields.next()?.parse::<u8>().ok().filter(|n| *n <= 127);
            let (cc, min, max) = (number()?, number()?, number()?);
            Some(Control {
                cc,
                min,
                max,
                name: fields.next().filter(|name| !name.is_empty())?,
                description: fields.next().unwrap_or(""),
            })
        })
    }

    /// How the device takes program changes, when the source says.
    pub fn program_notes(&self) -> Option<&'a str> {
        self.records('P').find_map(|mut fields| fields.next())
    }

    /// The entry that says what CC `cc` does for every value from `low` to `high` (one
    /// value for a CC, both ends of a toggle): the narrowest range that holds them all, so an
    /// entry that names the value wins. `None` when no one entry holds them all.
    pub fn describe(&self, cc: u8, low: u8, high: u8) -> Option<Control<'a>> {
        let (low, high) = (low.min(high), low.max(high));
        self.controls()
            .filter(|control| control.cc == cc && control.min <= low && high <= control.max)
            .min_by_key(|control| control.max - control.min)
    }

    fn records(&self, kind: char) -> impl Iterator<Item = std::str::Split<'a, char>> + use<'a> {
        self.body.lines().filter_map(move |line| {
            let mut fields = line.split('\t');
            let tag = fields.next()?;
            (tag.len() == 1 && tag.starts_with(kind)).then_some(fields)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# OpenMIDI test\n\
        D\tacme/delay\tAcme\tDelay\n\
        C\t14\t0\t127\tMix\tWet level\n\
        C\t21\t0\t0\tDivision: 1/4\t\n\
        C\t21\t1\t1\tDivision: 1/8\t\n\
        C\t99\tbad\t1\tBroken\t\n\
        P\tPC 0-9 load presets\n\
        D\tzed/fuzz\tZed\tFuzz Factory\n\
        C\t102\t0\t127\tBypass\tOff = 0, On = 1-127\n";

    /// Records belong to the device above them; a bad record is skipped, not the device.
    #[test]
    fn parses_devices_and_their_records() {
        let library = Library::parse(SAMPLE);
        let ids: Vec<_> = library.devices().iter().map(|d| d.id).collect();
        assert_eq!(ids, ["acme/delay", "zed/fuzz"]);
        let delay = library.device("acme/delay").unwrap();
        assert_eq!(delay.controls().count(), 3);
        assert_eq!(delay.program_notes(), Some("PC 0-9 load presets"));
        let fuzz = library.device("zed/fuzz").unwrap();
        assert_eq!(fuzz.name(), "Zed Fuzz Factory");
        assert_eq!(fuzz.program_notes(), None);
    }

    #[test]
    fn describe_prefers_the_entry_that_names_the_value() {
        let library = Library::parse(SAMPLE);
        let delay = library.device("acme/delay").unwrap();
        let name = |cc, low, high| delay.describe(cc, low, high).map(|c| c.name);
        assert_eq!(name(21, 1, 1), Some("Division: 1/8"));
        assert_eq!(name(14, 64, 64), Some("Mix"));
        assert_eq!(name(14, 127, 0), Some("Mix"), "a toggle inside one range");
        // No entry holds the value, or both ends of the toggle: no name.
        assert_eq!(name(21, 9, 9), None);
        assert_eq!(name(21, 0, 1), None);
        assert_eq!(name(15, 0, 0), None);
    }

    #[test]
    fn search_matches_every_word_in_brand_and_model() {
        let library = Library::parse(SAMPLE);
        let found = |query| library.search(query).map(|(_, d)| d.id).collect::<Vec<_>>();
        assert_eq!(found("zed FACTORY"), ["zed/fuzz"]);
        assert_eq!(found(""), ["acme/delay", "zed/fuzz"]);
        assert!(found("acme fuzz").is_empty());
    }

    /// The shipped file parses whole: every line is a comment or a well-formed record.
    #[test]
    fn bundled_file_is_well_formed() {
        let library = bundled();
        assert!(library.devices().len() > 500, "{}", library.devices().len());
        for line in BUNDLED.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = line.split('\t').collect();
            let ok = match fields[0] {
                "D" => fields.len() == 4 && fields[1..].iter().all(|f| !f.is_empty()),
                "C" => {
                    let n = |i: usize| fields[i].parse::<u8>().is_ok_and(|n| n <= 127);
                    fields.len() == 6 && n(1) && n(2) && n(3) && !fields[4].is_empty()
                }
                "P" => fields.len() == 2 && !fields[1].is_empty(),
                _ => false,
            };
            assert!(ok, "bad record: {line:?}");
        }
    }
}
