//! Scene 6: the sleeping dogs. Twelve bowls of food stand on the room's
//! three steps; holding Alt next to one on its step, the cat eats from it,
//! and emptying all twelve wins the room. Dogs sleep near the bowls: one
//! stirs when the cat lingers close to it on its step, showing how near it
//! is to waking, and on the second stir it wakes up and grabs the cat.
//!
//! This module holds the room's state and drawing; the gameplay that moves
//! the cat lives in `alley_cat::kennel`.

use crate::blitting::{
    allocate_slot, bitblt_blocks, bitblt_indirect, compute_offset, memcpy_to_vmem,
    plot_the_eating_cat,
};
use crate::cga::cga_emu::CGAEmulator;
use crate::game_data::{ByteTable, WordTable};
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::rooms::room_draw::{draw_room_shell, plot_sprites_a, plot_sprites_b};
use crate::scene::Eating;
use crate::types::{BlockDesc, MemoryReference};

pub(crate) const SPOTS: usize = 12;

/// DS:43E1 / DS:43F9 — where each dog may sleep; DS:4411 its VRAM offset;
/// DS:4429 its picture (DS:429C faces right, its marks drawn over its head
/// on the right; DS:431E faces left).
pub(crate) const DOG_X: WordTable = WordTable(0x43E1);
pub(crate) const DOG_Y: WordTable = WordTable(0x43F9);
const DOG_OFFSET: WordTable = WordTable(0x4411);
const DOG_SPRITE: WordTable = WordTable(0x4429);
const DOG_FACING_RIGHT: u16 = 0x429C;
const DOG_DESC: BlockDesc = BlockDesc::new(0x0D, 5);
/// DS:4471 — per difficulty, how many dogs sleep in the room.
const DOGS_PER_LEVEL: ByteTable = ByteTable(0x4471);
/// DS:4100 — the "z"s over a dog, by how close it is to waking.
const STIR_MARKS: u16 = 0x4100;

/// DS:4481 / DS:4499 — the bowls; DS:44A5 — the cat eating from one (it
/// faces the bowl), DS:41FC — a bowl by how much food is left.
pub(crate) const BOWL_X: WordTable = WordTable(0x4481);
pub(crate) const BOWL_Y: ByteTable = ByteTable(0x4499);
pub(crate) const EATING: WordTable = WordTable(0x44A5);
pub(crate) const EATING_LEFT: u16 = 0x410C;
const EATING_DESC: BlockDesc = BlockDesc::new(0x0A, 3);
const BOWL_SPRITES: u16 = 0x41FC;
const BOWL_DESC: BlockDesc = BlockDesc::new(8, 2);
/// DS:4479 — per difficulty, the food in each bowl.
const FOOD_PER_LEVEL: ByteTable = ByteTable(0x4479);
/// DS:44DC — per difficulty, ticks between the dogs' checks on the cat;
/// DS:44EC — how close the cat may get.
pub(crate) const STIR_TICKS: WordTable = WordTable(0x44DC);
pub(crate) const STIR_RANGE: WordTable = WordTable(0x44EC);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SleepingDogs;

impl Room for SleepingDogs {
    fn room(&self) -> RoomId {
        RoomId::SleepingDogsRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}

    /// CS:27F9 — the scene 6 branch of CS:2790 (the dogs and the bowls are
    /// drawn by `Kennel::draw`).
    fn draw(&mut self, gc: &mut CGAEmulator) {
        draw_room_shell(gc, 0);
        bitblt_indirect(gc, 0x064A, 0x2570);
        plot_sprites_a(gc, 0x0DD2);
        plot_sprites_b(gc, 0x0DF6);
        bitblt_blocks(
            gc,
            0x067E,
            &MemoryReference::from_addr(0x1FA0, BlockDesc::new(0x10, 2)),
        );
        bitblt_indirect(gc, 0x0B84, 0x2344);
    }

    fn swat_anchor(&self) -> (u32, u32) {
        (0x48, 0x38)
    }
}

/// State of the sleeping dogs room while the cat is in it.
#[derive(Clone, Debug)]
pub(crate) struct Kennel {
    pub dog: [bool; SPOTS],       // DS:4441
    pub stir: [u8; SPOTS],        // DS:4459
    pub stir_tick: u16,           // DS:44D7
    pub food: [u8; SPOTS],        // DS:44C4
    pub bowls_left: u8,           // DS:44D6
    pub tick: u16,                // DS:44D3
    pub walk_to: i8,              // DS:44BE
    pub chew: u8,                 // DS:44D0
    pub eating_sprite: u16,       // DS:44D1
    pub eating_offset: usize,     // DS:43DC
    eating_drawn: usize,          // DS:43DE
    pub eating_hidden: bool,      // DS:43E0
    eating_back: MemoryReference, // DS:43A0
}

impl Default for Kennel {
    fn default() -> Self {
        Self {
            dog: [false; SPOTS],
            stir: [0; SPOTS],
            stir_tick: 0,
            food: [0; SPOTS],
            bowls_left: 0,
            tick: 0,
            walk_to: 0,
            chew: 0,
            eating_sprite: 0,
            eating_offset: 0,
            eating_drawn: 0,
            eating_hidden: true,
            eating_back: allocate_slot(EATING_DESC),
        }
    }
}

impl Kennel {
    /// CS:4B47 — the level's dogs at random spots, and the bowls full.
    pub fn draw(&mut self, gc: &mut CGAEmulator, level: usize, mut random: impl FnMut() -> u16) {
        self.dog = [false; SPOTS];
        for _ in 0..DOGS_PER_LEVEL.get(level) {
            let spot = loop {
                let s = usize::from((random() & 0x1E) / 2);
                if s < SPOTS && !self.dog[s] {
                    break s;
                }
            };
            self.stir[spot] = 0;
            self.dog[spot] = true;
            bitblt_blocks(
                gc,
                usize::from(DOG_OFFSET.get(spot)),
                &MemoryReference::from_addr(DOG_SPRITE.get(spot), DOG_DESC),
            );
            self.note_dog(gc, spot);
        }
        for i in (0..SPOTS).rev() {
            self.food[i] = FOOD_PER_LEVEL.get(level);
            self.draw_bowl(gc, i);
        }
        self.chew = 0;
        self.eating_hidden = true;
        self.bowls_left = SPOTS as u8;
        self.walk_to = 0;
    }

    /// CS:4BC8 — a bowl with the food left in it.
    pub fn draw_bowl(&self, gc: &mut CGAEmulator, i: usize) {
        let sprite = BOWL_SPRITES + u16::from(self.food[i]) * 0x20;
        bitblt_blocks(
            gc,
            compute_offset(u32::from(BOWL_X.get(i)), u32::from(BOWL_Y.get(i))),
            &MemoryReference::from_addr(sprite, BOWL_DESC),
        );
        gc.framebuffer_ref().bowl_drawn(
            i,
            (
                compute_offset(u32::from(BOWL_X.get(i)), u32::from(BOWL_Y.get(i))),
                BOWL_DESC.width() * 2,
                BOWL_DESC.height(),
            ),
            self.food[i],
        );
    }

    /// CS:4916 — the marks over dog `i` showing how close it is to waking.
    pub fn draw_stir(&self, gc: &mut CGAEmulator, i: usize) {
        let mut src = STIR_MARKS + u16::from(self.stir[i]) * 2;
        let mut dest = usize::from(DOG_OFFSET.get(i)) + 0xA7;
        if DOG_SPRITE.get(i) != DOG_FACING_RIGHT {
            dest -= 6;
            src += 6;
        }
        bitblt_blocks(
            gc,
            dest,
            &MemoryReference::from_addr(src, BlockDesc::new(1, 1)),
        );
        self.note_dog(gc, i);
    }

    /// Note dog `i` as it is on the screen now, for the modern look.
    fn note_dog(&self, gc: &CGAEmulator, i: usize) {
        gc.framebuffer_ref().sleeping_dog_drawn(
            i,
            (
                usize::from(DOG_OFFSET.get(i)),
                DOG_DESC.width() * 2,
                DOG_DESC.height(),
            ),
            DOG_SPRITE.get(i) != DOG_FACING_RIGHT,
            self.stir[i],
        );
    }

    /// CS:48A1 — the dog wakes up: it leaves its spot.
    pub fn erase_dog(&self, gc: &mut CGAEmulator, i: usize) {
        let wall = [0xAAAAu16; 0x41];
        memcpy_to_vmem(gc, usize::from(DOG_OFFSET.get(i)), &wall, 0x0D, 5);
        gc.framebuffer_ref().sleeping_dog_gone(i);
        gc.set_needs_redraw();
    }

    /// CS:4B03 — take the eating cat off the screen.
    pub fn erase_eating(&self, gc: &mut CGAEmulator) {
        if self.eating_hidden {
            return;
        }
        bitblt_blocks(
            gc,
            self.eating_drawn,
            &self.eating_back.with_desc(EATING_DESC),
        );
        gc.framebuffer_ref().eating_erased();
    }

    /// CS:4B1D — draw the cat eating, chewing.
    pub fn draw_eating(&mut self, gc: &mut CGAEmulator) {
        self.eating_hidden = false;
        self.eating_drawn = self.eating_offset;
        let mut sprite = self.eating_sprite;
        if self.chew >= 0x80 {
            sprite += 0x3C;
        }
        plot_the_eating_cat(
            gc,
            self.eating_drawn,
            self.eating_back.with_desc(EATING_DESC),
            MemoryReference::from_addr(sprite, EATING_DESC),
            Eating {
                facing_left: self.eating_sprite == EATING_LEFT,
                chew: self.chew,
            },
        );
        gc.set_needs_redraw();
    }
}
