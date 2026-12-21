use log::debug;

use crate::blitting::{allocate_slot, bitblt_blocks, blit_masked_blend, compute_offset};
use crate::cat_state::Cat;
use crate::cga::cga_emu::{CGAEmulator, ThrownObject};
use crate::clock_tick::{ClockTick, is_in_vertical_retrace};
use crate::clotheslines::Clotheslines;
use crate::collidable::{Bounds, Collidable};
use crate::constants::*;
use crate::game_data::{ByteTable, WordTable, ds};
use crate::modern::thrown::{self, TURN};
use crate::random::random_masked;
use crate::screen_elements::{CLOSED_WINDOWS_ODD, THROWN_ITEM_SPRITES};
use crate::types::{BlockDesc, HorizDirection, MemoryReference, VertDirection};

// DS:1658 (words)
const THROW_SPAWN_X: WordTable = WordTable(0x1658);

// DS:1660 (bytes)
const THROW_SPAWN_Y: ByteTable = ByteTable(0x1660);

const THROW_ITEM_CONTROLLER_DIV_INIT: u8 = 13;

// DS:181E-182E - indexed by difficulty_level, hence 8 items. I wonder what the following word is used
// for, whether is padding or not.
const THROW_GRACE_TICKS_TABLE: [ClockTick; 8] = [
    ClockTick::new(0x2D),
    ClockTick::new(0x24),
    ClockTick::new(0x1B),
    ClockTick::new(0x12),
    ClockTick::new(0x9),
    ClockTick::new(0x12),
    ClockTick::new(0x1),
    ClockTick::new(0x12),
];

// DS:17d9
const THROW_DROP_BIAS_TABLE: ByteTable = ByteTable(0x17D9);

const THROW_PREVIEW_TOP: usize = 0x15e0;
const THROW_ALLOWANCE_TABLE: usize = 0x17d1; // u16[4], DS:17D1 (packed BlockDesc height|width)

const DEFAULT_COUNTDOWN_INIT: u32 = 32;

#[derive(Default, Debug, Clone)]
pub(crate) struct ThrowItemController {
    divider: u8, // u8, DS:166A

    base_x: u32, // u16, DS:1666 base X for spawning
    base_y: u32, // u8, DS:1668 base Y for spawning

    spawn_bias_flag: bool, // u8, DS:1677 throw_spawn_bias_flag.
    spawn_choice: u16,     // DS:1669 random spawn choice index

    window_counter: u8,     // DS:1665 window/throw countdown
    grace_ticks: ClockTick, // DS:166C throw_grace_window_ticks
    start_tick: ClockTick,  // DS:166E timestamp captured when throw_window_counter reaches 0x10.

    spawn_enable: bool, // DS:1670 latch enabling a single spawn attempt inside the grace window.
    spawn_latch: bool,  // DS:1678 throw_spawn_latch (set to 1 when an item is actually spawned).

    item: Option<ThrownItem>,
    /// DS:17EE — save-under for the thrown object, sized for the largest
    /// (DS:17D1: 12 lines of 2 words) and reused by every throw.
    item_background: Option<MemoryReference>,
}

#[derive(Default, Debug, Clone)]
pub(crate) struct ThrownItem {
    preview_y: u32, // u8, DS:166B current preview Y

    drop_bias: u8, // DS:1676 parameter byte selected from table @ DS:17D9.

    allowance: BlockDesc, // u16, DS:17DF (BlockDesc: height/width)
    target_x: u32,        // u16, DS:17E1
    // object_size: BlockDesc, // u16, DS:17E3 - this is embedded in our MemoryReference - this is
    // embedded in our MemoryReference
    screen_off: u32,  // u16, DS:17E7
    object_dest: u32, // u16, DS:17E5
    age: u32,         // u8, DS:17E9

    //desc: BlockDesc,  // DS:17E3
    sprite: Option<&'static MemoryReference>, // DS:17DD parameter word selected from table @ DS:17C9.
    countdown: u32,                           // u16, DS:17EA

    // SPRITE_THROWN_OBJECT save-under buffer (DS:17EE); original stores bytes here.
    background: MemoryReference,
    pub fx_started: bool, // DS:1675 — the hit on the cat was already dealt
    x: u32,               // u16, DS:1671 — thrown_item.x
    y: u32,               // u8, DS:1673 — thrown_item.y (0 means no active thrown item).

    last_tick: ClockTick,     // DS:17E5, u16
    last_dir: HorizDirection, // u8, DS:1674 (1 = right, 255 = left, 0 = still)

    pub spawned: bool,
    /// Which of the four objects it is (an index into the sprites).
    kind: usize,
    /// In the modern look: which drawing stands for it, which way it turns
    /// and how far it has turned (degrees).
    shape: usize,
    way: f32,
    angle: f32,
    /// How many times the cat has sent it back (the modern look sounds each).
    bounces: u8,
    /// Is the original's sprite on the screen (it isn't in the modern look)?
    painted: std::cell::Cell<bool>,
}

pub(crate) struct ThrownItemTickResult {
    pub stopped: bool,
    pub collided: bool,
}

#[derive(Clone, Copy)]
struct WindowProbe {
    x: u32,
    y: u32,
}

impl Collidable for WindowProbe {
    fn x(&self) -> u32 {
        self.x
    }

    fn y(&self) -> u32 {
        self.y
    }

    fn bounds(&self) -> Bounds {
        Bounds {
            right: 0x20,
            left: 0x18,
            up: 0x0f,
            down: 0x0e,
        }
    }
}

fn throw_spawn_base(choice: u16) -> (u32, u32) {
    let x = (choice & 0x03) as usize;
    let y = ((choice >> 2) & 0x03) as usize;

    (
        u32::from(THROW_SPAWN_X.get(x)),
        u32::from(THROW_SPAWN_Y.get(y)),
    )
}

fn grace_window_ticks(difficulty_level: usize) -> ClockTick {
    let idx = difficulty_level;
    THROW_GRACE_TICKS_TABLE[idx]
}

impl ThrowItemController {
    pub fn reset(&mut self) {
        self.divider = THROW_ITEM_CONTROLLER_DIV_INIT; // DS:166A
        self.window_counter = 0; // DS:1665

        if self.item.is_none() {
            self.item = Some(ThrownItem::default());
        }
        if let Some(item) = self.item_mut() {
            item.y = 0;
        }

        self.spawn_bias_flag = false; // DS:1677
        self.spawn_latch = false; // DS:1678
        self.grace_ticks = ClockTick::new(9); // DS:166C
    }

    #[allow(clippy::too_many_arguments)]
    pub fn controller_tick(
        &mut self,
        gc: &mut CGAEmulator,
        cat: &Cat,
        clotheslines: &mut Clotheslines,
        collision_active: bool,
        cupid_event_trigger: &mut bool,
        landing_phase_mode: u32,
        force_cupid_love_room: bool,
        last_landing_tick: ClockTick,
        difficulty_level: usize,
    ) {
        self.divider = self.divider.wrapping_sub(1);
        if self.divider != 0 {
            return;
        }

        // CS:193D
        self.divider = THROW_ITEM_CONTROLLER_DIV_INIT;
        if is_in_vertical_retrace() {
            return;
        }

        // 1947..1951: if window_counter !=0 call FUN_1B05
        if self.window_counter != 0 {
            let _ = self.window_tick(cat, collision_active, cupid_event_trigger);
        }

        if self.item.is_none() {
            self.item = Some(ThrownItem::default());
        }

        // TODO: Not sure we really need this check after the previous one.
        if self.item.as_ref().expect("item").y != 0 {
            return;
        }

        // 1958..195D: if window_counter !=0 → jump to 19CD
        if self.window_counter != 0 {
            self.advance_window_and_maybe_spawn(
                gc,
                cat,
                clotheslines,
                collision_active,
                cupid_event_trigger,
                force_cupid_love_room,
            );

            self.item_mut().expect("item").spawned = self.spawn_latch;
            return;
        }

        // 195F..1964:
        if cat.y() > FENCE_Y {
            return;
        }

        // 1966: spawn_bias_flag = 0
        self.spawn_bias_flag = false;

        // 196B..1986: bias after landing_phase_mode==1 and enough ticks since last_landing_tick
        if landing_phase_mode == 1 && !force_cupid_love_room {
            let now = ClockTick::now();
            if now.since(last_landing_tick) >= ClockTick::new(0x48) {
                self.spawn_bias_flag = true;
            }
        }

        // 198A..19A0: random choice with different masking
        let rnd = if self.spawn_bias_flag {
            random_masked(0x3)
        } else {
            let rnd = random_masked(0x0f);

            if rnd >= 12 {
                return;
            }
            rnd
        };

        // 19A2
        self.spawn_choice = rnd;
        let (base_x, base_y) = throw_spawn_base(rnd);

        self.base_x = base_x;
        self.base_y = base_y;
        self.item_mut().expect("item").spawned = self.spawn_latch;

        // 19B1..19B4: FUN_1B05; if carry, retry selection (we defer to next tick)
        if self.window_tick(cat, collision_active, cupid_event_trigger) {
            return;
        }

        // 19B6..19C8: open window + grace config
        self.window_counter = 0x1D;
        self.grace_ticks = grace_window_ticks(difficulty_level);
        self.spawn_enable = true;
        self.spawn_latch = false;

        // Fall through to 19CD path in the same call.
        self.advance_window_and_maybe_spawn(
            gc,
            cat,
            clotheslines,
            collision_active,
            cupid_event_trigger,
            force_cupid_love_room,
        );
    }

    fn advance_window_and_maybe_spawn(
        &mut self,
        gc: &mut CGAEmulator,
        cat: &Cat,
        clotheslines: &mut Clotheslines,
        collision_active: bool,
        cupid_event_trigger: &mut bool,
        force_cupid_love_room: bool,
    ) {
        // 19CD: FUN_1B05; if carry RET
        if self.window_tick(cat, collision_active, cupid_event_trigger) {
            return;
        }

        // 19D2..19E0: a clothesline over the window sets clotheslines.speed_flag and
        // skips this step, so the window rows are not drawn over the line (or the
        // mice / cat on it).
        let line_over_window = self.compute_clothesline_speed_flag(clotheslines);
        clotheslines.set_speed_flag(line_over_window);
        if line_over_window {
            return;
        }

        let now = ClockTick::now();
        // 19E1..19EC: capture tick at counter==0x10
        if self.window_counter == 0x10 {
            self.start_tick = now;
        }

        // 19F0..1A75: spawn attempt at counter==0x0F. Within the grace period the
        // window holds at this step (RET at 1A75) until an item is thrown.
        if self.window_counter == 15 && now.since(self.start_tick) < self.grace_ticks {
            if !self.spawn_enable
                || self.item.as_ref().expect("item").y != 0
                || force_cupid_love_room
            {
                return;
            }

            self.spawn_enable = false; // 1A1A
            self.spawn_latch = true; // 1A1E

            let x = self.base_x + random_masked(0x000F) as u32;
            let y = self.base_y;

            // parameter selection
            // We could mask with 0x0003, but this is closer to the original
            let sel: usize = random_masked(0x0006) as usize >> 1;
            let last_dir = if x < cat.x {
                HorizDirection::Rightward
            } else {
                HorizDirection::Leftward
            };
            let sprite = &THROWN_ITEM_SPRITES[sel];
            let background = *self
                .item_background
                .get_or_insert_with(|| allocate_slot(BlockDesc::new(0x0C, 2)));
            let allowance = BlockDesc::from(ds().peek_16(THROW_ALLOWANCE_TABLE + sel * 2));

            self.item = Some(ThrownItem {
                x,
                y,
                countdown: DEFAULT_COUNTDOWN_INIT,
                last_dir,
                allowance,
                object_dest: compute_offset(x, y) as u32,
                background,
                sprite: Some(sprite),
                kind: sel,
                shape: next_shape(),
                way: if next_shape() & 1 == 0 { 1.0 } else { -1.0 },
                drop_bias: THROW_DROP_BIAS_TABLE.get(sel),
                age: 1,
                fx_started: false,
                spawned: true,
                ..Default::default()
            });

            return;
        }

        // DS:1A76: DEC window_counter
        self.window_counter -= 1;

        if let Some(item) = self.item.as_mut() {
            // 1A7A..1A9A: preview_y computation
            let y = if self.window_counter > 0x0E {
                self.base_y + self.window_counter as u32 - 14
            } else {
                self.base_y + 14 - self.window_counter as u32
            };

            debug!(
                "Window counter: {} base_y: {} preview_y: {}",
                self.window_counter, self.base_y, y,
            );
            item.preview_y = y;

            // 1A9E..1AE9: draw 4 words to ES:B800 at compute_offset(base_x, preview_y)
            let dst = compute_offset(self.base_x, y);
            let preview_desc = BlockDesc::new(1, 4);
            if self.window_counter > 14 {
                if force_cupid_love_room {
                    // SI = 0x15E0 + ((preview_y - base_y) << 3)
                    let delta = (item.preview_y - self.base_y) as usize;
                    let src = THROW_PREVIEW_TOP + (delta << 3);
                    bitblt_blocks(
                        gc,
                        dst,
                        &MemoryReference::from_addr(src as u16, preview_desc),
                    );
                } else {
                    // STOSW.REP clearing
                    gc.fill_linear_w(dst, 4, 0);
                }
            } else {
                // CS:1AD7 — MOVSW.REP with CX=4 from DS:2681 (odd address), stride 10 bytes per entry.
                let delta = item.preview_y.wrapping_sub(self.base_y) as usize;
                let sprite = CLOSED_WINDOWS_ODD[delta].with_desc(preview_desc);
                bitblt_blocks(gc, dst, &sprite);
            }
        } else {
            unreachable!();
        }
    }

    fn window_tick(
        &mut self,
        cat: &Cat,
        collision_active: bool,
        cupid_event_trigger: &mut bool,
    ) -> bool {
        let probe = WindowProbe {
            x: self.base_x,
            y: self.base_y,
        };

        if !probe.collision(cat) {
            return false;
        }

        if cat.vert_dir == VertDirection::Downward
            && !collision_active
            && cat.y() < 0x60
            && self.window_counter >= 0x05
            && self.window_counter < 0x19
        {
            *cupid_event_trigger = true;
        }

        true
    }

    fn compute_clothesline_speed_flag(&self, clotheslines: &Clotheslines) -> bool {
        let choice = self.spawn_choice as u8;
        if choice >= 8 {
            return false;
        }

        let mut idx = 1usize;
        if (choice & 0x04) != 0 {
            idx <<= 1;
        }

        let x = clotheslines.clothesline_x(idx);
        let upper = x + 16;
        if upper < self.base_x {
            return false;
        }

        let lower = upper.saturating_sub(48);
        if lower > self.base_x {
            return false;
        }

        true
    }

    #[inline]
    pub fn item_mut(&mut self) -> Option<&mut ThrownItem> {
        self.item.as_mut()
    }

    #[inline]
    pub fn item(&self) -> Option<&ThrownItem> {
        self.item.as_ref()
    }

    #[inline]
    pub(crate) fn set_spawn_latch(&mut self, val: bool) {
        self.spawn_latch = val;
    }

    #[inline]
    /// DS:1678 — the item was really thrown at the cat.
    pub(crate) fn spawn_latch(&self) -> bool {
        self.spawn_latch
    }

    pub(crate) fn spawn_bias_flag(&self) -> bool {
        self.spawn_bias_flag
    }
}

impl ThrownItem {
    #[inline]
    pub fn sprite(&self) -> &MemoryReference {
        self.sprite.expect("item")
    }

    #[inline]
    // CS:1922
    pub fn plot(&self, gc: &mut CGAEmulator) {
        if self.sprite.is_some() && self.painted.replace(false) {
            // CS:1922 — plot_thrown_object uses allowance size (DS:17E3).
            let back = self.background.with_desc(self.allowance);
            bitblt_blocks(gc, self.object_dest as usize, &back);
        }
    }

    // CS:1850 — thrown_item.update
    pub(crate) fn tick(
        &mut self,
        cat: &Cat,
        gc: &mut CGAEmulator,
        spawn_bias_flag: bool,
    ) -> ThrownItemTickResult {
        let mut result = ThrownItemTickResult {
            stopped: false,
            collided: false,
        };

        if self.y == 0 {
            return result;
        }

        let now = ClockTick::now();
        if self.last_tick == now {
            return result;
        }
        self.last_tick = now;

        // CS:185D..187A — gate the "stop on cat X" check with spawn_bias_flag.
        if spawn_bias_flag {
            let item_x = self.x & 0xFFF8;
            let cat_x = cat.x & 0xFFF8;
            if item_x == cat_x {
                self.last_dir = HorizDirection::Still;
            }
        }

        self.age = (self.age + 1) & 0xFF;

        // CS:1883: the speed only runs down once it is at 1.
        if self.countdown <= 1 {
            self.countdown = self.countdown.wrapping_sub(1) & 0xFFFF;
        }

        // CS:188E: SHR DL only — the high byte stays.
        let step = (self.countdown & 0xFF00) | ((self.countdown & 0xFF) >> 3);
        if self.last_dir == HorizDirection::Rightward {
            let next = self.x + step;

            self.x = if next < 303 { next } else { 302 };
        } else if self.last_dir != HorizDirection::Still {
            self.x = self.x.saturating_sub(step);
        }

        let y_sum = ((self.age >> 1) + (self.y & 0xFF)) & 0xFF;
        let drop_bias = u32::from(self.drop_bias);
        let adjusted = y_sum.wrapping_sub(drop_bias) & 0xFF;
        let height = self.allowance.height() as u32;
        if y_sum >= drop_bias && adjusted >= height {
            self.y = 0;
            self.spawned = false;
            self.plot(gc);
            gc.framebuffer_ref().thrown(None);
            result.stopped = true;
            return result;
        }

        self.y = y_sum;
        self.target_x = self.x;
        self.screen_off = compute_offset(self.x, self.y) as u32;

        // The modern look draws the object itself, and turns it as it falls.
        let modern = gc.framebuffer_ref().modern_look();
        self.angle += TURN * self.way;
        gc.framebuffer_ref().thrown(modern.then_some(ThrownObject {
            x: self.x as usize,
            y: self.y as usize,
            kind: self.kind,
            shape: self.shape,
            angle: self.angle,
            bounces: self.bounces,
        }));

        // CS:18F8 — skip plot when age == 2
        if self.age != 2 {
            self.plot(gc);
        }

        // CS:18FD — collision gate
        if self.hits(cat, modern) {
            result.collided = true;
            return result;
        }

        // CS:1906
        self.object_dest = self.screen_off;
        if modern {
            return result;
        }
        self.painted.set(true);
        let back = self.background.with_desc(self.allowance);
        blit_masked_blend(gc, self.screen_off as usize, back, *self.sprite());
        result
    }
}

impl ThrownItem {
    /// Has the object hit the cat? In the original look as the original has
    /// it (the cat's position within a box around the object); in the modern
    /// look, the cat's box touching the drawn shape as it is turned.
    pub(crate) fn hits(&self, cat: &Cat, modern: bool) -> bool {
        if !modern {
            return self.collision(cat);
        }
        self.y != 0
            && thrown::hits(
                self.shape,
                self.kind,
                self.angle,
                (self.x as f32, self.y as f32),
                (cat.x as f32, cat.y as f32),
            )
    }

    /// CS:1BC0 — it bounces off the cat the other way, fast.
    pub fn bounce(&mut self) {
        self.last_dir = if self.last_dir == HorizDirection::Leftward {
            HorizDirection::Rightward
        } else {
            HorizDirection::Leftward
        };
        self.way = -self.way; // the modern look turns it the other way
        self.bounces = self.bounces.wrapping_add(1);
        self.countdown = 0x60; // DS:17EA
        self.age = 1; // DS:17E9
    }
}

impl Collidable for ThrownItem {
    fn x(&self) -> u32 {
        self.x
    }

    fn y(&self) -> u32 {
        self.y
    }

    /// CS:1B8A — the item's height (DS:17DF) above, 0x0E below.
    fn bounds(&self) -> Bounds {
        Bounds {
            right: 0x10,
            left: 0x18,
            up: self.allowance.height() as u32,
            down: 0x0E,
        }
    }
}

impl std::fmt::Display for ThrownItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ThrownItem(x={}, y={}, spawned={})",
            self.x, self.y, self.spawned
        )
    }
}

/// Which drawing stands for the next object thrown in the modern look: from
/// a generator of its own, so the original's random numbers go on as ever.
fn next_shape() -> usize {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut x = STATE.load(Ordering::Relaxed);
    if x == 0 {
        x = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
            | 1;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    STATE.store(x, Ordering::Relaxed);
    (x >> 16) as usize % thrown::SVGS.len()
}
