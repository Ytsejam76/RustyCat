use crate::constants::{self, IBM_SYNSOFT_POSITION, IBM_SYNSOFT_PTRS};
use crate::game_data::{WordTable, ds};
use crate::types::{BlockDesc, MemoryBlock, MemoryReference};

pub(crate) struct ScreenElement {
    pub(crate) screen_offset: usize,
    pub(crate) source: MemoryReference,
}

impl ScreenElement {
    const fn new(screen_offset: usize, source: MemoryReference) -> Self {
        Self {
            screen_offset,
            source,
        }
    }
}

#[macro_export]
macro_rules! screen_element {
    ($screen_off:expr, $src_off:expr, $w:expr, $h:expr $(,)?) => {
        ScreenElement::new(
            $screen_off as usize,
            MemoryReference::from_addr($src_off as u16, BlockDesc::new($w, $h)),
        )
    };
}

pub(crate) const SE_TITLE_IBM_PRESENTS: ScreenElement =
    screen_element!(0xbd, constants::TITLE_IBM_PRESENTS, 0x1d, 0x0b);
pub(crate) const SE_TM_LABEL: ScreenElement =
    screen_element!(0x69e, constants::TM_LABEL, 0x16, 0x0e);
pub(crate) const SE_BY_LABEL: ScreenElement =
    screen_element!(0xa78, constants::BY_LABEL, 0x0c, 0x03);
pub(crate) const SE_AUTHOR_BILL_WILLIAMS: ScreenElement =
    screen_element!(0xca8, constants::AUTHOR_BILL_WILLIAMS, 0x08, 0x0e);
pub(crate) const SE_COPYRIGHT_STRING: ScreenElement =
    screen_element!(0x1d6e, constants::COPYRIGHT_STRING, 0x0b, 0x0c);
pub(crate) const SE_STRING_1984: ScreenElement =
    screen_element!(0x1dec, constants::STRING_1984, 0x08, 0x04);

pub(crate) const SE_TILE_BIN_CAPS_12_5: MemoryReference =
    MemoryReference::from_addr(constants::TILE_BIN_CAPS_12_5, BlockDesc::new(12, 5));
pub(crate) const SE_TILE_BIN_MID_8_4: MemoryReference =
    MemoryReference::from_addr(constants::TILE_BIN_MID_8_4, BlockDesc::new(8, 4));
pub(crate) const SE_TILE_BIN_BOTTOM_11_4: MemoryReference =
    MemoryReference::from_addr(constants::TILE_BIN_BOTTOM_11_4, BlockDesc::new(11, 4));

pub(crate) const SE_GRAFFITTI_LETTERS: [MemoryReference; 4] = [
    MemoryReference::from_addr(constants::GRAFFITTI4_R, BlockDesc::new(8, 1)),
    MemoryReference::from_addr(constants::GRAFFITTI4_H, BlockDesc::new(8, 1)),
    MemoryReference::from_addr(constants::GRAFFITTI4_T, BlockDesc::new(8, 1)),
    MemoryReference::from_addr(constants::GRAFFITTI4_A, BlockDesc::new(8, 1)),
];

const WHITE_CAT: u16 = 0x1CF0;

pub(crate) const WHITE_CAT_SPRITE: MemoryReference =
    MemoryReference::from_addr(WHITE_CAT, BlockDesc::new(27, 2));

const DIRT_1: u16 = 0x56E0;
const DIRT_2: u16 = 0x574C;
const DIRT_3: u16 = 0x577C;
const DIRT_4: u16 = 0x57A4;
const DIRT_5: u16 = 0x57E0;
const DIRT_6: u16 = 0x5810;

pub(crate) const SE_DIRT: [MemoryReference; 6] = [
    // Still need to understand what these are.
    // The block sizes are from DS:5858 - DS:5864
    // the offsets are in DS:584C - DS:5858
    MemoryReference::from_addr(DIRT_1, BlockDesc::new(18, 3)),
    MemoryReference::from_addr(DIRT_2, BlockDesc::new(8, 3)),
    MemoryReference::from_addr(DIRT_3, BlockDesc::new(10, 2)),
    MemoryReference::from_addr(DIRT_4, BlockDesc::new(15, 2)),
    MemoryReference::from_addr(DIRT_5, BlockDesc::new(12, 2)),
    MemoryReference::from_addr(DIRT_6, BlockDesc::new(15, 2)),
];

/// DS:5908 — per-level pointers to 0xFFFF-terminated lists of dirt screen offsets.
const DIRT_DEST_PTRS: WordTable = WordTable(0x5908);

/// Screen offsets where dirt is plotted for `level` (0..8).
pub(crate) fn dirt_dest_offsets(level: usize) -> impl Iterator<Item = usize> {
    let list = WordTable(DIRT_DEST_PTRS.get(level));
    (0..)
        .map(move |i| list.get(i))
        .take_while(|&w| w != 0xFFFF)
        .map(usize::from)
}

/// DS:5888 — dirt sprite index (x2) per level (8 entries per level).
pub(crate) const DIRT_OFFSETS: WordTable = WordTable(0x5888);

const CLOTHESLINES_MOUSE_SPRITE_1: u16 = 0x1E30;
const CLOTHESLINES_MOUSE_SPRITE_2: u16 = 0x1E50;
const CLOTHESLINES_MOUSE_SPRITE_3: u16 = 0x1E70;
const CLOTHESLINES_MOUSE_SPRITE_4: u16 = 0x1E90;
const CLOTHESLINES_MOUSE_SPRITE_5: u16 = 0x1EB0;

pub(crate) const CLOTHESLINES_MOUSE_SPRITES: [MemoryReference; 5] = [
    MemoryReference::from_addr(CLOTHESLINES_MOUSE_SPRITE_1, BlockDesc::new(8, 2)),
    MemoryReference::from_addr(CLOTHESLINES_MOUSE_SPRITE_2, BlockDesc::new(8, 2)),
    MemoryReference::from_addr(CLOTHESLINES_MOUSE_SPRITE_3, BlockDesc::new(8, 2)),
    MemoryReference::from_addr(CLOTHESLINES_MOUSE_SPRITE_4, BlockDesc::new(8, 2)),
    MemoryReference::from_addr(CLOTHESLINES_MOUSE_SPRITE_5, BlockDesc::new(8, 2)),
];

const CLOTHESLINES_SCORE_SPRITE_50: u16 = 0x1DD0;
const CLOTHESLINES_SCORE_SPRITE_70: u16 = 0x1DF0;
const CLOTHESLINES_SCORE_SPRITE_90: u16 = 0x1E10;

// what's at DS:1ED0, 1EF0, 1ED0 instead, and what is the vector of
// pointers at: 1F59?
// Vector at DS:1F5F ??? FIXME:
pub(crate) const CLOTHESLINES_SCORE_SPRITES: [MemoryReference; 3] = [
    MemoryReference::from_addr(CLOTHESLINES_SCORE_SPRITE_90, BlockDesc::new(8, 2)),
    MemoryReference::from_addr(CLOTHESLINES_SCORE_SPRITE_70, BlockDesc::new(8, 2)),
    MemoryReference::from_addr(CLOTHESLINES_SCORE_SPRITE_50, BlockDesc::new(8, 2)),
];

/// `count` sprites of geometry `desc` laid out back to back from DS:`base`.
const fn sprite_run<const N: usize>(base: u16, desc: BlockDesc) -> [MemoryReference; N] {
    let stride = (desc.width() * desc.height() * 2) as u16;
    let mut out = [MemoryReference::from_addr(base, desc); N];
    let mut i = 0;
    while i < N {
        out[i] = MemoryReference::from_addr(base + i as u16 * stride, desc);
        i += 1;
    }
    out
}

// Pointer table DS:04D0 -> DS:0480, DS:0440, DS:0450
pub(crate) const RANDOM_CLOTHES: [MemoryReference; 3] = [
    MemoryReference::from_addr(0x0480, BlockDesc::new(1, 8)),
    MemoryReference::from_addr(0x0440, BlockDesc::new(1, 8)),
    MemoryReference::from_addr(0x0450, BlockDesc::new(1, 8)),
];

// DS:0490
pub(crate) const CLOTHES_PATTERN_WIDE: MemoryReference =
    MemoryReference::from_addr(0x0490, BlockDesc::new(1, 32));

// DS:0460
pub(crate) const CLOTHES_PATTERN_NARROW: MemoryReference =
    MemoryReference::from_addr(0x0460, BlockDesc::new(1, 16));

// Selected through the pointer tables at DS:0F92 (A) and DS:0FA2 (B).
const CAT_STANDING_DESC: BlockDesc = BlockDesc::new(6, 2);
const CAT_STANDING_A_0: u16 = 0x0EEA;
const CAT_STANDING_A_1: u16 = 0x0F02;
const CAT_STANDING_A_2: u16 = 0x0F1A;
const CAT_STANDING_B_0: u16 = 0x0F32;
const CAT_STANDING_B_1: u16 = 0x0F4A;
const CAT_STANDING_B_2: u16 = 0x0F62;

pub(crate) const CAT_STANDING_SPRITES_A: [MemoryReference; 8] = {
    let a0 = MemoryReference::from_addr(CAT_STANDING_A_0, CAT_STANDING_DESC);
    let a1 = MemoryReference::from_addr(CAT_STANDING_A_1, CAT_STANDING_DESC);
    let a2 = MemoryReference::from_addr(CAT_STANDING_A_2, CAT_STANDING_DESC);
    [a0, a1, a0, a1, a0, a1, a0, a2]
};

pub(crate) const CAT_STANDING_SPRITES_B: [MemoryReference; 4] = {
    let b0 = MemoryReference::from_addr(CAT_STANDING_B_0, CAT_STANDING_DESC);
    let b1 = MemoryReference::from_addr(CAT_STANDING_B_1, CAT_STANDING_DESC);
    let b2 = MemoryReference::from_addr(CAT_STANDING_B_2, CAT_STANDING_DESC);
    [b0, b1, b2, b2]
};

pub(crate) const BLURRY_CAT_DESC: BlockDesc = BlockDesc::new(8, 6);
// DS:1D70
pub(crate) const BLURRY_CAT: MemoryReference = MemoryReference::from_addr(0x1D70, BLURRY_CAT_DESC);

// DS:0FB2
const CAT_INITIAL_SPRITE_PTR: u16 = 0x0A7C;

// DS:0FB2
const CAT_DOWN_SPRITE_PTR: u16 = 0x0B5A;

// BlockDesc: DS:0FBE
pub(crate) const CAT_INITIAL_SPRITE: MemoryReference = MemoryReference::MemoryDump(
    MemoryBlock::new(CAT_INITIAL_SPRITE_PTR, BlockDesc::new(13, 3)),
);

// BlockDesc: DS:0B5A
pub(crate) const CAT_DOWN_SPRITE: MemoryReference =
    MemoryReference::MemoryDump(MemoryBlock::new(CAT_DOWN_SPRITE_PTR, BlockDesc::new(10, 3)));

// Sprite ptrs DS:0FA4-0FB2
const CAT_JUMP_SPRITE_PTRS: [u16; 4] = [0x0b12, 0x0a2e, 0x0aca, 0x0b96];

// BlockDesc come from DS:0FB6-0FBE
pub(crate) const CAT_JUMP_SPRITES: [MemoryReference; 6] = [
    MemoryReference::MemoryDump(MemoryBlock::new(
        CAT_JUMP_SPRITE_PTRS[0],
        BlockDesc::new(12, 3),
    )),
    MemoryReference::MemoryDump(MemoryBlock::new(
        CAT_JUMP_SPRITE_PTRS[1],
        BlockDesc::new(13, 3),
    )),
    MemoryReference::MemoryDump(MemoryBlock::new(
        CAT_JUMP_SPRITE_PTRS[2],
        BlockDesc::new(12, 3),
    )),
    MemoryReference::MemoryDump(MemoryBlock::new(
        CAT_JUMP_SPRITE_PTRS[3],
        BlockDesc::new(10, 3),
    )),
    CAT_INITIAL_SPRITE,
    CAT_DOWN_SPRITE,
];

// DS:17C9-17D1, ptrs to the sprites.
// DS:17D1-17D9, BlockDesc
pub(crate) const THROWN_ITEM_SPRITES: [MemoryReference; 4] = [
    MemoryReference::from_addr(0x175D, BlockDesc::new(9, 2)),
    MemoryReference::from_addr(0x1781, BlockDesc::new(6, 2)),
    MemoryReference::from_addr(0x172D, BlockDesc::new(12, 2)),
    MemoryReference::from_addr(0x1799, BlockDesc::new(12, 2)),
];

/// Score/level font, DS:2720..2890, 8x1 words each, in this order:
/// 0-9, I, !, H, _, C, A, T, L, V, E, M, U, S.
pub(crate) const LETTER_SPRITES: [MemoryReference; 23] =
    sprite_run(0x2720, BlockDesc::new(8, 1));

/// Closed window tile, DS:2680, 16 rows of 5 words.
pub(crate) const CLOSED_WINDOW: MemoryReference =
    MemoryReference::from_addr(0x2680, BlockDesc::new(16, 5));

/// Rows of the closed window tile (DS:2680 + n*10).
pub(crate) const CLOSED_WINDOWS: [MemoryReference; 16] = sprite_run(0x2680, BlockDesc::new(1, 5));

/// Odd-address view of the window rows (DS:2681 + n*10), used by CS:1AD7 with CX=4.
pub(crate) const CLOSED_WINDOWS_ODD: [MemoryReference; 16] = {
    let mut out = [MemoryReference::from_addr(0x2681, BlockDesc::new(1, 4)); 16];
    let mut i = 0;
    while i < 16 {
        out[i] = MemoryReference::from_addr(0x2681 + i as u16 * 10, BlockDesc::new(1, 4));
        i += 1;
    }
    out
};

/// Cupid frames: left-facing at DS:6F30, right-facing at DS:6FF0 (6 each, 8x2 words).
pub(crate) const CUPID_SPRITES: [MemoryReference; 12] = sprite_run(0x6F30, BlockDesc::new(8, 2));

// DS:2E20
pub(crate) const WHATEVERS: [MemoryReference; 1] =
    [MemoryReference::from_addr(0x2E20, BlockDesc::new(8, 2))];

/// Copyright owner labels (IBM / SynSoft), whose addresses are read from the
/// pointer table at DS:IBM_SYNSOFT_PTRS.
pub(crate) fn copyright_owners() -> [ScreenElement; 2] {
    let ds = ds();
    [
        screen_element!(IBM_SYNSOFT_POSITION, ds.peek_16(IBM_SYNSOFT_PTRS), 12, 10),
        screen_element!(IBM_SYNSOFT_POSITION, ds.peek_16(IBM_SYNSOFT_PTRS + 2), 12, 10),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::load_for_tests;

    fn ptr_table(addr: u16, n: usize) -> Vec<usize> {
        (0..n).map(|i| ds().peek_16(addr as usize + 2 * i) as usize).collect()
    }

    fn addrs(refs: &[MemoryReference]) -> Vec<usize> {
        refs.iter().map(MemoryReference::addr).collect()
    }

    #[test]
    fn sprite_tables_match_original_pointer_tables() {
        if !load_for_tests() {
            eprintln!("cat.exe not found; skipping");
            return;
        }
        assert_eq!(addrs(&CAT_STANDING_SPRITES_A), ptr_table(0x0F92, 8));
        assert_eq!(addrs(&CAT_STANDING_SPRITES_B), ptr_table(0x0FA2, 4));
        assert_eq!(addrs(&RANDOM_CLOTHES), ptr_table(0x04D0, 3));
    }

    #[test]
    fn dirt_tables_match_original() {
        if !load_for_tests() {
            eprintln!("cat.exe not found; skipping");
            return;
        }
        let lists: Vec<Vec<usize>> = (0..8).map(|l| dirt_dest_offsets(l).collect()).collect();
        let lens: Vec<usize> = lists.iter().map(Vec::len).collect();
        assert_eq!(lens, [2, 3, 4, 5, 4, 5, 4, 5]);
        assert_eq!(lists[4], lists[2]);
        assert_eq!(lists[7], lists[3]);
        assert!((0..64).all(|i| usize::from(DIRT_OFFSETS.get(i)) / 2 < SE_DIRT.len()));
    }
}
// ex: ts=4 sw=4 expandtab:
