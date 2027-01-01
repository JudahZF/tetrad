//! CorOS 4.2.0: a relinked build. The linker moved and reordered the driver tables, so the
//! map has one entry per table instead of a few spans, and a few sites span two or three
//! entries ([`crate::ZenUiVas::pieces`]).
//!
//! The per-site RE results are in `data/v4_2_0_sites.tsv`; a test checks each row against
//! [`ZENUI_VAS`]. Each entry holds the 4.1.1 bytes of its sites, in a 4.2.0 `.rodata`,
//! `.data.rel.ro` or `.data` range, at a delta that is a multiple of 4 (checked on the
//! files, 2026-12-19).

use crate::{
    DSP_OPCODE_COUNT, Draft, DspOpcodes, Identity, MediaOffsets, ModelStore, PackLayout, Relocation,
};

/// Hashes of `/opt/neuraldsp/ZenUI` and `/usr/bin/loadsharc_SC589` in the root file system of
/// the CorOS 4.2.0 update package.
pub(crate) const IDENTITY: Identity = Identity {
    zenui_sha256: crate::sha256("cabbb474d74aaba89adacf2fc4a88105de7ff547640654e610326d8db96386fb"),
    // C: the 4.2.0 loadsharc is the 4.1.0 file (same SHA-256).
    loadsharc_sha256: crate::v4_1_0::IDENTITY.loadsharc_sha256,
};

/// The 4.2.0 VAs of the site VAs, one entry per run of sites with one delta. Adjacent
/// entries with one delta are merged only where the bytes between them are also equal. A VA
/// outside every entry has no 4.2.0 VA. Comments name the first site of each entry and how
/// many more it holds.
#[rustfmt::skip]
pub(crate) const ZENUI_VAS: &[Relocation] = &[
    Relocation { from: 0x00a4_fc00, len: 0x3000, to: 0x0101_6768 }, // PETRUCCI_ROOMS
    Relocation { from: 0x00a5_2c00, len: 0x1c0, to: 0x0082_5f98 }, // buffers() +2
    Relocation { from: 0x00a5_2dc0, len: 0xc, to: 0x0101_60f8 }, // ROOM_SIZES
    Relocation { from: 0x00a5_2dd0, len: 0xc, to: 0x0101_60e0 }, // ROOM_SIZES
    Relocation { from: 0x00a5_2de0, len: 0xc, to: 0x0101_60ec }, // ROOM_SIZES
    Relocation { from: 0x00a5_2f10, len: 0x1c0, to: 0x0101_61d0 }, // STEREO_TABLE
    Relocation { from: 0x00a5_3900, len: 0xc, to: 0x0082_5e20 }, // IR_LOADER_SIZES
    Relocation { from: 0x00a5_39b8, len: 0x1c0, to: 0x0082_5f98 }, // IR_LOADER_TABLE
    Relocation { from: 0x00a5_3e18, len: 0x300, to: 0x008f_c940 }, // BUFFER1 +1
    Relocation { from: 0x00a5_4118, len: 0x180, to: 0x008f_d480 }, // BUFFER1
    Relocation { from: 0x00a5_4298, len: 0x180, to: 0x008f_d300 }, // BUFFER1
    Relocation { from: 0x00a5_4418, len: 0xc0, to: 0x008f_d240 }, // PAIR_8008
    Relocation { from: 0x00a5_44d8, len: 0x180, to: 0x008f_cdc0 }, // BUFFER1
    Relocation { from: 0x00a5_4658, len: 0x180, to: 0x008f_d0c0 }, // BUFFER1
    Relocation { from: 0x00a5_47d8, len: 0x180, to: 0x008f_cf40 }, // BUFFER1
    Relocation { from: 0x00a5_4958, len: 0x180, to: 0x008f_cc40 }, // BUFFER1
    Relocation { from: 0x00a5_4ad8, len: 0x500, to: 0x008f_d600 }, // SHARED +1
    Relocation { from: 0x00a5_5358, len: 0x34, to: 0x0096_b0a8 }, // INSERT_PATHS
    Relocation { from: 0x00a5_5390, len: 0x34, to: 0x0096_b0dc }, // INSERT_PATHS
    Relocation { from: 0x00a5_53c8, len: 0x28, to: 0x0082_71b0 }, // QUANTIZE
    Relocation { from: 0x00a5_53f0, len: 0x10, to: 0x0096_b110 }, // PRE_ROLL
    Relocation { from: 0x00a5_55b8, len: 0x940, to: 0x0082_b4d0 }, // table()[Self::Odr1,false]
    Relocation { from: 0x00a5_5ef8, len: 0x3e44, to: 0x0083_0a20 }, // table()[Self::Odr1,false]
    Relocation { from: 0x00a5_9d3c, len: 0x940, to: 0x0082_be10 }, // table()[Self::Odr1,true]
    Relocation { from: 0x00a5_a67c, len: 0x3e44, to: 0x0082_cbd8 }, // table()[Self::Odr1,true]
    Relocation { from: 0x00a5_e588, len: 0xa6a4, to: 0x00ff_2f38 }, // constructor_table()[DriverKind::Mishaphyre,1189]
    Relocation { from: 0x00a6_8c2c, len: 0x2300, to: 0x00ff_0c38 }, // constructor_table()[DriverKind::Mishaphyre,1189]
    Relocation { from: 0x00a6_aff8, len: 0x2f8, to: 0x0096_9330 }, // LASER_PRESETS
    Relocation { from: 0x00a6_b480, len: 0x198c, to: 0x0101_bf80 }, // table()[Self::Katana,false] +3
    Relocation { from: 0x00a6_ced8, len: 0x5ea4, to: 0x00ff_d5e0 }, // constructor_table()[DriverKind::BognaUber,1131]
    Relocation { from: 0x00a7_2d7c, len: 0x12c0, to: 0x00fe_d768 }, // constructor_table()[DriverKind::BognaUber,1131] +1
    Relocation { from: 0x00a7_403c, len: 0xdb44, to: 0x0100_3488 }, // constructor_table()[DriverKind::BognaUber,1130]
    Relocation { from: 0x00a8_1b80, len: 0xa40, to: 0x00fe_cd28 }, // constructor_table()[DriverKind::BognaUber,1130]
    Relocation { from: 0x00a8_27d8, len: 0x900, to: 0x0097_2bc0 }, // CHANNELS
    Relocation { from: 0x00a8_30d8, len: 0x5ea4, to: 0x00a2_7d18 }, // CHANNELS
    Relocation { from: 0x00a8_8f7c, len: 0x900, to: 0x0097_34c0 }, // CHANNELS
    Relocation { from: 0x00a8_987c, len: 0x5ea4, to: 0x00a2_1e70 }, // CHANNELS
    Relocation { from: 0x00a8_f720, len: 0x900, to: 0x0097_07c0 }, // CHANNELS
    Relocation { from: 0x00a9_0020, len: 0x5ea4, to: 0x00a4_5660 }, // CHANNELS
    Relocation { from: 0x00a9_5ec4, len: 0x900, to: 0x0096_fec0 }, // CHANNELS
    Relocation { from: 0x00a9_67c4, len: 0x5ea4, to: 0x00a4_b508 }, // CHANNELS
    Relocation { from: 0x00a9_c668, len: 0x900, to: 0x0097_19c0 }, // CHANNELS
    Relocation { from: 0x00a9_cf68, len: 0x5ea4, to: 0x00a3_9910 }, // CHANNELS
    Relocation { from: 0x00aa_2e0c, len: 0x900, to: 0x0096_f5c0 }, // CHANNELS
    Relocation { from: 0x00aa_370c, len: 0x5ea4, to: 0x00a3_f7b8 }, // CHANNELS
    Relocation { from: 0x00aa_95b0, len: 0x900, to: 0x0097_10c0 }, // CHANNELS
    Relocation { from: 0x00aa_9eb0, len: 0x5ea4, to: 0x00a2_dbc0 }, // CHANNELS
    Relocation { from: 0x00aa_fd54, len: 0x900, to: 0x0097_22c0 }, // CHANNELS
    Relocation { from: 0x00ab_0654, len: 0x5ea4, to: 0x00a3_3a68 }, // CHANNELS
    Relocation { from: 0x00ab_64f8, len: 0x940, to: 0x0097_3dc0 }, // CHANNELS
    Relocation { from: 0x00ab_6f00, len: 0xdb44, to: 0x011f_57b8 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1132]
    Relocation { from: 0x00ac_4a44, len: 0xa40, to: 0x011c_9c90 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1132]
    Relocation { from: 0x00ac_5484, len: 0xdb44, to: 0x011e_7c70 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1133]
    Relocation { from: 0x00ad_2fc8, len: 0xa40, to: 0x011c_a6d0 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1133]
    Relocation { from: 0x00ad_3a08, len: 0xdb44, to: 0x011d_a128 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1134]
    Relocation { from: 0x00ae_154c, len: 0xa40, to: 0x011c_b110 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1134]
    Relocation { from: 0x00ae_1f8c, len: 0xdb44, to: 0x011c_c5e0 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1135]
    Relocation { from: 0x00ae_fad0, len: 0xa40, to: 0x011c_bb50 }, // constructor_table()[DriverKind::FenderHighPowerTweedTwin,1135]
    Relocation { from: 0x00af_0850, len: 0x18, to: 0x0097_4700 }, // DELUXE_NORMAL[0].words[0] +5
    Relocation { from: 0x00af_0890, len: 0x71c4, to: 0x0098_4590 }, // DELUXE_NORMAL[0].buffers[1]
    Relocation { from: 0x00af_7a54, len: 0xee84, to: 0x009b_e9c0 }, // DELUXE_NORMAL[0].buffers[1]
    Relocation { from: 0x00b0_68d8, len: 0x71c4, to: 0x0097_d3c8 }, // DELUXE_NORMAL[1].buffers[1]
    Relocation { from: 0x00b0_da9c, len: 0xee84, to: 0x009a_fb38 }, // DELUXE_NORMAL[1].buffers[1]
    Relocation { from: 0x00b1_c920, len: 0x71c4, to: 0x0097_6200 }, // DELUXE_NORMAL[2].buffers[1]
    Relocation { from: 0x00b2_3ae4, len: 0xee84, to: 0x009a_0cb0 }, // DELUXE_NORMAL[2].buffers[1]
    Relocation { from: 0x00b3_2968, len: 0x2300, to: 0x009f_e9e0 }, // DELUXE_NORMAL[0].buffers[2]
    Relocation { from: 0x00b3_4c68, len: 0x2200, to: 0x00a0_b9e0 }, // DELUXE_NORMAL[0].buffers[2]
    Relocation { from: 0x00b3_6e68, len: 0x2300, to: 0x009f_c6e0 }, // DELUXE_NORMAL[1].buffers[2]
    Relocation { from: 0x00b3_9168, len: 0x2200, to: 0x00a0_97e0 }, // DELUXE_NORMAL[1].buffers[2]
    Relocation { from: 0x00b3_b368, len: 0x2300, to: 0x009f_a3e0 }, // DELUXE_NORMAL[2].buffers[2]
    Relocation { from: 0x00b3_d668, len: 0x2200, to: 0x00a0_75e0 }, // DELUXE_NORMAL[2].buffers[2]
    Relocation { from: 0x00b3_f868, len: 0x200, to: 0x00a1_45e0 }, // DELUXE_NORMAL[0].buffers[3]
    Relocation { from: 0x00b3_fa68, len: 0x200, to: 0x00a1_51e0 }, // DELUXE_NORMAL[0].buffers[3]
    Relocation { from: 0x00b3_fc68, len: 0x200, to: 0x00a1_43e0 }, // DELUXE_NORMAL[1].buffers[3]
    Relocation { from: 0x00b3_fe68, len: 0x200, to: 0x00a1_4fe0 }, // DELUXE_NORMAL[1].buffers[3]
    Relocation { from: 0x00b4_0068, len: 0x200, to: 0x00a1_41e0 }, // DELUXE_NORMAL[2].buffers[3]
    Relocation { from: 0x00b4_0268, len: 0x200, to: 0x00a1_4de0 }, // DELUXE_NORMAL[2].buffers[3]
    Relocation { from: 0x00b4_0468, len: 0x78, to: 0x0097_6020 }, // DELUXE_NORMAL[0].buffers[0]
    Relocation { from: 0x00b4_04e0, len: 0xf0, to: 0x0097_5f30 }, // DELUXE_NORMAL[1].buffers[0] +1
    Relocation { from: 0x00b4_05d0, len: 0x71c4, to: 0x0099_9ae8 }, // DELUXE_VIBRATO[0].buffers[1]
    Relocation { from: 0x00b4_7794, len: 0xee84, to: 0x009e_b558 }, // DELUXE_VIBRATO[0].buffers[1]
    Relocation { from: 0x00b5_6618, len: 0x71c4, to: 0x0099_2920 }, // DELUXE_VIBRATO[1].buffers[1]
    Relocation { from: 0x00b5_d7dc, len: 0xee84, to: 0x009d_c6d0 }, // DELUXE_VIBRATO[1].buffers[1]
    Relocation { from: 0x00b6_c660, len: 0x71c4, to: 0x0098_b758 }, // DELUXE_VIBRATO[2].buffers[1]
    Relocation { from: 0x00b7_3824, len: 0xee84, to: 0x009c_d848 }, // DELUXE_VIBRATO[2].buffers[1]
    Relocation { from: 0x00b8_26a8, len: 0x2300, to: 0x00a0_52e0 }, // DELUXE_VIBRATO[0].buffers[2]
    Relocation { from: 0x00b8_49a8, len: 0x2200, to: 0x00a1_1fe0 }, // DELUXE_VIBRATO[0].buffers[2]
    Relocation { from: 0x00b8_6ba8, len: 0x2300, to: 0x00a0_2fe0 }, // DELUXE_VIBRATO[1].buffers[2]
    Relocation { from: 0x00b8_8ea8, len: 0x2200, to: 0x00a0_fde0 }, // DELUXE_VIBRATO[1].buffers[2]
    Relocation { from: 0x00b8_b0a8, len: 0x2300, to: 0x00a0_0ce0 }, // DELUXE_VIBRATO[2].buffers[2]
    Relocation { from: 0x00b8_d3a8, len: 0x2200, to: 0x00a0_dbe0 }, // DELUXE_VIBRATO[2].buffers[2]
    Relocation { from: 0x00b8_f5a8, len: 0x200, to: 0x00a1_4be0 }, // DELUXE_VIBRATO[0].buffers[3]
    Relocation { from: 0x00b8_f7a8, len: 0x200, to: 0x00a1_57e0 }, // DELUXE_VIBRATO[0].buffers[3]
    Relocation { from: 0x00b8_f9a8, len: 0x200, to: 0x00a1_49e0 }, // DELUXE_VIBRATO[1].buffers[3]
    Relocation { from: 0x00b8_fba8, len: 0x200, to: 0x00a1_55e0 }, // DELUXE_VIBRATO[1].buffers[3]
    Relocation { from: 0x00b8_fda8, len: 0x200, to: 0x00a1_47e0 }, // DELUXE_VIBRATO[2].buffers[3]
    Relocation { from: 0x00b8_ffa8, len: 0x200, to: 0x00a1_53e0 }, // DELUXE_VIBRATO[2].buffers[3]
    Relocation { from: 0x00b9_01a8, len: 0x78, to: 0x0097_6188 }, // DELUXE_VIBRATO[0].buffers[0]
    Relocation { from: 0x00b9_0220, len: 0x78, to: 0x0097_6110 }, // DELUXE_VIBRATO[1].buffers[0]
    Relocation { from: 0x00b9_0298, len: 0x78, to: 0x0097_6098 }, // DELUXE_VIBRATO[2].buffers[0]
    Relocation { from: 0x00b9_0410, len: 0x6e44, to: 0x0087_ce80 }, // HORIZON
    Relocation { from: 0x00b9_7254, len: 0x6e44, to: 0x0087_6038 }, // HORIZON
    Relocation { from: 0x00b9_e098, len: 0x2200, to: 0x0088_5ec8 }, // HORIZON
    Relocation { from: 0x00ba_0298, len: 0x2200, to: 0x0088_3cc8 }, // HORIZON
    Relocation { from: 0x00ba_2498, len: 0x100, to: 0x0088_81c8 }, // HORIZON
    Relocation { from: 0x00ba_2598, len: 0x100, to: 0x0088_80c8 }, // HORIZON
    Relocation { from: 0x00ba_2698, len: 0x78, to: 0x0087_5fc0 }, // HORIZON +1
    Relocation { from: 0x00ba_2800, len: 0x980, to: 0x00ba_63f8 }, // RABEA
    Relocation { from: 0x00ba_3180, len: 0x5ea4, to: 0x00b9_fc10 }, // RABEA
    Relocation { from: 0x00ba_9024, len: 0x940, to: 0x00ba_5ab8 }, // RABEA
    Relocation { from: 0x00ba_9964, len: 0x5ea4, to: 0x00b9_9d68 }, // RABEA
    Relocation { from: 0x00ba_f808, len: 0x3c, to: 0x00b9_9d28 }, // RABEA
    Relocation { from: 0x00ba_f844, len: 0x3c, to: 0x00b9_9cec }, // RABEA
    Relocation { from: 0x00ba_f920, len: 0x12c4, to: 0x0101_4e18 }, // INITIAL
    Relocation { from: 0x00bb_0be4, len: 0x2a0, to: 0x00fe_f3f8 }, // INITIAL
    Relocation { from: 0x00bb_0e84, len: 0x2844, to: 0x00fe_4c48 }, // RHYTHM
    Relocation { from: 0x00bb_36c8, len: 0x2844, to: 0x00fe_2400 }, // RHYTHM
    Relocation { from: 0x00bb_5f0c, len: 0x2844, to: 0x00fe_7490 }, // LEAD
    Relocation { from: 0x00bb_8750, len: 0x314, to: 0x00fe_1c90 }, // CHANNELS +2
    Relocation { from: 0x00bb_8b48, len: 0xe0, to: 0x011c_6e54 }, // buffers() +3
    Relocation { from: 0x00bb_8cdc, len: 0xdb44, to: 0x0126_0690 }, // buffers()
    Relocation { from: 0x00bc_6820, len: 0xdb44, to: 0x0125_2b48 }, // buffers()
    Relocation { from: 0x00bd_4364, len: 0xdb44, to: 0x0124_5000 }, // buffers()
    Relocation { from: 0x00be_1ea8, len: 0x5ea4, to: 0x0123_f158 }, // buffers()
    Relocation { from: 0x00be_7d4c, len: 0x0001_6b44, to: 0x0122_8610 }, // buffers()
    Relocation { from: 0x00bf_e890, len: 0x6e44, to: 0x0122_17c8 }, // buffers()
    Relocation { from: 0x00c0_56d8, len: 0x0001_6b44, to: 0x0120_ac80 }, // buffers()
    Relocation { from: 0x00c1_c21c, len: 0x2740, to: 0x011c_6f38 }, // buffers() +3
    Relocation { from: 0x00c1_e95c, len: 0x2480, to: 0x0120_8800 }, // buffers()
    Relocation { from: 0x00c2_0ddc, len: 0x2200, to: 0x0120_6600 }, // buffers()
    Relocation { from: 0x00c2_2fe0, len: 0x2300, to: 0x0120_4300 }, // buffers()
    Relocation { from: 0x00c2_52e0, len: 0x1c0, to: 0x011c_96c0 }, // buffers() +4
    Relocation { from: 0x00c2_54a0, len: 0x44, to: 0x011c_9678 }, // buffers() +2
    Relocation { from: 0x00c2_54e8, len: 0x400, to: 0x011c_9880 }, // buffers() +1
    Relocation { from: 0x00c2_58e8, len: 0x1000, to: 0x0120_3300 }, // buffers()
    Relocation { from: 0x00c2_68e8, len: 0x10, to: 0x011c_9c80 }, // buffers()
    Relocation { from: 0x00c2_69c0, len: 0xf00, to: 0x00ba_700c }, // ODS[0].buffers[0] +63
    Relocation { from: 0x00c2_78c0, len: 0x100, to: 0x00ba_7f10 }, // ODS[0].words[0] +63
    Relocation { from: 0x00c2_7f68, len: 0x0001_4d48, to: 0x00eb_f8e8 }, // ODS[0].buffers[1]
    Relocation { from: 0x00c3_ccb0, len: 0x4600, to: 0x00c3_5730 }, // ODS[0].buffers[2]
    Relocation { from: 0x00c4_12b0, len: 0x100, to: 0x00ba_cc30 }, // ODS[0].buffers[3]
    Relocation { from: 0x00c4_13b0, len: 0x100, to: 0x00ba_ac30 }, // ODS[0].buffers[3]
    Relocation { from: 0x00c4_14b0, len: 0x58, to: 0x00ba_8cd8 }, // ODS[0].buffers[3]
    Relocation { from: 0x00c4_1508, len: 0x0001_4d48, to: 0x00ea_aba0 }, // ODS[1].buffers[1]
    Relocation { from: 0x00c5_6250, len: 0x4600, to: 0x00c3_1130 }, // ODS[1].buffers[2]
    Relocation { from: 0x00c5_a850, len: 0x100, to: 0x00ba_cb30 }, // ODS[1].buffers[3]
    Relocation { from: 0x00c5_a950, len: 0x100, to: 0x00ba_ab30 }, // ODS[1].buffers[3]
    Relocation { from: 0x00c5_aa50, len: 0x58, to: 0x00ba_8c80 }, // ODS[1].buffers[3]
    Relocation { from: 0x00c5_aaa8, len: 0x0001_4d48, to: 0x00e9_5e58 }, // ODS[2].buffers[1]
    Relocation { from: 0x00c6_f7f0, len: 0x4600, to: 0x00c2_cb30 }, // ODS[2].buffers[2]
    Relocation { from: 0x00c7_3df0, len: 0x100, to: 0x00ba_ca30 }, // ODS[2].buffers[3]
    Relocation { from: 0x00c7_3ef0, len: 0x100, to: 0x00ba_aa30 }, // ODS[2].buffers[3]
    Relocation { from: 0x00c7_3ff0, len: 0x58, to: 0x00ba_8c28 }, // ODS[2].buffers[3]
    Relocation { from: 0x00c7_4048, len: 0x0001_4d48, to: 0x00e8_1110 }, // ODS[3].buffers[1]
    Relocation { from: 0x00c8_8d90, len: 0x4600, to: 0x00c2_8530 }, // ODS[3].buffers[2]
    Relocation { from: 0x00c8_d390, len: 0x100, to: 0x00ba_c930 }, // ODS[3].buffers[3]
    Relocation { from: 0x00c8_d490, len: 0x100, to: 0x00ba_a930 }, // ODS[3].buffers[3]
    Relocation { from: 0x00c8_d590, len: 0x58, to: 0x00ba_8bd0 }, // ODS[3].buffers[3]
    Relocation { from: 0x00c8_d5e8, len: 0x0001_4d48, to: 0x00e6_c3c8 }, // ODS[4].buffers[1]
    Relocation { from: 0x00ca_2330, len: 0x4600, to: 0x00c2_3f30 }, // ODS[4].buffers[2]
    Relocation { from: 0x00ca_6930, len: 0x100, to: 0x00ba_c830 }, // ODS[4].buffers[3]
    Relocation { from: 0x00ca_6a30, len: 0x100, to: 0x00ba_a830 }, // ODS[4].buffers[3]
    Relocation { from: 0x00ca_6b30, len: 0x58, to: 0x00ba_8b78 }, // ODS[4].buffers[3]
    Relocation { from: 0x00ca_6b88, len: 0x0001_4d48, to: 0x00e5_7680 }, // ODS[5].buffers[1]
    Relocation { from: 0x00cb_b8d0, len: 0x4600, to: 0x00c1_f930 }, // ODS[5].buffers[2]
    Relocation { from: 0x00cb_fed0, len: 0x100, to: 0x00ba_c730 }, // ODS[5].buffers[3]
    Relocation { from: 0x00cb_ffd0, len: 0x100, to: 0x00ba_a730 }, // ODS[5].buffers[3]
    Relocation { from: 0x00cc_00d0, len: 0x58, to: 0x00ba_8b20 }, // ODS[5].buffers[3]
    Relocation { from: 0x00cc_0128, len: 0x0001_4d48, to: 0x00e4_2938 }, // ODS[6].buffers[1]
    Relocation { from: 0x00cd_4e70, len: 0x4600, to: 0x00c1_b330 }, // ODS[6].buffers[2]
    Relocation { from: 0x00cd_9470, len: 0x100, to: 0x00ba_c630 }, // ODS[6].buffers[3]
    Relocation { from: 0x00cd_9570, len: 0x100, to: 0x00ba_a630 }, // ODS[6].buffers[3]
    Relocation { from: 0x00cd_9670, len: 0x58, to: 0x00ba_8ac8 }, // ODS[6].buffers[3]
    Relocation { from: 0x00cd_96c8, len: 0x0001_4d48, to: 0x00e2_dbf0 }, // ODS[7].buffers[1]
    Relocation { from: 0x00ce_e410, len: 0x4600, to: 0x00c1_6d30 }, // ODS[7].buffers[2]
    Relocation { from: 0x00cf_2a10, len: 0x100, to: 0x00ba_c530 }, // ODS[7].buffers[3]
    Relocation { from: 0x00cf_2b10, len: 0x100, to: 0x00ba_a530 }, // ODS[7].buffers[3]
    Relocation { from: 0x00cf_2c10, len: 0x58, to: 0x00ba_8a70 }, // ODS[7].buffers[3]
    Relocation { from: 0x00cf_2c68, len: 0x0001_4d48, to: 0x00e1_8ea8 }, // ODS[8].buffers[1]
    Relocation { from: 0x00d0_79b0, len: 0x4600, to: 0x00c1_2730 }, // ODS[8].buffers[2]
    Relocation { from: 0x00d0_bfb0, len: 0x100, to: 0x00ba_c430 }, // ODS[8].buffers[3]
    Relocation { from: 0x00d0_c0b0, len: 0x100, to: 0x00ba_a430 }, // ODS[8].buffers[3]
    Relocation { from: 0x00d0_c1b0, len: 0x58, to: 0x00ba_8a18 }, // ODS[8].buffers[3]
    Relocation { from: 0x00d0_c208, len: 0x0001_4d48, to: 0x00e0_4160 }, // ODS[9].buffers[1]
    Relocation { from: 0x00d2_0f50, len: 0x4600, to: 0x00c0_e130 }, // ODS[9].buffers[2]
    Relocation { from: 0x00d2_5550, len: 0x100, to: 0x00ba_c330 }, // ODS[9].buffers[3]
    Relocation { from: 0x00d2_5650, len: 0x100, to: 0x00ba_a330 }, // ODS[9].buffers[3]
    Relocation { from: 0x00d2_5750, len: 0x58, to: 0x00ba_89c0 }, // ODS[9].buffers[3]
    Relocation { from: 0x00d2_57a8, len: 0x0001_4d48, to: 0x00de_f418 }, // ODS[10].buffers[1]
    Relocation { from: 0x00d3_a4f0, len: 0x4600, to: 0x00c0_9b30 }, // ODS[10].buffers[2]
    Relocation { from: 0x00d3_eaf0, len: 0x100, to: 0x00ba_c230 }, // ODS[10].buffers[3]
    Relocation { from: 0x00d3_ebf0, len: 0x100, to: 0x00ba_a230 }, // ODS[10].buffers[3]
    Relocation { from: 0x00d3_ecf0, len: 0x58, to: 0x00ba_8968 }, // ODS[10].buffers[3]
    Relocation { from: 0x00d3_ed48, len: 0x0001_4d48, to: 0x00dd_a6d0 }, // ODS[11].buffers[1]
    Relocation { from: 0x00d5_3a90, len: 0x4600, to: 0x00c0_5530 }, // ODS[11].buffers[2]
    Relocation { from: 0x00d5_8090, len: 0x100, to: 0x00ba_c130 }, // ODS[11].buffers[3]
    Relocation { from: 0x00d5_8190, len: 0x100, to: 0x00ba_a130 }, // ODS[11].buffers[3]
    Relocation { from: 0x00d5_8290, len: 0x58, to: 0x00ba_8910 }, // ODS[11].buffers[3]
    Relocation { from: 0x00d5_82e8, len: 0x0001_4d48, to: 0x00dc_5988 }, // ODS[12].buffers[1]
    Relocation { from: 0x00d6_d030, len: 0x4600, to: 0x00c0_0f30 }, // ODS[12].buffers[2]
    Relocation { from: 0x00d7_1630, len: 0x100, to: 0x00ba_c030 }, // ODS[12].buffers[3]
    Relocation { from: 0x00d7_1730, len: 0x100, to: 0x00ba_a030 }, // ODS[12].buffers[3]
    Relocation { from: 0x00d7_1830, len: 0x58, to: 0x00ba_88b8 }, // ODS[12].buffers[3]
    Relocation { from: 0x00d7_1888, len: 0x0001_4d48, to: 0x00db_0c40 }, // ODS[13].buffers[1]
    Relocation { from: 0x00d8_65d0, len: 0x4600, to: 0x00bf_c930 }, // ODS[13].buffers[2]
    Relocation { from: 0x00d8_abd0, len: 0x100, to: 0x00ba_bf30 }, // ODS[13].buffers[3]
    Relocation { from: 0x00d8_acd0, len: 0x100, to: 0x00ba_9f30 }, // ODS[13].buffers[3]
    Relocation { from: 0x00d8_add0, len: 0x58, to: 0x00ba_8860 }, // ODS[13].buffers[3]
    Relocation { from: 0x00d8_ae28, len: 0x0001_4d48, to: 0x00d9_bef8 }, // ODS[14].buffers[1]
    Relocation { from: 0x00d9_fb70, len: 0x4600, to: 0x00bf_8330 }, // ODS[14].buffers[2]
    Relocation { from: 0x00da_4170, len: 0x100, to: 0x00ba_be30 }, // ODS[14].buffers[3]
    Relocation { from: 0x00da_4270, len: 0x100, to: 0x00ba_9e30 }, // ODS[14].buffers[3]
    Relocation { from: 0x00da_4370, len: 0x58, to: 0x00ba_8808 }, // ODS[14].buffers[3]
    Relocation { from: 0x00da_43c8, len: 0x0001_4d48, to: 0x00d8_71b0 }, // ODS[15].buffers[1]
    Relocation { from: 0x00db_9110, len: 0x4600, to: 0x00bf_3d30 }, // ODS[15].buffers[2]
    Relocation { from: 0x00db_d710, len: 0x100, to: 0x00ba_bd30 }, // ODS[15].buffers[3]
    Relocation { from: 0x00db_d810, len: 0x100, to: 0x00ba_9d30 }, // ODS[15].buffers[3]
    Relocation { from: 0x00db_d910, len: 0x58, to: 0x00ba_87b0 }, // ODS[15].buffers[3]
    Relocation { from: 0x00db_d968, len: 0x0001_4d48, to: 0x00d7_2468 }, // ODS[16].buffers[1]
    Relocation { from: 0x00dd_26b0, len: 0x4700, to: 0x00be_f630 }, // ODS[16].buffers[2]
    Relocation { from: 0x00dd_6db0, len: 0x100, to: 0x00ba_bc30 }, // ODS[16].buffers[3]
    Relocation { from: 0x00dd_6eb0, len: 0x100, to: 0x00ba_9c30 }, // ODS[16].buffers[3]
    Relocation { from: 0x00dd_6fb0, len: 0x58, to: 0x00ba_8758 }, // ODS[16].buffers[3]
    Relocation { from: 0x00dd_7008, len: 0x0001_4d48, to: 0x00d5_d720 }, // ODS[17].buffers[1]
    Relocation { from: 0x00de_bd50, len: 0x4700, to: 0x00be_af30 }, // ODS[17].buffers[2]
    Relocation { from: 0x00df_0450, len: 0x100, to: 0x00ba_bb30 }, // ODS[17].buffers[3]
    Relocation { from: 0x00df_0550, len: 0x100, to: 0x00ba_9b30 }, // ODS[17].buffers[3]
    Relocation { from: 0x00df_0650, len: 0x58, to: 0x00ba_8700 }, // ODS[17].buffers[3]
    Relocation { from: 0x00df_06a8, len: 0x0001_4d48, to: 0x00d4_89d8 }, // ODS[18].buffers[1]
    Relocation { from: 0x00e0_53f0, len: 0x4700, to: 0x00be_6830 }, // ODS[18].buffers[2]
    Relocation { from: 0x00e0_9af0, len: 0x100, to: 0x00ba_ba30 }, // ODS[18].buffers[3]
    Relocation { from: 0x00e0_9bf0, len: 0x100, to: 0x00ba_9a30 }, // ODS[18].buffers[3]
    Relocation { from: 0x00e0_9cf0, len: 0x58, to: 0x00ba_86a8 }, // ODS[18].buffers[3]
    Relocation { from: 0x00e0_9d48, len: 0x0001_4d48, to: 0x00d3_3c90 }, // ODS[19].buffers[1]
    Relocation { from: 0x00e1_ea90, len: 0x4700, to: 0x00be_2130 }, // ODS[19].buffers[2]
    Relocation { from: 0x00e2_3190, len: 0x100, to: 0x00ba_b930 }, // ODS[19].buffers[3]
    Relocation { from: 0x00e2_3290, len: 0x100, to: 0x00ba_9930 }, // ODS[19].buffers[3]
    Relocation { from: 0x00e2_3390, len: 0x58, to: 0x00ba_8650 }, // ODS[19].buffers[3]
    Relocation { from: 0x00e2_33e8, len: 0x0001_4d48, to: 0x00d1_ef48 }, // ODS[20].buffers[1]
    Relocation { from: 0x00e3_8130, len: 0x4700, to: 0x00bd_da30 }, // ODS[20].buffers[2]
    Relocation { from: 0x00e3_c830, len: 0x100, to: 0x00ba_b830 }, // ODS[20].buffers[3]
    Relocation { from: 0x00e3_c930, len: 0x100, to: 0x00ba_9830 }, // ODS[20].buffers[3]
    Relocation { from: 0x00e3_ca30, len: 0x58, to: 0x00ba_85f8 }, // ODS[20].buffers[3]
    Relocation { from: 0x00e3_ca88, len: 0x0001_4d48, to: 0x00d0_a200 }, // ODS[21].buffers[1]
    Relocation { from: 0x00e5_17d0, len: 0x4700, to: 0x00bd_9330 }, // ODS[21].buffers[2]
    Relocation { from: 0x00e5_5ed0, len: 0x100, to: 0x00ba_b730 }, // ODS[21].buffers[3]
    Relocation { from: 0x00e5_5fd0, len: 0x100, to: 0x00ba_9730 }, // ODS[21].buffers[3]
    Relocation { from: 0x00e5_60d0, len: 0x58, to: 0x00ba_85a0 }, // ODS[21].buffers[3]
    Relocation { from: 0x00e5_6128, len: 0x0001_4d48, to: 0x00cf_54b8 }, // ODS[22].buffers[1]
    Relocation { from: 0x00e6_ae70, len: 0x4700, to: 0x00bd_4c30 }, // ODS[22].buffers[2]
    Relocation { from: 0x00e6_f570, len: 0x100, to: 0x00ba_b630 }, // ODS[22].buffers[3]
    Relocation { from: 0x00e6_f670, len: 0x100, to: 0x00ba_9630 }, // ODS[22].buffers[3]
    Relocation { from: 0x00e6_f770, len: 0x58, to: 0x00ba_8548 }, // ODS[22].buffers[3]
    Relocation { from: 0x00e6_f7c8, len: 0x0001_4d48, to: 0x00ce_0770 }, // ODS[23].buffers[1]
    Relocation { from: 0x00e8_4510, len: 0x4700, to: 0x00bd_0530 }, // ODS[23].buffers[2]
    Relocation { from: 0x00e8_8c10, len: 0x100, to: 0x00ba_b530 }, // ODS[23].buffers[3]
    Relocation { from: 0x00e8_8d10, len: 0x100, to: 0x00ba_9530 }, // ODS[23].buffers[3]
    Relocation { from: 0x00e8_8e10, len: 0x58, to: 0x00ba_84f0 }, // ODS[23].buffers[3]
    Relocation { from: 0x00e8_8e68, len: 0x0001_4d48, to: 0x00cc_ba28 }, // ODS[24].buffers[1]
    Relocation { from: 0x00e9_dbb0, len: 0x4700, to: 0x00bc_be30 }, // ODS[24].buffers[2]
    Relocation { from: 0x00ea_22b0, len: 0x100, to: 0x00ba_b430 }, // ODS[24].buffers[3]
    Relocation { from: 0x00ea_23b0, len: 0x100, to: 0x00ba_9430 }, // ODS[24].buffers[3]
    Relocation { from: 0x00ea_24b0, len: 0x58, to: 0x00ba_8498 }, // ODS[24].buffers[3]
    Relocation { from: 0x00ea_2508, len: 0x0001_4d48, to: 0x00cb_6ce0 }, // ODS[25].buffers[1]
    Relocation { from: 0x00eb_7250, len: 0x4700, to: 0x00bc_7730 }, // ODS[25].buffers[2]
    Relocation { from: 0x00eb_b950, len: 0x100, to: 0x00ba_b330 }, // ODS[25].buffers[3]
    Relocation { from: 0x00eb_ba50, len: 0x100, to: 0x00ba_9330 }, // ODS[25].buffers[3]
    Relocation { from: 0x00eb_bb50, len: 0x58, to: 0x00ba_8440 }, // ODS[25].buffers[3]
    Relocation { from: 0x00eb_bba8, len: 0x0001_4d48, to: 0x00ca_1f98 }, // ODS[26].buffers[1]
    Relocation { from: 0x00ed_08f0, len: 0x4700, to: 0x00bc_3030 }, // ODS[26].buffers[2]
    Relocation { from: 0x00ed_4ff0, len: 0x100, to: 0x00ba_b230 }, // ODS[26].buffers[3]
    Relocation { from: 0x00ed_50f0, len: 0x100, to: 0x00ba_9230 }, // ODS[26].buffers[3]
    Relocation { from: 0x00ed_51f0, len: 0x58, to: 0x00ba_83e8 }, // ODS[26].buffers[3]
    Relocation { from: 0x00ed_5248, len: 0x0001_4d48, to: 0x00c8_d250 }, // ODS[27].buffers[1]
    Relocation { from: 0x00ee_9f90, len: 0x4700, to: 0x00bb_e930 }, // ODS[27].buffers[2]
    Relocation { from: 0x00ee_e690, len: 0x100, to: 0x00ba_b130 }, // ODS[27].buffers[3]
    Relocation { from: 0x00ee_e790, len: 0x100, to: 0x00ba_9130 }, // ODS[27].buffers[3]
    Relocation { from: 0x00ee_e890, len: 0x58, to: 0x00ba_8390 }, // ODS[27].buffers[3]
    Relocation { from: 0x00ee_e8e8, len: 0x0001_4d48, to: 0x00c7_8508 }, // ODS[28].buffers[1]
    Relocation { from: 0x00f0_3630, len: 0x4700, to: 0x00bb_a230 }, // ODS[28].buffers[2]
    Relocation { from: 0x00f0_7d30, len: 0x100, to: 0x00ba_b030 }, // ODS[28].buffers[3]
    Relocation { from: 0x00f0_7e30, len: 0x100, to: 0x00ba_9030 }, // ODS[28].buffers[3]
    Relocation { from: 0x00f0_7f30, len: 0x58, to: 0x00ba_8338 }, // ODS[28].buffers[3]
    Relocation { from: 0x00f0_7f88, len: 0x0001_4d48, to: 0x00c6_37c0 }, // ODS[29].buffers[1]
    Relocation { from: 0x00f1_ccd0, len: 0x4700, to: 0x00bb_5b30 }, // ODS[29].buffers[2]
    Relocation { from: 0x00f2_13d0, len: 0x100, to: 0x00ba_af30 }, // ODS[29].buffers[3]
    Relocation { from: 0x00f2_14d0, len: 0x100, to: 0x00ba_8f30 }, // ODS[29].buffers[3]
    Relocation { from: 0x00f2_15d0, len: 0x58, to: 0x00ba_82e0 }, // ODS[29].buffers[3]
    Relocation { from: 0x00f2_1628, len: 0x0001_4d48, to: 0x00c4_ea78 }, // ODS[30].buffers[1]
    Relocation { from: 0x00f3_6370, len: 0x4700, to: 0x00bb_1430 }, // ODS[30].buffers[2]
    Relocation { from: 0x00f3_aa70, len: 0x100, to: 0x00ba_ae30 }, // ODS[30].buffers[3]
    Relocation { from: 0x00f3_ab70, len: 0x100, to: 0x00ba_8e30 }, // ODS[30].buffers[3]
    Relocation { from: 0x00f3_ac70, len: 0x58, to: 0x00ba_8288 }, // ODS[30].buffers[3]
    Relocation { from: 0x00f3_acc8, len: 0x0001_4d48, to: 0x00c3_9d30 }, // ODS[31].buffers[1]
    Relocation { from: 0x00f4_fa10, len: 0x4700, to: 0x00ba_cd30 }, // ODS[31].buffers[2]
    Relocation { from: 0x00f5_4110, len: 0x100, to: 0x00ba_ad30 }, // ODS[31].buffers[3]
    Relocation { from: 0x00f5_4210, len: 0x100, to: 0x00ba_8d30 }, // ODS[31].buffers[3]
    Relocation { from: 0x00f5_4310, len: 0x58, to: 0x00ba_8230 }, // ODS[31].buffers[3]
    Relocation { from: 0x00f5_4718, len: 0xb98, to: 0x00fe_f6a8 }, // constructor_table()[DriverKind::Ts808Unified,30] +6
    Relocation { from: 0x00f5_5780, len: 0x1000, to: 0x00ed_69f8 }, // DEFAULT_IR
    Relocation { from: 0x00f5_6950, len: 0x3c, to: 0x0096_c5e8 }, // SMOOTHING_RANGES
    Relocation { from: 0x00f5_6b88, len: 0x54, to: 0x0096_e6a0 }, // MXR_NOTES
    Relocation { from: 0x00f5_6bdc, len: 0x58, to: 0x0096_e6f0 }, // MXR_NOTES
    Relocation { from: 0x00f5_6db8, len: 0x54, to: 0x0096_e6a0 }, // THOR_NOTES
    Relocation { from: 0x00f5_6e0c, len: 0x58, to: 0x0096_e6f0 }, // THOR_NOTES
    Relocation { from: 0x00f5_6ff8, len: 0x54, to: 0x0096_e6a0 }, // NOTE_LENGTHS
    Relocation { from: 0x00f5_7050, len: 0x54, to: 0x0096_e6f4 }, // NOTE_DOTS
    Relocation { from: 0x00f5_7330, len: 0x1a0, to: 0x008f_9550 }, // CHORDS
    Relocation { from: 0x00f5_7840, len: 0x138, to: 0x00fe_cbec }, // constructor_table()[DriverKind::Plates,8012] +2
    Relocation { from: 0x00f5_7a40, len: 0xa8, to: 0x00fe_ea28 }, // constructor_table()[DriverKind::DunlopCryBabyLoad,9014]
    Relocation { from: 0x00f5_7c50, len: 0x3e44, to: 0x0101_0fd0 }, // KRAKEN_BUFFER1
    Relocation { from: 0x00f5_ba94, len: 0x900, to: 0x00fe_ead0 }, // KRAKEN_BUFFER1
    Relocation { from: 0x00f5_c394, len: 0x5ea4, to: 0x00a1_bfc8 }, // KRAKEN_ON
    Relocation { from: 0x00f6_2238, len: 0xa00, to: 0x0097_4758 }, // KRAKEN_ON
    Relocation { from: 0x00f6_2c38, len: 0x5ea4, to: 0x00a1_6120 }, // KRAKEN_OFF
    Relocation { from: 0x00f6_8adc, len: 0xa00, to: 0x0097_5158 }, // KRAKEN_OFF
    Relocation { from: 0x00f6_95a8, len: 0xa6a4, to: 0x0128_a6e8 }, // constructor_table()[DriverKind::NollyAmp,1172]
    Relocation { from: 0x00f7_3c4c, len: 0x2300, to: 0x0128_83e8 }, // constructor_table()[DriverKind::NollyAmp,1172]
    Relocation { from: 0x00f7_5f4c, len: 0x200, to: 0x0126_eb10 }, // constructor_table()[DriverKind::NollyAmp,1172]
    Relocation { from: 0x00f7_614c, len: 0xa6a4, to: 0x0127_dd40 }, // constructor_table()[DriverKind::NollyAmp,1173]
    Relocation { from: 0x00f8_07f0, len: 0x2300, to: 0x0127_ba40 }, // constructor_table()[DriverKind::NollyAmp,1173]
    Relocation { from: 0x00f8_2af0, len: 0x200, to: 0x0126_ed10 }, // constructor_table()[DriverKind::NollyAmp,1173]
    Relocation { from: 0x00f8_2cf0, len: 0xa6a4, to: 0x0127_1398 }, // constructor_table()[DriverKind::NollyAmp,1174]
    Relocation { from: 0x00f8_d394, len: 0x2200, to: 0x0126_f198 }, // constructor_table()[DriverKind::NollyAmp,1174]
    Relocation { from: 0x00f8_f594, len: 0x200, to: 0x0126_ef10 }, // constructor_table()[DriverKind::NollyAmp,1174]
    Relocation { from: 0x00f8_f950, len: 0x10, to: 0x008f_c910 }, // FORTIN[0].words[0] +3
    Relocation { from: 0x00f8_f988, len: 0x71c4, to: 0x0094_0e08 }, // FORTIN[2].buffers[1]
    Relocation { from: 0x00f9_6b4c, len: 0xee84, to: 0x0090_d0a8 }, // FORTIN[2].buffers[1]
    Relocation { from: 0x00fa_59d0, len: 0x71c4, to: 0x0093_9c40 }, // FORTIN[3].buffers[1]
    Relocation { from: 0x00fa_cb94, len: 0xee84, to: 0x008f_e220 }, // FORTIN[3].buffers[1]
    Relocation { from: 0x00fb_ba18, len: 0x71c4, to: 0x0094_f198 }, // FORTIN[0].buffers[1]
    Relocation { from: 0x00fc_2bdc, len: 0xee84, to: 0x0092_adb8 }, // FORTIN[0].buffers[1]
    Relocation { from: 0x00fd_1a60, len: 0x71c4, to: 0x0094_7fd0 }, // FORTIN[1].buffers[1]
    Relocation { from: 0x00fd_8c24, len: 0xee84, to: 0x0091_bf30 }, // FORTIN[1].buffers[1]
    Relocation { from: 0x00fe_7aa8, len: 0x2280, to: 0x0096_15e0 }, // FORTIN[2].buffers[2]
    Relocation { from: 0x00fe_9d28, len: 0x2400, to: 0x0095_8760 }, // FORTIN[2].buffers[2]
    Relocation { from: 0x00fe_c128, len: 0x2280, to: 0x0095_f360 }, // FORTIN[3].buffers[2]
    Relocation { from: 0x00fe_e3a8, len: 0x2400, to: 0x0095_6360 }, // FORTIN[3].buffers[2]
    Relocation { from: 0x00ff_07a8, len: 0x2200, to: 0x0096_5a60 }, // FORTIN[0].buffers[2]
    Relocation { from: 0x00ff_29a8, len: 0x2400, to: 0x0095_cf60 }, // FORTIN[0].buffers[2]
    Relocation { from: 0x00ff_4da8, len: 0x2200, to: 0x0096_3860 }, // FORTIN[1].buffers[2]
    Relocation { from: 0x00ff_6fa8, len: 0x2400, to: 0x0095_ab60 }, // FORTIN[1].buffers[2]
    Relocation { from: 0x00ff_93a8, len: 0x200, to: 0x0096_87c0 }, // FORTIN[2].buffers[3]
    Relocation { from: 0x00ff_95a8, len: 0x200, to: 0x0096_7fc0 }, // FORTIN[2].buffers[3]
    Relocation { from: 0x00ff_97a8, len: 0x200, to: 0x0096_85c0 }, // FORTIN[3].buffers[3]
    Relocation { from: 0x00ff_99a8, len: 0x200, to: 0x0096_7dc0 }, // FORTIN[3].buffers[3]
    Relocation { from: 0x00ff_9ba8, len: 0x200, to: 0x0096_8bc0 }, // FORTIN[0].buffers[3]
    Relocation { from: 0x00ff_9da8, len: 0x200, to: 0x0096_83c0 }, // FORTIN[0].buffers[3]
    Relocation { from: 0x00ff_9fa8, len: 0x200, to: 0x0096_89c0 }, // FORTIN[1].buffers[3]
    Relocation { from: 0x00ff_a1a8, len: 0x200, to: 0x0096_81c0 }, // FORTIN[1].buffers[3]
    Relocation { from: 0x00ff_a3a8, len: 0x58, to: 0x0096_7d68 }, // FORTIN[0].buffers[3]
    Relocation { from: 0x00ff_a400, len: 0x78, to: 0x008f_e1a8 }, // FORTIN[0].buffers[0]
    Relocation { from: 0x00ff_a478, len: 0x58, to: 0x0096_7d10 }, // FORTIN[1].buffers[3]
    Relocation { from: 0x00ff_a4d0, len: 0x78, to: 0x008f_e130 }, // FORTIN[1].buffers[0]
    Relocation { from: 0x00ff_a548, len: 0x58, to: 0x0096_7cb8 }, // FORTIN[2].buffers[3]
    Relocation { from: 0x00ff_a5a0, len: 0x78, to: 0x008f_e0b8 }, // FORTIN[2].buffers[0]
    Relocation { from: 0x00ff_a618, len: 0x58, to: 0x0096_7c60 }, // FORTIN[3].buffers[3]
    Relocation { from: 0x00ff_a670, len: 0x78, to: 0x008f_e040 }, // FORTIN[3].buffers[0]
    Relocation { from: 0x00ff_a858, len: 0x10, to: 0x0088_c0b0 }, // CORY[0].words[0] +3
    Relocation { from: 0x00ff_a890, len: 0xee84, to: 0x008e_7dc8 }, // CORY[0].buffers[1]
    Relocation { from: 0x0100_9714, len: 0x71c4, to: 0x008b_4068 }, // CORY[0].buffers[1]
    Relocation { from: 0x0101_08d8, len: 0x2400, to: 0x0089_c710 }, // CORY[0].buffers[2]
    Relocation { from: 0x0101_2cd8, len: 0x2280, to: 0x0089_3890 }, // CORY[0].buffers[2]
    Relocation { from: 0x0101_4f58, len: 0x200, to: 0x0088_cf10 }, // CORY[0].buffers[3]
    Relocation { from: 0x0101_5158, len: 0x200, to: 0x0088_c710 }, // CORY[0].buffers[3]
    Relocation { from: 0x0101_5358, len: 0xee84, to: 0x008c_a0b8 }, // CORY[2].buffers[1]
    Relocation { from: 0x0102_41dc, len: 0x71c4, to: 0x008a_5cd8 }, // CORY[2].buffers[1]
    Relocation { from: 0x0102_b3a0, len: 0x2400, to: 0x0089_7f10 }, // CORY[2].buffers[2]
    Relocation { from: 0x0102_d7a0, len: 0x2280, to: 0x0088_f390 }, // CORY[2].buffers[2]
    Relocation { from: 0x0102_fa20, len: 0x200, to: 0x0088_cb10 }, // CORY[2].buffers[3]
    Relocation { from: 0x0102_fc20, len: 0x200, to: 0x0088_c310 }, // CORY[2].buffers[3]
    Relocation { from: 0x0102_fe20, len: 0xee84, to: 0x008d_8f40 }, // CORY[1].buffers[1]
    Relocation { from: 0x0103_eca4, len: 0x71c4, to: 0x008a_cea0 }, // CORY[1].buffers[1]
    Relocation { from: 0x0104_5e68, len: 0x2400, to: 0x0089_a310 }, // CORY[1].buffers[2]
    Relocation { from: 0x0104_8268, len: 0x2280, to: 0x0089_1610 }, // CORY[1].buffers[2]
    Relocation { from: 0x0104_a4e8, len: 0x200, to: 0x0088_cd10 }, // CORY[1].buffers[3]
    Relocation { from: 0x0104_a6e8, len: 0x200, to: 0x0088_c510 }, // CORY[1].buffers[3]
    Relocation { from: 0x0104_a8e8, len: 0xee84, to: 0x008b_b230 }, // CORY[3].buffers[1]
    Relocation { from: 0x0105_976c, len: 0x71c4, to: 0x0089_eb10 }, // CORY[3].buffers[1]
    Relocation { from: 0x0106_0930, len: 0x2400, to: 0x0089_5b10 }, // CORY[3].buffers[2]
    Relocation { from: 0x0106_2d30, len: 0x2280, to: 0x0088_d110 }, // CORY[3].buffers[2]
    Relocation { from: 0x0106_4fb0, len: 0x200, to: 0x0088_c910 }, // CORY[3].buffers[3]
    Relocation { from: 0x0106_51b0, len: 0x200, to: 0x0088_c110 }, // CORY[3].buffers[3]
    Relocation { from: 0x0106_53b0, len: 0x1e0, to: 0x00ff_0a3c }, // CORY[0].buffers[0] +3
    Relocation { from: 0x0106_5630, len: 0x100, to: 0x0083_7d58 }, // VIBRO[0].buffers[0] +7
    Relocation { from: 0x0106_57a8, len: 0x0001_6048, to: 0x0085_7060 }, // VIBRO[0].buffers[1]
    Relocation { from: 0x0107_b7f0, len: 0x4500, to: 0x0083_cb18 }, // VIBRO[0].buffers[2]
    Relocation { from: 0x0107_fcf0, len: 0x100, to: 0x0083_8518 }, // VIBRO[0].buffers[3]
    Relocation { from: 0x0107_fdf0, len: 0x100, to: 0x0083_8318 }, // VIBRO[0].buffers[3]
    Relocation { from: 0x0107_fef0, len: 0x0001_6048, to: 0x0084_1018 }, // VIBRO[1].buffers[1]
    Relocation { from: 0x0109_5f38, len: 0x4500, to: 0x0083_8618 }, // VIBRO[1].buffers[2]
    Relocation { from: 0x0109_a438, len: 0x100, to: 0x0083_8418 }, // VIBRO[1].buffers[3]
    Relocation { from: 0x0109_a538, len: 0x100, to: 0x0083_8218 }, // VIBRO[1].buffers[3]
    Relocation { from: 0x0109_a6d8, len: 0x400, to: 0x00a5_29c0 }, // SSS[0].buffers[0] +31
    Relocation { from: 0x0109_ac40, len: 0x0001_4d48, to: 0x00b0_9800 }, // SSS[0].buffers[1]
    Relocation { from: 0x010a_f988, len: 0x4580, to: 0x00a7_3588 }, // SSS[0].buffers[2]
    Relocation { from: 0x010b_3f08, len: 0x200, to: 0x00a5_4d08 }, // SSS[0].buffers[3]
    Relocation { from: 0x010b_4108, len: 0x200, to: 0x00a5_3d08 }, // SSS[0].buffers[3]
    Relocation { from: 0x010b_4308, len: 0x0001_4d48, to: 0x00af_4ab8 }, // SSS[1].buffers[1]
    Relocation { from: 0x010c_9050, len: 0x4580, to: 0x00a6_f008 }, // SSS[1].buffers[2]
    Relocation { from: 0x010c_d5d0, len: 0x200, to: 0x00a5_4b08 }, // SSS[1].buffers[3]
    Relocation { from: 0x010c_d7d0, len: 0x200, to: 0x00a5_3b08 }, // SSS[1].buffers[3]
    Relocation { from: 0x010c_d9d0, len: 0x0001_4d48, to: 0x00ad_fd70 }, // SSS[2].buffers[1]
    Relocation { from: 0x010e_2718, len: 0x4580, to: 0x00a6_aa88 }, // SSS[2].buffers[2]
    Relocation { from: 0x010e_6c98, len: 0x200, to: 0x00a5_4908 }, // SSS[2].buffers[3]
    Relocation { from: 0x010e_6e98, len: 0x200, to: 0x00a5_3908 }, // SSS[2].buffers[3]
    Relocation { from: 0x010e_7098, len: 0x0001_4d48, to: 0x00ac_b028 }, // SSS[3].buffers[1]
    Relocation { from: 0x010f_bde0, len: 0x4580, to: 0x00a6_6508 }, // SSS[3].buffers[2]
    Relocation { from: 0x0110_0360, len: 0x200, to: 0x00a5_4708 }, // SSS[3].buffers[3]
    Relocation { from: 0x0110_0560, len: 0x200, to: 0x00a5_3708 }, // SSS[3].buffers[3]
    Relocation { from: 0x0110_0760, len: 0x0001_4d48, to: 0x00ab_62e0 }, // SSS[4].buffers[1]
    Relocation { from: 0x0111_54a8, len: 0x4580, to: 0x00a6_1f88 }, // SSS[4].buffers[2]
    Relocation { from: 0x0111_9a28, len: 0x200, to: 0x00a5_4508 }, // SSS[4].buffers[3]
    Relocation { from: 0x0111_9c28, len: 0x200, to: 0x00a5_3508 }, // SSS[4].buffers[3]
    Relocation { from: 0x0111_9e28, len: 0x0001_4d48, to: 0x00aa_1598 }, // SSS[5].buffers[1]
    Relocation { from: 0x0112_eb70, len: 0x4580, to: 0x00a5_da08 }, // SSS[5].buffers[2]
    Relocation { from: 0x0113_30f0, len: 0x200, to: 0x00a5_4308 }, // SSS[5].buffers[3]
    Relocation { from: 0x0113_32f0, len: 0x200, to: 0x00a5_3308 }, // SSS[5].buffers[3]
    Relocation { from: 0x0113_34f0, len: 0x0001_4d48, to: 0x00a8_c850 }, // SSS[6].buffers[1]
    Relocation { from: 0x0114_8238, len: 0x4580, to: 0x00a5_9488 }, // SSS[6].buffers[2]
    Relocation { from: 0x0114_c7b8, len: 0x200, to: 0x00a5_4108 }, // SSS[6].buffers[3]
    Relocation { from: 0x0114_c9b8, len: 0x200, to: 0x00a5_3108 }, // SSS[6].buffers[3]
    Relocation { from: 0x0114_cbb8, len: 0x0001_4d48, to: 0x00a7_7b08 }, // SSS[7].buffers[1]
    Relocation { from: 0x0116_1900, len: 0x4580, to: 0x00a5_4f08 }, // SSS[7].buffers[2]
    Relocation { from: 0x0116_5e80, len: 0x200, to: 0x00a5_3f08 }, // SSS[7].buffers[3]
    Relocation { from: 0x0116_6080, len: 0x200, to: 0x00a5_2f08 }, // SSS[7].buffers[3]
    Relocation { from: 0x0116_6320, len: 0x1e0, to: 0x00a5_277c }, // TWOROCK[0].buffers[0] +7
    Relocation { from: 0x0116_6500, len: 0x4, to: 0x00a5_2960 }, // TWOROCK[0].words[0]
    Relocation { from: 0x0116_6504, len: 0xc, to: 0x00a5_2960 }, // TWOROCK[1].words[0] +2
    Relocation { from: 0x0116_6510, len: 0x4, to: 0x00a5_2970 }, // TWOROCK[0].words[1]
    Relocation { from: 0x0116_6514, len: 0x4, to: 0x00a5_2970 }, // TWOROCK[1].words[1]
    Relocation { from: 0x0116_6518, len: 0x8, to: 0x00a5_2978 }, // TWOROCK[2].words[1] +1
    Relocation { from: 0x0116_65f8, len: 0x0001_4d48, to: 0x00b6_f680 }, // TWOROCK[0].buffers[1]
    Relocation { from: 0x0117_b340, len: 0x4600, to: 0x00b2_c8a8 }, // TWOROCK[0].buffers[2]
    Relocation { from: 0x0117_f940, len: 0x200, to: 0x00b1_f4a8 }, // TWOROCK[0].buffers[3]
    Relocation { from: 0x0117_fb40, len: 0x200, to: 0x00b1_eca8 }, // TWOROCK[0].buffers[3]
    Relocation { from: 0x0117_fd40, len: 0x58, to: 0x00b1_e650 }, // TWOROCK[0].buffers[3]
    Relocation { from: 0x0117_fd98, len: 0x0001_4d48, to: 0x00b5_a938 }, // TWOROCK[1].buffers[1]
    Relocation { from: 0x0119_4ae0, len: 0x4600, to: 0x00b2_82a8 }, // TWOROCK[1].buffers[2]
    Relocation { from: 0x0119_90e0, len: 0x200, to: 0x00b1_f2a8 }, // TWOROCK[1].buffers[3]
    Relocation { from: 0x0119_92e0, len: 0x200, to: 0x00b1_eaa8 }, // TWOROCK[1].buffers[3]
    Relocation { from: 0x0119_94e0, len: 0x58, to: 0x00b1_e5f8 }, // TWOROCK[1].buffers[3]
    Relocation { from: 0x0119_9538, len: 0x0001_4d48, to: 0x00b4_5bf0 }, // TWOROCK[2].buffers[1]
    Relocation { from: 0x011a_e280, len: 0x4600, to: 0x00b2_3ca8 }, // TWOROCK[2].buffers[2]
    Relocation { from: 0x011b_2880, len: 0x200, to: 0x00b1_f0a8 }, // TWOROCK[2].buffers[3]
    Relocation { from: 0x011b_2a80, len: 0x200, to: 0x00b1_e8a8 }, // TWOROCK[2].buffers[3]
    Relocation { from: 0x011b_2c80, len: 0x58, to: 0x00b1_e5a0 }, // TWOROCK[2].buffers[3]
    Relocation { from: 0x011b_2cd8, len: 0x0001_4d48, to: 0x00b3_0ea8 }, // TWOROCK[3].buffers[1]
    Relocation { from: 0x011c_7a20, len: 0x4600, to: 0x00b1_f6a8 }, // TWOROCK[3].buffers[2]
    Relocation { from: 0x011c_c020, len: 0x200, to: 0x00b1_eea8 }, // TWOROCK[3].buffers[3]
    Relocation { from: 0x011c_c220, len: 0x200, to: 0x00b1_e6a8 }, // TWOROCK[3].buffers[3]
    Relocation { from: 0x011c_c420, len: 0x58, to: 0x00b1_e548 }, // TWOROCK[3].buffers[3]
    Relocation { from: 0x011c_c578, len: 0x78, to: 0x00b8_647c }, // HEADERS +1
    Relocation { from: 0x011c_c5f0, len: 0x6e44, to: 0x00b9_2d28 }, // BUFFERS
    Relocation { from: 0x011d_3434, len: 0x6e44, to: 0x00b8_bee0 }, // BUFFERS
    Relocation { from: 0x011d_a278, len: 0x2300, to: 0x00b8_9be0 }, // BUFFERS
    Relocation { from: 0x011d_c578, len: 0x2300, to: 0x00b8_78e0 }, // BUFFERS
    Relocation { from: 0x011d_e878, len: 0x2b0, to: 0x00b8_64f8 }, // BUFFER3 +1
    Relocation { from: 0x0141_1478, len: 0x39, to: 0x012c_cda8 }, // CIPHER_SEED
    Relocation { from: 0x0153_99e8, len: 0x3e44, to: 0x0139_3ea0 }, // constructor_table()[DriverKind::BognaUber,1131]
    Relocation { from: 0x0153_d82c, len: 0x1ac4, to: 0x0139_10d0 }, // CHANNELS
    Relocation { from: 0x0153_f2f0, len: 0x280, to: 0x0139_2bb0 }, // ODS[0].buffers[3] +31
];

/// CorOS 4.2.0 ARM → DSP wire opcodes indexed by canonical (4.1.x) `MessageType` (`0x00..=0x5b`).
///
/// CorOS 4.2.0 permuted the outgoing `MessageType` wire enum while keeping `RingLayout`,
/// incoming `ResponseType` (`0x00..=0x27`), and packet layouts unchanged (C, verified against
/// the 4.2.0 ZenUI image). `None` marks the 13 unused or sentinel slots that ZenUI never sends.
#[rustfmt::skip]
const DSP_OPCODES: [Option<u8>; DSP_OPCODE_COUNT] = [
    None,       // 0x00 ProbablyEmptyBuffer
    None,       // 0x01 TerminateComms
    Some(0x2b), // 0x02 ParameterChange
    Some(0x3d), // 0x03 IntParameterChange
    Some(0x3a), // 0x04 MasterVolumeChange
    Some(0x12), // 0x05 SetInputGain
    Some(0x2e), // 0x06 SetOutputGain
    Some(0x4a), // 0x07 LoadModel
    None,       // 0x08 StartModel
    None,       // 0x09 DeleteModel
    Some(0x46), // 0x0a DiagnosticsRequest
    Some(0x0f), // 0x0b ReceiveData
    Some(0x48), // 0x0c ModelBypass
    None,       // 0x0d NumValidMessages
    Some(0x40), // 0x0e MeterRequest
    Some(0x42), // 0x0f BufferAllocate
    Some(0x0a), // 0x10 BufferFree
    Some(0x04), // 0x11 SetHeadphoneMixLevel
    Some(0x47), // 0x12 SlaveBootBufferMemAddrRequest
    Some(0x3c), // 0x13 SlaveBootRequest
    Some(0x2a), // 0x14 SlaveBootFinishedRequest
    None,       // 0x15 FlushI2CSlaveTxFifo
    Some(0x02), // 0x16 TempoChange
    Some(0x17), // 0x17 ReceiveDataEnd
    Some(0x51), // 0x18 UsbMidiOut
    Some(0x2f), // 0x19 LimiterBypass
    Some(0x1d), // 0x1a DebugCommsRequest
    Some(0x15), // 0x1b ModuleLatencyRequest
    Some(0x27), // 0x1c BulkStartModel
    Some(0x3f), // 0x1d BulkParameterChange
    Some(0x49), // 0x1e DeleteAllModels
    Some(0x08), // 0x1f EnableAll
    Some(0x31), // 0x20 MasterMute
    Some(0x0d), // 0x21 SetUsbReturnGain
    Some(0x32), // 0x22 EnableUsbMidiClock
    Some(0x33), // 0x23 EnableInternalMidiClock
    Some(0x41), // 0x24 ResetInternalMidiClock
    Some(0x1e), // 0x25 EnableMidiClockOut
    Some(0x55), // 0x26 EnableMidiClockIn
    Some(0x50), // 0x27 UsbHidTxToHost
    Some(0x45), // 0x28 TestSoc2Ddr
    Some(0x26), // 0x29 LooperEvent
    Some(0x05), // 0x2a LooperParameter
    Some(0x1f), // 0x2b LooperStatusRequest
    Some(0x52), // 0x2c GlobalLooperInsertPath
    Some(0x34), // 0x2d MidiClockCountAndTempo
    Some(0x18), // 0x2e MidiClockStart
    Some(0x44), // 0x2f SetInputGateSource
    Some(0x13), // 0x30 SetInputGateEnabled
    Some(0x4b), // 0x31 SetInputGateParam
    Some(0x07), // 0x32 SetInputGateInputGain
    Some(0x16), // 0x33 HeadphoneUsbFeedEnable
    Some(0x0e), // 0x34 GlobalTunerInputPath
    Some(0x09), // 0x35 TunerMuteMessage
    Some(0x57), // 0x36 TunerEnableMessage
    Some(0x5a), // 0x37 TunerBaseFrequency
    Some(0x54), // 0x38 TunerFrequencyRequest
    Some(0x0b), // 0x39 SwitchUsbIns
    Some(0x56), // 0x3a SetMasterVolumeAssignment
    Some(0x0c), // 0x3b OutputEqualizerEnable
    Some(0x30), // 0x3c OutputEqualizerParam
    Some(0x43), // 0x3d BulkModelBypass
    Some(0x01), // 0x3e BulkModelBypassSync
    None,       // 0x3f ReadMemoryRequest
    Some(0x2d), // 0x40 ActivateSelfTestMode
    Some(0x03), // 0x41 SelfTestDiagnosticRequest
    Some(0x24), // 0x42 TestLinkPort
    Some(0x1c), // 0x43 TestSoc2
    Some(0x19), // 0x44 MetronomeParameter
    Some(0x2c), // 0x45 MetronomeStatusRequest
    Some(0x29), // 0x46 MetronomeDestination
    Some(0x4c), // 0x47 MetronomeSound
    Some(0x35), // 0x48 RouteToSidechainBuffer
    Some(0x3e), // 0x49 RouteToSidechainBufferSameCore
    None,       // 0x4a MetronomePreRollTrigger
    None,       // 0x4b MetronomePreRollStatusRequest
    Some(0x28), // 0x4c DynamicDelayCompensation
    None,       // 0x4d SlaveBootRetry
    None,       // 0x4e SlaveBootStatus
    Some(0x1a), // 0x4f TunerCalibrate
    Some(0x20), // 0x50 BulkStatusRead
    Some(0x39), // 0x51 GetInputGateParam
    None,       // 0x52 CalInputLevel
    Some(0x4f), // 0x53 CalGateLevel
    Some(0x4d), // 0x54 DdrTestA
    Some(0x06), // 0x55 DdrTestB
    Some(0x5b), // 0x56 SetOutputCalibrationGains
    Some(0x36), // 0x57 DataiMessage
    Some(0x3b), // 0x58 SetHeadphoneOutputLevel
    Some(0x53), // 0x59 PowerRailMute
    Some(0x22), // 0x5a LibUsbConnect
    None,       // 0x5b DummyMessage
];

pub(crate) const DRAFT: Draft = Draft {
    // C: the ZenUI literal `4.2.0` (file offset 0x12999fc, next to the backup `creator`
    // key) replaces `4.1.1`. One `4.1.0` string is left, in a list of numeric ids.
    version: Some("4.2.0"),
    zenui_vas: Some(ZENUI_VAS),
    // C: the first `PT_LOAD` maps file offset 0 at VA 0, so each offset is the 4.2.0 VA of
    // its table in `ZENUI_VAS`. The mono cab reverb and IR Loader tables have equal bytes
    // and share one 4.2.0 copy.
    media: Some(MediaOffsets {
        cipher_seed: 0x012c_cda8,
        reverb_table: 0x0082_5f98,
        default_ir: 0x00ed_69f8,
        petrucci_rooms: 0x0101_6768,
        mono_reverb: 0x0082_5f98,
        stereo_reverb: 0x0101_61d0,
    }),
    // C: same loadsharc file as 4.1.0.
    loadsharc: Some(crate::v4_1_0::PROFILE.loadsharc),
    // C: four packs, `blobs/coreN/coreN.blob`, each decoded with the 128-byte table at
    // `0x00fe_c4c8` and then decrypted with the DSP-delivered `0x25` blob key. The `core1.blob`
    // entry index is built by the straight-line Thumb-2 initializer at `0x000f_aec0..0x0010_e9ae`;
    // `core2..4.blob` each hold one encrypted `diffs.blob` starting at offset 0.
    models: Some(ModelStore::CorePacks(PackLayout {
        decode_table_va: 0x00fe_c4c8,
        core1_init_start: 0x000f_aec0,
        core1_init_end: 0x0010_e9ae,
        string_ctor_va: 0x0018_cd14,
        map_ctor_va: 0x0016_7648,
        diffs_entry_vas: [0x0016_a5c8, 0x0016_a5b0, 0x0016_a070],
    })),
    dsp_opcodes: Some(DspOpcodes::Table(&DSP_OPCODES)),
};
