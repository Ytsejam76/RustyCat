//! The score's digits on the alley's fence in the modern look.
//!
//! The original prints the high score, the score and the lives with an 8 by
//! 8 font. The modern look reads which digit each of those cells shows (the
//! font's glyph it matches best) and draws the weathered tag digit in its
//! place. Only the pixels that are still the glyph's are hidden, so what
//! passes in front of the score stays. "HI!", "CAT" and the dashes are
//! drawn in the same hand, in place of the original's, whenever the score
//! is there.

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::View;
use super::alley::pixel;
use crate::cga::cga_emu::WIDTH;

macro_rules! digits {
    ($($d:literal),*) => {
        [$(include_str!(concat!("../../assets/modern/score/digit_", $d, ".svg"))),*]
    };
}
const ART: [&str; 10] = digits!("0", "1", "2", "3", "4", "5", "6", "7", "8", "9");

/// The labels and the dash: each drawing, and the middle of the place it
/// takes on the screen (world units).
const LABELS: [(&str, (f32, f32)); 4] = [
    (
        include_str!("../../assets/modern/score/label_hi.svg"),
        (28.0, 120.0),
    ),
    (
        include_str!("../../assets/modern/score/label_cat.svg"),
        (284.0, 116.0),
    ),
    (
        include_str!("../../assets/modern/score/label_dash.svg"),
        (68.0, 124.0),
    ),
    (
        include_str!("../../assets/modern/score/label_dash.svg"),
        (268.0, 132.0),
    ),
];
/// The original's labels and dashes (x, y, width, height), hidden where
/// the modern ones are drawn.
const LABEL_CELLS: [(usize, usize, usize, usize); 4] = [
    (16, 112, 24, 16),
    (272, 112, 24, 8),
    (64, 120, 8, 8),
    (264, 128, 8, 8),
];
/// The digit art's page height (units): the labels are drawn to the same
/// scale.
const PAGE: f32 = 120.0;

/// The font's glyphs (DS:2720): a word per row, 8 rows each.
const FONT: usize = 0x2720;
/// A digit's cell, in world units.
const CELL: usize = 8;
/// The cells' top left corners: the high score (DS:12CA) and the score
/// (DS:143C), three digits, a gap, four more; the lives (DS:1260).
const CELLS: [(usize, usize); 15] = [
    (40, 120),
    (48, 120),
    (56, 120),
    (72, 120),
    (80, 120),
    (88, 120),
    (96, 120),
    (240, 128),
    (248, 128),
    (256, 128),
    (272, 128),
    (280, 128),
    (288, 128),
    (296, 128),
    (256, 116),
];
/// A cell is a digit when this many of its 64 pixels are the glyph's.
const MATCHING: usize = 48;
/// The drawn digit's page height (world units): the figure, filling most
/// of its 96 by 120 page, a little under the cell.
const HEIGHT: f32 = 8.5;
/// How much of the paint shows (out of 255): weathered into the boards.
const PAINT: u8 = 175;

pub(super) struct Score {
    art: Vec<super::Art>,
    labels: Vec<super::Art>,
    /// Each digit's glyph, pixel by pixel (colour indices), if the game's
    /// data is there to read it from.
    glyphs: Option<Vec<[u8; CELL * CELL]>>,
    /// The digits, then the labels, rasterised for one view (its scale key).
    raster: Option<(u32, Vec<Pixmap>)>,
    /// The digits found on the screen: their cell and value.
    found: Vec<(usize, usize, usize)>,
}

impl Score {
    pub(super) fn new() -> Self {
        let art = ART
            .iter()
            .map(|svg| {
                super::Art::parse(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("score digit doesn't parse: {e}"))
            })
            .collect();
        let labels = LABELS
            .iter()
            .map(|(svg, _)| {
                super::Art::parse(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("score label doesn't parse: {e}"))
            })
            .collect();
        let glyphs = crate::game_data::is_loaded().then(|| {
            (0..10)
                .map(|d| {
                    let words = crate::game_data::ds().words(FONT + d * 0x10, CELL);
                    let mut px = [0u8; CELL * CELL];
                    for (y, word) in words.iter().enumerate() {
                        for (b, byte) in word.to_le_bytes().into_iter().enumerate() {
                            for p in 0..4 {
                                px[y * CELL + b * 4 + p] = (byte >> (6 - 2 * p)) & 0b11;
                            }
                        }
                    }
                    px
                })
                .collect()
        });
        Self {
            art,
            labels,
            glyphs,
            raster: None,
            found: Vec::new(),
        }
    }

    /// Find the digits on the screen `vram`; mark their glyphs' pixels in
    /// `mask` (the backdrop shows there).
    pub(super) fn find(&mut self, vram: &[u8], mask: &mut [bool]) {
        self.found.clear();
        let Some(glyphs) = &self.glyphs else {
            return;
        };
        for &(x0, y0) in &CELLS {
            let cell = |x, y| pixel(vram, x0 + x, y0 + y);
            let best = glyphs
                .iter()
                .enumerate()
                .map(|(d, g)| {
                    let same = (0..CELL * CELL)
                        .filter(|&i| cell(i % CELL, i / CELL) == g[i])
                        .count();
                    (same, d)
                })
                .max();
            let Some((_, d)) = best.filter(|&(same, _)| same >= MATCHING) else {
                continue;
            };
            for (i, &g) in glyphs[d].iter().enumerate() {
                let (x, y) = (i % CELL, i / CELL);
                if cell(x, y) == g {
                    mask[(y0 + y) * WIDTH + x0 + x] = true;
                }
            }
            self.found.push((x0, y0, d));
        }
        if !self.found.is_empty() {
            for (x0, y0, w, h) in LABEL_CELLS {
                for y in y0..y0 + h {
                    mask[y * WIDTH + x0..y * WIDTH + x0 + w].fill(true);
                }
            }
        }
    }

    /// Draw the digits found into `out`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View) {
        if self.found.is_empty() {
            return;
        }
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            let all = self
                .art
                .iter()
                .chain(&self.labels)
                .map(|t| super::rasterise(t, HEIGHT / PAGE * view.scale, false))
                .collect::<Option<Vec<_>>>();
            let Some(all) = all else {
                return;
            };
            self.raster = Some((key, all));
        }
        let Some((_, raster)) = &self.raster else {
            return;
        };
        let half = CELL as f32 / 2.0;
        let digits = self
            .found
            .iter()
            .map(|&(x0, y0, d)| (d, (x0 as f32 + half, y0 as f32 + half)));
        let labels = LABELS.iter().enumerate().map(|(i, &(_, at))| (10 + i, at));
        for (i, (x, y)) in digits.chain(labels) {
            let p = &raster[i];
            let middle = (view.x(x), view.y(y));
            super::blend_soaked(
                out,
                view.width,
                p,
                (middle.0 - p.width() as f32 / 2.0).round() as i32,
                (middle.1 - p.height() as f32 / 2.0).round() as i32,
                PAINT,
            );
        }
    }
}
