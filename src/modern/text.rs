//! The game's text in the modern look: what it writes in its 8 by 8 text
//! grid (the configuration questions, the pause) set in Lacquer, and a won
//! bonus in Luckiest Guy, yellow with a magenta edge (`assets/modern/fonts`;
//! their licences are in `licenses/`).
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

const PLAIN: &[u8] = include_bytes!("../../assets/modern/fonts/Lacquer-Regular.ttf");
const FESTIVE: &[u8] = include_bytes!("../../assets/modern/fonts/LuckiestGuy-Regular.ttf");
const LABEL: &[u8] = include_bytes!("../../assets/modern/fonts/ComicNeue-Bold.ttf");

/// The fonts: the game's text grid's, the won bonus's and the headings', and
/// the menu's labels'.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Typeface {
    Plain,
    Festive,
    Label,
}

impl From<bool> for Typeface {
    fn from(festive: bool) -> Self {
        if festive {
            Typeface::Festive
        } else {
            Typeface::Plain
        }
    }
}

/// A won bonus: its letters, and the edge round them.
const GOLD: [u8; 3] = [255, 222, 70];
const EDGE: [u8; 3] = [150, 30, 120];
/// A notice's plain lines.
const PALE: [u8; 3] = [220, 224, 232];
/// The edge's width against the capitals' height.
const EDGE_PER_CAP: f32 = 0.045;

/// A text cell's size, in world units (the game's 8 by 8 glyphs).
const CELL: f32 = 8.0;
/// The lettering's size against a cell's height.
const EM_PER_CELL: f32 = 1.15;
/// The page's lines are spread this much farther apart than the grid's
/// rows, evenly (less when the last line wouldn't fit).
const LINE_SPACING: f32 = 1.4;

/// A notice page (world units): the height of a line, and the room kept free
/// at each side.
const NOTICE_LINE: f32 = 14.0;
const NOTICE_MARGIN: f32 = 8.0;

/// A font, and what its glyphs are kept under.
struct Face {
    font: Option<fontdue::Font>,
    key: cache::Key,
}

impl Face {
    fn new(bytes: &[u8]) -> Self {
        Self {
            font: fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
                .map_err(|e| log::warn!("a lettering font won't load: {e}"))
                .ok(),
            key: cache::Key::new().bytes(bytes),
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

/// A glyph to draw: its letter, its size in pixels to the em (bits), the
/// width of its edge alone (pixels, 0 for the letter itself) and its font.
type Wanted = (char, u32, u32, Typeface);

pub(super) struct Lettering {
    plain: Face,
    festive: Face,
    label: Face,
    /// Each glyph drawn: its coverage as white, and where it sits from the
    /// pen.
    glyphs: HashMap<Wanted, Option<(Pixmap, fontdue::Metrics)>>,
}

impl Lettering {
    pub(super) fn new() -> Self {
        Self {
            plain: Face::new(PLAIN),
            festive: Face::new(FESTIVE),
            label: Face::new(LABEL),
            glyphs: HashMap::new(),
        }
    }

    fn face(&self, typeface: Typeface) -> &Face {
        match typeface {
            Typeface::Plain => &self.plain,
            Typeface::Festive => &self.festive,
            Typeface::Label => &self.label,
        }
    }

    /// `wanted` as a white picture of its coverage (kept), and its metrics.
    /// An edge's picture is that many pixels wider all round.
    fn glyph(&mut self, wanted: Wanted) -> Option<&(Pixmap, fontdue::Metrics)> {
        let (ch, bits, edge, typeface) = wanted;
        let face = match typeface {
            Typeface::Plain => &self.plain,
            Typeface::Festive => &self.festive,
            Typeface::Label => &self.label,
        };
        let font = face.font.as_ref()?;
        let px = f32::from_bits(bits);
        self.glyphs
            .entry(wanted)
            .or_insert_with(|| {
                let metrics = font.metrics(ch, px);
                if metrics.width == 0 || metrics.height == 0 {
                    return None;
                }
                let cached = face
                    .key
                    .text("glyph")
                    .whole(u64::from(ch))
                    .number(px)
                    .whole(u64::from(edge));
                let picture = cache::picture(cached, || {
                    let (m, coverage) = font.rasterize(ch, px);
                    let (coverage, w, h) = widened(&coverage, m.width, m.height, edge as usize);
                    let pixels = coverage.iter().flat_map(|&c| [c, c, c, c]).collect();
                    Pixmap::from_vec(pixels, IntSize::from_wh(w as u32, h as u32)?)
                })?;
                Some((picture, metrics))
            })
            .as_ref()
    }

    /// Set `line` from `pen` on `baseline` (pixels), in `colour`; its edge
    /// alone, `edge` pixels wide, when that is not 0.
    fn line(
        &mut self,
        out: &mut [u8],
        width: u32,
        line: &str,
        (mut pen, baseline): (f32, f32),
        (px, edge, typeface): (f32, u32, Typeface),
        colour: [u8; 3],
    ) {
        for ch in line.chars() {
            let advance = self.face(typeface).advance(ch.encode_utf8(&mut [0; 4]), px);
            if let Some((picture, m)) = self.glyph((ch, px.to_bits(), edge, typeface)) {
                let x = (pen + m.xmin as f32).round() as i32 - edge as i32;
                let y = (baseline - (m.height as i32 + m.ymin) as f32).round() as i32 - edge as i32;
                tint(out, width, picture, (x, y), colour);
            }
            pen += advance;
        }
    }

    /// [`Self::line`] as a won bonus is lettered: the edge first, so no
    /// letter's edge covers its neighbour.
    fn celebrate(
        &mut self,
        out: &mut [u8],
        width: u32,
        line: &str,
        at: (f32, f32),
        (px, cap): (f32, f32),
    ) {
        let edge = (cap * EDGE_PER_CAP).round().max(1.0) as u32;
        self.line(out, width, line, at, (px, edge, Typeface::Festive), EDGE);
        self.line(out, width, line, at, (px, 0, Typeface::Festive), GOLD);
    }

    /// `text` in `typeface`, as wide as it is for an em of 1.
    pub(super) fn em_width(&self, typeface: Typeface, text: &str) -> f32 {
        self.face(typeface).advance(text, 1000.0) / 1000.0
    }

    /// The height of `typeface`'s capitals, for an em of 1.
    pub(super) fn em_cap(&self, typeface: Typeface) -> f32 {
        self.face(typeface)
            .font
            .as_ref()
            .map_or(0.7, |f| f.metrics('H', 1000.0).height as f32 / 1000.0)
    }

    /// Set `text` from `pen` on `baseline` (canvas pixels), `px` to the em, in
    /// `colour`; its edge alone, `edge` pixels wide, when that is not 0.
    pub(super) fn set(
        &mut self,
        out: &mut [u8],
        width: u32,
        text: &str,
        at: (f32, f32),
        (px, edge, typeface): (f32, u32, Typeface),
        colour: [u8; 3],
    ) {
        self.line(out, width, text, at, (px, edge, typeface), colour);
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
            let first = run[0];
            let line: String = run.iter().map(|c| char::from(c.ch)).collect();
            let face = self.face(first.festive.into());
            let room = run.len() as f32 * CELL * view.scale;
            let mut px = CELL * EM_PER_CELL * view.scale;
            let width: f32 = face.advance(&line, px);
            if width > room {
                px *= room / width;
            }
            // To half a pixel, so a size's glyphs are drawn once.
            let px = (px * 2.0).round() / 2.0;
            let Some(font) = &face.font else {
                continue;
            };
            // Centred in the line's height on the capitals, and on the
            // screen.
            let cap = font.metrics('H', px).height as f32;
            let top = line_top(first.row);
            let baseline = (view.y(top + CELL / 2.0) + cap / 2.0).max(view.y(0.0) + cap + 1.0);
            let at = (view.x(first.col as f32 * CELL), baseline);
            if first.festive {
                self.celebrate(out, view.width, &line, at, (px, cap));
            } else {
                let colour = cga_rgb(palette, background, first.fg);
                self.line(out, view.width, &line, at, (px, 0, Typeface::Plain), colour);
            }
        }
    }

    /// Set `lines` as a page centred on the canvas: the first as a heading,
    /// each as big as the text grid's but no wider than the screen.
    pub(super) fn page(&mut self, out: &mut [u8], view: &View, lines: &[String]) {
        let room = (WIDTH as f32 - 2.0 * NOTICE_MARGIN) * view.scale;
        let mut top = (HEIGHT as f32 - lines.len() as f32 * NOTICE_LINE) / 2.0;
        for (n, line) in lines.iter().enumerate() {
            let heading = n == 0;
            let face = self.face(heading.into());
            let mut px = CELL * EM_PER_CELL * view.scale;
            let width = face.advance(line, px);
            if width > room {
                px *= room / width;
            }
            let Some(font) = &face.font else {
                return;
            };
            let cap = font.metrics('H', px).height as f32;
            let pen = view.x(WIDTH as f32 / 2.0) - face.advance(line, px) / 2.0;
            let at = (pen, view.y(top + NOTICE_LINE / 2.0) + cap / 2.0);
            if heading {
                self.celebrate(out, view.width, line, at, (px, cap));
            } else {
                self.line(out, view.width, line, at, (px, 0, Typeface::Plain), PALE);
            }
            top += NOTICE_LINE;
        }
    }

    /// Set a won bonus big: its capitals `tall` world units high from `top`,
    /// centred across the screen.
    pub(super) fn banner(
        &mut self,
        out: &mut [u8],
        view: &View,
        line: &str,
        (top, tall): (f32, f32),
    ) {
        let Some(font) = &self.festive.font else {
            return;
        };
        // The em that makes the capitals that high, to half a pixel.
        let per_em = font.metrics('H', 100.0).height as f32 / 100.0;
        let px = (tall * view.scale / per_em * 2.0).round() / 2.0;
        let pen = view.x(WIDTH as f32 / 2.0) - self.festive.advance(line, px) / 2.0;
        let at = (pen, view.y(top + tall));
        self.celebrate(out, view.width, line, at, (px, tall * view.scale));
    }
}

/// `coverage` (`w` by `h`) widened by `by` pixels all round: each pixel the
/// most covered one within that distance. Returns it and its size.
fn widened(coverage: &[u8], w: usize, h: usize, by: usize) -> (Vec<u8>, usize, usize) {
    if by == 0 {
        return (coverage.to_vec(), w, h);
    }
    let (wide, high) = (w + 2 * by, h + 2 * by);
    let mut out = vec![0u8; wide * high];
    let r = by as isize;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy > r * r + r {
                continue;
            }
            for y in 0..h {
                let row = (y as isize + r + dy) as usize * wide + (r + dx) as usize;
                for (o, &c) in out[row..row + w].iter_mut().zip(&coverage[y * w..]) {
                    *o = (*o).max(c);
                }
            }
        }
    }
    (out, wide, high)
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
                    .is_some_and(|p| p.row == c.row && p.col + 1 == c.col && p.fg == c.fg)
                    && run.last().is_some_and(|p| p.festive == c.festive) =>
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
            festive: false,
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
    fn the_fonts_draw_their_glyphs() {
        let mut l = Lettering::new();
        for festive in [false, true] {
            let wanted = ('A', 32f32.to_bits(), 0, festive.into());
            let (p, m) = l.glyph(wanted).expect("a glyph");
            assert!(p.width() > 0 && m.advance_width > 0.0);
            assert!(p.data().chunks_exact(4).any(|px| px[3] > 200));
        }
    }

    #[test]
    fn an_edge_is_wider_all_round() {
        let (out, w, h) = widened(&[255], 1, 1, 2);
        assert_eq!((w, h), (5, 5));
        assert_eq!(out[2], 255);
        assert_eq!(out[0], 0);
    }
}
