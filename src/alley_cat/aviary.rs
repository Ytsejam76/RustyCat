//! The bird cage room (scene 5): the cage the cat pushes off the table and
//! the bird it lets out. The room's state and drawing are in
//! `rooms::bird_cage`.

use super::*;
use crate::rooms::bird_cage::{
    BIRD_SHYNESS, FLOOR_Y, PERCH_X, PERCH_Y, PERCHES, TABLE_LEFT, TABLE_RIGHT,
};
use crate::sound::canary::Call;

impl AlleyCat {
    /// Whether the canary's recorded calls are heard: the modern look, with
    /// sound on.
    fn canary_heard(&self, gc: &CGAEmulator) -> bool {
        gc.framebuffer_ref().modern_look() && self.sound_service.sound_on()
    }

    /// CS:44E7 — the cat stands on the table.
    fn cat_on_table(&self) -> bool {
        self.cat.vert_dir.is_still() && (self.cat.y as u8) & 0xF8 == 0x88
    }

    /// The cat is knocked off the table (CS:45CB, CS:46B3).
    fn knock_cat_off_table(&mut self) {
        if self.cat_on_table() {
            self.cat.vert_dir = VertDirection::Downward;
            self.cat.set_control_state(0x10);
        }
    }

    /// CS:473E — the cat touches the cage.
    fn cat_at_cage(&self) -> bool {
        let cage = Point {
            x: self.aviary.cage_x,
            y: u32::from(self.aviary.cage_y),
        };
        let bounds = Bounds {
            right: 0x18,
            left: 0x18,
            up: 0x10,
            down: 0x0E,
        };
        cage.collision_with_bounds(&self.cat, bounds)
    }

    /// CS:45AB — once per tick, the cat pushes the cage along the table; off
    /// the edge, it falls and breaks.
    pub(super) fn aviary_cage_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if now == self.aviary.cage_tick {
            return;
        }
        self.aviary.cage_tick = now;
        if self.aviary.cage_y >= FLOOR_Y {
            return;
        }
        if !self.aviary.falling && self.canary_heard(gc) {
            self.canary.caged(std::time::Instant::now());
        }

        // CS:4786: the broom near the cage knocks the cat off the table.
        let broom_x = self.broom.x();
        let cage_x = self.aviary.cage_x;
        if self.broom.y() >= 0x66
            && cage_x.wrapping_sub(0x14) <= broom_x
            && cage_x.wrapping_sub(0x14).wrapping_add(0x30) >= broom_x
        {
            self.knock_cat_off_table();
            return;
        }

        if self.cat_at_cage() {
            // CS:45DB: push; the cat is set back until it no longer touches it.
            if !self.aviary.pushing {
                let mut dir = match self.cat.horiz_dir {
                    HorizDirection::Leftward => -1,
                    HorizDirection::Rightward => 1,
                    HorizDirection::Still => 0,
                };
                if dir == 0 {
                    dir = if self.aviary.cage_x <= self.cat.x {
                        -1
                    } else {
                        1
                    };
                }
                self.aviary.push_dir = dir;
                if self.canary_heard(gc) {
                    self.canary.play(Call::Curious);
                }
            }
            self.aviary.pushing = true;
            for _ in 0..0x20 {
                if self.aviary.push_dir == 1 {
                    self.cat.x = self.cat.x.wrapping_sub(8);
                    self.cat.horiz_dir = HorizDirection::Leftward;
                } else {
                    self.cat.x += 8;
                    self.cat.horiz_dir = HorizDirection::Rightward;
                }
                match self.cat.vert_dir {
                    VertDirection::Downward => self.cat.y = self.cat.y.wrapping_sub(3),
                    VertDirection::Upward => self.cat.y += 3,
                    VertDirection::Still => {}
                }
                self.cat.set_y_phase(self.cat.y + 0x32);
                if !self.cat_at_cage() {
                    break;
                }
            }
            self.cat.restore_background(gc);
            // CS:1112
            self.cat.cur_offset = compute_offset(self.cat.x, self.cat.y);
            self.cat.save_background(gc);
            return;
        }

        if !self.aviary.falling {
            if !self.aviary.pushing {
                return;
            }
            // CS:4657: the cage moves a step the way it was pushed.
            if self.aviary.push_dir == 1 {
                self.aviary.cage_x += 8;
            } else {
                self.aviary.cage_x = self.aviary.cage_x.wrapping_sub(8);
            }
            if self.cat_at_cage() {
                return;
            }
            if self.canary_heard(gc) {
                self.canary.push();
            } else {
                self.sound_service
                    .play_two_notes(Divisor(0x0C00), Divisor(0x0B54));
            }
            self.aviary.pushing = false;
            self.aviary.erase_cage(gc);
            self.aviary.draw_cage(gc);
            if (TABLE_LEFT..=TABLE_RIGHT).contains(&self.aviary.cage_x) {
                return;
            }
        }

        // CS:46A2: off the table. With the dog around, wait for it.
        self.aviary.falling = true;
        if self.dog.on_screen {
            self.knock_cat_off_table();
            return;
        }
        if self.canary_heard(gc) {
            self.canary.play(Call::Alarm);
        }
        // CS:46BE: the cage falls a step per tick, whistling down; the game
        // waits meanwhile.
        let mut tick = ClockTick::now();
        loop {
            let now = ClockTick::now();
            if now == tick {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            tick = now;
            self.sound_service
                .play_divisor(Divisor(u32::from(self.aviary.cage_y) << 2));
            if self.aviary.cage_y >= FLOOR_Y {
                break;
            }
            self.aviary.cage_y += 5;
            self.aviary.erase_cage(gc);
            self.aviary.draw_cage(gc);
        }
        self.stop_pc_speaker();
        self.aviary.erase_cage(gc);
        self.aviary.draw_broken_cage(gc);
        if self.canary_heard(gc) {
            self.canary.play(Call::Escape);
        }

        // CS:4728: the bird is out, flying away from the cat.
        self.aviary.bird_x = self.aviary.cage_x;
        self.aviary.bird_y = self.aviary.cage_y;
        self.aviary.dx = self.bird_away_from_cat().0;
    }

    /// CS:44FB — the way away from the cat in X and Y, and how far it is
    /// (Y counting double).
    fn bird_away_from_cat(&self) -> (i8, i8, u32) {
        let (bx, by) = (self.aviary.bird_x, self.aviary.bird_y);
        let (dx, far_x) = if bx >= self.cat.x {
            (1, bx - self.cat.x)
        } else {
            (-1, (self.cat.x - bx - 1) & 0xFFFF)
        };
        let cy = self.cat.y as u8;
        let (dy, far_y) = if by >= cy {
            (1, by - cy)
        } else {
            (-1, !(by.wrapping_sub(cy)))
        };
        (dx, dy, far_x + 2 * u32::from(far_y))
    }

    /// CS:595D — the bird chirps, unless music is playing: on the speaker,
    /// or (`heard`) with the canary's `call`.
    fn bird_chirp(&mut self, heard: bool, call: Call) {
        if self.sound_service.music_mut().some_music_counter != 0 {
            return;
        }
        // drawn either way: the game's random numbers go on as they would
        let low = u32::from(random() & 0x7F) + 0xAA;
        if heard {
            return self.canary.play(call);
        }
        self.sound_service
            .play_two_notes(Divisor(low + 0x1E), Divisor(low));
    }

    /// CS:452D — the cat catches the bird: the room is won.
    fn bird_caught(&mut self) {
        let bird = Point {
            x: self.aviary.bird_x,
            y: u32::from(self.aviary.bird_y),
        };
        let bounds = Bounds {
            right: 8,
            left: 0x18,
            up: 5,
            down: 0x0E,
        };
        if bird.collision_with_bounds(&self.cat, bounds) && !self.fishbowl_active_flag {
            self.pool_cupid_gate_flag = true; // DS:0553
        }
    }

    /// CS:4557 — the broom chases the bird up.
    fn bird_meets_broom(&mut self) -> bool {
        let bird = Point {
            x: self.aviary.bird_x,
            y: u32::from(self.aviary.bird_y),
        };
        let bounds = Bounds {
            right: 8,
            left: 0x10,
            up: 5,
            down: 0x1E,
        };
        let hit = bird.collision_with_bounds(&self.broom, bounds);
        if hit {
            self.aviary.dy = -1;
        }
        hit
    }

    /// CS:4340 — the bird, once out: it flees when the cat comes near,
    /// heads for a perch or flits about at random.
    pub(super) fn aviary_bird_tick(&mut self, gc: &mut CGAEmulator) {
        let now: u16 = ClockTick::now().into();
        if now == self.aviary.bird_tick {
            return;
        }
        self.aviary.calls = self.aviary.calls.wrapping_add(1);
        if self.aviary.calls & 3 != 0 {
            self.aviary.bird_tick = now;
        }
        if self.aviary.cage_y < FLOOR_Y {
            return;
        }
        self.bird_caught();
        if self.bird_meets_broom() {
            return;
        }

        'steer: {
            if (random() as u8) <= 0x30 {
                // CS:4371: flee from a cat that is too close.
                let (dx, dy, dist) = self.bird_away_from_cat();
                let shy = u32::from(BIRD_SHYNESS.get(self.cur_difficulty_level));
                if dist <= shy {
                    self.bird_chirp(self.canary_heard(gc), Call::Curious);
                    self.aviary.perch = 0xFF;
                    self.aviary.dx = dx;
                    self.aviary.dy = dy;
                    break 'steer;
                }
            }
            let mut wander = self.aviary.perch > PERCHES;
            if !wander && (random() as u8) <= 6 {
                self.aviary.perch = 0xFF;
                wander = true;
            }
            if !wander {
                // CS:43B4: head for the perch, and maybe leave it once there.
                let p = usize::from(self.aviary.perch);
                let px = u32::from(PERCH_X.get(p));
                let py = PERCH_Y.get(p);
                let bx = self.aviary.bird_x & 0xFFC;
                self.aviary.dx = match bx.cmp(&px) {
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Less => 1,
                    std::cmp::Ordering::Greater => -1,
                };
                let by = self.aviary.bird_y & 0xFE;
                self.aviary.dy = match by.cmp(&py) {
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Less => 1,
                    std::cmp::Ordering::Greater => -1,
                };
                if self.aviary.dx != 0 || self.aviary.dy != 0 || (random() as u8) > 0x10 {
                    break 'steer;
                }
                self.aviary.perch = 0xFF;
                self.bird_chirp(self.canary_heard(gc), Call::Trill);
            }
            // CS:4402: flit about, and pick a perch (if the number is one).
            if (random() as u8) <= 0x30 {
                self.aviary.dx = if random() & 1 != 0 { 1 } else { -1 };
                self.aviary.dy = if random() & 1 != 0 { 1 } else { -1 };
            }
            self.aviary.perch = random() & 0xFF;
        }

        self.aviary.fly();
        self.bird_caught();
        self.aviary.erase_bird(gc);
        if self.bird_meets_broom() {
            return;
        }
        self.aviary.draw_bird(gc);
    }
}
