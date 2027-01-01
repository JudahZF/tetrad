//! The stock CorOS builds that Tetrad knows, and the values that belong to each build.
//!
//! Tetrad reads stock data at run time from the unit's own `/opt/neuraldsp/ZenUI` and
//! `/usr/bin/loadsharc_SC589`, by address. These addresses belong to one build. This crate
//! names each known build ([`Firmware`]), identifies it by the SHA-256 of both files
//! ([`Firmware::identify`]) and holds its [`Profile`]: the version string and every
//! build-specific address.
//!
//! Site VAs: the code names each ZenUI datum by its CorOS 4.1.0 VA. That VA is the stable id
//! of the read site. A profile maps site VAs to the VAs of its own build ([`ZenUiVas`]); for
//! 4.1.0 the map is the identity. One site can map to several pieces in a newer build
//! ([`ZenUiVas::pieces`]). A new build is data in this crate only: no driver file changes.
//!
//! The running build: `tetrad run` identifies the files at start-up and calls [`select`].
//! Readers in other crates take values from [`running`]. Without a selection (host tools,
//! tests) the running build is [`Firmware::DEFAULT`].
//!
//! To add a CorOS build (data in this crate only): hash `ZenUI` and `loadsharc_SC589`, add a
//! [`Firmware`] variant with `src/v<x_y_z>.rs` relocations and `data/v<x_y_z>_sites.tsv`, and
//! verify with `cargo test --locked -p tetrad-firmware -p tetrad-dsp-host`, then on the stock
//! files with the ignored tetrad-dsp-host test `stock_zenui_builds_read_equal_sites`.
//! Incomplete builds stay drafts and exit 4 on the unit.

use std::fmt;
use std::sync::OnceLock;

mod v4_1_0;
mod v4_1_1;
mod v4_2_0;

/// A stock CorOS build that Tetrad knows by its file hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Firmware {
    V4_1_0,
    /// Same driver data as 4.1.0 at moved VAs (`v4_1_1.rs`).
    V4_1_1,
    /// Relinked: the driver data of 4.1.1 at reordered VAs, some sites in pieces
    /// (`v4_2_0.rs`). The loadsharc is the 4.1.0 file.
    V4_2_0,
}

/// SHA-256 of the two stock files that hold the build-specific addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// `/opt/neuraldsp/ZenUI`.
    pub zenui_sha256: [u8; 32],
    /// `/usr/bin/loadsharc_SC589`.
    pub loadsharc_sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FirmwareError {
    #[error("stock ZenUI is not a known CorOS build")]
    UnknownZenUi,
    #[error("loadsharc_SC589 is not the {0} build")]
    LoadsharcMismatch(Firmware),
    /// The build is known, but some of its values are not. Tetrad must not run on it.
    #[error("{firmware} support is incomplete; open slots: {}", missing.join(", "))]
    Incomplete {
        firmware: Firmware,
        missing: Vec<&'static str>,
    },
    #[error("{running} is already the running build; cannot select {requested}")]
    AlreadySelected {
        running: Firmware,
        requested: Firmware,
    },
}

impl Firmware {
    pub const ALL: [Self; 3] = [Self::V4_1_0, Self::V4_1_1, Self::V4_2_0];
    /// The running build of host tools and tests, and of the device before [`select`].
    pub const DEFAULT: Self = Self::V4_1_0;

    pub const fn identity(self) -> &'static Identity {
        match self {
            Self::V4_1_0 => &v4_1_0::IDENTITY,
            Self::V4_1_1 => &v4_1_1::IDENTITY,
            Self::V4_2_0 => &v4_2_0::IDENTITY,
        }
    }

    /// The build of a ZenUI and a loadsharc, by their SHA-256 digests. The ZenUI selects the
    /// build; the loadsharc must be from the same build.
    pub fn identify(zenui_sha256: &[u8], loadsharc_sha256: &[u8]) -> Result<Self, FirmwareError> {
        let firmware = Self::ALL
            .into_iter()
            .find(|firmware| firmware.identity().zenui_sha256 == zenui_sha256)
            .ok_or(FirmwareError::UnknownZenUi)?;
        if firmware.identity().loadsharc_sha256 != loadsharc_sha256 {
            return Err(FirmwareError::LoadsharcMismatch(firmware));
        }
        Ok(firmware)
    }

    /// The runnable build of a CorOS version string, as a CorOS update offer gives it (the
    /// first line of the release notes, for example `4.1.1`). `None`: Tetrad cannot run on
    /// that version yet, so stock ZenUI starts after it is installed. This is the one list of
    /// the versions that Tetrad supports.
    pub fn by_version(version: &str) -> Option<Self> {
        let version = version.trim();
        Self::ALL.into_iter().find(|firmware| {
            firmware
                .runnable()
                .is_ok_and(|profile| profile.version == version)
        })
    }

    /// A build that `tetrad run` and `tetrad bringup` can start on has a complete profile
    /// and loadable DSP models. Offline tools can use any complete [`Self::profile`].
    pub fn runnable(self) -> Result<&'static Profile, FirmwareError> {
        let profile = self.profile()?;
        match profile.models {
            ModelStore::ModelFiles | ModelStore::CorePacks(_) => Ok(profile),
        }
    }

    /// The values of this build. Fails while a slot of the build is open.
    pub fn profile(self) -> Result<&'static Profile, FirmwareError> {
        match self {
            Self::V4_1_0 => Ok(&V4_1_0),
            Self::V4_1_1 => V4_1_1.as_ref().ok_or_else(|| FirmwareError::Incomplete {
                firmware: self,
                missing: v4_1_1::DRAFT.missing(),
            }),
            Self::V4_2_0 => V4_2_0.as_ref().ok_or_else(|| FirmwareError::Incomplete {
                firmware: self,
                missing: v4_2_0::DRAFT.missing(),
            }),
        }
    }
}

impl fmt::Display for Firmware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::V4_1_0 => "CorOS 4.1.0",
            Self::V4_1_1 => "CorOS 4.1.1",
            Self::V4_2_0 => "CorOS 4.2.0",
        })
    }
}

/// Every build-specific value of one complete build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub firmware: Firmware,
    /// The CorOS version string, as stock writes and reports it: preset stamps
    /// (`corosVersion`, `modified_version`, backup `creator_version`), Cortex Control
    /// (`coros_version`, version reply `zenos_git_hash`) and the cloud
    /// `X-Cloud-Api-Hardware-Source-Version` header.
    pub version: &'static str,
    pub zenui: ZenUi,
    pub loadsharc: LoadsharcLayout,
    pub models: ModelStore,
    pub dsp_opcodes: DspOpcodes,
}

/// Number of canonical (CorOS 4.1.x) ARM → DSP `MessageType` slots (`0x00..=0x5b`).
pub const DSP_OPCODE_COUNT: usize = 92;

/// Map from canonical (CorOS 4.1.x) ARM → DSP `MessageType` byte to the wire byte
/// expected by the running build's SHARC firmware (C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DspOpcodes {
    /// 4.1.x: wire byte equals the canonical `MessageType` byte.
    Canonical,
    /// 4.2.0+: permuted wire byte per canonical `MessageType` (`None` for unused/sentinel slots).
    Table(&'static [Option<u8>; DSP_OPCODE_COUNT]),
}

impl DspOpcodes {
    /// Translates a canonical (4.1.x) `MessageType` byte to this build's wire opcode.
    /// Returns `None` if the opcode is unmapped in this build.
    pub const fn wire_opcode(self, canonical: u8) -> Option<u8> {
        match self {
            Self::Canonical => Some(canonical),
            Self::Table(table) => {
                let index = canonical as usize;
                if index < DSP_OPCODE_COUNT {
                    table[index]
                } else {
                    None
                }
            }
        }
    }
}

/// How a build stores the DSP model code in `/opt/neuraldsp/blobs` (C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStore {
    /// 4.1.x: one encrypted `core1/<name>_blob.bin` per model and a plain
    /// `core{2,3,4}/diffs.blob`.
    ModelFiles,
    /// 4.2.0: one `coreN/coreN.blob` pack per core, decoded with metadata read from
    /// `/opt/neuraldsp/ZenUI` and decrypted with the DSP-delivered `0x25` blob key.
    CorePacks(PackLayout),
}

/// Build-specific ZenUI addresses for reading CorOS 4.2.0+ per-core DSP model packs (C).
///
/// The pack decode table and entry metadata live inside `/opt/neuraldsp/ZenUI` and are read
/// from the unit's own verified image at boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackLayout {
    /// 128-byte lookup table used by `decode_blob`.
    pub decode_table_va: u32,
    /// Start VA of the straight-line Thumb-2 initializer that builds the `core1.blob` map.
    pub core1_init_start: u32,
    /// End VA right after the `std::map` constructor call that commits the `core1.blob` map.
    pub core1_init_end: u32,
    /// VA of the `std::string(const char*, alloc)` helper called by the initializer.
    pub string_ctor_va: u32,
    /// VA of the `std::map` range constructor called with `(arr_ptr, count)`.
    pub map_ctor_va: u32,
    /// `(crc: u32, size: u32)` entry metadata VAs for `core2.blob`, `core3.blob`, `core4.blob`
    /// (transport cores 1..=3), all starting at offset 0.
    pub diffs_entry_vas: [u32; 3],
}

/// Build-specific places in `/opt/neuraldsp/ZenUI`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZenUi {
    /// Where the site VAs of the driver payloads, the table readers and the cipher seed
    /// (tetrad-dsp-host `zenui_reads`) are in this build.
    pub vas: ZenUiVas,
    /// File offsets that tetrad-media reads without the ELF headers.
    pub media: MediaOffsets,
}

/// The map from site VAs (CorOS 4.1.0 ZenUI VAs) to the VAs of one build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZenUiVas {
    /// The build of the site VAs (CorOS 4.1.0): every VA maps to itself.
    Canonical,
    /// Moved ranges, sorted by [`Relocation::from`], without overlap. A site VA outside
    /// every range has no VA in this build. A site across adjacent ranges is read in pieces
    /// ([`ZenUiVas::pieces`]).
    Relocated(&'static [Relocation]),
}

/// The site VAs `from..from + len` are at `to..to + len` in this build. One entry can move
/// a whole region (for example a shifted `.rodata` block) or one read site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relocation {
    pub from: u32,
    pub len: u32,
    pub to: u32,
}

impl ZenUiVas {
    /// The VA in this build of the site range `va..va + len`. `None` when no single
    /// relocation holds the whole range.
    pub fn relocate(self, va: u32, len: u32) -> Option<u32> {
        let table = match self {
            Self::Canonical => return Some(va),
            Self::Relocated(table) => table,
        };
        let entry = table[..table.partition_point(|entry| entry.from <= va)].last()?;
        let offset = va - entry.from;
        (u64::from(offset) + u64::from(len) <= u64::from(entry.len))
            .then(|| entry.to.checked_add(offset))
            .flatten()
    }

    /// The pieces of the site range `va..va + len` in this build, in order: one
    /// [`Relocation`] per entry that the range crosses. The entries must be adjacent in site
    /// VAs. `None` when a byte of the range has no VA in this build.
    pub fn pieces(self, va: u32, len: u32) -> Option<Vec<Relocation>> {
        let end = va.checked_add(len)?;
        let table = match self {
            Self::Canonical => {
                return Some(vec![Relocation {
                    from: va,
                    len,
                    to: va,
                }]);
            }
            Self::Relocated(table) => table,
        };
        let mut index = table
            .partition_point(|entry| entry.from <= va)
            .checked_sub(1)?;
        let mut pieces = Vec::new();
        let mut from = va;
        while from < end {
            let entry = table.get(index)?;
            // Below `entry.from`: a gap between two entries.
            let offset = from.checked_sub(entry.from)?;
            let left = entry.len.checked_sub(offset).filter(|&left| left > 0)?;
            let len = left.min(end - from);
            let to = entry.to.checked_add(offset)?;
            to.checked_add(len)?;
            pieces.push(Relocation { from, len, to });
            from += len;
            index += 1;
        }
        Some(pieces)
    }
}

/// File offsets of stock tables in the ZenUI image (VA − the VA of the first `PT_LOAD`
/// segment: `0x8000` in 4.1.x, 0 in 4.2.0). Each table is whole in one entry of the
/// build's [`ZenUiVas`]. tetrad-dsp-host reads the same cab and IR Loader tables by site VA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaOffsets {
    /// 57-byte NDSP seed of the device and capture ciphers (`FactoryIrSeed`).
    pub cipher_seed: usize,
    /// IR Loader reverb table (`ReverbTable::from_stock_zenui`).
    pub reverb_table: usize,
    /// Cab selector default IR.
    pub default_ir: usize,
    /// The three Petrucci room IRs, one after the other.
    pub petrucci_rooms: usize,
    /// Mono cab reverb table.
    pub mono_reverb: usize,
    /// Stereo cab reverb table.
    pub stereo_reverb: usize,
}

/// Build-specific values of the booter in `/usr/bin/loadsharc_SC589`. The SC589 windows and
/// core-local bases are hardware facts and stay in tetrad-loader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadsharcLayout {
    pub core1: BooterCore,
    pub core2: BooterCore,
}

/// Per-core constants of loadsharc `main` (4.1.0 `0x87e4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BooterCore {
    /// ELF VA of the booter config words and section table.
    pub config_va: u32,
    /// L2 address of the application-phase mailbox (four words).
    pub app_mailbox: u32,
}

/// The values of a build that is not complete yet. Each `None` is an open slot; the build
/// is refused until every slot is filled.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Draft {
    pub version: Option<&'static str>,
    pub zenui_vas: Option<&'static [Relocation]>,
    pub media: Option<MediaOffsets>,
    pub loadsharc: Option<LoadsharcLayout>,
    pub models: Option<ModelStore>,
    pub dsp_opcodes: Option<DspOpcodes>,
}

impl Draft {
    const fn profile(&self, firmware: Firmware) -> Option<Profile> {
        match (
            self.version,
            self.zenui_vas,
            self.media,
            self.loadsharc,
            self.models,
            self.dsp_opcodes,
        ) {
            (
                Some(version),
                Some(vas),
                Some(media),
                Some(loadsharc),
                Some(models),
                Some(dsp_opcodes),
            ) => Some(Profile {
                firmware,
                version,
                zenui: ZenUi {
                    vas: ZenUiVas::Relocated(vas),
                    media,
                },
                loadsharc,
                models,
                dsp_opcodes,
            }),
            _ => None,
        }
    }

    fn missing(&self) -> Vec<&'static str> {
        [
            ("version", self.version.is_none()),
            ("zenui_vas", self.zenui_vas.is_none()),
            ("media", self.media.is_none()),
            ("loadsharc", self.loadsharc.is_none()),
            ("models", self.models.is_none()),
            ("dsp_opcodes", self.dsp_opcodes.is_none()),
        ]
        .into_iter()
        .filter_map(|(slot, open)| open.then_some(slot))
        .collect()
    }
}

/// A SHA-256 digest from its 64 hex digits (the `sha256sum` output).
const fn sha256(hex: &str) -> [u8; 32] {
    const fn nibble(digit: u8) -> u8 {
        match digit {
            b'0'..=b'9' => digit - b'0',
            b'a'..=b'f' => digit - b'a' + 10,
            _ => panic!("SHA-256 hex must be lowercase hex digits"),
        }
    }
    let hex = hex.as_bytes();
    assert!(hex.len() == 64, "SHA-256 hex must have 64 digits");
    let mut digest = [0; 32];
    let mut index = 0;
    while index < 32 {
        digest[index] = nibble(hex[2 * index]) << 4 | nibble(hex[2 * index + 1]);
        index += 1;
    }
    digest
}

static V4_1_0: Profile = v4_1_0::PROFILE;
static V4_1_1: Option<Profile> = v4_1_1::DRAFT.profile(Firmware::V4_1_1);
static V4_2_0: Option<Profile> = v4_2_0::DRAFT.profile(Firmware::V4_2_0);
static RUNNING: OnceLock<&'static Profile> = OnceLock::new();

/// Makes `profile` the running build. Call it once at start-up, before any reader runs, and
/// only after tetrad-dsp-host `check_zenui_vas` passed for it. Fails when [`running`] already
/// gave another build.
pub fn select(profile: &'static Profile) -> Result<(), FirmwareError> {
    let running = RUNNING.get_or_init(|| profile);
    if running.firmware == profile.firmware {
        Ok(())
    } else {
        Err(FirmwareError::AlreadySelected {
            running: running.firmware,
            requested: profile.firmware,
        })
    }
}

/// The running build: the one [`select`] chose, else [`Firmware::DEFAULT`]. The first call
/// fixes the build for the process.
pub fn running() -> &'static Profile {
    RUNNING.get_or_init(|| &V4_1_0)
}

#[cfg(test)]
mod tests;
