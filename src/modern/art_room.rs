//! The painted rooms' backdrops (the Swiss cheese room, the dogs', the
//! library, the fishbowl and the aviary): each room's art drawn behind the
//! original screen, and the broom drawn where the game's is. The code began
//! with the Swiss cheese room, which is why its examples below are the
//! cheese's.
//!
//! The game notes the screen as it drew the room and the cheese. What still
//! matches that screen is the room as drawn, so the modern room shows there;
//! what has changed since (the mice in their holes, the cat diving, the
//! footprints, the caught mice) is the original's, drawn over it. The
//! broom's own pixels are the exception: the modern broom stands in for
//! them.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use std::time::{Duration, Instant};

use super::View;
use super::alley::pixel;
use crate::cga::cga_emu::ModernFrame;
use crate::cga::cga_emu::{BYTES_PER_LINE, HEIGHT, PLANE_OFFSET, WIDTH};
use crate::scene::{HOLE_MICE, HoleMouse, Rect};

/// A piece of the room and where it goes in the world: left, top, width
/// and height, its page stretched to fill them.
type Piece = (&'static str, [f32; 4]);

/// A broom at one sway, and where its corner goes from the sprite's box's,
/// in canvas pixels.
type Swayed = (Pixmap, f32, f32);

/// The room, back to front. The room fills the screen with its floor line
/// on the original's; the cheese is placed so its holes are on the game's
/// (fitted to the sixteen holes at one scale, within half a pixel); the
/// window, chair and table keep their proportions where the original's are,
/// standing on its floor: the window as wide as the original's, its rod
/// where it was; the chair as tall as before; the table as wide as the
/// original's, its top where the cat stands on it.
const PIECES: [Piece; 5] = [
    (
        include_str!("../../assets/modern/rooms/cheese/room.svg"),
        [-2.19, 0.0, 323.38, 200.0],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/window.svg"),
        [231.5, 82.6, 64.5, 38.55],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/cheese.svg"),
        [23.48, 31.28, 201.98, 137.88],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/chair.svg"),
        [226.44, 126.6, 35.83, 56.5],
    ),
    (
        include_str!("../../assets/modern/rooms/cheese/table.svg"),
        [255.75, 144.95, 41.5, 37.45],
    ),
];

/// The rooms' broom.
const BROOM: &str = include_str!("../../assets/modern/rooms/broom.svg");

/// A room drawn from art: its pieces, and its broom. The broom's file is
/// its size in the world, and it stands where the original's does (see
/// `broom_layout`).
pub(super) struct RoomArt {
    /// What its pictures are counted as in the cache.
    kind: &'static str,
    pieces: &'static [Piece],
    broom: &'static str,
}

/// The Swiss cheese room.
pub(super) const CHEESE: RoomArt = RoomArt {
    kind: "rooms/Swiss cheese",
    pieces: &PIECES,
    broom: BROOM,
};

/// The sleeping dogs room: the cheese room's room, its back wall where the
/// original draws it there (40 rows higher, so a shallower ceiling and a
/// deeper floor); its window, portrait, chairs and
/// lamp each keeping its proportions where the original's is, standing on
/// its floor (the window as wide as the original's, a little taller; the
/// portrait, lamp and chairs as tall; the chairs are the cheese room's, seen
/// from the side, the right one mirrored: a negative width draws a piece
/// right to left). Its dogs and bowls are drawn by `sleeping_dogs`.
pub(super) const DOGS: RoomArt = RoomArt {
    kind: "rooms/sleeping dogs",
    pieces: &[
        (
            include_str!("../../assets/modern/rooms/dogs/room.svg"),
            [-2.19, 0.0, 323.38, 200.0],
        ),
        (
            include_str!("../../assets/modern/rooms/dogs/curtain_window.svg"),
            [39.0, 44.0, 66.0, 39.2],
        ),
        (
            include_str!("../../assets/modern/rooms/dogs/framed_portrait.svg"),
            [248.0, 39.0, 16.0, 18.0],
        ),
        (
            include_str!("../../assets/modern/rooms/dogs/floor_lamp.svg"),
            [269.4, 71.5, 29.2, 64.0],
        ),
        (
            include_str!("../../assets/modern/rooms/cheese/chair.svg"),
            [72.2, 88.0, 33.6, 53.0],
        ),
        (
            include_str!("../../assets/modern/rooms/cheese/chair.svg"),
            [247.8, 88.0, -33.6, 53.0],
        ),
    ],
    broom: BROOM,
};

/// The library: the room as drawn, to the original's layout.
pub(super) const LIBRARY: RoomArt = RoomArt {
    kind: "rooms/library",
    pieces: &[(
        include_str!("../../assets/modern/rooms/library/room.svg"),
        [0.0, 0.0, 320.0, 200.0],
    )],
    broom: BROOM,
};

/// The fishbowl room: the room's page is wider than the world, so its back
/// wall comes out as the original's (its corners, top and floor line) and
/// the page's edges are cut off. The round table the bowl stands on comes
/// out where the original's is. The bowl itself is `fishbowl`'s.
pub(super) const FISHBOWL: RoomArt = RoomArt {
    kind: "rooms/fishbowl",
    pieces: &[
        // the walls, ceiling and floor, with the moonlight from the window
        (
            include_str!("../../assets/modern/rooms/fishbowl/walls.svg"),
            [-18.000, 0.000, 356.000, 200.000],
        ),
        // the shadows: a layer of soft, see-through shapes of their own
        (
            include_str!("../../assets/modern/rooms/fishbowl/shadows.svg"),
            [-18.000, 0.000, 356.000, 200.000],
        ),
        // each of these is one element of the room, cut from the user's Elements.svg and placed by its rectangle: the window and its curtains
        (
            include_str!("../../assets/modern/rooms/fishbowl/window.svg"),
            [124.720, 83.018, 70.825, 28.976],
        ),
        // the cat portrait
        (
            include_str!("../../assets/modern/rooms/fishbowl/picture_cat.svg"),
            [73.353, 89.862, 20.988, 24.719],
        ),
        // the pinned note
        (
            include_str!("../../assets/modern/rooms/fishbowl/picture_note.svg"),
            [99.632, 107.650, 10.810, 13.800],
        ),
        // the house sketch
        (
            include_str!("../../assets/modern/rooms/fishbowl/picture_house.svg"),
            [209.243, 104.247, 10.380, 16.677],
        ),
        // the goldfish tank
        (
            include_str!("../../assets/modern/rooms/fishbowl/picture_fish.svg"),
            [226.187, 92.450, 23.641, 18.694],
        ),
        // the left chair
        (
            include_str!("../../assets/modern/rooms/fishbowl/chair_left.svg"),
            [21.021, 131.909, 34.267, 49.939],
        ),
        // the marble table
        (
            include_str!("../../assets/modern/rooms/fishbowl/coffee_table.svg"),
            [56.567, 139.402, 73.366, 42.473],
        ),
        // the right chair
        (
            include_str!("../../assets/modern/rooms/fishbowl/chair_right.svg"),
            [133.876, 131.641, 31.586, 50.474],
        ),
        // the round table the bowl stands on
        (
            include_str!("../../assets/modern/rooms/fishbowl/pedestal_table.svg"),
            [216.176, 142.514, 39.690, 34.548],
        ),
        // the bowl's shadow and the light it gathers on the round table's top
        (
            include_str!("../../assets/modern/rooms/fishbowl/bowl_shadow.svg"),
            [-18.0, 0.0, 356.0, 200.0],
        ),
        // the lamp's light on the room: screen-blended glow on wall, ceiling and floor
        (
            include_str!("../../assets/modern/rooms/fishbowl/lamp.svg"),
            [-18.000, 0.000, 356.000, 200.000],
        ),
        // the lamp itself, lit
        (
            include_str!("../../assets/modern/rooms/fishbowl/lamp_stand.svg"),
            [271.646, 111.278, 24.637, 64.216],
        ),
        // the glow of the lit shade
        (
            include_str!("../../assets/modern/rooms/fishbowl/lamp_shade.svg"),
            [-18.000, 0.000, 356.000, 200.000],
        ),
    ],
    broom: BROOM,
};

/// The bird cage room by moonlight, its furniture where the original's is.
pub(super) const AVIARY: RoomArt = RoomArt {
    kind: "rooms/bird cage",
    pieces: &[(
        include_str!("../../assets/modern/rooms/aviary/room.svg"),
        [0.0, 0.0, 320.0, 200.0],
    )],
    broom: BROOM,
};

/// The caught mice, shown at the top of the room: a mouse standing, facing
/// out, as wide as the original's.
const CAUGHT: &str = include_str!("../../assets/modern/mouse/mouse_front_standing.svg");
const CAUGHT_WIDTH: f32 = 16.0;

/// The mice peeking out of the holes: the clotheslines' mouse sitting up.
const MOUSE: &str = include_str!("../../assets/modern/mouse/mouse_sitting.svg");
/// The mouse's height, all the way out (world units): the original's is 9
/// rows.
const MOUSE_HEIGHT: f32 = 12.0;
/// The original mouse's height all the way out, in rows: a shorter picture
/// (coming out or going back in) has that share of it out of the hole.
const MOUSE_ROWS: u32 = 9;
/// How fast a mouse comes out of its hole or sinks back in: its whole
/// height in this long.
const MOUSE_SINK: Duration = Duration::from_millis(170);
/// Gone from the room this long, the mice start afresh.
const MICE_FORGOTTEN: Duration = Duration::from_millis(500);

/// A mouse as shown: its hole's lip and middle (world units), how far out
/// it is (0 in, 1 all the way out), and how far out the game has it, and
/// how far above the lip its feet are, all the way out (it bobs).
#[derive(Clone, Copy, Debug)]
struct Peeking {
    lip: f32,
    middle: f32,
    out: f32,
    wanted: f32,
    raised: f32,
}
/// The original broom's sprite, in pixels.
const BROOM_SIZE: (usize, usize) = (16, 30);
/// The broom's sway at each of its animation steps, in degrees.
const BROOM_SWAY: [f32; 4] = [-5.0, 0.0, 5.0, 0.0];

/// The original's black drawn on the room's darks (the mice in the
/// holes) would vanish: it shows in this grey there instead.
const ON_DARK: [u8; 4] = [0x8c, 0x8c, 0x9c, 255];

/// More of the screen changed than this, and the room isn't on it any more
/// (a cutscene drawn over it): the original shows as it is.
const MOST_CHANGED: usize = WIDTH * HEIGHT / 4;

pub(super) struct ArtRoom {
    pieces: Vec<(super::Art, [f32; 4])>,
    broom: super::Art,
    mouse: super::Art,
    caught: super::Art,
    /// The caught mouse at one view's scale (its key).
    caught_raster: Option<(u32, Pixmap)>,
    /// The mouse at one view's scale (its key).
    mouse_raster: Option<(u32, Pixmap)>,
    /// Each of the room's mice as shown, and when they were last drawn.
    peeking: [Option<Peeking>; HOLE_MICE],
    peeked: Option<Instant>,
    /// The room laid on one canvas, for one view (its key and size).
    base: Option<((u32, u32, u32), Vec<u8>)>,
    /// The broom at each sway, for one view (its key).
    brooms: Option<(u32, Vec<Swayed>)>,
    /// The broom art in its sprite's box, and the point it sways about.
    /// Where the broom's page goes from the sprite's box's corner, its size
    /// (world units), and the point it sways about (a share of the page).
    broom_art: ([f32; 4], (f32, f32)),
    /// Which of the original screen's pixels show over the modern room.
    mask: Vec<bool>,
}

fn parse(svg: &str) -> super::Art {
    super::Art::parse(svg, &usvg::Options::default())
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

/// Where the broom drawing `tree` goes: its page as big as its file says
/// (world units), the bottom of its ink standing on the original sprite's
/// bottom, its middle on the sprite's; and the top of its handle, which it
/// sways about, as a share of the page.
fn broom_layout(tree: &super::Art) -> ([f32; 4], (f32, f32)) {
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let ink = tree
        .root()
        .abs_stroke_bounding_box()
        .unwrap_or_else(|| usvg::Rect::from_xywh(0.0, 0.0, w, h).expect("a page"));
    let sprite = (BROOM_SIZE.0 as f32, BROOM_SIZE.1 as f32);
    let rect = [
        sprite.0 / 2.0 - (ink.x() + ink.width() / 2.0),
        sprite.1 - ink.bottom(),
        w,
        h,
    ];
    (rect, handle_top(tree).unwrap_or((0.5, 0.0)))
}

/// The top of `tree`'s ink, as a share of its page: where its topmost rows
/// of ink are, across, and how far down.
fn handle_top(tree: &super::Art) -> Option<(f32, f32)> {
    // Rasterised a few pixels to the page unit, which is plenty to find it.
    let size = tree.size();
    let scale = 64.0 / size.height();
    let p = super::rasterise(tree, scale, false)?;
    let w = p.width() as usize;
    let rows: Vec<&[u8]> = p.data().chunks_exact(w * 4).collect();
    let top = rows
        .iter()
        .position(|r| r.chunks_exact(4).any(|px| px[3] > 128))?;
    // The ink in the first two rows down from there.
    let (mut sum, mut n) = (0.0, 0.0);
    for row in rows.iter().skip(top).take(2) {
        for (x, px) in row.chunks_exact(4).enumerate() {
            if px[3] > 128 {
                sum += x as f32;
                n += 1.0;
            }
        }
    }
    Some((
        (sum / n + 0.5) / p.width() as f32,
        (top as f32 + 0.5) / p.height() as f32,
    ))
}

/// Where the byte at `offset` of the screen is, in pixels.
fn at(offset: usize) -> (usize, usize) {
    let in_plane = offset % PLANE_OFFSET;
    (
        in_plane % BYTES_PER_LINE * 4,
        in_plane / BYTES_PER_LINE * 2 + usize::from(offset >= PLANE_OFFSET),
    )
}

impl ArtRoom {
    pub(super) fn new(art: &RoomArt) -> Self {
        let parse = |svg| parse(svg).of(art.kind);
        let broom = parse(art.broom);
        Self {
            pieces: art.pieces.iter().map(|&(svg, r)| (parse(svg), r)).collect(),
            broom_art: broom_layout(&broom),
            broom,
            mouse: parse(MOUSE),
            caught: parse(CAUGHT),
            caught_raster: None,
            mouse_raster: None,
            peeking: [None; HOLE_MICE],
            peeked: None,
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
            let (rect, pivot) = self.broom_art;
            // Room around the page for the sway.
            let margin = rect[3] * 0.15;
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
                    local.x(margin + pivot.0 * rect[2]),
                    local.y(margin + pivot.1 * rect[3]),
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

    /// Where the broom's bristles rest (pixels down), for drawing it in
    /// depth order: its sprite's bottom.
    pub(super) fn broom_feet(broom: Option<(usize, usize)>) -> Option<u32> {
        broom.map(|(offset, _)| (at(offset).1 + BROOM_SIZE.1) as u32)
    }

    /// Draw the broom (`broom`: the byte its sprite starts at, and its step)
    /// into `out`, the canvas of `view`.
    pub(super) fn draw_broom(
        &mut self,
        out: &mut [u8],
        view: &View,
        broom: Option<(usize, usize)>,
    ) {
        let Some((offset, step)) = broom else {
            return;
        };
        let (bx, by) = at(offset);
        let Some(brooms) = self.brooms(view) else {
            return;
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

    /// Draw the mice the cat caught (`caught`, where the original shows
    /// each) into `out`, the canvas of `view`.
    pub(super) fn draw_caught(&mut self, out: &mut [u8], view: &View, caught: &[Rect]) {
        if caught.is_empty() {
            return;
        }
        let key = view.key();
        if !matches!(&self.caught_raster, Some((k, _)) if *k == key) {
            let scale = CAUGHT_WIDTH / self.caught.size().width() * view.scale;
            let Some(p) = super::rasterise(&self.caught, scale, false) else {
                return;
            };
            self.caught_raster = Some((key, p));
        }
        let Some((_, p)) = &self.caught_raster else {
            return;
        };
        for at in caught {
            let x = view.x(at.x as f32 + at.w as f32 / 2.0) - p.width() as f32 / 2.0;
            let y = view.y(at.y as f32 + at.h as f32 / 2.0) - p.height() as f32 / 2.0;
            super::blend(out, view.width, p, x.round() as i32, y.round() as i32);
        }
    }

    /// Whether a mouse is still coming out of its hole or sinking back in.
    pub(super) fn animating(&self) -> bool {
        self.peeking
            .iter()
            .flatten()
            .any(|p| (p.out - p.wanted).abs() > f32::EPSILON)
    }

    /// Draw the mice peeking out of their holes into `out`, the canvas of
    /// `view`, as the game has them (`mice`) at `now`. A mouse comes out of
    /// its hole and sinks back into it smoothly, below its lip: the
    /// original's shorter pictures say how far out it is.
    pub(super) fn draw_mice(
        &mut self,
        out: &mut [u8],
        view: &View,
        mice: &[HoleMouse],
        now: Instant,
    ) {
        let dt = self
            .peeked
            .map_or(Duration::ZERO, |t| now.duration_since(t));
        self.peeked = Some(now);
        if dt > MICE_FORGOTTEN {
            self.peeking = [None; HOLE_MICE];
        }
        for (i, shown) in self.peeking.iter_mut().enumerate() {
            match mice.iter().find(|m| m.index == i) {
                Some(m) => {
                    let ink = m.ink;
                    let lip = m.lip as f32;
                    let wanted = (ink.h as f32 / MOUSE_ROWS as f32).min(1.0);
                    let raised = if ink.h >= MOUSE_ROWS {
                        (m.lip as f32 - (ink.y + ink.h) as f32).max(0.0)
                    } else {
                        0.0
                    };
                    let middle = ink.x as f32 + ink.w as f32 / 2.0;
                    let p = shown.get_or_insert(Peeking {
                        lip,
                        middle,
                        out: 0.0,
                        wanted,
                        raised,
                    });
                    if (p.lip, p.middle) != (lip, middle) {
                        // Another hole: it starts from inside it.
                        *p = Peeking { out: 0.0, ..*p };
                    }
                    *p = Peeking {
                        lip,
                        middle,
                        wanted,
                        raised,
                        ..*p
                    };
                }
                None => {
                    if let Some(p) = shown {
                        p.wanted = 0.0;
                    }
                }
            }
            if let Some(p) = shown {
                let step = dt.as_secs_f32() / MOUSE_SINK.as_secs_f32();
                p.out = if p.out < p.wanted {
                    (p.out + step).min(p.wanted)
                } else {
                    (p.out - step).max(p.wanted)
                };
                if p.out <= 0.0 && p.wanted <= 0.0 {
                    *shown = None;
                }
            }
        }
        if self.peeking.iter().all(Option::is_none) {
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
        let Some((_, pixmap)) = &self.mouse_raster else {
            return;
        };
        for p in self.peeking.iter().flatten() {
            // Its feet on the lip all the way out (a little above as it
            // bobs); further in, lower, and hidden below the lip.
            let feet = p.lip - p.raised * p.out;
            let top = feet - p.out * MOUSE_HEIGHT;
            let x = view.x(p.middle) - pixmap.width() as f32 / 2.0;
            let y = view.y(top).round();
            let rows = ((view.y(p.lip).round() - y).max(0.0) as u32).min(pixmap.height());
            if let Some(shown) = top_rows(pixmap, rows) {
                super::blend(out, view.width, &shown, x.round() as i32, y as i32);
            }
        }
    }

    /// Draw the room into `out`, the canvas of `view`: `frame` is what the
    /// game shows now (its screen without the cat, where the modern look
    /// draws it, its broom and the cat diving), `image` the screen as the
    /// room was drawn, `small` the screen now in colour. False if the room
    /// isn't on the screen.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        frame: &ModernFrame,
        (image, small): (&[u8], &[u8]),
        with_broom: bool,
        replaced: impl Iterator<Item = Rect>,
    ) -> bool {
        let (vram, broom, dive) = (&frame.vram[..], frame.broom, frame.dive.as_ref());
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

        // The original's pictures of the cat diving, and of the mice it
        // caught, and whatever else (`replaced`): the modern look draws its
        // own.
        let caught = frame.caught.iter().copied();
        for hole in dive
            .iter()
            .flat_map(|d| [d.from, d.to])
            .chain(caught)
            .chain(replaced)
        {
            for y in hole.y as usize..((hole.y + hole.h) as usize).min(HEIGHT) {
                for x in hole.x as usize..((hole.x + hole.w) as usize).min(WIDTH) {
                    self.mask[y * WIDTH + x] = false;
                }
            }
        }

        let key = (view.key(), view.width, view.height);
        if !matches!(&self.base, Some((k, _)) if *k == key) {
            // Kept in the picture cache: the room's pieces, where they go,
            // on this canvas.
            let mut cached = super::cache::Key::new()
                .text("room")
                .whole(u64::from(view.width))
                .whole(u64::from(view.height))
                .number(view.scale)
                .number(view.left)
                .number(view.top);
            for (tree, rect) in &self.pieces {
                cached = cached.key(tree.key());
                for v in rect {
                    cached = cached.number(*v);
                }
            }
            let pieces = &self.pieces;
            let Some(canvas) = super::cache::picture(cached, || {
                let mut canvas = Pixmap::new(view.width, view.height)?;
                canvas.fill(resvg::tiny_skia::Color::BLACK);
                for (tree, rect) in pieces {
                    render(tree, *rect, view, (0.0, 0.0), None, &mut canvas);
                }
                Some(canvas)
            }) else {
                return false;
            };
            self.base = Some((key, canvas.take()));
        }
        let Some((_, base)) = &self.base else {
            return false;
        };
        out.copy_from_slice(base);

        if with_broom {
            self.draw_broom(out, view, broom);
        }

        // The original screen over it where it changed; black around the
        // world. Black drawn on the room's darks shows grey.
        let mask = &self.mask;
        super::overlay_on_dark(out, view, |sy, sx| {
            if !mask[sy * WIDTH + sx] {
                return None;
            }
            let at = (sy * WIDTH + sx) * 4;
            let c = [small[at], small[at + 1], small[at + 2], small[at + 3]];
            Some((c, (c[..3] == [0, 0, 0]).then_some(ON_DARK)))
        });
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
        let room = ArtRoom::new(&CHEESE);
        assert_eq!(room.pieces.len(), PIECES.len());
        let room = ArtRoom::new(&DOGS);
        assert_eq!(room.pieces.len(), DOGS.pieces.len());
    }
}
