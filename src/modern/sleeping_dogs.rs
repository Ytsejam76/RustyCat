//! The sleeping dogs room's dogs and bowls in the modern look.
//!
//! The game says where each dog sleeps, which way it faces and how close it
//! is to waking (its stir: 0 asleep, 1 stirring, 2 about to wake). Asleep,
//! a dog breathes, its snore bubble swelling and shrinking, each in its own
//! time; as it stirs it lifts its head, dozing, then opens one eye; about to
//! wake, both; settling back, the same the other way.

use std::time::{Duration, Instant};

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::View;
use crate::scene::{Bowl, SleepingDog};

macro_rules! dogs {
    ($($name:literal),* $(,)?) => {
        [$(include_str!(concat!("../../assets/modern/dogs/", $name, ".svg"))),*]
    };
}

/// The drawings, all on the same page (some traced on a slightly smaller
/// one: the same picture, scaled), so they line up drawn at the page's
/// width.
const ART: [&str; 9] = dogs!(
    "sleep_1",
    "sleep_2",
    "sleep_3",
    "doze_1",
    "doze_2",
    "one_eye",
    "both_eyes",
    "bowl_full",
    "bowl_empty",
);
const SLEEP: [usize; 3] = [0, 1, 2];
const DOZE: [usize; 2] = [3, 4];
const ONE_EYE: usize = 5;
const BOTH_EYES: usize = 6;
const BOWL_FULL: usize = 7;
const BOWL_EMPTY: usize = 8;

/// A bowl's page width in the world: a little wider than the original's
/// bowl (16 pixels), seen from a little above.
const BOWL_WIDTH: f32 = 13.0;
/// The bowl rests this far above the bottom of the original's picture
/// (world units).
const BOWL_ABOVE: f32 = 0.5;

/// The page's width in the world: the dog on it is a little narrower. Kept
/// low enough that the dogs don't hide the bowls on the step behind them.
const PAGE_WIDTH: f32 = 38.0;
/// Where on the page the dog's paws rest (a share of its height), and its
/// middle across (a share of its width).
const PAWS: f32 = 0.9;
const MIDDLE: f32 = 0.5;
/// The paws rest on the step's line, where its bowls stand: the bowls'
/// pictures end this far below the dogs' (world units; the original's dogs
/// lie a little up the step from their bowls).
const STEP_BELOW_DOG: f32 = 3.0;
/// The paws rest this far above the bottom of the original's picture
/// (world units): on the bowls' line.
const PAWS_ABOVE: f32 = BOWL_ABOVE - STEP_BELOW_DOG;

/// One breath: in through the three sleeping drawings and out again.
const BREATH: Duration = Duration::from_millis(2400);
/// How long the dog dozes, head up, as it stirs (each of the two drawings
/// half of it), before an eye opens; and settling back.
const DOZING: Duration = Duration::from_millis(700);

/// Which of the room's things to draw: those behind the cat, or those in
/// front of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pass {
    Behind,
    Front,
}

/// From the top of the cat's sprite to its paws, in pixels: what rests
/// lower than that is in front of it.
const CAT_FEET: u32 = 12;

/// Something else standing on the room's floor (the broom): the row it
/// rests on, and how to draw it into the canvas.
pub(super) type OnTheFloor<'a> = (u32, &'a mut dyn FnMut(&mut [u8]));

/// A dog as shown: its stir, the stir it had before, and since when.
#[derive(Clone, Copy, Debug)]
struct Shown {
    stir: u8,
    was: u8,
    since: Instant,
}

pub(super) struct SleepingDogs {
    art: Vec<super::Art>,
    /// Each drawing at one view's scale (its key), and mirrored.
    raster: Option<(u32, Vec<[Option<Pixmap>; 2]>)>,
    /// Each spot's dog, as shown.
    shown: Vec<Option<Shown>>,
    /// When the room was first drawn, for the breathing.
    started: Option<Instant>,
}

impl SleepingDogs {
    pub(super) fn new() -> Self {
        let art = ART
            .iter()
            .map(|svg| {
                super::Art::parse(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("dog doesn't parse: {e}"))
            })
            .collect();
        Self {
            art,
            raster: None,
            shown: Vec::new(),
            started: None,
        }
    }

    /// Whether the dogs are moving (they breathe while there are any).
    pub(super) fn animating(&self) -> bool {
        self.shown.iter().any(Option::is_some)
    }

    /// The drawing for a dog as shown at `now`, breathing from `breathing`
    /// (seconds): a drawing, the next one it is fading into, and how far.
    fn drawing(dog: &Shown, now: Instant, breathing: f32) -> (usize, usize, f32) {
        let t = now.duration_since(dog.since);
        let dozing = t < DOZING;
        let first_half = t < DOZING / 2;
        let one = |art| (art, art, 0.0);
        match dog.stir {
            // Settling: eyes shut, head going down.
            0 if dog.was > 0 && dozing => one(if first_half { DOZE[1] } else { DOZE[0] }),
            0 => {
                // In through the three and out again, each fading into the
                // next.
                const BREATHING: [usize; 4] = [SLEEP[0], SLEEP[1], SLEEP[2], SLEEP[1]];
                let k = (breathing / BREATH.as_secs_f32()).fract() * BREATHING.len() as f32;
                let i = k as usize % BREATHING.len();
                let f = k.fract();
                (
                    BREATHING[i],
                    BREATHING[(i + 1) % BREATHING.len()],
                    f * f * (3.0 - 2.0 * f),
                )
            }
            1 if dog.was == 0 && dozing => one(if first_half { DOZE[0] } else { DOZE[1] }),
            1 => one(ONE_EYE),
            _ => one(BOTH_EYES),
        }
    }

    /// Drawing `art`, mirrored or not, at `view`'s scale, `width` wide in
    /// the world.
    fn pixmap(&mut self, art: usize, flip: bool, view: &View, width: f32) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            self.raster = Some((key, vec![[None, None]; self.art.len()]));
        }
        let (_, all) = self.raster.as_mut()?;
        let slot = &mut all[art][usize::from(flip)];
        if slot.is_none() {
            let tree = &self.art[art];
            *slot = super::rasterise(tree, width / tree.size().width() * view.scale, flip);
        }
        slot.as_ref()
    }

    /// Draw the room's dogs and bowls into `out`, the canvas of `view`, at
    /// `now`, back to front: those behind the cat (at row `cat`, its top, if
    /// it is in the room), or those in front of it, drawn after it. In front
    /// of it are the bowls on its step and below (it walks behind them, as
    /// in the original) and the dogs on the steps below.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        (dogs, bowls): (&[SleepingDog], &[Bowl]),
        (cat, pass): (Option<u32>, Pass),
        // Something else standing on the floor among them (the broom): where
        // it rests, and how to draw it.
        other: Option<OnTheFloor>,
        now: Instant,
    ) {
        if pass == Pass::Front && cat.is_none() {
            return;
        }
        if dogs.is_empty() && bowls.is_empty() && other.is_none() {
            self.shown.clear();
            self.started = None;
            return;
        }
        let started = *self.started.get_or_insert(now);
        // Follow the game's stirs (once a frame: on the pass behind).
        let spots = dogs.iter().map(|d| d.spot + 1).max().unwrap_or(0);
        self.shown.resize(spots.max(self.shown.len()), None);
        for (spot, shown) in self.shown.iter_mut().enumerate() {
            if pass == Pass::Front {
                break;
            }
            *shown = match (dogs.iter().find(|d| d.spot == spot), *shown) {
                (None, _) => None,
                (Some(d), Some(s)) if s.stir == d.stir => Some(s),
                (Some(d), Some(s)) => Some(Shown {
                    stir: d.stir,
                    was: s.stir,
                    since: now,
                }),
                (Some(d), None) => Some(Shown {
                    stir: d.stir,
                    was: d.stir,
                    since: now,
                }),
            };
        }

        // Back to front: what rests further back first.
        enum Thing<'a> {
            Dog(&'a SleepingDog),
            Bowl(&'a Bowl),
            Other,
        }
        let (other_rests, mut other_draw) = match other {
            Some((rests, draw)) => (Some(rests), Some(draw)),
            None => (None, None),
        };
        let mut things: Vec<(u32, Thing)> = dogs
            .iter()
            .map(|d| (d.at.y + d.at.h, Thing::Dog(d)))
            .chain(bowls.iter().map(|b| (b.at.y + b.at.h, Thing::Bowl(b))))
            .chain(other_rests.map(|r| (r, Thing::Other)))
            .collect();
        things.sort_by_key(|(bottom, _)| *bottom);
        let in_front = |thing: &Thing| match (cat, thing) {
            (None, _) => false,
            (Some(y), Thing::Dog(d)) => d.at.y > y,
            // A bowl's picture ends this far below the top of a cat on its
            // step.
            (Some(y), Thing::Bowl(b)) => b.at.y + b.at.h > y + CAT_FEET,
            (Some(y), Thing::Other) => other_rests.is_some_and(|r| r > y + CAT_FEET),
        };
        for (_, thing) in things {
            if in_front(&thing) != (pass == Pass::Front) {
                continue;
            }
            let (art, flip, width, rect, above, rest) = match thing {
                Thing::Other => {
                    if let Some(draw) = other_draw.as_mut() {
                        draw(out);
                    }
                    continue;
                }
                Thing::Dog(dog) => {
                    let Some(shown) = self.shown.get(dog.spot).copied().flatten() else {
                        continue;
                    };
                    // Each dog breathes in its own time.
                    let breathing = now.duration_since(started).as_secs_f32()
                        + dog.spot as f32 * BREATH.as_secs_f32() * 0.37;
                    (
                        Self::drawing(&shown, now, breathing),
                        dog.facing_left,
                        PAGE_WIDTH,
                        dog.at,
                        PAWS_ABOVE,
                        PAWS,
                    )
                }
                Thing::Bowl(bowl) => (
                    {
                        let art = if bowl.food > 0 { BOWL_FULL } else { BOWL_EMPTY };
                        (art, art, 0.0)
                    },
                    false,
                    BOWL_WIDTH,
                    bowl.at,
                    BOWL_ABOVE,
                    1.0,
                ),
            };
            let (art, next, fade) = art;
            let Some(p) = self.pixmap(art, flip, view, width).cloned() else {
                continue;
            };
            // Fading into the next drawing: the two mixed, then drawn once.
            let p = match self.pixmap(next, flip, view, width) {
                Some(q) if fade > 0.0 && next != art => mix(&p, q, fade).unwrap_or(p),
                _ => p,
            };
            let bottom = (rect.y + rect.h) as f32 - above;
            let middle = rect.x as f32 + rect.w as f32 / 2.0;
            let x = view.x(middle) - p.width() as f32 * MIDDLE;
            let y = view.y(bottom) - p.height() as f32 * rest;
            super::blend(out, view.width, &p, x.round() as i32, y.round() as i32);
        }
    }
}

/// `a` faded `t` of the way into `b` (both the same size).
fn mix(a: &Pixmap, b: &Pixmap, t: f32) -> Option<Pixmap> {
    if (a.width(), a.height()) != (b.width(), b.height()) {
        return None;
    }
    let mut out = a.clone();
    let k = (t.clamp(0.0, 1.0) * 256.0) as u32;
    for (o, &v) in out.data_mut().iter_mut().zip(b.data()) {
        *o = ((u32::from(*o) * (256 - k) + u32::from(v) * k) >> 8) as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_art_parses() {
        assert_eq!(SleepingDogs::new().art.len(), ART.len());
    }

    #[test]
    fn stirs_through_dozing_to_one_eye() {
        let t0 = Instant::now();
        let dog = |stir, was| Shown {
            stir,
            was,
            since: t0,
        };
        let art = |stir, was, t, b| SleepingDogs::drawing(&dog(stir, was), t, b).0;
        assert_eq!(art(1, 0, t0, 0.0), DOZE[0]);
        assert_eq!(art(1, 0, t0 + DOZING, 0.0), ONE_EYE);
        assert_eq!(art(2, 1, t0, 0.0), BOTH_EYES);
        assert_eq!(art(0, 1, t0, 0.0), DOZE[1]);
        let (a, b, f) = SleepingDogs::drawing(&dog(0, 0), t0, 1.0);
        assert!(SLEEP.contains(&a) && SLEEP.contains(&b) && (0.0..=1.0).contains(&f));
    }

    #[test]
    fn mixes_two_drawings() {
        let mut a = Pixmap::new(1, 1).unwrap();
        a.data_mut().copy_from_slice(&[200, 0, 0, 255]);
        let mut b = Pixmap::new(1, 1).unwrap();
        b.data_mut().copy_from_slice(&[0, 0, 200, 255]);
        let m = mix(&a, &b, 0.5).unwrap();
        assert_eq!(m.data(), &[100, 0, 100, 255]);
    }
}
