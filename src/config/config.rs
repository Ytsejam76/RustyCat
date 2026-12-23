use serde::{Deserialize, Serialize};
use std::{env, fs, io, path::PathBuf};

use crate::config::{GraphicsConfig, LoggingConfig, ModernSoundConfig, MusicConfig, init_logging};

const CONFIG_DIR_NAME: &str = "RustyCat";
const CONFIG_FILE_NAME: &str = "config.toml";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub fullscreen: bool,

    #[serde(default = "default_window_scale")]
    pub window_scale: u32,

    #[serde(default)]
    pub music: MusicConfig,

    #[serde(default)]
    pub modern_sound: ModernSoundConfig,

    #[serde(default)]
    pub graphics: GraphicsConfig,

    #[serde(default)]
    pub(crate) logging: LoggingConfig,

    /// Path to the original `cat.exe` the game data is read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_exe: Option<PathBuf>,
}

fn default_window_scale() -> u32 {
    3
}

impl Default for Config {
    fn default() -> Self {
        Self {
            fullscreen: false,
            window_scale: default_window_scale(),
            music: MusicConfig::default(),
            modern_sound: ModernSoundConfig::default(),
            graphics: GraphicsConfig::default(),
            logging: LoggingConfig::default(),
            game_exe: None,
        }
    }
}

/// On Linux: $HOME/.config/RustyCat/config.toml
/// Elsewhere: ./config.toml
pub fn default_config_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        let home = env::var_os("HOME").unwrap_or_default();
        let mut path = PathBuf::from(home);
        path.push(".config");
        path.push(CONFIG_DIR_NAME);
        path.push(CONFIG_FILE_NAME);
        path
    }

    #[cfg(not(target_os = "linux"))]
    {
        let mut path = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        path.push(CONFIG_FILE_NAME);
        path
    }
}

pub fn load() -> Config {
    let path = default_config_path();

    match fs::read_to_string(&path) {
        Ok(contents) => match toml::from_str::<Config>(&contents) {
            Ok(cfg) => cfg,
            Err(err) => {
                eprintln!(
                    "Failed to parse config at {}: {} – using defaults",
                    path.display(),
                    err
                );
                Config::default()
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let cfg = Config::default();
            if let Err(err) = save(&cfg) {
                eprintln!(
                    "Failed to write default config to {}: {}",
                    path.display(),
                    err
                );
            }
            cfg
        }
        Err(err) => {
            eprintln!(
                "Failed to read config at {}: {} – using defaults",
                path.display(),
                err
            );
            Config::default()
        }
    }
}

pub fn save(cfg: &Config) -> io::Result<()> {
    let path = default_config_path();

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let toml = toml::to_string_pretty(cfg).map_err(io::Error::other)?;

    fs::write(path, toml)
}

impl Config {
    pub fn logging(&self) {
        init_logging(self);
    }
}
