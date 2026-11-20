// All these used to be u16 offsets,
// but array indexes in Rust are represented as usize
// All of these refer to offsets of constants/music/sprites
// into the memory dump.
// Some of them don't have a meaningful name, and won't until I find out what their purpose is.
// Soon these will not be necessary once all the arrays/sprites/constants are extracted from the
// dump, for now they are handy

#![allow(unused)]
use crate::game_data::ByteTable;
use crate::{
    room::RoomId,
    sound_effects::Divisor,
    types::{BlockDesc, MemoryBlock, MemoryReference},
};

pub(crate) const SOME_SPRITE_BASE: u16 = 0x2904;
pub(crate) const SOME_OTHER_SPRITE_BASE: u16 = 0x12c0;
pub(crate) const TILE_MID_STAIN_BASE: u16 = 0x2944;
pub(crate) const TILE_MID_STAIN_END: u16 = 0x296c;
pub(crate) const TILE_BOTTOM_STAIN_BASE: u16 = 0x296c;
pub(crate) const TILE_BIN_CAPS_12_5: u16 = 0x2976;
pub(crate) const TILE_BIN_MID_8_4: u16 = 0x29EE;
pub(crate) const TILE_BIN_BOTTOM_11_4: u16 = 0x2A2E;

pub(crate) const BIN_POSITION_OFFSETS: usize = 0x2AB2;

pub(crate) const RANDOM_SEED: u16 = 0xFA59;

pub(crate) const WINDOW_LINE_1: usize = 0x03c5;
pub(crate) const WINDOW_LINE_2: usize = 0x08c5;
pub(crate) const WINDOW_LINE_3: usize = 0x0dc5;

pub(crate) const FENCE_GRAFFITTI: usize = 0x28A0;
pub(crate) const SPRITE_PAIRS_WHATEVER2: usize = 0x2570;
pub(crate) const SPRITE_TABLE_TOP: usize = 0x2384;
pub(crate) const SPRITE_TABLE_BOTTOM: usize = 0x238C;
pub(crate) const CAT_WALK_SPRITE_TABLE: usize = 0x0F7A; // u16 * 12

pub(crate) const SOME_CAT_SPRITE: MemoryReference =
    MemoryReference::MemoryDump(MemoryBlock::new(0x064e, BlockDesc::new(5, 3)));
pub(crate) const CAT_SPRITE_LAST: usize = 0x09b8;
pub(crate) const SPRITE_OFFSET_REF: usize = 0x08c8; // This looks like a constant at DS:09b8
pub(crate) const CAT_SWIM_SPRITE_PTR: usize = 0x09a6;
pub(crate) const CAT_SWIM_SPRITE_IDX: usize = 0x09c0;
pub(crate) const CAT_DANGLE_SPRITE_PTR: usize = 0x09da;
pub(crate) const CAT_DANGLE_SPRITE_IDX: usize = 0x0e03;
pub(crate) const CAT_ALT_POSE_PTR: usize = 0x0fc2;
pub(crate) const CAT_ALT_POSE_IDX: usize = 0x0fd2;
pub(crate) const CAT_ALT_POSE_MASK: usize = 0x0E;

pub(crate) const DOG_OVERLAY_BG_WORDS: usize = 0x1C40 / 2;

pub(crate) const Y_PHASE_BIAS: u32 = 50;

pub(crate) const SPRITE_THROWN_OBJECT: u16 = 0x17ee;

pub(crate) const GRAFFITTI_LETTER_POS: usize = 0x1902;

// PIT / timing (4.77 MHz PC)
pub(crate) const PIT_FREQUENCY: f32 = 1_193_182_f32;
pub(crate) const CPU_4_77: f32 = 4_770_000_f32;
pub(crate) const TICK_PER_SECOND: f32 = 18.2_f32; // 18.2 ticks per second for a 4.77 MHz CPU
pub(crate) const TICK_LENGTH_SECS: f32 = 0.054_925_416_f32;

pub(crate) const GRAFFITTI4_R: u16 = 0x2890;
pub(crate) const GRAFFITTI4_H: u16 = 0x27e0;
pub(crate) const GRAFFITTI4_T: u16 = 0x2820;
pub(crate) const GRAFFITTI4_A: u16 = 0x2810;
pub(crate) const GRAFFITTI_LETTERS: [u16; 4] =
    [GRAFFITTI4_R, GRAFFITTI4_H, GRAFFITTI4_T, GRAFFITTI4_A];

pub(crate) const TITLE_IBM_PRESENTS: usize = 0x6152;
pub(crate) const TM_LABEL: usize = 0x63d0;
pub(crate) const BY_LABEL: usize = 0x6638;
pub(crate) const AUTHOR_BILL_WILLIAMS: usize = 0x6680;
pub(crate) const COPYRIGHT_STRING: usize = 0x6760;
pub(crate) const STRING_1984: usize = 0x6868;
pub(crate) const IBM_SYNSOFT_PTRS: usize = 0x6a8f;
pub(crate) const IBM_SYNSOFT_POSITION: usize = 0x1d38;
pub(crate) const NUMBER_FONT_BASE: u16 = 0x2720;
pub(crate) const SCORE_OFFSET_LEFT: usize = 0x12ca;
pub(crate) const SCORE_OFFSET_RIGHT: usize = 0x143c;
pub(crate) const NUM_LIVES_OFFSET: usize = 0x1260;

pub(crate) const BIN_DISPLACEMENT_OFFSET: usize = 0x2a86;

// DS:1025..1027
pub(crate) const CLOTHESLINE_VIS_BASE: [usize; 3] = [0, 5, 10];

/// DS:0FF0..=0x1005 (22 bytes)
pub(crate) const BIN_LANDING_TRIGGER: [(usize, u32); 22] = [
    // 0FF0..0FFF
    (0, 0x06),
    (1, 0x10),
    (0, 0x1A),
    (0, 0x26),
    (0, 0x3C),
    (1, 0x46),
    (0, 0x00),
    (1, 0x06),
    (1, 0x0E),
    (0, 0x18),
    (0, 0x28),
    (1, 0x44),
    (0, 0x00),
    (0, 0x06),
    (1, 0x10),
    (0, 0x28),
    // 1000..1005
    (1, 0x42),
    (0, 0x00),
    (0, 0x08),
    (1, 0x16),
    (0, 0x46),
    (0, 0x00),
];

// DS:1006 (bytes)
pub(crate) const BIN_LVL_IDX: ByteTable = ByteTable(0x1006);

// DS:100E (bytes)
pub(crate) const BIN_LVL_THRES: ByteTable = ByteTable(0x100E);

pub(crate) const BIN_HEIGHT: [u32; 2] = [144, 136];

pub(crate) const NOTE_DIVISORS: usize = 0x5324;
pub(crate) const NOTE_DIVISORS_END: usize = 0x5324 + 0x68; // Divisors are: 0:66

pub(crate) const SOME_FISHBOWL_RELATED_1: usize = 0x0589;
pub(crate) const SOME_FISHBOWL_RELATED_2: usize = 0x0599;

pub(crate) const SOME_ARRAY_1: usize = 0x05a9; // [u16; 8]: 05a9
pub(crate) const SOME_ARRAY_2: usize = 0x05b9; // [u16; 8]: 05b9
pub(crate) const SOME_ARRAY_3: usize = 0x05c9; // [u16; 8]: 05c9

pub(crate) const ROOM_INITIAL_X: usize = 0x05d9; // [u16; 8]: 05d9
pub(crate) const ROOM_INITIAL_Y: usize = 0x05e9; // [u8; 8]: 05d9

pub(crate) const SOME_ARRAY_4: usize = 0x067c; // [u8; 8]: 067c

pub(crate) const INITIAL_CAT_SPRITE_PTR: usize = 0x0FB2; // u16*, 0fb2
pub(crate) const INITIAL_CAT_SPRITE_IDX: usize = 0x0FBE; // u16, 0fbe

pub(crate) const MAX_TIMER_PER_DIFFICULTY: usize = 0x066C; // [u16; 8?]: 066C

pub(crate) const VERTICAL_STEP_INC: u32 = 30;

pub(crate) const CONFIG_SCREEN_STRS: usize = 0x6d37; // [u16; 22]: 6d63
pub(crate) const CONFIG_SCREEN_POS: usize = 0x6d63; // [u16; 22]: 6d63 - Actually only the row, since the

/// DS:1F89 — the high score, 7 unpacked BCD digits (shown on the left).
pub(crate) const HIGH_SCORE_OFFSET: usize = 0x1f89;
/// DS:1F82 — the score, 7 unpacked BCD digits (shown on the right).
pub(crate) const PLAYER_SCORE_OFFSET: usize = 0x1f82;

// DS:0421..0430 - room indices per difficulty level
pub(crate) const GAME_ROOMS_REGULAR: [[RoomId; 4]; 3] = [
    [
        RoomId::SwissCheeseRoom,
        RoomId::SwissCheeseRoom,
        RoomId::FishbowlRoom,
        RoomId::FishbowlRoom,
    ],
    [
        RoomId::SpiderLibraryRoom,
        RoomId::SpiderLibraryRoom,
        RoomId::BirdCageRoom,
        RoomId::BirdCageRoom,
    ],
    [
        RoomId::SleepingDogsRoom,
        RoomId::SleepingDogsRoom,
        RoomId::SwissCheeseRoom,
        RoomId::SwissCheeseRoom,
    ],
];

// DS:042D..0431 - fallback room table (5 entries)
pub(crate) const GAME_ROOMS_DIFFICULT: [RoomId; 5] = [
    RoomId::FishbowlRoom,
    RoomId::SpiderLibraryRoom,
    RoomId::SwissCheeseRoom,
    RoomId::BirdCageRoom,
    RoomId::SleepingDogsRoom,
];

// Strings...
// DS:6D91, NUL-terminated
pub(crate) const S_PAWS_GAME: usize = 0x6D91;

// DS:6DB2, NUL-terminated
pub(crate) const S_PRESS_ANY_KEY: usize = 0x6DB2;

// DS:1F39-1F3C — clothesline scores top → bottom (bytes 09,07,05 in cat.exe)
pub(crate) const SCORES: [u16; 3] = [90, 70, 50];

pub(crate) const SCORE_DIVISORS: [Divisor; 2] = [Divisor(1000), Divisor(750)];

pub(crate) const FENCE_Y: u32 = 96;

// ex:set ts=4 sw=4 et:
