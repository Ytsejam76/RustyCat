//! The alley's ground: stone slabs laid at random on a floor seen in
//! perspective, with weeds out of its joints and grass and flowers along the
//! fence's foot. A new fence gets a new floor, and so does a new run.

use resvg::tiny_skia::{
    Color, FillRule, Paint, PathBuilder, PathSegment, Pixmap, Point, Transform,
};
use resvg::usvg;

use super::alley::FENCE_BOTTOM;
use super::{Art, View};
use crate::cga::cga_emu::{HEIGHT, WIDTH};

macro_rules! drawings {
    ($folder:literal: $($kind:literal: $($n:literal),+;)+) => {
        [$($(include_str!(concat!(
            "../../assets/modern/alley/", $folder, "/", $kind, "_", $n, ".svg"
        ))),+),+]
    };
}

/// The slabs seen from above: the whole ones, then the broken ones, earth
/// filling their breaks.
const SLAB_ART: [&str; 12] = drawings!("slabs":
    "whole": "1", "2", "3", "4", "5", "6";
    "earthy": "1", "2", "3", "4", "5", "6";
);
const WHOLE: usize = 6;

/// Grass, weeds, then flowers, to be mixed into clumps: their width and
/// height are their size in world units.
const PLANT_ART: [&str; 36] = drawings!("plants":
    "grass_tuft": "01", "02", "03", "04", "05", "06", "07", "08", "09", "10";
    "weed_clover": "01", "02", "03", "04", "05", "06", "07", "08", "09";
    "wildflower": "01", "02", "03", "04", "05", "06", "07", "08", "09";
    "mixed_clump": "01", "02", "03", "04", "05", "06", "07", "08";
);
/// The first of the plants are leaves alone: what grows out of a joint.
const LEAVES: usize = 19;

/// The floor's rows of slabs, and a slab's width at its near edge (world
/// units).
const ROWS: usize = 3;
const SLAB_WIDTH: f32 = 46.0;
/// The row of the screen where the floor would vanish.
const HORIZON: f32 = 116.0;
/// The share of slabs that are damaged.
const DAMAGED: f32 = 0.3;
/// The joint between slabs, as shares of a slab, and its colour.
const JOINT: f32 = 0.012;
const JOINT_COLOUR: (u8, u8, u8) = (38, 32, 42);
/// How thick a slab is at the near edge (world units), how much more or less
/// one may stand, its side's colour under the top and at the ground, and the
/// colour of the lit lip between top and side.
const THICKNESS: f32 = 1.3;
const UNEVEN: f32 = 0.12;
const SIDE: ((u8, u8, u8), (u8, u8, u8)) = ((99, 89, 106), (72, 63, 80));
const LIP: (u8, u8, u8) = (146, 134, 148);

/// This many clumps grow along the fence's foot, each of up to `CLUMP`
/// plants, none further below it than `PLANT_DEPTH` world units.
const CLUMPS: usize = 8;
const CLUMP: usize = 3;
const PLANT_DEPTH: f32 = 4.0;
/// Weeds out of the joints, and their size beside those along the fence.
const SPROUTS: usize = 5;
const SPROUT_SIZE: f32 = 0.5;

/// A point of the floor, `x` across (world units, as at the near edge) and
/// `depth` back (0 the near edge, 1 the fence), on the screen.
fn project(x: f32, depth: f32) -> (f32, f32) {
    let s = shrink(depth);
    let middle = WIDTH as f32 / 2.0;
    (
        middle + (x - middle) * s,
        HORIZON + (HEIGHT as f32 - HORIZON) * s,
    )
}

/// How much smaller things are `depth` back than at the near edge.
fn shrink(depth: f32) -> f32 {
    let far = (FENCE_BOTTOM - HORIZON) / (HEIGHT as f32 - HORIZON);
    1.0 / (1.0 + depth * (1.0 / far - 1.0))
}

/// One slab of the floor: its drawing, row (0 the nearest), left edge (at
/// the near edge), whether it is mirrored and how thick it is beside the
/// others.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Slab {
    art: usize,
    row: usize,
    x: f32,
    flip: bool,
    height: f32,
}

/// One plant: its drawing, its middle and foot on the screen (world units),
/// its size and whether it is mirrored.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Plant {
    art: usize,
    x: f32,
    foot: f32,
    size: f32,
    flip: bool,
}

/// Numbers from 0 up to 1, the same for the same `seed`.
fn draws(seed: u32) -> impl FnMut() -> f32 {
    let mut n = 0..;
    move || super::fence::jitter(seed, n.next().expect("endless"))
}

/// The slabs of the floor `seed` lays, row by row, each row started a random
/// way along.
fn lay(seed: u32) -> Vec<Slab> {
    let mut draw = draws(seed);
    // What shows at the far edge is wider than the screen.
    let middle = WIDTH as f32 / 2.0;
    let reach = middle / shrink(1.0);
    let mut laid = Vec::new();
    for row in 0..ROWS {
        let mut x = middle - reach - draw() * SLAB_WIDTH;
        while x < middle + reach {
            let damaged = draw() < DAMAGED;
            let (first, n) = if damaged {
                (WHOLE, SLAB_ART.len() - WHOLE)
            } else {
                (0, WHOLE)
            };
            laid.push(Slab {
                art: first + (draw() * n as f32) as usize % n,
                row,
                x,
                flip: draw() < 0.5,
                height: 1.0 + (2.0 * draw() - 1.0) * UNEVEN,
            });
            x += SLAB_WIDTH;
        }
    }
    laid
}

/// What grows on the floor `seed` lays with `slabs`, the farthest first: a
/// few weeds out of the joints between rows, and a clump in each of `CLUMPS`
/// equal stretches of the fence's foot, up to `CLUMP` plants overlapping
/// around one spot.
fn sow(plants: &[Art], slabs: &[Slab], seed: u32) -> Vec<Plant> {
    let mut draw = draws(seed ^ 0x5EED);
    let mut sown = Vec::new();
    let corners: Vec<(f32, f32)> = slabs
        .iter()
        .filter(|s| s.row > 0)
        .map(|s| {
            let depth = s.row as f32 / ROWS as f32;
            let (x, y) = project(s.x, depth);
            (x, y)
        })
        .filter(|&(x, _)| x > 0.0 && x < WIDTH as f32)
        .collect();
    for _ in 0..SPROUTS.min(corners.len()) {
        let (x, foot) = corners[(draw() * corners.len() as f32) as usize % corners.len()];
        let depth_size = (foot - HORIZON) / (HEIGHT as f32 - HORIZON);
        sown.push(Plant {
            art: (draw() * LEAVES as f32) as usize % LEAVES,
            x,
            foot,
            size: SPROUT_SIZE * depth_size,
            flip: draw() < 0.5,
        });
    }
    let stretch = WIDTH as f32 / CLUMPS as f32;
    for i in 0..CLUMPS {
        let middle = (i as f32 + 0.25 + draw() / 2.0) * stretch;
        for _ in 0..1 + (draw() * CLUMP as f32) as usize {
            let art = (draw() * plants.len() as f32) as usize % plants.len();
            // its middle within half its own width of the clump's
            let x = middle + (draw() - 0.5) * plants[art].size().width();
            sown.push(Plant {
                art,
                x,
                foot: FENCE_BOTTOM + draw() * PLANT_DEPTH,
                size: 1.0,
                flip: draw() < 0.5,
            });
        }
    }
    sown.sort_by(|a, b| a.foot.total_cmp(&b.foot));
    sown
}

/// Fill the paths of `group` onto `canvas`, each of their points moved by
/// `to`. The drawings are flat colours: nothing else of them is drawn.
fn fill_moved(group: &usvg::Group, to: &impl Fn(Point) -> Point, canvas: &mut Pixmap) {
    for node in group.children() {
        match node {
            usvg::Node::Group(inner) => fill_moved(inner, to, canvas),
            usvg::Node::Path(path) => {
                let Some(fill) = path.fill() else {
                    continue;
                };
                let usvg::Paint::Color(c) = fill.paint() else {
                    continue;
                };
                let place = path.abs_transform();
                let at = |mut p: Point| {
                    place.map_point(&mut p);
                    to(p)
                };
                let mut b = PathBuilder::new();
                for segment in path.data().segments() {
                    match segment {
                        PathSegment::MoveTo(p) => {
                            let p = at(p);
                            b.move_to(p.x, p.y);
                        }
                        PathSegment::LineTo(p) => {
                            let p = at(p);
                            b.line_to(p.x, p.y);
                        }
                        PathSegment::QuadTo(q, p) => {
                            let (q, p) = (at(q), at(p));
                            b.quad_to(q.x, q.y, p.x, p.y);
                        }
                        PathSegment::CubicTo(q, r, p) => {
                            let (q, r, p) = (at(q), at(r), at(p));
                            b.cubic_to(q.x, q.y, r.x, r.y, p.x, p.y);
                        }
                        PathSegment::Close => b.close(),
                    }
                }
                let Some(moved) = b.finish() else {
                    continue;
                };
                let mut paint = Paint::default();
                paint.set_color_rgba8(c.red, c.green, c.blue, 255);
                let rule = match fill.rule() {
                    usvg::FillRule::NonZero => FillRule::Winding,
                    usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                };
                canvas.fill_path(&moved, &paint, rule, Transform::identity(), None);
            }
            _ => {}
        }
    }
}

/// Give what is drawn on `layer` a side `thick` pixels deep under it, darker
/// towards the ground: a lit lip first, and a line of the joints' colour
/// last.
fn extrude(layer: &mut Pixmap, thick: usize) {
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let data = layer.data_mut();
    let ((top, ground), line) = (SIDE, JOINT_COLOUR);
    for x in 0..w {
        // how far up the last of the top is
        let mut since = usize::MAX;
        for y in 0..h {
            let px = &mut data[(y * w + x) * 4..][..4];
            let cover = u32::from(px[3]);
            if cover >= 128 {
                since = 0;
            } else {
                since = since.saturating_add(1);
            }
            // the top itself has nothing to show under it
            if cover == 255 || since == 0 || since > thick {
                continue;
            }
            let t = since as f32 / thick as f32;
            let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
            let side = if since == thick {
                line
            } else if since == 1 {
                LIP
            } else {
                (
                    mix(top.0, ground.0),
                    mix(top.1, ground.1),
                    mix(top.2, ground.2),
                )
            };
            for (c, side) in px.iter_mut().zip([side.0, side.1, side.2, 255]) {
                *c += (u32::from(side) * (255 - cover) / 255) as u8;
            }
        }
    }
}

pub(super) struct Floor {
    slabs: Vec<Art>,
    plants: Vec<Art>,
    /// What lays the floor, with the fence's count: new at each run.
    seed: u32,
    /// The floor as last drawn, for a view's scale and a fence.
    laid: Option<((u32, u32), Pixmap)>,
}

fn parse(svgs: &[&str]) -> Vec<Art> {
    let options = usvg::Options::default();
    svgs.iter()
        .map(|svg| {
            Art::parse(svg, &options).unwrap_or_else(|e| panic!("the floor doesn't parse: {e}"))
        })
        .collect()
}

impl Floor {
    pub(super) fn new(seed: u32) -> Self {
        Self {
            slabs: parse(&SLAB_ART),
            plants: parse(&PLANT_ART),
            seed,
            laid: None,
        }
    }

    /// The world row the picture starts at: room above the fence's foot for
    /// the tallest plant.
    pub(super) fn top(&self) -> f32 {
        let tallest = self.plants.iter().map(|p| p.size().height());
        (FENCE_BOTTOM + PLANT_DEPTH - tallest.fold(0.0, f32::max)).floor()
    }

    /// The floor as drawn by the last `prepare`.
    pub(super) fn picture(&self) -> Option<&Pixmap> {
        self.laid.as_ref().map(|(_, p)| p)
    }

    /// Draw the floor of the `fence`th fence for `view`, if it isn't the one
    /// drawn already: see-through above the fence's foot but for the plants.
    pub(super) fn prepare(&mut self, view: &View, fence: u32) {
        let key = (view.key(), fence);
        if self.laid.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let top = self.top();
        let width = (WIDTH as f32 * view.scale).ceil() as u32;
        let height = ((HEIGHT as f32 - top) * view.scale).ceil() as u32;
        let Some(mut canvas) = Pixmap::new(width, height) else {
            return;
        };
        self.draw_slabs(&mut canvas, view.scale, top, self.seed ^ fence);
        let slabs = lay(self.seed ^ fence);
        for plant in sow(&self.plants, &slabs, self.seed ^ fence) {
            let art = &self.plants[plant.art];
            let Some(p) = super::rasterise(art, view.scale * plant.size, plant.flip) else {
                continue;
            };
            let left = plant.x * view.scale - p.width() as f32 / 2.0;
            let up = (plant.foot - top) * view.scale - p.height() as f32;
            canvas.draw_pixmap(
                left.round() as i32,
                up.round() as i32,
                p.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
        }
        self.laid = Some((key, canvas));
    }

    fn draw_slabs(&self, canvas: &mut Pixmap, scale: f32, top: f32, seed: u32) {
        let on_canvas = |x: f32, depth: f32| {
            let (x, y) = project(x, depth);
            Point::from_xy(x * scale, (y - top) * scale)
        };
        // the joints' colour under all of it
        let corners = [(0.0, 0.0), (WIDTH as f32, 0.0)];
        let mut b = PathBuilder::new();
        let near = corners.map(|(x, _)| Point::from_xy(x * scale, (HEIGHT as f32 - top) * scale));
        let far = corners.map(|(x, _)| Point::from_xy(x * scale, (FENCE_BOTTOM - top) * scale));
        b.move_to(far[0].x, far[0].y);
        b.line_to(far[1].x, far[1].y);
        b.line_to(near[1].x, near[1].y);
        b.line_to(near[0].x, near[0].y);
        b.close();
        if let Some(ground) = b.finish() {
            let mut paint = Paint::default();
            let (r, g, bl) = JOINT_COLOUR;
            paint.set_color(Color::from_rgba8(r, g, bl, 255));
            canvas.fill_path(
                &ground,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        // a whole slab's width: narrower ones have lost a side
        let full = self.slabs[0].size().width();
        // Each row on a canvas of its own, all at once (there are many
        // points to move), then the farthest first.
        let slabs = lay(seed);
        let (w, h) = (canvas.width(), canvas.height());
        let draw_row = |row: usize| {
            let mut canvas = Pixmap::new(w, h)?;
            for slab in slabs.iter().filter(|s| s.row == row) {
                // as thick as it looks at its near edge (pixels)
                let near = shrink(slab.row as f32 / ROWS as f32);
                let thick = (THICKNESS * slab.height * near * scale).round();
                self.draw_slab(slab, full, &on_canvas, thick, &mut canvas);
            }
            Some(canvas)
        };
        std::thread::scope(|scope| {
            let draw_row = &draw_row;
            let rows: Vec<_> = (0..ROWS)
                .rev()
                .map(|row| scope.spawn(move || draw_row(row)))
                .collect();
            for row in rows {
                if let Ok(Some(row)) = row.join() {
                    canvas.draw_pixmap(
                        0,
                        0,
                        row.as_ref(),
                        &Default::default(),
                        Transform::identity(),
                        None,
                    );
                }
            }
        });
    }

    /// Draw `slab`, `full` being a whole slab's width in its drawing, with
    /// `on_canvas` placing points of the floor: its top `thick` pixels above
    /// its near edge, and the side under it.
    fn draw_slab(
        &self,
        slab: &Slab,
        full: f32,
        on_canvas: &impl Fn(f32, f32) -> Point,
        thick: f32,
        canvas: &mut Pixmap,
    ) {
        let art = &self.slabs[slab.art];
        let size = art.size();
        // off the screen even at the far edge
        let (left, _) = project(slab.x + SLAB_WIDTH, 0.0);
        let (far_left, _) = project(slab.x + SLAB_WIDTH, 1.0);
        let (right, _) = project(slab.x, 0.0);
        let (far_right, _) = project(slab.x, 1.0);
        if left.max(far_left) < 0.0 || right.min(far_right) > WIDTH as f32 {
            return;
        }
        // the box it takes on the canvas, drawn on a layer of its own
        let corners = [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)].map(|(a, b): (f32, f32)| {
            on_canvas(slab.x + a * SLAB_WIDTH, (slab.row as f32 + b) / ROWS as f32)
        });
        let xs = corners.map(|p| p.x);
        let ys = corners.map(|p| p.y);
        let x0 = xs.into_iter().fold(f32::MAX, f32::min).floor().max(0.0);
        let x1 = xs.into_iter().fold(f32::MIN, f32::max).ceil();
        let x1 = x1.min(canvas.width() as f32);
        let y0 = ys.into_iter().fold(f32::MAX, f32::min).floor().max(0.0);
        let y1 = ys.into_iter().fold(f32::MIN, f32::max).ceil();
        let y1 = y1.min(canvas.height() as f32);
        let Some(mut layer) = Pixmap::new((x1 - x0).max(0.0) as u32, (y1 - y0).max(0.0) as u32)
        else {
            return;
        };
        fill_moved(
            art.root(),
            &|p: Point| {
                let across = p.x / full;
                let across = if slab.flip { 1.0 - across } else { across };
                let down = p.y / size.height();
                let x = slab.x + (JOINT / 2.0 + across * (1.0 - JOINT)) * SLAB_WIDTH;
                let row = slab.row as f32 + 1.0 - JOINT - down * (1.0 - 2.0 * JOINT);
                let at = on_canvas(x, row / ROWS as f32);
                Point::from_xy(at.x - x0, at.y - y0 - down * thick)
            },
            &mut layer,
        );
        extrude(&mut layer, thick as usize);
        canvas.draw_pixmap(
            x0 as i32,
            y0 as i32,
            layer.as_ref(),
            &Default::default(),
            Transform::identity(),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_floor_runs_from_the_screen_s_foot_to_the_fence_s() {
        assert_eq!(project(160.0, 0.0), (160.0, HEIGHT as f32));
        let (x, y) = project(160.0, 1.0);
        assert!(x == 160.0 && (y - FENCE_BOTTOM).abs() < 1e-3);
        assert!(project(0.0, 1.0).0 > 0.0, "it narrows going back");
    }

    #[test]
    fn a_floor_is_laid_and_sown_anew_for_each_seed() {
        let floor = Floor::new(0);
        assert_eq!(lay(1), lay(1));
        assert_ne!(lay(1), lay(2));
        let slabs = lay(3);
        // every row reaches past both sides, at the far edge too
        for row in 0..ROWS {
            let xs = slabs.iter().filter(|s| s.row == row).map(|s| s.x);
            let (from, to) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            assert!(project(from, 1.0).0 <= 0.0, "row {row}");
            assert!(project(to + SLAB_WIDTH, 1.0).0 >= WIDTH as f32, "row {row}");
        }
        let sown = sow(&floor.plants, &slabs, 3);
        assert_eq!(sown, sow(&floor.plants, &slabs, 3));
        assert!(sown.len() >= CLUMPS + SPROUTS);
        assert!(sown.windows(2).all(|w| w[0].foot <= w[1].foot));
    }

    #[test]
    fn a_slab_has_a_side_under_it() {
        let mut layer = Pixmap::new(1, 6).unwrap();
        layer.data_mut()[..4].copy_from_slice(&[200, 200, 200, 255]);
        extrude(&mut layer, 3);
        let px: Vec<&[u8]> = layer.data().chunks_exact(4).collect();
        assert_eq!(px[0], [200, 200, 200, 255]);
        assert_eq!(px[1][..3], [146, 134, 148]);
        assert!(px[2][3] == 255 && px[2][0] < px[1][0]);
        assert_eq!(px[3][..3], [38, 32, 42]);
        assert_eq!(px[4][3], 0);
    }

    #[test]
    fn the_floor_covers_the_ground() {
        let mut floor = Floor::new(7);
        let view = View::fit(1920, 1200);
        let t = std::time::Instant::now();
        floor.prepare(&view, 1);
        eprintln!("floor drawn in {:?}", t.elapsed());
        let p = floor.picture().expect("drawn");
        let from = ((FENCE_BOTTOM - floor.top()) * view.scale).ceil() as usize;
        let w = p.width() as usize;
        assert!(
            p.data()[from * w * 4..]
                .chunks_exact(4)
                .all(|px| px[3] == 255)
        );
        if let Ok(dir) = std::env::var("RUSTYCAT_SHOTS") {
            p.save_png(format!("{dir}/floor.png")).expect("written");
        }
    }
}
