//! The Swiss cheese room (scene 4): the mice and the cat's dives through the
//! holes. The room's state and drawing are in `rooms::swiss_cheese`.

use super::*;
use crate::rooms::swiss_cheese::{
    CAUGHT_DESC, CAUGHT_MOUSE, HOLE_X, HOLE_Y, MICE, MOUSE_SHYNESS, dive_frame, hole_offset,
    mouse_offset,
};

impl AlleyCat {
    /// CS:3E90 — with Alt, at a hole, the cat dives in and comes out of the
    /// hole paired with it, a frame per tick.
    pub(super) fn swiss_dive_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if self.swiss_event_timer != 0 {
            if now == self.cheese.dive_tick {
                return;
            }
        } else {
            if self.animation_state_flag || !self.action_pressed || self.swiss_event_index == 0 {
                return;
            }
            // CS:4065: not with the broom on the cat.
            let bounds = Bounds {
                right: 0x10,
                left: 0x18,
                up: 0x1E,
                down: 0x0E,
            };
            if self.broom.collision_with_bounds(&self.cat, bounds) {
                return;
            }
            if now.wrapping_sub(self.cheese.dive_rest) < 0x0C {
                return;
            }
            self.cheese.dive_rest = now;

            self.cat.dangling = DanglingState::Normal;
            let from = self.swiss_event_index as usize - 1;
            let to = usize::from(self.cheese.pairs[from]);
            self.cheese.dive_from = from;
            self.cheese.dive_to = to;
            self.cheese.dive_y = HOLE_Y.get(to);
            self.cheese.dive_x = u32::from(HOLE_X.get(to)) + 8;
            self.cat.restore_background(gc);
            self.swiss_event_timer = 0x0E;
            self.action_pressed = false; // DS:069A = 0x10
        }

        // CS:3F35
        if !self.dog.on_screen {
            self.broom.hide(gc);
        }
        self.swiss_event_timer -= 2;
        let step = self.swiss_event_timer as u8;
        let hole = if step >= 8 {
            self.cheese.dive_from
        } else {
            self.cat.y = u32::from(self.cheese.dive_y);
            self.cat.set_y_phase(self.cat.y + 0x32);
            self.cat.x = self.cheese.dive_x;
            self.cheese.dive_to
        };
        // Noted first, so the modern look never shows the picture itself.
        let block = |hole| crate::scene::rect_at(hole_offset(hole), 16, 16);
        gc.framebuffer_ref().cat_diving(Some(crate::scene::Dive {
            from: block(self.cheese.dive_from),
            to: block(self.cheese.dive_to),
            step,
        }));
        bitblt_blocks(gc, hole_offset(hole), &dive_frame(hole, step));
        if !self.dog.on_screen {
            self.broom.show(gc);
        }
        self.cheese.dive_tick = now;
        if self.swiss_event_timer == 0 {
            gc.framebuffer_ref().cat_diving(None);
            // CS:1112
            self.cat.cur_offset = compute_offset(self.cat.x, self.cat.y);
            self.cat.save_background(gc);
        }
    }

    /// CS:40C2 — move the mice, a couple per tick.
    pub(super) fn swiss_mice_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if now == self.cheese.tick {
            return;
        }
        self.cheese.current += 1;
        if self.cheese.current >= MICE {
            self.cheese.current = 0;
        }
        if self.cheese.current != 3 {
            self.cheese.tick = now;
        }
        let i = self.cheese.current;
        if self.cheese.mice[i].caught {
            return;
        }

        if !self.mouse_touches_cat(i) {
            if self.mouse_touches_broom(i) {
                return;
            }
            if self.cheese.mice[i].timer == 0 {
                self.cheese
                    .pick_hole(i, self.cat.x, self.cat.y, &mut random);
                self.cheese.mice[i].timer = (random() as u8 & 7) + 0x14;
            }
            self.cheese.mice[i].timer -= 1;
            if !self.mouse_touches_cat(i) {
                self.mouse_moves(gc, i);
                return;
            }
        }

        // CS:4124: caught, if it is out of its hole.
        let m = &self.cheese.mice[i];
        if m.hidden || m.timer >= 0x14 {
            return;
        }
        self.cat.restore_background(gc);
        self.cheese.mice[i].restore(gc, i);
        self.cheese.mice[i].caught = true;
        self.cat.save_background(gc);
        self.cat.dangling = DanglingState::Normal;
        self.cheese.left -= 1;
        if self.cheese.left == 0 {
            self.pool_cupid_gate_flag = true; // DS:0553: room won
        }
        let shown = usize::from(MICE as u8 - self.cheese.left);
        plot_cat_and_bg(
            gc,
            0x51 + shown * 4,
            global_back_buffer(CAUGHT_DESC),
            MemoryReference::from_addr(CAUGHT_MOUSE, CAUGHT_DESC),
        );
        gc.framebuffer_ref()
            .mouse_caught(crate::scene::rect_at(0x51 + shown * 4, 16, 12));
        gc.set_needs_redraw();
        self.sound_service
            .play_two_notes(Divisor(0x03E8), Divisor(0x02EE));
    }

    /// CS:4181 — the mouse peeks out, looks around and hides again, sooner
    /// when the cat is near.
    fn mouse_moves(&mut self, gc: &mut CGAEmulator, i: usize) {
        self.cheese.mice[i].go_to_hole();
        let shy = u32::from(MOUSE_SHYNESS.get(self.cur_difficulty_level));
        if self.cheese.near(i, self.cat.x, self.cat.y, shy) {
            let m = &mut self.cheese.mice[i];
            if m.timer >= 2 {
                if m.timer <= 0x11 {
                    m.timer = 1;
                } else if m.timer < 0x14 {
                    m.timer = 0;
                }
            }
        }
        let picture = self.cheese.mice[i].picture();
        let offset = mouse_offset(&self.cheese.mice[i]);
        self.cheese.mice[i].restore(gc, i);
        if self.mouse_touches_broom(i) {
            return;
        }
        match picture {
            None => self.cheese.mice[i].hidden = true,
            Some(sprite) => self.cheese.mice[i].draw(gc, i, offset, sprite),
        }
    }

    fn mouse_point(&self, i: usize) -> Point {
        let m = &self.cheese.mice[i];
        Point {
            x: m.x,
            y: u32::from(m.y),
        }
    }

    /// CS:42DB
    fn mouse_touches_cat(&self, i: usize) -> bool {
        let bounds = Bounds {
            right: 0x10,
            left: 0x18,
            up: 0x0C,
            down: 0x0E,
        };
        self.mouse_point(i).collision_with_bounds(&self.cat, bounds)
    }

    /// CS:42FC
    fn mouse_touches_broom(&self, i: usize) -> bool {
        let bounds = Bounds {
            right: 0x10,
            left: 0x10,
            up: 0x0C,
            down: 0x1E,
        };
        self.mouse_point(i)
            .collision_with_bounds(&self.broom, bounds)
    }
}
