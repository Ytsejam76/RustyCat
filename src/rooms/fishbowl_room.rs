//! Scene 1: the room with the fishbowl on the table. Jumping into the bowl
//! takes the cat underwater (scene 2, the fishbowl pool).

use crate::blitting::{bitblt_blocks, bitblt_indirect};
use crate::cat_state::Cat;
use crate::cga::cga_emu::CGAEmulator;
use crate::clock_tick::ClockTick;
use crate::collidable::{Bounds, Collidable, Point};
use crate::game_data::WordTable;
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::rooms::room_draw::{
    draw_room_shell, plot_sprites_a, plot_sprites_b, plot_sprites_c, plot_table,
};
use crate::types::{BlockDesc, MemoryReference};

/// DS:35D0 — fishbowl animation frames (4 sprite pointers).
const BOWL_FRAMES: WordTable = WordTable(0x35D0);
const BOWL_DESC: BlockDesc = BlockDesc::new(10, 2);
const BOWL_OFFSET: usize = 0x15C9;

/// Bowl position used for the cat collision.
const BOWL: Point = Point { x: 0xE4, y: 0x8A };
const BOWL_BOUNDS: Bounds = Bounds {
    right: 0x10,
    left: 0x18,
    up: 0x0A,
    down: 0x0E,
};

/// Ticks between bowl animation frames.
const BOWL_FRAME_TICKS: u16 = 6;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FishbowlRoom {
    frame: u16,     // DS:35D8
    last_tick: u16, // DS:35DA
}

impl Room for FishbowlRoom {
    fn room(&self) -> RoomId {
        RoomId::FishbowlRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}

    fn implemented(&self) -> bool {
        true
    }

    /// CS:2909 — the default branch of CS:2790.
    fn draw(&mut self, gc: &mut CGAEmulator) {
        draw_room_shell(gc, 0x0640);
        bitblt_indirect(gc, 0x0CA0, 0x2570);
        plot_sprites_a(gc, 0x1406);
        bitblt_indirect(gc, 0x11C4, 0x2344);
        plot_sprites_b(gc, 0x1422);
        plot_sprites_c(gc, 0x1690);
        plot_table(gc, 0x16B6);
    }

    fn swat_anchor(&self) -> (u32, u32) {
        (0xA0, 0x60)
    }

    /// CS:3850 — animate the fish and check whether the cat jumped in.
    fn tick(&mut self, gc: &mut CGAEmulator, cat: &Cat) -> bool {
        let now: u16 = ClockTick::now().into();
        if now.wrapping_sub(self.last_tick) < BOWL_FRAME_TICKS {
            return false;
        }
        self.last_tick = now;
        self.frame = self.frame.wrapping_add(2);

        let sprite = BOWL_FRAMES.get(usize::from((self.frame & 6) / 2));
        bitblt_blocks(
            gc,
            BOWL_OFFSET,
            &MemoryReference::from_addr(sprite, BOWL_DESC),
        );

        BOWL.collision_with_bounds(cat, BOWL_BOUNDS)
    }
}
