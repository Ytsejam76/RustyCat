//! The objects thrown from the alley's windows in the modern look.
//!
//! The game picks one of these for each throw and turns it as it falls; the
//! hit on the cat is then tested on the drawing's own shape (its convex
//! hull, as turned), not on the original's box.

use std::sync::OnceLock;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

/// The drawings: any of them stands for whichever of the original's four
/// objects (a telephone, a rolling pin, a can, a pot) the game throws.
pub(crate) const SVGS: [&str; 8] = [
    include_str!("../../assets/modern/thrown/rotary-phone.svg"),
    include_str!("../../assets/modern/thrown/rolling-pin.svg"),
    include_str!("../../assets/modern/thrown/fishbone.svg"),
    include_str!("../../assets/modern/thrown/banana-peel.svg"),
    include_str!("../../assets/modern/thrown/tin-can.svg"),
    include_str!("../../assets/modern/thrown/milk-bottle.svg"),
    include_str!("../../assets/modern/thrown/cracked-flower-pot.svg"),
    include_str!("../../assets/modern/thrown/old-boot.svg"),
];
/// The rows of each of the original's four objects (their sprites' heights).
pub(crate) const ROWS: [f32; 4] = [9.0, 6.0, 12.0, 12.0];
/// Each drawing fills a square this wide, centred on the original's sprite.
pub(crate) const SIZE: f32 = 16.0;
/// How far an object turns with each step it falls, degrees.
pub(crate) const TURN: f32 = 14.0;
/// The cat's box for a hit, from its position: what the original's hit box
/// around an object comes to.
const CAT_WIDTH: f32 = 24.0;
const CAT_HEIGHT: f32 = 14.0;
/// Resolution the shapes are measured at.
const GRID: u32 = 64;

/// The convex hull of each drawing, in units of the square it fills, from
/// its centre (so within -0.5..0.5), counter-clockwise on screen.
fn hulls() -> &'static [Vec<(f32, f32)>] {
    static HULLS: OnceLock<Vec<Vec<(f32, f32)>>> = OnceLock::new();
    HULLS.get_or_init(|| {
        let options = usvg::Options::default();
        SVGS.iter()
            .map(|svg| {
                let tree = usvg::Tree::from_str(svg, &options)
                    .unwrap_or_else(|e| panic!("thrown object doesn't parse: {e}"));
                hull_of(&tree)
            })
            .collect()
    })
}

fn hull_of(tree: &usvg::Tree) -> Vec<(f32, f32)> {
    let Some(mut pixmap) = Pixmap::new(GRID, GRID) else {
        return Vec::new();
    };
    let size = tree.size();
    let t = Transform::from_scale(GRID as f32 / size.width(), GRID as f32 / size.height());
    resvg::render(tree, t, &mut pixmap.as_mut());
    // The corners of every pixel with ink.
    let mut points = Vec::new();
    for y in 0..GRID {
        for x in 0..GRID {
            if pixmap.pixel(x, y).is_some_and(|p| p.alpha() >= 128) {
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    points.push(((x + dx) as f32, (y + dy) as f32));
                }
            }
        }
    }
    convex_hull(points)
        .into_iter()
        .map(|(x, y)| (x / GRID as f32 - 0.5, y / GRID as f32 - 0.5))
        .collect()
}

/// Andrew's monotone chain.
fn convex_hull(mut points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut hull: Vec<(f32, f32)> = Vec::new();
    for pass in 0..2 {
        let start = hull.len();
        let run: Box<dyn Iterator<Item = &(f32, f32)>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for &p in run {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// Does the cat, with its position `cat` (pixels), touch drawing `shape`
/// turned `degrees`, standing in the sprite box of kind `kind` whose top left
/// is `at`?
pub(crate) fn hits(
    shape: usize,
    kind: usize,
    degrees: f32,
    at: (f32, f32),
    cat: (f32, f32),
) -> bool {
    let Some(hull) = hulls().get(shape) else {
        return false;
    };
    let centre = (
        at.0 + SIZE / 2.0,
        at.1 + ROWS.get(kind).copied().unwrap_or(ROWS[2]) / 2.0,
    );
    let (sin, cos) = degrees.to_radians().sin_cos();
    let object: Vec<(f32, f32)> = hull
        .iter()
        .map(|&(u, v)| {
            let (dx, dy) = (u * SIZE, v * SIZE);
            (
                centre.0 + dx * cos - dy * sin,
                centre.1 + dx * sin + dy * cos,
            )
        })
        .collect();
    let cat_box = [
        cat,
        (cat.0 + CAT_WIDTH, cat.1),
        (cat.0 + CAT_WIDTH, cat.1 + CAT_HEIGHT),
        (cat.0, cat.1 + CAT_HEIGHT),
    ];
    overlap(&object, &cat_box)
}

/// Do two convex polygons overlap? (Separating axes.)
fn overlap(a: &[(f32, f32)], b: &[(f32, f32)]) -> bool {
    for poly in [a, b] {
        for i in 0..poly.len() {
            let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
            let axis = (q.1 - p.1, p.0 - q.0);
            let project = |s: &[(f32, f32)]| {
                s.iter()
                    .map(|v| v.0 * axis.0 + v.1 * axis.1)
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), d| {
                        (lo.min(d), hi.max(d))
                    })
            };
            let (a_lo, a_hi) = project(a);
            let (b_lo, b_hi) = project(b);
            if a_hi < b_lo || b_hi < a_lo {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hulls_cover_the_drawing() {
        for hull in hulls() {
            assert!(hull.len() >= 3);
            assert!(hull.iter().all(|&(u, v)| u.abs() <= 0.5 && v.abs() <= 0.5));
        }
    }

    #[test]
    fn hit_needs_to_touch_the_shape() {
        // The object's centre is at (108, 53): a cat standing on it is hit, a
        // cat well to the side is not.
        assert!(hits(0, 0, 0.0, (100.0, 48.0), (100.0, 48.0)));
        assert!(!hits(0, 0, 0.0, (100.0, 48.0), (150.0, 48.0)));
        assert!(!hits(0, 0, 0.0, (100.0, 48.0), (100.0, 90.0)));
    }
}
