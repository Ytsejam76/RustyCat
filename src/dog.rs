#![allow(unused)]
use crate::blitting::{
    allocate_slot, bitblt_blocks, blit_masked_blend, memcpy_to_vmem_ref, save_background_slot,
};
use crate::cga::cga_emu::CGAEmulator;
use crate::clock_tick::ClockTick;
use crate::collidable::{Bounds, Collidable};
use crate::sound_effects::DogIntroSoundParams;
use crate::types::{BlockDesc, Direction, MemoryReference};

// Back buffer for dog overlay; matches 15 rows of 4 words.
const DOG_OVERLAY_BACKBUFFER_DESC: BlockDesc = BlockDesc::new(15, 4);

#[derive(Debug, Clone)]
pub struct DogState {
    pub flag_dir: Direction,            // DS:1CB8
    pub enter_countdown: u32,           // DS:1CC0
    pub overlay_countdown: u32,         // DS:1CC1
    pub overlay_sprite_desc: BlockDesc, // DS:1CC4 (packed CH:CL)
    pub overlay_screen_offset: usize,   // DS:1CCD
    pub incoming_dir: Direction,        // DS:1CD0
    pub active_rect_offset: usize,      // DS:1CBD
    pub back_buffer_desc: BlockDesc,    // DS:1CC2
    back_buffer: MemoryReference,       // DS:0x1C40 buffer
    overlay_desc: BlockDesc,
    pub sound_params: DogIntroSoundParams,
    pub random_window_ticks: u32, // DS:1CB9
    pub last_vtick: ClockTick,    // DS:1CC9
    pub step_counter: u16,        // DS:1CE1
}

impl Default for DogState {
    fn default() -> Self {
        Self {
            flag_dir: Direction::Still,
            enter_countdown: 0,
            overlay_countdown: 0,
            overlay_sprite_desc: BlockDesc::default(),
            overlay_screen_offset: 0,
            incoming_dir: Direction::Still,
            active_rect_offset: 0,
            back_buffer_desc: BlockDesc::default(),
            back_buffer: allocate_slot(DOG_OVERLAY_BACKBUFFER_DESC),
            overlay_desc: DOG_OVERLAY_BACKBUFFER_DESC,
            sound_params: DogIntroSoundParams::default(),
            random_window_ticks: 0,
            last_vtick: ClockTick::now(),
            step_counter: 0,
        }
    }
}

/// CS:1723:1E40 — dog intro / cutscene reset
pub fn intro_reset(startup_hold_flag: &mut bool, cutscene_anchor_y: &mut u32, dog: &mut DogState) {
    *startup_hold_flag = false; // DS:1CBF
    dog.step_counter = 0; // DS:1CE1
    dog.enter_countdown = 0; // DS:1CC0
    dog.overlay_countdown = 0; // DS:1CC1
    dog.flag_dir = Direction::Still; // DS:1CB8
    *cutscene_anchor_y = 177; // DS:1CC8
    dog.sound_params.init();
}

impl DogState {
    /// FUN_1723_209B — save-under or composite the dog overlay.
    pub fn overlay_commit(&mut self, gc: &mut CGAEmulator, cut_wait_tick: u16) {
        // 1CC2 ← 1CC4
        let rows = self.overlay_sprite_desc.height() as u8; // CH
        let words_per_row = self.overlay_sprite_desc.width() as u8; // CL
        self.back_buffer_desc = self.overlay_sprite_desc;

        if self.flag_dir == Direction::Still {
            // latch == 0 → call 2CCC: save-under + masked composite
            /*
            blit_mask_blend(
                gc,
                self.active_rect_offset, // DI (VRAM)
                cut_wait_tick as usize,  // SI (overlay source @ DS:1CBB)
                rows as u32,
                words_per_row as usize,
            );
            */
            return;
        }

        // latch != 0 → save BG then pure blit
        save_background_slot(
            gc,
            &self.back_buffer,
            self.overlay_sprite_desc,
            self.active_rect_offset,
        );

        bitblt_blocks(
            gc,
            self.active_rect_offset, // destination in VRAM (DI)
            &MemoryReference::from_addr(cut_wait_tick, self.overlay_sprite_desc),
        );
    }

    /// FUN_1723_20E1 — present staged overlay from RAM back to VRAM.
    pub fn overlay_present_from_stage(&self, gc: &mut CGAEmulator) {
        let desc = self.back_buffer_desc;
        let slot_ref = self.back_buffer.with_desc(desc);
        memcpy_to_vmem_ref(gc, self.active_rect_offset, slot_ref);
    }
}

impl Collidable for DogState {
    fn x(&self) -> u32 {
        0
    }

    fn y(&self) -> u32 {
        0
    }

    fn bounds(&self) -> Bounds {
        Bounds::default()
    }
}
