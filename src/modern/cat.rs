//! The alley cat's art, and which piece shows for each pose.
//!
//! The walk and run cycles are the rigged cat's, exported from Blender as one
//! SVG per frame (`assets/modern/cat/cycles/`): the walk is one 32-frame
//! stride; the run is four 16-frame strides, each a little different; the
//! idle cycle is six drawn frames of the sitting cat washing. Every frame of a
//! cycle shares one page, its bottom on the ground.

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
    "jump_1",
    "jump_2",
    "jump_3",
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

/// Every piece of art, in one list: the poses, the walk, the run, the idle.
pub(super) static FRAMES: std::sync::LazyLock<Vec<(&str, &str)>> =
    std::sync::LazyLock::new(|| [POSES, WALK_FRAMES, RUN_FRAMES, IDLE_FRAMES].concat());

const JUMP_UP: usize = 1;
const JUMP_DOWN: usize = 2;
const SIT: usize = 5;
const SIT_BLINK: usize = 6;
const HANG: usize = 7;
const WALK: usize = 9;
const WALK_CYCLE: usize = 32;
const RUN: usize = WALK + WALK_CYCLE;
/// The run clip: four strides of 16 frames.
const RUN_STRIDES: usize = 4;
const RUN_CYCLE: usize = 16 * RUN_STRIDES;
const IDLE: usize = RUN + RUN_CYCLE;
const IDLE_CYCLE: usize = 6;
const _: () = assert!(IDLE_FRAMES.len() == IDLE_CYCLE);

/// The washing, as (idle frame, seconds shown), at a steady pace: paw up, to
/// the mouth, two licks, a wipe over the face, paw back.
const WASH: &[(usize, f32)] = &[
    (0, 0.5),
    (1, 0.35),
    (2, 0.35),
    (3, 0.35),
    (2, 0.35),
    (3, 0.35),
    (4, 0.5),
    (5, 0.4),
];
/// How long the cat sits looking about before washing, in seconds, and how
/// many times it washes before it sits again.
const SIT_TIME: f32 = 4.5;
/// While sitting it blinks: when, in seconds after sitting down (once, then
/// twice quickly), and how long its eyes stay shut.
const BLINKS: &[f32] = &[1.2, 3.0, 3.3];
const BLINK: f32 = 0.15;
const WASHES: usize = 2;

/// Pixels covered by one pass through a cycle's frames: one walking stride,
/// and the run clip's four strides. The game moves the cat much faster than
/// its legs would carry it, so these set how lively the legs look rather than
/// matching the ground: the walk is about two-thirds of a stride a second.
pub(super) const WALK_STRIDE: f32 = 168.0;
pub(super) const RUN_STRIDE: f32 = 160.0 * RUN_STRIDES as f32;

/// From this speed (pixels per game step; in the modern look the cat speeds
/// up from 2 to 6) the cat runs.
const RUN_SPEED: u32 = 5;

pub(super) fn running(cat: CatInfo) -> bool {
    cat.speed >= RUN_SPEED
}

/// The piece of art for the cat as the game last drew it; `stride` is how
/// far through its stride a walking cat is, in radians, and `standing` how
/// long a standing cat has stood, in seconds.
pub(super) fn frame_for(cat: CatInfo, stride: f32, standing: f32) -> usize {
    match cat.pose {
        CatPose::Walk => {
            let (first, frames) = if running(cat) {
                (RUN, RUN_CYCLE)
            } else {
                (WALK, WALK_CYCLE)
            };
            first + ((stride / TAU * frames as f32) as usize).min(frames - 1)
        }
        CatPose::Jump => JUMP_UP,
        CatPose::Fall => JUMP_DOWN,
        CatPose::Hang => HANG,
        // A cat that stops sits down, then washes now and then.
        CatPose::Stand => idle_art(standing),
    }
}

/// The art `t` seconds after the cat stopped: it sits a while, washes a few
/// times, and sits again.
fn idle_art(t: f32) -> usize {
    let wash: f32 = WASH.iter().map(|(_, d)| d).sum();
    let mut t = t % (SIT_TIME + wash * WASHES as f32);
    if t < SIT_TIME {
        let blinking = BLINKS.iter().any(|&b| (b..b + BLINK).contains(&t));
        return if blinking { SIT_BLINK } else { SIT };
    }
    t = (t - SIT_TIME) % wash;
    for &(frame, d) in WASH {
        if t < d {
            return IDLE + frame;
        }
        t -= d;
    }
    SIT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(pose: CatPose, speed: u32) -> CatInfo {
        CatInfo {
            pose,
            facing_left: Some(false),
            x: 0,
            y: 0,
            speed,
        }
    }

    #[test]
    fn indices_name_the_right_art() {
        assert_eq!(FRAMES[JUMP_UP].0, "jump_2");
        assert_eq!(FRAMES[JUMP_DOWN].0, "jump_3");
        assert_eq!(FRAMES[SIT].0, "cat_sitting");
        assert_eq!(FRAMES[SIT_BLINK].0, "cat_sitting_blink");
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
        assert_eq!(FRAMES.len(), IDLE + IDLE_CYCLE);
    }

    #[test]
    fn stride_picks_the_frame() {
        assert_eq!(
            FRAMES[frame_for(cat(CatPose::Walk, 2), 0.0, 0.0)].0,
            "cycles/walk/cat_walk_cycle_01"
        );
        assert_eq!(
            FRAMES[frame_for(cat(CatPose::Walk, 4), TAU / 2.0, 0.0)].0,
            "cycles/walk/cat_walk_cycle_17"
        );
        assert_eq!(
            FRAMES[frame_for(cat(CatPose::Walk, 5), 0.0, 0.0)].0,
            "cycles/run/cat_run_cycle_01"
        );
        assert_eq!(
            FRAMES[frame_for(cat(CatPose::Walk, 6), TAU - 0.001, 0.0)].0,
            "cycles/run/cat_run_cycle_64"
        );
    }

    #[test]
    fn a_stopped_cat_sits_then_washes() {
        let stand = cat(CatPose::Stand, 2);
        let at = |t: f32| FRAMES[frame_for(stand, 0.0, t)].0;
        assert_eq!(at(0.0), "cat_sitting");
        assert_eq!(at(BLINKS[0] + 0.05), "cat_sitting_blink");
        assert_eq!(at(BLINKS[0] + BLINK + 0.05), "cat_sitting");
        assert_eq!(at(SIT_TIME + 0.1), "cycles/idle/cat_idle_cycle_01");
        // The tongue a little later, then washing again, then sitting again.
        assert_eq!(at(SIT_TIME + 1.0), "cycles/idle/cat_idle_cycle_03");
        let wash: f32 = WASH.iter().map(|(_, d)| d).sum();
        assert_eq!(at(SIT_TIME + wash + 0.1), "cycles/idle/cat_idle_cycle_01");
        assert_eq!(at(SIT_TIME + 2.0 * wash + 0.1), "cat_sitting");
    }
}
