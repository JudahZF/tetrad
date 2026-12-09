//! (O) The slot conflict rule of Free Grid presets, and the Free Grid presets that no slot
//! names.
//!
//! Stock sees the slot of a Free Grid preset as empty, so it can save a stock preset there.
//! Then both slot files name a preset for one slot. The stock preset keeps the slot (stock
//! cannot know of the other one); the Free Grid preset moves to the first slot that is empty
//! in both files. In a full setlist its line leaves `tetrad-setlist` and its file stays: it
//! is unplaced until the user puts it in a free slot. No file is removed by this rule.

use std::fs;

use tetrad_storage::media::{SETLIST_SLOTS, check_name};

use super::{Displaced, PresetKind, SlotFiles, StockLibrary};
use crate::{Error, Result};

impl StockLibrary {
    /// Applies the slot conflict rule to one setlist and writes `tetrad-setlist` when a line
    /// moves. Returns each Free Grid preset that moved or became unplaced, in slot order, for
    /// a message. Run it when the library opens and before a setlist is shown: stock can
    /// change `setlist` while Tetrad does not run. [`Self::merged_slots`] shows the stock
    /// preset of a conflict slot until this runs.
    pub fn repair_free_grid(&mut self, setlist: &str) -> Result<Vec<Displaced>> {
        let SlotFiles {
            stock,
            mut grid,
            grid_invalid,
        } = self.slot_files(setlist)?;
        if grid_invalid {
            return Err(Error::FreeGridSlotsInvalid(setlist.to_owned()));
        }
        let mut displaced = Vec::new();
        for from in 0..SETLIST_SLOTS {
            if stock[from].is_none() {
                continue;
            }
            let Some(path) = grid[from].take() else {
                continue;
            };
            let free = (0..SETLIST_SLOTS).find(|&to| stock[to].is_none() && grid[to].is_none());
            displaced.push(match free {
                Some(to) => {
                    grid[to] = Some(path.clone());
                    Displaced::Moved { path, from, to }
                }
                None => Displaced::Unplaced { path, from },
            });
        }
        if !displaced.is_empty() {
            self.write_slot_file(setlist, PresetKind::FreeGrid, &grid)?;
        }
        Ok(displaced)
    }

    /// The `.tfg` files of a setlist directory that no `tetrad-setlist` line names, by name:
    /// presets that [`Self::repair_free_grid`] could not place, or that an interrupted change
    /// left. The scan reads at most `max_list_entries` directory entries.
    pub fn unplaced_free_grid(&self, setlist: &str) -> Result<Vec<String>> {
        let directory = self.setlist_path(setlist)?;
        let mut unplaced = Vec::new();
        for (count, entry) in fs::read_dir(self.media.resolve(&directory)?)?.enumerate() {
            if count >= self.limits.max_list_entries {
                return Err(tetrad_storage::Error::Limit.into());
            }
            let entry = entry?;
            let Some(file) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !entry.file_type()?.is_file()
                || check_name(&file).is_err()
                || PresetKind::of(&file) != Some(PresetKind::FreeGrid)
            {
                continue;
            }
            let path = format!("{directory}/{file}");
            if !self.referenced(&path) {
                unplaced.push(path);
            }
        }
        unplaced.sort();
        Ok(unplaced)
    }

    /// Puts an unplaced Free Grid preset of this setlist directory ([`Self::unplaced_free_grid`])
    /// into `slot`, which must be empty in both slot files.
    pub fn place_free_grid(&mut self, setlist: &str, slot: usize, path: &str) -> Result<()> {
        let directory = self.setlist_path(setlist)?;
        let local = path
            .rsplit_once('/')
            .is_some_and(|(parent, _)| parent == directory);
        if !local || PresetKind::of(path) != Some(PresetKind::FreeGrid) {
            return Err(tetrad_storage::Error::DevicePath(path.to_owned()).into());
        }
        if !fs::symlink_metadata(self.preset_file(path)?).is_ok_and(|meta| meta.is_file()) {
            return Err(Error::PresetMissing(path.to_owned()));
        }
        if self.referenced(path) {
            return Err(Error::Unsupported("a Free Grid preset that a slot names"));
        }
        let mut files = self.slot_files(setlist)?;
        if files.grid_invalid {
            return Err(Error::FreeGridSlotsInvalid(setlist.to_owned()));
        }
        if slot >= SETLIST_SLOTS {
            return Err(Error::SlotRange(slot));
        }
        if !files.is_free(slot) {
            return Err(Error::SlotOccupied(slot));
        }
        files.grid[slot] = Some(path.to_owned());
        self.write_slot_file(setlist, PresetKind::FreeGrid, &files.grid)
    }
}
