//! The bird cage room's cage and bird, over the room's backdrop (which
//! `cheese_room` draws, as it does the other rooms').
//!
//! The bird's poses are drawn to one scale, each on a page with its anchor
//! in the middle: flying, its body's middle; sitting, its feet. So it keeps
//! its size, and only its wings move as it flaps.

use std::time::Instant;

use resvg::usvg;

use super::View;
use crate::cga::cga_emu::AviaryThings;
use crate::rooms::bird_cage::FLOOR_Y;
use crate::scene::Rect;

/// The cage: upright, then going over, and lying. Each its far side and its
/// near one, the bird between them.
macro_rules! cage {
    ($pose:literal) => {
        (
            include_str!(concat!(
                "../../assets/modern/rooms/aviary/cage_",
                $pose,
                "_back.svg"
            )),
            include_str!(concat!(
                "../../assets/modern/rooms/aviary/cage_",
                $pose,
                "_front.svg"
            )),
        )
    };
}
const CAGES: [(&str, &str); 5] = [
    cage!("closed"),
    cage!("tip_1"),
    cage!("tip_2"),
    cage!("tip_3"),
    cage!("tip_4"),
];
/// Where in `CAGES` it lies broken.
const LYING: usize = 4;
/// The bird's poses, as `Pose` numbers them.
const BIRD: [&str; 7] = [
    include_str!("../../assets/modern/rooms/aviary/bird_sit.svg"),
    include_str!("../../assets/modern/rooms/aviary/bird_sing.svg"),
    include_str!("../../assets/modern/rooms/aviary/bird_hop.svg"),
    include_str!("../../assets/modern/rooms/aviary/bird_look.svg"),
    include_str!("../../assets/modern/rooms/aviary/bird_up.svg"),
    include_str!("../../assets/modern/rooms/aviary/bird_level.svg"),
    include_str!("../../assets/modern/rooms/aviary/bird_down.svg"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pose {
    Sit,
    Sing,
    Hop,
    Look,
    Up,
    Level,
    Down,
}

/// A wingbeat, and how long each of its poses lasts (seconds).
const WINGBEAT: [Pose; 4] = [Pose::Up, Pose::Level, Pose::Down, Pose::Level];
const BEAT: f32 = 0.07;
/// What a sitting bird does, over and over: each pose and how long
/// (seconds).
const SITTING: [(Pose, f32); 4] = [
    (Pose::Sit, 1.8),
    (Pose::Look, 0.7),
    (Pose::Sit, 1.1),
    (Pose::Sing, 0.5),
];

/// The original's sprites (pixels): the cage, the broken one (which starts
/// left of it) and the bird.
const CAGE_SPRITE: (u32, u32) = (24, 16);
const BROKEN_SPRITE: (u32, u32, u32) = (4, 32, 17);
const BIRD_SPRITE: (u32, u32) = (8, 5);
/// The cage's row on the table (DS:40AA), and how far above its foot the
/// perch is, in the drawing (world units).
const ON_TABLE: u32 = 0x86;
const PERCH: f32 = 8.4;
/// How far in front of the sprite's foot the cage stands, to be in the
/// middle of the painted table's top and not on its far edge (world units).
const FORWARD: f32 = 4.5;
/// How long the bird takes to close most of the way to the game's, and how
/// far off it is simply put there (world units).
const EASE: f32 = 0.05;
const LEAP: f32 = 24.0;

/// The bird as shown: its anchor, the way it faces, and when.
struct Shown {
    at: (f32, f32),
    left: bool,
    seen: Instant,
}

pub(super) struct Aviary {
    /// Each pose's far side and near side.
    far: Vec<super::Art>,
    near: Vec<super::Art>,
    bird: Vec<super::Art>,
    shown: Option<Shown>,
    /// What the idle and flapping poses are timed from.
    since: Instant,
}

fn parse(svgs: &[&str]) -> Vec<super::Art> {
    let options = usvg::Options::default();
    svgs.iter()
        .map(|svg| {
            super::Art::parse(svg, &options)
                .unwrap_or_else(|e| panic!("aviary art doesn't parse: {e}"))
        })
        .collect()
}

/// The parts of the original screen the modern look draws itself: the cage
/// and the bird.
pub(super) fn hidden(things: &AviaryThings) -> impl Iterator<Item = Rect> {
    let cage = things.cage.map(|(x, y, broken)| {
        let (w, h) = CAGE_SPRITE;
        if broken {
            let (left, w, h) = BROKEN_SPRITE;
            Rect {
                x: x.saturating_sub(left),
                y,
                w,
                h,
            }
        } else {
            Rect { x, y, w, h }
        }
    });
    // drawn from the byte its corner is in
    let bird = things.bird.map(|(x, y, ..)| Rect {
        x: x & !3,
        y,
        w: BIRD_SPRITE.0 + 4,
        h: BIRD_SPRITE.1,
    });
    cage.into_iter().chain(bird)
}

/// Which of `CAGES` shows the cage on row `y`.
fn cage_at(y: u32, broken: bool) -> usize {
    if broken {
        return LYING;
    }
    if y <= ON_TABLE {
        return 0;
    }
    1 + ((fallen(y) * (LYING - 1) as f32) as usize).min(LYING - 2)
}

/// How much of the way from the table to the floor row `y` is.
fn fallen(y: u32) -> f32 {
    let drop = (u32::from(FLOOR_Y) - ON_TABLE) as f32;
    (y.saturating_sub(ON_TABLE) as f32 / drop).min(1.0)
}

/// The row the cage's foot is drawn on, its sprite on row `y`.
fn foot(y: u32, broken: bool) -> f32 {
    if broken {
        (y + BROKEN_SPRITE.2) as f32
    } else {
        (y + CAGE_SPRITE.1) as f32 + FORWARD * (1.0 - fallen(y))
    }
}

/// The sitting bird's pose `t` seconds in.
fn sitting(t: f32) -> Pose {
    let mut t = t % SITTING.iter().map(|s| s.1).sum::<f32>();
    for (pose, long) in SITTING {
        if t < long {
            return pose;
        }
        t -= long;
    }
    Pose::Sit
}

impl Aviary {
    pub(super) fn new() -> Self {
        Self {
            far: parse(&CAGES.map(|c| c.0)),
            near: parse(&CAGES.map(|c| c.1)),
            bird: parse(&BIRD),
            shown: None,
            since: Instant::now(),
        }
    }

    /// Draw `art` into `out` with its middle across at `x` and, down, its
    /// middle (or its foot, `standing`) at `y`.
    fn put(
        out: &mut [u8],
        view: &View,
        art: &super::Art,
        (x, y): (f32, f32),
        (flip, standing): (bool, bool),
    ) {
        let Some(p) = super::rasterise(art, view.scale, flip) else {
            return;
        };
        let up = if standing { 1.0 } else { 0.5 };
        super::blend(
            out,
            view.width,
            &p,
            (view.x(x) - p.width() as f32 / 2.0).round() as i32,
            (view.y(y) - p.height() as f32 * up).round() as i32,
        );
    }

    /// Draw the game's cage and bird into `out` at `now`.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        things: &AviaryThings,
        now: Instant,
    ) {
        let t = now.saturating_duration_since(self.since).as_secs_f32();
        if let Some((x, y, broken)) = things.cage {
            let middle = x as f32 + CAGE_SPRITE.0 as f32 / 2.0;
            let art = cage_at(y, broken);
            let foot = foot(y, broken);
            // The art goes over to the right.
            let flip = art > 0 && things.pushed < 0;
            Self::put(out, view, &self.far[art], (middle, foot), (flip, true));
            // The bird in it, behind the near bars; startled as the cage goes.
            if !broken {
                let pose = if art == 0 { sitting(t) } else { Pose::Hop };
                let feet = (middle, foot - PERCH);
                Self::put(out, view, &self.bird[pose as usize], feet, (false, false));
            }
            Self::put(out, view, &self.near[art], (middle, foot), (flip, true));
        }
        let Some((x, y, dx, dy)) = things.bird else {
            self.shown = None;
            return;
        };
        let perched = dx == 0 && dy == 0;
        let (w, h) = (BIRD_SPRITE.0 as f32, BIRD_SPRITE.1 as f32);
        // Flying, its middle on the sprite's; sitting, its feet at its foot.
        let goal = (
            x as f32 + w / 2.0,
            y as f32 + if perched { h } else { h / 2.0 },
        );
        let shown = self.shown.get_or_insert(Shown {
            at: goal,
            left: dx < 0,
            seen: now,
        });
        let dt = now.saturating_duration_since(shown.seen).as_secs_f32();
        shown.seen = now;
        if (goal.0 - shown.at.0).abs() + (goal.1 - shown.at.1).abs() > LEAP {
            shown.at = goal;
        }
        let ease = 1.0 - (-dt / EASE).exp();
        shown.at.0 += (goal.0 - shown.at.0) * ease;
        shown.at.1 += (goal.1 - shown.at.1) * ease;
        if dx != 0 {
            shown.left = dx < 0;
        }
        let pose = if perched {
            sitting(t)
        } else {
            WINGBEAT[(t / BEAT) as usize % WINGBEAT.len()]
        };
        let (at, left) = (shown.at, shown.left);
        // The sitting pages have the feet in their middle, as the flying
        // ones have the body.
        Self::put(out, view, &self.bird[pose as usize], at, (left, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cage_goes_over_as_it_falls() {
        assert_eq!(cage_at(ON_TABLE, false), 0);
        assert_eq!(cage_at(ON_TABLE + 5, false), 1);
        assert_eq!(cage_at(u32::from(FLOOR_Y), false), 3);
        assert_eq!(cage_at(u32::from(FLOOR_Y), true), LYING);
    }

    #[test]
    fn the_cage_lands_on_the_floor() {
        let floor = u32::from(FLOOR_Y);
        assert_eq!(foot(ON_TABLE, false), 154.5);
        assert_eq!(foot(floor, false), (floor + CAGE_SPRITE.1) as f32);
    }

    #[test]
    fn the_bird_keeps_its_size() {
        let poses = parse(&BIRD);
        let first = poses[0].size();
        assert!(poses.iter().all(|p| p.size() == first));
    }

    #[test]
    fn a_sitting_bird_goes_round_its_poses() {
        assert_eq!(sitting(0.0), Pose::Sit);
        assert_eq!(sitting(2.0), Pose::Look);
        assert_eq!(sitting(3.8), Pose::Sing);
        assert_eq!(sitting(4.2), Pose::Sit);
    }
}
