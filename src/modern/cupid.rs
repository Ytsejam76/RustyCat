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
use crate::scene::{FlyingArrow, HeartTile};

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

/// How long a heart takes to crack, then to fade away broken, and to come
/// back mended.
const BREAK: Duration = Duration::from_millis(300);
const VANISH: Duration = Duration::from_millis(3000);
const MEND: Duration = Duration::from_millis(150);
/// The game's tile: 16 pixels across (the heart centred on it); the heart's
/// ink starts at its top, where the cat stands.
const TILE_WIDTH: f32 = 16.0;

/// A heart drawn at a size: its picture and where its ink's top middle is
/// in it, in pixels.
struct Picture {
    pixmap: Pixmap,
    anchor: (f32, f32),
}

/// What a tile shows: whole or broken since a moment, from how much of
/// the red heart and of the broken one it showed then (0 to 1).
struct Shown {
    solid: bool,
    since: Instant,
    from: (f32, f32),
}

impl Shown {
    /// How much of the red heart and of the broken one it shows at `now`.
    fn opacities(&self, now: Instant) -> (f32, f32) {
        let t = now.saturating_duration_since(self.since).as_secs_f32();
        let (red, broken) = self.from;
        if self.solid {
            let m = (t / MEND.as_secs_f32()).min(1.0);
            (red + (1.0 - red) * m, broken * (1.0 - m))
        } else {
            let b = (t / BREAK.as_secs_f32()).min(1.0);
            let v = ((t - BREAK.as_secs_f32()) / VANISH.as_secs_f32()).clamp(0.0, 1.0);
            (red * (1.0 - b), (broken + (1.0 - broken) * b) * (1.0 - v))
        }
    }

    /// Whether it is still changing at `now`.
    fn changing(&self, now: Instant) -> bool {
        let t = now.saturating_duration_since(self.since);
        t < if self.solid { MEND } else { BREAK + VANISH }
    }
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

    /// Whether a fade is under way (the window must keep drawing).
    pub(super) fn fading(&self) -> bool {
        let now = Instant::now();
        self.shown.values().any(|s| s.changing(now))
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
            match self.shown.get_mut(&(h.x, h.y)) {
                // Coming in: a whole heart is there, a broken one fades away.
                None => {
                    let from = if h.solid { (1.0, 0.0) } else { (0.0, 1.0) };
                    let since = if h.solid { now - MEND } else { now - BREAK };
                    self.shown.insert(
                        (h.x, h.y),
                        Shown {
                            solid: h.solid,
                            since,
                            from,
                        },
                    );
                }
                Some(s) if s.solid != h.solid => {
                    s.from = s.opacities(now);
                    s.solid = h.solid;
                    s.since = now;
                }
                Some(_) => {}
            }
        }
        let shown = std::mem::take(&mut self.shown);
        if let Some(pictures) = self.pictures(view) {
            for h in hearts {
                let Some(s) = shown.get(&(h.x, h.y)) else {
                    continue;
                };
                let (red, broken) = s.opacities(now);
                // The broken one under the red one.
                for (solid, opacity) in [(false, broken), (true, red)] {
                    let opacity = (opacity * 255.0).round() as u8;
                    if opacity == 0 {
                        continue;
                    }
                    let kind = &pictures[usize::from(!solid)];
                    let p = &kind[variant(h, solid) % kind.len()];
                    let x = (view.x(h.x as f32 + TILE_WIDTH / 2.0) - p.anchor.0).round() as i32;
                    let y = (view.y(h.y as f32) - p.anchor.1).round() as i32;
                    super::blend_faded(out, view.width, &p.pixmap, x, y, opacity);
                }
            }
        }
        self.shown = shown;
    }
}

const ARROW: &str = include_str!("../../assets/modern/rooms/cupid/arrow.svg");
/// The game's arrow: a 16 by 8 sprite, flying 5 pixels across and 2 down
/// a step; drawn pointing that way, about 22 degrees down.
const ARROW_SPRITE: (f32, f32) = (16.0, 8.0);
const ARROW_STEP: (f32, f32) = (5.0, 2.0);

/// Cupid's arrow, from `assets/modern/rooms/cupid/arrow.svg` (drawn level,
/// pointing right; its page size is game pixels), turned along its flight.
pub(super) struct CupidArrow {
    art: Option<Art>,
}

impl CupidArrow {
    pub(super) fn new(options: &usvg::Options) -> Self {
        Self {
            art: Art::parse(ARROW, options)
                .map_err(|e| log::warn!("the arrow won't load: {e}"))
                .ok(),
        }
    }

    /// Draw `arrow` (the game's) into `out`, the canvas of `view`.
    pub(super) fn draw(&self, out: &mut [u8], view: &View, arrow: Option<FlyingArrow>) {
        let (Some(arrow), Some(art)) = (arrow, &self.art) else {
            return;
        };
        let down = ARROW_STEP.1.atan2(ARROW_STEP.0).to_degrees();
        let degrees = if arrow.left { -down } else { down };
        let Some(p) = super::rasterise_turned(art, view.scale, arrow.left, degrees) else {
            return;
        };
        // Turned about its middle, on the sprite's middle.
        let x = view.x(arrow.x as f32 + ARROW_SPRITE.0 / 2.0) - p.width() as f32 / 2.0;
        let y = view.y(arrow.y as f32 + ARROW_SPRITE.1 / 2.0) - p.height() as f32 / 2.0;
        super::blend(out, view.width, &p, x.round() as i32, y.round() as i32);
    }
}

/// Which of the four hearts of a kind a tile keeps: its own, mixed from
/// where it is.
fn variant(h: &HeartTile, solid: bool) -> usize {
    let n = (h.x.wrapping_mul(0x9E37_79B1) ^ h.y.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(u32::from(solid).wrapping_mul(0xC2B2_AE35));
    ((n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D) >> 28) as usize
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
    fn a_broken_heart_fades_away_and_comes_back_quickly() {
        let mut hearts = Hearts::new(&usvg::Options::default());
        let view = View::fit(640, 400);
        let mut out = vec![0u8; 640 * 400 * 4];
        let t0 = Instant::now();
        let tile = |solid| HeartTile {
            x: 32,
            y: 40,
            solid,
        };
        let shows = |h: &Hearts, t| h.shown[&(32, 40)].opacities(t);
        hearts.draw(&mut out, &view, &[tile(true)], t0);
        assert_eq!(shows(&hearts, t0), (1.0, 0.0), "whole coming in");
        hearts.draw(&mut out, &view, &[tile(false)], t0);
        assert_eq!(shows(&hearts, t0 + BREAK), (0.0, 1.0), "cracked");
        let (_, half) = shows(&hearts, t0 + BREAK + VANISH / 2);
        assert!((half - 0.5).abs() < 0.01, "fading away: {half}");
        assert_eq!(shows(&hearts, t0 + BREAK + VANISH), (0.0, 0.0), "gone");
        assert!(hearts.shown[&(32, 40)].changing(t0 + BREAK));
        let t1 = t0 + BREAK + VANISH / 2;
        hearts.draw(&mut out, &view, &[tile(true)], t1);
        assert_eq!(shows(&hearts, t1 + MEND), (1.0, 0.0), "mended");
        assert!(!hearts.shown[&(32, 40)].changing(t1 + MEND));
        hearts.draw(&mut out, &view, &[], t1);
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
