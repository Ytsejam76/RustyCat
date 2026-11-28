//! The title screen in the modern look: a painted alley at night with the
//! RustyCat logo, in place of the original screen and its credits.
//!
//! The scene is drawn from layers on one page: the bare backdrop (buildings,
//! pavement), the fence's planks, then the graffiti, the bins and the litter,
//! and the RustyCat logo above, with a drop shadow. The planks are dealt into
//! the fence's places in a new order each time the game builds a fence, as
//! the original picks its plank tops anew, and a few of the graffiti pieces,
//! picked at random, are scattered over it. The scene is sized so the planks' tops are where the
//! title cat walks.

use log::warn;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use crate::cga::cga_emu::{HEIGHT, WIDTH};

/// The backdrop, behind the fence.
const BACKDROP: &str = include_str!("../../assets/modern/title/backdrop.svg");
/// The fence: one group `plank-NN` per plank, left to right, on the backdrop's
/// page where each plank was drawn; `plank-NN-board` is its board shape.
const FENCE: &str = include_str!("../../assets/modern/title/fence.svg");
/// The logo, over the sky.
const LOGO: &str = include_str!("../../assets/modern/title/logo.svg");

/// The graffiti: one group `graffiti-N` per piece, on the backdrop's page.
const GRAFFITI: &str = include_str!("../../assets/modern/title/graffiti.svg");

/// The layers in front of the fence and its graffiti, back to front, on the
/// backdrop's page.
const LAYERS: [(&str, &str); 2] = [
    ("bins", include_str!("../../assets/modern/title/bins.svg")),
    (
        "litter",
        include_str!("../../assets/modern/title/litter.svg"),
    ),
];

/// The row the title cat walks on: it is drawn at `FENCE_Y` (96), 11 rows
/// tall. The planks' tops (on average) go here.
const FENCE_TOP: f32 = 106.5;

/// The black gap between neighbouring boards, page units: at least, at most
/// (it varies from seam to seam).
const PLANK_GAP: (f32, f32) = (1.0, 3.0);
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
/// A graffiti may be hidden behind the bins this much at most.
const GRAFFITI_HIDDEN: f32 = 0.2;
/// The bins' coverage map is this fraction of the page's size.
const MASK_SCALE: f32 = 0.25;
/// How many graffiti a fence gets, at least and at most.
const GRAFFITI_COUNT: (usize, usize) = (3, 6);

/// Behind the fence: the page height from which the buildings are stretched
/// down, and by how much (enough to reach under the lowest plank top).
const BACKFILL: (f32, f32) = (330.0, 1.8);

/// The logo's drop shadow, in the logo's own units: offset down, blur, and
/// opacity (black).
const LOGO_SHADOW: (f32, f32, f32) = (7.0, 6.0, 0.9);

/// The logo: its top row, and its height in rows (it is centred across).
const LOGO_TOP: f32 = 6.0;
const LOGO_HEIGHT: f32 = 72.0;

pub(super) struct Title {
    backdrop: usvg::Tree,
    fence: usvg::Tree,
    /// Each plank's group id, its board's left edge, width and top (the board
    /// is the plank as seen; its group also holds grain and outline pieces
    /// that spill a little), and the plank's bottom, on the page.
    planks: Vec<(String, f32, f32, f32, f32)>,
    /// Where the fence ends on the right, on the page.
    fence_end: f32,
    /// The page units the planks' tops are at, on average.
    fence_top: f32,
    graffiti: usvg::Tree,
    /// Each graffiti piece's group id and its box on the page.
    pieces: Vec<(String, resvg::tiny_skia::Rect)>,
    /// Where the bins are: their coverage at `MASK_SCALE` of the page, for
    /// keeping graffiti out from behind them.
    bins_mask: Pixmap,
    layers: Vec<usvg::Tree>,
    logo: usvg::Tree,
    /// The scene rasterised for one view and fence: (scale key, fence, pixmap).
    raster: Option<(u32, u32, Pixmap)>,
}

impl Title {
    pub(super) fn new() -> Self {
        let options = usvg::Options::default();
        let parse = |name: &str, svg: &str| {
            usvg::Tree::from_str(svg, &options)
                .unwrap_or_else(|e| panic!("title layer {name} doesn't parse: {e}"))
        };
        let layers = LAYERS.iter().map(|(name, svg)| parse(name, svg)).collect();
        let fence = parse("fence", FENCE);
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
        let fence_end = planks.last().map_or(0.0, |p| p.1 + p.2);
        let graffiti = parse("graffiti", GRAFFITI);
        let mut pieces = Vec::new();
        while let Some(piece) = graffiti.node_by_id(&format!("graffiti-{}", pieces.len())) {
            let b = piece.abs_bounding_box().expect("a graffiti has a size");
            pieces.push((format!("graffiti-{}", pieces.len()), b));
        }
        let page = parse("backdrop", BACKDROP).size();
        let mut bins_mask = Pixmap::new(
            (page.width() * MASK_SCALE).ceil() as u32,
            (page.height() * MASK_SCALE).ceil() as u32,
        )
        .expect("bins mask");
        if let Some((_, svg)) = LAYERS.iter().find(|(name, _)| *name == "bins") {
            resvg::render(
                &parse("bins", svg),
                Transform::from_scale(MASK_SCALE, MASK_SCALE),
                &mut bins_mask.as_mut(),
            );
        }
        Self {
            bins_mask,
            backdrop: parse("backdrop", BACKDROP),
            fence_top: tops[tops.len() / 2],
            fence_end,
            fence,
            planks,
            graffiti,
            pieces,
            layers,
            logo: parse("logo", &with_drop_shadow(LOGO)),
            raster: None,
        }
    }

    /// Draw the title over the whole canvas. `fence` counts the fences the
    /// game has built: each gets its own planks and graffiti.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, fence: u32) {
        out.chunks_exact_mut(4)
            .for_each(|px| px.copy_from_slice(&[0, 0, 0, 255]));
        if let Some((pixmap, x)) = self.scene(view, fence) {
            copy_opaque(out, view.width, pixmap, x, view.top.round() as i32);
        }
    }

    /// Rasterise the scene for `view` once, so the title never waits.
    pub(super) fn prepare(&mut self, view: &View, fence: u32) {
        self.scene(view, fence);
    }

    /// The scene at the world's height for `view` with the planks dealt for
    /// `fence`, and where its left edge goes: centred on the world.
    fn scene(&mut self, view: &View, fence: u32) -> Option<(&Pixmap, i32)> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, f, _)) if *k == key && *f == fence) {
            let size = self.backdrop.size();
            // Page units to pixels: the planks' tops land on the cat's row;
            // the page's top is the screen's top, its bottom may run off.
            let scale = FENCE_TOP * view.scale / self.fence_top;
            let w = (size.width() * scale).round() as u32;
            let h = (HEIGHT as f32 * view.scale).round() as u32;
            let Some(mut pixmap) = Pixmap::new(w.max(1), h.max(1)) else {
                warn!("title scene {w}x{h} too large");
                return None;
            };
            pixmap.fill(resvg::tiny_skia::Color::BLACK);
            let page = Transform::from_scale(scale, scale);
            // The buildings are drawn down to where the drawn planks' tops
            // were; a shorter plank dealt there would show nothing above it.
            // Under the backdrop goes a copy with its lowest strip of
            // buildings stretched down, seen only through those notches.
            let (from, stretch) = BACKFILL;
            let stretched = page
                .pre_translate(0.0, from)
                .pre_scale(1.0, stretch)
                .pre_translate(0.0, -from);
            resvg::render(&self.backdrop, stretched, &mut pixmap.as_mut());
            resvg::render(&self.backdrop, page, &mut pixmap.as_mut());
            // The dealt planks side by side from the fence's left end, a
            // small gap of varying width between boards, dealt again from the
            // start if they run out; whatever passes the ends is off the
            // page's sides.
            let deck: Vec<usize> = deal(self.planks.len(), fence)
                .into_iter()
                .filter(|&p| self.planks[p].2 >= MIN_PLANK)
                .collect();
            let mut x = self.planks[0].1;
            for (seam, plank) in deck.iter().cycle().copied().enumerate() {
                if x >= self.fence_end || deck.is_empty() {
                    break;
                }
                let (id, left, width, top, bottom) = &self.planks[plank];
                // The black the drawn planks stood on: it shows between them
                // as their outlines, from just under the plank's top down.
                let gap = PLANK_GAP.0 + (PLANK_GAP.1 - PLANK_GAP.0) * jitter(fence, seam as u32);
                if let Some(rect) = resvg::tiny_skia::Rect::from_ltrb(
                    x - PLANK_GAP.1,
                    top + BACKING_BELOW_TOP,
                    x + width + PLANK_GAP.1,
                    *bottom,
                ) {
                    let mut black = resvg::tiny_skia::Paint::default();
                    black.set_color(resvg::tiny_skia::Color::BLACK);
                    pixmap.fill_rect(rect, &black, page, None);
                }
                let Some(node) = self.fence.node_by_id(id) else {
                    continue;
                };
                let Some(layer) = node.abs_layer_bounding_box() else {
                    continue;
                };
                // render_node draws the group from its own layer box: put that
                // box where the plank was, moved so the plank starts at x.
                let at = page.pre_translate(layer.x() + x - left, layer.y());
                resvg::render_node(node, at, &mut pixmap.as_mut());
                x += width + gap;
            }
            // Graffiti over the fence, picked and placed anew for each fence,
            // within the part of the fence the screen shows.
            let shown = WIDTH as f32 * view.scale / scale;
            let left = size.width() / 2.0 - shown / 2.0;
            let bottom = self.planks.iter().map(|p| p.4).fold(f32::MAX, f32::min);
            let area = (
                left + GRAFFITI_MARGIN,
                self.fence_top + GRAFFITI_BELOW_TOP,
                left + shown - GRAFFITI_MARGIN,
                bottom - GRAFFITI_MARGIN,
            );
            let hidden = |x: f32, y: f32, w: f32, h: f32| hidden_by(&self.bins_mask, x, y, w, h);
            for (id, at) in scatter(&self.pieces, area, fence, hidden) {
                let Some(node) = self.graffiti.node_by_id(id) else {
                    continue;
                };
                let Some(layer) = node.abs_layer_bounding_box() else {
                    continue;
                };
                let Some(b) = node.abs_bounding_box() else {
                    continue;
                };
                let t = page.pre_translate(layer.x() + at.0 - b.x(), layer.y() + at.1 - b.y());
                resvg::render_node(node, t, &mut pixmap.as_mut());
            }
            for layer in &self.layers {
                resvg::render(layer, page, &mut pixmap.as_mut());
            }
            let logo = self.logo.size();
            let logo_scale = LOGO_HEIGHT * view.scale / logo.height();
            let logo_x = (w as f32 - logo.width() * logo_scale) / 2.0;
            resvg::render(
                &self.logo,
                Transform::from_row(
                    logo_scale,
                    0.0,
                    0.0,
                    logo_scale,
                    logo_x,
                    LOGO_TOP * view.scale,
                ),
                &mut pixmap.as_mut(),
            );
            self.raster = Some((key, fence, pixmap));
        }
        let (_, _, pixmap) = self.raster.as_ref()?;
        let world_middle = view.x(WIDTH as f32 / 2.0);
        Some((
            pixmap,
            (world_middle - pixmap.width() as f32 / 2.0).round() as i32,
        ))
    }
}

/// Which plank goes in each slot for fence number `fence`: a shuffle of
/// `n` planks, the same for the same fence (xorshift, Fisher–Yates).
fn deal(n: usize, fence: u32) -> Vec<usize> {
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

/// The graffiti for fence `fence`: which pieces, and where each one's top
/// left corner goes, all inside `area` (left, top, right, bottom) and apart
/// from each other. A piece that finds no free place is left out.
fn scatter(
    pieces: &[(String, resvg::tiny_skia::Rect)],
    area: (f32, f32, f32, f32),
    fence: u32,
    hidden: impl Fn(f32, f32, f32, f32) -> f32,
) -> Vec<(&str, (f32, f32))> {
    let salt = fence.wrapping_mul(0x2545_F491) ^ 0x5EED;
    let mut k = 0u32;
    let mut next = || {
        k += 1;
        jitter(salt, k)
    };
    let (least, most) = GRAFFITI_COUNT;
    let count = (least + (next() * (most - least + 1) as f32) as usize).min(pieces.len());
    // Each placed piece: its id, top left corner, and size.
    type Placed<'a> = (&'a str, (f32, f32), (f32, f32));
    let mut placed: Vec<Placed> = Vec::new();
    for i in deal(pieces.len(), salt).into_iter().take(count) {
        let (id, b) = &pieces[i];
        let (w, h) = (b.width(), b.height());
        let (rx, ry) = (area.2 - area.0 - w, area.3 - area.1 - h);
        if rx < 0.0 || ry < 0.0 {
            continue;
        }
        for _ in 0..40 {
            let (x, y) = (area.0 + next() * rx, area.1 + next() * ry);
            let m = GRAFFITI_MARGIN;
            let clear = placed.iter().all(|(_, (px, py), (pw, ph))| {
                x + w + m < *px || *px + pw + m < x || y + h + m < *py || *py + ph + m < y
            });
            if clear && hidden(x, y, w, h) <= GRAFFITI_HIDDEN {
                placed.push((id, (x, y), (w, h)));
                break;
            }
        }
    }
    placed.into_iter().map(|(id, at, _)| (id, at)).collect()
}

/// The share of the page rectangle (x, y, w, h) covered in `mask`.
fn hidden_by(mask: &Pixmap, x: f32, y: f32, w: f32, h: f32) -> f32 {
    let (x0, y0) = ((x * MASK_SCALE) as i32, (y * MASK_SCALE) as i32);
    let (x1, y1) = (((x + w) * MASK_SCALE) as i32, ((y + h) * MASK_SCALE) as i32);
    let (mut total, mut covered) = (0u32, 0u32);
    for py in y0.max(0)..y1.min(mask.height() as i32) {
        for px in x0.max(0)..x1.min(mask.width() as i32) {
            total += 1;
            if mask
                .pixel(px as u32, py as u32)
                .is_some_and(|p| p.alpha() > 128)
            {
                covered += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        covered as f32 / total as f32
    }
}

/// `svg` with everything after its `<defs>` drawn through a drop shadow
/// filter (`LOGO_SHADOW`), so it stands out against the busy backdrop.
fn with_drop_shadow(svg: &str) -> String {
    let (dy, blur, opacity) = LOGO_SHADOW;
    let filter = format!(
        r#"<filter id="rustycat-drop-shadow" x="-10%" y="-20%" width="120%" height="150%">
<feDropShadow dx="0" dy="{dy}" stdDeviation="{blur}" flood-color="black" flood-opacity="{opacity}"/>
</filter>"#
    );
    let (Some(defs_end), Some(svg_end)) = (svg.find("</defs>"), svg.rfind("</svg>")) else {
        warn!("logo has no <defs>: drawn without its shadow");
        return svg.to_string();
    };
    let body_start = defs_end + "</defs>".len();
    format!(
        "{}{filter}</defs><g filter=\"url(#rustycat-drop-shadow)\">{}</g></svg>",
        &svg[..defs_end],
        &svg[body_start..svg_end],
    )
}

/// A number in 0..1 for seam `seam` of fence `fence`, the same each time.
fn jitter(fence: u32, seam: u32) -> f32 {
    let mut h = (u64::from(fence) << 32 | u64::from(seam)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 1000) as f32 / 1000.0
}

/// An opaque pixmap copied onto the canvas at (x, y), clipped.
fn copy_opaque(out: &mut [u8], out_w: u32, src: &Pixmap, x: i32, y: i32) {
    let out_h = (out.len() / 4) as u32 / out_w;
    let data = src.data();
    let sw = src.width() as i32;
    let (from, to) = (x.max(0), (x + sw).min(out_w as i32));
    if from >= to {
        return;
    }
    for sy in 0..src.height() as i32 {
        let dy = y + sy;
        if dy < 0 || dy >= out_h as i32 {
            continue;
        }
        let s = ((sy * sw + (from - x)) * 4) as usize;
        let d = ((dy as u32 * out_w + from as u32) * 4) as usize;
        let n = ((to - from) * 4) as usize;
        out[d..d + n].copy_from_slice(&data[s..s + n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "timing only"]
    fn time_scene() {
        let mut t = Title::new();
        for (w, h) in [(960, 600), (1920, 1080), (3840, 2160)] {
            let start = std::time::Instant::now();
            t.scene(&View::fit(w, h), 1);
            eprintln!("title scene at {w}x{h}: {:?}", start.elapsed());
        }
    }

    #[test]
    fn the_scene_fills_the_world_height() {
        let mut t = Title::new();
        let view = View::fit(320, 200);
        let page = t.backdrop.size();
        for layer in t.layers.iter().chain([&t.fence, &t.graffiti]) {
            assert_eq!(layer.size(), page, "layers share one page");
        }
        let (p, x) = t.scene(&view, 1).expect("raster");
        assert_eq!(p.height(), 200);
        assert!(
            x <= 0 && x + p.width() as i32 >= 320,
            "covers the world across"
        );
    }

    #[test]
    #[ignore = "writes images for a look"]
    fn save_fences() {
        let dir = std::env::var("FENCE_OUT").unwrap_or_else(|_| "scratch/fence".into());
        let mut t = Title::new();
        for fence in [0u32, 1, 2] {
            let view = View::fit(1280, 800);
            let (p, _) = t.scene(&view, fence).expect("raster");
            let mut ppm = format!("P6\n{} {}\n255\n", p.width(), p.height()).into_bytes();
            for px in p.data().chunks_exact(4) {
                ppm.extend_from_slice(&px[..3]);
            }
            std::fs::write(format!("{dir}/fence_{fence}.ppm"), ppm).expect("write");
        }
    }

    #[test]
    fn graffiti_land_on_the_fence_apart() {
        let t = Title::new();
        assert!(t.pieces.len() >= 3, "graffiti pieces: {}", t.pieces.len());
        let area = (100.0, 420.0, 1250.0, 590.0);
        let mut layouts = std::collections::HashSet::new();
        for fence in 1..20 {
            let placed = scatter(&t.pieces, area, fence, |x, y, w, h| {
                hidden_by(&t.bins_mask, x, y, w, h)
            });
            assert!(!placed.is_empty());
            let boxes: Vec<_> = placed
                .iter()
                .map(|(id, (x, y))| {
                    let b = t.pieces.iter().find(|p| p.0 == *id).unwrap().1;
                    (*x, *y, x + b.width(), y + b.height())
                })
                .collect();
            for (i, a) in boxes.iter().enumerate() {
                let hid = hidden_by(&t.bins_mask, a.0, a.1, a.2 - a.0, a.3 - a.1);
                assert!(hid <= GRAFFITI_HIDDEN, "behind the bins: {hid}");
                assert!(a.0 >= area.0 && a.1 >= area.1 && a.2 <= area.2 && a.3 <= area.3);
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
        let t = Title::new();
        assert!(t.planks.len() > 30, "planks found: {}", t.planks.len());
        let n = t.planks.len();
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
