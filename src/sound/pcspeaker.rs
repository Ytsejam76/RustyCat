// pcspeaker.rs
// DOSBox-style PC Speaker generator: PIT mode-3 timing, odd-N duty, edge-applied reload,
// tiny FIR pre-smoother, DC-block + gentle LPF. Works as Iterator<Item=f32> and rodio::Source.

#![allow(unused)]
use rodio::Source;
use std::time::Duration;

pub struct PcSpeaker {
    // Output
    sample_rate: u32, // prefer 44_100 for DOSBox A/B

    // PIT
    fin: f64, // 1_193_182 Hz
    tick_time: f64,

    // Current count and half-cycle lengths (in PIT ticks)
    n: u16,
    hi_ticks: u32,
    lo_ticks: u32,

    // Phase state
    level: f64,        // +1 or -1 (OUT)
    t_until_edge: f64, // seconds until next toggle

    // Reload handling (applied on next edge)
    pending_n: Option<u16>,

    // Enable/gating
    enabled: bool,
    click_impulse: f64, // one-sample impulse on gate toggles

    // Filters
    // Tiny FIR (1,2,1)/4 pre-smoother to tame top-end aliasing
    fir_z1: f64,
    fir_z2: f64,

    // DC blocker state
    dc_prev_x: f64,
    dc_prev_y: f64,
    dc_a: f64,

    // One-pole LPF state
    lpf_y: f64,
    lpf_b: f64,
}

impl Default for PcSpeaker {
    fn default() -> Self {
        Self::new()
    }
}

impl PcSpeaker {
    /// Default: 44_100 Hz, PIT initialized to N=2, output disabled.
    pub fn new() -> Self {
        let sample_rate = 44_100;
        let fin = 1_193_182.0_f64;
        let tick_time = 1.0 / fin;
        let n = 2u16;
        let (hi, lo) = Self::hl(n);
        Self {
            sample_rate,
            fin,
            tick_time,
            n,
            hi_ticks: hi,
            lo_ticks: lo,
            level: 1.0, // PIT OUT starts high
            t_until_edge: (hi as f64) * tick_time,
            pending_n: None,
            enabled: false,
            click_impulse: 0.0,
            fir_z1: 0.0,
            fir_z2: 0.0,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
            dc_a: 0.9982, // DC-block pole (~20–30 Hz at 44.1k)
            lpf_y: 0.0,
            lpf_b: Self::lpf_coeff(sample_rate, 5500.0), // gentle top roll-off
        }
    }

    /// Convenience ctor: sets sample rate, frequency, enables output.
    pub fn new_with_freq(sample_rate: u32, freq_hz: f32) -> Self {
        let mut s = Self::new();
        s.set_sample_rate(sample_rate);
        s.set_frequency_hz(freq_hz as f64);
        s.set_enabled(true);
        s
    }

    /// Convenience ctor: sets sample rate, PIT reload N, enables output.
    pub fn new_with_reload(sample_rate: u32, n: u16) -> Self {
        let mut s = Self::new();
        s.set_sample_rate(sample_rate);
        s.set_reload(n);
        s.set_enabled(true);
        s
    }

    /// Update sample rate (recomputes LPF coeff).
    pub fn set_sample_rate(&mut self, sr: u32) {
        self.sample_rate = sr.max(8000);
        self.lpf_b = Self::lpf_coeff(self.sample_rate, 5500.0);
    }

    /// Set PIT reload N (≥2). Applied at the *next edge* (phase-continuous).
    pub fn set_reload(&mut self, n: u16) {
        self.pending_n = Some(n.max(2));
    }

    /// Convenience: set by frequency (f ≈ fin / (2*N)).
    pub fn set_frequency_hz(&mut self, freq: f64) {
        let n = (self.fin / (2.0 * freq)).round().clamp(2.0, 65535.0) as u16;
        self.set_reload(n);
    }

    /// Enable/disable speaker; inject small click on change.
    pub fn set_enabled(&mut self, en: bool) {
        if en != self.enabled {
            self.enabled = en;
            self.click_impulse = if en { 0.22 } else { -0.22 };
        }
    }

    /// Pull one filtered sample.
    pub fn next_sample(&mut self) -> f32 {
        let mut rem = self.dt();
        let mut acc = 0.0;

        if !self.enabled {
            // Still emit any pending one-sample click
            return self.take_click() as f32;
        }

        while rem > 0.0 {
            if self.t_until_edge <= rem {
                // integrate up to edge
                acc += self.level * self.t_until_edge;
                rem -= self.t_until_edge;

                // Edge: toggle level
                self.level = -self.level;

                // Apply pending N exactly at edge (phase-continuous)
                if let Some(newn) = self.pending_n.take() {
                    self.n = newn;
                    let (hi, lo) = Self::hl(newn);
                    self.hi_ticks = hi;
                    self.lo_ticks = lo;
                }

                // schedule next half-cycle
                let ticks = if self.level > 0.0 {
                    self.hi_ticks
                } else {
                    self.lo_ticks
                };
                self.t_until_edge = (ticks as f64) * self.tick_time;
            } else {
                // no edge inside this remainder
                acc += self.level * rem;
                self.t_until_edge -= rem;
                rem = 0.0;
            }
        }

        // Average over dt, headroom, add click, then filter
        let avg = acc / self.dt();
        let x = avg * 0.56 + self.take_click(); // ~-5 dBFS headroom
        self.post_filter(x)
    }

    #[inline]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    #[inline]
    fn dt(&self) -> f64 {
        1.0 / (self.sample_rate as f64)
    }

    #[inline]
    fn hl(n: u16) -> (u32, u32) {
        let n = n.max(2);
        if n & 1 == 0 {
            // even N: perfect 50%
            let h = (n / 2) as u32;
            (h, h)
        } else {
            // odd N: hi=(N+1)/2, lo=(N-1)/2
            ((n as u32).div_ceil(2), ((n as u32) - 1) / 2)
        }
    }

    fn lpf_coeff(sr: u32, fc: f64) -> f64 {
        1.0 - (-2.0 * std::f64::consts::PI * fc / (sr as f64)).exp()
    }

    #[inline]
    fn take_click(&mut self) -> f64 {
        let c = self.click_impulse;
        self.click_impulse = 0.0;
        c
    }

    fn post_filter(&mut self, x_raw: f64) -> f32 {
        let x_smooth = (self.fir_z2 + 2.0 * self.fir_z1 + x_raw) * 0.25;
        self.fir_z2 = self.fir_z1;
        self.fir_z1 = x_raw;

        // DC-block: y[n] = x[n] - x[n-1] + a*y[n-1]
        let y_dc = x_smooth - self.dc_prev_x + self.dc_a * self.dc_prev_y;
        self.dc_prev_x = x_smooth;
        self.dc_prev_y = y_dc;

        // One-pole LPF: y += b*(x - y)
        self.lpf_y += self.lpf_b * (y_dc - self.lpf_y);
        self.lpf_y as f32
    }
}

// Iterator for sinks that expect `Iterator<Item=f32> + Send`
impl Iterator for PcSpeaker {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        Some(self.next_sample())
    }
}

// rodio::Source implementation (so you can `sink.append(spk)`)
impl Source for PcSpeaker {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod render {
    use super::*;

    /// Plays `art/music/alley_beat_beeps.txt` (made by
    /// `tools/music/beeper_to_midi.py`) through this speaker, as the game
    /// plays a beep (`SoundPlayer::play_timed_wave`: a speaker started afresh
    /// for the beep, which lasts a count of PIT cycles, then silence), and
    /// writes `art/music/alley_beat.wav`.
    #[test]
    #[ignore = "renders a file for listening"]
    fn render_alley_beat_wav() {
        const RATE: u32 = 48_000;
        let list = std::fs::read_to_string("art/music/alley_beat_beeps.txt")
            .expect("run tools/music/beeper_to_midi.py first");
        let mut out: Vec<f32> = Vec::new();
        for line in list.lines() {
            let f: Vec<f64> = line.split(' ').map(|v| v.parse().unwrap()).collect();
            let (at, divisor, counts) = (f[0], f[1], f[2]);
            // The pitch as the game asks for it (`Frequency::from(Divisor)`).
            let hz = 1_193_182.0_f32 / (2.0 * divisor as f32);
            let samples = ((counts / 1_193_182.0 * RATE as f64).ceil() as usize).max(1);
            let first = (at * RATE as f64) as usize;
            if out.len() < first + samples {
                out.resize(first + samples, 0.0);
            }
            let mut speaker = PcSpeaker::new_with_freq(RATE, hz);
            for slot in &mut out[first..first + samples] {
                *slot = speaker.next_sample();
            }
        }
        out.resize(out.len() + RATE as usize / 5, 0.0);
        let data: Vec<u8> = out
            .iter()
            .flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
            .collect();
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes()); // PCM
        wav.extend(1u16.to_le_bytes()); // mono
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 2).to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        std::fs::write("art/music/alley_beat.wav", wav).unwrap();
    }
}
