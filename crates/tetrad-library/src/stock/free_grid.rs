//! (O) The slot conflict rule of Free Grid presets.
//!
//! Stock sees the slot of a Free Grid preset as empty, so it can save a stock preset there.
//! Then both slot files name a preset for one slot. The stock preset keeps the slot (stock
//! cannot know of the other one); the Free Grid preset moves to the first slot that is empty
//! in both files. In a full setlist its line leaves `tetrad-setlist` and its file stays: no
//! file is removed by this rule.

use tetrad_storage::media::SETLIST_SLOTS;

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
}
