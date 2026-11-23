//! The modern look: the game's own screen, scaled up, with vector art drawn
//! over it in place of the original sprites. So far only the alley cat has
//! art; everything else is still the original screen.
//!
//! Everything is placed in world units, the game's 320×200 for now, and
//! drawn at whatever size the window is: the world is fitted to the window
//! at any scale, not whole multiples. Art is SVG, rasterised once per frame
//! and scale into a pixmap; drawing a frame of the game only copies pixmaps.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::Instant;

use log::{info, warn};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use crate::cga::cga_emu::{HEIGHT, ModernFrame, WIDTH, convert_cga_to_rgba};
use crate::scene::{CatInfo, CatPose, Rect};

mod cat;
mod motion;
mod title;

use motion::{Motion, Point};

/// World units per unit of the cat art. Every piece of art is drawn at this
/// one scale: each SVG's width and height already size its cat to match the
/// others (`tools/normalize_cat_art.py`), the walking cat's body as long as
/// the original sprite's.
const CAT_SCALE: f32 = 0.108;

/// From the game's x to the middle of the original cat, in world units.
const CAT_CENTRE: f32 = 11.0;

/// How far a leaping cat tilts, nose up and nose down, in degrees.
const MAX_CLIMB: f32 = 50.0;
const MAX_DIVE: f32 = 40.0;
/// How quickly the tilt follows the direction of the leap, per frame drawn.
const TILT_EASE: f32 = 0.3;

/// The world as the window shows it: fitted inside, centred, at whatever
/// scale fits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    /// The canvas, in screen pixels: the window's size.
    pub width: u32,
    pub height: u32,
    /// Screen pixels per world unit.
    pub scale: f32,
    /// Where the world's corner lands on the canvas.
    pub left: f32,
    pub top: f32,
}

impl View {
    /// The world fitted to a window of this size.
    pub fn fit(width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let scale = (width as f32 / WIDTH as f32).min(height as f32 / HEIGHT as f32);
        View {
            width,
            height,
            scale,
            left: ((width as f32 - WIDTH as f32 * scale) / 2.0).floor(),
            top: ((height as f32 - HEIGHT as f32 * scale) / 2.0).floor(),
        }
    }

    fn x(&self, world: f32) -> f32 {
        self.left + world * self.scale
    }

    fn y(&self, world: f32) -> f32 {
        self.top + world * self.scale
    }

    /// The scale, to a thousandth, as a cache key.
    fn key(&self) -> u32 {
        (self.scale * 1000.0).round() as u32
    }
}

/// A piece of art and the way it's drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    art: usize,
    flip: bool,
    /// Screen pixels per world unit, in thousandths.
    scale: u32,
}

pub struct ModernRenderer {
    art: Vec<usvg::Tree>,
    title: title::Title,
    cache: HashMap<Key, Pixmap>,
    /// The original screen at its own size.
    small: Vec<u8>,
    /// Where the cat is drawn, between the game's steps.
    motion: Option<(CatPose, Motion)>,
    /// Where in its stride the cat is, in radians, and the ground covered
    /// when it was last drawn.
    stride: f32,
    walked: f32,
    /// How far the leaping cat is tilted, in degrees, nose up positive.
    tilt: f32,
    /// Since when the cat has been standing still, and its idle animations.
    standing_since: Option<Instant>,
    idler: cat::Idler,
    /// The cat's pose when last drawn, and since when a falling cat that
    /// didn't jump (it dropped or was knocked off) has been tumbling.
    last_pose: Option<CatPose>,
    tumbling_since: Option<Instant>,
    last_drawn: Option<(f32, f32)>,
    /// The way the cat last moved, which it keeps facing when it stops.
    facing_left: bool,
}

impl Default for ModernRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ModernRenderer {
    pub fn new() -> Self {
        let options = usvg::Options::default();
        let art = cat::FRAMES
            .iter()
            .map(|(name, svg)| {
                usvg::Tree::from_str(svg, &options)
                    .unwrap_or_else(|e| panic!("cat art {name} doesn't parse: {e}"))
            })
            .collect();
        info!("modern look: {} pieces of art loaded", cat::FRAMES.len());
        Self {
            art,
            title: title::Title::new(),
            cache: HashMap::new(),
            small: vec![0; WIDTH * HEIGHT * 4],
            motion: None,
            stride: 0.0,
            walked: 0.0,
            tilt: 0.0,
            standing_since: None,
            idler: cat::Idler::new(1),
            last_pose: None,
            tumbling_since: None,
            last_drawn: None,
            facing_left: false,
        }
    }

    /// Whether something is still moving between the game's steps, so the
    /// window should keep drawing.
    pub fn animating(&self) -> bool {
        // A standing cat sits down to wash after a while: keep drawing.
        self.standing_since.is_some()
            || self
                .motion
                .as_ref()
                .is_some_and(|(_, m)| m.moving(Instant::now()))
    }

    /// Rasterise every piece of art for `view`, so drawing never waits for
    /// it.
    pub fn prepare(&mut self, view: &View) {
        for art in 0..cat::FRAMES.len() {
            for flip in [false, true] {
                self.art_pixmap(art, flip, view);
            }
        }
        self.title.prepare(view);
    }

    /// Where the cat was last drawn, in world units, for checking motion.
    pub fn cat_drawn_at(&self) -> Option<(f32, f32)> {
        self.last_drawn
    }

    /// Where in its stride the walking cat is, in radians.
    pub fn stride(&self) -> f32 {
        self.stride
    }

    /// Draw `frame` into `out`, the canvas of `view`.
    pub fn render(&mut self, frame: &ModernFrame, out: &mut [u8], view: &View) {
        convert_cga_to_rgba(
            &frame.vram[..],
            &mut self.small,
            frame.palette,
            frame.background,
        );
        if frame.title {
            self.title.draw(&frame.vram[..], &self.small, out, view);
        } else {
            stretch(&self.small, out, view);
        }

        match frame.cat {
            Some((cat, rect)) => {
                self.draw_cat(out, view, cat, rect, Instant::now());
            }
            // The cat isn't shown (a room without its art, a cutscene): it
            // starts afresh when it's back. A standing cat keeps its idle
            // timer, so a frame without it doesn't restart the washing.
            None => self.motion = None,
        }
    }

    fn draw_cat(
        &mut self,
        out: &mut [u8],
        view: &View,
        cat: CatInfo,
        rect: Rect,
        now: Instant,
    ) -> Option<()> {
        // Across, follow the game's own position, which moves evenly; the
        // original sprites sit at different offsets in their frames, so
        // their pixels wobble. Up and down, the art hangs from the sprite's
        // top, leaps about its middle and otherwise stands on its bottom.
        let anchor = Point {
            x: cat.x as f32 + CAT_CENTRE,
            y: match cat.pose {
                CatPose::Hang => rect.y as f32,
                CatPose::Jump | CatPose::Fall => rect.y as f32 + rect.h as f32 / 2.0,
                CatPose::Walk | CatPose::Stand => (rect.y + rect.h) as f32,
            },
        };
        match &mut self.motion {
            Some((pose, m)) => {
                m.report(anchor, false, now);
                *pose = cat.pose;
            }
            None => {
                self.motion = Some((cat.pose, Motion::new(anchor, now)));
                self.walked = 0.0;
            }
        }
        let motion = &mut self.motion.as_mut().expect("just set").1;
        let at = motion.draw_at(now);
        self.last_drawn = Some((at.x, at.y));
        let heading = motion.heading();

        // The stride advances with the ground covered, at the length of the
        // gait for the cat's speed.
        let length = if cat::running(cat) {
            cat::RUN_STRIDE
        } else {
            cat::WALK_STRIDE
        };
        let covered = motion.walked() - self.walked;
        self.walked = motion.walked();
        self.stride = (self.stride + covered / length * TAU) % TAU;

        if let Some(left) = cat.facing_left {
            self.facing_left = left;
        }
        let flip = self.facing_left;

        // How long the cat has stood still, for its idle animations; each
        // stop picks them afresh.
        let standing = if cat.pose == CatPose::Stand {
            let since = *self.standing_since.get_or_insert_with(|| {
                self.idler = cat::Idler::new(seed_from_clock());
                now
            });
            now.duration_since(since).as_secs_f32()
        } else {
            self.standing_since = None;
            0.0
        };
        // A fall that doesn't follow a jump is a tumble.
        if cat.pose == CatPose::Fall {
            if self.tumbling_since.is_none()
                && self.last_pose != Some(CatPose::Jump)
                && self.last_pose != Some(CatPose::Fall)
            {
                self.tumbling_since = Some(now);
            }
        } else {
            self.tumbling_since = None;
        }
        self.last_pose = Some(cat.pose);
        let tumbling = self
            .tumbling_since
            .map(|t| now.duration_since(t).as_secs_f32());

        let (sx, sy) = (view.x(at.x), view.y(at.y));
        let (pixmap, x, y) = match cat.pose {
            CatPose::Jump | CatPose::Fall => {
                // Point the leap where the cat is going.
                let target = if heading.x.abs() + heading.y.abs() < 1.0 {
                    self.tilt
                } else {
                    (-heading.y)
                        .atan2(heading.x.abs())
                        .to_degrees()
                        .clamp(-MAX_DIVE, MAX_CLIMB)
                };
                self.tilt += (target - self.tilt) * TILT_EASE;
                let angle = if flip { self.tilt } else { -self.tilt };
                let art = cat::frame_for(
                    cat,
                    cat::Moment {
                        stride: self.stride,
                        standing,
                        idler: &mut self.idler,
                        tumbling,
                    },
                );
                let p = rotated(self.art_pixmap(art, flip, view)?, angle)?;
                let x = sx.round() as i32 - p.width() as i32 / 2;
                let y = sy.round() as i32 - p.height() as i32 / 2;
                (p, x, y)
            }
            CatPose::Walk | CatPose::Hang | CatPose::Stand => {
                self.tilt = 0.0;
                let art = cat::frame_for(
                    cat,
                    cat::Moment {
                        stride: self.stride,
                        standing,
                        idler: &mut self.idler,
                        tumbling,
                    },
                );
                let p = self.art_pixmap(art, flip, view)?.clone();
                let x = sx.round() as i32 - p.width() as i32 / 2;
                let y = match cat.pose {
                    CatPose::Hang => sy.round() as i32,
                    _ => sy.round() as i32 - p.height() as i32,
                };
                (p, x, y)
            }
        };
        blend(out, view.width, &pixmap, x, y);
        Some(())
    }

    fn art_pixmap(&mut self, art: usize, flip: bool, view: &View) -> Option<&Pixmap> {
        let key = Key {
            art,
            flip,
            scale: view.key(),
        };
        if !self.cache.contains_key(&key) {
            let units = CAT_SCALE * view.scale;
            let Some(p) = rasterise(&self.art[art], units, flip) else {
                warn!("cat art {art} didn't rasterise");
                return None;
            };
            self.cache.insert(key, p);
        }
        self.cache.get(&key)
    }
}

/// A seed for the idle animations' picks, from the clock.
fn seed_from_clock() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos())
}

/// `pixmap` turned `degrees` clockwise about its centre, on a canvas big
/// enough to hold it.
fn rotated(pixmap: &Pixmap, degrees: f32) -> Option<Pixmap> {
    let (w, h) = (pixmap.width() as f32, pixmap.height() as f32);
    let side = (w * w + h * h).sqrt().ceil() as u32;
    let mut out = Pixmap::new(side, side)?;
    let c = side as f32 / 2.0;
    let t = Transform::from_translate(c - w / 2.0, c - h / 2.0)
        .post_concat(Transform::from_rotate_at(degrees, c, c));
    let paint = resvg::tiny_skia::PixmapPaint {
        quality: resvg::tiny_skia::FilterQuality::Bilinear,
        ..Default::default()
    };
    out.draw_pixmap(0, 0, pixmap.as_ref(), &paint, t, None);
    Some(out)
}

fn rasterise(tree: &usvg::Tree, scale: f32, flip: bool) -> Option<Pixmap> {
    let size = tree.size();
    let w = (size.width() * scale).ceil() as u32;
    let h = (size.height() * scale).ceil() as u32;
    let mut pixmap = Pixmap::new(w.max(1), h.max(1))?;
    let transform = if flip {
        Transform::from_row(-scale, 0.0, 0.0, scale, w as f32, 0.0)
    } else {
        Transform::from_scale(scale, scale)
    };
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
}

/// The original screen stretched over the view's world, nearest pixel; the
/// canvas outside it is black.
fn stretch(src: &[u8], dst: &mut [u8], view: &View) {
    let w = view.width as usize;
    // The source column of each canvas column, if it's inside the world.
    let columns: Vec<Option<usize>> = (0..w)
        .map(|x| {
            let world = (x as f32 + 0.5 - view.left) / view.scale;
            (0.0..WIDTH as f32)
                .contains(&world)
                .then_some(world as usize)
        })
        .collect();
    for (y, row) in dst.chunks_exact_mut(w * 4).enumerate() {
        let world = (y as f32 + 0.5 - view.top) / view.scale;
        if !(0.0..HEIGHT as f32).contains(&world) {
            row.fill(0);
            continue;
        }
        let src_row = &src[world as usize * WIDTH * 4..][..WIDTH * 4];
        for (px, column) in row.chunks_exact_mut(4).zip(&columns) {
            match column {
                Some(c) => px.copy_from_slice(&src_row[c * 4..c * 4 + 4]),
                None => px.copy_from_slice(&[0, 0, 0, 255]),
            }
        }
    }
}

/// Draw a premultiplied pixmap over an opaque RGBA canvas.
fn blend(dst: &mut [u8], dst_w: u32, src: &Pixmap, x: i32, y: i32) {
    let dst_h = (dst.len() / 4) as u32 / dst_w;
    let data = src.data();
    for sy in 0..src.height() as i32 {
        let dy = y + sy;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        for sx in 0..src.width() as i32 {
            let dx = x + sx;
            if dx < 0 || dx >= dst_w as i32 {
                continue;
            }
            let s = ((sy as u32 * src.width() + sx as u32) * 4) as usize;
            let a = u32::from(data[s + 3]);
            if a == 0 {
                continue;
            }
            let d = ((dy as u32 * dst_w + dx as u32) * 4) as usize;
            for c in 0..3 {
                let under = u32::from(dst[d + c]);
                dst[d + c] = (u32::from(data[s + c]) + under * (255 - a) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_art_parses_and_rasterises() {
        let r = ModernRenderer::new();
        for (i, tree) in r.art.iter().enumerate() {
            let p = rasterise(tree, CAT_SCALE * 3.0, i % 2 == 0).expect("pixmap");
            assert!(
                p.data().chunks_exact(4).any(|px| px[3] > 0),
                "art {i} is empty"
            );
        }
    }

    #[test]
    #[ignore = "timing only"]
    fn time_loading() {
        let t = std::time::Instant::now();
        let mut r = ModernRenderer::new();
        eprintln!("parse: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        r.prepare(&View::fit(960, 600));
        eprintln!("rasterise at x3, both ways: {:?}", t.elapsed());
    }

    #[test]
    fn stretch_fills_the_view() {
        let mut src = vec![0u8; WIDTH * HEIGHT * 4];
        src[4..8].copy_from_slice(&[1, 2, 3, 255]);
        let view = View::fit(640, 400);
        let mut dst = vec![9u8; 640 * 400 * 4];
        stretch(&src, &mut dst, &view);
        for (x, y) in [(2, 0), (3, 0), (2, 1), (3, 1)] {
            assert_eq!(&dst[(y * 640 + x) * 4..][..4], &[1, 2, 3, 255]);
        }
        assert_eq!(&dst[(640 + 1) * 4..][..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn the_world_fits_any_window() {
        // Exact fit.
        let v = View::fit(1280, 800);
        assert_eq!((v.scale, v.left, v.top), (4.0, 0.0, 0.0));
        // Wider than the world: bars left and right, any scale.
        let v = View::fit(1920, 1080);
        assert_eq!(v.scale, 5.4);
        assert_eq!((v.left, v.top), (96.0, 0.0));
        // Taller: bars above and below.
        let v = View::fit(1000, 900);
        assert_eq!((v.scale, v.left), (3.125, 0.0));
        assert_eq!(v.top, 137.0);
    }
}

#[cfg(test)]
mod size_probe {
    use super::*;

    /// Opaque area of each piece of art as drawn, in world units squared.
    #[test]
    #[ignore = "measurement only"]
    fn art_areas() {
        let mut r = ModernRenderer::new();
        let view = View::fit(3200, 2000);
        for art in 0..cat::FRAMES.len() {
            let p = r.art_pixmap(art, false, &view).expect("pixmap").clone();
            let alpha: f32 = p
                .data()
                .chunks_exact(4)
                .map(|px| px[3] as f32 / 255.0)
                .sum();
            // Rows that hold any ink, from the bottom: the drawn height.
            let w = p.width() as usize;
            let rows: Vec<usize> = p
                .data()
                .chunks_exact(w * 4)
                .enumerate()
                .filter(|(_, row)| row.chunks_exact(4).any(|px| px[3] > 128))
                .map(|(i, _)| i)
                .collect();
            let h = (rows.last().unwrap() - rows[0] + 1) as f32 / view.scale;
            eprintln!(
                "{:40} area {:6.1} height {:5.1} width {:5.1}",
                cat::FRAMES[art].0,
                alpha / (view.scale * view.scale),
                h,
                p.width() as f32 / view.scale
            );
        }
    }
}
