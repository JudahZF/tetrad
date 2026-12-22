//! (O) The last Free Grid preset, in an owned file: [`FILE`], in the stock INI format.
//!
//! The stock `[LastPreset]` ([`crate::library::LastPreset`]) selects a slot of the stock
//! `setlist` file, where a Free Grid preset is `empty`. So a load of a Free Grid preset
//! leaves `[LastPreset]` at its last stock value and names the Free Grid preset here: a boot
//! into stock CorOS loads the last stock preset, and Tetrad loads the Free Grid preset when
//! its slot still holds it. A load of a stock preset clears this file's record. Stock never
//! reads this file.

use crate::{FormatIssue, SettingsFile, Variant};

/// Where the owned record lives, beside the other owned Tetrad files.
pub const FILE: &str = "/media/p4/tetrad/free-grid.ini";
/// The read bound of [`FILE`]: the record is three short keys.
pub const MAX_BYTES: u64 = 4 * 1024;

const SETLIST_KEY: &str = "LastPreset/setlist";
const SLOT_KEY: &str = "LastPreset/slot";
const PATH_KEY: &str = "LastPreset/path";
/// Slots in one setlist (`tetrad_storage::media::SETLIST_SLOTS`).
const SLOTS: u16 = 256;

/// The Free Grid preset that was loaded last. It always names a `.tfg` file in a slot
/// below 256: [`Self::new`] refuses anything else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastFreeGrid {
    setlist: String,
    slot: u16,
    path: String,
}

impl LastFreeGrid {
    /// `setlist` is the folder key in the `[LastPreset]/setlist` form (the setlist directory
    /// path); `path` is the `.tfg` device path that `slot` named at the load. `None` when
    /// `path` is not a `.tfg` path or `slot` is not below 256.
    pub fn new(setlist: String, slot: u16, path: String) -> Option<Self> {
        (path.ends_with(".tfg") && slot < SLOTS).then_some(Self {
            setlist,
            slot,
            path,
        })
    }

    pub fn setlist(&self) -> &str {
        &self.setlist
    }

    pub fn slot(&self) -> u16 {
        self.slot
    }

    /// Check at boot that the slot still names this file before it is loaded.
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// The owned Free Grid settings file. Keys it does not know stay as they are.
#[derive(Clone, Debug, Default)]
pub struct FreeGridSettings {
    file: SettingsFile,
    last: Option<LastFreeGrid>,
}

impl FreeGridSettings {
    /// Reads the file (read at most [`MAX_BYTES`]). A record that is incomplete or does not
    /// name a `.tfg` file reads as no record, so the stock `[LastPreset]` applies.
    pub fn parse(bytes: &[u8]) -> (Self, Vec<FormatIssue>) {
        let (file, issues) = SettingsFile::parse(bytes);
        let text = |key| file.value(key)?.ok()?.to_string_value();
        let slot = file
            .value(SLOT_KEY)
            .and_then(Result::ok)
            .and_then(|value| value.to_int())
            .and_then(|slot| u16::try_from(slot).ok());
        let last = match (text(SETLIST_KEY), slot, text(PATH_KEY)) {
            (Some(setlist), Some(slot), Some(path)) => LastFreeGrid::new(setlist, slot, path),
            _ => None,
        };
        (Self { file, last }, issues)
    }

    pub fn last(&self) -> Option<&LastFreeGrid> {
        self.last.as_ref()
    }

    /// Sets or clears the record. When [`Self::is_dirty`], write [`Self::to_bytes`] to
    /// [`FILE`], then call [`Self::saved`].
    pub fn set_last(&mut self, last: Option<LastFreeGrid>) {
        match &last {
            Some(last) => {
                self.file
                    .set(SETLIST_KEY, &Variant::String(last.setlist.clone()));
                self.file.set(SLOT_KEY, &Variant::Int(i32::from(last.slot)));
                self.file.set(PATH_KEY, &Variant::String(last.path.clone()));
            }
            // Not the whole group: keys that Tetrad does not know stay.
            None => [SETLIST_KEY, SLOT_KEY, PATH_KEY]
                .iter()
                .for_each(|key| self.file.remove(key)),
        }
        self.last = last;
    }

    pub fn is_dirty(&self) -> bool {
        self.file.is_dirty()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.file.to_bytes()
    }

    /// After a good write of [`Self::to_bytes`]: the file is clean until the next change.
    pub fn saved(&mut self) {
        self.file.saved();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The record never names a stock preset, it reads back as written, and a clear keeps the
    /// unknown keys beside it.
    #[test]
    fn the_record_names_only_a_free_grid_preset_and_reads_back() {
        let path = "/media/p4/Presets/Live/Lead.tfg".to_owned();
        assert!(
            LastFreeGrid::new("x".into(), 0, "/media/p4/Presets/Live/Lead.pb".into()).is_none()
        );
        assert!(LastFreeGrid::new("x".into(), 256, path.clone()).is_none());
        let last = LastFreeGrid::new("/media/p4/Presets/Live".into(), 9, path).unwrap();
        let (mut settings, _) = FreeGridSettings::parse(b"[LastPreset]\nfuture=1\n");
        settings.set_last(Some(last.clone()));
        let (read, issues) = FreeGridSettings::parse(&settings.to_bytes());
        assert!(issues.is_empty());
        assert_eq!(read.last(), Some(&last));
        settings.set_last(None);
        assert_eq!(FreeGridSettings::parse(&settings.to_bytes()).0.last(), None);
        assert_eq!(settings.to_bytes(), b"[LastPreset]\nfuture=1\n");
    }
}
