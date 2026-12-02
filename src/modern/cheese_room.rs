//! The Swiss cheese room's backdrop: the room, the cheese and the furniture
//! drawn behind the original screen, and the broom drawn where the game's is.
//!
//! The game notes the screen as it drew the room and the cheese. What still
//! matches that screen is the room as drawn, so the modern room shows there;
//! what has changed since (the mice in their holes, the cat diving, the
//! footprints, the caught mice) is the original's, drawn over it. The
//! broom's own pixels are the exception: the modern broom stands in for
//! them.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use super::alley::pixel;
use crate::cga::cga_emu::{BYTES_PER_LINE, HEIGHT, PLANE_OFFSET, WIDTH};

/// A piece of the room and where it goes in the world: left, top, width
/// and height, its page stretched to fill them.
type Piece = (&'static str, [f32; 4]);

/// A broom at one sway, and where its corner goes from the sprite's box's,
/// in canvas pixels.
type Swayed = (Pixmap, f32, f32);

/// The room, back to front. The room fills the screen with its floor line
/// on the original's; the cheese is placed so its holes are on the game's
/// (fitted across and down to the sixteen holes, within two pixels); the
/// window, chair and table keep their proportions where the original's are,
/// standing on its floor.
const PIECES: [Piece; 5] = [
    (
        include_str!("../../assets/modern/rooms/cheese/room.svg"),
        [-2.19, 0.0, 323.38, 200.0],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/window.svg"),
        [231.5, 82.6, 64.5, 32.8],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/cheese.svg"),
        [-4.49, -5.228, 347.2, 205.73],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/chair.svg"),
        [226.7, 126.6, 35.3, 56.5],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/table.svg"),
        [256.4, 142.4, 40.2, 40.0],
    ),
];

const BROOM: &str = include_str!("../../assets/modern/rooms/cheese/broom.svg");

/// The mice peeking out of the holes: the clotheslines' mouse sitting up.
const MOUSE: &str = include_str!("../../assets/modern/mouse/mouse_sitting.svg");
/// The mouse's height, all the way out (world units): the original's is 9
/// rows.
const MOUSE_HEIGHT: f32 = 12.0;
/// An original mouse this many rows tall or more is all the way out; a
/// shorter one is coming out or going back, its head peeking out of its
/// hole.
const MOUSE_OUT: u32 = 8;
/// The original broom's sprite, in pixels.
const BROOM_SIZE: (usize, usize) = (16, 30);
/// The broom art in its sprite's box: from the box's corner to the art's
/// page, and the page's size.
const BROOM_ART: [f32; 4] = [2.2, -0.27, 11.2, 31.3];
/// The handle's top, as a share of the page, which the broom sways about.
const BROOM_PIVOT: (f32, f32) = (0.9, 0.04);
/// The broom's sway at each of its animation steps, in degrees.
const BROOM_SWAY: [f32; 4] = [-5.0, 0.0, 5.0, 0.0];

/// The original's black drawn on the room's darks (the mice in the
/// holes) would vanish: it shows in this grey there instead.
const ON_DARK: [u8; 4] = [0x8c, 0x8c, 0x9c, 255];
/// Darker than this (the sum of red, green and blue) is a dark.
const DARK: u16 = 3 * 64;

/// More of the screen changed than this, and the room isn't on it any more
/// (a cutscene drawn over it): the original shows as it is.
const MOST_CHANGED: usize = WIDTH * HEIGHT / 4;

pub(super) struct CheeseRoom {
    pieces: Vec<(usvg::Tree, [f32; 4])>,
    broom: usvg::Tree,
    mouse: usvg::Tree,
    /// The mouse at one view's scale (its key).
    mouse_raster: Option<(u32, Pixmap)>,
    /// The room laid on one canvas, for one view (its key and size).
    base: Option<((u32, u32, u32), Vec<u8>)>,
    /// The broom at each sway, for one view (its key).
    brooms: Option<(u32, Vec<Swayed>)>,
    /// Which of the original screen's pixels show over the modern room.
    mask: Vec<bool>,
}

fn parse(svg: &str) -> usvg::Tree {
    usvg::Tree::from_str(svg, &usvg::Options::default())
        .unwrap_or_else(|e| panic!("cheese room art doesn't parse: {e}"))
}

/// `tree` drawn over `rect` of the world, on `pixmap` laid over the canvas
/// of `view` from `origin` (in canvas pixels), turned `degrees` about
/// `pivot` (canvas pixels).
fn render(
    tree: &usvg::Tree,
    rect: [f32; 4],
    view: &View,
    origin: (f32, f32),
    turn: Option<(f32, f32, f32)>,
    pixmap: &mut Pixmap,
) {
    let size = tree.size();
    let (sx, sy) = (
        rect[2] * view.scale / size.width(),
        rect[3] * view.scale / size.height(),
    );
    let mut t = Transform::from_row(
        sx,
        0.0,
        0.0,
        sy,
        view.x(rect[0]) - origin.0,
        view.y(rect[1]) - origin.1,
    );
    if let Some((degrees, px, py)) = turn {
        t = t.post_concat(Transform::from_rotate_at(
            degrees,
            px - origin.0,
            py - origin.1,
        ));
    }
    resvg::render(tree, t, &mut pixmap.as_mut());
}

/// The top `rows` of `p`.
fn top_rows(p: &Pixmap, rows: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(p.width(), rows)?;
    let n = (p.width() * rows * 4) as usize;
    out.data_mut().copy_from_slice(&p.data()[..n]);
    Some(out)
}

/// Where the byte at `offset` of the screen is, in pixels.
fn at(offset: usize) -> (usize, usize) {
    let in_plane = offset % PLANE_OFFSET;
    (
        in_plane % BYTES_PER_LINE * 4,
        in_plane / BYTES_PER_LINE * 2 + usize::from(offset >= PLANE_OFFSET),
    )
}

impl CheeseRoom {
    pub(super) fn new() -> Self {
        Self {
            pieces: PIECES.iter().map(|&(svg, r)| (parse(svg), r)).collect(),
            broom: parse(BROOM),
            mouse: parse(MOUSE),
            mouse_raster: None,
            base: None,
            brooms: None,
            mask: vec![false; WIDTH * HEIGHT],
        }
    }

    /// The broom at each sway, each with where its page's corner goes from
    /// the sprite's box's, in canvas pixels.
    fn brooms(&mut self, view: &View) -> Option<&Vec<Swayed>> {
        let key = view.key();
        if !matches!(&self.brooms, Some((k, _)) if *k == key) {
            // Room around the page for the sway.
            let margin = BROOM_ART[3] * 0.15;
            let rect = BROOM_ART;
            let w = ((rect[2] + 2.0 * margin) * view.scale).ceil() as u32;
            let h = ((rect[3] + 2.0 * margin) * view.scale).ceil() as u32;
            let mut all = Vec::new();
            for degrees in BROOM_SWAY {
                let mut p = Pixmap::new(w.max(1), h.max(1))?;
                // Laid out with the page's corner at (margin, margin).
                let local = View {
                    width: w,
                    height: h,
                    scale: view.scale,
                    left: 0.0,
                    top: 0.0,
                };
                let page = [margin, margin, rect[2], rect[3]];
                let pivot = (
                    local.x(margin + BROOM_PIVOT.0 * rect[2]),
                    local.y(margin + BROOM_PIVOT.1 * rect[3]),
                );
                render(
                    &self.broom,
                    page,
                    &local,
                    (0.0, 0.0),
                    Some((degrees, pivot.0, pivot.1)),
                    &mut p,
                );
                all.push((
                    p,
                    (rect[0] - margin) * view.scale,
                    (rect[1] - margin) * view.scale,
                ));
            }
            self.brooms = Some((key, all));
        }
        self.brooms.as_ref().map(|(_, b)| b)
    }

    /// Draw the mice peeking out of their holes into `out`, the canvas of
    /// `view`, one for each original mouse's ink in `mice`.
    pub(super) fn draw_mice(&mut self, out: &mut [u8], view: &View, mice: &[crate::scene::Rect]) {
        if mice.is_empty() {
            return;
        }
        let key = view.key();
        if !matches!(&self.mouse_raster, Some((k, _)) if *k == key) {
            let scale = MOUSE_HEIGHT / self.mouse.size().height() * view.scale;
            let Some(p) = super::rasterise(&self.mouse, scale, false) else {
                return;
            };
            self.mouse_raster = Some((key, p));
        }
        let Some((_, p)) = &self.mouse_raster else {
            return;
        };
        for m in mice {
            let bottom = (m.y + m.h) as f32;
            // All the way out it stands where the original's feet are;
            // peeking, its head is where the original's top is and the rest
            // is still in the hole.
            let top = if m.h >= MOUSE_OUT {
                bottom - MOUSE_HEIGHT
            } else {
                m.y as f32 - 1.0
            };
            let x = view.x(m.x as f32 + m.w as f32 / 2.0) - p.width() as f32 / 2.0;
            let y = view.y(top);
            let rows = ((view.y(bottom) - y).round().max(0.0) as u32).min(p.height());
            if let Some(shown) = top_rows(p, rows) {
                super::blend(out, view.width, &shown, x.round() as i32, y.round() as i32);
            }
        }
    }

    /// Draw the room into `out`, the canvas of `view`: `vram` is the screen
    /// now (without the cat, where the modern look draws it), `image` the
    /// screen as the room was drawn, `small` the screen now in colour, and
    /// `broom` the game's broom. False if the room isn't on the screen.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        vram: &[u8],
        image: &[u8],
        small: &[u8],
        broom: Option<(usize, usize)>,
    ) -> bool {
        let mut changed = 0;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let c = pixel(vram, x, y) != pixel(image, x, y);
                self.mask[y * WIDTH + x] = c;
                changed += usize::from(c);
            }
        }
        if changed > MOST_CHANGED {
            return false;
        }
        // The broom's own pixels (it is OR-ed on, so never black): the
        // modern broom shows there. Black in its box is something else
        // passing (the cat, a mouse).
        let broom_box = broom.map(|(offset, step)| (at(offset), step));
        if let Some(((bx, by), _)) = broom_box {
            for y in by..(by + BROOM_SIZE.1).min(HEIGHT) {
                for x in bx..(bx + BROOM_SIZE.0).min(WIDTH) {
                    if pixel(vram, x, y) != 0 {
                        self.mask[y * WIDTH + x] = false;
                    }
                }
            }
        }

        let w = view.width as usize;
        let key = (view.key(), view.width, view.height);
        if !matches!(&self.base, Some((k, _)) if *k == key) {
            let Some(mut canvas) = Pixmap::new(view.width, view.height) else {
                return false;
            };
            canvas.fill(resvg::tiny_skia::Color::BLACK);
            for (tree, rect) in &self.pieces {
                render(tree, *rect, view, (0.0, 0.0), None, &mut canvas);
            }
            self.base = Some((key, canvas.take()));
        }
        let Some((_, base)) = &self.base else {
            return false;
        };
        out.copy_from_slice(base);

        if let Some(((bx, by), step)) = broom_box {
            let Some(brooms) = self.brooms(view) else {
                return false;
            };
            let (p, dx, dy) = &brooms[step % brooms.len()];
            super::blend(
                out,
                view.width,
                p,
                (view.x(bx as f32) + dx).round() as i32,
                (view.y(by as f32) + dy).round() as i32,
            );
        }

        // The original screen over it where it changed; black around the
        // world.
        let columns: Vec<Option<usize>> = (0..w)
            .map(|x| {
                let world = (x as f32 + 0.5 - view.left) / view.scale;
                (0.0..WIDTH as f32)
                    .contains(&world)
                    .then_some(world as usize)
            })
            .collect();
        for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
            let world_y = (y as f32 + 0.5 - view.top) / view.scale;
            if !(0.0..HEIGHT as f32).contains(&world_y) {
                row.fill(0);
                continue;
            }
            let sy = world_y as usize;
            let mask_row = &self.mask[sy * WIDTH..][..WIDTH];
            let small_row = &small[sy * WIDTH * 4..][..WIDTH * 4];
            for (px, column) in row.chunks_exact_mut(4).zip(&columns) {
                match *column {
                    None => px.copy_from_slice(&[0, 0, 0, 255]),
                    Some(sx) if mask_row[sx] => {
                        let c = &small_row[sx * 4..sx * 4 + 4];
                        let dark =
                            |p: &[u8]| p[..3].iter().map(|&v| u16::from(v)).sum::<u16>() < DARK;
                        if c[..3] == [0, 0, 0] && dark(px) {
                            px.copy_from_slice(&ON_DARK);
                        } else {
                            px.copy_from_slice(c);
                        }
                    }
                    Some(_) => {}
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_bytes_on_the_screen() {
        assert_eq!(at(0), (0, 0));
        assert_eq!(at(PLANE_OFFSET), (0, 1));
        assert_eq!(at(BYTES_PER_LINE + 3), (12, 2));
    }

    #[test]
    fn the_art_parses() {
        let room = CheeseRoom::new();
        assert_eq!(room.pieces.len(), PIECES.len());
    }
}
