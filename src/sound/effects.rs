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
    /// The lid settles shut over it: one of `LID_CLANGS` recordings, heard
    /// from the side the bin is on: -100 all the way left, 100 right.
    LidClang(u8, i8),
}

/// The ways the lid clangs shut, so it is not the same every time.
pub const LID_CLANGS: [&[u8]; 5] = [
    include_bytes!("../../assets/modern/sounds/bin_lid_clang.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_1.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_2.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_3.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_4.wav"),
];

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
            Effect::LidClang(n, _) => LID_CLANGS[usize::from(n) % LID_CLANGS.len()],
        }
    }
}

/// How a stereo source is placed between the speakers: `pan` from -1 (the
/// left) to 1 (the right). The side it is on keeps its loudness and the other
/// falls away (equal power), so the middle is as loud as it was.
struct Panned<S> {
    source: S,
    gains: [f32; 2],
    channel: usize,
}

impl<S: Source<Item = f32>> Panned<S> {
    fn new(source: S, pan: f32) -> Self {
        let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let gain = |a: f32| (a * std::f32::consts::SQRT_2).min(1.0);
        Self {
            source,
            gains: [gain(angle.cos()), gain(angle.sin())],
            channel: 0,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Panned<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.source.next()?;
        let gain = self.gains[self.channel % 2];
        self.channel = (self.channel + 1) % usize::from(self.source.channels().max(1));
        Some(sample * gain)
    }
}

impl<S: Source<Item = f32>> Source for Panned<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.source.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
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
                match effect {
                    // a stereo recording, placed
                    Effect::LidClang(_, pan) if sound.channels() == 2 => sink.append(Panned::new(
                        sound.convert_samples::<f32>(),
                        f32::from(pan) / 100.0,
                    )),
                    _ => sink.append(sound),
                }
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
        ]
        .into_iter()
        .chain((0..LID_CLANGS.len() as u8).map(|n| Effect::LidClang(n, 0)))
        {
            assert!(
                Decoder::new(Cursor::new(effect.wav())).is_ok(),
                "{effect:?}"
            );
        }
    }

    #[test]
    fn a_sound_is_placed_between_the_speakers() {
        let ones = rodio::buffer::SamplesBuffer::new(2, 44100, vec![1.0f32; 8]);
        let left: Vec<f32> = Panned::new(ones.clone(), -1.0).collect();
        assert!(left.chunks(2).all(|f| f[0] == 1.0 && f[1] < 1e-6));
        let right: Vec<f32> = Panned::new(ones.clone(), 1.0).collect();
        assert!(right.chunks(2).all(|f| f[1] == 1.0 && f[0] < 1e-6));
        let middle: Vec<f32> = Panned::new(ones, 0.0).collect();
        assert!(middle.iter().all(|&s| (s - 1.0).abs() < 1e-6));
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
