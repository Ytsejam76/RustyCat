//! Cupid's room in the modern look: the floors' hearts, red where the cat
//! can stand and broken where it falls through, from the hearts in
//! `assets/modern/rooms/cupid/hearts` (their page sizes are game pixels). Each tile keeps
//! one red heart and one broken heart of the four of each; when an arrow
//! turns a tile over, its heart fades from the one to the other.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::{Art, View};
use crate::scene::HeartTile;

const RED: [&str; 4] = [
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_red_1.svg"),
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_red_2.svg"),
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_red_3.svg"),
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_red_4.svg"),
];
const BROKEN: [&str; 4] = [
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_broken_1.svg"),
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_broken_2.svg"),
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_broken_3.svg"),
    include_str!("../../assets/modern/rooms/cupid/hearts/heart_broken_4.svg"),
];

/// How long a heart takes to fade from whole to broken, or back.
const FADE: Duration = Duration::from_millis(400);
/// The game's tile: 16 pixels across (the heart centred on it); the heart's
/// ink starts at its top, where the cat stands.
const TILE_WIDTH: f32 = 16.0;

/// A heart drawn at a size: its picture and where its ink's top middle is
/// in it, in pixels.
struct Picture {
    pixmap: Pixmap,
    anchor: (f32, f32),
}

/// What a tile shows: whole or broken, and what it showed before while it
/// is still fading from it.
struct Shown {
    solid: bool,
    since: Option<Instant>,
}

pub(super) struct Hearts {
    /// The red hearts and the broken ones.
    art: [Vec<Art>; 2],
    /// Drawn for a view (its key): red, then broken.
    pictures: Option<(u32, [Vec<Picture>; 2])>,
    shown: HashMap<(u32, u32), Shown>,
}

impl Hearts {
    pub(super) fn new(options: &usvg::Options) -> Self {
        let parse = |svgs: &[&str]| -> Vec<Art> {
            svgs.iter()
                .filter_map(|s| {
                    Art::parse(s, options)
                        .map_err(|e| log::warn!("a heart won't load: {e}"))
                        .ok()
                })
                .collect()
        };
        Self {
            art: [parse(&RED), parse(&BROKEN)],
            pictures: None,
            shown: HashMap::new(),
        }
    }

    fn pictures(&mut self, view: &View) -> Option<&[Vec<Picture>; 2]> {
        let key = view.key();
        if !matches!(&self.pictures, Some((k, _)) if *k == key) {
            let draw = |arts: &Vec<Art>| -> Vec<Picture> {
                arts.iter()
                    .filter_map(|art| {
                        let pixmap = super::rasterise(art, view.scale, false)?;
                        let size = art.size();
                        let ink = art.root().abs_stroke_bounding_box().unwrap_or_else(|| {
                            usvg::Rect::from_xywh(0.0, 0.0, size.width(), size.height())
                                .expect("a page")
                        });
                        let anchor = (
                            (ink.x() + ink.width() / 2.0) * view.scale,
                            ink.y() * view.scale,
                        );
                        Some(Picture { pixmap, anchor })
                    })
                    .collect()
            };
            self.pictures = Some((key, [draw(&self.art[0]), draw(&self.art[1])]));
        }
        self.pictures
            .as_ref()
            .map(|(_, p)| p)
            .filter(|p| !p[0].is_empty() && !p[1].is_empty())
    }

    /// Draw `hearts` (the game's tiles on the screen) into `out`, the
    /// canvas of `view`, at `now`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, hearts: &[HeartTile], now: Instant) {
        if hearts.is_empty() {
            // Out of the room: back in, the floors are new.
            self.shown.clear();
            return;
        }
        for h in hearts {
            let shown = self.shown.entry((h.x, h.y)).or_insert(Shown {
                solid: h.solid,
                since: None,
            });
            if shown.solid != h.solid {
                shown.solid = h.solid;
                shown.since = Some(now);
            }
        }
        let shown = std::mem::take(&mut self.shown);
        if let Some(pictures) = self.pictures(view) {
            for h in hearts {
                let Some(s) = shown.get(&(h.x, h.y)) else {
                    continue;
                };
                let pick = |solid: bool| {
                    let kind = &pictures[usize::from(!solid)];
                    &kind[variant(h, solid) % kind.len()]
                };
                let place = |p: &Picture| {
                    (
                        (view.x(h.x as f32 + TILE_WIDTH / 2.0) - p.anchor.0).round() as i32,
                        (view.y(h.y as f32) - p.anchor.1).round() as i32,
                    )
                };
                let now_p = pick(s.solid);
                let faded = s
                    .since
                    .map(|t| now.saturating_duration_since(t).as_secs_f32() / FADE.as_secs_f32())
                    .filter(|&t| t < 1.0);
                match faded {
                    Some(t) => {
                        let was = pick(!s.solid);
                        let (a, b) = (place(was), place(now_p));
                        cross_fade(out, view.width, (&was.pixmap, a), (&now_p.pixmap, b), t);
                    }
                    None => {
                        let (x, y) = place(now_p);
                        super::blend(out, view.width, &now_p.pixmap, x, y);
                    }
                }
            }
        }
        self.shown = shown;
        for s in self.shown.values_mut() {
            if s.since
                .is_some_and(|t| now.saturating_duration_since(t) >= FADE)
            {
                s.since = None;
            }
        }
    }
}

/// Which of the four hearts of a kind a tile keeps: its own, mixed from
/// where it is.
fn variant(h: &HeartTile, solid: bool) -> usize {
    let n = (h.x.wrapping_mul(0x9E37_79B1) ^ h.y.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(u32::from(solid).wrapping_mul(0xC2B2_AE35));
    ((n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D) >> 28) as usize
}

/// Draw `from` (at its place) turning into `to` (at its place), `t` of the
/// way (0 to 1), over `out` (`out_w` wide): the two pictures mixed pixel by
/// pixel, then laid on.
pub(super) fn cross_fade(
    out: &mut [u8],
    out_w: u32,
    (from, (fx, fy)): (&Pixmap, (i32, i32)),
    (to, (tx, ty)): (&Pixmap, (i32, i32)),
    t: f32,
) {
    let (x0, y0) = (fx.min(tx), fy.min(ty));
    let x1 = (fx + from.width() as i32).max(tx + to.width() as i32);
    let y1 = (fy + from.height() as i32).max(ty + to.height() as i32);
    let Some(mut mix) = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32) else {
        return;
    };
    let w = mix.width() as i32;
    let px = |p: &Pixmap, (px, py): (i32, i32), x: i32, y: i32| -> [f32; 4] {
        let (sx, sy) = (x - px, y - py);
        if sx < 0 || sy < 0 || sx >= p.width() as i32 || sy >= p.height() as i32 {
            return [0.0; 4];
        }
        let i = ((sy * p.width() as i32 + sx) * 4) as usize;
        let d = &p.data()[i..i + 4];
        [d[0], d[1], d[2], d[3]].map(f32::from)
    };
    let data = mix.data_mut();
    for y in 0..(y1 - y0) {
        for x in 0..w {
            let a = px(from, (fx - x0, fy - y0), x, y);
            let b = px(to, (tx - x0, ty - y0), x, y);
            let i = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                data[i + c] = (a[c] + (b[c] - a[c]) * t).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    super::blend(out, out_w, &mix, x0, y0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_heart_loads() {
        let hearts = Hearts::new(&usvg::Options::default());
        assert_eq!(hearts.art[0].len(), 4);
        assert_eq!(hearts.art[1].len(), 4);
        // Sized in game pixels: about a tile across.
        for art in hearts.art.iter().flatten() {
            let w = art.size().width();
            assert!((12.0..=TILE_WIDTH).contains(&w), "{w}");
        }
    }

    #[test]
    fn a_turned_heart_fades() {
        let mut hearts = Hearts::new(&usvg::Options::default());
        let view = View::fit(640, 400);
        let mut out = vec![0u8; 640 * 400 * 4];
        let t0 = Instant::now();
        let tile = |solid| HeartTile {
            x: 32,
            y: 40,
            solid,
        };
        hearts.draw(&mut out, &view, &[tile(true)], t0);
        assert!(hearts.shown[&(32, 40)].since.is_none(), "no fade coming in");
        hearts.draw(&mut out, &view, &[tile(false)], t0);
        assert!(hearts.shown[&(32, 40)].since.is_some(), "fading");
        hearts.draw(&mut out, &view, &[tile(false)], t0 + FADE);
        assert!(hearts.shown[&(32, 40)].since.is_none(), "faded");
        hearts.draw(&mut out, &view, &[], t0 + FADE);
        assert!(hearts.shown.is_empty(), "out of the room");
    }

    #[test]
    fn variants_are_spread() {
        let mut seen = [0; 4];
        for x in 0..16 {
            for y in 0..7 {
                let h = HeartTile {
                    x: 32 + 16 * x,
                    y: 40 + 24 * y,
                    solid: true,
                };
                seen[variant(&h, true) % 4] += 1;
            }
        }
        assert!(seen.iter().all(|&n| n > 10), "{seen:?}");
    }
}
