use crate::blitting::bitblt_blocks;
use crate::cga::cga_emu::{BYTES_PER_LINE, CGAEmulator, PLANE_OFFSET};
use crate::clock_tick::ClockTick;
use crate::game_data::{WordTable, ds};
use crate::scene::Dancer;
use crate::sound_effects::Divisor;
use crate::sound_service::SoundService;
use crate::types::{BlockDesc, MemoryReference};

/// DS:52AE — per difficulty, the list of (VRAM offset, frame) pairs.
const DANCERS: WordTable = WordTable(0x52AE);
/// DS:5012 — the two frames, 35 lines of 4 words.
const DANCER_FRAMES: WordTable = WordTable(0x5012);
const DANCER_DESC: BlockDesc = BlockDesc::new(0x23, 4);
/// DS:52CA — the tune; a repeated note ends it.
const TUNE: WordTable = WordTable(0x52CA);

/// The level's dancers, as its blit list has them.
fn dancers(difficulty_level: u16) -> Vec<Dancer> {
    let mut entry = usize::from(DANCERS.get(usize::from(difficulty_level)));
    let mut found = Vec::new();
    loop {
        let dest = usize::from(ds().peek_16(entry));
        if dest == 0 {
            return found;
        }
        let in_plane = dest % PLANE_OFFSET;
        found.push(Dancer {
            x: (in_plane % BYTES_PER_LINE * 4) as u32,
            y: (in_plane / BYTES_PER_LINE * 2 + usize::from(dest >= PLANE_OFFSET)) as u32,
            off_beat: ds().peek_16(entry + 2) & 2 != 0,
        });
        entry += 4;
    }
}

#[derive(Default, Clone)]
pub(crate) struct EntryEffect {
    pub(crate) blit_frame_toggle: u16, // u16, DS:5016 (only bit 1 used: XOR 0x0002)

    pub(crate) step_pace_tick: ClockTick, // u16, DS:52C0 (used for 5-tick pacing)
    pub(crate) effect_start_tick: ClockTick, // u16, DS:52C2 (used for total duration: 40 ticks)
    pub(crate) sound_last_tick: ClockTick, // u16, DS:52C4 (used by pcspk_step_sequence: 1 step per tick)

    pub(crate) sound_seq_byte_index: u16, // u16, DS:52C6 (byte offset into DS:52CA; +=2 per step)
    pub(crate) sound_cur_divisor: u16,    // u16, DS:52C8 (repeat => stop)
}

impl EntryEffect {
    /// CS:5313 — Cupid's room won: from the third level on, cats dance to a
    /// tune for 40 ticks.
    pub(crate) fn run(
        &mut self,
        gc: &mut CGAEmulator,
        difficulty_level: u16,
        sound_service: &mut SoundService,
    ) {
        if difficulty_level < 2 {
            return;
        }

        self.blit_frame_toggle = 0; // DS:5016

        let now = ClockTick::now();
        self.step_pace_tick = now; // DS:52C0
        self.effect_start_tick = now; // DS:52C2
        self.sound_last_tick = now; // DS:52C4

        self.sound_seq_byte_index = 0; // DS:52C6
        self.sound_cur_divisor = 0; // DS:52C8

        // The modern look draws its own cats, where the game puts these.
        gc.framebuffer_ref()
            .set_dancers(Some(dancers(difficulty_level)));

        loop {
            // Draw one pass of the scripted blit list (difficulty-indexed), using bit1 toggle.
            self.blit_entry_script_pass(gc, difficulty_level, sound_service); // CS:5368

            // Toggle the 2-frame source select used by FUN_5368.
            self.blit_frame_toggle ^= 0x0002; // DS:5016 ^= 2

            // Pace: keep advancing the speaker sequence until >= 5 ticks since last paced step.
            loop {
                self.pcspk_step_sequence(sound_service); // FUN_1723_52D0

                let t = ClockTick::now();
                if t.since(self.step_pace_tick) >= ClockTick::new(5) {
                    self.step_pace_tick = t; // DS:52C0 = now
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }

            // Total duration: stop after 40 ticks from start.
            if ClockTick::now().since(self.effect_start_tick) >= ClockTick::new(40) {
                break;
            }
        }

        gc.framebuffer_ref().set_dancers(None);
        sound_service.stop_player();
    }

    /// CS:5368 — draw every dancer of the level's list in its current frame.
    fn blit_entry_script_pass(
        &mut self,
        gc: &mut CGAEmulator,
        difficulty_level: u16,
        sound_service: &mut SoundService,
    ) {
        let mut entry = usize::from(DANCERS.get(usize::from(difficulty_level)));
        loop {
            let dest = ds().peek_16(entry);
            if dest == 0 {
                return;
            }
            let frame = (ds().peek_16(entry + 2) ^ self.blit_frame_toggle) & 2;
            let sprite = DANCER_FRAMES.get(usize::from(frame / 2));
            bitblt_blocks(
                gc,
                usize::from(dest),
                &MemoryReference::from_addr(sprite, DANCER_DESC),
            );
            self.pcspk_step_sequence(sound_service);
            entry += 4;
        }
    }

    /// CS:52D0 — the next note of the tune, once per tick.
    fn pcspk_step_sequence(&mut self, sound_service: &mut SoundService) {
        if !sound_service.player_enabled() {
            return;
        }
        let now = ClockTick::now();
        if now == self.sound_last_tick {
            return;
        }
        self.sound_last_tick = now;
        let note = TUNE.get(usize::from(self.sound_seq_byte_index / 2));
        self.sound_seq_byte_index += 2;
        if note == self.sound_cur_divisor {
            sound_service.stop_player();
            return;
        }
        self.sound_cur_divisor = note;
        sound_service.play_divisor(Divisor(note.into()));
    }
}
