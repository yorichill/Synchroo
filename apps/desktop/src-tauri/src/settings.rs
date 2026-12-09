//! Launcher settings, saved as `settings.json` in the app data folder.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_PORT: u16 = 38281;
pub const DEFAULT_OVERLAY_PORT: u16 = 38283;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// "dark", "light" or "system".
    pub theme: String,
    /// Name shown to others when joining a session from the launcher.
    pub display_name: String,
    /// Port proposed for new sessions.
    pub default_port: u16,
    /// Archipelago install folder; empty = look in the usual folders.
    pub archipelago_dir: String,
    /// Serve the OBS overlay while a session runs.
    pub overlay_enabled: bool,
    pub overlay_port: u16,
    /// Games added by hand in the library.
    pub manual_games: Vec<ManualGame>,
    /// Where Synchro looks for games, each one the user's choice.
    pub connections: Connections,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Connections {
    /// Detect games installed with Steam.
    pub steam: bool,
    /// Also read the Steam account signed in on this PC (name, games it holds).
    pub steam_account: bool,
    /// SteamID64 of the account to use; empty = the last one signed in on this PC.
    pub steam_account_id: String,
    pub epic: bool,
    pub gog: bool,
    /// Emulator folders given by hand (the usual folders are searched anyway).
    pub emulators: Vec<ManualEmulator>,
}

impl Default for Connections {
    fn default() -> Self {
        Self {
            steam: true,
            steam_account: false,
            steam_account_id: String::new(),
            epic: true,
            gog: true,
            emulators: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManualEmulator {
    pub kind: detector::emulator::EmulatorKind,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManualGame {
    pub game_id: String,
    pub install_path: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            display_name: String::new(),
            default_port: DEFAULT_PORT,
            archipelago_dir: String::new(),
            overlay_enabled: true,
            overlay_port: DEFAULT_OVERLAY_PORT,
            manual_games: Vec::new(),
            connections: Connections::default(),
        }
    }
}

impl Settings {
    /// Read `settings.json` from `dir`; defaults when missing or unreadable.
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        self.validate()?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("settings.json"), json).map_err(|e| e.to_string())
    }

    pub fn validate(&self) -> Result<(), String> {
        if !matches!(
            self.theme.as_str(),
            "dark" | "light" | "system" | "pastel" | "pastel-night"
        ) {
            return Err(format!("Thème inconnu : {}", self.theme));
        }
        if self.default_port == 0 || self.overlay_port == 0 {
            return Err("Les ports doivent être entre 1 et 65535.".into());
        }
        let id = self.connections.steam_account_id.trim();
        if !id.is_empty() && (id.len() != 17 || !id.chars().all(|c| c.is_ascii_digit())) {
            return Err(
                "Un identifiant Steam (SteamID64) fait 17 chiffres, par exemple 76561198000000000."
                    .into(),
            );
        }
        let emulators = &self.connections.emulators;
        if emulators
            .iter()
            .enumerate()
            .any(|(i, e)| emulators[..i].iter().any(|o| o.kind == e.kind))
        {
            return Err("Un seul dossier par émulateur.".into());
        }
        if self.default_port == self.overlay_port {
            return Err("Le port de l'overlay doit être différent de celui du serveur.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("synchro-settings-{}", std::process::id()));
        assert_eq!(Settings::load(&dir), Settings::default());
        let s = Settings {
            theme: "light".into(),
            display_name: "Yori".into(),
            manual_games: vec![ManualGame {
                game_id: "elden-ring".into(),
                install_path: "D:/Games/ELDEN RING".into(),
            }],
            ..Default::default()
        };
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), s);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(s.default_port, DEFAULT_PORT);
        assert!(s.overlay_enabled);
        assert!(s.connections.steam);
        assert!(!s.connections.steam_account, "the Steam account is opt-in");
    }

    #[test]
    fn rejects_bad_values() {
        let bad_theme = Settings {
            theme: "pink".into(),
            ..Default::default()
        };
        assert!(bad_theme.validate().is_err());
        let same_ports = Settings {
            overlay_port: DEFAULT_PORT,
            ..Default::default()
        };
        assert!(same_ports.validate().is_err());
    }
}
