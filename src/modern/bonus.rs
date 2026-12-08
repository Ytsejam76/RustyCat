//! The bonus screen's heads in the modern look, from the faces in
//! `assets/modern/bonus/heads` (their page sizes are game pixels). A head the
//! climbing cat hasn't reached yet is neutral and unlit (dark and dull); the
//! reached ones light up and cheer
//! together, more the higher the climb has gone: smiling, grinning, then
//! laughing. Each change of face fades from the one to the other.
//!
//! When the climb is over, one last head wearing the reached ones' face
//! comes up in the middle: it zooms to the screen's full height and bounces
//! back, elastically, to rest under the bonus. The bonus itself is set big at
//! the top of the screen, however low the climb ended.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::{Art, View};
use crate::scene::{BonusHead, TextCell};

/// Neutral, then happier and happier.
const FACES: [&str; 4] = [
    include_str!("../../assets/modern/bonus/heads/head_neutral.svg"),
    include_str!("../../assets/modern/bonus/heads/head_smile.svg"),
    include_str!("../../assets/modern/bonus/heads/head_grin.svg"),
    include_str!("../../assets/modern/bonus/heads/head_laugh.svg"),
];

/// How long a head takes to change face.
const FADE: Duration = Duration::from_millis(300);
/// The game's head: 20 by 12 pixels (the face centred on it), in rows of
/// the climb from the bottom.
const HEAD_SIZE: (f32, f32) = (20.0, 12.0);
const ROWS: u32 = 12;
/// An unlit head: how much of its light is left, and of its colour.
const UNLIT_LIGHT: f32 = 0.45;
const UNLIT_COLOUR: f32 = 0.5;

/// The last head: seconds to zoom in, then to bounce back and settle (the
/// game shows the bonus for about 1.6 s).
const ZOOM: f32 = 0.3;
const BOUNCE: f32 = 1.0;
/// Its smallest start, against the size it rests at.
const SEED: f32 = 0.15;
/// The game's screen.
const SCREEN: (f32, f32) = (320.0, 200.0);
/// The bonus, big: its top and its digits' height.
pub(super) const TOTAL_AT: (f32, f32) = (6.0, 34.0);
/// The head rests in the space left under the bonus, this far from it and
/// the screen's bottom, no wider than the gap between the columns of heads,
/// no taller than this.
const MARGIN: f32 = 6.0;
const WIDEST: f32 = 144.0;
const TALLEST: f32 = 120.0;
/// The columns of the text grid the game prints the bonus in.
const TOTAL_COLUMNS: std::ops::Range<u32> = 18..22;

/// Whether `cell` is part of the bonus, printed on line `y`.
pub(super) fn is_total(cell: &TextCell, y: u32) -> bool {
    cell.row == y / 8 && TOTAL_COLUMNS.contains(&cell.col)
}

/// What a head shows, and since when it has been changing to it.
struct Shown {
    face: usize,
    was: usize,
    since: Option<Instant>,
}

pub(super) struct Heads {
    faces: Vec<Art>,
    /// Drawn for a view (its key).
    pictures: Option<(u32, Vec<Pixmap>)>,
    shown: HashMap<(u32, u32), Shown>,
    /// When the last head started to come up, and whether it is still moving.
    finale: Option<(Instant, bool)>,
}

impl Heads {
    pub(super) fn new(options: &usvg::Options) -> Self {
        Self {
            faces: FACES
                .iter()
                .filter_map(|s| {
                    Art::parse(s, options)
                        .map_err(|e| log::warn!("a bonus head won't load: {e}"))
                        .ok()
                })
                .collect(),
            pictures: None,
            shown: HashMap::new(),
            finale: None,
        }
    }

    /// Whether a fade or the last head is under way (the window must keep
    /// drawing).
    pub(super) fn moving(&self) -> bool {
        self.shown.values().any(|s| s.since.is_some()) || self.finale.is_some_and(|(_, m)| m)
    }

    fn pictures(&mut self, view: &View) -> Option<&Vec<Pixmap>> {
        let key = view.key();
        if !matches!(&self.pictures, Some((k, _)) if *k == key) {
            let mut drawn: Vec<Pixmap> = self
                .faces
                .iter()
                .filter_map(|art| super::rasterise(art, view.scale, false))
                .collect();
            // The neutral face is only ever worn by a head not yet reached.
            if let Some(neutral) = drawn.first_mut() {
                unlight(neutral);
            }
            self.pictures = Some((key, drawn));
        }
        self.pictures
            .as_ref()
            .map(|(_, p)| p)
            .filter(|p| p.len() == FACES.len())
    }

    /// Draw `heads` (the game's, on the screen) into `out`, the canvas of
    /// `view`, at `now`; and the last head, once the bonus is `won`.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        (heads, won): (&[BonusHead], bool),
        now: Instant,
    ) {
        if heads.is_empty() {
            self.shown.clear();
            self.finale = None;
            return;
        }
        let cheer = cheer(heads);
        for h in heads {
            let face = if h.reached { cheer } else { 0 };
            let shown = self.shown.entry((h.x, h.y)).or_insert(Shown {
                face,
                was: face,
                since: None,
            });
            if shown.face != face {
                shown.was = shown.face;
                shown.face = face;
                shown.since = Some(now);
            }
        }
        let shown = std::mem::take(&mut self.shown);
        if let Some(pictures) = self.pictures(view) {
            for h in heads {
                let Some(s) = shown.get(&(h.x, h.y)) else {
                    continue;
                };
                let place = |p: &Pixmap| {
                    (
                        (view.x(h.x as f32 + HEAD_SIZE.0 / 2.0) - p.width() as f32 / 2.0).round()
                            as i32,
                        (view.y(h.y as f32 + HEAD_SIZE.1 / 2.0) - p.height() as f32 / 2.0).round()
                            as i32,
                    )
                };
                let now_p = &pictures[s.face];
                let faded = s
                    .since
                    .map(|t| now.saturating_duration_since(t).as_secs_f32() / FADE.as_secs_f32())
                    .filter(|&t| t < 1.0);
                match faded {
                    Some(t) => {
                        let was = &pictures[s.was];
                        cross_fade(out, view.width, (was, place(was)), (now_p, place(now_p)), t);
                    }
                    None => {
                        let (x, y) = place(now_p);
                        super::blend(out, view.width, now_p, x, y);
                    }
                }
            }
        }
        self.shown = shown;
        for s in self.shown.values_mut() {
            if s.since
                .is_some_and(|t| now.saturating_duration_since(t) >= FADE)
            {
                s.since = None;
            }
        }
        if won {
            self.last_head(out, view, cheer, now);
        } else {
            self.finale = None;
        }
    }

    fn last_head(&mut self, out: &mut [u8], view: &View, face: usize, now: Instant) {
        let Some(art) = self.faces.get(face) else {
            return;
        };
        let since = self.finale.map_or(now, |(since, _)| since);
        let t = now.saturating_duration_since(since).as_secs_f32();
        self.finale = Some((since, t < ZOOM + BOUNCE));
        let page = (art.size().width(), art.size().height());
        let ((x, y), tall) = last_head_at(t, page);
        // Drawn from the art at each size: sharp however big.
        let scale = tall / page.1 * view.scale;
        let Some(p) = super::draw_upright(art, scale, false) else {
            return;
        };
        super::blend(
            out,
            view.width,
            &p,
            (view.x(x) - p.width() as f32 / 2.0).round() as i32,
            (view.y(y) - p.height() as f32 / 2.0).round() as i32,
        );
    }
}

/// The last head, `t` seconds after it appears, for art of size `page`: its
/// centre and height, in game pixels.
fn last_head_at(t: f32, page: (f32, f32)) -> ((f32, f32), f32) {
    let top = TOTAL_AT.0 + TOTAL_AT.1 + MARGIN;
    let bottom = SCREEN.1 - MARGIN;
    let rest = (bottom - top).min(TALLEST).min(WIDEST * page.1 / page.0);
    let rest_at = (SCREEN.0 / 2.0, (top + bottom) / 2.0);
    let full = SCREEN.1;
    // 1 at full size, 0 at rest.
    let (tall, out) = if t < ZOOM {
        let u = (t / ZOOM).max(0.0);
        let e = u * u * (3.0 - 2.0 * u);
        let from = rest * SEED;
        (from * (full / from).powf(e), e)
    } else {
        let u = (t - ZOOM) / BOUNCE;
        // A damped swing, dying out exactly at the end.
        let swing = if u < 1.0 {
            (-5.0 * u).exp() * (u * 4.5 * std::f32::consts::PI).cos() * (1.0 - u * u * u)
        } else {
            0.0
        };
        (rest * (full / rest).powf(swing), swing.max(0.0))
    };
    let middle = (SCREEN.0 / 2.0, SCREEN.1 / 2.0);
    let at = (
        rest_at.0 + (middle.0 - rest_at.0) * out,
        rest_at.1 + (middle.1 - rest_at.1) * out,
    );
    (at, tall)
}

/// Darken and dull `p` (premultiplied RGBA, so its edges stay right).
fn unlight(p: &mut Pixmap) {
    for px in p.data_mut().chunks_exact_mut(4) {
        let grey = 0.3 * f32::from(px[0]) + 0.59 * f32::from(px[1]) + 0.11 * f32::from(px[2]);
        for c in &mut px[..3] {
            *c = ((grey + (f32::from(*c) - grey) * UNLIT_COLOUR) * UNLIT_LIGHT).round() as u8;
        }
    }
}

/// The reached heads' face: happier the higher the climb has gone (a
/// third of the way up smiling, two thirds grinning, then laughing).
fn cheer(heads: &[BonusHead]) -> usize {
    let Some(top) = heads.iter().filter(|h| h.reached).map(|h| h.row).max() else {
        return 0;
    };
    1 + ((top + 1) * 3 / (ROWS + 1)).min(2) as usize
}

/// Draw `from` (at its place) turning into `to` (at its place), `t` of the
/// way (0 to 1), over `out` (`out_w` wide): the two pictures mixed pixel by
/// pixel, then laid on.
fn cross_fade(
    out: &mut [u8],
    out_w: u32,
    (from, (fx, fy)): (&Pixmap, (i32, i32)),
    (to, (tx, ty)): (&Pixmap, (i32, i32)),
    t: f32,
) {
    let (x0, y0) = (fx.min(tx), fy.min(ty));
    let x1 = (fx + from.width() as i32).max(tx + to.width() as i32);
    let y1 = (fy + from.height() as i32).max(ty + to.height() as i32);
    let Some(mut mix) = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32) else {
        return;
    };
    let w = mix.width() as i32;
    let px = |p: &Pixmap, (px, py): (i32, i32), x: i32, y: i32| -> [f32; 4] {
        let (sx, sy) = (x - px, y - py);
        if sx < 0 || sy < 0 || sx >= p.width() as i32 || sy >= p.height() as i32 {
            return [0.0; 4];
        }
        let i = ((sy * p.width() as i32 + sx) * 4) as usize;
        let d = &p.data()[i..i + 4];
        [d[0], d[1], d[2], d[3]].map(f32::from)
    };
    let data = mix.data_mut();
    for y in 0..(y1 - y0) {
        for x in 0..w {
            let a = px(from, (fx - x0, fy - y0), x, y);
            let b = px(to, (tx - x0, ty - y0), x, y);
            let i = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                data[i + c] = (a[c] + (b[c] - a[c]) * t).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    super::blend(out, out_w, &mix, x0, y0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(row: u32, reached: bool) -> BonusHead {
        BonusHead {
            x: 24,
            y: 176 - 16 * row,
            row,
            reached,
        }
    }

    #[test]
    fn the_last_head_fills_the_screen_then_bounces_to_rest() {
        let page = (18.0, 15.0);
        // The zoom's top: the screen's height, in its middle.
        let (at, tall) = last_head_at(ZOOM, page);
        assert!((tall - 200.0).abs() < 0.1 && (at.1 - 100.0).abs() < 0.1);
        // It swings past its rest on the way back.
        let (_, rest) = last_head_at(ZOOM + BOUNCE, page);
        assert!((1..100).any(|i| last_head_at(ZOOM + i as f32 / 100.0, page).1 < rest * 0.9));
        // At rest it is whole on the screen, under the bonus.
        let (at, tall) = last_head_at(9.0, page);
        assert!(at.1 - tall / 2.0 >= TOTAL_AT.0 + TOTAL_AT.1);
        assert!(at.1 + tall / 2.0 <= 200.0);
    }

    #[test]
    fn every_face_loads_at_about_a_heads_size() {
        let heads = Heads::new(&usvg::Options::default());
        assert_eq!(heads.faces.len(), FACES.len());
        for art in &heads.faces {
            let s = art.size();
            assert!(s.width() <= HEAD_SIZE.0 && s.height() <= 16.0, "{s:?}");
            // One page for all, the nose in the same spot of each: a head
            // changing face stays put.
            assert_eq!(s, heads.faces[0].size());
        }
    }

    #[test]
    fn the_higher_the_climb_the_happier() {
        assert_eq!(cheer(&[head(0, false), head(11, false)]), 0);
        assert_eq!(cheer(&[head(0, true), head(1, true), head(11, false)]), 1);
        assert_eq!(cheer(&[head(5, true), head(11, false)]), 2);
        assert_eq!(cheer(&[head(9, true), head(11, false)]), 3);
        assert_eq!(cheer(&[head(11, true)]), 3);
    }
}
