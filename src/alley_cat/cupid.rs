//! Cupid's room (scene 7): the gameplay that touches the cat, the score and
//! the screen. The room's state and drawing are in `rooms::cupid_love`.

use super::*;
use crate::game_data::ByteTable;
use crate::rooms::cupid_love::{BLOCKS, Creature, FLOOR_Y, FLOORS};
use crate::sound_service::SoundService;

/// DS:45BF — per difficulty, chance (out of 256) a creature goes after the
/// cat on a step.
const CREATURE_CHASE_CHANCE: ByteTable = ByteTable(0x45BF);
/// DS:45C7 — per difficulty, ticks a creature stays away after eating a block.
const CREATURE_AWAY_TICKS: WordTable = WordTable(0x45C7);
/// The cat waiting on the top floor.
const TOP_FLOOR: usize = 6;
/// DS:5934 — the love tune.
const LOVE_TUNE: WordTable = WordTable(0x5934);
/// DS:4D6F / DS:4D7F — which way each of the eight hearts flies: 0 not,
/// 1 right or down, anything else left or up.
const HEART_DX: WordTable = WordTable(0x4D6F);
const HEART_DY: WordTable = WordTable(0x4D7F);

impl AlleyCat {
    /// CS:0269..027B — enter Cupid's room.
    pub(super) fn cupid_room_init(&mut self, gc: &mut CGAEmulator) {
        self.scene_entry_transition(gc); // CS:1BF0
        // CS:30A2: at least one block.
        if self.room_build_gate_rows == 0 {
            self.room_build_gate_rows = 1;
        }
        let blocks = self.room_build_gate_rows as usize;
        self.cupid.draw(gc, blocks, random); // CS:300F
        self.initialize_state(gc); // CS:07A1
        self.dog.reset(); // CS:1E40
        self.broom.reset(); // CS:3405
        self.cupid.arrow.active = false; // CS:6100
        self.cupid.init_creatures(ClockTick::now().into(), random); // CS:4F59
        self.some_sound_related_init(); // CS:58BD
    }

    /// CS:028A..0293 — one step of the room.
    pub(super) fn cupid_room_tick(&mut self, gc: &mut CGAEmulator) {
        self.cupid_arrow_tick(gc); // CS:6106
        self.cupid_pick_up_block(gc); // CS:2F66
        self.cupid_drop_block(gc); // CS:2E60
        self.cupid_creatures_tick(gc); // CS:4C10
    }

    /// Restore the cat's background and the arrow before drawing under them.
    fn cupid_lift_cat_and_arrow(&mut self, gc: &mut CGAEmulator) {
        self.cat.restore_background(gc); // CS:11E3
        if self.cupid.arrow.active {
            self.cupid.arrow.restore(gc); // CS:622B
        }
    }

    /// Redraw the arrow and the cat after drawing under them.
    fn cupid_put_back_arrow_and_cat(&mut self, gc: &mut CGAEmulator) {
        if self.cupid.arrow.active {
            self.cupid.arrow.draw(gc); // CS:61FA
        }
        save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail); // CS:1145
    }

    /// CS:62A6 — does the arrow hit the cat? It knocks the cat down.
    fn cupid_arrow_hits_cat(&mut self) -> bool {
        if !self.cupid.arrow.active {
            return false;
        }
        let arrow = Point {
            x: self.cupid.arrow.x,
            y: u32::from(self.cupid.arrow.y),
        };
        let bounds = Bounds {
            right: 0x10,
            left: 0x18,
            up: 0x08,
            down: 0x0E,
        };
        if !arrow.collision_with_bounds(&self.cat, bounds) {
            return false;
        }
        self.cat.vert_dir = VertDirection::Downward;
        self.animation_control_flag = 2;
        self.cat.vert_step = 0x20;
        self.cat.set_control_state(8);
        self.sound_service
            .play_two_notes(Divisor(0x091D), Divisor(0x0CE4));
        true
    }

    /// CS:6106 — move Cupid's arrow once per tick, launching a new one when
    /// none is flying.
    fn cupid_arrow_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if now == self.cupid.arrow.tick {
            return;
        }
        self.cupid.arrow.tick = now;

        if self.cupid_arrow_hits_cat() {
            self.cat.restore_background(gc);
            self.cupid.arrow.restore(gc);
            save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
            self.cupid.arrow.active = false;
            return;
        }

        if !self.cupid.arrow.active {
            self.cupid.arrow.launch(random);
        }

        // CS:619E
        let arrow = &mut self.cupid.arrow;
        if arrow.frame < 0xA0 {
            arrow.frame += 4;
        }
        arrow.y = arrow.y.wrapping_add(2);
        let gone = if arrow.y > 0xBF {
            true
        } else if arrow.dir == 1 {
            arrow.x += 5;
            arrow.x >= 0x12C
        } else {
            match arrow.x.checked_sub(5) {
                Some(x) => {
                    arrow.x = x;
                    false
                }
                None => true,
            }
        };
        if gone {
            arrow.active = false;
            arrow.restore(gc);
            return;
        }

        arrow.offset = compute_offset(arrow.x, u32::from(arrow.y));
        if self.cupid_arrow_hits_cat() {
            self.cupid.arrow.active = false;
            self.cupid.arrow.restore(gc);
            return;
        }
        self.cupid.arrow_flips_tile(gc); // CS:6245
        self.cupid.arrow.restore(gc);
        self.cupid.arrow.draw(gc);
    }

    /// CS:2F66 — once per tick, the cat picks up a block it touches.
    fn cupid_pick_up_block(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if now == self.cupid.pickup_tick {
            return;
        }
        self.cupid.pickup_tick = now;
        if self.cupid.carrying.is_some() {
            self.cupid.last_dropped = None; // CS:2FAC
            return;
        }

        let bounds = Bounds {
            right: 0x18,
            left: 0x18,
            up: 0x0F,
            down: 0x0E,
        };
        let touched = (0..BLOCKS).rev().find(|&i| {
            self.cupid.block_present[i]
                && Point {
                    x: self.cupid.block_x[i],
                    y: u32::from(self.cupid.block_y[i]),
                }
                .collision_with_bounds(&self.cat, bounds)
        });
        let Some(i) = touched else {
            self.cupid.last_dropped = None;
            return;
        };
        if self.cupid.last_dropped == Some(i) {
            return; // the one just put down
        }

        self.cupid_lift_cat_and_arrow(gc);
        self.cupid.block_present[i] = false;
        self.cupid.carrying = Some(i);
        self.cupid.draw_block(gc, i, false);
        self.cupid_put_back_arrow_and_cat(gc);
        self.set_border_color(gc, 1);
        self.sound_service
            .play_two_notes(Divisor(0x03E8), Divisor(0x0349));
    }

    /// CS:2E60 — with Alt, put the block down on the floor nearest the cat,
    /// unless another block is in the way.
    fn cupid_drop_block(&mut self, gc: &mut CGAEmulator) {
        let Some(i) = self.cupid.carrying else {
            return;
        };
        if !self.action_pressed {
            return;
        }

        // CS:2E7A: the nearest floor (the lowest one on a tie).
        let cat_y = self.cat.y as u8;
        let mut best = (u8::MAX, None);
        for floor in (0..FLOORS).rev() {
            let row = FLOOR_Y.get(floor);
            let dist = if cat_y >= row {
                cat_y - row
            } else {
                !(cat_y.wrapping_sub(row))
            };
            if dist <= best.0 {
                best = (dist, Some(floor));
            }
        }
        let floor = best.1.unwrap_or(0);
        let y = FLOOR_Y.get(floor);
        let x = self.cat.x.min(0x107) & 0xFFC;
        self.cupid.block_y[i] = y;
        self.cupid.block_x[i] = x;

        let bounds = Bounds {
            right: 0x18,
            left: 0x18,
            up: 0x0F,
            down: 0x0F,
        };
        let here = Point { x, y: u32::from(y) };
        let blocked = (0..BLOCKS).rev().any(|j| {
            j != i
                && self.cupid.block_present[j]
                && Point {
                    x: self.cupid.block_x[j],
                    y: u32::from(self.cupid.block_y[j]),
                }
                .collision_with_bounds(&here, bounds)
        });
        if blocked {
            return;
        }

        self.cupid_lift_cat_and_arrow(gc);
        self.cupid.last_dropped = Some(i);
        self.cupid.block_present[i] = true;
        self.cupid.draw_block(gc, i, true);
        self.cupid.carrying = None;
        self.set_border_color(gc, 0);
        self.cupid_creatures_see_block(gc); // CS:4E3E
        self.cupid_put_back_arrow_and_cat(gc);
        self.sound_service
            .play_two_notes(Divisor(0x03E8), Divisor(0x04A5));
    }

    /// CS:4E3E — a block was put down: any creature around that touches it
    /// eats it.
    fn cupid_creatures_see_block(&mut self, gc: &mut CGAEmulator) {
        self.cupid.from_drop = true;
        for i in 0..FLOORS {
            if self.cupid.creatures[i].away_since == 0 {
                self.cupid_creature_eats_block(gc, i);
            }
        }
    }

    /// CS:4E75 — creature `i` eats a block it touches, and goes away (the
    /// one on the top floor stays).
    fn cupid_creature_eats_block(&mut self, gc: &mut CGAEmulator, i: usize) {
        let c = self.cupid.creatures[i];
        let bounds = Bounds {
            right: 0x18,
            left: 0x18,
            up: 0x0F,
            down: 0x0C,
        };
        let creature = Point {
            x: c.x,
            y: u32::from(c.y),
        };
        let Some(b) = (0..BLOCKS).rev().find(|&b| {
            self.cupid.block_present[b]
                && Point {
                    x: self.cupid.block_x[b],
                    y: u32::from(self.cupid.block_y[b]),
                }
                .collision_with_bounds(&creature, bounds)
        }) else {
            return;
        };

        if !self.cupid.from_drop {
            self.cupid_lift_cat_and_arrow(gc);
        }
        self.cupid.creatures[i].erase(gc);
        self.cupid.block_present[b] = false;
        self.cupid.draw_block(gc, b, false);
        if !self.cupid.from_drop {
            self.cupid_put_back_arrow_and_cat(gc);
        }
        let now: u16 = ClockTick::now().into();
        self.cupid.creatures[i].away_since = if i == TOP_FLOOR {
            0
        } else if now == 0 {
            0xFFFF
        } else {
            now
        };
    }

    /// CS:4DD0 — does the creature touch the cat? The one on the top floor
    /// means the room is won; the others knock the cat down.
    fn cupid_creature_meets_cat(&mut self, gc: &mut CGAEmulator, i: usize) -> bool {
        let c = self.cupid.creatures[i];
        let bounds = Bounds {
            right: 0x18,
            left: 0x18,
            up: 0x0E,
            down: 0x0C,
        };
        let cat = Point {
            x: self.cat.x,
            y: self.cat.y,
        };
        let creature = Point {
            x: c.x,
            y: u32::from(c.y),
        };
        if !cat.collision_with_bounds(&creature, bounds) {
            return false;
        }
        if i == TOP_FLOOR {
            self.pool_cupid_gate_flag = true; // DS:0553
            self.cat.restore_background(gc);
            self.cupid.creatures[i].erase(gc);
            return true;
        }
        self.cat.restore_background(gc);
        self.cupid.creatures[i].erase(gc);
        save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
        self.cat.set_control_state(4);
        self.cat.vert_dir = VertDirection::Downward;
        self.animation_control_flag = 4;
        self.cat.vert_step = 8;
        let c = &mut self.cupid.creatures[i];
        c.knocked = 4;
        c.dir = if c.x > self.cat.x { 1 } else { -1 };
        self.sound_service
            .play_two_notes(Divisor(0x0CE4), Divisor(0x123B));
        true
    }

    /// CS:502D — the creature is in the arrow's way.
    fn cupid_arrow_blocks(&self, c: &Creature) -> bool {
        if !self.cupid.arrow.active {
            return false;
        }
        let arrow = Point {
            x: self.cupid.arrow.x,
            y: u32::from(self.cupid.arrow.y),
        };
        let bounds = Bounds {
            right: 0x10,
            left: 0x18,
            up: 0x08,
            down: 0x0C,
        };
        arrow.collision_with_bounds(
            &Point {
                x: c.x,
                y: u32::from(c.y),
            },
            bounds,
        )
    }

    /// CS:4C10 — move the creatures, a few per tick.
    fn cupid_creatures_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if now == self.cupid.creature_tick {
            return;
        }
        self.cupid.current += 1;
        if self.cupid.current >= FLOORS {
            self.cupid.current = 0;
        }
        if matches!(self.cupid.current, 0 | 1 | 4) {
            self.cupid.creature_tick = now;
        }
        let i = self.cupid.current;
        // CS:4C3C: work on a copy, stored back at CS:4FBB.
        let mut c = self.cupid.creatures[i];
        if self.cupid_arrow_blocks(&c) {
            return;
        }

        if c.away_since != 0 {
            // CS:4C4C: come back after a while, on the side away from the cat.
            let mut wait = CREATURE_AWAY_TICKS.get(self.cur_difficulty_level);
            if i == 0 {
                wait <<= 1;
            }
            if now.wrapping_sub(c.away_since) < wait {
                return;
            }
            c.away_since = 0;
            c.nothing_drawn = true;
            c.x = if self.cat.x > 0xA0 { 0x24 } else { 0x108 };
            c.dir = 0;
        }

        self.cupid.creatures[i] = c;
        if self.cupid_creature_meets_cat(gc, i) {
            return;
        }
        let mut c = self.cupid.creatures[i];

        if c.knocked != 0 {
            // CS:4CA0: after knocking the cat, back off, then turn round.
            c.knocked -= 1;
            if c.knocked == 0 {
                c.dir = if c.dir == -1 { 1 } else { -1 };
            }
        } else if c.y <= self.cat.y as u8 {
            // CS:4CC1: go after the cat, now and then; the one on top runs
            // away until the cat is near the top.
            let top = i == TOP_FLOOR;
            let chase = (top && (self.cat.y as u8) < 0x28)
                || (random() as u8) <= CREATURE_CHASE_CHANCE.get(self.cur_difficulty_level);
            if chase {
                let me = c.x & 0xFF8;
                let cat = self.cat.x & 0xFF8;
                let mut dir = if me == cat {
                    0
                } else if me < cat {
                    1
                } else {
                    -1
                };
                if top && (self.cat.y as u8) >= 0x28 {
                    dir = if dir == -1 { 1 } else { -1 };
                }
                c.dir = dir;
            }
        }

        // CS:4D14
        let speed = if c.knocked != 0 { 4 } else { 8 };
        match c.dir {
            0 => {
                if (random() as u8) <= 0x10 {
                    c.dir = if random() & 1 != 0 { 1 } else { -1 };
                }
            }
            1 => {
                c.x += speed;
                if c.x >= 0x10B {
                    c.x = 0x10A;
                    c.dir = -1;
                    c.knocked = 0;
                }
                c.anim = (c.anim + 2) % 0x0C;
                c.maybe_stop();
            }
            _ => {
                match c.x.checked_sub(speed) {
                    Some(x) if x > 0x24 => c.x = x,
                    _ => {
                        c.x = 0x25;
                        c.dir = 1;
                        c.knocked = 0;
                    }
                }
                c.anim = (c.anim + 2) % 0x0C;
                c.maybe_stop();
            }
        }

        // CS:4DA1
        let offset = compute_offset(c.x, u32::from(c.y));
        if self.cupid_arrow_blocks(&c) {
            return;
        }
        self.cupid.creatures[i] = c;
        if self.cupid_creature_meets_cat(gc, i) {
            return;
        }
        self.cupid.creatures[i].erase(gc);
        self.cupid.creatures[i].draw(gc, offset);
        self.cupid.from_drop = false;
        self.cupid_creature_eats_block(gc, i);
    }

    /// CS:30FA — the cat lands on a floor of Cupid's room only on a solid
    /// tile.
    pub(super) fn cupid_cat_lands(&mut self) -> bool {
        let Some(y) = self.cupid.floor_under(self.cat.x, self.cat.y) else {
            return false;
        };
        self.cat.y = y;
        self.cat.set_y_phase(y + 0x32);
        true
    }

    /// CS:528B — Cupid's room won: the love scene, then an extra life (up
    /// to 9), the next level, and the gifts start over.
    pub(super) fn cupid_won(&mut self, gc: &mut CGAEmulator) {
        self.start_love_tune(); // CS:5B54
        // The modern look plays a piano rag once for the scene, and the beeper's
        // tune goes on silently, so the scene lasts as long as it did.
        self.love_tune_silent = self.effects_heard(gc);
        if self.love_tune_silent {
            self.music.start(crate::sound::theme::Piece::Love);
        }
        gc.set_palette(1);
        self.love_scene_descent(gc); // CS:5060
        self.love_scene_hearts(gc); // CS:514A
        // CS:5BBF: let the tune play to its end.
        if self.sound_service.player_enabled() {
            while self.love_tune_pos < 0x7C {
                self.step_love_tune();
                thread::sleep(Duration::from_millis(2));
            }
        }

        if self.max_lives < 9 {
            self.max_lives += 1;
        }
        if self.cur_difficulty_level < 7 {
            self.cur_difficulty_level += 1;
        }
        self.room_build_gate_rows = 0; // DS:0414
        self.level_start_tick = ClockTick::now(); // DS:0412
        self.stop_pc_speaker();
        if self.love_tune_silent {
            self.love_tune_silent = false;
            self.music.stop();
        }
        gc.framebuffer_ref().set_couple(None);
    }

    /// CS:5B54
    fn start_love_tune(&mut self) {
        self.love_tune_pos = 0;
        self.love_tune_tick = ClockTick::now();
    }

    /// CS:5B63 — the next note of the love tune every 2 ticks; a repeated
    /// note is a rest.
    pub(super) fn step_love_tune(&mut self) {
        if !self.sound_service.player_enabled() {
            return;
        }
        let now = ClockTick::now();
        if u32::from(now.since(self.love_tune_tick)) < 2 {
            return;
        }
        self.love_tune_tick = now;
        let mut pos = self.love_tune_pos & 0xFE;
        if pos >= 0x86 {
            pos = 0;
            self.love_tune_pos = 0;
        }
        self.love_tune_pos += 2;
        let note = LOVE_TUNE.get(usize::from(pos / 2));
        let last = std::mem::replace(&mut self.love_tune_last, note);
        if note == last || self.love_tune_silent {
            self.stop_pc_speaker();
        } else {
            self.sound_service.play_divisor(Divisor(note.into()));
        }
    }

    /// Wait `ticks` ticks from `start`, keeping the love tune going.
    fn wait_with_love_tune(&mut self, start: ClockTick, ticks: u32) {
        while u32::from(ClockTick::now().since(start)) < ticks {
            self.step_love_tune();
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// CS:5060 — the two cats come down together toward the middle of the
    /// room; the bonus is shown after the first step.
    fn love_scene_descent(&mut self, gc: &mut CGAEmulator) {
        let x = self.cat.x.min(0x116).saturating_sub(0x10) & 0xFF0;
        self.cat.x = x;
        self.cat.y = 0x14;
        let dist = if x >= 0x80 { x - 0x80 } else { 0x80 - x - 1 };
        let step = (dist >> 3).min(0x0D) + 2;

        let mut wait = 0x0A;
        loop {
            if wait != 0x0A {
                self.step_love_tune();
            }
            let start = ClockTick::now();
            let column = self.cat.x & 0xFF0;
            self.cat.x = match column.cmp(&0x80) {
                std::cmp::Ordering::Equal => column,
                std::cmp::Ordering::Greater => self.cat.x - step,
                std::cmp::Ordering::Less => self.cat.x + step,
            };
            if self.cat.y >= 0x54 {
                return;
            }
            self.cat.y += 8;

            if gc.framebuffer_ref().modern_look() {
                // The modern look draws the couple itself, cuddling.
                gc.framebuffer_ref()
                    .set_couple(Some((self.cat.x + 4, self.cat.y)));
            } else {
                let offset = compute_offset(self.cat.x + 4, self.cat.y);
                let couple = BlockDesc::new(0x20, 7);
                blit_masked_blend(
                    gc,
                    offset,
                    global_back_buffer(couple),
                    MemoryReference::from_addr(0x4B8A, couple),
                );
                bitblt_blocks(
                    gc,
                    offset + 0xF3,
                    &MemoryReference::from_addr(0x4A82, BlockDesc::new(0x0D, 4)),
                );
            }
            gc.set_needs_redraw();

            if wait == 0x0A {
                let heard = self.effects_heard(gc);
                self.love_swoosh(heard); // CS:572E
                self.start_love_tune(); // CS:5B54
            }
            self.wait_with_love_tune(start, wait);
            if wait == 0x0A {
                self.room_won_bonus(gc); // CS:38B0
                self.set_border_color(gc, 0);
            }
            wait = 2;
        }
    }

    /// CS:572E — a swoosh down, down again, then up (`heard`: the modern
    /// look's recording of it, taking as long).
    fn love_swoosh(&mut self, heard: bool) {
        if heard {
            let n = (u32::from(ClockTick::now()) % 2) as u8;
            self.effects
                .play_at(crate::sound::effects::Effect::Swoosh(n), self.cat_pan());
        }
        // CS:576E: a 0x1000-turn LOOP before each note.
        let delay = Duration::from_secs_f32(0x1000 as f32 * 17.0 / CPU_4_77);
        let mut play = |svc: &mut SoundService, d: u32| {
            thread::sleep(delay);
            if !heard {
                svc.play_divisor(Divisor(d));
            }
        };
        let mut d = 0x1F4;
        loop {
            play(&mut self.sound_service, d);
            d -= 0x1E;
            if d <= 0xC8 {
                break;
            }
        }
        d = 0x1F4;
        loop {
            play(&mut self.sound_service, d);
            d -= 0x14;
            if d <= 0x12C {
                break;
            }
        }
        loop {
            play(&mut self.sound_service, d);
            d += 0x1E;
            if d >= 0x320 {
                break;
            }
        }
        self.stop_pc_speaker();
    }

    /// CS:514A — three waves of eight hearts flying out from the couple
    /// until one reaches the edge.
    fn love_scene_hearts(&mut self, gc: &mut CGAEmulator) {
        for wave in 0..3 {
            let p = |table: u16| WordTable(table).get(wave);
            let (dx, dy) = (u32::from(p(0x4DA4)), u32::from(p(0x4DAA)));
            let (start_x, start_y) = (u32::from(p(0x4D98)), u32::from(p(0x4D9E)));
            let (max_x, max_y) = (u32::from(p(0x4DB0)), u32::from(p(0x4DB6)));
            let desc = BlockDesc::from_packed_cx(p(0x4DBC));
            let sprite = MemoryReference::from_addr(p(0x4D92), desc);
            let frame_ticks = u32::from(p(0x4DC2));

            // CS:519B
            let mut x = [start_x; 8];
            let mut y = [start_y; 8];
            for _ in 0..8 {
                self.step_love_tune();
            }
            let mut first = true;
            loop {
                let mut done = 0;
                let start = ClockTick::now();
                for i in (0..8).rev() {
                    self.step_love_tune();
                    if !first || i == 7 {
                        blit_masked_blend(
                            gc,
                            compute_offset(x[i], y[i]),
                            global_back_buffer(desc),
                            sprite,
                        );
                        gc.set_needs_redraw();
                    }
                    // CS:522A
                    match HEART_DX.get(i) {
                        0 => {}
                        1 => {
                            x[i] += dx;
                            if x[i] > max_x {
                                x[i] = max_x;
                                done += 1;
                            }
                        }
                        _ => match x[i].checked_sub(dx) {
                            Some(v) => x[i] = v,
                            None => {
                                x[i] = 0;
                                done += 1;
                            }
                        },
                    }
                    match HEART_DY.get(i) {
                        0 => {}
                        1 => {
                            y[i] += dy;
                            if y[i] > max_y {
                                y[i] = max_y;
                                done += 1;
                            }
                        }
                        _ => match y[i].checked_sub(dy) {
                            Some(v) => y[i] = v,
                            None => {
                                y[i] = 0;
                                done += 1;
                            }
                        },
                    }
                }
                self.wait_with_love_tune(start, frame_ticks);
                first = false;
                if done != 0 {
                    break;
                }
            }
        }
    }

    /// CS:6040 — back in the alley from Cupid's room without winning: the
    /// cat falls down the screen.
    pub(super) fn cupid_fall_back(&mut self, gc: &mut CGAEmulator) {
        const BLANK: [u16; 0x24] = [0; 0x24];
        let fall = MemoryReference::from_addr(0x6E10, BlockDesc::new(0x0C, 3));
        let mut offset: usize = 0x25;
        let mut tick = ClockTick::now();
        loop {
            while !is_in_vertical_retrace() {
                thread::sleep(Duration::from_micros(500));
            }
            memcpy_to_vmem(gc, offset, &BLANK, 0x0C, 3);
            offset += 0x1E0;
            bitblt_blocks(gc, offset, &fall);
            loop {
                let now = ClockTick::now();
                if now != tick {
                    tick = now;
                    break;
                }
                thread::sleep(Duration::from_millis(2));
            }
            if !self.return_tune_silent {
                self.sound_service
                    .play_divisor(Divisor(u32::from((offset >> 1) as u16)));
            }
            if offset >= 0x1A40 {
                break;
            }
        }

        // CS:60AF: landed, with a two-tone wail for 0x12 ticks.
        bitblt_blocks(
            gc,
            offset,
            &MemoryReference::from_addr(0x6E58, BlockDesc::new(0x11, 6)),
        );
        let start = tick;
        let mut last = tick;
        loop {
            let now = ClockTick::now();
            if now != last {
                last = now;
                let divisor = if u16::from(now) & 1 != 0 {
                    0x0B54
                } else {
                    0x0C00
                };
                if !self.return_tune_silent {
                    self.sound_service.play_divisor(Divisor(divisor));
                }
                if u32::from(now.since(start)) >= 0x12 {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
        self.stop_pc_speaker();
    }
}
