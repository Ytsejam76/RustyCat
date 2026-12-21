//! CS:38B0 — the bonus for a won room. The faster the room was won, the
//! bigger the bonus; it goes to the score in unpacked BCD, like the
//! original. After an ordinary room a cat climbs the screen up to a height
//! that shows the bonus; after Cupid's room the bonus is multiplied by the
//! level (doubled when the cat still carried a gift).

use super::*;
use crate::cga::cga_emu::{BYTES_PER_LINE, PLANE_OFFSET};
use crate::rooms::cupid_love::BLOCKS;

/// Unpacked BCD numbers are 7 digits, most significant first.
type Bcd = [u8; 7];

/// DS:3684 — 2^12 down to 2^0 in unpacked BCD, 7 bytes apart.
const POWERS_OF_TWO: usize = 0x3684;
/// DS:36CC — per scene, a pointer to the room's base bonus.
const ROOM_BONUS: WordTable = WordTable(0x36CC);
/// DS:36DC — Cupid's multiplier per level; DS:36EC — the same as text,
/// then doubled from DS:36FC.
const CUPID_MULTIPLIER: WordTable = WordTable(0x36DC);
const CUPID_MULTIPLIER_TEXT: usize = 0x36EC;
/// DS:370E — "BONUS MULTIPLIER: 12", whose last two characters are replaced.
const MULTIPLIER_MESSAGE: usize = 0x370E;
/// DS:35E0 — the climbing cat, 12 lines of 5 bytes, built at DS:000E.
const CLIMBER: usize = 0x35E0;
const CLIMBER_LINES: usize = 12;
const CLIMBER_BYTES: usize = 5;
/// DS:361E — where the climbing cat is drawn on each line it reaches.
const CLIMBER_SPOTS: [usize; 4] = [0x06, 0x10, 0x3B, 0x45];
/// A climb of this many rows or more ends on the longer trill.
const HIGH_CLIMB_ROWS: usize = 8;
/// DS:5A64 — notes of the climb, one per line.
const CLIMB_NOTES: WordTable = WordTable(0x5A64);

/// CS:271E — add two 7-digit unpacked BCD numbers.
fn bcd_add(dst: &mut [u8], src: &[u8]) {
    let mut carry = 0;
    for i in (0..7).rev() {
        let mut d = dst[i] + src[i] + carry;
        carry = 0;
        if d > 9 {
            d -= 10;
            carry = 1;
        }
        dst[i] = d;
    }
}

fn bcd_at(addr: usize) -> Bcd {
    let mut n = [0; 7];
    n.copy_from_slice(&ds()[addr..addr + 7]);
    n
}

/// CS:3AF4 — the low 13 bits of `value` in unpacked BCD.
fn to_bcd(value: u16) -> Bcd {
    let mut n = [0; 7];
    for bit in 0..13 {
        if value & (0x1000 >> bit) != 0 {
            bcd_add(&mut n, &bcd_at(POWERS_OF_TWO - 7 * bit));
        }
    }
    n
}

impl AlleyCat {
    /// CS:38B0 — the bonus for the room just won (DS:0006).
    pub(super) fn room_won_bonus(&mut self, gc: &mut CGAEmulator) {
        let cupid = self.cached_room == RoomId::CupidLoveRoom;
        if !cupid {
            // CS:38BA: one more gift for Cupid's room, and that is where the
            // next window leads.
            self.room_build_gate_rows += 1; // DS:0414
            self.flags.force_cupid_room = true; // DS:0418
            // CS:38C3: the climb, drawn at once in a faint pattern.
            self.bonus_climb(gc, 0xAAAA, 0, false);
        }

        // CS:38D3: the time left, as a number.
        let now = ClockTick::now();
        let time = if cupid {
            let spent = u32::from(now.since(self.level_start_tick)) as u16;
            0x2A30u16.saturating_sub(spent) >> 1
        } else {
            let spent = u32::from(now.since(self.room_entry_tick)) as u16;
            let dogs = self.cached_room == RoomId::SleepingDogsRoom;
            let allowed: u16 = if dogs { 0xA8C } else { 0x546 };
            let left = allowed.saturating_sub(spent);
            if dogs { left } else { left << 1 }
        };
        let mut bonus = to_bcd(time);
        let base = usize::from(ROOM_BONUS.get(self.cached_room as usize));
        bcd_add(&mut bonus, &bcd_at(base));

        let (flash, ticks, saved) = if cupid {
            // CS:392B: multiplied by the level, doubled with a gift in hand.
            let level = self.cur_difficulty_level;
            let mut times = CUPID_MULTIPLIER.get(level);
            let mut text = level * 2;
            if self.cupid.carrying.is_some_and(|i| i < BLOCKS) {
                times <<= 1;
                text += 0x10;
            }
            for _ in 0..times {
                bcd_add(&mut self.player_score, &bonus);
            }
            let saved = self.save_bonus_text_areas(gc); // CS:39FA
            self.print_bonus(gc, &bonus, 0x38); // CS:3A3A
            self.print_multiplier(gc, text); // CS:3A6C
            (1, 0x44, Some(saved))
        } else {
            bcd_add(&mut self.player_score, &bonus);
            // CS:3982: the cat climbs as high as the bonus.
            let height = (0xA8Cu16.saturating_sub(time) >> 4) as u8 & 0xF0;
            self.bonus_climb(gc, 0xFFFF, usize::from(height) * 0x28, true);
            // For the modern look's last, big head (the line as printed).
            gc.framebuffer().bonus_shown(u32::from(height & !7));
            self.print_bonus(gc, &bonus, height);
            (2, 0x1E, None)
        };

        // CS:39A7: flash the background, with music.
        let start = ClockTick::now();
        loop {
            if cupid {
                self.step_love_tune(); // CS:5B63
            } else {
                self.step_climb_trill(); // CS:5835
            }
            // CS:3A1C
            while !is_in_vertical_retrace() {
                thread::sleep(Duration::from_micros(200));
            }
            let now = ClockTick::now();
            let color = if u16::from(now) & 4 != 0 { 0 } else { flash };
            self.set_border_color(gc, color);
            if u32::from(now.since(start)) >= ticks {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        self.set_border_color(gc, 0);

        match saved {
            Some(saved) => self.restore_bonus_text_areas(gc, &saved),
            None => self.stop_pc_speaker(),
        }
    }

    /// Debug (F11): the bonus screen as after winning the bird room, a
    /// slower win each time (so the climb ends lower), leaving the score and
    /// the game's progress as they were.
    pub(super) fn preview_bonus(&mut self, gc: &mut CGAEmulator) {
        let kept = (
            self.player_score.clone(),
            self.room_build_gate_rows,
            self.flags.force_cupid_room,
            self.cached_room,
            self.room_entry_tick,
        );
        let spent = (self.debug_bonus_shown % 4) * 0x180;
        self.debug_bonus_shown += 1;
        self.cached_room = RoomId::BirdCageRoom;
        self.room_entry_tick = ClockTick::now().sub(ClockTick::new(spent));
        self.room_won_bonus(gc);
        (
            self.player_score,
            self.room_build_gate_rows,
            self.flags.force_cupid_room,
            self.cached_room,
            self.room_entry_tick,
        ) = kept;
    }

    /// CS:3AAC — the cat climbs from the bottom up to `target`, a line at a
    /// time; with `music`, a note per line and 2 ticks between lines.
    fn bonus_climb(&mut self, gc: &mut CGAEmulator, mask: u16, target: usize, music: bool) {
        // CS:3A96: the cat's picture AND the mask.
        let picture: Vec<u8> = ds()[CLIMBER..CLIMBER + CLIMBER_LINES * CLIMBER_BYTES]
            .chunks(2)
            .flat_map(|w| (u16::from_le_bytes([w[0], w[1]]) & mask).to_le_bytes())
            .collect();
        self.climb_note = 0; // CS:5829
        self.climb_trill = 0;
        // The modern look: a melody for the climb and a trill to end on, in
        // place of the beeper's notes.
        self.return_tune_silent = music && self.effects_heard(gc);
        if self.return_tune_silent {
            self.music.start(crate::sound::theme::Piece::Climb);
        }

        let mut line = 0x1B80usize;
        loop {
            for spot in CLIMBER_SPOTS {
                draw_bytes(gc, line + spot, &picture, CLIMBER_BYTES);
                // For the modern look, which draws its own heads.
                let at = line + spot;
                gc.framebuffer().head_drawn(crate::scene::BonusHead {
                    x: (at % BYTES_PER_LINE) as u32 * 4,
                    y: (at / BYTES_PER_LINE) as u32 * 2,
                    row: ((0x1B80 - line) / 0x280) as u32,
                    reached: mask == 0xFFFF,
                });
            }
            if music {
                // CS:5869
                if self.sound_service.player_enabled() && !self.return_tune_silent {
                    let note = CLIMB_NOTES.get(self.climb_note);
                    self.climb_note += 1;
                    self.sound_service.play_divisor(Divisor(note.into()));
                }
                let start = ClockTick::now();
                while u32::from(ClockTick::now().since(start)) < 2 {
                    thread::sleep(Duration::from_millis(2));
                }
            }
            match line.checked_sub(0x280) {
                Some(next) if next >= target => line = next,
                _ => break,
            }
        }
        if self.return_tune_silent {
            // the climb is over: a longer trill for a climb that went high
            // (the top rows, as the laughing heads)
            let rows = (0x1B80 - line) / 0x280;
            self.music.start(if rows >= HIGH_CLIMB_ROWS {
                crate::sound::theme::Piece::ClimbTrillLong
            } else {
                crate::sound::theme::Piece::ClimbTrill
            });
        }
        self.stop_pc_speaker();
    }

    /// CS:5835 — once per tick, trill between the last note of the climb and
    /// the next one.
    fn step_climb_trill(&mut self) {
        if self.return_tune_silent || !self.sound_service.player_enabled() {
            return;
        }
        let now = ClockTick::now();
        if now == self.climb_trill_tick {
            return;
        }
        self.climb_trill_tick = now;
        self.climb_trill = self.climb_trill.wrapping_add(1);
        let i = if self.climb_trill & 1 != 0 {
            self.climb_note
        } else {
            self.climb_note + 1
        };
        self.sound_service
            .play_divisor(Divisor(CLIMB_NOTES.get(i).into()));
    }

    /// CS:3A3A — the bonus's last 4 digits at column 18 of text row `y / 8`.
    fn print_bonus(&mut self, gc: &mut CGAEmulator, bonus: &Bcd, y: u8) {
        gc.set_cursor(u32::from(y >> 3), 0x12);
        gc.set_color(3, 0);
        let digits: String = bonus[3..7].iter().map(|d| char::from(b'0' + d)).collect();
        gc.print_festive(&digits);
    }

    /// CS:3A6C — "BONUS MULTIPLIER: nn" at row 10, column 10.
    fn print_multiplier(&mut self, gc: &mut CGAEmulator, text: usize) {
        let mut message = ds()[MULTIPLIER_MESSAGE..MULTIPLIER_MESSAGE + 20].to_vec();
        message[18] = ds()[CUPID_MULTIPLIER_TEXT + text];
        message[19] = ds()[CUPID_MULTIPLIER_TEXT + text + 1];
        gc.set_cursor(10, 10);
        gc.set_color(3, 0);
        gc.print_festive(&String::from_utf8_lossy(&message));
    }

    /// CS:39FA — keep what the bonus texts cover in Cupid's room.
    fn save_bonus_text_areas(&self, gc: &mut CGAEmulator) -> [Vec<u16>; 2] {
        let mut digits = vec![0u16; 8 * 4];
        let mut message = vec![0u16; 8 * 0x14];
        memcpy_from_vmem(gc, &mut digits, 0x08E4, 8, 4);
        memcpy_from_vmem(gc, &mut message, 0x0C94, 8, 0x14);
        [digits, message]
    }

    /// CS:39DC
    fn restore_bonus_text_areas(&self, gc: &mut CGAEmulator, saved: &[Vec<u16>; 2]) {
        memcpy_to_vmem(gc, 0x08E4, &saved[0], 8, 4);
        memcpy_to_vmem(gc, 0x0C94, &saved[1], 8, 0x14);
        gc.set_needs_redraw();
    }
}

/// Copy `bytes` to VRAM at `offset`, `width` bytes per line (CS:2B24's
/// MOVSB loop).
pub(super) fn draw_bytes(gc: &mut CGAEmulator, mut offset: usize, bytes: &[u8], width: usize) {
    {
        let mut fb = gc.get_framebuffer_mut();
        for line in bytes.chunks(width) {
            fb[offset..offset + line.len()].copy_from_slice(line);
            offset ^= PLANE_OFFSET;
            if offset & PLANE_OFFSET == 0 {
                offset += BYTES_PER_LINE;
            }
        }
    }
    gc.set_needs_redraw();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcd_addition_carries() {
        let mut a = [0, 0, 0, 9, 9, 9, 9];
        bcd_add(&mut a, &[0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(a, [0, 0, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn binary_to_bcd() {
        if !crate::game_data::load_for_tests() {
            return;
        }
        assert_eq!(to_bcd(0x0A8C), [0, 0, 0, 2, 7, 0, 0]);
        assert_eq!(to_bcd(1), [0, 0, 0, 0, 0, 0, 1]);
    }
}
