//! The bonus screen's heads in the modern look, from the faces in
//! `assets/modern/bonus/heads` (their page sizes are game pixels). A head the
//! climbing cat hasn't reached yet is neutral; the reached ones cheer
//! together, more the higher the climb has gone: smiling, grinning, then
//! laughing. Each change of face fades from the one to the other.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::{Art, View};
use crate::scene::BonusHead;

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
        }
    }

    /// Whether a fade is under way (the window must keep drawing).
    pub(super) fn fading(&self) -> bool {
        self.shown.values().any(|s| s.since.is_some())
    }

    fn pictures(&mut self, view: &View) -> Option<&Vec<Pixmap>> {
        let key = view.key();
        if !matches!(&self.pictures, Some((k, _)) if *k == key) {
            let drawn = self
                .faces
                .iter()
                .filter_map(|art| super::rasterise(art, view.scale, false))
                .collect();
            self.pictures = Some((key, drawn));
        }
        self.pictures
            .as_ref()
            .map(|(_, p)| p)
            .filter(|p| p.len() == FACES.len())
    }

    /// Draw `heads` (the game's, on the screen) into `out`, the canvas of
    /// `view`, at `now`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, heads: &[BonusHead], now: Instant) {
        if heads.is_empty() {
            self.shown.clear();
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
    fn every_face_loads_at_about_a_heads_size() {
        let heads = Heads::new(&usvg::Options::default());
        assert_eq!(heads.faces.len(), FACES.len());
        for art in &heads.faces {
            let s = art.size();
            assert!(s.width() <= HEAD_SIZE.0 && s.height() <= 16.0, "{s:?}");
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
