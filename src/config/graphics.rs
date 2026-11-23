use serde::{Deserialize, Serialize};

/// How the game is drawn.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// The original CGA screen.
    #[default]
    Original,
    /// The original screen with vector art drawn over it.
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
    /// The look at start; F10 switches while playing.
    #[serde(default)]
    pub look: Look,
}
