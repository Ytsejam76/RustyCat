use crate::{clock_tick::ClockTick, constants::PIT_FREQUENCY};
use crate::game_data::{ByteTable, WordTable};

use log::debug;
use std::ops::SubAssign;

// CS:5994
pub(crate) const FREQ_OFFSET_INC: u32 = 0x15e;

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, PartialOrd)]
pub struct Divisor(pub u32);

#[derive(Debug, Default, Copy, Clone, PartialEq, PartialOrd)]
pub struct Frequency(pub f32);

impl From<u32> for Divisor {
    fn from(value: u32) -> Self {
        Divisor(value)
    }
}

impl SubAssign<u32> for Divisor {
    fn sub_assign(&mut self, rhs: u32) {
        self.0 = self.0.saturating_sub(rhs);
    }
}

impl From<Divisor> for Frequency {
    fn from(value: Divisor) -> Self {
        let freq: f32 = PIT_FREQUENCY / (2 * value.0) as f32;

        debug!("Divisor: {value:?}  Frequency: {freq}");
        Self(freq)
    }
}

impl From<Frequency> for f32 {
    fn from(value: Frequency) -> Self {
        value.0
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DogIntroSoundParams {
    pub mask: u32,               // u16, DS:5B0A — random span for tone shape (init 0x000F)
    pub stride_words: u32,       // u16, DS:5B0C — stride/cadence helper        (init 0x0001)
    pub tick_divider: u32,       // u8,  DS:5B0E — tick divider (1 or 2)        (init 0x01)
    pub warmup_ticks: u32,       // u8,  DS:5B0F — startup warmup countdown      (init 0x0C)
    pub last_tick_dx: ClockTick, // u16, DS:5B10 — last BIOS DX observed (scratch)
    pub pitch_mask: u32,         // u16, DS:5B12 — pitch mask, decays each tick (init 0x01FF)
}

impl DogIntroSoundParams {
    /// CS:1723:5450 — initialize dog-intro sound params.
    #[inline]
    pub fn init(&mut self) {
        self.warmup_ticks = 0x0C; // DS:5B0F
        self.stride_words = 0x0001; // DS:5B0C
        self.pitch_mask = 0x01FF; // DS:5B12
        self.mask = 0x000F; // DS:5B0A
        self.tick_divider = 0x01; // DS:5B0E
        // last_tick_dx is intentionally left as-is
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[repr(i8)]
pub enum SweepMode {
    #[default]
    Sequenced = 1,
    RampDown = -1,
}

// Ambient/random
#[derive(Debug, Clone, Default)]
pub(crate) struct BeepSoundEffect {
    pub tick_baseline: ClockTick,   // u16,DS:5925
    pub bit_cursor: u8,             // u8, DS:5927
    pub phase_flags: u32,           // u8, DS:5928
    pub accum: u32,                 // u8, DS:5929
    pub frequency_divisor: Divisor, // u16,DS:592A
    pub sweep_mode: SweepMode,      // u8, DS:592C, 0xFF=ramp-down else sequenced
    pub hold_countdown: u32,        // u8, DS:592D
    pub duration_ticks: u32,        // u16,DS:592E
    pub sound_counter: u32,         // u8, DS:5B07
}

// Short phrase
#[derive(Debug, Clone, Default)]
pub(crate) struct ShortEffect {
    pub counter: u32,     // u8,[0x5920]
    pub timer: ClockTick, // u16,[0x5921]
    pub next: Divisor,    // u16,[0x5923]
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SoundSFX {
    beeper: BeepSoundEffect,
    short_phrase: ShortEffect,

    dog_intro: DogIntroSoundParams,

    freq_offset: u32,               // u16, DS:5B08
    time_schedule_sound: ClockTick, // u16, DS:5A14
    pub seq_ptr: usize,             // u16, DS:5A54
    pub seq_index_3step: usize,     // u8,  DS:59BA
}

// Sequence divisor table: DS: 5A44-5A54
pub const SEQ_DIVISOR_TABLE: WordTable = WordTable(0x5A44);

// DS: 5A02-5A0A
pub const PRIMARY_DURATION: WordTable = WordTable(0x5A02);

// DS:59C2 base, spans 0x700 bytes (pattern_offset table indexes into this region).
pub const PATTERN_BYTES: ByteTable = ByteTable(0x59C2);

// DS:59F2
pub const THRESHOLD_TICKS: WordTable = WordTable(0x59F2);

// DS:5A0A
pub const ACCUM_INCREMENTS: ByteTable = ByteTable(0x5A0A);

// DS:59FA (gate_mask_a) + DS:59FC (gate_mask_b), byte tables indexed by mode (they overlap).
pub const GATE_MASK_A: ByteTable = ByteTable(0x59FA);
pub const GATE_MASK_B: ByteTable = ByteTable(0x59FC);

// DS:59FE (pattern_offset), word table indexed by mode (overlaps the following tables).
pub const PATTERN_OFFSETS: WordTable = WordTable(0x59FE);

// DS:5902-5906
// DS:5A0C
pub const ACCUM_THRESHOLDS: ByteTable = ByteTable(0x5A0C);

// DS:5A06
pub const ALT_DURATION: WordTable = WordTable(0x5A06);

impl SoundSFX {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.beeper.bit_cursor = 0x80; // DS:5927
        self.beeper.phase_flags = 0; // DS:5928
        self.beeper.accum = 0; // DS:5929
        self.beeper.frequency_divisor = Divisor(0x0500); // DS:592A
        self.beeper.sweep_mode = SweepMode::RampDown; // DS:592C
        self.beeper.hold_countdown = 0; // DS:592D
        self.beeper.sound_counter = 0; // DS:5B07

        self.short_phrase.counter = 0; // DS:5920

        self.freq_offset = 0; // DS:5B08
        self.time_schedule_sound = ClockTick::new(0); // DS:5A14

        self.dog_intro.stride_words = 1; // DS:5B0C
        self.dog_intro.tick_divider = 1; // DS:5B0E
    }

    pub fn beeper_mut(&mut self) -> &mut BeepSoundEffect {
        &mut self.beeper
    }

    pub fn short_phrase_mut(&mut self) -> &mut ShortEffect {
        &mut self.short_phrase
    }

    pub fn time_schedule_sound(&self) -> ClockTick {
        self.time_schedule_sound
    }

    pub fn set_time_schedule_sound(&mut self, tick: ClockTick) {
        self.time_schedule_sound = tick;
    }

    pub(crate) fn beeper(&self) -> &BeepSoundEffect {
        &self.beeper
    }

    #[inline]
    pub(crate) fn frequency_offset(&self) -> u32 {
        self.freq_offset
    }

    #[inline]
    pub(crate) fn frequency_offset_inc(&mut self) {
        self.freq_offset += FREQ_OFFSET_INC;
    }

    #[allow(dead_code)]
    pub fn short_phrase(&self) -> &ShortEffect {
        &self.short_phrase
    }
}
