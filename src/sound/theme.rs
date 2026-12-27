//! The modern look's music, played with a small SoundFont cut from
//! FluidR3_GM (a piano, a double bass, an electric piano, a marimba, a
//! vibraphone, a xylophone, a celesta, a harpsichord, pizzicato and tremolo
//! strings, a contrabass, timpani, a flute, a clarinet, a bassoon and a
//! sine wave for a theremin, a trumpet, a muted trumpet, a trombone, a tuba, a honky-tonk piano and a drum kit: `tools/music/sf2_subset.py`; MIT licensed,
//! see `licenses/`). It is synthesised as it plays
//! (`rustysynth`), into an output of its own, and loops:
//!
//!  * the title's `assets/modern/music/title_sonata.mid`, a ragtime in sonata
//!    form for piano and double bass, about three minutes (made by
//!    `tools/music/sonata.py`);
//!  * the alley's `assets/modern/music/alley_double_bass_celesta.mid`, a
//!    groove of about four and a half minutes for double bass, marimba,
//!    electric piano, vibraphone, xylophone and celesta;
//!  * the bird cage room's `assets/modern/music/bird_room_fugue.mid`, for
//!    harpsichord, pizzicato strings and winds;
//!  * underwater in the fishbowl, `assets/modern/music/fishbowl_pool.mid`,
//!    for celesta, mallets and a theremin;
//!  * `assets/modern/music/dog_arrival.mid` while the dog is about, the
//!    scene's own music waiting meanwhile;
//!  * `assets/modern/music/alley_brawl_theme.mid` once the dog has caught the
//!    cat and the two brawl: a four-bar loop of brass, clarinet,
//!    honky-tonk, xylophone, pizzicato and drums;
//!  * the sleeping dogs room's `assets/modern/music/dogs_room.mid`, a tuba,
//!    trombone, clarinet, xylophone and honky-tonk romp with drums;
//!  * `assets/modern/music/stinger_fall_out_of_room.mid`, a few seconds of
//!    tumbling xylophone and clarinet and a wah-wah trombone, once, when the
//!    cat falls out of a room;
//!  * the bonus climb's `assets/modern/music/bonus_climb.mid`, a melody for
//!    celesta, xylophone, vibraphone, marimba and pizzicato that stops where
//!    the climb does, and `bonus_climb_trill.mid`, the trill it ends on (a longer one,
//!    `bonus_climb_trill_long.mid`, for a climb that went high);
//!  * the love scene's `assets/modern/music/cupid_win_grandpiano_stinger.mid`, a
//!    grand piano ragtime of about six seconds, played once, while the cat
//!    and the one it loves are together.

use std::io::Cursor;
use std::sync::Arc;

use log::warn;
use rodio::{OutputStream, Sink, Source};
use rustysynth::{MidiFile, MidiFileSequencer, SoundFont, Synthesizer, SynthesizerSettings};

const SOUND_FONT: &[u8] = include_bytes!("../../assets/modern/music/theme.sf2");
const TITLE: &[u8] = include_bytes!("../../assets/modern/music/title_sonata.mid");
const ALLEY: &[u8] = include_bytes!("../../assets/modern/music/alley_double_bass_celesta.mid");
const AVIARY: &[u8] = include_bytes!("../../assets/modern/music/bird_room_fugue.mid");
const POOL: &[u8] = include_bytes!("../../assets/modern/music/fishbowl_pool.mid");
const DOG: &[u8] = include_bytes!("../../assets/modern/music/dog_arrival.mid");
const DOGS: &[u8] = include_bytes!("../../assets/modern/music/dogs_room.mid");
const STINGER: &[u8] = include_bytes!("../../assets/modern/music/stinger_fall_out_of_room.mid");
const CLIMB: &[u8] = include_bytes!("../../assets/modern/music/bonus_climb.mid");
const CLIMB_TRILL: &[u8] = include_bytes!("../../assets/modern/music/bonus_climb_trill.mid");
const CLIMB_TRILL_LONG: &[u8] =
    include_bytes!("../../assets/modern/music/bonus_climb_trill_long.mid");
const LOVE: &[u8] = include_bytes!("../../assets/modern/music/cupid_win_grandpiano_stinger.mid");
const BRAWL: &[u8] = include_bytes!("../../assets/modern/music/alley_brawl_theme.mid");

const SAMPLE_RATE: u32 = 44_100;
/// Samples rendered at a time, each side.
const BLOCK: usize = 512;

/// A piece of the modern look's music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Title,
    Alley,
    /// The bird cage room's.
    Aviary,
    /// The dog's, wherever it turns up.
    Dog,
    /// Underwater in the fishbowl.
    Pool,
    /// The dog has caught the cat, and the two brawl.
    Brawl,
    /// The sleeping dogs room's.
    Dogs,
    /// The cat falls out of a room: played once.
    Stinger,
    /// The bonus climb's melody, cut off where the climb ends.
    Climb,
    /// What the bonus climb ends on.
    ClimbTrill,
    /// What a high climb ends on.
    ClimbTrillLong,
    /// The cat has won Cupid's room: the love scene.
    Love,
}

impl Piece {
    fn midi(self) -> &'static [u8] {
        match self {
            Piece::Title => TITLE,
            Piece::Alley => ALLEY,
            Piece::Aviary => AVIARY,
            Piece::Dog => DOG,
            Piece::Pool => POOL,
            Piece::Brawl => BRAWL,
            Piece::Dogs => DOGS,
            Piece::Stinger => STINGER,
            Piece::Climb => CLIMB,
            Piece::ClimbTrill => CLIMB_TRILL,
            Piece::ClimbTrillLong => CLIMB_TRILL_LONG,
            Piece::Love => LOVE,
        }
    }

    /// How loud, to match the others.
    fn volume(self) -> f32 {
        match self {
            Piece::Title => 1.0,
            Piece::Alley => 0.5,
            Piece::Aviary => 0.5,
            Piece::Dog => 0.6,
            Piece::Pool => 0.5,
            Piece::Brawl => 0.6,
            Piece::Dogs => 0.5,
            Piece::Stinger => 0.7,
            Piece::Climb => 0.6,
            Piece::ClimbTrill => 0.6,
            Piece::ClimbTrillLong => 0.6,
            Piece::Love => 0.8,
        }
    }
}

/// The music, while it plays: its output and what it plays into.
pub(crate) struct Music {
    font: Option<Arc<SoundFont>>,
    files: [Option<Arc<MidiFile>>; 12],
    playing: Option<(Piece, OutputStream, Sink)>,
    /// The stinger's end, while it sounds.
    stinging: Option<std::time::Instant>,
    /// The scene's piece, paused while the dog's plays.
    waiting: Option<(Piece, OutputStream, Sink)>,
}

impl Music {
    pub(crate) fn new() -> Self {
        Self {
            font: None,
            files: std::array::from_fn(|_| None),
            playing: None,
            waiting: None,
            stinging: None,
        }
    }

    /// Is a stinger still sounding? (The scene's music waits for it.)
    pub(crate) fn stinging(&self) -> bool {
        self.stinging
            .is_some_and(|end| std::time::Instant::now() < end)
    }

    /// Is `piece` playing?
    pub(crate) fn is_playing(&self, piece: Piece) -> bool {
        self.playing.as_ref().is_some_and(|(p, ..)| *p == piece)
    }

    /// Play `piece` from its beginning, over and over until stopped (what
    /// else is playing stops). No sound device, or music that won't load: no
    /// music (a warning).
    pub(crate) fn start(&mut self, piece: Piece) {
        if self.is_playing(piece) {
            return;
        }
        if piece == Piece::Dog || piece == Piece::Brawl {
            // the scene's music waits for the dog to go; the brawl takes the
            // dog's own place
            if let Some(scene) = self.playing.take() {
                if scene.0 == Piece::Dog {
                    scene.2.stop();
                } else {
                    scene.2.pause();
                    self.waiting = Some(scene);
                }
            }
        } else {
            if let Some((_, _, dog)) = self.playing.take() {
                dog.stop();
            }
            if let Some(scene) = self.waiting.take_if(|w| w.0 == piece) {
                scene.2.play();
                self.playing = Some(scene);
                return;
            }
            self.waiting = None;
        }
        let n = piece as usize;
        if self.font.is_none() {
            match SoundFont::new(&mut Cursor::new(SOUND_FONT)) {
                Ok(f) => self.font = Some(Arc::new(f)),
                Err(e) => {
                    warn!("music: the sound font won't load: {e:?}");
                    return;
                }
            }
        }
        if self.files[n].is_none() {
            match MidiFile::new(&mut Cursor::new(piece.midi())) {
                Ok(m) => self.files[n] = Some(Arc::new(m)),
                Err(e) => {
                    warn!("music: {piece:?} won't load: {e:?}");
                    return;
                }
            }
        }
        let (Some(font), Some(midi)) = (&self.font, &self.files[n]) else {
            return;
        };
        let settings = SynthesizerSettings::new(SAMPLE_RATE as i32);
        let synth = match Synthesizer::new(font, &settings) {
            Ok(s) => s,
            Err(e) => {
                warn!("music: no synthesizer: {e:?}");
                return;
            }
        };
        let mut sequencer = MidiFileSequencer::new(synth);
        let once = matches!(
            piece,
            Piece::Stinger | Piece::Climb | Piece::ClimbTrill | Piece::ClimbTrillLong | Piece::Love
        );
        sequencer.play(midi, !once);
        // The ones played once go out before the scene's music comes back.
        // (The climb is stopped by the trill, and its length is then moot.)
        if once {
            self.stinging = Some(
                std::time::Instant::now()
                    + std::time::Duration::from_secs_f64(midi.get_length() + 0.5),
            );
        }
        let output = OutputStream::try_default()
            .map_err(|e| e.to_string())
            .and_then(|(stream, handle)| {
                Sink::try_new(&handle)
                    .map(|sink| (stream, sink))
                    .map_err(|e| e.to_string())
            });
        match output {
            Ok((stream, sink)) => {
                sink.set_volume(piece.volume());
                sink.append(Rendered::new(sequencer));
                self.playing = Some((piece, stream, sink));
            }
            Err(e) => warn!("music: no sound output: {e}"),
        }
    }

    /// Stop the music, what waits too.
    pub(crate) fn stop(&mut self) {
        for (_, _, sink) in self.playing.take().into_iter().chain(self.waiting.take()) {
            sink.stop();
        }
    }
}

/// The sequencer's music as a stereo stream of samples.
struct Rendered {
    sequencer: MidiFileSequencer,
    left: Vec<f32>,
    right: Vec<f32>,
    /// The next sample to hand out (interleaved: even left, odd right).
    at: usize,
}

impl Rendered {
    fn new(sequencer: MidiFileSequencer) -> Self {
        Self {
            sequencer,
            left: vec![0.0; BLOCK],
            right: vec![0.0; BLOCK],
            at: 2 * BLOCK,
        }
    }
}

impl Iterator for Rendered {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at == 2 * BLOCK {
            self.sequencer.render(&mut self.left, &mut self.right);
            self.at = 0;
        }
        let i = self.at / 2;
        let sample = if self.at.is_multiple_of(2) {
            self.left[i]
        } else {
            self.right[i]
        };
        self.at += 1;
        Some(sample)
    }
}

impl Source for Rendered {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plays(piece: Piece) -> (f64, bool) {
        let font = Arc::new(SoundFont::new(&mut Cursor::new(SOUND_FONT)).expect("sound font"));
        let midi = Arc::new(MidiFile::new(&mut Cursor::new(piece.midi())).expect("music"));
        let synth = Synthesizer::new(&font, &SynthesizerSettings::new(SAMPLE_RATE as i32))
            .expect("synthesizer");
        let mut sequencer = MidiFileSequencer::new(synth);
        sequencer.play(&midi, false);
        // Four seconds in, it sounds.
        let mut rendered = Rendered::new(sequencer);
        let loud = (0..SAMPLE_RATE as usize * 4)
            .filter_map(|_| rendered.next())
            .any(|s| s.abs() > 0.01);
        (midi.get_length(), loud)
    }

    #[test]
    fn the_title_theme_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Title);
        // The piece is about three minutes long.
        assert!((170.0..200.0).contains(&length), "{length}");
        assert!(loud);
    }

    #[test]
    fn the_alley_music_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Alley);
        // The piece is about four and a half minutes long.
        assert!((260.0..300.0).contains(&length), "{length}");
        assert!(loud);
    }

    #[test]
    fn the_bird_rooms_music_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Aviary);
        assert!(length > 30.0, "{length}");
        assert!(loud);
    }

    #[test]
    fn the_pools_music_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Pool);
        assert!(length > 30.0, "{length}");
        assert!(loud);
    }

    #[test]
    fn the_brawl_music_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Brawl);
        // four bars, to go round and round
        assert!((4.0..10.0).contains(&length), "{length}");
        assert!(loud);
    }

    #[test]
    fn the_dogs_rooms_music_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Dogs);
        assert!(length > 30.0, "{length}");
        assert!(loud);
    }

    #[test]
    fn the_bonus_climb_and_its_trill_play_from_the_sound_font() {
        for piece in [Piece::Climb, Piece::ClimbTrill, Piece::ClimbTrillLong] {
            let (length, loud) = plays(piece);
            assert!((1.0..30.0).contains(&length), "{piece:?} {length}");
            assert!(loud);
        }
    }

    #[test]
    fn the_love_scenes_piano_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Love);
        assert!((4.0..9.0).contains(&length), "{length}");
        assert!(loud);
    }

    #[test]
    fn the_stinger_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Stinger);
        assert!((1.0..8.0).contains(&length), "{length}");
        assert!(loud);
    }

    #[test]
    fn the_dogs_music_plays_from_its_sound_font() {
        let (length, loud) = plays(Piece::Dog);
        assert!(length > 30.0, "{length}");
        assert!(loud);
    }
}
