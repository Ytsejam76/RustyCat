//! The title screen in the modern look: a painted alley at night in place of
//! the original screen, with the original credits drawn over it, recoloured
//! to read against the night sky.
//!
//! The scene is drawn from layers on one page: the bare backdrop (buildings,
//! fence, pavement), then the graffiti, the bins and the litter. It is fitted
//! to the world's height, so its fence top lines up with the one the title cat
//! walks along.

use log::warn;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use crate::cga::cga_emu::{BYTES_PER_LINE, HEIGHT, PLANE_OFFSET, WIDTH};

/// The scene's layers, back to front, all on the same page.
const LAYERS: [(&str, &str); 4] = [
    (
        "backdrop",
        include_str!("../../assets/modern/title/backdrop.svg"),
    ),
    (
        "graffiti",
        include_str!("../../assets/modern/title/graffiti.svg"),
    ),
    ("bins", include_str!("../../assets/modern/title/bins.svg")),
    (
        "litter",
        include_str!("../../assets/modern/title/litter.svg"),
    ),
];

/// The original title screen's rows that hold the credits: above the fence
/// (which starts at row 105), and the copyright line under the bins.
const CREDITS_ABOVE: usize = 105;
const CREDITS_FROM: usize = 187;

/// The original screen's colours on the title (CGA palette indices).
const INK: u8 = 0;
const SKY: u8 = 2;
const GREY: u8 = 3;
/// Credits drawn in black on the original sky are drawn in this cream.
const CREAM: [u8; 4] = [244, 234, 208, 255];
/// Black ink this close to grey ink outlines it (the "Alley Cat" logo), and
/// stays dark.
const OUTLINE_REACH: usize = 2;

pub(super) struct Title {
    layers: Vec<usvg::Tree>,
    /// The scene rasterised for one view: (scale key, pixmap).
    raster: Option<(u32, Pixmap)>,
    /// The credits as RGBA at the original screen's size; transparent elsewhere.
    credits: Vec<u8>,
}

impl Title {
    pub(super) fn new() -> Self {
        let options = usvg::Options::default();
        let layers = LAYERS
            .iter()
            .map(|(name, svg)| {
                usvg::Tree::from_str(svg, &options)
                    .unwrap_or_else(|e| panic!("title layer {name} doesn't parse: {e}"))
            })
            .collect();
        Self {
            layers,
            raster: None,
            credits: vec![0; WIDTH * HEIGHT * 4],
        }
    }

    /// Draw the title over the whole canvas: the scene, then the credits
    /// from the original screen's `vram` with its palette colours in `rgba`.
    pub(super) fn draw(&mut self, vram: &[u8], rgba: &[u8], out: &mut [u8], view: &View) {
        out.chunks_exact_mut(4)
            .for_each(|px| px.copy_from_slice(&[0, 0, 0, 255]));
        if let Some((pixmap, x)) = self.scene(view) {
            copy_opaque(out, view.width, pixmap, x, view.top.round() as i32);
        }
        credits(vram, rgba, &mut self.credits);
        over(&self.credits, out, view);
    }

    /// Rasterise the scene for `view` once, so the title never waits.
    pub(super) fn prepare(&mut self, view: &View) {
        self.scene(view);
    }

    /// The scene at the world's height for `view`, and where its left edge
    /// goes: centred on the world.
    fn scene(&mut self, view: &View) -> Option<(&Pixmap, i32)> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            let size = self.layers[0].size();
            let scale = HEIGHT as f32 * view.scale / size.height();
            let w = (size.width() * scale).round() as u32;
            let h = (size.height() * scale).round() as u32;
            let Some(mut pixmap) = Pixmap::new(w.max(1), h.max(1)) else {
                warn!("title scene {w}x{h} too large");
                return None;
            };
            for layer in &self.layers {
                resvg::render(
                    layer,
                    Transform::from_scale(scale, scale),
                    &mut pixmap.as_mut(),
                );
            }
            self.raster = Some((key, pixmap));
        }
        let (_, pixmap) = self.raster.as_ref()?;
        let world_middle = view.x(WIDTH as f32 / 2.0);
        Some((
            pixmap,
            (world_middle - pixmap.width() as f32 / 2.0).round() as i32,
        ))
    }
}

/// The CGA palette index of the pixel at (x, y).
fn index(vram: &[u8], x: usize, y: usize) -> u8 {
    let byte = vram[(y & 1) * PLANE_OFFSET + (y / 2) * BYTES_PER_LINE + x / 4];
    (byte >> (6 - 2 * (x % 4))) & 0b11
}

/// The credits of the original title screen in `out` (RGBA, 320×200): its
/// ink without the sky, black ink turned cream except where it outlines
/// grey ink.
fn credits(vram: &[u8], rgba: &[u8], out: &mut [u8]) {
    out.fill(0);
    let rows = (0..CREDITS_ABOVE).chain(CREDITS_FROM..HEIGHT);
    for y in rows.clone() {
        for x in 0..WIDTH {
            let i = index(vram, x, y);
            if i == SKY {
                continue;
            }
            let at = (y * WIDTH + x) * 4;
            let colour = if i != INK {
                [rgba[at], rgba[at + 1], rgba[at + 2], 255]
            } else if outlines(vram, x, y) {
                [12, 14, 24, 255]
            } else {
                CREAM
            };
            out[at..at + 4].copy_from_slice(&colour);
        }
    }
}

/// Whether grey ink is near (x, y).
fn outlines(vram: &[u8], x: usize, y: usize) -> bool {
    let (x0, x1) = (
        x.saturating_sub(OUTLINE_REACH),
        (x + OUTLINE_REACH).min(WIDTH - 1),
    );
    let (y0, y1) = (
        y.saturating_sub(OUTLINE_REACH),
        (y + OUTLINE_REACH).min(HEIGHT - 1),
    );
    (y0..=y1).any(|yy| (x0..=x1).any(|xx| index(vram, xx, yy) == GREY))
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

/// The world-sized RGBA `src` drawn over the canvas, nearest pixel, where
/// it isn't transparent.
fn over(src: &[u8], out: &mut [u8], view: &View) {
    let w = view.width as usize;
    for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
        let wy = (y as f32 + 0.5 - view.top) / view.scale;
        if !(0.0..HEIGHT as f32).contains(&wy) {
            continue;
        }
        let src_row = &src[wy as usize * WIDTH * 4..][..WIDTH * 4];
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let wx = (x as f32 + 0.5 - view.left) / view.scale;
            if !(0.0..WIDTH as f32).contains(&wx) {
                continue;
            }
            let s = &src_row[wx as usize * 4..][..4];
            if s[3] != 0 {
                px.copy_from_slice(s);
            }
        }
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
            t.scene(&View::fit(w, h));
            eprintln!("title scene at {w}x{h}: {:?}", start.elapsed());
        }
    }

    #[test]
    fn the_scene_fills_the_world_height() {
        let mut t = Title::new();
        let view = View::fit(320, 200);
        let (p, x) = t.scene(&view).expect("raster");
        assert_eq!(p.height(), 200);
        assert!(
            x <= 0 && x + p.width() as i32 >= 320,
            "covers the world across"
        );
        for layer in &t.layers {
            assert_eq!(layer.size(), t.layers[0].size(), "layers share one page");
        }
    }

    #[test]
    fn reads_cga_pixels() {
        let mut vram = vec![0u8; 0x4000];
        // Row 1 (odd: second plane), pixel 5: byte 1, bits 5..4.
        vram[PLANE_OFFSET + 1] = 0b0011_0000;
        assert_eq!(index(&vram, 5, 1), 3);
        assert_eq!(index(&vram, 4, 1), 0);
        assert_eq!(index(&vram, 5, 0), 0);
    }
}
