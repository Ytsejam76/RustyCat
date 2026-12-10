//! Scene 2: inside the fishbowl. The cat swims among 12 fish and some eels,
//! eats the fish before running out of air, and gets shocked by the eels.
//!
//! [`Pool`] holds the swimmers and the water surface; the cat's swimming and
//! air meter live in `AlleyCat::handle_fishbowl_pool`.

use crate::blitting::{bitblt_blocks, compute_offset, fill_linear_w};
use crate::cga::cga_emu::{CGAEmulator, PLANE_OFFSET};
use crate::collidable::{Bounds, Collidable, Point};
use crate::game_data::ByteTable;
use crate::random::random;
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::scene::Swimmer;
use crate::types::{BlockDesc, MemoryReference};

/// Swimmers 0..12 are fish, 12..24 are eels.
pub(crate) const SWIMMERS: usize = 24;
const FISH: usize = 12;

/// DS:34F1 — top of each swimmer's 0x18-pixel vertical band.
const BASE_Y: ByteTable = ByteTable(0x34F1);
/// DS:351C — eels left out at each difficulty level.
const EELS_ABSENT: ByteTable = ByteTable(0x351C);

const FISH_SPRITES: u16 = 0x3300;
const FISH_DESC: BlockDesc = BlockDesc::new(6, 1);
const EEL_SPRITES: u16 = 0x3330;
const EEL_DESC: BlockDesc = BlockDesc::new(2, 2);
/// DS:3404 — blank tile used to erase a swimmer.
const BLANK: u16 = 0x3404;

/// DS:2020 — water surface tiles (4 of them, 8 bytes apart).
const WAVE_SPRITES: u16 = 0x2020;
const WAVE_DESC: BlockDesc = BlockDesc::new(4, 1);
const WAVE_COLUMNS: usize = 40;
/// VRAM offset of the first surface tile.
const WAVE_ROW: usize = 0xA0;

const MAX_X: u16 = 0x12E;

fn is_eel(i: usize) -> bool {
    i >= FISH
}

#[derive(Clone, Debug)]
pub(crate) struct Pool {
    fish_left: u8,                  // DS:3410
    fish_phase: u16,                // DS:3411 — fish frame (XOR 0x0C each round)
    eel_phase: u16,                 // DS:3413 — eel frame (+8 each round)
    cursor: usize,                  // DS:3415 — swimmer moved this call
    dir_x: [i8; SWIMMERS],          // DS:3417
    dir_y: [i8; SWIMMERS],          // DS:342F
    x: [u16; SWIMMERS],             // DS:3447
    y: [u8; SWIMMERS],              // DS:3477
    not_drawn: [bool; SWIMMERS],    // DS:348F — nothing on screen to erase
    gone: [bool; SWIMMERS],         // DS:34A7 — eaten / absent
    last_offset: [u16; SWIMMERS],   // DS:34BF
    round_tick: u16,                // DS:3509 — tick of the last round
    tick: u16,                      // DS:350B
    wave_column: usize,             // DS:350D
    wave_tick: u16,                 // DS:350F
    wave_phase: [u8; WAVE_COLUMNS], // DS:2656
    last_wave_phase: u8,            // DS:2653
    eaten_this_pass: u8,            // DS:351B
}

impl Default for Pool {
    fn default() -> Self {
        Self {
            fish_left: 0,
            fish_phase: 0,
            eel_phase: 0,
            cursor: 0,
            dir_x: [1; SWIMMERS],
            dir_y: [1; SWIMMERS],
            x: [0; SWIMMERS],
            y: [0; SWIMMERS],
            not_drawn: [true; SWIMMERS],
            gone: [false; SWIMMERS],
            last_offset: [0; SWIMMERS],
            round_tick: 0,
            tick: 0,
            wave_column: 0,
            wave_tick: 0,
            wave_phase: [0; WAVE_COLUMNS],
            last_wave_phase: 0,
            eaten_this_pass: 0,
        }
    }
}

/// Random ±1, as the original builds it (`AND DL,1` / `NOT DL`).
fn random_dir() -> i8 {
    if random() & 1 != 0 { 1 } else { -1 }
}

impl Pool {
    /// CS:2790 (scene 2) — a strip of air at the top and the water surface.
    pub(crate) fn draw_surface(&mut self, gc: &mut CGAEmulator) {
        fill_linear_w(gc, 0, 0x50, 0xAAAA);
        fill_linear_w(gc, PLANE_OFFSET, 0x50, 0xAAAA);

        for column in 0..WAVE_COLUMNS {
            let phase = loop {
                let p = (random() & 0x18) as u8;
                if p != self.last_wave_phase {
                    break p;
                }
            };
            self.last_wave_phase = phase;
            self.wave_phase[column] = phase;
            draw_wave(gc, column, phase);
        }
    }

    /// CS:35C9 — place the swimmers; some eels sit out depending on the level.
    pub(crate) fn init(&mut self, difficulty: usize) {
        self.fish_phase = 0;
        self.cursor = 0;
        self.fish_left = FISH as u8;

        for i in 0..SWIMMERS {
            self.not_drawn[i] = true;
            self.gone[i] = false;
            self.y[i] = BASE_Y.get(i);
            self.dir_y[i] = 1;
            self.dir_x[i] = random_dir();
            self.x[i] = random() & 0x00FF;
        }

        for _ in 0..EELS_ABSENT.get(difficulty) {
            loop {
                let r = (random() & 0x0F) as usize;
                if r < FISH && !self.gone[FISH + r] {
                    self.gone[FISH + r] = true;
                    break;
                }
            }
        }
    }

    /// CS:3675 — move and redraw the next swimmer. Each BIOS tick moves a
    /// batch of 12 (fish, then eels).
    pub(crate) fn tick(&mut self, gc: &mut CGAEmulator, now: u16) {
        if now == self.round_tick {
            return;
        }
        self.tick = now;

        self.cursor += 1;
        if self.cursor >= SWIMMERS {
            self.cursor = 0;
            self.fish_phase ^= 0x0C;
            self.eel_phase = self.eel_phase.wrapping_add(8);
            self.round_tick = self.tick;
        } else if self.cursor == FISH {
            // (The PCjr keeps going here while the cat is near the surface.)
            self.round_tick = self.tick;
        }

        let i = self.cursor;
        if self.gone[i] {
            return;
        }

        if random() & 0xFF <= 0x10 {
            self.dir_x[i] = random_dir();
            self.dir_y[i] = random_dir();
        }

        let speed = if is_eel(i) { 2 } else { 4 };
        if self.dir_x[i] == 1 {
            self.x[i] += speed;
            if self.x[i] > MAX_X {
                self.x[i] = MAX_X;
                self.dir_x[i] = -1;
            }
        } else if let Some(x) = self.x[i].checked_sub(speed) {
            self.x[i] = x;
        } else {
            self.x[i] = 0;
            self.dir_x[i] = 1;
        }

        let base = BASE_Y.get(i);
        if self.dir_y[i] == 1 {
            let lowest = base.wrapping_add(0x18);
            self.y[i] = self.y[i].wrapping_add(1);
            if self.y[i] > lowest {
                self.y[i] = lowest;
                self.dir_y[i] = -1;
            }
        } else {
            self.y[i] = self.y[i].wrapping_sub(1);
            if self.y[i] < base {
                self.y[i] = base;
                self.dir_y[i] = 1;
            }
        }

        let offset = compute_offset(u32::from(self.x[i]), u32::from(self.y[i])) as u16;
        self.erase(gc, i);
        self.last_offset[i] = offset;
        self.not_drawn[i] = false;

        let sprite = if is_eel(i) {
            let frame = ((i as u16) << 3).wrapping_add(self.eel_phase) & 0x18;
            MemoryReference::from_addr(EEL_SPRITES + frame, EEL_DESC)
        } else {
            let mut frame = self.fish_phase;
            if i & 1 == 0 {
                frame ^= 0x0C;
            }
            if self.dir_x[i] != 1 {
                frame += 0x18;
            }
            MemoryReference::from_addr(FISH_SPRITES + frame, FISH_DESC)
        };
        bitblt_blocks(gc, usize::from(offset), &sprite);
    }

    /// CS:37E5 — ripple the water surface, one column per call, except right
    /// above the cat when it's at the surface.
    pub(crate) fn tick_waves(&mut self, gc: &mut CGAEmulator, now: u16, cat_x: u32, cat_y: u32) {
        if now.wrapping_sub(self.wave_tick) < 8 {
            return;
        }

        self.wave_column += 1;
        if self.wave_column >= WAVE_COLUMNS {
            self.wave_column = 0;
            self.wave_tick = now;
        }
        let column = self.wave_column;

        if cat_y <= 7 {
            let cat_column = ((cat_x >> 2) + 1) as u16;
            let diff = cat_column.wrapping_sub((column * 2) as u16);
            let dist = if cat_column >= (column * 2) as u16 {
                diff
            } else {
                !diff
            };
            if dist < 4 {
                return;
            }
        }

        self.wave_phase[column] = self.wave_phase[column].wrapping_add(8);
        draw_wave(gc, column, self.wave_phase[column] & 0x18);
    }

    /// CS:37C1 — erase swimmer `i` from where it was last drawn.
    fn erase(&self, gc: &mut CGAEmulator, i: usize) {
        if self.not_drawn[i] {
            return;
        }
        let desc = if is_eel(i) { EEL_DESC } else { FISH_DESC };
        bitblt_blocks(
            gc,
            usize::from(self.last_offset[i]),
            &MemoryReference::from_addr(BLANK, desc),
        );
    }

    /// Swimmers still in the water.
    pub(crate) fn present(&self, i: usize) -> bool {
        !self.gone[i]
    }

    /// The swimmers on the screen, for the modern look.
    pub(crate) fn drawn(&self) -> Vec<Swimmer> {
        (0..SWIMMERS)
            .filter(|&i| !self.gone[i] && !self.not_drawn[i])
            .map(|i| Swimmer {
                index: i,
                x: u32::from(self.x[i]),
                y: u32::from(self.y[i]),
                eel: is_eel(i),
                left: self.dir_x[i] != 1,
            })
            .collect()
    }

    /// CS:34B9..34E8 — is the cat touching swimmer `i`?
    pub(crate) fn touches<T: Collidable>(&self, i: usize, cat: &T) -> bool {
        let swimmer = Point {
            x: u32::from(self.x[i]),
            y: u32::from(self.y[i]),
        };
        let bounds = if is_eel(i) {
            Bounds {
                right: 0x10,
                left: 0x18,
                up: 0x02,
                down: 0x0E,
            }
        } else {
            Bounds {
                right: 0x08,
                left: 0x18,
                up: 0x06,
                down: 0x0E,
            }
        };
        swimmer.collision_with_bounds(cat, bounds)
    }

    pub(crate) fn is_eel(&self, i: usize) -> bool {
        is_eel(i)
    }

    /// CS:356F..35A8 — swimmer `i` was eaten. Returns true when it was the
    /// last fish.
    pub(crate) fn eat(&mut self, gc: &mut CGAEmulator, i: usize) -> bool {
        self.eaten_this_pass += 1;
        self.erase(gc, i);
        self.gone[i] = true;
        if is_eel(i) {
            return false;
        }
        self.fish_left = self.fish_left.saturating_sub(1);
        self.fish_left == 0
    }

    pub(crate) fn start_pass(&mut self) {
        self.eaten_this_pass = 0;
    }

    pub(crate) fn eaten_this_pass(&self) -> u8 {
        self.eaten_this_pass
    }

    /// CS:363D — for each swimmer eaten, an absent eel swims back in from
    /// the side away from the cat.
    pub(crate) fn bring_back_eels(&mut self, cat_x: u32) {
        while self.eaten_this_pass > 0 {
            let Some(i) = (FISH..SWIMMERS).rev().find(|&i| self.gone[i]) else {
                return;
            };
            self.gone[i] = false;
            if cat_x > 0xA0 {
                self.x[i] = 0;
                self.dir_x[i] = 1;
            } else {
                self.x[i] = MAX_X;
                self.dir_x[i] = -1;
            }
            self.eaten_this_pass -= 1;
        }
    }
}

fn draw_wave(gc: &mut CGAEmulator, column: usize, phase: u8) {
    let sprite = MemoryReference::from_addr(WAVE_SPRITES + u16::from(phase), WAVE_DESC);
    bitblt_blocks(gc, WAVE_ROW + column * 2, &sprite);
}

/// The pool as a room; its state lives in [`Pool`] (owned by `AlleyCat`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FishbowlPool;

impl Room for FishbowlPool {
    fn room(&self) -> RoomId {
        RoomId::FishbowlPool
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eaten_fish_bring_back_eels_away_from_the_cat() {
        let mut pool = Pool::default();
        pool.gone[FISH + 3] = true;
        pool.gone[FISH + 7] = true;
        pool.eaten_this_pass = 1;

        pool.bring_back_eels(0x20);
        assert!(!pool.gone[FISH + 7]);
        assert!(pool.gone[FISH + 3]);
        assert_eq!((pool.x[FISH + 7], pool.dir_x[FISH + 7]), (MAX_X, -1));
    }

    #[test]
    fn last_fish_wins() {
        let mut pool = Pool {
            fish_left: 1,
            ..Default::default()
        };
        let mut gc = CGAEmulator::new();
        assert!(!pool.eat(&mut gc, FISH)); // an eel doesn't count
        assert!(pool.eat(&mut gc, 0));
    }
}
