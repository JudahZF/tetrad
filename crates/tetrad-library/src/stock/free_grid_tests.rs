//! Free Grid presets in the stock library (O): stock never sees them, and no change loses one.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use tetrad_preset::PresetDocument;
use tetrad_storage::media::{Collection, MediaRoot, SETLIST_SLOTS, decode_setlist, encode_setlist};

use crate::Error;
use crate::sidecar::Sidecar;
use crate::stock::*;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A synthetic `/media/p4` copy with the setlists "My Presets", "Live" and "Other".
struct Media(PathBuf);

impl Media {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "tetrad-library-free-grid-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("Presets/My Presets")).unwrap();
        fs::write(
            root.join("Presets/My Presets/setlist"),
            encode_setlist(&vec![None; SETLIST_SLOTS]).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("user_preset_folders"),
            "/media/p4/Presets/My Presets\n",
        )
        .unwrap();
        let media = Self(root);
        let mut library = media.library();
        library.create_setlist("Live").unwrap();
        library.create_setlist("Other").unwrap();
        let _ = library
            .store("Other", 0, "Keep", &document("Keep"), &sidecar("Keep"))
            .unwrap();
        media
    }

    fn library(&self) -> StockLibrary {
        StockLibrary::open(MediaRoot::new(&self.0), StockLimits::default()).unwrap()
    }

    fn bytes(&self, relative: &str) -> Vec<u8> {
        fs::read(self.0.join(relative)).unwrap()
    }

    fn exists(&self, device: &str) -> bool {
        let relative = device.strip_prefix("/media/p4/").unwrap();
        self.0.join(relative).is_file()
    }

    /// No stock file names a `.tfg` file, and "Other" is as it was.
    fn check_stock_files(&self, other: &[u8], step: &str) {
        let mut files: Vec<PathBuf> = [
            "favorites",
            "favorites-nc",
            "favorites-ir",
            "recents",
            "recents-nc",
            "recents-ir",
            "recentSearches",
            "searchIndexUser",
            "searchRecentChangesUser",
        ]
        .iter()
        .map(|file| self.0.join(file))
        .collect();
        for entry in fs::read_dir(self.0.join("Presets")).unwrap() {
            files.push(entry.unwrap().path().join("setlist"));
        }
        for file in files {
            if let Ok(bytes) = fs::read(&file) {
                let text = String::from_utf8_lossy(&bytes);
                assert!(
                    !text.contains(".tfg"),
                    "{step}: {} names a .tfg",
                    file.display()
                );
            }
        }
        assert_eq!(
            self.bytes("Presets/Other/setlist"),
            other,
            "{step}: Other changed"
        );
    }

    /// Every slot line of both files names a file on disk, and every `.tfg` file on disk has
    /// a line.
    fn check_resolvable(&self, library: &StockLibrary, setlists: &[&str]) {
        for setlist in setlists {
            let files = library.slot_files(setlist).unwrap();
            for path in files.stock.iter().chain(&files.grid).flatten() {
                assert!(self.exists(path), "{setlist}: {path}");
            }
            for entry in fs::read_dir(self.0.join("Presets").join(setlist)).unwrap() {
                let file = entry.unwrap().file_name().into_string().unwrap();
                let path = Some(format!("/media/p4/Presets/{setlist}/{file}"));
                assert!(
                    !file.ends_with(".tfg") || files.grid.contains(&path),
                    "{path:?}"
                );
            }
        }
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn document(name: &str) -> PresetDocument {
    let mut wire = vec![0x12, name.len() as u8];
    wire.extend_from_slice(name.as_bytes());
    PresetDocument::parse(&wire, tetrad_preset::Limits::default()).unwrap()
}

fn sidecar(name: &str) -> Sidecar {
    Sidecar::new_preset(
        name,
        UNIX_EPOCH + Duration::from_secs(1_791_635_696),
        "4.1.0",
    )
}

const MINE: &str = "/media/p4/Presets/My Presets";
const LIVE: &str = "/media/p4/Presets/Live";

/// Stock saves a preset into a slot that it sees as empty: its file and its `setlist` line.
fn stock_save(media: &Media, setlist: &str, slot: usize, name: &str) -> String {
    let path = format!("/media/p4/Presets/{setlist}/{name}.pb");
    fs::write(
        media.0.join(format!("Presets/{setlist}/{name}.pb")),
        document(name).to_bytes(),
    )
    .unwrap();
    let file = media.0.join(format!("Presets/{setlist}/setlist"));
    let mut slots = decode_setlist(&fs::read(&file).unwrap()).unwrap();
    slots[slot] = Some(path.clone());
    fs::write(file, encode_setlist(&slots).unwrap()).unwrap();
    path
}

/// A setlist that never held a Free Grid preset works and writes as before: no owned file.
#[test]
fn a_setlist_without_free_grid_presets_gets_no_owned_file() {
    let media = Media::new();
    let mut library = media.library();
    let lead = library
        .store(
            DEFAULT_SETLIST,
            0,
            "Lead",
            &document("Lead"),
            &sidecar("Lead"),
        )
        .unwrap()
        .value;
    library.swap_slots(DEFAULT_SETLIST, 0, 3).unwrap();
    let _ = library
        .move_slot(DEFAULT_SETLIST, 3, 4, MoveMode::Swap)
        .unwrap();
    let renamed = library.rename_preset(DEFAULT_SETLIST, 4, "Solo").unwrap();
    assert!(renamed.tail_error.is_none());
    let [into_other, _] = library
        .swap_between(DEFAULT_SETLIST, 4, "Other", 0)
        .unwrap()
        .value;
    let _ = library.rename_setlist("Live", "Tour").unwrap();
    assert_eq!(library.repair_free_grid(DEFAULT_SETLIST).unwrap(), []);
    assert_ne!(lead, renamed.value);
    assert_eq!(
        library.merged_slots("Other").unwrap()[0],
        Some(SlotPreset::Stock(into_other))
    );
    for setlist in [DEFAULT_SETLIST, "Other", "Tour"] {
        assert!(
            !media
                .0
                .join(format!("Presets/{setlist}/tetrad-setlist"))
                .exists(),
            "{setlist}"
        );
    }
}

/// Each Free Grid change keeps every stock file free of `.tfg` paths and leaves an untouched
/// setlist byte for byte. Names are unique per kind.
#[test]
fn free_grid_changes_never_reach_the_stock_files() {
    let media = Media::new();
    let other = media.bytes("Presets/Other/setlist");
    let mut library = media.library();
    let stock = library
        .store(
            DEFAULT_SETLIST,
            0,
            "Lead",
            &document("Lead"),
            &sidecar("Lead"),
        )
        .unwrap()
        .value;
    library
        .push_item(
            ItemList::Favorites(Collection::Presets),
            &ItemRef {
                folder: MINE.into(),
                item: stock.clone(),
            },
        )
        .unwrap();
    let grid = library
        .store_free_grid(
            DEFAULT_SETLIST,
            1,
            "Lead",
            &document("Lead"),
            &sidecar("Lead"),
        )
        .unwrap();
    assert_eq!(grid, format!("{MINE}/Lead.tfg"));
    assert!(media.exists(&format!("{MINE}/Lead.json")));
    assert!(media.exists(&format!("{MINE}/Lead.tfj")));
    let second = library
        .store_free_grid(
            DEFAULT_SETLIST,
            2,
            "Lead",
            &document("Lead"),
            &sidecar("Lead"),
        )
        .unwrap();
    assert_eq!(second, format!("{MINE}/Lead_1.tfg"));
    // No Free Grid sidecar has a name that stock writes (`.json`): the stock sidecar of a
    // preset named "Lead.tfg" would be `Lead.tfg.json`.
    assert!(!media.exists(&format!("{MINE}/Lead.tfg.json")));
    assert!(!media.exists(&format!("{MINE}/Lead_1.tfg.json")));
    assert!(matches!(
        library.store_free_grid(DEFAULT_SETLIST, 0, "X", &document("X"), &sidecar("X")),
        Err(Error::SlotOccupied(0))
    ));
    assert!(matches!(
        library.store(DEFAULT_SETLIST, 1, "X", &document("X"), &sidecar("X")),
        Err(Error::SlotOccupied(1))
    ));
    media.check_stock_files(&other, "store");
    assert!(matches!(
        library.push_item(
            ItemList::Recents(Collection::Presets),
            &ItemRef {
                folder: MINE.into(),
                item: grid.clone(),
            },
        ),
        Err(Error::FreeGridInStockFile(_))
    ));

    let mut loaded = library.load(&grid).unwrap();
    loaded.document.rename("Lead 2").unwrap();
    assert_eq!(library.save(&mut loaded).unwrap(), StockSave::Written);
    media.check_stock_files(&other, "save");

    let renamed = library.rename_preset(DEFAULT_SETLIST, 1, "Verse").unwrap();
    assert!(renamed.tail_error.is_none());
    assert_eq!(renamed.value, format!("{MINE}/Verse.tfg"));
    assert!(!media.exists(&grid) && !media.exists(&format!("{grid}.json")));
    media.check_stock_files(&other, "rename");

    // A mixed swap in one setlist: the stock preset to slot 1, the Free Grid preset to 0.
    library.swap_slots(DEFAULT_SETLIST, 0, 1).unwrap();
    let merged = library.merged_slots(DEFAULT_SETLIST).unwrap();
    assert_eq!(merged[0], Some(SlotPreset::FreeGrid(renamed.value.clone())));
    assert_eq!(merged[1], Some(SlotPreset::Stock(stock.clone())));
    let _ = library
        .move_slot(DEFAULT_SETLIST, 0, 9, MoveMode::Swap)
        .unwrap();
    media.check_stock_files(&other, "swap and move");

    // Across setlists: a Free Grid preset for a stock one, then two Free Grid presets.
    let live = library
        .store("Live", 4, "Solo", &document("Solo"), &sidecar("Solo"))
        .unwrap()
        .value;
    let [into_live, into_mine] = library
        .swap_between(DEFAULT_SETLIST, 9, "Live", 4)
        .unwrap()
        .value;
    assert_eq!(into_live, format!("{LIVE}/Verse.tfg"));
    assert_eq!(into_mine, format!("{MINE}/Solo.pb"));
    assert!(!media.exists(&live) && !media.exists(&renamed.value));
    assert_eq!(
        library.merged_slots("Live").unwrap()[4],
        Some(SlotPreset::FreeGrid(into_live.clone()))
    );
    media.check_stock_files(&other, "mixed swap between");
    let swapped = library
        .swap_between(DEFAULT_SETLIST, 2, "Live", 4)
        .unwrap()
        .value;
    assert_eq!(
        swapped,
        [format!("{LIVE}/Lead.tfg"), format!("{MINE}/Verse.tfg")]
    );
    media.check_stock_files(&other, "swap between");

    // Stock takes slot 2 of My Presets, which holds a Free Grid preset.
    stock_save(&media, DEFAULT_SETLIST, 2, "Chorus");
    library.repair_free_grid(DEFAULT_SETLIST).unwrap();
    media.check_stock_files(&other, "repair");

    let _ = library.delete(DEFAULT_SETLIST, 0).unwrap();
    media.check_stock_files(&other, "delete");
    let _ = library.delete_setlist_with_presets("Live").unwrap();
    assert!(!media.0.join("Presets/Live").exists());
    media.check_stock_files(&other, "delete setlist");
    media.check_resolvable(&library, &[DEFAULT_SETLIST, "Other"]);
}

/// The stock preset keeps a slot that both files name; the Free Grid preset moves to the
/// first slot that is empty in both files. In a full setlist it is unplaced and stays on disk.
#[test]
fn a_slot_conflict_moves_the_free_grid_preset_and_loses_no_file() {
    let media = Media::new();
    let mut library = media.library();
    let grid = library
        .store_free_grid(DEFAULT_SETLIST, 0, "Pad", &document("Pad"), &sidecar("Pad"))
        .unwrap();
    library
        .store_free_grid(DEFAULT_SETLIST, 2, "Arp", &document("Arp"), &sidecar("Arp"))
        .unwrap();
    let stock = stock_save(&media, DEFAULT_SETLIST, 0, "Lead");
    stock_save(&media, DEFAULT_SETLIST, 1, "Rhythm");
    let merged = library.merged_slots(DEFAULT_SETLIST).unwrap();
    assert_eq!(merged[0], Some(SlotPreset::Stock(stock)));
    // A move onto or from the conflict slot deletes nothing before the repair.
    for (from, to) in [(1, 0), (0, 1)] {
        assert!(matches!(
            library.move_slot(DEFAULT_SETLIST, from, to, MoveMode::Overwrite),
            Err(Error::SlotConflict(0))
        ));
    }
    assert!(media.exists(&format!("{MINE}/Rhythm.pb")));
    assert_eq!(library.merged_slots(DEFAULT_SETLIST).unwrap(), merged);
    assert_eq!(
        library.repair_free_grid(DEFAULT_SETLIST).unwrap(),
        [Displaced::Moved {
            path: grid.clone(),
            from: 0,
            to: 3
        }]
    );
    assert_eq!(
        library.merged_slots(DEFAULT_SETLIST).unwrap()[3],
        Some(SlotPreset::FreeGrid(grid.clone()))
    );
    assert_eq!(library.repair_free_grid(DEFAULT_SETLIST).unwrap(), []);
    media.check_resolvable(&library, &[DEFAULT_SETLIST]);

    // Stock fills every slot, the one of the Free Grid preset too.
    let file = media.0.join("Presets/My Presets/setlist");
    let full: Vec<_> = (0..SETLIST_SLOTS)
        .map(|slot| Some(format!("{MINE}/s{slot}.pb")))
        .collect();
    fs::write(&file, encode_setlist(&full).unwrap()).unwrap();
    let displaced = library.repair_free_grid(DEFAULT_SETLIST).unwrap();
    assert_eq!(displaced.len(), 2);
    assert_eq!(
        displaced[1],
        Displaced::Unplaced {
            path: grid.clone(),
            from: 3
        }
    );
    assert!(media.exists(&grid), "the file stays");
}

/// A mixed swap that stops after its first slot file write leaves every preset named; the
/// repair then resolves the one slot that both files name.
#[test]
fn a_mixed_swap_that_stops_between_writes_loses_no_preset() {
    let media = Media::new();
    let mut library = media.library();
    let _ = library
        .store(
            DEFAULT_SETLIST,
            0,
            "Lead",
            &document("Lead"),
            &sidecar("Lead"),
        )
        .unwrap();
    library
        .store_free_grid(DEFAULT_SETLIST, 1, "Pad", &document("Pad"), &sidecar("Pad"))
        .unwrap();
    library.crash_before = Some("swap_slots: grid");
    assert!(library.swap_slots(DEFAULT_SETLIST, 0, 1).is_err());
    library.crash_before = None;
    let displaced = library.repair_free_grid(DEFAULT_SETLIST).unwrap();
    assert!(matches!(
        displaced[..],
        [Displaced::Moved { from: 1, to: 0, .. }]
    ));
    media.check_resolvable(&library, &[DEFAULT_SETLIST]);

    let _ = library
        .store("Live", 5, "Solo", &document("Solo"), &sidecar("Solo"))
        .unwrap();
    let pad = format!("{MINE}/Pad.tfg");
    // Every write fails after the first one, the write-backs too: as if the power went.
    library.crash_before = Some("swap_between: ");
    let error = library.swap_between(DEFAULT_SETLIST, 0, "Live", 5);
    let Err(Error::SwapIncomplete { orphans, .. }) = error else {
        panic!("expected SwapIncomplete, got {error:?}");
    };
    library.crash_before = None;
    assert_eq!(orphans, Vec::<String>::new(), "each preset is still named");
    assert!(media.exists(&pad));
    for setlist in [DEFAULT_SETLIST, "Live"] {
        library.repair_free_grid(setlist).unwrap();
    }
    media.check_resolvable(&library, &[DEFAULT_SETLIST, "Live"]);

    // A clean mixed swap writes all four slot files.
    let media = Media::new();
    let mut library = media.library();
    let lead = library
        .store(
            DEFAULT_SETLIST,
            0,
            "Lead",
            &document("Lead"),
            &sidecar("Lead"),
        )
        .unwrap()
        .value;
    let pad = library
        .store_free_grid("Live", 5, "Pad", &document("Pad"), &sidecar("Pad"))
        .unwrap();
    let [into_live, into_mine] = library
        .swap_between(DEFAULT_SETLIST, 0, "Live", 5)
        .unwrap()
        .value;
    assert_eq!(
        library.merged_slots(DEFAULT_SETLIST).unwrap()[0],
        Some(SlotPreset::FreeGrid(into_mine))
    );
    assert_eq!(
        library.merged_slots("Live").unwrap()[5],
        Some(SlotPreset::Stock(into_live))
    );
    assert!(!media.exists(&lead) && !media.exists(&pad));
    media.check_resolvable(&library, &[DEFAULT_SETLIST, "Live"]);
}

/// A setlist rename that stops at any step keeps each Free Grid slot resolvable.
#[test]
fn a_setlist_rename_keeps_free_grid_slots_resolvable() {
    for step in [
        Some("rename_setlist: slots"),
        Some("rename_setlist: grid"),
        Some("rename_setlist: folders"),
        None,
    ] {
        let media = Media::new();
        let mut library = media.library();
        library
            .store_free_grid("Live", 5, "Pad", &document("Pad"), &sidecar("Pad"))
            .unwrap();
        library.crash_before = step;
        assert_eq!(
            library.rename_setlist("Live", "Tour").is_err(),
            step.is_some()
        );

        let mut library = media.library();
        let path = "/media/p4/Presets/Tour/Pad.tfg".to_owned();
        assert_eq!(
            library.merged_slots("Tour").unwrap()[5],
            Some(SlotPreset::FreeGrid(path.clone())),
            "{step:?}"
        );
        library.load(&path).unwrap();
        // Delete then finds and removes the real files: nothing is orphaned.
        let _ = library.delete("Tour", 5).unwrap();
        library.delete_setlist("Tour").unwrap();
    }
}

/// (O) A damaged `tetrad-setlist` (here a line that is not a `.tfg` file, a name without a
/// folder, a path outside the media, and a file of the wrong length) never takes the stock
/// presets of its setlist down: they list, load, save, swap and delete; the damaged file keeps
/// its bytes; Free Grid writes into the setlist are refused with the typed error until the file
/// is fixed.
#[test]
fn a_damaged_free_grid_slot_file_leaves_the_stock_presets_working() {
    let media = Media::new();
    let first = stock_save(&media, "Live", 0, "First");
    let second = stock_save(&media, "Live", 1, "Second");
    let owned = "Presets/Live/tetrad-setlist";
    let pad = media
        .library()
        .store_free_grid(DEFAULT_SETLIST, 0, "Pad", &document("Pad"), &sidecar("Pad"))
        .unwrap();
    for damaged in [
        b"/media/p4/Presets/Live/x.pb\n".repeat(SETLIST_SLOTS),
        b"Lead.tfg\n".repeat(SETLIST_SLOTS),
        b"/opt/Lead.tfg\n".repeat(SETLIST_SLOTS),
        b"only one line\n".to_vec(),
    ] {
        fs::write(media.0.join(owned), &damaged).unwrap();
        let mut library = media.library();
        let invalid = |error| matches!(error, Error::FreeGridSlotsInvalid(name) if name == "Live");
        let rows = library
            .merged_directory_slots("Live", &mut SidecarMemo::default())
            .unwrap();
        assert_eq!(rows[0].path.as_ref(), Some(&first));
        assert_eq!(rows[1].path.as_ref(), Some(&second));
        // A swap with a Free Grid preset is refused before any write.
        assert!(invalid(
            library
                .swap_between(DEFAULT_SETLIST, 0, "Live", 0)
                .unwrap_err()
        ));
        assert!(!media.exists(&format!("{MINE}/First.pb")));
        assert!(library.load(&first).is_ok());
        let _ = library
            .replace("Live", 0, "First", &document("First"), &sidecar("First"))
            .unwrap();
        library.swap_slots("Live", 0, 1).unwrap();
        library.swap_slots("Live", 0, 1).unwrap();
        let stored = library
            .store("Live", 2, "Third", &document("Third"), &sidecar("Third"))
            .unwrap();
        let _ = library.delete("Live", 2).unwrap();
        assert!(!media.exists(&stored.value));
        assert!(invalid(
            library
                .store_free_grid("Live", 3, "Grid", &document("Grid"), &sidecar("Grid"))
                .unwrap_err()
        ));
        assert!(invalid(library.repair_free_grid("Live").unwrap_err()));
        assert!(invalid(
            library.delete_setlist_with_presets("Live").unwrap_err()
        ));
        assert_eq!(
            media.bytes(owned),
            damaged,
            "the damaged file stays as it was"
        );
        assert!(
            !fs::read_dir(media.0.join("Presets/Live"))
                .unwrap()
                .any(|entry| {
                    entry
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .ends_with(".tfg")
                })
        );
    }
    // The rollback of a swap writes the done files back, also when the write-back of the
    // failed file (here the damaged one) fails.
    let library = media.library();
    let (before, empty) = (
        library.slot_files(DEFAULT_SETLIST).unwrap(),
        vec![None; SETLIST_SLOTS],
    );
    let write = |setlist, before, after| SlotWrite {
        setlist,
        kind: PresetKind::FreeGrid,
        before,
        after,
    };
    let done = [write(DEFAULT_SETLIST, &before.grid, &empty)];
    library
        .write_slot_file(DEFAULT_SETLIST, PresetKind::FreeGrid, &empty)
        .unwrap();
    let new = [(&first, Path::new("")), (&second, Path::new(""))];
    let failed = write("Live", &empty, &before.grid);
    let error = library.undo_swap(&done, &failed, Error::SlotEmpty(0), new, [&pad, &pad]);
    assert!(matches!(error, Error::SwapIncomplete { .. }));
    assert_eq!(
        library.slot_files(DEFAULT_SETLIST).unwrap().grid,
        before.grid
    );
}

/// (O) A damaged Free Grid sidecar costs its own row the roles only: the row shows its file
/// name (less one extension) and the stock rows stay. A setlist whose name ends in `.tfg` is a
/// stock folder: its stock presets go in favorites.
#[test]
fn a_damaged_sidecar_or_a_tfg_setlist_name_keeps_the_stock_presets() {
    let media = Media::new();
    let mut library = media.library();
    let folder = library.create_setlist("Tour.tfg").unwrap().path;
    let item = stock_save(&media, "Tour.tfg", 0, "Lead");
    library
        .store_free_grid("Tour.tfg", 1, "Pad.tfg", &document("Pad"), &sidecar("Pad"))
        .unwrap();
    fs::write(media.0.join("Presets/Tour.tfg/Pad.tfg.tfj"), "{").unwrap();
    let rows = library
        .merged_directory_slots("Tour.tfg", &mut SidecarMemo::default())
        .unwrap();
    assert_eq!([&*rows[0].name, &*rows[1].name], ["Lead", "Pad.tfg"]);
    library
        .push_item(
            ItemList::Favorites(Collection::Presets),
            &ItemRef { folder, item },
        )
        .unwrap();
}

/// (O) A plugin preset is a stock `.pb` file: a Free Grid source is refused before any write.
#[test]
fn a_free_grid_source_never_becomes_a_plugin_preset() {
    let media = Media::new();
    fs::create_dir_all(media.0.join("Plugins/Owned")).unwrap();
    let mut library = media.library();
    let refused = library.store_plugin_preset(
        "/media/p4/Plugins/Owned",
        None,
        &document("Grid"),
        &sidecar("Grid"),
        PresetKind::FreeGrid,
    );
    assert!(matches!(refused, Err(Error::FreeGridExport)));
    assert_eq!(
        fs::read_dir(media.0.join("Plugins/Owned")).unwrap().count(),
        0
    );
}
