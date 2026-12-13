//! What the modern look needs to know about the screen beyond its pixels.
//!
//! The game keeps drawing into the emulated CGA screen exactly as before.
//! Alongside, it notes where it drew the cat and the clothesline mice, the
//! background it saved under them, and what they were doing. The modern look
//! uses that to take the original sprites out of the picture and draw its
//! own in the same place.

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
    /// Going down because it chose to, not for losing its footing or being
    /// knocked off.
    pub leapt_down: bool,
}

/// A fish or an eel in the pool, as the game last drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swimmer {
    /// Which of the pool's swimmers it is.
    pub index: usize,
    /// Its sprite's top left, in pixels.
    pub x: u32,
    pub y: u32,
    pub eel: bool,
    pub left: bool,
}

/// The cat in the pool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwimCat {
    /// Its sprite's top left and size, in pixels.
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Swimming across (facing `left` or right), rather than upright.
    pub sideways: bool,
    pub left: bool,
    /// The player holds no direction.
    pub still: bool,
    /// Going up (-1) or down (1), or neither.
    pub vertical: i8,
    /// Out of air.
    pub drowning: bool,
}

/// What is in the pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolScene {
    pub swimmers: Vec<Swimmer>,
    pub cat: SwimCat,
    /// An eel is shocking the cat.
    pub shock: bool,
}

/// A clothesline mouse as the game last drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseInfo {
    /// Which line it runs on, from the top.
    pub line: usize,
    /// Running along the line, rather than stopped facing out.
    pub moving: bool,
    pub facing_left: bool,
}

/// What hangs on a clothesline, as the original draws it in a 16-pixel slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarmentKind {
    /// A shirt, the slot's whole width, 15 rows.
    Shirt,
    /// A pair of pants, the slot's width, 7 rows.
    Pants,
    /// A sock, half the slot.
    Sock,
}

/// One piece of laundry on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Garment {
    /// Its left edge, in pixels (it may be partly off the screen).
    pub x: i32,
    pub kind: GarmentKind,
    /// Different for each piece hung, so the modern look can give each its
    /// own drawing and keep it as the piece moves along.
    pub seed: u32,
}

/// One blit of a sprite (the cat, a mouse, the dog): where it went, the
/// background it saved, the words it wrote, and its mask (the pixels that
/// are the sprite's). Whatever the blit did, putting the saved background
/// back where its words still are takes it off the screen.
#[derive(Clone, Debug)]
pub struct CatPatch {
    /// Byte offset in VRAM (may be odd).
    pub offset: usize,
    pub width_words: usize,
    pub rows: usize,
    pub saved: Vec<u16>,
    /// Two bits a pixel: 00 where the pixel is the sprite's, 11 where it
    /// isn't.
    pub mask: Vec<u16>,
    /// What the blit wrote, word by word.
    pub written: Vec<u16>,
}

/// A strip of a room's floor the cat has walked over, as the game marks
/// it: up to four footprints, each with the way the cat was walking when it
/// laid it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footprints {
    /// The strip's marker, in pixels.
    pub at: Rect,
    /// Walking left, for each footprint, oldest first; the broom sweeps the
    /// newest away.
    pub walks: Vec<bool>,
    /// The marker's bytes as the game drew it, and the floor's (its marker
    /// for no footprints), row by row, for taking it off the screen.
    offset: usize,
    marker: [u16; FOOTPRINT_ROWS],
    floor: [u16; FOOTPRINT_ROWS],
}

/// The rows of a footprint marker (one word across).
pub const FOOTPRINT_ROWS: usize = 5;

impl Footprints {
    /// Put the floor back where the game's marker still is.
    fn erase_from(&self, vram: &mut [u8]) {
        let mut row = self.offset;
        for (marker, floor) in self.marker.iter().zip(&self.floor) {
            for (at, (m, f)) in
                (row..row + 2).zip(marker.to_le_bytes().into_iter().zip(floor.to_le_bytes()))
            {
                if vram.get(at) == Some(&m) {
                    vram[at] = f;
                }
            }
            row ^= PLANE_OFFSET;
            if row & PLANE_OFFSET == 0 {
                row += BYTES_PER_LINE;
            }
        }
    }
}

/// The cat eating from a bowl, as the original draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eating {
    pub facing_left: bool,
    /// How far through a bite it is: the game's chew count, which takes a
    /// bite each time it comes round (its second picture from half way).
    pub chew: u8,
}

/// The bulldog walking along the bottom of the alley or a room, as the
/// original last drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkingDog {
    /// Its left edge, in pixels: off the screen while it slides in or out
    /// at an edge (the original shows only part of it then).
    pub x: i32,
    /// Its top, in pixels.
    pub y: u32,
    pub facing_left: bool,
    /// Brawling with the cat it caught (the original's dust cloud), running
    /// off to the side it faces.
    pub brawl: bool,
}

/// Cupid's arrow, as the original last drew it: flying 5 pixels across and
/// 2 down a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlyingArrow {
    /// The top left of its 16 by 8 sprite, in pixels.
    pub x: u32,
    pub y: u32,
    pub left: bool,
}

/// A character the game wrote in its 8 by 8 text grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextCell {
    /// The cell, in characters across and down.
    pub col: u32,
    pub row: u32,
    /// The character (the game's byte).
    pub ch: u8,
    /// Its colour and the cell's, as colour indices (0..4).
    pub fg: u8,
    pub bg: u8,
    /// Part of a won bonus, which the modern look letters to celebrate.
    pub festive: bool,
}

/// A written character, as on the screen: what the modern look sets in its
/// own lettering while the cell still holds it.
#[derive(Clone, Debug)]
struct Written {
    cell: TextCell,
    /// The cell's bytes as the game drew them, row by row (2 a row).
    bytes: [u8; 16],
}

/// The byte offset of each of a text cell's bytes, row by row.
fn cell_bytes(col: u32, row: u32) -> impl Iterator<Item = usize> {
    rect_bytes(col * 8, row * 8, 2, 8)
}

/// The byte offset of each byte of the block `bytes` wide and `lines` tall
/// whose top left pixel is (`x`, `y`) (`x` a multiple of 4), row by row.
fn rect_bytes(x: u32, y: u32, bytes: usize, lines: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (x as usize, y as usize);
    (0..lines).flat_map(move |r| {
        let line = y + r;
        let at = (line & 1) * PLANE_OFFSET + (line >> 1) * BYTES_PER_LINE + x / 4;
        at..at + bytes
    })
}

/// A heart of Cupid's floors: a tile the game drew, solid (the cat stands
/// on it) or broken (a hole).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeartTile {
    /// The tile's top left, in pixels.
    pub x: u32,
    pub y: u32,
    pub solid: bool,
}

/// A tile's size: 4 bytes (16 pixels) by 8 lines.
const TILE_BYTES: usize = 4;
const TILE_LINES: usize = 8;
/// The colour of Cupid's room under its tiles (colour 1).
const TILE_GROUND: u8 = 1;

/// A head of the bonus screen: one of the climbing cat's places, 4 a row,
/// in rows from the bottom (0) up; reached by the climb (drawn whole) or
/// not yet (drawn faint).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BonusHead {
    /// The head's top left, in pixels.
    pub x: u32,
    pub y: u32,
    pub row: u32,
    pub reached: bool,
}

/// A head's size: 5 bytes (20 pixels) by 12 lines; on black.
const HEAD_BYTES: usize = 5;
const HEAD_LINES: usize = 12;
const HEAD_GROUND: u8 = 0;

/// One of the cupids round Cupid's room, as the game drew them: where
/// its 32 by 24 cell is (the arrows fly from these cells).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CupidSpot {
    /// The cell's top left, in pixels.
    pub x: u32,
    pub y: u32,
}

/// A present lying on one of Cupid's floors, as the game drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresentSpot {
    /// The sprite's top left, in pixels.
    pub x: u32,
    pub y: u32,
    /// Which of the room's presents it is.
    pub index: usize,
}

/// One of the cats walking Cupid's floors, as the game drew it: the six
/// males that knock the cat down, and the lady on the top floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreatureSpot {
    /// The sprite's top left, in pixels.
    pub x: u32,
    pub y: u32,
    /// Its floor, 0 at the bottom; the top one is the lady.
    pub floor: usize,
    /// Which way it goes: 0 still, 1 right, -1 left.
    pub dir: i8,
    /// Knocked back (it has just hit the cat).
    pub knocked: bool,
}

/// A creature's sprite: 6 bytes (24 pixels) by 12 lines, on the room's
/// colour.
const CREATURE_BYTES: usize = 6;
const CREATURE_LINES: usize = 12;

/// A present's sprite: 6 bytes (24 pixels) by 15 lines, on the room's
/// colour.
const PRESENT_BYTES: usize = 6;
const PRESENT_LINES: usize = 15;

/// A cupid's cell: 8 bytes (32 pixels) by 24 lines, on the room's colour.
const CUPID_BYTES: usize = 8;
const CUPID_LINES: usize = 24;

/// A piece of a screen the game drew (a heart, a head): what the modern
/// look draws instead while its pixels are still on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    Heart(HeartTile),
    Head(BonusHead),
    Cupid(CupidSpot),
    Present(PresentSpot),
    Creature(CreatureSpot),
}

impl Piece {
    /// Its top left, its size (bytes across, lines) and the colour under it.
    fn shape(&self) -> (u32, u32, usize, usize, u8) {
        match *self {
            Piece::Heart(h) => (h.x, h.y, TILE_BYTES, TILE_LINES, TILE_GROUND),
            Piece::Head(h) => (h.x, h.y, HEAD_BYTES, HEAD_LINES, HEAD_GROUND),
            Piece::Cupid(c) => (c.x, c.y, CUPID_BYTES, CUPID_LINES, TILE_GROUND),
            Piece::Present(p) => (p.x, p.y, PRESENT_BYTES, PRESENT_LINES, TILE_GROUND),
            Piece::Creature(c) => (c.x, c.y, CREATURE_BYTES, CREATURE_LINES, TILE_GROUND),
        }
    }
}

/// A piece as the game drew it.
#[derive(Clone, Debug)]
struct NotedPiece {
    piece: Piece,
    bytes: Vec<u8>,
}

/// The 2-bit pixels of a byte, left to right.
fn pixels(b: u8) -> [u8; 4] {
    [b >> 6, (b >> 4) & 3, (b >> 2) & 3, b & 3]
}

/// The original walking dog's sprite, in pixels.
pub const WALKING_DOG_SIZE: (u32, u32) = (32, 15);

/// One of the cheese room's mice out of its hole, as the original drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoleMouse {
    /// Which of the room's mice it is.
    pub index: usize,
    /// Its ink, in pixels.
    pub ink: Rect,
    /// The pixel row its feet stand on when it is all the way out: the lip
    /// of its hole.
    pub lip: u32,
}

/// The cat diving through the cheese room's holes, as the original draws
/// it: into one hole and out of the one paired with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dive {
    /// The hole it goes into and the one it comes out of: the block the
    /// original draws the dive in, in pixels.
    pub from: Rect,
    pub to: Rect,
    /// How far along: the original's step, 12 down to 0 by twos (12, 10
    /// and 8 going in, the rest coming out).
    pub step: u8,
}

/// The pixel at byte `offset` of the screen, as a `w` by `h` rectangle.
pub fn rect_at(offset: usize, w: u32, h: u32) -> Rect {
    let in_plane = offset % PLANE_OFFSET;
    Rect {
        x: (in_plane % BYTES_PER_LINE) as u32 * 4,
        y: (in_plane / BYTES_PER_LINE) as u32 * 2 + u32::from(offset >= PLANE_OFFSET),
        w,
        h,
    }
}

/// One of the sleeping dogs room's dogs, as the original drew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SleepingDog {
    /// Which of the room's spots it sleeps on.
    pub spot: usize,
    /// Its picture's block, in pixels.
    pub at: Rect,
    pub facing_left: bool,
    /// How close it is to waking: 0 asleep, 1 stirring, 2 about to wake.
    pub stir: u8,
    /// Its block as the game drew it (with its stir marks).
    drawn: Drawn,
}

/// One of the sleeping dogs room's bowls of food, as the original drew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bowl {
    /// Which of the room's bowls it is.
    pub index: usize,
    /// Its picture's block, in pixels.
    pub at: Rect,
    /// How much food is left in it (0 is empty).
    pub food: u8,
    drawn: Drawn,
}

/// A block of the screen as the game drew it: where it is, and its bytes
/// row by row, for taking it off the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Drawn {
    offset: usize,
    width_bytes: usize,
    rows: usize,
    bytes: Vec<u8>,
}

impl Drawn {
    /// The block of `width_bytes` by `rows` at byte `offset`, as `vram`
    /// has it.
    fn from(vram: &[u8], (offset, width_bytes, rows): (usize, usize, usize)) -> Self {
        let bytes = block_bytes(offset, width_bytes, rows)
            .map(|at| vram.get(at).copied().unwrap_or(0))
            .collect();
        Self {
            offset,
            width_bytes,
            rows,
            bytes,
        }
    }

    /// Its block, in pixels.
    fn rect(&self) -> Rect {
        rect_at(self.offset, self.width_bytes as u32 * 4, self.rows as u32)
    }

    /// Put `wall` back where the game's picture still is on `vram`.
    fn erase_from(&self, vram: &mut [u8], wall: u8) {
        let at = block_bytes(self.offset, self.width_bytes, self.rows);
        for (at, &drawn) in at.zip(&self.bytes) {
            if vram.get(at) == Some(&drawn) {
                vram[at] = wall;
            }
        }
    }
}

/// The byte offset of each byte of a block of `width_bytes` by `rows` at
/// `offset`, row by row, following the screen's interleaved lines.
fn block_bytes(offset: usize, width_bytes: usize, rows: usize) -> impl Iterator<Item = usize> {
    let mut row_start = offset;
    (0..rows).flat_map(move |_| {
        let start = row_start;
        row_start ^= PLANE_OFFSET;
        if row_start & PLANE_OFFSET == 0 {
            row_start += BYTES_PER_LINE;
        }
        start..start + width_bytes
    })
}

/// The byte the sleeping dogs room's floor is made of, behind its dogs and
/// bowls.
pub const DOG_WALL: u8 = 0xAA;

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

    /// The word at `at` on `vram`, if it is on the screen.
    fn word(vram: &[u8], at: usize) -> Option<u16> {
        (at + 1 < vram.len()).then(|| u16::from_le_bytes([vram[at], vram[at + 1]]))
    }

    /// Whether the sprite drawn by this blit is still on `vram`, untouched.
    pub fn is_on(&self, vram: &[u8]) -> bool {
        self.word_offsets()
            .zip(&self.written)
            .all(|(at, &w)| Self::word(vram, at) == Some(w))
    }

    /// Put the saved background back on `vram`.
    pub fn erase_from(&self, vram: &mut [u8]) {
        for (at, &bg) in self.word_offsets().zip(&self.saved) {
            if at + 1 < vram.len() {
                [vram[at], vram[at + 1]] = bg.to_le_bytes();
            }
        }
    }

    /// How much of what the blit drew (its words with sprite pixels) is
    /// still on `vram`, from 0 to 1.
    pub fn intact_drawn(&self, vram: &[u8]) -> f32 {
        let (mut drawn, mut same) = (0, 0);
        for (at, (&w, &mask)) in self.word_offsets().zip(self.written.iter().zip(&self.mask)) {
            if mask == 0xFFFF {
                continue;
            }
            drawn += 1;
            if Self::word(vram, at) == Some(w) {
                same += 1;
            }
        }
        same as f32 / drawn.max(1) as f32
    }

    /// Take the blit off `vram`: the saved background back if it is all
    /// still there, else only where its pixels are.
    fn erase(&self, vram: &mut [u8]) {
        if self.is_on(vram) {
            self.erase_from(vram);
        } else {
            self.erase_sprite_pixels(vram);
        }
    }

    /// How much of the blit is still on `vram` as drawn, from 0 to 1.
    pub fn intact(&self, vram: &[u8]) -> f32 {
        let words = self.saved.len().max(1);
        let same = self
            .word_offsets()
            .zip(&self.written)
            .filter(|&(at, &w)| Self::word(vram, at) == Some(w))
            .count();
        same as f32 / words as f32
    }

    /// Take the sprite's pixels off `vram`, putting the background back
    /// where they are still as the blit wrote them, and leaving whatever
    /// was drawn over them since.
    pub fn erase_sprite_pixels(&self, vram: &mut [u8]) {
        for (at, ((&bg, &w), &mask)) in self
            .word_offsets()
            .zip(self.saved.iter().zip(&self.written).zip(&self.mask))
        {
            let Some(now) = Self::word(vram, at) else {
                continue;
            };
            // Two bits a pixel: the pixels still as written...
            let same = !(now ^ w);
            let same = same & (same >> 1) & 0x5555;
            let same = same | (same << 1);
            // ...where the sprite was drawn.
            let sprite = !mask & same;
            [vram[at], vram[at + 1]] = ((now & !sprite) | (bg & sprite)).to_le_bytes();
        }
    }

    /// The pixels the sprite actually covers (its mask's).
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
    /// The modern look only replaces the sprites where it has their art.
    pub cat_replaceable: bool,
    /// The room the game is playing (a `RoomId`; 0 is the alley).
    pub game_room: u8,
    pub cat: Option<CatInfo>,
    /// The cat's blits not yet erased, each with when it was drawn (a count
    /// shared with the mice's).
    patches: Vec<(u64, CatPatch)>,
    /// Each clothesline's mouse, if it is on the screen.
    mice: [Option<(u64, CatPatch, MouseInfo)>; MICE],
    /// What hangs on each clothesline.
    pub laundry: [Vec<Garment>; MICE],
    /// Where each line's score badge is, while a caught mouse's shows.
    pub badges: [Option<Rect>; MICE],
    /// The litter the game strewed on the pavement ("dirt").
    pub dirt: Vec<Rect>,
    /// The room's broom, while it is on the screen: the byte of the screen
    /// its sprite starts at, and its animation step.
    pub broom: Option<(usize, usize)>,
    /// The cheese room's hole mice, each while it is out.
    hole_mice: [Option<(u64, CatPatch, u32)>; HOLE_MICE],
    /// The cat eating from a bowl, while it is.
    eating: Option<(u64, CatPatch, Eating)>,
    /// The walking dog, while it is on the screen (not carrying the cat).
    walking_dog: Option<(u64, CatPatch, WalkingDog)>,
    /// Cupid's arrow, while it flies.
    arrow: Option<(u64, CatPatch, FlyingArrow)>,
    /// The characters written in the text grid, by cell.
    written: std::collections::HashMap<(u32, u32), Written>,
    /// Cupid's hearts and the bonus screen's heads, by their place.
    pieces: std::collections::HashMap<(u32, u32), NotedPiece>,
    /// The line the won room's bonus is printed on, once the climb is over.
    bonus: Option<u32>,
    /// The cat diving through the cheese, while it is.
    pub dive: Option<Dive>,
    /// The sleeping dogs room's dogs, by spot.
    pub sleeping_dogs: Vec<Option<SleepingDog>>,
    /// The cheese room's caught mice, shown at its top: where each is.
    pub caught: Vec<Rect>,
    /// The sleeping dogs room's bowls, by index.
    pub bowls: Vec<Option<Bowl>>,
    /// The room floor's strips with footprints marked, by strip.
    pub footprints: Vec<Option<Footprints>>,
    drawn: u64,
}

/// The clotheslines, each with its mouse.
pub const MICE: usize = 3;

/// The cheese room's mice.
pub const HOLE_MICE: usize = 4;

/// More blits than this means something drew the cat without erasing it;
/// the oldest are dropped.
const MAX_PATCHES: usize = 4;

/// The cat's last blit must be at least this much intact for the modern look
/// to replace it; less means the game has moved on without saying so. A
/// mouse's, likewise.
const MIN_INTACT: f32 = 0.5;

/// What the modern look replaces on a screen, and where each one was.
#[derive(Debug, Default)]
pub struct Replaced {
    pub cat: Option<(CatInfo, Rect)>,
    /// Each mouse with its sprite's whole block (its feet on the bottom).
    pub mice: Vec<(MouseInfo, Rect)>,
    /// The hole mice.
    pub hole_mice: Vec<HoleMouse>,
    /// The cat eating, and its picture's block.
    pub eating: Option<(Eating, Rect)>,
    /// The walking dog.
    pub dog: Option<WalkingDog>,
    /// Cupid's arrow.
    pub arrow: Option<FlyingArrow>,
    /// The characters written in the text grid still on the screen.
    pub text: Vec<TextCell>,
    /// Cupid's hearts still on the screen (taken off `vram`).
    pub hearts: Vec<HeartTile>,
    /// The bonus screen's heads still on the screen (taken off `vram`).
    pub heads: Vec<BonusHead>,
    /// The line the bonus is printed on, once the climb is over.
    pub bonus: Option<u32>,
    /// The cupids round Cupid's room still on the screen (taken off
    /// `vram`).
    pub cupids: Vec<CupidSpot>,
    /// The presents still lying on Cupid's floors (taken off `vram`).
    pub presents: Vec<PresentSpot>,
    /// The cats walking Cupid's floors (taken off `vram`).
    pub creatures: Vec<CreatureSpot>,
}

impl SceneState {
    pub fn cat_drawn(&mut self, patch: CatPatch, info: CatInfo) {
        if self.patches.len() == MAX_PATCHES {
            self.patches.remove(0);
        }
        self.drawn += 1;
        self.patches.push((self.drawn, patch));
        self.cat = Some(info);
    }

    pub fn cat_erased(&mut self) {
        self.patches.clear();
    }

    pub fn mouse_drawn(&mut self, patch: CatPatch, info: MouseInfo) {
        if let Some(slot) = self.mice.get_mut(info.line) {
            self.drawn += 1;
            *slot = Some((self.drawn, patch, info));
        }
    }

    /// Hole mouse `i` was drawn with this blit; its feet stand on row `lip`
    /// when it is all the way out.
    pub fn hole_mouse_drawn(&mut self, patch: CatPatch, i: usize, lip: u32) {
        if let Some(slot) = self.hole_mice.get_mut(i) {
            self.drawn += 1;
            *slot = Some((self.drawn, patch, lip));
        }
    }

    pub fn hole_mouse_erased(&mut self, i: usize) {
        if let Some(slot) = self.hole_mice.get_mut(i) {
            *slot = None;
        }
    }

    /// The cat eating from a bowl was drawn with this blit.
    pub fn eating_drawn(&mut self, patch: CatPatch, eating: Eating) {
        self.drawn += 1;
        self.eating = Some((self.drawn, patch, eating));
    }

    /// The game took the eating cat off the screen.
    pub fn eating_erased(&mut self) {
        self.eating = None;
    }

    /// The game wrote `cell`'s character; `vram` is the screen after.
    pub fn text_written(&mut self, cell: TextCell, vram: &[u8]) {
        let mut bytes = [0u8; 16];
        for (b, at) in bytes.iter_mut().zip(cell_bytes(cell.col, cell.row)) {
            *b = vram.get(at).copied().unwrap_or(0);
        }
        self.written
            .insert((cell.col, cell.row), Written { cell, bytes });
    }

    /// The game left the screen its pieces (hearts, heads) were drawn on.
    pub fn pieces_gone(&mut self) {
        self.pieces.clear();
        self.arrow = None;
        self.bonus = None;
    }

    /// The game drew Cupid's `tile`; `vram` is the screen after.
    pub fn heart_drawn(&mut self, tile: HeartTile, vram: &[u8]) {
        self.piece_drawn(Piece::Heart(tile), vram);
    }

    /// The game drew a present; `vram` is the screen after.
    pub fn present_drawn(&mut self, spot: PresentSpot, vram: &[u8]) {
        self.piece_drawn(Piece::Present(spot), vram);
    }

    /// The game took the present at (`x`, `y`) away (picked up, or eaten).
    pub fn present_gone(&mut self, x: u32, y: u32) {
        self.pieces.remove(&(x, y));
    }

    /// The game drew a cat on Cupid's floors; `vram` is the screen after.
    pub fn creature_drawn(&mut self, spot: CreatureSpot, vram: &[u8]) {
        self.piece_drawn(Piece::Creature(spot), vram);
    }

    /// The game wiped the cat it drew at (`x`, `y`).
    pub fn creature_gone(&mut self, x: u32, y: u32) {
        self.pieces.remove(&(x, y));
    }

    /// The game drew the cupid in `spot`'s cell; `vram` is the screen after.
    pub fn cupid_drawn(&mut self, spot: CupidSpot, vram: &[u8]) {
        self.piece_drawn(Piece::Cupid(spot), vram);
    }

    /// The game drew a head of the bonus screen; `vram` is the screen after.
    pub fn head_drawn(&mut self, head: BonusHead, vram: &[u8]) {
        self.bonus = None;
        self.piece_drawn(Piece::Head(head), vram);
    }

    /// The climb is over and the game prints the bonus on line `y`.
    pub fn bonus_shown(&mut self, y: u32) {
        self.bonus = Some(y);
    }

    fn piece_drawn(&mut self, piece: Piece, vram: &[u8]) {
        let (x, y, bytes, lines, _) = piece.shape();
        let bytes = rect_bytes(x, y, bytes, lines)
            .map(|at| vram.get(at).copied().unwrap_or(0))
            .collect();
        self.pieces.insert((x, y), NotedPiece { piece, bytes });
    }

    /// Take the noted pieces off `vram` (the pixels of each still as the
    /// game drew them go back to the colour under it), and say which are
    /// still there: a third of their pixels unchanged (an arrow flying by
    /// covers some), and half of the colour around the ink (a black heart
    /// on a screen cleared to black is gone).
    fn erase_pieces(&self, vram: &mut [u8]) -> Vec<Piece> {
        let mut kept_pieces = Vec::new();
        for t in self.pieces.values() {
            let (x, y, bytes, lines, ground) = t.piece.shape();
            let at: Vec<usize> = rect_bytes(x, y, bytes, lines).collect();
            let (mut all, mut kept, mut under, mut under_kept) = (0, 0, 0, 0);
            for (&a, &b) in at.iter().zip(&t.bytes) {
                let Some(&now) = vram.get(a) else {
                    continue;
                };
                for (p, q) in pixels(b).into_iter().zip(pixels(now)) {
                    all += 1;
                    kept += usize::from(p == q);
                    if p == ground {
                        under += 1;
                        under_kept += usize::from(q == ground);
                    }
                }
            }
            if all == 0 || kept * 3 < all || under_kept * 2 < under {
                continue;
            }
            for (&a, &b) in at.iter().zip(&t.bytes) {
                let Some(now) = vram.get_mut(a) else {
                    continue;
                };
                let mut out = 0u8;
                for (p, q) in pixels(b).into_iter().zip(pixels(*now)) {
                    out = (out << 2) | if p == q { ground } else { q };
                }
                *now = out;
            }
            kept_pieces.push(t.piece);
        }
        kept_pieces.sort_by_key(|p| {
            let (x, y, ..) = p.shape();
            (y, x)
        });
        kept_pieces
    }

    /// The walking dog was drawn with this blit.
    pub fn dog_drawn(&mut self, patch: CatPatch, dog: WalkingDog) {
        self.drawn += 1;
        self.walking_dog = Some((self.drawn, patch, dog));
    }

    /// Cupid's arrow was drawn with this blit.
    pub fn arrow_drawn(&mut self, patch: CatPatch, arrow: FlyingArrow) {
        self.drawn += 1;
        self.arrow = Some((self.drawn, patch, arrow));
    }

    /// The game took the walking dog off the screen, or it is carrying the
    /// cat (which the modern look leaves to the original).
    pub fn dog_gone(&mut self) {
        self.walking_dog = None;
    }

    /// The room with the holes is gone.
    pub fn hole_mice_gone(&mut self) {
        self.hole_mice = Default::default();
    }

    pub fn mouse_erased(&mut self, line: usize) {
        if let Some(slot) = self.mice.get_mut(line) {
            *slot = None;
        }
        if let Some(badge) = self.badges.get_mut(line) {
            *badge = None;
        }
    }

    /// The game moved the screen's bytes in `ranges` by `by` bytes (a
    /// clothesline scrolling, with the cat hanging on it and its mouse): the
    /// blits lying wholly in them moved with them.
    pub fn bytes_moved(&mut self, ranges: &[std::ops::Range<usize>], by: isize) {
        let inside = |p: &CatPatch| {
            p.word_offsets().all(|at| {
                ranges
                    .iter()
                    .any(|r| r.contains(&at) && r.contains(&(at + 1)))
            })
        };
        // The cat rides along (four pixels a byte) if its last blit does.
        if self.patches.last().is_some_and(|(_, p)| inside(p))
            && let Some(cat) = &mut self.cat
        {
            cat.x = cat.x.wrapping_add_signed(by as i32 * 4);
        }
        let patches = self.patches.iter_mut().map(|(_, p)| p);
        let mice = self.mice.iter_mut().flatten().map(|(_, p, _)| p);
        for p in patches.chain(mice) {
            if inside(p) {
                p.offset = p.offset.wrapping_add_signed(by);
            }
        }
    }

    /// The screen was drawn afresh: no mouse is on it, nor any badge, nor
    /// litter.
    /// The game cleared the screen: no sprite it drew is on it any more,
    /// whatever its pixels look like (a black cat on a black screen still
    /// matches them).
    pub fn sprites_gone(&mut self) {
        self.written.clear();
        self.pieces.clear();
        self.cat = None;
        self.patches.clear();
        self.mice = Default::default();
        self.hole_mice = Default::default();
        self.eating = None;
        self.walking_dog = None;
        self.arrow = None;
    }

    pub fn mice_gone(&mut self) {
        self.mice = Default::default();
        self.badges = Default::default();
        self.dirt.clear();
    }

    /// The game marked `count` footprints on the floor's strip `zone`, with
    /// `marker` at byte `offset` (`floor` is its marker for none). A new
    /// footprint was laid walking left or right (`walking_left`), or the
    /// broom swept one away (None).
    pub fn footprints_marked(
        &mut self,
        zone: usize,
        offset: usize,
        count: usize,
        marker: [u16; FOOTPRINT_ROWS],
        floor: [u16; FOOTPRINT_ROWS],
        walking_left: Option<bool>,
    ) {
        if self.footprints.len() <= zone {
            self.footprints.resize(zone + 1, None);
        }
        let in_plane = offset % PLANE_OFFSET;
        let strip = self.footprints[zone].get_or_insert_with(|| Footprints {
            at: Rect {
                x: (in_plane % BYTES_PER_LINE) as u32 * 4,
                y: (in_plane / BYTES_PER_LINE) as u32 * 2 + u32::from(offset >= PLANE_OFFSET),
                w: 8,
                h: FOOTPRINT_ROWS as u32,
            },
            walks: Vec::new(),
            offset,
            marker,
            floor,
        });
        strip.marker = marker;
        let last = strip.walks.last().copied().unwrap_or(false);
        strip.walks.resize(count, walking_left.unwrap_or(last));
    }

    /// The game drew sleeping dog `spot`, `stir` close to waking, in the
    /// block of `width_bytes` by `rows` at byte `offset`, as `vram` now has
    /// it.
    pub fn sleeping_dog_drawn(
        &mut self,
        spot: usize,
        block: (usize, usize, usize),
        facing_left: bool,
        stir: u8,
        vram: &[u8],
    ) {
        if self.sleeping_dogs.len() <= spot {
            self.sleeping_dogs.resize(spot + 1, None);
        }
        let drawn = Drawn::from(vram, block);
        self.sleeping_dogs[spot] = Some(SleepingDog {
            spot,
            at: drawn.rect(),
            facing_left,
            stir,
            drawn,
        });
    }

    /// The game drew bowl `index`, with `food` left in it, in the block of
    /// `width_bytes` by `rows` at byte `offset`, as `vram` now has it.
    pub fn bowl_drawn(
        &mut self,
        index: usize,
        block: (usize, usize, usize),
        food: u8,
        vram: &[u8],
    ) {
        if self.bowls.len() <= index {
            self.bowls.resize(index + 1, None);
        }
        let drawn = Drawn::from(vram, block);
        self.bowls[index] = Some(Bowl {
            index,
            at: drawn.rect(),
            food,
            drawn,
        });
    }

    /// Sleeping dog `spot` woke up and left.
    pub fn sleeping_dog_gone(&mut self, spot: usize) {
        if let Some(dog) = self.sleeping_dogs.get_mut(spot) {
            *dog = None;
        }
    }

    /// The game strewed a piece of litter, `width_words` by `rows`, at byte
    /// `offset` of the screen.
    pub fn dirt_drawn(&mut self, offset: usize, width_words: usize, rows: usize) {
        let in_plane = offset % PLANE_OFFSET;
        self.dirt.push(Rect {
            x: (in_plane % BYTES_PER_LINE) as u32 * 4,
            y: (in_plane / BYTES_PER_LINE) as u32 * 2 + u32::from(offset >= PLANE_OFFSET),
            w: width_words as u32 * 8,
            h: rows as u32,
        });
    }

    /// A caught mouse's score badge, 16 by 8 pixels, went at byte `offset`
    /// of the screen on `line`.
    pub fn badge_shown(&mut self, line: usize, offset: usize) {
        let in_plane = offset % PLANE_OFFSET;
        if let Some(badge) = self.badges.get_mut(line) {
            *badge = Some(Rect {
                x: (in_plane % BYTES_PER_LINE) as u32 * 4,
                y: (in_plane / BYTES_PER_LINE) as u32 * 2 + u32::from(offset >= PLANE_OFFSET),
                w: 16,
                h: 8,
            });
        }
    }

    /// Take the cat and the mice off `vram`, where the game says they can be
    /// replaced and their last blits are still there (things drawn over part
    /// of them, a thrown object, a mouse, stay), and the room floor's
    /// footprint markers. Returns where the cat and the mice were.
    pub fn remove(&self, vram: &mut [u8; FRAMEBUFFER_SIZE]) -> Replaced {
        // The written characters still as the game wrote them: their cell
        // goes back to its own colour (the modern look sets the text).
        let mut text: Vec<TextCell> = Vec::new();
        for w in self.written.values() {
            let at: Vec<usize> = cell_bytes(w.cell.col, w.cell.row).collect();
            if at
                .iter()
                .zip(&w.bytes)
                .all(|(&a, &b)| vram.get(a) == Some(&b))
            {
                let fill = [0x00, 0x55, 0xAA, 0xFF][usize::from(w.cell.bg & 3)];
                for a in at {
                    vram[a] = fill;
                }
                text.push(w.cell);
            }
        }
        text.sort_by_key(|c| (c.row, c.col));
        let mut replaced = self.remove_sprites(vram);
        replaced.text = text;
        replaced.bonus = self.bonus;
        for piece in self.erase_pieces(vram) {
            match piece {
                Piece::Heart(h) => replaced.hearts.push(h),
                Piece::Head(h) => replaced.heads.push(h),
                Piece::Cupid(c) => replaced.cupids.push(c),
                Piece::Present(p) => replaced.presents.push(p),
                Piece::Creature(c) => replaced.creatures.push(c),
            }
        }
        for dog in self.sleeping_dogs.iter().flatten() {
            dog.drawn.erase_from(&mut vram[..], DOG_WALL);
        }
        for bowl in self.bowls.iter().flatten() {
            bowl.drawn.erase_from(&mut vram[..], DOG_WALL);
        }
        // After the cat: what it saved under it may hold a marker.
        for strip in self.footprints.iter().flatten() {
            strip.erase_from(&mut vram[..]);
        }
        replaced
    }

    fn remove_sprites(&self, vram: &mut [u8; FRAMEBUFFER_SIZE]) -> Replaced {
        if !self.cat_replaceable {
            return Replaced::default();
        }
        let cat = self.cat.filter(|_| {
            self.patches
                .last()
                .is_some_and(|(_, p)| p.intact(&vram[..]) >= MIN_INTACT)
        });
        let mice: Vec<_> = self
            .mice
            .iter()
            .flatten()
            .filter(|(_, p, _)| p.intact_drawn(&vram[..]) >= MIN_INTACT)
            .collect();
        let eating = self
            .eating
            .as_ref()
            .filter(|(_, p, _)| p.intact_drawn(&vram[..]) >= MIN_INTACT);
        let dog = self
            .walking_dog
            .as_ref()
            .filter(|(_, p, _)| p.intact_drawn(&vram[..]) >= MIN_INTACT);
        let arrow = self
            .arrow
            .as_ref()
            .filter(|(_, p, _)| p.intact_drawn(&vram[..]) >= MIN_INTACT);
        let hole_mice: Vec<_> = self
            .hole_mice
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some((i, m.as_ref()?)))
            .filter(|(_, (_, p, _))| p.intact_drawn(&vram[..]) >= MIN_INTACT)
            .collect();
        // Newest first: an older blit's background lies under a newer one.
        let mut blits: Vec<(u64, &CatPatch)> = mice
            .iter()
            .map(|(n, p, _)| (*n, p))
            .chain(hole_mice.iter().map(|(_, (n, p, _))| (*n, p)))
            .chain(eating.iter().map(|(n, p, _)| (*n, p)))
            .chain(dog.iter().map(|(n, p, _)| (*n, p)))
            .chain(arrow.iter().map(|(n, p, _)| (*n, p)))
            .collect();
        if cat.is_some() {
            blits.extend(self.patches.iter().map(|(n, p)| (*n, p)));
        }
        blits.sort_by_key(|&(n, _)| std::cmp::Reverse(n));
        for (_, patch) in blits {
            patch.erase(&mut vram[..]);
        }
        let cat_rect = self
            .patches
            .iter()
            .filter_map(|(_, p)| p.visible_rect())
            .reduce(|a, b| {
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                Rect {
                    x,
                    y,
                    w: (a.x + a.w).max(b.x + b.w) - x,
                    h: (a.y + a.h).max(b.y + b.h) - y,
                }
            });
        Replaced {
            cat: cat.zip(cat_rect),
            mice: mice.iter().map(|(_, p, info)| (*info, p.rect())).collect(),
            eating: eating.map(|(_, p, e)| (*e, p.rect())),
            dog: dog.map(|(_, _, d)| *d),
            arrow: arrow.map(|(_, _, a)| *a),
            text: Vec::new(),
            hearts: Vec::new(),
            heads: Vec::new(),
            bonus: None,
            cupids: Vec::new(),
            presents: Vec::new(),
            creatures: Vec::new(),
            hole_mice: hole_mice
                .iter()
                .filter_map(|&(index, (_, p, lip))| {
                    Some(HoleMouse {
                        index,
                        ink: p.visible_rect()?,
                        lip: *lip,
                    })
                })
                .collect(),
        }
    }
}

/// One of the cats dancing after Cupid's room is won: the corner of the
/// game's sprite, and whether it starts on the other of its two frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dancer {
    pub x: u32,
    pub y: u32,
    pub off_beat: bool,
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
            written: vec![0x1234 & 0x00FF, 0xF0F0, 0x0F0F, 0x0000, 0x0505, 0x0000],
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
            leapt_down: false,
        };
        state.cat_drawn(p.clone(), info);
        assert!(state.remove(&mut vram).cat.is_some());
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
                leapt_down: false,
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
        assert!(state.remove(&mut vram).cat.is_some());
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
        assert!(state.remove(&mut vram).cat.is_none());
        assert_eq!(vram, before);
    }

    #[test]
    fn removes_the_mice_until_the_screen_is_drawn_afresh() {
        let p = patch(0x124);
        let mut vram = drawn(&p);
        let mut state = SceneState {
            cat_replaceable: true,
            ..Default::default()
        };
        let info = MouseInfo {
            line: 1,
            moving: true,
            facing_left: false,
        };
        state.mouse_drawn(p.clone(), info);
        let replaced = state.remove(&mut vram.clone());
        assert!(replaced.cat.is_none());
        assert_eq!(replaced.mice, vec![(info, p.rect())]);
        state.mice_gone();
        assert!(state.remove(&mut vram).mice.is_empty());
    }

    #[test]
    fn follows_a_cat_carried_along_by_its_line() {
        let p = patch(0x124);
        let mut vram = drawn(&p);
        let mut state = state_with(p.clone());
        // The rows the line scrolls: the cat's, in both planes.
        let ranges = [0x100..0x200, PLANE_OFFSET + 0x100..PLANE_OFFSET + 0x200];
        for r in &ranges {
            vram.copy_within(r.clone(), r.start + 1);
        }
        state.bytes_moved(&ranges, 1);
        let replaced = state.remove(&mut vram);
        let (cat, rect) = replaced.cat.expect("still the cat");
        assert_eq!(cat.x, 4);
        assert_eq!(rect.x, p.rect().x + 4);
        // Blits outside the moved bytes stay where they are.
        let mut state = state_with(p.clone());
        state.bytes_moved(
            &[0x300..0x400, PLANE_OFFSET + 0x300..PLANE_OFFSET + 0x400],
            1,
        );
        assert!(state.remove(&mut drawn(&p)).cat.is_some());
    }

    /// A present taken off its floor is gone at once, though the empty
    /// place looks like the room's colour it was drawn on.
    #[test]
    fn a_present_picked_up_is_gone() {
        let mut state = SceneState {
            cat_replaceable: true,
            ..Default::default()
        };
        let mut vram = [0u8; FRAMEBUFFER_SIZE];
        // The room's colour (1) everywhere, a present's ink on it.
        vram.fill(0x55);
        let spot = PresentSpot {
            x: 100,
            y: 120,
            index: 2,
        };
        for at in rect_bytes(spot.x, spot.y, PRESENT_BYTES, PRESENT_LINES).step_by(2) {
            vram[at] = 0xFF;
        }
        state.present_drawn(spot, &vram[..]);
        assert_eq!(state.remove(&mut vram).presents, vec![spot]);
        state.present_gone(spot.x, spot.y);
        assert!(state.remove(&mut vram).presents.is_empty());
    }
}
