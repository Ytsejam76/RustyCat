//! Drawing helpers shared by the rooms (CS:2790 and the routines it calls).
//!
//! Every room is drawn from sprite lists in the data segment, plotted with
//! `bitblt_indirect` at a VRAM offset.

use crate::blitting::{bitblt_indirect, fill_linear_w};
use crate::cga::cga_emu::{BYTES_PER_LINE, CGAEmulator, PLANE_OFFSET};
use crate::constants::{SPRITE_TABLE_BOTTOM, SPRITE_TABLE_TOP};
use crate::game_data::WordTable;

/// DS:251C — walls and floor of a room.
const ROOM_SHELL: usize = 0x251C;

/// DS:2636..263C — four sprite lists plotted by CS:2958.
const SPRITES_A: WordTable = WordTable(0x2636);
/// DS:263E..2646 — five sprite lists plotted by CS:2970.
const SPRITES_B: WordTable = WordTable(0x263E);
/// DS:2648..264E — four sprite lists plotted by CS:2988.
const SPRITES_C: WordTable = WordTable(0x2648);

/// Plot `count` sprite lists from `table` at the same VRAM offset, last one first.
fn plot_sprite_lists(gc: &mut CGAEmulator, offset: usize, table: WordTable, count: usize) {
    for i in (0..count).rev() {
        bitblt_indirect(gc, offset, usize::from(table.get(i)));
    }
}

/// CS:2958 — `plot_4_sprites_to_mem`.
pub(crate) fn plot_sprites_a(gc: &mut CGAEmulator, offset: usize) {
    plot_sprite_lists(gc, offset, SPRITES_A, 4);
}

/// CS:2970.
pub(crate) fn plot_sprites_b(gc: &mut CGAEmulator, offset: usize) {
    plot_sprite_lists(gc, offset, SPRITES_B, 5);
}

/// CS:2988.
pub(crate) fn plot_sprites_c(gc: &mut CGAEmulator, offset: usize) {
    plot_sprite_lists(gc, offset, SPRITES_C, 4);
}

/// CS:2940 — `plot_table`.
pub(crate) fn plot_table(gc: &mut CGAEmulator, offset: usize) {
    bitblt_indirect(gc, offset, SPRITE_TABLE_TOP);
    bitblt_indirect(gc, offset, SPRITE_TABLE_BOTTOM);
}

/// CS:29E1 — paint one byte down 0x5F scan lines (a vertical edge line).
fn vertical_byte_line(gc: &mut CGAEmulator, mut offset: usize, value: u8) {
    {
        let mut fb = gc.get_framebuffer_mut();
        for _ in 0..0x5F {
            fb[offset] = value;
            offset ^= PLANE_OFFSET;
            if offset & PLANE_OFFSET == 0 {
                offset += BYTES_PER_LINE;
            }
        }
    }
    gc.set_needs_redraw();
}

/// CS:29A0 — room walls, the two horizontal edges and the side edges.
pub(crate) fn draw_room_shell(gc: &mut CGAEmulator, base: usize) {
    bitblt_indirect(gc, base, ROOM_SHELL);
    fill_linear_w(gc, base + 0x0284, 0x24, 0);
    fill_linear_w(gc, base + 0x1184, 0x24, 0);
    vertical_byte_line(gc, base + 0x2284, 0x2A);
    vertical_byte_line(gc, base + 0x22CB, 0xA8);
}
