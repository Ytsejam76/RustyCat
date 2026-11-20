//! CS:5797 / CS:57A6 — the eel shock buzz.
//!
//! The original doesn't use the PIT here: it turns the speaker off (CS:5797)
//! and then toggles the speaker data bit (port 0x61, bit 1) by hand from a
//! busy loop that waits for vertical retrace. Each call to CS:57A6:
//!
//! ```text
//! counter += 1                      ; DS:5ACF, byte
//! if counter & 0x3F == 0 { ramp += 1 } ; DS:5ACD, word, starts at 8
//! on = (counter & 0x3F) >= ((ramp >> 2) & 0x1F)
//! ```
//!
//! So the cone is pushed low for the first `threshold` calls of every 64 and
//! high for the rest. That makes a pulse wave whose duty cycle slowly changes
//! as `ramp` grows. Its pitch depends on how fast the loop runs, so the call
//! period below is an estimate of the 4.77 MHz 8088 timing.
//!
//! In the original, once retrace starts, each pass of the CS:3543 loop also
//! sets the border (INT 10h) and reads the clock (INT 1Ah). Those BIOS calls
//! are slow, and the speaker is left in one state meanwhile. While retrace
//! lasts, the buzz stutters once per frame, which makes it harsher. That is
//! `BuzzStyle::Original`; `BuzzStyle::Smooth` leaves the stutter out.

use crate::config::BuzzStyle;

/// Approximate time between two calls of CS:57A6 in the retrace wait loop
/// (~325 cycles at 4.77 MHz).
const CALL_PERIOD_SECS: f64 = 325.0 / 4_772_727.0;

/// CGA frame period (59.92 Hz).
const FRAME_SECS: f64 = 1.0 / 59.92;
/// How long the vertical retrace bit stays set each frame (estimate).
const RETRACE_SECS: f64 = 0.0012;
/// Gaps between the three CS:57A6 calls of one pass through the loop while
/// in retrace: the retrace check, INT 10h, then INT 1Ah (estimates).
const RETRACE_GAPS_SECS: [f64; 3] = [70e-6, 260e-6, 160e-6];

/// Output level of the speaker cone.
const AMPLITUDE: f64 = 0.4;

pub struct Buzz {
    style: BuzzStyle,
    frame_pos: f64,
    retrace_call: usize,
    dt: f64,
    remaining_samples: u32,
    until_call: f64,
    counter: u8, // DS:5ACF
    ramp: u16,   // DS:5ACD
    level: f64,
    // DC blocker: the duty cycle shifts the average level.
    dc_prev_x: f64,
    dc_prev_y: f64,
}

impl Buzz {
    pub fn new(sample_rate: u32, duration_secs: f64, style: BuzzStyle) -> Self {
        let mut buzz = Self {
            style,
            frame_pos: 0.0,
            retrace_call: 0,
            dt: 1.0 / f64::from(sample_rate),
            remaining_samples: (duration_secs * f64::from(sample_rate)).ceil() as u32,
            until_call: 0.0,
            counter: 0, // CS:579A
            ramp: 8,    // CS:579F
            level: -AMPLITUDE,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
        };
        buzz.call();
        buzz
    }

    /// CS:57A6.
    fn call(&mut self) {
        self.counter = self.counter.wrapping_add(1);
        let phase = self.counter & 0x3F;
        if phase == 0 {
            self.ramp = self.ramp.wrapping_add(1);
        }
        let threshold = ((self.ramp >> 2) & 0x1F) as u8;
        self.level = if phase >= threshold {
            AMPLITUDE
        } else {
            -AMPLITUDE
        };
        self.until_call = self.next_gap();
    }

    /// Time until the next call of CS:57A6.
    fn next_gap(&mut self) -> f64 {
        let gap = if self.style == BuzzStyle::Original && self.frame_pos < RETRACE_SECS {
            let gap = RETRACE_GAPS_SECS[self.retrace_call];
            self.retrace_call = (self.retrace_call + 1) % RETRACE_GAPS_SECS.len();
            gap
        } else {
            self.retrace_call = 0;
            CALL_PERIOD_SECS
        };
        self.frame_pos = (self.frame_pos + gap) % FRAME_SECS;
        gap
    }
}

impl Iterator for Buzz {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;

        // Average the cone level over the sample.
        let mut rem = self.dt;
        let mut acc = 0.0;
        while rem > 0.0 {
            if self.until_call <= rem {
                acc += self.level * self.until_call;
                rem -= self.until_call;
                self.call();
            } else {
                acc += self.level * rem;
                self.until_call -= rem;
                rem = 0.0;
            }
        }
        let x = acc / self.dt;

        let y = x - self.dc_prev_x + 0.995 * self.dc_prev_y;
        self.dc_prev_x = x;
        self.dc_prev_y = y;
        Some(y as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thud_starts_silent_then_sounds() {
        let samples: Vec<f32> = Thud::new(44_100).collect();
        assert_eq!(
            samples.len(),
            (7.0 * TICK_SECS * 44_100.0_f64).ceil() as usize
        );
        assert!(samples[..4000].iter().all(|s| *s == 0.0));
        assert!(samples[5000..].iter().any(|s| s.abs() > 0.1));
    }

    #[test]
    fn buzz_is_audible_and_finite() {
        for style in [BuzzStyle::Smooth, BuzzStyle::Original] {
            let samples: Vec<f32> = Buzz::new(44_100, 0.5, style).collect();
            assert_eq!(samples.len(), 22_050);
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.1, "{style:?}: peak {peak}");
        }
    }
}

/// CS:56F4 / CS:5704 — the crackle of the spider's bite.
///
/// Like the eel buzz, the speaker is driven by hand from a busy loop (the
/// one waiting 9 ticks at CS:3DD8). Each call steps a counter that starts at
/// 0x200 and reads the speaker bit from a 16-entry pattern (DS:5AD2); the
/// counter also picks how many low bits to skip, so the pattern slows down
/// and the crackle drops in pitch.
pub struct Crackle {
    dt: f64,
    remaining_samples: u32,
    until_call: f64,
    counter: u16, // DS:5AD0
    pattern: [bool; 16],
    level: f64,
    dc_prev_x: f64,
    dc_prev_y: f64,
}

/// Approximate time between two calls of CS:5704 in the wait loop at
/// CS:3DD8, which also reads the clock through INT 1Ah (~330 cycles).
const CRACKLE_CALL_SECS: f64 = 330.0 / 4_772_727.0;

impl Crackle {
    /// `pattern` is DS:5AD2: the speaker bit for each of the 16 steps.
    pub fn new(sample_rate: u32, duration_secs: f64, pattern: [bool; 16]) -> Self {
        Self {
            dt: 1.0 / f64::from(sample_rate),
            remaining_samples: (duration_secs * f64::from(sample_rate)).ceil() as u32,
            until_call: 0.0,
            counter: 0x200, // CS:56F4
            pattern,
            level: -AMPLITUDE,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
        }
    }

    /// CS:5704.
    fn call(&mut self) {
        self.counter = self.counter.wrapping_add(1);
        let shift = (self.counter >> 9) & 0xF;
        let step = (self.counter >> shift) & 0xF;
        self.level = if self.pattern[usize::from(step)] {
            AMPLITUDE
        } else {
            -AMPLITUDE
        };
        self.until_call = CRACKLE_CALL_SECS;
    }
}

impl Iterator for Crackle {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;

        let mut rem = self.dt;
        let mut acc = 0.0;
        while rem > 0.0 {
            if self.until_call <= rem {
                acc += self.level * self.until_call;
                rem -= self.until_call;
                self.call();
            } else {
                acc += self.level * rem;
                self.until_call -= rem;
                rem = 0.0;
            }
        }
        let x = acc / self.dt;
        let y = x - self.dc_prev_x + 0.995 * self.dc_prev_y;
        self.dc_prev_x = x;
        self.dc_prev_y = y;
        Some(y as f32)
    }
}

/// CS:59CB — the thump of the cat dropping back into the alley.
///
/// After 2 silent ticks, the busy loop reads the clock (INT 1Ah) `n / 64`
/// times (at least once) and then flips the speaker bit at random; `n` grows
/// by 7 each flip, so the noise thins out and drops. It stops at 7 ticks.
pub struct Thud {
    dt: f64,
    remaining_samples: u32,
    silent_samples: u32,
    until_flip: f64,
    n: u32,
    rng: u16,
    level: f64,
    dc_prev_x: f64,
    dc_prev_y: f64,
}

/// Approximate time of one turn of the CS:59EB loop: an INT 1Ah call plus
/// the LOOP (~200 cycles).
const THUD_TURN_SECS: f64 = 200.0 / 4_772_727.0;
const TICK_SECS: f64 = 1.0 / 18.2065;

impl Thud {
    pub fn new(sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate);
        Self {
            dt: 1.0 / rate,
            remaining_samples: (7.0 * TICK_SECS * rate).ceil() as u32,
            silent_samples: (2.0 * TICK_SECS * rate).ceil() as u32,
            until_flip: THUD_TURN_SECS,
            n: 0,
            rng: 0xFA59,
            level: -AMPLITUDE,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
        }
    }

    /// CS:5A01 — flip the speaker bit, or not, at random (CS:2DFD).
    fn flip(&mut self) {
        let t = self.rng;
        let bit = (((t & 0xFF) ^ (t >> 8)) >> 1) & 1;
        self.rng = (t >> 1) | (bit << 15);
        if self.rng & 2 != 0 {
            self.level = -self.level;
        }
        self.n += 7;
        let turns = (self.n >> 6).max(1);
        self.until_flip = f64::from(turns) * THUD_TURN_SECS;
    }
}

impl Iterator for Thud {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;
        if self.silent_samples > 0 {
            self.silent_samples -= 1;
            return Some(0.0);
        }

        let mut rem = self.dt;
        let mut acc = 0.0;
        while rem > 0.0 {
            if self.until_flip <= rem {
                acc += self.level * self.until_flip;
                rem -= self.until_flip;
                self.flip();
            } else {
                acc += self.level * rem;
                self.until_flip -= rem;
                rem = 0.0;
            }
        }
        let x = acc / self.dt;
        let y = x - self.dc_prev_x + 0.995 * self.dc_prev_y;
        self.dc_prev_x = x;
        self.dc_prev_y = y;
        Some(y as f32)
    }
}

/// CS:5691 — the growl of a dog stirring in its sleep.
///
/// For 2 ticks, a busy loop flips the speaker bit with each step of a
/// 32-entry pattern (DS:5AE6), four calls per step.
pub struct Growl {
    dt: f64,
    remaining_samples: u32,
    until_call: f64,
    counter: u16, // DS:5AE4
    pattern: [bool; 32],
    level: f64,
    dc_prev_x: f64,
    dc_prev_y: f64,
}

/// Approximate time of one turn of the CS:56B7 loop (~250 cycles, with the
/// INT 1Ah call).
const GROWL_CALL_SECS: f64 = 250.0 / 4_772_727.0;

impl Growl {
    pub fn new(sample_rate: u32, pattern: [bool; 32]) -> Self {
        let rate = f64::from(sample_rate);
        Self {
            dt: 1.0 / rate,
            remaining_samples: (2.0 * TICK_SECS * rate).ceil() as u32,
            until_call: 0.0,
            counter: 0,
            pattern,
            level: -AMPLITUDE,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
        }
    }

    /// CS:56BE
    fn call(&mut self) {
        self.counter = self.counter.wrapping_add(1);
        if self.pattern[usize::from((self.counter >> 2) & 0x1F)] {
            self.level = -self.level;
        }
        self.until_call = GROWL_CALL_SECS;
    }
}

impl Iterator for Growl {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;
        let mut rem = self.dt;
        let mut acc = 0.0;
        while rem > 0.0 {
            if self.until_call <= rem {
                acc += self.level * self.until_call;
                rem -= self.until_call;
                self.call();
            } else {
                acc += self.level * rem;
                self.until_call -= rem;
                rem = 0.0;
            }
        }
        let x = acc / self.dt;
        let y = x - self.dc_prev_x + 0.995 * self.dc_prev_y;
        self.dc_prev_x = x;
        self.dc_prev_y = y;
        Some(y as f32)
    }
}

/// CS:5A1C — the boing of an object hitting the cat.
///
/// The original retunes the PIT whenever its channel 0 has counted 0x260
/// more (about every half millisecond): the note wobbles through a 16-entry
/// table (DS:5A1A) while a slow ramp bends it.
pub struct Boing {
    dt: f64,
    remaining_samples: u32,
    until_step: f64,
    steps: u16, // DS:5A18
    bend: u16,  // DS:5A3C
    drift: u16, // DS:5A3E
    table: [u16; 16],
    phase: f64,
    freq: f64,
    dc_prev_x: f64,
    dc_prev_y: f64,
}

const PIT_HZ: f64 = 1_193_182.0;
const BOING_STEP_SECS: f64 = 0x260 as f64 / PIT_HZ;

impl Boing {
    pub fn new(sample_rate: u32, duration_secs: f64, table: [u16; 16]) -> Self {
        let mut boing = Self {
            dt: 1.0 / f64::from(sample_rate),
            remaining_samples: (duration_secs * f64::from(sample_rate)).ceil() as u32,
            until_step: 0.0,
            steps: 0,
            bend: 0,
            drift: 0,
            table,
            phase: 0.0,
            freq: 0.0,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
        };
        boing.step();
        boing
    }

    /// CS:5A3C
    fn step(&mut self) {
        self.steps = self.steps.wrapping_add(1);
        let note = self.table[usize::from((self.steps & 0x1E) / 2)];
        let mut ax = self.bend & 0x3FF;
        if ax >= 0x180 {
            ax = 0x180u16.wrapping_sub(ax);
        }
        ax >>= 2;
        ax = ax.wrapping_add(note);
        self.drift = self.drift.wrapping_add(1);
        self.bend = self.bend.wrapping_add(4);
        let divisor = ax.wrapping_add(self.drift >> 3).max(1);
        self.freq = PIT_HZ / f64::from(divisor);
        self.until_step = BOING_STEP_SECS;
    }
}

impl Iterator for Boing {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;
        self.until_step -= self.dt;
        if self.until_step <= 0.0 {
            self.step();
        }
        self.phase = (self.phase + self.freq * self.dt).fract();
        let x = if self.phase < 0.5 {
            AMPLITUDE
        } else {
            -AMPLITUDE
        };
        let y = x - self.dc_prev_x + 0.995 * self.dc_prev_y;
        self.dc_prev_x = x;
        self.dc_prev_y = y;
        Some(y as f32)
    }
}

/// CS:5AC2 — the scratch of the cat landing where it hangs on.
///
/// For 2 ticks, on nearly every turn of its busy loop, the original retunes
/// the PIT to a random note over a base that keeps dropping (DS:5A12).
pub struct Scratch {
    dt: f64,
    remaining_samples: u32,
    until_step: f64,
    base: u16, // DS:5A12
    rng: u16,
    phase: f64,
    freq: f64,
    dc_prev_x: f64,
    dc_prev_y: f64,
}

/// Approximate time of one turn of the CS:5AD6 loop: two PIT reads and an
/// INT 1Ah call (~150 cycles).
const SCRATCH_STEP_SECS: f64 = 150.0 / 4_772_727.0;

impl Scratch {
    pub fn new(sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate);
        Self {
            dt: 1.0 / rate,
            remaining_samples: (2.0 * TICK_SECS * rate).ceil() as u32,
            until_step: 0.0,
            base: 0x338,
            rng: 0xFA59,
            phase: 0.0,
            freq: 0.0,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
        }
    }

    /// CS:5AF3
    fn step(&mut self) {
        let t = self.rng;
        let bit = (((t & 0xFF) ^ (t >> 8)) >> 1) & 1;
        self.rng = (t >> 1) | (bit << 15);
        let divisor = (self.rng & 0x7FF).wrapping_add(self.base).max(1);
        self.base = self.base.wrapping_sub(2);
        self.freq = PIT_HZ / f64::from(divisor);
        self.until_step += SCRATCH_STEP_SECS;
    }
}

impl Iterator for Scratch {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;
        self.until_step -= self.dt;
        while self.until_step <= 0.0 {
            self.step();
        }
        self.phase = (self.phase + self.freq * self.dt).fract();
        let x = if self.phase < 0.5 {
            AMPLITUDE
        } else {
            -AMPLITUDE
        };
        let y = x - self.dc_prev_x + 0.995 * self.dc_prev_y;
        self.dc_prev_x = x;
        self.dc_prev_y = y;
        Some(y as f32)
    }
}
