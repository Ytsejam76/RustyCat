//! Scene 7: Cupid's room. Seven floors of tiles, some solid, some holes; the
//! cat climbs them to reach the cat waiting on the top floor, which runs
//! away until the cat gets near the top. A creature roams each floor and
//! knocks the cat down; Cupid's arrows fly across the room, turning tiles
//! into holes and holes into tiles, and knock the cat down too. The cat
//! brings one block for each room it won: it picks one up by touching it and
//! drops it with the Alt key; a creature that runs into a block eats it and
//! goes away for a while.
//!
//! This module holds the room's state and drawing; the gameplay that moves
//! the cat lives in `alley_cat::cupid`.

use crate::blitting::{
    Blended, allocate_slot, bitblt_blocks, blit_masked_blend_noted, compute_offset, memcpy_to_vmem,
};
use crate::cga::cga_emu::{BYTES_PER_LINE, CGAEmulator, PLANE_OFFSET};
use crate::game_data::{ByteTable, WordTable, ds};
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::types::{BlockDesc, MemoryReference};

/// DS:2BD4 — Y of the seven floors, bottom first; the cat stands 5 lower.
pub(crate) const FLOOR_Y: ByteTable = ByteTable(0x2BD4);
pub(crate) const FLOORS: usize = 7;
/// Tiles per floor in the grid (DS:2BDB: floor * 18).
const GRID_COLUMNS: usize = 18;

/// DS:2E24 — sprite list of the room's decorations.
const DECORATIONS: usize = 0x2E24;
/// DS:2E20 — tile sprites: solid (0) and hole (2), 8 lines of 2 words.
const TILE_SPRITES: WordTable = WordTable(0x2E20);
const TILE_DESC: BlockDesc = BlockDesc::new(8, 2);
/// DS:70FC / DS:7120 — X of each tile column and Y of each tile row.
const TILE_X: WordTable = WordTable(0x70FC);
const TILE_Y: ByteTable = ByteTable(0x7120);

/// DS:2AF0 — a block; DS:2B7A — the empty space left when it is taken.
const BLOCK_SPRITE: u16 = 0x2AF0;
const NO_BLOCK_SPRITE: u16 = 0x2B7A;
const BLOCK_DESC: BlockDesc = BlockDesc::new(0x0F, 3);
pub(crate) const BLOCKS: usize = 8;
/// DS:2B4A — where the blocks start, on the bottom floor.
const BLOCK_START_X: WordTable = WordTable(0x2B4A);

/// DS:4500 — a creature standing still; DS:4A60 — walking and knocked
/// frames, right then left.
const CREATURE_STILL: u16 = 0x4500;
const CREATURE_FRAMES: WordTable = WordTable(0x4A60);
/// Creatures are 12 lines of 3 words, OR-ed onto the room's background.
const CREATURE_LINES: usize = 12;
const CREATURE_WORDS: usize = 3;
/// The room's background pattern (CS:1C5A).
const BACKGROUND: u16 = 0x5555;

/// DS:6F30 — arrow frames, 8 lines of 2 words; right-flying ones 0xC0 on.
const ARROW_FRAMES: u16 = 0x6F30;
const ARROW_DESC: BlockDesc = BlockDesc::new(8, 2);
/// DS:70B0 / DS:70B8 — where arrows enter from the sides and the top.
const ARROW_SIDE_Y: ByteTable = ByteTable(0x70B0);
const ARROW_TOP_X: WordTable = WordTable(0x70B8);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CupidLove;

impl Room for CupidLove {
    fn room(&self) -> RoomId {
        RoomId::CupidLoveRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}

/// One of the seven creatures (12 bytes from DS:4554, copied to DS:4548).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Creature {
    pub x: u32,              // DS:4548
    pub dir: i8,             // DS:454A — 0 still, 1 right, -1 left
    pub y: u8,               // DS:454B
    pub drawn: usize,        // DS:454C
    pub nothing_drawn: bool, // DS:454E
    pub away_since: u16,     // DS:454F — tick it went away, 0 when around
    pub anim: u16,           // DS:4551
    pub knocked: u8,         // DS:4553 — ticks left of its knock-back
    /// Its floor, 0 at the bottom (the modern look draws each its own cat).
    pub floor: usize,
}

impl Creature {
    /// CS:4D8D — after a step, now and then stop (unless knocked back).
    pub fn maybe_stop(&mut self) {
        if self.knocked == 0 && (crate::random::random() as u8) <= 8 {
            self.dir = 0;
        }
    }

    /// CS:4F10 — draw at `offset`.
    pub fn draw(&mut self, gc: &mut CGAEmulator, offset: usize) {
        self.nothing_drawn = false;
        let sprite = if self.dir == 0 {
            CREATURE_STILL
        } else {
            let mut bx = self.anim;
            if self.knocked != 0 {
                bx = (bx & 2) + 0x0C;
            }
            if self.dir == -1 {
                bx += 0x10;
            }
            CREATURE_FRAMES.get(usize::from(bx / 2))
        };
        self.drawn = offset;
        or_blit(gc, offset, sprite);
        let at = crate::scene::rect_at(offset, 24, 12);
        gc.framebuffer().creature_drawn(crate::scene::CreatureSpot {
            x: at.x,
            y: at.y,
            floor: self.floor,
            dir: self.dir,
            knocked: self.knocked != 0,
        });
    }

    /// CS:4F4A — wipe it off.
    pub fn erase(&self, gc: &mut CGAEmulator) {
        if self.nothing_drawn {
            return;
        }
        let fill = [BACKGROUND; CREATURE_LINES * CREATURE_WORDS];
        memcpy_to_vmem(gc, self.drawn, &fill, CREATURE_LINES as u32, CREATURE_WORDS);
        let at = crate::scene::rect_at(self.drawn, 24, 12);
        gc.framebuffer().creature_gone(at.x, at.y);
        gc.set_needs_redraw();
    }
}

/// CS:4FDF — OR a creature frame onto the screen.
fn or_blit(gc: &mut CGAEmulator, mut offset: usize, sprite: u16) {
    let words = ds().words(usize::from(sprite), CREATURE_LINES * CREATURE_WORDS);
    {
        let mut fb = gc.get_framebuffer_mut();
        for line in words.chunks(CREATURE_WORDS) {
            for (i, w) in line.iter().enumerate() {
                let [lo, hi] = w.to_le_bytes();
                fb[offset + 2 * i] |= lo;
                fb[offset + 2 * i + 1] |= hi;
            }
            offset ^= PLANE_OFFSET;
            if offset & PLANE_OFFSET == 0 {
                offset += BYTES_PER_LINE;
            }
        }
    }
    gc.set_needs_redraw();
}

/// Cupid's arrow (DS:70EC..70FB).
#[derive(Clone, Debug)]
pub(crate) struct Arrow {
    pub active: bool,      // DS:70F2
    pub x: u32,            // DS:70F3
    pub y: u8,             // DS:70F5
    pub dir: i8,           // DS:70F6
    nothing_drawn: bool,   // DS:70F7
    drawn: usize,          // DS:70F8
    pub offset: usize,     // DS:70FA
    pub frame: u16,        // DS:70F0
    pub last_cell: usize,  // DS:70EC
    pub tick: u16,         // DS:70EE
    back: MemoryReference, // DS:70CC
}

impl Default for Arrow {
    fn default() -> Self {
        Self {
            active: false,
            x: 0,
            y: 0,
            dir: 1,
            nothing_drawn: true,
            drawn: 0,
            offset: 0,
            frame: 0,
            last_cell: usize::MAX,
            tick: 0,
            back: allocate_slot(ARROW_DESC),
        }
    }
}

impl Arrow {
    /// CS:6130 — a new arrow enters from a side or from the top.
    pub fn launch(&mut self, mut random: impl FnMut() -> u16) {
        loop {
            let bl = (random() & 0x1F) as u8;
            if bl < 0x10 {
                let (x, dir) = if bl & 8 != 0 { (0x120, -1) } else { (0x0C, 1) };
                self.x = x;
                self.dir = dir;
                self.y = ARROW_SIDE_Y.get(usize::from(bl & 7)) + 8;
                break;
            }
            let bl = bl - 0x10;
            if bl > 9 {
                continue;
            }
            self.dir = if bl < 5 { 1 } else { -1 };
            self.y = 6;
            self.x = u32::from(ARROW_TOP_X.get(usize::from(bl))) + 4;
            break;
        }
        self.active = true;
        self.nothing_drawn = true;
        self.frame = 0;
        self.last_cell = usize::MAX;
    }

    /// CS:61FA — draw the arrow at its new place.
    pub fn draw(&mut self, gc: &mut CGAEmulator) {
        self.nothing_drawn = false;
        let mut sprite = ARROW_FRAMES + (self.frame & 0x1E0);
        if self.dir != -1 {
            sprite += 0xC0;
        }
        self.drawn = self.offset;
        blit_masked_blend_noted(
            gc,
            self.drawn,
            self.back.with_desc(ARROW_DESC),
            MemoryReference::from_addr(sprite, ARROW_DESC),
            Blended::Arrow(crate::scene::FlyingArrow {
                x: self.x,
                y: u32::from(self.y),
                left: self.dir == -1,
            }),
        );
        gc.set_needs_redraw();
    }

    /// CS:622B — put back what was under the arrow.
    pub fn restore(&self, gc: &mut CGAEmulator) {
        if self.nothing_drawn {
            return;
        }
        bitblt_blocks(gc, self.drawn, &self.back.with_desc(ARROW_DESC));
    }
}

/// The room's state while the cat is in it.
#[derive(Clone, Debug)]
pub(crate) struct Cupid {
    /// DS:2BE2 — 0 for a solid tile, 2 for a hole.
    pub grid: [u8; FLOORS * GRID_COLUMNS],
    pub block_present: [bool; BLOCKS], // DS:2B72
    pub block_y: [u8; BLOCKS],         // DS:2B6A
    pub block_x: [u32; BLOCKS],        // DS:2B5A
    pub carrying: Option<usize>,       // DS:2E8D
    pub last_dropped: Option<usize>,   // DS:2E94
    pub pickup_tick: u16,              // DS:2E8F
    pub creatures: [Creature; FLOORS], // DS:4554..45A7
    pub current: usize,                // DS:45B6
    pub creature_tick: u16,            // DS:45B8
    pub from_drop: bool,               // DS:45BE
    pub arrow: Arrow,
}

impl Default for Cupid {
    fn default() -> Self {
        Self {
            grid: [0; FLOORS * GRID_COLUMNS],
            block_present: [false; BLOCKS],
            block_y: [0; BLOCKS],
            block_x: [0; BLOCKS],
            carrying: None,
            last_dropped: None,
            pickup_tick: 0,
            creatures: [Creature::default(); FLOORS],
            current: 0,
            creature_tick: 0,
            from_drop: false,
            arrow: Arrow::default(),
        }
    }
}

/// Grid column under X (CS:3113..312C, with CS:304A's clamp).
pub(crate) fn grid_column(x: u32) -> usize {
    ((x >> 4).saturating_sub(2) as usize).min(0x11)
}

impl Cupid {
    /// CS:300F — draw the room: decorations, the tiles (the bottom floor
    /// solid, the others at random) and `blocks` blocks on the bottom floor.
    pub fn draw(&mut self, gc: &mut CGAEmulator, blocks: usize, mut random: impl FnMut() -> u16) {
        crate::blitting::bitblt_indirect(gc, 0, DECORATIONS);
        // For the modern look, which draws its own cupids: one in each cell
        // the arrows fly from (down both sides, along the top).
        let fb = gc.framebuffer();
        for i in 0..8 {
            let y = u32::from(ARROW_SIDE_Y.get(i));
            fb.cupid_drawn(crate::scene::CupidSpot { x: 0, y });
            fb.cupid_drawn(crate::scene::CupidSpot { x: 0x120, y });
        }
        for i in 0..10 {
            let x = u32::from(ARROW_TOP_X.get(i));
            fb.cupid_drawn(crate::scene::CupidSpot { x, y: 0 });
        }

        for floor in 0..FLOORS {
            let y = 0xBF - 0x18 * floor as u32;
            let mut x = 0x20u32;
            while x < 0x111 {
                let tile = if floor == 0 { 0 } else { (random() & 2) as u8 };
                draw_tile(gc, x, y, tile);
                self.grid[floor * GRID_COLUMNS + grid_column(x)] = tile;
                x += 0x10;
            }
        }

        // CS:308B
        self.carrying = None;
        self.last_dropped = None;
        self.block_present = [false; BLOCKS];
        for i in 0..blocks.clamp(1, BLOCKS) {
            self.block_present[i] = true;
            self.block_y[i] = 0xB0;
            self.block_x[i] = u32::from(BLOCK_START_X.get(i));
            self.draw_block(gc, i, true);
        }
    }

    /// Draw block `i`, or the empty space it leaves.
    pub fn draw_block(&self, gc: &mut CGAEmulator, i: usize, present: bool) {
        let sprite = if present {
            BLOCK_SPRITE
        } else {
            NO_BLOCK_SPRITE
        };
        bitblt_blocks(
            gc,
            compute_offset(self.block_x[i], u32::from(self.block_y[i])),
            &MemoryReference::from_addr(sprite, BLOCK_DESC),
        );
        // For the modern look, which draws its own presents.
        let (x, y) = (self.block_x[i], u32::from(self.block_y[i]));
        if present {
            gc.framebuffer()
                .present_drawn(crate::scene::PresentSpot { x, y, index: i });
        } else {
            gc.framebuffer().present_gone(x, y);
        }
    }

    /// CS:4F59 — place the creatures, one per floor at random; the one on the
    /// bottom floor starts away.
    pub fn init_creatures(&mut self, now: u16, mut random: impl FnMut() -> u16) {
        for (i, c) in self.creatures.iter_mut().enumerate() {
            c.x = u32::from(random() & 0x7F) + 0x60;
            c.dir = 0;
            c.nothing_drawn = true;
            c.anim = 0;
            c.knocked = 0;
            c.away_since = if i != 0 {
                0
            } else if now == 0 {
                0xFFFF
            } else {
                now
            };
            c.y = FLOOR_Y.get(i) + 3;
            c.floor = i;
        }
        self.current = 0;
    }

    /// CS:30FA — the cat lands on a floor only where the tile is solid.
    /// Returns the floor's Y for the cat.
    pub fn floor_under(&self, x: u32, y: u32) -> Option<u32> {
        let row = (y as u8).wrapping_sub(5) & 0xF8;
        let floor = (0..FLOORS).rev().find(|&f| FLOOR_Y.get(f) == row)?;
        let column = grid_column(x + 7);
        (self.grid[floor * GRID_COLUMNS + column] == 0).then_some(u32::from(row) + 5)
    }

    /// CS:6245 — the arrow flips the tile it flies through. Returns true when
    /// it did (the caller has the arrow's picture to refresh).
    pub fn arrow_flips_tile(&mut self, gc: &mut CGAEmulator) -> bool {
        let row = self.arrow.y.wrapping_sub(8) & 0xF8;
        let Some(floor) = (0..FLOORS).rev().find(|&f| FLOOR_Y.get(f) == row) else {
            return false;
        };
        let Some(column) = (self.arrow.x >> 4).checked_sub(2) else {
            return false;
        };
        if column >= 0x10 {
            return false;
        }
        let cell = floor * GRID_COLUMNS + column as usize;
        if cell == self.arrow.last_cell {
            return false;
        }
        self.arrow.last_cell = cell;
        self.grid[cell] ^= 2;
        self.arrow.restore(gc);
        draw_tile(
            gc,
            u32::from(TILE_X.get(column as usize)),
            u32::from(TILE_Y.get(floor)),
            self.grid[cell],
        );
        self.arrow.draw(gc);
        true
    }
}

/// CS:30E3 — draw a solid tile (0) or a hole (2).
fn draw_tile(gc: &mut CGAEmulator, x: u32, y: u32, tile: u8) {
    bitblt_blocks(
        gc,
        compute_offset(x, y),
        &MemoryReference::from_addr(TILE_SPRITES.get(usize::from(tile / 2)), TILE_DESC),
    );
    // For the modern look, which draws its own hearts.
    gc.framebuffer().heart_drawn(crate::scene::HeartTile {
        x,
        y,
        solid: tile == 0,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_columns() {
        assert_eq!(grid_column(0x20), 0);
        assert_eq!(grid_column(0x110), 15);
        assert_eq!(grid_column(0x10), 0);
        assert_eq!(grid_column(0x200), 0x11);
    }
}
