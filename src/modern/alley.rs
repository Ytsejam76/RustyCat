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
//! drawn over it stay. The bins are found likewise: where the screen is
//! still as the game drew them, the modern bins (as large) show.
//! The score and its labels stay too, but only their
//! black letters: the modern fence shows around them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::View;
use super::fence::Fence;
use super::laundry::{self, Laundry};
use super::score::Score;
use super::thrown;
use crate::cga::cga_emu::ThrownObject;
use crate::cga::cga_emu::{BYTES_PER_LINE, Bins, HEIGHT, PLANE_OFFSET, WIDTH};
use crate::scene::{Garment, Rect as SceneRect};
use crate::sound::effects::Effect;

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

/// The modern alley's own litter, on top of what stands for the game's:
/// this many pieces, their bottoms between these rows.
const EXTRA_LITTER: usize = 9;
const EXTRA_LITTER_GROUND: (f32, f32) = (188.0, 199.0);

/// A piece of litter on the pavement: its top left corner (world units) and
/// its drawing.
type Strewn = (f32, f32, Pixmap);

/// What the strewn litter was made for: the view, the fence, and how many
/// pieces of the game's dirt and bins there are.
type LitterKey = (u32, u32, usize, usize);

/// The bins' drawings: for the lower bins, and for the taller.
const BINS_SHORT: [&str; 5] = [
    include_str!("../../assets/modern/bins/short_1.svg"),
    include_str!("../../assets/modern/bins/short_2.svg"),
    include_str!("../../assets/modern/bins/short_3.svg"),
    include_str!("../../assets/modern/bins/short_4.svg"),
    include_str!("../../assets/modern/bins/short_5.svg"),
];
const BINS_TALL: [&str; 6] = [
    include_str!("../../assets/modern/bins/tall_1.svg"),
    include_str!("../../assets/modern/bins/tall_2.svg"),
    include_str!("../../assets/modern/bins/tall_3.svg"),
    include_str!("../../assets/modern/bins/tall_4.svg"),
    include_str!("../../assets/modern/bins/tall_6.svg"),
    include_str!("../../assets/modern/bins/tall_7.svg"),
];
/// The taller bins' drawings with rubbish in them: the first three, and
/// those from the title screen's bins (the fifth on).
const BINS_TALL_FULL: usize = 3;
const BINS_TALL_TITLE: usize = 4;
/// How far down each of the taller drawings its mouth's rim is, as a share
/// of its height (0: at the top, as the traced ones'): the rubbish in the
/// title screen's bins rises above it, and the lid rests on the rim.
/// ...and the lid's middle is this many rows above it, so that the lid's
/// lower edge lies on the rim and never hangs in front of the bin.
const BINS_TALL_LID_UP: f32 = 6.5;
/// How wide the bin itself is, as a share of its drawing's width (the papers
/// of the title screen's bins reach past it): its lid is made to fit.
const BINS_TALL_BODY: [f32; 6] = [1.0, 1.0, 1.0, 1.0, 0.807, 0.756];
const BINS_TALL_RIM: [f32; 6] = [0.0, 0.0, 0.0, 0.0, 0.393, 0.362];
/// The lids: the white cat comes out from under them. The first goes with
/// the traced bins, the others with the bins from the title screen.
const BIN_LIDS: [&str; 3] = [
    include_str!("../../assets/modern/bins/lid.svg"),
    include_str!("../../assets/modern/bins/lid_2.svg"),
    include_str!("../../assets/modern/bins/lid_3.svg"),
];
/// The stray cats that come out of the bins: each a cycle of frames, up from
/// its ears and down again, 32 units wide (a bin's inside) and cut flat at the
/// rim it looks over.
macro_rules! stray {
    ($name:literal: $($n:literal)*) => {
        &[$(include_str!(concat!(
            "../../assets/modern/bins/strays/", $name, "_", stringify!($n), ".svg"
        ))),*]
    };
}
const STRAYS: [&[&str]; 9] = [
    stray!("maine": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("ginger": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("tortie": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("silver": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("calico": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("tabby": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("brindle": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("tuxedo": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
    stray!("patches": 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16),
];
/// The original's bin tiles are this wide; the bin drawn in them stands from
/// `BIN_LEFT` to `BIN_RIGHT` of that. Its top stays where the original's is
/// (the cat stands there), but to tell the two kinds apart the lower ones
/// stand further back on the pavement, their feet `BIN_SHORT_FEET` rows
/// from the original's, and the taller ones further forward.
const BIN_TILE_WIDTH: usize = 40;
/// The bins' drawings, and the lid's, are made at this many units across a
/// bin: every one of them is drawn at the same scale.
const BIN_ART_WIDTH: f32 = 100.0;
const BIN_LEFT: f32 = 2.0;
const BIN_RIGHT: f32 = 34.0;
const BIN_SHORT_FEET: isize = -2;
const BIN_TALL_FEET: isize = 3;
/// How a bin's lid lies: closed on an empty bin, propped up on the rubbish
/// in a full one.
struct Resting {
    /// The rows from the bin's top down to its body, and to the lid's middle.
    body: f32,
    lid: f32,
    /// The lid's tilt, degrees.
    tilt: f32,
}
const CLOSED: Resting = Resting {
    body: 3.0,
    lid: 5.0,
    tilt: 0.0,
};
const PROPPED: Resting = Resting {
    body: 4.0,
    lid: 5.0,
    tilt: 14.0,
};
const WHITE_CAT_ROWS: f32 = 13.0;
/// The stray cats are drawn this much of the bin's width, and cut this many
/// rows below the bin's far rim (at the near edge of its mouth).
const STRAY_SCALE: f32 = 0.9;
/// How long the shown rows take to close most of the way to the game's.
const STRAY_EASE: f32 = 0.05;
/// The seconds the cat stays up after the game's starts going back, and
/// then takes to get all the way down.
const STRAY_HOLD: f32 = 0.5;
const STRAY_SINK: f32 = 0.7;
/// The alley was not drawn for this long: the cat is forgotten.
const STRAY_STALE: f32 = 0.5;
/// The lid has come down to rest (it has settled this far) and clangs: when
/// it is to be seen touching the bin, not before.
const LID_SHUT: f32 = 0.01;
/// A lid lifted by a cat levels to this tilt (degrees). It rests on the
/// paws, and comes down over the head and ears by this much (world units);
/// the head is this far either side of the cat's middle, the paws further.
const STRAY_LID_TILT: f32 = 6.0;
const STRAY_LID_ON_HEAD: f32 = 3.8;
const STRAY_HEAD_HALF: f32 = 5.2;
const STRAY_DEPTH: f32 = 5.0;
/// The rows above the rim that are in the bin's shadow, and how dark it gets
/// at the rim (a share of the light).
const STRAY_PAWS: f32 = 8.0;
/// Bins taller than this are the taller kind.
const BIN_SHORT_HEIGHT: usize = 39;

/// The colour the original's fence is mostly painted in (cyan).
const FENCE_COLOUR: u8 = 1;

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
pub(super) const FENCE_BOTTOM: f32 = 176.0;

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
/// the litter's count, each window's step, and where the bins are.
type BaseKey = (
    u32,
    (u32, u32),
    (u32, bool),
    [u8; 4],
    usize,
    Option<[usize; WINDOWS]>,
    Option<Vec<(usize, usize, usize)>>,
);

/// The stray cat out of a bin. It takes after the game's white cat, but in
/// its own time: the lid opens first, and it lingers before going back.
struct Stray {
    cat: usize,
    /// The bin: its fence, and where the game has the white cat across.
    fence: u32,
    x: usize,
    /// The rows of the white cat the game showed last.
    rows: usize,
    /// The furthest out the game has had it, from 0 to 1.
    top: f32,
    /// When the game's cat started going back, and whether it has gone.
    back: Option<Instant>,
    gone: bool,
    /// How far out it is shown, from 0 to 1: the rows, eased, so that it
    /// glides between the game's steps.
    shown: f32,
    /// Whether the cat is still under the lid.
    there: bool,
    /// How far the lid was last lifted (world units), and how much of that
    /// is left as it settles after the cat.
    lift: std::cell::Cell<f32>,
    settle: f32,
    at: Instant,
}

/// The game's white cat's width (pixels).
const WHITE_CAT_WIDTH: usize = 16;

/// Which of `bins` the white cat at `x` comes out of: the one it is most
/// nearly in the middle of.
fn holding(bins: &[(usize, usize, usize)], x: usize) -> Option<usize> {
    let cat = x as f32 + WHITE_CAT_WIDTH as f32 / 2.0;
    bins.iter()
        .enumerate()
        .filter(|(_, (x0, ..))| (*x0..x0 + BIN_TILE_WIDTH).contains(&x))
        .map(|(n, &(x0, ..))| (n, (x0 as f32 + (BIN_LEFT + BIN_RIGHT) / 2.0 - cat).abs()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
}

/// How far (pixels) `over`, its corner at `at`, must go up to lie on top of
/// `under`, its corner at `below`. It may come down into `under`'s head (the
/// columns within `head.0` of its middle) by `head.1`, and nowhere else.
fn rest_on(
    over: &Pixmap,
    at: (i32, i32),
    under: &Pixmap,
    below: (i32, i32),
    head: (i32, i32),
) -> i32 {
    let solid =
        |p: &Pixmap, x: i32, y: u32| p.data()[((y * p.width()) as i32 + x) as usize * 4 + 3] > 128;
    (0..over.width() as i32)
        .filter_map(|x| {
            let across = at.0 + x - below.0;
            if !(0..under.width() as i32).contains(&across) {
                return None;
            }
            let bottom = (0..over.height()).rev().find(|&y| solid(over, x, y))?;
            let top = (0..under.height()).find(|&y| solid(under, across, y))?;
            let sink = if (across - under.width() as i32 / 2).abs() <= head.0 {
                head.1
            } else {
                0
            };
            Some(at.1 + bottom as i32 + 1 - (below.1 + top as i32 + sink))
        })
        .fold(0, i32::max)
}

/// An object in the air, for the sounds it makes.
struct Throw {
    /// Where it was heard last, -100 (left) to 100 (right).
    pan: i8,
    bounces: u8,
}

pub(super) struct Alley {
    wall: super::Art,
    /// The wall rasterised for one view (its scale key).
    raster: Option<(u32, Pixmap)>,
    windows: Vec<super::Art>,
    /// The window steps rasterised for one view (its scale key).
    window_raster: Option<(u32, Vec<Pixmap>)>,
    laundry: Laundry,
    badges: Vec<super::Art>,
    /// The bins' drawings, the lower and the taller.
    bins: (Vec<super::Art>, Vec<super::Art>),
    lids: Vec<super::Art>,
    /// The stray cats' frames, and the one now out of a bin.
    strays: Vec<Vec<super::Art>>,
    /// The thrown objects' drawings.
    thrown: Vec<super::Art>,
    stray: Option<Stray>,
    /// The lid's sounds, as the picture makes them, for the game to play.
    heard: Vec<Effect>,
    /// Whether an object is in the air, so its whoosh sounds once, as it leaves.
    throwing: Option<Throw>,
    last_stray: Option<usize>,
    /// What picks the next stray (xorshift).
    luck: u64,
    /// The pavement and what grows on it.
    floor: super::floor::Floor,
    /// The litter, as on the title, and the pieces rasterised for one view
    /// (its scale key), each at the size of the piece it replaces.
    litter: Vec<super::Art>,
    litter_raster: Option<(LitterKey, Vec<Strewn>)>,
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
        // A stray cat still in its bin, or the lid still settling after it:
        // the window must go on drawing, or the lid's clang is never reached.
        self.stray
            .as_ref()
            .is_some_and(|s| s.at.elapsed().as_secs_f32() < STRAY_STALE)
            || self
                .badge_shown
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
        let luck = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9, |d| d.as_nanos() as u64)
            | 1;
        Self {
            floor: super::floor::Floor::new((luck >> 8) as u32),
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
            litter: super::title::LITTER
                .iter()
                .map(|svg| {
                    super::Art::parse(svg, &usvg::Options::default())
                        .unwrap_or_else(|e| panic!("litter doesn't parse: {e}"))
                        .of("alley/litter")
                })
                .collect(),
            litter_raster: None,
            bins: (
                parse_as(&BINS_SHORT, "alley/bins and lids"),
                parse_as(&BINS_TALL, "alley/bins and lids"),
            ),
            lids: parse_as(&BIN_LIDS, "alley/bins and lids"),
            strays: STRAYS.iter().map(|c| parse_as(c, "cats/strays")).collect(),
            thrown: parse_as(&thrown::SVGS, "alley/thrown"),
            stray: None,
            heard: Vec::new(),
            throwing: None,
            last_stray: None,
            luck,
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

    /// The drawing of bin `n` of fence `fence`, `height` rows high, and how
    /// its lid lies: a different one at each place, and from fence to fence.
    fn bin_for(&self, fence: u32, n: usize, height: usize) -> (&super::Art, Resting, usize, f32, f32) {
        let tall = height > BIN_SHORT_HEIGHT;
        let kind = if tall { &self.bins.1 } else { &self.bins.0 };
        let pick = super::fence::jitter(fence ^ 0xB1_45, n as u32);
        let at = (pick * kind.len() as f32) as usize % kind.len();
        let full = tall && (at < BINS_TALL_FULL || at >= BINS_TALL_TITLE);
        // The traced bins have the first lid; the title's, theirs.
        let lid = match (tall, at) {
            (false, 0..=2) | (true, 0..=3) => 0,
            (false, n) => n - 2,
            (true, n) => 1 + n % 2,
        };
        let rim = if tall { BINS_TALL_RIM[at] } else { 0.0 };
        let body = if tall { BINS_TALL_BODY[at] } else { 1.0 };
        (&kind[at], if full { PROPPED } else { CLOSED }, lid, rim, body)
    }

    /// The stray cat now out of a bin, from the rows the game shows of the
    /// white cat (up, then down) on fence `fence`: a new cat each time.
    fn follow_stray(&mut self, fence: u32, pop: Option<(usize, usize)>, now: Instant) {
        let since = |t: Instant| now.duration_since(t).as_secs_f32();
        // One dropped before its lid was shut (the screen moved on, or the
        // picture wasn't drawn for a while) still clangs.
        if let Some(s) = self
            .stray
            .take_if(|s| s.fence != fence || since(s.at) > STRAY_STALE)
        {
            self.clang(s.x);
        }
        if let Some((x, rows)) = pop {
            let new = self
                .stray
                .as_ref()
                .is_none_or(|s| s.x != x || s.gone || (s.back.is_some() && rows > s.rows));
            if new {
                // The last cat is still going down when another comes up:
                // its lid shuts all the same.
                if let Some(old) = self.stray.take() {
                    self.clang(old.x);
                }
                self.stray = Some(Stray {
                    cat: self.next_stray(),
                    fence,
                    x,
                    rows,
                    top: 0.0,
                    back: None,
                    gone: false,
                    shown: 0.0,
                    there: true,
                    lift: Default::default(),
                    settle: 1.0,
                    at: now,
                });
            }
        }
        let Some(s) = &mut self.stray else {
            return;
        };
        match pop {
            Some((_, rows)) => {
                if rows < s.rows {
                    s.back.get_or_insert(now);
                }
                s.rows = rows;
                if s.back.is_none() {
                    s.top = s.top.max(Self::out_of(rows));
                }
            }
            None => {
                s.gone = true;
                s.back.get_or_insert(now);
            }
        }
        let dt = since(s.at);
        s.at = now;
        // How long it has been going down, after holding on at the top.
        let sinking = s.back.map(|t| since(t) - STRAY_HOLD).filter(|&t| t > 0.0);
        let goal = (s.top - sinking.unwrap_or(0.0) / STRAY_SINK).max(0.0);
        let ease = 1.0 - (-dt / STRAY_EASE).exp();
        s.shown += (goal - s.shown) * ease;
        // Gone once down: the lid comes to rest after it.
        let gone = sinking.is_some() && goal == 0.0 && s.shown < 0.02;
        if gone {
            s.shown = 0.0;
        }
        s.there = !gone;
        if gone {
            s.settle *= 1.0 - ease;
            if s.settle < LID_SHUT {
                // The lid is shut.
                let x = s.x;
                self.clang(x);
                self.stray = None;
            }
        } else {
            s.settle = 1.0;
        }
    }

    /// The lid of the bin the white cat's left pixel `x` is at clangs shut:
    /// not the same clang each time, heard from the side the bin is on.
    fn clang(&mut self, x: usize) {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 7;
        self.luck ^= self.luck << 17;
        // The white cat's middle, across the screen, from -1 (the left) to 1
        // (the right).
        let across = (x as f32 + WHITE_CAT_WIDTH as f32 / 2.0) / WIDTH as f32;
        let pan = (across * 2.0 - 1.0).clamp(-1.0, 1.0);
        self.heard.push(Effect::LidClang(
            ((self.luck >> 20) % 5) as u8,
            (pan * 100.0).round() as i8,
        ));
    }

    /// Which of `frames` shows a cat `out` of its bin.
    fn frame_at(out: f32, frames: usize) -> usize {
        ((out * (frames - 1) as f32).round() as usize).min(frames - 1)
    }

    /// Which cat comes out next: not the one before it, if it can be helped.
    fn next_stray(&mut self) -> usize {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 7;
        self.luck ^= self.luck << 17;
        let mut cat = (self.luck >> 16) as usize % self.strays.len();
        if Some(cat) == self.last_stray {
            cat = (cat + 1 + (self.luck >> 40) as usize % (self.strays.len() - 1))
                % self.strays.len();
        }
        self.last_stray = Some(cat);
        cat
    }

    /// The object now thrown from a window (see `Framebuffer::thrown`),
    /// as the game has turned it.
    pub(super) fn draw_thrown(
        &mut self,
        out: &mut [u8],
        view: &View,
        thrown: Option<ThrownObject>,
    ) {
        let Some(t) = thrown else {
            // It was in the air and is gone: it has landed.
            if let Some(last) = self.throwing.take() {
                self.heard.push(Effect::HitGround(last.pan));
            }
            return;
        };
        let across = (t.x as f32 + thrown::SIZE / 2.0) / WIDTH as f32;
        let pan = ((across * 2.0 - 1.0).clamp(-1.0, 1.0) * 100.0).round() as i8;
        match &mut self.throwing {
            None => {
                // One sound as it leaves, not the same each time: any of the
                // whooshes and tumbles, heard from the window's side.
                self.luck ^= self.luck << 13;
                self.luck ^= self.luck >> 7;
                self.luck ^= self.luck << 17;
                let pick = ((self.luck >> 20) % 5) as u8;
                self.heard.push(if pick < 3 {
                    Effect::Whoosh(pick, pan)
                } else {
                    Effect::Tumble(pick - 3, pan)
                });
                self.throwing = Some(Throw {
                    pan,
                    bounces: t.bounces,
                });
            }
            Some(throw) => {
                throw.pan = pan;
                if t.bounces != throw.bounces {
                    throw.bounces = t.bounces;
                    self.heard.push(Effect::HitCat(pan));
                }
            }
        }
        let Some(art) = self.thrown.get(t.shape) else {
            return;
        };
        let scale = thrown::SIZE * view.scale / art.size().width();
        let Some(p) = super::rasterise_turned(art, scale, false, t.angle) else {
            return;
        };
        let rows = thrown::ROWS.get(t.kind).copied().unwrap_or(thrown::SIZE);
        let (cx, cy) = (
            view.x(t.x as f32 + thrown::SIZE / 2.0),
            view.y(t.y as f32 + rows / 2.0),
        );
        super::blend(
            out,
            view.width,
            &p,
            (cx - p.width() as f32 / 2.0).round() as i32,
            (cy - p.height() as f32 / 2.0).round() as i32,
        );
    }

    /// How far out of the bin the cat is with `rows` of it showing.
    fn out_of(rows: usize) -> f32 {
        (rows.saturating_sub(1) as f32 / (WHITE_CAT_ROWS - 1.0)).min(1.0)
    }

    /// The lid sounds made since this was last asked.
    pub(super) fn take_heard(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.heard)
    }

    /// The bins' lids, and the stray cat in the one it came out of. The cat is
    /// held by the bin: nothing of it shows below the rim or beside the bin's
    /// sides. The lid stays on its head.
    fn draw_lids(&self, out: &mut [u8], view: &View, fence: u32, bins: &Bins) {
        // The same scale as the bins (their drawings are `BIN_ART_WIDTH` units
        // across): the lid's own size in its file is what it is drawn at.
        let scale = (BIN_RIGHT - BIN_LEFT) * view.scale / BIN_ART_WIDTH;
        // Bins' tiles overlap: only one of them holds the stray.
        let holder = self.stray.as_ref().and_then(|s| holding(&bins.at, s.x));
        for (n, &(x0, y0, height)) in bins.at.iter().enumerate() {
            let (_, resting, lid, rim, body) = self.bin_for(fence, n, height);
            let middle = x0 as f32 + (BIN_LEFT + BIN_RIGHT) / 2.0;
            let stray = self.stray.as_ref().filter(|_| holder == Some(n));
            // Some lean the one way, some the other.
            let flip = (n + fence as usize) % 3 == 1;
            // (Below the top by the rim's share of the drawing, if it has rubbish above it.)
            let rest = y0 as f32
                + resting.lid
                + rim * (drawn_height(height) as f32 - resting.body)
                - if rim > 0.0 { BINS_TALL_LID_UP } else { 0.0 };
            // The cat's rim is at the bin mouth's near edge.
            // (And lower, in the drawings with rubbish above their mouth.)
            let mouth = rim * (drawn_height(height) as f32 - resting.body);
            let rim = y0 as f32 + resting.body + STRAY_DEPTH + mouth;
            let mut cat = None;
            if let Some(stray) = stray.filter(|s| s.there) {
                let scaled = view.scale * STRAY_SCALE;
                // The sixteen frames are the cat coming up over the rim, its
                // paws hanging over it; going back down plays them backwards.
                let frames = &self.strays[stray.cat];
                let frame = Self::frame_at(stray.shown, frames.len());
                let hanging = (STRAY_PAWS * scaled).round() as i32;
                if let Some(p) = super::rasterise(&frames[frame], scaled, false) {
                    let left = (view.x(middle) - p.width() as f32 / 2.0).round() as i32;
                    // The art's ledge lies on the rim, its paws over the lip
                    // (the drawing has its own shading).
                    let above = p.height() as i32 - hanging;
                    let top = view.y(rim).round() as i32 - above;
                    super::blend(out, view.width, &p, left, top);
                    let head = (
                        (STRAY_HEAD_HALF * view.scale).round() as i32,
                        (STRAY_LID_ON_HEAD * view.scale).round() as i32,
                    );
                    cat = Some((p, (left, top), head));
                }
            }
            // Closed, or lying on the cat: on its paws first, then its head.
            let settle = stray.map_or(0.0, |s| s.settle);
            let tilt = resting.tilt + (STRAY_LID_TILT - resting.tilt) * settle;
            let degrees = if flip { -tilt } else { tilt };
            if let Some(p) = super::rasterise_turned(&self.lids[lid], scale * body, flip, degrees) {
                let half = p.width() as f32 / 2.0;
                let at = (
                    (view.x(middle) - half).round() as i32,
                    (view.y(rest) - half).round() as i32,
                );
                let lift = match (&cat, stray) {
                    (Some((c, corner, head)), Some(s)) => {
                        let lift = rest_on(&p, at, c, *corner, *head);
                        s.lift.set(lift as f32 / view.scale);
                        lift
                    }
                    // Nothing under it any more: down it comes.
                    (None, Some(s)) => (s.lift.get() * s.settle * view.scale).round() as i32,
                    _ => 0,
                };
                super::blend(out, view.width, &p, at.0, at.1 - lift);
            }
        }
    }

    /// Mark the pixels of the bins where `vram` still shows them as drawn.
    fn find_bins(&mut self, vram: &[u8], bins: &Bins) {
        for &(x0, y0, height) in &bins.at {
            // The original's rows, and any more the drawing reaches down.
            for y in y0..(y0 + height.max(drawn_height(height))).min(HEIGHT) {
                for x in x0..(x0 + BIN_TILE_WIDTH).min(WIDTH) {
                    if pixel(vram, x, y) == pixel(&bins.image[..], x, y) {
                        self.mask[y * WIDTH + x] = true;
                    }
                }
            }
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

    /// The litter of fence `fence` at `view`'s scale, each piece with its top
    /// left corner (world units): in place of the game's `dirt`, and
    /// `EXTRA_LITTER` more on the pavement clear of those and of the `bins`.
    fn litter_for(
        &mut self,
        view: &View,
        fence: u32,
        dirt: &[SceneRect],
        bins: Option<&Bins>,
    ) -> Option<&Vec<Strewn>> {
        let key = (
            view.key(),
            fence,
            dirt.len(),
            bins.map_or(0, |b| b.at.len()),
        );
        if !matches!(&self.litter_raster, Some((k, _)) if *k == key) {
            let mut all = Vec::new();
            let mut used = vec![false; self.litter.len()];
            for (i, d) in dirt.iter().enumerate() {
                let n = self.litter.len();
                let piece =
                    (super::fence::jitter(fence ^ 0xD1A7, i as u32) * n as f32) as usize % n;
                used[piece] = true;
                let size = self.litter[piece].size();
                // As big as on the title (the game's own pieces are much
                // smaller), standing where the game's piece does.
                let scale = super::title::LITTER_SCALE * self.fence.scale(view.scale) / view.scale;
                let (w, h) = (size.width() * scale, size.height() * scale);
                let x = d.x as f32 + d.w as f32 / 2.0 - w / 2.0;
                let y = (d.y + d.h) as f32 - h;
                if let Some(p) = super::rasterise(&self.litter[piece], scale * view.scale, false) {
                    all.push((x, y, p));
                }
            }
            if let Some(bins) = bins {
                self.strew_more(view, fence, bins, used, &mut all);
            }
            self.litter_raster = Some((key, all));
        }
        self.litter_raster.as_ref().map(|(_, l)| l)
    }

    /// Add `EXTRA_LITTER` pieces to `all`, if there is room for them, none of
    /// them one of the `used`.
    fn strew_more(
        &self,
        view: &View,
        fence: u32,
        bins: &Bins,
        mut used: Vec<bool>,
        all: &mut Vec<Strewn>,
    ) {
        let scale = super::title::LITTER_SCALE * self.fence.scale(view.scale) / view.scale;
        let n = self.litter.len();
        let wanted = all.len() + EXTRA_LITTER;
        let mut draws = 0..;
        let mut next = || super::fence::jitter(fence ^ 0x11_77_E5, draws.next().expect("endless"));
        for _ in 0..EXTRA_LITTER * 30 {
            if all.len() >= wanted {
                break;
            }
            let piece = (next() * n as f32) as usize % n;
            let size = self.litter[piece].size();
            let (w, h) = (size.width() * scale, size.height() * scale);
            let x = next() * (WIDTH as f32 - w);
            let bottom =
                EXTRA_LITTER_GROUND.0 + next() * (EXTRA_LITTER_GROUND.1 - EXTRA_LITTER_GROUND.0);
            let y = bottom - h;
            let on_litter = all.iter().any(|(ox, oy, p)| {
                let (ow, oh) = (
                    p.width() as f32 / view.scale,
                    p.height() as f32 / view.scale,
                );
                x < ox + ow + 1.0 && *ox < x + w + 1.0 && y < oy + oh && *oy < bottom
            });
            let on_bin = bins.at.iter().any(|&(bx, by, height)| {
                let bx = bx as f32;
                x < bx + BIN_RIGHT
                    && bx + BIN_LEFT < x + w
                    && y < (by + drawn_height(height)) as f32
            });
            if used[piece] || on_litter || on_bin {
                continue;
            }
            if let Some(p) = super::rasterise(&self.litter[piece], scale * view.scale, next() < 0.5)
            {
                used[piece] = true;
                all.push((x, y, p));
            }
        }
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
                // What is drawn on the fence carries plain fence colour
                // with it, which doesn't show on the original's but would
                // on ours: that is fence too.
                let now = pixel(vram, x, y);
                if now == pixel(image, x, y) || now == FENCE_COLOUR {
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
        (bins, pop): (Option<&Bins>, Option<(usize, usize)>),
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
        // The game's flat ground, all of it: the modern pavement is there.
        let pavement = pixel(vram, 0, HEIGHT - 1);
        for y in FENCE_BOTTOM as usize..HEIGHT {
            for x in 0..WIDTH {
                if pixel(vram, x, y) == pavement {
                    self.mask[y * WIDTH + x] = true;
                }
            }
        }
        // The game's litter: its own place (what passes in front stays).
        if self.litter_for(view, fence.0, dirt, bins).is_none() {
            return false;
        }
        for d in dirt {
            for y in d.y as usize..((d.y + d.h) as usize).min(HEIGHT) {
                for x in d.x as usize..((d.x + d.w) as usize).min(WIDTH) {
                    self.mask[y * WIDTH + x] = true;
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
        if let Some(bins) = bins {
            self.find_bins(vram, bins);
        }
        self.score.find(vram, &mut self.mask);
        if self.wall(view).is_none()
            || self.window_steps(view).is_none()
            || self.badge_art(view).is_none()
            || self.fence_layer(view, fence.0, vram, fence.1).is_none()
        {
            return false;
        }
        self.follow_stray(fence.0, pop, Instant::now());
        self.floor.prepare(view, fence.0);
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
            bins.map(|b| b.at.clone()),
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
            if let Some(p) = self.floor.picture() {
                super::blend(
                    &mut base,
                    view.width,
                    p,
                    view.x(0.0).round() as i32,
                    view.y(self.floor.top()).round() as i32,
                );
            }
            if let Some(bins) = bins {
                for (n, &(x0, y0, height)) in bins.at.iter().enumerate() {
                    let (art, resting, ..) = self.bin_for(fence.0, n, height);
                    // The drawing stretched to the box of the original's bin:
                    // the cat stands where it did.
                    let (left, up) = (x0 as f32 + BIN_LEFT, y0 as f32 + resting.body);
                    let size = art.size();
                    let w_px = (BIN_RIGHT - BIN_LEFT) * view.scale;
                    let h_px = (drawn_height(height) as f32 - resting.body) * view.scale;
                    if let Some(p) =
                        super::rasterise_stretched(art, w_px / size.width(), h_px / size.height())
                    {
                        super::blend(
                            &mut base,
                            view.width,
                            &p,
                            view.x(left).round() as i32,
                            view.y(up).round() as i32,
                        );
                    }
                }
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
        if let Some(bins) = bins {
            self.draw_lids(out, view, fence.0, bins);
        }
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

/// The rows a bin is drawn over, the original's being `height`.
fn drawn_height(height: usize) -> usize {
    let feet = if height > BIN_SHORT_HEIGHT {
        BIN_TALL_FEET
    } else {
        BIN_SHORT_FEET
    };
    height.saturating_add_signed(feet)
}

/// The drawings `svgs`, their pictures counted as `kind` in the cache.
fn parse_as(svgs: &[&str], kind: &'static str) -> Vec<super::Art> {
    let options = usvg::Options::default();
    svgs.iter()
        .map(|svg| {
            super::Art::parse(svg, &options)
                .unwrap_or_else(|e| panic!("{kind} doesn't parse: {e}"))
                .of(kind)
        })
        .collect()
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

    #[test]
    fn one_bin_holds_the_stray() {
        let bins = [(40, 140, 40), (72, 140, 40), (160, 140, 40)];
        // In both of the first two bins' tiles.
        assert_eq!(holding(&bins, 76), Some(1));
        assert_eq!(holding(&bins, 50), Some(0));
        assert_eq!(holding(&bins, 130), None);
    }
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
    fn strays_linger_and_the_lid_settles_after_them() {
        let mut a = Alley::new(Arc::new(Fence::new()));
        let start = Instant::now();
        let mut ms = 0;
        let mut step = |a: &mut Alley, pop, times| {
            for _ in 0..times {
                ms += 10;
                a.follow_stray(0, pop, start + std::time::Duration::from_millis(ms));
            }
        };
        step(&mut a, Some((42, 13)), 40);
        // Still up for a while after the game's cat has gone.
        step(&mut a, None, 40);
        assert!(a.stray.as_ref().unwrap().shown > 0.9);
        // Down, and the lid after it.
        step(&mut a, None, 200);
        assert!(a.stray.is_none());
    }

    #[test]
    fn a_lid_rests_on_what_is_under_it() {
        let block = |w, h| {
            let mut p = Pixmap::new(w, h).unwrap();
            p.fill(resvg::tiny_skia::Color::WHITE);
            p
        };
        let (lid, paw) = (block(10, 4), block(2, 6));
        // The lid's bottom is at row 14; the paw's top at row 11.
        assert_eq!(rest_on(&lid, (0, 10), &paw, (4, 11), (0, 0)), 3);
        // As a head, it takes the lid down over it.
        assert_eq!(rest_on(&lid, (0, 10), &paw, (4, 11), (1, 2)), 1);
        // Clear of it, or beside it: the lid stays.
        assert_eq!(rest_on(&lid, (0, 10), &paw, (4, 20), (0, 0)), 0);
        assert_eq!(rest_on(&lid, (0, 10), &paw, (40, 0), (0, 0)), 0);
    }

    #[test]
    fn plain_fence_colour_on_a_mark_is_fence() {
        let mut a = Alley::new(Arc::new(Fence::new()));
        let mut image = vec![0u8; FRAMEBUFFER_SIZE];
        let y = FENCE_ROWS.start + 4;
        // The fence has black marks at 8 and 9; a thing covers them, white
        // at 9 and plain fence colour at 8.
        set(&mut image, 7, y, FENCE_COLOUR);
        let mut vram = image.clone();
        set(&mut vram, 8, y, FENCE_COLOUR);
        set(&mut vram, 9, y, 3);
        a.find_fence(&vram, &image);
        assert!(a.mask[y * WIDTH + 7] && a.mask[y * WIDTH + 8]);
        assert!(!a.mask[y * WIDTH + 9], "the thing itself");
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
            (None, None),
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
