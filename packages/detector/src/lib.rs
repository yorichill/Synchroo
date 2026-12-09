pub mod emulator;
pub mod steam;
pub mod stores;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedGame {
    pub game_id: String,
    pub name: String,
    pub install_path: String,
    pub launcher: LauncherType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LauncherType {
    Steam,
    Cemu,
    Ryujinx,
    RetroArch,
    Project64,
    Native,
    Epic,
    Gog,
    /// Added by hand in the library.
    Manual,
}

/// Which sources to look in.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    pub steam: bool,
    pub epic: bool,
    pub gog: bool,
    /// (game id, name) of every catalogue game, for matching store titles.
    pub catalogue: Vec<(String, String)>,
}

pub fn detect_all(sources: &Sources) -> Vec<DetectedGame> {
    let mut games = vec![];
    if sources.steam {
        games.extend(steam::detect());
    }
    if sources.epic {
        games.extend(stores::detect_epic(&sources.catalogue));
    }
    if sources.gog {
        games.extend(stores::detect_gog(&sources.catalogue));
    }
    games
}
