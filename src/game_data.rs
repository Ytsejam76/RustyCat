//! Runtime access to the original game's data segment.
//!
//! RustyCat ships no original game data. The sprites, tables, strings and music
//! are read at startup from the user's own copy of `cat.exe` and exposed through
//! [`ds()`], addressed by the same `DS:xxxx` offsets used in the disassembly
//! (see `MEMORY_MAP.md`).
//!
//! Built with the `embed-game-data` feature, the binary carries the data
//! segment itself, taken from `cat.exe` at compile time by `build.rs`. Such a
//! binary contains the original data and must not be distributed.

use anyhow::{Context, Result, anyhow, bail};
use std::fmt;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[path = "ds_image.rs"]
mod ds_image;

pub use ds_image::DS_SIZE;

/// The data segment embedded at compile time (`embed-game-data` feature).
#[cfg(feature = "embed-game-data")]
static EMBEDDED_DS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cat_ds.bin"));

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
        let bytes = ds_image::extract(exe).map_err(|e| anyhow!(e))?;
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

/// Where the game data came from.
#[derive(Debug, Clone)]
pub enum DataSource {
    /// Read at startup from this `cat.exe`.
    File(PathBuf),
    /// Embedded in the binary at compile time.
    Embedded,
}

impl fmt::Display for DataSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataSource::File(path) => write!(f, "{}", path.display()),
            DataSource::Embedded => write!(f, "the data embedded in this build"),
        }
    }
}

/// Load the data segment embedded at compile time, if this build has one.
/// Later calls are no-ops.
pub fn init_embedded() -> Result<bool> {
    #[cfg(feature = "embed-game-data")]
    {
        if !is_loaded() {
            ds_image::check(EMBEDDED_DS).map_err(|e| anyhow!("embedded game data: {e}"))?;
            let _ = DS.set(DataSegment::from_bytes(EMBEDDED_DS.to_vec()));
        }
        Ok(true)
    }
    #[cfg(not(feature = "embed-game-data"))]
    Ok(false)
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
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        paths.push(dir.join(EXE_NAME));
    }
    paths
}

/// Load the game data: from an explicitly given `cat.exe` (CLI or config) if
/// it exists, else from the data embedded in this build if it has some, else
/// from the first candidate path that exists.
pub fn init_from_candidates(explicit: &[PathBuf]) -> Result<DataSource> {
    if let Some(path) = explicit.iter().find(|p| p.is_file()) {
        init(path)?;
        return Ok(DataSource::File(path.clone()));
    }
    if init_embedded()? {
        return Ok(DataSource::Embedded);
    }
    let candidates = candidate_paths(explicit);
    for path in &candidates {
        if path.is_file() {
            init(path)?;
            return Ok(DataSource::File(path.clone()));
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

/// Test helper: load `cat.exe` from the crate root if present, or the data
/// embedded in this build.
#[cfg(test)]
pub(crate) fn load_for_tests() -> bool {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(EXE_NAME);
    (path.is_file() && init(&path).is_ok()) || init_embedded().unwrap_or(false)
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

    #[cfg(feature = "embed-game-data")]
    #[test]
    fn embedded_data_is_the_supported_release() {
        assert!(ds_image::check(EMBEDDED_DS).is_ok());
        assert!(init_embedded().unwrap());
        assert_eq!(ds().len(), DS_SIZE);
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
