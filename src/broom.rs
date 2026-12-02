//! The broom that sweeps the floor of the rooms (scenes 1, 3, 4, 5, 6) and the
//! footprints the cat leaves on it.
//!
//! The broom wanders toward the cat or toward the nearest footprint, sweeping
//! footprints away. Touching the cat swats it out of the way (handled by the
//! caller, see `AlleyCat::broom_tick`).
//!
//! The original runs all of this from CS:3150; the steps are split here so the
//! caller can run the collision checks (CS:33BA / CS:21E0) in between.

use crate::blitting::{allocate_slot, bitblt_blocks, slot_words_mut};
use crate::cga::cga_emu::{BYTES_PER_LINE, CGAEmulator, PLANE_OFFSET};
use crate::collidable::{Bounds, Collidable};
use crate::game_data::{WordTable, ds};
use crate::random::random;
use crate::scene::FOOTPRINT_ROWS;
use crate::types::{BlockDesc, MemoryReference};

/// DS:32F2 — broom tick period per scene.
const BROOM_PERIODS: WordTable = WordTable(0x32F2);

/// DS:3260 — broom animation frames (sprite pointers, 0-terminated).
const BROOM_FRAMES: WordTable = WordTable(0x3260);

/// Broom sprite size (CX = 0x1E02).
const BROOM_DESC: BlockDesc = BlockDesc::new(30, 2);

/// DS:32B8 — footprint marker sprites, one 5x1 sprite per footprint count (0..4).
const FOOTPRINT_MARKERS: u16 = 0x32B8;
const FOOTPRINT_MARKER_DESC: BlockDesc = BlockDesc::new(FOOTPRINT_ROWS as u8, 1);

/// VRAM offset of footprint zone 0.
const FOOTPRINT_ROW_OFFSET: usize = 0x1E00;

const FOOTPRINT_ZONES: usize = 40;
const MAX_FOOTPRINTS: u8 = 4;

/// Lowest Y the broom can reach (the floor).
const BROOM_MAX_Y: u8 = 0xA5;
const BROOM_MAX_X: u16 = 0x130;

#[derive(Debug, Clone)]
pub(crate) struct Broom {
    tick_anchor: u16,                  // DS:328C — BIOS tick of the last step
    noise_counter: u8,                 // DS:32EA
    noise_mask: u8,                    // DS:32EB
    step_counter: u16,                 // DS:327A — byte offset into the frame table
    x: u16,                            // DS:327D — multiple of 8
    y: u8,                             // DS:327F — 0..=0xA5
    dx: i8,                            // DS:3280
    dy: i8,                            // DS:3281
    backbuf_offset: u16,               // DS:3282 — where the save-under was taken
    vmem_offset: u16,                  // DS:3284 — where the next frame goes
    no_background: bool,               // DS:3286 — nothing to restore before the next draw
    target_zone: u16,                  // DS:328A — footprint zone being looked at
    x_sign_to_cat: i8,                 // DS:32ED
    y_sign_to_cat: i8,                 // DS:32EE
    prev_x: u16,                       // DS:32EF
    prev_y: u8,                        // DS:32F1
    last_footprint_zone: u16,          // DS:32B6
    footprints: [u8; FOOTPRINT_ZONES], // DS:328E..32B5 — 0..=4 per 8-pixel zone

    /// Save-under buffer, DS:31E8 (allocated on first reset).
    background: Option<MemoryReference>,
}

impl Default for Broom {
    fn default() -> Self {
        Self {
            tick_anchor: 0,
            noise_counter: 0,
            noise_mask: 0,
            step_counter: 0,
            x: 0,
            y: 0,
            dx: 0,
            dy: 0,
            backbuf_offset: 0,
            vmem_offset: 0,
            no_background: true,
            target_zone: 0,
            x_sign_to_cat: 0,
            y_sign_to_cat: 0,
            prev_x: 0,
            prev_y: 0,
            last_footprint_zone: 0xFF,
            footprints: [0; FOOTPRINT_ZONES],
            background: None,
        }
    }
}

impl Broom {
    /// CS:3405 — reset broom and footprints when entering a room.
    pub(crate) fn reset(&mut self) {
        self.footprints.fill(0);
        self.last_footprint_zone = 0xFF;
        self.step_counter = 0;
        self.x = 0;
        self.y = 0xA0;
        self.no_background = true;
        self.dx = 0;
        self.dy = 0;
        self.noise_mask = random() as u8;
        self.noise_counter = 0x6C;
        if self.background.is_none() {
            self.background = Some(allocate_slot(BROOM_DESC));
        }
    }

    /// CS:3150..3169 — rate limit. Returns true when the broom should step now.
    pub(crate) fn ready(&mut self, now: u16, scene: usize) -> bool {
        if now.wrapping_sub(self.tick_anchor) < BROOM_PERIODS.get(scene) {
            return false;
        }
        self.tick_anchor = now;
        true
    }

    /// CS:3176..32AB — choose the next direction: toward a footprint, toward
    /// the cat, or at random. Sweeps a footprint away when standing on it.
    pub(crate) fn steer(
        &mut self,
        gc: &mut CGAEmulator,
        cat_x: u32,
        cat_y: u32,
        now: u16,
        room_entry_tick: u16,
    ) {
        self.noise_counter = self.noise_counter.wrapping_add(1);
        let rnd = random() as u8;
        self.noise_mask ^= self.noise_counter & rnd;

        // Horizontal distance and direction to the cat.
        let diff_x = self.x.wrapping_sub(cat_x as u16);
        let (dist_x, sx) = if self.x >= cat_x as u16 {
            (diff_x, -1)
        } else {
            (!diff_x, 1)
        };
        self.x_sign_to_cat = sx;

        // Vertical distance and direction to the cat (broom is 0x14 taller).
        let top = self.y.wrapping_add(0x14);
        let diff_y = top.wrapping_sub(cat_y as u8);
        let (dist_y, sy) = if top >= cat_y as u8 {
            (diff_y, -1)
        } else {
            (!diff_y, 1)
        };
        self.y_sign_to_cat = sy;

        let proximity = ((dist_x >> 2) as u8).wrapping_add(dist_y >> 1); // DS:32EC

        if self.target_zone >= 0x27 {
            self.target_zone = 0x26;
        }
        let zone = self.target_zone as usize;

        if self.footprints[zone] != 0 {
            // CS:324B — head down to the footprint and sweep it.
            self.dy = 1;
            let zone_x = (zone as u16) << 3;
            if self.x != zone_x {
                self.dx = if self.x < zone_x { 1 } else { -1 };
                return;
            }

            self.dx = 0;
            if self.y != BROOM_MAX_Y {
                return;
            }
            self.dy = 0;
            if self.step_counter == 0x06 || self.step_counter == 0x12 {
                // CS:3288 — erase the broom, then the footprint marker.
                self.restore_background(gc, true);
                self.footprints[zone] -= 1;
                draw_footprint_marker(gc, zone, self.footprints[zone], None);
                self.no_background = true;
            }
            return;
        }

        // No footprint here: look at the next zone on the following tick.
        self.target_zone = self.target_zone.wrapping_sub(1);

        // The longer the cat stays in the room, the closer the broom gets.
        let elapsed = (now.wrapping_sub(room_entry_tick) >> 3) as u8;
        let urgency = proximity.saturating_sub(elapsed);

        if urgency >= self.noise_mask {
            // CS:31F2 — wander along the floor.
            self.dy = 1;
            let r = random() as u8;
            if r == 0 {
                self.dx = 0;
            } else if r <= 7 {
                self.dx = if r & 1 != 0 { 1 } else { -1 };
            }
            return;
        }

        if self.noise_mask & 0x2F == 0 {
            // CS:3212 — random diagonal.
            self.dx = if random() & 1 != 0 { 1 } else { -1 };
            self.dy = if random() & 1 != 0 { 1 } else { -1 };
        } else if self.noise_mask & 0x07 == 0 {
            // CS:3238 — go for the cat.
            self.dx = self.x_sign_to_cat;
            self.dy = self.y_sign_to_cat;
        }
    }

    /// CS:32AC..3305 — apply dx/dy (8 pixels / 2 lines per step) and compute
    /// the new VRAM offset.
    pub(crate) fn step(&mut self) {
        self.prev_x = self.x;
        self.prev_y = self.y;

        let mut x = self.x;
        match self.dx {
            1 => x = (x + 8).min(BROOM_MAX_X),
            -1 => x = x.saturating_sub(8),
            _ => {}
        }
        self.x = x & 0xFFF8;

        let mut y = self.y;
        match self.dy {
            1 => y = y.saturating_add(2).min(BROOM_MAX_Y),
            -1 => y = y.saturating_sub(2),
            _ => {}
        }
        self.y = y;

        self.vmem_offset =
            crate::blitting::compute_offset(u32::from(self.x), u32::from(self.y)) as u16;
    }

    /// CS:330D — the move was blocked: stop and go back.
    pub(crate) fn revert(&mut self) {
        self.dx = 0;
        self.dy = 0;
        self.x = self.prev_x;
        self.y = self.prev_y;
    }

    /// CS:332D..3338 — erase the old frame, advance the animation and draw.
    pub(crate) fn redraw(&mut self, gc: &mut CGAEmulator) {
        self.restore_background(gc, false);
        self.step_counter = self.step_counter.wrapping_add(2);
        self.draw(gc);
    }

    /// CS:33A0 — take the broom off the screen for a moment.
    pub(crate) fn hide(&self, gc: &mut CGAEmulator) {
        self.restore_background(gc, false);
    }

    /// CS:3339 — put the broom back after `hide`.
    pub(crate) fn show(&mut self, gc: &mut CGAEmulator) {
        self.draw(gc);
    }

    /// CS:33A0 — restore the save-under, unless there's nothing saved.
    fn restore_background(&self, gc: &mut CGAEmulator, force: bool) {
        if self.no_background && !force {
            return;
        }
        if let Some(bg) = self.background {
            bitblt_blocks(gc, usize::from(self.backbuf_offset), &bg);
            gc.framebuffer_ref().broom_erased();
        }
    }

    /// CS:3339 — OR the current frame onto the screen, saving what was under it.
    fn draw(&mut self, gc: &mut CGAEmulator) {
        let mut frame = BROOM_FRAMES.get(usize::from(self.step_counter / 2));
        if frame == 0 {
            self.step_counter = 0;
            frame = BROOM_FRAMES.get(0);
        }

        let Some(bg) = self.background else {
            return;
        };

        self.backbuf_offset = self.vmem_offset;
        self.no_background = false;

        let rows = BROOM_DESC.height();
        let cols = BROOM_DESC.width();
        let sprite = ds().words(usize::from(frame), rows * cols);
        let saved = slot_words_mut(bg, rows * cols);

        let notes = gc.framebuffer();
        let mut fb = gc.get_framebuffer_mut();
        let mut row_start = usize::from(self.vmem_offset);
        for row in 0..rows {
            for col in 0..cols {
                let p = row_start + col * 2;
                let under = u16::from_le_bytes([fb[p], fb[p + 1]]);
                let i = row * cols + col;
                saved[i] = under;
                let [lo, hi] = (sprite[i] | under).to_le_bytes();
                fb[p] = lo;
                fb[p + 1] = hi;
            }
            row_start ^= PLANE_OFFSET;
            if row_start & PLANE_OFFSET == 0 {
                row_start += BYTES_PER_LINE;
            }
        }
        // Noted before the screen is let go, so the modern look never sees
        // the broom without the note or the note without the broom.
        notes.broom_drawn(
            usize::from(self.vmem_offset),
            usize::from(self.step_counter / 2),
        );
        drop(fb);
        gc.set_needs_redraw();
    }

    /// CS:3445 — the cat leaves a footprint each time it walks into a new
    /// 8-pixel zone of the floor (up to 4 per zone), when it is walking
    /// (left or not).
    pub(crate) fn update_footprints(
        &mut self,
        gc: &mut CGAEmulator,
        cat_x: u32,
        cat_y: u32,
        walking_left: Option<bool>,
    ) {
        let Some(walking_left) = walking_left else {
            return;
        };
        if cat_y < 0xB4 {
            return;
        }

        let zone = ((cat_x + 12) >> 3) as usize;
        if zone > 0x27 || self.last_footprint_zone as usize == zone {
            return;
        }
        self.last_footprint_zone = zone as u16;

        let count = &mut self.footprints[zone];
        if *count < MAX_FOOTPRINTS {
            *count += 1;
            let count = *count;
            draw_footprint_marker(gc, zone, count, Some(walking_left));
        }
    }

    #[cfg(test)]
    fn set_position(&mut self, x: u16, y: u8) {
        self.x = x;
        self.y = y;
    }
}

impl Collidable for Broom {
    fn x(&self) -> u32 {
        u32::from(self.x)
    }

    fn y(&self) -> u32 {
        u32::from(self.y)
    }

    /// CS:33D3 — broom vs cat.
    fn bounds(&self) -> Bounds {
        Bounds {
            right: 0x10,
            left: 0x18,
            up: 0x1E,
            down: 0x0E,
        }
    }
}

/// CS:3481 — draw the footprint marker for `zone` showing `count` footprints,
/// after one laid walking left or not, or one swept away (None).
fn draw_footprint_marker(gc: &mut CGAEmulator, zone: usize, count: u8, walking_left: Option<bool>) {
    let marker = |count: u8| FOOTPRINT_MARKERS + u16::from(count) * 10;
    let words = |count: u8| -> [u16; FOOTPRINT_ROWS] {
        ds().words(usize::from(marker(count)), FOOTPRINT_ROWS)
            .try_into()
            .expect("a footprint marker's rows")
    };
    let offset = FOOTPRINT_ROW_OFFSET + (zone << 1);
    gc.framebuffer_ref().footprints_marked(
        zone,
        offset,
        usize::from(count),
        words(count),
        words(0),
        walking_left,
    );
    let sprite = MemoryReference::from_addr(marker(count), FOOTPRINT_MARKER_DESC);
    bitblt_blocks(gc, offset, &sprite);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_clamps_to_floor_and_walls() {
        let mut b = Broom::default();
        b.set_position(0x130, 0xA4);
        b.dx = 1;
        b.dy = 1;
        b.step();
        assert_eq!((b.x, b.y), (0x130, 0xA5));

        b.set_position(0, 1);
        b.dx = -1;
        b.dy = -1;
        b.step();
        assert_eq!((b.x, b.y), (0, 0));

        b.revert();
        assert_eq!((b.x, b.y, b.dx, b.dy), (0, 1, 0, 0));
    }
}
