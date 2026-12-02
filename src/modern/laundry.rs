//! The laundry on the alley's clotheslines in the modern look.
//!
//! The game says what hangs where (`scene::Garment`): in each 16-pixel slot
//! of a line a shirt, a pair of pants or a sock or two, as the original
//! draws them, moving as the line moves. Each piece gets one of the
//! drawings of its kind, picked by the piece, so it keeps it all along the
//! line; hung from the line by its pegs, the size of the original's piece.

use resvg::tiny_skia::{LineCap, Paint, PathBuilder, Pixmap, PixmapMut, Stroke, Transform};
use resvg::usvg;

use super::View;
use crate::scene::{Garment, GarmentKind};

macro_rules! laundry {
    ($([$($name:literal),* $(,)?]),* $(,)?) => {
        &[$(&[$(include_str!(concat!("../../assets/modern/laundry/", $name, ".svg"))),*]),*]
    };
}

/// The garments: the shirt slot's (anything that fills it), then the pants'
/// (all hanging long, and the scarf) and the socks' (half a slot wide). A
/// piece gets a garment, then one of its colourways, so a garment drawn in
/// many colours doesn't hang more often than one drawn in one.
const GARMENTS: &[&[&str]] = laundry![
    ["tshirt_cyan"],
    ["dress_coral"],
    ["towel_striped"],
    ["bedsheet_billowing"],
    [
        "sweater_mustard_teal",
        "sweater_crimson_cream",
        "sweater_forest_ochre",
        "sweater_indigo_coral",
    ],
    [
        "tanktop_coral_cream",
        "tanktop_sky_navy",
        "tanktop_lemon_plum",
        "tanktop_mint_terracotta",
    ],
    [
        "onesie_mint_cream",
        "onesie_peach_coral",
        "onesie_babyblue_sky",
        "onesie_butter_amber",
    ],
    [
        "apron_skyblue_denim",
        "apron_terracotta_cream",
        "apron_sage_ochre",
        "apron_charcoal_amber",
    ],
    [
        "quilt_retro_warm",
        "quilt_ocean_breeze",
        "quilt_berry_meadow",
        "quilt_autumn_harvest",
    ],
    [
        "underwear_lavender_yellow",
        "underwear_cyan_coral",
        "underwear_mint_peach",
        "underwear_rose_sky",
    ],
    ["jeans_blue"],
    [
        "overalls_indigo_denim",
        "overalls_olive_canvas",
        "overalls_rust_corduroy",
        "overalls_slate_workwear",
    ],
    [
        "pajamas_navy_gold",
        "pajamas_burgundy_peach",
        "pajamas_teal_mint",
        "pajamas_plum_lavender",
    ],
    [
        "shorts_olive_cargo",
        "shorts_khaki_sand",
        "shorts_navy_twill",
        "shorts_brick_cotton",
    ],
    [
        "skirt_plum_mauve",
        "skirt_teal_navy",
        "skirt_ochre_russet",
        "skirt_burgundy_rose",
    ],
    [
        "scarf_crimson_gold",
        "scarf_emerald_cream",
        "scarf_cobalt_orange",
        "scarf_plum_mint",
    ],
    ["socks_pair"],
    [
        "kneesocks_emerald_orange",
        "kneesocks_navy_crimson",
        "kneesocks_plum_mustard",
        "kneesocks_cobalt_lime",
    ],
];
const SHIRTS: std::ops::Range<usize> = 0..10;
const PANTS: std::ops::Range<usize> = 10..16;
const SOCKS: std::ops::Range<usize> = 16..18;
const _: () = assert!(SOCKS.end == GARMENTS.len());

/// The lines' rows (the line itself), in pixels: the slots hang from them.
pub(super) const LINES: [usize; 3] = [9, 41, 73];

/// Each kind: the original's piece's width and the rows it hangs under the
/// line (pixels; its pegs' tops also show in the row above the line), and the
/// box its drawing is fitted in (world units).
pub(super) fn size(kind: GarmentKind) -> (usize, usize) {
    match kind {
        GarmentKind::Shirt => (16, 14),
        GarmentKind::Pants => (16, 6),
        GarmentKind::Sock => (8, 6),
    }
}
fn fit(kind: GarmentKind) -> (f32, f32) {
    match kind {
        GarmentKind::Shirt => (16.0, 16.0),
        // The jeans hang long, as the shirt slot's pieces do.
        GarmentKind::Pants => (16.0, 16.0),
        GarmentKind::Sock => (8.0, 9.0),
    }
}

/// The most rows any of the original's pieces hangs under its line.
pub(super) const DEEPEST: usize = 14;

/// The rope (world units): its outline's and its core's thickness, and
/// colours, as the laundry sheet draws it.
const ROPE: (f32, f32) = (1.1, 0.45);
const ROPE_OUTLINE: [u8; 3] = [0x16, 0x13, 0x1a];
const ROPE_CORE: [u8; 3] = [0xc9, 0xbf, 0xa9];

/// Draw the three clotheslines across the world into `out` (opaque RGBA,
/// the view's canvas, or its top rows), where the original's are.
pub(super) fn draw_lines(out: &mut [u8], view: &View) {
    let rows = (out.len() / 4) as u32 / view.width.max(1);
    let Some(mut canvas) = PixmapMut::from_bytes(out, view.width, rows) else {
        return;
    };
    let t = Transform::from_row(view.scale, 0.0, 0.0, view.scale, view.left, view.top);
    for &row in &LINES {
        let y = row as f32 + 0.5;
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, y);
        pb.line_to(crate::cga::cga_emu::WIDTH as f32, y);
        let Some(path) = pb.finish() else {
            continue;
        };
        for (width, [r, g, b]) in [(ROPE.0, ROPE_OUTLINE), (ROPE.1, ROPE_CORE)] {
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, 255);
            paint.anti_alias = true;
            let stroke = Stroke {
                width,
                line_cap: LineCap::Butt,
                ..Stroke::default()
            };
            canvas.stroke_path(&path, &paint, &stroke, t, None);
        }
    }
}

/// The drawings' tops (their pegs) are this far above the line (world
/// units), so the line runs through the pegs.
const PEGS_ABOVE: f32 = 1.2;

pub(super) struct Laundry {
    /// Every garment's drawings, one after the other.
    art: Vec<usvg::Tree>,
    /// Where each garment's drawings start in `art`.
    first: Vec<usize>,
    /// Each drawing rasterised for each kind it is used for, at one view's
    /// scale (its key).
    raster: Option<(u32, Vec<[Option<Pixmap>; 3]>)>,
}

fn kind_index(kind: GarmentKind) -> usize {
    match kind {
        GarmentKind::Shirt => 0,
        GarmentKind::Pants => 1,
        GarmentKind::Sock => 2,
    }
}

/// The drawing for a piece, picked by the piece: one of its kind's
/// garments, and one of that garment's colourways.
fn art_for(g: &Garment) -> (usize, usize) {
    let garments = match g.kind {
        GarmentKind::Shirt => SHIRTS,
        GarmentKind::Pants => PANTS,
        GarmentKind::Sock => SOCKS,
    };
    let pick = (g.seed.wrapping_mul(0x9E37_79B9) >> 16) as usize;
    let garment = garments.start + pick % garments.len();
    (garment, pick / garments.len() % GARMENTS[garment].len())
}

impl Laundry {
    pub(super) fn new() -> Self {
        let first = GARMENTS
            .iter()
            .scan(0, |next, g| {
                let at = *next;
                *next += g.len();
                Some(at)
            })
            .collect();
        let art = GARMENTS
            .iter()
            .flat_map(|g| g.iter())
            .map(|svg| {
                usvg::Tree::from_str(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("laundry doesn't parse: {e}"))
            })
            .collect();
        Self {
            art,
            first,
            raster: None,
        }
    }

    /// The drawing `art` for a piece of `kind` at `view`'s scale.
    fn pixmap(&mut self, art: usize, kind: GarmentKind, view: &View) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            self.raster = Some((
                key,
                (0..self.art.len()).map(|_| Default::default()).collect(),
            ));
        }
        let (_, all) = self.raster.as_mut()?;
        let slot = &mut all[art][kind_index(kind)];
        if slot.is_none() {
            let size = self.art[art].size();
            let (w, h) = fit(kind);
            let scale = (w / size.width()).min(h / size.height()) * view.scale;
            *slot = super::rasterise(&self.art[art], scale, false);
        }
        slot.as_ref()
    }

    /// Draw what hangs on the lines into `out`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, laundry: &[Vec<Garment>]) {
        for (line, garments) in laundry.iter().enumerate() {
            let row = LINES[line] as f32;
            for g in garments {
                let (garment, colourway) = art_for(g);
                let art = self.first[garment] + colourway;
                let slot = size(g.kind).0 as f32;
                let Some(p) = self.pixmap(art, g.kind, view) else {
                    continue;
                };
                let middle = view.x(g.x as f32 + slot / 2.0);
                let x = (middle - p.width() as f32 / 2.0).round() as i32;
                let y = view.y(row - PEGS_ABOVE).round() as i32;
                super::blend(out, view.width, p, x, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_parses_once() {
        let laundry = Laundry::new();
        let all: Vec<&str> = GARMENTS.iter().flat_map(|g| g.iter().copied()).collect();
        assert_eq!(laundry.art.len(), all.len());
        for (i, a) in all.iter().enumerate() {
            assert!(!all[..i].contains(a), "drawing {i} is in twice");
        }
    }

    #[test]
    fn picks_every_garment_and_colourway() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..5000 {
            for kind in [GarmentKind::Shirt, GarmentKind::Pants, GarmentKind::Sock] {
                seen.insert(art_for(&Garment { x: 0, kind, seed }));
            }
        }
        let all: usize = GARMENTS.iter().map(|g| g.len()).sum();
        assert_eq!(seen.len(), all);
    }
}
