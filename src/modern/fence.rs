//! The fence in the modern look, for the title and the alley alike: the
//! traced planks (two sets of them) dealt into a new order each time the game builds a fence,
//! as the original picks its plank tops anew, and a few graffiti, picked at
//! random, scattered over it.
//!
//! Everything is on one page (the title's, 1360 by 768 units): the planks
//! where each was drawn, the graffiti at the size they were drawn at.

use std::collections::HashMap;
use std::sync::Mutex;

use resvg::tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
use resvg::usvg;

/// The fence: one group `plank-NN` per plank, left to right, on the page
/// where each plank was drawn; `plank-NN-board` is its board shape.
const FENCE: &str = include_str!("../../assets/modern/title/fence.svg");

macro_rules! graffiti {
    ($($n:literal),* $(,)?) => {
        &[$(include_str!(concat!("../../assets/modern/graffiti/", $n, ".svg"))),*]
    };
}

/// The graffiti, each its own drawing cut to its size (on the page's scale):
/// the painted ones, then the blue spray tags.
const GRAFFITI: &[&str] = graffiti!(
    "graffiti_01",
    "graffiti_02",
    "graffiti_06",
    "graffiti_07",
    "graffiti_08",
    "graffiti_09",
    "graffiti_10",
    "graffiti_12",
    "graffiti_13",
    "graffiti_14",
    "graffiti_19",
    "graffiti_21",
    "graffiti_22",
    "graffiti_23",
    "graffiti_26",
    "graffiti_27",
    "graffiti_28",
    "graffiti_31",
    "graffiti_34",
    "graffiti_35",
    "graffiti_36",
    "graffiti_37",
    "graffiti_40",
    "graffiti_41",
    "graffiti_44",
    "graffiti_46",
    "graffiti_48",
    "graffiti_49",
    "graffiti_53",
    "graffiti_55",
    "graffiti_56",
    "graffiti_59",
    "graffiti_60",
    "graffiti_61",
    "graffiti_63",
    "graffiti_66",
    "graffiti_73",
    "graffiti_76",
    "graffiti_77",
    "graffiti_78",
    "graffiti_80",
    "graffiti_81",
    "graffiti_82",
    "graffiti_83",
    "graffiti_84",
    "spray_01",
    "spray_02",
    "spray_03",
    "spray_04",
    "spray_05",
    "spray_06",
);

/// The row the planks' tops (on average) go on, in world units: the title
/// cat walks just above it (drawn at `FENCE_Y`, 96, 11 rows tall).
pub(super) const FENCE_TOP: f32 = 106.5;

/// The black gap between neighbouring boards, page units: at least, at most
/// (it varies a little from seam to seam). Narrower than the drawing's
/// (about 2): each plank's own outline darkens the seam already.
const PLANK_GAP: (f32, f32) = (0.3, 1.1);
/// How far each plank laid leans from upright, degrees about its foot: just
/// enough that the gaps between them aren't ruled. A few steps, so each
/// plank's picture at each is kept (see `plank_picture`).
const PLANK_LEANS: [f32; 3] = [-0.15, 0.0, 0.15];
/// The black behind the planks reaches this far past each side (page
/// units): under the widest gap, its leaning ends too.
const BACKING_SPREAD: f32 = PLANK_GAP.1 + 1.0;
/// The black behind a plank starts this far below its top (page units), so
/// its rounded top stands against what's behind the fence.
const BACKING_BELOW_TOP: f32 = 10.0;
/// Pieces narrower than this (page units) are slivers at the drawing's
/// edges, not planks: they aren't dealt.
const MIN_PLANK: f32 = 15.0;

/// Graffiti go this far (page units) below the planks' tops, and keep this
/// far from the shown fence's sides, its bottom and each other.
const GRAFFITI_BELOW_TOP: f32 = 25.0;
const GRAFFITI_MARGIN: f32 = 15.0;
/// A graffiti may be hidden behind something in front of the fence this much
/// at most: not at all.
pub(super) const GRAFFITI_HIDDEN: f32 = 0.0;
/// How many graffiti a fence gets, at least and at most.
const GRAFFITI_COUNT: (usize, usize) = (4, 8);
/// Each graffiti is drawn this much of its drawn size, at least and at most,
/// and turned up to this many degrees either way.
const GRAFFITI_SCALE: (f32, f32) = (0.45, 0.75);
const GRAFFITI_TURN: f32 = 25.0;

/// Where a graffiti goes: which one, its middle (page units), its size (a
/// share of its drawn size) and its turn (degrees, clockwise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placed {
    pub piece: usize,
    pub middle: (f32, f32),
    pub scale: f32,
    pub turn: f32,
}

impl Placed {
    /// The box the turned piece of `size` takes: left, top, right, bottom.
    fn bounds(&self, size: (f32, f32)) -> (f32, f32, f32, f32) {
        let (w, h) = turned(size, self.scale, self.turn);
        (
            self.middle.0 - w / 2.0,
            self.middle.1 - h / 2.0,
            self.middle.0 + w / 2.0,
            self.middle.1 + h / 2.0,
        )
    }
}

/// The width and height of the box around a `size` piece drawn at `scale`
/// and turned `turn` degrees.
fn turned(size: (f32, f32), scale: f32, turn: f32) -> (f32, f32) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let (w, h) = (size.0 * scale, size.1 * scale);
    (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs())
}

pub(super) struct Fence {
    fence: super::Art,
    /// Each plank's group id, its board's left edge, width and top (the board
    /// is the plank as seen; its group also holds grain and outline pieces
    /// that spill a little), and the plank's bottom, on the page.
    planks: Vec<(String, f32, f32, f32, f32)>,
    /// Where the fence ends on the right, on the page.
    fence_end: f32,
    /// The page units the planks' tops are at, on average.
    top: f32,
    graffiti: Vec<super::Art>,
    /// Each plank drawn at a scale and lean (plank, the bits of its scale
    /// across and down and of its lean): laid as they are for every fence.
    plank_pictures: Mutex<HashMap<(usize, u32, u32, u32), Pixmap>>,
}

/// A plank's picture, where its layer box starts on the page, and where
/// that box's corner is in the picture (pixels).
type LaidPlank = (Pixmap, (f32, f32), (f32, f32));

impl Fence {
    pub(super) fn new() -> Self {
        let options = usvg::Options::default();
        let fence = super::Art::parse(FENCE, &options)
            .unwrap_or_else(|e| panic!("the fence doesn't parse: {e}"));
        let mut planks = Vec::new();
        let mut tops = Vec::new();
        while let Some(plank) = fence.node_by_id(&format!("plank-{:02}", planks.len())) {
            let whole = plank.abs_bounding_box().expect("a plank has a size");
            let board = fence
                .node_by_id(&format!("plank-{:02}-board", planks.len()))
                .and_then(|n| n.abs_bounding_box())
                .expect("a plank has its board");
            planks.push((
                format!("plank-{:02}", planks.len()),
                board.x(),
                board.width(),
                board.y(),
                whole.bottom(),
            ));
            tops.push(board.y());
        }
        assert!(planks.len() > 1, "the fence has no planks");
        tops.sort_by(f32::total_cmp);
        let graffiti = GRAFFITI
            .iter()
            .enumerate()
            .map(|(i, svg)| {
                super::Art::parse(svg, &options)
                    .unwrap_or_else(|e| panic!("graffiti {i} doesn't parse: {e}"))
            })
            .collect();
        Self {
            fence_end: planks.last().map_or(0.0, |p| p.1 + p.2),
            top: tops[tops.len() / 2],
            fence,
            planks,
            graffiti,
            plank_pictures: Mutex::new(HashMap::new()),
        }
    }

    /// The page's size.
    pub(super) fn page(&self) -> usvg::Size {
        self.fence.size()
    }

    /// Screen pixels per page unit for a view of `view_scale` pixels per world
    /// unit: the planks' tops land on `FENCE_TOP`.
    pub(super) fn scale(&self, view_scale: f32) -> f32 {
        FENCE_TOP * view_scale / self.top
    }

    /// The page units the planks' tops are at, on average.
    pub(super) fn top(&self) -> f32 {
        self.top
    }

    /// The highest a plank's bottom reaches, on the page: the fence is whole
    /// down to here.
    pub(super) fn bottom(&self) -> f32 {
        self.planks.iter().map(|p| p.4).fold(f32::MAX, f32::min)
    }

    /// The planks of fence number `fence`, side by side from the fence's
    /// left end, a small gap of varying width between boards, dealt again
    /// from the start if they run out; whatever passes the ends is off the
    /// page's sides. Each: which plank, its left edge and the gap after it.
    fn lay(&self, fence: u32) -> Vec<(usize, f32, f32)> {
        let deck: Vec<usize> = deal(self.planks.len(), fence)
            .into_iter()
            .filter(|&p| self.planks[p].2 >= MIN_PLANK)
            .collect();
        let mut x = self.planks[0].1;
        let mut laid = Vec::new();
        for (seam, plank) in deck.iter().cycle().copied().enumerate() {
            if x >= self.fence_end {
                break;
            }
            let gap = PLANK_GAP.0 + (PLANK_GAP.1 - PLANK_GAP.0) * jitter(fence, seam as u32);
            laid.push((plank, x, gap));
            x += self.planks[plank].2 + gap;
        }
        laid
    }

    /// How far below the usual top (page units, less than 0 above it) the
    /// planks of fence `fence` are on average over `from..to` across the
    /// page.
    pub(super) fn dip(&self, fence: u32, (from, to): (f32, f32)) -> f32 {
        let (mut sum, mut covered) = (0.0, 0.0);
        for (plank, x, gap) in self.lay(fence) {
            let (_, _, width, top, _) = &self.planks[plank];
            let over = (to.min(x + width + gap) - from.max(x)).max(0.0);
            sum += over * (top - self.top);
            covered += over;
        }
        if covered > 0.0 { sum / covered } else { 0.0 }
    }

    /// Draw fence number `fence` into `pixmap` through `page` (page units to
    /// pixels, scaled and moved only): its planks, then its graffiti within
    /// the page's columns `shown` (left, right), where `hidden` (a page
    /// rectangle: x, y, w, h) says they are hidden no more than
    /// `GRAFFITI_HIDDEN`.
    /// Plank `plank` (its group `id`) as drawn, at `page`'s scale, leaning
    /// `lean` degrees about its foot; where its layer box starts on the
    /// page; and where that box's corner is in the picture (pixels: room
    /// around it for the lean). Drawn once a scale and lean (and kept in the
    /// picture cache).
    fn plank_picture(
        &self,
        (plank, id): (usize, &str),
        page: Transform,
        lean: f32,
    ) -> Option<LaidPlank> {
        let node = self.fence.node_by_id(id)?;
        let layer = node.abs_layer_bounding_box()?;
        let at = (layer.x(), layer.y());
        let (w0, h0) = (layer.width() * page.sx, layer.height() * page.sy);
        let sin = lean.to_radians().sin().abs();
        let corner = ((h0 * sin).ceil() + 1.0, (w0 / 2.0 * sin).ceil() + 1.0);
        let memo = (plank, page.sx.to_bits(), page.sy.to_bits(), lean.to_bits());
        let mut pictures = self.plank_pictures.lock().ok()?;
        if let Some(p) = pictures.get(&memo) {
            return Some((p.clone(), at, corner));
        }
        let key = self
            .fence
            .key()
            .text("plank")
            .text(id)
            .number(page.sx)
            .number(page.sy)
            .number(lean);
        let picture = super::cache::picture(key, || {
            let w = (w0 + 2.0 * corner.0).ceil() as u32;
            let h = (h0 + 2.0 * corner.1).ceil() as u32;
            let mut p = Pixmap::new(w, h)?;
            let t =
                Transform::from_row(page.sx, 0.0, 0.0, page.sy, corner.0, corner.1).post_concat(
                    Transform::from_rotate_at(lean, corner.0 + w0 / 2.0, corner.1 + h0),
                );
            resvg::render_node(node, t, &mut p.as_mut());
            Some(p)
        })?;
        pictures.insert(memo, picture.clone());
        Some((picture, at, corner))
    }

    pub(super) fn draw(
        &self,
        pixmap: &mut Pixmap,
        page: Transform,
        fence: u32,
        shown: (f32, f32),
        hidden: impl Fn(f32, f32, f32, f32) -> f32,
    ) {
        let mut black = Paint::default();
        black.set_color(Color::BLACK);
        // The planks go on a layer of their own first: some pieces cut with
        // them were drawn above the fence (things standing on it), and are
        // cleared off.
        let Some(mut boards) = Pixmap::new(pixmap.width(), pixmap.height()) else {
            return;
        };
        let mut laid = Vec::new();
        for (seam, (plank, x, gap)) in self.lay(fence).into_iter().enumerate() {
            let (id, left, width, top, bottom) = &self.planks[plank];
            // Its own slight lean.
            let step =
                (jitter(fence ^ 0x2545_f491, seam as u32) * PLANK_LEANS.len() as f32) as usize;
            let lean = PLANK_LEANS[step.min(PLANK_LEANS.len() - 1)];
            // The black the drawn planks stood on: it shows between them as
            // their outlines, from just under the plank's top down.
            if let Some(rect) = Rect::from_ltrb(
                x - BACKING_SPREAD,
                top + BACKING_BELOW_TOP,
                x + width + BACKING_SPREAD,
                *bottom,
            ) {
                boards.fill_rect(rect, &black, page, None);
            }
            if let Some((picture, layer, corner)) = self.plank_picture((plank, id), page, lean) {
                // Its layer box where the plank was, moved so the plank starts
                // at x, to the pixel.
                let (px, py) = (
                    page.sx * (layer.0 + x - left) + page.tx,
                    page.sy * layer.1 + page.ty,
                );
                boards.draw_pixmap(
                    (px - corner.0).round() as i32,
                    (py - corner.1).round() as i32,
                    picture.as_ref(),
                    &resvg::tiny_skia::PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
            laid.push((x, *width, gap, *top, *bottom));
        }
        for (n, &(x, width, _, top, bottom)) in laid.iter().enumerate() {
            crack(&mut boards, page, fence, n as u32, (x, width, top, bottom));
        }
        let (w, h) = (boards.width() as i64, boards.height() as i64);
        let data = boards.data_mut();
        for (x, width, top) in laid.into_iter().map(|(x, w, g, t, _)| (x, w + g, t)) {
            // Page to pixels: `page` only scales and moves.
            let x0 = (page.sx * x + page.tx).floor() as i64;
            let x1 = (page.sx * (x + width) + page.tx).ceil() as i64;
            let y1 = (page.sy * top + page.ty).floor() as i64;
            for y in 0..y1.clamp(0, h) {
                let row = (y * w) as usize * 4;
                data[row + x0.clamp(0, w) as usize * 4..row + x1.clamp(0, w) as usize * 4].fill(0);
            }
        }
        pixmap.draw_pixmap(
            0,
            0,
            boards.as_ref(),
            &resvg::tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        // Graffiti over the fence, picked and placed anew for each fence.
        let area = (
            shown.0 + GRAFFITI_MARGIN,
            self.top + GRAFFITI_BELOW_TOP,
            shown.1 - GRAFFITI_MARGIN,
            self.bottom() - GRAFFITI_MARGIN,
        );
        let sizes: Vec<(f32, f32)> = self
            .graffiti
            .iter()
            .map(|t| (t.size().width(), t.size().height()))
            .collect();
        // They go on a layer of their own, then onto the wood: soaked into
        // it, the grain shows through the paint.
        let Some(mut paint) = Pixmap::new(pixmap.width(), pixmap.height()) else {
            return;
        };
        for p in scatter(&sizes, area, fence, hidden) {
            let (w, h) = sizes[p.piece];
            // About its middle: there, turned, at its size.
            let t = page
                .pre_translate(p.middle.0, p.middle.1)
                .pre_rotate(p.turn)
                .pre_scale(p.scale, p.scale)
                .pre_translate(-w / 2.0, -h / 2.0);
            resvg::render(&self.graffiti[p.piece], t, &mut paint.as_mut());
        }
        soak(pixmap, &paint, &boards);
    }
}

/// How opaque the paint is on the wood: a little of the wood shows through.
const PAINT_COVER: f32 = 0.88;

/// Lay `paint` (the graffiti) onto `out`, soaked into the wood of `boards`:
/// each painted pixel shaded by how light the board is there against the
/// boards' usual light, and a little of the wood showing through.
fn soak(out: &mut Pixmap, paint: &Pixmap, boards: &Pixmap) {
    let (sum, n) = boards
        .data()
        .chunks_exact(4)
        .filter_map(super::brightness)
        .fold((0.0, 0u32), |(s, n), b| (s + b, n + 1));
    let usual = if n == 0 {
        1.0
    } else {
        (sum / n as f32).max(0.05)
    };
    for ((o, p), b) in out
        .data_mut()
        .chunks_exact_mut(4)
        .zip(paint.data().chunks_exact(4))
        .zip(boards.data().chunks_exact(4))
    {
        if p[3] == 0 {
            continue;
        }
        let shade = super::brightness(b).map_or(1.0, |b| {
            (b / usual).clamp(super::GRAIN_SHADE.0, super::GRAIN_SHADE.1)
        });
        let a = f32::from(p[3]) * PAINT_COVER;
        let keep = 1.0 - a / 255.0;
        for c in 0..3 {
            let src = (f32::from(p[c]) * shade).min(f32::from(p[3])) * PAINT_COVER;
            o[c] = (src + f32::from(o[c]) * keep).round().min(255.0) as u8;
        }
        o[3] = (a + f32::from(o[3]) * keep).round().min(255.0) as u8;
    }
}

/// A share of the planks that have a crack, and how long one may be, as a
/// share of the plank's height: at least, at most.
const CRACKED: f32 = 0.35;
const CRACK_LENGTH: (f32, f32) = (0.15, 0.45);
/// A crack's width where it opens, in page units, and its colours: the split
/// and the lit edge beside it.
const CRACK_WIDTH: f32 = 2.4;
const CRACK_DARK: [u8; 4] = [6, 14, 18, 235];
const CRACK_LIGHT: [u8; 4] = [150, 205, 210, 70];

/// Maybe split plank `n` of fence `fence` (left, width, top, bottom, page
/// units) along its grain: a dark crack from its top or bottom end that
/// wavers and narrows as it goes, now and then forking, lit on one side.
fn crack(pixmap: &mut Pixmap, page: Transform, fence: u32, n: u32, plank: (f32, f32, f32, f32)) {
    let mut k = 0u32;
    let salt = fence.wrapping_mul(0x9E37_79B1) ^ n.wrapping_mul(0x85EB_CA6B) ^ 0xC4AC;
    let mut next = || {
        k += 1;
        jitter(salt, k)
    };
    if next() >= CRACKED {
        return;
    }
    let (left, width, top, bottom) = plank;
    // Clear of the rounded top and the plank's sides.
    let (top, bottom) = (top + BACKING_BELOW_TOP + 4.0, bottom - 2.0);
    let height = bottom - top;
    let length = height * (CRACK_LENGTH.0 + (CRACK_LENGTH.1 - CRACK_LENGTH.0) * next());
    let from_top = next() < 0.5;
    let x = left + width * (0.25 + 0.5 * next());
    let (y, dir) = if from_top { (top, 1.0) } else { (bottom, -1.0) };
    let mut lines = vec![split(x, y, dir, length, &mut next)];
    // A fork, from somewhere along it.
    if next() < 0.4 {
        let at = lines[0].len() / 3 + (next() * (lines[0].len() / 3) as f32) as usize;
        let (fx, fy) = lines[0][at.min(lines[0].len() - 1)];
        let lean = if next() < 0.5 { -1.0 } else { 1.0 };
        let mut fork = split(fx, fy, dir, length * 0.4, &mut next);
        for (i, p) in fork.iter_mut().enumerate() {
            p.0 += lean * i as f32 * 0.6;
        }
        lines.push(fork);
    }
    for line in &lines {
        let wide = if std::ptr::eq(line, &lines[0]) {
            CRACK_WIDTH
        } else {
            CRACK_WIDTH * 0.5
        };
        // The lit edge, a little to the right, then the split over it.
        for (offset, colour, scale) in [(0.9, CRACK_LIGHT, 0.7), (0.0, CRACK_DARK, 1.0)] {
            let mut paint = Paint::default();
            paint.set_color_rgba8(colour[0], colour[1], colour[2], colour[3]);
            paint.anti_alias = true;
            if let Some(path) = tapered(line, wide * scale, offset) {
                pixmap.fill_path(
                    &path,
                    &paint,
                    resvg::tiny_skia::FillRule::Winding,
                    page,
                    None,
                );
            }
        }
    }
}

/// The points of a crack from (x, y), `length` long going `dir` (1 down,
/// -1 up), wavering across as it goes.
fn split(x: f32, y: f32, dir: f32, length: f32, next: &mut impl FnMut() -> f32) -> Vec<(f32, f32)> {
    let step = 3.0;
    let steps = (length / step).max(2.0) as usize;
    let mut points = Vec::with_capacity(steps + 1);
    let mut cx = x;
    for i in 0..=steps {
        points.push((cx, y + dir * i as f32 * step));
        cx += (next() - 0.5) * 1.6;
    }
    points
}

/// A filled outline along `line`, `width` wide at its start and coming to a
/// point at its end, moved `offset` across.
fn tapered(line: &[(f32, f32)], width: f32, offset: f32) -> Option<resvg::tiny_skia::Path> {
    let n = line.len();
    if n < 2 {
        return None;
    }
    let half = |i: usize| width / 2.0 * (1.0 - i as f32 / (n - 1) as f32);
    let mut pb = resvg::tiny_skia::PathBuilder::new();
    pb.move_to(line[0].0 - half(0) + offset, line[0].1);
    for (i, &(x, y)) in line.iter().enumerate().skip(1) {
        pb.line_to(x - half(i) + offset, y);
    }
    for (i, &(x, y)) in line.iter().enumerate().rev() {
        pb.line_to(x + half(i) + offset, y);
    }
    pb.close();
    pb.finish()
}

/// Which plank goes in each slot for fence number `fence`: a shuffle of
/// `n` planks, the same for the same fence (xorshift, Fisher–Yates).
pub(super) fn deal(n: usize, fence: u32) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    if fence == 0 {
        return order; // before the game builds one: the fence as drawn
    }
    let mut state = u64::from(fence).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for i in (1..n).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        order.swap(i, (state % (i as u64 + 1)) as usize);
    }
    order
}

/// The graffiti for fence `fence`, of these `sizes`: which ones, each at
/// its own size and turn, all inside `area` (left, top, right, bottom), apart
/// from each other and not `hidden` (a page rectangle: x, y, w, h). A piece
/// that finds no free place is left out.
pub(super) fn scatter(
    sizes: &[(f32, f32)],
    area: (f32, f32, f32, f32),
    fence: u32,
    hidden: impl Fn(f32, f32, f32, f32) -> f32,
) -> Vec<Placed> {
    let salt = fence.wrapping_mul(0x2545_F491) ^ 0x5EED;
    let mut k = 0u32;
    let mut next = || {
        k += 1;
        jitter(salt, k)
    };
    let (least, most) = GRAFFITI_COUNT;
    let count = (least + (next() * (most - least + 1) as f32) as usize).min(sizes.len());
    let mut placed: Vec<(Placed, (f32, f32, f32, f32))> = Vec::new();
    for piece in deal(sizes.len(), salt) {
        if placed.len() == count {
            break;
        }
        let scale = GRAFFITI_SCALE.0 + (GRAFFITI_SCALE.1 - GRAFFITI_SCALE.0) * next();
        let turn = (next() * 2.0 - 1.0) * GRAFFITI_TURN;
        let (w, h) = turned(sizes[piece], scale, turn);
        let (rx, ry) = (area.2 - area.0 - w, area.3 - area.1 - h);
        if rx < 0.0 || ry < 0.0 {
            continue;
        }
        for _ in 0..40 {
            let (x, y) = (area.0 + next() * rx, area.1 + next() * ry);
            let m = GRAFFITI_MARGIN;
            let clear = placed
                .iter()
                .all(|(_, b)| x + w + m < b.0 || b.2 + m < x || y + h + m < b.1 || b.3 + m < y);
            if clear && hidden(x, y, w, h) <= GRAFFITI_HIDDEN {
                let p = Placed {
                    piece,
                    middle: (x + w / 2.0, y + h / 2.0),
                    scale,
                    turn,
                };
                placed.push((p, p.bounds(sizes[piece])));
                break;
            }
        }
    }
    placed.into_iter().map(|(p, _)| p).collect()
}

/// A number in 0..1 for seam `seam` of fence `fence`, the same each time.
pub(super) fn jitter(fence: u32, seam: u32) -> f32 {
    let mut h = (u64::from(fence) << 32 | u64::from(seam)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 1000) as f32 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graffiti_land_on_the_fence_apart() {
        let f = Fence::new();
        let sizes: Vec<(f32, f32)> = f
            .graffiti
            .iter()
            .map(|t| (t.size().width(), t.size().height()))
            .collect();
        let area = (100.0, 420.0, 1250.0, 590.0);
        let mut layouts = std::collections::HashSet::new();
        for fence in 1..20 {
            let placed = scatter(&sizes, area, fence, |_, _, _, _| 0.0);
            assert!(placed.len() >= GRAFFITI_COUNT.0, "{placed:?}");
            let boxes: Vec<_> = placed.iter().map(|p| p.bounds(sizes[p.piece])).collect();
            for p in &placed {
                assert!((GRAFFITI_SCALE.0..=GRAFFITI_SCALE.1).contains(&p.scale));
                assert!(p.turn.abs() <= GRAFFITI_TURN);
            }
            for (i, a) in boxes.iter().enumerate() {
                let e = 0.01;
                assert!(
                    a.0 >= area.0 - e
                        && a.1 >= area.1 - e
                        && a.2 <= area.2 + e
                        && a.3 <= area.3 + e
                );
                for b in &boxes[i + 1..] {
                    assert!(a.2 < b.0 || b.2 < a.0 || a.3 < b.1 || b.3 < a.1, "overlap");
                }
            }
            layouts.insert(format!("{placed:?}"));
        }
        assert!(layouts.len() > 15, "fences get different graffiti");
    }

    #[test]
    fn every_fence_deals_every_plank_once() {
        let f = Fence::new();
        assert!(f.planks.len() > 30, "planks found: {}", f.planks.len());
        let n = f.planks.len();
        let (a, b) = (deal(n, 1), deal(n, 2));
        for order in [&a, &b] {
            let mut sorted = order.clone();
            sorted.sort();
            assert_eq!(sorted, (0..n).collect::<Vec<_>>());
        }
        assert_ne!(a, b, "a new fence, new planks");
        assert_eq!(a, deal(n, 1), "the same fence, the same planks");
    }
}
