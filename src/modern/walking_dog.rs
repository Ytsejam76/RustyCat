//! The bulldog walking along the bottom of the alley and of the rooms, in
//! the modern look.
//!
//! The game says where its dog is (its sprite's left edge and top) and which
//! way it faces; it moves it 8 pixels at a time. The modern dog glides
//! between those places and runs, its stride turning with the ground it
//! covers, so its paws stay where they land.
//!
//! Once it has caught the cat, the two brawl in a dust cloud while the dog
//! runs off with it: the brawl's frames, from `assets/modern/dog/brawl`
//! (their page sizes are game pixels), tumble by quickly, its shadow on the
//! dog's ground, mirrored when it runs off to the left.

use std::time::Instant;

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::View;
use crate::scene::{WALKING_DOG_SIZE, WalkingDog};

macro_rules! frames {
    ($($n:literal),* $(,)?) => {
        [$(include_str!(concat!("../../assets/modern/dog/run/dog_run_", $n, ".svg"))),*]
    };
}

/// The run, a cycle in 16 frames, in place, facing right.
const RUN: [&str; 16] = frames!(
    "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14", "15", "16"
);

/// The brawl, its frames in the order they tumble by, facing right.
const BRAWL: [&str; 16] = [
    include_str!("../../assets/modern/dog/brawl/brawl_01.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_02.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_03.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_04.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_05.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_06.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_07.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_08.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_09.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_10.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_11.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_12.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_13.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_14.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_15.svg"),
    include_str!("../../assets/modern/dog/brawl/brawl_16.svg"),
];
/// Brawl frames a second.
const BRAWL_RATE: f32 = 9.0;

/// The drawings' page: its top left corner, in its own units.
const PAGE: (f32, f32) = (20.0, 40.0);
/// The dog's length on the page (units), and in the world: the original's
/// sprite's width.
const ART_LENGTH: f32 = 420.0;
const LENGTH: f32 = 32.0;
/// Where the dog stands on the page: its middle across and the ground its
/// paws are on.
const ANCHOR: (f32, f32) = (240.0, 357.0);
/// Ground the run covers in a cycle with the paws planted (units:
/// `tools/dog/dogwalk.py`'s stride / duty).
const ART_TRAVEL: f32 = 366.7;
/// The most cycles a second the run turns (the original's pace needs
/// about 3.5): faster reads as a blur.
const MOST_CYCLES: f32 = 5.0;
/// How fast the dog glides to where the game put it (world units a
/// second): the original's pace, 8 pixels every 1.5 ticks.
const PACE: f32 = 8.0 * 18.2 / 1.5;
/// A jump farther than this (world units) is a new place, not a step: the
/// dog is put there.
const JUMP: f32 = 24.0;
/// The game takes the dog off the screen just before drawing it again:
/// for this long a missing dog is still the one last seen.
const HOLD: f32 = 0.15;

/// The world units of the page.
const SCALE: f32 = LENGTH / ART_LENGTH;

pub(super) struct WalkingDogs {
    trees: Vec<Option<super::Art>>,
    /// Each frame rasterised for one view (its key), facing right and left.
    raster: Option<(u32, Vec<[Option<Pixmap>; 2]>)>,
    /// Where the dog is drawn (its sprite's left edge, world units), where
    /// the game last put it, and when that was drawn.
    shown: Option<Shown>,
    /// The brawl's frames, and each rasterised for one view, facing right
    /// and left.
    brawl: Vec<super::Art>,
    brawl_raster: Option<(u32, Vec<[Option<Pixmap>; 2]>)>,
    /// When the brawl began, while it lasts.
    brawl_since: Option<Instant>,
}

struct Shown {
    x: f32,
    dog: WalkingDog,
    /// How far round its cycle the run is (0 to 1).
    phase: f32,
    at: Instant,
    seen: Instant,
}

impl WalkingDogs {
    pub(super) fn new() -> Self {
        Self {
            trees: (0..RUN.len()).map(|_| None).collect(),
            raster: None,
            shown: None,
            brawl: BRAWL
                .iter()
                .filter_map(|svg| {
                    super::Art::parse(svg, &usvg::Options::default())
                        .map_err(|e| log::warn!("a brawl frame won't load: {e}"))
                        .ok()
                })
                .collect(),
            brawl_raster: None,
            brawl_since: None,
        }
    }

    fn brawl_pixmap(&mut self, frame: usize, left: bool, view: &View) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.brawl_raster, Some((k, _)) if *k == key) {
            self.brawl_raster = Some((key, (0..self.brawl.len()).map(|_| [None, None]).collect()));
        }
        let (_, all) = self.brawl_raster.as_mut()?;
        let slot = &mut all.get_mut(frame)?[usize::from(left)];
        if slot.is_none() {
            *slot = super::rasterise(self.brawl.get(frame)?, view.scale, left);
        }
        slot.as_ref()
    }

    /// Draw the brawl (the dog and the cat in a cloud) at `x` (the sprite's
    /// left edge) and `y` (its top), at `now`: each frame's page is centred
    /// on the ground its shadow lies on, put on the sprite's middle and the
    /// dog's ground.
    fn draw_brawl(
        &mut self,
        out: &mut [u8],
        view: &View,
        (x, y, left): (f32, f32, bool),
        now: Instant,
    ) {
        if self.brawl.is_empty() {
            return;
        }
        let since = self
            .brawl_since
            .map_or(0.0, |t| now.duration_since(t).as_secs_f32());
        let frame = (since * BRAWL_RATE) as usize % self.brawl.len();
        let Some(p) = self.brawl_pixmap(frame, left, view) else {
            return;
        };
        let px = view.x(x + WALKING_DOG_SIZE.0 as f32 / 2.0) - p.width() as f32 / 2.0;
        let py = view.y(y + WALKING_DOG_SIZE.1 as f32) - p.height() as f32 / 2.0;
        super::blend(out, view.width, p, px.round() as i32, py.round() as i32);
    }

    /// Whether the dog is moving (or still showing): the screen must be
    /// drawn again.
    pub(super) fn animating(&self) -> bool {
        self.shown.is_some()
    }

    fn pixmap(&mut self, frame: usize, left: bool, view: &View) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            self.raster = Some((key, (0..RUN.len()).map(|_| [None, None]).collect()));
        }
        if self.trees[frame].is_none() {
            let tree = super::Art::parse(RUN[frame], &usvg::Options::default())
                .unwrap_or_else(|e| panic!("dog frame doesn't parse: {e}"));
            self.trees[frame] = Some(tree);
        }
        let (_, all) = self.raster.as_mut()?;
        let slot = &mut all[frame][usize::from(left)];
        if slot.is_none() {
            *slot = super::rasterise(self.trees[frame].as_ref()?, SCALE * view.scale, left);
        }
        slot.as_ref()
    }

    /// Where the dog's paws are (world units down), if it shows.
    pub(super) fn feet(&self) -> Option<f32> {
        self.shown
            .as_ref()
            .map(|s| (s.dog.y + WALKING_DOG_SIZE.1) as f32)
    }

    /// Draw the dog into `out`, as last followed, at `now`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, now: Instant) {
        let Some(shown) = &self.shown else {
            return;
        };
        if shown.dog.brawl {
            let at = (shown.x, shown.dog.y as f32, shown.dog.facing_left);
            self.draw_brawl(out, view, at, now);
            return;
        }
        let frame = ((shown.phase * RUN.len() as f32) as usize).min(RUN.len() - 1);
        let (left, x, y) = (shown.dog.facing_left, shown.x, shown.dog.y as f32);
        let Some(p) = self.pixmap(frame, left, view) else {
            return;
        };
        let s = SCALE * view.scale;
        // The page's anchor goes where the sprite's middle and bottom are.
        let ax = (ANCHOR.0 - PAGE.0) * s;
        let ax = if left { p.width() as f32 - ax } else { ax };
        let ay = (ANCHOR.1 - PAGE.1) * s;
        let px = view.x(x + WALKING_DOG_SIZE.0 as f32 / 2.0) - ax;
        let py = view.y(y + WALKING_DOG_SIZE.1 as f32) - ay;
        super::blend(out, view.width, p, px.round() as i32, py.round() as i32);
    }

    /// Follow the game's dog (`dog`, if it shows) to `now`.
    pub(super) fn follow(&mut self, dog: Option<WalkingDog>, now: Instant) {
        let Some(dog) = dog else {
            if self
                .shown
                .as_ref()
                .is_some_and(|s| now.duration_since(s.seen).as_secs_f32() > HOLD)
            {
                self.shown = None;
                self.brawl_since = None;
            }
            return;
        };
        if !dog.brawl {
            self.brawl_since = None;
        } else if self.brawl_since.is_none() {
            self.brawl_since = Some(now);
        }
        let target = dog.x as f32;
        let Some(shown) = &mut self.shown else {
            self.shown = Some(Shown {
                x: target,
                dog,
                phase: 0.0,
                at: now,
                seen: now,
            });
            return;
        };
        let dt = now.duration_since(shown.at).as_secs_f32().min(0.1);
        shown.at = now;
        shown.seen = now;
        let gap = target - shown.x;
        let moved = if gap.abs() > JUMP {
            shown.x = target;
            0.0
        } else {
            let step = gap.clamp(-PACE * dt, PACE * dt);
            shown.x += step;
            step.abs()
        };
        shown.dog = dog;
        let cycles = (moved / (ART_TRAVEL * SCALE)).min(MOST_CYCLES * dt);
        shown.phase = (shown.phase + cycles).fract();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_parses() {
        for svg in RUN {
            usvg::Tree::from_str(svg, &usvg::Options::default()).expect("parses");
        }
    }

    #[test]
    fn glides_to_the_game_dog_and_runs() {
        let mut dogs = WalkingDogs::new();
        let t0 = Instant::now();
        let dog = |x| WalkingDog {
            x,
            y: 177,
            facing_left: false,
            brawl: false,
        };
        dogs.follow(Some(dog(100)), t0);
        dogs.follow(Some(dog(108)), t0 + std::time::Duration::from_millis(40));
        let s = dogs.shown.as_ref().expect("shown");
        assert!(s.x > 100.0 && s.x < 108.0, "{}", s.x);
        assert!(s.phase > 0.0);
        // A far jump puts it there.
        dogs.follow(Some(dog(300)), t0 + std::time::Duration::from_millis(80));
        assert_eq!(dogs.shown.as_ref().expect("shown").x, 300.0);
        // Gone a moment: still there; gone for good: gone.
        dogs.follow(None, t0 + std::time::Duration::from_millis(120));
        assert!(dogs.shown.is_some());
        dogs.follow(None, t0 + std::time::Duration::from_millis(400));
        assert!(dogs.shown.is_none());
    }
}
