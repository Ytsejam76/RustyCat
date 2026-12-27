#![allow(unused)]
use std::collections::btree_set::Difference;
use std::ffi::CStr;
use std::ops::Add;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use chrono::offset;
use log::{debug, info, trace, warn};
use rodio::source;
use winit::keyboard::{Key, KeyCode};

use crate::blitting::*;
use crate::broom::Broom;
use crate::cat_state::*;
use crate::cga::cga_emu::{self, CGAEmulator, PLANE_OFFSET_W};
use crate::clock_tick::{CPU_4_77, ClockTick, is_in_vertical_retrace};
use crate::clotheslines::{ANIM_DELAY_TABLE, Clotheslines};
use crate::collidable::{Bounds, Collidable, Point};
use crate::config::Config;
use crate::constants::*;
use crate::dog::{
    DOG_APPEAR_CHANCE, DOG_MAX_X, DOG_SLIDE_FRAMES, DOG_STEP, DOG_TURN_CHANCE, DogState,
};
use crate::entry_effect::EntryEffect;
use crate::game_data::{WordTable, ds};
use crate::gameplay_metrics::GAMEPLAY;
use crate::item::*;
use crate::keyboard::KeyboardHandler;
use crate::keyboard::{BONUS_REQUEST, KeyIdx};
use crate::music::main_melody;
use crate::random::*;
use crate::room::RoomId;
use crate::rooms::bird_cage::{Aviary, BirdCage};
use crate::rooms::cupid_love::{Cupid, CupidLove};
use crate::rooms::fishbowl_pool::{FishbowlPool, Pool, SWIMMERS};
use crate::rooms::fishbowl_room::FishbowlRoom;
use crate::rooms::room::{MainOutsideRoom, Room as RoomTrait};
use crate::rooms::sleeping_dogs::{Kennel, SleepingDogs};
use crate::rooms::spider_library::{
    BITE_DESC, BITE_SPRITE, Library, SpiderLibrary, cling_to_bookcase,
};
use crate::rooms::swiss_cheese::{Cheese, SwissCheese};
use crate::scene::{PoolScene, SwimCat};
use crate::screen_elements::*;
use crate::screen_metrics::SCREEN;
use crate::sound::player::{SOUND_BASE_1, SOUND_BASE_2};
use crate::sound_effects::Divisor;
use crate::sound_service::SoundService;
use crate::sprite_mapping_iter::SpriteMappingIter;
use crate::types::*;
use crate::white_cat::WhiteCat;

pub(crate) const INPUT_POLL_INTERVAL: u32 = 2;

const INTER_TICK_SLEEP_SEC: f32 = 0.01 / TICK_PER_SECOND; // About 0.549 msecs, roughly speaking 1/30 of the frame period time at 60fps
const NEXT_SOUND_TIME_DELTA: u32 = 846; // DS:56DA, u16
const TIMER_3_DELAY: u32 = 48;
/// In the modern look the start menu comes up this long after the title (about 8 secs), if no key did it.
const MENU_AFTER: u32 = 146;
const LONG_POST_CONFIG: u32 = 72; // About 4 secs
const SHORT_AFTER_BOOT: u32 = 6; // About ~329 msecs
const COPYRIGHT_FLIP_TICKS: u32 = 36;
const TIMER_3_CAT_UPDATE: u32 = 18;
const CAT_RANDOM_THRESHOLD: u16 = 0xa0;

mod aviary;
mod bonus;
mod cupid;
mod kennel;
mod swiss;

/// DS:1269 — per scene, the first of its ledges in the tables below.
const ROOM_LEDGES: usize = 0x1269;
/// DS:1029 (row, 0-terminated), DS:1089 (the cat hangs from it), DS:10E9
/// (left X) and DS:11A9 (width) — ledges the cat can land on in the rooms.
const LEDGE_Y: usize = 0x1029;
const LEDGE_HANGS: usize = 0x1089;
const LEDGE_X: usize = 0x10E9;
const LEDGE_WIDTH: usize = 0x11A9;

/// CS:1D84 — "OOPS!", shown back in the alley.
const OOPS_TEXT: u16 = 0x185B;
/// DS:1C26 — exclamations ("OUCH!"...) after being thrown out of a room, in turn.
const THROWN_OUT_TEXTS: WordTable = WordTable(0x1C26);
/// DS:1C1E — masks that make the text flicker at the end.
const TEXT_FLICKER: WordTable = WordTable(0x1C1E);
/// CS:1E34/1E37 — where the text goes and its size (12 lines of 8 words).
const TEXT_OFFSET: usize = 0x0ED0;
const TEXT_DESC: BlockDesc = BlockDesc::new(0x0C, 8);
const TEXT_WORDS: usize = 0x60;
/// DS:5A87 — tune back in the alley; DS:5AA3 — tune after being thrown out
/// (0-terminated).
const RETURN_TUNE: WordTable = WordTable(0x5A87);
const THROWN_OUT_TUNE: WordTable = WordTable(0x5AA3);
/// DS:5F62 — the bulldog's two frames; DS:60E4 — where its three
/// "KITTY"s go.
const DOG_OUT_FRAMES: WordTable = WordTable(0x5F62);
const DOG_OUT_KITTY: WordTable = WordTable(0x60E4);

const INITIAL_LOOP_COUNTER: usize = 0x7898;
const MAX_LOOP_COUNTER: usize = 0x108F;

const OFFSET_103E: usize = 0x103e;
const OFFSET_12C0: usize = 0x12c0;
const OFFSET_3A98: usize = 0x3a98;
const OFFSET_1090: usize = 0x1090;
const THRES_171F: usize = 0x171F;

/// How many middle pieces the bin at screen byte `offset` has: the one
/// standing higher up has three.
fn bin_middles(offset: usize) -> usize {
    if offset > THRES_171F { 2 } else { 3 }
}
const BIN_OFFSET_2A86: usize = 0x2A86;

/// Half the cat's width, in game pixels.
const CAT_HALF_WIDTH: f32 = 10.0;
const SLEEP_DELAY: f32 = (360_f32 * 17_f32) / CPU_4_77;

pub(crate) const SPRITE_BYTE_053D: usize = 0x053d;
pub(crate) const SPRITE_BYTE_053A: usize = 0x053a;

const BIN_Y_BIAS: u32 = 50;

const MIN_CAT_X: u32 = 0x20;
const MAX_CAT_X: u32 = 0x120;

const PAUSE_BLOCK_DESC: BlockDesc = BlockDesc::new(16, 32);
const PAUSE_BLOCK_OFF: usize = 0x0DCA;

#[repr(u8)]
enum LandingPhaseMode {
    None = 0,             // normal
    FenceJustReached = 1, // baseline tick captured (DS:0556)
    Active = 2,           // used by other logic (e.g., exit/doorway thresholds)
}

#[derive(Clone, Default, Copy, Debug, PartialEq, Eq)]
enum Phase {
    #[default]
    TitleInit,
    Config,
    Restart,
    YardInit,
    YardTick,
    RoomInit,
    RoomTick,
    AfterRoomCleanup,
}

#[derive(Clone, Default)]
struct ControlFlags {
    force_cupid_room: bool,          // u8, DS:0418
    yard_reentry_landing_mode: bool, // u8, DS:0419 - return to config screen
    config_done: bool,               // u8, DS:041A - start timeout expired
    room_exit_immediate: bool,       // u8, DS:041B - return to config screen
    return_to_config_screen: bool,   // u8, DS:041C - return to config screen
    return_to_title: bool,
    exit_flag: bool, // u8, DS:6A8A

    esc_last_presscount: u32, // u16, DS:127D

    exit_requested: bool, // This was not present. Added to handle CRTL-Y
}

/// How long the dog's music plays before it shows (clock ticks: a second).
const DOG_LEAD_TICKS: u32 = 18;

pub struct AlleyCat {
    current_timer_value: u16, // DS:2AE5   scratch
    loop_counter: u16,        // DS:?   main loop counter
    last_sprite: u16,         // DS:?   debug/trace
    yard_tick_divider: u32,   // u8, DS:040F

    bin_offset: usize,      // DS:?   asset base (host-side)
    anim_logic_active: u32, // u8, DS:0531 — master “anim logic enabled” latch (to-verify)

    copyright_owners_cycle: u16,       // DS:?   title
    copyright_owners_timer: ClockTick, // DS:?   title

    graffitti_idx: usize,            // DS:?   outside-room index
    intro_anim_frames_remaining: u8, // u8, DS:0558 — intro frames remaining
    intro_anim_delay_frames: u8,     // u8, DS:0559 — per-frame intro delay
    computed_offset_boh: usize,      // DS:?   scratch vmem offset
    max_lives: i16,                  // u8, DS:1F80 — lives counter (stored as i16 here)
    num_lives: i16,                  // DS:?   runtime lives

    timer_0: ClockTick,     // DS:?   misc timer
    timer_3: ClockTick,     // DS:?   misc timer
    frame_timer: ClockTick, // u8, DS:? — pacing (0x10/0x30 in pool logic) (to-verify)

    cat: Cat, // DS:055C..057C.. etc (x,y,dirs,phase,ptrs)

    main_screen_initial_x: u32, // u16, DS:0001 — initial X for main screen
    main_screen_initial_y: u32, // u8, DS:0003 — initial Y for main screen
    room: RoomId,               // u16, DS:0004
    cached_room: RoomId,        // u16, DS:0006
    active_room: Box<dyn RoomTrait>,

    collision: bool, // u8, DS:055A — becomes 1 on impact (finish_throw_redraw)
    prev_animation_tick: ClockTick, // u16, DS:0544

    sound_service: SoundService,
    /// The modern look's title music.
    music: crate::sound::theme::Music,
    canary: crate::sound::canary::Canary,
    /// The modern look's sound effects, and where the cat was going when
    /// they were last thought of.
    effects: crate::sound::effects::Effects,
    cat_was: (RoomId, VertDirection),

    frame_update_timer: ClockTick, // u16, DS:057D — BIOS tick snapshot
    some_animation_frame: u32,     // u16, DS:057F — per-frame cadence value
    delay_timer_cat_anim_frame: u32, // u16, DS:0684 — cat frame delay timer

    swiss_event_index: u32, // u8, DS:39E0 — swiss-room mini-event index/phase
    swiss_event_timer: u32, // u8, DS:39E1 — swiss-room mini-event timer

    // ——— Swiss-cheese mini-event extras (used by FUN_1723_3E90) ———
    swiss_last_tick: ClockTick, // u16, DS:3D16 — last BIOS tick when swiss event stepped
    swiss_min_step_ticks: u16,  // u16, DS:3D18 — min ticks between swiss steps
    swiss_cat_y_stash: u8,      // u8,  DS:3D05 — saved Y baseline used during event
    swiss_cat_x_stash: u16,     // u16, DS:3D03 — saved X baseline used during event
    swiss_src_a_offset: u16,    // u16, DS:39E2 — src offset A chosen from table
    swiss_src_a_attr: u8,       // u8,  DS:39E4 — attr mask A (0x00 / 0x80)
    swiss_src_b_offset: u16,    // u16, DS:39E6 — src offset B chosen from table
    swiss_src_b_attr: u8,       // u8,  DS:39E8 — attr mask B (0x00 / 0x80)

    dogs_event_active_flag: bool, // u8, DS:44BD — the cat is eating from a bowl (scene 6)
    some_counter_anim_logic_active_to_6: u32, // u8, DS:05F5 — pool loop counter (wraps to 6)
    fishbowl_anchor_tick: ClockTick, // u16, DS:05F1 — timing anchor used in pool
    something_cat_vertpos_05f4: u32, // u8, DS:05F4 — sink target Y for pool (to-verify)
    no_bg_avail: bool,            // u8, DS:0583 — background buffer invalid
    landing_phase_mode: u32, // u8, DS:0550 — 1 on the fence, 2 dropping back from a window or knocked down

    cur_difficulty_level: usize,      // u16, DS:0008
    selected_difficulty_level: usize, // u16, DS:6df8

    desired_horiz_dir: HorizDirection, // i8,  DS:0698 — desired X dir (0/±1)
    desired_vert_dir: VertDirection,   // i8,  DS:0699 — desired Y dir (0/±1)

    room_exit_immediate: bool, // u8, DS:041b - exit room
    return_to_title: bool,     // u8, DS:041c - return to title screen
    white_cat_hit_latch: bool, // u8, DS:056C

    last_random_room_id: RoomId, // u16, DS:041D
    prev_random_room_id: RoomId, // u16, DS:041F

    cupid_event_trigger: bool,  // u8, DS:0551 — set when Cupid trigger hit
    animation_state_flag: bool, // u8, DS:0584 — special animation active
    animation_control_flag: u8, // u8, DS:0576 — speed/amplitude scalar
    reaction_pose_active: bool, // u8, DS:05F3 — reaction pose (pool mode)
    pool_sink_target_y: u32,    // u8, DS:05F4
    spool_loop_counter_mod6: u32, // u8, DS:05F5

    last_landing_tick: ClockTick, //u16, DS:0556

    // ——— Dog / cutscene controller block ———
    dog: DogState,

    //thrown_item: Option<ThrownItem>, // DS:1673 family (x,y,timer,allowance, etc.)
    throw_controller: ThrowItemController,
    white_cat: WhiteCat,

    fishbowl_active_flag: bool, // u8,  DS:0552 — leave the room without the landing sequence
    dog_threw_cat_out: bool,    // DS:0552 == 0xDD — the dog carried the cat out of the room
    return_text_idx: u16,       // u16, DS:1C30 — next text shown after being thrown out
    return_tune_idx: usize,     // u16, DS:5A85
    /// The modern look's stinger plays in place of the return tune.
    pub(crate) return_tune_silent: bool,
    /// The modern look's start menu, while it is up on the title.
    menu: Option<crate::menu::Menu>,
    /// What the menu's Config screen sets, as last chosen.
    config: Config,
    /// The modern look's calls for air heard in the pool, and when the last
    /// one is over.
    meows_called: u8,
    meow_ends: Option<std::time::Instant>,
    return_tune_tick: ClockTick, // u16, DS:5A83
    pool_cupid_gate_flag: bool,  // u8,  DS:0553 — the room is won
    fishbowl_dive_flag: bool,    // u8,  DS:0554 — cat jumped into the fishbowl (scene 1 → 2)

    room_entry_tick: ClockTick, // u16, DS:0410 — BIOS tick when the cat left the alley
    broom: Broom,               // DS:327A..32F1 — room broom and footprints

    high_score: Vec<u8>,   // [u8; 7] DS:1F89 — the high score, unpacked BCD
    player_score: Vec<u8>, // [u8; 7] DS:1F82 — the score, unpacked BCD

    pool: Pool, // DS:3410..351B — fish, eels and water surface (scene 2)
    /// How the cat last swam, for the modern look: across, and leftward.
    swim_pose: (bool, bool),
    library: Library,     // DS:37A0..39CC — spider and the flower pots (scene 3)
    kennel: Kennel,       // DS:43A0..44FC (scene 6)
    aviary: Aviary,       // DS:401E..40FF (scene 5)
    cheese: Cheese,       // DS:39E2..3EDD (scene 4)
    cupid: Cupid,         // DS:2B4A..2E98, 4548..45C7, 70EC..7127 (scene 7)
    action_pressed: bool, // DS:069A == 0 — Alt (or the joystick button) held
    level_start_tick: ClockTick, // u16, DS:0412 — when the level started
    climb_note: usize,    // u16, DS:5A62 (/2) — next note of the bonus climb
    climb_trill: u8,      // u8,  DS:5A82
    climb_trill_tick: ClockTick, // u16, DS:5A80
    love_tune_pos: u16,   // u16, DS:59BE
    love_tune_tick: ClockTick, // u16, DS:59C0
    love_tune_last: u16,  // u16, DS:59BC
    /// The modern look's piano plays the love scene, and the beeper's tune is silent.
    love_tune_silent: bool,

    last_input_tick: ClockTick, // u16, DS:069F — last BIOS tick when input was processed

    room_build_gate_rows: u16, // u16, DS:0414
    /// Debug (F11): show the bonus screen on the way to the alley; and how
    /// many times it has been shown, for a different height each time.
    debug_bonus: bool,
    debug_bonus_shown: u32,

    allow_joystick_start: bool, // u8, DS:069b

    screen_fill_pattern: u16,  // u16, DS:1839
    entry_effect: EntryEffect, // DS:5016..52C8

    flags: ControlFlags,
    phase: Phase,

    clotheslines: Clotheslines,

    time_of_day: ClockTick, // u32, DS:6DFC but for now we only count ticks since midnight
}

impl AlleyCat {
    pub fn new(config: &Config) -> Self {
        let now = ClockTick::now();
        init_slot_bank(BlockDesc::new(16, 32)); // DS:000E, [u16, 512]
        let mut cat = Cat::default();

        let room = RoomId::MainOutside;
        let active_room = Self::make_room(room);

        AlleyCat {
            current_timer_value: 0xFA59, // u16, DS:?       — scratch
            loop_counter: 0,             // u16, DS:?       — main loop counter
            last_sprite: 0xFF,           // u8,  DS:?       — debug/trace
            yard_tick_divider: 0,        // u8,  DS:040F    — yard tick divider

            bin_offset: 0x00,     // u8,  DS:?       — asset base (host-side)
            anim_logic_active: 0, // u8,  DS:0531    — master “anim logic enabled” latch (to-verify)

            copyright_owners_cycle: 0, // u8,  DS:?       — title cycle index
            copyright_owners_timer: now, // u16, DS:?       — title timer anchor

            graffitti_idx: 0x0000, // u8,  DS:?       — outside-room index
            intro_anim_frames_remaining: 0, // u8,  DS:0558    — intro frames remaining
            intro_anim_delay_frames: 0, // u8,  DS:0559    — per-frame intro delay
            computed_offset_boh: 0, // u16, DS:?       — scratch vmem offset

            max_lives: 0, // i16, DS:1F80    — lives counter (stored as i16 here)
            num_lives: 0, // i16, DS:?       — runtime lives

            timer_0: now,     // u16, DS:?       — misc timer
            timer_3: now,     // u16, DS:?       — misc timer
            frame_timer: now, // u16, DS:?       — pacing (0x10/0x30 in pool logic) (to-verify)

            cat,                              //      DS:055C..  — (x,y,dirs,phase,ptrs)
            main_screen_initial_x: 0,         // u16, DS:0001 — initial X for main screen
            main_screen_initial_y: 0,         // u8, DS:0003 — initial Y for main screen
            room,                             // u16, DS:0004
            cached_room: RoomId::MainOutside, // u16, DS:0006
            active_room,

            collision: false, // u8,  DS:055A    — becomes 1 on impact (finish_throw_redraw)
            prev_animation_tick: now, // u16, DS:0544    — last frame tick snapshot

            sound_service: SoundService::new(config),
            music: crate::sound::theme::Music::new(),
            effects: crate::sound::effects::Effects::new(),
            cat_was: (RoomId::MainOutside, VertDirection::Still),
            canary: crate::sound::canary::Canary::new(),

            frame_update_timer: now, // u16, DS:057D    — BIOS tick snapshot
            some_animation_frame: 0, // u16, DS:057F    — per-frame cadence value
            delay_timer_cat_anim_frame: 0, // u16, DS:0684    — cat frame delay timer

            swiss_event_index: 0, // u8,  DS:39E0    — swiss-room mini-event index/phase
            swiss_event_timer: 0, // u8,  DS:39E1    — swiss-room mini-event timer

            // ——— Swiss-cheese mini-event extras (used by FUN_1723_3E90) ———
            swiss_last_tick: now, // u16, DS:3D16    — last BIOS tick when swiss event stepped
            swiss_min_step_ticks: 0, // u16, DS:3D18    — min ticks between swiss steps
            swiss_cat_y_stash: 0, // u8,  DS:3D05    — saved Y baseline used during event
            swiss_cat_x_stash: 0, // u16, DS:3D03    — saved X baseline used during event
            swiss_src_a_offset: 0, // u16, DS:39E2    — src offset A chosen from table
            swiss_src_a_attr: 0,  // u8,  DS:39E4    — attr mask A (0x00 / 0x80)
            swiss_src_b_offset: 0, // u16, DS:39E6    — src offset B chosen from table
            swiss_src_b_attr: 0,  // u8,  DS:39E8    — attr mask B (0x00 / 0x80)

            dogs_event_active_flag: false,          // u8,  DS:44BD
            some_counter_anim_logic_active_to_6: 0, // u8, DS:05F5    — pool loop counter (wraps to 6)
            fishbowl_anchor_tick: now,              // u16, DS:05F1    — timing anchor used in pool
            something_cat_vertpos_05f4: 0, // u8,  DS:05F4    — sink target Y for pool (to-verify)
            no_bg_avail: false,            // u8,  DS:0583    — background buffer invalid
            landing_phase_mode: 0,         // u8,  DS:0550

            cur_difficulty_level: 0,      // u16, DS:0008
            selected_difficulty_level: 1, // u16, DS:0008

            desired_horiz_dir: HorizDirection::Still, // i8,  DS:0698    — desired X dir (0/±1)
            desired_vert_dir: VertDirection::Still,   // i8,  DS:0699    — desired Y dir (0/±1)

            room_exit_immediate: false, // u8, DS:041b - exit room
            return_to_title: false,     // u8, DS:041c - return to title screen
            white_cat_hit_latch: false, // u8, DS:056C

            last_random_room_id: RoomId::Invalid, // u16, DS:041D
            prev_random_room_id: RoomId::Invalid, // u16, DS:041F

            cupid_event_trigger: false, // u8,  DS:0551    — set when Cupid trigger hit
            animation_state_flag: false, // u8,  DS:0584    — special animation active
            animation_control_flag: 0,  // u8,  DS:0576    — speed/amplitude scalar
            reaction_pose_active: false, // u8,  DS:05F3    — reaction pose (pool mode)
            pool_sink_target_y: 0,      // u8, DS:05F4
            spool_loop_counter_mod6: 0, // u8, DS:05F5

            last_landing_tick: ClockTick::now(),

            // ——— Dog / cutscene controller block ———
            dog: DogState::default(),

            fishbowl_active_flag: false, // u8,  DS:0552
            dog_threw_cat_out: false,
            return_text_idx: 0,
            return_tune_idx: 0,
            return_tune_silent: false,
            menu: None,
            config: config.clone(),
            meows_called: 0,
            meow_ends: None,
            return_tune_tick: ClockTick::default(),
            pool_cupid_gate_flag: false, // u8,  DS:0553
            fishbowl_dive_flag: false,   // u8,  DS:0554

            room_entry_tick: now, // u16, DS:0410
            broom: Broom::default(),

            pool: Pool::default(),
            swim_pose: (false, false),
            library: Library::default(),
            kennel: Kennel::default(),
            aviary: Aviary::default(),
            cheese: Cheese::default(),
            cupid: Cupid::default(),
            action_pressed: false,
            level_start_tick: ClockTick::default(),
            climb_note: 0,
            climb_trill: 0,
            climb_trill_tick: ClockTick::default(),
            love_tune_pos: 0,
            love_tune_tick: ClockTick::default(),
            love_tune_last: 0,
            love_tune_silent: false,

            last_input_tick: ClockTick::now(), // u16, DS:069F — last BIOS tick when input was processed

            // [u8; 7] DS:1F82..1F89 — high score display buffer (7 bytes)
            high_score: crate::modern::stored_high_score().map_or_else(
                || ds()[HIGH_SCORE_OFFSET..HIGH_SCORE_OFFSET + 7].to_vec(),
                |d| d.to_vec(),
            ),
            // [u8; 7] DS:1F89..1F90 — high score display buffer (7 bytes)
            player_score: ds()[PLAYER_SCORE_OFFSET..PLAYER_SCORE_OFFSET + 7].to_vec(),

            room_build_gate_rows: 0,
            debug_bonus: false,
            debug_bonus_shown: 0,
            allow_joystick_start: false,
            screen_fill_pattern: 0,
            entry_effect: EntryEffect::default(),

            flags: Default::default(),
            phase: Phase::TitleInit,

            clotheslines: Default::default(),

            time_of_day: ClockTick::now(),
            throw_controller: Default::default(),
            white_cat: Default::default(),
        }
    }
}

impl Default for AlleyCat {
    fn default() -> Self {
        AlleyCat::new(&Config::default())
    }
}

impl AlleyCat {
    #[inline]
    fn make_room(room: RoomId) -> Box<dyn RoomTrait> {
        match room {
            RoomId::MainOutside => Box::new(MainOutsideRoom),
            RoomId::FishbowlRoom => Box::new(FishbowlRoom::default()),
            RoomId::FishbowlPool => Box::new(FishbowlPool),
            RoomId::SpiderLibraryRoom => Box::new(SpiderLibrary),
            RoomId::SwissCheeseRoom => Box::new(SwissCheese),
            RoomId::BirdCageRoom => Box::new(BirdCage),
            RoomId::SleepingDogsRoom => Box::new(SleepingDogs),
            RoomId::CupidLoveRoom => Box::new(CupidLove),
            RoomId::Invalid => Box::new(MainOutsideRoom),
        }
    }

    #[inline]
    fn set_room(&mut self, room: RoomId) {
        self.room = room;
        self.active_room = Self::make_room(room);
        debug_assert!(room == RoomId::Invalid || self.active_room.room() == room);
    }

    #[inline]
    fn room_finished(&self) -> bool {
        // Exit tests of the per-scene loops (CS:0296, 02E6, 0331, 037C, 03CA, 0416, 048A);
        // DS:041B/041C are checked separately by the caller.
        match self.room {
            RoomId::CupidLoveRoom => self.cupid_event_trigger || self.pool_cupid_gate_flag,
            RoomId::FishbowlRoom => self.fishbowl_active_flag || self.cupid_event_trigger,
            RoomId::FishbowlPool => self.fishbowl_active_flag || self.pool_cupid_gate_flag,
            _ => self.fishbowl_active_flag || self.pool_cupid_gate_flag || self.cupid_event_trigger,
        }
    }

    pub fn main(
        &mut self,
        gc: &mut CGAEmulator,
        kb: &KeyboardHandler,
        pause_flag: Arc<AtomicBool>,
    ) {
        let mut hops = 0;

        gc.set_color(2, 0);

        self.last_random_room_id = RoomId::Invalid;
        self.prev_random_room_id = RoomId::Invalid;
        self.flags.return_to_title = true;

        loop {
            while pause_flag.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(5));
            }
            hops += 1;

            thread::sleep(Duration::from_secs_f32(INTER_TICK_SLEEP_SEC));

            match self.phase {
                Phase::TitleInit => {
                    // 0081..0099
                    self.update_high_score();
                    self.music.stop();
                    self.sound_service.mute_beat(false);
                    self.cur_difficulty_level = 0;
                    self.set_room(RoomId::MainOutside);
                    self.set_palette_and_bg_color(gc);
                    self.sound_service.stop_player();
                    self.main_screen(gc, kb);
                    self.sound_service.stop_player();

                    self.phase = if !self.flags.config_done {
                        Phase::Config
                    } else {
                        Phase::Restart
                    };
                    continue;
                }

                Phase::Config => {
                    // 00a3..00a9
                    self.music.stop();
                    self.sound_service.mute_beat(false);
                    self.sound_service.stop_player();
                    // The modern look goes from the title straight to the
                    // alley, at the difficulty last chosen (house cat if
                    // none was).
                    if !gc.framebuffer_ref().modern_look() {
                        self.startup_config_screen(gc, kb);
                    } else if std::mem::take(&mut self.flags.return_to_config_screen) {
                        // Ctrl+M: back to the start menu.
                        self.phase = Phase::TitleInit;
                        continue;
                    }
                    self.flags.config_done = true;

                    self.phase = Phase::Restart;
                    continue;
                }

                Phase::Restart => {
                    // 00ae..00f0 (+ resets 00d6..00eb)
                    self.cur_difficulty_level = self.selected_difficulty_level;
                    self.max_lives = 3;
                    self.reset_score();

                    self.set_room(RoomId::MainOutside);
                    self.set_palette_and_bg_color(gc);

                    // Resets at 00d6..00eb
                    self.room_build_gate_rows = 0; // 0x0414
                    self.flags.force_cupid_room = false; // 0x0418
                    self.flags.yard_reentry_landing_mode = false; // 0x0419
                    self.flags.return_to_config_screen = false; // 0x041C
                    self.flags.room_exit_immediate = false; // 0x041B
                    self.level_start_tick = ClockTick::now(); // 0x00CE: DS:0412

                    self.sound_service.stop_player();

                    // otherwise proceed to yard prelude
                    self.phase = Phase::YardInit;
                    continue;
                }

                Phase::YardInit => {
                    // 00f3..00f8: if lives == 0 → Title
                    if self.max_lives == 0 {
                        self.phase = Phase::TitleInit; // JZ LAB_1723_0081
                        continue;
                    }

                    // 00fa..00ff: room_exit_immediate → Restart (loop back)
                    if self.flags.room_exit_immediate {
                        self.phase = Phase::Restart; // JNZ LAB_1723_00ae
                        continue;
                    }

                    // 0101..0106: return_to_config_screen → Config
                    if self.flags.return_to_config_screen {
                        self.phase = Phase::Config; // JNZ LAB_1723_00a3
                        continue;
                    }

                    // 0108..0152 (one-time prelude)
                    self.plot_main_room(gc);

                    self.plot_dirt(gc); // CS:5400
                    self.num_lives = -1; // matches original sentinel
                    self.sound_service.stop_player();

                    self.set_room(RoomId::MainOutside);

                    if self.flags.yard_reentry_landing_mode {
                        self.initialize_state(gc);
                        self.landing_phase_mode = 0x02;
                        self.animation_control_flag = 0x01;
                        self.cat.vert_step = 0x20;
                    } else {
                        self.cat.x = 0;
                        self.initialize_cat_state_2(gc);
                    }

                    self.dog.reset(); // CS:1E40

                    self.throw_controller.reset();
                    self.white_cat.reset();
                    self.clotheslines
                        .reset(self.cat.x <= SCREEN.center_x as u32);
                    self.clotheslines.plot(gc, self.cur_difficulty_level);
                    self.plot_high_score(gc);
                    self.plot_score(gc);

                    // CS:0152 — some_sound_related_init (sound service init).
                    self.some_sound_related_init();

                    // Now the alley is drawn: without this the modern look
                    // shows the original's until the first animation step.
                    self.publish_room(gc);

                    self.phase = Phase::YardTick;
                    continue;
                }

                Phase::YardTick => {
                    // 0155..01a6 (one tick per frame)
                    if self.max_lives == 0 {
                        self.phase = Phase::TitleInit; // 015c → 0081
                        continue;
                    }

                    if self.handle_room_request(kb) {
                        continue;
                    }

                    self.scene_music(gc);
                    self.cat_sounds(gc);

                    if self.handle_keys(gc, kb) {
                        info!("Exit requested, quitting main loop");
                        return;
                    }

                    if self.flags.return_to_config_screen {
                        // 0169
                        self.phase = Phase::Config;
                        continue;
                    }
                    if self.flags.room_exit_immediate {
                        // 0173
                        self.phase = Phase::Restart;
                        continue;
                    }

                    // CS:0176
                    self.sync_and_poll_inputs(kb); // FUN_1723_1200
                    self.execute_animation_step(gc);
                    self.dog_intro_update_tick(gc); // CS:017C

                    // 0186..018F: when dog.flag_dir == 0, throttle heavy services (yard_tick_divider & 3)
                    if self.dog.flag_dir == HorizDirection::Still {
                        self.yard_tick_divider = self.yard_tick_divider.wrapping_add(1);
                        if (self.yard_tick_divider & 3) != 0 {
                            continue;
                        }
                    }

                    // 0191..01a3 “heavy services” path
                    self.sound_service.tick(
                        self.room,
                        self.dog.flag_dir,
                        &mut self.dog.sound_params,
                        self.throw_controller.item(),
                        self.dog.on_screen,
                        self.animation_state_flag,
                    ); // 0191

                    self.prev_animation_tick = self.clotheslines.animate(
                        gc,
                        &mut self.cat,
                        &mut self.sound_service,
                        self.prev_animation_tick,
                        self.cur_difficulty_level,
                        self.collision,
                        self.throw_controller.item(),
                        &mut self.animation_control_flag,
                    ); // 0194

                    // CS:0197
                    self.throw_controller.controller_tick(
                        gc,
                        &self.cat,
                        &mut self.clotheslines,
                        self.collision,
                        &mut self.cupid_event_trigger,
                        self.landing_phase_mode,
                        self.flags.force_cupid_room,
                        self.last_landing_tick,
                        self.cur_difficulty_level,
                    );

                    self.update_thrown_item_tick(gc); // 019a
                    self.white_cat
                        .tick(gc, &self.cat, self.cur_difficulty_level); // 019d
                    for effect in gc.framebuffer_ref().take_heard() {
                        if self.effects_heard(gc) {
                            self.effects.play(effect);
                        }
                    }
                    self.clotheslines_tick(gc); // 01a0

                    self.plot_num_lives(gc); // 01a3

                    // 01a6..: cupid_event_trigger gate
                    if !self.cupid_event_trigger {
                        continue;
                    }

                    // 01ad..01b4: lives gate during transition
                    if self.max_lives == 0 {
                        // JMP LAB_0081
                        self.phase = Phase::TitleInit;
                        continue;
                    }

                    // 01b7..01cb: snapshot before leaving yard
                    self.room_entry_tick = ClockTick::now(); // DS:0410

                    self.main_screen_initial_x = self.cat.x;
                    self.main_screen_initial_y = self.cat.y;
                    self.flags.yard_reentry_landing_mode = true;

                    // 01d0..01e2: force_cupid_room fast path
                    if self.flags.force_cupid_room {
                        self.flags.force_cupid_room = false; // 01d7
                        self.set_room(RoomId::CupidLoveRoom); // 01dc: room := 0x7
                    } else {
                        // 01e5..0235: random pick with anti-repeat guards (021c..0228)
                        let next = self.choose_next_random_room(); // implements 01e5..0228
                        self.prev_random_room_id = self.last_random_room_id;
                        self.last_random_room_id = next;
                        self.set_room(next);
                    }

                    // 0238: clear cache before dispatch
                    self.cached_room = RoomId::MainOutside; // “0”

                    // 024b: indirect jump table → we enter the room next
                    self.phase = Phase::RoomInit;
                    continue;
                }

                Phase::RoomInit => {
                    self.scene_music(gc);
                    self.room_init(gc);
                    self.phase = Phase::RoomTick;
                    continue;
                }

                Phase::RoomTick => {
                    if self.handle_room_request(kb) {
                        continue;
                    }

                    // One room tick; exits are gates OR-ed like 0296..02a5 etc.
                    if self.room_tick(gc, kb) {
                        info!("Exit requested, quitting main loop");
                        return;
                    }

                    // CS:040F..0414 → 0459: the cat dove into the fishbowl.
                    if self.room == RoomId::FishbowlRoom && self.fishbowl_dive_flag {
                        self.set_room(RoomId::FishbowlPool);
                        self.phase = Phase::RoomInit;
                        continue;
                    }

                    if self.flags.room_exit_immediate {
                        self.phase = Phase::Restart; // 042e
                        continue;
                    }

                    if self.flags.return_to_config_screen {
                        self.phase = Phase::Config; // 0438
                        continue;
                    }

                    if self.room_finished() {
                        // finished = any room exit gate
                        self.phase = Phase::AfterRoomCleanup;
                        continue;
                    }

                    continue; // next room tick
                }

                Phase::AfterRoomCleanup => {
                    // 043b..0456 back-to-yard tail
                    if self.fishbowl_active_flag {
                        self.flags.yard_reentry_landing_mode = false; // 0442
                    }

                    self.cached_room = self.room; // 0447..044a
                    self.set_room(RoomId::MainOutside); // 044d
                    self.scene_entry_transition(gc); // 0453

                    self.phase = Phase::YardInit; // 0456 → 00f3
                    continue;
                }
            }
        }
    }

    // CS:01e5 - part of main loop, but I prefer to single this out for readability
    fn choose_next_random_room(&mut self) -> RoomId {
        let level = self.cur_difficulty_level & 3;

        loop {
            let rnd = random_masked(0xFF);

            let new_room = if (rnd & 0xA0) != 0 && level != GAMEPLAY.regular_room_max_level {
                GAME_ROOMS_REGULAR[level][(rnd as usize) & 3]
            } else {
                let val: usize = loop {
                    let val = random_masked(0x07) as usize;
                    if val < 5 {
                        break val;
                    }
                };
                GAME_ROOMS_DIFFICULT[val]
            };

            if new_room != self.last_random_room_id || new_room != self.prev_random_room_id {
                info!("Entering room: {new_room:?}");
                break new_room;
            }
        }
    }

    // CS:12C1
    fn keyboard_input(&mut self, kb: &KeyboardHandler) {
        let hits: Vec<bool> = kb.check_keys(); // indexed by KeyIdx::as_index()

        let p = |k: KeyIdx| hits[k.as_index()];

        // include diagonals (matches 12C1..132D ordering; up/left override down/right)
        let up = p(KeyIdx::Up) || p(KeyIdx::UpRight) || p(KeyIdx::UpLeft);
        let down = p(KeyIdx::Down) || p(KeyIdx::DownRight) || p(KeyIdx::DownLeft);
        let right = p(KeyIdx::Right) || p(KeyIdx::UpRight) || p(KeyIdx::DownRight);
        let left = p(KeyIdx::Left) || p(KeyIdx::DownLeft) || p(KeyIdx::UpLeft);

        trace!("keyboard_input: up: {up} down: {down} right: {right} left: {left}");

        self.desired_vert_dir = if down {
            VertDirection::Downward
        } else {
            VertDirection::Still
        };
        if up {
            self.desired_vert_dir = VertDirection::Upward;
        }

        self.desired_horiz_dir = if right {
            HorizDirection::Rightward
        } else {
            HorizDirection::Still
        };
        if left {
            self.desired_horiz_dir = HorizDirection::Leftward;
        }

        self.action_pressed = p(KeyIdx::Alt); // CS:132D: DS:069A
    }

    // CS:1200
    fn sync_and_poll_inputs(&mut self, kb: &KeyboardHandler) -> ClockTick {
        let now = ClockTick::now();

        if now.since(self.last_input_tick) < INPUT_POLL_INTERVAL.into() {
            return now;
        }

        self.last_input_tick = now;

        if !self.allow_joystick_start {
            self.keyboard_input(kb);
            return now;
        }
        // TODO: Poll joystick inputs here

        now
    }

    // CS:237b
    fn clotheslines_tick(&mut self, gc: &mut CGAEmulator) {
        self.clotheslines.tick(
            gc,
            self.collision,
            &mut self.cat,
            self.cur_difficulty_level,
            self.throw_controller.item(),
            &mut self.sound_service,
        );

        self.apply_clothesline_score(gc);
    }

    fn plot_dirt(&mut self, gc: &mut CGAEmulator) {
        let level = self.cur_difficulty_level & 7;
        let base = level << 3;

        for dest in dirt_dest_offsets(level) {
            let idx: usize = base + (usize::from(random_masked(0xE)) >> 1);

            debug!("Plotting random dirt idx {}  base: {}", idx, base);
            let idx = usize::from(DIRT_OFFSETS.get(idx));

            let dirt = &SE_DIRT[idx / 2];
            bitblt_blocks(gc, dest, dirt);
            // The modern look strews its own litter there.
            let desc = dirt.desc();
            gc.framebuffer_ref()
                .dirt_drawn(dest, desc.width(), desc.height());
        }
    }

    /// Debug: F1..F7 jump straight to scene 1..7, F8 back to the alley, F11
    /// to the bonus screen of a won room (and then the alley).
    /// Returns true when the phase changed.
    fn handle_room_request(&mut self, kb: &KeyboardHandler) -> bool {
        let Some(scene) = kb.take_room_request() else {
            return false;
        };
        let target = RoomId::from(usize::from(scene));
        let in_yard = self.room == RoomId::MainOutside;

        if scene == BONUS_REQUEST {
            info!("Jumping to the bonus screen");
            if in_yard {
                self.main_screen_initial_x = self.cat.x;
                self.main_screen_initial_y = self.cat.y;
                self.flags.yard_reentry_landing_mode = true;
            }
            self.debug_bonus = true;
            self.phase = Phase::AfterRoomCleanup;
            return true;
        }

        match target {
            RoomId::Invalid => false,
            RoomId::MainOutside if in_yard => false,
            RoomId::MainOutside => {
                info!("Jumping back to the alley");
                self.phase = Phase::AfterRoomCleanup;
                true
            }
            _ => {
                if in_yard {
                    // As when entering through a window (CS:01B7..01CB).
                    self.room_entry_tick = ClockTick::now();
                    self.main_screen_initial_x = self.cat.x;
                    self.main_screen_initial_y = self.cat.y;
                    self.flags.yard_reentry_landing_mode = true;
                }
                info!("Jumping to {target:?}");
                self.set_room(target);
                self.cached_room = RoomId::MainOutside;
                self.phase = Phase::RoomInit;
                true
            }
        }
    }

    /// Room entry (CS:03E2.. for scene 1): wipe, draw, place the cat, reset
    /// the broom and the dog.
    fn room_init(&mut self, gc: &mut CGAEmulator) {
        gc.framebuffer_ref().room_left();
        if self.room == RoomId::FishbowlPool {
            // CS:0459..0475
            self.scene_entry_transition(gc); // CS:1BF0
            self.pool.draw_surface(gc); // CS:2790
            self.pool.init(self.cur_difficulty_level); // CS:35C9
            self.initialize_state(gc);
            self.dog.on_screen = false; // DS:1CBF
            self.dog.flag_dir = Direction::Still; // DS:1CB8
            self.some_sound_related_init();
            return;
        }

        if self.room == RoomId::CupidLoveRoom {
            self.cupid_room_init(gc);
            return;
        }

        self.scene_entry_transition(gc); // CS:1BF0
        self.active_room.init(gc);
        self.active_room.draw(gc); // CS:2790
        if self.room == RoomId::BirdCageRoom {
            // Noted before the cage is put on the table: the modern look
            // draws its own.
            gc.framebuffer_ref().room_drawn(self.room.into());
        }
        if self.room == RoomId::FishbowlRoom {
            // The modern look draws the room and its bowl itself.
            gc.framebuffer_ref().room_drawn(self.room.into());
        }
        if self.room == RoomId::SpiderLibraryRoom {
            // The modern look draws the room, its pots and spider itself.
            gc.framebuffer_ref().room_drawn(self.room.into());
        }
        if self.room == RoomId::SwissCheeseRoom {
            self.cheese.draw(gc, self.cur_difficulty_level, random); // CS:3F9E
            gc.framebuffer_ref().room_drawn(self.room.into());
        }
        if self.room == RoomId::SleepingDogsRoom {
            // Noted before the dogs and bowls are laid: the modern look
            // draws its own.
            gc.framebuffer_ref().room_drawn(self.room.into());
            self.kennel.draw(gc, self.cur_difficulty_level, random); // CS:4B47
            self.dogs_event_active_flag = false;
        }
        self.initialize_state(gc);
        self.broom.reset(); // CS:3405
        self.dog.reset(); // CS:1E40
        if self.room == RoomId::SpiderLibraryRoom {
            self.library.init(); // CS:3B30, CS:3C90
            self.library.publish_pots(gc);
        }
        if self.room == RoomId::BirdCageRoom {
            self.aviary.init(gc); // CS:457A
        }
        if self.room == RoomId::SwissCheeseRoom {
            self.swiss_event_timer = 0;
            self.cheese.init_mice(self.cat.x, self.cat.y, random); // CS:4090
        }
        self.some_sound_related_init();
    }

    /// One iteration of a room loop (CS:03FA for scene 1). Returns true on quit.
    fn room_tick(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler) -> bool {
        if self.handle_keys(gc, kb) {
            return true;
        }
        self.scene_music(gc);
        self.cat_sounds(gc);
        self.sync_and_poll_inputs(kb);
        self.sound_service.tick(
            self.room,
            self.dog.flag_dir,
            &mut self.dog.sound_params,
            self.throw_controller.item(),
            self.dog.on_screen,
            self.animation_state_flag,
        );
        if self.room == RoomId::BirdCageRoom {
            self.aviary_cage_tick(gc); // CS:45AB
            self.aviary_bird_tick(gc); // CS:4340
        }
        if self.room == RoomId::SleepingDogsRoom {
            self.kennel_eat_tick(gc); // CS:4943
            self.kennel_dogs_tick(gc); // CS:47D6
        }
        self.execute_animation_step(gc);

        if self.room == RoomId::FishbowlPool {
            let now: u16 = ClockTick::now().into();
            self.pool.tick(gc, now); // CS:3675
            self.pool.tick_waves(gc, now, self.cat.x, self.cat.y); // CS:37E5
            self.tell_pool(gc, false);
        }

        if self.room == RoomId::CupidLoveRoom {
            self.cupid_room_tick(gc); // CS:028A..0293
        }

        if self.room == RoomId::BirdCageRoom {
            self.broom_tick(gc); // CS:3150
            self.dog_intro_update_tick(gc);
        }

        if self.room == RoomId::SleepingDogsRoom {
            // CS:02D7: the dog only shows up to carry the cat away.
            if self.dog.carrying() {
                self.dog_intro_update_tick(gc);
            } else {
                self.broom_tick(gc); // CS:3150
            }
        }

        if self.room == RoomId::SwissCheeseRoom {
            // CS:0370..0379
            self.swiss_dive_tick(gc); // CS:3E90
            self.swiss_mice_tick(gc); // CS:40C2
            self.broom_tick(gc); // CS:3150
            self.dog_intro_update_tick(gc);
        }

        if self.room == RoomId::SpiderLibraryRoom {
            // CS:03BE..03C7
            if self
                .library
                .tick_spider(gc, &self.cat, &self.broom, self.cur_difficulty_level)
            {
                self.spider_bite(gc); // CS:3D90
            }
            if let Some(item) = self.library.grabbed_item(&self.cat) {
                self.grab_library_item(gc, item);
            }
            self.broom_tick(gc); // CS:3150
            self.dog_intro_update_tick(gc);
        }

        if self.room == RoomId::FishbowlRoom {
            self.broom_tick(gc); // CS:3150
            self.dog_intro_update_tick(gc);
            if self.active_room.tick(gc, &self.cat) {
                self.fishbowl_dive_flag = true; // CS:389E
            }
        }
        false
    }

    /// CS:3D90 — the spider bites: a flash and a crackle, and the cat is
    /// thrown out of the room.
    fn spider_bite(&mut self, gc: &mut CGAEmulator) {
        if self.pool_cupid_gate_flag {
            return; // the room is already won
        }
        let x = self.cat.x.saturating_sub(0x0C).min(0x10E);
        let y = self.cat.y.saturating_sub(4);
        blit_masked_blend(
            gc,
            compute_offset(x, y),
            global_back_buffer(BITE_DESC),
            MemoryReference::from_addr(BITE_SPRITE, BITE_DESC),
        );
        gc.set_needs_redraw();

        // CS:3DCD..3DE6: crackle for 9 ticks.
        self.sound_service
            .play_crackle(9.0 / f64::from(TICK_PER_SECOND));
        let start = ClockTick::now();
        while u32::from(ClockTick::now().since(start)) < 9 {
            thread::sleep(Duration::from_millis(5));
        }
        self.sound_service.stop_player();
        self.fishbowl_active_flag = true; // DS:0552
    }

    /// CS:3B7E — the cat grabs one of the flower pots in the library.
    fn grab_library_item(&mut self, gc: &mut CGAEmulator, item: usize) {
        if self.effects_heard(gc) {
            // not the same grab each time
            let n = (u32::from(ClockTick::now()) % 3) as u8;
            self.effects
                .play_at(crate::sound::effects::Effect::PotGrab(n), self.cat_pan());
        } else {
            self.sound_service
                .play_two_notes(Divisor(0x0C00), Divisor(0x08FD));
        }
        self.cat.restore_background(gc); // CS:11E3
        self.library.restore(gc); // CS:3E38
        if self.library.remove_item(gc, item) && !self.fishbowl_active_flag {
            self.pool_cupid_gate_flag = true; // DS:0553: room won
        }
        self.cat.save_background(gc); // CS:1124
        self.no_bg_avail = false;
        self.library.draw(gc); // CS:3E14
    }

    /// CS:3150 — move the broom one step and redraw it.
    fn broom_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if !self.broom.ready(now, self.room.into()) || self.broom_blocked() {
            return;
        }

        self.broom
            .steer(gc, self.cat.x, self.cat.y, now, self.room_entry_tick.into());
        self.broom.step();

        if self.broom_blocked() {
            self.broom.revert(); // CS:330D
            return;
        }
        self.broom.redraw(gc);
    }

    /// CS:33BA + CS:21E0 — is the broom touching the cat (which gets swatted)
    /// or the dog?
    fn broom_blocked(&mut self) -> bool {
        // CS:33BA
        if self.dog.flag_dir == Direction::Still {
            // CS:33C1: in scene 6, an eating cat stops the broom instead.
            if self.room == RoomId::SleepingDogsRoom && self.dogs_event_active_flag {
                return self.broom_near_eating_cat(); // CS:47B0
            }
            if self.broom.collision(&self.cat) {
                if !(self.room == RoomId::SwissCheeseRoom && self.swiss_event_timer != 0) {
                    self.swat_cat_toward_anchor();
                }
                return true;
            }
        }

        // CS:21E0
        if self.dog.on_screen || self.dog.enter_countdown > 0 || self.dog.exit_countdown > 0 {
            let dog = Point {
                x: self.dog.x,
                y: self.dog.y,
            };
            let bounds = Bounds {
                right: 0x10,
                left: 0x20,
                up: 0x1E,
                down: 0x0F,
            };
            return self.broom.collision_with_bounds(&dog, bounds);
        }
        false
    }

    /// CS:0876 — the broom swats the cat, sending it flying toward the room's
    /// anchor point (DS:2650/2652).
    fn swat_cat_toward_anchor(&mut self) {
        self.sound_service.sfx_mut().beeper_mut().frequency_divisor = Divisor(0x0400); // DS:592A
        if self.animation_state_flag {
            return;
        }

        let (anchor_x, anchor_y) = self.active_room.swat_anchor();
        self.cat.leapt_down = false;
        self.animation_control_flag = 8; // DS:0576

        self.cat.vert_dir = if (self.cat.y as u8) < anchor_y as u8 {
            VertDirection::Downward
        } else {
            VertDirection::Upward
        };

        let cat_x = self.cat.x as u16;
        let diff = cat_x.wrapping_sub(anchor_x as u16);
        let (dist, dir) = if cat_x > anchor_x as u16 {
            (diff, HorizDirection::Leftward)
        } else {
            (!diff, HorizDirection::Rightward)
        };
        self.cat.horiz_dir = dir;

        // The closer the cat, the stronger the swat.
        let dist = dist.min(0xFF) as u8;
        let mut strength = (!dist).max(0x30);
        strength -= strength >> 2;
        self.cat.vert_step = strength; // DS:0578
        self.cat.set_speed(u32::from(strength >> 5)); // DS:0572

        self.cat.dangling = DanglingState::Normal;
        self.swiss_event_index = 0; // DS:39E0
        self.cat.vert_accum = 1; // DS:0577
        self.cat.set_control_state(0x10); // DS:055B
        self.animation_state_flag = true; // DS:0584
    }

    pub fn plot_tile(
        &self,
        gc: &mut CGAEmulator,
        offset: usize,
        tile: &[u8],
        height: usize,
        line_stride: usize,
    ) {
        let mut framebuffer = gc.get_framebuffer_mut();

        for i in 0..height {
            let line_offset = offset + i * line_stride;
            let row_start = i * line_stride;
            if row_start + line_stride <= tile.len() {
                framebuffer[line_offset..line_offset + line_stride]
                    .copy_from_slice(&tile[row_start..row_start + line_stride]);
            }
        }

        gc.set_needs_redraw();
    }

    pub fn disable_sound(&mut self) {
        // DS:0000 enable_sound
        self.sound_service.set_player_enabled(false);
    }

    pub fn enable_sound(&mut self) {
        // DS:0000 enable_sound
        self.sound_service.set_player_enabled(true);
    }

    fn print_config_string(&self, gc: &mut CGAEmulator, idx: usize) {
        let col = ds()[CONFIG_SCREEN_POS + idx * 2].into();
        let row = ds()[CONFIG_SCREEN_POS + idx * 2 + 1].into();

        let str_off = ds().peek_16(CONFIG_SCREEN_STRS + idx * 2) as usize;
        let line = CStr::from_bytes_until_nul(&ds()[str_off..])
            .unwrap()
            .to_str()
            .unwrap();

        trace!("Printing string: {str_off}: '{line}' at col:{col}, row:{row}");
        gc.set_cursor(row, col);
        gc.print_string(line);
    }

    fn startup_config_screen(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler) {
        trace!("startup_config_screen");

        gc.clear_screen();

        self.print_config_string(gc, 0);
        gc.set_needs_redraw();

        let use_joystick = loop {
            kb.wait_for_any_keypress();

            if kb.key_pressed(KeyIdx::YConfirm) {
                break true;
            } else if kb.key_pressed(KeyIdx::NCancel) {
                break false;
            }
        };

        debug!("User selected joystick = {}", use_joystick);
        for idx in 1..6 {
            self.print_config_string(gc, idx);
        }

        self.selected_difficulty_level = loop {
            kb.wait_for_any_keypress();

            if kb.key_pressed(KeyIdx::Kid) {
                break 0;
            } else if kb.key_pressed(KeyIdx::House) {
                break 1;
            } else if kb.key_pressed(KeyIdx::Tough) {
                break 2;
            } else if kb.key_pressed(KeyIdx::Alley) {
                break 3;
            }
        };

        debug!(
            "User selected difficulty = {}",
            self.selected_difficulty_level + 1
        );

        for idx in 6..11 {
            self.print_config_string(gc, idx);
        }

        let (off1, off2) = if use_joystick {
            (0x20 / 2, 0x18 / 2)
        } else {
            (0x1C / 2, 0x16 / 2)
        };

        self.print_config_string(gc, off1);
        self.print_config_string(gc, off1 + 1);
        self.print_config_string(gc, off2);

        if use_joystick {
            self.print_config_string(gc, off2 + 1);
        }

        info!("Configuration complete, waiting for final keypress to continue");
        kb.wait_for_any_keypress();
    }

    pub fn setup(&mut self, gc: &mut CGAEmulator) {
        fill_linear_w(gc, SCREEN.mid_plane_0, SCREEN.visible_plane_words, 0xAAAA);
        fill_linear_w(gc, SCREEN.mid_plane_1, SCREEN.visible_plane_words, 0xAAAA);

        self.plot_fence(gc);
    }

    pub fn plot_fence(&mut self, gc: &mut CGAEmulator) {
        let mut destination = OFFSET_103E;
        let mut randval: u16;

        loop {
            destination = destination.wrapping_add(2);
            if destination >= OFFSET_1090 {
                break;
            }

            let mut cursprite;

            loop {
                randval = random();
                cursprite = (randval & 0x30);

                if cursprite != self.last_sprite {
                    self.last_sprite = cursprite;
                    break;
                }
            }

            bitblt_blocks(
                gc,
                destination,
                &MemoryReference::from_addr(SOME_SPRITE_BASE + cursprite, BlockDesc::new(8, 1)),
            );
        }

        // A new fence: the modern look deals its planks anew.
        gc.framebuffer_ref().new_fence();

        // Draw the fence
        let fence_words = SCREEN.words_per_line * 32;
        fill_linear_w(gc, SCREEN.mid_plane_0, fence_words, 0x5655);
        fill_linear_w(gc, SCREEN.mid_plane_1, fence_words, 0x5655); // This looks 192 bytes off...

        // Draw middle stains
        for tile_addr in (TILE_MID_STAIN_BASE..TILE_MID_STAIN_END).step_by(10) {
            for _ in 0..9 {
                let rand_val: usize = random_masked(0x776).into();
                let sprite = MemoryReference::from_addr(tile_addr, BlockDesc::new(5, 1));

                bitblt_blocks(gc, OFFSET_12C0 + rand_val, &sprite);
            }
        }

        // Draw lower stains
        for _ in 0..5 {
            let rand_val: usize = random().into();
            let sprite = MemoryReference::from_addr(TILE_BOTTOM_STAIN_BASE, BlockDesc::new(5, 1));

            bitblt_blocks(gc, OFFSET_3A98 + (rand_val & 0x3e), &sprite);
        }
        gc.framebuffer_ref().fence_drawn();

        gc.set_needs_redraw();
    }

    #[inline]
    fn room_exit_requested(&self) -> bool {
        self.room_exit_immediate
            || self.return_to_title
            || self.fishbowl_active_flag
            || self.pool_cupid_gate_flag
            || self.cupid_event_trigger
    }

    /// CS:2C84 — plot the level's bins. DS:2AB2 holds, per level, the byte
    /// offset of its 0-terminated list of bin positions in DS:2A86.
    pub fn plot_bins(&mut self, gc: &mut CGAEmulator, cur_difficulty_level: usize) {
        let start = usize::from(ds()[BIN_POSITION_OFFSETS + cur_difficulty_level]) / 2;
        let positions = WordTable(BIN_DISPLACEMENT_OFFSET as u16);
        let mut drawn = Vec::new();
        for offset in (start..).map(|i| positions.get(i)).take_while(|&w| w != 0) {
            self.plot_bin(gc, offset.into());
            let offset = usize::from(offset);
            // The cap, two or three middles and the bottom.
            let height = 12 + 8 * bin_middles(offset) + 11;
            drawn.push((offset % 80 * 4, offset / 80 * 2, height));
        }
        gc.framebuffer_ref().bins_drawn(drawn);
    }

    pub fn plot_bin(&mut self, gc: &mut CGAEmulator, offset: usize) {
        let counter = bin_middles(offset);

        bitblt_blocks(gc, offset, &SE_TILE_BIN_CAPS_12_5);

        let mut offset = offset + 0x1e0;
        for _ in 0..counter {
            bitblt_blocks(gc, offset, &SE_TILE_BIN_MID_8_4);
            offset += 0x140;
        }
        bitblt_blocks(gc, offset, &SE_TILE_BIN_BOTTOM_11_4);
    }

    fn plot_window_line(&self, gc: &mut CGAEmulator, offset: usize) {
        for i in 0..4 {
            bitblt_blocks(gc, offset + i * 20, &CLOSED_WINDOW);
        }
    }

    pub fn plot_all_windows(&self, gc: &mut CGAEmulator) {
        self.plot_window_line(gc, WINDOW_LINE_1);
        self.plot_window_line(gc, WINDOW_LINE_2);
        self.plot_window_line(gc, WINDOW_LINE_3);
    }

    pub fn plot_graffitti_letters(&self, gc: &mut CGAEmulator) {
        let idx = (self.graffitti_idx & 0x3);

        bitblt_blocks(gc, GRAFFITTI_LETTER_POS, &SE_GRAFFITTI_LETTERS[idx]);
        // The graffiti go with the fence, for the modern look (it draws its
        // own); the score drawn later stays.
        gc.framebuffer_ref().fence_drawn();
    }

    fn plot_graffitti(&self, gc: &mut CGAEmulator, dest_offset: usize) {
        bitblt_indirect(gc, dest_offset, FENCE_GRAFFITTI);
    }

    fn plot_table(&self, gc: &mut CGAEmulator, dest_offset: usize) {
        bitblt_indirect(gc, dest_offset, SPRITE_TABLE_TOP);
        bitblt_indirect(gc, dest_offset, SPRITE_TABLE_BOTTOM);
    }

    fn init_bg_fence_bins(&mut self, gc: &mut CGAEmulator) {
        debug!("Initializing main screen...");

        fill_linear_w(gc, 0, 0xFA0, 0xAAAA);
        fill_linear_w(gc, SCREEN.plane_offset, SCREEN.visible_plane_words, 0xAAAA);

        self.plot_fence(gc);
        self.plot_graffitti(gc, 0);
        self.plot_graffitti_letters(gc);

        self.plot_bins(gc, 1);
    }

    fn plot_copyright_owners(&mut self, gc: &mut CGAEmulator) {
        self.copyright_owners_cycle += 2;

        let idx: usize = (self.copyright_owners_cycle & 0x02) as usize >> 1;

        let elem = &copyright_owners()[idx];
        blit_screen_element(gc, elem);
    }

    // CS:0700
    fn reset_timers(&mut self) {
        self.frame_update_timer = 0u16.into();
        self.delay_timer_cat_anim_frame = 0;
    }

    // CS:070d
    fn initialize_cat_state_2(&mut self, gc: &mut CGAEmulator) {
        let (x, direction): (u32, HorizDirection) = if self.cat.x > GAMEPLAY.cat_side_threshold_x {
            (0x0128, HorizDirection::Leftward)
        } else {
            (0x0000, HorizDirection::Rightward)
        };

        self.cat.horiz_dir = direction;
        self.intro_anim_frames_remaining = 3;
        self.intro_anim_delay_frames = 0xc;

        self.cat.x = x;
        self.cat.y = GAMEPLAY.intro_cat_y;
        self.cat.set_y_phase(GAMEPLAY.intro_cat_y_phase);
        self.cat.cur_offset = compute_offset(x, self.cat.y);
        self.cat.back_buffer_desc = BlockDesc::new(11, 3);

        save_background_slot(
            gc,
            &self.cat.back_buffer,
            self.cat.back_buffer_desc,
            self.cat.cur_offset,
        );

        self.cat.vert_dir = VertDirection::Still;
        self.cat.set_speed(2);

        self.animation_control_flag = 1;
        self.cat.set_control_state(0);

        self.landing_phase_mode = 0;

        self.cat.dangling = DanglingState::Normal;
        self.collision = false;

        self.no_bg_avail = false;
        self.cat.horiz_dir = HorizDirection::Still;

        self.desired_horiz_dir = HorizDirection::Still;
        self.desired_vert_dir = VertDirection::Still;
        self.animation_state_flag = false;
        self.fishbowl_active_flag = false;
        self.dog_threw_cat_out = false;
        self.fishbowl_dive_flag = false;
        self.pool_cupid_gate_flag = false;
        self.sound_service.set_enabled(false); // u8, DS:127c

        self.reset_timers();
    }

    fn plot_title_screen(&mut self, gc: &mut CGAEmulator) {
        blit_screen_element(gc, &SE_TITLE_IBM_PRESENTS);
        blit_screen_element(gc, &SE_STRING_1984);

        blit_screen_element(gc, &SE_TM_LABEL);
        blit_screen_element(gc, &SE_BY_LABEL);
        blit_screen_element(gc, &SE_AUTHOR_BILL_WILLIAMS);
        blit_screen_element(gc, &SE_COPYRIGHT_STRING);
    }

    fn main_screen(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler) {
        debug!("Initializing main screen...");

        gc.clear_screen();

        self.set_room(RoomId::MainOutside);
        //self.reset_outside_throw_controller();
        //self.initialize_area_2();
        self.init_bg_fence_bins(gc);

        // Copyright owners cycle
        // CS:5d13
        self.copyright_owners_cycle = 0;
        self.plot_copyright_owners(gc);

        // Cat initial pose
        self.cat.x = 0;
        self.initialize_cat_state_2(gc);
        self.cat.y = 0x60;
        self.cat.set_y_phase(146);

        // Score panel
        self.plot_high_score(gc);
        self.plot_score(gc);
        self.max_lives = 9;
        self.num_lives = 0xFF; // matches original sentinel
        self.plot_num_lives(gc);

        self.plot_title_screen(gc);

        // Dog intro + desired cat dirs
        self.dog.reset(); // CS:1E40
        self.desired_horiz_dir = Direction::Still;
        self.desired_vert_dir = VertDirection::Still;

        // Input / exit arm
        self.flags.exit_flag = false;

        self.flags.exit_flag = false;

        kb.save_keypress_counter();

        // DS:0000 enable_sound is on by default in the original; ensure it here so title audio plays.
        self.sound_service.set_player_enabled(true);
        self.sound_service.set_music_sheet(main_melody());

        gc.framebuffer_ref().set_title(true);
        self.main_screen_loop(gc, kb);
        gc.framebuffer_ref().set_title(false);
    }

    fn main_screen_tick(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler) {
        // 5DD4..5DE0 — hard steer at left edge (x <= 0x20) → Right
        if self.cat.x <= MIN_CAT_X {
            self.desired_horiz_dir = HorizDirection::Rightward;
        }
        // CS:5DE2..5DEF — hard steer at right edge (x >= 0x120) → Left
        else if self.cat.x >= MAX_CAT_X {
            self.desired_horiz_dir = HorizDirection::Leftward;
        } else {
            let now = ClockTick::now(); // INT 1Ah → DX
            if now.since(self.timer_3) >= TIMER_3_CAT_UPDATE.into() {
                self.timer_3 = now;

                // Start from Still; may change below
                self.desired_horiz_dir = HorizDirection::Still;

                // 5E04..5E18 — random pick if DL <= 0xA0; LSB picks side
                let rnd = random_masked(0x00FF); // DL

                if rnd <= CAT_RANDOM_THRESHOLD {
                    self.desired_horiz_dir = if (rnd & 1) != 0 {
                        HorizDirection::Rightward // 0x01
                    } else {
                        HorizDirection::Leftward // 0xFF
                    };
                }
            }
        }

        self.cat.set_speed(4);
        self.collision = false;

        self.execute_animation_step(gc);
    }

    // This is called from the window loop
    // CS:5D54
    /// The title screen's loop, with its music: the original's melody, or
    /// in the modern look its theme (switching with the look).
    fn main_screen_loop(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler) {
        self.title_screen_loop(gc, kb);
        // (however the loop was left, the menu goes with it)
        self.menu = None;
        gc.framebuffer_ref().set_menu(None);
        self.music.stop();
    }

    /// In the modern look the theme plays instead of the original's melody
    /// (which starts again from its beginning when the look goes back).
    /// True when the melody should go on.
    fn title_music(&mut self, gc: &CGAEmulator) -> bool {
        let modern = gc.framebuffer_ref().modern_look();
        let theme = crate::sound::theme::Piece::Title;
        if modern && !self.music.is_playing(theme) {
            self.sound_service.stop_player();
            self.music.start(theme);
        } else if !modern && self.music.is_playing(theme) {
            self.music.stop();
            self.sound_service.restart_music();
        }
        !self.music.is_playing(theme)
    }

    /// In the modern look the alley and the bird cage room have their own
    /// music. In the alley it stands in for the original's beeper beat (which
    /// goes on silently, so that the game does not change); elsewhere, and in
    /// the original look, the sound is the beeper's. While the dog is about,
    /// wherever it is, its music plays instead.
    /// The modern look's own effects are heard.
    fn effects_heard(&self, gc: &CGAEmulator) -> bool {
        gc.framebuffer_ref().modern_look() && self.sound_service.sound_on()
    }

    /// The cat's jumps, falls and landings, for the ear.
    fn cat_sounds(&mut self, gc: &CGAEmulator) {
        use crate::sound::effects::{Effect, heard};
        let (room, before) = self.cat_was;
        let now = self.cat.vert_dir;
        self.cat_was = (self.room, now);
        // none for swimming, nor for what a change of rooms did
        if room != self.room || room == RoomId::FishbowlPool || before == now {
            return;
        }
        if now.is_still() {
            self.effects.landed();
        }
        // the floor, where a fall stops of itself (CS:0CF0)
        let floor = GAMEPLAY.cat_jump_primary_peak_phase - Y_PHASE_BIAS;
        let effect = heard(before, now, self.cat.leapt_down, self.cat.y >= floor);
        if let Some(effect) = effect.filter(|&e| e != Effect::Catch && self.effects_heard(gc)) {
            let pan = self.cat_pan();
            self.effects.play_at(effect, pan);
        }
    }

    /// The two notes of a catch, or the modern look's sound for it.
    fn catch_sound(&mut self, gc: &CGAEmulator, first: Divisor, second: Divisor) {
        if self.effects_heard(gc) {
            self.effects
                .play_at(crate::sound::effects::Effect::Catch, self.cat_pan());
        } else {
            self.sound_service.play_two_notes(first, second);
        }
    }

    fn scene_music(&mut self, gc: &CGAEmulator) {
        use crate::sound::theme::Piece;
        // The stinger plays out first.
        if self.music.stinging() {
            return;
        }
        let wanted = match self.room {
            _ if self.dog.carrying() => Some(Piece::Brawl),
            _ if self.dog.present() || self.dog.heralded.is_some() => Some(Piece::Dog),
            RoomId::MainOutside => Some(Piece::Alley),
            RoomId::BirdCageRoom => Some(Piece::Aviary),
            RoomId::FishbowlPool => Some(Piece::Pool),
            RoomId::SleepingDogsRoom => Some(Piece::Dogs),
            _ => None,
        }
        .filter(|_| gc.framebuffer_ref().modern_look() && self.sound_service.sound_on());
        match wanted {
            Some(piece) => self.music.start(piece),
            None => {
                if [
                    Piece::Alley,
                    Piece::Aviary,
                    Piece::Dog,
                    Piece::Pool,
                    Piece::Brawl,
                    Piece::Dogs,
                ]
                .into_iter()
                .any(|p| self.music.is_playing(p))
                {
                    self.music.stop();
                }
            }
        }
        // the beeper's beat gives way to the modern look's sounds, and the
        // dog's alarm to its music
        let playing = wanted.is_some_and(|p| self.music.is_playing(p));
        self.sound_service.mute_beat(self.effects_heard(gc));
        self.sound_service
            .mute_dog_alarm(playing && wanted == Some(Piece::Dog));
    }

    /// The modern look's start menu, over the title: it comes up on a key
    /// (or the pointer), or after a while, and its choices are carried out.
    /// True once a game is to start.
    fn title_menu(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler, ticks: u32) -> bool {
        use crate::cga::cga_emu::UiRequest;
        use crate::menu::{Action, Change, Menu, Settings};
        let fb = gc.framebuffer_ref();
        let inputs = kb.take_menu();
        let Some(menu) = self.menu.as_mut() else {
            if !(kb.new_key_since_snapshot() || !inputs.is_empty() || ticks >= MENU_AFTER) {
                return false;
            }
            // (what woke it is not for it)
            kb.acknowledge_keys();
            let sound = self.config.modern_sound;
            let menu = Menu::new(
                self.selected_difficulty_level,
                Settings {
                    fullscreen: fb.fullscreen(),
                    modern: fb.modern_look(),
                    effects_on: sound.effects,
                    effects_volume: sound.effects_volume,
                    music_on: sound.music,
                    music_volume: sound.music_volume,
                },
            );
            fb.set_menu(Some(menu.clone()));
            self.menu = Some(menu);
            return false;
        };
        kb.acknowledge_keys();
        let mut start = false;
        for input in inputs {
            match menu.input(input) {
                None => {}
                Some(Action::Start(level)) => {
                    self.selected_difficulty_level = level;
                    start = true;
                }
                Some(Action::Level(level)) => self.selected_difficulty_level = level,
                Some(Action::Changed(Change::Fullscreen(on))) => {
                    fb.request(UiRequest::Fullscreen(on));
                    self.config.fullscreen = on;
                }
                Some(Action::Changed(Change::Modern(modern))) => {
                    let look = if modern {
                        crate::config::Look::Modern
                    } else {
                        crate::config::Look::Original
                    };
                    fb.request(UiRequest::Look(look));
                    self.config.graphics.look = look;
                }
                Some(Action::Changed(Change::Effects { on, volume })) => {
                    self.config.modern_sound.effects = on;
                    self.config.modern_sound.effects_volume = volume;
                }
                Some(Action::Changed(Change::Music { on, volume })) => {
                    self.config.modern_sound.music = on;
                    self.config.modern_sound.music_volume = volume;
                }
                Some(Action::Save) => {
                    if let Err(e) = crate::config::save(&self.config) {
                        warn!("the settings could not be saved: {e}");
                    }
                }
                Some(Action::ResetHighScore) => {
                    if let Err(e) = crate::modern::reset_high_score() {
                        warn!("the high score could not be reset: {e}");
                    }
                    self.high_score = vec![0; self.high_score.len()];
                }
                Some(Action::Quit) => fb.request(UiRequest::Quit),
            }
        }
        fb.set_menu(Some(menu.clone()));
        if start {
            self.menu = None;
            fb.set_menu(None);
        }
        start
    }

    fn title_screen_loop(&mut self, gc: &mut CGAEmulator, kb: &KeyboardHandler) {
        let now = ClockTick::now();

        info!("Main screen loop entry");
        self.timer_0 = now;
        self.copyright_owners_timer = now;
        self.timer_3 = now.sub(TIMER_3_DELAY.into());

        self.sound_service.restart_music();

        loop {
            let now = ClockTick::now();

            // Flip the copyright owners every ≈2.0s (36 ticks)
            if now.since(self.copyright_owners_timer) >= COPYRIGHT_FLIP_TICKS.into() {
                self.copyright_owners_timer = now;
                self.plot_copyright_owners(gc);
            }

            let delta = now.since(self.timer_0);
            let modern = gc.framebuffer_ref().modern_look();

            if modern {
                // The start menu takes the place of the original's timeouts.
            } else if !self.flags.config_done {
                if delta > (SHORT_AFTER_BOOT + NEXT_SOUND_TIME_DELTA).into() {
                    info!("Timer_0 exit (short) {delta}");
                    return;
                }
            } else if delta >= (LONG_POST_CONFIG + NEXT_SOUND_TIME_DELTA).into() {
                // extend title cycle (reset baselines) and continue
                self.timer_0 = now;
                self.copyright_owners_timer = now;
                self.timer_3 = now.sub(TIMER_3_DELAY.into());
                self.sound_service.restart_music(); // mirrors CS:5D6B current_divisor_idx = 0
                continue;
            }

            // CS:5DA7
            if self.title_music(gc) {
                self.sound_service.play_music();
            }
            self.main_screen_tick(gc, kb);

            thread::sleep(Duration::from_secs_f32(INTER_TICK_SLEEP_SEC));

            // if self.allow_joystick_start {
            // TODO: joystick press gate (not pressed -> pressed => return)
            //     todo!();
            // }

            if modern {
                if self.title_menu(gc, kb, u32::from(delta)) {
                    break;
                }
            } else if self.menu.is_some() {
                self.menu = None;
                gc.framebuffer_ref().set_menu(None);
            }
            if !modern && kb.new_key_since_snapshot() {
                debug!("Keypress detected, exiting main screen loop");
                break;
            }
        }
        debug!("Main screen loop exit");
    }

    // CS:2690
    /// CS:2690 — a new high score?
    fn update_high_score(&mut self) {
        if self.player_score > self.high_score {
            self.high_score.copy_from_slice(&self.player_score);
            crate::modern::store_high_score(&self.high_score);
        }
    }

    // CS:04A0
    fn animate_cat(&mut self, gc: &mut CGAEmulator) {
        if self.anim_logic_active > 1 {
            self.anim_logic_active -= 1;
            return;
        }

        self.anim_logic_active += 1;
        // Here the game checked for VSYNC

        let now = ClockTick::now();
        if self.collision
            || self.throw_controller.item().is_some()
            || self.prev_animation_tick == now
        {
            return;
        }
        self.prev_animation_tick = now;

        let level: usize = self.cur_difficulty_level;
        self.anim_logic_active = if self.cat.y <= CAT_Y_THRES {
            u32::from(ANIM_DELAY_TABLE.get(level)) >> 2
        } else {
            u32::from(ANIM_DELAY_TABLE.get(level))
        };

        self.clotheslines.update_anim_logic(&self.cat);
    }

    fn do_plot(&mut self, gc: &mut CGAEmulator) {}

    fn animation_done(&mut self, gc: &mut CGAEmulator) {}

    // CS:597F
    fn maybe_play_cat_sound(&mut self, heard: bool) {
        // DS:0000 enable_sound
        if !self.sound_service.player_enabled() {
            return;
        }

        let div1: Divisor = (self.sound_service.sfx().frequency_offset() + SOUND_BASE_1).into();
        let div2: Divisor = (self.sound_service.sfx().frequency_offset() + SOUND_BASE_2).into();

        self.sound_service.sfx_mut().frequency_offset_inc();

        info!("maybe_play_cat_sound");
        if heard {
            // The modern look: a call for air, the next lower one once the
            // last has been heard out.
            if self
                .meow_ends
                .is_none_or(|end| std::time::Instant::now() >= end)
            {
                let n = self.meows_called;
                self.effects
                    .play(crate::sound::effects::Effect::Meow(n, self.cat_pan()));
                self.meow_ends =
                    Some(std::time::Instant::now() + crate::sound::effects::meow_length(n));
                self.meows_called = n.saturating_add(1);
            }
        } else {
            self.sound_service.play_two_notes(div1, div2);
        }

        self.sound_service.set_beeper_sound_counter(24);
    }

    fn handle_fishbowl_pool(&mut self, gc: &mut CGAEmulator, now: ClockTick) -> bool {
        // delta since fishbowl anchor (0959..095C)
        let delta = now.since(self.fishbowl_anchor_tick);

        // difficulty-indexed thresholds (word tables @ 0589 / 0599)
        let idxw = self.cur_difficulty_level * 2;
        let thr1 = ds().peek_16(SOME_FISHBOWL_RELATED_1 + idxw);
        let thr2 = ds().peek_16(SOME_FISHBOWL_RELATED_2 + idxw);

        if delta >= ClockTick::from(thr1) {
            if delta >= ClockTick::from(thr2) {
                self.fishbowl_active_flag = true; // CS:096C
            }

            // periodic sound / stepper (0971..098F)
            if self.some_counter_anim_logic_active_to_6 == 0 {
                let heard = self.effects_heard(gc);
                self.maybe_play_cat_sound(heard);
                self.some_counter_anim_logic_active_to_6 = 6;

                if self.cat.y >= GAMEPLAY.fishbowl_sink_trigger_y
                    && self.something_cat_vertpos_05f4 < SCREEN.height as u32
                {
                    self.something_cat_vertpos_05f4 = self
                        .something_cat_vertpos_05f4
                        .saturating_add(VERTICAL_STEP_INC);
                }

                // draw aligned helper strip (0992..09B6 path)
                let y_aligned =
                    (self.cat.y.saturating_sub(self.something_cat_vertpos_05f4) as u16) & 0xF8;
                let off = compute_offset(self.cat.x, y_aligned as u32);
                // 5 blocks × 3 words (CH=5, CL=3)
                let desc = BlockDesc::new(5, 3);
                plot_cat_and_bg(gc, off, global_back_buffer(desc), SOME_CAT_SPRITE);
            } else {
                self.some_counter_anim_logic_active_to_6 =
                    self.some_counter_anim_logic_active_to_6.saturating_sub(1);
            }

            // freeze movement and kick a reaction pose (09B9..09D3)
            self.cat.horiz_dir = HorizDirection::Still;
            self.cat.vert_dir = VertDirection::Downward;
            self.cat.leapt_down = false;
            self.reaction_pose_active = true; // BOOL_1010_05F3
            self.animation_control_flag = GAMEPLAY.animation_control_reset;
            self.set_border_color(gc, 0);

            // jump to common vertical step (0A86)
        } else {
            // border color bands via three tables (09D6..09FA)
            let a1 = ds().peek_16(SOME_ARRAY_1 + idxw);
            let a2 = ds().peek_16(SOME_ARRAY_2 + idxw);
            let a3 = ds().peek_16(SOME_ARRAY_3 + idxw);
            let color = if u16::from(delta) < a1 {
                0
            } else if u16::from(delta) < a2 {
                1
            } else if u16::from(delta) < a3 {
                5
            } else {
                4
            };
            self.set_border_color(gc, color);

            // store “delayed” directions (09FA..0A03)
            self.cat.d_horiz_dir = self.cat.horiz_dir;
            self.cat.d_vert_dir = self.cat.vert_dir;
        }

        // Horizontal pacing FSM (0A06..0A37)
        if self.desired_horiz_dir.is_still() {
            if self.frame_timer < ClockTick::from(GAMEPLAY.frame_timer_fast) {
                self.cat.horiz_dir = self.desired_horiz_dir;
                self.frame_timer = ClockTick::from(GAMEPLAY.frame_timer_reset);
            } else {
                self.frame_timer = self.frame_timer.dec();
            }
        } else if self.desired_horiz_dir != self.cat.horiz_dir {
            self.cat.horiz_dir = self.desired_horiz_dir;
            self.frame_timer = ClockTick::from(GAMEPLAY.frame_timer_reset);
        } else if self.frame_timer < ClockTick::from(GAMEPLAY.frame_timer_slow) {
            self.frame_timer = self
                .frame_timer
                .add(ClockTick::from(GAMEPLAY.frame_timer_add));
        }

        // speed clamp per difficulty (0A37..0A4E)
        let raw: u16 = self.frame_timer.into();
        let idx2 = self.cur_difficulty_level << 1;
        let max_step = ds().peek_16(MAX_TIMER_PER_DIFFICULTY + idx2);
        self.cat.set_speed(max_step.min(raw >> 3).into());

        // position integrator (0A51)
        self.cat.update_position(self.room);

        // vertical easing toward desired (0A54..0A86)
        if self.desired_vert_dir.is_still() {
            if self.animation_control_flag > GAMEPLAY.animation_control_min {
                self.animation_control_flag -= 1;
            } else {
                self.animation_control_flag = GAMEPLAY.animation_control_reset;
                self.cat.vert_dir = VertDirection::Upward;
            }
        } else if self.cat.vert_dir == self.desired_vert_dir {
            if self.animation_control_flag == 0 {
                self.animation_control_flag = GAMEPLAY.animation_control_step;
            }
            if self.animation_control_flag < GAMEPLAY.animation_control_max {
                self.animation_control_flag = self
                    .animation_control_flag
                    .saturating_add(GAMEPLAY.animation_control_step);
            }
        } else {
            self.cat.vert_dir = self.desired_vert_dir;
            self.animation_control_flag = GAMEPLAY.animation_control_reset;
        }

        // Vertical step, capped per difficulty (0A86..0ACE)
        // -----------------------------------------
        let cap = ds()[SOME_ARRAY_4 + self.cur_difficulty_level] as u16;
        let step = ((self.animation_control_flag as u16) >> 4).min(cap);

        if self.cat.vert_dir == VertDirection::Downward {
            self.cat.y = (self.cat.y + step as u32).min(GAMEPLAY.fishbowl_sink_trigger_y);
        } else if self.cat.vert_dir == VertDirection::Upward {
            let underflow = self.cat.y < step as u32;
            self.cat.y = self.cat.y.saturating_sub(step as u32);

            if underflow || self.cat.y < GAMEPLAY.cat_top_band_y {
                if self.cat.sprite() == SPRITE_OFFSET_REF {
                    // 0x0ABD..0x0ACC: refresh fishbowl anchor
                    self.fishbowl_anchor_tick = self.frame_update_timer;
                }
                self.cat.y = GAMEPLAY.cat_y_floor;
            }
        }

        let saved_off = compute_offset(self.cat.x, self.cat.y);

        // Pose selection (0ADC..0B64)
        let mut pose_code: u16 = if self.reaction_pose_active {
            0x0010
        } else {
            GAMEPLAY.pose_code_invalid
        };

        if pose_code == GAMEPLAY.pose_code_invalid {
            if self.cat.horiz_dir != self.cat.d_horiz_dir
                || self.cat.vert_dir != self.cat.d_vert_dir
            {
                pose_code = 0x0018; // transition block
            } else {
                // advance base counter; halve if completely idle
                self.cat.pose_phase_counter += 1;
                pose_code = self.cat.pose_phase_counter as u16;
                if self.desired_horiz_dir.is_still() && self.desired_vert_dir.is_still() {
                    pose_code >>= 1;
                }

                // (0B13..0B64) pick horizontal/vertical set and mirroring flags
                let near_bottom_and_down = self.cat.y >= GAMEPLAY.fishbowl_sink_trigger_y
                    && self.cat.vert_dir == VertDirection::Downward;

                if near_bottom_and_down {
                    // horizontal set (walking), with left/right mirror
                    pose_code &= 0x0006;
                    if self.cat.horiz_dir != HorizDirection::Rightward {
                        pose_code |= 0x0008;
                    }
                } else {
                    // otherwise maybe idle/vertical set
                    let idle_top_band = self.cat.y <= GAMEPLAY.cat_top_band_y
                        && self.desired_vert_dir == VertDirection::Still;
                    let slow_phase = (u16::from(self.frame_timer)
                        <= ((self.animation_control_flag as u16) >> 1));

                    if idle_top_band || slow_phase || self.cat.horiz_dir == HorizDirection::Still {
                        // idle/vertical set with up/down offset
                        pose_code = (pose_code & 0x0002) | 0x0010;
                        if self.cat.vert_dir == VertDirection::Downward {
                            pose_code = pose_code.wrapping_add(0x0004);
                        }
                    } else {
                        // horizontal set (walking), with left/right mirror
                        pose_code &= 0x0006;
                        if self.cat.horiz_dir != HorizDirection::Rightward {
                            pose_code |= 0x0008;
                        }
                    }
                }
            }
        }

        // For the modern look (a turn keeps the last way of swimming).
        if pose_code < 0x0010 {
            self.swim_pose = (true, pose_code & 0x0008 != 0);
        } else if pose_code < 0x0018 {
            self.swim_pose.0 = false;
        }

        // Pose → sprite pointer & index (0B64..0B6F)
        // -----------------------------------------
        // TODO: check the range (0..5 ?)
        // and update the constants. Addresses are correct
        let entry = (pose_code as usize) & 0xFFFF;
        self.cat.set_sprite(MemoryReference::from_mem(
            CAT_SWIM_SPRITE_PTR + entry,
            CAT_SWIM_SPRITE_IDX + entry,
        ));

        // Draw pass sequence (0B97..0BAB)
        // 11E3: restore previous background
        // 1145: save new background &/or blit phase
        // 34A0: extra per-model work; then possibly another 1145
        // -----------------------------------------
        self.cat.restore_background(gc);
        self.cat.next_offset = saved_off; // DS:0563
        self.cat.cur_offset = saved_off; // CS:0B9A: draw at the new position
        save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
        self.after_blit_housekeeping(gc);
        true
    }

    /// CS:0BA3..0BAB — after drawing the swimming cat, check the fish and
    /// eels; redraw the cat if something was eaten.
    #[inline]
    fn after_blit_housekeeping(&mut self, gc: &mut CGAEmulator) {
        if self.process_post_blit(gc) {
            save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
        }
    }

    /// CS:34A0 — the cat eats the fish it touches; an eel shocks it, unless the
    /// room is already won or the cat is out of air. Returns true when
    /// something was eaten.
    fn process_post_blit(&mut self, gc: &mut CGAEmulator) -> bool {
        self.pool.start_pass();

        for i in 0..SWIMMERS {
            if !self.pool.present(i) || !self.pool.touches(i, &self.cat) {
                continue;
            }

            if self.pool.is_eel(i) && !self.pool_cupid_gate_flag && !self.reaction_pose_active {
                self.eel_shock(gc);
                return false;
            }

            // CS:356F
            self.catch_sound(gc, Divisor(0x05DC), Divisor(0x0425));
            if self.pool.eaten_this_pass() == 0 {
                self.cat.restore_background(gc);
            }
            if self.pool.eat(gc, i) && !self.reaction_pose_active {
                self.pool_cupid_gate_flag = true; // DS:0553: all the fish are eaten
            }
        }

        if self.pool.eaten_this_pass() == 0 {
            return false;
        }
        self.pool.bring_back_eels(self.cat.x); // CS:363D
        true
    }

    /// Tell the modern look what is in the pool.
    fn tell_pool(&self, gc: &mut CGAEmulator, shock: bool) {
        let desc = self.cat.back_buffer_desc;
        gc.framebuffer_ref().set_pool(Some(PoolScene {
            swimmers: self.pool.drawn(),
            cat: SwimCat {
                x: self.cat.x,
                y: self.cat.y,
                width: desc.width() as u32 * 8,
                height: desc.height() as u32,
                sideways: self.swim_pose.0,
                left: self.swim_pose.1,
                still: self.desired_horiz_dir.is_still() && self.desired_vert_dir.is_still(),
                vertical: self.desired_vert_dir as i8,
                drowning: self.reaction_pose_active,
            },
            shock,
        }));
    }

    /// CS:34F1..356E — an eel shocks the cat: draw it zapped and flash the
    /// background for 13 ticks, then leave the pool.
    fn eel_shock(&mut self, gc: &mut CGAEmulator) {
        self.fishbowl_active_flag = true; // DS:0552
        self.tell_pool(gc, true);

        let x = self.cat.x.saturating_sub(8).min(0x116);
        let y = self.cat.y.min(0xB4);
        bitblt_blocks(
            gc,
            compute_offset(x, y),
            &MemoryReference::from_addr(0x3350, BlockDesc::new(18, 5)),
        );

        // CS:5797/57A6: buzz the speaker for the 13 ticks of the flashing.
        self.sound_service
            .play_buzz(0x0D as f64 / f64::from(TICK_PER_SECOND));
        let start = ClockTick::now();
        loop {
            let now = ClockTick::now();
            if u32::from(now.since(start)) >= 0x0D {
                break;
            }
            let color = if u32::from(now) & 1 != 0 { 1 } else { 15 };
            self.set_border_color(gc, color);
            thread::sleep(Duration::from_millis(16));
        }
        self.sound_service.stop_player();
    }

    // CS:591F (white cat hit gate: 0e56..0e60)
    fn play_three_sound(&mut self, heard: bool) {
        if heard {
            // The modern look: a yowl in place of the notes, which still take
            // their time.
            let n = (u32::from(ClockTick::now()) % 3) as u8;
            self.effects
                .play(crate::sound::effects::Effect::Yowl(n, self.cat_pan()));
            thread::sleep(Duration::from_secs_f32(
                3.0 * (0x1800 as f32 * 17.0) / CPU_4_77,
            ));
            return;
        }
        self.sound_service.play_sound(Divisor(0x07D0), 0x1800);
        self.sound_service.play_sound(Divisor(0x0A6E), 0x1800);
        self.sound_service.play_sound(Divisor(0x0DEC), 0x1800);
    }

    /// Where the cat is across the screen, from -100 (the left) to 100 (the
    /// right): where its sounds are heard from.
    fn cat_pan(&self) -> i8 {
        let across = (self.cat.x as f32 + CAT_HALF_WIDTH) / SCREEN.width as f32;
        ((across * 2.0 - 1.0).clamp(-1.0, 1.0) * 100.0).round() as i8
    }

    /// Tell the modern look where the game is now.
    fn publish_room(&self, gc: &CGAEmulator) {
        gc.framebuffer_ref().set_game_room(self.room.into());
        // It has art for the cat in the alley, the library, the Swiss cheese
        // room, the fishbowl room, the bird cage room, the sleeping dogs room
        // and Cupid's room, so far.
        gc.framebuffer_ref().set_cat_replaceable(matches!(
            self.room,
            RoomId::MainOutside
                | RoomId::SpiderLibraryRoom
                | RoomId::SwissCheeseRoom
                | RoomId::FishbowlRoom
                | RoomId::BirdCageRoom
                | RoomId::SleepingDogsRoom
                | RoomId::CupidLoveRoom
        ));
    }

    // CS:08e5
    fn execute_animation_step(&mut self, gc: &mut CGAEmulator) {
        let now = ClockTick::now();
        self.publish_room(gc);

        // INT 1Ah tick pacing (08E5..091B)
        if self.frame_update_timer == now {
            if self.delay_timer_cat_anim_frame == 0 {
                return;
            }
            self.delay_timer_cat_anim_frame -= 1;
            if self.delay_timer_cat_anim_frame != 0 {
                return;
            }
        } else {
            // reset per-tick delay
            self.delay_timer_cat_anim_frame = 0x20;
        }

        // 090C..091B: in the pool, or when the cat is still, only step during
        // vertical retrace. The tick isn't latched otherwise, so the next call
        // tries again.
        if (self.room == RoomId::FishbowlPool || !self.cat.moving()) && !is_in_vertical_retrace() {
            return;
        }

        // Latch tick + saved “some_animation_frame” (0926..092A)
        self.frame_update_timer = now;
        self.some_animation_frame = self.delay_timer_cat_anim_frame;

        // Room gates (092D..0947)
        if self.room == RoomId::SwissCheeseRoom && self.swiss_event_timer > 0 {
            return;
        }
        if self.room == RoomId::SleepingDogsRoom && self.dogs_event_active_flag {
            return;
        }

        // Fishbowl special timing/state (0949..0A86)
        if self.room == RoomId::FishbowlPool && self.handle_fishbowl_pool(gc, now) {
            return;
        }

        // (0x0BDB..) – game-specific per-frame housekeeping
        // CS:0bac
        self.handle_object_collision(gc);
        if self.dog.flag_dir != Direction::Still {
            return;
        }

        if self.intro_anim_frames_remaining != 0 {
            if self.intro_anim_delay_frames != 0 {
                if !self.dog.on_screen {
                    self.intro_anim_delay_frames = self.intro_anim_delay_frames.saturating_sub(1);
                }
                return;
            }

            debug!(
                "Intro animation frame, frames remaining: {}",
                self.intro_anim_frames_remaining
            );
            self.intro_anim_frames_remaining = self.intro_anim_frames_remaining.saturating_sub(1);
            if self.intro_anim_frames_remaining != 0 {
                // CS:0be5
                let sprite = self.select_cat_sprite_frame();
                let desc = self.cat.sprite.desc();
                self.cat.sprite = MemoryReference::from_addr(sprite, desc);

                self.cat.update_cat_sprite(
                    gc,
                    self.intro_anim_frames_remaining,
                    self.cat.horiz_dir,
                );

                if self.intro_anim_frames_remaining != 2 {
                    // it is initialized to 3, so skips the
                    // first time
                    self.cat.restore_background(gc);
                }

                self.handle_object_collision(gc);
                if !self.maybe_trigger_dog(gc) {
                    self.cat.cur_offset = compute_offset(self.cat.x, self.cat.y);
                    save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
                }
                return;
            }
            self.cat.set_speed(8);
            self.cat.update_position(self.room);
        }

        // cat_state handler (0,1,2)
        if self.cat.dangling != DanglingState::Normal {
            if self.cat.dangling == DanglingState::Flying {
                self.cat.dangling = DanglingState::Dangling;
                self.cat.set_speed(6);

                let saved_off = compute_offset(self.cat.x, self.cat.y);
                self.cat.restore_background(gc);
                self.handle_object_collision(gc);
                if self.maybe_trigger_dog(gc) {
                    return;
                }

                self.cat.cur_offset = saved_off;
                self.cat.set_sprite(MemoryReference::from_addr(
                    CAT_DANGLE_SPRITE_PTR as u16,
                    BlockDesc::new(14, 3),
                ));
                save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
            }
            if self.desired_vert_dir.is_still() {
                return;
            }
            // fallthrough to jump/vertical-move init at LAB_0e78
        }

        // If vertical is currently moving (not Still), run the vertical movement state machine
        if !self.cat.vert_dir.is_still() {
            self.cat.update_position(self.room);

            // Hysteresis on animation_control_flag using cat.vert_step?
            // (decrementing cat.vert_accum by cat.vert_step?, flipping direction if needed)
            // CS:0c90
            let wrapped = self.cat.vert_accum < self.cat.vert_step;
            self.cat.vert_accum = self.cat.vert_accum.wrapping_sub(self.cat.vert_step);

            if wrapped {
                if self.cat.vert_dir == VertDirection::Downward {
                    if self.animation_control_flag < 4 {
                        self.animation_control_flag = self.animation_control_flag.saturating_add(1);
                    }
                } else if self.animation_control_flag < 2 {
                    self.cat.vert_dir = VertDirection::Downward;
                } else {
                    self.animation_control_flag = self.animation_control_flag.saturating_sub(1);
                }
            }

            // Bounce/collision gating & step the phase
            let mut phase = self.cat.y_phase();
            let control_step = u32::from(self.animation_control_flag);
            let control_gate_open = self.cat.control_state() == 0 || {
                self.cat.control_state_dec();
                self.cat.control_state() == 0
            };

            if self.cat.vert_dir == VertDirection::Downward {
                if !self.collision && control_gate_open && self.check_landing(gc) {
                    // FUN_1723_1608 updates conditions for landing; mirrors carry logic to halt
                    // Landed
                    phase = self.cat.y_phase();
                    self.cat.vert_dir = VertDirection::Still;
                    self.cat.leapt_down = false;
                    self.animation_state_flag = false;
                    self.cat.set_speed(2);
                    self.cat.set_control_state(0);
                    self.collision = false;
                    if self.cat.dangling != DanglingState::Normal {
                        self.play_impact_chirp(gc);
                    }
                } else {
                    phase = (phase + control_step) & 0xFF;
                    if phase > GAMEPLAY.cat_jump_primary_peak_phase {
                        if self.room != RoomId::CupidLoveRoom {
                            self.landing_phase_mode = 0;
                            phase = GAMEPLAY.cat_jump_primary_peak_phase;
                            // fall into "landed" block
                            self.cat.vert_dir = VertDirection::Still;
                            self.cat.leapt_down = false;
                            self.animation_state_flag = false;
                            self.cat.set_speed(2);
                            self.cat.set_control_state(0);
                            self.collision = false;
                            if self.cat.dangling != DanglingState::Normal {
                                self.play_impact_chirp(gc);
                            }
                        } else if phase > GAMEPLAY.cat_jump_secondary_peak_phase {
                            self.cupid_event_trigger = true;
                            phase = GAMEPLAY.cat_jump_cupid_trigger_phase;
                        }
                    }
                }
            } else {
                // moving up
                if phase < control_step {
                    self.cat.vert_dir = VertDirection::Downward;
                    self.animation_control_flag = 1;
                    phase = 0;
                } else {
                    phase -= control_step;
                }
            }
            self.cat.set_y_phase(phase);

            // Map phase to Y (phase - 50; clamp)
            self.cat.y = phase.saturating_sub(50);

            // Save, background restore, sprite choose and draw
            let saved_off = compute_offset(self.cat.x, self.cat.y);
            if !self.no_bg_avail {
                self.cat.restore_background(gc);
            }

            self.handle_object_collision(gc);
            if self.maybe_trigger_dog(gc) {
                self.no_bg_avail = true;
                return;
            }
            self.cat.cur_offset = saved_off;

            // Base frame set
            self.cat.set_sprite(self.cat.yphase_sprite);

            // Optional animation_state_flag cycling (cat.alt_pose_change & tables @0x0FC2/0x0FD2)
            if self.animation_state_flag {
                self.cat.alt_pose_accum += 2;
                let t_off = self.cat.alt_pose_accum & CAT_ALT_POSE_MASK;

                self.cat
                    .set_sprite_from_mem(CAT_ALT_POSE_PTR + t_off, CAT_ALT_POSE_IDX + t_off);
            }

            // Shrink sprite when near top during rise (50 - phase), adjust frame_ptr & height (hi byte)
            let shrink = (Y_PHASE_BIAS.wrapping_sub(phase & 0xFF)) & 0xFF;
            let shrink: usize = shrink as usize;
            let idx_lo = self.cat.sprite().width();
            let idx_hi = self.cat.sprite().height();

            if shrink != 0 && phase < GAMEPLAY.cat_jump_shrink_phase_limit {
                thread::sleep(Duration::from_secs_f32(SLEEP_DELAY));

                if idx_hi <= shrink {
                    self.no_bg_avail = true;
                    return;
                }
                // cat_frame_ptr += shrink * (idx_lo * 2); cat_sprite_idx.hi -= shrink
                let step_words = idx_lo * 2;

                self.cat.sprite.add((shrink * step_words) as u16);
                self.cat
                    .sprite
                    .set_desc(BlockDesc::new((idx_hi - shrink) as u8, idx_lo as u8));

                save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
                return;
            }

            // CS:0DDE: below the bottom of Cupid's room, or of the alley when
            // coming back in through a window, the cat is clipped by how far
            // down it is, and leaves once it is all gone.
            let below = if self.room == RoomId::CupidLoveRoom {
                self.cat.y.checked_sub(0xBB)
            } else if self.landing_phase_mode == 2 {
                self.cat.y.checked_sub(0x5E)
            } else {
                None
            };
            if let Some(below) = below {
                let below = below as usize;
                if idx_hi <= below {
                    // CS:0E02
                    if self.room == RoomId::CupidLoveRoom {
                        self.cupid_event_trigger = true; // DS:0551
                    } else {
                        self.initialize_cat_state_2(gc);
                        self.enter_room_transition(gc);
                    }
                    return;
                }
                // CS:0E16
                self.animation_control_flag = 2;
                self.cat
                    .sprite
                    .set_desc(BlockDesc::new((idx_hi - below) as u8, idx_lo as u8));
            }
            save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
            return;
        }

        // CS:0e23..0e74: when vertical motion is idle, check for support/fall gating.
        let mut falls = false;
        // For the modern look: a white cat knocks it off (by wishing it down
        // and to a side), which is no choice of the cat's.
        let mut knocked = false;
        if self.cat.vert_dir.is_still()
            && (self.room == RoomId::CupidLoveRoom || self.cat.y < GAMEPLAY.cupid_room_cat_y_limit)
        {
            if !self.check_landing(gc) {
                // CS:0E36..0E40: no support: the cat itself starts falling
                // straight down, past the player's wishes (they stay as they
                // are) and past "down on the floor just walks" (CS:0E78..0EAE):
                // on Cupid's lowest floor the cat is that low, and must still
                // fall through a broken heart.
                self.cat.horiz_dir = HorizDirection::Still;
                self.cat.vert_dir = VertDirection::Downward;
                self.cat.leapt_down = false;
                falls = true;
            } else if self.room == RoomId::MainOutside {
                // CS:0e43..0e74 — white cat collision gate (FUN_1723_22f7).
                if self.white_cat.collision_gate(&self.cat) {
                    if !self.white_cat_hit_latch {
                        let heard = self.effects_heard(gc);
                        self.play_three_sound(heard);
                    }
                    self.white_cat_hit_latch = true;
                    self.desired_vert_dir = VertDirection::Downward;
                    knocked = true;

                    let dir = if (random_masked(0x01) & 0x01) != 0 {
                        HorizDirection::Rightward
                    } else {
                        HorizDirection::Leftward
                    };
                    self.desired_horiz_dir = dir;
                } else {
                    self.white_cat_hit_latch = false;
                }
            }
        }

        // CS:0e78
        if !falls {
            self.cat.d_horiz_dir = self.cat.horiz_dir;
            self.cat.horiz_dir = self.desired_horiz_dir;
            self.cat.vert_dir = self.desired_vert_dir;
        }

        // CS:0E91..0EAE: pressing down while already on the floor just walks.
        let mut walking = !falls && self.desired_vert_dir.is_still();
        if !falls
            && self.desired_vert_dir == VertDirection::Downward
            && self.cat.y > GAMEPLAY.fishbowl_sink_trigger_y
        {
            self.cat.vert_dir = VertDirection::Still;
            self.animation_state_flag = false;
            self.desired_vert_dir = VertDirection::Still;
            walking = true;
        }

        if walking {
            // CS:0F34: footprints on the room floor
            if self.room != RoomId::MainOutside && self.room != RoomId::CupidLoveRoom {
                self.broom.update_footprints(
                    gc,
                    self.cat.x,
                    self.cat.y,
                    match self.cat.horiz_dir {
                        HorizDirection::Still => None,
                        dir => Some(dir == HorizDirection::Leftward),
                    },
                );
            }

            // The modern look only draws the cat; it moves as in the original.
            self.cat.update_modern_gait();
            self.cat.update_position(self.room);
            let saved_off = compute_offset(self.cat.x, self.cat.y);

            if !self.cat.horiz_dir.is_still() || !self.cat.vert_dir.is_still() {
                // CS:0f63
                let sprite = self.select_cat_sprite_frame();
                let desc = self.cat.sprite.desc();
                self.cat.sprite = MemoryReference::from_addr(sprite, desc);

                self.cat.restore_background(gc);
                self.handle_object_collision(gc);
                if !self.maybe_trigger_dog(gc) {
                    self.cat.cur_offset = saved_off;

                    self.cat.sprite.set_desc(BlockDesc::new(11, 3));

                    save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
                    gc.set_needs_redraw();
                }
                return;
            }

            // Reset run params
            self.cat.set_speed(2); // DS:0572
            self.cat.vert_accum = 8; // DS:0577

            // Throttle: if already primed (0x0C02), run only 1/8 frames
            if self.cat.back_buffer_desc == BlockDesc::new(12, 2)
                && self.cat.increment_standing_phase() & 0x07 != 0
            {
                return;
            }

            self.cat.restore_background(gc);
            if !self.handle_object_collision(gc) && !self.maybe_trigger_dog(gc) {
                self.cat.idle_lookaround_step(gc, &mut self.no_bg_avail);
            }
            gc.set_needs_redraw();
            return;
        }

        // Start jump / vertical move init: down from CS:0E40 or CS:0E9D,
        // by the cat's own way (CS:0E91).
        // The modern look draws a chosen way down as a leap, not a fall.
        self.cat.leapt_down = !falls && !knocked && self.cat.vert_dir == VertDirection::Downward;
        if self.cat.vert_dir == VertDirection::Downward {
            // CS:0EB1
            self.cat.set_control_state(8);
            self.cat.vert_step = 0x20;
            self.animation_control_flag = 1;
            if self.landing_phase_mode == 1 {
                self.landing_phase_mode = 0;
            }
        } else {
            self.cat.set_control_state(0);
            let sp = self.cat.speed();
            if sp > 2 {
                self.cat.set_speed(sp - 2);
            }

            self.cat.vert_step = (((sp as u8) ^ 0x0F) << 4);

            self.animation_control_flag = 8;
            if self.landing_phase_mode == 1 {
                self.landing_phase_mode = 2;
            }
            let phase = (self.cat.y + 50) & 0xFF;
            self.cat.set_y_phase(phase);
        }

        self.cat.dangling = DanglingState::Normal;
        self.cat.vert_accum = 1;

        // Starting frame selection from facing/dir tables @0x0FAA/0x0FB6
        // b = (horiz_dir + Right) * 2; if vert_dir != Up add 6
        // We divide by two since we use indices, not word Addresses
        let mut idx = ((self.cat.horiz_dir as u8).wrapping_add(1) as u16);
        if self.cat.vert_dir != VertDirection::Upward {
            idx = idx.wrapping_add(3);
        }

        let idx = idx as usize;
        debug!("Jump sprite {idx} out of {}", CAT_JUMP_SPRITES.len());
        self.cat.yphase_sprite = CAT_JUMP_SPRITES[idx];

        self.swiss_event_index = 0;
        // u8, DS:127c
        if self.sound_service.enabled() {
            self.service_armed_sound(gc);
        }
    }

    /// CS:58F8 — the jump's tone, unless the dog is around.
    fn service_armed_sound(&mut self, gc: &CGAEmulator) {
        if self.effects_heard(gc) && !self.dog.on_screen {
            // Not heard, but as long as it would be.
            thread::sleep(Duration::from_millis(22));
        } else if !self.dog.on_screen {
            self.sound_service.play_sound(Divisor(0x0390), 0x1800); // CS:59A3
        }
        self.sound_service.set_enabled(false); // DS:127C
    }

    // CS:58BD — some_sound_related_init
    fn some_sound_related_init(&mut self) {
        self.sound_service.sfx_mut().reset();
    }

    /// CS:59CB — the thump of the cat dropping back into the alley from a
    /// window. The original busy-waits its 7 ticks.
    fn enter_room_transition(&mut self, gc: &CGAEmulator) {
        if self.effects_heard(gc) {
            self.effects
                .play_at(crate::sound::effects::Effect::Ground, self.cat_pan());
        } else {
            self.sound_service.play_thud();
        }
        let start = ClockTick::now();
        while u32::from(ClockTick::now().since(start)) < 7 {
            thread::sleep(Duration::from_millis(5));
        }
        self.sound_service.stop_player();
    }

    /// CS:5AC2 — the scratch of the cat landing where it hangs on; the game
    /// waits its 2 ticks.
    fn play_impact_chirp(&mut self, gc: &CGAEmulator) {
        if self.effects_heard(gc) {
            self.effects.landed();
            self.effects
                .play_at(crate::sound::effects::Effect::Cling, self.cat_pan());
        } else {
            self.sound_service.play_scratch();
        }
        let start = ClockTick::now();
        while u32::from(ClockTick::now().since(start)) < 2 {
            thread::sleep(Duration::from_millis(2));
        }
        self.stop_pc_speaker();
    }

    // CS:1850
    fn update_thrown_item_tick(&mut self, gc: &mut CGAEmulator) {
        let spawn_bias = self.throw_controller.spawn_bias_flag();
        let Some(item) = self.throw_controller.item_mut() else {
            return;
        };

        // CS:18D3..1906 — plot + collision + blit
        let result = item.tick(&self.cat, gc, spawn_bias);
        if result.stopped {
            self.throw_controller.set_spawn_latch(false);
            return;
        }
        if result.collided {
            self.handle_object_collision(gc); // CS:18FD
        }
    }

    // CS:1e63
    /// Drives the “dog entering” intro & overlay each vblank; rate-limited.
    /// Returns nothing; mutates dog/intro/cutscene state and draws as needed.
    /// CS:1E63 — move the dog one step: slide it in or out at the screen
    /// edge, walk it along the bottom turning toward the cat, or run off
    /// with the cat once caught.
    fn dog_intro_update_tick(&mut self, gc: &mut CGAEmulator) {
        let now = ClockTick::now();
        let wait = u32::from(self.dog.step_counter & 1) + 1;
        if u32::from(now.since(self.dog.last_vtick)) < wait {
            return;
        }
        if !is_in_vertical_retrace() {
            return; // CS:1E7B: try again next time
        }
        self.dog.last_vtick = now;
        self.dog.step_counter = self.dog.step_counter.wrapping_add(1);

        if self.dog.exit_countdown != 0 {
            // CS:1E8F: sliding out.
            self.dog.exit_countdown -= 1;
            if self.dog.exit_countdown == 0 {
                self.sound_service.stop_player(); // CS:5B21
                if self.dog.carrying() {
                    if self.room != RoomId::MainOutside {
                        // CS:1EA6: carried out of the room (DS:0552 = 0xDD).
                        self.fishbowl_active_flag = true;
                        self.dog_threw_cat_out = true;
                        self.cat.x = 0xA0;
                        self.cat.y = 0x60;
                        return;
                    }
                    if self.max_lives > 0 {
                        self.max_lives -= 1; // CS:1EBE
                    }
                }
                self.dog.restore(gc); // CS:20E1
                self.dog.reset(); // CS:1E40
                return;
            }
            self.dog.next_frame();
            let hidden = DOG_SLIDE_FRAMES - self.dog.exit_countdown;
            let right_edge = self.dog.facing != HorizDirection::Leftward;
            self.dog.clip(hidden, right_edge);
            self.dog_draw_step(gc);
            return;
        }

        let x = if self.dog.carrying() {
            // CS:1EE2: zig-zag for a while, then run off to the near side.
            let mut dir = self.dog.flag_dir;
            if self.dog.random_window_ticks != 0 {
                self.dog.random_window_ticks -= 1;
                dir = if random() & 1 != 0 {
                    HorizDirection::Rightward
                } else {
                    HorizDirection::Leftward
                };
            }
            self.dog.facing = dir;
            self.dog.x
        } else if !self.dog.on_screen {
            if self.dog.enter_countdown == 0 && self.dog.heralded.is_none() {
                // CS:1F1A: show up when the white cat is hit, or at random
                // while the cat is on the ground.
                if !self.white_cat.take_hit_latch() {
                    if (self.cat.y as u8) < 0xB4 || self.intro_anim_frames_remaining != 0 {
                        return;
                    }
                    let threshold = ds()[DOG_APPEAR_CHANCE + self.cur_difficulty_level];
                    if random() as u8 >= threshold {
                        return;
                    }
                }
            }
            if self.dog.enter_countdown == 0 {
                // In the modern look its music is heard a little before it
                // shows.
                if gc.framebuffer_ref().modern_look() && self.sound_service.sound_on() {
                    let since = *self.dog.heralded.get_or_insert(now);
                    if u32::from(now.since(since)) < DOG_LEAD_TICKS {
                        return;
                    }
                }
                self.dog.heralded = None;
                // CS:1F3D
                self.sound_service.sfx_mut().seq_index_3step = 0; // DS:59BA
                self.dog.facing = if self.cat.x >= 0xA0 {
                    HorizDirection::Rightward
                } else {
                    HorizDirection::Leftward
                };
                self.dog.enter_countdown = DOG_SLIDE_FRAMES;
            }
            // CS:1F57: sliding in.
            self.dog.enter_countdown -= 1;
            if self.dog.enter_countdown != 0 {
                self.dog.next_frame();
                let hidden = self.dog.enter_countdown;
                let right_edge = self.dog.facing == HorizDirection::Leftward;
                self.dog.clip(hidden, right_edge);
                self.dog_draw_step(gc);
                return;
            }
            self.dog.on_screen = true;
            self.dog_walk_turn()
        } else {
            self.dog_walk_turn()
        };

        // CS:1FAB: step.
        let mut x = x;
        let mut at_edge = false;
        match self.dog.facing {
            HorizDirection::Rightward => {
                x += DOG_STEP;
                if x >= DOG_MAX_X {
                    x = DOG_MAX_X;
                    at_edge = true;
                }
            }
            HorizDirection::Leftward => {
                if x < DOG_STEP {
                    x = 0;
                    at_edge = true;
                } else {
                    x -= DOG_STEP;
                }
            }
            HorizDirection::Still => {}
        }
        if at_edge {
            // CS:1FBB: leave once done zig-zagging with the cat, or when
            // the cat is out of reach.
            let leave = if self.dog.carrying() {
                self.dog.random_window_ticks == 0
            } else {
                (self.cat.y as u8) < 0xB4 || self.intro_anim_frames_remaining != 0
            };
            if leave {
                self.dog.exit_countdown = DOG_SLIDE_FRAMES;
            }
        }
        self.dog.x = x;
        self.dog.next_frame();
        self.dog.unclip();
        self.dog_draw_step(gc);
    }

    /// CS:1F75 — the dog is on screen: sometimes turn toward the cat.
    fn dog_walk_turn(&mut self) -> u32 {
        self.white_cat.take_hit_latch(); // DS:1D58 := 0
        let x = self.dog.x;
        if (self.cat.y as u8) >= 0xB4 && self.intro_anim_frames_remaining == 0 {
            let threshold = ds()[DOG_TURN_CHANCE + self.cur_difficulty_level];
            if random() as u8 <= threshold {
                self.dog.facing = if x > self.cat.x {
                    HorizDirection::Leftward
                } else {
                    HorizDirection::Rightward
                };
            }
        }
        x
    }

    /// CS:1FFB — move the dog's picture to its new place, unless it just
    /// caught the cat.
    fn dog_draw_step(&mut self, gc: &mut CGAEmulator) {
        self.dog.place();
        if self.dog.enter_countdown != DOG_SLIDE_FRAMES - 1 {
            self.dog.restore(gc); // CS:20E1
        }
        if self.maybe_trigger_dog(gc) {
            return;
        }
        self.dog.active_rect_offset = self.dog.new_offset();
        self.dog.draw(gc); // CS:209B
    }

    /// CS:1B7A — an object thrown from a window hits the cat: it knocks
    /// the cat down, and the first time it also flashes, boings and bounces
    /// away.
    fn handle_object_collision(&mut self, gc: &mut CGAEmulator) -> bool {
        if self.room != RoomId::MainOutside {
            return false;
        }
        let Some(item) = self.throw_controller.item() else {
            return false;
        };
        if item.y() == 0 || !item.hits(&self.cat, gc.framebuffer_ref().modern_look()) {
            return false;
        }

        self.cat.restore_background(gc); // CS:11E3
        item.plot(gc); // CS:1922: take the item off the screen
        self.finish_throw_redraw(gc); // CS:10DD

        let first = !self.throw_controller.item().is_some_and(|i| i.fx_started);
        if first {
            if let Some(item) = self.throw_controller.item_mut() {
                item.fx_started = true; // DS:1675
            }
            self.start_throw_fx_audio(gc); // CS:1166
            if let Some(item) = self.throw_controller.item_mut() {
                item.bounce();
            }
            self.cat.dangling = DanglingState::Normal;
        }
        true
    }

    /// CS:20F5 — does the dog catch the cat? The cat must be on the ground
    /// within reach of the dog.
    fn maybe_trigger_dog(&mut self, gc: &mut CGAEmulator) -> bool {
        if self.dog.carrying() || !self.dog.present() {
            return false;
        }
        if (self.cat.y as u8) < 0xA3 || self.intro_anim_frames_remaining != 0 {
            return false;
        }
        let reach_right = self.dog.x + 0x20;
        if reach_right < self.cat.x {
            return false;
        }
        if reach_right.saturating_sub(0x38) > self.cat.x {
            return false;
        }
        self.dog_catch_cat(gc);
        true
    }

    /// CS:2136 — the dog grabs the cat and runs off with it.
    fn dog_catch_cat(&mut self, gc: &mut CGAEmulator) {
        if self.room == RoomId::SleepingDogsRoom {
            // The sleeping dog wakes up where the cat is.
            self.dog.y = self.cat.y;
            self.dog.x = self.cat.x;
        }
        let x = ((self.dog.x + self.cat.x) >> 1).min(0x117);
        self.dog.x = x;
        let (dir, dist) = if x > 0xA0 {
            (HorizDirection::Rightward, x - 0x9F)
        } else {
            (HorizDirection::Leftward, 0xA1 - x)
        };
        self.dog.flag_dir = dir;
        self.dog.on_screen = true;
        self.dog.exit_countdown = 0;
        self.dog.random_window_ticks = dist >> 3;

        if self.room == RoomId::SleepingDogsRoom {
            // CS:2190
            self.cat.restore_background(gc);
            self.dog.flag_dir = HorizDirection::Still;
            self.dog.first_frame();
            self.dog.active_rect_offset = compute_offset(self.dog.x, self.dog.y);
            self.dog.draw(gc); // CS:209B
            self.dog.flag_dir = dir;
        }
        self.dog.restore(gc); // CS:20E1
        self.cat.restore_background(gc);

        self.cat.x = if self.cat.x >= 0xA0 { 0 } else { 0x122 };
        if self.room == RoomId::MainOutside {
            self.initialize_cat_state_2(gc); // CS:070D
        }
    }

    /// CS:1657
    /// Returns `true` iff it sets Carry (i.e. trigger hit).
    /// Side effects:
    /// - May clear sound service enable flag and return `false` early.
    /// - On hit: snaps cat.y and cat.y_phase to a derived row,
    ///   and ensures sound service is enabled (and arms it once).
    fn land_on_bins(&mut self, gc: &CGAEmulator, difficulty_lvl: usize) -> bool {
        // CL = (cat.y + 2) & 0xF8
        let cat_y_band = (self.cat.y + 2) & 0xF8;

        assert!(difficulty_lvl < 8);
        // pick the per-difficulty start index into the gate table.
        let start = usize::from(BIN_LVL_IDX.get(difficulty_lvl));

        // Scan entries starting at DS:0FF0 + start, incrementing until match.
        // Each entry AL has:
        // - AL == 0 => disable sound service and return CLC
        // - bit7 selects which row-band to compare against (0x88 vs 0x90)
        // - low7 bits encode an X position bucket; compared against snapped self.cat.x
        let mut idx = start;

        loop {
            let (band_idx, gate) = BIN_LANDING_TRIGGER[idx];

            if band_idx == 0 && gate == 0 {
                self.sound_service.set_enabled(false); // u8, DS:127c
                return false;
            }

            // Advance BX in the original (INC BX) before checks.
            idx += 1;

            // CH = 0x88 if (entry & 0x80) != 0 else 0x90
            let expected_band = BIN_HEIGHT[band_idx];

            // If (cat_y_band != expected_band) keep scanning.
            if cat_y_band != expected_band {
                trace!("Cat y band: {cat_y_band}   {expected_band}");
                continue;
            }

            // AX = (entry & 0x7F) << 2
            let gate_x = gate << 2;

            // Compare snapped self.cat.x against gate_x in a window:
            // 1) (self.cat.x & 0xFFF8) >= gate_x
            // 2) ((self.cat.x - 0x0F) & 0xFFF8) <= gate_x
            // Perhaps all these would be simpler if we just divided everything by 8
            let cat_x: u32 = self.cat.x & 0xFFF8;
            if cat_x < gate_x {
                continue;
            }

            let cat_x = (self.cat.x.wrapping_sub(0x000F) & 0xFFF8);
            if cat_x > gate_x {
                continue;
            }

            // HIT:
            // CH -= 2; self.cat.y = CH; self.cat.y_phase = CH + 50
            self.cat.y = expected_band - 2;
            let phase = self.cat.y + BIN_Y_BIAS;
            self.cat.set_y_phase(phase);
            debug!("Y: {}, phase: {}", self.cat.y, phase);

            // CS:16B5..16C4: only arm the sound once when the flag is 0.
            // u8, DS:127c
            if !self.sound_service.enabled() {
                self.sound_service.set_enabled(true);
                // CS:590E — BX=0x400, CX=0x1800
                if self.effects_heard(gc) {
                    self.effects
                        .play_at(crate::sound::effects::Effect::Ground, self.cat_pan());
                } else {
                    self.sound_service.play_sound(Divisor(0x0400), 0x1800);
                }
            }

            // STC
            return true;
        }
    }

    // CS:1608
    fn check_landing(&mut self, gc: &mut CGAEmulator) -> bool {
        match self.room {
            // 1608..1612: room == 7 → maybe_snap_cat_to_grid_row, propagate CF
            RoomId::CupidLoveRoom => {
                // exact semantics depend on your existing translation
                self.maybe_snap_cat_to_grid_row()
            }

            // 161E..1656: room == 0 (main outside)
            RoomId::MainOutside => {
                let row = self.cat.y & 0xF8;

                // the 0x60 row is the fence, since in the intro that's where the cat is placed.
                if row != FENCE_Y {
                    // CS:1627
                    if self.land_on_bins(gc, self.cur_difficulty_level) {
                        return true;
                    }

                    // CS:162C
                    let hooked = self.clotheslines.try_hook_cat_grid(&mut self.cat);
                    self.apply_clothesline_score(gc);
                    return hooked;
                }

                // The cat is on the fence, I repeat, the cat is on the fence.
                // Not sure ... doesn't seem to print anything.
                // 1630..1635: if landing_phase_mode >= 2 → CLC, RET
                if self.landing_phase_mode >= 2 {
                    info!("The cat is on the fence");
                    return false;
                }

                // 1637: snap cat.y to row
                self.cat.y = row;

                // 163A..163C: y_phase = row + 50
                self.cat.set_y_phase(row + 50);

                // 163F..1653: landing_phase_mode / timestamp handling
                if self.landing_phase_mode != 1 {
                    self.landing_phase_mode = 1;

                    // 164B..164F: store BIOS tick at DS:0556
                    self.last_landing_tick = ClockTick::now();
                }

                true
            }

            // 1613..161D: room != 0 and != 7 → room triggers / collisions, propagate CF
            _ => self.check_room_triggers_and_room_collisions(),
        }
    }

    // CS:30FA
    fn maybe_snap_cat_to_grid_row(&mut self) -> bool {
        self.cupid_cat_lands()
    }

    /// CS:16C6 — landing inside a room: back out through the window, onto
    /// the bookcase's shelves (scene 3), or onto the room's furniture.
    fn check_room_triggers_and_room_collisions(&mut self) -> bool {
        self.swiss_event_index = 0; // DS:39E0

        if self.cat.vert_dir == VertDirection::Downward {
            // CS:16D2: falling into the window the cat came in from.
            let (anchor_x, anchor_y) = self.active_room.swat_anchor(); // DS:2650/2652
            let window = Point {
                x: anchor_x.saturating_sub(4),
                y: u32::from((anchor_y as u8).wrapping_sub(8)),
            };
            let bounds = Bounds {
                right: 0x0C,
                left: 0x18,
                up: 0x10,
                down: 0x0E,
            };
            if window.collision_with_bounds(&self.cat, bounds) {
                self.cupid_event_trigger = true; // DS:0551
                return false;
            }
        }

        if self.room == RoomId::SpiderLibraryRoom
            && let Some((x, y)) = cling_to_bookcase(self.cat.x, self.cat.y)
        {
            // CS:3C43
            self.cat.x = x;
            self.cat.y = y;
            self.cat.set_y_phase(y + 0x32);
            self.cat.dangling = DanglingState::Flying; // DS:055C = 1
            return true;
        }

        // CS:170E: the room's ledges (DS:1269 → DS:1029/1089/10E9/11A9).
        let row = (self.cat.y as u8) & 0xF8;
        let mut i = usize::from(ds().peek_16(ROOM_LEDGES + 2 * self.room as usize));
        loop {
            let ledge_y = ds()[LEDGE_Y + i];
            if ledge_y == 0 {
                return false;
            }
            let hangs = ds()[LEDGE_HANGS + i];
            let width = u32::from(ds().peek_16(LEDGE_WIDTH + 2 * i));
            let left = u32::from(ds().peek_16(LEDGE_X + 2 * i));
            i += 1;
            if row != ledge_y || (self.cat.x & 0xFFF8) < left {
                continue;
            }
            if (self.cat.x.saturating_sub(width) & 0xFFFC) > left {
                continue;
            }

            self.cat.y = u32::from(ledge_y);
            self.cat.set_y_phase(u32::from(ledge_y) + 0x32);
            self.cat.dangling = if hangs != 0 {
                self.cat.x &= 0xFFFC;
                DanglingState::Flying
            } else {
                DanglingState::Normal
            };
            if self.room == RoomId::SwissCheeseRoom {
                // CS:1787: which hole of the cheese the cat is at.
                if let Some(hole) = (i - 1).checked_sub(0x27)
                    && hole < 0x10
                {
                    self.swiss_event_index = hole as u32 + 1;
                }
            }
            return true;
        }
    }

    /// CS:1020
    fn select_cat_sprite_frame(&mut self) -> u16 {
        // dir-change → reset speed to 2
        if self.cat.horiz_dir != self.cat.d_horiz_dir {
            self.cat.set_speed(2); // DS:0572
        }

        // ramp speed up to 8 using vert_accum/4 divider
        if self.cat.speed() < 8 {
            self.cat.vert_accum = self.cat.vert_accum.wrapping_sub(1); // DS:0577

            if (self.cat.vert_accum & 0b11) == 0 {
                self.cat.set_speed(self.cat.speed() + 1);
            }
        }

        let mut idx = self.cat.walk_phase() as u16; // DS:056B
        self.cat.increment_walk_phase();

        ds().peek_16(CAT_WALK_SPRITE_TABLE + idx as usize * 2) // DS:0F7A
    }

    /// INT 10h AH=0Bh BH=0 — background (colour 0) and border colour.
    fn set_border_color(&self, gc: &mut CGAEmulator, color: u32) {
        gc.set_background((color & 0x0F) as u8);
    }

    /// CS:10DD — the cat is knocked down: it falls, still, into the
    /// alley.
    fn finish_throw_redraw(&mut self, _gc: &mut CGAEmulator) {
        self.cat.dangling = DanglingState::Normal;
        self.cat.vert_dir = VertDirection::Downward;
        self.cat.leapt_down = false;
        self.animation_control_flag = 2;
        self.cat.vert_step = 1;
        self.cat.vert_accum = 0xFF;
        self.cat.horiz_dir = HorizDirection::Still;
        self.collision = true; // DS:055A
        self.cat.yphase_sprite = MemoryReference::from_mem(0x0FAC, 0x0FB8);
        self.landing_phase_mode = 2;
    }

    /// CS:1166 — the hit: a flash on the cat with a boing for 10 ticks, and
    /// a life lost if the object was thrown at it.
    fn start_throw_fx_audio(&mut self, gc: &mut CGAEmulator) {
        let x = self.cat.x.saturating_sub(0x0C).min(0x10E);
        let offset = compute_offset(x, self.cat.y);
        let desc = BlockDesc::new(0x12, 5);
        let saved = global_back_buffer(desc);
        blit_masked_blend(gc, offset, saved, MemoryReference::from_addr(0x1679, desc));
        gc.set_needs_redraw();

        self.sound_service.play_boing(); // CS:5A1C
        let start = ClockTick::now();
        while u32::from(ClockTick::now().since(start)) < 0x0A {
            thread::sleep(Duration::from_millis(5));
        }
        self.stop_pc_speaker();

        bitblt_blocks(gc, offset, &saved);
        self.no_bg_avail = false;
        if self.throw_controller.spawn_latch() && self.max_lives > 0 {
            self.max_lives -= 1; // DS:1F80
        }
    }

    /// CS:1C67 — screen wipe using current `screen_fill_pattern`.
    fn fun_1c67(&mut self, gc: &mut CGAEmulator) {
        fill_linear_w(gc, 0, 0xFA0, self.screen_fill_pattern);
        fill_linear_w(
            gc,
            SCREEN.plane_offset,
            SCREEN.visible_plane_words,
            self.screen_fill_pattern,
        );
    }

    fn stop_pc_speaker(&mut self) {
        self.sound_service.stop_player();
    }

    fn set_palette_and_bg_colors(&mut self, gc: &mut CGAEmulator) {
        self.set_palette_and_bg_color(gc);
    }

    fn fun_5313(&mut self, gc: &mut CGAEmulator) {
        self.entry_effect.run(
            gc,
            self.cur_difficulty_level as u16,
            &mut self.sound_service,
        );
    }

    /// CS:38B0 — a room was won.
    fn show_room_banner_and_jingle(&mut self, gc: &mut CGAEmulator) {
        self.room_won_bonus(gc);
    }

    /// CS:1D76 — back in the alley from a room: "OOPS!" fades in to a tune.
    /// A cat thrown out of the room loses a life and gets one of the
    /// "OUCH!"-like texts and a sadder tune instead, or, when the dog carried
    /// it out, the dog's own scene.
    fn cupid_room_wipe_intro(&mut self, gc: &mut CGAEmulator) {
        // The modern look: a stinger for the fall, in place of the beeper's
        // tunes.
        self.return_tune_silent = self.effects_heard(gc);
        if self.return_tune_silent {
            self.music.start(crate::sound::theme::Piece::Stinger);
        }
        if self.cached_room == RoomId::CupidLoveRoom {
            self.cupid_fall_back(gc); // CS:6040
            return;
        }
        self.start_return_tune(); // CS:57D5

        let mut text = OOPS_TEXT;
        if self.fishbowl_active_flag {
            let bx = self.return_text_idx;
            self.return_text_idx = self.return_text_idx.wrapping_add(2);
            text = THROWN_OUT_TEXTS.get(usize::from((bx & 6) / 2));
            if self.max_lives > 0 {
                self.max_lives -= 1;
            }
            if self.dog_threw_cat_out && self.cur_difficulty_level != 0 && self.max_lives >= 1 {
                self.dog_carries_cat_out(gc); // CS:5BE0
                self.stop_pc_speaker();
                return;
            }
        }

        // CS:1DC6: fade the text in over 0x1C ticks.
        let mut mask: u16 = 0x8080;
        for counter in (1..=0x1Cu8).rev() {
            // CS:1E17
            let words: Vec<u16> = ds()
                .words(usize::from(text), TEXT_WORDS)
                .iter()
                .map(|w| w & mask)
                .collect();
            memcpy_to_vmem(
                gc,
                TEXT_OFFSET,
                &words,
                TEXT_DESC.height() as u32,
                TEXT_DESC.width(),
            );
            gc.set_needs_redraw();

            self.wait_next_tick_with_tune();

            mask = if counter <= 0x14 {
                TEXT_FLICKER.get(usize::from((counter & 6) / 2))
            } else {
                let al = ((mask as u8) >> 1) | 0x80;
                u16::from_le_bytes([al, al])
            };
        }
        self.stop_pc_speaker();
    }

    /// CS:57D5
    fn start_return_tune(&mut self) {
        self.return_tune_idx = 0;
        self.return_tune_tick = ClockTick::now();
    }

    /// CS:57E4 — play the next note of the return tune every 2 ticks.
    fn step_return_tune(&mut self) {
        if self.return_tune_silent || !self.sound_service.player_enabled() {
            return;
        }
        let now = ClockTick::now();
        if u32::from(now.since(self.return_tune_tick)) < 2 {
            return;
        }
        self.return_tune_tick = now;
        let i = self.return_tune_idx;
        self.return_tune_idx += 1;
        let divisor = if self.fishbowl_active_flag {
            let d = THROWN_OUT_TUNE.get(i);
            if d == 0 {
                self.stop_pc_speaker();
                return;
            }
            d
        } else {
            RETURN_TUNE.get(i)
        };
        self.sound_service.play_divisor(Divisor(divisor.into()));
    }

    /// Wait for the next clock tick, keeping the return tune going.
    fn wait_next_tick_with_tune(&mut self) {
        let start = ClockTick::now();
        loop {
            self.step_return_tune();
            if ClockTick::now() != start {
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// CS:5BE0 — the bulldog calls "HERE KITTY KITTY KITTY".
    fn dog_carries_cat_out(&mut self, gc: &mut CGAEmulator) {
        let mut tick = ClockTick::now();
        let mut frame: usize = 0;
        loop {
            let bx = frame;
            frame += 2;
            let sprite = DOG_OUT_FRAMES.get((bx & 2) / 2);
            bitblt_blocks(
                gc,
                0x0A74,
                &MemoryReference::from_addr(sprite, BlockDesc::new(0x44, 4)),
            );
            loop {
                self.step_return_tune();
                let now = ClockTick::now();
                if u32::from(now.since(tick)) >= 4 {
                    tick = now;
                    break;
                }
                thread::sleep(Duration::from_millis(2));
            }
            if frame == 4 {
                bitblt_blocks(
                    gc,
                    0x0668,
                    &MemoryReference::from_addr(0x5F68, BlockDesc::new(0x10, 4)),
                );
            }
            if (8..14).contains(&frame) {
                let dest = DOG_OUT_KITTY.get((frame - 8) / 2);
                bitblt_blocks(
                    gc,
                    usize::from(dest),
                    &MemoryReference::from_addr(0x5FE8, BlockDesc::new(0x15, 6)),
                );
            }
            if frame >= 0x10 {
                break;
            }
        }
        self.stop_pc_speaker();
    }

    // Drawing the updated sprite happens next...
    fn plot_num_lives(&mut self, gc: &mut CGAEmulator) {
        if self.max_lives == self.num_lives {
            return;
        }
        self.num_lives = self.max_lives;

        let lives_digit = self.num_lives as u16 * 0x10;
        bitblt_blocks(
            gc,
            NUM_LIVES_OFFSET,
            &MemoryReference::from_addr(NUMBER_FONT_BASE + lives_digit, BlockDesc::new(8, 1)),
        );
    }

    fn plot_score_digits(&self, gc: &mut CGAEmulator, dest: usize, source: &[u8]) {
        assert_eq!(source.len(), 7);

        let mut dest = dest;

        for (counter, bl) in source.iter().enumerate() {
            let idx = *bl as u16 * 0x10;
            bitblt_blocks(
                gc,
                dest,
                &MemoryReference::from_addr(NUMBER_FONT_BASE + idx, BlockDesc::new(8, 1)),
            );
            dest += 2;

            if counter == 2 {
                dest += 2;
            }
        }
    }

    #[inline]
    fn plot_high_score(&self, gc: &mut CGAEmulator) {
        self.plot_score_digits(gc, SCORE_OFFSET_LEFT, &self.high_score);
    }

    #[inline]
    fn plot_score(&self, gc: &mut CGAEmulator) {
        self.plot_score_digits(gc, SCORE_OFFSET_RIGHT, &self.player_score);
    }

    // CS:2706
    fn add_score(&mut self, gc: &mut CGAEmulator, delta: u16) {
        let mut carry: u32 = delta as u32;
        for digit in self.player_score.iter_mut().rev() {
            let sum = (*digit as u32) + carry;
            *digit = (sum % 10) as u8;
            carry = sum / 10;
            if carry == 0 {
                break;
            }
        }

        self.plot_score(gc);
    }

    #[inline]
    fn apply_clothesline_score(&mut self, gc: &mut CGAEmulator) {
        if let Some(delta) = self.clotheslines.take_pending_score() {
            self.add_score(gc, delta);
            // Mirror CS:2659: play two short notes when a clothesline mouse is caught.
            self.catch_sound(gc, SCORE_DIVISORS[0], SCORE_DIVISORS[1]);
        }
    }

    // CS:2A00
    fn plot_main_room(&mut self, gc: &mut CGAEmulator) {
        fill_linear_w(gc, 0, 0xFA0, 0xAAAA);
        fill_linear_w(gc, SCREEN.plane_offset, SCREEN.visible_plane_words, 0xAAAA);

        self.plot_fence(gc);
        self.plot_graffitti(gc, 0);
        self.plot_graffitti_letters(gc);
        self.plot_bins(gc, self.cur_difficulty_level);
        self.plot_all_windows(gc);

        self.clotheslines.plot(gc, self.cur_difficulty_level);
    }

    #[inline]
    /// CS:26DA — a new game starts from a score of 0.
    fn reset_score(&mut self) {
        self.player_score.fill(0);
    }

    fn set_palette_and_bg_color(&mut self, gc: &mut CGAEmulator) {
        let palette_index = match self.room {
            RoomId::MainOutside
            | RoomId::FishbowlRoom
            | RoomId::FishbowlPool
            | RoomId::SpiderLibraryRoom
            | RoomId::SleepingDogsRoom => 0,
            RoomId::SwissCheeseRoom | RoomId::BirdCageRoom | RoomId::CupidLoveRoom => 1,
            _ => {
                warn!("Unknown room palette; defaulting to 0");
                0
            }
        };
        gc.set_palette(palette_index);
        gc.set_background(0); // CS:1D5A: background/border black
    }

    fn show_pause_overlay(&mut self, gc: &mut CGAEmulator, kbd: &KeyboardHandler) {
        info!("Showing pause overlay");
        self.sound_service.stop_player();

        self.time_of_day = ClockTick::now();

        let pause_back = global_back_buffer(PAUSE_BLOCK_DESC);
        save_background_slot(gc, &pause_back, PAUSE_BLOCK_DESC, PAUSE_BLOCK_OFF);

        gc.set_cursor(11, 5);
        gc.print_string(ds().c_str(S_PAWS_GAME));

        gc.set_cursor(12, 5);
        gc.print_string(ds().c_str(S_PRESS_ANY_KEY));

        kbd.wait_for_any_keypress();

        restore_background_slot(gc, &pause_back, PAUSE_BLOCK_DESC, PAUSE_BLOCK_OFF);

        // Still need to understand
        // ClockTick::restore(saved_time);

        self.flags.esc_last_presscount = kbd.save_keypress_counter();
    }

    /// CS:1338
    fn handle_keys(&mut self, gc: &mut CGAEmulator, kbd: &KeyboardHandler) -> bool {
        if kbd.new_key_since_snapshot() {
            let counter = kbd.save_keypress_counter();
            let keys: Vec<bool> = kbd.check_keys();

            if keys[KeyIdx::Esc.as_index()] {
                // ESC pressed
                if counter != self.flags.esc_last_presscount {
                    self.show_pause_overlay(gc, kbd);
                }
                return false;
            }

            if keys[KeyIdx::Ctrl.as_index()] {
                if keys[KeyIdx::LivesCheat9.as_index()] {
                    self.max_lives = 9;
                } else if keys[KeyIdx::YConfirm.as_index()] {
                    return true;
                } else if keys[KeyIdx::MenuReturn.as_index()] {
                    debug!("Return to config screen key pressed");

                    self.flags.return_to_config_screen = true;
                } else if keys[KeyIdx::Restart.as_index()] {
                    debug!("Restart key pressed");

                    self.flags.room_exit_immediate = true;
                } else if keys[KeyIdx::SoundToggle.as_index()] {
                    // DS:0000 enable_sound
                    let new_state = !self.sound_service.player_enabled();
                    self.sound_service.set_player_enabled(new_state);

                    debug!("Sound toggle key pressed; new state: {}", new_state);
                    if !new_state {
                        self.disable_sound();
                    } else {
                        self.enable_sound();
                    }
                }
            }
        }

        false
    }

    /// CS:07a1
    fn initialize_state(&mut self, gc: &mut CGAEmulator) {
        // starting position per room
        let (start_x, start_y) = if self.room == RoomId::MainOutside {
            (self.main_screen_initial_x, self.main_screen_initial_y)
        } else {
            let r: usize = self.room.into();

            (
                ds().peek_16(ROOM_INITIAL_X + 2 * r) as u32,
                ds()[ROOM_INITIAL_Y + r] as u32,
            )
        };

        self.cat.x = start_x;
        self.cat.y = start_y;
        self.cat.set_y_phase(start_y + 50);
        self.cat.cur_offset = compute_offset(self.cat.x, self.cat.y);

        // seed standing/phase resources
        self.cat.yphase_sprite =
            MemoryReference::from_mem(INITIAL_CAT_SPRITE_PTR, INITIAL_CAT_SPRITE_IDX);
        self.cat.back_buffer_desc = self.cat.sprite.desc();

        save_background_slot(
            gc,
            &self.cat.back_buffer,
            self.cat.back_buffer_desc,
            self.cat.cur_offset,
        );

        self.cat.vert_dir = VertDirection::Downward; // +1
        self.cat.leapt_down = false;
        self.cat.horiz_dir = HorizDirection::Still;
        self.animation_control_flag = 0x01;
        self.cat.vert_step = 64;

        let control_state = if self.room == RoomId::CupidLoveRoom {
            0
        } else {
            10
        };
        self.cat.set_control_state(control_state);

        self.landing_phase_mode = 0; // DS:0550
        self.cat.dangling = DanglingState::Normal;
        self.collision = false;
        self.no_bg_avail = false;
        self.desired_horiz_dir = Direction::Still;
        self.desired_vert_dir = VertDirection::Still;
        self.cupid_event_trigger = false;
        self.animation_state_flag = false;
        self.fishbowl_active_flag = false; // DS:0552
        self.dog_threw_cat_out = false;
        self.fishbowl_dive_flag = false; // DS:0554
        self.pool_cupid_gate_flag = false; // DS:0553
        self.sound_service.set_enabled(false); // u8, DS:127c

        self.reset_timers();

        if self.room == RoomId::FishbowlPool {
            self.animation_control_flag = 16;
            self.frame_timer = ClockTick::new(16);
            self.fishbowl_anchor_tick = ClockTick::now(); // DS:05F1
            self.reaction_pose_active = false; // DS:05F3
            self.pool_sink_target_y = 5; // DS:05F4
            self.spool_loop_counter_mod6 = 1; // DS:05F5
            self.meows_called = 0;
            self.meow_ends = None;
        }
    }

    // CS:1bf0
    pub fn scene_entry_transition(&mut self, gc: &mut CGAEmulator) {
        self.set_border_color(gc, 0); // CS:1BF0: background black
        gc.framebuffer_ref().set_pool(None);

        if self.cached_room == RoomId::CupidLoveRoom && self.pool_cupid_gate_flag {
            self.cupid_won(gc); // CS:528B
            self.cat.x = 152;
            self.cat.y = 95;
        }

        self.screen_fill_pattern = 0x0000; // DS:1839
        self.fun_1c67(gc);
        self.stop_pc_speaker();
        self.set_palette_and_bg_colors(gc);

        if self.room == RoomId::MainOutside {
            if std::mem::take(&mut self.debug_bonus) {
                self.preview_bonus(gc);
            } else if self.pool_cupid_gate_flag {
                if self.cached_room == RoomId::CupidLoveRoom {
                    self.fun_5313(gc);
                } else {
                    self.show_room_banner_and_jingle(gc);
                }
            } else {
                self.cupid_room_wipe_intro(gc);
            }
        }

        self.screen_fill_pattern =
            if self.room == RoomId::CupidLoveRoom || self.room == RoomId::FishbowlPool {
                0x5555
            } else {
                0xAAAA
            };
        self.fun_1c67(gc);
        self.stop_pc_speaker();
    }
}

// ex:set ts=4 sw=4 et:
