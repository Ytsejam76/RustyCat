#![allow(unused)]
use chrono::Duration;
use log::debug;
use serde::de::Expected;

use crate::collidable::{Bounds, Collidable};

use crate::blitting::{
    allocate_slot, blit_cat_slot, global_back_buffer, plot_the_cat, restore_background_slot,
    save_background_slot,
};
use crate::cga::cga_emu::CGAEmulator;
use crate::random::random_masked;
use crate::room::RoomId;
use crate::scene::{CatInfo, CatPose};
use crate::screen_elements::{CAT_STANDING_SPRITES_A, CAT_STANDING_SPRITES_B};
use crate::types::{BlockDesc, HorizDirection, MemoryReference, VertDirection};

pub(crate) const CAT_Y_THRES: u32 = 0x60;
pub(crate) const BACK_BUFFER_BLOCKS: usize = 0xb;
pub(crate) const BACK_BUFFER_BSIZE: usize = 3;
/// From this speed (pixels per step) the cat runs, in the modern look.
pub const MODERN_RUN_SPEED: u32 = 5;
/// Steps the speed must ask for the other gait before the modern look changes
/// (about two seconds of moving at running speed before the cat gallops).
const MODERN_GAIT_HOLD: u32 = 70;

pub(crate) const CAT_BACK_BUFFER_DESC: BlockDesc = BlockDesc::new(14, 3);
pub(crate) const CLOTHES_LINE_BLOCK_SRC_OFFSETS: [usize; 3] = [0x3BE, 0x641, 0xDBE]; // DS:0x0517 (u16[])
pub(crate) const CLOTHES_LINE_OVERLAY_DEST_OFFSETS: [usize; 3] = [0x140, 0x68F, 0xB40]; // DS:0x051D (u16[])

const WALK_PHASE_OFFSET: u32 = 6; // left bank adds +6

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub(crate) enum DanglingState {
    #[default]
    Normal = 0,
    Flying = 1,
    Dangling = 2,
}

impl From<DanglingState> for i32 {
    fn from(val: DanglingState) -> Self {
        val as i32
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Cat {
    pub x: u32,                      // DS:0579, u16, position in pixels,
    pub y: u32,                      // DS:057B  u8, position in pixels,
    pub horiz_dir: HorizDirection,   // DS:056E  u8, -1, left, 0 still, 1 right
    pub d_horiz_dir: HorizDirection, // DS:056F  u8, -1, left, 0 still, 1 right
    pub vert_dir: VertDirection,     // DS:0570  u8, -1, up, 0 still, 1 down
    pub d_vert_dir: VertDirection,   // DS:0571  u8, -1, up, 0 still, 1 down
    pub cur_offset: usize,           // DS:055F  u16,
    pub next_offset: usize,          // DS:0563  u16,
    control_state: u32,              // DS:055B  u8, small countdown / run-state
    pub dangling: DanglingState,     // DS:055C  u8, it seems to be used only in the main screen
    y_phase: u32,                    // DS:057C u8, cat Y-phase (aka animation_phase)

    pub sprite: MemoryReference, // addr: DS:055D  u16, idx: DS:0565  u16,

    pub yphase_sprite: MemoryReference, // DS:0567  u16, idx: DS:0569  u16,

    walk_phase: u32,               // DS:056B  u8,
    standing_phase: u32,           // DS:056D  u8,
    pub alt_pose_accum: usize,     // DS:0585  u16,
    pub pose_phase_counter: usize, // DS:0587  u16, Increments each frame for pose selection (used around 0x0b00). |
    pub bin_index: usize,          //          u8,
    pub sprite_frame: usize,       //          u8,
    pub cat_visible: bool,         //          bool,
    pub next_sprite: usize,        //          u8,

    pub vert_accum: u8, // DS:576   u8,
    pub vert_step: u8,  // DS:577   u8,

    speed: u32, // DS:0572  u16, step size in pixels, usually 1
    /// The modern look's gait: running or walking, and for how many steps the
    /// speed has asked for the other one.
    modern_running: bool,
    gait_steps: u32,

    pub back_buffer_desc: BlockDesc, // DS:0561, u16, background buffer count length
    pub back_buffer: MemoryReference,
}

impl Default for Cat {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            horiz_dir: HorizDirection::Still,
            d_horiz_dir: HorizDirection::Still,
            vert_dir: VertDirection::Still,
            d_vert_dir: VertDirection::Still,
            speed: 1, // Default step size
            modern_running: false,
            gait_steps: 0,
            cur_offset: 0,
            next_offset: 0,
            dangling: DanglingState::Normal,
            y_phase: 0,

            sprite: MemoryReference::default(), // XXX: this needs proper initialization

            yphase_sprite: MemoryReference::default(), // DS:0567  u16, idx: DS:0569  u16,

            walk_phase: 0,         // DS:056B  u8,
            standing_phase: 0,     // DS:056D  u8,
            pose_phase_counter: 0, // XXX: this needs proper initialization
            alt_pose_accum: 0,     // DS:0585  u16,
            bin_index: 0,
            sprite_frame: 0,
            cat_visible: true,
            next_sprite: 0,
            control_state: 0,

            vert_step: 0,
            vert_accum: 0,

            back_buffer_desc: CAT_BACK_BUFFER_DESC, // DS:0561, u16, background buffer count length
            back_buffer: allocate_slot(CAT_BACK_BUFFER_DESC),
        }
    }
}

impl Cat {
    /// CS:1723:1069 — idle/lookaround step around the cat (with throttle).
    pub fn idle_lookaround_step(&mut self, gc: &mut CGAEmulator, no_bg_avail: &mut bool) {
        let idx: usize = random_masked(0x07).into(); // even indices 0..7
        let sprite = CAT_STANDING_SPRITES_A[idx];

        // DS:0562
        self.back_buffer_desc = BlockDesc::new(12, 2);

        let cur_offset = self.cur_offset;
        let info = CatInfo {
            pose: CatPose::Stand,
            ..self.modern_info()
        };
        plot_the_cat(
            gc,
            cur_offset,
            self.back_buffer.with_desc(sprite.desc()),
            sprite,
            info,
        );

        let idx: usize = random_masked(0x03).into(); // even indices 0..3
        let sprite = CAT_STANDING_SPRITES_B[idx];

        // Place at cur_offset + 0xF0; use back_buffer + 12 words (BP=0x0612)
        plot_the_cat(
            gc,
            cur_offset + 0xF0,
            self.back_buffer.with_desc(sprite.desc()).with_offset(12),
            sprite,
            info,
        );

        *no_bg_avail = false; // DS:0583 ← 0
    }

    /// Update a small cat sprite strip used during a short transitional animation.
    /// Mirrors 1723:0F87..0FC8.
    ///
    /// - `phase`: 0..=3 selects one of four mini-frames (frame = 3 - phase)
    /// - `horiz_dir`: current horizontal direction; `LeftOrUp` matches the 0xFF branch
    pub fn update_cat_sprite(
        &mut self,
        _gc: &mut CGAEmulator,
        phase: u8,
        horiz_dir: HorizDirection,
    ) {
        let clip = 3 - phase; // 0..3
        self.sprite
            .set_desc(BlockDesc::new(11, clip).with_stride(3));

        if horiz_dir == HorizDirection::Leftward {
            // Left branch (AH==0xFF in asm):
            self.x = ((phase as u32) << 3) + 0x128;
        } else {
            self.sprite.add(u16::from(phase) << 1);
            self.x = 0;
        }

        debug!("update_cat_sprite: Stride: {clip}");
        // Blit a 3-word wide strip from the current frame to a fixed destination offset (0x000E),
        // then restore the frame pointer to 0x000E (as the original does).
        let strip_desc = BlockDesc::new(11, clip).with_stride(3);
        blit_cat_slot(
            global_back_buffer(strip_desc),
            self.sprite.into(),
            strip_desc,
        );
        // Reset frame pointer to canonical base used elsewhere
        self.set_sprite(global_back_buffer(self.sprite.desc()));
    }

    pub fn set_sprite_from_mem(&mut self, addr: usize, desc: usize) {
        self.sprite = MemoryReference::from_mem(addr, desc);
    }

    #[inline]
    pub fn set_sprite(&mut self, sprite: MemoryReference) {
        self.sprite = sprite;
    }

    #[inline]
    pub fn sprite(&self) -> MemoryReference {
        self.sprite
    }

    #[inline]
    pub fn sprite_mut(&mut self) -> &mut MemoryReference {
        &mut self.sprite
    }

    #[inline]
    pub fn set_speed(&mut self, speed: u32) {
        self.speed = speed;
    }

    #[inline]
    pub fn reset_state(&mut self) {
        self.dangling = DanglingState::Normal;
    }

    #[inline]
    pub fn y_phase(&self) -> u32 {
        self.y_phase
    }

    #[inline]
    pub fn set_y_phase(&mut self, phase: u32) {
        self.y_phase = phase & 0xFF; // the masking is just to ensure the original behavior 
        // where this was u8 is maintained
    }

    #[inline]
    pub fn control_state(&self) -> u32 {
        self.control_state
    }

    #[inline]
    pub fn set_control_state(&mut self, state: u32) {
        self.control_state = state;
    }

    #[inline]
    pub fn control_state_dec(&mut self) -> u32 {
        self.control_state = self.control_state.saturating_sub(1);
        self.control_state
    }

    #[inline]
    pub fn speed(&self) -> u32 {
        self.speed
    }

    // left bank adds +6
    #[inline]
    pub fn walk_phase(&self) -> u32 {
        if self.horiz_dir == HorizDirection::Leftward {
            self.walk_phase + WALK_PHASE_OFFSET
        } else {
            self.walk_phase
        }
    }

    #[inline]
    pub fn increment_walk_phase(&mut self) -> u32 {
        self.walk_phase = (self.walk_phase + 1) % 5;

        self.walk_phase
    }

    #[inline]
    pub fn set_walk_phase(&mut self, phase: u32) {
        self.walk_phase = phase;
    }

    #[inline]
    pub fn standing_phase(&self) -> u32 {
        self.standing_phase
    }

    #[inline]
    pub fn increment_standing_phase(&mut self) -> u32 {
        self.standing_phase = (self.standing_phase + 1) % 8;

        self.standing_phase
    }

    /// The cat's pose and place, for the modern look.
    pub fn modern_info(&self) -> CatInfo {
        let pose = if self.dangling == DanglingState::Dangling {
            CatPose::Hang
        } else {
            match self.vert_dir {
                VertDirection::Upward => CatPose::Jump,
                VertDirection::Downward => CatPose::Fall,
                VertDirection::Still if self.horiz_dir != HorizDirection::Still => CatPose::Walk,
                VertDirection::Still => CatPose::Stand,
            }
        };
        CatInfo {
            pose,
            facing_left: match self.horiz_dir {
                HorizDirection::Still => None,
                dir => Some(dir == HorizDirection::Leftward),
            },
            x: self.x,
            y: self.y,
            speed: self.speed,
            running: self.modern_running,
        }
    }

    /// The modern look's gait after a step on the ground: it changes only
    /// once the speed has asked for the other gait for `MODERN_GAIT_HOLD`
    /// steps in a row (the title screen sets 4 every step and the speed-up
    /// bumps it to 5 now and then). A stopped cat walks.
    pub fn update_modern_gait(&mut self) {
        let wants = self.speed >= MODERN_RUN_SPEED;
        if self.horiz_dir == HorizDirection::Still {
            self.modern_running = false;
            self.gait_steps = 0;
        } else if wants == self.modern_running {
            self.gait_steps = 0;
        } else {
            self.gait_steps += 1;
            if self.gait_steps >= MODERN_GAIT_HOLD {
                self.modern_running = wants;
                self.gait_steps = 0;
            }
        }
    }

    pub fn modern_running(&self) -> bool {
        self.modern_running
    }

    pub fn moving(&self) -> bool {
        self.horiz_dir != HorizDirection::Still || self.vert_dir != VertDirection::Still
    }

    pub fn update_position(&mut self, room: RoomId) {
        debug!("update_position for room: {room:?}");
        if self.horiz_dir != HorizDirection::Still {
            let (min_x, max_x) = if room == RoomId::CupidLoveRoom {
                (36, 271) // Cupid's Love Room has a smaller x range
            } else {
                (8, 291)
            };

            self.x = if self.horiz_dir == HorizDirection::Rightward {
                (self.x + self.speed).min(max_x - 1)
            } else {
                self.x.saturating_sub(self.speed).max(min_x)
            };
        }
    }

    // CS:1124
    pub fn save_background(&self, gc: &mut CGAEmulator) {
        debug!("Saving cat background at offset {:04X}", self.cur_offset);

        save_background_slot(
            gc,
            &self.back_buffer,
            self.back_buffer_desc,
            self.cur_offset,
        );
    }

    // CS:11E3
    pub fn restore_background(&self, gc: &mut CGAEmulator) {
        debug!("Restoring cat background at offset {:04X}", self.cur_offset);
        restore_background_slot(
            gc,
            &self.back_buffer,
            self.back_buffer_desc,
            self.cur_offset,
        );
        gc.framebuffer_ref().cat_erased();
    }
}

impl Collidable for Cat {
    fn x(&self) -> u32 {
        self.x
    }

    fn y(&self) -> u32 {
        self.y
    }

    fn bounds(&self) -> Bounds {
        unreachable!();
    }
}
