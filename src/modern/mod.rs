//! The modern look: the game's own screen, scaled up, with vector art drawn
//! over it in place of the original sprites. So far only the alley cat has
//! art; everything else is still the original screen.
//!
//! Everything is placed in world units, the game's 320×200 for now, and
//! drawn at whatever size the window is: the world is fitted to the window
//! at any scale, not whole multiples. Art is SVG, rasterised once per frame
//! and scale into a pixmap; drawing a frame of the game only copies pixmaps.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::Instant;

use log::{info, warn};
use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use resvg::usvg;

use crate::cga::cga_emu::{HEIGHT, ModernFrame, WIDTH, convert_cga_to_rgba};
use crate::scene::{self, CatInfo, CatPose, Dive, Rect};

mod alley;
mod art_room;
mod aviary;
mod bonus;
mod cache;
mod cat;
mod couple;
mod creatures;
mod cupid;
mod dancers;
mod fence;
mod fishbowl;
mod floor;
mod laundry;
mod library;
pub mod menu_panel;
mod motion;
mod mouse;
mod pawprints;
mod pool;
mod reef_pieces;
mod score;
mod sleeping_dogs;
mod text;
pub(crate) mod thrown;
mod title;
mod walking_dog;

use motion::{Motion, Point};

/// World units per unit of the cat art. Every piece of art is drawn at this
/// one scale: each SVG's width and height already size its cat to match the
/// others (`tools/normalize_cat_art.py`), the walking cat's body as long as
/// the original sprite's.
const CAT_SCALE: f32 = 0.108;

/// A standing cat whose paws are within this of the fence's top line is on
/// the fence; its paws reach this far either side of its middle (world
/// units), and it moves up and down the planks over about this long (s).
const ON_FENCE: f32 = 3.0;
const PAWS_ACROSS: f32 = 6.0;
const DIP_EASE: f32 = 0.05;

/// From the game's x to the middle of the original cat, in world units.
const CAT_CENTRE: f32 = 11.0;

/// How far a leaping cat tilts, nose up and nose down, in degrees.
const MAX_CLIMB: f32 = 50.0;
const MAX_DIVE: f32 = 40.0;
/// Nose down, degrees, as it leaps down off something to a side.
const LEAP_DOWN_TILT: f32 = 40.0;
/// How quickly the tilt follows the direction of the leap, per frame drawn.
const TILT_EASE: f32 = 0.3;
/// Moving across at least this fast (world units a second), a leaping cat
/// tilts the whole way to its heading; slower, it tilts less, and a hop
/// straight up and down stays level. (A leap across goes about 240.)
const FULL_TILT_ACROSS: f32 = 120.0;

/// How long a cat that has just been in the air keeps its airborne art when
/// the game says it stands (it does, briefly, at the top of a leap).
const AIR_HOLD: std::time::Duration = std::time::Duration::from_millis(200);

/// Where the cat is in a piece of art, as shares of its page (0 to 1 across
/// and down), so placing it works at any size: the middle of its paws on
/// the ground, and the middle of its top.
#[derive(Clone, Copy, Debug, Default)]
struct Anchor {
    foot_x: f32,
    foot_y: f32,
    top_x: f32,
    top_y: f32,
}

/// Each piece's anchor, as its SVG gives it and shared by its group (see
/// `cat::group_of`), so a cycle doesn't jitter: across, the average; down,
/// the lowest paws.
fn anchors_of(frames: &[(&str, &str)]) -> Vec<Anchor> {
    let own: Vec<Anchor> = frames
        .iter()
        .map(|(name, svg)| {
            anchor_in(svg).unwrap_or_else(|| panic!("cat art {name} has no anchors"))
        })
        .collect();
    let mut groups: HashMap<usize, (Anchor, f32)> = HashMap::new();
    for (i, m) in own.iter().enumerate() {
        let (sum, n) = groups.entry(cat::group_of(i)).or_default();
        sum.foot_x += m.foot_x;
        sum.foot_y = sum.foot_y.max(m.foot_y);
        sum.top_x += m.top_x;
        sum.top_y += m.top_y;
        *n += 1.0;
    }
    (0..frames.len())
        .map(|i| {
            let (sum, n) = groups[&cat::group_of(i)];
            Anchor {
                foot_x: sum.foot_x / n,
                foot_y: sum.foot_y,
                top_x: sum.top_x / n,
                top_y: sum.top_y / n,
            }
        })
        .collect()
}

/// The root element's start tag of an SVG.
fn root_tag(svg: &str) -> Option<&str> {
    let from = &svg[svg.find("<svg")?..];
    Some(&from[..from.find('>')?])
}

/// The numbers of `tag`'s attribute `name`.
fn numbers<const N: usize>(tag: &str, name: &str) -> Option<[f32; N]> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let value = &tag[at..at + tag[at..].find('"')?];
    let found: Vec<f32> = value
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    found.try_into().ok()
}

/// A drawing's own anchor, from its root element: `data-foot`, the middle of
/// the paws on the ground, and `data-top`, the middle of the top, both `x y`
/// in the drawing's `viewBox` units.
fn anchor_in(svg: &str) -> Option<Anchor> {
    let tag = root_tag(svg)?;
    let [left, top, width, height] = numbers(tag, "viewBox")?;
    let [foot_x, foot_y] = numbers(tag, "data-foot")?;
    let [top_x, top_y] = numbers(tag, "data-top")?;
    Some(Anchor {
        foot_x: (foot_x - left) / width,
        foot_y: (foot_y - top) / height,
        top_x: (top_x - left) / width,
        top_y: (top_y - top) / height,
    })
}

/// How long the window must keep a size before all the art is rasterised at
/// it (dragging a window edge passes through many sizes).
const RESCALE_SETTLE: std::time::Duration = std::time::Duration::from_millis(300);

/// The world as the window shows it: fitted inside, centred, at whatever
/// scale fits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    /// The canvas, in screen pixels: the window's size.
    pub width: u32,
    pub height: u32,
    /// Screen pixels per world unit.
    pub scale: f32,
    /// Where the world's corner lands on the canvas.
    pub left: f32,
    pub top: f32,
}

impl View {
    /// The world fitted to a window of this size.
    pub fn fit(width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let scale = (width as f32 / WIDTH as f32).min(height as f32 / HEIGHT as f32);
        View {
            width,
            height,
            scale,
            left: ((width as f32 - WIDTH as f32 * scale) / 2.0).floor(),
            top: ((height as f32 - HEIGHT as f32 * scale) / 2.0).floor(),
        }
    }

    fn x(&self, world: f32) -> f32 {
        self.left + world * self.scale
    }

    fn y(&self, world: f32) -> f32 {
        self.top + world * self.scale
    }

    /// The scale, to a thousandth, as a cache key.
    fn key(&self) -> u32 {
        (self.scale * 1000.0).round() as u32
    }
}

/// A page of words on black, for when there is no game to show: it needs
/// none of the original's data, nor the rest of the modern look's art.
pub struct Notice(text::Lettering);

impl Notice {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(text::Lettering::new())
    }

    /// Black out `out` and set `lines` on it, the first as their heading.
    pub fn draw(&mut self, out: &mut [u8], view: &View, lines: &[String]) {
        for pixel in out.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
        self.0.page(out, view, lines);
    }
}

/// A piece of art and the way it's drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    art: usize,
    flip: bool,
    /// Screen pixels per world unit, in thousandths.
    scale: u32,
}

pub struct ModernRenderer {
    /// The start menu's panel, and where it was drawn last.
    menu_panel: menu_panel::MenuPanel,
    menu_shown: Option<(menu_panel::Placement, menu_panel::Layout)>,
    art: std::sync::Arc<Vec<Art>>,
    /// Where the cat is in each piece of art, as shares of its page.
    anchors: Vec<Anchor>,
    title: title::Title,
    mice: mouse::Mice,
    alley: alley::Alley,
    cheese_room: art_room::ArtRoom,
    dogs_room: art_room::ArtRoom,
    library_room: art_room::ArtRoom,
    fishbowl_room: art_room::ArtRoom,
    fishbowl: fishbowl::Bowl,
    library: library::Library,
    aviary_room: art_room::ArtRoom,
    aviary: aviary::Aviary,
    dancers: dancers::Dancers,
    pawprints: pawprints::Pawprints,
    sleeping_dogs: sleeping_dogs::SleepingDogs,
    walking_dogs: walking_dog::WalkingDogs,
    /// The game's text, in the modern lettering.
    lettering: text::Lettering,
    /// Cupid's floors.
    hearts: cupid::Hearts,
    /// Cupid's arrow.
    arrow: cupid::CupidArrow,
    /// The cupids round Cupid's room.
    cupids: cupid::Cupids,
    /// The presents on its floors.
    presents: cupid::Presents,
    /// The cats walking its floors.
    creatures: creatures::Creatures,
    pool: pool::Pool,
    /// The fence's planks, for the cat to walk up and down their tops.
    planks: std::sync::Arc<fence::Fence>,
    /// How far (world units, down) the cat is drawn from where the game has
    /// it, following the planks' tops, and when that was last eased.
    dip: (f32, Instant),
    /// The last cat still shown a moment after it went from the frames:
    /// until a frame is drawn without it, the window must keep drawing (a
    /// still screen wouldn't, and would keep it).
    cat_held: bool,
    /// The bonus screen's heads.
    heads: bonus::Heads,
    couple: couple::Couple,
    /// Different for each run, so the fences laid out from the game's count
    /// of them (planks, graffiti, litter, windows) differ from run to run.
    run: u32,
    /// The fence the game built last, as the title draws it.
    fence: u32,
    /// The art rasterised for the current view's scale only: every piece is
    /// drawn from its SVG at the size the window shows it.
    cache: HashMap<Key, Pixmap>,
    /// The scale the cache is for, since when, and whether all the art has
    /// been rasterised at it yet.
    scale_key: u32,
    scale_since: Instant,
    prepared: bool,
    /// All the art being rasterised at a new scale, off the window's thread.
    rescaling: Option<std::thread::JoinHandle<HashMap<Key, Pixmap>>>,
    /// The original screen at its own size.
    small: Vec<u8>,
    /// Where the cat is drawn, between the game's steps.
    motion: Option<(CatPose, Motion)>,
    /// Where in its stride the cat is, in radians, and the ground covered
    /// when it was last drawn.
    stride: f32,
    walked: f32,
    /// How far the leaping cat is tilted, in degrees, nose up positive.
    tilt: f32,
    /// Since when the cat has been standing still, and its idle animations.
    standing_since: Option<Instant>,
    /// The cat as last drawn: where, when, and at which scale (its key).
    cat_drawn: Option<(Pixmap, i32, i32, Instant, u32)>,
    /// When the cat started hanging, while it is.
    hanging_since: Option<Instant>,
    /// The cat eating, as last drawn: its picture's block, and since when it
    /// has been eating; and since when it has been finishing a bowl it
    /// emptied.
    eating: Option<(scene::Rect, Instant)>,
    finishing_since: Option<Instant>,
    idler: cat::Idler,
    /// Whether the cat was last shown running.
    shown_running: bool,
    /// The cat's pose when last drawn, and since when a falling cat that
    /// didn't jump (it dropped or was knocked off) has been tumbling.
    last_pose: Option<CatPose>,
    /// When the cat was last in the air, and how.
    airborne: Option<(Instant, CatPose)>,
    /// The piece of art last drawn.
    shown: Option<usize>,
    tumbling_since: Option<Instant>,
    /// A hop straight up: its phase (rising, falling, or landed) and since
    /// when.
    hop: Option<(CatPose, Instant)>,
    /// When the cat last sprang off the ground into a sideways leap.
    sprang: Option<Instant>,
    last_drawn: Option<(f32, f32)>,
    /// The step of the cat's dive through the cheese last drawn, when the
    /// game showed it, and where the cat leapt from (world units).
    dive_seen: Option<(u8, Instant, (f32, f32))>,
    /// The way the cat last moved, which it keeps facing when it stops.
    facing_left: bool,
}

impl Default for ModernRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ModernRenderer {
    pub fn new() -> Self {
        let options = usvg::Options::default();
        let art = cat::FRAMES
            .iter()
            .map(|(name, svg)| {
                Art::parse(svg, &options)
                    .unwrap_or_else(|e| panic!("cat art {name} doesn't parse: {e}"))
            })
            .collect::<Vec<_>>();
        let anchors = anchors_of(&cat::FRAMES);
        let fence = std::sync::Arc::new(fence::Fence::new());
        let art = art.into();
        info!("modern look: {} pieces of art loaded", cat::FRAMES.len());
        Self {
            menu_panel: menu_panel::MenuPanel::new(),
            menu_shown: None,
            art,
            anchors,
            title: title::Title::new(fence.clone()),
            mice: mouse::Mice::new(),
            alley: alley::Alley::new(fence.clone()),
            planks: fence,
            dip: (0.0, Instant::now()),
            cheese_room: art_room::ArtRoom::new(&art_room::CHEESE),
            dogs_room: art_room::ArtRoom::new(&art_room::DOGS),
            library_room: art_room::ArtRoom::new(&art_room::LIBRARY),
            fishbowl_room: art_room::ArtRoom::new(&art_room::FISHBOWL),
            fishbowl: fishbowl::Bowl::new(),
            library: library::Library::new(),
            aviary_room: art_room::ArtRoom::new(&art_room::AVIARY),
            aviary: aviary::Aviary::new(),
            dancers: dancers::Dancers::new(),
            pawprints: pawprints::Pawprints::new(),
            sleeping_dogs: sleeping_dogs::SleepingDogs::new(),
            walking_dogs: walking_dog::WalkingDogs::new(),
            lettering: text::Lettering::new(),
            hearts: cupid::Hearts::new(&options),
            arrow: cupid::CupidArrow::new(&options),
            cupids: cupid::Cupids::new(&options),
            presents: cupid::Presents::new(&options),
            creatures: creatures::Creatures::new(),
            pool: pool::Pool::new(),
            cat_held: false,
            heads: bonus::Heads::new(&options),
            couple: couple::Couple::new(&options),
            run: seed_from_clock() | 1,
            fence: 0,
            cache: HashMap::new(),
            scale_key: 0,
            scale_since: Instant::now(),
            prepared: false,
            rescaling: None,
            small: vec![0; WIDTH * HEIGHT * 4],
            motion: None,
            stride: 0.0,
            walked: 0.0,
            tilt: 0.0,
            standing_since: None,
            hanging_since: None,
            cat_drawn: None,
            eating: None,
            finishing_since: None,
            idler: cat::Idler::new(1),
            shown_running: false,
            last_pose: None,
            airborne: None,
            shown: None,
            tumbling_since: None,
            hop: None,
            sprang: None,
            last_drawn: None,
            dive_seen: None,
            facing_left: false,
        }
    }

    /// Whether something is still moving between the game's steps, so the
    /// window should keep drawing.
    pub fn animating(&self) -> bool {
        // A standing cat sits down to wash after a while: keep drawing.
        self.standing_since.is_some()
            || self.mice.animating()
            || self.alley.fading()
            || self.dancers.dancing()
            || self.pool.animating()
            || self.cheese_room.animating()
            || self.dive_seen.is_some()
            || self.sleeping_dogs.animating()
            || self.walking_dogs.animating()
            || self.cat_held
            || self.hearts.fading()
            || self.cupids.shooting()
            || self.creatures.animating()
            || self.heads.moving()
            || self.couple.animating()
            || self
                .motion
                .as_ref()
                .is_some_and(|(_, m)| m.moving(Instant::now()))
    }

    /// Keep the art at the window's scale: when it changes, drop the art
    /// rasterised at the old one; once it has held for a moment (not while a
    /// window edge is being dragged), rasterise all the art at the new one,
    /// so drawing doesn't stall on a piece seen for the first time. Until
    /// then each piece is rasterised when first drawn.
    fn follow_scale(&mut self, view: &View, now: Instant) {
        let key = view.key();
        if key != self.scale_key {
            self.cache.retain(|k, _| k.scale == key);
            self.scale_key = key;
            self.scale_since = now;
            self.prepared = false;
        } else if !self.prepared && now.duration_since(self.scale_since) >= RESCALE_SETTLE {
            // Rasterise the lot in the background: the game keeps drawing,
            // a piece at a time, meanwhile.
            self.prepared = true;
            let (art, units) = (self.art.clone(), CAT_SCALE * view.scale);
            self.rescaling = Some(std::thread::spawn(move || {
                let mut all = HashMap::new();
                for (i, tree) in art.iter().enumerate() {
                    for flip in [false, true] {
                        if let Some(p) = rasterise(tree, units, flip) {
                            all.insert(
                                Key {
                                    art: i,
                                    flip,
                                    scale: key,
                                },
                                p,
                            );
                        }
                    }
                }
                all
            }));
        }
        if self
            .rescaling
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            let done = self.rescaling.take().expect("checked");
            if let Ok(all) = done.join() {
                // Only if the window hasn't changed size again meanwhile.
                self.cache
                    .extend(all.into_iter().filter(|(k, _)| k.scale == self.scale_key));
            }
        }
    }

    /// Rasterise every piece of art for `view`, so drawing never waits for
    /// it.
    pub fn prepare(&mut self, view: &View) {
        cache::use_resolution(view.key());
        self.scale_key = view.key();
        self.cache.retain(|k, _| k.scale == view.key());
        self.prepared = true;
        for art in 0..cat::FRAMES.len() {
            for flip in [false, true] {
                self.art_pixmap(art, flip, view);
            }
        }
        self.title.prepare(view, self.fence);
        self.mice.prepare(view);
        self.alley.prepare(view);
    }

    /// Where the cat was last drawn, in world units, for checking motion.
    pub fn cat_drawn_at(&self) -> Option<(f32, f32)> {
        self.last_drawn
    }

    /// The name of the piece of art the cat was last drawn with.
    pub fn shown_art(&self) -> Option<&'static str> {
        self.shown.map(|a| cat::FRAMES[a].0)
    }

    /// Whether the cat is shown running (rather than walking).
    pub fn shown_running(&self) -> bool {
        self.shown_running
    }

    /// Where in its stride the walking cat is, in radians.
    pub fn stride(&self) -> f32 {
        self.stride
    }

    /// The number the layout of the game's fence number `fence` is drawn
    /// from: 0 (the fence as drawn) before the game has built one, else
    /// mixed with this run's own number.
    fn layout(&self, fence: u32) -> u32 {
        if fence == 0 {
            0
        } else {
            (fence.wrapping_mul(0x9E37_79B1) ^ self.run).max(1)
        }
    }

    /// Draw `frame` into `out`, the canvas of `view`.
    /// What the pictures sounded since last asked (the bin lids).
    pub fn take_sounds(&mut self) -> Vec<crate::sound::effects::Effect> {
        self.alley.take_heard()
    }

    pub fn render(&mut self, frame: &ModernFrame, out: &mut [u8], view: &View) {
        cache::use_resolution(view.key());
        self.follow_scale(view, Instant::now());
        // The cats dance on a screen of their own.
        if let Some(dancers) = &frame.dancers {
            self.dancers.draw(out, view, dancers, Instant::now());
            self.cat_drawn = None;
            return;
        }
        self.dancers.stop();
        // The game flashes the background behind the bonus climb (green,
        // by colour 0); the modern look holds it black.
        let background = if frame.heads.is_empty() {
            frame.background
        } else {
            0
        };
        convert_cga_to_rgba(&frame.vram[..], &mut self.small, frame.palette, background);
        let mut alley_drawn = false;
        // The sleeping dogs room draws its broom among its dogs, by depth.
        let mut dogs_room_drawn = false;
        if frame.title {
            self.fence = self.layout(frame.fence);
            self.title.draw(out, view, self.fence);
        } else if let Some(pool) = &frame.pool {
            self.pool
                .draw(out, view, pool, frame.background, Instant::now());
            // No cat held over from the room it dived from.
            self.cat_drawn = None;
        } else if let Some((room, image)) = &frame.room {
            // A room the game noted it drew: its art, where there is some.
            if *room == u8::from(crate::room::RoomId::SwissCheeseRoom)
                && self.cheese_room.draw(
                    out,
                    view,
                    frame,
                    (&image[..], &self.small),
                    true,
                    std::iter::empty(),
                )
            {
                self.cheese_room
                    .draw_mice(out, view, &frame.hole_mice, Instant::now());
                self.cheese_room.draw_caught(out, view, &frame.caught);
                match &frame.dive {
                    Some(dive) => self.draw_dive(out, view, dive, Instant::now()),
                    None => self.dive_seen = None,
                }
            } else if *room == u8::from(crate::room::RoomId::SpiderLibraryRoom)
                && self.library_room.draw(
                    out,
                    view,
                    frame,
                    (&image[..], &self.small),
                    true,
                    library::hidden(&frame.library),
                )
            {
                self.library.draw(out, view, &frame.library, Instant::now());
            } else if *room == u8::from(crate::room::RoomId::FishbowlRoom)
                && self.fishbowl_room.draw(
                    out,
                    view,
                    frame,
                    (&image[..], &self.small),
                    true,
                    fishbowl::hidden(),
                )
            {
                self.fishbowl.draw(out, view, Instant::now());
            } else if *room == u8::from(crate::room::RoomId::BirdCageRoom)
                && self.aviary_room.draw(
                    out,
                    view,
                    frame,
                    (&image[..], &self.small),
                    false,
                    aviary::hidden(&frame.aviary),
                )
            {
                self.aviary.draw(out, view, &frame.aviary, Instant::now());
                // the broom sweeps in front of the cage
                self.aviary_room.draw_broom(out, view, frame.broom);
            } else if !(*room == u8::from(crate::room::RoomId::SleepingDogsRoom)
                && self.dogs_room.draw(
                    out,
                    view,
                    frame,
                    (&image[..], &self.small),
                    false,
                    std::iter::empty(),
                )
                && {
                    dogs_room_drawn = true;
                    true
                })
            {
                stretch(&self.small, out, view);
            }
        } else if frame.alley
            && self.alley.draw(
                out,
                view,
                (
                    self.layout(frame.fence),
                    frame.fence_image.as_deref().map(|i| &i[..]),
                ),
                (frame.bins.as_deref(), frame.bin_pop),
                &frame.laundry,
                &frame.badges,
                &frame.dirt,
                &frame.vram[..],
                &self.small,
            )
        {
            alley_drawn = true;
        } else {
            stretch(&self.small, out, view);
        }
        // Cupid's floors, under everything on them (only in the room: on
        // the way out the screen changes before the game says so).
        let in_cupids_room = frame.game_room == u8::from(crate::room::RoomId::CupidLoveRoom);
        let hearts: &[_] = if in_cupids_room { &frame.hearts } else { &[] };
        self.hearts.draw(out, view, hearts, Instant::now());
        // The presents on the floors, under the cat.
        let presents: &[_] = if in_cupids_room { &frame.presents } else { &[] };
        self.presents.draw(out, view, presents);
        // The cats on the floors.
        let creatures: &[_] = if in_cupids_room {
            &frame.creatures
        } else {
            &[]
        };
        self.creatures.draw(out, view, creatures, Instant::now());
        // The cupids round the room.
        let cupids: &[_] = if in_cupids_room { &frame.cupids } else { &[] };
        self.cupids
            .draw(out, view, (cupids, frame.arrow), Instant::now());
        // The bonus screen's heads.
        self.heads.draw(
            out,
            view,
            (&frame.heads, frame.bonus.is_some()),
            Instant::now(),
        );
        // The love scene's couple (the game says when they are there; the
        // screen may already be another room's).
        self.couple.draw(out, view, frame.couple, Instant::now());
        if !frame.title && !frame.footprints.is_empty() {
            let dirt = dirt_for(out, view, &frame.footprints);
            self.pawprints.draw(out, view, &frame.footprints, dirt);
        }
        // The sleeping dogs room's dogs and bowls behind the cat (the rest
        // are drawn after it).
        let cat_top = frame.cat.map(|(c, _)| c.y).or(frame
            .eating
            .map(|(_, r)| r.y.saturating_sub(EATING_BELOW_CAT)));
        let room = &mut self.dogs_room;
        let mut broom = |out: &mut [u8]| room.draw_broom(out, view, frame.broom);
        let broom_rests = art_room::ArtRoom::broom_feet(frame.broom).filter(|_| dogs_room_drawn);
        self.sleeping_dogs.draw(
            out,
            view,
            (&frame.sleeping_dogs, &frame.bowls),
            (cat_top, sleeping_dogs::Pass::Behind),
            broom_rests.map(|r| (r, &mut broom as &mut dyn FnMut(&mut [u8]))),
            Instant::now(),
        );
        self.mice.draw(out, view, &frame.mice, Instant::now());

        let now = Instant::now();
        // The cat, the dog and the alley's litter stand on the ground: drawn
        // back to front, by where their feet are.
        self.walking_dogs
            .follow(frame.dog.filter(|_| !frame.title), now);
        let cat_feet = frame
            .cat
            .map(|(_, r)| r)
            .or(frame.eating.map(|(_, r)| r))
            .map_or(f32::INFINITY, |r| (r.y + r.h) as f32);
        let dog_feet = self.walking_dogs.feet();
        let mut feet = [(cat_feet, false), (dog_feet.unwrap_or(f32::INFINITY), true)];
        feet.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut behind = f32::NEG_INFINITY;
        for (at, dog) in feet {
            if alley_drawn {
                self.alley.draw_litter(out, view, behind..at);
            }
            behind = at;
            if dog {
                self.walking_dogs.draw(out, view, now);
            } else {
                self.draw_cat_layer(out, view, frame, now);
            }
        }
        if alley_drawn {
            self.alley.draw_litter(out, view, behind..f32::INFINITY);
            self.alley.draw_thrown(out, view, frame.thrown);
        }
        // What's in front of the cat in the sleeping dogs room.
        let room = &mut self.dogs_room;
        let mut broom = |out: &mut [u8]| room.draw_broom(out, view, frame.broom);
        let broom_rests = art_room::ArtRoom::broom_feet(frame.broom).filter(|_| dogs_room_drawn);
        self.sleeping_dogs.draw(
            out,
            view,
            (&frame.sleeping_dogs, &frame.bowls),
            (cat_top, sleeping_dogs::Pass::Front),
            broom_rests.map(|r| (r, &mut broom as &mut dyn FnMut(&mut [u8]))),
            now,
        );
        // Cupid's arrow, flying in front of everything in the room.
        if in_cupids_room {
            self.arrow.draw(out, view, frame.arrow);
        }
        // The game's text over it all (the title draws its own).
        if !frame.title && !frame.text.is_empty() {
            // The climb's bonus is set big, at the top, wherever the game
            // printed it.
            let (won, text): (Vec<_>, Vec<_>) = frame
                .text
                .iter()
                .partition(|c| frame.bonus.is_some_and(|y| bonus::is_total(c, y)));
            self.lettering
                .draw(out, view, &text, (frame.palette, background));
            if !won.is_empty() {
                let line: String = won.iter().map(|c| char::from(c.ch)).collect();
                self.lettering.banner(out, view, &line, bonus::TOTAL_AT);
            }
        }
        // The start menu, over the title.
        self.menu_shown = frame
            .menu
            .as_ref()
            .filter(|_| frame.title)
            .map(|menu| self.menu_panel.draw(out, view, menu));
    }

    /// What the pointer is at on the start menu, at (`x`, `y`) on the canvas:
    /// the row, and how far along its slider. None if no menu is drawn, or
    /// nothing is there.
    pub fn menu_at(&self, x: f32, y: f32) -> Option<(crate::menu::Row, Option<f32>)> {
        let (placement, layout) = self.menu_shown.as_ref()?;
        placement.at(layout, x, y)
    }

    /// How far below the line the game has the fence's top (world units,
    /// less than 0 above it) the planks of `fence` are under a cat at `x`;
    /// the fence laid as on the title (`title`) or as in the alley.
    fn plank_dip(&self, fence: u32, title: bool, x: f32) -> f32 {
        let planks = &self.planks;
        // As the fence is laid: the page centred on the world, across at the
        // title's scale; down, the alley's boards stretched to their rows.
        let across = planks.top() / fence::FENCE_TOP;
        let page_x = |wx: f32| (wx - WIDTH as f32 / 2.0) * across + planks.page().width() / 2.0;
        let down = if title {
            1.0 / across
        } else {
            (alley::FENCE_BOTTOM - fence::FENCE_TOP) / (planks.bottom() - planks.top())
        };
        let paws = (page_x(x - PAWS_ACROSS), page_x(x + PAWS_ACROSS));
        planks.dip(fence, paws) * down
    }

    /// The cat (or the cat eating from a bowl) at `now`.
    fn draw_cat_layer(&mut self, out: &mut [u8], view: &View, frame: &ModernFrame, now: Instant) {
        // The cat eating from a bowl; done with an empty bowl, it finishes:
        // lifts its head, sits back and licks its lips.
        let bowl_at = |at: scene::Rect| {
            frame
                .bowls
                .iter()
                .filter(|b| b.at.y.abs_diff(at.y) <= 8)
                .min_by_key(|b| (b.at.x + b.at.w / 2).abs_diff(at.x + at.w / 2))
        };
        match frame.eating {
            Some((eating, rect)) => {
                let since = match self.eating {
                    Some((_, t)) => t,
                    None => now,
                };
                self.eating = Some((rect, since));
                self.finishing_since = None;
                let last = bowl_at(rect).is_some_and(|b| b.food <= 1);
                let art =
                    cat::eating_frame(now.duration_since(since).as_secs_f32(), eating.chew, last);
                let bowl = bowl_at(rect).map(|b| b.at);
                self.draw_eating(out, view, art, (eating.facing_left, bowl), rect);
            }
            None => {
                if let Some((ate, _)) = self.eating.take() {
                    let near = |b: &&scene::Bowl| b.at.x.abs_diff(ate.x) <= ate.w + b.at.w;
                    let emptied = frame
                        .bowls
                        .iter()
                        .filter(|b| b.at.y.abs_diff(ate.y) <= 8)
                        .filter(near)
                        .any(|b| b.food == 0);
                    if emptied {
                        self.finishing_since = Some(now);
                    }
                }
            }
        }
        match frame.cat {
            Some((cat, rect)) => {
                self.cat_held = false;
                // On the fence (the title's or the alley's) it follows the
                // planks' tops.
                let on_fence = (frame.title || (frame.alley && frame.room.is_none()))
                    && matches!(cat.pose, CatPose::Stand | CatPose::Walk)
                    && ((rect.y + rect.h) as f32 - fence::FENCE_TOP).abs() <= ON_FENCE;
                let under = on_fence.then(|| (self.layout(frame.fence), frame.title));
                self.draw_cat(out, view, cat, rect, under, now);
            }
            // The cat isn't shown (a room without its art, a cutscene): it
            // starts afresh when it's back. A standing cat keeps its idle
            // timer, so a frame without it doesn't restart the washing.
            None => {
                self.motion = None;
                self.cat_held = false;
                // Gone for a moment (the game takes the cat off just before
                // drawing it eating, say): the last cat stays a little. Not
                // when something else stands in for it (eating, diving).
                if frame.eating.is_none()
                    && frame.dive.is_none()
                    && let Some((p, x, y, at, key)) = &self.cat_drawn
                    && *key == view.key()
                    && now.duration_since(*at) < CAT_HOLD
                {
                    blend(out, view.width, p, *x, *y);
                    self.cat_held = true;
                }
            }
        }
    }

    /// Draw the cat diving through the cheese (`dive`) at `now`: it leaps
    /// into one hole, shrinking into its dark as it goes deeper, what's
    /// outside the hole fading; then out of the one paired with it, the same
    /// backwards. It follows the game's steps, easing from one to the next.
    fn draw_dive(&mut self, out: &mut [u8], view: &View, dive: &Dive, now: Instant) {
        let hole_middle = |h: Rect| (h.x as f32 + h.w as f32 / 2.0, h.y as f32 + h.h as f32 / 2.0);
        let (since, leapt_from) = match self.dive_seen {
            Some((step, t, from)) if step == dive.step => (t, from),
            seen => {
                // From where the cat was last drawn (its middle, a little
                // above its feet or below its top as it hangs), or above the
                // hole.
                let from = seen.map(|(_, _, f)| f).unwrap_or_else(|| {
                    self.last_drawn.map_or_else(
                        || {
                            let (x, y) = hole_middle(dive.from);
                            (x, y - DIVE_ABOVE)
                        },
                        // Hanging, the anchor is its top: its middle is below.
                        |(x, y)| match self.last_pose {
                            Some(CatPose::Hang) => (x, y + DIVE_CAT_MIDDLE),
                            _ => (x, y - DIVE_CAT_MIDDLE),
                        },
                    )
                });
                self.dive_seen = Some((dive.step, now, from));
                (now, from)
            }
        };
        // The step's place in the dive, and the way through it.
        let k = f32::from(DIVE_FIRST_STEP.saturating_sub(dive.step) / 2);
        let within = (now.duration_since(since).as_secs_f32() / DIVE_TICK.as_secs_f32()).min(1.0);
        let along = ((k + within) / DIVE_STEPS).min(1.0);
        // How deep in the hole: 0 out, 1 all the way in.
        let (hole, going_in, deep) = if along < DIVE_IN {
            (dive.from, true, along / DIVE_IN)
        } else {
            (dive.to, false, 1.0 - (along - DIVE_IN) / (1.0 - DIVE_IN))
        };
        let size = 1.0 - deep * (1.0 - DIVE_SMALLEST);
        let flip = self.facing_left;
        // Nose down going in, up coming out.
        let tilt = if going_in { DIVE_TILT } else { -DIVE_TILT } * if flip { -1.0 } else { 1.0 };
        let Some(mut p) = rasterise_turned(
            &self.art[cat::JUMP_UP],
            CAT_SCALE * view.scale * size,
            flip,
            tilt,
        ) else {
            return;
        };
        let (hx, hy) = hole_middle(hole);
        // Leaping from where it was into the hole; out of the other, up
        // above it.
        let (ox, oy) = if going_in {
            leapt_from
        } else {
            (hx, hy - DIVE_ABOVE)
        };
        let (cx, cy) = (view.x(ox + (hx - ox) * deep), view.y(oy + (hy - oy) * deep));
        let x0 = (cx - p.width() as f32 / 2.0).round();
        let y0 = (cy - p.height() as f32 / 2.0).round();
        // Outside the hole it fades as it goes in; inside, it darkens.
        let (hx, hy) = (view.x(hx), view.y(hy));
        let r = DIVE_HOLE_RADIUS * view.scale;
        let outside = 1.0 - deep;
        let inside = 1.0 - deep * DIVE_DARKEN;
        let w = p.width() as usize;
        for (i, px) in p.data_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = (x0 + (i % w) as f32 + 0.5, y0 + (i / w) as f32 + 0.5);
            if (x - hx).powi(2) + (y - hy).powi(2) <= r * r {
                for c in &mut px[..3] {
                    *c = (f32::from(*c) * inside) as u8;
                }
            } else {
                for c in px.iter_mut() {
                    *c = (f32::from(*c) * outside) as u8;
                }
            }
        }
        blend(out, view.width, &p, x0 as i32, y0 as i32);
    }

    /// Draw the cat eating, as drawing `art`, where the original's picture
    /// is (`rect`): facing the bowl it eats from, if there is one (else the
    /// way the game has it), its mouth in the bowl, its paws on the
    /// picture's bottom (its step).
    fn draw_eating(
        &mut self,
        out: &mut [u8],
        view: &View,
        art: usize,
        (facing_left, bowl): (bool, Option<scene::Rect>),
        rect: scene::Rect,
    ) {
        let middle = rect.x as f32 + rect.w as f32 / 2.0;
        let (flip, nose) = match bowl {
            Some(b) => {
                let bowl = b.x as f32 + b.w as f32 / 2.0;
                let left = bowl < middle;
                (
                    left,
                    if left {
                        bowl - NOSE_IN_BOWL
                    } else {
                        bowl + NOSE_IN_BOWL
                    },
                )
            }
            None => (
                facing_left,
                if facing_left {
                    rect.x as f32
                } else {
                    (rect.x + rect.w) as f32
                },
            ),
        };
        self.facing_left = flip;
        let Some(p) = self.art_pixmap(art, flip, view).cloned() else {
            return;
        };
        let ay = self.anchors[art].foot_y;
        // The drawing's nose is at its page's edge.
        let x = if flip {
            view.x(nose)
        } else {
            view.x(nose) - p.width() as f32
        };
        let y = view.y((rect.y + rect.h) as f32) - ay * p.height() as f32;
        blend(out, view.width, &p, x.round() as i32, y.round() as i32);
    }

    fn draw_cat(
        &mut self,
        out: &mut [u8],
        view: &View,
        cat: CatInfo,
        rect: Rect,
        under: Option<(u32, bool)>,
        now: Instant,
    ) -> Option<()> {
        // At the top of a leap the game briefly has the cat standing: it
        // stays in the air until it has been standing a moment. A cat that
        // was falling has landed: it sits at once.
        let cat = match cat.pose {
            CatPose::Jump | CatPose::Fall => {
                self.airborne = Some((now, cat.pose));
                cat
            }
            CatPose::Stand => match self.airborne {
                Some((t, CatPose::Jump)) if now.duration_since(t) < AIR_HOLD => CatInfo {
                    pose: CatPose::Jump,
                    ..cat
                },
                _ => cat,
            },
            _ => cat,
        };
        // Across, follow the game's own position, which moves evenly; the
        // original sprites sit at different offsets in their frames, so
        // their pixels wobble. Up and down, the art hangs from the sprite's
        // top and otherwise has its paws on its bottom, so taking off and
        // landing don't shift it.
        let anchor = Point {
            x: cat.x as f32 + CAT_CENTRE,
            y: match cat.pose {
                CatPose::Hang => rect.y as f32,
                _ => (rect.y + rect.h) as f32,
            },
        };
        match &mut self.motion {
            Some((pose, m)) => {
                m.report(anchor, false, now);
                *pose = cat.pose;
            }
            None => {
                self.motion = Some((cat.pose, Motion::new(anchor, now)));
                self.walked = 0.0;
            }
        }
        let motion = &mut self.motion.as_mut().expect("just set").1;
        let at = motion.draw_at(now);
        self.last_drawn = Some((at.x, at.y));
        let heading = motion.heading();

        // The stride advances with the ground covered, at the length of the
        // gait for the cat's speed.
        // Walking or running is the game's call (it also sets the pace).
        let running = cat.running;
        self.shown_running = running;
        let length = if running {
            cat::RUN_STRIDE
        } else {
            cat::WALK_STRIDE
        };
        let covered = motion.walked() - self.walked;
        self.walked = motion.walked();
        self.stride = (self.stride + covered / length * TAU) % TAU;

        if let Some(left) = cat.facing_left {
            self.facing_left = left;
        }
        let flip = self.facing_left;

        // How long the cat has stood still, for its idle animations; each
        // stop picks them afresh.
        let standing = if cat.pose == CatPose::Stand {
            let since = *self.standing_since.get_or_insert_with(|| {
                self.idler = cat::Idler::new(seed_from_clock());
                now
            });
            now.duration_since(since).as_secs_f32()
        } else {
            self.standing_since = None;
            0.0
        };
        // How long it has hung, for its dangling.
        let hanging = if cat.pose == CatPose::Hang {
            now.duration_since(*self.hanging_since.get_or_insert(now))
                .as_secs_f32()
        } else {
            self.hanging_since = None;
            0.0
        };
        // A fall that doesn't follow a jump is a tumble.
        if cat.pose == CatPose::Fall && !cat.leapt_down {
            if self.tumbling_since.is_none()
                && self.last_pose != Some(CatPose::Jump)
                && self.last_pose != Some(CatPose::Fall)
            {
                self.tumbling_since = Some(now);
            }
        } else {
            self.tumbling_since = None;
        }
        // A hop is a leap with the cat going neither way (the game says so,
        // not the drawn cat's speed, which lags).
        let straight_up = cat.facing_left.is_none();
        self.hop = match (cat.pose, self.hop) {
            (CatPose::Jump | CatPose::Fall, _) if !straight_up => None,
            (pose, Some((phase, t))) if pose == phase => Some((phase, t)),
            (CatPose::Jump, None) if self.last_pose != Some(CatPose::Jump) => {
                Some((CatPose::Jump, now))
            }
            (CatPose::Fall, Some((CatPose::Jump, _))) => Some((CatPose::Fall, now)),
            (CatPose::Stand, Some((CatPose::Fall, _))) => Some((CatPose::Stand, now)),
            _ => None,
        };
        let hopping = self.hop.map(|(_, t)| now.duration_since(t).as_secs_f32());
        // A leap off the ground, not one from a line or in mid-air.
        if cat.pose != CatPose::Jump || straight_up {
            self.sprang = None;
        } else if matches!(self.last_pose, Some(CatPose::Stand | CatPose::Walk)) {
            self.sprang = Some(now);
        }
        let leaping = self.sprang.map(|t| now.duration_since(t).as_secs_f32());
        self.last_pose = Some(cat.pose);
        let tumbling = self
            .tumbling_since
            .map(|t| now.duration_since(t).as_secs_f32());

        let down = under.map_or(0.0, |(fence, title)| self.plank_dip(fence, title, at.x));
        // Eased, so taking off and landing don't jolt it.
        let eased = 1.0 - (-now.duration_since(self.dip.1).as_secs_f32() / DIP_EASE).exp();
        self.dip = (self.dip.0 + (down - self.dip.0) * eased, now);
        let (sx, sy) = (view.x(at.x), view.y(at.y + self.dip.0));
        // A straight drop stays upright, as a hop does.
        let dropping = cat.leapt_down && cat.facing_left.is_none();
        let (pixmap, x, y) = match cat.pose {
            CatPose::Jump | CatPose::Fall if hopping.is_none() && !dropping => {
                // Point the leap where the cat is going.
                let target = if cat.leapt_down {
                    // Nose first.
                    -LEAP_DOWN_TILT
                } else if heading.x.abs() + heading.y.abs() < 1.0 {
                    self.tilt
                } else {
                    let across = (heading.x.abs() / FULL_TILT_ACROSS).min(1.0);
                    (-heading.y)
                        .atan2(heading.x.abs())
                        .to_degrees()
                        .clamp(-MAX_DIVE, MAX_CLIMB)
                        * across
                };
                self.tilt += (target - self.tilt) * TILT_EASE;
                let angle = if flip { self.tilt } else { -self.tilt };
                let art = cat::frame_for(
                    cat,
                    cat::Moment {
                        stride: self.stride,
                        running,
                        standing,
                        idler: &mut self.idler,
                        tumbling,
                        hopping,
                        leaping,
                    },
                );
                // It crouches level, on the ground it springs from.
                let angle = if art == cat::JUMP_CROUCH { 0.0 } else { angle };
                // Drawn from its SVG at this angle, not a turned bitmap.
                let p = rasterise_turned(&self.art[art], CAT_SCALE * view.scale, flip, angle)?;
                // Its lowest paw, as turned, on the sprite's bottom, as on
                // the ground.
                let x = sx.round() as i32 - p.width() as i32 / 2;
                let y = sy.round() as i32 - lowest_ink(&p)? as i32 - 1;
                (p, x, y)
            }
            // Upright: walking, hanging, standing, and hopping straight up.
            CatPose::Hang => {
                // Hanging by its paws: swaying about them, now and then
                // kicking (its two drawings lined up at the grip).
                self.tilt = 0.0;
                self.shown = Some(cat::HANG);
                let (kick, sway) = cat::dangle(hanging);
                let grip = |s: &Self, art: usize, p: &Pixmap| {
                    let a = &s.anchors[art];
                    let ax = if flip { 1.0 - a.top_x } else { a.top_x };
                    (ax * p.width() as f32, a.top_y * p.height() as f32)
                };
                let still = self.art_pixmap(cat::HANG, flip, view)?.clone();
                let kicked = self.art_pixmap(cat::HANG_KICK, flip, view)?.clone();
                let (gs, gk) = (
                    grip(self, cat::HANG, &still),
                    grip(self, cat::HANG_KICK, &kicked),
                );
                // Both on one canvas, the grip at (left, top).
                let left = gs.0.max(gk.0).ceil();
                let top = gs.1.max(gk.1).ceil();
                let w =
                    (left + (still.width() as f32 - gs.0).max(kicked.width() as f32 - gk.0)).ceil();
                let h = (top + (still.height() as f32 - gs.1).max(kicked.height() as f32 - gk.1))
                    .ceil();
                let place = |p: &Pixmap, g: (f32, f32)| {
                    let mut c = Pixmap::new(w as u32, h as u32)?;
                    c.draw_pixmap(
                        (left - g.0).round() as i32,
                        (top - g.1).round() as i32,
                        p.as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                    Some(c)
                };
                let hung = place(&still, gs)?;
                // A kick is sudden: the kicking drawing through the middle
                // of it (faded, the two poses would show at once).
                let hung = if kick > 0.5 {
                    place(&kicked, gk)?
                } else {
                    hung
                };
                // Turned about the grip, on a canvas that holds it at any
                // sway.
                let reach = (w * w + h * h).sqrt().ceil();
                let mut turned = Pixmap::new(2 * reach as u32, 2 * reach as u32)?;
                turned.draw_pixmap(
                    0,
                    0,
                    hung.as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..PixmapPaint::default()
                    },
                    Transform::from_translate(-left, -top)
                        .post_rotate(sway)
                        .post_translate(reach, reach),
                    None,
                );
                let x = (sx - reach).round() as i32;
                let y = (sy - reach).round() as i32;
                (turned, x, y)
            }
            _ => {
                self.tilt = 0.0;
                let finishing = (cat.pose == CatPose::Stand)
                    .then_some(self.finishing_since)
                    .flatten()
                    .and_then(|t| cat::finishing_frame(now.duration_since(t).as_secs_f32()));
                let art = if let Some(art) = finishing {
                    art
                } else {
                    cat::frame_for(
                        cat,
                        cat::Moment {
                            stride: self.stride,
                            running,
                            standing,
                            idler: &mut self.idler,
                            tumbling,
                            hopping,
                            leaping,
                        },
                    )
                };
                self.shown = Some(art);
                let p = self.art_pixmap(art, flip, view)?.clone();
                // The art's own paws (or, hanging, its top) go on the anchor,
                // wherever they are on its page and at any size.
                let a = &self.anchors[art];
                let (ax, ay) = match cat.pose {
                    CatPose::Hang => (a.top_x, a.top_y),
                    _ => (a.foot_x, a.foot_y),
                };
                let ax = if flip { 1.0 - ax } else { ax };
                let x = (sx - ax * p.width() as f32).round() as i32;
                let y = (sy - ay * p.height() as f32).round() as i32;
                (p, x, y)
            }
        };
        blend(out, view.width, &pixmap, x, y);
        self.cat_drawn = Some((pixmap, x, y, now, view.key()));
        Some(())
    }

    fn art_pixmap(&mut self, art: usize, flip: bool, view: &View) -> Option<&Pixmap> {
        let key = Key {
            art,
            flip,
            scale: view.key(),
        };
        if !self.cache.contains_key(&key) {
            let units = CAT_SCALE * view.scale;
            let Some(p) = rasterise(&self.art[art], units, flip) else {
                warn!("cat art {art} didn't rasterise");
                return None;
            };
            self.cache.insert(key, p);
        }
        self.cache.get(&key)
    }
}

/// A seed for the idle animations' picks, from the clock.
fn seed_from_clock() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos())
}

/// `tree` drawn at `scale`, mirrored if `flip`, and turned `degrees`
/// clockwise about its centre, on a canvas big enough to hold it: rendered
/// from the vectors at that angle, so the art stays as sharp as when upright.
/// `art` drawn at `scale` (mirrored if `flip`), turned `degrees` about its
/// middle on a square big enough for any turn, kept in the picture cache.
fn rasterise_turned(art: &Art, scale: f32, flip: bool, degrees: f32) -> Option<Pixmap> {
    let degrees = turn_step(degrees);
    let key = art
        .key()
        .text("turned")
        .number(scale)
        .whole(u64::from(flip))
        .number(degrees);
    cache::picture(key, || draw_turned(art, scale, flip, degrees))
}

/// The angle a turned drawing is made at: the nearest of a few, so that a
/// smoothly tilting one doesn't make a new picture at every frame.
fn turn_step(degrees: f32) -> f32 {
    const STEP: f32 = 3.0;
    // (+ 0.0: no "minus zero", which would be a picture of its own.)
    (degrees / STEP).round() * STEP + 0.0
}

fn draw_turned(tree: &usvg::Tree, scale: f32, flip: bool, degrees: f32) -> Option<Pixmap> {
    let size = tree.size();
    let (w, h) = (size.width() * scale, size.height() * scale);
    let side = (w * w + h * h).sqrt().ceil() as u32;
    let mut out = Pixmap::new(side.max(1), side.max(1))?;
    let c = side as f32 / 2.0;
    let upright = if flip {
        Transform::from_row(-scale, 0.0, 0.0, scale, w, 0.0)
    } else {
        Transform::from_scale(scale, scale)
    };
    let t = upright
        .post_translate(c - w / 2.0, c - h / 2.0)
        .post_concat(Transform::from_rotate_at(degrees, c, c));
    resvg::render(tree, t, &mut out.as_mut());
    Some(out)
}

/// The lowest row of `p` with ink (not just a faint shadow), if any.
fn lowest_ink(p: &Pixmap) -> Option<u32> {
    let w = p.width() as usize * 4;
    p.data()
        .chunks_exact(w)
        .rposition(|row| row.chunks_exact(4).any(|px| px[3] > 64))
        .map(|y| y as u32)
}

/// Keep the pictures drawn for a window size until it hasn't been used for
/// `runs` runs of the game (the config's `cache_keep_runs`).
pub fn keep_pictures_for_runs(runs: u32) {
    cache::keep_runs(runs);
}

/// Keep no more than `mb` megabytes of stored pictures (the config's
/// `cache_max_mb`; 0: no limit).
pub fn limit_picture_cache(mb: u32) {
    cache::max_size(mb);
}

/// A drawing of the modern look's art, with what tells it apart in the
/// picture cache (its SVG text). It reads as the parsed drawing.
pub(super) struct Art {
    tree: usvg::Tree,
    key: cache::Key,
}

impl Art {
    #[track_caller]
    /// Where the drawing's content is, in its own units: its left, top, width
    /// and height.
    pub(super) fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let b = self.tree.root().abs_stroke_bounding_box()?;
        Some((b.x(), b.y(), b.width(), b.height()))
    }

    pub(super) fn parse(svg: &str, options: &usvg::Options) -> Result<Self, usvg::Error> {
        let by = std::panic::Location::caller().file();
        Ok(Self {
            tree: usvg::Tree::from_str(svg, options)?,
            key: cache::Key::for_source(by).text(svg),
        })
    }

    /// The same drawing, its pictures counted as `kind` in the cache.
    pub(super) fn of(mut self, kind: &'static str) -> Self {
        self.key = self.key.of(kind);
        self
    }

    /// What tells this drawing apart, for keys of pictures made from it.
    pub(super) fn key(&self) -> cache::Key {
        self.key
    }
}

impl std::ops::Deref for Art {
    type Target = usvg::Tree;

    fn deref(&self) -> &usvg::Tree {
        &self.tree
    }
}

/// `art` drawn at `scale` (mirrored if `flip`), kept in the picture cache.
fn rasterise(art: &Art, scale: f32, flip: bool) -> Option<Pixmap> {
    let key = art
        .key()
        .text("upright")
        .number(scale)
        .whole(u64::from(flip));
    cache::picture(key, || draw_upright(art, scale, flip))
}

fn draw_upright(tree: &usvg::Tree, scale: f32, flip: bool) -> Option<Pixmap> {
    let size = tree.size();
    let w = (size.width() * scale).ceil() as u32;
    let h = (size.height() * scale).ceil() as u32;
    let mut pixmap = Pixmap::new(w.max(1), h.max(1))?;
    let transform = if flip {
        Transform::from_row(-scale, 0.0, 0.0, scale, w as f32, 0.0)
    } else {
        Transform::from_scale(scale, scale)
    };
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
}

/// One of the frames of `art`, a sheet of them in two columns and `rows`
/// rows (`n` counted along the rows), drawn `scale` times the size of a frame
/// and kept in the picture cache.
///
/// `finish`, named by its first part, is made to the picture (given the
/// pixels to a world unit) before it is kept.
fn rasterise_frame(
    art: &Art,
    scale: f32,
    n: usize,
    rows: usize,
    finish: (&str, fn(&mut Pixmap, f32)),
) -> Option<Pixmap> {
    let key = art
        .key()
        .text("frame")
        .text(finish.0)
        .number(scale)
        .whole(n as u64)
        .whole(rows as u64);
    cache::picture(key, || {
        let size = art.size();
        let (w, h) = (size.width() / 2.0, size.height() / rows as f32);
        let mut pixmap = Pixmap::new(
            ((w * scale).ceil() as u32).max(1),
            ((h * scale).ceil() as u32).max(1),
        )?;
        let (col, row) = ((n % 2) as f32, (n / 2 % rows) as f32);
        let transform =
            Transform::from_row(scale, 0.0, 0.0, scale, -col * w * scale, -row * h * scale);
        resvg::render(art, transform, &mut pixmap.as_mut());
        // A frame is half the sheet across: a world unit is 2 of its scale.
        (finish.1)(&mut pixmap, scale * 2.0);
        Some(pixmap)
    })
}

/// Only the part of `art` that has anything drawn in it, `scale` times its
/// size, kept in the picture cache, with the pixel (across, down) of the whole
/// drawing where it goes.
fn rasterise_part(art: &Art, scale: f32) -> Option<(Pixmap, (i32, i32))> {
    let (x, y, w, h) = art.bounds()?;
    let at = (
        (x * scale).floor() as i32 - 1,
        (y * scale).floor() as i32 - 1,
    );
    let size = (
        (((x + w) * scale).ceil() as i32 + 1 - at.0).max(1) as u32,
        (((y + h) * scale).ceil() as i32 + 1 - at.1).max(1) as u32,
    );
    let key = art.key().text("part").number(scale);
    let pixmap = cache::picture(key, || {
        let mut pixmap = Pixmap::new(size.0, size.1)?;
        let transform = Transform::from_row(scale, 0.0, 0.0, scale, -at.0 as f32, -at.1 as f32);
        resvg::render(art, transform, &mut pixmap.as_mut());
        Some(pixmap)
    })?;
    Some((pixmap, at))
}

/// `art` drawn `sx` of its size across and `sy` down, kept in the picture
/// cache.
fn rasterise_stretched(art: &Art, sx: f32, sy: f32) -> Option<Pixmap> {
    let key = art.key().text("stretched").number(sx).number(sy);
    cache::picture(key, || {
        let size = art.size();
        let w = (size.width() * sx).ceil() as u32;
        let h = (size.height() * sy).ceil() as u32;
        let mut pixmap = Pixmap::new(w.max(1), h.max(1))?;
        resvg::render(art, Transform::from_scale(sx, sy), &mut pixmap.as_mut());
        Some(pixmap)
    })
}

/// The dirt the cat tracks onto the floor under `strips`, as drawn on `out`
/// (the canvas of `view`): mud, but cream on a warm floor too dark for mud
/// to show.
fn dirt_for(out: &[u8], view: &View, strips: &[crate::scene::Footprints]) -> pawprints::Dirt {
    let mut sum = [0u32; 3];
    let mut n = 0;
    for s in strips {
        let y = view.y(s.at.y as f32 + s.at.h as f32 / 2.0) as usize;
        for x in s.at.x..s.at.x + s.at.w {
            let x = view.x(x as f32 + 0.5) as usize;
            let at = (y * view.width as usize + x) * 4;
            if let Some(p) = out.get(at..at + 3) {
                for (s, &v) in sum.iter_mut().zip(p) {
                    *s += u32::from(v);
                }
                n += 1;
            }
        }
    }
    let [r, g, b] = sum.map(|s| s / n.max(1));
    if (r * 3 + g * 6 + b) / 10 < MUD_SHOWS_ON && r > b {
        pawprints::Dirt::Cream
    } else {
        pawprints::Dirt::Mud
    }
}

/// The cat's dive through the cheese: the game's first step (it counts
/// down by twos to 0), its steps, and a step's length (a clock tick).
const DIVE_FIRST_STEP: u8 = 12;
const DIVE_STEPS: f32 = 7.0;
const DIVE_TICK: std::time::Duration = std::time::Duration::from_millis(55);
/// The share of the dive spent going in (the game's first three steps).
const DIVE_IN: f32 = 3.0 / 7.0;
/// The diving cat's size all the way in the hole, as a share of its own.
const DIVE_SMALLEST: f32 = 0.2;
/// How far it tips nose down going in (up coming out), in degrees.
const DIVE_TILT: f32 = 35.0;
/// How far above the hole's middle it starts (and ends), in world units.
const DIVE_ABOVE: f32 = 7.0;
/// The eating cat's nose reaches this far past the middle of its bowl
/// (world units), its mouth in the food.
const NOSE_IN_BOWL: f32 = 3.0;

/// A cat missing from a frame or two stays drawn this long.
const CAT_HOLD: std::time::Duration = std::time::Duration::from_millis(120);

/// The eating cat's picture starts this far below the cat's top (pixels).
const EATING_BELOW_CAT: u32 = 3;

/// From the cat's feet (or, hanging, its top) to its middle (world units).
const DIVE_CAT_MIDDLE: f32 = 6.0;
/// The hole's radius (world units): outside it the diving cat fades.
const DIVE_HOLE_RADIUS: f32 = 7.0;
/// How much darker it gets all the way in.
const DIVE_DARKEN: f32 = 0.6;

/// Mud shows on a floor this light or lighter (its luma, out of 255).
const MUD_SHOWS_ON: u32 = 110;

/// The original screen stretched over the view's world, nearest pixel; the
/// canvas outside it is black.
fn stretch(src: &[u8], dst: &mut [u8], view: &View) {
    overlay(dst, view, |sy, sx| {
        let at = (sy * WIDTH + sx) * 4;
        Some([src[at], src[at + 1], src[at + 2], src[at + 3]])
    });
}

/// Paint over the canvas `out` of `view`, pixel of the world by pixel of
/// the world: `pick` gives the colour for the world's pixel at row `sy`,
/// column `sx`, if it is painted; outside the world is black.
fn overlay(out: &mut [u8], view: &View, pick: impl Fn(usize, usize) -> Option<[u8; 4]>) {
    overlay_on_dark(out, view, |sy, sx| pick(sy, sx).map(|c| (c, None)));
}

/// What [`overlay_on_dark`] paints a pixel of the world with: its colour,
/// and another for the canvas pixels under it that are dark.
type Paint = Option<([u8; 4], Option<[u8; 4]>)>;

/// [`overlay`], where `pick` may give a second colour for the canvas pixels
/// that are dark (see [`is_dark`]) under it.
fn overlay_on_dark(out: &mut [u8], view: &View, pick: impl Fn(usize, usize) -> Paint) {
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    let w = view.width as usize;
    // The canvas columns each of the world's covers, and those outside it.
    let mut spans: Vec<(usize, std::ops::Range<usize>)> = Vec::with_capacity(WIDTH);
    let mut outside = Vec::new();
    for x in 0..w {
        let world = (x as f32 + 0.5 - view.left) / view.scale;
        if !(0.0..WIDTH as f32).contains(&world) {
            outside.push(x);
            continue;
        }
        let sx = world as usize;
        match spans.last_mut() {
            Some((last, r)) if *last == sx => r.end = x + 1,
            _ => spans.push((sx, x..x + 1)),
        }
    }
    {
        let mut row_paint: Vec<Paint> = vec![None; spans.len()];
        let mut row_of = None;
        for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
            let world = (y as f32 + 0.5 - view.top) / view.scale;
            if !(0.0..HEIGHT as f32).contains(&world) {
                row.fill(0);
                continue;
            }
            let sy = world as usize;
            // Canvas rows on the same row of the world paint alike.
            if row_of != Some(sy) {
                row_of = Some(sy);
                for (paint, (sx, _)) in row_paint.iter_mut().zip(&spans) {
                    *paint = pick(sy, *sx);
                }
            }
            for &x in &outside {
                row[x * 4..x * 4 + 4].copy_from_slice(&BLACK);
            }
            for (paint, (_, r)) in row_paint.iter().zip(&spans) {
                let Some((colour, on_dark)) = paint else {
                    continue;
                };
                let pixels = row[r.start * 4..r.end * 4].chunks_exact_mut(4);
                match on_dark {
                    None => pixels.for_each(|px| px.copy_from_slice(colour)),
                    Some(dark) => pixels.for_each(|px| {
                        px.copy_from_slice(if is_dark(px) { dark } else { colour });
                    }),
                }
            }
        }
    }
}

/// Darker than this (the sum of red, green and blue) is dark.
const DARK: u16 = 3 * 64;

/// Whether the canvas pixel `px` is dark.
fn is_dark(px: &[u8]) -> bool {
    px[..3].iter().map(|&v| u16::from(v)).sum::<u16>() < DARK
}

/// Draw a premultiplied pixmap over an opaque RGBA canvas.
fn blend(dst: &mut [u8], dst_w: u32, src: &Pixmap, x: i32, y: i32) {
    blend_faded(dst, dst_w, src, x, y, 255);
}

/// [`blend`] with `src` faded to `opacity` (255 is opaque).
/// How much the light and dark under paint (a fence's grain and veins)
/// shade it: the paint's brightness follows the wood's, from this much
/// darker to this much lighter than its own.
pub(super) const GRAIN_SHADE: (f32, f32) = (0.45, 1.2);

/// The brightness of a pixel (premultiplied RGBA), from 0 to 1, if not
/// clear.
pub(super) fn brightness(px: &[u8]) -> Option<f32> {
    (px[3] > 0).then(|| {
        let a = f32::from(px[3]);
        (0.3 * f32::from(px[0]) + 0.59 * f32::from(px[1]) + 0.11 * f32::from(px[2])) / a
    })
}

/// Paint `src` onto `dst` at (`x`, `y`) as if soaked into the wood there:
/// each pixel shaded by how light the wood under it is against the wood's
/// usual light around it, and `opacity` of it covering (out of 255).
fn blend_soaked(dst: &mut [u8], dst_w: u32, src: &Pixmap, x: i32, y: i32, opacity: u8) {
    let (dw, sw) = (dst_w as i64, i64::from(src.width()));
    let dst_h = (dst.len() / 4) as i64 / dw.max(1);
    let (x, y) = (i64::from(x), i64::from(y));
    let (x0, x1) = ((-x).max(0), sw.min(dw - x));
    let (y0, y1) = ((-y).max(0), i64::from(src.height()).min(dst_h - y));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let at = |sx: i64, sy: i64| (((y + sy) * dw + x + sx) * 4) as usize;
    // The wood's usual light under the whole picture.
    let (mut sum, mut n) = (0.0, 0.0);
    for sy in y0..y1 {
        for sx in x0..x1 {
            if let Some(b) = brightness(&dst[at(sx, sy)..at(sx, sy) + 4]) {
                sum += b;
                n += 1.0;
            }
        }
    }
    let usual = if n == 0.0 { 1.0 } else { (sum / n).max(0.05) };
    let cover = f32::from(opacity) / 255.0;
    let data = src.data();
    for sy in y0..y1 {
        for sx in x0..x1 {
            let s = ((sy * sw + sx) * 4) as usize;
            let over = &data[s..s + 4];
            if over[3] == 0 {
                continue;
            }
            let d = at(sx, sy);
            let under = &mut dst[d..d + 4];
            let shade =
                brightness(under).map_or(1.0, |b| (b / usual).clamp(GRAIN_SHADE.0, GRAIN_SHADE.1));
            let a = f32::from(over[3]) * cover;
            let keep = 1.0 - a / 255.0;
            for c in 0..3 {
                let paint = (f32::from(over[c]) * shade).min(f32::from(over[3])) * cover;
                under[c] = (paint + f32::from(under[c]) * keep).round().min(255.0) as u8;
            }
        }
    }
}

fn blend_faded(dst: &mut [u8], dst_w: u32, src: &Pixmap, x: i32, y: i32, opacity: u8) {
    let (dst_w, sw) = (dst_w as i64, i64::from(src.width()));
    let dst_h = (dst.len() / 4) as i64 / dst_w.max(1);
    let (x, y) = (i64::from(x), i64::from(y));
    // The part of the pixmap inside the canvas.
    let (x0, x1) = ((-x).max(0), sw.min(dst_w - x));
    let (y0, y1) = ((-y).max(0), i64::from(src.height()).min(dst_h - y));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let data = src.data();
    let n = ((x1 - x0) * 4) as usize;
    for sy in y0..y1 {
        let s = ((sy * sw + x0) * 4) as usize;
        let d = (((y + sy) * dst_w + x + x0) * 4) as usize;
        for (over, under) in data[s..s + n]
            .chunks_exact(4)
            .zip(dst[d..d + n].chunks_exact_mut(4))
        {
            match (over[3], opacity) {
                (0, _) | (_, 0) => {}
                (255, 255) => under[..3].copy_from_slice(&over[..3]),
                (a, o) => {
                    let o = u32::from(o);
                    let keep = 255 - u32::from(a) * o / 255;
                    for c in 0..3 {
                        under[c] =
                            (u32::from(over[c]) * o / 255 + u32::from(under[c]) * keep / 255) as u8;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn turns_in_steps() {
        assert_eq!(super::turn_step(17.3), 18.0);
        assert_eq!(super::turn_step(-1.4).to_bits(), 0.0f32.to_bits());
        assert_eq!(super::turn_step(180.0), 180.0);
    }

    use super::*;

    #[test]
    fn all_art_parses_and_rasterises() {
        let r = ModernRenderer::new();
        for (i, tree) in r.art.iter().enumerate() {
            let p = rasterise(tree, CAT_SCALE * 3.0, i % 2 == 0).expect("pixmap");
            assert!(
                p.data().chunks_exact(4).any(|px| px[3] > 0),
                "art {i} is empty"
            );
        }
    }

    #[test]
    #[ignore = "timing only"]
    fn time_loading() {
        let t = std::time::Instant::now();
        let mut r = ModernRenderer::new();
        eprintln!("parse: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        r.prepare(&View::fit(960, 600));
        eprintln!("rasterise at 960x600, both ways: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        r.prepare(&View::fit(1920, 1080));
        eprintln!("rasterise at 1920x1080, both ways: {:?}", t.elapsed());
    }

    /// An anchor measured from a piece's ink rasterised small: the bottom
    /// row with ink and the middle of the ink just above it; the same at
    /// the top.
    fn measure(tree: &Art) -> Anchor {
        let scale = 200.0 / tree.size().width();
        let p = rasterise(tree, scale, false).expect("rasterised");
        let (w, h) = (p.width() as usize, p.height() as usize);
        let ink = |x: usize, y: usize| p.data()[(y * w + x) * 4 + 3] > 64;
        let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| ink(x, y))).collect();
        let (top, bottom) = (rows[0], rows[rows.len() - 1]);
        let band = (h / 25).max(1);
        let middle = |ys: std::ops::RangeInclusive<usize>| {
            let xs: Vec<usize> = ys
                .flat_map(|y| (0..w).filter(move |&x| ink(x, y)))
                .collect();
            xs.iter().sum::<usize>() as f32 / xs.len().max(1) as f32
        };
        Anchor {
            foot_x: middle(bottom.saturating_sub(band)..=bottom) / w as f32,
            foot_y: (bottom + 1) as f32 / h as f32,
            top_x: middle(top..=(top + band).min(h - 1)) / w as f32,
            top_y: top as f32 / h as f32,
        }
    }

    /// Writes every cat and mouse drawing's anchors into it, over any it
    /// has. Run it after drawing or changing their art:
    /// `cargo test --release embed_anchors -- --ignored`
    #[test]
    #[ignore = "writes into assets/"]
    fn embed_anchors() {
        let options = usvg::Options::default();
        let cats = cat::FRAMES.iter().map(|(name, _)| ("cat", name));
        let mice = mouse::SIT_ART.iter().chain(mouse::WALK_ART);
        for (kind, name) in cats.chain(mice.map(|(name, _)| ("mouse", name))) {
            let path = format!(
                "{}/assets/modern/{kind}/{name}.svg",
                env!("CARGO_MANIFEST_DIR")
            );
            // Read now: the built-in text may be out of date.
            let mut svg = std::fs::read_to_string(&path).expect("read");
            for attribute in [" data-foot=\"", " data-top=\""] {
                if let Some(at) = svg.find(attribute) {
                    let value = at + attribute.len();
                    let end = value + svg[value..].find('"').expect("closed") + 1;
                    svg.replace_range(at..end, "");
                }
            }
            let a = measure(&Art::parse(&svg, &options).expect("parses"));
            let tag = root_tag(&svg).expect("an svg");
            let [left, top, width, height] = numbers(tag, "viewBox").expect("a viewBox");
            let attributes = format!(
                " data-foot=\"{:.2} {:.2}\" data-top=\"{:.2} {:.2}\"",
                left + a.foot_x * width,
                top + a.foot_y * height,
                left + a.top_x * width,
                top + a.top_y * height,
            );
            let at = svg.find("<svg").expect("an svg") + "<svg".len();
            svg.insert_str(at, &attributes);
            let read = anchor_in(&svg).expect("read back");
            for (wrote, got) in [
                (a.foot_x, read.foot_x),
                (a.foot_y, read.foot_y),
                (a.top_x, read.top_x),
                (a.top_y, read.top_y),
            ] {
                assert!((wrote - got).abs() < 1e-3, "{name}: {a:?} {read:?}");
            }
            std::fs::write(&path, svg).expect("write");
        }
    }

    #[test]
    fn anchors_are_read_in_view_box_units() {
        let svg = r#"<?xml?><svg data-foot="30 120" data-top="20 20" viewBox="10 20 40 100">"#;
        let a = anchor_in(svg).expect("anchors");
        assert_eq!(
            (a.foot_x, a.foot_y, a.top_x, a.top_y),
            (0.5, 1.0, 0.25, 0.0)
        );
        assert!(anchor_in(r#"<svg viewBox="0 0 1 1">"#).is_none());
    }

    #[test]
    fn every_piece_is_anchored_on_its_own_paws() {
        let r = ModernRenderer::new();
        for (i, a) in r.anchors.iter().enumerate() {
            let name = cat::FRAMES[i].0;
            assert!(
                (0.0..=1.0).contains(&a.foot_x) && (0.5..=1.001).contains(&a.foot_y),
                "{name}: {a:?}"
            );
            assert!(a.top_y < a.foot_y, "{name}: {a:?}");
            // A cycle's frames share one anchor.
            if i > 0 && cat::group_of(i) == cat::group_of(i - 1) {
                assert_eq!(a.foot_x, r.anchors[i - 1].foot_x, "{name}");
            }
        }
    }

    #[test]
    fn the_art_follows_the_window_size() {
        let mut r = ModernRenderer::new();
        let small = View::fit(640, 400);
        r.prepare(&small);
        let n = r.cache.len();
        let w_small = r.cache.values().map(Pixmap::width).max().unwrap();
        // A bigger window: the old size is dropped, and once the size holds,
        // every piece is drawn again from its SVG at the new size.
        let big = View::fit(1920, 1200);
        let t = Instant::now();
        r.follow_scale(&big, t);
        assert!(r.cache.is_empty());
        r.follow_scale(&big, t + RESCALE_SETTLE);
        r.rescaling
            .take()
            .expect("started")
            .join()
            .map(|all| r.cache.extend(all))
            .unwrap();
        assert_eq!(r.cache.len(), n);
        assert!(r.cache.keys().all(|k| k.scale == big.key()));
        let w_big = r.cache.values().map(Pixmap::width).max().unwrap();
        assert!(w_big >= w_small * 3 - 2, "{w_small} -> {w_big}");
    }

    #[test]
    fn fades_what_it_blends() {
        let mut src = Pixmap::new(1, 1).unwrap();
        src.data_mut().copy_from_slice(&[200, 100, 0, 255]);
        let blended = |opacity| {
            let mut dst = vec![0, 0, 200, 255];
            blend_faded(&mut dst, 1, &src, 0, 0, opacity);
            dst
        };
        assert_eq!(blended(255), [200, 100, 0, 255]);
        assert_eq!(blended(0), [0, 0, 200, 255]);
        let half = blended(128);
        assert!((99..=101).contains(&half[0]) && (99..=101).contains(&half[2]));
    }

    #[test]
    fn blends_inside_the_canvas_only() {
        // A 3 by 1 pixmap: opaque red, half-covering green (premultiplied),
        // clear.
        let mut p = Pixmap::new(3, 1).unwrap();
        p.data_mut()
            .copy_from_slice(&[255, 0, 0, 255, 0, 100, 0, 128, 0, 0, 0, 0]);
        let mut dst = vec![200u8; 4 * 2 * 4];
        // Half off the left edge, on the second row.
        blend(&mut dst, 4, &p, -1, 1);
        let px = |dst: &[u8], x: usize, y: usize| dst[(y * 4 + x) * 4..][..3].to_vec();
        assert_eq!(px(&dst, 0, 1), vec![99, 199, 99]);
        assert_eq!(px(&dst, 1, 1), vec![200, 200, 200]);
        assert_eq!(px(&dst, 0, 0), vec![200, 200, 200]);
        // Off the bottom: nothing.
        blend(&mut dst, 4, &p, 0, 2);
        assert!(dst.iter().all(|&c| c == 200 || c == 99 || c == 199));
        blend(&mut dst, 4, &p, 3, 0);
        assert_eq!(px(&dst, 3, 0), vec![255, 0, 0]);
    }

    #[test]
    fn stretch_fills_the_view() {
        let mut src = vec![0u8; WIDTH * HEIGHT * 4];
        src[4..8].copy_from_slice(&[1, 2, 3, 255]);
        let view = View::fit(640, 400);
        let mut dst = vec![9u8; 640 * 400 * 4];
        stretch(&src, &mut dst, &view);
        for (x, y) in [(2, 0), (3, 0), (2, 1), (3, 1)] {
            assert_eq!(&dst[(y * 640 + x) * 4..][..4], &[1, 2, 3, 255]);
        }
        assert_eq!(&dst[(640 + 1) * 4..][..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn the_world_fits_any_window() {
        // Exact fit.
        let v = View::fit(1280, 800);
        assert_eq!((v.scale, v.left, v.top), (4.0, 0.0, 0.0));
        // Wider than the world: bars left and right, any scale.
        let v = View::fit(1920, 1080);
        assert_eq!(v.scale, 5.4);
        assert_eq!((v.left, v.top), (96.0, 0.0));
        // Taller: bars above and below.
        let v = View::fit(1000, 900);
        assert_eq!((v.scale, v.left), (3.125, 0.0));
        assert_eq!(v.top, 137.0);
    }
}

#[cfg(test)]
mod size_probe {
    use super::*;

    /// Opaque area of each piece of art as drawn, in world units squared.
    #[test]
    #[ignore = "measurement only"]
    fn art_areas() {
        let mut r = ModernRenderer::new();
        let view = View::fit(3200, 2000);
        for art in 0..cat::FRAMES.len() {
            let p = r.art_pixmap(art, false, &view).expect("pixmap").clone();
            let alpha: f32 = p
                .data()
                .chunks_exact(4)
                .map(|px| px[3] as f32 / 255.0)
                .sum();
            // Rows that hold any ink, from the bottom: the drawn height.
            let w = p.width() as usize;
            let rows: Vec<usize> = p
                .data()
                .chunks_exact(w * 4)
                .enumerate()
                .filter(|(_, row)| row.chunks_exact(4).any(|px| px[3] > 128))
                .map(|(i, _)| i)
                .collect();
            let h = (rows.last().unwrap() - rows[0] + 1) as f32 / view.scale;
            eprintln!(
                "{:40} area {:6.1} height {:5.1} width {:5.1}",
                cat::FRAMES[art].0,
                alpha / (view.scale * view.scale),
                h,
                p.width() as f32 / view.scale
            );
        }
    }
}

/// Deletes the stored pictures (`--clear-cache`); the high score stays.
/// Call before the game starts.
pub fn clear_cache() -> Result<usize, String> {
    cache::clear().map_err(|e| e.to_string())
}

/// Keep this run's cache counts for `--cache-info`. Call as the game ends.
pub fn save_cache_counts() {
    cache::save_counts();
}

/// What the picture cache holds (`--cache-info`).
pub fn cache_report() -> Result<String, String> {
    cache::report().map_err(|e| e.to_string())
}

/// Forgets the stored high score (`--reset-highscore`). Call before the game
/// starts. Returns whether there was one.
pub fn reset_high_score() -> Result<bool, String> {
    cache::reset_high_score().map_err(|e| e.to_string())
}

/// The high score kept from earlier games (7 unpacked BCD digits).
pub fn stored_high_score() -> Option<[u8; 7]> {
    cache::high_score()
}

/// Keeps the high score for later games.
pub fn store_high_score(digits: &[u8]) {
    cache::save_high_score(digits);
}
