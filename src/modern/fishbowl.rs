//! The fishbowl on the round table in the fishbowl room: its goldfish swims
//! about, and now and again leaps out of the water and back.
//!
//! The drawings are the cells of one sheet, cut to the same page each so the
//! bowl stays put from one to the next: four of the fish swimming, then
//! four of it leaping.

use std::time::Instant;

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::View;
use crate::scene::Rect;

const FRAMES: [&str; 8] = [
    include_str!("../../assets/modern/rooms/fishbowl/bowl_1.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_2.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_3.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_4.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_5.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_6.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_7.svg"),
    include_str!("../../assets/modern/rooms/fishbowl/bowl_8.svg"),
];
/// How many of them have the fish swimming; the rest are its leap.
const SWIMMING: usize = 4;

/// The page's bowl (page units): how wide its body is, and the middle of its
/// bottom, which stands on the table where the original's bowl does.
const BODY_WIDTH: f32 = 76.2;
const BOTTOM: (f32, f32) = (46.1, 119.5);
/// The original bowl's width in the world (it is drawn from its corner at
/// `ORIGINAL.0`), and the table top it stands on.
const ORIGINAL: (u32, u32) = (228, 138);
const WIDTH: f32 = 16.0;
const TABLE_TOP: f32 = 148.0;
/// The original's picture of the bowl and what is above it where the fish
/// leaps: replaced.
const HIDDEN: Rect = Rect {
    x: 222,
    y: 120,
    w: 28,
    h: 30,
};

/// How long each drawing is shown: the original's, six ticks of the clock.
const FRAME: f32 = 6.0 / 18.2;
/// Between leaps the fish swims this many rounds at the least, and this many
/// more at the most, the number chosen afresh each time.
const REST: (usize, usize) = (8, 20);

pub(super) struct Bowl {
    frames: Vec<super::Art>,
    rasters: Option<(u32, Vec<Pixmap>)>,
    since: Instant,
    /// The clock's step last shown, the drawing it had, how many rounds of
    /// swimming remain before the leap, how far into the leap it is, and a
    /// random number for the next wait.
    step: usize,
    shown: usize,
    rounds: usize,
    leap: Option<usize>,
    luck: u64,
}

/// The part of the original screen the modern look draws itself.
pub(super) fn hidden() -> impl Iterator<Item = Rect> {
    std::iter::once(HIDDEN)
}

impl Bowl {
    pub(super) fn new() -> Self {
        Self {
            frames: FRAMES
                .iter()
                .map(|s| {
                    super::Art::parse(s, &usvg::Options::default())
                        .unwrap_or_else(|e| panic!("fishbowl art doesn't parse: {e}"))
                })
                .collect(),
            rasters: None,
            since: Instant::now(),
            step: 0,
            shown: 0,
            rounds: REST.1,
            leap: None,
            luck: 0x9e37_79b9_7f4a_7c15,
        }
    }

    /// How many rounds of swimming come before the next leap.
    fn rest(&mut self) -> usize {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 7;
        self.luck ^= self.luck << 17;
        REST.0 + (self.luck >> 20) as usize % (REST.1 - REST.0 + 1)
    }

    /// Which drawing is shown at the clock's step `step`: the fish swims
    /// round and round, and now and then (at random) leaps. The steps come
    /// one after the other, or the leap is begun over.
    fn frame(&mut self, step: usize) -> usize {
        if step == self.step {
            return self.shown;
        }
        let steps = step - self.step.min(step);
        self.step = step;
        for _ in 0..steps.min(FRAMES.len()) {
            self.shown = match self.leap {
                // in the leap: on to its next drawing, then back to swimming
                Some(n) if n + 1 < FRAMES.len() - SWIMMING => {
                    self.leap = Some(n + 1);
                    SWIMMING + n + 1
                }
                Some(_) => {
                    self.leap = None;
                    0
                }
                None => {
                    let next = (self.shown + 1) % SWIMMING;
                    if next == 0 {
                        if self.rounds == 0 {
                            self.rounds = self.rest();
                            self.leap = Some(0);
                            self.shown = SWIMMING;
                            continue;
                        }
                        self.rounds -= 1;
                    }
                    next
                }
            };
        }
        self.shown
    }

    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, now: Instant) {
        let unit = WIDTH / BODY_WIDTH;
        let key = view.key();
        if !matches!(&self.rasters, Some((k, _)) if *k == key) {
            let Some(all) = self
                .frames
                .iter()
                .map(|a| super::rasterise(a, unit * view.scale, false))
                .collect::<Option<Vec<_>>>()
            else {
                return;
            };
            self.rasters = Some((key, all));
        }
        let step = (now.duration_since(self.since).as_secs_f32() / FRAME) as usize;
        let shown = self.frame(step);
        let Some((_, all)) = &self.rasters else {
            return;
        };
        let p = &all[shown];
        // The bottom's middle stands on the table, in the original's middle.
        let x = view.x(ORIGINAL.0 as f32 + WIDTH / 2.0) - BOTTOM.0 * unit * view.scale;
        let y = view.y(TABLE_TOP) - BOTTOM.1 * unit * view.scale;
        super::blend(out, view.width, p, x.round() as i32, y.round() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fish_mostly_swims_and_now_and_then_leaps() {
        let mut bowl = Bowl::new();
        let shown: Vec<usize> = (1..=2000).map(|step| bowl.frame(step)).collect();
        let leaps = shown
            .windows(2)
            .filter(|w| w[0] < SWIMMING && w[1] >= SWIMMING)
            .count();
        assert!((10..=40).contains(&leaps), "{leaps} leaps");
        // each leap is its four drawings in order, then back to swimming
        let mut i = 0;
        while i < shown.len() - 4 {
            if shown[i] >= SWIMMING {
                assert_eq!(&shown[i..i + 4], &[4, 5, 6, 7]);
                i += 4;
            } else {
                i += 1;
            }
        }
        // swimming goes round the four in order
        assert!(
            shown
                .windows(2)
                .all(|w| w[0] >= SWIMMING || w[1] >= SWIMMING || w[1] == (w[0] + 1) % SWIMMING)
        );
    }
}
