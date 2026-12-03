//! Scene 4: the Swiss cheese. Four mice pop in and out of the cheese's
//! sixteen holes, hiding when the cat comes near; catching all four wins the
//! room. The cat can sit at a hole and dive in with Alt, coming out of the
//! hole paired with it (the pairs change with the level).
//!
//! This module holds the room's state and drawing; the gameplay that moves
//! the cat lives in `alley_cat::swiss`.

use crate::blitting::{
    allocate_slot, bitblt_blocks, bitblt_indirect, compute_offset, global_back_buffer,
    plot_cat_and_bg, plot_the_hole_mouse,
};
use crate::cga::cga_emu::CGAEmulator;
use crate::game_data::{ByteTable, WordTable, ds};
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::rooms::room_draw::{draw_room_shell, plot_sprites_a, plot_table};
use crate::types::{BlockDesc, MemoryReference};

pub(crate) const HOLES: usize = 16;
pub(crate) const MICE: usize = 4;

/// DS:3C5A — VRAM offset of each hole, 4 bytes apart (the destinations of
/// the sprite list at DS:3C56).
const HOLE_OFFSET: usize = 0x3C5A;
/// DS:1050 / DS:1137 — the holes' ledges in the room's ledge tables.
pub(crate) const HOLE_Y: ByteTable = ByteTable(0x1050);
pub(crate) const HOLE_X: WordTable = WordTable(0x1137);
/// DS:3D06 — the hole's frames as the cat dives in and comes out; the top
/// three holes use the set 0x80 bytes on.
const DIVE_FRAMES: WordTable = WordTable(0x3D06);
const DIVE_DESC: BlockDesc = BlockDesc::new(0x10, 2);
/// DS:3CC3 — per level (& 3), the hole each hole leads to, a nibble each.
const HOLE_PAIRS: usize = 0x3CC3;

/// DS:3CAE — cheese pieces per row; DS:3AEA, 3AF8, 3B02 — the pieces.
const CHEESE_ROWS: ByteTable = ByteTable(0x3CAE);
const CHEESE_DESC: BlockDesc = BlockDesc::new(8, 1);

/// Mice are 12 lines of 2 words, AND-ed onto the cheese.
const MOUSE_DESC: BlockDesc = BlockDesc::new(0x0C, 2);
/// DS:3D80 / DS:3DB0 — a mouse coming out of / going into its hole;
/// DS:3DE0 — its two frames looking around.
const MOUSE_EMERGING: u16 = 0x3D80;
const MOUSE_HIDING: u16 = 0x3DB0;
const MOUSE_LOOKING: WordTable = WordTable(0x3DE0);
/// The rows from the top of the mouse's sprite to just below its feet, in
/// the lower of its looking pictures.
const MOUSE_LOOKING_FEET: u32 = 12;
/// DS:3D20 — a caught mouse, shown at the top.
pub(crate) const CAUGHT_MOUSE: u16 = 0x3D20;
pub(crate) const CAUGHT_DESC: BlockDesc = MOUSE_DESC;
/// DS:3EDE — per difficulty, how close the cat gets before a mouse hides.
pub(crate) const MOUSE_SHYNESS: WordTable = WordTable(0x3EDE);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SwissCheese;

impl Room for SwissCheese {
    fn room(&self) -> RoomId {
        RoomId::SwissCheeseRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}

    /// CS:2892 — the scene 4 branch of CS:2790 (the cheese is drawn by
    /// `Cheese::draw`).
    fn draw(&mut self, gc: &mut CGAEmulator) {
        draw_room_shell(gc, 0x0640);
        bitblt_indirect(gc, 0x0CBA, 0x2570);
        plot_sprites_a(gc, 0x1439);
        plot_table(gc, 0x16C0);
    }

    fn swat_anchor(&self) -> (u32, u32) {
        (0x108, 0x60)
    }
}

/// VRAM offset of hole `i`.
pub(crate) fn hole_offset(i: usize) -> usize {
    usize::from(ds().peek_16(HOLE_OFFSET + 4 * i))
}

/// The hole's picture `step` (0..=0xC, even) of a dive.
pub(crate) fn dive_frame(hole: usize, step: u8) -> MemoryReference {
    let base = if hole < 3 { 0x80 } else { 0 };
    MemoryReference::from_addr(base + DIVE_FRAMES.get(usize::from(step / 2)), DIVE_DESC)
}

#[derive(Clone, Debug)]
pub(crate) struct Mouse {
    pub hidden: bool,      // DS:3EAE
    pub caught: bool,      // DS:3EB2
    pub timer: u8,         // DS:3EB6
    pub hole: usize,       // DS:3EBA
    pub x: u32,            // DS:3ECC
    pub y: u8,             // DS:3ED4
    pub drawn: usize,      // DS:3EA6
    back: MemoryReference, // DS:3DE6.. (DS:3EC2)
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            hidden: true,
            caught: false,
            timer: 0,
            hole: 0,
            x: 0,
            y: 0,
            drawn: 0,
            back: allocate_slot(MOUSE_DESC),
        }
    }
}

impl Mouse {
    /// CS:42B4 — sit at the mouth of its hole.
    pub fn go_to_hole(&mut self) {
        let lower = if self.hole < 3 { 0 } else { 0x0A };
        self.y = HOLE_Y.get(self.hole).wrapping_sub(lower).wrapping_add(3);
        self.x = u32::from(HOLE_X.get(self.hole)) + 8;
    }

    /// The pixel row its feet stand on, all the way out of its hole (the
    /// lowest of its looking pictures' ink, `MOUSE_LOOKING_FEET` rows down
    /// from where it sits), for the modern look.
    fn lip(&self) -> u32 {
        let lower = if self.hole < 3 { 0 } else { 0x0A };
        u32::from(HOLE_Y.get(self.hole).wrapping_sub(lower).wrapping_add(3)) + MOUSE_LOOKING_FEET
    }

    /// CS:4254 — wipe it off (it is mouse `i`).
    pub fn restore(&self, gc: &mut CGAEmulator, i: usize) {
        if self.hidden {
            return;
        }
        bitblt_blocks(gc, self.drawn, &self.back.with_desc(MOUSE_DESC));
        gc.framebuffer_ref().hole_mouse_erased(i);
    }

    /// CS:4238 — draw `sprite` at `offset` (it is mouse `i`).
    pub fn draw(&mut self, gc: &mut CGAEmulator, i: usize, offset: usize, sprite: u16) {
        self.hidden = false;
        self.drawn = offset;
        plot_the_hole_mouse(
            gc,
            offset,
            self.back.with_desc(MOUSE_DESC),
            MemoryReference::from_addr(sprite, MOUSE_DESC),
            i,
            self.lip(),
        );
        gc.set_needs_redraw();
    }

    /// CS:41B0 — the picture for the mouse's timer, moving it out of or
    /// into its hole; `None` while it is inside.
    pub fn picture(&mut self) -> Option<u16> {
        let climb = if self.hole < 3 { 3 } else { 1 };
        match self.timer {
            0 | 1 => {
                self.y = self.y.wrapping_add(climb);
                Some(if self.timer >= 1 {
                    MOUSE_EMERGING
                } else {
                    MOUSE_HIDING
                })
            }
            2..=0x11 => Some(MOUSE_LOOKING.get(usize::from(self.timer & 1))),
            _ => {
                self.y = self.y.wrapping_add(climb);
                match self.timer {
                    0x12 => Some(MOUSE_EMERGING),
                    0x13 => Some(MOUSE_HIDING),
                    _ => None,
                }
            }
        }
    }
}

/// State of the cheese room while the cat is in it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cheese {
    pub pairs: [u8; HOLES],  // DS:3CE3
    pub mice: [Mouse; MICE], // DS:3EA6..3ED7
    pub current: usize,      // DS:3EDA
    pub tick: u16,           // DS:3EDC
    pub left: u8,            // DS:3ED8
    pub dive_tick: u16,      // DS:3D16
    pub dive_rest: u16,      // DS:3D18
    pub dive_from: usize,    // DS:39E2/39E4
    pub dive_to: usize,      // DS:39E6/39E8
    pub dive_x: u32,         // DS:3D03
    pub dive_y: u8,          // DS:3D05
}

impl Cheese {
    /// CS:3F9E — the cheese, its holes, and the holes' pairs for `level`.
    pub fn draw(&mut self, gc: &mut CGAEmulator, level: usize, mut random: impl FnMut() -> u16) {
        let mut row_offset = 0x0506;
        for row in 0..0x11 {
            for piece in 0..usize::from(CHEESE_ROWS.get(row)) {
                let r = random() as u8;
                let sprite = if r > 0x30 {
                    0x3AEA
                } else if r & 4 != 0 {
                    0x3AF8
                } else {
                    0x3B02
                };
                bitblt_blocks(
                    gc,
                    row_offset + 2 * piece,
                    &MemoryReference::from_addr(sprite, CHEESE_DESC),
                );
            }
            row_offset += 0x140;
        }
        for list in [0x3C22, 0x3C3E, 0x3C9A, 0x3C56] {
            bitblt_indirect(gc, 0, list);
        }
        let mark = BlockDesc::new(1, 2);
        plot_cat_and_bg(
            gc,
            0x08EC,
            global_back_buffer(mark),
            MemoryReference::from_addr(0x3CAA, mark),
        );

        let base = HOLE_PAIRS + (level & 3) * 8;
        for i in 0..8 {
            let b = ds()[base + i];
            self.pairs[2 * i] = b >> 4;
            self.pairs[2 * i + 1] = b & 0x0F;
        }
    }

    /// CS:4090 — the mice, each in a hole of its own away from the cat.
    pub fn init_mice(&mut self, cat_x: u32, cat_y: u32, mut random: impl FnMut() -> u16) {
        for i in (0..MICE).rev() {
            self.mice[i].hidden = true;
            self.mice[i].caught = false;
            self.pick_hole(i, cat_x, cat_y, &mut random);
            self.mice[i].timer = (random() as u8 & 0x0F) + 0x14;
        }
        self.current = 0;
        self.left = MICE as u8;
    }

    /// CS:4277 — a free hole for mouse `i`, not too close to the cat if
    /// possible.
    pub fn pick_hole(
        &mut self,
        i: usize,
        cat_x: u32,
        cat_y: u32,
        random: &mut impl FnMut() -> u16,
    ) {
        let mut tries = 0x20u8;
        loop {
            let hole = usize::from(random() & 0x0F);
            if (0..MICE).any(|j| j != i && self.mice[j].hole == hole) {
                continue;
            }
            self.mice[i].hole = hole;
            self.mice[i].go_to_hole();
            if tries == 0 || !self.near(i, cat_x, cat_y, 0x32) {
                return;
            }
            tries -= 1;
        }
    }

    /// CS:431C — is mouse `i` within `range` (in X plus Y) of the cat?
    pub fn near(&self, i: usize, cat_x: u32, cat_y: u32, range: u32) -> bool {
        let m = &self.mice[i];
        let dx = if m.x >= cat_x {
            m.x - cat_x
        } else {
            cat_x - m.x - 1
        } & 0xFFFF;
        let (my, cy) = (m.y, cat_y as u8);
        let dy = if my >= cy {
            my - cy
        } else {
            !(my.wrapping_sub(cy))
        };
        dx + u32::from(dy) < range
    }
}

pub(crate) fn mouse_offset(m: &Mouse) -> usize {
    compute_offset(m.x, u32::from(m.y))
}
