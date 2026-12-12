//! The library's flower pots and its spider, over the room's backdrop (which
//! `cheese_room` draws, as it does the other rooms').

use std::time::{Duration, Instant};

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::View;
use crate::cga::cga_emu::LibraryThings;
use crate::scene::Rect;

/// Each pot's drawing, on the room's page.
const POTS: [&str; 3] = [
    include_str!("../../assets/modern/rooms/library/pot_1.svg"),
    include_str!("../../assets/modern/rooms/library/pot_2.svg"),
    include_str!("../../assets/modern/rooms/library/pot_3.svg"),
];
/// The spider's steps.
const SPIDER: [&str; 8] = [
    include_str!("../../assets/modern/rooms/library/spider_1.svg"),
    include_str!("../../assets/modern/rooms/library/spider_2.svg"),
    include_str!("../../assets/modern/rooms/library/spider_3.svg"),
    include_str!("../../assets/modern/rooms/library/spider_4.svg"),
    include_str!("../../assets/modern/rooms/library/spider_5.svg"),
    include_str!("../../assets/modern/rooms/library/spider_6.svg"),
    include_str!("../../assets/modern/rooms/library/spider_7.svg"),
    include_str!("../../assets/modern/rooms/library/spider_8.svg"),
];

/// The original's spider sprite, and its pots' patches of wall.
const SPIDER_SIZE: (u32, u32) = (24, 14);
const POT_SIZE: (u32, u32) = (16, 16);
/// The spider's page across (world units), and the hourglass on it (a share
/// of the page across and down), where the thread ends.
const SPIDER_WIDTH: f32 = 26.0;
const HOURGLASS: (f32, f32) = (0.5, 95.0 / 310.0);
/// The ceiling's line in the room (world units), which the thread hangs
/// from, and the thread.
const CEILING: f32 = 13.0;
const THREAD_WIDTH: f32 = 0.45;
const THREAD: [u8; 3] = [0xf4, 0xf0, 0xe8];
/// How far the spider goes for its next step (world units).
const STRIDE: f32 = 2.5;
/// How long the spider takes to close most of the way to the game's.
const EASE: f32 = 0.06;
/// Not drawn for this long: the spider starts afresh.
const STALE: Duration = Duration::from_millis(500);

/// The spider as shown: its sprite's corner (world units), how far it has
/// walked, and when.
struct Spider {
    at: (f32, f32),
    walked: f32,
    seen: Instant,
}

/// The pots and the spider's steps at one view's scale (its key).
struct Rasters {
    key: u32,
    pots: Vec<Pixmap>,
    spider: Vec<Pixmap>,
}

pub(super) struct Library {
    pots: Vec<super::Art>,
    spider: Vec<super::Art>,
    rasters: Option<Rasters>,
    shown: Option<Spider>,
}

fn parse(svg: &str) -> super::Art {
    super::Art::parse(svg, &usvg::Options::default())
        .unwrap_or_else(|e| panic!("library art doesn't parse: {e}"))
}

/// The parts of the original screen the modern look draws itself: the
/// spider, and the patches of wall where pots were.
pub(super) fn hidden(things: &LibraryThings) -> impl Iterator<Item = Rect> {
    let rect = |(x, y): (u32, u32), (w, h): (u32, u32)| Rect { x, y, w, h };
    let gone = (0..things.pots.len())
        .filter(|&i| !things.pots[i])
        .map(move |i| rect(things.pot_at[i], POT_SIZE));
    let spider = things.spider.map(|at| rect(at, SPIDER_SIZE));
    gone.chain(spider)
}

impl Library {
    pub(super) fn new() -> Self {
        Self {
            pots: POTS.iter().map(|s| parse(s)).collect(),
            spider: SPIDER.iter().map(|s| parse(s)).collect(),
            rasters: None,
            shown: None,
        }
    }

    /// Where the spider is shown at `now`, the game having it at `wanted`,
    /// and which of its steps it is on.
    fn follow(&mut self, wanted: (f32, f32), now: Instant) -> ((f32, f32), usize) {
        let s = match &mut self.shown {
            Some(s) if now.duration_since(s.seen) <= STALE => s,
            shown => shown.insert(Spider {
                at: wanted,
                walked: 0.0,
                seen: now,
            }),
        };
        let k = 1.0 - (-now.duration_since(s.seen).as_secs_f32() / EASE).exp();
        let step = ((wanted.0 - s.at.0) * k, (wanted.1 - s.at.1) * k);
        s.at = (s.at.0 + step.0, s.at.1 + step.1);
        s.walked += step.0.hypot(step.1);
        s.seen = now;
        (s.at, (s.walked / STRIDE) as usize % SPIDER.len())
    }

    fn rasters(&mut self, view: &View) -> Option<&Rasters> {
        let key = view.key();
        if !matches!(&self.rasters, Some(r) if r.key == key) {
            let all = |art: &[super::Art], wide: f32| {
                art.iter()
                    .map(|a| super::rasterise(a, wide / a.size().width() * view.scale, false))
                    .collect::<Option<Vec<_>>>()
            };
            self.rasters = Some(Rasters {
                key,
                pots: all(&self.pots, crate::cga::cga_emu::WIDTH as f32)?,
                spider: all(&self.spider, SPIDER_WIDTH)?,
            });
        }
        self.rasters.as_ref()
    }

    /// Draw the pots still there and the spider on its thread into `out`,
    /// the canvas of `view`.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        things: &LibraryThings,
        now: Instant,
    ) {
        let spider = things
            .spider
            .map(|(x, y)| self.follow((x as f32, y as f32), now));
        let Some(r) = self.rasters(view) else {
            return;
        };
        for (pot, _) in r.pots.iter().zip(things.pots).filter(|(_, there)| *there) {
            let at = (view.x(0.0).round() as i32, view.y(0.0).round() as i32);
            super::blend(out, view.width, pot, at.0, at.1);
        }
        let Some(((x, y), step)) = spider else {
            return;
        };
        let p = &r.spider[step];
        let middle = (
            view.x(x + SPIDER_SIZE.0 as f32 / 2.0),
            view.y(y + SPIDER_SIZE.1 as f32 / 2.0),
        );
        let left = middle.0 - p.width() as f32 / 2.0;
        let top = middle.1 - p.height() as f32 / 2.0;
        let end = top + HOURGLASS.1 * p.height() as f32;
        thread(
            out,
            view,
            left + HOURGLASS.0 * p.width() as f32,
            (view.y(CEILING), end),
        );
        super::blend(out, view.width, p, left.round() as i32, top.round() as i32);
    }
}

/// The thread, down the canvas at `x` from `from` to `to`.
fn thread(out: &mut [u8], view: &View, x: f32, (from, to): (f32, f32)) {
    let half = (THREAD_WIDTH * view.scale / 2.0).max(0.5);
    let row = view.width as usize * 4;
    let (from, to) = (
        from.max(0.0) as usize,
        (to.max(0.0) as usize).min(view.height as usize),
    );
    for y in from..to {
        let first = (x - half).floor().max(0.0) as usize;
        for px in first..((x + half).ceil() as usize).min(view.width as usize) {
            // How much of the pixel the thread covers.
            let cover =
                ((px as f32 + 1.0).min(x + half) - (px as f32).max(x - half)).clamp(0.0, 1.0);
            let at = y * row + px * 4;
            for (c, t) in out[at..at + 3].iter_mut().zip(THREAD) {
                *c = (f32::from(*c) + (f32::from(t) - f32::from(*c)) * cover) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_art_parses() {
        let library = Library::new();
        assert_eq!((library.pots.len(), library.spider.len()), (3, 8));
    }

    #[test]
    fn only_what_is_replaced_is_hidden() {
        let mut things = LibraryThings {
            pots: [true; 3],
            ..Default::default()
        };
        assert_eq!(hidden(&things).count(), 0);
        things.pots[1] = false;
        things.spider = Some((100, 8));
        assert_eq!(hidden(&things).count(), 2);
    }
}
