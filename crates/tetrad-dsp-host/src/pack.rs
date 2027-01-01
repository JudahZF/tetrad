//! CorOS 4.2.0+ per-core DSP model pack indexing and decoding (C).
//!
//! CorOS 4.2.0 replaces individual `/opt/neuraldsp/blobs/core1/<name>_blob.bin` files and
//! plaintext `core{2,3,4}/diffs.blob` files with four packs (`blobs/core1/core1.blob` through
//! `blobs/core4/core4.blob`). No stock tables or model metadata are committed here: at boot,
//! [`PackIndex::load`] reads the 128-byte decode table, the `core2..4` diff metadata, and the
//! `core1` entry table directly from the unit's own SHA-256-verified `/opt/neuraldsp/ZenUI`.
//!
//! Each pack slice is first decoded in place with [`decode_pack_entry`] (stock `decode_blob`,
//! VA `0x4de3f4` in 4.2.0) and then decrypted with the DSP-delivered `0x25` blob key
//! ([`crate::blob::decrypt`] for `core1`, [`crate::blob::decrypt_diffs`] for `core2..4`).

use std::collections::HashMap;

use qc_format::blob::validate_blob_name;
use tetrad_dsp_protocol::DspCore;
use tetrad_firmware::{ModelStore, PackLayout, Profile};

use crate::setup::{HashedZenUi, TableError};

/// Upper bound on any single pack entry slice read into RAM (O).
///
/// The largest CorOS 4.2.0 `core1.blob` entry is ~104 KiB and each `core2..4.blob` diff pack
/// is ~605 KiB; 4 MiB leaves ample headroom while keeping 32-bit ARM memory use bounded.
pub const MAX_PACK_ENTRY_BYTES: u32 = 4 * 1024 * 1024;

const PT_LOAD: u32 = 1;
const STACK_BASE: u32 = 0x7000_0000;
const STACK_SIZE: usize = 64 * 1024;
const FAKE_STR_BASE: u32 = 0x6000_0000;
const MAX_STEPS: usize = 100_000;
const MAX_METASTRING_SCAN: usize = 0x100;
const MIN_METASTRING_FLAG_OFFSET: usize = 0x34;
const LAYER_TABLE_BYTES: usize = 0x30;

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("stock ZenUI image: {0}")]
    Table(#[from] TableError),
    #[error("pack entry {name:?} is invalid: {reason}")]
    InvalidEntry { name: String, reason: &'static str },
    #[error("duplicate pack entry {0:?}")]
    DuplicateEntry(String),
    #[error("pack entry {name:?} ({size} bytes) exceeds limit ({limit} bytes)")]
    EntryTooLarge { name: String, size: u32, limit: u32 },
    #[error("pack index initializer exceeded step limit")]
    StepLimit,
    #[error("unsupported Thumb-2 instruction at {pc:#x}: {hw1:#06x} {hw2:?}")]
    UnsupportedInstruction { pc: u32, hw1: u16, hw2: Option<u16> },
    #[error("out-of-bounds memory access at pc={pc:#x} addr={address:#x} len={len}")]
    OutOfBounds { pc: u32, address: u32, len: usize },
    #[error("invalid MetaString at pc={pc:#x}: {reason}")]
    InvalidMetaString { pc: u32, reason: &'static str },
    #[error("pack entry {0:?} not found in core1 index")]
    MissingEntry(String),
    #[error("pack entry CRC mismatch: expected {expected:#010x}, got {got:#010x}")]
    CrcMismatch { expected: u32, got: u32 },
    #[error(transparent)]
    Format(#[from] qc_format::FormatError),
}

/// One slice inside a CorOS 4.2.0+ `coreN.blob` pack (C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackEntry {
    pub offset: u32,
    pub size: u32,
    pub crc: u32,
}

/// Runtime index and decode table extracted from `/opt/neuraldsp/ZenUI` for `ModelStore::CorePacks`.
#[derive(Debug, Clone)]
pub struct PackIndex {
    table: [u8; 128],
    core1: HashMap<String, PackEntry>,
    diffs: [PackEntry; 3],
}

impl PackIndex {
    /// Extracts the pack index for the running firmware build, or returns `Ok(None)` when the
    /// build uses per-model files (`ModelStore::ModelFiles`).
    pub fn load(zenui: &HashedZenUi) -> Result<Option<Self>, PackError> {
        Self::load_for(zenui, tetrad_firmware::running())
    }

    /// Extracts the pack index for an explicit `profile`, checking `zenui`'s SHA-256 against it.
    pub fn load_for(zenui: &HashedZenUi, profile: &Profile) -> Result<Option<Self>, PackError> {
        let ModelStore::CorePacks(layout) = profile.models else {
            return Ok(None);
        };
        if zenui.sha256() != &profile.firmware.identity().zenui_sha256 {
            return Err(PackError::Table(TableError::WrongImage));
        }
        Self::extract(zenui.bytes(), layout).map(Some)
    }

    fn extract(image: &[u8], layout: PackLayout) -> Result<Self, PackError> {
        let elf = ElfImage::parse(image)?;
        let table_slice = elf
            .read(layout.decode_table_va, 128)
            .ok_or(PackError::Table(TableError::Unmapped {
                va: layout.decode_table_va,
                len: 128,
            }))?;
        let mut table = [0u8; 128];
        table.copy_from_slice(table_slice);

        let mut diffs = [PackEntry {
            offset: 0,
            size: 0,
            crc: 0,
        }; 3];
        for (i, &va) in layout.diffs_entry_vas.iter().enumerate() {
            let bytes = elf
                .read(va, 8)
                .ok_or(PackError::Table(TableError::Unmapped { va, len: 8 }))?;
            let crc = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            if size == 0 {
                return Err(PackError::InvalidEntry {
                    name: format!("core{}", i + 2),
                    reason: "zero-sized diffs pack",
                });
            }
            if size > MAX_PACK_ENTRY_BYTES {
                return Err(PackError::EntryTooLarge {
                    name: format!("core{}", i + 2),
                    size,
                    limit: MAX_PACK_ENTRY_BYTES,
                });
            }
            diffs[i] = PackEntry {
                offset: 0,
                size,
                crc,
            };
        }

        let core1 = extract_core1_index(&elf, layout)?;
        Ok(Self {
            table,
            core1,
            diffs,
        })
    }

    pub fn table(&self) -> &[u8; 128] {
        &self.table
    }

    pub fn core1_entry(&self, name: &str) -> Option<PackEntry> {
        self.core1.get(name).copied()
    }

    pub fn core1_len(&self) -> usize {
        self.core1.len()
    }

    pub fn core1_entries(&self) -> impl Iterator<Item = (&str, PackEntry)> {
        self.core1
            .iter()
            .map(|(name, &entry)| (name.as_str(), entry))
    }

    /// `diffs.blob` entry for transport cores 1..=3 (`core2.blob`..`core4.blob`).
    pub fn diffs_entry(&self, core: DspCore) -> Option<PackEntry> {
        match core {
            DspCore::Core0 => None,
            DspCore::Core1 => Some(self.diffs[0]),
            DspCore::Core2 => Some(self.diffs[1]),
            DspCore::Core3 => Some(self.diffs[2]),
        }
    }

    /// In-place pack slice decode using this build's 128-byte table.
    pub fn decode_entry(&self, buf: &mut [u8], expected_crc: u32) -> Result<(), PackError> {
        decode_pack_entry(&self.table, buf, expected_crc)
    }
}

/// Stock `decode_blob` (`0x4de3f4` in CorOS 4.2.0): decodes `buf` in place using `table` and
/// checks the rolling byte-sum checksum `(len ^ sum) == expected_crc` (C).
pub fn decode_pack_entry(
    table: &[u8; 128],
    buf: &mut [u8],
    expected_crc: u32,
) -> Result<(), PackError> {
    if buf.is_empty() {
        return if expected_crc == 0 {
            Ok(())
        } else {
            Err(PackError::CrcMismatch {
                expected: expected_crc,
                got: 0,
            })
        };
    }
    let idx = (expected_crc & 0x7f) as usize;
    let first_mask = (idx as u8).wrapping_mul(0x13).wrapping_add(0x27);
    let mut prev = buf[0] ^ first_mask ^ table[idx];
    let mut sum = u32::from(prev);
    buf[0] = prev;
    for (i, byte) in buf.iter_mut().enumerate().skip(1) {
        let val = *byte ^ table[(idx + i) & 0x7f] ^ prev;
        prev = val;
        sum = sum.wrapping_add(u32::from(val));
        *byte = val;
    }
    let got = (buf.len() as u32) ^ sum;
    if got == expected_crc {
        Ok(())
    } else {
        Err(PackError::CrcMismatch {
            expected: expected_crc,
            got,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct ElfLoad {
    va: u32,
    offset: u32,
    filesz: u32,
    memsz: u32,
}

struct ElfImage<'a> {
    bytes: &'a [u8],
    loads: Vec<ElfLoad>,
}

impl<'a> ElfImage<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, PackError> {
        if bytes.len() < 52 || &bytes[0..4] != b"\x7fELF" || bytes[4] != 1 || bytes[5] != 1 {
            return Err(PackError::Table(TableError::Malformed));
        }
        let u16_at = |at: usize| -> Option<u16> {
            let b = bytes.get(at..at + 2)?;
            Some(u16::from_le_bytes([b[0], b[1]]))
        };
        let u32_at = |at: usize| -> Option<u32> {
            let b = bytes.get(at..at + 4)?;
            Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let phoff = usize::try_from(u32_at(0x1c).ok_or(TableError::Malformed)?)
            .map_err(|_| TableError::Malformed)?;
        let phentsize = usize::from(u16_at(0x2a).ok_or(TableError::Malformed)?);
        let phnum = usize::from(u16_at(0x2c).ok_or(TableError::Malformed)?);
        if phentsize < 32 {
            return Err(PackError::Table(TableError::Malformed));
        }
        let mut loads = Vec::new();
        for index in 0..phnum {
            let at = phoff
                .checked_add(index.checked_mul(phentsize).ok_or(TableError::Malformed)?)
                .ok_or(TableError::Malformed)?;
            if u32_at(at).ok_or(TableError::Malformed)? == PT_LOAD {
                loads.push(ElfLoad {
                    offset: u32_at(at + 4).ok_or(TableError::Malformed)?,
                    va: u32_at(at + 8).ok_or(TableError::Malformed)?,
                    filesz: u32_at(at + 16).ok_or(TableError::Malformed)?,
                    memsz: u32_at(at + 20).ok_or(TableError::Malformed)?,
                });
            }
        }
        Ok(Self { bytes, loads })
    }

    fn read(&self, va: u32, len: usize) -> Option<&'a [u8]> {
        let len_u32 = u32::try_from(len).ok()?;
        let end = va.checked_add(len_u32)?;
        for load in &self.loads {
            let file_end = load.va.checked_add(load.filesz)?;
            if va >= load.va && end <= file_end {
                let offset = usize::try_from(load.offset.checked_add(va - load.va)?).ok()?;
                let slice_end = offset.checked_add(len)?;
                return self.bytes.get(offset..slice_end);
            }
        }
        None
    }

    fn is_zero_bss(&self, va: u32, len: usize) -> bool {
        let Some(len_u32) = u32::try_from(len).ok() else {
            return false;
        };
        let Some(end) = va.checked_add(len_u32) else {
            return false;
        };
        self.loads.iter().any(|load| {
            let Some(file_end) = load.va.checked_add(load.filesz) else {
                return false;
            };
            let Some(mem_end) = load.va.checked_add(load.memsz) else {
                return false;
            };
            va >= file_end && end <= mem_end
        })
    }

    fn read_u16(&self, va: u32) -> Option<u16> {
        let b = self.read(va, 2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }
}

/// Straight-line Thumb-2 state for running the stock `core1.blob` map initializer (`0x000f_aec0`
/// in CorOS 4.2.0) without executing any native code (C).
struct ThumbVm<'a> {
    elf: &'a ElfImage<'a>,
    regs: [u32; 16],
    dregs: [u64; 32],
    stack: Vec<u8>,
    epochs: Vec<u16>,
    epoch: u16,
    strings: HashMap<u32, String>,
    next_str_id: u32,
    captured_map: Option<(u32, u32)>,
}

impl<'a> ThumbVm<'a> {
    fn new(elf: &'a ElfImage<'a>) -> Self {
        let mut regs = [0u32; 16];
        regs[13] = STACK_BASE + (STACK_SIZE as u32) - 0x400;
        Self {
            elf,
            regs,
            dregs: [0u64; 32],
            stack: vec![0u8; STACK_SIZE],
            epochs: vec![0u16; STACK_SIZE],
            epoch: 1,
            strings: HashMap::new(),
            next_str_id: 0,
            captured_map: None,
        }
    }

    fn read_bytes(&self, pc: u32, addr: u32, dst: &mut [u8]) -> Result<(), PackError> {
        let len = dst.len();
        if let Some(off) = stack_offset(addr, len) {
            dst.copy_from_slice(&self.stack[off..off + len]);
            return Ok(());
        }
        if let Some(slice) = self.elf.read(addr, len) {
            dst.copy_from_slice(slice);
            return Ok(());
        }
        if self.elf.is_zero_bss(addr, len) {
            dst.fill(0);
            return Ok(());
        }
        Err(PackError::OutOfBounds {
            pc,
            address: addr,
            len,
        })
    }

    fn read_u32(&self, pc: u32, addr: u32) -> Result<u32, PackError> {
        let mut buf = [0u8; 4];
        self.read_bytes(pc, addr, &mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }

    fn read_u64(&self, pc: u32, addr: u32) -> Result<u64, PackError> {
        let mut buf = [0u8; 8];
        self.read_bytes(pc, addr, &mut buf)?;
        Ok(u64::from_le_bytes(buf))
    }

    fn write_bytes(&mut self, pc: u32, addr: u32, data: &[u8]) -> Result<(), PackError> {
        let Some(off) = stack_offset(addr, data.len()) else {
            return Err(PackError::OutOfBounds {
                pc,
                address: addr,
                len: data.len(),
            });
        };
        self.stack[off..off + data.len()].copy_from_slice(data);
        self.epochs[off..off + data.len()].fill(self.epoch);
        Ok(())
    }

    fn decrypt_metastring(&self, pc: u32, ptr: u32) -> Result<String, PackError> {
        let Some(off) = stack_offset(ptr, MIN_METASTRING_FLAG_OFFSET + 1) else {
            return Err(PackError::InvalidMetaString {
                pc,
                reason: "pointer outside virtual stack",
            });
        };
        let max_cand = MAX_METASTRING_SCAN.min(STACK_SIZE - 1 - off) & !3;
        let mut foff = None;
        let mut cand = max_cand;
        while cand >= MIN_METASTRING_FLAG_OFFSET {
            if self.epochs[off + cand] == self.epoch && self.stack[off + cand] == 1 {
                foff = Some(cand);
                break;
            }
            cand -= 4;
        }
        let Some(foff) = foff else {
            return Err(PackError::InvalidMetaString {
                pc,
                reason: "flag byte not found in current epoch",
            });
        };
        let loff = foff - LAYER_TABLE_BYTES;
        let mut buf = self.stack[off..off + loff].to_vec();
        let mut layers = [(0u8, 0u32, 0u32); 4];
        for (k, slot) in layers.iter_mut().enumerate() {
            let base = off + loff + k * 12;
            let key = self.stack[base];
            let mode = u32::from_le_bytes([
                self.stack[base + 4],
                self.stack[base + 5],
                self.stack[base + 6],
                self.stack[base + 7],
            ]);
            let cipher = u32::from_le_bytes([
                self.stack[base + 8],
                self.stack[base + 9],
                self.stack[base + 10],
                self.stack[base + 11],
            ]);
            *slot = (key, mode, cipher);
        }
        decode_metastring_layers(&mut buf, &layers)
            .map_err(|reason| PackError::InvalidMetaString { pc, reason })
    }

    fn run(&mut self, layout: PackLayout) -> Result<(), PackError> {
        let mut pc = layout.core1_init_start;
        let mut steps = 0usize;
        while pc != layout.core1_init_end {
            steps += 1;
            if steps > MAX_STEPS {
                return Err(PackError::StepLimit);
            }
            let hw1 = self.elf.read_u16(pc).ok_or(PackError::OutOfBounds {
                pc,
                address: pc,
                len: 2,
            })?;
            let is_32bit = matches!(hw1 >> 11, 0x1d..=0x1f);
            if !is_32bit {
                pc = self.step_t16(pc, hw1)?;
            } else {
                let hw2 = self
                    .elf
                    .read_u16(pc.wrapping_add(2))
                    .ok_or(PackError::OutOfBounds {
                        pc,
                        address: pc.wrapping_add(2),
                        len: 2,
                    })?;
                pc = self.step_t32(pc, hw1, hw2, layout)?;
            }
        }
        Ok(())
    }

    fn step_t16(&mut self, pc: u32, hw1: u16) -> Result<u32, PackError> {
        let mut next = pc.wrapping_add(2);
        if (hw1 & 0xf800) == 0x2000 {
            // MOVS Rd, #imm8
            let rd = usize::from((hw1 >> 8) & 7);
            self.regs[rd] = u32::from(hw1 & 0xff);
        } else if (hw1 & 0xf800) == 0x3000 {
            // ADDS Rd, #imm8
            let rd = usize::from((hw1 >> 8) & 7);
            self.regs[rd] = self.regs[rd].wrapping_add(u32::from(hw1 & 0xff));
        } else if (hw1 & 0xf800) == 0x3800 {
            // SUBS Rd, #imm8
            let rd = usize::from((hw1 >> 8) & 7);
            self.regs[rd] = self.regs[rd].wrapping_sub(u32::from(hw1 & 0xff));
        } else if (hw1 & 0xfe00) == 0x1c00 {
            // ADDS Rd, Rn, #imm3
            let rd = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let imm3 = u32::from((hw1 >> 6) & 7);
            self.regs[rd] = self.regs[rn].wrapping_add(imm3);
        } else if (hw1 & 0xfe00) == 0x1e00 {
            // SUBS Rd, Rn, #imm3
            let rd = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let imm3 = u32::from((hw1 >> 6) & 7);
            self.regs[rd] = self.regs[rn].wrapping_sub(imm3);
        } else if (hw1 & 0xfe00) == 0x1800 {
            // ADDS Rd, Rn, Rm
            let rd = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let rm = usize::from((hw1 >> 6) & 7);
            self.regs[rd] = self.regs[rn].wrapping_add(self.regs[rm]);
        } else if (hw1 & 0xff00) == 0x4600 {
            // MOV Rd, Rm
            let rd = usize::from(((hw1 >> 4) & 8) | (hw1 & 7));
            let rm = usize::from((hw1 >> 3) & 0xf);
            let val = if rm == 15 {
                pc.wrapping_add(4)
            } else {
                self.regs[rm]
            };
            self.regs[rd] = val;
        } else if (hw1 & 0xff00) == 0x4400 {
            // ADD Rd, Rm
            let rd = usize::from(((hw1 >> 4) & 8) | (hw1 & 7));
            let rm = usize::from((hw1 >> 3) & 0xf);
            let val = if rm == 15 {
                pc.wrapping_add(4)
            } else {
                self.regs[rm]
            };
            self.regs[rd] = self.regs[rd].wrapping_add(val);
        } else if (hw1 & 0xf800) == 0x4800 {
            // LDR Rt, [PC, #imm8*4]
            let rt = usize::from((hw1 >> 8) & 7);
            let imm = u32::from(hw1 & 0xff) << 2;
            let addr = (pc.wrapping_add(4) & !3).wrapping_add(imm);
            self.regs[rt] = self.read_u32(pc, addr)?;
        } else if (hw1 & 0xfe00) == 0x5800 {
            // LDR Rt, [Rn, Rm]
            let rt = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let rm = usize::from((hw1 >> 6) & 7);
            let addr = self.regs[rn].wrapping_add(self.regs[rm]);
            self.regs[rt] = self.read_u32(pc, addr)?;
        } else if (hw1 & 0xfe00) == 0x5000 {
            // STR Rt, [Rn, Rm]
            let rt = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let rm = usize::from((hw1 >> 6) & 7);
            let addr = self.regs[rn].wrapping_add(self.regs[rm]);
            self.write_bytes(pc, addr, &self.regs[rt].to_le_bytes())?;
        } else if (hw1 & 0xf800) == 0x6000 {
            // STR Rt, [Rn, #imm5*4]
            let rt = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let imm = u32::from((hw1 >> 6) & 0x1f) << 2;
            self.write_bytes(
                pc,
                self.regs[rn].wrapping_add(imm),
                &self.regs[rt].to_le_bytes(),
            )?;
        } else if (hw1 & 0xf800) == 0x6800 {
            // LDR Rt, [Rn, #imm5*4]
            let rt = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let imm = u32::from((hw1 >> 6) & 0x1f) << 2;
            self.regs[rt] = self.read_u32(pc, self.regs[rn].wrapping_add(imm))?;
        } else if (hw1 & 0xf800) == 0x7000 {
            // STRB Rt, [Rn, #imm5]
            let rt = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let imm = u32::from((hw1 >> 6) & 0x1f);
            self.write_bytes(pc, self.regs[rn].wrapping_add(imm), &[self.regs[rt] as u8])?;
        } else if (hw1 & 0xf800) == 0x8000 {
            // STRH Rt, [Rn, #imm5*2]
            let rt = usize::from(hw1 & 7);
            let rn = usize::from((hw1 >> 3) & 7);
            let imm = u32::from((hw1 >> 6) & 0x1f) << 1;
            self.write_bytes(
                pc,
                self.regs[rn].wrapping_add(imm),
                &(self.regs[rt] as u16).to_le_bytes(),
            )?;
        } else if (hw1 & 0xf800) == 0x9000 {
            // STR Rt, [SP, #imm8*4]
            let rt = usize::from((hw1 >> 8) & 7);
            let imm = u32::from(hw1 & 0xff) << 2;
            self.write_bytes(
                pc,
                self.regs[13].wrapping_add(imm),
                &self.regs[rt].to_le_bytes(),
            )?;
        } else if (hw1 & 0xf800) == 0x9800 {
            // LDR Rt, [SP, #imm8*4]
            let rt = usize::from((hw1 >> 8) & 7);
            let imm = u32::from(hw1 & 0xff) << 2;
            self.regs[rt] = self.read_u32(pc, self.regs[13].wrapping_add(imm))?;
        } else if (hw1 & 0xf800) == 0xa800 {
            // ADD Rd, SP, #imm8*4
            let rd = usize::from((hw1 >> 8) & 7);
            let imm = u32::from(hw1 & 0xff) << 2;
            self.regs[rd] = self.regs[13].wrapping_add(imm);
        } else if (hw1 & 0xff80) == 0xb080 {
            // SUB SP, SP, #imm7*4
            let imm = u32::from(hw1 & 0x7f) << 2;
            self.regs[13] = self.regs[13].wrapping_sub(imm);
        } else if (hw1 & 0xf800) == 0xe000 {
            // B imm11
            let imm = sign_extend(u32::from(hw1 & 0x7ff), 11) << 1;
            next = pc.wrapping_add(4).wrapping_add(imm as u32);
        } else {
            return Err(PackError::UnsupportedInstruction { pc, hw1, hw2: None });
        }
        Ok(next)
    }

    fn step_t32(
        &mut self,
        pc: u32,
        hw1: u16,
        hw2: u16,
        layout: PackLayout,
    ) -> Result<u32, PackError> {
        let mut next = pc.wrapping_add(4);
        if (hw1 & 0xf800) == 0xf000 && (hw2 & 0xd000) == 0xd000 {
            // BL target
            let target = decode_branch_target(pc, hw1, hw2);
            if target == layout.string_ctor_va {
                self.write_bytes(pc, self.regs[0], &self.regs[1].to_le_bytes())?;
            } else if target == layout.map_ctor_va {
                self.captured_map = Some((self.regs[1], self.regs[2]));
            } else {
                let text = self.decrypt_metastring(pc, self.regs[0])?;
                let fake = FAKE_STR_BASE.wrapping_add(self.next_str_id.wrapping_mul(4));
                self.next_str_id = self.next_str_id.wrapping_add(1);
                self.strings.insert(fake, text);
                self.regs[0] = fake;
                self.epoch = self.epoch.checked_add(1).ok_or(PackError::StepLimit)?;
            }
        } else if (hw1 & 0xf800) == 0xf000 && (hw2 & 0xd000) == 0x9000 {
            // B.W target
            next = decode_branch_target(pc, hw1, hw2);
        } else if (hw1 & 0xfbf0) == 0xf240 && (hw2 & 0x8000) == 0 {
            // MOVW Rd, #imm16
            let i = u32::from((hw1 >> 10) & 1);
            let imm4 = u32::from(hw1 & 0xf);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            self.regs[rd] = (imm4 << 12) | (i << 11) | (imm3 << 8) | imm8;
        } else if (hw1 & 0xfbf0) == 0xf2c0 && (hw2 & 0x8000) == 0 {
            // MOVT Rd, #imm16
            let i = u32::from((hw1 >> 10) & 1);
            let imm4 = u32::from(hw1 & 0xf);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            let top = (imm4 << 12) | (i << 11) | (imm3 << 8) | imm8;
            self.regs[rd] = (self.regs[rd] & 0xffff) | (top << 16);
        } else if (hw1 & 0xfbe0) == 0xf040 && (hw1 & 0xf) == 0xf && (hw2 & 0x8000) == 0 {
            // MOV.W Rd, #imm
            let i = u32::from((hw1 >> 10) & 1);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            self.regs[rd] = thumb_expand_imm(i, imm3, imm8);
        } else if (hw1 & 0xfbe0) == 0xf100 && (hw2 & 0x8000) == 0 {
            // ADD.W Rd, Rn, #imm
            let i = u32::from((hw1 >> 10) & 1);
            let rn = usize::from(hw1 & 0xf);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            self.regs[rd] = self.regs[rn].wrapping_add(thumb_expand_imm(i, imm3, imm8));
        } else if (hw1 & 0xfbe0) == 0xf1a0 && (hw2 & 0x8000) == 0 {
            // SUB.W Rd, Rn, #imm
            let i = u32::from((hw1 >> 10) & 1);
            let rn = usize::from(hw1 & 0xf);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            self.regs[rd] = self.regs[rn].wrapping_sub(thumb_expand_imm(i, imm3, imm8));
        } else if (hw1 & 0xfbf0) == 0xf200 && (hw2 & 0x8000) == 0 {
            // ADDW Rd, Rn, #imm12
            let i = u32::from((hw1 >> 10) & 1);
            let rn = usize::from(hw1 & 0xf);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            let imm12 = (i << 11) | (imm3 << 8) | imm8;
            self.regs[rd] = self.regs[rn].wrapping_add(imm12);
        } else if (hw1 & 0xfbf0) == 0xf2a0 && (hw2 & 0x8000) == 0 {
            // SUBW Rd, Rn, #imm12
            let i = u32::from((hw1 >> 10) & 1);
            let rn = usize::from(hw1 & 0xf);
            let imm3 = u32::from((hw2 >> 12) & 7);
            let rd = usize::from((hw2 >> 8) & 0xf);
            let imm8 = u32::from(hw2 & 0xff);
            let imm12 = (i << 11) | (imm3 << 8) | imm8;
            self.regs[rd] = self.regs[rn].wrapping_sub(imm12);
        } else if (hw1 & 0xffd0) == 0xe900 {
            // PUSH.W / STMDB Rn{!}, {regs}
            let rn = usize::from(hw1 & 0xf);
            let writeback = ((hw1 >> 5) & 1) != 0;
            let count = hw2.count_ones();
            let mut addr = self.regs[rn].wrapping_sub(count.wrapping_mul(4));
            if writeback {
                self.regs[rn] = addr;
            }
            for r in 0..16 {
                if ((hw2 >> r) & 1) != 0 {
                    self.write_bytes(pc, addr, &self.regs[r].to_le_bytes())?;
                    addr = addr.wrapping_add(4);
                }
            }
        } else if (hw1 & 0xffd0) == 0xe890 {
            // LDM.W Rn{!}, {regs}
            let rn = usize::from(hw1 & 0xf);
            let writeback = ((hw1 >> 5) & 1) != 0;
            let mut addr = self.regs[rn];
            for r in 0..16 {
                if ((hw2 >> r) & 1) != 0 {
                    self.regs[r] = self.read_u32(pc, addr)?;
                    addr = addr.wrapping_add(4);
                }
            }
            if writeback {
                self.regs[rn] = addr;
            }
        } else if (hw1 & 0xff7f) == 0xf85f {
            // LDR.W Rt, [PC, #+/-imm12]
            let add = ((hw1 >> 7) & 1) != 0;
            let rt = usize::from((hw2 >> 12) & 0xf);
            let imm12 = u32::from(hw2 & 0xfff);
            let base = pc.wrapping_add(4) & !3;
            let addr = if add {
                base.wrapping_add(imm12)
            } else {
                base.wrapping_sub(imm12)
            };
            self.regs[rt] = self.read_u32(pc, addr)?;
        } else if (hw1 & 0xff90) == 0xf880 {
            // STR{B,H,W}.W Rt, [Rn, #imm12]
            let size = (hw1 >> 5) & 3;
            let rn = usize::from(hw1 & 0xf);
            let rt = usize::from((hw2 >> 12) & 0xf);
            let imm12 = u32::from(hw2 & 0xfff);
            let addr = self.regs[rn].wrapping_add(imm12);
            self.store_sized(pc, addr, size, self.regs[rt], hw1, hw2)?;
        } else if (hw1 & 0xff90) == 0xf890 {
            // LDR.W Rt, [Rn, #imm12]
            let size = (hw1 >> 5) & 3;
            let rn = usize::from(hw1 & 0xf);
            let rt = usize::from((hw2 >> 12) & 0xf);
            let imm12 = u32::from(hw2 & 0xfff);
            let addr = self.regs[rn].wrapping_add(imm12);
            self.regs[rt] = self.load_sized(pc, addr, size, hw1, hw2)?;
        } else if (hw1 & 0xff90) == 0xf800 && (hw2 & 0x0800) == 0x0800 {
            // STR{B,H,W}.W Rt, [Rn, #+/-imm8] (pre/post/negative)
            let size = (hw1 >> 5) & 3;
            let rn = usize::from(hw1 & 0xf);
            let rt = usize::from((hw2 >> 12) & 0xf);
            let pre = ((hw2 >> 10) & 1) != 0;
            let add = ((hw2 >> 9) & 1) != 0;
            let writeback = ((hw2 >> 8) & 1) != 0;
            let imm8 = u32::from(hw2 & 0xff);
            let updated = if add {
                self.regs[rn].wrapping_add(imm8)
            } else {
                self.regs[rn].wrapping_sub(imm8)
            };
            let eff = if pre { updated } else { self.regs[rn] };
            self.store_sized(pc, eff, size, self.regs[rt], hw1, hw2)?;
            if writeback {
                self.regs[rn] = updated;
            }
        } else if (hw1 & 0xff90) == 0xf810 && (hw2 & 0x0800) == 0x0800 {
            // LDR.W Rt, [Rn, #+/-imm8] (pre/post/negative)
            let size = (hw1 >> 5) & 3;
            let rn = usize::from(hw1 & 0xf);
            let rt = usize::from((hw2 >> 12) & 0xf);
            let pre = ((hw2 >> 10) & 1) != 0;
            let add = ((hw2 >> 9) & 1) != 0;
            let writeback = ((hw2 >> 8) & 1) != 0;
            let imm8 = u32::from(hw2 & 0xff);
            let updated = if add {
                self.regs[rn].wrapping_add(imm8)
            } else {
                self.regs[rn].wrapping_sub(imm8)
            };
            let eff = if pre { updated } else { self.regs[rn] };
            self.regs[rt] = self.load_sized(pc, eff, size, hw1, hw2)?;
            if writeback {
                self.regs[rn] = updated;
            }
        } else if (hw1 & 0xff10) == 0xed10 && (hw2 & 0x0e00) == 0x0a00 && ((hw2 >> 8) & 1) == 1 {
            // VLDR Dd, [Rn, #+/-imm8*4]
            let add = ((hw1 >> 7) & 1) != 0;
            let d = usize::from((hw1 >> 6) & 1);
            let rn = usize::from(hw1 & 0xf);
            let vd = usize::from((hw2 >> 12) & 0xf);
            let imm = u32::from(hw2 & 0xff) << 2;
            let base = if rn == 15 {
                pc.wrapping_add(4) & !3
            } else {
                self.regs[rn]
            };
            let addr = if add {
                base.wrapping_add(imm)
            } else {
                base.wrapping_sub(imm)
            };
            self.dregs[(d << 4) | vd] = self.read_u64(pc, addr)?;
        } else if (hw1 & 0xff10) == 0xed00 && (hw2 & 0x0e00) == 0x0a00 && ((hw2 >> 8) & 1) == 1 {
            // VSTR Dd, [Rn, #+/-imm8*4]
            let add = ((hw1 >> 7) & 1) != 0;
            let d = usize::from((hw1 >> 6) & 1);
            let rn = usize::from(hw1 & 0xf);
            let vd = usize::from((hw2 >> 12) & 0xf);
            let imm = u32::from(hw2 & 0xff) << 2;
            let addr = if add {
                self.regs[rn].wrapping_add(imm)
            } else {
                self.regs[rn].wrapping_sub(imm)
            };
            let val = self.dregs[(d << 4) | vd];
            self.write_bytes(pc, addr, &val.to_le_bytes())?;
        } else if (hw1 & 0xef80) == 0xef80
            && (hw2 & 0x0010) == 0x0010
            && ((hw2 >> 8) & 0xf) == 0
            && ((hw2 >> 5) & 1) == 0
        {
            // VMOV.I32 Dd/Qd, #imm8
            let i = u64::from((hw1 >> 12) & 1);
            let d = usize::from((hw1 >> 6) & 1);
            let imm3 = u64::from(hw1 & 7);
            let vd = usize::from((hw2 >> 12) & 0xf);
            let q = ((hw2 >> 6) & 1) != 0;
            let imm4 = u64::from(hw2 & 0xf);
            let imm8 = (i << 7) | (imm3 << 4) | imm4;
            let val64 = (imm8 << 32) | imm8;
            let reg = (d << 4) | vd;
            self.dregs[reg] = val64;
            if q {
                let Some(hi) = self.dregs.get_mut(reg + 1) else {
                    return Err(PackError::UnsupportedInstruction {
                        pc,
                        hw1,
                        hw2: Some(hw2),
                    });
                };
                *hi = val64;
            }
        } else if (hw1 & 0xffb0) == 0xf900 && (hw2 & 0xf) == 0xf {
            // VST1.{32,64} {Dd[, Dd+1]}, [Rn]
            let d = usize::from((hw1 >> 6) & 1);
            let rn = usize::from(hw1 & 0xf);
            let vd = usize::from((hw2 >> 12) & 0xf);
            let typ = (hw2 >> 8) & 0xf;
            let reg = (d << 4) | vd;
            let addr = self.regs[rn];
            match typ {
                0x7 => {
                    let lo = self.dregs[reg];
                    self.write_bytes(pc, addr, &lo.to_le_bytes())?;
                }
                0xa => {
                    let lo = self.dregs[reg];
                    let Some(&hi) = self.dregs.get(reg + 1) else {
                        return Err(PackError::UnsupportedInstruction {
                            pc,
                            hw1,
                            hw2: Some(hw2),
                        });
                    };
                    let mut buf = [0u8; 16];
                    buf[..8].copy_from_slice(&lo.to_le_bytes());
                    buf[8..].copy_from_slice(&hi.to_le_bytes());
                    self.write_bytes(pc, addr, &buf)?;
                }
                _ => {
                    return Err(PackError::UnsupportedInstruction {
                        pc,
                        hw1,
                        hw2: Some(hw2),
                    });
                }
            }
        } else {
            return Err(PackError::UnsupportedInstruction {
                pc,
                hw1,
                hw2: Some(hw2),
            });
        }
        Ok(next)
    }

    fn store_sized(
        &mut self,
        pc: u32,
        addr: u32,
        size: u16,
        val: u32,
        hw1: u16,
        hw2: u16,
    ) -> Result<(), PackError> {
        match size {
            0 => self.write_bytes(pc, addr, &[val as u8]),
            1 => self.write_bytes(pc, addr, &(val as u16).to_le_bytes()),
            2 => self.write_bytes(pc, addr, &val.to_le_bytes()),
            _ => Err(PackError::UnsupportedInstruction {
                pc,
                hw1,
                hw2: Some(hw2),
            }),
        }
    }

    fn load_sized(
        &self,
        pc: u32,
        addr: u32,
        size: u16,
        hw1: u16,
        hw2: u16,
    ) -> Result<u32, PackError> {
        match size {
            2 => self.read_u32(pc, addr),
            _ => Err(PackError::UnsupportedInstruction {
                pc,
                hw1,
                hw2: Some(hw2),
            }),
        }
    }
}

fn extract_core1_index(
    elf: &ElfImage<'_>,
    layout: PackLayout,
) -> Result<HashMap<String, PackEntry>, PackError> {
    let mut vm = ThumbVm::new(elf);
    vm.run(layout)?;
    let Some((arr_ptr, count)) = vm.captured_map else {
        return Err(PackError::InvalidEntry {
            name: "core1".into(),
            reason: "map initializer did not commit an entry table",
        });
    };
    if count == 0 || count > 4096 {
        return Err(PackError::InvalidEntry {
            name: "core1".into(),
            reason: "unexpected entry count",
        });
    }
    let count_usize = usize::try_from(count).map_err(|_| PackError::InvalidEntry {
        name: "core1".into(),
        reason: "entry count exceeds usize",
    })?;
    let mut entries = HashMap::with_capacity(count_usize);
    let mut spans = Vec::with_capacity(count_usize);
    for i in 0..count {
        let base = arr_ptr
            .checked_add(i.checked_mul(16).ok_or(PackError::InvalidEntry {
                name: "core1".into(),
                reason: "table pointer overflow",
            })?)
            .ok_or(PackError::InvalidEntry {
                name: "core1".into(),
                reason: "table pointer overflow",
            })?;
        let str_ptr = vm.read_u32(layout.core1_init_end, base)?;
        let crc = vm.read_u32(layout.core1_init_end, base.wrapping_add(4))?;
        let size = vm.read_u32(layout.core1_init_end, base.wrapping_add(8))?;
        let offset = vm.read_u32(layout.core1_init_end, base.wrapping_add(12))?;
        let raw_name = vm.strings.get(&str_ptr).ok_or(PackError::InvalidEntry {
            name: format!("entry#{i}"),
            reason: "missing string pointer",
        })?;
        let Some(stem) = raw_name.strip_suffix("_blob.bin") else {
            return Err(PackError::InvalidEntry {
                name: raw_name.clone(),
                reason: "missing _blob.bin suffix",
            });
        };
        validate_blob_name(stem)?;
        if size == 0 {
            return Err(PackError::InvalidEntry {
                name: stem.to_owned(),
                reason: "zero-sized entry",
            });
        }
        if size > MAX_PACK_ENTRY_BYTES {
            return Err(PackError::EntryTooLarge {
                name: stem.to_owned(),
                size,
                limit: MAX_PACK_ENTRY_BYTES,
            });
        }
        let end = offset.checked_add(size).ok_or(PackError::InvalidEntry {
            name: stem.to_owned(),
            reason: "offset + size overflow",
        })?;
        let entry = PackEntry { offset, size, crc };
        if entries.insert(stem.to_owned(), entry).is_some() {
            return Err(PackError::DuplicateEntry(stem.to_owned()));
        }
        spans.push((offset, end));
    }
    spans.sort_unstable_by_key(|&(offset, _)| offset);
    for pair in spans.windows(2) {
        if pair[0].1 > pair[1].0 {
            return Err(PackError::InvalidEntry {
                name: "core1".into(),
                reason: "overlapping pack slices",
            });
        }
    }
    Ok(entries)
}

fn stack_offset(addr: u32, len: usize) -> Option<usize> {
    let off = usize::try_from(addr.checked_sub(STACK_BASE)?).ok()?;
    let end = off.checked_add(len)?;
    (end <= STACK_SIZE).then_some(off)
}

fn sign_extend(val: u32, bits: u32) -> i32 {
    let shift = 32 - bits;
    ((val << shift) as i32) >> shift
}

fn decode_branch_target(pc: u32, hw1: u16, hw2: u16) -> u32 {
    let s = u32::from((hw1 >> 10) & 1);
    let j1 = u32::from((hw2 >> 13) & 1);
    let j2 = u32::from((hw2 >> 11) & 1);
    let i1 = (!(j1 ^ s)) & 1;
    let i2 = (!(j2 ^ s)) & 1;
    let imm25 = (s << 24)
        | (i1 << 23)
        | (i2 << 22)
        | (u32::from(hw1 & 0x3ff) << 12)
        | (u32::from(hw2 & 0x7ff) << 1);
    pc.wrapping_add(4)
        .wrapping_add(sign_extend(imm25, 25) as u32)
}

fn thumb_expand_imm(i: u32, imm3: u32, imm8: u32) -> u32 {
    let imm12 = (i << 11) | (imm3 << 8) | imm8;
    if (imm12 >> 10) == 0 {
        return match (imm12 >> 8) & 3 {
            0 => imm8,
            1 => (imm8 << 16) | imm8,
            2 => (imm8 << 24) | (imm8 << 8),
            _ => (imm8 << 24) | (imm8 << 16) | (imm8 << 8) | imm8,
        };
    }
    let rot = (imm12 >> 7) & 0x1f;
    let val = 0x80 | (imm8 & 0x7f);
    val.rotate_right(rot)
}

/// Decodes the 4-layer ADVobfuscator `MetaString` payload (stock `0x183a70` in 4.2.0) (C).
fn decode_metastring_layers(
    buf: &mut [u8],
    layers: &[(u8, u32, u32); 4],
) -> Result<String, &'static str> {
    for &(key, mode, cipher) in layers.iter().rev() {
        let mut k = key;
        for byte in buf.iter_mut() {
            let b = *byte;
            *byte = match cipher {
                0 => b,
                1 => b.wrapping_sub(k),
                2 => b ^ k,
                3 => {
                    if (k as i8) < 0 {
                        b.rotate_left(u32::from(k.wrapping_neg() & 7))
                    } else {
                        b.rotate_right(u32::from(k & 7))
                    }
                }
                4 => b
                    .reverse_bits()
                    .rotate_left(u32::from(k.wrapping_add(1) & 7)),
                _ => return Err("unknown MetaString cipher"),
            };
            k = match mode {
                0 => k,
                1 => k.wrapping_add(1),
                2 => !k,
                3 => k.reverse_bits(),
                4 => k.rotate_right(4),
                _ => return Err("unknown MetaString key mode"),
            };
        }
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let text = std::str::from_utf8(&buf[..end]).map_err(|_| "non-UTF8 MetaString")?;
    if !text.is_ascii() {
        return Err("non-ASCII MetaString");
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_pack_entry(table: &[u8; 128], plain: &[u8]) -> (Vec<u8>, u32) {
        if plain.is_empty() {
            return (Vec::new(), 0);
        }
        let sum = plain
            .iter()
            .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)));
        let crc = (plain.len() as u32) ^ sum;
        let idx = (crc & 0x7f) as usize;
        let mut out = Vec::with_capacity(plain.len());
        let first_mask = (idx as u8).wrapping_mul(0x13).wrapping_add(0x27);
        out.push(plain[0] ^ first_mask ^ table[idx]);
        for i in 1..plain.len() {
            out.push(plain[i] ^ table[(idx + i) & 0x7f] ^ plain[i - 1]);
        }
        (out, crc)
    }

    #[test]
    fn decode_pack_entry_round_trips_and_checks_crc() {
        let mut table = [0u8; 128];
        for (i, byte) in table.iter_mut().enumerate() {
            *byte = (i as u8).wrapping_mul(37).wrapping_add(11);
        }
        let plain: Vec<u8> = (0..300u32)
            .map(|i| (i.wrapping_mul(19) ^ (i >> 3)) as u8)
            .collect();
        let (mut encoded, crc) = encode_pack_entry(&table, &plain);
        assert_ne!(encoded, plain);
        decode_pack_entry(&table, &mut encoded, crc).unwrap();
        assert_eq!(encoded, plain);

        let (mut bad, crc) = encode_pack_entry(&table, &plain);
        bad[17] ^= 1;
        assert!(matches!(
            decode_pack_entry(&table, &mut bad, crc),
            Err(PackError::CrcMismatch { .. })
        ));
    }

    #[test]
    fn decode_metastring_all_ciphers_and_modes() {
        let plain = b"test_model_blob.bin\0padding";
        let layers = [
            (0x3au8, 1u32, 1u32),
            (0x95u8, 2u32, 3u32),
            (0x5cu8, 3u32, 4u32),
            (0x71u8, 4u32, 2u32),
        ];
        // Encrypt in forward layer order (inverse of decode_metastring_layers).
        let mut buf = plain.to_vec();
        for &(key, mode, cipher) in &layers {
            let mut k = key;
            for byte in &mut buf {
                let b = *byte;
                *byte = match cipher {
                    0 => b,
                    1 => b.wrapping_add(k),
                    2 => b ^ k,
                    3 => {
                        if (k as i8) < 0 {
                            b.rotate_right(u32::from(k.wrapping_neg() & 7))
                        } else {
                            b.rotate_left(u32::from(k & 7))
                        }
                    }
                    4 => b
                        .rotate_right(u32::from(k.wrapping_add(1) & 7))
                        .reverse_bits(),
                    _ => unreachable!(),
                };
                k = match mode {
                    0 => k,
                    1 => k.wrapping_add(1),
                    2 => !k,
                    3 => k.reverse_bits(),
                    4 => k.rotate_right(4),
                    _ => unreachable!(),
                };
            }
        }
        let decoded = decode_metastring_layers(&mut buf, &layers).unwrap();
        assert_eq!(decoded, "test_model_blob.bin");
    }

    #[test]
    fn thumb_post_indexed_strb_updates_base_register() {
        // Minimal ELF with one PT_LOAD at VA 0 containing:
        // 0x100: strb.w r2, [r3], #4  (0xf803 0x2b04)
        let mut image = vec![0u8; 0x200];
        image[0..4].copy_from_slice(b"\x7fELF");
        image[4] = 1;
        image[5] = 1;
        image[0x1c..0x20].copy_from_slice(&0x34u32.to_le_bytes()); // e_phoff
        image[0x2a..0x2c].copy_from_slice(&32u16.to_le_bytes()); // e_phentsize
        image[0x2c..0x2e].copy_from_slice(&1u16.to_le_bytes()); // e_phnum
        image[0x34..0x38].copy_from_slice(&PT_LOAD.to_le_bytes());
        image[0x38..0x3c].copy_from_slice(&0u32.to_le_bytes()); // p_offset
        image[0x3c..0x40].copy_from_slice(&0u32.to_le_bytes()); // p_vaddr
        image[0x44..0x48].copy_from_slice(&0x200u32.to_le_bytes()); // p_filesz
        image[0x48..0x4c].copy_from_slice(&0x200u32.to_le_bytes()); // p_memsz
        image[0x100..0x102].copy_from_slice(&0xf803u16.to_le_bytes());
        image[0x102..0x104].copy_from_slice(&0x2b04u16.to_le_bytes());

        let elf = ElfImage::parse(&image).unwrap();
        let mut vm = ThumbVm::new(&elf);
        let addr = STACK_BASE + 0x100;
        vm.regs[2] = 0xab;
        vm.regs[3] = addr;
        let layout = PackLayout {
            decode_table_va: 0,
            core1_init_start: 0x100,
            core1_init_end: 0x104,
            string_ctor_va: 0,
            map_ctor_va: 0,
            diffs_entry_vas: [0; 3],
        };
        vm.run(layout).unwrap();
        assert_eq!(vm.stack[0x100], 0xab);
        assert_eq!(vm.regs[3], addr + 4);
    }

    /// Verifies runtime pack index extraction and `decode_pack_entry` against a real CorOS
    /// 4.2.0 `ZenUI` and `core{1..4}.blob` directory kept outside the repository.
    #[test]
    #[ignore = "needs TETRAD_ZENUI_420 and TETRAD_BLOBS_420 pointing to stock 4.2.0 files"]
    fn stock_4_2_0_packs_extract_and_decode_cleanly() {
        use std::fs;
        use std::path::PathBuf;

        let zenui_path = PathBuf::from(std::env::var_os("TETRAD_ZENUI_420").unwrap());
        let blobs_dir = PathBuf::from(std::env::var_os("TETRAD_BLOBS_420").unwrap());
        let zenui = HashedZenUi::from(fs::read(zenui_path).unwrap());
        let profile = tetrad_firmware::Firmware::V4_2_0.profile().unwrap();
        let index = PackIndex::load_for(&zenui, profile)
            .unwrap()
            .expect("4.2.0 uses CorePacks");
        assert_eq!(index.core1_len(), 386);

        let core1 = fs::read(blobs_dir.join("core1.blob")).unwrap();
        let mut covered = 0usize;
        for (name, entry) in index.core1_entries() {
            let start = entry.offset as usize;
            let end = start + entry.size as usize;
            let mut slice = core1[start..end].to_vec();
            index
                .decode_entry(&mut slice, entry.crc)
                .unwrap_or_else(|e| panic!("core1 entry {name} failed: {e}"));
            covered += slice.len();
        }
        assert_eq!(covered, core1.len());

        for (core, file) in [
            (DspCore::Core1, "core2.blob"),
            (DspCore::Core2, "core3.blob"),
            (DspCore::Core3, "core4.blob"),
        ] {
            let entry = index.diffs_entry(core).unwrap();
            let mut bytes = fs::read(blobs_dir.join(file)).unwrap();
            assert_eq!(bytes.len(), entry.size as usize);
            index
                .decode_entry(&mut bytes, entry.crc)
                .unwrap_or_else(|e| panic!("{file} failed: {e}"));
        }
    }
}
