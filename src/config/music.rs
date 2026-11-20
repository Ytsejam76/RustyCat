use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SoundBackend {
    #[default]
    PcSpeaker,
    Midi,
}

/// How the eel shock buzz is played.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BuzzStyle {
    /// A steady buzz.
    #[default]
    Smooth,
    /// Closer to the original: the buzz stutters on every frame while the
    /// game waits for vertical retrace and calls the BIOS.
    Original,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicConfig {
    #[serde(default = "default_sound_enabled")]
    pub enabled: bool,

    #[serde(default)]
    pub backend: SoundBackend,

    #[serde(default, alias = "port")]
    pub midi_port: Option<usize>,

    #[serde(default = "default_midi_program", alias = "program")]
    pub midi_program: u8,

    #[serde(default)]
    pub eel_buzz: BuzzStyle,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            enabled: default_sound_enabled(),
            backend: SoundBackend::default(),
            midi_port: None,
            midi_program: default_midi_program(),
            eel_buzz: BuzzStyle::default(),
        }
    }
}

fn default_sound_enabled() -> bool {
    true
}

fn default_midi_program() -> u8 {
    11
}
