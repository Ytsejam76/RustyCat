//! The modern look's sound effects for the cat: recordings
//! (`assets/modern/sounds`) in place of the beeper's tones.

use std::io::Cursor;
use std::time::Duration;

use log::warn;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::types::VertDirection;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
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
    /// An object leaves a window: one of `WHOOSHES`, heard from the side of
    /// the screen the window is on (as for `LidClang`).
    Whoosh(u8, i8),
    /// The object turns over in the air: one of `TUMBLES`, placed as above.
    Tumble(u8, i8),
    /// The object strikes the cat.
    HitCat(i8),
    /// The object lands on the ground.
    HitGround(i8),
    /// The cat grabs a pot in the library: one of `POT_GRABS`.
    PotGrab(u8),
    /// The cat reaches the one it loves in Cupid's room: one of `SWOOSHES`.
    Swoosh(u8),
    /// The cat is short of air in the pool: one of `MEOWS`, a lower one each
    /// time, heard from where the cat is (as for `LidClang`).
    Meow(u8, i8),
    /// The white cat hits the cat: one of `YOWLS`, placed as above.
    Yowl(u8, i8),
}

/// The ways the lid clangs shut, so it is not the same every time.
pub const LID_CLANGS: [&[u8]; 5] = [
    include_bytes!("../../assets/modern/sounds/bin_lid_clang.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_1.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_2.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_3.wav"),
    include_bytes!("../../assets/modern/sounds/bin_lid_close_4.wav"),
];

/// The ways a thrown object whooshes out of its window.
pub const WHOOSHES: [&[u8]; 3] = [
    include_bytes!("../../assets/modern/sounds/object_throw_whoosh_1.wav"),
    include_bytes!("../../assets/modern/sounds/object_throw_whoosh_2.wav"),
    include_bytes!("../../assets/modern/sounds/object_throw_whoosh_3.wav"),
];

/// The ways a thrown object tumbles through the air.
pub const TUMBLES: [&[u8]; 2] = [
    include_bytes!("../../assets/modern/sounds/object_throw_tumbling_1.wav"),
    include_bytes!("../../assets/modern/sounds/object_throw_tumbling_2.wav"),
];

/// The ways the cat's grab at a pot in the library sounds.
pub const POT_GRABS: [&[u8]; 3] = [
    include_bytes!("../../assets/modern/sounds/library_pot_grab_1.wav"),
    include_bytes!("../../assets/modern/sounds/library_pot_grab_2.wav"),
    include_bytes!("../../assets/modern/sounds/library_pot_grab_3.wav"),
];

/// The ways the cat swooshes up to its love.
pub const SWOOSHES: [&[u8]; 2] = [
    include_bytes!("../../assets/modern/sounds/love_swoosh_1.wav"),
    include_bytes!("../../assets/modern/sounds/love_swoosh_2.wav"),
];

/// The cat's calls for air, from the first to the last of them, each lower
/// and longer than the one before.
pub const MEOWS: [&[u8]; 6] = [
    include_bytes!("../../assets/modern/sounds/pool_air_meow_1.wav"),
    include_bytes!("../../assets/modern/sounds/pool_air_meow_2.wav"),
    include_bytes!("../../assets/modern/sounds/pool_air_meow_3.wav"),
    include_bytes!("../../assets/modern/sounds/pool_air_meow_4.wav"),
    include_bytes!("../../assets/modern/sounds/pool_air_meow_5.wav"),
    include_bytes!("../../assets/modern/sounds/pool_air_meow_6.wav"),
];

/// The ways the cat yowls at the white cat's hit.
pub const YOWLS: [&[u8]; 3] = [
    include_bytes!("../../assets/modern/sounds/white_cat_yowl_1.wav"),
    include_bytes!("../../assets/modern/sounds/white_cat_yowl_2.wav"),
    include_bytes!("../../assets/modern/sounds/white_cat_yowl_3.wav"),
];

/// How long call `n` for air lasts (16-bit stereo at 44.1 kHz, after a
/// 44-byte header).
pub(crate) fn meow_length(n: u8) -> Duration {
    let bytes = MEOWS[usize::from(n).min(MEOWS.len() - 1)]
        .len()
        .saturating_sub(44);
    Duration::from_secs_f32(bytes as f32 / (44_100.0 * 4.0))
}

/// How much of the falling recording is the fall: it ends in a hit of its
/// own, and the hit is `Ground`'s, when the cat really lands.
const FALL_ALONE: Duration = Duration::from_millis(400);

impl Effect {
    fn wav(self) -> &'static [u8] {
        match self {
            Effect::Fall => include_bytes!("../../assets/modern/sounds/cat_fall.wav"),
            Effect::Ground => include_bytes!("../../assets/modern/sounds/cat_ground.wav"),
            Effect::Catch => include_bytes!("../../assets/modern/sounds/capture_prey.wav"),
            Effect::Cling => include_bytes!("../../assets/modern/sounds/cat_cling.wav"),
            Effect::LidRattle => include_bytes!("../../assets/modern/sounds/bin_lid_rattle.wav"),
            Effect::LidClang(n, _) => LID_CLANGS[usize::from(n) % LID_CLANGS.len()],
            Effect::Whoosh(n, _) => WHOOSHES[usize::from(n) % WHOOSHES.len()],
            Effect::Swoosh(n) => SWOOSHES[usize::from(n) % SWOOSHES.len()],
            Effect::Meow(n, _) => MEOWS[usize::from(n).min(MEOWS.len() - 1)],
            Effect::Yowl(n, _) => YOWLS[usize::from(n) % YOWLS.len()],
            Effect::PotGrab(n) => POT_GRABS[usize::from(n) % POT_GRABS.len()],
            Effect::Tumble(n, _) => TUMBLES[usize::from(n) % TUMBLES.len()],
            Effect::HitCat(_) => {
                include_bytes!("../../assets/modern/sounds/thrown_object_hit_cat.wav")
            }
            Effect::HitGround(_) => {
                include_bytes!("../../assets/modern/sounds/thrown_object_hit_ground.wav")
            }
        }
    }
}

/// How much further to the side than its place on the screen a sound is heard.
const PAN_WIDTH: f32 = 1.6;

/// How a source is placed between the speakers: `pan` from -1 (the left) to
/// 1 (the right). The side it is on keeps its loudness and the other falls
/// away (equal power), so the middle is as loud as it was. A mono source is
/// widened to two channels first.
struct Panned<S> {
    source: S,
    gains: [f32; 2],
    /// The channel of the next sample out (0 or 1).
    channel: usize,
    /// The source's channels (1 or 2).
    from: usize,
    /// A mono sample, while it is sent to the second channel too.
    again: Option<f32>,
}

impl<S: Source<Item = f32>> Panned<S> {
    fn new(source: S, pan: f32) -> Self {
        let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let gain = |a: f32| (a * std::f32::consts::SQRT_2).min(1.0);
        let from = usize::from(source.channels().clamp(1, 2));
        Self {
            source,
            gains: [gain(angle.cos()), gain(angle.sin())],
            channel: 0,
            from,
            again: None,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Panned<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = match self.again.take() {
            Some(sample) => sample,
            None => {
                let sample = self.source.next()?;
                if self.from == 1 {
                    self.again = Some(sample);
                }
                sample
            }
        };
        let gain = self.gains[self.channel];
        self.channel ^= 1;
        Some(sample * gain)
    }
}

impl<S: Source<Item = f32>> Source for Panned<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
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
        // a jump, or a leap down, is silent
        (Still, Upward) => None,
        (Still, Downward) if leapt => None,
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
        self.play_at(effect, 0);
    }

    /// Play `effect` heard from `pan` (-100 all the way left, 100 right),
    /// unless it carries a place of its own.
    pub(crate) fn play_at(&mut self, effect: Effect, pan: i8) {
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
                let pan = match effect {
                    Effect::LidClang(_, pan)
                    | Effect::Whoosh(_, pan)
                    | Effect::Tumble(_, pan)
                    | Effect::HitCat(pan)
                    | Effect::HitGround(pan)
                    | Effect::Meow(_, pan)
                    | Effect::Yowl(_, pan) => pan,
                    _ => pan,
                };
                // The screen is narrow, and a window or the cat is seldom at
                // its very edge: lean on the side more than the position says.
                let pan = (f32::from(pan) / 100.0 * PAN_WIDTH).clamp(-1.0, 1.0);
                sink.append(Panned::new(sound.convert_samples::<f32>(), pan));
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
    fn a_mono_sound_is_widened_and_placed() {
        let mono = rodio::buffer::SamplesBuffer::new(1, 8000, vec![0.5f32, 0.5]);
        let left: Vec<f32> = Panned::new(mono, -1.0).collect();
        assert_eq!(left.len(), 4);
        assert!(left[0] > 0.4 && left[1] < 0.01, "{left:?}");
        let mono = rodio::buffer::SamplesBuffer::new(1, 8000, vec![0.5f32]);
        let right: Vec<f32> = Panned::new(mono, 1.0).collect();
        assert!(right[0] < 0.01 && right[1] > 0.4, "{right:?}");
    }

    #[test]
    fn the_calls_for_air_last_longer_each_time() {
        let lengths: Vec<Duration> = (0..MEOWS.len() as u8).map(meow_length).collect();
        assert!(lengths.windows(2).all(|w| w[0] < w[1]), "{lengths:?}");
        assert!(lengths[0] > Duration::from_secs(1));
    }

    #[test]
    fn every_effect_loads() {
        for effect in [
            Effect::Fall,
            Effect::Ground,
            Effect::Catch,
            Effect::Cling,
            Effect::LidRattle,
        ]
        .into_iter()
        .chain((0..LID_CLANGS.len() as u8).map(|n| Effect::LidClang(n, 0)))
        .chain((0..WHOOSHES.len() as u8).map(|n| Effect::Whoosh(n, 0)))
        .chain((0..TUMBLES.len() as u8).map(|n| Effect::Tumble(n, 0)))
        .chain([Effect::HitCat(0), Effect::HitGround(0)])
        .chain((0..POT_GRABS.len() as u8).map(Effect::PotGrab))
        .chain((0..SWOOSHES.len() as u8).map(Effect::Swoosh))
        .chain((0..MEOWS.len() as u8).map(|n| Effect::Meow(n, 0)))
        .chain((0..YOWLS.len() as u8).map(|n| Effect::Yowl(n, 0)))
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
        assert_eq!(heard(Still, Upward, false, false), None);
        assert_eq!(heard(Still, Downward, true, false), None);
        assert_eq!(heard(Still, Downward, false, false), Some(Effect::Fall));
        assert_eq!(heard(Downward, Still, false, true), Some(Effect::Ground));
        // onto a ledge or the fence, and over the top of a jump: nothing
        assert_eq!(heard(Downward, Still, false, false), None);
        assert_eq!(heard(Upward, Downward, false, false), None);
    }
}
