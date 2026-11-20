use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use log::{debug, error, warn};
use std::sync::{Arc, Mutex};

use crate::clock_tick::ClockTick;
use crate::config::{BuzzStyle, Config, SoundBackend};
use crate::music::{NOTE_END_MARKER, note_divisor};
use crate::sound::buzz::{Boing, Buzz, Crackle, Growl, Scratch, Thud};
use crate::sound::midi_player::MidiSpeaker;
use crate::sound::pcspeaker::PcSpeaker;
use crate::sound_effects::{Divisor, Frequency};

pub const FREQ_OFFSET_INC: u32 = 0x15e; // CS:5994
pub const SOUND_BASE_1: u32 = 0x1200;
pub const SOUND_BASE_2: u32 = 0x1312;

#[derive(Debug, Clone)]
pub struct MusicState {
    timer: ClockTick,
    note_divisor_idx: usize,
    sheet: Option<&'static [u8]>,

    pub next_divisor: Divisor,
    pub some_music_counter: u32,     // u8, DS:5920
    pub some_other_timer: ClockTick, // u16, DS:5921
}

type Gen = Arc<Mutex<Option<Box<dyn Iterator<Item = f32> + Send>>>>;

#[derive(Clone)]
pub struct SoundPlayer {
    enabled: bool, // u8, DS:0000 — PC speaker enable
    backend: SoundBackend,
    midi_port: Option<usize>,
    midi_program: u8,
    eel_buzz: BuzzStyle,
    midi_conn: Option<Arc<Mutex<midir::MidiOutputConnection>>>,
    pub music: MusicState,

    // cpal bits
    _device: cpal::Device,
    _stream_config: StreamConfig,
    _sample_format: SampleFormat,
    _stream: Arc<Stream>, // keep stream alive
    generator: Gen,       // current source (SquareWave or other)
    sample_rate: u32,     // cached for SquareWave
}

struct TimedWave {
    inner: Box<dyn Iterator<Item = f32> + Send>,
    remaining_samples: u32,
}

impl Iterator for TimedWave {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining_samples == 0 {
            return None;
        }
        self.remaining_samples -= 1;
        self.inner.next()
    }
}

fn build_stream_switch(
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    generator: Gen,
) -> Result<Stream, cpal::BuildStreamError> {
    let err_fn = |e| error!("cpal stream error: {e}");
    match format {
        SampleFormat::F32 => build_stream_for::<f32>(device, config, generator, err_fn),
        SampleFormat::I16 => build_stream_for::<i16>(device, config, generator, err_fn),
        SampleFormat::U16 => build_stream_for::<u16>(device, config, generator, err_fn),
        _ => unreachable!("unexpected sample format"),
    }
}

fn build_stream_for<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    generator: Gen,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<Stream, cpal::BuildStreamError>
where
    T: Sample + FromSample<f32> + SizedSample + Send + 'static + cpal::SizedSample,
{
    let gen_arc = Arc::clone(&generator);

    device.build_output_stream(
        config,
        move |output: &mut [T], _| {
            if let Ok(mut guard) = gen_arc.try_lock() {
                if let Some(ref mut it) = *guard {
                    for out in output.iter_mut() {
                        let v = it.next().unwrap_or(0.0);
                        *out = T::from_sample(v);
                    }
                } else {
                    output.fill(T::from_sample(0.0));
                }
            } else {
                output.fill(T::from_sample(0.0));
            }
        },
        err_fn,
        None,
    )
}

impl SoundPlayer {
    pub fn new(config: &Config) -> Self {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .expect("No output device available");

        let out_conf = device
            .default_output_config()
            .expect("No default output config");
        let sample_format = out_conf.sample_format();
        let stream_config: StreamConfig = out_conf.into();
        let sample_rate = stream_config.sample_rate.0;

        let generator: Gen = Arc::new(Mutex::new(None));
        let stream = build_stream_switch(
            &device,
            &stream_config,
            sample_format,
            Arc::clone(&generator),
        )
        .expect("Failed to build cpal stream");
        stream.play().expect("Failed to start cpal stream");

        let midi_conn = if config.music.backend == SoundBackend::Midi {
            match crate::sound::midi_player::open_shared_midi_conn(config.music.midi_port) {
                Ok(conn) => Some(conn),
                Err(e) => {
                    warn!("Failed to open MIDI output: {e}");
                    None
                }
            }
        } else {
            None
        };

        let mut player = Self {
            enabled: config.music.enabled,
            backend: config.music.backend,
            midi_port: config.music.midi_port,
            midi_program: config.music.midi_program,
            eel_buzz: config.music.eel_buzz,
            midi_conn,
            _device: device,
            _stream_config: stream_config,
            _sample_format: sample_format,
            _stream: Arc::new(stream),
            generator,
            sample_rate,
            music: MusicState {
                timer: ClockTick::now(),
                note_divisor_idx: 0,
                sheet: None,

                next_divisor: Divisor(0),
                some_music_counter: 0,
                some_other_timer: ClockTick::now(),
            },
        };

        if !player.enabled {
            player.stop();
        }

        player
    }

    pub fn restart_music(&mut self) {
        self.music.note_divisor_idx = 0;
        self.music.timer = ClockTick::now();
    }

    pub fn set_sheet(&mut self, sheet: &'static [u8]) {
        self.music.sheet = Some(sheet);
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.stop();
        }
    }

    pub fn play_square_wave(&mut self, freq_hz: Frequency) {
        if !self.enabled {
            return;
        }

        let wave: Box<dyn Iterator<Item = f32> + Send> = match self.backend {
            SoundBackend::PcSpeaker => Box::new(PcSpeaker::new_with_freq(
                self.sample_rate,
                f32::from(freq_hz),
            )),
            SoundBackend::Midi => Box::new(MidiSpeaker::new_with_freq(
                self.sample_rate,
                f32::from(freq_hz),
                self.midi_port,
                self.midi_program,
                self.midi_conn.clone(),
            )),
        };

        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    pub fn play_timed_wave(&mut self, freq_hz: Frequency, duration_secs: f32) {
        if !self.enabled {
            return;
        }

        let samples = (duration_secs * self.sample_rate as f32).ceil() as u32;
        let samples = samples.max(1);
        let wave: Box<dyn Iterator<Item = f32> + Send> = match self.backend {
            SoundBackend::PcSpeaker => Box::new(PcSpeaker::new_with_freq(
                self.sample_rate,
                f32::from(freq_hz),
            )),
            SoundBackend::Midi => Box::new(MidiSpeaker::new_with_freq(
                self.sample_rate,
                f32::from(freq_hz),
                self.midi_port,
                self.midi_program,
                self.midi_conn.clone(),
            )),
        };

        let wave: Box<dyn Iterator<Item = f32> + Send> = Box::new(TimedWave {
            inner: wave,
            remaining_samples: samples,
        });

        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    /// CS:5797/57A6 — the bit-banged eel shock buzz.
    pub fn play_buzz(&mut self, duration_secs: f64) {
        if !self.enabled {
            return;
        }
        let wave: Box<dyn Iterator<Item = f32> + Send> =
            Box::new(Buzz::new(self.sample_rate, duration_secs, self.eel_buzz));
        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    /// CS:56F4/5704 — the bit-banged crackle of the spider's bite.
    pub fn play_crackle(&mut self, duration_secs: f64, pattern: [bool; 16]) {
        if !self.enabled {
            return;
        }
        let wave: Box<dyn Iterator<Item = f32> + Send> =
            Box::new(Crackle::new(self.sample_rate, duration_secs, pattern));
        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    /// CS:59CB — the bit-banged thump of the cat dropping into the alley.
    pub fn play_thud(&mut self) {
        if !self.enabled {
            return;
        }
        let wave: Box<dyn Iterator<Item = f32> + Send> = Box::new(Thud::new(self.sample_rate));
        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    /// CS:5691 — the bit-banged growl of a stirring dog.
    pub fn play_growl(&mut self, pattern: [bool; 32]) {
        if !self.enabled {
            return;
        }
        let wave: Box<dyn Iterator<Item = f32> + Send> =
            Box::new(Growl::new(self.sample_rate, pattern));
        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    /// CS:5A1C — the boing of an object hitting the cat.
    pub fn play_boing(&mut self, duration_secs: f64, table: [u16; 16]) {
        if !self.enabled {
            return;
        }
        let wave: Box<dyn Iterator<Item = f32> + Send> =
            Box::new(Boing::new(self.sample_rate, duration_secs, table));
        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    /// CS:5AC2 — the scratch of the cat landing where it hangs on.
    pub fn play_scratch(&mut self) {
        if !self.enabled {
            return;
        }
        let wave: Box<dyn Iterator<Item = f32> + Send> = Box::new(Scratch::new(self.sample_rate));
        if let Ok(mut g) = self.generator.lock() {
            *g = Some(wave);
        }
    }

    pub fn stop(&mut self) {
        if let Ok(mut g) = self.generator.lock() {
            *g = None; // silence
        }
    }

    // The original code uses a loop instruction for timing; on a 4.77 MHz CPU,
    // the loop instruction takes 17 cycles if the jump is taken, and 5 cycles
    // if not.
    // Each clock cycle is 1 / 4.77 MHz = 209.3 ns, thus a duration of 500 ms
    // amounts to approximately 2,384,000 cycles.
    //
    //  | Condition      | Cycles | Description                         |
    //  | -------------- | ------ | ----------------------------------- |
    //  | Jump taken     | 17     | Decrement CX, CX ≠ 0 → jump         |
    //  | Jump not taken | 5      | Decrement CX, CX = 0 → fall through |
    //
    /// CS:53B0 — music callback stepping through sheet
    pub fn play_music(&mut self) {
        let now = ClockTick::now();

        if !self.enabled || self.music.timer == now {
            return;
        }

        let Some(sheet) = self.music.sheet else {
            return;
        };

        if self.music.note_divisor_idx >= sheet.len() {
            // Unexpected: ran past sheet bounds; stop playback to avoid panic.
            warn!(
                "note index {} out of bounds (len={})",
                self.music.note_divisor_idx,
                sheet.len()
            );
            self.stop();
            return;
        }

        let note = sheet[self.music.note_divisor_idx];

        if note == NOTE_END_MARKER {
            self.stop();
            return;
        }

        self.music.note_divisor_idx += 1;
        let elapsed = now.since(self.music.timer);
        self.music.timer = now;

        if note == 0 {
            self.stop();
            return;
        }

        let Some(divisor) = note_divisor(note) else {
            warn!("note {note:#04x} outside the divisor table");
            self.stop();
            return;
        };
        let divisor = Divisor(divisor.into());

        debug!("elapsed: {elapsed:?}, now: {now:?}");

        self.play_square_wave(divisor.into());
    }

    /// CS:5883 / CS:594C — programs PIT + enables speaker (non-blocking)
    pub fn play_sound(&mut self, divisor: Divisor) {
        self.play_square_wave(divisor.into());
    }

    pub fn play_sound_duration(&mut self, divisor: Divisor, duration_ticks: u32) {
        if !self.enabled {
            return;
        }

        self.play_sound(divisor);
        if duration_ticks == 0 {
            return;
        }

        self.music.some_music_counter = duration_ticks;
        self.music.some_other_timer = ClockTick::now();
    }
}
