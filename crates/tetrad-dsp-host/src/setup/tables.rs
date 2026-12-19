//! Stock driver tables by ZenUI virtual address. The repository holds no
//! table bytes: the platform reads them from the device's own ZenUI.
//!
//! Every [`Segment`] names its data by the CorOS 4.1.0 VA (the site VA, a stable
//! id). [`ElfTables`] accepts only the ZenUI of the running build
//! (`tetrad_firmware::running()`, by SHA-256) and reads each site at that build's VA
//! (`tetrad_firmware::ZenUiVas`), in pieces where the build split it. [`check_zenui_vas`]
//! proves before start-up that the build has a VA for every byte of every site. A
//! [`HashedZenUi`] carries its digest, so the platform hashes the image once per boot.

use std::io::Read;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use tetrad_firmware::{Profile, ZenUiVas};

/// One `memcpy` source in a driver constructor. `va` is the site VA (CorOS 4.1.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub va: u32,
    pub len: u32,
}

/// The 57-byte seed of the kernel, `moduleReport.xml` and media ciphers (`0x009f4bbc`
/// immediates; .rodata copy at this VA).
pub const CIPHER_SEED: StockPayload = StockPayload::new(&[Segment {
    va: 0x0141_1478,
    len: tetrad_media::factory::SEED_LEN as u32,
}]);

/// Every site the platform reads from ZenUI by VA: the driver payloads
/// ([`super::drivers::stock_payloads`]), the media tables and [`CIPHER_SEED`].
pub fn zenui_reads() -> impl Iterator<Item = StockPayload> {
    super::drivers::stock_payloads()
        .chain(super::drivers::media::payloads())
        .chain([CIPHER_SEED])
}

/// Whether `profile` has a ZenUI VA for every site of [`zenui_reads`]. Call it before
/// `tetrad_firmware::select`; a build that fails must not run.
pub fn check_zenui_vas(profile: &Profile) -> Result<(), TableError> {
    let vas = profile.zenui.vas;
    zenui_reads()
        .flat_map(|payload| payload.segments().iter().copied())
        .try_for_each(|segment| relocate(vas, segment).map(drop))
}

/// The pieces of the segment at their VAs in the build of `vas`, in order.
fn relocate(vas: ZenUiVas, segment: Segment) -> Result<impl Iterator<Item = Segment>, TableError> {
    let pieces = vas
        .pieces(segment.va, segment.len)
        .ok_or(TableError::Unrelocated {
            va: segment.va,
            len: segment.len,
        })?;
    Ok(pieces.into_iter().map(|piece| Segment {
        va: piece.to,
        len: piece.len,
    }))
}

/// A constructor payload: its segments concatenated in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockPayload(&'static [Segment]);

impl StockPayload {
    pub const fn new(segments: &'static [Segment]) -> Self {
        Self(segments)
    }
    pub const fn segments(self) -> &'static [Segment] {
        self.0
    }
    pub fn len(self) -> usize {
        self.0.iter().map(|segment| segment.len as usize).sum()
    }
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum TableError {
    #[error("not the ZenUI ELF of the running CorOS build")]
    WrongImage,
    #[error("malformed ELF program headers")]
    Malformed,
    /// Not file-backed, or not kept by [`ElfTables::keeping`].
    #[error("{len:#x} bytes at VA {va:#x} are not available")]
    Unmapped { va: u32, len: u32 },
    /// No stock tables were loaded (no `/opt/neuraldsp/ZenUI`).
    #[error("no stock tables are loaded")]
    Absent,
    /// The running build has no VA for this site ([`check_zenui_vas`]).
    #[error("{len:#x} bytes at site VA {va:#x} have no VA in the running build")]
    Unrelocated { va: u32, len: u32 },
}

/// Source of stock table bytes.
pub trait StockTables {
    fn read(&self, payload: StockPayload) -> Result<Vec<u8>, TableError>;
}

/// Tables that may be absent: every read fails with [`TableError::Absent`].
impl<T: StockTables + ?Sized> StockTables for Option<&T> {
    fn read(&self, payload: StockPayload) -> Result<Vec<u8>, TableError> {
        self.ok_or(TableError::Absent)?.read(payload)
    }
}

/// A ZenUI image and its SHA-256. Each constructor ([`From<Vec<u8>>`], [`HashedZenUi::read`])
/// hashes the bytes, and nothing can change them after, so [`ElfTables::new`] compares this
/// digest with the running build instead of hashing again. Clones share the bytes.
#[derive(Clone)]
pub struct HashedZenUi {
    image: Arc<Vec<u8>>,
    sha256: [u8; 32],
}

impl HashedZenUi {
    /// Bytes read and hashed per step of [`Self::read`].
    const CHUNK: u64 = 256 * 1024;

    /// Reads the image from `reader` and hashes it one chunk at a time, as the chunks arrive:
    /// the kernel reads ahead while a chunk is hashed. A read of the whole file before the hash
    /// leaves the CPU idle during the read and the storage idle during the hash (22 MB on the
    /// unit). `size` is the expected length, for one allocation; it is only a hint. The bytes
    /// and the digest are those of [`From<Vec<u8>>`] of the same bytes.
    pub fn read(mut reader: impl Read, size: usize) -> std::io::Result<Self> {
        let mut image = Vec::with_capacity(size);
        let mut hasher = Sha256::new();
        loop {
            let start = image.len();
            if (&mut reader).take(Self::CHUNK).read_to_end(&mut image)? == 0 {
                break;
            }
            hasher.update(&image[start..]);
        }
        Ok(Self {
            image: Arc::new(image),
            sha256: hasher.finalize().into(),
        })
    }

    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }

    pub fn bytes(&self) -> &[u8] {
        &self.image
    }
}

impl From<Vec<u8>> for HashedZenUi {
    /// Hashes `image` (about 1 s for the 22 MB ZenUI on the unit).
    fn from(image: Vec<u8>) -> Self {
        let sha256 = Sha256::digest(&image).into();
        Self {
            image: Arc::new(image),
            sha256,
        }
    }
}

impl std::fmt::Debug for HashedZenUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HashedZenUi")
            .field("bytes", &self.image.len())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
struct Load {
    va: u32,
    offset: u32,
    file_bytes: u32,
}

/// The ZenUI ELF of the running build in memory, read through its `PT_LOAD`
/// headers, or only the ranges it keeps ([`Self::keeping`]). Reads take site VAs.
pub struct ElfTables {
    image: Arc<Vec<u8>>,
    loads: Vec<Load>,
    vas: ZenUiVas,
}

impl std::fmt::Debug for ElfTables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElfTables")
            .field("bytes", &self.image.len())
            .field("loads", &self.loads)
            .finish()
    }
}

const PT_LOAD: u32 = 1;

impl ElfTables {
    /// The driver tables only ([`super::drivers::stock_payloads`], about
    /// 7.3 MB instead of the 22 MB image). Use this for the long-lived
    /// table that [`crate::session::DspSession::run_setup`] reads.
    pub fn drivers(image: impl Into<HashedZenUi>) -> Result<Self, TableError> {
        Self::keeping(image, super::drivers::stock_payloads())
    }

    /// Checks the image, then keeps only the bytes of `payloads` (merged
    /// ranges); other reads fail with [`TableError::Unmapped`].
    pub fn keeping(
        image: impl Into<HashedZenUi>,
        payloads: impl IntoIterator<Item = StockPayload>,
    ) -> Result<Self, TableError> {
        Self::new(image)?.keep(payloads)
    }

    /// Only the bytes of `payloads` of this image (merged ranges).
    pub(crate) fn keep(
        self,
        payloads: impl IntoIterator<Item = StockPayload>,
    ) -> Result<Self, TableError> {
        let full = self;
        let mut segments = Vec::new();
        for payload in payloads {
            for &segment in payload.segments() {
                segments.extend(relocate(full.vas, segment)?);
            }
        }
        segments.sort_by_key(|segment| segment.va);
        let end = |segment: &Segment| u64::from(segment.va) + u64::from(segment.len);
        let mut merged: Vec<Segment> = Vec::new();
        for segment in segments {
            match merged.last_mut() {
                Some(last) if u64::from(segment.va) <= end(last) => {
                    last.len = (end(last).max(end(&segment)) - u64::from(last.va)) as u32;
                }
                _ => merged.push(segment),
            }
        }
        let mut image = Vec::new();
        let mut loads = Vec::with_capacity(merged.len());
        for segment in merged {
            loads.push(Load {
                va: segment.va,
                offset: image.len() as u32,
                file_bytes: segment.len,
            });
            image.extend_from_slice(full.mapped(segment)?);
        }
        Ok(Self {
            image: Arc::new(image),
            loads,
            vas: full.vas,
        })
    }

    /// The whole image, checked by its digest against the running build (a `Vec<u8>` is
    /// hashed first); fine for one-off reads.
    pub fn new(image: impl Into<HashedZenUi>) -> Result<Self, TableError> {
        Self::of_build(image, tetrad_firmware::running())
    }

    /// The whole image, checked by its digest against `profile`, read with its site map.
    pub(crate) fn of_build(
        image: impl Into<HashedZenUi>,
        profile: &Profile,
    ) -> Result<Self, TableError> {
        let HashedZenUi { image, sha256 } = image.into();
        if sha256 != profile.firmware.identity().zenui_sha256 {
            return Err(TableError::WrongImage);
        }
        let u16_at = |at: usize| {
            image
                .get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
        };
        let u32_at = |at: usize| {
            image
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let header = (|| {
            let phoff = usize::try_from(u32_at(0x1c)?).ok()?;
            let entry = usize::from(u16_at(0x2a)?);
            let count = usize::from(u16_at(0x2c)?);
            let mut loads = Vec::new();
            for index in 0..count {
                let at = phoff.checked_add(index.checked_mul(entry)?)?;
                if u32_at(at)? == PT_LOAD {
                    loads.push(Load {
                        offset: u32_at(at + 4)?,
                        va: u32_at(at + 8)?,
                        file_bytes: u32_at(at + 16)?,
                    });
                }
            }
            Some(loads)
        })();
        let loads = header.ok_or(TableError::Malformed)?;
        Ok(Self {
            image,
            loads,
            vas: profile.zenui.vas,
        })
    }

    /// No bytes: every read fails with [`TableError::Unmapped`].
    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Self {
            image: Arc::default(),
            loads: Vec::new(),
            vas: ZenUiVas::Canonical,
        }
    }

    /// `bytes` mapped at build VA `base`, with the site map `vas`; no hash check.
    #[cfg(test)]
    pub(crate) fn flat(base: u32, bytes: Vec<u8>, vas: ZenUiVas) -> Self {
        let loads = vec![Load {
            va: base,
            offset: 0,
            file_bytes: bytes.len() as u32,
        }];
        Self {
            image: Arc::new(bytes),
            loads,
            vas,
        }
    }

    /// The bytes of a segment at its VA in this build (already relocated).
    fn mapped(&self, segment: Segment) -> Result<&[u8], TableError> {
        let unmapped = TableError::Unmapped {
            va: segment.va,
            len: segment.len,
        };
        let load = self
            .loads
            .iter()
            .find(|load| {
                segment.va >= load.va
                    && u64::from(segment.va) + u64::from(segment.len)
                        <= u64::from(load.va) + u64::from(load.file_bytes)
            })
            .ok_or(unmapped.clone())?;
        // Checked: `usize` is 32-bit on the unit and the header values are file data.
        let start = (load.offset.checked_add(segment.va - load.va))
            .and_then(|start| usize::try_from(start).ok());
        let range = start.and_then(|start| Some(start..start.checked_add(segment.len as usize)?));
        range
            .and_then(|range| self.image.get(range))
            .ok_or(unmapped)
    }
}

impl StockTables for ElfTables {
    fn read(&self, payload: StockPayload) -> Result<Vec<u8>, TableError> {
        let mut bytes = Vec::with_capacity(payload.len());
        for &segment in payload.segments() {
            for piece in relocate(self.vas, segment)? {
                bytes.extend_from_slice(self.mapped(piece)?);
            }
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::HashedZenUi;

    /// A reader that gives at most 1000 bytes per call, as a pipe or a slow file can.
    struct Short<'a>(&'a [u8]);

    impl std::io::Read for Short<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.0.len()).min(1000);
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    /// The chunked read gives the bytes and the digest of a hash of the whole image: empty,
    /// at and next to the chunk edges, with a wrong size hint and with short reads.
    #[test]
    fn a_chunked_read_hashes_the_same_bytes() {
        let chunk = HashedZenUi::CHUNK as usize;
        for len in [0, 1, chunk - 1, chunk, chunk + 1, 3 * chunk + 17] {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 31 % 251) as u8).collect();
            let whole = HashedZenUi::from(bytes.clone());
            for size in [len, 0, len / 2, len + 5] {
                let read = HashedZenUi::read(&bytes[..], size).unwrap();
                assert_eq!(read.bytes(), &bytes[..]);
                assert_eq!(read.sha256(), whole.sha256());
            }
            let short = HashedZenUi::read(Short(&bytes), len).unwrap();
            assert_eq!(short.bytes(), &bytes[..]);
            assert_eq!(short.sha256(), whole.sha256());
        }
    }
}
