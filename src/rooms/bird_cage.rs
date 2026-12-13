//! Scene 5: the bird cage. The cage stands on the table; the cat pushes it
//! along until it falls off and breaks on the floor, letting the bird out.
//! The bird flits between perches, flees when the cat comes near and is
//! chased off by the broom; catching it wins the room.
//!
//! This module holds the room's state and drawing; the gameplay that moves
//! the cat lives in `alley_cat::aviary`.

use crate::blitting::{
    allocate_slot, bitblt_blocks, bitblt_indirect, blit_masked_blend, compute_offset,
    plot_cat_and_bg,
};
use crate::cga::cga_emu::CGAEmulator;
use crate::game_data::{ByteTable, WordTable};
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::rooms::room_draw::{draw_room_shell, plot_sprites_a, plot_sprites_b, plot_sprites_c};
use crate::types::{BlockDesc, MemoryReference};

/// DS:3FBE — the cage, 16 lines of 3 words; DS:3F36 — broken, 17 of 4.
const CAGE: u16 = 0x3FBE;
const CAGE_DESC: BlockDesc = BlockDesc::new(0x10, 3);
const BROKEN_CAGE: u16 = 0x3F36;
const BROKEN_DESC: BlockDesc = BlockDesc::new(0x11, 4);
/// The table the cage stands on, and the floor it breaks on.
pub(crate) const TABLE_LEFT: u32 = 0x78;
pub(crate) const TABLE_RIGHT: u32 = 0xA8;
pub(crate) const FLOOR_Y: u8 = 0xA4;

/// DS:40C0 — the bird's flapping frames (left-flying ones 0x1E on).
const BIRD_FRAMES: WordTable = WordTable(0x40C0);
const BIRD_DESC: BlockDesc = BlockDesc::new(5, 1);
/// DS:40DE / DS:40F4 — the bird's perches.
pub(crate) const PERCH_X: WordTable = WordTable(0x40DE);
pub(crate) const PERCH_Y: ByteTable = ByteTable(0x40F4);
pub(crate) const PERCHES: u16 = 0x0A;
/// DS:40CE — per difficulty, how close the cat gets before the bird flees.
pub(crate) const BIRD_SHYNESS: WordTable = WordTable(0x40CE);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BirdCage;

impl Room for BirdCage {
    fn room(&self) -> RoomId {
        RoomId::BirdCageRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}

    /// CS:2843 — the scene 5 branch of CS:2790.
    fn draw(&mut self, gc: &mut CGAEmulator) {
        draw_room_shell(gc, 0x0640);
        bitblt_indirect(gc, 0x0CB6, 0x2570);
        plot_sprites_a(gc, 0x140E);
        plot_sprites_b(gc, 0x1434);
        plot_sprites_b(gc, 0x143E);
        plot_sprites_c(gc, 0x16A0);
        bitblt_indirect(gc, 0x1184, 0x2344);
        bitblt_blocks(
            gc,
            0x0DD6,
            &MemoryReference::from_addr(0x1FE0, BlockDesc::new(0x10, 2)),
        );
    }

    fn swat_anchor(&self) -> (u32, u32) {
        (0xF8, 0x60)
    }
}

/// State of the bird cage room while the cat is in it.
#[derive(Clone, Debug)]
pub(crate) struct Aviary {
    pub cage_x: u32,              // DS:40A8
    pub cage_y: u8,               // DS:40AA
    cage_drawn: usize,            // DS:40A6
    pub cage_tick: u16,           // DS:40AD
    pub pushing: bool,            // DS:40AF
    pub push_dir: i8,             // DS:40B0
    pub falling: bool,            // DS:40B1
    cage_back: MemoryReference,   // DS:401E
    broken_back: MemoryReference, // DS:401E, the broken cage being bigger
    pub bird_x: u32,              // DS:40B2
    pub bird_y: u8,               // DS:40B4
    pub bird_tick: u16,           // DS:40B5
    pub dx: i8,                   // DS:40B7
    pub dy: i8,                   // DS:40B8
    bird_hidden: bool,            // DS:40B9
    bird_drawn: usize,            // DS:40BA
    bird_anim: u16,               // DS:40BE
    pub perch: u16,               // DS:40C8 — 0xFF when not heading for one
    pub calls: u8,                // DS:40FF
    bird_back: MemoryReference,   // DS:3F2C
}

impl Default for Aviary {
    fn default() -> Self {
        Self {
            cage_x: 0,
            cage_y: 0,
            cage_drawn: 0,
            cage_tick: 0,
            pushing: false,
            push_dir: 0,
            falling: false,
            cage_back: allocate_slot(CAGE_DESC),
            broken_back: allocate_slot(BROKEN_DESC),
            bird_x: 0,
            bird_y: 0,
            bird_tick: 0,
            dx: 0,
            dy: 0,
            bird_hidden: true,
            bird_drawn: 0,
            bird_anim: 0,
            perch: 0xFF,
            calls: 0,
            bird_back: allocate_slot(BIRD_DESC),
        }
    }
}

impl Aviary {
    /// CS:457A — the cage on the table, the bird inside.
    pub fn init(&mut self, gc: &mut CGAEmulator) {
        self.cage_x = 0x90;
        self.cage_y = 0x86;
        self.draw_cage(gc);
        self.pushing = false;
        self.falling = false;
        self.bird_hidden = true;
        self.dy = 0;
        self.perch = 0xFF;
    }

    /// CS:4759 — draw the cage, saving what is under it.
    pub fn draw_cage(&mut self, gc: &mut CGAEmulator) {
        self.cage_drawn = compute_offset(self.cage_x, u32::from(self.cage_y));
        plot_cat_and_bg(
            gc,
            self.cage_drawn,
            self.cage_back.with_desc(CAGE_DESC),
            MemoryReference::from_addr(CAGE, CAGE_DESC),
        );
        let cage = (self.cage_x, u32::from(self.cage_y), false);
        gc.framebuffer_ref().cage_drawn(cage, self.push_dir);
        gc.set_needs_redraw();
    }

    /// CS:4773 — take the cage off the screen.
    pub fn erase_cage(&self, gc: &mut CGAEmulator) {
        bitblt_blocks(gc, self.cage_drawn, &self.cage_back.with_desc(CAGE_DESC));
    }

    /// CS:4714 — the cage broken on the floor.
    pub fn draw_broken_cage(&mut self, gc: &mut CGAEmulator) {
        self.cage_drawn -= 1;
        plot_cat_and_bg(
            gc,
            self.cage_drawn,
            self.broken_back.with_desc(BROKEN_DESC),
            MemoryReference::from_addr(BROKEN_CAGE, BROKEN_DESC),
        );
        let cage = (self.cage_x, u32::from(self.cage_y), true);
        gc.framebuffer_ref().cage_drawn(cage, self.push_dir);
        gc.set_needs_redraw();
    }

    /// CS:449C — take the bird off the screen.
    pub fn erase_bird(&self, gc: &mut CGAEmulator) {
        if self.bird_hidden {
            return;
        }
        bitblt_blocks(gc, self.bird_drawn, &self.bird_back.with_desc(BIRD_DESC));
    }

    /// CS:44B5 — draw the bird at its place, flapping.
    pub fn draw_bird(&mut self, gc: &mut CGAEmulator) {
        self.bird_hidden = false;
        self.bird_anim = self.bird_anim.wrapping_add(2);
        let mut sprite = BIRD_FRAMES.get(usize::from((self.bird_anim & 6) / 2));
        if self.dx == -1 {
            sprite += 0x1E;
        }
        self.bird_drawn = compute_offset(self.bird_x, u32::from(self.bird_y));
        blit_masked_blend(
            gc,
            self.bird_drawn,
            self.bird_back.with_desc(BIRD_DESC),
            MemoryReference::from_addr(sprite, BIRD_DESC),
        );
        let bird = (self.bird_x, u32::from(self.bird_y), self.dx, self.dy);
        gc.framebuffer_ref().bird_drawn(bird);
        gc.set_needs_redraw();
    }

    /// CS:442E — fly a step, turning at the room's edges.
    pub fn fly(&mut self) {
        match self.dy {
            1 => {
                self.bird_y += 2;
                if self.bird_y >= 0xA8 {
                    self.bird_y = 0xA7;
                    self.dy = -1;
                }
            }
            -1 => {
                self.bird_y -= 2;
                if self.bird_y < 0x30 {
                    self.bird_y = 0x30;
                    self.dy = 1;
                }
            }
            _ => {}
        }
        match self.dx {
            1 => {
                self.bird_x += 4;
                if self.bird_x >= 0x136 {
                    self.bird_x = 0x135;
                    self.dx = -1;
                }
            }
            -1 => match self.bird_x.checked_sub(4) {
                Some(x) => self.bird_x = x,
                None => {
                    self.bird_x = 0;
                    self.dx = 1;
                }
            },
            _ => {}
        }
    }
}
