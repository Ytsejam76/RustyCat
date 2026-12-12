//! Scene 3: the library. The cat climbs the bookcase, clinging to its
//! shelves, to grab the three flower pots on top. A spider walks along the
//! top and drops on its thread when it is above the cat; touching it means a
//! bite and out of the room.

use crate::blitting::{
    allocate_slot, bitblt_blocks, bitblt_indirect, blit_masked_blend, compute_offset,
};
use crate::broom::Broom;
use crate::cat_state::Cat;
use crate::cga::cga_emu::CGAEmulator;
use crate::clock_tick::ClockTick;
use crate::collidable::{Bounds, Collidable, Point};
use crate::game_data::WordTable;
use crate::random::random;
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::rooms::room_draw::{draw_room_shell, plot_sprites_a, plot_sprites_b};
use crate::types::{BlockDesc, MemoryReference};

/// DS:3730 — bookcase pieces, 8 lines of 1 word each, 16 bytes apart.
const BOOK_PIECES: u16 = 0x3730;
const BOOK_DESC: BlockDesc = BlockDesc::new(8, 1);
/// CS:3BDE — top left of the bookcase.
const BOOKCASE_OFFSET: usize = 0x066A;
/// Bytes from one 8-line row of the bookcase to the next.
const BOOKCASE_ROW: usize = 0x140;

/// DS:37A3 / DS:37A9 — X and VRAM offset of the three flower pots.
const ITEM_X: WordTable = WordTable(0x37A3);
const ITEM_OFFSET: WordTable = WordTable(0x37A9);
const ITEM_Y: u32 = 0x18;
const ITEMS: usize = 3;
/// CS:3BB9 — an item is erased with 16 lines of 2 words of wall.
const ITEM_DESC: BlockDesc = BlockDesc::new(0x10, 2);

/// DS:38BC — the spider's two frames, 0x54 bytes apart.
const SPIDER_FRAMES: u16 = 0x38BC;
const SPIDER_FRAME_STEP: u16 = 0x54;
const SPIDER_DESC: BlockDesc = BlockDesc::new(0x0E, 3);
/// DS:39CC — spider speed per difficulty.
const SPIDER_SPEED: WordTable = WordTable(0x39CC);
/// Y of the spider when it walks along the top.
const SPIDER_TOP_Y: u8 = 8;
const SPIDER_START_X: u32 = 0x118;

/// DS:37C0 — the bite, 21 lines of 6 words.
pub(crate) const BITE_SPRITE: u16 = 0x37C0;
pub(crate) const BITE_DESC: BlockDesc = BlockDesc::new(0x15, 6);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpiderLibrary;

impl Room for SpiderLibrary {
    fn room(&self) -> RoomId {
        RoomId::SpiderLibraryRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}

    /// CS:28C5 — the scene 3 branch of CS:2790.
    fn draw(&mut self, gc: &mut CGAEmulator) {
        draw_room_shell(gc, 0x0640);
        bitblt_indirect(gc, 0x0C90, 0x2570);
        plot_sprites_a(gc, 0x140C);
        plot_sprites_b(gc, 0x1418);
        bitblt_indirect(gc, 0x1184, 0x2344);
        bitblt_indirect(gc, 0x11A2, 0x2344);
        bitblt_indirect(gc, 0, 0x2624);
        draw_bookcase(gc);
    }

    fn swat_anchor(&self) -> (u32, u32) {
        (0x60, 0x60)
    }
}

/// CS:3BDB — fill the bookcase with books picked at random.
fn draw_bookcase(gc: &mut CGAEmulator) {
    let mut row_offset = BOOKCASE_OFFSET;
    for row in (1..=0x10u8).rev() {
        let mut piece: u8 = 0; // left side
        let mut column = 0;
        loop {
            let sprite = BOOK_PIECES + u16::from(piece);
            bitblt_blocks(
                gc,
                row_offset + column,
                &MemoryReference::from_addr(sprite, BOOK_DESC),
            );
            column += 2;
            if column > 0x1E {
                break;
            }
            let prev = piece;
            piece = if column == 0x1E {
                0x20 // right side
            } else if prev != 0x50 && row & 1 == 0 && (random() as u8) >= 0x40 {
                0x10 // gap
            } else {
                // a book: one of four
                let r = random() as u8;
                (r.wrapping_sub(column as u8) & 0x30) + 0x30
            };
        }
        row_offset += BOOKCASE_ROW;
    }
}

/// State of the library while the cat is in it.
#[derive(Clone, Debug)]
pub(crate) struct Library {
    items_left: u8,               // DS:37AF
    present: [bool; ITEMS],       // DS:37B0..37B5
    items_tick: u16,              // DS:37B8
    x: u32,                       // DS:3964
    y: u8,                        // DS:3966
    going: i8,                    // DS:3967 — 0 on top, 1 down, -1 up
    drawn_offset: usize,          // DS:3968
    nothing_drawn: bool,          // DS:396A
    frame: u16,                   // DS:396B — 0 or 0x54
    frame_countdown: u8,          // DS:396D
    drop_steps: u8,               // DS:396E
    tick: u16,                    // DS:39C8
    offset: usize,                // DS:39CA
    back_buffer: MemoryReference, // DS:396F
}

impl Default for Library {
    fn default() -> Self {
        Self {
            items_left: 0,
            present: [false; ITEMS],
            items_tick: 0,
            x: SPIDER_START_X,
            y: SPIDER_TOP_Y,
            going: 0,
            drawn_offset: 0,
            nothing_drawn: true,
            frame: 0,
            frame_countdown: 2,
            drop_steps: 0,
            tick: 0,
            offset: 0,
            back_buffer: allocate_slot(SPIDER_DESC),
        }
    }
}

impl Library {
    /// CS:3B30 + CS:3C90.
    pub fn init(&mut self) {
        self.items_left = ITEMS as u8;
        self.present = [true; ITEMS];
        self.y = SPIDER_TOP_Y;
        self.nothing_drawn = true;
        self.going = 0;
        self.frame_countdown = 2;
        self.x = SPIDER_START_X;
        self.frame = 0;
    }

    fn spider(&self) -> Point {
        Point {
            x: self.x,
            y: u32::from(self.y),
        }
    }

    /// CS:3E52 — the broom is in the spider's way.
    fn blocked_by(&self, broom: &Broom) -> bool {
        let bounds = Bounds {
            right: 0x18,
            left: 0x10,
            up: 0x0E,
            down: 0x1E,
        };
        self.spider().collision_with_bounds(broom, bounds)
    }

    /// CS:3E6E — the spider touches the cat.
    fn bites(&self, cat: &Cat) -> bool {
        let bounds = Bounds {
            right: 0x18,
            left: 0x18,
            up: 0x0E,
            down: 0x0E,
        };
        self.spider().collision_with_bounds(cat, bounds)
    }

    /// CS:3CB1 — move the spider every 2 ticks. Returns true when it bites
    /// the cat.
    pub fn tick_spider(
        &mut self,
        gc: &mut CGAEmulator,
        cat: &Cat,
        broom: &Broom,
        difficulty: usize,
    ) -> bool {
        let now: u16 = ClockTick::now().into();
        if now.wrapping_sub(self.tick) < 2 {
            return false;
        }
        self.tick = now;
        if self.blocked_by(broom) {
            return false;
        }
        if self.bites(cat) {
            return true;
        }

        let speed = u32::from(SPIDER_SPEED.get(difficulty));
        let (old_x, old_y) = (self.x, self.y);

        let mut climbing = self.y != SPIDER_TOP_Y;
        if !climbing {
            // CS:3CF2: walk along the top until above the cat, then drop.
            let spider_col = self.x & !7;
            let cat_col = cat.x & !7;
            if spider_col == cat_col {
                self.going = 1;
                self.drop_steps = 1;
                climbing = true;
            } else if spider_col < cat_col {
                self.x += speed;
            } else {
                self.x = self.x.saturating_sub(speed);
            }
        }
        if climbing {
            // CS:3D25: the thread pays out faster and faster.
            self.drop_steps = self.drop_steps.wrapping_add(1);
            let step = ((self.drop_steps >> 2) & 3) + 2;
            let mut y = self.y;
            if self.going != 1 {
                y = match y.checked_sub(step) {
                    Some(v) if v >= 9 => v,
                    _ => {
                        self.going = 0;
                        SPIDER_TOP_Y
                    }
                };
            } else {
                y = y.wrapping_add(step);
                // CS:3D5A: NOT, not NEG, when the spider is left of the cat.
                let dist = if self.x >= cat.x {
                    self.x - cat.x
                } else {
                    cat.x - self.x - 1
                };
                let far = dist > 0x30;
                if y > cat.y as u8 || far {
                    self.going = -1;
                } else if y >= 0xA0 {
                    y = 0x9F;
                    self.going = -1;
                }
            }
            self.y = y;
        }

        // CS:3D79
        if self.blocked_by(broom) {
            self.x = old_x;
            self.y = old_y;
            return false;
        }
        if self.bites(cat) {
            return true;
        }

        // CS:3DEE
        self.offset = compute_offset(self.x, u32::from(self.y));
        self.restore(gc);
        self.frame_countdown -= 1;
        if self.frame_countdown == 0 {
            self.frame_countdown = 2;
            self.frame ^= SPIDER_FRAME_STEP;
        }
        self.draw(gc);
        false
    }

    /// CS:3E14 — draw the spider at its new place.
    pub fn draw(&mut self, gc: &mut CGAEmulator) {
        self.drawn_offset = self.offset;
        self.nothing_drawn = false;
        let sprite = MemoryReference::from_addr(SPIDER_FRAMES + self.frame, SPIDER_DESC);
        blit_masked_blend(
            gc,
            self.drawn_offset,
            self.back_buffer.with_desc(SPIDER_DESC),
            sprite,
        );
        gc.framebuffer_ref()
            .spider_drawn((self.x, u32::from(self.y)));
        gc.set_needs_redraw();
    }

    /// Tell the modern look which pots are there.
    pub fn publish_pots(&self, gc: &CGAEmulator) {
        let offsets = std::array::from_fn(|i| usize::from(ITEM_OFFSET.get(i)));
        gc.framebuffer_ref().library_pots(self.present, offsets);
    }

    /// CS:3E38 — put back what was under the spider.
    pub fn restore(&self, gc: &mut CGAEmulator) {
        if self.nothing_drawn {
            return;
        }
        bitblt_blocks(
            gc,
            self.drawn_offset,
            &self.back_buffer.with_desc(SPIDER_DESC),
        );
    }

    /// CS:3B42 — once per tick, does the cat reach one of the flower pots?
    pub fn grabbed_item(&mut self, cat: &Cat) -> Option<usize> {
        let now: u16 = ClockTick::now().into();
        if now == self.items_tick {
            return None;
        }
        self.items_tick = now;
        let bounds = Bounds {
            right: 0x10,
            left: 0x18,
            up: 0x10,
            down: 0x0E,
        };
        (0..ITEMS).rev().find(|&i| {
            self.present[i]
                && Point {
                    x: u32::from(ITEM_X.get(i)),
                    y: ITEM_Y,
                }
                .collision_with_bounds(cat, bounds)
        })
    }

    /// CS:3BA3 — take the pot away. Returns true when it was the last one.
    pub fn remove_item(&mut self, gc: &mut CGAEmulator, item: usize) -> bool {
        self.present[item] = false;
        let wall = vec![0xAAAAu16; ITEM_DESC.width() * ITEM_DESC.height()];
        crate::blitting::memcpy_to_vmem(
            gc,
            usize::from(ITEM_OFFSET.get(item)),
            &wall,
            ITEM_DESC.height() as u32,
            ITEM_DESC.width(),
        );
        self.publish_pots(gc);
        gc.set_needs_redraw();
        self.items_left -= 1;
        self.items_left == 0
    }
}

/// CS:3C43 — the cat climbing the bookcase clings to its shelves, one every
/// 16 lines. Returns the new position when it holds on.
pub(crate) fn cling_to_bookcase(x: u32, y: u32) -> Option<(u32, u32)> {
    let x = x & 0xFFFC;
    if !(0xA4..=0x118).contains(&x) {
        return None;
    }
    let row = (y as u8).wrapping_sub(2) & 0xF8;
    if row & 8 == 0 || !(0x28..=0xA0).contains(&row) {
        return None;
    }
    Some((x, u32::from(row) + 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelves_every_16_lines() {
        assert_eq!(cling_to_bookcase(0xA6, 0x2A), Some((0xA4, 0x2A)));
        assert_eq!(cling_to_bookcase(0xA6, 0x32), None); // between shelves
        assert_eq!(cling_to_bookcase(0x60, 0x2A), None); // off the bookcase
        assert_eq!(cling_to_bookcase(0x118, 0x9A), Some((0x118, 0x9A)));
    }
}
