//! One-click install of the Archipelago worlds (`.apworld`) that sessions with
//! Elden Ring, Breath of the Wild or Silksong need, into Archipelago's
//! `custom_worlds` folder. Each file comes from the URL pinned in the game's
//! config and is checked against its SHA-256 before it is written.

use crate::commands::game_configs;
use crate::settings::Settings;
use engine_generator::archipelago::ArchipelagoInstall;
use engine_generator::config::WorldSource;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest world accepted (the biggest today is ~3 MB).
const MAX_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WorldState {
    /// The pinned version is in custom_worlds.
    Installed,
    /// A file with that name is there, but not the pinned version.
    OtherVersion,
    Missing,
}

#[derive(Debug, Serialize)]
pub struct WorldStatus {
    pub game_id: String,
    pub name: String,
    pub file: String,
    pub version: String,
    pub homepage: String,
    pub license: String,
    /// Direct download of the pinned file.
    pub url: String,
    pub state: WorldState,
}

#[derive(Debug, Serialize)]
pub struct WorldsReport {
    /// Archipelago folder in use; None when none was found.
    pub archipelago_dir: Option<String>,
    pub worlds: Vec<WorldStatus>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn archipelago_dir(settings: &Settings) -> Result<Option<PathBuf>, String> {
    let chosen = settings.archipelago_dir.trim();
    if chosen.is_empty() {
        return Ok(ArchipelagoInstall::detect().map(|i| i.dir));
    }
    ArchipelagoInstall::find(Path::new(chosen))
        .map(|i| Some(i.dir))
        .ok_or_else(|| format!("{chosen} n'est pas un dossier Archipelago."))
}

fn state_of(custom_worlds: &Path, world: &WorldSource) -> WorldState {
    match std::fs::read(custom_worlds.join(&world.file)) {
        Ok(bytes) if sha256_hex(&bytes) == world.sha256 => WorldState::Installed,
        Ok(_) => WorldState::OtherVersion,
        Err(_) => WorldState::Missing,
    }
}

pub fn report(settings: &Settings) -> Result<WorldsReport, String> {
    let dir = archipelago_dir(settings)?;
    let custom = dir.as_ref().map(|d| d.join("custom_worlds"));
    let worlds = game_configs()?
        .into_iter()
        .filter_map(|c| {
            let world = c.world?;
            Some(WorldStatus {
                state: custom
                    .as_deref()
                    .map_or(WorldState::Missing, |cw| state_of(cw, &world)),
                game_id: c.game_id,
                name: c.name,
                file: world.file,
                version: world.version,
                homepage: world.homepage,
                url: world.url,
                license: world.license,
            })
        })
        .collect();
    Ok(WorldsReport {
        archipelago_dir: dir.map(|d| d.display().to_string()),
        worlds,
    })
}

/// Download `world`, check it, and write it to `custom_worlds` (atomically).
pub fn install(world: &WorldSource, custom_worlds: &Path) -> Result<(), String> {
    let response = ureq::get(&world.url)
        .call()
        .map_err(|e| format!("Téléchargement impossible ({}) : {e}", world.url))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_SIZE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Téléchargement interrompu : {e}"))?;
    if bytes.len() as u64 > MAX_SIZE {
        return Err("Fichier trop gros : téléchargement refusé.".into());
    }
    let got = sha256_hex(&bytes);
    if got != world.sha256 {
        return Err(format!(
            "Le fichier téléchargé ne correspond pas à la version attendue ({}), rien n'a été installé.",
            world.version
        ));
    }
    std::fs::create_dir_all(custom_worlds).map_err(|e| e.to_string())?;
    let tmp = custom_worlds.join(format!(".{}.download", world.file));
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, custom_worlds.join(&world.file)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Impossible d'écrire dans {} : {e}", custom_worlds.display())
    })
}

pub fn install_game_world(settings: &Settings, game_id: &str) -> Result<(), String> {
    let config = game_configs()?
        .into_iter()
        .find(|c| c.game_id == game_id)
        .ok_or_else(|| format!("Jeu inconnu : {game_id}"))?;
    let world = config
        .world
        .ok_or_else(|| format!("{} n'a pas de monde à installer.", config.name))?;
    let dir = archipelago_dir(settings)?.ok_or(
        "Archipelago est introuvable : installe-le, ou indique son dossier dans Paramètres → Archipelago.",
    )?;
    install(&world, &dir.join("custom_worlds"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Serve `body` once over HTTP on a free local port; returns its URL.
    fn serve_once(body: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/world.apworld", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        url
    }

    fn world(url: String, body: &[u8]) -> WorldSource {
        WorldSource {
            file: "test.apworld".into(),
            version: "1.0".into(),
            url,
            sha256: sha256_hex(body),
            homepage: "https://example.org".into(),
            license: "MIT".into(),
        }
    }

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!(
            "synchro-worlds-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    #[test]
    fn installs_a_checked_world() {
        let body = b"PK fake apworld".to_vec();
        let w = world(serve_once(body.clone()), &body);
        let dir = temp().join("custom_worlds");
        assert_eq!(state_of(&dir, &w), WorldState::Missing);
        install(&w, &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("test.apworld")).unwrap(), body);
        assert_eq!(state_of(&dir, &w), WorldState::Installed);
        std::fs::write(dir.join("test.apworld"), b"older").unwrap();
        assert_eq!(state_of(&dir, &w), WorldState::OtherVersion);
        std::fs::remove_dir_all(temp()).ok();
    }

    #[test]
    fn refuses_a_file_with_the_wrong_hash() {
        let w = world(serve_once(b"tampered".to_vec()), b"expected");
        let dir = temp().join("refused");
        let err = install(&w, &dir).unwrap_err();
        assert!(err.contains("ne correspond pas"), "{err}");
        assert!(!dir.join("test.apworld").exists());
        std::fs::remove_dir_all(temp()).ok();
    }
}
