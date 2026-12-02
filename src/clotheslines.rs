#![allow(unused)]
use crate::alley_cat::{SPRITE_BYTE_053A, SPRITE_BYTE_053D};
use crate::blitting::*;
use crate::cat_state::{Cat, DanglingState};
use crate::cga::cga_emu::CGAEmulator;
use crate::clock_tick::{ClockTick, TICK_LENGTH};
use crate::collidable::{Bounds, Collidable};
use crate::constants::{CLOTHESLINE_VIS_BASE, SCORES};
use crate::game_data::{ByteTable, ds};
use crate::gameplay_metrics::CLOTHESLINE;
use crate::item::ThrownItem;
use crate::random::{random, random_masked, random8};
use crate::scene::{Garment, GarmentKind, MouseInfo};
use crate::screen_elements::{
    BLURRY_CAT, BLURRY_CAT_DESC, CLOTHES_PATTERN_NARROW, CLOTHES_PATTERN_WIDE,
    CLOTHESLINES_MOUSE_SPRITES, CLOTHESLINES_SCORE_SPRITES, RANDOM_CLOTHES,
};
use crate::screen_metrics::SCREEN;
use crate::sound_service::SoundService;
use crate::types::{BlockDesc, HorizDirection, MemoryReference, VertDirection};
use bytemuck::cast_slice;
use log::{debug, info};
use std::sync::LazyLock;
use std::time::Instant;

const ANIM_DEFAULT_VALUE: i32 = 16;

// DS:0532..053A (bytes)
pub(crate) const ANIM_DELAY_TABLE: ByteTable = ByteTable(0x0532);

// DS:0517..051D
pub(crate) const CLOTHESLINE_BLOCK_SRC_OFFSETS: [usize; 3] = [0x3BE, 0x641, 0xDBE];

// DS:051D..051F
pub(crate) const CLOTHESLINE_OVERLAY_DEST_OFFSETS: [usize; 3] = [0x140, 0x68F, 0xB40];

// DS:0526..0529
pub(crate) const CLOTHESLINE_STEP: [i32; 3] = [3, 0, 3];

// DS:0529..052C
pub(crate) const CLOTHESLINE_DIRECTION: [HorizDirection; 3] = [
    HorizDirection::Leftward,
    HorizDirection::Rightward,
    HorizDirection::Leftward,
];

const LEN_PLANE0: usize = 0x27F;
const LEN_PLANE1: usize = 0x280;

// DS:052C..0530
pub(crate) const CLOTHESLINE_OFFSET: [u8; 3] = [0x80, 0x30, 0];

const INITIAL_DEST_OFFSETS: [usize; 3] = [0x140, 0x640, 0xB40];

// DS:0541..0543
pub(crate) const CLOTHESLINE_START_IDX: [usize; 3] = [0, 9, 10]; // u8[3], DS:0541

// DS:2ABA
pub(crate) const CLOTHESLINE_STYLE: ByteTable = ByteTable(0x2ABA);

// original has per-line Y at DS:1F36..1F38 - these seem to be constant
const MOUSE_Y: [u32; 3] = CLOTHESLINE_Y;

// DS:1F6E..1F76 (bytes)
const DIFFICULTY_THRES_TABLE: ByteTable = ByteTable(0x1F6E);

const LINE_UPDATE_INTERVAL: u32 = 54; // Interval between clothesline updates

const CLOTHES_MASK_WORDS: usize = 32;

// Vertical positions used by the clotheslines (DS:1F36..1F38).
const CLOTHESLINE_Y: [u32; 3] = [0, 32, 64];

// These are hardcoded values in the original code embedded within
// the try_hook_cat_grid. No such array is present in the data segment.
const CLOTHESLINE_ROWS: [u8; 3] = [8, 40, 72]; // CS:17B0..17C3

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HookCatResult {
    None,
    Blocked,
    Scored,
}

#[inline]
fn compute_visibility_byte_and_mask(value: u32) -> (usize, u8) {
    let shifted = value >> 3;
    let bit_index = (shifted & 0x07) as u8;
    let byte_index = shifted >> 3;
    let mask = 0x80u8 >> bit_index;
    (byte_index as usize, mask)
}

#[inline]
fn anim_add_dir(anim: i32, dir: HorizDirection) -> i32 {
    match dir {
        HorizDirection::Rightward => {
            if anim == CLOTHESLINE.anim_reset_sentinel as i32 {
                0
            } else {
                anim + 1
            }
        }
        HorizDirection::Leftward => {
            if anim == 0 {
                CLOTHESLINE.anim_reset_sentinel as i32
            } else {
                anim - 1
            }
        }
        HorizDirection::Still => anim,
    }
}

#[derive(Clone, Debug)]
struct Clothesline {
    // Mouse properties
    x: u32,                         //  u16, ds:1F30,1F32,1F34
    y: u32, // original has per-line Y at DS:1F36..1F38 - these seem to be constant
    direction: HorizDirection, // u8, ds:1F3C,1F3D,1F3E  (+1 / -1)
    prev_direction: HorizDirection, // DS:1f3F,1F40,1F41

    active: u32,          // u8, ds:1F48,1F49,1F4A  (1 = enabled)
    hook_active: bool,    // u8, ds:1F50,1F51,1F52 (0/1)
    last_tick: ClockTick, // u16, ds:1F53,1F55,1F57
    frame_toggle: u8,     // anim A/B flip (DS:1F4D..4F)
    screen_off: usize,    // last VRAM byte offset (DS:1F42..46)
    // no extra state beyond the original fields
    mouse_bg: MemoryReference, // DS:1F59 - slot for the saved walk background (mouse_bg_save @ DS:1F59); restored at 1723:254D‑2563

    idx: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Clotheslines {
    last_draw_dest: usize, // DS:1F4B
    last_tick: ClockTick,  // DS:1F65, was `tick`: this is the last BIOS tick seen (DS:1F65)
    step: u32,             // DS:1F69,
    line_idx: usize,       // DS:1F6C, which line to update this tick (DS:1F6C)
    idx: usize,            // DS:052F
    mask: u8,              // DS:0540
    anim: i32,             // DS:0525
    lines: [Clothesline; 3],
    active: u32, // u8, DS:0531 - it's incremented/decremented, looks like an animation delay
    pending_score: Option<u16>,
    visibility_flags: [u8; 18], // u8, DS:1016..1027 (15 flags + 3 bytes at 1025..1027)

    masks_buffer: MemoryReference, // DS:04D7..0517

    sprite_idx: usize, // u16, DS:2ACA

    enable_movement_flag: bool, // DS:04D6
    speed_flag: bool,           // u8, DS:1664 clotheslines.speed_flag

    /// What hangs on each line, for the modern look (not in the original,
    /// which only has the pixels): kept in step with the scrolling.
    laundry: [Vec<Garment>; 3],
    /// What the last slot built holds: each piece's offset in the slot.
    slot: Vec<(i32, GarmentKind)>,
    /// A number for the next piece hung.
    hung: u32,
}

impl Default for Clotheslines {
    fn default() -> Self {
        Self {
            last_draw_dest: 0,
            last_tick: ClockTick::new(0),
            step: 0,
            line_idx: 0,
            idx: 0,
            mask: 0,
            anim: 0,
            lines: std::array::from_fn(Clothesline::new),
            active: 1,
            pending_score: None,
            visibility_flags: [0; 18],
            masks_buffer: allocate_slot(BlockDesc::new(1, CLOTHES_MASK_WORDS as u8)),

            sprite_idx: 0,
            enable_movement_flag: false,
            speed_flag: false,
            laundry: Default::default(),
            slot: Vec::new(),
            hung: 0,
        }
    }
}

impl Clothesline {
    fn new(idx: usize) -> Self {
        Self {
            x: 0,
            y: MOUSE_Y[idx],
            direction: HorizDirection::Still,
            prev_direction: HorizDirection::Still,
            active: 0,
            hook_active: false,
            last_tick: ClockTick::new(0),
            frame_toggle: 0,
            screen_off: 0,
            mouse_bg: allocate_slot(BlockDesc::new(8, 2)), // 8×2 words, matches 0x0802 count used by the original restore
            idx,
        }
    }
}

impl Clotheslines {
    #[inline]
    pub(crate) fn set_idx(&mut self, val: usize) {
        self.idx = val;
    }

    #[inline]
    pub(crate) fn idx(&self) -> usize {
        self.idx
    }

    #[inline]
    pub(crate) fn set_mask(&mut self, val: u8) {
        self.mask = val;
    }

    #[inline]
    pub(crate) fn mask(&self) -> u8 {
        self.mask
    }

    #[inline]
    pub(crate) fn take_pending_score(&mut self) -> Option<u16> {
        self.pending_score.take()
    }

    #[inline]
    pub(crate) fn clothesline_x(&self, idx: usize) -> u32 {
        self.lines[idx].x()
    }

    /// CS:2567
    ///
    /// Returns `true` iff CF would be set in the original code
    /// (collision + either “busy” or “hook/release happened”).
    pub(crate) fn try_hook_cat(
        &mut self,
        gc: &mut CGAEmulator,
        cat: &mut Cat,
        sound_service: &mut SoundService,
    ) -> bool {
        for (idx, line) in self.lines.iter_mut().enumerate() {
            let hook_result = line.try_hook_cat(gc, cat, sound_service);
            if hook_result != HookCatResult::None {
                if hook_result == HookCatResult::Scored {
                    self.pending_score = Some(SCORES[idx]);
                }
                return true;
            }
        }

        false
    }

    /// CS:17B0..1815 — snap-to-clothesline hook used during landing.
    pub(crate) fn try_hook_cat_grid(&mut self, cat: &mut Cat) -> bool {
        let band = (cat.y as u8) & 0xF8;
        let mut line_idx = None;
        for (idx, row) in CLOTHESLINE_ROWS.iter().enumerate() {
            if band == *row {
                line_idx = Some(idx);
                break;
            }
        }
        let Some(line_idx) = line_idx else {
            return false;
        };

        let mut adjusted_x = cat.x as u16;
        if line_idx == self.idx && (0..=3).contains(&self.anim) {
            if line_idx == 1 {
                let delta = ((self.anim + 1) as u16) * 4;
                adjusted_x = adjusted_x.wrapping_sub(delta);
            } else {
                let delta = ((4 - self.anim) as u16) * 4;
                adjusted_x = adjusted_x.wrapping_add(delta);
            }
        }

        let vis_base = CLOTHESLINE_VIS_BASE[line_idx];
        let probe_x = adjusted_x.wrapping_add(10);
        let (vis_idx, mask) = compute_visibility_byte_and_mask(probe_x as u32);

        let idx = vis_base + vis_idx;
        if (self.visibility_flags[idx] & mask) == 0 {
            return false;
        }

        cat.y = band as u32;
        let phase = u32::from(band) + 50;
        cat.set_y_phase(phase);
        cat.x &= 0xFFF8;
        cat.dangling = DanglingState::Flying;
        true
    }

    #[inline]
    pub(crate) fn inc_anim(&mut self, val: i32) {
        self.anim += val;
    }

    #[inline]
    pub(crate) fn set_anim(&mut self, val: i32) {
        self.anim = val;
    }

    #[inline]
    pub(crate) fn anim(&self) -> i32 {
        self.anim
    }

    /// Pass the three line Y positions you want (they exist in the original at DS:1F36..1F38).
    pub(crate) fn reset(&mut self, left_side: bool) {
        self.last_tick = ClockTick::new(0);
        self.line_idx = 0;
        self.anim = ANIM_DEFAULT_VALUE;
        self.idx = 0;
        self.active = 1;
        self.enable_movement_flag = false;
        self.speed_flag = false;
        self.visibility_flags.fill(0);
        self.visibility_flags[15] = CLOTHESLINE_VIS_BASE[0] as u8;
        self.visibility_flags[16] = CLOTHESLINE_VIS_BASE[1] as u8;
        self.visibility_flags[17] = CLOTHESLINE_VIS_BASE[2] as u8;

        let seed_x: u32 = if left_side {
            CLOTHESLINE.seed_x_right
        } else {
            0
        };
        let seed_dir = if left_side {
            HorizDirection::Leftward
        } else {
            HorizDirection::Rightward
        };

        let now = ClockTick::now();
        for line in self.lines.iter_mut() {
            line.x = seed_x;
            line.last_tick = now;
            line.direction = seed_dir;
            line.prev_direction = seed_dir;
            line.active = 1;
            line.hook_active = false;
            line.frame_toggle = 0;
            line.screen_off = 0;
        }
    }

    #[inline]
    pub(crate) fn active(&self) -> u32 {
        self.active
    }

    #[inline]
    pub(crate) fn set_active(&mut self, val: u32) {
        self.active = val;
    }

    #[inline]
    pub(crate) fn active_inc(&mut self) -> u32 {
        self.active += 1;
        self.active
    }

    #[inline]
    pub(crate) fn active_dec(&mut self) -> u32 {
        self.active = self.active.saturating_sub(1);
        self.active
    }

    #[inline]
    pub(crate) fn line_direction(&self, idx: usize) -> HorizDirection {
        self.lines[idx].direction
    }

    #[inline]
    pub(crate) fn update_delay(&mut self, cat_y: u32, level: usize) {
        let level = level & 0x07;
        let base_delay = u32::from(ANIM_DELAY_TABLE.get(level));

        let delay = if cat_y <= CLOTHESLINE.cat_y_delay_threshold {
            base_delay / 4
        } else {
            base_delay
        };

        self.active = delay;
    }

    /// 1723:0633 update_visibility_flags
    ///
    /// Rotates a 5-byte window inside `visibility_flags` with a shared carry.
    ///
    /// - `idx`      DS:052F
    /// - `visibility_start_idx`  DS:0541 (3 entries, one per clothesline)
    /// - `visibility_flags`      DS:1016..1027 (15 flags + 3 bytes at 1025..1027)
    pub(crate) fn update_visibility_flags(
        &mut self,
        active_line_idx: usize, // DS:052F active_line_idx
        carry_in: bool,
    ) {
        let line = (active_line_idx & 0x0003);
        let start = CLOTHESLINE_START_IDX[line];

        let mut carry = carry_in;

        if start == 9 {
            // RCL path: bytes 9,8,7,6,5 (reverse order)
            let mut idx = start;
            for _ in 0..5 {
                let (rot, carry) = rcl(self.visibility_flags[idx], 1, carry);
                self.visibility_flags[idx] = rot;
                idx -= 1; // DEC BX
            }
        } else {
            let mut idx = start;
            for _ in 0..5 {
                let (rot, carry) = rcr(self.visibility_flags[idx], 1, carry);
                self.visibility_flags[idx] = rot;
                idx += 1; // INC BX
            }
        }
    }

    /// Mirrors CS:0661 — returns `true` iff the cat is inside the trigger
    /// window and *not* dangling. Sets `enable_movement_flag` (DS:04D6) when
    /// inside the window and already dangling; otherwise returns `false`.
    pub(crate) fn check_trigger_zone(
        &mut self,
        sprite_idx: usize,
        y_phase: u32,
        cat: &Cat,
    ) -> bool {
        self.enable_movement_flag = false;

        let upper = u32::from(ds()[SPRITE_BYTE_053A + sprite_idx]);
        let lower = u32::from(ds()[SPRITE_BYTE_053D + sprite_idx]);
        if y_phase >= upper || y_phase < lower {
            return false;
        }

        if cat.dangling == DanglingState::Normal {
            return true;
        }

        // Cat is already dangling inside the window
        self.enable_movement_flag = true;
        false
    }

    /// CS:2412..2440 (anim selection gate used by the main loop).
    pub(crate) fn update_anim_logic(&mut self, cat: &Cat) {
        if self.check_trigger_zone(self.idx, cat.y_phase(), cat) {
            let line_idx = self.idx;
            let delta = CLOTHESLINE_STEP[line_idx];
            let next = self.anim + delta;

            let anim = if next < 4 {
                next
            } else {
                loop {
                    let rnd: usize = random_masked(0x03).into();
                    if rnd != 3 && rnd != self.idx {
                        self.idx = rnd;
                        break;
                    }
                }
                CLOTHESLINE_STEP[self.idx]
            };
            self.anim = anim;
        } else {
            let delta = CLOTHESLINE_STEP[self.idx];
            self.inc_anim(delta);

            if self.anim >= 4 {
                if random_masked(0xFF) > CLOTHESLINE.random_switch_threshold {
                    loop {
                        let rnd: usize = random_masked(0x03).into();
                        if rnd != self.idx && rnd != 3 {
                            self.idx = rnd;
                            break;
                        }
                    }
                }
                self.anim = CLOTHESLINE_STEP[self.idx];
            }
        }
    }

    #[inline]
    pub(crate) fn enable_movement_flag(&self) -> bool {
        self.enable_movement_flag
    }

    #[inline]
    pub(crate) fn set_enable_movement_flag(&mut self, val: bool) {
        self.enable_movement_flag = val;
    }

    #[inline]
    pub(crate) fn speed_flag(&self) -> bool {
        self.speed_flag
    }

    #[inline]
    pub(crate) fn set_speed_flag(&mut self, val: bool) {
        self.speed_flag = val;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn animate(
        &mut self,
        gc: &mut CGAEmulator,
        cat: &mut Cat,
        sound_service: &mut SoundService,
        prev_animation_tick: ClockTick,
        cur_difficulty_level: usize,
        collision: bool,
        thrown_item: Option<&ThrownItem>,
        animation_control_flag: &mut u8,
    ) -> ClockTick {
        let mut prev_tick = prev_animation_tick;

        let mut active = self.active as u8;
        active -= 1;
        self.active = active as u32;
        if active != 0 {
            return prev_tick;
        }

        active += 1;
        self.active = active as u32;

        if collision || thrown_item.map(|t| t.y()).unwrap_or(0) != 0 {
            return prev_tick;
        }
        let now = ClockTick::now();

        if now == prev_tick {
            return prev_tick;
        }
        prev_tick = now;

        self.update_delay(cat.y, cur_difficulty_level);

        let y_phase = cat.y_phase();
        let mut idx = self.idx;
        let mut regen = false;

        if self.check_trigger_zone(idx, y_phase, cat) {
            // ZF clear path: inside trigger window & cat not dangling
            let candidate_anim = anim_add_dir(self.anim, CLOTHESLINE_DIRECTION[idx]);
            if candidate_anim < 4 {
                return prev_tick;
            }

            loop {
                let candidate = (random8() & 0x03) as usize;
                if candidate == self.idx || candidate == 3 {
                    continue;
                }
                idx = candidate;
                break;
            }
            regen = true;
        } else {
            debug!(
                "Anim: {}, idx: {idx},  direction: {:?}",
                self.anim, CLOTHESLINE_DIRECTION[idx]
            );
            self.anim = anim_add_dir(self.anim, CLOTHESLINE_DIRECTION[idx]);

            if self.anim >= 4 {
                regen = true;

                if random8() <= CLOTHESLINE.hook_random_threshold {
                    loop {
                        let candidate = random_masked(0x03);
                        if candidate == 3 {
                            continue;
                        }

                        let candidate_idx: usize = candidate.into();
                        if self.check_trigger_zone(candidate_idx, y_phase, cat) {
                            continue;
                        }
                        idx = candidate_idx;
                        break;
                    }
                }
            }
        }

        if regen {
            self.idx = idx; // [0x052F]

            self.anim = CLOTHESLINE_STEP[idx];

            let level = cur_difficulty_level & 0x7;
            let orient_mask = CLOTHESLINE_OFFSET[idx];
            let style = CLOTHESLINE_STYLE.get(level);

            self.prepare(style, orient_mask);

            if self.idx != 1 {
                let carry1 = (self.mask & 1) != 0;
                self.mask >>= 1;
                self.update_visibility_flags(idx, carry1);

                let carry1 = (self.mask & 1) != 0;
                self.mask >>= 1;
                self.update_visibility_flags(idx, carry1);
            } else {
                // idx == 1: two logical SHR on temp (carry from bit1), no write-back,
                // then SHR temp once (carry from bit0), like the assembly.
                let carry1 = (self.mask & 0x02) != 0;
                self.update_visibility_flags(idx, carry1);

                let carry1 = (self.mask & 0x01) != 0;
                self.mask >>= 1;
                self.update_visibility_flags(idx, carry1);
            }
        }

        idx = self.idx;

        if self.enable_movement_flag {
            let mut x = cat.x;
            if self.idx != 1 {
                cat.cur_offset += 1;
                x += 4;
                if x >= CLOTHESLINE.line_x_max {
                    cat.set_control_state(0x11);
                    cat.vert_dir = VertDirection::Downward;
                    *animation_control_flag = 1;
                    cat.vert_step = 24;
                    cat.set_speed(1);
                    cat.reset_state();
                } else {
                    cat.x = x;
                }
            } else {
                cat.cur_offset -= 1;
                let old_x = x;
                x -= 4;

                if x < CLOTHESLINE.line_x_min || x > old_x {
                    // CS:059E
                    cat.set_control_state(0x11);
                    cat.vert_dir = VertDirection::Downward;
                    *animation_control_flag = 1;
                    cat.vert_step = 24;
                    cat.set_speed(1);
                    cat.reset_state();
                } else {
                    cat.x = x;
                }
            }
        }

        if idx == 1 {
            // Middle line (CLD path in the original): source points at the start, shift left.
            let src0 = CLOTHESLINE_BLOCK_SRC_OFFSETS[idx];
            let dst0 = src0
                .checked_sub(1)
                .expect("CLOTHESLINE_BLOCK_SRC_OFFSETS[idx] must be > 0");

            memcpy_vmem_to_vmem(gc, dst0, src0, LEN_PLANE0);

            let src1 = src0 + SCREEN.plane_offset;
            let dst1 = src1
                .checked_sub(1)
                .expect("CLOTHESLINE_BLOCK_SRC_OFFSETS[idx] + plane_offset must be > 0");

            memcpy_vmem_to_vmem(gc, dst1, src1, LEN_PLANE1);
            // The modern look's record of the hanging cat and the mouse
            // moves with the line.
            gc.framebuffer_ref()
                .bytes_moved(&[src0..src0 + LEN_PLANE0, src1..src1 + LEN_PLANE1], -1);
        } else {
            // Outer lines (STD path in the original): table stores the *end* of the span.
            let src_end0 = CLOTHESLINE_BLOCK_SRC_OFFSETS[idx];
            let src0 = src_end0
                .checked_sub(LEN_PLANE0 - 1)
                .expect("CLOTHESLINE_BLOCK_SRC_OFFSETS[idx] must be >= LEN_PLANE0");
            let dst0 = src0 + 1;

            memcpy_vmem_to_vmem(gc, dst0, src0, LEN_PLANE0);

            let src_end1 = src_end0 + SCREEN.plane_offset;
            let src1 = src_end1
                .checked_sub(LEN_PLANE1 - 1)
                .expect("CLOTHESLINE_BLOCK_SRC_OFFSETS[idx] + plane_offset must be >= LEN_PLANE1");
            let dst1 = src1 + 1;

            memcpy_vmem_to_vmem(gc, dst1, src1, LEN_PLANE1);
            gc.framebuffer_ref()
                .bytes_moved(&[src0..src0 + LEN_PLANE0, src1..src1 + LEN_PLANE1], 1);
        }

        // The modern look's record of the line moves with it; a slot just
        // built comes in column by column at the line's edge (the left for
        // the lines that move right, the right for the middle one), the
        // column `phase` there now.
        let step = if idx == 1 { -4 } else { 4 };
        for g in &mut self.laundry[idx] {
            g.x += step;
        }
        if regen {
            let edge = if idx == 1 { 316 } else { 0 };
            self.hang_slot(idx, edge - self.anim * 4);
        }
        self.laundry[idx].retain(|g| (-16..336).contains(&g.x));
        self.show_laundry(gc, idx);

        let mut dest = CLOTHESLINE_OVERLAY_DEST_OFFSETS[idx];
        let phase = self.anim as usize;

        let words = slot_words(self.masks_buffer, CLOTHES_MASK_WORDS);
        let bytes = cast_slice(words);
        for i in 0..16 {
            let table_idx = phase + i * 4;
            let value = bytes[table_idx];

            gc.poke_byte(dest, value);

            dest ^= SCREEN.plane_offset;
            if (dest & SCREEN.plane_offset) == 0 {
                dest += 0x50;
            }
        }

        prev_tick
    }

    /// initial_plot (CS:2A83)
    ///
    /// Notes / names:
    /// - visibility_flags: DS:1016.. (seen used as `[BX+SI+0x1016]`)
    /// - sprite_idx: DS:2ACA (word) – index/selector consumed by `blit_clothesline_span`
    /// - clothes_lines_animation: DS:0525 (byte)
    /// - idx: DS:052F (word)
    /// - clothesline_active: DS:0531 (byte)
    pub(crate) fn plot(&mut self, gc: &mut CGAEmulator, difficulty_lvl: usize) {
        // Clear 15 bytes at DS:1016..1024 (loop over BX from 0x0F down to 1).
        // CS:2A83..2A89: clear visibility flags (writes [BX + 0x1015], then BX-- until 0)
        // This is "visibility_flag-1" because they start at 0x1015 and count down.
        self.visibility_flags.fill(0);
        self.visibility_flags[15] = CLOTHESLINE_VIS_BASE[0] as u8;
        self.visibility_flags[16] = CLOTHESLINE_VIS_BASE[1] as u8;
        self.visibility_flags[17] = CLOTHESLINE_VIS_BASE[2] as u8;
        for line in &mut self.laundry {
            line.clear();
        }

        // 2A8B..2A98: first span
        // DI=0x0140, BH=0x80, sprite_idx=0
        for i in 0..3 {
            let sprite_idx = 5 * i;

            self.blit_clothesline_span(
                gc,
                INITIAL_DEST_OFFSETS[i],
                CLOTHESLINE_OFFSET[i],
                sprite_idx,
                difficulty_lvl,
            );
            self.show_laundry(gc, i);
        }

        // 2AB5..2AC0: reset globals
        self.anim = ANIM_DEFAULT_VALUE; // DS:0525
        self.idx = 0; // DS:052F

        // 2AC0..2AC5: arm the animate_clothes_lines gate
        self.active = 1; // DS:0531
    }

    // CS:2AC6
    fn blit_clothesline_span(
        &mut self,
        gc: &mut CGAEmulator,
        dest: usize,               // DI (offset within B800)
        offset: u8,                // BH
        sprite_index_param: usize, // DS:2ACA (0,5,10 in initial_plot)
        difficulty_lvl: usize,
    ) {
        // DS:2AC9
        // I don't think we need this. I guess it was just to save BH and restore it at the end
        //self.blit_span_boh = offset;

        // DS:2AC4 - looks like a counter which gets recycled many times.
        // last_sprite = 0u8e;
        let mut dest = dest;
        let style = CLOTHESLINE_STYLE.get(difficulty_lvl & 7); // BL

        for i in 0..20 {
            // CS:2AC4.. build a 16x2 block in RAM buffer 1010:04D7

            // This writes into self.masks_buffer buffer and sets DS:0540 (visibility_mask_temp)
            self.prepare(offset, style);
            // The slot's left edge: the line's spans start at the screen's
            // left, 16 pixels a slot.
            let line = sprite_index_param / 5;
            self.hang_slot(line, i * 16);

            bitblt_blocks(
                gc,
                dest,
                &self.masks_buffer.with_desc(BlockDesc::new(16, 2)),
            );

            // CS:2AF3.. pack DS:0540 (2-bit mask) into DS:1016 visibility_flags
            let row = (i >> 2) as usize; // BL >>= 2

            // (~counter & 3) << 1  => 0,2,4,6 in reverse order
            let lane_shift = ((!i) & 0x03) << 1;

            let two_bit_mask = self.mask; // DS:0540
            let packed = two_bit_mask << lane_shift;

            // visibility_flags base is DS:1016, indexed by (row + sprite_index_param)
            let idx = row + sprite_index_param;
            self.visibility_flags[idx] |= packed;

            // advance
            dest += 4;
        }
    }

    // CS:067D
    fn prepare(&mut self, lower_bound: u8, higher_bound: u8) {
        self.mask = 0;
        self.slot.clear();

        {
            let mut buffer = slot_words_mut(self.masks_buffer, CLOTHES_MASK_WORDS);
            buffer.fill(0xAAAA);
            buffer[2] = 0x4444;
            buffer[3] = 0x4444;
        }

        let [lb, hb]: [_; 2] = random().to_le_bytes();

        if lb < lower_bound || hb <= higher_bound {
            return;
        }

        let rnd = random_masked(0xFF);

        if rnd < CLOTHESLINE.rnd_first_threshold {
            let mut buffer = slot_words_mut(self.masks_buffer, CLOTHES_MASK_WORDS);
            Self::fill_mask_segment(buffer, 0, CLOTHES_PATTERN_WIDE);
            self.mask = 3;
            self.slot.push((0, GarmentKind::Shirt));
        } else if rnd < CLOTHESLINE.rnd_second_threshold {
            let mut buffer = slot_words_mut(self.masks_buffer, CLOTHES_MASK_WORDS);
            Self::fill_mask_segment(buffer, 0, CLOTHES_PATTERN_NARROW);
            self.mask = 3;
            self.slot.push((0, GarmentKind::Pants));
        } else {
            let cloth_mask = {
                let mut buffer = slot_words_mut(self.masks_buffer, CLOTHES_MASK_WORDS);
                Self::plot_random_cloth_inner(buffer, 0)
            };
            self.mask = cloth_mask << 1;
            if cloth_mask != 0 {
                self.slot.push((0, GarmentKind::Sock));
            }

            let cloth_mask = {
                let mut buffer = slot_words_mut(self.masks_buffer, CLOTHES_MASK_WORDS);
                Self::plot_random_cloth_inner(buffer, 2)
            };
            self.mask |= cloth_mask;
            if cloth_mask != 0 {
                self.slot.push((8, GarmentKind::Sock));
            }
        }
    }

    /// Hang what the last slot built holds on `line`, the slot's left edge
    /// at `x` (pixels).
    fn hang_slot(&mut self, line: usize, x: i32) {
        for &(dx, kind) in &self.slot {
            self.hung = self.hung.wrapping_add(1);
            self.laundry[line].push(Garment {
                x: x + dx,
                kind,
                seed: self.hung,
            });
        }
    }

    /// Tell the modern look what hangs on `line`.
    fn show_laundry(&self, gc: &CGAEmulator, line: usize) {
        gc.framebuffer_ref().laundry(line, &self.laundry[line]);
    }

    // CS:06DE
    // XXX: return value needs to be u8 for now
    fn plot_random_cloth_inner(buffer: &mut [u16], offset_bytes: usize) -> u8 {
        let index = random_masked(0x0006) as usize;

        if index == 6 {
            0
        } else {
            let index = index >> 1; // We adjust for 16-bit offsets

            debug!("rendering clothes: {index}");
            Self::fill_mask_segment(buffer, offset_bytes / 2, RANDOM_CLOTHES[index]);

            1
        }
    }

    fn fill_mask_segment(buffer: &mut [u16], start_words: usize, reference: MemoryReference) {
        let total_words = reference.desc().height() * reference.desc().width();
        let end = start_words + total_words;
        copy_reference_to_u16_buffer(&mut buffer[start_words..end], reference);
    }

    pub(crate) fn tick(
        &mut self,
        gc: &mut CGAEmulator,
        collision: bool,             // DS:055A
        cat: &mut Cat,               // DS:0579/057B/055C family
        cur_difficulty_level: usize, // DS:0008
        thrown_item: Option<&ThrownItem>,
        sound_service: &mut SoundService,
    ) {
        let now = ClockTick::now();

        // CS:237F
        if now == self.last_tick {
            return;
        }
        self.last_tick = now;

        // 238A: bail out on collision
        if collision {
            return;
        }

        // 2391..239E: clothes_lines.tick (0..2)
        self.line_idx = (self.line_idx + 1) % 3;

        let line_idx = self.line_idx;

        let line = &mut self.lines[line_idx];
        let collision = line.check_collision_with(thrown_item);

        // CS:23A7
        let hook_result = line.try_hook_cat(gc, cat, sound_service);
        if collision || hook_result != HookCatResult::None {
            if hook_result == HookCatResult::Scored {
                self.pending_score = Some(SCORES[line_idx]);
            }
            return;
        }

        // 23AC..23B5
        if line.hook_active {
            // 23B7..23C5: per-line timing using BIOS tick and table @ 1F53
            let dt: u32 = now.since(line.last_tick).into();
            if dt < LINE_UPDATE_INTERVAL {
                return;
            }

            // 23CA..23E7: choose x direction, reset hook flag, set base step (1F69)
            // Decide direction from cat.x vs midpoint 0x00A0 (23CF..23DA)
            let (x, dir) = if cat.x > SCREEN.center_x as u32 {
                (0, HorizDirection::Rightward)
            } else {
                (CLOTHESLINE.seed_x_right, HorizDirection::Leftward)
            };

            line.x = x;
            line.direction = dir;
            line.hook_active = false;
        }

        line.prev_direction = line.direction;

        // 23F3..240F: choose base step 1F69 depending on DS:1664 / cat.y
        self.step = if self.speed_flag {
            CLOTHESLINE.step_fast
        } else if cat.y > CLOTHESLINE.cat_y_hook_threshold {
            CLOTHESLINE.step_slow
        } else {
            CLOTHESLINE.step_mid
        };

        // If this line is the one the cat is currently on, we do a simpler random decision
        // branch (2412..2422). Otherwise we do dangling / distance-based selection.
        if line_idx == self.idx && line.direction == HorizDirection::Still {
            // 2418..2422: random; then fall through into 248A logic (“random direction if dir==0”)
            let rnd = random_masked(1);
            line.direction = if rnd != 0 {
                HorizDirection::Rightward
            } else {
                HorizDirection::Leftward
            };
        } else if cat.dangling != DanglingState::Normal
            && (line.y..=line.y + CLOTHESLINE.hook_line_y_span).contains(&cat.y)
            && random8() <= DIFFICULTY_THRES_TABLE.get(cur_difficulty_level).into()
        {
            // CS:244B
            self.step = CLOTHESLINE.step_fast;

            // 2451..2463: choose dir toward cat
            line.direction = if line.x >= cat.x {
                HorizDirection::Leftward
            } else {
                HorizDirection::Rightward
            };
        } else {
            // 2466..2492: generic random stop/start behaviour
            let y_thres = if cat.y > CLOTHESLINE.cat_y_hook_threshold {
                if line.direction == HorizDirection::Still {
                    CLOTHESLINE.y_thres_still
                } else {
                    CLOTHESLINE.y_thres_moving
                }
            } else {
                CLOTHESLINE.y_thres_default
            };

            let rnd = random8();
            if rnd <= y_thres {
                match line.direction {
                    HorizDirection::Still => {
                        // 2481..2492: from 0 → ±1
                        line.direction = if (rnd & 1) != 0 {
                            HorizDirection::Rightward
                        } else {
                            HorizDirection::Leftward
                        };
                    }
                    _ => {
                        // 2481..2492: from ±1 → 0 (stop)
                        line.direction = HorizDirection::Still;
                    }
                }
            }
        }

        // 2496..24C2: move this line horizontally by step
        match line.direction {
            HorizDirection::Rightward => {
                line.x += self.step;
                if line.x >= CLOTHESLINE.line_x_stop {
                    line.x = CLOTHESLINE.line_x_stop - 1;
                    line.direction = HorizDirection::Leftward;
                }
            }
            HorizDirection::Leftward => {
                line.x = line.x.saturating_sub(self.step);
            }
            HorizDirection::Still => {
                // no movement when dir == 0
            }
        }

        // 24CC..24D8: compute screen offset for blitting
        let dest = compute_offset(line.x, line.y); // wraps compute_offset
        self.last_draw_dest = dest;

        // 24D8..24ED: if this line is inactive and has any motion (dir|or != 0),
        if line.active == 0
            && (line.direction != HorizDirection::Still
                || line.prev_direction != HorizDirection::Still)
        {
            line.restore_bg(gc);
        }

        let collision = line.check_collision_with(thrown_item);

        // 24F0..24F8: call 265E + clotheslines_try_hook_cat again; exit early on CF
        let hook_result = line.try_hook_cat(gc, cat, sound_service);
        if collision || hook_result != HookCatResult::None {
            if hook_result == HookCatResult::Scored {
                self.pending_score = Some(SCORES[line_idx]);
            }
            return;
        }

        // 24FB..2517: mark this line active and choose sprite source for walk frame
        line.active = 0;

        let sprite_idx = if line.direction == HorizDirection::Still {
            if line.prev_direction == HorizDirection::Still {
                return;
            }
            0
        } else {
            let mut sprite_idx = 1;

            if line.frame_toggle == CLOTHESLINE.frame_toggle_sentinel {
                line.frame_toggle = 0;
            } else {
                line.frame_toggle += 1;
            }
            if (line.frame_toggle & 1) == 0 {
                sprite_idx += 1;
            }

            if line.direction != HorizDirection::Rightward {
                sprite_idx += 2;
            }

            sprite_idx
        };

        // 2533..2549: compute screen_off and call plot_cat_and_bg
        // This is called if the cat is walking on the mouse.
        let back_desc = BlockDesc::new(8, 2);
        line.screen_off = self.last_draw_dest;

        // Sprite 0 is the mouse stopped, facing out; 1 and 2 run right, 3
        // and 4 left.
        plot_the_mouse(
            gc,
            line.screen_off,
            line.mouse_bg.with_desc(back_desc),
            CLOTHESLINES_MOUSE_SPRITES[sprite_idx],
            MouseInfo {
                line: line.idx,
                moving: sprite_idx != 0,
                facing_left: sprite_idx > 2,
            },
        );
    }
}

impl Collidable for Clothesline {
    // 2675..2682: SI=0x10, DI=0x10, CX=0x0C08 → right=16, left=16, up=8, down=12
    fn bounds(&self) -> Bounds {
        Bounds {
            left: 16,
            right: 16,
            up: 8,
            down: 12,
        }
    }

    fn x(&self) -> u32 {
        self.x
    }

    fn y(&self) -> u32 {
        self.y
    }
}

impl Clothesline {
    // CS:265E
    fn check_collision_with(&mut self, thrown_item: Option<&ThrownItem>) -> bool {
        // 265E..2666: if no thrown item (y == 0) → no collision
        let Some(thrown_item) = thrown_item else {
            return false;
        };

        if thrown_item.y() == 0 {
            return false;
        }

        // 2667..2671: pick current line (line_idx) and get its position.
        // DS:1F36+idx → clothes_lines.y -> MOUSE_Y[idx]
        // DS:1F30+2*idx → clothes_lines.x
        self.collision(thrown_item)
    }

    // CS:17Ad
    fn try_hook_cat(
        &mut self,
        gc: &mut CGAEmulator,
        cat: &mut Cat,
        sound_service: &mut SoundService,
    ) -> HookCatResult {
        // 2567–2586: collision test
        //  right = SI = 0x10
        //  left  = DI = 0x18
        //  up    = CL = 0x08
        //  down  = CH = 0x0E
        if !self.collision_with_bounds(
            cat,
            Bounds {
                right: 16,
                left: 24,
                up: 8,
                down: 14,
            },
        ) {
            // 258B → 265D: no collision → CF clear
            return HookCatResult::None;
        }

        // 258E–25A5: gating
        // If hook_active != 0 (1F50) or y_phase < 0x26,
        // they **don’t** hook/release, but still return CF=1 so
        // `tick_world_clotheslines` bails out early.
        if self.hook_active || cat.y_phase() < CLOTHESLINE.hook_y_phase_min {
            // 2592..259E and LAB_260C: STC + RET
            return HookCatResult::Blocked;
        }

        // CS:25A0–260B
        if cat.dangling != DanglingState::Normal {
            // 25A7: clear dangling
            cat.dangling = DanglingState::Normal;

            // 25AC–25B6:
            cat.set_control_state(0x11);
            cat.vert_dir = VertDirection::Downward;
            cat.horiz_dir = HorizDirection::Still;

            // 25BB–25CF: choose blit address around last_draw_di
            let dest = if self.x >= CLOTHESLINE.dest_x_threshold {
                self.screen_off - 4
            } else {
                self.screen_off
            };

            // 25D3–2609:
            blit_masked_blend(gc, dest, global_back_buffer(BLURRY_CAT_DESC), BLURRY_CAT);

            for _ in 0..8 {
                // CS:25EC..2603 wait loop (8 ticks).
                // CS:5A90 — schedule random beeps while waiting.
                sound_service.schedule_random_beep();
                std::thread::sleep(*TICK_LENGTH);
            }
            // CS:2606
            sound_service.stop_player();

            let back = global_back_buffer(BLURRY_CAT_DESC);
            bitblt_blocks(gc, dest, &back);

            return HookCatResult::Blocked; // CF set
        }

        // 260E–265C
        // 2616: mark this line as “hook active”
        self.hook_active = true;

        // 261B: dir = +1 (to the right)
        self.direction = HorizDirection::Rightward;
        self.prev_direction = HorizDirection::Rightward;

        // 2620–2622: per-line timing tick
        self.last_tick = ClockTick::now();

        // 2626–2645:
        cat.restore_background(gc);
        blit_masked_blend(
            gc,
            self.screen_off,
            global_back_buffer(BlockDesc::new(8, 2)),
            CLOTHESLINES_SCORE_SPRITES[self.idx],
        );
        gc.framebuffer_ref().badge_shown(self.idx, self.screen_off);
        cat.save_background(gc);

        // The original code called the add_score method (CS:2706) here, but the score
        // is owned by AlleyCat so we set it as pending and update it upon return
        HookCatResult::Scored
    }

    /// CS:254D – restore_mouse_bg
    #[inline]
    fn restore_bg(&self, gc: &mut CGAEmulator) {
        bitblt_blocks(gc, self.screen_off, &self.mouse_bg);
        gc.framebuffer_ref().mouse_erased(self.idx);
    }
}

// ex: ts=4 sw=4 expandtab:
