//! The pool (inside the fishbowl) in the modern look, drawn from what the
//! game says is in it: water and light shafts (the drawn sheets of four frames, melting into
//! one another), the fish and eels, and
//! the cat swimming, drowning or shocked. The original's water darkens in
//! other colours as the air runs out; the modern water is tinted likewise.
//! None of the original screen is shown (its text is lettered over this).

use std::time::{Duration, Instant};

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use resvg::usvg;

use super::{Art, View};
use crate::cga::cga_emu::HEIGHT;
use crate::scene::{PoolScene, SwimCat};

macro_rules! set {
    ($($n:literal),*) => {
        &[$(include_str!(concat!("../../assets/modern/pool/", $n, ".svg"))),*]
    };
}
const CAT_UP: &[&str] = set!(
    "cat_up_1", "cat_up_2", "cat_up_3", "cat_up_4", "cat_up_5", "cat_up_6", "cat_up_7"
);
const CAT_SIDE: &[&str] = set!(
    "cat_side_1",
    "cat_side_2",
    "cat_side_3",
    "cat_side_4",
    "cat_side_5",
    "cat_side_6",
    "cat_side_7",
    "cat_side_8",
    "cat_side_9"
);
const ZAP_UP: &[&str] = set!("cat_zap_up_1");
const ZAP_SIDE: &[&str] = set!("cat_zap_side_1");
const FISH: [&[&str]; 3] = [
    set!("fish_pink_1", "fish_pink_2", "fish_pink_3", "fish_pink_4"),
    set!("clownfish_1", "clownfish_2", "clownfish_3", "clownfish_4"),
    set!("angelfish_1", "angelfish_2", "angelfish_3", "angelfish_4"),
];
const EEL: &[&str] = set!("eel_1", "eel_2", "eel_3");
const EEL_ZAP: &[&str] = set!("eel_zap_1", "eel_zap_2");
/// The water and the light shafts through it, each a sheet of four frames.
const WATER: &str = include_str!("../../assets/modern/pool/water.svg");
const GODRAYS: &str = include_str!("../../assets/modern/pool/godrays.svg");

/// World units per unit of each drawing's page.
const CAT_SIZE: f32 = 0.32;
const FISH_SIZE: f32 = 0.22;
const EEL_SIZE: f32 = 0.26;
/// The row of the water's surface.
const SURFACE: f32 = 7.0;
/// How far the swimming cat turns (degrees) to go up or down, and how long
/// (s) it takes to.
const TILT: f32 = 35.0;
const TURN: f32 = 0.12;
/// The seconds each frame of the water and of the light lasts; they melt
/// into one another.
/// How far (world units) the water's bands are smoothed into one another;
/// its surface, at the top, stays sharp.
const WATER_SMOOTH: f32 = 1.6;
/// The light is drawn at this many pixels to a world unit, whatever the view.
const RAYS_SCALE: f32 = 1.0;
/// Light below this row (world units) is drawn over what swims; above it, under
/// it, so the bright surface does not veil the cat as it comes in.
const LIGHT_OVER: f32 = 26.0;
const WATER_FRAME: f32 = 0.55;
const RAYS_FRAME: f32 = 0.5;
/// The light sways this far (world units) either way, once in `RAYS_SWAY` s.
const RAYS_REACH: f32 = 3.0;
/// How much of the water's colour is over what swims in it, near the surface
/// and at the bottom.
const WET: f32 = 0.12;
const WET_DEEP: f32 = 0.4;
const RAYS_SWAY: f32 = 9.0;
/// Frames a second.
const SWIM_SIDE_FPS: f32 = 14.0;
const SWIM_UP_FPS: f32 = 9.0;
const TREAD_FPS: f32 = 4.0;
const FISH_FPS: f32 = 5.0;
const EEL_FPS: f32 = 6.0;
/// A fish's tail sways it this far either way (degrees).
const SWAY: f32 = 4.0;
/// Things ease to where the game has them over about this long (s); further
/// than `JUMPED` away they go there at once.
const EASE: f32 = 0.06;
const JUMPED: f32 = 24.0;
/// A bubble leaves the cat this often (s), and rises this fast (rows a
/// second).
const BUBBLE_EVERY: f32 = 0.7;
const GASP_EVERY: f32 = 0.12;
const BUBBLE_RISE: f32 = 22.0;
/// Not drawn for this long, the pool starts afresh.
const FORGOTTEN: Duration = Duration::from_millis(500);

/// A bubble: where it left from (world units), when, and its radius.
struct Bubble {
    from: (f32, f32),
    born: Instant,
    radius: f32,
}

/// The frames of the water and of the light for one view (its key and
/// canvas size).
type Frames = ((u32, u32, u32), Vec<Pixmap>, Vec<Pixmap>);

pub(super) struct Pool {
    cat_up: Vec<Art>,
    cat_side: Vec<Art>,
    zap_up: Vec<Art>,
    zap_side: Vec<Art>,
    fish: Vec<Vec<Art>>,
    eel: Vec<Art>,
    eel_zap: Vec<Art>,
    water: Art,
    godrays: Art,
    /// The frames of each, drawn for one view (its key and canvas size).
    frames: Option<Frames>,
    /// Where each swimmer, and the cat, are shown.
    shown: [Option<(f32, f32)>; 24],
    cat: Option<(f32, f32)>,
    /// How far through its strokes the cat is, in frames: across, and up.
    stroke: (f32, f32),
    /// How far the cat is turned (degrees): nose down as it swims down.
    angle: f32,
    bubbles: Vec<Bubble>,
    bubbled: Instant,
    /// When it was first and last drawn.
    since: Instant,
    seen: Option<Instant>,
    blown: u32,
}

fn parse(svgs: &[&str]) -> Vec<Art> {
    let options = usvg::Options::default();
    svgs.iter()
        .map(|svg| {
            super::Art::parse(svg, &options)
                .unwrap_or_else(|e| panic!("a pool drawing doesn't parse: {e}"))
        })
        .collect()
}

/// `at` moved towards `to` over `dt` seconds.
fn ease(at: Option<(f32, f32)>, to: (f32, f32), dt: f32) -> (f32, f32) {
    match at {
        Some((x, y)) if (to.0 - x).abs() + (to.1 - y).abs() < JUMPED => {
            let k = 1.0 - (-dt / EASE).exp();
            (x + (to.0 - x) * k, y + (to.1 - y) * k)
        }
        _ => to,
    }
}

impl Pool {
    pub(super) fn new() -> Self {
        let now = Instant::now();
        Self {
            cat_up: parse(CAT_UP),
            cat_side: parse(CAT_SIDE),
            zap_up: parse(ZAP_UP),
            zap_side: parse(ZAP_SIDE),
            fish: FISH.iter().map(|f| parse(f)).collect(),
            eel: parse(EEL),
            eel_zap: parse(EEL_ZAP),
            water: parse(&[WATER]).remove(0),
            godrays: parse(&[GODRAYS]).remove(0),
            frames: None,
            shown: [None; 24],
            cat: None,
            angle: 0.0,
            stroke: (0.0, 0.0),
            bubbles: Vec::new(),
            bubbled: now,
            since: now,
            seen: None,
            blown: 0,
        }
    }

    /// Everything in the water moves: keep drawing while it is shown.
    pub(super) fn animating(&self) -> bool {
        self.seen.is_some_and(|t| t.elapsed() < FORGOTTEN)
    }

    /// Draw `pool` over the whole canvas, `background` being the colour the
    /// game has set (its air warning, and the flashing of a shock).
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        pool: &PoolScene,
        background: u8,
        now: Instant,
    ) {
        let dt = match self.seen {
            Some(t) if now.duration_since(t) < FORGOTTEN => now.duration_since(t).as_secs_f32(),
            _ => {
                self.since = now;
                self.shown = [None; 24];
                self.cat = None;
                self.bubbles.clear();
                0.0
            }
        };
        self.seen = Some(now);
        let t = now.duration_since(self.since).as_secs_f32();
        self.draw_water(out, view, (background, pool.shock), t);
        self.draw_light(out, view, t, false);
        self.draw_swimmers(out, view, pool, (t, dt));
        self.draw_cat(out, view, pool, (t, dt), now);
        self.draw_light(out, view, t, true);
        self.draw_bubbles(out, view, now);
    }

    /// The light shafts: the part above `LIGHT_OVER` under what swims, the
    /// rest (`over`) on top of it.
    fn draw_light(&self, out: &mut [u8], view: &View, t: f32, over: bool) {
        let Some((_, _, rays)) = &self.frames else {
            return;
        };
        let at = (view.x(0.0).round() as i32, view.y(0.0).round() as i32);
        let sway = (t * std::f32::consts::TAU / RAYS_SWAY).sin() * RAYS_REACH * view.scale;
        let split = view.y(LIGHT_OVER).round() as i32;
        let rows = if over { (split, i32::MAX) } else { (0, split) };
        lay(
            out,
            view.width,
            rays,
            t / RAYS_FRAME + 0.5,
            (at.0 + sway.round() as i32, at.1),
            rows,
        );
    }

    fn draw_water(&mut self, out: &mut [u8], view: &View, (background, shock): (u8, bool), t: f32) {
        let key = (view.key(), view.width, view.height);
        if !matches!(&self.frames, Some((k, ..)) if *k == key) {
            // A frame is a quarter of the sheet, a whole world.
            let scale = view.scale / 2.0;
            let frames = |art: &Art, finish: (&str, fn(&mut Pixmap, f32))| -> Vec<Pixmap> {
                (0..4)
                    .filter_map(|n| super::rasterise_frame(art, scale, n, finish))
                    .collect()
            };
            // The light is soft and costly to draw (its filters): drawn small,
            // its thin gaps closed, and then spread over the canvas.
            let rays: Vec<Pixmap> = (0..4)
                .filter_map(|n| {
                    super::rasterise_frame(
                        &self.godrays,
                        RAYS_SCALE / 2.0,
                        n,
                        ("closed", close_gaps),
                    )
                })
                .filter_map(|small| {
                    let (w, h) = ((640.0 * scale).ceil() as u32, (400.0 * scale).ceil() as u32);
                    let mut big = Pixmap::new(w, h)?;
                    let paint = PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..PixmapPaint::default()
                    };
                    let k = Transform::from_scale(
                        w as f32 / small.width() as f32,
                        h as f32 / small.height() as f32,
                    );
                    big.draw_pixmap(0, 0, small.as_ref(), &paint, k, None);
                    Some(big)
                })
                .collect();
            self.frames = Some((key, frames(&self.water, ("smooth", smooth_water)), rays));
        }
        let Some((_, water, _)) = &self.frames else {
            return;
        };
        for px in out.chunks_exact_mut(4) {
            px.copy_from_slice(&[0, 0, 0, 255]);
        }
        let at = (view.x(0.0).round() as i32, view.y(0.0).round() as i32);
        lay(out, view.width, water, t / WATER_FRAME, at, (0, i32::MAX));
        // The warning over the water, as the original recolours its screen.
        let tint: Option<([f32; 3], f32)> = match (shock, background) {
            (true, 15) => Some(([235.0, 250.0, 255.0], 0.55)),
            (true, _) => None,
            (false, 1) => Some(([20.0, 30.0, 150.0], 0.3)),
            (false, 5) => Some(([140.0, 30.0, 150.0], 0.4)),
            (false, 4) => Some(([170.0, 20.0, 20.0], 0.45)),
            _ => None,
        };
        if let Some((colour, a)) = tint {
            for px in out.chunks_exact_mut(4) {
                for (c, t) in px[..3].iter_mut().zip(colour) {
                    *c = (f32::from(*c) * (1.0 - a) + t * a) as u8;
                }
            }
        }
    }

    fn draw_swimmers(
        &mut self,
        out: &mut [u8],
        view: &View,
        pool: &PoolScene,
        (t, dt): (f32, f32),
    ) {
        let mut present = [false; 24];
        for s in &pool.swimmers {
            let i = s.index % present.len();
            present[i] = true;
            // The middle of the original's sprite: 8 by 6 a fish, 16 by 2
            // an eel.
            let (hw, hh) = if s.eel { (8.0, 1.0) } else { (4.0, 3.0) };
            let to = (s.x as f32 + hw, s.y as f32 + hh);
            let (x, y) = ease(self.shown[i], to, dt);
            self.shown[i] = Some((x, y));
            // Each at its own point of its swimming.
            let own = i as f32 * 0.37;
            let shocking = s.eel && pool.shock && (x - pool.cat.x as f32 - 12.0).abs() < 28.0 && {
                (y - pool.cat.y as f32 - 7.0).abs() < 18.0
            };
            let (art, size) = if shocking {
                (&self.eel_zap[frame(t * 12.0, self.eel_zap.len())], EEL_SIZE)
            } else if s.eel {
                // There and back: its third drawing leads into its second.
                let order = [0, 1, 2, 1];
                (&self.eel[order[frame((t + own) * EEL_FPS, 4)]], EEL_SIZE)
            } else {
                let frames = &self.fish[i % self.fish.len()];
                (
                    &frames[frame((t + own) * FISH_FPS, frames.len())],
                    FISH_SIZE,
                )
            };
            let (sway, bob) = if s.eel {
                (0.0, 0.0)
            } else {
                let beat = (t + own) * 9.0;
                (beat.sin().round() * SWAY, (beat * 0.5).sin() * 0.5)
            };
            let degrees = if s.left { -sway } else { sway };
            if let Some(p) = super::rasterise_turned(art, size * view.scale, s.left, degrees) {
                put(out, view, &wet(&p, y + bob), (x, y + bob));
            }
        }
        for (shown, present) in self.shown.iter_mut().zip(present) {
            if !present {
                *shown = None;
            }
        }
    }

    fn draw_cat(
        &mut self,
        out: &mut [u8],
        view: &View,
        pool: &PoolScene,
        (t, dt): (f32, f32),
        now: Instant,
    ) {
        let cat: SwimCat = pool.cat;
        let to = (
            cat.x as f32 + cat.width as f32 / 2.0,
            cat.y as f32 + cat.height as f32 / 2.0,
        );
        let (x, y) = ease(self.cat, to, dt);
        self.cat = Some((x, y));
        // Its strokes go on from where they were, quicker as it swims.
        let up_pace = if cat.still || cat.drowning {
            TREAD_FPS
        } else {
            SWIM_UP_FPS
        };
        self.stroke.0 += dt * SWIM_SIDE_FPS;
        self.stroke.1 += dt * up_pace;
        let sideways = cat.sideways && !cat.drowning;
        let art = if pool.shock {
            if sideways {
                &self.zap_side[0]
            } else {
                &self.zap_up[0]
            }
        } else if sideways {
            &self.cat_side[frame(self.stroke.0, self.cat_side.len())]
        } else {
            &self.cat_up[frame(self.stroke.1, self.cat_up.len())]
        };
        let flip = sideways && cat.left;
        // Nose down as it swims down (and up as it swims up); head first
        // when it dives straight down.
        let down = f32::from(cat.vertical);
        let target = if pool.shock || cat.drowning {
            0.0
        } else if sideways {
            down * TILT * if cat.left { -1.0 } else { 1.0 }
        } else if cat.vertical > 0 {
            180.0
        } else {
            0.0
        };
        let k = 1.0 - (-dt / TURN).exp();
        self.angle += (target - self.angle) * k;
        // In steps, so each angle is drawn (and kept) once.
        let degrees = (self.angle / 5.0).round() * 5.0;
        let scale = CAT_SIZE * view.scale;
        let draw = |art: &Art| {
            if degrees == 0.0 {
                super::rasterise(art, scale, flip)
            } else {
                super::rasterise_turned(art, scale, flip, degrees)
            }
        };
        let Some(p) = draw(art) else {
            return;
        };
        // All of it on the screen, though it swims at the very top of it.
        let half = art.size().height() * CAT_SIZE / 2.0;
        let y = y.clamp(half, HEIGHT as f32 - half);
        let shake = if pool.shock {
            ((t * 30.0) as u32 % 2) as f32 - 0.5
        } else {
            0.0
        };
        // A faint light round the black cat, or the deep water swallows it.
        if !pool.shock {
            let rim = rim(&p);
            let by = 0.5;
            for (dx, dy) in [(-by, 0.0), (by, 0.0), (0.0, -by), (0.0, by)] {
                put(out, view, &rim, (x + dx, y + dy));
            }
        }
        put(out, view, &wet(&p, y), (x + shake, y));
        // Its breath: now and then a bubble, many as it drowns.
        let every = if cat.drowning {
            GASP_EVERY
        } else {
            BUBBLE_EVERY
        };
        if !pool.shock
            && y > SURFACE + 6.0
            && now.duration_since(self.bubbled).as_secs_f32() > every
        {
            self.bubbled = now;
            self.blown = self.blown.wrapping_add(1);
            let side = if flip { -1.0 } else { 1.0 };
            let ahead = if sideways { 9.0 } else { 3.0 };
            self.bubbles.push(Bubble {
                from: (x + side * ahead, y - if sideways { 3.0 } else { 9.0 }),
                born: now,
                radius: 0.9 + 0.5 * super::fence::jitter(self.blown, 7),
            });
        }
    }

    fn draw_bubbles(&mut self, out: &mut [u8], view: &View, now: Instant) {
        let at = |b: &Bubble| {
            let age = now.duration_since(b.born).as_secs_f32();
            (
                b.from.0 + (age * 5.0).sin() * 1.2,
                b.from.1 - age * BUBBLE_RISE,
            )
        };
        self.bubbles.retain(|b| at(b).1 > SURFACE + 2.0);
        for b in &self.bubbles {
            let (x, y) = at(b);
            ring(out, view, (view.x(x), view.y(y)), b.radius * view.scale);
        }
    }
}

/// `p` seen through the water at row `y` (world units): tinted towards the
/// water's colour, a little near the surface and more the deeper it is.
fn wet(p: &Pixmap, y: f32) -> Pixmap {
    let depth = ((y - SURFACE) / (HEIGHT as f32 - SURFACE)).clamp(0.0, 1.0);
    let water = [
        40.0 - 30.0 * depth,
        170.0 - 60.0 * depth,
        175.0 - 45.0 * depth,
    ];
    let k = WET + (WET_DEEP - WET) * depth;
    let mut out = p.clone();
    for px in out.data_mut().chunks_exact_mut(4) {
        // Premultiplied: the water's share is only as strong as the alpha.
        let a = f32::from(px[3]) / 255.0;
        for (c, w) in px[..3].iter_mut().zip(water) {
            *c = (f32::from(*c) * (1.0 - k) + w * a * k) as u8;
        }
    }
    out
}

/// Blend `p` onto `out` with its middle at `at` (world units).
fn put(out: &mut [u8], view: &View, p: &Pixmap, at: (f32, f32)) {
    super::blend(
        out,
        view.width,
        p,
        (view.x(at.0) - p.width() as f32 / 2.0).round() as i32,
        (view.y(at.1) - p.height() as f32 / 2.0).round() as i32,
    );
}

/// `p`'s shape in a pale light, faint: laid a little off each side of it, it
/// rims it.
fn rim(p: &Pixmap) -> Pixmap {
    let mut out = p.clone();
    for px in out.data_mut().chunks_exact_mut(4) {
        // Premultiplied: each colour a share of the alpha.
        let a = f32::from(px[3]) * 0.3;
        px.copy_from_slice(&[(a * 0.5) as u8, (a * 0.85) as u8, (a * 0.9) as u8, a as u8]);
    }
    out
}

/// A bubble's rim of `radius` pixels about `centre`.
fn ring(out: &mut [u8], view: &View, centre: (f32, f32), radius: f32) {
    let (w, h) = (view.width as i32, view.height as i32);
    let edge = (radius * 0.22).max(0.8);
    let reach = (radius + 1.0).ceil() as i32;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (x, y) = (centre.0 as i32 + dx, centre.1 as i32 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let d = (x as f32 + 0.5 - centre.0).hypot(y as f32 + 0.5 - centre.1);
            let a = (1.0 - (d - radius).abs() / edge).clamp(0.0, 1.0) * 0.8;
            let px = &mut out[((y * w + x) * 4) as usize..][..3];
            for c in px {
                *c = (f32::from(*c) * (1.0 - a) + 225.0 * a) as u8;
            }
        }
    }
}

/// `count` pixels of `p`'s data from pixel `first`.
fn strip(p: &Pixmap, first: usize, count: usize) -> &[u8] {
    &p.data()[first * 4..(first + count) * 4]
}

/// The frames `frames` (looping) at time `time`, counted in frames, laid
/// over `out` (`width` pixels across) with their top left at `at`, melting
/// from each frame into the next.
fn lay(
    out: &mut [u8],
    width: u32,
    frames: &[Pixmap],
    time: f32,
    at: (i32, i32),
    rows_arg: (i32, i32),
) {
    if frames.is_empty() {
        return;
    }
    let n = time.floor();
    // Smoothly, not at a steady pace, so each frame lingers a little.
    let mix = time - n;
    let mix = mix * mix * (3.0 - 2.0 * mix);
    let n = n as i64 as usize;
    let a = &frames[n % frames.len()];
    let b = &frames[(n + 1) % frames.len()];
    // Fixed point, 0..=256.
    let m = (mix * 256.0) as u32;
    let (w, h) = (a.width() as i32, a.height() as i32);
    let width = width as i32;
    let rows = out.len() as i32 / 4 / width;
    let clip = rows_arg;
    // The columns of the frame on the canvas.
    let (from, to) = ((-at.0).max(0), (width - at.0).min(w));
    if from >= to {
        return;
    }
    for y in 0..h {
        let oy = at.1 + y;
        if oy < 0 || oy >= rows || oy < clip.0 || oy >= clip.1 {
            continue;
        }
        let o = ((oy * width + at.0 + from) * 4) as usize;
        let dest = &mut out[o..o + ((to - from) * 4) as usize];
        for ((d, a), b) in dest
            .chunks_exact_mut(4)
            .zip(strip(a, (y * w + from) as usize, (to - from) as usize).chunks_exact(4))
            .zip(strip(b, (y * w + from) as usize, (to - from) as usize).chunks_exact(4))
        {
            let blend = |a: u8, b: u8| (u32::from(a) * (256 - m) + u32::from(b) * m) >> 8;
            let keep = 256 - blend(a[3], b[3]).min(256);
            for c in 0..3 {
                d[c] = (blend(a[c], b[c]) + ((u32::from(d[c]) * keep) >> 8)).min(255) as u8;
            }
        }
    }
}

/// `p` with its flat bands of colour smoothed into one another, by a blur of
/// about `WATER_SMOOTH` world units (`scale` pixels each). The top of the
/// picture, the water's surface, is left sharp; it melts into the smoothed
/// water below it.
fn smooth_water(p: &mut Pixmap, scale: f32) {
    let sigma = WATER_SMOOTH * scale;
    let (w, h) = (p.width() as usize, p.height() as usize);
    if w < 4 || h < 4 || sigma < 0.5 {
        return;
    }
    let sharp = p.data().to_vec();
    // Three boxes make a bell: each of this width.
    let radius = ((sigma * 1.2).round() as usize).max(1);
    let data = p.data_mut();
    for _ in 0..3 {
        blur_rows(data, w, h, radius);
        blur_columns(data, w, h, radius);
    }
    let (from, to) = (h as f32 * 0.22, h as f32 * 0.32);
    for (y, row) in data.chunks_exact_mut(w * 4).enumerate() {
        let keep = (1.0 - (y as f32 - from) / (to - from)).clamp(0.0, 1.0);
        if keep == 0.0 {
            break;
        }
        let was = &sharp[y * w * 4..][..w * 4];
        for (d, s) in row.iter_mut().zip(was) {
            *d = (f32::from(*d) + (f32::from(*s) - f32::from(*d)) * keep) as u8;
        }
    }
}

/// One box blur of `radius` along the rows, the picture's edges repeated.
fn blur_rows(data: &mut [u8], w: usize, h: usize, radius: usize) {
    let span = (2 * radius + 1) as u32;
    for y in 0..h {
        let row = &mut data[y * w * 4..(y + 1) * w * 4];
        let line = row.to_vec();
        let at = |x: isize| -> usize { x.clamp(0, w as isize - 1) as usize * 4 };
        for c in 0..4 {
            let mut sum: u32 = (-(radius as isize)..=radius as isize)
                .map(|dx| u32::from(line[at(dx) + c]))
                .sum();
            for x in 0..w as isize {
                row[x as usize * 4 + c] = (sum / span) as u8;
                sum += u32::from(line[at(x + radius as isize + 1) + c]);
                sum -= u32::from(line[at(x - radius as isize) + c]);
            }
        }
    }
}

/// The same down the columns, a row at a time.
fn blur_columns(data: &mut [u8], w: usize, h: usize, radius: usize) {
    let span = (2 * radius + 1) as u32;
    let stride = w * 4;
    let row_at = |y: isize| -> usize { y.clamp(0, h as isize - 1) as usize * stride };
    let source = data.to_vec();
    let mut sum = vec![0u32; stride];
    for dy in -(radius as isize)..=radius as isize {
        for (s, v) in sum.iter_mut().zip(&source[row_at(dy)..][..stride]) {
            *s += u32::from(*v);
        }
    }
    for y in 0..h as isize {
        let out = &mut data[y as usize * stride..][..stride];
        for (o, s) in out.iter_mut().zip(&sum) {
            *o = (s / span) as u8;
        }
        let (add, drop) = (
            &source[row_at(y + radius as isize + 1)..][..stride],
            &source[row_at(y - radius as isize)..][..stride],
        );
        for ((s, a), d) in sum.iter_mut().zip(add).zip(drop) {
            *s = *s + u32::from(*a) - u32::from(*d);
        }
    }
}

/// The drawing a cycle of `len` is at, `pos` frames from its start.
fn frame(pos: f32, len: usize) -> usize {
    pos.max(0.0).floor() as usize % len
}

/// `p`, one of the light's frames, with the thin gaps between its layers
/// closed: they show as lines. (Each value grows to the largest near it, then
/// shrinks to the smallest.) `scale` is the pixels to a world unit.
fn close_gaps(p: &mut Pixmap, _scale: f32) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let mut plane = vec![0u8; w * h];
    for c in 0..4 {
        for (v, px) in plane.iter_mut().zip(p.data().chunks_exact(4)) {
            *v = px[c];
        }
        for grow in [true, false] {
            extreme(&mut plane, w, h, GAP, grow);
        }
        for (v, px) in plane.iter().zip(p.data_mut().chunks_exact_mut(4)) {
            px[c] = *v;
        }
    }
}

/// How wide a gap (pixels each side of it) is closed.
const GAP: usize = 1;

/// `plane` (`w` by `h`) with each value the largest (`grow`) or smallest of
/// those within `radius` of it, along the rows and then down the columns.
fn extreme(plane: &mut [u8], w: usize, h: usize, radius: usize, grow: bool) {
    let pick = |a: u8, b: u8| if grow { a.max(b) } else { a.min(b) };
    let mut line = vec![0u8; w];
    for row in plane.chunks_exact_mut(w) {
        line.copy_from_slice(row);
        for (x, v) in row.iter_mut().enumerate() {
            let (a, b) = (x.saturating_sub(radius), (x + radius).min(w - 1));
            *v = line[a..=b].iter().copied().reduce(pick).unwrap_or(*v);
        }
    }
    let source = plane.to_vec();
    for y in 0..h {
        let (a, b) = (y.saturating_sub(radius), (y + radius).min(h - 1));
        let out = &mut plane[y * w..(y + 1) * w];
        out.copy_from_slice(&source[a * w..(a + 1) * w]);
        for r in a + 1..=b {
            for (o, v) in out.iter_mut().zip(&source[r * w..(r + 1) * w]) {
                *o = pick(*o, *v);
            }
        }
    }
}
