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

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct GraphicsConfig {
    /// The look the game starts in; F10 switches while playing.
    #[serde(default)]
    pub look: Look,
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
    fn looks_by_name_and_default() {
        assert_eq!(look(""), Look::Modern);
        assert_eq!(look("[graphics]\nlook = \"modern\""), Look::Modern);
        assert_eq!(look("[graphics]\nlook = \"classic\""), Look::Original);
        assert_eq!(look("[graphics]\nlook = \"original\""), Look::Original);
    }
}
