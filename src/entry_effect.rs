use crate::clock_tick::ClockTick;
use crate::sound_service::SoundService;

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
    /// CS:5313 — FUN_1723_5313
    ///
    /// Blocking “room-entry scripted blit + pc-speaker sequence” gated by difficulty.
    pub(crate) fn run(&mut self, difficulty_level: u16, sound_service: &mut SoundService) {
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

        loop {
            // Draw one pass of the scripted blit list (difficulty-indexed), using bit1 toggle.
            self.blit_entry_script_pass(difficulty_level); // FUN_1723_5368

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
            }

            // Total duration: stop after 40 ticks from start.
            if ClockTick::now().since(self.effect_start_tick) >= ClockTick::new(40) {
                break;
            }
        }

        sound_service.stop_player();
    }

    // --- hooks to existing translations ---

    /// CS:5368 — FUN_1723_5368
    fn blit_entry_script_pass(&mut self, _difficulty_level: u16) {
        // TODO: wire to the scripted blit pass using self.blit_frame_toggle.
    }

    /// CS:52D0 — FUN_1723_52D0
    fn pcspk_step_sequence(&mut self, _sound_service: &mut SoundService) {
        // TODO: wire to the pc-speaker step sequence using self.sound_* fields.
    }
}
