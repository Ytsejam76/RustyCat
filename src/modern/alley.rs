//! The alley's backdrop: the brick wall drawn behind the original screen.
//!
//! The original paints the wall a flat colour. The modern look finds that
//! open wall in the frame (the wall's colour, joined to the screen's left
//! edge above the fence, so a window frame's or a bin's pixels of the same
//! colour stay) and lets the brick wall show there; everything else on the
//! screen is still the original's, drawn over it.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use crate::cga::cga_emu::{BYTES_PER_LINE, HEIGHT, PLANE_OFFSET, WIDTH};

const BRICK_WALL: &str = include_str!("../../assets/modern/alley/brick_wall.svg");

/// The wall is looked for above this line (world units): the fence's top.
const WALL_BOTTOM: usize = 112;

pub(super) struct Alley {
    wall: usvg::Tree,
    /// The wall rasterised for one view (its scale key).
    raster: Option<(u32, Pixmap)>,
    /// Which of the original screen's pixels are open wall.
    mask: Vec<bool>,
}

impl Alley {
    pub(super) fn new() -> Self {
        let wall = usvg::Tree::from_str(BRICK_WALL, &usvg::Options::default())
            .unwrap_or_else(|e| panic!("brick wall doesn't parse: {e}"));
        Self {
            wall,
            raster: None,
            mask: vec![false; WIDTH * HEIGHT],
        }
    }

    /// The wall at `view`'s scale: across the world's width, from its top.
    fn wall(&mut self, view: &View) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            let size = self.wall.size();
            let scale = WIDTH as f32 * view.scale / size.width();
            let w = (WIDTH as f32 * view.scale).ceil() as u32;
            let h = (size.height() * scale).ceil() as u32;
            let mut p = Pixmap::new(w.max(1), h.max(1))?;
            resvg::render(
                &self.wall,
                Transform::from_scale(scale, scale),
                &mut p.as_mut(),
            );
            self.raster = Some((key, p));
        }
        self.raster.as_ref().map(|(_, p)| p)
    }

    pub(super) fn prepare(&mut self, view: &View) {
        self.wall(view);
    }

    /// Draw the original screen `small` (RGBA, from `vram`) over the brick
    /// wall, into `out`. False if no open wall is found (it isn't the alley
    /// as the game normally shows it): nothing is drawn then.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, vram: &[u8], small: &[u8]) -> bool {
        if !find_wall(vram, &mut self.mask) {
            return false;
        }
        if self.wall(view).is_none() {
            return false;
        }
        let (Some((_, wall)), mask) = (&self.raster, &self.mask) else {
            return false;
        };
        let w = view.width as usize;
        let (left, top) = (view.left as i64, view.top as i64);
        let (ww, wh) = (wall.width() as i64, wall.height() as i64);
        let data = wall.data();
        for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
            let world_y = (y as f32 + 0.5 - view.top) / view.scale;
            if !(0.0..HEIGHT as f32).contains(&world_y) {
                row.fill(0);
                continue;
            }
            let sy = world_y as usize;
            let wy = y as i64 - top;
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let world_x = (x as f32 + 0.5 - view.left) / view.scale;
                if !(0.0..WIDTH as f32).contains(&world_x) {
                    px.copy_from_slice(&[0, 0, 0, 255]);
                    continue;
                }
                let sx = world_x as usize;
                let wx = x as i64 - left;
                if mask[sy * WIDTH + sx] && (0..ww).contains(&wx) && (0..wh).contains(&wy) {
                    // The wall is opaque: no blending.
                    let at = ((wy * ww + wx) * 4) as usize;
                    px.copy_from_slice(&data[at..at + 4]);
                    px[3] = 255;
                } else {
                    let at = (sy * WIDTH + sx) * 4;
                    px.copy_from_slice(&small[at..at + 4]);
                }
            }
        }
        true
    }
}

/// The colour index of the original's pixel at `x`, `y`.
fn pixel(vram: &[u8], x: usize, y: usize) -> u8 {
    let at = (y & 1) * PLANE_OFFSET + (y >> 1) * BYTES_PER_LINE + x / 4;
    (vram[at] >> (6 - 2 * (x % 4))) & 0b11
}

/// Mark the open wall in `mask`: the commonest colour above the fence, where
/// it is joined to the screen's left edge. False if that colour is black
/// (not the alley).
fn find_wall(vram: &[u8], mask: &mut [bool]) -> bool {
    let mut counts = [0usize; 4];
    for y in 0..WALL_BOTTOM {
        for x in 0..WIDTH {
            counts[usize::from(pixel(vram, x, y))] += 1;
        }
    }
    let colour = (0..4).max_by_key(|&c| counts[c]).expect("four colours") as u8;
    mask.fill(false);
    if colour == 0 {
        return false;
    }
    let mut stack: Vec<(usize, usize)> = (0..WALL_BOTTOM)
        .filter(|&y| pixel(vram, 0, y) == colour)
        .map(|y| (0, y))
        .collect();
    while let Some((x, y)) = stack.pop() {
        let i = y * WIDTH + x;
        if mask[i] || pixel(vram, x, y) != colour {
            continue;
        }
        mask[i] = true;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x + 1 < WIDTH {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y + 1 < WALL_BOTTOM {
            stack.push((x, y + 1));
        }
    }
    true
}
