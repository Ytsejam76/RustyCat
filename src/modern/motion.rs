//! Smooth movement between the positions the game reports.
//!
//! The game moves the cat in steps of several pixels at uneven times: two
//! steps can come a millisecond apart and the next only after 35. Drawing
//! each step as it comes, or gliding through each one in turn, stutters.
//! Instead the drawn cat moves at the speed the game has been moving it over
//! the last moments, and is steered gently towards where the game says it
//! is, so it never drifts away from it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Moves longer than this are jumps (a new screen, a fall): no gliding.
const SNAP_DISTANCE: f32 = 32.0;

/// The speed is measured over the reports of this long.
const WINDOW: Duration = Duration::from_millis(250);

/// How quickly the drawn cat closes the gap to the reported one, per second.
const PULL: f32 = 8.0;

/// How far behind the game the drawn cat runs, in seconds of its speed.
const LAG: f32 = 0.06;

/// After this long without a report the cat is taken to have stopped.
const STOPPED: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    fn towards(self, other: Point) -> Point {
        Point {
            x: other.x - self.x,
            y: other.y - self.y,
        }
    }
}

#[derive(Debug)]
pub(super) struct Motion {
    /// Where the game last put the cat.
    target: Point,
    /// Recent reports, for the speed.
    reports: VecDeque<(Instant, Point)>,
    /// Where the cat is drawn, and when it was.
    drawn: Point,
    drawn_at: Instant,
    /// Pixels walked along the ground so far, for the walk cycle.
    walked: f32,
}

impl Motion {
    pub fn new(at: Point, now: Instant) -> Self {
        Self {
            target: at,
            reports: VecDeque::from([(now, at)]),
            drawn: at,
            drawn_at: now,
            walked: 0.0,
        }
    }

    /// The game reports the cat at `at`. `snap` skips the glide.
    pub fn report(&mut self, at: Point, snap: bool, now: Instant) {
        if at == self.target {
            return;
        }
        let gap = self.target.towards(at);
        if snap || gap.x.abs().max(gap.y.abs()) > SNAP_DISTANCE {
            *self = Self {
                walked: self.walked,
                ..Self::new(at, now)
            };
            return;
        }
        self.target = at;
        self.reports.push_back((now, at));
        while self
            .reports
            .front()
            .is_some_and(|&(t, _)| now.saturating_duration_since(t) > WINDOW)
            && self.reports.len() > 2
        {
            self.reports.pop_front();
        }
    }

    /// The speed the game has been moving the cat at, in pixels a second.
    pub fn velocity(&self, now: Instant) -> Point {
        let (Some(&(t0, p0)), Some(&(t1, p1))) = (self.reports.front(), self.reports.back()) else {
            return Point { x: 0.0, y: 0.0 };
        };
        let span = t1.saturating_duration_since(t0).as_secs_f32();
        if span < 0.02 || now.saturating_duration_since(t1) > STOPPED {
            return Point { x: 0.0, y: 0.0 };
        }
        let d = p0.towards(p1);
        Point {
            x: d.x / span,
            y: d.y / span,
        }
    }

    /// Where to draw the cat now; also counts the ground covered.
    pub fn draw_at(&mut self, now: Instant) -> Point {
        let dt = now
            .saturating_duration_since(self.drawn_at)
            .as_secs_f32()
            .min(0.1);
        self.drawn_at = now;
        let v = self.velocity(now);
        let gap = self.drawn.towards(self.target);
        // Trail the reported position by LAG at the current speed: the game
        // moves in steps, so following any closer means catching up and
        // waiting at every step.
        let step = |gap: f32, v: f32| {
            let d = (v + (gap - v * LAG) * PULL) * dt;
            d.clamp(gap.min(0.0), gap.max(0.0))
        };
        let moved = Point {
            x: step(gap.x, v.x),
            y: step(gap.y, v.y),
        };
        self.drawn.x += moved.x;
        self.drawn.y += moved.y;
        self.walked += moved.x.abs();
        self.drawn
    }

    /// The direction the cat is moving in.
    pub fn heading(&self) -> Point {
        self.velocity(self.drawn_at)
    }

    pub fn walked(&self) -> f32 {
        self.walked
    }

    /// Still catching up with the last reported position.
    pub fn moving(&self, _now: Instant) -> bool {
        let gap = self.drawn.towards(self.target);
        gap.x.abs().max(gap.y.abs()) > 0.05
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    /// Steps of 8 pixels at uneven times; the drawn cat's speed from frame
    /// to frame stays steady.
    #[test]
    fn uneven_steps_draw_evenly() {
        let t0 = Instant::now();
        let mut m = Motion::new(p(0.0, 0.0), t0);
        let ms = |n: u64| t0 + Duration::from_millis(n);
        // Bursts: two steps a millisecond apart, then a long gap.
        let mut reports = Vec::new();
        let mut x = 0.0;
        for k in 0..20u64 {
            x += 8.0;
            reports.push((ms(k * 40), x));
            x += 8.0;
            reports.push((ms(k * 40 + 1), x));
        }
        let mut speeds = Vec::new();
        let mut last = 0.0;
        let mut next = 0;
        for f in 0..48u64 {
            let now = ms(f * 16);
            while next < reports.len() && reports[next].0 <= now {
                m.report(p(reports[next].1, 0.0), false, reports[next].0);
                next += 1;
            }
            let at = m.draw_at(now);
            if f > 15 {
                speeds.push(at.x - last);
            }
            last = at.x;
        }
        let mean = speeds.iter().sum::<f32>() / speeds.len() as f32;
        let worst = speeds.iter().map(|s| (s - mean).abs()).fold(0.0, f32::max);
        assert!(mean > 5.0, "moves: {mean}");
        assert!(worst < mean * 0.35, "steady: {speeds:?}");
    }

    #[test]
    fn snaps_on_long_moves() {
        let t0 = Instant::now();
        let mut m = Motion::new(p(0.0, 0.0), t0);
        m.report(p(100.0, 0.0), false, t0 + Duration::from_millis(40));
        assert_eq!(m.draw_at(t0 + Duration::from_millis(40)), p(100.0, 0.0));
    }

    #[test]
    fn never_overshoots_and_settles() {
        let t0 = Instant::now();
        let mut m = Motion::new(p(0.0, 0.0), t0);
        m.report(p(8.0, 0.0), false, t0);
        for f in 1..60u64 {
            let at = m.draw_at(t0 + Duration::from_millis(f * 16));
            assert!(at.x <= 8.0);
        }
        assert!(!m.moving(t0 + Duration::from_secs(1)));
        assert!((m.walked() - 8.0).abs() < 0.01);
    }
}
