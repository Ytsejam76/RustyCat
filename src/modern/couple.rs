//! The love scene of Cupid's room in the modern look: when the cat reaches
//! the lady cat the two come down together, and cuddle, from the eight
//! frames of `assets/modern/rooms/cupid/cuddle` (their page sizes are game
//! pixels: they are drawn a little larger than the sprite the game used, 28
//! pixels by 32, standing on its feet).

use std::time::Instant;

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::{Art, View};

const FRAMES: [&str; 8] = [
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_1.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_2.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_3.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_4.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_5.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_6.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_7.svg"),
    include_str!("../../assets/modern/rooms/cupid/cuddle/cuddle_8.svg"),
];
/// The game's sprite of the couple: 28 pixels wide, 32 high.
const SPRITE: (f32, f32) = (28.0, 32.0);
/// Frames a second.
const FPS: f32 = 5.0;

/// The couple, while the game shows them.
pub(super) struct Couple {
    frames: Vec<Art>,
    /// The frames rasterised, for the view they were made for.
    pictures: Option<(u32, Vec<Pixmap>)>,
    /// When the couple came on, while they are on.
    since: Option<Instant>,
}

impl Couple {
    pub(super) fn new(options: &usvg::Options) -> Self {
        Self {
            frames: FRAMES
                .iter()
                .filter_map(|svg| {
                    Art::parse(svg, options)
                        .map_err(|e| log::warn!("a cuddle frame won't load: {e}"))
                        .ok()
                })
                .collect(),
            pictures: None,
            since: None,
        }
    }

    /// Are they on the screen (so the picture keeps changing)?
    pub(super) fn animating(&self) -> bool {
        self.since.is_some()
    }

    /// Draw the couple, `at` the corner of the game's sprite (None: they are
    /// not there), into `out`, the canvas of `view`.
    pub(super) fn draw(
        &mut self,
        out: &mut [u8],
        view: &View,
        at: Option<(u32, u32)>,
        now: Instant,
    ) {
        let Some((x, y)) = at else {
            self.since = None;
            return;
        };
        let since = *self.since.get_or_insert(now);
        if self.frames.is_empty() {
            return;
        }
        let key = view.key();
        if !matches!(&self.pictures, Some((k, _)) if *k == key) {
            let pictures = self
                .frames
                .iter()
                .filter_map(|art| super::rasterise(art, view.scale, false))
                .collect();
            self.pictures = Some((key, pictures));
        }
        let Some((_, pictures)) = &self.pictures else {
            return;
        };
        if pictures.is_empty() {
            return;
        }
        let n = (now.duration_since(since).as_secs_f32() * FPS) as usize % pictures.len();
        let pic = &pictures[n];
        let px = view.x(x as f32 + SPRITE.0 / 2.0) - pic.width() as f32 / 2.0;
        let py = view.y(y as f32 + SPRITE.1) - pic.height() as f32;
        super::blend(out, view.width, pic, px.round() as i32, py.round() as i32);
    }
}
