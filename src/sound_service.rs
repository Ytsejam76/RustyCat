use crate::clock_tick::{CPU_4_77, ClockTick};
use crate::collidable::Collidable;
use crate::config::Config;
use crate::constants::PIT_FREQUENCY;
use crate::game_data::ds;
use crate::item::ThrownItem;
use crate::random::{random_masked, random8};
use crate::room::RoomId;
use crate::sound::player::{MusicState, SoundPlayer};
use crate::sound_effects::{
    ACCUM_INCREMENTS, ACCUM_THRESHOLDS, ALT_DURATION, Divisor, DogIntroSoundParams, GATE_MASK_A,
    GATE_MASK_B, PATTERN_BYTES, PATTERN_OFFSETS, PRIMARY_DURATION, SEQ_DIVISOR_TABLE, SoundSFX,
    SweepMode, THRESHOLD_TICKS,
};
use crate::types::Direction;
use log::debug;

/// DS:5AD2 — speaker bits of the spider's crackle.
const CRACKLE_PATTERN: usize = 0x5AD2;
/// DS:5AE6 — speaker flips of a dog's growl.
const GROWL_PATTERN: usize = 0x5AE6;
/// DS:5A1A — the notes the boing wobbles through.
const BOING_NOTES: usize = 0x5A1A;

#[derive(Clone)]
pub(crate) struct SoundService {
    enabled: bool, // u8, DS:127c sound_service_enabled
    sfx: SoundSFX,
    player: SoundPlayer,
    /// The beeper's background beat and thrown-object whistle are silent (the
    /// modern look has its own);
    /// it still runs, so that the game does not change.
    beat_muted: bool,
    /// Likewise the alarm that sounds while the dog is on the screen.
    dog_alarm_muted: bool,
}

impl SoundService {
    #[inline]
    pub(crate) fn new(config: &Config) -> Self {
        let mut svc = Self {
            enabled: true,
            sfx: SoundSFX::default(),
            player: SoundPlayer::new(config),
            beat_muted: false,
            dog_alarm_muted: false,
        };

        svc.player.set_enabled(config.music.enabled);

        svc
    }

    #[inline]
    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.player.stop();
        }
    }

    #[inline]
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    #[inline]
    /// Is the sound on in the settings (not the original's DS:127C flag,
    /// which the game arms for a moment on a bin)?
    pub(crate) fn sound_on(&self) -> bool {
        self.player.enabled()
    }

    /// Silence (or sound again) the background beat, the alley's and the
    /// rooms'.
    pub(crate) fn mute_beat(&mut self, muted: bool) {
        self.beat_muted = muted;
    }

    /// Silence (or sound again) the dog's alarm.
    pub(crate) fn mute_dog_alarm(&mut self, muted: bool) {
        self.dog_alarm_muted = muted;
    }

    pub(crate) fn stop_player(&mut self) {
        self.player.stop();
    }

    /// CS:5797/57A6 — start the eel shock buzz. The caller's retrace loop
    /// runs for `duration_secs`; the buzz plays alongside it.
    #[inline]
    pub(crate) fn play_buzz(&mut self, duration_secs: f64) {
        self.player.play_buzz(duration_secs);
    }

    /// CS:56F4/5704 — start the spider's crackle; the caller waits meanwhile.
    #[inline]
    pub(crate) fn play_crackle(&mut self, duration_secs: f64) {
        let mut pattern = [false; 16];
        for (i, bit) in pattern.iter_mut().enumerate() {
            *bit = ds()[CRACKLE_PATTERN + i] & 2 != 0; // DS:5AD2
        }
        self.player.play_crackle(duration_secs, pattern);
    }

    /// CS:59CB — start the thump; the caller waits its 7 ticks.
    #[inline]
    pub(crate) fn play_thud(&mut self) {
        self.player.play_thud();
    }

    /// CS:5691 — start a dog's growl; the caller waits its 2 ticks.
    #[inline]
    pub(crate) fn play_growl(&mut self) {
        let mut pattern = [false; 32];
        for (i, bit) in pattern.iter_mut().enumerate() {
            *bit = ds()[GROWL_PATTERN + i] & 2 != 0; // DS:5AE6
        }
        self.player.play_growl(pattern);
    }

    /// CS:5A1C — start the boing of a hit; the caller waits its 10 ticks.
    #[inline]
    pub(crate) fn play_boing(&mut self) {
        let mut table = [0u16; 16];
        for (i, note) in table.iter_mut().enumerate() {
            *note = ds().peek_16(BOING_NOTES + 2 * i); // DS:5A1A
        }
        self.player
            .play_boing(10.0 / f64::from(crate::clock_tick::TICK_PER_SECOND), table);
    }

    /// CS:5AC2 — start the landing scratch; the caller waits its 2 ticks.
    #[inline]
    pub(crate) fn play_scratch(&mut self) {
        self.player.play_scratch();
    }

    #[inline]
    pub(crate) fn player_enabled(&self) -> bool {
        self.player.enabled()
    }

    #[inline]
    pub(crate) fn set_player_enabled(&mut self, enabled: bool) {
        self.player.set_enabled(enabled);
        if !enabled {
            self.player.stop();
        }
    }

    #[inline]
    pub(crate) fn music_mut(&mut self) -> &mut MusicState {
        &mut self.player.music
    }

    /// CS:5883 / CS:594C (playsound wrapper; non-blocking PIT programming)
    #[inline]
    pub(crate) fn play_divisor(&mut self, divisor: Divisor) {
        self.player.play_sound(divisor);
    }

    /// CS:5B3A — play_beep_from_divisor (duration uses PIT ticks, stop afterward)
    #[inline]
    fn play_beep_from_divisor(&mut self, divisor: Divisor, duration_ticks: u32) {
        if !self.player.enabled() {
            return;
        }

        if duration_ticks == 0 {
            return;
        }

        let secs = (duration_ticks as f32) / PIT_FREQUENCY;
        self.player.play_timed_wave(divisor.into(), secs.max(0.0));
        std::thread::sleep(std::time::Duration::from_secs_f32(secs.max(0.0)));
    }

    /// CS:590E (bin landing tone: BX=0x400, CX=0x1800) / CS:5956 duration-based tone
    #[inline]
    pub(crate) fn play_sound(&mut self, divisor: Divisor, duration_ticks: u32) {
        // CS:59A3: no sound, no wait.
        if !self.player.enabled() {
            return;
        }
        let cycles = (duration_ticks as f32) * 17.0;
        let secs = cycles / CPU_4_77;
        let dur = std::time::Duration::from_secs_f32(secs.max(0.0));

        self.player.play_sound(divisor);
        std::thread::sleep(dur);
        self.player.stop();
    }

    #[inline]
    // CS:593B
    pub(crate) fn play_two_notes(&mut self, first: Divisor, second: Divisor) {
        // DS:0000 enable_sound
        if !self.player.enabled() {
            return;
        }

        debug!("Play two notes {first:?}, {second:?}");
        let short = self.sfx.short_phrase_mut();
        short.counter = 2;
        short.timer = ClockTick::now();
        short.next = second;

        self.play_divisor(first);
    }

    #[inline]
    pub(crate) fn play_music(&mut self) {
        self.player.play_music();
    }

    #[inline]
    pub(crate) fn restart_music(&mut self) {
        self.player.restart_music();
    }

    #[inline]
    pub(crate) fn set_music_sheet(&mut self, sheet: &'static [u8]) {
        self.player.set_sheet(sheet);
    }

    #[inline]
    pub fn set_beeper_sound_counter(&mut self, counter: u32) {
        self.sfx.beeper_mut().sound_counter = counter;
    }

    #[inline]
    pub fn sfx_mut(&mut self) -> &mut SoundSFX {
        &mut self.sfx
    }

    #[inline]
    pub fn sfx(&self) -> &SoundSFX {
        &self.sfx
    }

    /// CS:5A90 — schedule a short random beep at most once per BIOS tick.
    pub(crate) fn schedule_random_beep(&mut self) {
        if !self.player.enabled() {
            return;
        }

        let now = ClockTick::now();
        if self.sfx.time_schedule_sound() == now {
            return;
        }
        self.sfx.set_time_schedule_sound(now);

        let divisor = (random_masked(0x0070) as u32 + 512).into();
        self.play_divisor(divisor);
    }

    pub(crate) fn tick(
        &mut self,
        room: RoomId,
        dog_dir: Direction,
        dog_sound: &mut DogIntroSoundParams,
        thrown_item: Option<&ThrownItem>,
        startup_hold_flag: bool,
        animation_state_flag: bool,
    ) {
        // DS:0000 enable_sound
        if !self.player.enabled() {
            return;
        }

        let now = ClockTick::now();

        if let Some(next) = {
            let short_sfx = self.sfx.short_phrase_mut();
            if short_sfx.counter != 0 {
                if now == short_sfx.timer {
                    return;
                }
                short_sfx.timer = now;
                short_sfx.counter -= 1;
                if short_sfx.counter == 0 {
                    self.player.stop();
                    return;
                }
                debug!("Playing next divisor: {:?}", short_sfx.next);
                Some(short_sfx.next)
            } else {
                None
            }
        } {
            self.play_divisor(next);
            return;
        }

        if dog_dir != Direction::Still {
            if dog_sound.warmup_ticks == 0 {
                if now == dog_sound.last_tick_dx {
                    return;
                }
                dog_sound.last_tick_dx = now;

                let div = Divisor(u32::from((dog_sound.pitch_mask & 0x01FF) + 0x00C8));
                self.play_divisor(div);
                dog_sound.pitch_mask = dog_sound.pitch_mask.wrapping_sub(0x004B); // 16-bit, wraps
                return;
            }

            if now != dog_sound.last_tick_dx {
                dog_sound.last_tick_dx = now;
                dog_sound.warmup_ticks -= 1;
            }

            dog_sound.tick_divider = dog_sound.tick_divider.wrapping_sub(1);
            if dog_sound.tick_divider != 0 {
                return;
            }
            dog_sound.tick_divider = 2;

            if random_masked(0xF) > 4 {
                dog_sound.stride_words = dog_sound.stride_words.wrapping_add(1);
            }
            if (dog_sound.stride_words & 1) != 0 {
                dog_sound.mask = dog_sound.mask.wrapping_add(7);
            }

            let r: u32 = random_masked(dog_sound.mask & 0x1FFF).into();
            self.play_divisor((r + 400).into());
            return;
        }

        let (beeper_tick, beeper_counter) = {
            let b = self.sfx.beeper();
            (b.tick_baseline, b.sound_counter)
        };
        if now == beeper_tick {
            return;
        }

        let mode_idx: usize = if !startup_hold_flag && beeper_counter == 0 {
            if room == RoomId::MainOutside {
                if let Some(item) = thrown_item {
                    if item.y() != 0 { 2 } else { 0 }
                } else {
                    0
                }
            } else {
                1
            }
        } else {
            3
        };

        if !animation_state_flag && beeper_counter == 0 {
            let elapsed = now.since(beeper_tick);
            if elapsed < THRESHOLD_TICKS.get(mode_idx).into() {
                return;
            }
        }

        let mut seq_idx = self.sfx.seq_index_3step;
        if seq_idx >= 6 {
            seq_idx = 0;
            self.sfx.seq_index_3step = 0;
        }
        let seq_table_idx = seq_idx / 2;
        let seq_div = Divisor(SEQ_DIVISOR_TABLE.get(seq_table_idx).into());
        let seq_idx_next = seq_idx + 2;
        let mut seq_play: Option<Divisor> = None;
        {
            let beeper = self.sfx.beeper_mut();
            beeper.tick_baseline = now;
            if startup_hold_flag || beeper_counter != 0 {
                if !startup_hold_flag {
                    beeper.sound_counter -= 1;
                }

                beeper.duration_ticks = 0x1200;
                beeper.frequency_divisor = seq_div;
                seq_play = Some(beeper.frequency_divisor);
            }
        }
        if let Some(freq) = seq_play {
            self.sfx.seq_index_3step = seq_idx_next;
            let duration = self.sfx.beeper().duration_ticks;
            if self.dog_alarm_muted && startup_hold_flag {
                // Not heard, but as long as it would be.
                let secs = (duration as f32) / PIT_FREQUENCY;
                std::thread::sleep(std::time::Duration::from_secs_f32(secs.max(0.0)));
            } else {
                self.play_beep_from_divisor(freq, duration);
            }
            return;
        }

        let seq_ptr_next = self.sfx.seq_ptr.wrapping_add(2);
        let seq_div = {
            let idx = (seq_ptr_next & 0x000E) >> 1;
            u32::from(SEQ_DIVISOR_TABLE.get(idx))
        };

        let mut pending_seq_ptr = None;
        let mut play_freq: Option<Divisor> = None;
        let mut should_return = false;

        {
            let beeper = self.sfx.beeper_mut();
            beeper.tick_baseline = now;

            if mode_idx == 2 {
                if let Some(item) = thrown_item {
                    let div: u32 = item.y() << 4;
                    beeper.frequency_divisor = Divisor(div + 512);
                    beeper.duration_ticks = 0x1800;
                    play_freq = Some(beeper.frequency_divisor);
                    should_return = true;
                }
            } else {
                let mode = mode_idx;
                beeper.duration_ticks = PRIMARY_DURATION.get(mode).into();

                if (beeper.bit_cursor & 0x01) != 0 {
                    beeper.duration_ticks = 4096;
                    beeper.bit_cursor = 0x80;
                    beeper.phase_flags += 1;

                    let masked_flags = beeper.phase_flags & u32::from(GATE_MASK_A.get(mode));
                    if masked_flags == 0 {
                        beeper.accum += u32::from(ACCUM_INCREMENTS.get(mode));

                        if random8() <= ACCUM_THRESHOLDS.get(mode).into() {
                            beeper.hold_countdown = random_masked(0x07) as u32;
                        } else {
                            let mut val: u32 = (random8() as u32) << 1;
                            beeper.sweep_mode = if (val & 0x0002) != 0 {
                                val += 0x0300;
                                SweepMode::RampDown
                            } else {
                                SweepMode::Sequenced
                            };
                            beeper.frequency_divisor = val.into();
                        }
                    }

                    let mask_b = u32::from(GATE_MASK_B.get(mode));
                    let or_bits = beeper.accum & mask_b;
                    beeper.phase_flags = masked_flags | or_bits;
                } else {
                    beeper.bit_cursor >>= 1;
                }

                if beeper.sweep_mode == SweepMode::RampDown {
                    if beeper.frequency_divisor <= 0x00C8.into() {
                        beeper.frequency_divisor = 0x0500.into();
                    } else {
                        beeper.frequency_divisor -= 0x0019;
                    }
                } else {
                    beeper.frequency_divisor = seq_div.into();
                    pending_seq_ptr = Some(seq_ptr_next);
                }

                if animation_state_flag {
                    beeper.duration_ticks = 0x2000;
                    beeper.sweep_mode = SweepMode::RampDown;
                    play_freq = Some(beeper.frequency_divisor);
                    should_return = true;
                } else {
                    let patt_base = PATTERN_OFFSETS.get(mode_idx) as usize;
                    let patt_idx = patt_base + (beeper.phase_flags as usize);
                    let patt_byte = PATTERN_BYTES.get(patt_idx);
                    if (patt_byte & beeper.bit_cursor) != 0 {
                        play_freq = Some(beeper.frequency_divisor);
                        should_return = true;
                    } else if beeper.hold_countdown != 0 {
                        beeper.hold_countdown -= 1;
                        beeper.duration_ticks = ALT_DURATION.get(mode).into();
                        play_freq = Some(beeper.frequency_divisor);
                        should_return = true;
                    }
                }
            }
        }

        if let Some(next_ptr) = pending_seq_ptr {
            self.sfx.seq_ptr = next_ptr;
        }
        if let Some(freq) = play_freq {
            let duration = self.sfx.beeper().duration_ticks;
            // modes 0 and 1: the alley's and the rooms' beat; mode 2: the
            // whistle of an object thrown from a window, which the modern
            // look has its own sounds for (the others are of something
            // happening to the cat)
            if self.beat_muted && mode_idx <= 2 {
                // Not heard, but as long as it would be.
                let secs = (duration as f32) / PIT_FREQUENCY;
                std::thread::sleep(std::time::Duration::from_secs_f32(secs.max(0.0)));
            } else {
                self.play_beep_from_divisor(freq, duration);
            }
            if should_return {}
        }
    }
}
