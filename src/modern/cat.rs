//! The alley cat's art, and which piece shows for each pose.
//!
//! The walk and run cycles are the rigged cat's, exported from Blender as one
//! SVG per frame (`assets/modern/cat/cycles/`): the walk is one 32-frame
//! stride; the run is four 16-frame strides, each a little different. A
//! stopped cat sits and plays idle animations, one after another: blinking,
//! washing (six drawn frames) and waving its tail (rigged, 24 frames). Every
//! frame of a cycle shares one page, its bottom on the ground. A hop straight
//! up has its own four drawings: crouched, stretched up, tucked at the top,
//! legs down to land.

use std::f32::consts::TAU;

use crate::scene::{CatInfo, CatPose};

macro_rules! art {
    ($($name:expr),* $(,)?) => {
        &[$(($name, include_str!(concat!("../../assets/modern/cat/", $name, ".svg")))),*]
    };
}

macro_rules! cycle {
    ($dir:literal, $stem:literal, $($n:literal),* $(,)?) => {
        art!($(concat!("cycles/", $dir, "/", $stem, "_", $n)),*)
    };
}

const POSES: &[(&str, &str)] = art!(
    "jump/jump_1",
    "jump/jump_2",
    "jump/jump_3",
    "fall_1",
    "fall_2",
    "cat_sitting",
    "cat_sitting_blink",
    "hang_1",
    "hang_2",
);
const WALK_FRAMES: &[(&str, &str)] = cycle!(
    "walk",
    "cat_walk_cycle",
    "01",
    "02",
    "03",
    "04",
    "05",
    "06",
    "07",
    "08",
    "09",
    "10",
    "11",
    "12",
    "13",
    "14",
    "15",
    "16",
    "17",
    "18",
    "19",
    "20",
    "21",
    "22",
    "23",
    "24",
    "25",
    "26",
    "27",
    "28",
    "29",
    "30",
    "31",
    "32",
);
const RUN_FRAMES: &[(&str, &str)] = cycle!(
    "run",
    "cat_run_cycle",
    "01",
    "02",
    "03",
    "04",
    "05",
    "06",
    "07",
    "08",
    "09",
    "10",
    "11",
    "12",
    "13",
    "14",
    "15",
    "16",
    "17",
    "18",
    "19",
    "20",
    "21",
    "22",
    "23",
    "24",
    "25",
    "26",
    "27",
    "28",
    "29",
    "30",
    "31",
    "32",
    "33",
    "34",
    "35",
    "36",
    "37",
    "38",
    "39",
    "40",
    "41",
    "42",
    "43",
    "44",
    "45",
    "46",
    "47",
    "48",
    "49",
    "50",
    "51",
    "52",
    "53",
    "54",
    "55",
    "56",
    "57",
    "58",
    "59",
    "60",
    "61",
    "62",
    "63",
    "64",
);
const IDLE_FRAMES: &[(&str, &str)] =
    cycle!("idle", "cat_idle_cycle", "01", "02", "03", "04", "05", "06",);
const SIT_TAIL_FRAMES: &[(&str, &str)] = cycle!(
    "sit_tail",
    "cat_sit_tail_cycle",
    "01",
    "02",
    "03",
    "04",
    "05",
    "06",
    "07",
    "08",
    "09",
    "10",
    "11",
    "12",
    "13",
    "14",
    "15",
    "16",
    "17",
    "18",
    "19",
    "20",
    "21",
    "22",
    "23",
    "24",
);

const HOP_FRAMES: &[(&str, &str)] = art!("hop/hop_1", "hop/hop_2", "hop/hop_3", "hop/hop_4");
/// The cat eating from a bowl: arriving, head down, biting (eyes open, then
/// shut), the last crumbs; and after emptying it, lifting its head, sitting
/// back and licking its lips.
const EAT_FRAMES: &[(&str, &str)] = art!(
    "eat_arrive",
    "eat_down",
    "eat_bite",
    "eat_bite_shut",
    "eat_crumbs",
    "eat_lift",
    "eat_sit",
    "lick_open",
    "lick_shut",
);

/// Every piece of art, in one list: the poses, the walk, the run, then the
/// idle animations' frames.
pub(super) static FRAMES: std::sync::LazyLock<Vec<(&str, &str)>> = std::sync::LazyLock::new(|| {
    [
        POSES,
        WALK_FRAMES,
        RUN_FRAMES,
        IDLE_FRAMES,
        SIT_TAIL_FRAMES,
        HOP_FRAMES,
        EAT_FRAMES,
    ]
    .concat()
});

/// The leap's drawings: crouched to spring, rising, coming down.
pub(super) const JUMP_CROUCH: usize = 0;
pub(super) const JUMP_UP: usize = 1;
const JUMP_DOWN: usize = 2;
const TUMBLE: [usize; 2] = [3, 4];
const SIT: usize = 5;
const SIT_BLINK: usize = 6;
pub(super) const HANG: usize = 7;
const WALK: usize = 9;
const _: () = assert!(POSES.len() == WALK);
const WALK_CYCLE: usize = 32;
const RUN: usize = WALK + WALK_CYCLE;
/// The run clip: four strides of 16 frames.
const RUN_STRIDES: usize = 4;
const RUN_CYCLE: usize = 16 * RUN_STRIDES;
const IDLE: usize = RUN + RUN_CYCLE;
const IDLE_CYCLE: usize = 6;
const _: () = assert!(IDLE_FRAMES.len() == IDLE_CYCLE);
const SIT_TAIL: usize = IDLE + IDLE_CYCLE;
const SIT_TAIL_CYCLE: usize = 24;
const _: () = assert!(SIT_TAIL_FRAMES.len() == SIT_TAIL_CYCLE);
/// The hop's drawings: crouched, stretched up, tucked, landing.
const HOP: usize = SIT_TAIL + SIT_TAIL_CYCLE;
pub(super) const HOP_CROUCH: usize = HOP;
const HOP_UP: usize = HOP + 1;
const HOP_TOP: usize = HOP + 2;
const HOP_DOWN: usize = HOP + 3;
/// The eating drawings, in `EAT_FRAMES`' order.
const EAT: usize = HOP + 4;
const EAT_ARRIVE: usize = EAT;
const EAT_DOWN: usize = EAT + 1;
const EAT_BITE: usize = EAT + 2;
const EAT_BITE_SHUT: usize = EAT + 3;
const EAT_CRUMBS: usize = EAT + 4;
const EAT_LIFT: usize = EAT + 5;
const EAT_SIT: usize = EAT + 6;
const LICK_OPEN: usize = EAT + 7;
const LICK_SHUT: usize = EAT + 8;

/// Arriving at the bowl, the cat stops a moment before its head goes down
/// (seconds).
const ARRIVING: f32 = 0.1;
/// Each bite: head down, the bite, eyes shut, the bite again; on the last
/// helping it noses the crumbs instead of going down.
const BITE: [usize; 4] = [EAT_DOWN, EAT_BITE, EAT_BITE_SHUT, EAT_BITE];

/// The drawing for a cat that has eaten `eating` seconds, `chew` through
/// its bite (the game's chew count), at a bowl with only its last helping
/// left or not.
pub(super) fn eating_frame(eating: f32, chew: u8, last_helping: bool) -> usize {
    if eating < ARRIVING {
        return EAT_ARRIVE;
    }
    match BITE[usize::from(chew) * BITE.len() / 256] {
        EAT_DOWN if last_helping => EAT_CRUMBS,
        art => art,
    }
}

/// After emptying a bowl: lifting its head, sitting back, licking its lips
/// eyes open, then shut, each this many seconds.
const FINISHING: [(usize, f32); 4] = [
    (EAT_LIFT, 0.35),
    (EAT_SIT, 0.4),
    (LICK_OPEN, 0.4),
    (LICK_SHUT, 0.5),
];

/// The drawing for a cat that emptied a bowl `since` seconds ago, while it
/// is still finishing.
pub(super) fn finishing_frame(since: f32) -> Option<usize> {
    let mut t = since;
    for (art, long) in FINISHING {
        if t < long {
            return Some(art);
        }
        t -= long;
    }
    None
}

/// How long a leaping or hopping cat shows crouched as it springs, and a
/// hopping one tucked as it starts down, in seconds.
const SPRING: f32 = 0.06;
const HOP_TUCK: f32 = 0.12;
/// How long a cat that has hopped stays crouched once it lands.
pub(super) const HOP_LANDING: f32 = 0.1;

/// An idle animation: art (an index into `FRAMES`) and seconds shown, from
/// and back to the sitting cat.
type Idle = Vec<(usize, f32)>;

/// The idle animations, and how often each is picked (relative weights).
/// The first is the one a cat starts with when it stops.
static IDLES: std::sync::LazyLock<Vec<(Idle, u32)>> = std::sync::LazyLock::new(|| {
    let blink = 0.15;
    let wash = [
        (0, 0.5),
        (1, 0.35),
        (2, 0.35),
        (3, 0.35),
        (2, 0.35),
        (3, 0.35),
        (4, 0.5),
        (5, 0.4),
    ]
    .map(|(f, d)| (IDLE + f, d));
    let tail = (0..SIT_TAIL_CYCLE).map(|f| (SIT_TAIL + f, 1.0 / 12.0));
    vec![
        // Sitting, looking about.
        (vec![(SIT, 2.0)], 2),
        // A blink.
        (vec![(SIT, 1.2), (SIT_BLINK, blink), (SIT, 1.0)], 3),
        // Two quick blinks.
        (
            vec![
                (SIT, 0.8),
                (SIT_BLINK, blink),
                (SIT, 0.15),
                (SIT_BLINK, blink),
                (SIT, 1.0),
            ],
            1,
        ),
        // Washing a paw, twice.
        (
            wash.iter()
                .chain(&wash)
                .copied()
                .chain([(SIT, 0.5)])
                .collect(),
            2,
        ),
        // Waving the tail, twice.
        (tail.clone().chain(tail).chain([(SIT, 0.5)]).collect(), 2),
    ]
});

/// Plays idle animations one after another, picked at random, while the cat
/// stays stopped.
pub(super) struct Idler {
    rng: u32,
    /// The animation playing and when (seconds stopped) it started.
    playing: usize,
    started: f32,
}

impl Idler {
    /// A cat that has just stopped; `seed` varies the picks.
    pub(super) fn new(seed: u32) -> Self {
        Self {
            rng: seed | 1,
            playing: 0,
            started: 0.0,
        }
    }

    /// The art `t` seconds after the cat stopped.
    fn art(&mut self, t: f32) -> usize {
        loop {
            let idle = &IDLES[self.playing].0;
            let mut at = t - self.started;
            for &(art, d) in idle {
                if at < d {
                    return art;
                }
                at -= d;
            }
            self.started += idle.iter().map(|(_, d)| d).sum::<f32>();
            self.playing = self.pick();
        }
    }

    /// The next animation: weighted at random, never washing or waving twice
    /// in a row.
    fn pick(&mut self) -> usize {
        let total: u32 = IDLES.iter().map(|(_, w)| w).sum();
        loop {
            // xorshift
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            let mut r = self.rng % total;
            let next = IDLES
                .iter()
                .position(|(_, w)| {
                    let hit = r < *w;
                    r = r.saturating_sub(*w);
                    hit
                })
                .expect("within the total");
            if next != self.playing || next < 3 {
                return next;
            }
        }
    }
}

/// World units covered by one pass through a cycle's frames. The walk:
/// the ground its planted paws cover in the art, 460 drawing units
/// (each drawn at `WALK_ART_SCALE` user units), so its feet never slide; the
/// game walks the cat at a pace its legs can carry. The run clip: four
/// strides, its feet locked to the ground the same way.
pub(super) const WALK_STRIDE: f32 = 460.0 * WALK_ART_SCALE * super::CAT_SCALE * WALK_LEGS_SLOWER;
/// The legs cycle this many times slower than the paws' ground would need:
/// a calmer step for a cat that covers more ground (its feet slide a little).
/// (Set with the rigged walk's 460-unit stride so the legs keep the cadence
/// they had with the old 280-unit art: 460 x 2.92 = 280 x 4.8.)
const WALK_LEGS_SLOWER: f32 = 2.92;
/// The walk frames' user units per drawing unit (their width over viewBox).
const WALK_ART_SCALE: f32 = 0.226_231_2;
pub(super) const RUN_STRIDE: f32 =
    256.0 * RUN_ART_SCALE * super::CAT_SCALE * RUN_STRIDES as f32 * RUN_LEGS_SLOWER;
/// The gallop's legs cycle this much slower than its paws' ground would need,
/// so a faster run doesn't whirl its legs (they slide a little).
const RUN_LEGS_SLOWER: f32 = 5.2;
/// The run frames' user units per drawing unit (their width over viewBox);
/// a gallop stride covers 256 drawing units of ground.
const RUN_ART_SCALE: f32 = 0.274_503;

/// The art placed as one: a cycle's frames, or the sitting cat with its
/// blink and tail wave, share where the cat stands in them, so it doesn't
/// shift when the frame changes. Single poses are their own group.
pub(super) fn group_of(art: usize) -> usize {
    match art {
        a if a >= HOP => a,
        SIT | SIT_BLINK => usize::MAX,
        a if a >= SIT_TAIL => usize::MAX,
        a if a >= IDLE => usize::MAX - 1,
        a if a >= RUN => usize::MAX - 2,
        a if a >= WALK => usize::MAX - 3,
        a => a,
    }
}

/// How long the cat has been in its pose, as the renderer saw it.
pub(super) struct Moment<'a> {
    /// How far through its stride a walking cat is, in radians, and whether
    /// it is shown running.
    pub stride: f32,
    pub running: bool,
    /// How long a standing cat has stood, in seconds, and its idle player.
    pub standing: f32,
    pub idler: &'a mut Idler,
    /// For a falling cat that didn't jump (it dropped or was knocked off):
    /// how long it has been falling, in seconds.
    pub tumbling: Option<f32>,
    /// For a cat hopping straight up: how long it has been rising, or
    /// falling, in seconds; for one that has just landed from a hop, how
    /// long ago it did.
    pub hopping: Option<f32>,
    /// For a cat leaping sideways off the ground: how long ago it sprang,
    /// in seconds.
    pub leaping: Option<f32>,
}

/// The hanging cat kicking its legs.
pub(super) const HANG_KICK: usize = HANG + 1;
/// It kicks every this many seconds, each kick this long; and sways this
/// many degrees each way about its grip, once every this many seconds.
const KICK_EVERY: f32 = 2.6;
const KICK_TIME: f32 = 0.8;
const SWAY_DEGREES: f32 = 4.0;
const SWAY_TIME: f32 = 1.9;

/// A cat that has hung `hanging` seconds: how far into a kick it is (0
/// hanging still, 1 legs kicked out), and its sway, in degrees.
pub(super) fn dangle(hanging: f32) -> (f32, f32) {
    // The last part of each period is a kick.
    let into = hanging % KICK_EVERY - (KICK_EVERY - KICK_TIME);
    let kick = if into > 0.0 {
        (std::f32::consts::PI * into / KICK_TIME).sin()
    } else {
        0.0
    };
    let sway = SWAY_DEGREES * (std::f32::consts::TAU * hanging / SWAY_TIME).sin();
    (kick, sway)
}

/// The tumbling cat turns over every this many seconds.
const TUMBLE_TIME: f32 = 0.15;

/// The piece of art for the cat as the game last drew it.
pub(super) fn frame_for(cat: CatInfo, m: Moment) -> usize {
    let stride = m.stride;
    match cat.pose {
        CatPose::Walk => {
            let (first, frames) = if m.running {
                (RUN, RUN_CYCLE)
            } else {
                (WALK, WALK_CYCLE)
            };
            first + ((stride / TAU * frames as f32) as usize).min(frames - 1)
        }
        CatPose::Jump => match m.hopping {
            Some(t) if t < SPRING => HOP_CROUCH,
            Some(_) => HOP_UP,
            None if m.leaping.is_some_and(|t| t < SPRING) => JUMP_CROUCH,
            None => JUMP_UP,
        },
        // Dropping by its own choice: straight down, upright as coming down
        // from a hop; to a side, stretched out as leaping up (the renderer
        // points it down).
        CatPose::Fall if cat.leapt_down && cat.facing_left.is_none() => HOP_DOWN,
        CatPose::Fall if cat.leapt_down => JUMP_UP,
        CatPose::Fall => match (m.tumbling, m.hopping) {
            (Some(t), _) => TUMBLE[(t / TUMBLE_TIME) as usize % TUMBLE.len()],
            (None, Some(t)) if t < HOP_TUCK => HOP_TOP,
            (None, Some(_)) => HOP_DOWN,
            (None, None) => JUMP_DOWN,
        },
        // Hanging (the renderer sways it, and mixes in its kick: see
        // `dangle`).
        CatPose::Hang => HANG,
        // Landing from a hop, it crouches a moment.
        CatPose::Stand if m.hopping.is_some_and(|t| t < HOP_LANDING) => HOP_CROUCH,
        // A cat that stops sits down and plays idle animations.
        CatPose::Stand => m.idler.art(m.standing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk_frame(cat: CatInfo, stride: f32) -> &'static str {
        let mut idler = Idler::new(1);
        FRAMES[frame_for(
            cat,
            Moment {
                stride,
                running: cat.running,
                standing: 0.0,
                idler: &mut idler,
                tumbling: None,
                hopping: None,
                leaping: None,
            },
        )]
        .0
    }

    fn cat(pose: CatPose, speed: u32) -> CatInfo {
        CatInfo {
            pose,
            facing_left: Some(false),
            x: 0,
            y: 0,
            speed,
            running: speed >= crate::cat_state::MODERN_RUN_SPEED,
            leapt_down: false,
        }
    }

    #[test]
    fn a_chosen_way_down_is_the_leap_not_the_fall() {
        let mut idler = Idler::new(1);
        let down = CatInfo {
            leapt_down: true,
            ..cat(CatPose::Fall, 2)
        };
        let moment = Moment {
            stride: 0.0,
            running: false,
            standing: 0.0,
            idler: &mut idler,
            tumbling: None,
            hopping: None,
            leaping: None,
        };
        assert_eq!(FRAMES[frame_for(down, moment)].0, "jump/jump_2");
        let straight = CatInfo {
            facing_left: None,
            ..down
        };
        let moment = Moment {
            stride: 0.0,
            running: false,
            standing: 0.0,
            idler: &mut idler,
            tumbling: None,
            hopping: None,
            leaping: None,
        };
        assert_eq!(FRAMES[frame_for(straight, moment)].0, "hop/hop_4");
    }

    #[test]
    fn indices_name_the_right_art() {
        assert_eq!(FRAMES[JUMP_CROUCH].0, "jump/jump_1");
        assert_eq!(FRAMES[JUMP_UP].0, "jump/jump_2");
        assert_eq!(FRAMES[JUMP_DOWN].0, "jump/jump_3");
        assert_eq!(FRAMES[SIT].0, "cat_sitting");
        assert_eq!(FRAMES[SIT_BLINK].0, "cat_sitting_blink");
        assert_eq!(FRAMES[TUMBLE[0]].0, "fall_1");
        assert_eq!(FRAMES[TUMBLE[1]].0, "fall_2");
        assert_eq!(FRAMES[SIT_TAIL].0, "cycles/sit_tail/cat_sit_tail_cycle_01");
        assert_eq!(FRAMES[HANG].0, "hang_1");
        for i in 0..WALK_CYCLE {
            assert_eq!(
                FRAMES[WALK + i].0,
                format!("cycles/walk/cat_walk_cycle_{:02}", i + 1)
            );
        }
        for i in 0..RUN_CYCLE {
            assert_eq!(
                FRAMES[RUN + i].0,
                format!("cycles/run/cat_run_cycle_{:02}", i + 1)
            );
        }
        for i in 0..IDLE_CYCLE {
            assert_eq!(
                FRAMES[IDLE + i].0,
                format!("cycles/idle/cat_idle_cycle_{:02}", i + 1)
            );
        }
        for (i, art) in [HOP_CROUCH, HOP_UP, HOP_TOP, HOP_DOWN]
            .into_iter()
            .enumerate()
        {
            assert_eq!(FRAMES[art].0, format!("hop/hop_{}", i + 1));
        }
        assert_eq!(FRAMES[HANG_KICK].0, "hang_2");
        assert_eq!(FRAMES[EAT_ARRIVE].0, "eat_arrive");
        assert_eq!(FRAMES[EAT_CRUMBS].0, "eat_crumbs");
        assert_eq!(FRAMES[LICK_SHUT].0, "lick_shut");
        assert_eq!(FRAMES.len(), LICK_SHUT + 1);
    }

    #[test]
    fn eats_bite_by_bite_and_licks_its_lips_after() {
        assert_eq!(eating_frame(0.0, 0, false), EAT_ARRIVE);
        let bite: Vec<usize> = (0..4).map(|i| eating_frame(1.0, i * 64, false)).collect();
        assert_eq!(bite, BITE);
        assert_eq!(eating_frame(1.0, 0, true), EAT_CRUMBS);
        assert_eq!(finishing_frame(0.0), Some(EAT_LIFT));
        assert_eq!(finishing_frame(1.0), Some(LICK_OPEN));
        assert_eq!(finishing_frame(1.6), Some(LICK_SHUT));
        assert_eq!(finishing_frame(2.0), None);
    }

    #[test]
    fn stride_picks_the_frame() {
        assert_eq!(
            walk_frame(cat(CatPose::Walk, 2), 0.0),
            "cycles/walk/cat_walk_cycle_01"
        );
        assert_eq!(
            walk_frame(cat(CatPose::Walk, 7), TAU / 2.0),
            "cycles/walk/cat_walk_cycle_17"
        );
        assert_eq!(
            walk_frame(cat(CatPose::Walk, 8), 0.0),
            "cycles/run/cat_run_cycle_01"
        );
        assert_eq!(
            walk_frame(cat(CatPose::Walk, 8), TAU - 0.001),
            "cycles/run/cat_run_cycle_64"
        );
    }

    #[test]
    fn a_stopped_cat_sits_then_plays_idle_animations() {
        let mut idler = Idler::new(7);
        let mut seen = std::collections::BTreeSet::new();
        // It starts sitting; over a few minutes every animation comes up.
        assert_eq!(idler.art(0.0), SIT);
        let mut t = 0.0;
        while t < 300.0 {
            seen.insert(
                FRAMES[idler.art(t)]
                    .0
                    .split('_')
                    .next()
                    .unwrap()
                    .to_string(),
            );
            t += 1.0 / 30.0;
        }
        for name in ["cat", "cycles/idle/cat", "cycles/sit"] {
            assert!(
                seen.iter().any(|s| s.starts_with(name)),
                "{name} in {seen:?}"
            );
        }
        assert!(seen.contains("cat") && (0..IDLES.len()).all(|i| !IDLES[i].0.is_empty()));
    }

    #[test]
    fn every_idle_animation_starts_and_ends_sitting() {
        for (idle, _) in IDLES.iter() {
            let (first, last) = (idle[0].0, idle[idle.len() - 1].0);
            assert!(
                matches!(first, SIT | IDLE) || first == SIT_TAIL,
                "starts at {}",
                FRAMES[first].0
            );
            assert_eq!(last, SIT, "ends at {}", FRAMES[last].0);
        }
    }

    #[test]
    fn a_hanging_cat_sways_and_now_and_then_kicks() {
        // Still at first, then a kick, out and back.
        assert_eq!(dangle(0.0), (0.0, 0.0));
        let start = KICK_EVERY - KICK_TIME;
        assert!(dangle(start + KICK_TIME / 2.0).0 > 0.99);
        assert!(dangle(KICK_EVERY - 0.01).0 < 0.1);
        assert_eq!(dangle(start / 2.0).0, 0.0);
        let sways: Vec<f32> = (0..40).map(|i| dangle(i as f32 * 0.1).1).collect();
        assert!(sways.iter().all(|s| s.abs() <= SWAY_DEGREES));
        assert!(sways.iter().any(|&s| s > 3.0) && sways.iter().any(|&s| s < -3.0));
    }

    #[test]
    fn a_dropped_cat_tumbles_and_a_jumping_one_lands() {
        let mut idler = Idler::new(1);
        let mut at = |pose, tumbling, hopping| {
            FRAMES[frame_for(
                cat(pose, 2),
                Moment {
                    stride: 0.0,
                    running: false,
                    standing: 0.0,
                    idler: &mut idler,
                    tumbling,
                    hopping,
                    leaping: None,
                },
            )]
            .0
        };
        assert_eq!(at(CatPose::Fall, None, None), "jump/jump_3");
        assert_eq!(at(CatPose::Fall, Some(0.0), None), "fall_1");
        assert_eq!(at(CatPose::Fall, Some(TUMBLE_TIME + 0.01), None), "fall_2");
        // Straight up and down: crouch, stretch, tuck, land, crouch.
        assert_eq!(at(CatPose::Jump, None, Some(0.0)), "hop/hop_1");
        assert_eq!(at(CatPose::Jump, None, Some(0.1)), "hop/hop_2");
        assert_eq!(at(CatPose::Fall, None, Some(0.0)), "hop/hop_3");
        assert_eq!(at(CatPose::Fall, None, Some(0.2)), "hop/hop_4");
        assert_eq!(at(CatPose::Stand, None, Some(0.0)), "hop/hop_1");
        assert_eq!(at(CatPose::Stand, None, Some(1.0)), "cat_sitting");
        // Leaping sideways: crouched as it springs, then stretched out.
        let leap = |leaping| {
            let mut idler = Idler::new(1);
            let moment = Moment {
                stride: 0.0,
                running: false,
                standing: 0.0,
                idler: &mut idler,
                tumbling: None,
                hopping: None,
                leaping,
            };
            FRAMES[frame_for(cat(CatPose::Jump, 2), moment)].0
        };
        assert_eq!(leap(Some(0.0)), "jump/jump_1");
        assert_eq!(leap(Some(SPRING)), "jump/jump_2");
        assert_eq!(leap(None), "jump/jump_2");
    }
}
