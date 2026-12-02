//! The cat's pawprints on a room's floor in the modern look.
//!
//! The original marks each 8-pixel strip of the floor the cat walks into
//! with a dot, up to four, and its broom sweeps them off one at a time. Here
//! a strip shows a left and a right pawprint instead, dirtier the more
//! footprints it has, pointing the way the cat was walking when it laid
//! them; a strip walked both ways shows both, each as dirty as its own
//! walks.

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::View;
use crate::scene::Footprints;

/// What the cat tracks in: the drawings come in three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dirt {
    Cream,
    Dust,
    Mud,
}

const DIRTS: [Dirt; 3] = [Dirt::Cream, Dirt::Dust, Dirt::Mud];
const LEVELS: usize = 4;

macro_rules! paw {
    ($dirt:literal, $dir:literal, $level:literal) => {
        [
            include_str!(concat!(
                "../../assets/modern/pawprints/paw_",
                $dirt,
                "_",
                $dir,
                "_",
                $level,
                "_l.svg"
            )),
            include_str!(concat!(
                "../../assets/modern/pawprints/paw_",
                $dirt,
                "_",
                $dir,
                "_",
                $level,
                "_r.svg"
            )),
        ]
    };
}

macro_rules! dirt {
    ($dirt:literal) => {
        [
            [
                paw!($dirt, "left", "lvl1_trace"),
                paw!($dirt, "left", "lvl2_light"),
                paw!($dirt, "left", "lvl3_medium"),
                paw!($dirt, "left", "lvl4_heavy"),
            ],
            [
                paw!($dirt, "right", "lvl1_trace"),
                paw!($dirt, "right", "lvl2_light"),
                paw!($dirt, "right", "lvl3_medium"),
                paw!($dirt, "right", "lvl4_heavy"),
            ],
        ]
    };
}

/// Each dirt's drawings: walking left then right, by level (fewest
/// footprints first), the left foot's then the right's.
const ART: [[[[&str; 2]; LEVELS]; 2]; 3] = [dirt!("cream"), dirt!("dust"), dirt!("mud")];

/// A pawprint's length, toes to heel (world units): a little longer than
/// the cat's paw is wide.
const LENGTH: f32 = 3.6;

/// How far a pawprint may stray from its place (world units), across and
/// up or down, so a trail doesn't look ruled. Each print strays its own
/// way, the same every frame.
const STRAY: (f32, f32) = (0.7, 0.45);

/// Where a strip's pawprints go from its marker's top left (world units):
/// each foot's middle, walking left and walking right. The far foot is a
/// little higher, and the feet are staggered along the strip, so a walk
/// across many strips leaves a trail of alternating paws.
const FEET: [[(f32, f32); 2]; 2] = [
    // Walking left: the right foot is the far one, the left one leads.
    [(2.0, 0.6), (6.0, -1.0)],
    // Walking right: the left foot is the far one, the right one leads.
    [(2.0, -1.0), (6.0, 0.6)],
];

/// A number from -1 to 1 for `seed`, the same each time.
fn jitter(seed: u32) -> f32 {
    let h = seed.wrapping_mul(0x9E37_79B9) ^ (seed >> 15);
    let h = h.wrapping_mul(0x85EB_CA6B) ^ (h >> 13);
    (h >> 8) as f32 / (1u32 << 23) as f32 - 1.0
}
/// Walked both ways, the left walk's prints sit this far along, between the
/// right walk's (world units).
const BOTH_WAYS_ALONG: f32 = 2.0;

pub(super) struct Pawprints {
    /// The drawings, as `ART`.
    art: Vec<usvg::Tree>,
    /// Each drawing rasterised at one view's scale (its key).
    raster: Option<(u32, Vec<Option<Pixmap>>)>,
}

fn index(dirt: Dirt, left: bool, level: usize, left_foot: bool) -> usize {
    let dirt = DIRTS.iter().position(|&d| d == dirt).unwrap_or(0);
    ((dirt * 2 + usize::from(!left)) * LEVELS + level) * 2 + usize::from(!left_foot)
}

impl Pawprints {
    pub(super) fn new() -> Self {
        let art = ART
            .iter()
            .flatten()
            .flatten()
            .flatten()
            .map(|svg| {
                usvg::Tree::from_str(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("pawprint doesn't parse: {e}"))
            })
            .collect();
        Self { art, raster: None }
    }

    fn pixmap(&mut self, i: usize, view: &View) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            self.raster = Some((key, vec![None; self.art.len()]));
        }
        let (_, all) = self.raster.as_mut()?;
        if all[i].is_none() {
            let tree = &self.art[i];
            all[i] = super::rasterise(tree, LENGTH / tree.size().width() * view.scale, false);
        }
        all[i].as_ref()
    }

    /// Draw the pawprints of `strips` into `out`, in `dirt`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, strips: &[Footprints], dirt: Dirt) {
        for strip in strips {
            let lefts = strip.walks.iter().filter(|&&l| l).count();
            let rights = strip.walks.len() - lefts;
            let both = lefts > 0 && rights > 0;
            for (left, walks) in [(false, rights), (true, lefts)] {
                if walks == 0 {
                    continue;
                }
                let level = walks.min(LEVELS) - 1;
                let along = if left && both { BOTH_WAYS_ALONG } else { 0.0 };
                for (foot, &(dx, dy)) in FEET[usize::from(!left)].iter().enumerate() {
                    let left_foot = (foot == 0) != left;
                    let Some(p) = self.pixmap(index(dirt, left, level, left_foot), view) else {
                        continue;
                    };
                    let seed = (strip.at.x * 4 + foot as u32 * 2 + u32::from(left)) * 2;
                    let x = strip.at.x as f32 + (dx + along) % 8.0 + STRAY.0 * jitter(seed);
                    let y = strip.at.y as f32 + dy + STRAY.1 * jitter(seed + 1);
                    let (x, y) = (view.x(x), view.y(y));
                    super::blend(
                        out,
                        view.width,
                        p,
                        (x - p.width() as f32 / 2.0).round() as i32,
                        (y - p.height() as f32 / 2.0).round() as i32,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_parses_in_its_place() {
        let paws = Pawprints::new();
        assert_eq!(paws.art.len(), 3 * 2 * LEVELS * 2);
        assert_eq!(index(Dirt::Mud, false, 3, false), paws.art.len() - 1);
        assert_eq!(index(Dirt::Cream, true, 0, true), 0);
    }

    #[test]
    fn strays_a_little_each_its_own_way() {
        let all: Vec<f32> = (0..200).map(jitter).collect();
        assert!(all.iter().all(|j| (-1.0..=1.0).contains(j)));
        assert!(all.iter().any(|&j| j < -0.5) && all.iter().any(|&j| j > 0.5));
        assert_eq!(jitter(7), jitter(7));
    }
}
