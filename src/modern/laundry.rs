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
    ($($name:literal),* $(,)?) => {
        &[$(include_str!(concat!("../../assets/modern/laundry/", $name, ".svg"))),*]
    };
}

/// The drawings: the shirt slot's (anything that fills it), then the pants'
/// (all hanging long, and the scarf) and the socks' (half a slot wide).
const ART: &[&str] = laundry!(
    "tshirt_cyan",
    "dress_coral",
    "towel_striped",
    "bedsheet_billowing",
    "sweater_striped",
    "tanktop_coral",
    "onesie_mint",
    "apron_skyblue",
    "quilt_patchwork",
    "underwear_set",
    "jeans_blue",
    "overalls_indigo",
    "pajamas_navy",
    "shorts_olive",
    "skirt_plum",
    "scarf_crimson",
    "socks_pair",
    "kneesocks_pair",
);
const SHIRTS: std::ops::Range<usize> = 0..10;
const PANTS: std::ops::Range<usize> = 10..16;
const SOCKS: std::ops::Range<usize> = 16..18;
const _: () = assert!(SOCKS.end == ART.len());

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
    art: Vec<usvg::Tree>,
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

/// The drawing for a piece: one of its kind's, picked by the piece.
fn art_for(g: &Garment) -> usize {
    let drawings = match g.kind {
        GarmentKind::Shirt => SHIRTS,
        GarmentKind::Pants => PANTS,
        GarmentKind::Sock => SOCKS,
    };
    let pick = (g.seed.wrapping_mul(0x9E37_79B9) >> 16) as usize;
    drawings.start + pick % drawings.len()
}

impl Laundry {
    pub(super) fn new() -> Self {
        let art = ART
            .iter()
            .map(|svg| {
                usvg::Tree::from_str(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("laundry doesn't parse: {e}"))
            })
            .collect();
        Self { art, raster: None }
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
                let art = art_for(g);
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
