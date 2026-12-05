//! The title screen in the modern look: a painted alley at night with the
//! RustyCat logo, in place of the original screen and its credits.
//!
//! The scene is drawn from layers on one page: the bare backdrop (buildings,
//! pavement), the fence with its graffiti (`fence.rs`, new for each fence the
//! game builds), the bins, a few pieces of litter strewn on the pavement
//! (picked and placed anew for each fence too), and the RustyCat logo above,
//! with a drop shadow. The scene is sized so the planks' tops are where the title
//! cat walks.

use std::sync::Arc;

use log::warn;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use super::fence::Fence;
use crate::cga::cga_emu::{HEIGHT, WIDTH};

/// The backdrop, behind the fence.
const BACKDROP: &str = include_str!("../../assets/modern/title/backdrop.svg");
/// The logo, over the sky.
const LOGO: &str = include_str!("../../assets/modern/title/logo.svg");

/// The layers in front of the fence and its graffiti, back to front, on the
/// backdrop's page.
const LAYERS: [(&str, &str); 1] = [("bins", include_str!("../../assets/modern/title/bins.svg"))];

macro_rules! litter {
    ($($n:literal),* $(,)?) => {
        &[$(include_str!(concat!("../../assets/modern/litter/litter_", $n, ".svg"))),*]
    };
}

/// The litter, each piece (or small heap) its own drawing cut to its size
/// (`tools/split_sheet.py`), drawn `LITTER_SCALE` of it on the page.
pub(super) const LITTER: &[&str] = litter!(
    "02", "05", "06", "07", "09", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "21",
    "22", "23", "24", "25", "26", "27", "28", "29", "31", "32", "33", "35", "36", "37", "39", "42",
    "43", "44", "45", "46",
);

/// The pieces of `LITTER` the alley strews in place of the game's dirt. Not
/// the hollow ones (the pavement's colour shows through them, a magenta
/// disc on the later levels' pavement) nor the small heaps (shrunk to one
/// original piece's size, they turn to specks).
pub(super) const ALLEY_LITTER: &[usize] = &[
    // 02 06 07 09 10 15 16 17 18 23 24 27 28 31 33 35 37 39 44
    0, 2, 3, 4, 5, 10, 11, 12, 13, 17, 18, 21, 22, 24, 26, 27, 29, 30, 33,
];
const _: () = {
    let mut i = 0;
    while i < ALLEY_LITTER.len() {
        assert!(ALLEY_LITTER[i] < LITTER.len());
        i += 1;
    }
};

/// Where litter lies: its pieces' bottoms between these (page units), as
/// many pieces as these, at least and at most, this far apart at least.
const LITTER_GROUND: (f32, f32) = (645.0, 690.0);
const LITTER_COUNT: (usize, usize) = (5, 9);
const LITTER_SCALE: f32 = 0.35;
const LITTER_APART: f32 = 12.0;

/// The bins' coverage map, for keeping graffiti out from behind them, is
/// this fraction of the page's size.
const MASK_SCALE: f32 = 0.25;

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
    backdrop: super::Art,
    fence: Arc<Fence>,
    /// Where the bins are: their coverage at `MASK_SCALE` of the page, for
    /// keeping graffiti out from behind them.
    bins_mask: Pixmap,
    layers: Vec<super::Art>,
    litter: Vec<super::Art>,
    logo: super::Art,
    /// The scene rasterised for one view and fence: (scale key, fence, pixmap).
    raster: Option<(u32, u32, Pixmap)>,
}

impl Title {
    pub(super) fn new(fence: Arc<Fence>) -> Self {
        let options = usvg::Options::default();
        let parse = |name: &str, svg: &str| {
            super::Art::parse(svg, &options)
                .unwrap_or_else(|e| panic!("title layer {name} doesn't parse: {e}"))
        };
        let layers = LAYERS.iter().map(|(name, svg)| parse(name, svg)).collect();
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
            fence,
            layers,
            litter: LITTER.iter().map(|svg| parse("litter", svg)).collect(),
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
            let scale = self.fence.scale(view.scale);
            let w = (size.width() * scale).round() as u32;
            let h = (HEIGHT as f32 * view.scale).round() as u32;
            let page = Transform::from_scale(scale, scale);
            let at_size = |what: &str, art: super::cache::Key| {
                art.text(what)
                    .number(scale)
                    .whole(u64::from(w))
                    .whole(u64::from(h))
            };
            // What never changes is kept in the picture cache: the buildings
            // behind the fence, what stands in front of it, the litter
            // pieces and the logo. Only the fence (its planks dealt anew,
            // themselves kept) and the graffiti on it are laid each time.
            //
            // The buildings are drawn down to where the drawn planks' tops
            // were; a shorter plank dealt there would show nothing above it.
            // Under the backdrop goes a copy with its lowest strip of
            // buildings stretched down, seen only through those notches.
            let backdrop = &self.backdrop;
            let behind = super::cache::picture(at_size("title behind", backdrop.key()), || {
                let mut p = Pixmap::new(w.max(1), h.max(1))?;
                p.fill(resvg::tiny_skia::Color::BLACK);
                let (from, stretch) = BACKFILL;
                let stretched = page
                    .pre_translate(0.0, from)
                    .pre_scale(1.0, stretch)
                    .pre_translate(0.0, -from);
                resvg::render(backdrop, stretched, &mut p.as_mut());
                resvg::render(backdrop, page, &mut p.as_mut());
                Some(p)
            });
            let Some(mut pixmap) = behind else {
                warn!("title scene {w}x{h} too large");
                return None;
            };
            // The fence, its graffiti within the part the screen shows and
            // not behind the bins.
            let shown = WIDTH as f32 * view.scale / scale;
            let left = size.width() / 2.0 - shown / 2.0;
            let hidden = |x: f32, y: f32, w: f32, h: f32| hidden_by(&self.bins_mask, x, y, w, h);
            self.fence
                .draw(&mut pixmap, page, fence, (left, left + shown), hidden);
            let layers = &self.layers;
            let in_front = layers
                .iter()
                .fold(super::cache::Key::new(), |k, l| k.key(l.key()));
            let front = super::cache::picture(at_size("title in front", in_front), || {
                let mut p = Pixmap::new(w.max(1), h.max(1))?;
                for layer in layers {
                    resvg::render(layer, page, &mut p.as_mut());
                }
                Some(p)
            });
            let paint = resvg::tiny_skia::PixmapPaint::default();
            if let Some(front) = &front {
                pixmap.draw_pixmap(0, 0, front.as_ref(), &paint, Transform::identity(), None);
            }
            for (piece, (x, y), flip) in self.strew(fence, (left, left + shown)) {
                if let Some(p) = super::rasterise(&self.litter[piece], scale * LITTER_SCALE, flip) {
                    let (px, py) = ((x * scale).round() as i32, (y * scale).round() as i32);
                    pixmap.draw_pixmap(px, py, p.as_ref(), &paint, Transform::identity(), None);
                }
            }
            let logo = self.logo.size();
            let logo_scale = LOGO_HEIGHT * view.scale / logo.height();
            let logo_x = (w as f32 - logo.width() * logo_scale) / 2.0;
            if let Some(p) = super::rasterise(&self.logo, logo_scale, false) {
                pixmap.draw_pixmap(
                    logo_x.round() as i32,
                    (LOGO_TOP * view.scale).round() as i32,
                    p.as_ref(),
                    &paint,
                    Transform::identity(),
                    None,
                );
            }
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

impl Title {
    /// The litter for fence `fence`: which pieces, where each one's top left
    /// corner goes (page units) and whether it is mirrored, on the pavement
    /// within the columns `shown`, clear of the bins and of each other.
    fn strew(&self, fence: u32, shown: (f32, f32)) -> Vec<(usize, (f32, f32), bool)> {
        use super::fence::{deal, jitter};
        let salt = fence.wrapping_mul(0x27D4_EB2F) ^ 0x1177;
        let mut k = 0u32;
        let mut next = || {
            k += 1;
            jitter(salt, k)
        };
        let (least, most) = LITTER_COUNT;
        let count = (least + (next() * (most - least + 1) as f32) as usize).min(self.litter.len());
        let mut placed: Vec<(usize, (f32, f32), bool)> = Vec::new();
        let mut boxes: Vec<(f32, f32, f32, f32)> = Vec::new();
        for piece in deal(self.litter.len(), salt) {
            if placed.len() == count {
                break;
            }
            let size = self.litter[piece].size();
            let (w, h) = (size.width() * LITTER_SCALE, size.height() * LITTER_SCALE);
            for _ in 0..40 {
                let x =
                    shown.0 + LITTER_APART + next() * (shown.1 - shown.0 - w - 2.0 * LITTER_APART);
                let bottom = LITTER_GROUND.0 + next() * (LITTER_GROUND.1 - LITTER_GROUND.0);
                let y = bottom - h;
                let m = LITTER_APART;
                let clear = boxes
                    .iter()
                    .all(|b| x + w + m < b.0 || b.2 + m < x || y + h + m < b.1 || b.3 + m < y);
                if clear && hidden_by(&self.bins_mask, x, y, w, h) == 0.0 {
                    placed.push((piece, (x, y), next() < 0.5));
                    boxes.push((x, y, x + w, y + h));
                    break;
                }
            }
        }
        placed
    }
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
        let mut t = Title::new(Arc::new(Fence::new()));
        for (w, h) in [(960, 600), (1920, 1080), (3840, 2160)] {
            let start = std::time::Instant::now();
            t.scene(&View::fit(w, h), 1);
            eprintln!("title scene at {w}x{h}: {:?}", start.elapsed());
        }
    }

    #[test]
    fn the_scene_fills_the_world_height() {
        let mut t = Title::new(Arc::new(Fence::new()));
        let view = View::fit(320, 200);
        let page = t.backdrop.size();
        for layer in &t.layers {
            assert_eq!(layer.size(), page, "layers share one page");
        }
        assert_eq!(t.fence.page(), page, "the fence is on the page");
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
        let mut t = Title::new(Arc::new(Fence::new()));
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
}
