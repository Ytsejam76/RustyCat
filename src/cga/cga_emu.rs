use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use bytemuck::{cast_slice, cast_slice_mut};
use font8x8::legacy::BASIC_LEGACY as FONT8x8;
use pixels::Pixels;

use crate::scene::{
    Bowl, CatInfo, CatPatch, Dancer, Dive, Eating, FOOTPRINT_ROWS, Footprints, Garment, HoleMouse,
    MouseInfo, PoolScene, Rect, SceneState, SleepingDog,
};
use crate::screen_metrics::SCREEN;
use crate::sound::effects::Effect;

// --- Geometry & CGA layout ---
pub const WIDTH: usize = SCREEN.width;
pub const HEIGHT: usize = SCREEN.height;

pub const CENTER_X: usize = SCREEN.center_x;
pub const PLANE_OFFSET: usize = SCREEN.plane_offset;
pub const PLANE_OFFSET_W: usize = SCREEN.plane_offset_words;
pub const MID_PLANE_0: usize = SCREEN.mid_plane_0;
pub const MID_PLANE_1: usize = SCREEN.mid_plane_1;
pub const BYTES_PER_LINE: usize = SCREEN.bytes_per_line;
pub const WORDS_PER_LINE: usize = SCREEN.words_per_line;

pub const TEXT_WIDTH: usize = SCREEN.text_width;
pub const TEXT_HEIGHT: usize = SCREEN.text_height;
pub const BYTES_PER_PIXEL: usize = SCREEN.bytes_per_pixel;

pub const PLANE_SIZE: usize = SCREEN.plane_size;
pub const FRAMEBUFFER_SIZE: usize = SCREEN.framebuffer_size;

const CGA_PALETTE: [[[u8; 3]; 4]; 2] = [
    [
        [0x00, 0x00, 0x00], // Black
        [0x00, 0xAA, 0xAA], // Cyan
        [0xAA, 0x00, 0xAA], // Magenta
        [0xAA, 0xAA, 0xAA], // White
    ],
    [
        [0x00, 0x00, 0x00], // Black
        [0xAA, 0x00, 0x00], // Red
        [0x00, 0xAA, 0x00], // Green
        [0xAA, 0x55, 0x00], // Brown
    ],
];

/// The 16 CGA colours, for the background (colour 0) register.
const CGA_COLORS: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0xAA],
    [0x00, 0xAA, 0x00],
    [0x00, 0xAA, 0xAA],
    [0xAA, 0x00, 0x00],
    [0xAA, 0x00, 0xAA],
    [0xAA, 0x55, 0x00],
    [0xAA, 0xAA, 0xAA],
    [0x55, 0x55, 0x55],
    [0x55, 0x55, 0xFF],
    [0x55, 0xFF, 0x55],
    [0x55, 0xFF, 0xFF],
    [0xFF, 0x55, 0x55],
    [0xFF, 0x55, 0xFF],
    [0xFF, 0xFF, 0x55],
    [0xFF, 0xFF, 0xFF],
];

/// 2-byte aligned byte array so &mut [u8] ⟶ &mut [u16] is always properly aligned.
#[repr(align(2))]
pub struct AlignedU8<const N: usize>(pub [u8; N]);

impl<const N: usize> Deref for AlignedU8<N> {
    type Target = [u8; N];
    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<const N: usize> DerefMut for AlignedU8<N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<const N: usize> AsRef<[u8]> for AlignedU8<N> {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}
impl<const N: usize> AsMut<[u8]> for AlignedU8<N> {
    #[inline]
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

// ---- Writer guards over aligned storage ----
pub struct FrameWriterU8<'a>(MutexGuard<'a, Box<AlignedU8<FRAMEBUFFER_SIZE>>>);
impl<'a> Deref for FrameWriterU8<'a> {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().as_ref()
    }
}
impl<'a> DerefMut for FrameWriterU8<'a> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().as_mut()
    }
}

pub struct FrameWriterU16<'a>(MutexGuard<'a, Box<AlignedU8<FRAMEBUFFER_SIZE>>>);
impl<'a> Deref for FrameWriterU16<'a> {
    type Target = [u16];
    #[inline]
    fn deref(&self) -> &Self::Target {
        cast_slice::<u8, u16>(self.0.as_ref().as_ref())
    }
}
impl<'a> DerefMut for FrameWriterU16<'a> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        cast_slice_mut::<u8, u16>(self.0.as_mut().as_mut())
    }
}

/// A presented frame: VRAM, palette and background.
type ShownFrame = (Box<[u8; FRAMEBUFFER_SIZE]>, u8, u8);

/// The alley's bins: each one's top left pixel and height, and the screen as
/// it was when they had just been drawn.
pub struct Bins {
    pub at: Vec<(usize, usize, usize)>,
    pub image: Arc<[u8; FRAMEBUFFER_SIZE]>,
}

/// Something the game asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiRequest {
    Fullscreen(bool),
    Look(crate::config::Look),
    Quit,
}

pub struct Framebuffer {
    /// The start menu, while it is up (the modern look draws it).
    menu: Mutex<Option<crate::menu::Menu>>,
    /// What the game asks of the window, not yet done.
    requests: Mutex<Vec<UiRequest>>,
    /// The window is full screen.
    fullscreen: AtomicBool,
    buf: Mutex<Box<AlignedU8<FRAMEBUFFER_SIZE>>>,
    needs_redraw: AtomicBool,
    current_palette: AtomicU8,
    background: AtomicU8,
    /// What the window shows: VRAM, palette and background of the last
    /// frame presented, to skip presenting an identical one.
    shown: Mutex<Option<ShownFrame>>,
    /// Where the cat is, for the modern look.
    scene: Mutex<SceneState>,
    /// The window shows the modern look: the game caps the cat's speed.
    modern_look: AtomicBool,
    /// The title screen is up: the modern look draws its own backdrop.
    title: AtomicBool,
    /// How many fences the game has built: the modern look shuffles its
    /// planks anew for each.
    fence: AtomicU32,
    /// The screen just after the game drew its last fence, before anything
    /// went over it: where the screen still matches it, it is the fence.
    fence_image: Mutex<Option<Arc<[u8; FRAMEBUFFER_SIZE]>>>,
    /// The bins of the alley as they were last drawn.
    bins: Mutex<Option<Arc<Bins>>>,
    /// The white cat popping out of a bin (see `Framebuffer::bin_pop`).
    bin_pop: Mutex<Option<(usize, usize)>>,
    /// Sounds the modern look's pictures made, not yet played.
    heard: Mutex<Vec<Effect>>,
    /// The object thrown from a window (see `Framebuffer::thrown`).
    thrown: Mutex<Option<ThrownObject>>,
    /// What is in the pool, while the game is in it.
    pool: Mutex<Option<Arc<PoolScene>>>,
    couple: Mutex<Option<(u32, u32)>>,
    /// The dancing cats, while they dance.
    dancers: Mutex<Option<Arc<Vec<Dancer>>>>,
    /// The room on the screen and the screen as the game drew it, before
    /// anything moved in it.
    room: Mutex<Option<(u8, Arc<[u8; FRAMEBUFFER_SIZE]>)>>,
    /// The library's moving things (see `LibraryThings`).
    library: Mutex<LibraryThings>,
    /// The bird cage room's cage and bird (see `AviaryThings`).
    aviary: Mutex<AviaryThings>,
}

/// The library's spider and flower pots, as the modern look draws them.
#[derive(Clone, Copy, Debug, Default)]
pub struct LibraryThings {
    /// The top left corner of the spider's picture, once it is drawn.
    pub spider: Option<(u32, u32)>,
    /// The flower pots still there, and the corner of each one's patch.
    pub pots: [bool; 3],
    pub pot_at: [(u32, u32); 3],
}

/// The bird cage room's cage and bird, as the modern look draws them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AviaryThings {
    /// The cage's sprite's corner, and whether it lies broken.
    pub cage: Option<(u32, u32, bool)>,
    /// The way it was last pushed: -1 left, 1 right.
    pub pushed: i8,
    /// The bird, once out: its corner, and the way it is going across and
    /// down.
    pub bird: Option<(u32, u32, i8, i8)>,
}

/// An object thrown from a window, as the modern look draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrownObject {
    /// The left pixel and top row of the original's sprite.
    pub x: usize,
    pub y: usize,
    /// Which of the original's four objects the game threw (its sprite).
    pub kind: usize,
    /// Which drawing stands for it, and how far it has turned, degrees.
    pub shape: usize,
    pub angle: f32,
    /// How many times the cat has sent it back.
    pub bounces: u8,
}

/// What the modern look draws from: the screen without the cat, and the cat.
pub struct ModernFrame {
    /// The start menu, while it is up.
    pub menu: Option<crate::menu::Menu>,
    pub vram: Box<[u8; FRAMEBUFFER_SIZE]>,
    pub palette: u8,
    pub background: u8,
    pub cat: Option<(CatInfo, Rect)>,
    /// The clothesline mice, where the modern look replaces them.
    pub mice: Vec<(MouseInfo, Rect)>,
    /// The cheese room's mice peeking out of their holes: where each
    /// original mouse's ink is.
    pub hole_mice: Vec<HoleMouse>,
    /// The cat eating from a bowl, and its picture's block.
    pub eating: Option<(Eating, Rect)>,
    /// The walking dog, where the modern look replaces it.
    pub dog: Option<crate::scene::WalkingDog>,
    /// Cupid's arrow, where the modern look replaces it.
    pub arrow: Option<crate::scene::FlyingArrow>,
    /// The characters the game wrote in its text grid, still on the screen
    /// (taken off `vram`: the modern look sets them in its own lettering).
    pub text: Vec<crate::scene::TextCell>,
    /// Cupid's hearts still on the screen (taken off `vram`).
    pub hearts: Vec<crate::scene::HeartTile>,
    /// The bonus screen's heads still on the screen (taken off `vram`).
    pub heads: Vec<crate::scene::BonusHead>,
    /// The line the bonus is printed on, once the climb is over.
    pub bonus: Option<u32>,
    /// The cupids round Cupid's room still on the screen (taken off `vram`).
    pub cupids: Vec<crate::scene::CupidSpot>,
    /// The presents still lying on Cupid's floors (taken off `vram`).
    pub presents: Vec<crate::scene::PresentSpot>,
    /// The cats walking Cupid's floors (taken off `vram`).
    pub creatures: Vec<crate::scene::CreatureSpot>,
    /// What hangs on each clothesline.
    pub laundry: [Vec<Garment>; crate::scene::MICE],
    /// The caught mice's score badges: their line and place.
    pub badges: Vec<(usize, Rect)>,
    /// The litter strewn on the pavement.
    pub dirt: Vec<Rect>,
    /// The game is in the alley (where the modern look has its art).
    pub alley: bool,
    /// The room the game is playing (a `RoomId`; 0 is the alley).
    pub game_room: u8,
    /// The game is on its title screen.
    pub title: bool,
    /// Which fence the game built last (a count): a new one means new planks.
    pub fence: u32,
    /// The screen as the last fence was drawn (see `Framebuffer::fence_drawn`).
    pub fence_image: Option<Arc<[u8; FRAMEBUFFER_SIZE]>>,
    /// The alley's bins (see `Framebuffer::bins_drawn`).
    pub bins: Option<Arc<Bins>>,
    /// The white cat out of a bin (see `Framebuffer::bin_pop`).
    pub bin_pop: Option<(usize, usize)>,
    /// The object thrown from a window (see `Framebuffer::thrown`).
    pub thrown: Option<ThrownObject>,
    /// What is in the pool (see `Framebuffer::set_pool`).
    pub pool: Option<Arc<PoolScene>>,
    /// Where the couple of the love scene are (the corner of the game's
    /// sprite), while they are on the screen.
    pub couple: Option<(u32, u32)>,
    /// The cats dancing on a screen of their own, after Cupid's room.
    pub dancers: Option<Arc<Vec<Dancer>>>,
    /// The room on the screen and the screen as the game drew it (see
    /// `Framebuffer::room_drawn`).
    pub room: Option<(u8, Arc<[u8; FRAMEBUFFER_SIZE]>)>,
    /// The library's spider and pots, while its room is the one drawn.
    pub library: LibraryThings,
    /// The cage and bird, while the bird cage room is the one drawn.
    pub aviary: AviaryThings,
    /// The room's broom: the byte its sprite starts at, and its step.
    pub broom: Option<(usize, usize)>,
    /// The room floor's strips with footprints on them.
    pub footprints: Vec<Footprints>,
    /// The cat diving through the cheese, while it is.
    pub dive: Option<Dive>,
    /// The sleeping dogs room's dogs.
    pub sleeping_dogs: Vec<SleepingDog>,
    /// The sleeping dogs room's bowls.
    pub bowls: Vec<Bowl>,
    /// The cheese room's caught mice, shown at its top.
    pub caught: Vec<Rect>,
}

impl Default for Framebuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Framebuffer {
    pub fn new() -> Self {
        Self {
            menu: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
            fullscreen: AtomicBool::new(false),
            buf: Mutex::new(Box::new(AlignedU8([0u8; FRAMEBUFFER_SIZE]))),
            needs_redraw: AtomicBool::new(false),
            current_palette: AtomicU8::new(0),
            background: AtomicU8::new(0),
            shown: Mutex::new(None),
            scene: Mutex::new(SceneState::default()),
            modern_look: AtomicBool::new(false),
            title: AtomicBool::new(false),
            fence: AtomicU32::new(0),
            fence_image: Mutex::new(None),
            bins: Mutex::new(None),
            bin_pop: Mutex::new(None),
            heard: Mutex::default(),
            thrown: Mutex::new(None),
            pool: Mutex::new(None),
            couple: Mutex::new(None),
            dancers: Mutex::default(),
            room: Mutex::new(None),
            library: Mutex::default(),
            aviary: Mutex::default(),
        }
    }

    /// Called by the game as the start menu comes up (with it), changes and
    /// goes (with None).
    pub fn set_menu(&self, menu: Option<crate::menu::Menu>) {
        let mut shown = self.menu.lock().expect("menu mutex poisoned");
        if *shown != menu {
            *shown = menu;
            self.needs_redraw.store(true, Ordering::Release);
        }
    }

    /// The game asks the window for something.
    pub fn request(&self, request: UiRequest) {
        self.requests
            .lock()
            .expect("requests mutex poisoned")
            .push(request);
    }

    /// What the game has asked of the window since last asked.
    pub fn take_requests(&self) -> Vec<UiRequest> {
        std::mem::take(&mut *self.requests.lock().expect("requests mutex poisoned"))
    }

    /// Set by the window as it goes full screen or back.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.fullscreen.store(fullscreen, Ordering::Release);
    }

    pub fn fullscreen(&self) -> bool {
        self.fullscreen.load(Ordering::Acquire)
    }

    /// Set by the window when the look changes.
    pub fn set_modern_look(&self, modern: bool) {
        self.modern_look.store(modern, Ordering::Release);
    }

    /// Whether the window shows the modern look.
    pub fn modern_look(&self) -> bool {
        self.modern_look.load(Ordering::Acquire)
    }

    /// Called by the game each time it builds a fence (and so draws the
    /// alley afresh, without mice).
    pub fn new_fence(&self) {
        self.fence.fetch_add(1, Ordering::AcqRel);
        self.scene().mice_gone();
        self.room_left();
    }

    /// The screen as it is now.
    fn snapshot(&self) -> Arc<[u8; FRAMEBUFFER_SIZE]> {
        let mut image = Box::new([0u8; FRAMEBUFFER_SIZE]);
        image.copy_from_slice(
            self.buf
                .lock()
                .expect("framebuffer mutex poisoned")
                .as_ref()
                .as_ref(),
        );
        Arc::from(image)
    }

    /// Called by the game once it has drawn a fence: the screen as it is now
    /// tells the modern look which pixels are the fence.
    pub fn fence_drawn(&self) {
        *self.fence_image.lock().expect("fence image mutex poisoned") = Some(self.snapshot());
    }

    /// Called by the game once it has drawn the alley's bins, `at` their top
    /// left pixels and heights: the screen as it is now tells the modern
    /// look which pixels are still theirs.
    pub fn bins_drawn(&self, at: Vec<(usize, usize, usize)>) {
        let bins = Bins {
            at,
            image: self.snapshot(),
        };
        *self.bins.lock().expect("bins mutex poisoned") = Some(Arc::new(bins));
        self.bin_pop(None);
        self.thrown(None);
    }

    /// Called by the game as an object thrown from a window flies, None once
    /// it is gone. The modern look draws it itself.
    pub fn thrown(&self, item: Option<ThrownObject>) {
        *self.thrown.lock().expect("thrown mutex poisoned") = item;
    }

    /// Called by the game as the white cat comes out of a bin or goes back:
    /// its left pixel and how many rows of it show, None once it is gone.
    /// The modern look moves that bin's lid with it.
    pub fn bin_pop(&self, pop: Option<(usize, usize)>) {
        *self.bin_pop.lock().expect("bin pop mutex poisoned") = pop;
    }

    /// Called by the modern look when a picture makes a sound.
    pub fn heard(&self, effect: Effect) {
        self.heard
            .lock()
            .expect("heard mutex poisoned")
            .push(effect);
    }

    /// The sounds made since last asked, for the game to play.
    pub(crate) fn take_heard(&self) -> Vec<Effect> {
        std::mem::take(&mut *self.heard.lock().expect("heard mutex poisoned"))
    }

    /// Called by the game as the pool changes, and with None as it leaves:
    /// the modern look draws the pool from this alone.
    pub fn set_pool(&self, pool: Option<PoolScene>) {
        *self.pool.lock().expect("pool mutex poisoned") = pool.map(Arc::new);
        self.set_needs_redraw();
    }

    /// Called by the game as the couple of the love scene move (None: they
    /// are gone); in the modern look it draws them, the game does not.
    pub fn set_couple(&self, at: Option<(u32, u32)>) {
        *self.couple.lock().expect("couple mutex poisoned") = at;
        self.set_needs_redraw();
    }

    /// Called by the game as the cats start dancing and when they stop.
    pub fn set_dancers(&self, dancers: Option<Vec<Dancer>>) {
        *self.dancers.lock().expect("dancers mutex poisoned") = dancers.map(Arc::new);
        self.set_needs_redraw();
    }

    /// Called by the game once it has drawn room `room`'s fixed parts: what
    /// changes on the screen from now on moves in the room.
    pub fn room_drawn(&self, room: u8) {
        let image = self.snapshot();
        *self.room.lock().expect("room mutex poisoned") = Some((room, image));
        *self.library.lock().expect("library mutex poisoned") = LibraryThings::default();
        *self.aviary.lock().expect("aviary mutex poisoned") = AviaryThings::default();
        self.scene().broom = None;
    }

    /// The game drew the cage at `cage` (see `AviaryThings`), last pushed
    /// the way `pushed`.
    pub fn cage_drawn(&self, cage: (u32, u32, bool), pushed: i8) {
        let mut aviary = self.aviary.lock().expect("aviary mutex poisoned");
        aviary.cage = Some(cage);
        aviary.pushed = pushed;
    }

    /// The game drew the bird (see `AviaryThings`).
    pub fn bird_drawn(&self, bird: (u32, u32, i8, i8)) {
        self.aviary.lock().expect("aviary mutex poisoned").bird = Some(bird);
    }

    /// The library's flower pots still there (`pots`), and the screen byte
    /// each one's patch starts at.
    pub fn library_pots(&self, pots: [bool; 3], offsets: [usize; 3]) {
        let mut library = self.library.lock().expect("library mutex poisoned");
        library.pots = pots;
        library.pot_at = offsets.map(|offset| {
            let in_plane = offset % PLANE_OFFSET;
            let y = in_plane / BYTES_PER_LINE * 2 + usize::from(offset >= PLANE_OFFSET);
            ((in_plane % BYTES_PER_LINE * 4) as u32, y as u32)
        });
    }

    /// The game drew the library's spider with its corner at `at`.
    pub fn spider_drawn(&self, at: (u32, u32)) {
        self.library.lock().expect("library mutex poisoned").spider = Some(at);
    }

    /// The game is off to another screen than the room it drew.
    pub fn room_left(&self) {
        *self.room.lock().expect("room mutex poisoned") = None;
        let mut scene = self.scene();
        scene.broom = None;
        scene.footprints.clear();
        scene.hole_mice_gone();
        scene.eating_erased();
        scene.dive = None;
        scene.sleeping_dogs.clear();
        scene.bowls.clear();
        scene.caught.clear();
        scene.pieces_gone();
    }

    /// The game is about to mark `count` footprints on the floor's strip
    /// `zone` (see `SceneState::footprints_marked`). Noted before the
    /// marker is drawn, so the modern look never shows the marker itself.
    pub fn footprints_marked(
        &self,
        zone: usize,
        offset: usize,
        count: usize,
        marker: [u16; FOOTPRINT_ROWS],
        floor: [u16; FOOTPRINT_ROWS],
        walking_left: Option<bool>,
    ) {
        self.scene()
            .footprints_marked(zone, offset, count, marker, floor, walking_left);
    }

    /// The game drew the broom at byte `offset` of the screen, at animation
    /// `step`. Called with the screen still locked, so the note and the
    /// pixels go together.
    pub fn broom_drawn(&self, offset: usize, step: usize) {
        self.scene().broom = Some((offset, step));
    }

    /// The game took the broom off the screen.
    pub fn broom_erased(&self) {
        self.scene().broom = None;
    }

    /// Set by the game while its title screen is up.
    pub fn set_title(&self, title: bool) {
        self.title.store(title, Ordering::Release);
    }

    fn scene(&self) -> MutexGuard<'_, SceneState> {
        self.scene.lock().expect("scene mutex poisoned")
    }

    /// The game drew the cat with this blit.
    pub fn cat_drawn(&self, patch: CatPatch, info: CatInfo) {
        self.scene().cat_drawn(patch, info);
    }

    /// The game put the background back over the cat.
    pub fn cat_erased(&self) {
        self.scene().cat_erased();
    }

    /// The game drew a clothesline mouse with this blit.
    pub fn mouse_drawn(&self, patch: CatPatch, info: MouseInfo) {
        self.scene().mouse_drawn(patch, info);
    }

    /// What hangs on clothesline `line` now.
    pub fn laundry(&self, line: usize, garments: &[Garment]) {
        if let Some(l) = self.scene().laundry.get_mut(line) {
            l.clear();
            l.extend_from_slice(garments);
        }
    }

    /// A piece of litter, `width_words` by `rows`, went at byte `offset`.
    pub fn dirt_drawn(&self, offset: usize, width_words: usize, rows: usize) {
        self.scene().dirt_drawn(offset, width_words, rows);
    }

    /// The bytes in `ranges` moved by `by` bytes on the screen.
    pub fn bytes_moved(&self, ranges: &[std::ops::Range<usize>], by: isize) {
        self.scene().bytes_moved(ranges, by);
    }

    /// A caught mouse's score badge went at byte `offset` of the screen.
    pub fn badge_shown(&self, line: usize, offset: usize) {
        self.scene().badge_shown(line, offset);
    }

    /// The game drew mouse `i` of the cheese room's holes with this blit.
    pub fn hole_mouse_drawn(&self, patch: CatPatch, i: usize, lip: u32) {
        self.scene().hole_mouse_drawn(patch, i, lip);
    }

    /// The game drew sleeping dog `spot` (see
    /// `SceneState::sleeping_dog_drawn`): noted from the screen as it is
    /// now.
    pub fn sleeping_dog_drawn(
        &self,
        spot: usize,
        block: (usize, usize, usize),
        facing_left: bool,
        stir: u8,
    ) {
        let vram = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene()
            .sleeping_dog_drawn(spot, block, facing_left, stir, vram.as_ref().as_ref());
    }

    /// The game drew bowl `index` (see `SceneState::bowl_drawn`): noted
    /// from the screen as it is now.
    pub fn bowl_drawn(&self, index: usize, block: (usize, usize, usize), food: u8) {
        let vram = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene()
            .bowl_drawn(index, block, food, vram.as_ref().as_ref());
    }

    /// A mouse the cat caught in the cheese room is shown in `at`.
    pub fn mouse_caught(&self, at: Rect) {
        self.scene().caught.push(at);
    }

    /// Sleeping dog `spot` woke up and left.
    pub fn sleeping_dog_gone(&self, spot: usize) {
        self.scene().sleeping_dog_gone(spot);
    }

    /// The cat is diving through the cheese (see `scene::Dive`), or done.
    pub fn cat_diving(&self, dive: Option<Dive>) {
        self.scene().dive = dive;
    }

    /// The game drew the cat eating with this blit.
    pub fn eating_drawn(&self, patch: CatPatch, eating: Eating) {
        self.scene().eating_drawn(patch, eating);
    }

    /// The game took the eating cat off the screen.
    pub fn eating_erased(&self) {
        self.scene().eating_erased();
    }

    /// The game drew one of Cupid's hearts.
    pub fn heart_drawn(&self, tile: crate::scene::HeartTile) {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene().heart_drawn(tile, g.as_ref().as_ref());
    }

    /// The game drew Cupid's arrow with this blit.
    pub fn arrow_drawn(&self, patch: CatPatch, arrow: crate::scene::FlyingArrow) {
        self.scene().arrow_drawn(patch, arrow);
    }

    /// The game drew a present.
    pub fn present_drawn(&self, spot: crate::scene::PresentSpot) {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene().present_drawn(spot, g.as_ref().as_ref());
    }

    /// The game took the present at (`x`, `y`) away.
    pub fn present_gone(&self, x: u32, y: u32) {
        self.scene().present_gone(x, y);
    }

    /// The game drew a cat on Cupid's floors.
    pub fn creature_drawn(&self, spot: crate::scene::CreatureSpot) {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene().creature_drawn(spot, g.as_ref().as_ref());
    }

    /// The game wiped the cat it drew at (`x`, `y`).
    pub fn creature_gone(&self, x: u32, y: u32) {
        self.scene().creature_gone(x, y);
    }

    /// The game drew the cupid in `spot`'s cell.
    pub fn cupid_drawn(&self, spot: crate::scene::CupidSpot) {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene().cupid_drawn(spot, g.as_ref().as_ref());
    }

    /// The game drew a head of the bonus screen.
    pub fn head_drawn(&self, head: crate::scene::BonusHead) {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene().head_drawn(head, g.as_ref().as_ref());
    }

    /// The climb is over and the game prints the bonus on line `y`.
    pub fn bonus_shown(&self, y: u32) {
        self.scene().bonus_shown(y);
    }

    /// The game wrote a character in its text grid.
    pub fn text_written(&self, cell: crate::scene::TextCell) {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        self.scene().text_written(cell, g.as_ref().as_ref());
    }

    /// The game drew the walking dog with this blit.
    pub fn dog_drawn(&self, patch: CatPatch, dog: crate::scene::WalkingDog) {
        self.scene().dog_drawn(patch, dog);
    }

    /// The walking dog is off the screen, or carrying the cat.
    pub fn dog_gone(&self) {
        self.scene().dog_gone();
    }

    /// The game put the background back over hole mouse `i`.
    pub fn hole_mouse_erased(&self, i: usize) {
        self.scene().hole_mouse_erased(i);
    }

    /// The game put the background back over a line's mouse.
    pub fn mouse_erased(&self, line: usize) {
        self.scene().mouse_erased(line);
    }

    /// Whether the modern look may replace the cat on this screen.
    pub fn set_cat_replaceable(&self, replaceable: bool) {
        let was = std::mem::replace(&mut self.scene().cat_replaceable, replaceable);
        if was != replaceable {
            self.set_needs_redraw();
        }
    }

    /// The game is playing room `room` (a `RoomId`; 0 is the alley).
    pub fn set_game_room(&self, room: u8) {
        let was = std::mem::replace(&mut self.scene().game_room, room);
        if was != room {
            self.set_needs_redraw();
        }
    }

    /// The screen without the cat and the mice, and where they were. VRAM
    /// and their blits are read under the same lock the game writes with, so
    /// they match.
    pub fn modern_frame(&self) -> ModernFrame {
        let mut vram = Box::new([0u8; FRAMEBUFFER_SIZE]);
        let (
            replaced,
            alley,
            laundry,
            badges,
            dirt,
            broom,
            footprints,
            dive,
            sleeping_dogs,
            bowls,
            caught,
        ) = {
            let g = self.buf.lock().expect("framebuffer mutex poisoned");
            vram.copy_from_slice(g.as_ref().as_ref());
            let scene = self.scene();
            let badges = scene
                .badges
                .iter()
                .enumerate()
                .filter_map(|(line, b)| Some((line, (*b)?)))
                .collect();
            (
                scene.remove(&mut vram),
                scene.cat_replaceable && scene.game_room == 0,
                scene.laundry.clone(),
                badges,
                scene.dirt.clone(),
                scene.broom,
                scene.footprints.iter().flatten().cloned().collect(),
                scene.dive,
                scene.sleeping_dogs.iter().flatten().cloned().collect(),
                scene.bowls.iter().flatten().cloned().collect(),
                scene.caught.clone(),
            )
        };
        ModernFrame {
            menu: self.menu.lock().expect("menu mutex poisoned").clone(),
            vram,
            palette: self.current_palette.load(Ordering::Acquire),
            background: self.background.load(Ordering::Acquire),
            cat: replaced.cat,
            mice: replaced.mice,
            hole_mice: replaced.hole_mice,
            eating: replaced.eating,
            dog: replaced.dog,
            arrow: replaced.arrow,
            game_room: self.scene().game_room,
            text: replaced.text,
            hearts: replaced.hearts,
            heads: replaced.heads,
            bonus: replaced.bonus,
            cupids: replaced.cupids,
            presents: replaced.presents,
            creatures: replaced.creatures,
            laundry,
            badges,
            dirt,
            alley,
            title: self.title.load(Ordering::Acquire),
            fence: self.fence.load(Ordering::Acquire),
            fence_image: self
                .fence_image
                .lock()
                .expect("fence image mutex poisoned")
                .clone(),
            bins: self.bins.lock().expect("bins mutex poisoned").clone(),
            bin_pop: *self.bin_pop.lock().expect("bin pop mutex poisoned"),
            thrown: *self.thrown.lock().expect("thrown mutex poisoned"),
            pool: self.pool.lock().expect("pool mutex poisoned").clone(),
            couple: *self.couple.lock().expect("couple mutex poisoned"),
            dancers: self.dancers.lock().expect("dancers mutex poisoned").clone(),
            room: self.room.lock().expect("room mutex poisoned").clone(),
            library: *self.library.lock().expect("library mutex poisoned"),
            aviary: *self.aviary.lock().expect("aviary mutex poisoned"),
            broom,
            footprints,
            dive,
            sleeping_dogs,
            bowls,
            caught,
        }
    }

    #[inline]
    pub fn get_framebuffer(&self) -> Vec<u8> {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        g.as_ref().to_vec()
    }
    #[inline]
    pub fn get_framebuffer_u16(&self) -> Vec<u16> {
        let g = self.buf.lock().expect("framebuffer mutex poisoned");
        cast_slice::<u8, u16>(g.as_ref().as_ref()).to_vec()
    }

    #[inline]
    /// Borrow VRAM for writing; the window redraws afterwards. The flag is
    /// set while the lock is held, so a redraw that sees it waits for the
    /// write to finish.
    pub fn get_framebuffer_mut(&self) -> FrameWriterU8<'_> {
        let guard = self.buf.lock().expect("framebuffer mutex poisoned");
        self.set_needs_redraw();
        FrameWriterU8(guard)
    }
    #[inline]
    pub fn get_framebuffer_u16_mut(&self) -> FrameWriterU16<'_> {
        let guard = self.buf.lock().expect("framebuffer mutex poisoned");
        self.set_needs_redraw();
        FrameWriterU16(guard)
    }

    #[inline]
    pub fn set_needs_redraw(&self) {
        self.needs_redraw.store(true, Ordering::Release);
    }
    #[inline]
    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw.load(Ordering::Acquire)
    }
    #[inline]
    pub fn clear_needs_redraw(&self) {
        self.needs_redraw.store(false, Ordering::Release);
    }

    pub fn clear_screen(&self) {
        let mut w = self.get_framebuffer_mut();
        w.fill(0);
        self.scene().sprites_gone();
        *self.pool.lock().expect("pool mutex poisoned") = None;
        self.set_needs_redraw();
    }

    pub fn poke_byte(&self, offset: usize, value: u8) {
        let mut w = self.get_framebuffer_mut();
        if offset < w.len() {
            w[offset] = value;
        }
    }
    pub fn poke_word(&self, offset: usize, value: u16) {
        let mut w = self.get_framebuffer_mut();
        if offset + 1 < w.len() {
            w[offset] = (value & 0xFF) as u8;
            w[offset + 1] = (value >> 8) as u8;
        }
    }
    pub fn set_word(&self, offset: usize, value: u16) {
        let mut w = self.get_framebuffer_mut();
        if offset + 1 < w.len() {
            w[offset] = (value & 0xFF) as u8;
            w[offset + 1] = (value >> 8) as u8;
        }
        self.set_needs_redraw();
    }
    pub fn fill_linear_w(&self, offset: usize, word_len: usize, value: u16) {
        let mut w = self.get_framebuffer_mut();
        let byte_len = word_len.checked_mul(2).expect("overflow word_len*2");
        assert!(offset + byte_len <= w.len(), "fill_linear_w OOB");
        let lo = (value & 0xFF) as u8;
        let hi = (value >> 8) as u8;
        let mut idx = offset;
        for _ in 0..word_len {
            w[idx] = lo;
            w[idx + 1] = hi;
            idx += 2;
        }
        // A whole plane filled: the screen is being drawn afresh, and the
        // sprites drawn on it before are gone.
        if offset.is_multiple_of(PLANE_OFFSET) && byte_len >= PLANE_SIZE.min(PLANE_OFFSET) {
            self.scene().sprites_gone();
        }
        self.set_needs_redraw();
    }
    pub fn plot_sprite(&self, offset: usize, data: &[u8], height: usize, line_stride: usize) {
        let mut w = self.get_framebuffer_mut();
        for i in 0..height {
            let src = i * line_stride;
            let dst = offset + i * line_stride;
            if src + line_stride <= data.len() && dst + line_stride <= w.len() {
                w[dst..dst + line_stride].copy_from_slice(&data[src..src + line_stride]);
            }
        }
    }

    /// Snapshot CGA under the lock, then convert & render without holding the lock.
    /// Present VRAM in the window. Unless `force` (the window itself asked,
    /// e.g. after a resize), a frame identical to the one shown is skipped:
    /// the game often redraws the same pixels.
    pub fn redraw(&self, pixels: &mut Pixels, force: bool) {
        let mut snapshot = Box::new([0u8; FRAMEBUFFER_SIZE]);
        {
            let g = self.buf.lock().expect("framebuffer mutex poisoned");
            snapshot.copy_from_slice(g.as_ref().as_ref());
        }
        let palette_idx = self.current_palette.load(Ordering::Acquire);
        let background = self.background.load(Ordering::Acquire);
        {
            let mut shown = self.shown.lock().expect("shown frame mutex poisoned");
            if !force
                && shown.as_ref().is_some_and(|(fb, p, b)| {
                    **fb == *snapshot && *p == palette_idx && *b == background
                })
            {
                return;
            }
            convert_cga_to_rgba(&snapshot[..], pixels.frame_mut(), palette_idx, background);
            *shown = Some((snapshot, palette_idx, background));
        }
        let _ = pixels.render();
    }
}

pub struct CGAEmulator {
    fb: Arc<Framebuffer>, // shareable VRAM + flag

    // game-only / UI-only mutable fields (NOT shared)
    cursor_x: u32, // pixel x
    /// Whether the text being printed is a won bonus.
    festive: bool,
    cursor_y: u32,   // pixel y
    cursor_col: u32, // 0..TEXT_WIDTH-1
    cursor_row: u32, // 0..TEXT_HEIGHT-1

    fg_color: u32,
    bg_color: u32,
}

impl Default for CGAEmulator {
    fn default() -> Self {
        Self::new()
    }
}

impl CGAEmulator {
    pub fn new() -> Self {
        Self {
            fb: Arc::new(Framebuffer::new()),
            cursor_x: 0,
            festive: false,
            cursor_y: 0,
            cursor_col: 0,
            cursor_row: 0,
            fg_color: 3,
            bg_color: 0,
        }
    }

    #[inline]
    pub fn framebuffer(&self) -> Arc<Framebuffer> {
        Arc::clone(&self.fb)
    }

    pub fn framebuffer_ref(&self) -> &Framebuffer {
        &self.fb
    }

    // --- geometry/cursor ---
    #[inline]
    pub fn width(&self) -> usize {
        WIDTH
    }

    #[inline]
    pub fn height(&self) -> usize {
        HEIGHT
    }

    #[inline]
    pub fn cursor(&self) -> (u32, u32) {
        (self.cursor_x, self.cursor_y)
    }

    #[inline]
    pub fn set_palette(&mut self, palette_idx: u8) {
        self.fb
            .current_palette
            .store(palette_idx & 0x01, Ordering::Release);
        self.fb.set_needs_redraw();
    }

    /// Background colour (CGA colour 0..15) shown for pixel value 0.
    #[inline]
    pub fn set_background(&mut self, color: u8) {
        self.fb.background.store(color & 0x0F, Ordering::Release);
        self.fb.set_needs_redraw();
    }

    /// Set text cursor (character cells).
    #[inline]
    pub fn set_cursor(&mut self, row: u32, col: u32) {
        self.cursor_col = col.min((TEXT_WIDTH - 1) as u32);
        self.cursor_row = row.min((TEXT_HEIGHT - 1) as u32);
        self.cursor_x = self.cursor_col * 8;
        self.cursor_y = self.cursor_row * 8;
    }

    #[inline]
    pub fn set_color(&mut self, fg: u32, bg: u32) {
        self.fg_color = fg & 0x03;
        self.bg_color = bg & 0x03;
    }

    // --- delegate all framebuffer APIs (keep your names exactly) ---
    #[inline]
    pub fn get_framebuffer(&self) -> Vec<u8> {
        self.fb.get_framebuffer()
    }
    #[inline]
    pub fn get_framebuffer_u16(&self) -> Vec<u16> {
        self.fb.get_framebuffer_u16()
    }
    #[inline]
    pub fn get_framebuffer_mut(&self) -> FrameWriterU8<'_> {
        self.fb.get_framebuffer_mut()
    }
    #[inline]
    pub fn get_framebuffer_u16_mut(&self) -> FrameWriterU16<'_> {
        self.fb.get_framebuffer_u16_mut()
    }
    #[inline]
    pub fn clear_screen(&self) {
        self.fb.clear_screen()
    }
    #[inline]
    pub fn set_needs_redraw(&self) {
        self.fb.set_needs_redraw()
    }
    #[inline]
    pub fn needs_redraw(&self) -> bool {
        self.fb.needs_redraw()
    }
    #[inline]
    pub fn clear_needs_redraw(&self) {
        self.fb.clear_needs_redraw()
    }

    #[inline]
    pub fn poke_byte(&self, offset: usize, value: u8) {
        self.fb.poke_byte(offset, value)
    }
    #[inline]
    pub fn poke_word(&self, offset: usize, value: u16) {
        self.fb.poke_word(offset, value)
    }
    #[inline]
    pub fn set_word(&self, offset: usize, value: u16) {
        self.fb.set_word(offset, value)
    }
    #[inline]
    pub fn fill_linear_w(&self, offset: usize, word_len: usize, value: u16) {
        self.fb.fill_linear_w(offset, word_len, value)
    }
    #[inline]
    pub fn plot_sprite(&self, offset: usize, data: &[u8], height: usize, line_stride: usize) {
        self.fb.plot_sprite(offset, data, height, line_stride)
    }
    #[inline]
    pub fn redraw(&self, pixels: &mut Pixels) {
        self.fb.redraw(pixels, true)
    }

    /// Plot single CGA pixel (2bpp color 0..=3).
    pub fn set_pixel(&self, x: usize, y: usize, color: u8) {
        if x >= WIDTH || y >= HEIGHT {
            return;
        }
        let mut w = self.fb.get_framebuffer_mut();
        let plane_base = if (y & 1) == 0 { 0 } else { PLANE_SIZE };
        let line_in_plane = y >> 1;
        let byte_index = plane_base + line_in_plane * BYTES_PER_LINE + (x >> 2);
        let shift = ((3 - (x & 3)) << 1) as u8;
        let mask = !(0b11 << shift);
        let val = (color & 0b11) << shift;
        w[byte_index] = (w[byte_index] & mask) | val;
    }

    /// Draw one 8x8 glyph at current text cursor.
    pub fn blit_glyph_8x8(&self, glyph: u8) {
        if self.cursor_col as usize >= TEXT_WIDTH || self.cursor_row as usize >= TEXT_HEIGHT {
            return;
        }
        let x = (self.cursor_col as usize) * 8;
        let y = (self.cursor_row as usize) * 8;
        if y + 7 >= HEIGHT {
            return;
        }
        let fg = (self.fg_color as u8) & 0x03;
        let bg = (self.bg_color as u8) & 0x03;
        let rows = &FONT8x8[glyph as usize];
        for (row, &bits) in rows.iter().enumerate() {
            let sy = y + row;
            for col in 0..8 {
                let sx = x + col;
                if sx >= WIDTH {
                    break;
                }
                let on = (bits & (1 << col)) != 0;
                self.set_pixel(sx, sy, if on { fg } else { bg });
            }
        }
        // For the modern look, which sets the text in its own lettering.
        self.fb.text_written(crate::scene::TextCell {
            col: self.cursor_col,
            row: self.cursor_row,
            ch: glyph,
            fg,
            bg,
            festive: self.festive,
        });
    }

    /// Text-mode: next line (row+1, col=0).
    #[inline]
    pub fn newline(&mut self) {
        self.cursor_col = 0;
        if self.cursor_row + 1 >= TEXT_HEIGHT as u32 {
            self.cursor_row = (TEXT_HEIGHT - 1) as u32;
        } else {
            self.cursor_row += 1;
        }
        self.cursor_x = self.cursor_col * 8;
        self.cursor_y = self.cursor_row * 8;
    }

    /// Text-mode: advance one glyph (wrap to newline).
    #[inline]
    pub fn advance_glyph(&mut self) {
        if self.cursor_col + 1 >= TEXT_WIDTH as u32 {
            self.newline();
        } else {
            self.cursor_col += 1;
            self.cursor_x = self.cursor_col * 8;
        }
    }

    /// Text-mode: tab to next 8-col stop.
    #[inline]
    pub fn tab(&mut self) {
        let next = ((self.cursor_col / 8) + 1) * 8;
        if next >= TEXT_WIDTH as u32 {
            self.newline();
        } else {
            self.cursor_col = next;
            self.cursor_x = self.cursor_col * 8;
        }
    }

    /// [`Self::print_string`] for a won bonus: the modern look letters it to
    /// celebrate.
    pub fn print_festive(&mut self, s: &str) {
        self.festive = true;
        self.print_string(s);
        self.festive = false;
    }

    /// Print a UTF-8 string using 8x8 glyphs at the text cursor.
    pub fn print_string(&mut self, s: &str) {
        for b in s.bytes() {
            match b {
                b'\n' => self.newline(),
                b'\r' => {
                    self.cursor_col = 0;
                    self.cursor_x = 0;
                }
                b'\t' => self.tab(),
                _ => {
                    if self.cursor_row as usize >= TEXT_HEIGHT {
                        break;
                    }
                    self.blit_glyph_8x8(b);
                    self.advance_glyph();
                }
            }
        }
        self.set_needs_redraw();
    }

    // --- simple test patterns ---
    pub fn draw_test_pattern_border_cross(&self) {
        self.clear_screen();
        for x in 0..WIDTH {
            self.set_pixel(x, 0, 3);
            self.set_pixel(x, HEIGHT - 1, 3);
        }
        for y in 0..HEIGHT {
            self.set_pixel(0, y, 3);
            self.set_pixel(WIDTH - 1, y, 3);
        }
        let midx = WIDTH / 2;
        let midy = HEIGHT / 2;
        for x in 0..WIDTH {
            self.set_pixel(x, midy, 2);
        }
        for y in 0..HEIGHT {
            self.set_pixel(midx, y, 2);
        }
        self.set_needs_redraw();
    }

    pub fn draw_test_pattern(&self) {
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let color = ((x / (SCREEN.width / 8)) % 4) as u8;
                self.set_pixel(x, y, color);
            }
        }
        self.set_needs_redraw();
    }

    pub fn draw_test_horiz_stripes(&self) {
        let stripe_h = 8usize;
        for y in 0..HEIGHT {
            let band = (y / stripe_h) % 4;
            let color = band as u8;
            for x in 0..WIDTH {
                self.set_pixel(x, y, color);
            }
        }
        self.set_needs_redraw();
    }
}

/// Colour `idx` (0..4) of CGA palette `palette_idx` on `background`, as RGB.
pub fn cga_rgb(palette_idx: u8, background: u8, idx: u8) -> [u8; 3] {
    if idx == 0 {
        CGA_COLORS[usize::from(background & 0x0F)]
    } else {
        CGA_PALETTE[palette_idx as usize % 2][usize::from(idx & 3)]
    }
}

pub fn convert_cga_to_rgba(src_cga: &[u8], out_rgba: &mut [u8], palette_idx: u8, background: u8) {
    debug_assert_eq!(src_cga.len(), FRAMEBUFFER_SIZE);
    debug_assert!(out_rgba.len() >= WIDTH * HEIGHT * 4);

    // The four colours as RGBA words, then each byte's 4 pixels at once.
    let mut colors = [[0u8; 4]; 4];
    for (idx, color) in colors.iter_mut().enumerate() {
        let [r, g, b] = if idx == 0 {
            CGA_COLORS[usize::from(background & 0x0F)]
        } else {
            CGA_PALETTE[palette_idx as usize % 2][idx]
        };
        *color = [r, g, b, 0xFF];
    }

    for y in 0..HEIGHT {
        let plane_base = if (y & 1) == 0 { 0 } else { PLANE_SIZE };
        let row_base = plane_base + (y >> 1) * BYTES_PER_LINE;
        let row = &src_cga[row_base..row_base + WIDTH / 4];
        let out = &mut out_rgba[y * WIDTH * BYTES_PER_PIXEL..(y + 1) * WIDTH * BYTES_PER_PIXEL];
        for (byte, pixels) in row.iter().zip(out.chunks_exact_mut(4 * BYTES_PER_PIXEL)) {
            for (i, px) in pixels.chunks_exact_mut(BYTES_PER_PIXEL).enumerate() {
                let idx = (byte >> (6 - 2 * i)) & 0b11;
                px.copy_from_slice(&colors[usize::from(idx)]);
            }
        }
    }
}

#[cfg(test)]
mod conversion_tests {
    use super::*;

    /// The per-pixel conversion the fast one replaces.
    fn reference(src: &[u8], out: &mut [u8], palette_idx: u8, background: u8) {
        for y in 0..HEIGHT {
            let plane_base = if (y & 1) == 0 { 0 } else { PLANE_SIZE };
            let row_base = plane_base + (y >> 1) * BYTES_PER_LINE;
            for x in 0..WIDTH {
                let byte = src[row_base + (x >> 2)];
                let idx = (byte >> ((3 - (x & 3)) << 1)) & 0b11;
                let [r, g, b] = if idx == 0 {
                    CGA_COLORS[usize::from(background & 0x0F)]
                } else {
                    CGA_PALETTE[palette_idx as usize % 2][idx as usize]
                };
                let o = (y * WIDTH + x) * BYTES_PER_PIXEL;
                out[o..o + 4].copy_from_slice(&[r, g, b, 0xFF]);
            }
        }
    }

    #[test]
    fn fast_conversion_matches_reference() {
        let mut state = 0x1234_5678u32;
        let src: Vec<u8> = (0..FRAMEBUFFER_SIZE)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (state >> 16) as u8
            })
            .collect();
        for (palette, background) in [(0, 0), (1, 4), (0, 15)] {
            let mut fast = vec![0u8; WIDTH * HEIGHT * 4];
            let mut slow = vec![0u8; WIDTH * HEIGHT * 4];
            convert_cga_to_rgba(&src, &mut fast, palette, background);
            reference(&src, &mut slow, palette, background);
            assert!(fast == slow, "palette {palette} background {background}");
        }
    }
}

#[cfg(test)]
mod scene_tests {
    use super::*;
    use crate::scene::{CatInfo, CatPose};

    /// A black cat drawn on a black screen, then the screen cleared: its
    /// pixels still "match", but it is gone.
    #[test]
    fn a_cleared_screen_has_no_cat() {
        let fb = Framebuffer::new();
        fb.set_cat_replaceable(true);
        let patch = CatPatch {
            offset: 0,
            width_words: 2,
            rows: 2,
            saved: vec![0; 4],
            mask: vec![0; 4],
            written: vec![0; 4],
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
        fb.cat_drawn(patch, info);
        assert!(fb.modern_frame().cat.is_some());
        fb.clear_screen();
        assert!(fb.modern_frame().cat.is_none());
    }
}
