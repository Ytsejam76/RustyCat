//! Extraction of the data segment from the original `cat.exe`.
//!
//! Shared by the game ([`crate::game_data`]) and by `build.rs`, which uses it
//! to embed the data segment when the `embed-game-data` feature is on. It
//! depends on nothing but `std` for that reason.

#![allow(dead_code)] // build.rs uses only part of it

/// Size of the data segment image, in bytes.
pub const DS_SIZE: usize = 0x7130;

/// DS is loaded 0x10 paragraphs (0x100 bytes) past the start of the load image.
const DS_IMAGE_OFFSET: usize = 0x100;

/// FNV-1a 64 of the data segment of the supported `cat.exe`.
const DS_FNV1A64: u64 = 0x55fa_c9b4_9760_244f;

/// The data segment of `exe` (the contents of `cat.exe`), checked against the
/// supported release.
pub fn extract(exe: &[u8]) -> Result<Vec<u8>, String> {
    if exe.len() < 0x1C || &exe[..2] != b"MZ" {
        return Err("not an MZ executable".into());
    }
    let header_paragraphs = u16::from_le_bytes([exe[0x08], exe[0x09]]) as usize;
    let start = header_paragraphs * 16 + DS_IMAGE_OFFSET;
    let end = start + DS_SIZE;
    if exe.len() < end {
        return Err(format!(
            "executable too short ({} bytes, need at least {end})",
            exe.len()
        ));
    }
    let bytes = exe[start..end].to_vec();
    check(&bytes)?;
    Ok(bytes)
}

/// Whether `ds` is the data segment of the supported release.
pub fn check(ds: &[u8]) -> Result<(), String> {
    if ds.len() != DS_SIZE {
        return Err(format!(
            "data segment is {} bytes, expected {DS_SIZE}",
            ds.len()
        ));
    }
    let hash = fnv1a64(ds);
    if hash != DS_FNV1A64 {
        return Err(format!(
            "unsupported cat.exe version (data segment hash {hash:#018x})"
        ));
    }
    Ok(())
}

fn fnv1a64(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}
