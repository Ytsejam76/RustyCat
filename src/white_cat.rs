use crate::blitting::{allocate_slot, bitblt_blocks, blit_masked_blend, compute_offset};
use crate::cat_state::Cat;
use crate::cga::cga_emu::CGAEmulator;
use crate::clock_tick::{ClockTick, is_in_vertical_retrace};
use crate::collidable::{Bounds, Collidable};
use crate::constants::{BIN_HEIGHT, BIN_LANDING_TRIGGER, BIN_LVL_IDX, BIN_LVL_THRES};
use crate::random::{random_masked, random8};
use crate::screen_elements::WHITE_CAT_SPRITE;
use crate::types::{BlockDesc, MemoryReference};

const INIT_COUNTER_VALUE: u8 = 0x1b;

#[derive(Clone, Debug)]
pub(crate) struct WhiteCat {
    counter: u8,          // u8,  DS:1D59
    hit_latch: bool,      // u8,  DS:1D58
    last_tick: ClockTick, // u16, DS:1D5A
    x: u32,               // u16, DS:1D5C (AX in 22f7)
    y: u32,               // u8,  DS:1D5F (DL in 22f7)
    probe_band: u8,       // u8,  DS:1D5E (used in 226d path)
    desc: BlockDesc,      // u16, DS:1D64 (packed rows/words)
    prev_desc: BlockDesc, // u16, DS:1D66
    offset: usize,        // u16, DS:1D62
    prev_offset: usize,   // u16, DS:1D60
    last_bin_idx: usize,  // u8,  DS:1028
    back_buffer: MemoryReference,
    /// Whether the sprite is drawn on the screen: what the modern look needs
    /// to know, which draws the stray cats itself and keeps the sprite off.
    painted: bool,
}

impl Default for WhiteCat {
    fn default() -> Self {
        let desc = BlockDesc::new(27, 2);

        Self {
            counter: 0,
            hit_latch: false,
            last_tick: ClockTick::new(0),
            x: 0,
            y: 0,
            probe_band: 0,
            desc,
            prev_desc: desc,
            offset: 0,
            prev_offset: 0,
            last_bin_idx: 0,
            back_buffer: allocate_slot(desc),
            painted: false,
        }
    }
}

impl WhiteCat {
    /// DS:1D58 — the white cat was hit, which calls the dog. Clears it.
    pub(crate) fn take_hit_latch(&mut self) -> bool {
        std::mem::take(&mut self.hit_latch)
    }

    pub(crate) fn is_active(&self) -> bool {
        self.counter != 0
    }

    pub(crate) fn reset(&mut self) {
        self.counter = 0;
    }

    /// CS:2216
    pub(crate) fn tick(&mut self, gc: &mut CGAEmulator, cat: &Cat, difficulty_level: usize) {
        let now = ClockTick::now();
        if now == self.last_tick {
            return;
        }
        if !is_in_vertical_retrace() {
            return;
        }
        self.last_tick = now;

        if self.probe_collision(cat) {
            return;
        }

        if self.counter == 0 {
            let y = cat.y();
            if !BIN_HEIGHT.iter().any(|band| *band == y + 2) && random8() > 5 {
                return;
            }

            let (mut cx, mut dl) = self.pick_spawn_params(difficulty_level);
            dl = dl.wrapping_add(0x03);
            self.probe_band = dl as u8;

            let r = random_masked(0x07) as u32;
            cx = cx.wrapping_add(r).wrapping_add(0x0006);
            self.x = cx;

            self.counter = INIT_COUNTER_VALUE;
        }

        self.counter -= 1;

        let (y, height) = if self.counter > 13u8 {
            (
                self.probe_band
                    .wrapping_add(self.counter)
                    .wrapping_sub(0x0f),
                27u8 - self.counter,
            )
        } else {
            (
                self.probe_band
                    .wrapping_add(0x0c)
                    .wrapping_sub(self.counter),
                self.counter,
            )
        };

        self.desc = BlockDesc::new(height, 2);
        self.y = y.into();
        self.offset = compute_offset(self.x, self.y);

        // Told before the screen changes, so the lid keeps step with the cat.
        let showing = (self.counter != 0).then(|| (self.x as usize, usize::from(height)));
        gc.framebuffer_ref().bin_pop(showing);

        // The modern look draws the white cat itself: the sprite is left out
        // (and put back out of the way if the look has just changed).
        let modern = gc.framebuffer_ref().modern_look();
        if !modern || self.painted {
            self.restore_previous(gc);
            self.painted = false;
        }

        if self.probe_collision(cat) {
            gc.framebuffer_ref().bin_pop(None);
            return;
        }

        if self.counter == 0 {
            return;
        }

        self.prev_offset = self.offset;
        self.prev_desc = self.desc;

        if modern {
            return;
        }
        self.painted = true;
        blit_masked_blend(
            gc,
            self.offset,
            self.back_buffer.with_desc(self.desc),
            WHITE_CAT_SPRITE.with_desc(self.desc),
        );
    }

    fn restore_previous(&mut self, gc: &mut CGAEmulator) {
        if self.counter == 0x1a {
            return;
        }

        let desc = self.prev_desc;
        let backbuf = self.back_buffer.with_desc(desc);
        bitblt_blocks(gc, self.prev_offset, &backbuf);
    }

    fn probe_collision(&mut self, cat: &Cat) -> bool {
        if !self.is_active() {
            return false;
        }

        let hit = self.collision(cat);
        if hit {
            self.hit_latch = true;
        }
        hit
    }

    // DS:22F7
    pub(crate) fn collision_gate(&mut self, cat: &Cat) -> bool {
        self.probe_collision(cat)
    }

    // CS:15D0
    fn pick_spawn_params(&mut self, difficulty_lvl: usize) -> (u32, u32) {
        assert_eq!(difficulty_lvl, difficulty_lvl & 7);
        let thres = usize::from(BIN_LVL_THRES.get(difficulty_lvl));

        loop {
            let mut rnd = random_masked(0x07) as usize;
            if rnd > thres {
                continue;
            }

            rnd += usize::from(BIN_LVL_IDX.get(difficulty_lvl));
            if rnd == self.last_bin_idx {
                continue;
            }

            self.last_bin_idx = rnd;
            let (band_idx, gate) = BIN_LANDING_TRIGGER[rnd]; // u8, DS:0FF0 table
            let dl_band = BIN_HEIGHT[band_idx]; // u8, DS:1D5E
            let cx = gate << 2; // u16, DS:1D5C
            return (cx, dl_band);
        }
    }
}

impl Collidable for WhiteCat {
    fn x(&self) -> u32 {
        self.x
    }

    fn y(&self) -> u32 {
        self.y
    }

    fn bounds(&self) -> Bounds {
        Bounds {
            left: 24,
            right: 16,
            up: self.desc.height() as u32,
            down: 14,
        }
    }
}
