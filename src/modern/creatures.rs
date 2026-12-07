//! The cats of Cupid's floors in the modern look: the six males that knock
//! the cat down and the lady waiting on the top floor, from the cut sheets in
//! `assets/modern/rooms/cupid/cats` (walking: 32 frames; sitting: eyes open
//! and shut). The lady is one of two (a white cat or a Siamese), picked afresh
//! each time the room is entered; the males alternate between two tabbies.
//!
//! The game says where each is, which way it goes and whether it's been
//! knocked back; the walk cycle runs with the ground it covers.

use std::collections::HashMap;
use std::thread::JoinHandle;
use std::time::Instant;

use resvg::usvg;

use super::{Art, View};
use crate::scene::CreatureSpot;

/// Each cat's frames: 32 walking, then 2 sitting. The lady, the Siamese
/// lady, the two males.
const FRAMES: [[&str; WALK + 2]; 4] = [
    [
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_01.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_02.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_03.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_04.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_05.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_06.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_07.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_08.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_09.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_10.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_11.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_12.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_13.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_14.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_15.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_16.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_17.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_18.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_19.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_20.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_21.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_22.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_23.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_24.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_25.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_26.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_27.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_28.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_29.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_30.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_31.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/walk_32.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/sit_1.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady/sit_2.svg"),
    ],
    [
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_01.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_02.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_03.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_04.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_05.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_06.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_07.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_08.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_09.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_10.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_11.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_12.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_13.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_14.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_15.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_16.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_17.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_18.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_19.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_20.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_21.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_22.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_23.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_24.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_25.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_26.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_27.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_28.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_29.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_30.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_31.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/walk_32.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/sit_1.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/sit_2.svg"),
    ],
    [
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_01.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_02.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_03.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_04.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_05.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_06.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_07.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_08.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_09.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_10.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_11.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_12.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_13.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_14.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_15.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_16.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_17.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_18.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_19.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_20.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_21.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_22.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_23.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_24.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_25.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_26.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_27.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_28.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_29.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_30.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_31.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/walk_32.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/sit_1.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male1/sit_2.svg"),
    ],
    [
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_01.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_02.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_03.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_04.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_05.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_06.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_07.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_08.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_09.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_10.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_11.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_12.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_13.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_14.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_15.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_16.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_17.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_18.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_19.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_20.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_21.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_22.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_23.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_24.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_25.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_26.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_27.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_28.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_29.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_30.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_31.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/walk_32.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/sit_1.svg"),
        include_str!("../../assets/modern/rooms/cupid/cats/male2/sit_2.svg"),
    ],
];
const WALK: usize = 32;
const LADY: usize = 0;
const MALE: usize = 2;
/// The sprite the game draws: 24 pixels across, 12 down, the feet on its
/// bottom.
const SPRITE: (f32, f32) = (24.0, 12.0);
/// The cats are a bit smaller than the player's: the sprite is 12 lines,
/// the player's 15.
const SIZE: f32 = 0.85;
/// The lady is a little bigger than the males.
const LADY_SIZE: f32 = 1.15;
/// The top floor's, where the lady waits.
const TOP_FLOOR: usize = 6;
/// A sitting cat blinks this often, and for this long, in seconds.
const BLINK_EVERY: f32 = 3.7;
const BLINK_FOR: f32 = 0.16;

/// What a floor's cat has done: which way it last faced and how far it has
/// walked.
struct Walker {
    x: u32,
    walked: f32,
    facing_left: bool,
}

pub(super) struct Creatures {
    /// Every cat's frames, parsed off the window's thread.
    loading: Option<JoinHandle<Vec<Vec<Art>>>>,
    art: Vec<Vec<Art>>,
    /// Which lady this visit.
    lady: Option<usize>,
    walkers: HashMap<usize, Walker>,
    began: Instant,
    shown: bool,
}

impl Creatures {
    pub(super) fn new() -> Self {
        Self {
            loading: Some(std::thread::spawn(move || {
                let options = usvg::Options::default();
                FRAMES
                    .iter()
                    .map(|frames| {
                        frames
                            .iter()
                            .filter_map(|svg| {
                                Art::parse(svg, &options)
                                    .map_err(|e| log::warn!("a cat won't load: {e}"))
                                    .ok()
                            })
                            .collect()
                    })
                    .collect()
            })),
            art: Vec::new(),
            lady: None,
            walkers: HashMap::new(),
            began: Instant::now(),
            shown: false,
        }
    }

    /// Whether some cat is on the floors (the window keeps drawing: they
    /// sit and blink).
    pub(super) fn animating(&self) -> bool {
        self.shown
    }

    fn ready(&mut self) -> bool {
        if let Some(h) = self.loading.take_if(|h| h.is_finished()) {
            self.art = h.join().unwrap_or_default();
        }
        self.art.iter().all(|a| a.len() == WALK + 2) && !self.art.is_empty()
    }

    /// Draw `spots` (the game's cats) into `out`, the canvas of `view`.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        spots: &[CreatureSpot],
        now: Instant,
    ) {
        self.shown = !spots.is_empty();
        if spots.is_empty() {
            self.lady = None;
            self.walkers.clear();
            return;
        }
        if !self.ready() {
            return;
        }
        let lady = *self
            .lady
            .get_or_insert_with(|| LADY + (super::seed_from_clock() >> 8) as usize % 2);
        // Back to front: the higher floors first.
        let mut order: Vec<&CreatureSpot> = spots.iter().collect();
        order.sort_by_key(|c| c.y);
        for c in order {
            let w = self.walkers.entry(c.floor).or_insert(Walker {
                x: c.x,
                walked: 0.0,
                facing_left: c.floor == TOP_FLOOR || c.floor % 2 == 1,
            });
            if c.dir != 0 {
                w.facing_left = c.dir < 0;
                w.walked += c.x.abs_diff(w.x) as f32;
            }
            w.x = c.x;
            let which = if c.floor == TOP_FLOOR {
                lady
            } else {
                MALE + c.floor % 2
            };
            let frame = if c.dir != 0 || c.knocked {
                let phase = (w.walked / super::cat::WALK_STRIDE).rem_euclid(1.0);
                (phase * WALK as f32) as usize % WALK
            } else {
                let t = now.duration_since(self.began).as_secs_f32() + c.floor as f32 * 1.3;
                WALK + usize::from(t % BLINK_EVERY < BLINK_FOR)
            };
            let Some(art) = self.art[which].get(frame) else {
                continue;
            };
            let grown = if c.floor == TOP_FLOOR {
                SIZE * LADY_SIZE
            } else {
                SIZE
            };
            let Some(pic) =
                super::rasterise(art, super::CAT_SCALE * grown * view.scale, w.facing_left)
            else {
                continue;
            };
            let x = view.x(c.x as f32 + SPRITE.0 / 2.0) - pic.width() as f32 / 2.0;
            let y = view.y(c.y as f32 + SPRITE.1) - pic.height() as f32;
            super::blend(out, view.width, &pic, x.round() as i32, y.round() as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cat_has_its_walk_and_its_sitting() {
        let options = usvg::Options::default();
        for (i, frames) in FRAMES.iter().enumerate() {
            for (n, svg) in frames.iter().enumerate() {
                let art =
                    Art::parse(svg, &options).unwrap_or_else(|e| panic!("cat {i} frame {n}: {e}"));
                let s = art.size();
                // About the player's cat's size (its page is 18 to 19 pixels tall).
                assert!(
                    (150.0..200.0).contains(&s.height()),
                    "cat {i} frame {n}: {s:?}"
                );
            }
        }
    }

    /// Pixels of `p` that are see-through but walled in by the cat: holes in
    /// its fur, the tail's among them.
    fn walled_in(p: &resvg::tiny_skia::Pixmap) -> usize {
        let (w, h) = (p.width() as usize + 2, p.height() as usize + 2);
        let solid = |x: usize, y: usize| {
            x > 0
                && y > 0
                && x <= p.width() as usize
                && y <= p.height() as usize
                && p.data()[((y - 1) * p.width() as usize + x - 1) * 4 + 3] > 128
        };
        // The page's see-through pixels reachable from its edge.
        let mut reached = vec![false; w * h];
        let mut todo = vec![(0usize, 0usize)];
        reached[0] = true;
        while let Some((x, y)) = todo.pop() {
            for (nx, ny) in [
                (x + 1, y),
                (x.wrapping_sub(1), y),
                (x, y + 1),
                (x, y.wrapping_sub(1)),
            ] {
                if nx < w && ny < h && !reached[ny * w + nx] && !solid(nx, ny) {
                    reached[ny * w + nx] = true;
                    todo.push((nx, ny));
                }
            }
        }
        (0..w * h)
            .filter(|&i| !reached[i] && !solid(i % w, i / w))
            .count()
    }

    #[test]
    fn the_ladies_are_filled_all_through() {
        let options = usvg::Options::default();
        for (i, frames) in FRAMES[..MALE].iter().enumerate() {
            for (n, svg) in frames.iter().enumerate() {
                let art = Art::parse(svg, &options).expect("parses");
                let pic = super::super::rasterise(&art, super::super::CAT_SCALE * 5.0, false)
                    .expect("draws");
                let holes = walled_in(&pic);
                assert!(
                    holes < 12,
                    "lady {i} frame {n} has {holes} see-through pixels inside her"
                );
            }
        }
    }

    #[test]
    fn a_still_cat_sits_and_a_walking_one_strides() {
        let mut c = Creatures::new();
        let view = View::fit(640, 400);
        let mut out = vec![200u8; 640 * 400 * 4];
        let spot = |dir, x| CreatureSpot {
            x,
            y: 100,
            floor: 2,
            dir,
            knocked: false,
        };
        // Wait for the art.
        let t0 = Instant::now();
        while !c.ready() {
            assert!(t0.elapsed().as_secs() < 120, "the cats won't load");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        c.draw(&mut out, &view, &[spot(0, 60)], t0);
        assert!(out.iter().any(|&b| b != 200));
        assert!(c.animating());
        c.draw(&mut out, &view, &[spot(1, 64)], t0);
        assert_eq!(c.walkers[&2].walked, 4.0);
        c.draw(&mut out, &view, &[], t0);
        assert!(!c.animating() && c.lady.is_none());
    }
}
