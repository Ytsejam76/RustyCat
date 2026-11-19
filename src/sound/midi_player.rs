// MIDI-backed "speaker" mirroring the PcSpeaker interface.
// Keeps the same public API and traits, but sends MIDI NoteOn/Off instead of generating audio.

#![allow(unused)]
use rodio::Source;
use std::cmp;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};
use midir::{ConnectError, MidiOutput, MidiOutputConnection};

const ENVELOPE_STEPS: u64 = 8;

#[derive(Clone, Copy)]
pub struct Envelope {
    pub attack_ms: u64,
    pub decay_ms: u64,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            attack_ms: 0,
            decay_ms: 120,
        }
    }
}

pub struct MidiSpeaker {
    // Output (to satisfy Source trait)
    sample_rate: u32,

    // PIT-ish bookkeeping so set_reload behaves like PcSpeaker
    fin: f64, // 1_193_182 Hz
    n: u16,   // reload value (PIT divisior)
    enabled: bool,

    // MIDI state
    conn: Option<Arc<Mutex<MidiOutputConnection>>>,
    channel: u8,  // 0..15
    velocity: u8, // 1..127
    active_note: Option<u8>,
    envelope: Envelope,
    envelope_level: u8,
    program: u8,
}

impl MidiSpeaker {
    /// Default: 44_100 Hz, N=2, disabled. Tries to open first MIDI out port.
    pub fn new(
        port_index: Option<usize>,
        shared_conn: Option<Arc<Mutex<MidiOutputConnection>>>,
    ) -> Self {
        let mut s = Self {
            sample_rate: 44_100,
            fin: 1_193_182.0,
            n: 2,
            enabled: false,
            conn: shared_conn.or_else(|| {
                open_midi_out("RustyCat-midi", port_index)
                    .ok()
                    .map(Mutex::new)
                    .map(Arc::new)
            }),
            channel: 0,
            velocity: 100,
            active_note: None,
            envelope: Envelope::default(),
            envelope_level: 0,
            program: 11,
        };
        s
    }

    /// Initialize with frequency (Hz), enabled.
    pub fn new_with_freq(
        sample_rate: u32,
        freq_hz: f32,
        port_index: Option<usize>,
        program: u8,
        shared_conn: Option<Arc<Mutex<MidiOutputConnection>>>,
    ) -> Self {
        let mut s = Self::new(port_index, shared_conn);
        s.program = program.min(127);

        s.set_channel(0);
        let _ = s.bank_select(0, Some(0)); // GM bank (often optional)
        let _ = s.program_change(s.program); // default timbre

        s.set_sample_rate(sample_rate);
        s.set_frequency_hz(freq_hz as f64);
        s.set_enabled(true);
        s
    }

    /// Initialize with PIT reload N, enabled.
    pub fn new_with_reload(
        sample_rate: u32,
        n: u16,
        port_index: Option<usize>,
        program: u8,
        shared_conn: Option<Arc<Mutex<MidiOutputConnection>>>,
    ) -> Self {
        let mut s = Self::new(port_index, shared_conn);
        s.program = program.min(127);

        s.set_channel(0);
        let _ = s.bank_select(0, Some(0));
        let _ = s.program_change(s.program);

        s.set_sample_rate(sample_rate);
        s.set_reload(n);
        s.set_enabled(true);
        s
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        self.sample_rate = sr;
    }

    /// Behaves like PcSpeaker: N maps to f ≈ fin / N (PIT mode 3 fundamental).
    pub fn set_reload(&mut self, n: u16) {
        self.n = n.max(1);
        let f = self.fin / (self.n as f64);
        self.retune_midi(f);
    }

    pub fn set_frequency_hz(&mut self, freq: f64) {
        // Keep n roughly coherent for callers that read it back somewhere else
        self.n = (self.fin / freq.max(1.0))
            .round()
            .clamp(1.0, u16::MAX as f64) as u16;
        self.retune_midi(freq);
    }

    /// Gate enable/disable, sends NoteOn/NoteOff as needed.
    pub fn set_enabled(&mut self, en: bool) {
        if en == self.enabled {
            return;
        }
        self.enabled = en;
        if !self.has_conn() {
            return;
        }
        if en {
            let f = self.current_freq_hz();
            self.send_note_on(freq_to_midi_note_u8(f), self.velocity)
                .ok();
        } else {
            self.send_note_off_active(true).ok();
        }
    }

    /// One “audio” sample. Emits silence; exists to mirror PcSpeaker API and Source/Iterator.
    pub fn next_sample(&mut self) -> f32 {
        0.0
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn current_freq_hz(&self) -> f64 {
        self.fin / (self.n as f64)
    }

    fn retune_midi(&mut self, freq_hz: f64) {
        if !self.enabled || !self.has_conn() {
            return;
        }
        let nn = freq_to_midi_note_u8(freq_hz);
        // Avoid redundant retunes
        if self.active_note == Some(nn) {
            return;
        }
        // Stop prior note (if any), then start the new one
        self.send_note_off_active(false).ok();
        self.send_note_on(nn, self.velocity).ok();
    }

    fn has_conn(&self) -> bool {
        self.conn.is_some()
    }

    fn send_note_on(&mut self, note: u8, vel: u8) -> Result<(), midir::SendError> {
        if let Some(conn) = self.conn.as_ref() {
            if let Ok(mut conn) = conn.lock() {
                let status = 0x90 | (self.channel & 0x0F);
                Self::apply_attack_conn(&mut conn, self.channel, vel, self.envelope.attack_ms);
                conn.send(&[status, note, vel])?;
                self.active_note = Some(note);
                self.envelope_level = vel;
            }
        }
        Ok(())
    }

    fn send_note_off_active(&mut self, decay: bool) -> Result<(), midir::SendError> {
        if let (Some(conn), Some(nn)) = (self.conn.as_ref(), self.active_note.take()) {
            if let Ok(mut conn) = conn.lock() {
                if decay {
                    Self::apply_decay_conn(
                        &mut conn,
                        self.channel,
                        self.envelope_level,
                        self.envelope.decay_ms,
                    );
                }
                let status = 0x80 | (self.channel & 0x0F);
                conn.send(&[status, nn, 0])?;
            }
        }
        Ok(())
    }
    /// Set the MIDI channel (0..15). Use 9 for GM drums.
    pub fn set_channel(&mut self, ch: u8) {
        self.channel = ch & 0x0F;
    }

    /// Select instrument (GM program 0..127) on current channel.
    pub fn program_change(&mut self, program0_127: u8) -> Result<(), String> {
        if let Some(conn) = self.conn.as_ref() {
            if let Ok(mut conn) = conn.lock() {
                let status = 0xC0 | (self.channel & 0x0F);
                conn.send(&[status, program0_127])
                    .map_err(|e| format!("program change: {e}"))?;
                // track as "active_note" is separate; this just changes timbre
            }
        }
        Ok(())
    }

    /// Select bank (send CC0/CC32). Many synths require a Program Change after this.
    pub fn bank_select(&mut self, msb: u8, lsb: Option<u8>) -> Result<(), String> {
        if let Some(conn) = self.conn.as_ref() {
            if let Ok(mut conn) = conn.lock() {
                let st = 0xB0 | (self.channel & 0x0F);
                conn.send(&[st, 0, msb])
                    .map_err(|e| format!("bank MSB: {e}"))?; // CC0
                if let Some(lsb) = lsb {
                    conn.send(&[st, 32, lsb])
                        .map_err(|e| format!("bank LSB: {e}"))?; // CC32
                }
            }
        }
        Ok(())
    }

    fn send_expression(conn: &mut MidiOutputConnection, channel: u8, level: u8) {
        let status = 0xB0 | (channel & 0x0F);
        let _ = conn.send(&[status, 11, level]);
    }

    fn apply_attack_conn(conn: &mut MidiOutputConnection, channel: u8, vel: u8, attack_ms: u64) {
        if attack_ms == 0 {
            Self::send_expression(conn, channel, vel);
            return;
        }
        let steps = ENVELOPE_STEPS.max(1);
        let step_ms = cmp::max(attack_ms / steps, 1);
        for i in 0..steps {
            let level = (u64::from(vel) * (i + 1) / steps) as u8;
            Self::send_expression(conn, channel, level);
            thread::sleep(Duration::from_millis(step_ms));
        }
    }

    fn apply_decay_conn(conn: &mut MidiOutputConnection, channel: u8, start: u8, decay_ms: u64) {
        if decay_ms == 0 || start == 0 {
            return;
        }
        let steps = ENVELOPE_STEPS.max(1);
        let step_ms = cmp::max(decay_ms / steps, 1);
        for i in 0..steps {
            let level = start.saturating_sub((u64::from(start) * (i + 1) / steps) as u8);
            Self::send_expression(conn, channel, level);
            thread::sleep(Duration::from_millis(step_ms));
        }
    }
}

impl Drop for MidiSpeaker {
    fn drop(&mut self) {
        if let (Some(conn), Some(nn)) = (self.conn.as_ref(), self.active_note.take()) {
            let channel = self.channel;
            let level = self.envelope_level;
            let decay_ms = self.envelope.decay_ms;
            decay_and_silence_async(Arc::clone(conn), channel, nn, level, decay_ms);
        } else if let Some(conn) = self.conn.as_ref() {
            let channel = self.channel;
            if let Ok(mut conn) = conn.lock() {
                let _ = conn.send(&[0xB0 | (channel & 0x0F), 123, 0]);
            }
        }
    }
}

impl Iterator for MidiSpeaker {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        Some(self.next_sample())
    }
}

impl Source for MidiSpeaker {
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

// --------- helpers ---------
fn open_midi_out(client_name: &str, port_index: Option<usize>) -> Result<MidiOutputConnection> {
    let midi_out = MidiOutput::new(client_name).map_err(|e| anyhow!("MIDI init failed: {e}"))?;

    let ports = midi_out.ports();
    if ports.is_empty() {
        return Err(anyhow!(
            "No MIDI output ports found. Open a soft synth or virtual output."
        ));
    }

    let idx = port_index.unwrap_or(0);
    let port = ports.get(idx).ok_or_else(|| {
        anyhow!(
            "Requested MIDI port index {} not available (found {}).",
            idx,
            ports.len()
        )
    })?;

    midi_out
        .connect(port, client_name)
        .map_err(|e| anyhow!("MIDI connect failed: {e}"))
}

pub(crate) fn open_shared_midi_conn(
    port_index: Option<usize>,
) -> Result<Arc<Mutex<MidiOutputConnection>>> {
    open_midi_out("RustyCat-midi", port_index).map(|c| Arc::new(Mutex::new(c)))
}

fn freq_to_midi_note_u8(freq_hz: f64) -> u8 {
    if freq_hz <= 0.0 {
        return 0;
    }
    let n = 69.0 + 12.0 * (freq_hz / 440.0).log2();
    n.round().clamp(0.0, 127.0) as u8
}

fn apply_decay_owned(conn: &mut MidiOutputConnection, channel: u8, start: u8, decay_ms: u64) {
    if decay_ms == 0 || start == 0 {
        return;
    }
    let steps = ENVELOPE_STEPS.max(1);
    let step_ms = cmp::max(decay_ms / steps, 1);
    for i in 0..steps {
        let level = start.saturating_sub((u64::from(start) * (i + 1) / steps) as u8);
        let _ = conn.send(&[0xB0 | (channel & 0x0F), 11, level]);
        thread::sleep(Duration::from_millis(step_ms));
    }
}

fn decay_and_silence_async(
    conn: Arc<Mutex<MidiOutputConnection>>,
    channel: u8,
    note: u8,
    level: u8,
    decay_ms: u64,
) {
    thread::spawn(move || {
        if let Ok(mut conn) = conn.lock() {
            if level > 0 {
                apply_decay_owned(&mut conn, channel, level, decay_ms);
            }
            let _ = conn.send(&[0x80 | (channel & 0x0F), note, 0]);
            let _ = conn.send(&[0xB0 | (channel & 0x0F), 123, 0]);
        }
    });
}
