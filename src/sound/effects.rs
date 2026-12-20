//! The modern look's sound effects for the cat: recordings
//! (`assets/modern/sounds`) in place of the beeper's tones.

use std::io::Cursor;
use std::time::Duration;

use log::warn;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::types::VertDirection;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Jump,
    /// Dropping without having chosen to.
    Fall,
    /// The floor is met.
    Ground,
    /// A mouse or a fish is caught.
    Catch,
    /// The cat catches hold and hangs on: a garment, a hole in the cheese.
    Cling,
    /// A stray cat sinks back into its bin, the lid rattling.
    LidRattle,
    /// The lid settles shut over it.
    LidClang,
}

/// How much of the falling recording is the fall: it ends in a hit of its
/// own, and the hit is `Ground`'s, when the cat really lands.
const FALL_ALONE: Duration = Duration::from_millis(400);

impl Effect {
    fn wav(self) -> &'static [u8] {
        match self {
            Effect::Jump => include_bytes!("../../assets/modern/sounds/cat_jump.wav"),
            Effect::Fall => include_bytes!("../../assets/modern/sounds/cat_fall.wav"),
            Effect::Ground => include_bytes!("../../assets/modern/sounds/cat_ground.wav"),
            Effect::Catch => include_bytes!("../../assets/modern/sounds/capture_prey.wav"),
            Effect::Cling => include_bytes!("../../assets/modern/sounds/cat_cling.wav"),
            Effect::LidRattle => include_bytes!("../../assets/modern/sounds/bin_lid_rattle.wav"),
            Effect::LidClang => include_bytes!("../../assets/modern/sounds/bin_lid_clang.wav"),
        }
    }
}

/// What is heard as the cat's way up or down goes from `before` to `now`
/// (`leapt`: it chose to go down; `grounded`: it is on the floor).
pub(crate) fn heard(
    before: VertDirection,
    now: VertDirection,
    leapt: bool,
    grounded: bool,
) -> Option<Effect> {
    use VertDirection::{Downward, Still, Upward};
    match (before, now) {
        (Still, Upward) => Some(Effect::Jump),
        (Still, Downward) if leapt => Some(Effect::Jump),
        (Still, Downward) => Some(Effect::Fall),
        (Downward, Still) if grounded => Some(Effect::Ground),
        _ => None,
    }
}

pub(crate) struct Effects {
    /// Opened at the first effect.
    output: Option<(OutputStream, OutputStreamHandle)>,
    /// The fall being heard, cut short by a landing.
    falling: Option<Sink>,
}

impl Effects {
    pub(crate) fn new() -> Self {
        Self {
            output: None,
            falling: None,
        }
    }

    /// The fall, if one is heard, is over.
    pub(crate) fn landed(&mut self) {
        self.falling = None;
    }

    /// Play `effect` over whatever else sounds. No sound device: nothing (a
    /// warning).
    pub(crate) fn play(&mut self, effect: Effect) {
        if self.output.is_none() {
            match OutputStream::try_default() {
                Ok(output) => self.output = Some(output),
                Err(e) => return warn!("effects: no sound output: {e}"),
            }
        }
        let Some((_, handle)) = &self.output else {
            return;
        };
        let sound = match Decoder::new(Cursor::new(effect.wav())) {
            Ok(sound) => sound,
            Err(e) => return warn!("effects: {effect:?} won't load: {e}"),
        };
        match Sink::try_new(handle) {
            Ok(sink) if effect == Effect::Fall => {
                sink.append(sound.take_duration(FALL_ALONE));
                self.falling = Some(sink);
            }
            Ok(sink) => {
                sink.append(sound);
                sink.detach();
            }
            Err(e) => warn!("effects: no sound output: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_loads() {
        for effect in [
            Effect::Jump,
            Effect::Fall,
            Effect::Ground,
            Effect::Catch,
            Effect::Cling,
            Effect::LidRattle,
            Effect::LidClang,
        ] {
            assert!(
                Decoder::new(Cursor::new(effect.wav())).is_ok(),
                "{effect:?}"
            );
        }
    }

    #[test]
    fn a_leap_a_fall_and_a_landing_are_told_apart() {
        use VertDirection::{Downward, Still, Upward};
        assert_eq!(heard(Still, Upward, false, false), Some(Effect::Jump));
        assert_eq!(heard(Still, Downward, true, false), Some(Effect::Jump));
        assert_eq!(heard(Still, Downward, false, false), Some(Effect::Fall));
        assert_eq!(heard(Downward, Still, false, true), Some(Effect::Ground));
        // onto a ledge or the fence, and over the top of a jump: nothing
        assert_eq!(heard(Downward, Still, false, false), None);
        assert_eq!(heard(Upward, Downward, false, false), None);
    }
}
