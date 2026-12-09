//! Other PC stores (Epic Games, GOG): games installed on this PC, matched to
//! Synchro's catalogue by name. Read locally, no account needed.

use std::path::Path;

use crate::{DetectedGame, LauncherType};

/// Lower-case letters and digits only, so "Hollow Knight™" matches "hollow knight".
pub fn normalize(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn matching(catalogue: &[(String, String)], title: &str) -> Option<(String, String)> {
    let title = normalize(title);
    catalogue
        .iter()
        .find(|(_, name)| normalize(name) == title)
        .cloned()
}

/// Epic Games: one JSON manifest per installed game.
pub fn detect_epic(catalogue: &[(String, String)]) -> Vec<DetectedGame> {
    let dir = std::env::var_os("ProgramData")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\ProgramData".into())
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    epic_in(&dir, catalogue)
}

fn epic_in(dir: &Path, catalogue: &[(String, String)]) -> Vec<DetectedGame> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| {
            let manifest: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
            let (game_id, name) = matching(catalogue, manifest.get("DisplayName")?.as_str()?)?;
            Some(DetectedGame {
                game_id,
                name,
                install_path: manifest.get("InstallLocation")?.as_str()?.to_string(),
                launcher: LauncherType::Epic,
            })
        })
        .collect()
}

/// GOG: installed games are listed in the registry by GOG Galaxy and the GOG installers.
#[cfg(windows)]
pub fn detect_gog(catalogue: &[(String, String)]) -> Vec<DetectedGame> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let Ok(games) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\WOW6432Node\\GOG.com\\Games")
    else {
        return vec![];
    };
    games
        .enum_keys()
        .flatten()
        .filter_map(|id| {
            let key = games.open_subkey(&id).ok()?;
            let title: String = key.get_value("gameName").ok()?;
            let path: String = key.get_value("path").ok()?;
            let (game_id, name) = matching(catalogue, &title)?;
            Some(DetectedGame {
                game_id,
                name,
                install_path: path,
                launcher: LauncherType::Gog,
            })
        })
        .collect()
}

#[cfg(not(windows))]
pub fn detect_gog(_catalogue: &[(String, String)]) -> Vec<DetectedGame> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epic_manifests_match_by_name() {
        let dir = std::env::temp_dir().join(format!("synchro-epic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.item"),
            r#"{"DisplayName":"Hollow Knight™","InstallLocation":"E:\\Epic\\HK"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("b.item"),
            r#"{"DisplayName":"Fortnite","InstallLocation":"E:\\Epic\\FN"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("c.txt"), "x").unwrap();
        let catalogue = vec![("hollow-knight".to_string(), "Hollow Knight".to_string())];
        let found = epic_in(&dir, &catalogue);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].game_id, "hollow-knight");
        assert_eq!(found[0].install_path, "E:\\Epic\\HK");
        std::fs::remove_dir_all(&dir).ok();
    }
}
