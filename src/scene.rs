//! What the modern look needs to know about the screen beyond its pixels.
//!
//! The game keeps drawing into the emulated CGA screen exactly as before.
//! Alongside, it notes where it drew the cat, the background it saved under
//! it, and the cat's pose. The modern look uses that to take the original
//! cat out of the picture and draw its own in the same place.

use crate::cga::cga_emu::{BYTES_PER_LINE, FRAMEBUFFER_SIZE, PLANE_OFFSET};

/// The cat's pose, as far as the modern look cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatPose {
    Walk,
    Jump,
    Fall,
    Hang,
    Stand,
}

/// The cat as the game last drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatInfo {
    pub pose: CatPose,
    /// Which way the cat is moving across, if it is: standing, hanging or
    /// jumping straight up it keeps facing the way it last moved.
    pub facing_left: Option<bool>,
    /// The game's own position, in pixels.
    pub x: u32,
    pub y: u32,
    /// Pixels per step: the cat speeds up from 2 to 8 as it keeps going.
    pub speed: u32,
    /// Shown running rather than walking (the modern look's gait, decided by
    /// the game, held against one-step speed wobbles).
    pub running: bool,
}

/// One AND-masked blit of the cat: where it went, the background it saved
/// and the mask it used.
#[derive(Clone, Debug)]
pub struct CatPatch {
    /// Byte offset in VRAM (may be odd).
    pub offset: usize,
    pub width_words: usize,
    pub rows: usize,
    pub saved: Vec<u16>,
    pub mask: Vec<u16>,
}

/// A screen rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl CatPatch {
    /// Byte offset of every word of the patch, row by row, following the
    /// CGA's interleaved scan lines the way the blitter does.
    fn word_offsets(&self) -> impl Iterator<Item = usize> + '_ {
        let mut row_start = self.offset;
        (0..self.rows).flat_map(move |_| {
            let start = row_start;
            row_start ^= PLANE_OFFSET;
            if row_start & PLANE_OFFSET == 0 {
                row_start += BYTES_PER_LINE;
            }
            (0..self.width_words).map(move |col| start + col * 2)
        })
    }

    /// Whether the cat drawn by this blit is still on `vram`, untouched.
    pub fn is_on(&self, vram: &[u8]) -> bool {
        self.word_offsets()
            .zip(self.saved.iter().zip(&self.mask))
            .all(|(at, (&bg, &mask))| {
                at + 1 < vram.len() && u16::from_le_bytes([vram[at], vram[at + 1]]) == bg & mask
            })
    }

    /// Put the saved background back on `vram`.
    pub fn erase_from(&self, vram: &mut [u8]) {
        for (at, &bg) in self.word_offsets().zip(&self.saved) {
            if at + 1 < vram.len() {
                [vram[at], vram[at + 1]] = bg.to_le_bytes();
            }
        }
    }

    /// How much of the blit is still on `vram` as drawn, from 0 to 1.
    pub fn intact(&self, vram: &[u8]) -> f32 {
        let words = self.saved.len().max(1);
        let same = self
            .word_offsets()
            .zip(self.saved.iter().zip(&self.mask))
            .filter(|&(at, (&bg, &mask))| {
                at + 1 < vram.len() && u16::from_le_bytes([vram[at], vram[at + 1]]) == bg & mask
            })
            .count();
        same as f32 / words as f32
    }

    /// Take the cat's pixels off `vram`, putting the background back where
    /// they are still the cat's (black, where the mask cleared them), and
    /// leaving whatever was drawn over them since.
    pub fn erase_cat_pixels(&self, vram: &mut [u8]) {
        for (at, (&bg, &mask)) in self.word_offsets().zip(self.saved.iter().zip(&self.mask)) {
            if at + 1 >= vram.len() {
                continue;
            }
            let now = u16::from_le_bytes([vram[at], vram[at + 1]]);
            // Two bits a pixel: the pixels still black (00)...
            let black = !(now | (now >> 1)) & 0x5555;
            let black = black | (black << 1);
            // ...where the cat was drawn.
            let cat = !mask & black;
            [vram[at], vram[at + 1]] = ((now & !cat) | (bg & cat)).to_le_bytes();
        }
    }

    /// The pixels the cat actually covers: the AND mask clears them.
    pub fn visible_rect(&self) -> Option<Rect> {
        let r = self.rect();
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for (i, &mask) in self.mask.iter().enumerate() {
            let row = (i / self.width_words) as u32;
            let col = (i % self.width_words) as u32;
            // A word is two bytes, each four 2-bit pixels, high bits first.
            for (b, byte) in mask.to_le_bytes().into_iter().enumerate() {
                for p in 0..4u32 {
                    if (byte >> (6 - 2 * p)) & 0b11 != 0b11 {
                        let x = r.x + col * 8 + b as u32 * 4 + p;
                        let y = r.y + row;
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x + 1);
                        y1 = y1.max(y + 1);
                    }
                }
            }
        }
        (x1 > x0).then(|| Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }

    pub fn rect(&self) -> Rect {
        let in_plane = self.offset % PLANE_OFFSET;
        let odd_line = u32::from(self.offset >= PLANE_OFFSET);
        Rect {
            x: (in_plane % BYTES_PER_LINE) as u32 * 4,
            y: (in_plane / BYTES_PER_LINE) as u32 * 2 + odd_line,
            w: self.width_words as u32 * 8,
            h: self.rows as u32,
        }
    }
}

/// Kept by the framebuffer, written by the game thread.
#[derive(Clone, Debug, Default)]
pub struct SceneState {
    /// The modern look only replaces the cat where it knows the poses.
    pub cat_replaceable: bool,
    pub cat: Option<CatInfo>,
    pub patches: Vec<CatPatch>,
}

/// More blits than this means something drew the cat without erasing it;
/// the oldest are dropped.
const MAX_PATCHES: usize = 4;

/// The cat's last blit must be at least this much intact for the modern look
/// to replace it; less means the game has moved on without saying so.
const MIN_INTACT: f32 = 0.5;

impl SceneState {
    pub fn cat_drawn(&mut self, patch: CatPatch, info: CatInfo) {
        if self.patches.len() == MAX_PATCHES {
            self.patches.remove(0);
        }
        self.patches.push(patch);
        self.cat = Some(info);
    }

    pub fn cat_erased(&mut self) {
        self.patches.clear();
    }

    /// Take the cat off `vram`, if the game says it can be replaced and its
    /// last blit is still there (things drawn over part of it, a thrown
    /// object, a mouse, stay). Returns where it was.
    pub fn remove_cat(&self, vram: &mut [u8; FRAMEBUFFER_SIZE]) -> Option<(CatInfo, Rect)> {
        let info = self.cat?;
        if !self.cat_replaceable || self.patches.last()?.intact(&vram[..]) < MIN_INTACT {
            return None;
        }
        // Newest first: an older blit's background lies under a newer one.
        for patch in self.patches.iter().rev() {
            if patch.is_on(&vram[..]) {
                patch.erase_from(&mut vram[..]);
            } else {
                patch.erase_cat_pixels(&mut vram[..]);
            }
        }
        let rect = self
            .patches
            .iter()
            .filter_map(CatPatch::visible_rect)
            .reduce(|a, b| {
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                Rect {
                    x,
                    y,
                    w: (a.x + a.w).max(b.x + b.w) - x,
                    h: (a.y + a.h).max(b.y + b.h) - y,
                }
            })?;
        Some((info, rect))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(offset: usize) -> CatPatch {
        CatPatch {
            offset,
            width_words: 2,
            rows: 3,
            saved: vec![0x1234, 0xFFFF, 0x0F0F, 0xAAAA, 0x5555, 0x00FF],
            mask: vec![0x00FF, 0xF0F0, 0xFFFF, 0x0000, 0x0F0F, 0xFF00],
        }
    }

    fn drawn(p: &CatPatch) -> Box<[u8; FRAMEBUFFER_SIZE]> {
        let mut vram = Box::new([0x77u8; FRAMEBUFFER_SIZE]);
        for (at, (&bg, &mask)) in p.word_offsets().zip(p.saved.iter().zip(&p.mask)) {
            [vram[at], vram[at + 1]] = (bg & mask).to_le_bytes();
        }
        vram
    }

    #[test]
    fn rows_alternate_planes() {
        let p = patch(BYTES_PER_LINE * 3 + 5);
        let at: Vec<usize> = p.word_offsets().collect();
        assert_eq!(at[0], BYTES_PER_LINE * 3 + 5);
        assert_eq!(at[2], PLANE_OFFSET + BYTES_PER_LINE * 3 + 5);
        assert_eq!(at[4], BYTES_PER_LINE * 4 + 5);
        assert_eq!(
            p.rect(),
            Rect {
                x: 20,
                y: 6,
                w: 16,
                h: 3
            }
        );
    }

    #[test]
    fn removes_an_intact_cat() {
        let p = patch(0x123);
        let mut vram = drawn(&p);
        let mut state = SceneState {
            cat_replaceable: true,
            ..Default::default()
        };
        let info = CatInfo {
            pose: CatPose::Walk,
            facing_left: Some(false),
            x: 0,
            y: 0,
            speed: 2,
            running: false,
        };
        state.cat_drawn(p.clone(), info);
        assert!(state.remove_cat(&mut vram).is_some());
        let at: Vec<usize> = p.word_offsets().collect();
        assert_eq!(u16::from_le_bytes([vram[at[1]], vram[at[1] + 1]]), 0xFFFF);
    }

    fn state_with(p: CatPatch) -> SceneState {
        let mut state = SceneState {
            cat_replaceable: true,
            ..Default::default()
        };
        state.cat_drawn(
            p,
            CatInfo {
                pose: CatPose::Stand,
                facing_left: Some(true),
                x: 0,
                y: 0,
                speed: 2,
                running: false,
            },
        );
        state
    }

    #[test]
    fn removes_a_cat_partly_drawn_over_and_keeps_what_covers_it() {
        let p = patch(0x124);
        let mut vram = drawn(&p);
        let at: Vec<usize> = p.word_offsets().collect();
        // Something drew over the fourth word, all cat (mask 0x0000), with
        // pixels 11, 01, 00, 11, then four left black.
        [vram[at[3]], vram[at[3] + 1]] = 0b1101_0011_0000_0000u16.to_le_bytes();
        let state = state_with(p.clone());
        assert!(state.remove_cat(&mut vram).is_some());
        // Elsewhere the background is back.
        assert_eq!(u16::from_le_bytes([vram[at[1]], vram[at[1] + 1]]), 0xFFFF);
        // In the overdrawn word, the new pixels stay and the cat's still
        // black ones get the background (10 each, from 0xAAAA) back.
        let w = u16::from_le_bytes([vram[at[3]], vram[at[3] + 1]]);
        assert_eq!(w, 0b11_01_10_11_10_10_10_10);
    }

    #[test]
    fn leaves_a_cat_mostly_drawn_over() {
        let p = patch(0x124);
        let mut vram = drawn(&p);
        for at in p.word_offsets().take(4) {
            vram[at] ^= 0x41;
        }
        let state = state_with(p);
        let before = vram.clone();
        assert!(state.remove_cat(&mut vram).is_none());
        assert_eq!(vram, before);
    }
}
