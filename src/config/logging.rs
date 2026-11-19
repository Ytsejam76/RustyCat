use env_logger::{Builder, WriteStyle};
use log::LevelFilter;
use serde::{Deserialize, Serialize};
use std::env;

use super::Config;

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LogStyle {
    Auto,
    #[default]
    Always,
    Never,
}

impl LogStyle {
    fn to_write_style(self) -> WriteStyle {
        match self {
            LogStyle::Auto => WriteStyle::Auto,
            LogStyle::Always => WriteStyle::Always,
            LogStyle::Never => WriteStyle::Never,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct LoggingConfig {
    #[serde(default = "default_global_level")]
    pub level: LevelFilter,

    #[serde(default)]
    pub style: LogStyle,

    #[serde(default = "default_modules_string")]
    pub modules: String,
}

fn default_global_level() -> LevelFilter {
    LevelFilter::Debug
}

fn default_modules_string() -> String {
    "wgpu_core=warn, \
     wgpu_hal=warn, \
     naga=warn, \
     cat::sound::player=warn, \
     cat_state=warn, \
     alley_cat=debug, \
     cga=warn, \
     utils=warn, \
     keyboard=warn"
        .to_string()
}

fn is_external_module(name: &str) -> bool {
    matches!(name, "wgpu_core" | "wgpu_hal" | "naga")
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: default_global_level(),
            style: LogStyle::Always,
            modules: default_modules_string(),
        }
    }
}

fn parse_level(s: &str) -> Option<LevelFilter> {
    match s.to_ascii_lowercase().as_str() {
        "off" => Some(LevelFilter::Off),
        "error" => Some(LevelFilter::Error),
        "warn" | "warning" => Some(LevelFilter::Warn),
        "info" => Some(LevelFilter::Info),
        "debug" => Some(LevelFilter::Debug),
        "trace" => Some(LevelFilter::Trace),
        _ => None,
    }
}

fn parse_style(s: &str) -> Option<LogStyle> {
    match s.to_ascii_lowercase().as_str() {
        "auto" => Some(LogStyle::Auto),
        "always" => Some(LogStyle::Always),
        "never" => Some(LogStyle::Never),
        _ => None,
    }
}

fn parse_module_levels(spec: &str) -> Vec<(String, LevelFilter)> {
    let mut out = Vec::new();

    // comma-separated: "wgpu_core=warn, cga=warn, alley_cat=debug"
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        let (raw_name, level_str) = match part.split_once('=') {
            Some(p) => p,
            None => {
                eprintln!("Ignoring invalid logging module spec: {:?}", part);
                continue;
            }
        };

        let raw_name = raw_name.trim();
        let level_str = level_str.trim();

        if raw_name.is_empty() {
            eprintln!("Ignoring logging module with empty name in {:?}", part);
            continue;
        }

        // Resolve to full module path
        let full_name = if raw_name.starts_with("cat::") {
            // already fully-qualified internal module
            raw_name.to_string()
        } else if is_external_module(raw_name) {
            // known external crates left as-is
            raw_name.to_string()
        } else if raw_name.contains("::") {
            // treat e.g. "sound::player" as "cat::sound::player"
            format!("rusty_cat::{}", raw_name)
        } else {
            // bare name like "cga", "alley_cat", "utils" -> internal: "cat::<name>"
            format!("rusty_cat::{}", raw_name)
        };

        if let Some(level) = parse_level(level_str) {
            out.push((full_name, level));
        } else {
            eprintln!(
                "Ignoring logging module {:?} with invalid level {:?}",
                full_name, level_str
            );
        }
    }

    out
}

pub(crate) fn init_logging(cfg: &Config) {
    // Start from config
    let mut level = cfg.logging.level;
    let mut style = cfg.logging.style;
    let mut modules_spec = cfg.logging.modules.clone();

    if let Ok(s) = env::var("ALLEY_CAT_LOGLEVEL") {
        if let Some(l) = parse_level(&s) {
            level = l;
        } else {
            eprintln!(
                "Invalid ALLEY_CAT_LOGLEVEL {:?}, keeping config value {:?}",
                s, level
            );
        }
    }

    // ALLEY_CAT_LOG_MODULES overrides logging.modules string
    if let Ok(s) = env::var("ALLEY_CAT_LOG_MODULES") {
        modules_spec = s;
    }

    if let Ok(s) = env::var("MY_LOG_STYLE") {
        if let Some(sty) = parse_style(&s) {
            style = sty;
        } else {
            eprintln!(
                "Invalid MY_LOG_STYLE {:?}, keeping config value {:?}",
                s, style
            );
        }
    }

    let mut builder = Builder::new();

    builder.filter(None, level);

    for (module, lvl) in parse_module_levels(&modules_spec) {
        eprintln!("Parsing {module} with level: {lvl}");
        builder.filter_module(&module, lvl);
    }

    builder.write_style(style.to_write_style());

    builder.init();
}
