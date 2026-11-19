//! Runtime access to the original game's data segment.
//!
//! RustyCat ships no original game data. The sprites, tables, strings and music
//! are read at startup from the user's own copy of `cat.exe` and exposed through
//! [`ds()`], addressed by the same `DS:xxxx` offsets used in the disassembly
//! (see `MEMORY_MAP.md`).

use anyhow::{Context, Result, bail, ensure};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Size of the data segment image, in bytes.
pub const DS_SIZE: usize = 0x7130;

/// DS is loaded 0x10 paragraphs (0x100 bytes) past the start of the load image.
const DS_IMAGE_OFFSET: usize = 0x100;

/// FNV-1a 64 of the data segment of the supported `cat.exe`.
const DS_FNV1A64: u64 = 0x55fa_c9b4_9760_244f;

/// Conventional file name of the original executable.
pub const EXE_NAME: &str = "cat.exe";

static DS: OnceLock<DataSegment> = OnceLock::new();

/// The original data segment, readable as bytes or as little-endian words at
/// any byte address (even or odd).
pub struct DataSegment {
    bytes: Vec<u8>,
    /// Word view starting at DS:0000.
    words_even: Vec<u16>,
    /// Word view starting at DS:0001 (the original blits from odd addresses too).
    words_odd: Vec<u16>,
}

impl DataSegment {
    /// Extract and validate the data segment from the contents of `cat.exe`.
    pub fn from_exe(exe: &[u8]) -> Result<Self> {
        ensure!(exe.len() >= 0x1C && &exe[..2] == b"MZ", "not an MZ executable");

        let header_paragraphs = u16::from_le_bytes([exe[0x08], exe[0x09]]) as usize;
        let start = header_paragraphs * 16 + DS_IMAGE_OFFSET;
        let end = start + DS_SIZE;
        ensure!(
            exe.len() >= end,
            "executable too short ({} bytes, need at least {end})",
            exe.len()
        );

        let bytes = exe[start..end].to_vec();
        let hash = fnv1a64(&bytes);
        if hash != DS_FNV1A64 {
            bail!("unsupported cat.exe version (data segment hash {hash:#018x})");
        }

        Ok(Self::from_bytes(bytes))
    }

    fn from_bytes(bytes: Vec<u8>) -> Self {
        let words = |b: &[u8]| {
            b.chunks_exact(2)
                .map(|w| u16::from_le_bytes([w[0], w[1]]))
                .collect::<Vec<_>>()
        };
        Self {
            words_even: words(&bytes),
            words_odd: words(&bytes[1..]),
            bytes,
        }
    }

    /// Little-endian word at byte address `addr`.
    #[inline]
    pub fn peek_16(&self, addr: usize) -> u16 {
        u16::from_le_bytes([self.bytes[addr], self.bytes[addr + 1]])
    }

    /// Words starting at byte address `addr` up to the end of the segment.
    #[inline]
    pub fn words_at(&self, addr: usize) -> &[u16] {
        if addr.is_multiple_of(2) {
            &self.words_even[addr / 2..]
        } else {
            &self.words_odd[addr / 2..]
        }
    }

    /// NUL-terminated ASCII string at byte address `addr`.
    pub fn c_str(&self, addr: usize) -> &str {
        let bytes = &self.bytes[addr..];
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        std::str::from_utf8(&bytes[..len]).unwrap_or("")
    }

    /// `len` words starting at byte address `addr`.
    #[inline]
    pub fn words(&self, addr: usize, len: usize) -> &[u16] {
        &self.words_at(addr)[..len]
    }
}

impl Deref for DataSegment {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

/// Table of bytes at a DS address, indexed like the original code does.
#[derive(Debug, Clone, Copy)]
pub struct ByteTable(pub u16);

impl ByteTable {
    #[inline]
    pub fn get(self, idx: usize) -> u8 {
        ds()[self.0 as usize + idx]
    }
}

/// Table of little-endian words at a DS address, indexed like the original code does.
#[derive(Debug, Clone, Copy)]
pub struct WordTable(pub u16);

impl WordTable {
    #[inline]
    pub fn get(self, idx: usize) -> u16 {
        ds().peek_16(self.0 as usize + idx * 2)
    }
}

/// The loaded data segment.
///
/// # Panics
/// If [`init`] has not succeeded yet.
#[inline]
pub fn ds() -> &'static DataSegment {
    DS.get()
        .expect("game data not loaded: call game_data::init() before starting the game")
}

/// Whether the data segment has been loaded.
pub fn is_loaded() -> bool {
    DS.get().is_some()
}

/// Load the data segment from the executable at `path`. Later calls are no-ops.
pub fn init(path: &Path) -> Result<()> {
    if is_loaded() {
        return Ok(());
    }
    let exe = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let ds = DataSegment::from_exe(&exe).with_context(|| format!("loading {}", path.display()))?;
    let _ = DS.set(ds);
    Ok(())
}

/// Candidate locations for `cat.exe`, in priority order: the explicit path
/// (CLI or config), `$RUSTYCAT_EXE`, the working directory, and next to the
/// running binary.
pub fn candidate_paths(explicit: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = explicit.to_vec();
    if let Some(p) = std::env::var_os("RUSTYCAT_EXE") {
        paths.push(p.into());
    }
    paths.push(PathBuf::from(EXE_NAME));
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
    {
        paths.push(dir.join(EXE_NAME));
    }
    paths
}

/// Try each candidate path in turn and load the first one that exists.
pub fn init_from_candidates(explicit: &[PathBuf]) -> Result<PathBuf> {
    let candidates = candidate_paths(explicit);
    for path in &candidates {
        if path.is_file() {
            init(path)?;
            return Ok(path.clone());
        }
    }
    let tried = candidates
        .iter()
        .map(|p| format!("  {}", p.display()))
        .collect::<Vec<_>>()
        .join("\n");
    bail!(
        "could not find the original {EXE_NAME}. RustyCat needs your own copy of the game.\n\
         Pass --exe <path>, set RUSTYCAT_EXE, set game_exe in the config file, or place it in the working directory.\n\
         Tried:\n{tried}"
    )
}

fn fnv1a64(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Test helper: load `cat.exe` from the crate root if present.
#[cfg(test)]
pub(crate) fn load_for_tests() -> bool {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(EXE_NAME);
    path.is_file() && init(&path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_and_even_word_views() {
        let ds = DataSegment::from_bytes((0u8..8).collect());
        assert_eq!(ds.words(0, 2), &[0x0100, 0x0302]);
        assert_eq!(ds.words(1, 2), &[0x0201, 0x0403]);
        assert_eq!(ds.peek_16(3), 0x0403);
    }

    #[test]
    fn rejects_non_mz() {
        assert!(DataSegment::from_exe(&[0u8; 64]).is_err());
    }

    #[test]
    fn loads_real_exe_when_present() {
        if !load_for_tests() {
            eprintln!("cat.exe not found; skipping");
            return;
        }
        assert_eq!(ds().len(), DS_SIZE);
    }
}
