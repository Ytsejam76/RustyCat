//! The alley's backdrop: the brick wall drawn behind the original screen.
//!
//! The original paints the wall a flat colour. The modern look finds that
//! open wall in the frame (the wall's colour above the fence, which nothing
//! else there is drawn in) and lets the brick wall show there; everything
//! else on the screen is still the original's, drawn over it.
//!
//! The windows are replaced the same way: where a window's pixels are still
//! the original's closed window (or the black of it open), the modern
//! window shows, as far open as the original's is; what is drawn over a
//! window (a thrown object, a clothesline) stays.
//!
//! And the fence: the game's screen as it drew the fence and its graffiti
//! says which pixels are the fence; where the screen still matches it, the
//! modern fence (`fence.rs`) shows, as on the title; the bins and the rest
//! drawn over it stay. The score and its labels stay too, but only their
//! black letters: the modern fence shows around them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use super::fence::Fence;
use super::laundry::{self, Laundry};
use super::score::Score;
use crate::cga::cga_emu::{BYTES_PER_LINE, HEIGHT, PLANE_OFFSET, WIDTH};
use crate::scene::{Garment, Rect as SceneRect};

const BRICK_WALL: &str = include_str!("../../assets/modern/alley/brick_wall.svg");

macro_rules! windows {
    ($($name:literal),* $(,)?) => {
        [$(
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_01.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_02.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_03.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_04.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_05.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_06.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_07.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_08.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_09.svg")),
            include_str!(concat!("../../assets/modern/alley/windows/", $name, "_10.svg")),
        )*]
    };
}

/// The kinds of window, each sliding open from closed in `STEPS` frames:
/// first the plain one, then one with a sill and a curtain.
const WINDOW_STEPS: [&str; 2 * STEPS] = windows!("window_cyan_open", "window_sill_curtain");
/// Frames per kind of window.
const STEPS: usize = 10;
/// How often each kind is picked (shares adding to 1), anew for each fence
/// (each level): plain, with the sill and curtain.
const KINDS: [f32; 2] = [0.67, 0.33];

/// The score badges, for the top line's mice to the bottom's (90, 70, 50
/// points): each a tag 180 units across and 120 down on its page, its
/// middle at 105, 70.
const BADGES: [&str; 3] = [
    include_str!("../../assets/modern/badges/badge_90.svg"),
    include_str!("../../assets/modern/badges/badge_70.svg"),
    include_str!("../../assets/modern/badges/badge_50.svg"),
];
const BADGE_MIDDLE: (f32, f32) = (105.0, 70.0);
const BADGE_ART: (f32, f32) = (180.0, 120.0);
/// A badge fades away over this long from when it shows (the original's
/// stays until the line's next mouse comes out; it stays hidden).
const BADGE_FADE: Duration = Duration::from_secs(2);

/// A badge's width, in world units: the original's.
const BADGE_WIDTH: f32 = 16.0;

/// A piece of litter on the pavement: its top left corner (world units) and
/// its drawing.
type Strewn = (f32, f32, Pixmap);

/// The litter in place of a piece of the game's is fitted in that piece's
/// box, this much of it.
const LITTER_GROW: f32 = 1.0;

/// The original's windows: three rows of four, 40 by 16 pixels, their top
/// left corners here (CS's window lines, DS:03C5, 08C5, 0DC5, 80 pixels
/// apart).
const WINDOW_SIZE: (usize, usize) = (40, 16);
fn window_at(n: usize) -> (usize, usize) {
    (20 + 80 * (n % 4), 24 + 32 * (n / 4))
}
const WINDOWS: usize = 12;

/// The rows the game draws its fence on (from the plank tops at DS:1040 to
/// the bottom of the boards).
const FENCE_ROWS: std::ops::Range<usize> = 102..176;
/// The modern fence's boards reach down to here (world units), as the
/// original's do.
const FENCE_BOTTOM: f32 = 176.0;

/// The score's writing on the fence (x, y, width, height): "HI!", the high
/// score (DS:12CA), the score (DS:143C), the lives (DS:1260) and "CAT".
const TEXT: [(usize, usize, usize, usize); 5] = [
    (16, 112, 24, 16),
    (40, 120, 64, 8),
    (240, 128, 64, 8),
    (256, 116, 8, 8),
    (272, 112, 24, 8),
];

/// The rows of glass the original opens (all but its window's top one).
const OPEN_ROWS: usize = 14;

/// The closed window tile (DS:2680): 16 rows of 5 words.
const CLOSED_WINDOW: usize = 0x2680;

/// The window art: its frame's middle, across (art units), and its opening's
/// middle, down; and the world units its frame spans across.
const WINDOW_ART_MIDDLE: (f32, f32) = (92.0, 46.5);
const WINDOW_ART_FRAME: f32 = 166.0;
const WINDOW_WIDTH: f32 = 46.0;

/// The wall is looked for above this line (world units): the fence's top.
const WALL_BOTTOM: usize = 112;

/// What the laid backdrop was laid for: the view's scale key and size, the
/// fence (count, and whether its pixels are known), the pavement's colour,
/// the litter's count, and each window's step.
type BaseKey = (
    u32,
    (u32, u32),
    (u32, bool),
    [u8; 4],
    usize,
    Option<[usize; WINDOWS]>,
);

pub(super) struct Alley {
    wall: super::Art,
    /// The wall rasterised for one view (its scale key).
    raster: Option<(u32, Pixmap)>,
    windows: Vec<super::Art>,
    /// The window steps rasterised for one view (its scale key).
    window_raster: Option<(u32, Vec<Pixmap>)>,
    laundry: Laundry,
    badges: Vec<super::Art>,
    /// The litter, as on the title, and the pieces rasterised for one view
    /// (its scale key), each at the size of the piece it replaces.
    litter: Vec<super::Art>,
    litter_raster: Option<((u32, u32, usize), Vec<Strewn>)>,
    /// The badges rasterised for one view (its scale key).
    badge_raster: Option<(u32, Vec<Pixmap>)>,
    /// Each line's badge, where it is and when it first showed there.
    badge_shown: [Option<(SceneRect, Instant)>; crate::scene::MICE],
    fence: Arc<Fence>,
    /// The fence rasterised for one view and fence (scale key, fence count),
    /// over the world, transparent around it.
    fence_raster: Option<(u32, u32, Pixmap)>,
    /// The wall, pavement and fence laid on one canvas, for one view,
    /// fence, palette and litter (its key).
    #[allow(clippy::type_complexity)]
    base: Option<(BaseKey, Vec<u8>)>,
    /// The original's closed window, pixel by pixel (colour indices), if the
    /// game's data is there to read it from.
    closed: Option<Vec<u8>>,
    /// The score's digits on the fence.
    score: Score,
    /// Which of the original screen's pixels show the modern backdrop: open
    /// wall, and the windows' own pixels.
    mask: Vec<bool>,
}

impl Alley {
    /// Whether a badge is still fading.
    pub(super) fn fading(&self) -> bool {
        self.badge_shown
            .iter()
            .flatten()
            .any(|(_, since)| since.elapsed() < BADGE_FADE)
    }

    pub(super) fn new(fence: Arc<Fence>) -> Self {
        let wall = super::Art::parse(BRICK_WALL, &usvg::Options::default())
            .unwrap_or_else(|e| panic!("brick wall doesn't parse: {e}"));
        let windows = WINDOW_STEPS
            .iter()
            .map(|svg| {
                super::Art::parse(svg, &usvg::Options::default())
                    .unwrap_or_else(|e| panic!("window doesn't parse: {e}"))
            })
            .collect();
        let closed = crate::game_data::is_loaded().then(|| {
            let words = crate::game_data::ds().words(CLOSED_WINDOW, 16 * 5);
            let mut px = Vec::with_capacity(WINDOW_SIZE.0 * WINDOW_SIZE.1);
            for row in words.chunks_exact(5) {
                for word in row {
                    for byte in word.to_le_bytes() {
                        px.extend((0..4).map(|p| (byte >> (6 - 2 * p)) & 0b11));
                    }
                }
            }
            px
        });
        Self {
            wall,
            raster: None,
            windows,
            window_raster: None,
            laundry: Laundry::new(),
            badges: BADGES
                .iter()
                .map(|svg| {
                    super::Art::parse(svg, &usvg::Options::default())
                        .unwrap_or_else(|e| panic!("badge doesn't parse: {e}"))
                })
                .collect(),
            badge_raster: None,
            badge_shown: Default::default(),
            litter: super::title::ALLEY_LITTER
                .iter()
                .map(|&i| super::title::LITTER[i])
                .map(|svg| {
                    super::Art::parse(svg, &usvg::Options::default())
                        .unwrap_or_else(|e| panic!("litter doesn't parse: {e}"))
                })
                .collect(),
            litter_raster: None,
            fence,
            fence_raster: None,
            base: None,
            closed,
            score: Score::new(),
            mask: vec![false; WIDTH * HEIGHT],
        }
    }

    /// The wall at `view`'s scale: across the world's width, from its top.
    fn wall(&mut self, view: &View) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.raster, Some((k, _)) if *k == key) {
            let size = self.wall.size();
            let scale = WIDTH as f32 * view.scale / size.width();
            let w = (WIDTH as f32 * view.scale).ceil() as u32;
            let h = (size.height() * scale).ceil() as u32;
            let wall = &self.wall;
            let cached = wall
                .key()
                .text("alley wall")
                .whole(u64::from(w))
                .number(scale);
            let p = super::cache::picture(cached, || {
                let mut p = Pixmap::new(w.max(1), h.max(1))?;
                resvg::render(wall, Transform::from_scale(scale, scale), &mut p.as_mut());
                // The wall is opaque: drawn as it is, without blending.
                for px in p.data_mut().chunks_exact_mut(4) {
                    px[3] = 255;
                }
                Some(p)
            })?;
            self.raster = Some((key, p));
        }
        self.raster.as_ref().map(|(_, p)| p)
    }

    /// The window steps at `view`'s scale.
    fn window_steps(&mut self, view: &View) -> Option<&Vec<Pixmap>> {
        let key = view.key();
        if !matches!(&self.window_raster, Some((k, _)) if *k == key) {
            let scale = WINDOW_WIDTH / WINDOW_ART_FRAME * view.scale;
            let steps = self
                .windows
                .iter()
                .map(|tree| super::rasterise(tree, scale, false))
                .collect::<Option<Vec<_>>>()?;
            self.window_raster = Some((key, steps));
        }
        self.window_raster.as_ref().map(|(_, s)| s)
    }

    /// Draw the litter into `out`: the pieces whose bottom (world units) is
    /// in `feet`, so it goes in depth order with what walks among it.
    pub(super) fn draw_litter(&self, out: &mut [u8], view: &View, feet: std::ops::Range<f32>) {
        let Some((_, pieces)) = &self.litter_raster else {
            return;
        };
        for (x, y, p) in pieces {
            // Where the piece touches the ground: its lowest ink.
            let ground = super::lowest_ink(p).map_or(p.height(), |row| row + 1);
            if !feet.contains(&(y + ground as f32 / view.scale)) {
                continue;
            }
            super::blend(
                out,
                view.width,
                p,
                view.x(*x).round() as i32,
                view.y(*y).round() as i32,
            );
        }
    }

    /// The badges at `view`'s scale.
    fn badge_art(&mut self, view: &View) -> Option<&Vec<Pixmap>> {
        let key = view.key();
        if !matches!(&self.badge_raster, Some((k, _)) if *k == key) {
            let scale = BADGE_WIDTH / BADGE_ART.0 * view.scale;
            let all = self
                .badges
                .iter()
                .map(|t| super::rasterise(t, scale, false))
                .collect::<Option<Vec<_>>>()?;
            self.badge_raster = Some((key, all));
        }
        self.badge_raster.as_ref().map(|(_, b)| b)
    }

    /// The litter in place of the game's `dirt` for fence `fence`, at
    /// `view`'s scale: each piece with its top left corner (world units).
    fn litter_for(&mut self, view: &View, fence: u32, dirt: &[SceneRect]) -> Option<&Vec<Strewn>> {
        let key = (view.key(), fence, dirt.len());
        if !matches!(&self.litter_raster, Some((k, _)) if *k == key) {
            let mut all = Vec::new();
            for (i, d) in dirt.iter().enumerate() {
                let n = self.litter.len();
                let piece =
                    (super::fence::jitter(fence ^ 0xD1A7, i as u32) * n as f32) as usize % n;
                let size = self.litter[piece].size();
                // As big as the piece it stands for, give or take.
                let (bw, bh) = (d.w as f32 * LITTER_GROW, d.h as f32 * LITTER_GROW);
                let scale = (bw / size.width()).min(bh / size.height());
                let (w, h) = (size.width() * scale, size.height() * scale);
                let x = d.x as f32 + d.w as f32 / 2.0 - w / 2.0;
                let y = (d.y + d.h) as f32 - h;
                if let Some(p) = super::rasterise(&self.litter[piece], scale * view.scale, false) {
                    all.push((x, y, p));
                }
            }
            self.litter_raster = Some((key, all));
        }
        self.litter_raster.as_ref().map(|(_, l)| l)
    }

    /// Fence number `fence` at `view`'s scale: across, placed as on the
    /// title; down, from the planks' tops on `FENCE_TOP` to `FENCE_BOTTOM`.
    /// Its graffiti keep clear of the score's writing and of what `vram`
    /// shows over the fence the game drew (`image`): the bins.
    fn fence_layer(
        &mut self,
        view: &View,
        fence: u32,
        vram: &[u8],
        image: Option<&[u8]>,
    ) -> Option<&Pixmap> {
        let key = view.key();
        if !matches!(&self.fence_raster, Some((k, f, _)) if *k == key && *f == fence) {
            let w = (WIDTH as f32 * view.scale).ceil() as u32;
            let h = (HEIGHT as f32 * view.scale).ceil() as u32;
            let mut p = Pixmap::new(w.max(1), h.max(1))?;
            let scale = self.fence.scale(view.scale);
            let top = self.fence.top();
            let sy =
                (FENCE_BOTTOM - super::fence::FENCE_TOP) * view.scale / (self.fence.bottom() - top);
            let page_w = self.fence.page().width();
            // The page centred on the world, as the title's scene is.
            let left = (w as f32 - page_w * scale) / 2.0;
            let ty = super::fence::FENCE_TOP * view.scale - top * sy;
            let shown = WIDTH as f32 * view.scale / scale;
            let middle = page_w / 2.0;
            // What covers the fence, pixel by pixel of the world.
            let mut covered = vec![false; WIDTH * HEIGHT];
            if let Some(image) = image {
                for y in FENCE_ROWS {
                    for x in 0..WIDTH {
                        covered[y * WIDTH + x] = pixel(vram, x, y) != pixel(image, x, y);
                    }
                }
            }
            for (x0, y0, tw, th) in TEXT {
                for y in y0..y0 + th {
                    covered[y * WIDTH + x0..y * WIDTH + x0 + tw].fill(true);
                }
            }
            let to_world =
                |x: f32, y: f32| ((left + x * scale) / view.scale, (ty + y * sy) / view.scale);
            let hidden = |x: f32, y: f32, gw: f32, gh: f32| {
                let (wx0, wy0) = to_world(x, y);
                let (wx1, wy1) = to_world(x + gw, y + gh);
                let (wx0, wy0) = (wx0.max(0.0) as usize, wy0.max(0.0) as usize);
                let (wx1, wy1) = ((wx1 as usize).min(WIDTH), (wy1 as usize).min(HEIGHT));
                let (mut n, mut hit) = (0usize, 0usize);
                for y in wy0..wy1 {
                    for x in wx0..wx1 {
                        n += 1;
                        hit += usize::from(covered[y * WIDTH + x]);
                    }
                }
                hit as f32 / n.max(1) as f32
            };
            self.fence.draw(
                &mut p,
                Transform::from_row(scale, 0.0, 0.0, sy, left, ty),
                fence,
                (middle - shown / 2.0, middle + shown / 2.0),
                hidden,
            );
            self.fence_raster = Some((key, fence, p));
        }
        self.fence_raster.as_ref().map(|(_, _, p)| p)
    }

    /// Rasterise the wall and windows for `view` (the fence is laid when a
    /// level's alley first shows: its graffiti go where the screen is clear).
    pub(super) fn prepare(&mut self, view: &View) {
        self.wall(view);
        self.window_steps(view);
    }

    /// Mark the pixels of the fence the game drew (`image`, the screen as it
    /// was then) where `vram` still shows them.
    fn find_fence(&mut self, vram: &[u8], image: &[u8]) {
        for y in FENCE_ROWS {
            for x in 0..WIDTH {
                if pixel(vram, x, y) == pixel(image, x, y) {
                    self.mask[y * WIDTH + x] = true;
                }
            }
        }
        // The score's writing: its black letters only.
        for (x0, y0, w, h) in TEXT {
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    self.mask[y * WIDTH + x] = pixel(vram, x, y) != 0;
                }
            }
        }
    }

    /// Mark each window's own pixels in the mask; how far open each is, as a
    /// step of the window art.
    fn find_windows(&mut self, vram: &[u8]) -> [usize; WINDOWS] {
        let mut steps = [0; WINDOWS];
        let Some(closed) = &self.closed else {
            return steps;
        };
        let (w, h) = WINDOW_SIZE;
        for (n, step) in steps.iter_mut().enumerate() {
            let (x0, y0) = window_at(n);
            let mut open_rows = 0;
            for y in 0..h {
                let mut black = 0;
                let mut closed_black = 0;
                for x in 0..w {
                    let now = pixel(vram, x0 + x, y0 + y);
                    let was = closed[y * w + x];
                    if now == was || now == 0 {
                        self.mask[(y0 + y) * WIDTH + x0 + x] = true;
                    }
                    // The glass: the original opens the 32 pixels from 4 on.
                    if (4..36).contains(&x) {
                        black += usize::from(now == 0);
                        closed_black += usize::from(was == 0);
                    }
                }
                if black >= 24 && closed_black < 16 {
                    open_rows += 1;
                }
            }
            // The original opens its rows one by one, up to `OPEN_ROWS`:
            // the frame as far open.
            *step = (open_rows.min(OPEN_ROWS) * (STEPS - 1) + OPEN_ROWS / 2) / OPEN_ROWS;
        }
        steps
    }

    /// Draw the original screen `small` (RGBA, from `vram`) over the brick
    /// wall, into `out`. False if no open wall is found (it isn't the alley
    /// as the game normally shows it): nothing is drawn then.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        fence: (u32, Option<&[u8]>),
        laundry: &[Vec<Garment>],
        badges: &[(usize, crate::scene::Rect)],
        dirt: &[SceneRect],
        vram: &[u8],
        small: &[u8],
    ) -> bool {
        if find_wall(vram, &mut self.mask).is_none() {
            return false;
        }
        // The original's clotheslines and laundry: the whole strip of each
        // line, from the row above it (pegs' tops) down to its longest
        // piece's hem. The modern look draws its own line and laundry.
        for &row in &laundry::LINES {
            for y in row - 1..(row + 1 + laundry::DEEPEST).min(HEIGHT) {
                self.mask[y * WIDTH..(y + 1) * WIDTH].fill(true);
            }
        }
        // The game's litter: its own place, and the pavement around where
        // the modern piece goes (what passes in front stays).
        if self.litter_for(view, fence.0, dirt).is_none() {
            return false;
        }
        let pavement = pixel(vram, 0, HEIGHT - 1);
        for d in dirt {
            for y in d.y as usize..((d.y + d.h) as usize).min(HEIGHT) {
                for x in d.x as usize..((d.x + d.w) as usize).min(WIDTH) {
                    self.mask[y * WIDTH + x] = true;
                }
            }
        }
        if let Some((_, pieces)) = &self.litter_raster {
            for (x, y, p) in pieces {
                let (x0, y0) = (x.max(0.0) as usize, y.max(0.0) as usize);
                let x1 = ((x + p.width() as f32 / view.scale).ceil() as usize).min(WIDTH);
                let y1 = ((y + p.height() as f32 / view.scale).ceil() as usize).min(HEIGHT);
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        if pixel(vram, xx, yy) == pavement {
                            self.mask[yy * WIDTH + xx] = true;
                        }
                    }
                }
            }
        }
        // The original's score badges.
        for (_, b) in badges {
            for y in b.y as usize..(b.y + b.h).min(HEIGHT as u32) as usize {
                for x in b.x as usize..(b.x + b.w).min(WIDTH as u32) as usize {
                    self.mask[y * WIDTH + x] = true;
                }
            }
        }
        let steps = self.find_windows(vram);
        if let (_, Some(image)) = fence {
            self.find_fence(vram, image);
        }
        self.score.find(vram, &mut self.mask);
        if self.wall(view).is_none()
            || self.window_steps(view).is_none()
            || self.badge_art(view).is_none()
            || self.fence_layer(view, fence.0, vram, fence.1).is_none()
        {
            return false;
        }
        let (
            Some((_, wall)),
            Some((_, art)),
            Some((_, _, fence_layer)),
            Some((_, badge_art)),
            mask,
        ) = (
            &self.raster,
            &self.window_raster,
            &self.fence_raster,
            &self.badge_raster,
            &self.mask,
        )
        else {
            return false;
        };
        let w = view.width as usize;
        // What stays put: the wall, the pavement in the original's colour,
        // and the fence, laid once and copied each frame (the litter goes
        // over the cat, later).
        let paved = {
            let at = ((HEIGHT - 1) * WIDTH) * 4;
            [small[at], small[at + 1], small[at + 2], 255]
        };
        let key = (
            view.key(),
            (view.width, view.height),
            (fence.0, fence.1.is_some()),
            paved,
            dirt.len(),
            self.closed.is_some().then_some(steps),
        );
        if !matches!(&self.base, Some((k, _)) if *k == key) {
            let mut base = vec![0u8; out.len()];
            let (left, top) = (view.left as i64, view.top as i64);
            let (ww, wh) = (wall.width() as i64, wall.height() as i64);
            let data = wall.data();
            let pavement_from = view.y(FENCE_BOTTOM).round() as usize;
            // The wall's columns across the canvas.
            let (from_x, to_x) = (
                left.clamp(0, w as i64) as usize,
                (left + ww).clamp(0, w as i64) as usize,
            );
            for (y, row) in base.chunks_exact_mut(w * 4).enumerate() {
                let wy = y as i64 - top;
                if y >= pavement_from {
                    for px in row.chunks_exact_mut(4) {
                        px.copy_from_slice(&paved);
                    }
                } else if (0..wh).contains(&wy) && from_x < to_x {
                    let at = ((wy * ww + (from_x as i64 - left)) * 4) as usize;
                    row[from_x * 4..to_x * 4].copy_from_slice(&data[at..at + (to_x - from_x) * 4]);
                }
            }
            for px in base.chunks_exact_mut(4) {
                px[3] = 255;
            }
            if fence.1.is_some() {
                super::blend(
                    &mut base,
                    view.width,
                    fence_layer,
                    view.left.round() as i32,
                    view.top.round() as i32,
                );
            }
            // The windows, behind the fence: drawn down to its top. They
            // change seldom (one opening or closing): the base is laid
            // again then.
            let fence_top = (view.y(super::fence::FENCE_TOP).floor().max(0.0) as usize)
                .min(view.height as usize);
            let above_fence = &mut base[..fence_top * w * 4];
            if self.closed.is_some() {
                let scale = WINDOW_WIDTH / WINDOW_ART_FRAME;
                for (n, &step) in steps.iter().enumerate() {
                    let (x0, y0) = window_at(n);
                    let mut pick = super::fence::jitter(fence.0 ^ 0x57_1D_0E, n as u32);
                    let kind = KINDS
                        .iter()
                        .position(|&share| {
                            pick -= share;
                            pick < 0.0
                        })
                        .unwrap_or(0);
                    let middle = (
                        x0 as f32 + WINDOW_SIZE.0 as f32 / 2.0,
                        y0 as f32 + WINDOW_SIZE.1 as f32 / 2.0,
                    );
                    let x = view.x(middle.0 - WINDOW_ART_MIDDLE.0 * scale);
                    let y = view.y(middle.1 - WINDOW_ART_MIDDLE.1 * scale);
                    super::blend(
                        above_fence,
                        view.width,
                        &art[kind * STEPS + step],
                        x.round() as i32,
                        y.round() as i32,
                    );
                }
            }
            self.base = Some((key, base));
        }
        let Some((_, base)) = &self.base else {
            return false;
        };
        out.copy_from_slice(base);
        // The laundry, behind the fence: drawn down to its top.
        let fence_top =
            (view.y(super::fence::FENCE_TOP).floor().max(0.0) as usize).min(view.height as usize);
        let above_fence = &mut out[..fence_top * w * 4];
        laundry::draw_lines(above_fence, view);
        self.laundry.draw(above_fence, view, laundry);
        // The score's digits, on the fence.
        self.score.draw(out, view);
        // The caught mice's badges, over all that, fading as they show.
        let now = Instant::now();
        let shown = &mut self.badge_shown;
        for (line, slot) in shown.iter_mut().enumerate() {
            let b = badges.iter().find(|(l, _)| *l == line).map(|&(_, b)| b);
            *slot = match (b, *slot) {
                (Some(b), Some((at, since))) if at == b => Some((at, since)),
                (Some(b), _) => Some((b, now)),
                (None, _) => None,
            };
        }
        let scale = BADGE_WIDTH / BADGE_ART.0;
        for &(line, b) in badges {
            let Some(p) = badge_art.get(line) else {
                continue;
            };
            let since = shown[line].map_or(now, |(_, t)| t);
            let left = 1.0 - now.duration_since(since).as_secs_f32() / BADGE_FADE.as_secs_f32();
            if left <= 0.0 {
                continue;
            }
            let x = view.x(b.x as f32 + b.w as f32 / 2.0 - BADGE_MIDDLE.0 * scale);
            // Its middle where the original's was, but inside the screen.
            let middle = (b.y as f32 + b.h as f32 / 2.0).max(BADGE_ART.1 * scale / 2.0 + 0.5);
            let y = view.y(middle - BADGE_MIDDLE.1 * scale);
            let opacity = (left * 255.0).round() as u8;
            super::blend_faded(
                out,
                view.width,
                p,
                x.round() as i32,
                y.round() as i32,
                opacity,
            );
        }
        // The original screen over it, but for the backdrop's pixels.
        super::overlay(out, view, |sy, sx| {
            (!mask[sy * WIDTH + sx]).then(|| {
                let at = (sy * WIDTH + sx) * 4;
                [small[at], small[at + 1], small[at + 2], small[at + 3]]
            })
        });
        true
    }
}

/// The colour index of the original's pixel at `x`, `y`.
pub(super) fn pixel(vram: &[u8], x: usize, y: usize) -> u8 {
    let at = (y & 1) * PLANE_OFFSET + (y >> 1) * BYTES_PER_LINE + x / 4;
    (vram[at] >> (6 - 2 * (x % 4))) & 0b11
}

/// Mark the open wall in `mask`: the commonest colour above the fence.
/// None if that colour is black (not the alley).
fn find_wall(vram: &[u8], mask: &mut [bool]) -> Option<u8> {
    let mut counts = [0usize; 4];
    for y in 0..WALL_BOTTOM {
        for x in 0..WIDTH {
            counts[usize::from(pixel(vram, x, y))] += 1;
        }
    }
    let colour = (0..4).max_by_key(|&c| counts[c]).expect("four colours") as u8;
    mask.fill(false);
    if colour == 0 {
        return None;
    }
    // Any of it: what the original draws over the wall on a box of the
    // wall's colour ("SQUEEK!" over a window) shows the wall there too.
    for y in 0..WALL_BOTTOM {
        for x in 0..WIDTH {
            if pixel(vram, x, y) == colour {
                mask[y * WIDTH + x] = true;
            }
        }
    }
    Some(colour)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cga::cga_emu::{FRAMEBUFFER_SIZE, convert_cga_to_rgba};

    fn set(vram: &mut [u8], x: usize, y: usize, c: u8) {
        let at = (y & 1) * PLANE_OFFSET + (y >> 1) * BYTES_PER_LINE + x / 4;
        let shift = 6 - 2 * (x % 4);
        vram[at] = (vram[at] & !(0b11 << shift)) | (c << shift);
    }

    /// An alley: magenta wall, the twelve windows closed, but window 1 a
    /// few rows open, 5 half open and 6 open with something (white) in it.
    fn alley(closed: &[u8]) -> Vec<u8> {
        let mut vram = vec![0u8; FRAMEBUFFER_SIZE];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                set(&mut vram, x, y, 2);
            }
        }
        let (w, h) = WINDOW_SIZE;
        for n in 0..WINDOWS {
            let (x0, y0) = window_at(n);
            let open = match n {
                1 => 3,
                5 => 8,
                6 => 15,
                _ => 0,
            };
            for y in 0..h {
                for x in 0..w {
                    // The original blacks the glass rows out from the bottom.
                    let c = if (4..36).contains(&x) && y >= h - 1 - open && y < h - 1 {
                        0
                    } else {
                        closed[y * w + x]
                    };
                    set(&mut vram, x0 + x, y0 + y, c);
                }
            }
        }
        let (x0, y0) = window_at(6);
        for y in 4..10 {
            for x in 16..22 {
                set(&mut vram, x0 + x, y0 + y, 3);
            }
        }
        vram
    }

    #[test]
    fn windows_open_as_the_originals_do() {
        if !crate::game_data::load_for_tests() {
            return;
        }
        let mut a = Alley::new(Arc::new(Fence::new()));
        let vram = alley(a.closed.as_ref().expect("loaded"));
        assert!(find_wall(&vram, &mut a.mask).is_some());
        let steps = a.find_windows(&vram);
        assert_eq!(steps[0], 0);
        assert_eq!(steps[1], 2);
        assert_eq!(steps[5], 5);
        assert_eq!(steps[6], 9);
        // What is drawn in the open window stays the original's.
        let (x0, y0) = window_at(6);
        assert!(!a.mask[(y0 + 6) * WIDTH + x0 + 18]);
        assert!(a.mask[(y0 + 12) * WIDTH + x0 + 30]);
    }

    #[test]
    #[ignore = "writes an image to look at"]
    fn save_alley() {
        assert!(crate::game_data::load_for_tests());
        let mut a = Alley::new(Arc::new(Fence::new()));
        let vram = alley(a.closed.as_ref().expect("loaded"));
        let mut small = vec![0u8; WIDTH * HEIGHT * 4];
        convert_cga_to_rgba(&vram, &mut small, 1, 0);
        let view = View::fit(1280, 800);
        let mut out = vec![0u8; 1280 * 800 * 4];
        assert!(a.draw(
            &mut out,
            &view,
            (1, None),
            &[],
            &[
                (
                    0,
                    crate::scene::Rect {
                        x: 64,
                        y: 0,
                        w: 16,
                        h: 8
                    }
                ),
                (
                    1,
                    crate::scene::Rect {
                        x: 140,
                        y: 32,
                        w: 16,
                        h: 8
                    }
                ),
                (
                    2,
                    crate::scene::Rect {
                        x: 220,
                        y: 64,
                        w: 16,
                        h: 8
                    }
                ),
            ],
            &[],
            &vram,
            &small,
        ));
        let mut ppm = b"P6\n1280 800\n255\n".to_vec();
        for px in out.chunks_exact(4) {
            ppm.extend_from_slice(&px[..3]);
        }
        std::fs::create_dir_all("scratch/win").unwrap();
        std::fs::write("scratch/win/alley_windows.ppm", ppm).unwrap();
    }
}
