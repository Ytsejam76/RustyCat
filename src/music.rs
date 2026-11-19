//! Title music, read from the original data segment.

use crate::game_data::ds;

/// DS:5324 — PIT divisor per note (52 words). Sheet bytes are byte offsets
/// into this table, so each note is an even value.
pub(crate) const NOTE_DIVISORS: usize = 0x5324;

/// Number of entries in [`NOTE_DIVISORS`].
pub(crate) const NOTE_DIVISOR_COUNT: usize = 52;

/// DS:538C — title melody.
const MAIN_MELODY: usize = 0x538C;

/// Sheet terminator.
pub(crate) const NOTE_END_MARKER: u8 = 0x66;

/// The title melody, up to and including its end marker.
pub(crate) fn main_melody() -> &'static [u8] {
    let sheet = &ds()[MAIN_MELODY..];
    let len = sheet
        .iter()
        .position(|&b| b == NOTE_END_MARKER)
        .map_or(sheet.len(), |p| p + 1);
    &sheet[..len]
}

/// PIT divisor for a sheet byte (a byte offset into [`NOTE_DIVISORS`]),
/// or `None` if it is outside the table.
pub(crate) fn note_divisor(note: u8) -> Option<u16> {
    let note = usize::from(note);
    (note / 2 < NOTE_DIVISOR_COUNT).then(|| ds().peek_16(NOTE_DIVISORS + note))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::load_for_tests;

    #[test]
    fn melody_is_terminated_and_in_range() {
        if !load_for_tests() {
            eprintln!("cat.exe not found; skipping");
            return;
        }
        let melody = main_melody();
        assert_eq!(melody.len(), 846);
        assert_eq!(*melody.last().unwrap(), NOTE_END_MARKER);
        for &n in &melody[..melody.len() - 1] {
            assert_eq!(n % 2, 0);
            assert!(note_divisor(n).is_some());
        }
        assert_eq!(note_divisor(2 * NOTE_DIVISOR_COUNT as u8), None);
        assert_eq!(note_divisor(2), Some(384));
    }
}
