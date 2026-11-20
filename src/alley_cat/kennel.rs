//! The sleeping dogs room (scene 6): eating from the bowls and the dogs
//! stirring. The room's state and drawing are in `rooms::sleeping_dogs`.

use super::*;
use crate::rooms::sleeping_dogs::{
    BOWL_X, BOWL_Y, DOG_X, DOG_Y, EATING, EATING_LEFT, SPOTS, STIR_RANGE, STIR_TICKS,
};

/// Distance as the original measures it: NOT, not NEG, when `a < b`.
fn gap(a: u32, b: u32) -> u32 {
    if a >= b { a - b } else { (b - a - 1) & 0xFFFF }
}

impl AlleyCat {
    /// CS:47B0 — the broom reaches the eating cat (and stops there).
    pub(super) fn broom_near_eating_cat(&self) -> bool {
        let cat = Point {
            x: self.cat.x.saturating_sub(8),
            y: u32::from((self.cat.y as u8).wrapping_add(3)),
        };
        let bounds = Bounds {
            right: 0x10,
            left: 0x28,
            up: 0x1E,
            down: 0x0E,
        };
        self.broom.collision_with_bounds(&cat, bounds)
    }

    /// CS:49F9 — stop eating.
    fn kennel_stop_eating(&mut self, gc: &mut CGAEmulator) {
        if self.dogs_event_active_flag {
            self.kennel.erase_eating(gc);
            save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail); // CS:1145
            self.action_pressed = false; // DS:069A = 0x10
        }
        self.dogs_event_active_flag = false;
        self.kennel.eating_hidden = true;
        self.kennel.chew = 0;
        self.kennel.walk_to = 0;
    }

    /// CS:4943 — holding Alt next to a bowl on its step, the cat walks up to
    /// it and eats; emptying the twelfth bowl wins the room.
    pub(super) fn kennel_eat_tick(&mut self, gc: &mut CGAEmulator) {
        if self.dog.carrying() {
            return;
        }
        if self.kennel.walk_to != 0 {
            self.desired_horiz_dir = horiz(self.kennel.walk_to);
            self.desired_vert_dir = VertDirection::Still;
        }
        let now: u16 = ClockTick::now().into();
        if now == self.kennel.tick {
            return;
        }
        self.kennel.tick = now;

        if self.animation_state_flag {
            // CS:4972: a jump ends the meal.
            if self.dogs_event_active_flag {
                self.kennel.erase_eating(gc);
                self.broom.hide(gc);
                self.cat.save_background(gc);
                self.broom.show(gc);
                self.dogs_event_active_flag = false;
                self.kennel.eating_hidden = true;
                self.kennel.walk_to = 0;
            }
            return;
        }
        if !self.action_pressed {
            self.kennel_stop_eating(gc);
            return;
        }

        // CS:499F: the nearest bowl with food on the cat's step.
        let row = (self.cat.y as u8).wrapping_add(8);
        let mut best: Option<(usize, u32, i8)> = None;
        for i in (0..SPOTS).rev() {
            if self.kennel.food[i] == 0 || BOWL_Y.get(i) != row {
                continue;
            }
            let bowl_x = u32::from(BOWL_X.get(i));
            let dist = gap(self.cat.x, bowl_x);
            let dir = if self.cat.x >= bowl_x { -1 } else { 1 };
            if best.is_none_or(|(_, d, _)| dist <= d) {
                best = Some((i, dist, dir));
            }
        }
        let Some((bowl, dist, dir)) = best else {
            self.kennel_stop_eating(gc);
            return;
        };

        if dist >= 4 {
            // CS:4A27: walk up to it.
            if dist <= 8 {
                self.cat.set_speed(4);
            }
            self.desired_horiz_dir = horiz(dir);
            self.cat.horiz_dir = horiz(dir);
            self.kennel.walk_to = dir;
            self.desired_vert_dir = VertDirection::Still;
            self.cat.vert_dir = VertDirection::Still;
            self.kennel_stop_eating(gc);
            return;
        }

        // CS:4A4B: eat.
        self.kennel.walk_to = 0;
        if !self.dogs_event_active_flag {
            self.cat.restore_background(gc);
            self.cat.save_background(gc);
        }
        self.dogs_event_active_flag = true; // DS:44BD
        let (chew, bite) = self.kennel.chew.overflowing_add(0x30);
        self.kennel.chew = chew;
        self.kennel.eating_sprite = EATING.get(bowl);
        let mut x = self.cat.x & 0xFFC;
        if self.kennel.eating_sprite != EATING_LEFT {
            x = (x + 8).min(0x126);
        } else {
            x = x.saturating_sub(8);
        }
        self.kennel.eating_offset =
            compute_offset(x, u32::from((self.cat.y as u8).wrapping_add(3)));
        while !is_in_vertical_retrace() {
            thread::sleep(Duration::from_micros(200));
        }
        self.kennel.erase_eating(gc);

        if bite && self.kennel.food[bowl] != 0 {
            self.kennel.food[bowl] -= 1;
            if self.kennel.food[bowl] == 0 {
                self.sound_service
                    .play_two_notes(Divisor(0x08FD), Divisor(0x0723));
                self.desired_horiz_dir = HorizDirection::Still;
                self.kennel.walk_to = 0;
                self.action_pressed = false;
                self.kennel.bowls_left -= 1;
                if self.kennel.bowls_left == 0 {
                    self.pool_cupid_gate_flag = true; // DS:0553: room won
                }
            }
            if self.broom_near_eating_cat() {
                self.broom.hide(gc);
                self.kennel.draw_bowl(gc, bowl);
                self.broom.show(gc);
            } else {
                self.kennel.draw_bowl(gc, bowl);
            }
        }
        self.kennel.draw_eating(gc);
    }

    /// CS:47D6 — every few ticks the dogs check on the cat: lingering near
    /// one on its step stirs it, the second stir wakes it and it grabs the
    /// cat; left alone they settle down.
    pub(super) fn kennel_dogs_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        let level = self.cur_difficulty_level;
        if now.wrapping_sub(self.kennel.stir_tick) <= STIR_TICKS.get(level) {
            return;
        }
        self.kennel.stir_tick = now;
        if self.dog.carrying() {
            return;
        }

        let mut stirred = false;
        for i in (0..SPOTS).rev() {
            if !self.kennel.dog[i] {
                continue;
            }
            let near = DOG_Y.get(i) as u8 == self.cat.y as u8
                && gap(u32::from(DOG_X.get(i)), self.cat.x) <= u32::from(STIR_RANGE.get(level));
            if near {
                if self.kennel.stir[i] >= 2 {
                    // CS:4835: it wakes up and grabs the cat.
                    if self.dogs_event_active_flag {
                        self.kennel.erase_eating(gc);
                        self.dogs_event_active_flag = false;
                    } else {
                        self.cat.restore_background(gc);
                    }
                    self.kennel.erase_dog(gc, i);
                    self.broom.show(gc);
                    save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
                    self.dog_catch_cat(gc); // CS:2136
                    return;
                }
                self.kennel.stir[i] += 1;
                if self.kennel.stir[i] >= 2 {
                    stirred = true;
                }
            } else {
                if self.kennel.stir[i] == 0 {
                    continue;
                }
                if (random() as u8) <= 0x38 {
                    self.kennel.stir[i] -= 1;
                }
            }

            // CS:48D7: redraw the marks over the dog, lifting the cat off
            // them first.
            let dog = Point {
                x: u32::from(DOG_X.get(i)).wrapping_sub(0x14),
                y: u32::from(DOG_Y.get(i) as u8),
            };
            let bounds = Bounds {
                right: 0x28,
                left: 0x18,
                up: 6,
                down: 0x0E,
            };
            let lifted = dog.collision_with_bounds(&self.cat, bounds);
            if lifted {
                while !is_in_vertical_retrace() {
                    thread::sleep(Duration::from_micros(200));
                }
                if self.dogs_event_active_flag {
                    self.kennel.erase_eating(gc);
                } else {
                    self.cat.restore_background(gc);
                }
            }
            self.kennel.draw_stir(gc, i);
            if lifted {
                if self.dogs_event_active_flag {
                    self.kennel.draw_eating(gc);
                } else {
                    save_bg_and_blit(gc, &mut self.cat, &mut self.no_bg_avail);
                }
            }
        }
        if stirred {
            self.kennel_growl(gc); // CS:5691
        }
    }

    /// CS:5691 — a dog growls in its sleep: the background flashes red.
    fn kennel_growl(&mut self, gc: &mut CGAEmulator) {
        self.stop_pc_speaker();
        self.set_border_color(gc, 4);
        self.sound_service.play_growl();
        let start = ClockTick::now();
        while u32::from(ClockTick::now().since(start)) < 2 {
            thread::sleep(Duration::from_millis(2));
        }
        self.set_border_color(gc, 0);
        self.sound_service.set_beeper_sound_counter(0x0C); // DS:5B07
        self.stop_pc_speaker();
    }
}

fn horiz(dir: i8) -> HorizDirection {
    match dir {
        1 => HorizDirection::Rightward,
        -1 => HorizDirection::Leftward,
        _ => HorizDirection::Still,
    }
}
