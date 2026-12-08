//! The game's text in the modern look: what it writes in its 8 by 8 text
//! grid (the configuration questions, the pause, the bonus) set in Lacquer
//! (`assets/modern/fonts`, SIL Open Font License, see `licenses/`).
//!
//! The game notes each character it writes; the modern look takes the
//! original's off and sets each run of characters (a row's neighbours in
//! one colour) where the run starts, in its colour, no wider than its
//! cells. Each glyph is drawn once a size and kept in the picture cache.

use std::collections::HashMap;

use resvg::tiny_skia::{IntSize, Pixmap};

use super::View;
use super::cache;
use crate::cga::cga_emu::{HEIGHT, WIDTH, cga_rgb};
use crate::scene::TextCell;

const FONT: &[u8] = include_bytes!("../../assets/modern/fonts/Lacquer-Regular.ttf");

/// A text cell's size, in world units (the game's 8 by 8 glyphs).
const CELL: f32 = 8.0;
/// The lettering's size against a cell's height.
const EM_PER_CELL: f32 = 1.15;
/// The page's lines are spread this much farther apart than the grid's
/// rows, evenly (less when the last line wouldn't fit).
const LINE_SPACING: f32 = 1.4;

pub(super) struct Lettering {
    font: Option<fontdue::Font>,
    key: cache::Key,
    /// Each glyph drawn at a size (character, size's bits): its coverage
    /// as white, and where it sits from the pen.
    glyphs: HashMap<(char, u32), Option<(Pixmap, fontdue::Metrics)>>,
}

impl Lettering {
    pub(super) fn new() -> Self {
        let font = fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default())
            .map_err(|e| log::warn!("the lettering's font won't load: {e}"))
            .ok();
        Self {
            font,
            key: cache::Key::new().bytes(FONT),
            glyphs: HashMap::new(),
        }
    }

    /// `ch` at `px` pixels to the em, as a white picture of its coverage
    /// (kept), and its metrics.
    fn glyph(&mut self, ch: char, px: f32) -> Option<&(Pixmap, fontdue::Metrics)> {
        let font = self.font.as_ref()?;
        let key = self.key;
        self.glyphs
            .entry((ch, px.to_bits()))
            .or_insert_with(|| {
                let metrics = font.metrics(ch, px);
                if metrics.width == 0 || metrics.height == 0 {
                    return None;
                }
                let cached = key.text("glyph").whole(u64::from(ch)).number(px);
                let picture = cache::picture(cached, || {
                    let (m, coverage) = font.rasterize(ch, px);
                    let pixels = coverage.iter().flat_map(|&c| [c, c, c, c]).collect();
                    Pixmap::from_vec(pixels, IntSize::from_wh(m.width as u32, m.height as u32)?)
                })?;
                Some((picture, metrics))
            })
            .as_ref()
    }

    /// Set `text` (the game's written characters) into `out`, the canvas of
    /// `view`, in the colours of CGA palette `palette` on `background`.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        text: &[TextCell],
        (palette, background): (u8, u8),
    ) {
        if self.font.is_none() {
            return;
        }
        // Where each row's line goes: the page spread evenly (blocks keep
        // their order and gaps), as far as its last line still fits.
        let last = text.iter().map(|c| c.row).max().unwrap_or(0) as f32;
        let fits = if last > 0.0 {
            (HEIGHT as f32 - CELL) / (last * CELL)
        } else {
            LINE_SPACING
        };
        let spacing = LINE_SPACING.min(fits).max(1.0);
        let line_top = |row: u32| row as f32 * CELL * spacing;
        for run in runs(text) {
            let colour = cga_rgb(palette, background, run[0].fg);
            let line: String = run.iter().map(|c| char::from(c.ch)).collect();
            let room = run.len() as f32 * CELL * view.scale;
            let mut px = CELL * EM_PER_CELL * view.scale;
            let width: f32 = self.advance(&line, px);
            if width > room {
                px *= room / width;
            }
            // To half a pixel, so a size's glyphs are drawn once.
            let px = (px * 2.0).round() / 2.0;
            let Some(font) = &self.font else {
                return;
            };
            // Centred in the line's height on the capitals, and on the
            // screen.
            let cap = font.metrics('H', px).height as f32;
            let first = run[0];
            let top = line_top(first.row);
            let baseline = (view.y(top + CELL / 2.0) + cap / 2.0).max(view.y(0.0) + cap + 1.0);
            let mut pen = view.x(first.col as f32 * CELL);
            for ch in line.chars() {
                let Some((picture, m)) = self.glyph(ch, px) else {
                    if let Some(font) = &self.font {
                        pen += font.metrics(ch, px).advance_width;
                    }
                    continue;
                };
                let x = (pen + m.xmin as f32).round() as i32;
                let y = (baseline - (m.height as i32 + m.ymin) as f32).round() as i32;
                tint(out, view.width, picture, (x, y), colour);
                pen += m.advance_width;
            }
        }
    }

    /// Set `line` big: its capitals `tall` world units high from `top`,
    /// centred across the screen, in `colour`.
    pub(super) fn banner(
        &mut self,
        out: &mut [u8],
        view: &View,
        line: &str,
        (top, tall): (f32, f32),
        colour: [u8; 3],
    ) {
        let Some(font) = &self.font else {
            return;
        };
        // The em that makes the capitals that high, to half a pixel.
        let per_em = font.metrics('H', 100.0).height as f32 / 100.0;
        let px = (tall * view.scale / per_em * 2.0).round() / 2.0;
        let baseline = view.y(top + tall);
        let mut pen = view.x(WIDTH as f32 / 2.0) - self.advance(line, px) / 2.0;
        for ch in line.chars() {
            let advance = self.advance(ch.encode_utf8(&mut [0; 4]), px);
            if let Some((picture, m)) = self.glyph(ch, px) {
                let x = (pen + m.xmin as f32).round() as i32;
                let y = (baseline - (m.height as i32 + m.ymin) as f32).round() as i32;
                tint(out, view.width, picture, (x, y), colour);
            }
            pen += advance;
        }
    }

    fn advance(&self, line: &str, px: f32) -> f32 {
        let Some(font) = &self.font else {
            return 0.0;
        };
        line.chars()
            .map(|c| font.metrics(c, px).advance_width)
            .sum()
    }
}

/// The written characters in runs: a row's neighbours in one colour, in
/// order.
fn runs(text: &[TextCell]) -> Vec<Vec<TextCell>> {
    let mut cells = text.to_vec();
    cells.sort_by_key(|c| (c.row, c.col));
    let mut out: Vec<Vec<TextCell>> = Vec::new();
    for c in cells {
        match out.last_mut() {
            Some(run)
                if run
                    .last()
                    .is_some_and(|p| p.row == c.row && p.col + 1 == c.col && p.fg == c.fg) =>
            {
                run.push(c)
            }
            _ => out.push(vec![c]),
        }
    }
    // A run of blanks sets nothing.
    out.retain(|run| run.iter().any(|c| !c.ch.is_ascii_whitespace() && c.ch != 0));
    out
}

/// Lay `coverage` (white, premultiplied) at (`x`, `y`) on `dst` (`dst_w`
/// wide) in `colour`.
fn tint(dst: &mut [u8], dst_w: u32, coverage: &Pixmap, (x, y): (i32, i32), colour: [u8; 3]) {
    let (dw, sw) = (i64::from(dst_w), i64::from(coverage.width()));
    let dh = (dst.len() / 4) as i64 / dw.max(1);
    let (x, y) = (i64::from(x), i64::from(y));
    let data = coverage.data();
    for sy in (-y).max(0)..i64::from(coverage.height()).min(dh - y) {
        for sx in (-x).max(0)..sw.min(dw - x) {
            let a = u32::from(data[((sy * sw + sx) * 4 + 3) as usize]);
            if a == 0 {
                continue;
            }
            let d = (((y + sy) * dw + x + sx) * 4) as usize;
            for c in 0..3 {
                let under = u32::from(dst[d + c]);
                dst[d + c] = ((u32::from(colour[c]) * a + under * (255 - a)) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(col: u32, row: u32, ch: u8, fg: u8) -> TextCell {
        TextCell {
            col,
            row,
            ch,
            fg,
            bg: 0,
        }
    }

    #[test]
    fn runs_are_a_rows_neighbours_in_one_colour() {
        let text = [
            cell(1, 0, b'H', 3),
            cell(0, 0, b'O', 3),
            cell(2, 0, b' ', 3),
            cell(3, 0, b'X', 2),
            cell(5, 0, b'Y', 2),
            cell(0, 1, b' ', 3),
        ];
        let runs = runs(&text);
        let lines: Vec<String> = runs
            .iter()
            .map(|r| r.iter().map(|c| char::from(c.ch)).collect())
            .collect();
        assert_eq!(lines, ["OH ", "X", "Y"]);
    }

    #[test]
    fn the_font_draws_its_glyphs() {
        let mut l = Lettering::new();
        assert!(l.font.is_some());
        let (p, m) = l.glyph('A', 32.0).expect("a glyph");
        assert!(p.width() > 0 && m.advance_width > 0.0);
        assert!(p.data().chunks_exact(4).any(|px| px[3] > 200));
    }
}
