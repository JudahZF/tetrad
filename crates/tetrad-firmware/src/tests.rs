use super::*;

/// The 4.1.0 profile holds the exact values of the constants it replaced
/// (`ZENUI_SHA256`, `LOADSHARC_SHA256`, tetrad-media `STOCK_ZENUI_*_OFFSET`, the loadsharc
/// `CoreMap::of` table, `FIRMWARE_VERSION`).
#[test]
fn v4_1_0_profile_keeps_the_old_pins() {
    let identity = Firmware::V4_1_0.identity();
    assert_eq!(
        identity.zenui_sha256,
        [
            0xc3, 0xc2, 0xd0, 0xa6, 0x45, 0x44, 0x39, 0x48, 0xbf, 0x4f, 0xfd, 0x7a, 0x9a, 0x22,
            0x22, 0x91, 0x1a, 0x54, 0x8a, 0x77, 0x3c, 0x8e, 0x09, 0xc2, 0x18, 0xaf, 0x1a, 0xee,
            0xd6, 0x5c, 0x09, 0xd7,
        ]
    );
    let hex: String = (identity.loadsharc_sha256.iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        hex,
        "d145d5e934439592c52b4e76570acc0e9216e03b857a8ad8325eee9d56f254bb"
    );
    let profile = Firmware::V4_1_0.profile().unwrap();
    assert_eq!(profile.firmware, Firmware::V4_1_0);
    assert_eq!(profile.version, "4.1.0");
    assert_eq!(profile.zenui.vas, ZenUiVas::Canonical);
    assert_eq!(
        profile.zenui.media,
        MediaOffsets {
            cipher_seed: 21_009_528,
            reverb_table: 0xa4_b9b8,
            default_ir: 0xf4_d780,
            petrucci_rooms: 0xa4_7c00,
            mono_reverb: 0xa4_ac00,
            stereo_reverb: 0xa4_af10,
        }
    );
    assert_eq!(
        profile.loadsharc,
        LoadsharcLayout {
            core1: BooterCore {
                config_va: 0x123c0,
                app_mailbox: 0x2008_3000,
            },
            core2: BooterCore {
                config_va: 0x15040,
                app_mailbox: 0x2008_2000,
            },
        }
    );
}

#[test]
fn identify_needs_the_zenui_and_loadsharc_of_one_build() {
    let v410 = Firmware::V4_1_0.identity();
    let v411 = Firmware::V4_1_1.identity();
    let v420 = Firmware::V4_2_0.identity();
    assert_eq!(
        Firmware::identify(&v410.zenui_sha256, &v410.loadsharc_sha256),
        Ok(Firmware::V4_1_0)
    );
    assert_eq!(
        Firmware::identify(&v411.zenui_sha256, &v411.loadsharc_sha256),
        Ok(Firmware::V4_1_1)
    );
    // 4.2.0 ships the 4.1.0 loadsharc: the ZenUI alone tells the two builds apart.
    assert_eq!(v420.loadsharc_sha256, v410.loadsharc_sha256);
    assert_eq!(
        Firmware::identify(&v420.zenui_sha256, &v420.loadsharc_sha256),
        Ok(Firmware::V4_2_0)
    );
    assert_eq!(
        Firmware::identify(&v410.zenui_sha256, &v411.loadsharc_sha256),
        Err(FirmwareError::LoadsharcMismatch(Firmware::V4_1_0))
    );
    assert_eq!(
        Firmware::identify(&v420.zenui_sha256, &v411.loadsharc_sha256),
        Err(FirmwareError::LoadsharcMismatch(Firmware::V4_2_0))
    );
    assert_eq!(
        Firmware::identify(&[0; 32], &v410.loadsharc_sha256),
        Err(FirmwareError::UnknownZenUi)
    );
}

/// A draft build has a profile exactly when no slot is open; the error names the open slots.
#[test]
fn a_draft_build_is_refused_while_a_slot_is_open() {
    for (firmware, draft) in [
        (Firmware::V4_1_1, v4_1_1::DRAFT),
        (Firmware::V4_2_0, v4_2_0::DRAFT),
    ] {
        let missing = draft.missing();
        match firmware.profile() {
            Ok(profile) => {
                assert!(missing.is_empty());
                assert!(matches!(profile.zenui.vas, ZenUiVas::Relocated(_)));
            }
            Err(error) => assert_eq!(error, FirmwareError::Incomplete { firmware, missing }),
        }
    }
}

/// (O) All three complete builds (4.1.0, 4.1.1 with per-model files, and 4.2.0 with core
/// packs) are runnable.
#[test]
fn complete_builds_are_runnable() {
    for firmware in Firmware::ALL {
        assert_eq!(firmware.runnable(), firmware.profile());
    }
    let profile = Firmware::V4_2_0.profile().unwrap();
    assert!(matches!(profile.models, ModelStore::CorePacks(_)));
}

/// The INSTALL version guard: an offered version is supported only as the version string of
/// a runnable build; anything else (a newer CorOS, the opaque `versionId`, nothing) is not.
#[test]
fn by_version_names_only_runnable_builds() {
    assert_eq!(Firmware::by_version("4.1.0"), Some(Firmware::V4_1_0));
    assert_eq!(
        Firmware::by_version(" 4.1.1\n"),
        Firmware::V4_1_1.profile().ok().map(|_| Firmware::V4_1_1)
    );
    assert_eq!(Firmware::by_version("4.2.0"), Some(Firmware::V4_2_0));
    for other in [
        "4.1.2",
        "4.2.1",
        "4.3.0",
        "4.1",
        "CorOS 4.1.1",
        "G_mwOjzYsxyL2iV8N5l6r1z7yQdN5gvV",
        "",
    ] {
        assert_eq!(Firmware::by_version(other), None, "{other}");
    }
}

/// Catches data-entry errors in a relocation table: unsorted or overlapping entries, or a
/// range past the 32-bit address space.
#[test]
fn relocation_tables_are_sorted_and_disjoint() {
    for table in [v4_1_1::DRAFT, v4_2_0::DRAFT].map(|draft| draft.zenui_vas.unwrap_or_default()) {
        for entry in table {
            assert!(entry.len > 0, "{entry:x?}");
            assert!(entry.from.checked_add(entry.len).is_some(), "{entry:x?}");
            assert!(entry.to.checked_add(entry.len).is_some(), "{entry:x?}");
        }
        for pair in table.windows(2) {
            assert!(pair[0].from + pair[0].len <= pair[1].from, "{pair:x?}");
        }
    }
}

#[test]
fn relocate_maps_whole_ranges_only() {
    assert_eq!(
        ZenUiVas::Canonical.relocate(0x0141_1478, 57),
        Some(0x0141_1478)
    );
    let table = &[
        Relocation {
            from: 0x1000,
            len: 0x100,
            to: 0x2000,
        },
        Relocation {
            from: 0x1100,
            len: 0x10,
            to: 0x0800,
        },
    ];
    let vas = ZenUiVas::Relocated(table);
    assert_eq!(vas.relocate(0x1000, 0x100), Some(0x2000));
    assert_eq!(vas.relocate(0x1080, 0x10), Some(0x2080));
    assert_eq!(vas.relocate(0x1104, 4), Some(0x0804));
    // Across the end of an entry, below the first one, past the last one.
    assert_eq!(vas.relocate(0x10f0, 0x20), None);
    assert_eq!(vas.relocate(0x0fff, 1), None);
    assert_eq!(vas.relocate(0x1110, 1), None);
}

/// A range across adjacent entries reads in pieces; a gap, a range past the last entry or one
/// below the first has none.
#[test]
fn pieces_cross_adjacent_entries_only() {
    let piece = |from, len, to| Relocation { from, len, to };
    assert_eq!(
        ZenUiVas::Canonical.pieces(0x0141_1478, 57),
        Some(vec![piece(0x0141_1478, 57, 0x0141_1478)])
    );
    const TABLE: &[Relocation] = &[
        Relocation {
            from: 0x1000,
            len: 0x100,
            to: 0x2000,
        },
        Relocation {
            from: 0x1100,
            len: 0x10,
            to: 0x0800,
        },
        Relocation {
            from: 0x1200,
            len: 0x10,
            to: 0x0900,
        },
    ];
    let vas = ZenUiVas::Relocated(TABLE);
    assert_eq!(
        vas.pieces(0x1080, 0x10),
        Some(vec![piece(0x1080, 0x10, 0x2080)])
    );
    assert_eq!(
        vas.pieces(0x10f0, 0x18),
        Some(vec![piece(0x10f0, 0x10, 0x20f0), piece(0x1100, 8, 0x0800)])
    );
    assert_eq!(vas.relocate(0x10f0, 0x18), None);
    // Across the gap 0x1110..0x1200, below the first entry, past the last one, past u32.
    assert_eq!(vas.pieces(0x1108, 0x100), None);
    assert_eq!(vas.pieces(0x0ff0, 0x20), None);
    assert_eq!(vas.pieces(0x1208, 0x10), None);
    assert_eq!(vas.pieces(0x1208, u32::MAX), None);
    assert_eq!(ZenUiVas::Canonical.pieces(u32::MAX, 1), None);
    let overflow = ZenUiVas::Relocated(&[Relocation {
        from: 0,
        len: 8,
        to: u32::MAX - 3,
    }]);
    assert_eq!(overflow.pieces(0, 8), None);
}

/// The RE results of each 4.1.1 read site (`data/v4_1_1_sites.tsv`): `(4.1.0 VA, len,
/// 4.1.1 VA)`.
fn v4_1_1_sites() -> impl Iterator<Item = (u32, u32, u32)> {
    let hex = |field: &str| u32::from_str_radix(field.trim_start_matches("0x"), 16).unwrap();
    include_str!("../data/v4_1_1_sites.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(move |line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert!(matches!(fields[3], "C" | "I"), "{line}");
            (hex(fields[0]), hex(fields[1]), hex(fields[2]))
        })
}

/// Every site the RE found maps to its 4.1.1 VA, and that VA also fits the section deltas
/// of the drivers note (`.rodata` +0xf2f8 from 0x00a3_edc0, `.data` +0xf8d0 from
/// 0x0153_5b00): two independent forms of the same data.
#[test]
fn v4_1_1_sites_match_the_re_map() {
    let vas = Firmware::V4_1_1.profile().unwrap().zenui.vas;
    let mut count = 0;
    for (va, len, expected) in v4_1_1_sites() {
        assert_eq!(vas.relocate(va, len), Some(expected), "{va:#x}");
        let delta = if va >= 0x0153_5b00 { 0xf8d0 } else { 0xf2f8 };
        assert!(va >= 0x00a3_edc0 && expected == va + delta, "{va:#x}");
        count += 1;
    }
    assert_eq!(count, 703);
}

/// The RE results of each 4.2.0 read site (`data/v4_2_0_sites.tsv`): `(4.1.0 VA, len,
/// pieces as (4.2.0 VA, len))`.
fn v4_2_0_sites() -> impl Iterator<Item = (u32, u32, Vec<(u32, u32)>)> {
    let hex = |field: &str| u32::from_str_radix(field.trim_start_matches("0x"), 16).unwrap();
    include_str!("../data/v4_2_0_sites.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(move |line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert!(matches!(fields[4], "C" | "I"), "{line}");
            let pieces = (fields[2].split('+').map(hex))
                .zip(fields[3].split('+').map(hex))
                .collect();
            (hex(fields[0]), hex(fields[1]), pieces)
        })
}

/// Every site the RE found reads in exactly its RE pieces, and the pieces cover the site.
#[test]
fn v4_2_0_sites_match_the_re_map() {
    let vas = Firmware::V4_2_0.profile().unwrap().zenui.vas;
    let mut count = 0;
    for (va, len, expected) in v4_2_0_sites() {
        let pieces = vas.pieces(va, len).unwrap_or_else(|| panic!("{va:#x}"));
        let found: Vec<(u32, u32)> = pieces.iter().map(|piece| (piece.to, piece.len)).collect();
        assert_eq!(found, expected, "{va:#x}");
        assert_eq!(
            found.iter().map(|&(_, len)| len).sum::<u32>(),
            len,
            "{va:#x}"
        );
        count += 1;
    }
    assert_eq!(count, 701);
}

/// The media file offsets and the site VAs name the same tables: in each complete build an
/// offset is its relocated 4.1.0 table VA − the VA of the first `PT_LOAD` segment (file
/// offset 0).
#[test]
fn media_offsets_agree_with_the_zenui_vas() {
    let first_load_va = |firmware| match firmware {
        Firmware::V4_1_0 | Firmware::V4_1_1 => 0x8000,
        Firmware::V4_2_0 => 0,
    };
    let site = |media: MediaOffsets| {
        [
            (media.cipher_seed, 57),
            (media.reverb_table, 0x1c0),
            (media.default_ir, 0x1000),
            (media.petrucci_rooms, 0x3000),
            (media.mono_reverb, 0x1c0),
            (media.stereo_reverb, 0x1c0),
        ]
    };
    let sites = site(Firmware::V4_1_0.profile().unwrap().zenui.media);
    for firmware in Firmware::ALL {
        let Ok(profile) = firmware.profile() else {
            continue;
        };
        for ((offset, len), (own, _)) in sites.into_iter().zip(site(profile.zenui.media)) {
            let va = profile.zenui.vas.relocate(offset as u32 + 0x8000, len);
            let own = own as u32 + first_load_va(firmware);
            assert_eq!(va, Some(own), "{firmware} {offset:#x}");
        }
    }
}

/// 4.1.x uses canonical wire opcodes; 4.2.0 maps all 79 active canonical opcodes injectively
/// into `0x01..=0x5b`, leaving the 13 unused/sentinel slots and out-of-range bytes unmapped.
#[test]
fn dsp_opcodes_are_canonical_on_4_1_and_bijective_on_4_2() {
    for firmware in [Firmware::V4_1_0, Firmware::V4_1_1] {
        let opcodes = firmware.profile().unwrap().dsp_opcodes;
        assert_eq!(opcodes, DspOpcodes::Canonical);
        for byte in 0..=u8::MAX {
            assert_eq!(opcodes.wire_opcode(byte), Some(byte));
        }
    }

    let opcodes = Firmware::V4_2_0.profile().unwrap().dsp_opcodes;
    let DspOpcodes::Table(table) = opcodes else {
        panic!("expected 4.2.0 opcode table");
    };
    let mut seen = [false; DSP_OPCODE_COUNT];
    let mut mapped = 0;
    for (canonical, entry) in table.iter().copied().enumerate() {
        assert_eq!(opcodes.wire_opcode(canonical as u8), entry);
        if let Some(wire) = entry {
            assert!(
                usize::from(wire) < DSP_OPCODE_COUNT,
                "wire {wire:#x} out of range for canonical {canonical:#x}"
            );
            assert!(
                !seen[usize::from(wire)],
                "duplicate 4.2.0 wire opcode {wire:#x} for canonical {canonical:#x}"
            );
            seen[usize::from(wire)] = true;
            mapped += 1;
        }
    }
    assert_eq!(mapped, 79);
    for out_of_range in DSP_OPCODE_COUNT as u8..=u8::MAX {
        assert_eq!(opcodes.wire_opcode(out_of_range), None);
    }

    // Spot-check boot, model, control, and USB HID opcodes.
    for (canonical, wire) in [
        (0x02, 0x2b), // ParameterChange
        (0x07, 0x4a), // LoadModel
        (0x0b, 0x0f), // ReceiveData
        (0x0e, 0x40), // MeterRequest
        (0x12, 0x47), // SlaveBootBufferMemAddrRequest
        (0x13, 0x3c), // SlaveBootRequest
        (0x14, 0x2a), // SlaveBootFinishedRequest
        (0x17, 0x17), // ReceiveDataEnd
        (0x1c, 0x27), // BulkStartModel
        (0x20, 0x31), // MasterMute
        (0x27, 0x50), // UsbHidTxToHost
        (0x30, 0x13), // SetInputGateEnabled
        (0x4c, 0x28), // DynamicDelayCompensation
        (0x53, 0x4f), // CalGateLevel (PrepareSoc2)
        (0x54, 0x4d), // DdrTestA
        (0x55, 0x06), // DdrTestB
        (0x57, 0x36), // DataiMessage
        (0x5a, 0x22), // LibUsbConnect
    ] {
        assert_eq!(opcodes.wire_opcode(canonical), Some(wire), "{canonical:#x}");
    }
}
