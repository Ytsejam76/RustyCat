//! The cats dancing after Cupid's room is won, on a black screen of their
//! own: pairs of them, holding hands, where the game puts its dancers.

use std::time::Instant;

use resvg::usvg;

use super::View;
use crate::scene::Dancer;

/// A pose's pair of cats.
macro_rules! dancer {
    ($pose:literal) => {
        include_str!(concat!(
            "../../assets/modern/dancers/dancer_",
            $pose,
            ".svg"
        ))
    };
}
const POSES: [&str; 12] = [
    dancer!("01"),
    dancer!("02"),
    dancer!("03"),
    dancer!("04"),
    dancer!("05"),
    dancer!("06"),
    dancer!("07"),
    dancer!("08"),
    dancer!("09"),
    dancer!("10"),
    dancer!("11"),
    dancer!("12"),
];
/// How long each pose lasts (seconds).
const BEAT: f32 = 0.1;
/// The game's dancer (pixels): neighbours in a line are this far apart.
const SPRITE: (u32, u32) = (32, 35);
/// The room from one pair to the next in a line (world units), how far below
/// its floor a page reaches, and how far the left cat stands from the joined
/// hands.
const PAIR: f32 = 53.0;
const BELOW: f32 = 0.7;
const LEFT_CAT: f32 = 12.4;

pub(super) struct Dancers {
    art: Vec<super::Art>,
    /// When they were first drawn, while they dance.
    since: Option<Instant>,
}

/// Where the drawings for a line of `long` cats go, from its middle: whether
/// each is a whole pair or (for an odd one out) a single cat, and where its
/// joined hands or the cat's middle are.
fn places(long: usize) -> Vec<(bool, f32)> {
    let (pairs, odd) = (long / 2, long % 2);
    let left = -(pairs as f32 + odd as f32 / 2.0) * PAIR / 2.0;
    let mut out: Vec<(bool, f32)> = (0..pairs)
        .map(|n| (true, left + (n as f32 + 0.5) * PAIR))
        .collect();
    if odd == 1 {
        out.push((false, left + (pairs as f32 + 0.25) * PAIR));
    }
    out
}

/// The dancers' lines: those side by side on a row, on the same beat, left
/// to right.
fn lines(dancers: &[Dancer]) -> Vec<Vec<Dancer>> {
    let mut sorted = dancers.to_vec();
    sorted.sort_by_key(|d| (d.y, d.x));
    let mut lines: Vec<Vec<Dancer>> = Vec::new();
    for d in sorted {
        match lines.last_mut() {
            Some(line)
                if line.last().is_some_and(|l| {
                    l.y == d.y && l.x + SPRITE.0 == d.x && l.off_beat == d.off_beat
                }) =>
            {
                line.push(d);
            }
            _ => lines.push(vec![d]),
        }
    }
    lines
}

impl Dancers {
    pub(super) fn new() -> Self {
        let options = usvg::Options::default();
        let parse = |svg: &&str| {
            super::Art::parse(svg, &options)
                .unwrap_or_else(|e| panic!("a dancer doesn't parse: {e}"))
        };
        Self {
            art: POSES.iter().map(parse).collect(),
            since: None,
        }
    }

    /// Whether they are dancing: the window keeps drawing.
    pub(super) fn dancing(&self) -> bool {
        self.since.is_some()
    }

    /// The game's dancers have gone.
    pub(super) fn stop(&mut self) {
        self.since = None;
    }

    /// Black out `out` and draw the cats as they are at `now`.
    pub(super) fn draw(&mut self, out: &mut [u8], view: &View, dancers: &[Dancer], now: Instant) {
        for pixel in out.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
        let since = *self.since.get_or_insert(now);
        let beat = (now.saturating_duration_since(since).as_secs_f32() / BEAT) as usize;
        for line in lines(dancers) {
            let long = line.len();
            let (first, last) = (line[0], line[long - 1]);
            let middle = (first.x + last.x + SPRITE.0) as f32 / 2.0;
            let floor = (first.y + SPRITE.1) as f32 + BELOW;
            // the other of the game's two frames: half the dance apart
            let off = if first.off_beat { POSES.len() / 2 } else { 0 };
            let pose = &self.art[(beat + off) % POSES.len()];
            let Some(pair) = super::rasterise(pose, view.scale, false) else {
                continue;
            };
            // the left cat alone: the left half of the pair's picture
            let half = resvg::tiny_skia::IntRect::from_xywh(0, 0, pair.width() / 2, pair.height())
                .and_then(|r| pair.clone_rect(r));
            for (whole, from_middle) in places(long) {
                let x = middle + from_middle;
                let y = (view.y(floor) - pair.height() as f32).round() as i32;
                let (p, left) = match &half {
                    Some(half) if !whole => (half, view.x(x + LEFT_CAT) - half.width() as f32),
                    _ => (&pair, view.x(x) - pair.width() as f32 / 2.0),
                };
                super::blend(out, view.width, p, left.round() as i32, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: u32, y: u32) -> Dancer {
        Dancer {
            x,
            y,
            off_beat: false,
        }
    }

    #[test]
    fn neighbours_join_into_lines() {
        let dancers = [at(128, 84), at(96, 84), at(224, 84), at(96, 36)];
        let long: Vec<usize> = lines(&dancers).iter().map(Vec::len).collect();
        assert_eq!(long, [1, 2, 1]);
    }

    #[test]
    fn a_line_is_drawn_in_pairs() {
        assert_eq!(places(4), [(true, -PAIR / 2.0), (true, PAIR / 2.0)]);
        assert_eq!(places(1), [(false, 0.0)]);
    }

    #[test]
    fn every_dancer_parses() {
        assert_eq!(Dancers::new().art.len(), 12);
    }
}
