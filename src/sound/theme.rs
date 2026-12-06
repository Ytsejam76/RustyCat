//! The modern look's title music: `assets/modern/music/title_sonata.mid`, a
//! ragtime in sonata form for piano and double bass, about three minutes,
//! looping (made by `tools/music/sonata.py`), played with a small SoundFont
//! cut from FluidR3_GM (just its piano and
//! double bass: `tools/music/sf2_subset.py`; MIT licensed, see
//! `licenses/`). It is synthesised as it plays (`rustysynth`), into an
//! output of its own.

use std::io::Cursor;
use std::sync::Arc;

use log::warn;
use rodio::{OutputStream, Sink, Source};
use rustysynth::{MidiFile, MidiFileSequencer, SoundFont, Synthesizer, SynthesizerSettings};

const SOUND_FONT: &[u8] = include_bytes!("../../assets/modern/music/theme.sf2");
const THEME: &[u8] = include_bytes!("../../assets/modern/music/title_sonata.mid");

const SAMPLE_RATE: u32 = 44_100;
/// Samples rendered at a time, each side.
const BLOCK: usize = 512;

/// The theme, while it plays: its output and what it plays into.
pub(crate) struct TitleTheme {
    music: Option<(Arc<SoundFont>, Arc<MidiFile>)>,
    playing: Option<(OutputStream, Sink)>,
}

impl TitleTheme {
    pub(crate) fn new() -> Self {
        Self {
            music: None,
            playing: None,
        }
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Start the theme from its beginning, over and over until stopped. No
    /// sound device, or music that won't load: no theme (a warning).
    pub(crate) fn start(&mut self) {
        if self.playing.is_some() {
            return;
        }
        if self.music.is_none() {
            let font = SoundFont::new(&mut Cursor::new(SOUND_FONT));
            let midi = MidiFile::new(&mut Cursor::new(THEME));
            match (font, midi) {
                (Ok(f), Ok(m)) => self.music = Some((Arc::new(f), Arc::new(m))),
                (f, m) => {
                    warn!("title theme won't load: {:?} {:?}", f.err(), m.err());
                    return;
                }
            }
        }
        let Some((font, midi)) = &self.music else {
            return;
        };
        let settings = SynthesizerSettings::new(SAMPLE_RATE as i32);
        let synth = match Synthesizer::new(font, &settings) {
            Ok(s) => s,
            Err(e) => {
                warn!("title theme: no synthesizer: {e:?}");
                return;
            }
        };
        let mut sequencer = MidiFileSequencer::new(synth);
        sequencer.play(midi, true);
        let output = OutputStream::try_default()
            .map_err(|e| e.to_string())
            .and_then(|(stream, handle)| {
                Sink::try_new(&handle)
                    .map(|sink| (stream, sink))
                    .map_err(|e| e.to_string())
            });
        match output {
            Ok((stream, sink)) => {
                sink.append(Rendered::new(sequencer));
                self.playing = Some((stream, sink));
            }
            Err(e) => warn!("title theme: no sound output: {e}"),
        }
    }

    /// Stop the theme.
    pub(crate) fn stop(&mut self) {
        if let Some((_, sink)) = self.playing.take() {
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

    #[test]
    fn the_theme_plays_from_its_sound_font() {
        let font = Arc::new(SoundFont::new(&mut Cursor::new(SOUND_FONT)).expect("sound font"));
        let midi = Arc::new(MidiFile::new(&mut Cursor::new(THEME)).expect("theme"));
        // The piece is about three minutes long.
        assert!(
            (170.0..200.0).contains(&midi.get_length()),
            "{}",
            midi.get_length()
        );
        let synth = Synthesizer::new(&font, &SynthesizerSettings::new(SAMPLE_RATE as i32))
            .expect("synthesizer");
        let mut sequencer = MidiFileSequencer::new(synth);
        sequencer.play(&midi, false);
        // Two seconds in, it sounds.
        let mut rendered = Rendered::new(sequencer);
        let loud = (0..SAMPLE_RATE as usize * 4)
            .filter_map(|_| rendered.next())
            .any(|s| s.abs() > 0.01);
        assert!(loud);
    }
}
