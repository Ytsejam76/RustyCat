//! The clothesline mice: the rigged mouse's walk (32 frames, exported from
//! Blender, `tools/mouse/`) while one runs along its line, and the mouse
//! sitting up, facing out, when it stops, as the original's front-facing
//! sprite does.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::motion::{Motion, Point};
use super::{Anchor, View, anchor_in, blend, rasterise};
use crate::scene::{MICE, MouseInfo, Rect};

macro_rules! art {
    ($($name:expr),* $(,)?) => {
        &[$(($name, include_str!(concat!("../../assets/modern/mouse/", $name, ".svg")))),*]
    };
}

macro_rules! walk {
    ($($n:literal),* $(,)?) => {
        art!($(concat!("cycles/walk/mouse_walk_cycle_", $n)),*)
    };
}

pub(super) const SIT_ART: &[(&str, &str)] = art!("mouse_sitting");
pub(super) const WALK_ART: &[(&str, &str)] = walk!(
    "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32",
);

/// The sitting mouse, then the walk's frames.
const SIT: usize = 0;
const WALK: usize = 1;
const WALK_CYCLE: usize = 32;

/// World units per unit of the walk art: its mouse, nose to tail, a little
/// shorter than the original sprite (14 pixels).
const MOUSE_SCALE: f32 = 0.05;
/// The sitting mouse is drawn bigger on its page than the walking one: this
/// brings it to about the same size.
const SIT_SCALE: f32 = MOUSE_SCALE * 0.85;

/// From the sprite's left edge to the middle of the mouse, in world units.
const MOUSE_CENTRE: f32 = 8.0;

/// From the bottom of the sprite's block to where the paws go: the line is
/// the pixel row just below the block; the paws stand on its middle.
const ON_THE_LINE: f32 = 1.5;

/// Ground covered by one pass through the walk's frames, in world units.
const STRIDE: f32 = 9.0;

/// A mouse missing from a frame or two (the game erases it just before
/// drawing it again) stays drawn this long.
const HOLD: Duration = Duration::from_millis(120);

/// One line's mouse, as drawn.
struct Shown {
    motion: Motion,
    walked: f32,
    stride: f32,
    info: MouseInfo,
    /// When it was last on the game's screen.
    seen: Instant,
}

pub(super) struct Mice {
    art: Vec<super::Art>,
    anchors: Vec<Anchor>,
    /// The art rasterised at one scale (the key), both ways round.
    cache: HashMap<(usize, bool), Pixmap>,
    scale_key: u32,
    shown: [Option<Shown>; MICE],
}

impl Mice {
    pub(super) fn new() -> Self {
        let options = usvg::Options::default();
        let art: Vec<super::Art> = SIT_ART
            .iter()
            .chain(WALK_ART)
            .map(|(name, svg)| {
                super::Art::parse(svg, &options)
                    .unwrap_or_else(|e| panic!("mouse art {name} doesn't parse: {e}"))
            })
            .collect();
        // The walk's frames share one anchor, so the cycle doesn't jitter.
        let measured: Vec<Anchor> = SIT_ART
            .iter()
            .chain(WALK_ART)
            .map(|(name, svg)| {
                anchor_in(svg).unwrap_or_else(|| panic!("mouse art {name} has no anchors"))
            })
            .collect();
        let walk = &measured[WALK..];
        let shared = Anchor {
            foot_x: walk.iter().map(|a| a.foot_x).sum::<f32>() / walk.len() as f32,
            foot_y: walk.iter().map(|a| a.foot_y).fold(0.0, f32::max),
            ..walk[0]
        };
        let anchors = std::iter::once(measured[SIT])
            .chain(std::iter::repeat_n(shared, WALK_CYCLE))
            .collect();
        Self {
            art,
            anchors,
            cache: HashMap::new(),
            scale_key: 0,
            shown: Default::default(),
        }
    }

    fn scale(art: usize) -> f32 {
        if art == SIT { SIT_SCALE } else { MOUSE_SCALE }
    }

    fn pixmap(&mut self, art: usize, flip: bool, view: &View) -> Option<&Pixmap> {
        if view.key() != self.scale_key {
            self.cache.clear();
            self.scale_key = view.key();
        }
        if !self.cache.contains_key(&(art, flip)) {
            let p = rasterise(&self.art[art], Self::scale(art) * view.scale, flip)?;
            self.cache.insert((art, flip), p);
        }
        self.cache.get(&(art, flip))
    }

    /// Rasterise all the art for `view`.
    pub(super) fn prepare(&mut self, view: &View) {
        for art in 0..self.art.len() {
            for flip in [false, true] {
                self.pixmap(art, flip, view);
            }
        }
    }

    /// Whether a mouse is still gliding to where the game put it.
    pub(super) fn animating(&self) -> bool {
        let now = Instant::now();
        self.shown
            .iter()
            .flatten()
            .any(|s| s.motion.moving(now) || now.duration_since(s.seen) < HOLD)
    }

    /// Draw the mice the game drew (`mice`, each with its sprite's place).
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        mice: &[(MouseInfo, Rect)],
        now: Instant,
    ) {
        for &(info, rect) in mice {
            let at = Point {
                x: rect.x as f32 + MOUSE_CENTRE,
                y: (rect.y + rect.h) as f32 + ON_THE_LINE,
            };
            match &mut self.shown[info.line] {
                Some(s) => {
                    s.motion.report(at, false, now);
                    s.info = info;
                    s.seen = now;
                }
                slot => {
                    *slot = Some(Shown {
                        motion: Motion::new(at, now),
                        walked: 0.0,
                        stride: 0.0,
                        info,
                        seen: now,
                    })
                }
            }
        }
        for line in 0..MICE {
            let Some(s) = &mut self.shown[line] else {
                continue;
            };
            if now.duration_since(s.seen) >= HOLD {
                self.shown[line] = None;
                continue;
            }
            let drawn = s.motion.draw_at(now);
            let covered = s.motion.walked() - s.walked;
            s.walked = s.motion.walked();
            s.stride = (s.stride + covered / STRIDE * TAU) % TAU;
            let (art, flip) = if s.info.moving {
                let frame = ((s.stride / TAU * WALK_CYCLE as f32) as usize).min(WALK_CYCLE - 1);
                (WALK + frame, s.info.facing_left)
            } else {
                (SIT, false)
            };
            let a = self.anchors[art];
            let Some(p) = self.pixmap(art, flip, view) else {
                continue;
            };
            let ax = if flip { 1.0 - a.foot_x } else { a.foot_x };
            let x = (view.x(drawn.x) - ax * p.width() as f32).round() as i32;
            let y = (view.y(drawn.y) - a.foot_y * p.height() as f32).round() as i32;
            blend(out, view.width, p, x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_art_parses_and_stands_on_its_paws() {
        let mice = Mice::new();
        assert_eq!(mice.art.len(), WALK + WALK_CYCLE);
        for (i, a) in mice.anchors.iter().enumerate() {
            assert!((0.5..=1.0).contains(&a.foot_y), "art {i}: {a:?}");
        }
    }
}
