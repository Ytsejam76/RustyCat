use serde::{Deserialize, Serialize};

/// How the game is drawn.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// The original CGA screen (`look = "classic"`; `"original"` is accepted
    /// too).
    #[serde(rename = "classic", alias = "original")]
    Original,
    /// The original screen with vector art drawn over it (`look = "modern"`,
    /// the default).
    #[default]
    Modern,
}

impl Look {
    pub fn toggled(self) -> Self {
        match self {
            Look::Original => Look::Modern,
            Look::Modern => Look::Original,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsConfig {
    /// The look the game starts in; F10 switches while playing.
    #[serde(default)]
    pub look: Look,
    /// The modern look keeps the pictures it draws for a window size in a
    /// cache, and drops them once that size hasn't been used for this many
    /// runs of the game (`cache_keep_runs = 30`).
    #[serde(default = "default_keep_runs")]
    pub cache_keep_runs: u32,
    /// The most the cache's pictures may take, in megabytes; past it those
    /// of the window sizes unused the longest go first. 0, the default, sets
    /// no limit.
    #[serde(default)]
    pub cache_max_mb: u32,
}

fn default_keep_runs() -> u32 {
    30
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self {
            look: Look::default(),
            cache_keep_runs: default_keep_runs(),
            cache_max_mb: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        graphics: GraphicsConfig,
    }

    fn look(toml_text: &str) -> Look {
        toml::from_str::<File>(toml_text)
            .expect("parses")
            .graphics
            .look
    }

    #[test]
    fn keeps_pictures_thirty_runs_unless_told() {
        let keep = |t: &str| {
            toml::from_str::<File>(t)
                .expect("parses")
                .graphics
                .cache_keep_runs
        };
        assert_eq!(keep(""), 30);
        assert_eq!(keep("[graphics]\ncache_keep_runs = 5"), 5);
        let most = |t: &str| {
            toml::from_str::<File>(t)
                .expect("parses")
                .graphics
                .cache_max_mb
        };
        assert_eq!(most(""), 0);
        assert_eq!(most("[graphics]\ncache_max_mb = 200"), 200);
    }

    #[test]
    fn looks_by_name_and_default() {
        assert_eq!(look(""), Look::Modern);
        assert_eq!(look("[graphics]\nlook = \"modern\""), Look::Modern);
        assert_eq!(look("[graphics]\nlook = \"classic\""), Look::Original);
        assert_eq!(look("[graphics]\nlook = \"original\""), Look::Original);
    }
}
