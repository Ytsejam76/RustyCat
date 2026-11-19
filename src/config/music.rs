use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SoundBackend {
    #[default]
    PcSpeaker,
    Midi,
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
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            enabled: default_sound_enabled(),
            backend: SoundBackend::default(),
            midi_port: None,
            midi_program: default_midi_program(),
        }
    }
}

fn default_sound_enabled() -> bool {
    true
}

fn default_midi_program() -> u8 {
    11
}
