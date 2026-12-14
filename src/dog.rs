//! The dog that runs along the bottom of the alley and of the rooms, and
//! carries the cat away when it catches it (CS:1E40..21DF).
//!
//! The dog appears at random while the cat is on the ground, slides in from
//! the edge on the cat's side, walks back and forth turning toward the cat,
//! and slides out again when the cat climbs away. If the cat gets close, the
//! dog grabs it and runs off the screen with it.

use crate::blitting::{
    allocate_slot, bitblt_blocks, blit_cat_slot, blit_masked_blend_noted, compute_offset,
    memcpy_from_vmem, restore_background_slot, save_background_slot,
};
use crate::cga::cga_emu::CGAEmulator;
use crate::clock_tick::ClockTick;
use crate::game_data::WordTable;

use crate::sound_effects::DogIntroSoundParams;
use crate::types::{BlockDesc, HorizDirection, MemoryReference};

/// DS:15C8 — dog frames: walking left (0, 1), walking right (2, 3) and
/// running off with the cat (4..7).
const DOG_FRAMES: WordTable = WordTable(0x15C8);
/// DS:1CC4 = 0x0F04: the dog is 15 lines of 4 words.
pub(crate) const DOG_DESC: BlockDesc = BlockDesc::new(0x0F, 4);

/// DS:1CD1 — per difficulty, chance (out of 256) the dog shows up on a step.
pub(crate) const DOG_APPEAR_CHANCE: usize = 0x1CD1;
/// DS:1CD9 — per difficulty, chance (out of 256) the dog turns toward the cat.
pub(crate) const DOG_TURN_CHANCE: usize = 0x1CD9;

/// Y of the dog's row at the bottom of the screen (CS:1E5A).
pub(crate) const DOG_FLOOR_Y: u32 = 0xB1;
/// Rightmost dog X (CS:1FE5).
pub(crate) const DOG_MAX_X: u32 = 0x11E;
/// Pixels per dog step.
pub(crate) const DOG_STEP: u32 = 8;
/// Frames of the slide in and out at the screen edge.
pub(crate) const DOG_SLIDE_FRAMES: u8 = 4;

#[derive(Debug, Clone)]
pub struct DogState {
    /// DS:1CB8 — set (to the side it runs to) once the dog has caught the cat.
    pub flag_dir: HorizDirection,
    /// DS:1CB9 — steps the dog zig-zags with the cat before running off.
    pub random_window_ticks: u32,
    /// DS:1CBB/1CC4 — the frame to draw.
    sprite: MemoryReference,
    /// DS:1CBD — VRAM offset the dog was drawn at.
    pub active_rect_offset: usize,
    /// DS:1CBF — the dog is fully on screen.
    pub on_screen: bool,
    /// The modern look's: set while its music announces a dog that has yet
    /// to slide in, to when it began.
    pub heralded: Option<ClockTick>,
    /// DS:1CC0 — frames left of the slide in.
    pub enter_countdown: u8,
    /// DS:1CC1 — frames left of the slide out.
    pub exit_countdown: u8,
    /// DS:1CC2 — size of the saved background.
    back_buffer_desc: BlockDesc,
    /// DS:1CC6 — X position.
    pub x: u32,
    /// DS:1CC8 — Y position.
    pub y: u32,
    /// DS:1CC9 — tick of the last step.
    pub last_vtick: ClockTick,
    /// DS:1CCD — VRAM offset of the new position.
    overlay_screen_offset: usize,
    /// DS:1CCF — animation counter.
    frame_counter: u8,
    /// DS:1CD0 — the way the dog faces.
    pub facing: HorizDirection,
    /// DS:1CE1 — step counter; the dog alternates 1- and 2-tick steps.
    pub step_counter: u16,
    /// DS:1C40 — background under the dog.
    back_buffer: MemoryReference,
    /// DS:000E — a frame cut down at the screen edge (CS:2059).
    clip_buffer: MemoryReference,
    /// Pixels of the dog cut off at the left edge while it slides there (its
    /// true left edge is that far left of `x`), for the modern look.
    hidden_left: u32,
    pub sound_params: DogIntroSoundParams,
}

impl Default for DogState {
    fn default() -> Self {
        Self {
            flag_dir: HorizDirection::Still,
            random_window_ticks: 0,
            sprite: MemoryReference::from_addr(DOG_FRAMES.get(0), DOG_DESC),
            active_rect_offset: 0,
            on_screen: false,
            heralded: None,
            enter_countdown: 0,
            exit_countdown: 0,
            back_buffer_desc: BlockDesc::new(0, 0),
            x: 0,
            y: DOG_FLOOR_Y,
            last_vtick: ClockTick::default(),
            overlay_screen_offset: 0,
            frame_counter: 0,
            facing: HorizDirection::Still,
            step_counter: 0,
            back_buffer: allocate_slot(DOG_DESC),
            clip_buffer: allocate_slot(DOG_DESC),
            hidden_left: 0,
            sound_params: DogIntroSoundParams::default(),
        }
    }
}

impl DogState {
    /// CS:1E40 — take the dog off duty.
    pub fn reset(&mut self) {
        self.on_screen = false;
        self.step_counter = 0;
        self.heralded = None;
        self.enter_countdown = 0;
        self.exit_countdown = 0;
        self.flag_dir = HorizDirection::Still;
        self.y = DOG_FLOOR_Y;
        self.sound_params.init(); // CS:5450
    }

    /// The dog is around: on screen or sliding in or out (DS:1CBF|1CC0|1CC1).
    pub fn present(&self) -> bool {
        self.on_screen || self.enter_countdown != 0 || self.exit_countdown != 0
    }

    /// The dog has caught the cat and is running off with it.
    pub fn carrying(&self) -> bool {
        self.flag_dir != HorizDirection::Still
    }

    /// CS:2022 — pick the next frame.
    pub fn next_frame(&mut self) {
        let index = if self.carrying() {
            self.frame_counter = self.frame_counter.wrapping_add(1);
            ((self.frame_counter & 6) | 8) / 2
        } else {
            self.frame_counter = self.frame_counter.wrapping_add(2);
            let mut bl = self.frame_counter & 2;
            if self.facing == HorizDirection::Rightward {
                bl |= 4;
            }
            bl / 2
        };
        self.sprite = MemoryReference::from_addr(DOG_FRAMES.get(usize::from(index)), DOG_DESC);
    }

    /// CS:2059 — cut `hidden` words off the frame, for the slide at the
    /// screen edge. At the left edge the dog shows its right part, at the
    /// right edge its left part.
    pub fn clip(&mut self, hidden: u8, right_edge: bool) {
        let visible = 4 - hidden;
        let desc = BlockDesc::new(0x0F, visible);
        let mut src = self.sprite.addr();
        if right_edge {
            self.x = u32::from(hidden) * 8 + 0x120;
            self.hidden_left = 0;
        } else {
            src += usize::from(hidden) * 2;
            self.x = 0;
            self.hidden_left = u32::from(hidden) * 8;
        }
        // CS:2D70: copy the visible columns out of the 4-word-wide frame.
        blit_cat_slot(self.clip_buffer, src, desc.with_stride(4));
        self.sprite = self.clip_buffer.with_desc(desc);
    }

    /// Show the whole current frame (DS:1CC4 = 0x0F04).
    pub fn unclip(&mut self) {
        self.sprite.set_desc(DOG_DESC);
        self.hidden_left = 0;
    }

    /// Use the first walking frame, unclipped.
    pub fn first_frame(&mut self) {
        self.sprite = MemoryReference::from_addr(DOG_FRAMES.get(0), DOG_DESC);
    }

    /// DS:1CCD — compute where the dog goes next.
    pub fn place(&mut self) -> usize {
        self.overlay_screen_offset = compute_offset(self.x, self.y);
        self.overlay_screen_offset
    }

    pub fn new_offset(&self) -> usize {
        self.overlay_screen_offset
    }

    /// CS:209B — draw the dog at DS:1CBD, saving what is under it. While it
    /// carries the cat the frame is copied as is; otherwise it is masked.
    pub fn draw(&mut self, gc: &mut CGAEmulator) {
        let desc = self.sprite.desc();
        self.back_buffer_desc = desc;
        let back = self.back_buffer.with_desc(desc);
        if !self.carrying() {
            // CS:2CCC: masked by the frame's own pixels.
            let dog = crate::scene::WalkingDog {
                x: self.x as i32 - self.hidden_left as i32,
                y: self.y,
                facing_left: self.facing == HorizDirection::Leftward,
                brawl: false,
            };
            blit_masked_blend_noted(
                gc,
                self.active_rect_offset,
                back,
                self.sprite,
                crate::blitting::Blended::Dog(dog),
            );
            gc.set_needs_redraw();
        } else {
            save_background_slot(gc, &back, desc, self.active_rect_offset);
            // For the modern look, which draws its own brawl: the picture
            // covers all it is drawn on.
            let words = desc.width() * desc.height();
            let mut saved = vec![0u16; words];
            let at = self.active_rect_offset;
            memcpy_from_vmem(gc, &mut saved, at, desc.height() as u32, desc.width());
            bitblt_blocks(gc, at, &self.sprite);
            let mut written = vec![0u16; words];
            memcpy_from_vmem(gc, &mut written, at, desc.height() as u32, desc.width());
            let patch = crate::scene::CatPatch {
                offset: at,
                width_words: desc.width(),
                rows: desc.height(),
                saved,
                mask: vec![0; words],
                written,
            };
            let brawl = crate::scene::WalkingDog {
                x: self.x as i32 - self.hidden_left as i32,
                y: self.y,
                facing_left: self.flag_dir == HorizDirection::Leftward,
                brawl: true,
            };
            gc.framebuffer_ref().dog_drawn(patch, brawl);
        }
    }

    /// CS:20E1 — put back what was under the dog.
    pub fn restore(&self, gc: &mut CGAEmulator) {
        gc.framebuffer_ref().dog_gone();
        if self.back_buffer_desc.height() == 0 || self.back_buffer_desc.width() == 0 {
            return;
        }
        restore_background_slot(
            gc,
            &self.back_buffer,
            self.back_buffer_desc,
            self.active_rect_offset,
        );
    }
}
