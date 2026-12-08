//! The cats of Cupid's floors in the modern look: the six males that knock
//! the cat down and the lady waiting on the top floor, from the cut sheets in
//! `assets/modern/rooms/cupid/cats` (walking: 32 frames; sitting: eyes open
//! and shut). The lady is one of two (a white cat or a Siamese), picked afresh
//! each time the room is entered; the males alternate between two tabbies.
//! The Siamese doesn't sit while she waits: she lies, waving her tail and
//! half closing her eyes.
//!
//! The game says where each is, which way it goes and whether it's been
//! knocked back; the walk cycle runs with the ground it covers.

use std::collections::HashMap;
use std::thread::JoinHandle;
use std::time::Instant;

use resvg::usvg;

use super::motion::{Motion, Point};
use super::{Art, View};
use crate::cga::cga_emu::WIDTH;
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
/// The Siamese lying: her tail rising from the floor and settling again, her
/// eyes closing as it does.
const LYING: [&str; 6] = [
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/lie_1.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/lie_2.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/lie_3.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/lie_4.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/lie_5.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/lie_6.svg"),
];
/// She rests in the first pose this long, then goes through the others, each
/// this long, in seconds.
/// Her tail, drawn behind her, from one lying pose to the next in
/// `PER_POSE` steps.
const TAILS: [&str; 26] = [
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_00.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_01.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_02.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_03.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_04.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_05.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_06.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_07.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_08.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_09.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_10.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_11.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_12.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_13.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_14.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_15.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_16.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_17.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_18.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_19.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_20.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_21.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_22.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_23.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_24.svg"),
    include_str!("../../assets/modern/rooms/cupid/cats/lady_thai/tail_25.svg"),
];
const PER_POSE: usize = 5;
const _: () = assert!(TAILS.len() == (LYING.len() - 1) * PER_POSE + 1);
const REST: f32 = 2.5;
const STEP: f32 = 0.32;
const WALK: usize = 32;
const LADY: usize = 0;
const SIAMESE: usize = 1;
const MALE: usize = 2;
/// The sprite the game draws: 24 pixels across, 12 down, the feet on its
/// bottom.
const SPRITE: (f32, f32) = (24.0, 12.0);
/// The cats are a bit smaller than the player's: the sprite is 12 lines,
/// the player's 15.
const SIZE: f32 = 0.85;
/// The lady is a little bigger than the males.
const LADY_SIZE: f32 = 1.15;
/// The white lady's walking frames, to her sitting ones.
const LADY_WALK: f32 = 1.22;
/// The top floor's, where the lady waits.
const TOP_FLOOR: usize = 6;
/// A sitting cat blinks this often, and for this long, in seconds.
const BLINK_EVERY: f32 = 3.7;
const BLINK_FOR: f32 = 0.16;

/// The lying cat `t` seconds along: her tail's frame, and the pose whose
/// face she wears.
fn lying_frame(t: f32) -> (usize, usize) {
    let t = t.rem_euclid(REST + STEP * (LYING.len() - 1) as f32);
    let tail = (((t - REST).max(0.0) / STEP * PER_POSE as f32) as usize).min(TAILS.len() - 1);
    (tail, (tail + PER_POSE / 2) / PER_POSE)
}

/// Whether the cat is drawn resting. The game may take a last step and stop
/// at once: until she has glided to where it put her, she still walks there,
/// or she would slide along resting.
fn resting(c: &CreatureSpot, motion: &Motion, now: Instant) -> bool {
    c.dir == 0 && !c.knocked && !motion.moving(now)
}

/// The cats' art: each one's frames, and the Siamese lying and her tail.
type Cats = (Vec<Vec<Art>>, Vec<Art>, Vec<Art>);

/// What a floor's cat has done: which way it last faced, and its movement,
/// glided between the game's steps.
struct Walker {
    motion: Motion,
    facing_left: bool,
}

pub(super) struct Creatures {
    /// Every cat's frames, parsed off the window's thread.
    loading: Option<JoinHandle<Cats>>,
    art: Vec<Vec<Art>>,
    lying: Vec<Art>,
    tails: Vec<Art>,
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
                let parse = |frames: &[&str]| -> Vec<Art> {
                    frames
                        .iter()
                        .filter_map(|svg| {
                            Art::parse(svg, &options)
                                .map_err(|e| log::warn!("a cat won't load: {e}"))
                                .ok()
                        })
                        .collect()
                };
                (
                    FRAMES.iter().map(|f| parse(f)).collect(),
                    parse(&LYING),
                    parse(&TAILS),
                )
            })),
            art: Vec::new(),
            lying: Vec::new(),
            tails: Vec::new(),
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
            (self.art, self.lying, self.tails) = h.join().unwrap_or_default();
        }
        self.art.iter().all(|a| a.len() == WALK + 2)
            && !self.art.is_empty()
            && self.lying.len() == LYING.len()
            && self.tails.len() == TAILS.len()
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
            let at = Point {
                x: c.x as f32,
                y: c.y as f32,
            };
            let w = self.walkers.entry(c.floor).or_insert_with(|| Walker {
                motion: Motion::new(at, now),
                facing_left: c.floor == TOP_FLOOR || c.floor % 2 == 1,
            });
            if c.dir != 0 {
                w.facing_left = c.dir < 0;
            }
            // Knocked back, or put somewhere else: no gliding there.
            w.motion.report(at, c.knocked, now);
            let at = w.motion.draw_at(now);
            let which = if c.floor == TOP_FLOOR {
                lady
            } else {
                MALE + c.floor % 2
            };
            let still = resting(c, &w.motion, now);
            let t = now.duration_since(self.began).as_secs_f32();
            // Back to front: her tail behind her, when she lies.
            let layers = if still && which == SIAMESE {
                let (tail, face) = lying_frame(t);
                [self.tails.get(tail), self.lying.get(face)]
            } else {
                let frame = if !still {
                    let phase = (w.motion.walked() / super::cat::WALK_STRIDE).rem_euclid(1.0);
                    (phase * WALK as f32) as usize % WALK
                } else {
                    let t = t + c.floor as f32 * 1.3;
                    WALK + usize::from(t % BLINK_EVERY < BLINK_FOR)
                };
                [None, self.art[which].get(frame)]
            };
            let grown = if c.floor == TOP_FLOOR {
                SIZE * LADY_SIZE
            } else {
                SIZE
            };
            // The white lady's walk is drawn smaller than she sits.
            let grown = if which == LADY && !still {
                grown * LADY_WALK
            } else {
                grown
            };
            for art in layers.into_iter().flatten() {
                let units = super::CAT_SCALE * grown * view.scale;
                let Some(pic) = super::rasterise(art, units, w.facing_left) else {
                    continue;
                };
                // Lying, she is long: kept on the screen.
                let x = (view.x(at.x + SPRITE.0 / 2.0) - pic.width() as f32 / 2.0)
                    .min(view.x(WIDTH as f32) - pic.width() as f32)
                    .max(view.x(0.0));
                let y = view.y(at.y + SPRITE.1) - pic.height() as f32;
                super::blend(out, view.width, &pic, x.round() as i32, y.round() as i32);
            }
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
    /// its fur, the tail's among them. Down among the legs, crossing legs wall
    /// in real gaps: those don't count.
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
            .filter(|&i| i / w < h * 7 / 10 && !reached[i] && !solid(i % w, i / w))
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
    fn the_siamese_lies_still_then_waves() {
        // (tail frame, face)
        assert_eq!(lying_frame(0.0), (0, 0));
        assert_eq!(lying_frame(REST - 0.01), (0, 0));
        assert_eq!(lying_frame(REST + STEP * 2.5), (12, 2));
        assert_eq!(lying_frame(REST + STEP * 4.99), (24, 5));
        assert_eq!(lying_frame(REST + STEP * 5.0 + 0.01), (0, 0));
        let options = usvg::Options::default();
        for svg in LYING.into_iter().chain(TAILS) {
            let s = Art::parse(svg, &options).expect("parses").size();
            assert!((s.width() - 300.0).abs() < 1.0, "{s:?}");
        }
    }

    #[test]
    #[ignore = "timing only"]
    fn time_drawing_the_cats() {
        let options = usvg::Options::default();
        // A 1920x1080 window's scale.
        let units = super::super::CAT_SCALE * SIZE * LADY_SIZE * 5.4;
        for (i, frames) in FRAMES.iter().enumerate() {
            let t = Instant::now();
            let art: Vec<Art> = frames
                .iter()
                .map(|svg| Art::parse(svg, &options).expect("parses"))
                .collect();
            let parsed = t.elapsed();
            let t = Instant::now();
            for a in &art {
                super::super::draw_upright(&a.tree, units, false).expect("draws");
            }
            eprintln!(
                "cat {i}: parse {parsed:?}, draw 34 frames {:?}",
                t.elapsed()
            );
        }
    }

    #[test]
    fn a_cat_rests_only_once_it_has_arrived() {
        let t0 = Instant::now();
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        let spot = CreatureSpot {
            x: 68,
            y: 100,
            floor: TOP_FLOOR,
            dir: 0,
            knocked: false,
        };
        let mut motion = Motion::new(Point { x: 52.0, y: 100.0 }, t0);
        assert!(resting(&spot, &motion, t0));
        // She walks, a step every 165 ms as the game takes them; the last one
        // is reported already stopped.
        motion.report(Point { x: 60.0, y: 100.0 }, false, ms(0));
        for i in 1..10 {
            motion.draw_at(ms(i * 16));
        }
        motion.report(Point { x: 68.0, y: 100.0 }, false, ms(165));
        motion.draw_at(ms(176));
        assert!(!resting(&spot, &motion, ms(176)));
        for i in 1..90 {
            motion.draw_at(ms(176 + i * 16));
        }
        assert!(resting(&spot, &motion, ms(176 + 90 * 16)));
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
        // Stepped on, she glides there, counting the ground for her stride.
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        c.draw(&mut out, &view, &[spot(1, 64)], ms(40));
        let part = c.walkers[&2].motion.walked();
        assert!(part < 4.0, "{part}");
        for i in 1..60 {
            c.draw(&mut out, &view, &[spot(1, 64)], ms(40 + i * 16));
        }
        let all = c.walkers[&2].motion.walked();
        assert!(all > part && (all - 4.0).abs() < 0.1, "{all}");
        c.draw(&mut out, &view, &[], t0);
        assert!(!c.animating() && c.lady.is_none());
    }
}
