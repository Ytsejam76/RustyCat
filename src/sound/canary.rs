//! The bird cage room's canary in the modern look: recorded calls
//! (`assets/modern/sounds`), played as the game's bird does things.

use std::io::Cursor;
use std::time::{Duration, Instant};

use log::warn;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    /// Alone in its cage.
    Idle,
    /// The cage is pushed, or the cat comes near the bird.
    Curious,
    /// The cage goes over the table's edge.
    Alarm,
    /// The cage breaks and the bird is out.
    Escape,
    /// The bird leaves a perch.
    Trill,
}

impl Call {
    fn wav(self) -> &'static [u8] {
        match self {
            Call::Idle => include_bytes!("../../assets/modern/sounds/canary_chirp_idle_single.wav"),
            Call::Curious => {
                include_bytes!("../../assets/modern/sounds/canary_chirp_double_curious.wav")
            }
            Call::Alarm => include_bytes!("../../assets/modern/sounds/canary_alarm_startled.wav"),
            Call::Escape => {
                include_bytes!("../../assets/modern/sounds/canary_escape_flutter_chirps.wav")
            }
            Call::Trill => include_bytes!("../../assets/modern/sounds/canary_trill_happy.wav"),
        }
    }
}

/// The ways the cage is shoved along the table, so it is not the same every
/// time.
const PUSHES: [&[u8]; 3] = [
    include_bytes!("../../assets/modern/sounds/birdcage_push_1.wav"),
    include_bytes!("../../assets/modern/sounds/birdcage_push_2.wav"),
    include_bytes!("../../assets/modern/sounds/birdcage_push_3.wav"),
];

/// How long the caged bird is quiet between chirps, in turn (seconds).
const QUIET: [f32; 4] = [3.0, 5.5, 4.0, 7.0];
/// Not listened to for this long, the room was left: it starts afresh.
const LEFT: Duration = Duration::from_secs(1);

pub(crate) struct Canary {
    /// Opened at the first call.
    output: Option<(OutputStream, OutputStreamHandle)>,
    playing: Option<(Call, Sink)>,
    /// When the caged bird chirps next, and when it was last asked.
    due: Option<(Instant, Instant)>,
    turn: usize,
    /// Picks the recording of a push (not the game's own random numbers).
    luck: u64,
}

impl Canary {
    pub(crate) fn new() -> Self {
        Self {
            output: None,
            playing: None,
            due: None,
            turn: 0,
            luck: 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Sing `call`, cutting off another; not over itself. No sound device:
    /// nothing (a warning).
    pub(crate) fn play(&mut self, call: Call) {
        if self
            .playing
            .as_ref()
            .is_some_and(|(c, sink)| *c == call && !sink.empty())
        {
            return;
        }
        if self.output.is_none() {
            match OutputStream::try_default() {
                Ok(output) => self.output = Some(output),
                Err(e) => return warn!("canary: no sound output: {e}"),
            }
        }
        let Some((_, handle)) = &self.output else {
            return;
        };
        let sound = match Decoder::new(Cursor::new(call.wav())) {
            Ok(sound) => sound,
            Err(e) => return warn!("canary: {call:?} won't load: {e}"),
        };
        match Sink::try_new(handle) {
            Ok(sink) => {
                sink.append(sound);
                // dropping the one before stops it
                self.playing = Some((call, sink));
            }
            Err(e) => warn!("canary: no sound output: {e}"),
        }
    }

    /// The cage is shoved along, over whatever the bird is singing.
    pub(crate) fn push(&mut self) {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 7;
        self.luck ^= self.luck << 17;
        let wav = PUSHES[(self.luck >> 20) as usize % PUSHES.len()];
        if self.output.is_none() {
            match OutputStream::try_default() {
                Ok(output) => self.output = Some(output),
                Err(e) => return warn!("canary: no sound output: {e}"),
            }
        }
        let Some((_, handle)) = &self.output else {
            return;
        };
        match (Decoder::new(Cursor::new(wav)), Sink::try_new(handle)) {
            (Ok(sound), Ok(sink)) => {
                sink.append(sound);
                sink.detach();
            }
            (Err(e), _) => warn!("canary: the push won't load: {e}"),
            (_, Err(e)) => warn!("canary: no sound output: {e}"),
        }
    }

    /// The bird is in its cage at `now`: chirp when due.
    pub(crate) fn caged(&mut self, now: Instant) {
        let due = match self.due {
            Some((due, asked)) if now.duration_since(asked) < LEFT => due,
            _ => now + Duration::from_secs_f32(QUIET[0]),
        };
        if now < due {
            self.due = Some((due, now));
            return;
        }
        self.play(Call::Idle);
        self.turn += 1;
        let quiet = Duration::from_secs_f32(QUIET[self.turn % QUIET.len()]);
        self.due = Some((now + quiet, now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_loads() {
        for call in [
            Call::Idle,
            Call::Curious,
            Call::Alarm,
            Call::Escape,
            Call::Trill,
        ] {
            assert!(Decoder::new(Cursor::new(call.wav())).is_ok(), "{call:?}");
        }
        for wav in PUSHES {
            assert!(Decoder::new(Cursor::new(wav)).is_ok());
        }
    }
}
