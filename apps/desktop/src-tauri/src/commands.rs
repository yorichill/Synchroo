use detector::DetectedGame;
use engine_generator::config::GameConfig;
use engine_generator::{Generator, PlayerSettings};
use net_server::multidata::ServerOptions;
use net_server::{RoomSnapshot, ServerHandle, SynchroServer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::Manager;
use tokio::sync::Mutex;

/// Game configs shipped inside the app.
const GAME_CONFIGS: &[&str] = &[
    include_str!("../../../../packages/game-configs/hollow-knight/config.yml"),
    include_str!("../../../../packages/game-configs/silksong/config.yml"),
    include_str!("../../../../packages/game-configs/alttp/config.yml"),
    include_str!("../../../../packages/game-configs/ocarina-of-time/config.yml"),
    include_str!("../../../../packages/game-configs/elden-ring/config.yml"),
    include_str!("../../../../packages/game-configs/dragon-age-origins/config.yml"),
];

pub fn game_configs() -> Result<Vec<GameConfig>, String> {
    GAME_CONFIGS
        .iter()
        .map(|yaml| GameConfig::from_yaml(yaml).map_err(|e| e.to_string()))
        .collect()
}

/// Servers started by this launcher, by session id.
#[derive(Default)]
pub struct AppState {
    sessions: Mutex<HashMap<String, RunningSession>>,
}

struct RunningSession {
    server: ServerHandle,
    port: u16,
    dir: PathBuf,
}

#[tauri::command]
pub async fn detect_games() -> Result<Vec<DetectedGame>, String> {
    Ok(detector::detect_all())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GameSummary {
    pub game_id: String,
    pub name: String,
    pub locations: usize,
    pub items: usize,
}

#[tauri::command]
pub async fn list_games() -> Result<Vec<GameSummary>, String> {
    Ok(game_configs()?
        .into_iter()
        .map(|c| GameSummary {
            game_id: c.game_id,
            name: c.name,
            locations: c.locations.len(),
            items: c.items.iter().map(|i| i.count as usize).sum(),
        })
        .collect())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionConfig {
    pub seed: Option<u64>,
    pub slots: Vec<SlotConfig>,
    pub port: u16,
    pub password: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SlotConfig {
    pub name: String,
    pub game: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub seed: u64,
    pub port: u16,
    /// Folder holding multidata.json, spoiler.txt and the saved room state.
    pub dir: String,
}

/// Generate a seed for the given slots and host it.
#[tauri::command]
pub async fn create_session(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    config: SessionConfig,
) -> Result<SessionInfo, String> {
    let sessions_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("sessions");
    let (info, running) = launch(config, &sessions_dir).await?;
    state
        .sessions
        .lock()
        .await
        .insert(info.session_id.clone(), running);
    Ok(info)
}

/// Generate, save under `sessions_dir/<seed name>/` and start the server.
async fn launch(
    config: SessionConfig,
    sessions_dir: &std::path::Path,
) -> Result<(SessionInfo, RunningSession), String> {
    if config.slots.is_empty() {
        return Err("Ajoute au moins un joueur.".into());
    }
    if let Some(s) = config.slots.iter().find(|s| s.name.trim().is_empty()) {
        return Err(format!("Un joueur sur {} n'a pas de nom.", s.game));
    }
    let seed = config.seed.unwrap_or_else(rand_seed);
    let players: Vec<PlayerSettings> = config
        .slots
        .iter()
        .map(|s| PlayerSettings {
            name: s.name.trim().to_string(),
            game: s.game.clone(),
            options: Default::default(),
        })
        .collect();
    let server_options = ServerOptions {
        password: config.password.filter(|p| !p.is_empty()),
        ..Default::default()
    };
    let configs = game_configs()?;
    let result = tokio::task::spawn_blocking(move || {
        Generator::new(seed).generate(&configs, &players, server_options)
    })
    .await
    .map_err(|e| e.to_string())??;

    let session_id = result.multidata.seed_name.clone();
    let dir = sessions_dir.join(&session_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&result.multidata).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("multidata.json"), json).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("spoiler.txt"), &result.spoiler).map_err(|e| e.to_string())?;

    let server = SynchroServer::bind(
        ([0, 0, 0, 0], config.port).into(),
        result.multidata,
        Some(dir.join("room.json")),
    )
    .await
    .map_err(|e| format!("Impossible d'ouvrir le port {} : {e}", config.port))?
    .spawn()
    .map_err(|e| e.to_string())?;
    let port = server.addr.port();
    let info = SessionInfo {
        session_id,
        seed,
        port,
        dir: dir.display().to_string(),
    };
    Ok((info, RunningSession { server, port, dir }))
}

#[tauri::command]
pub async fn stop_server(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    let session = state.sessions.lock().await.remove(&session_id);
    match session {
        Some(s) => {
            s.server.stop().await;
            Ok(())
        }
        None => Err(format!("Aucune session {session_id} en cours.")),
    }
}

#[derive(Debug, Serialize)]
pub struct SessionState {
    pub session_id: String,
    pub port: u16,
    pub dir: String,
    pub room: RoomSnapshot,
}

#[tauri::command]
pub async fn get_session_state(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<SessionState, String> {
    let sessions = state.sessions.lock().await;
    let s = sessions
        .get(&session_id)
        .ok_or_else(|| format!("Aucune session {session_id} en cours."))?;
    let room = s.server.room.lock().await.snapshot();
    Ok(SessionState {
        session_id,
        port: s.port,
        dir: s.dir.display().to_string(),
        room,
    })
}

#[tauri::command]
pub async fn list_sessions(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.sessions.lock().await.keys().cloned().collect())
}

fn rand_seed() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn launch_generates_saves_and_hosts_a_hollow_knight_session() {
        let dir = std::env::temp_dir().join(format!("synchro-test-{}", rand_seed()));
        let config = SessionConfig {
            seed: Some(5),
            slots: vec![
                SlotConfig {
                    name: "Alice".into(),
                    game: "hollow-knight".into(),
                },
                SlotConfig {
                    name: "Bob".into(),
                    game: "hollow-knight".into(),
                },
            ],
            port: 0,
            password: None,
        };
        let (info, running) = launch(config, &dir).await.unwrap();
        assert!(dir.join(&info.session_id).join("multidata.json").exists());
        assert!(dir.join(&info.session_id).join("spoiler.txt").exists());
        assert_ne!(info.port, 0);
        let snapshot = running.server.room.lock().await.snapshot();
        assert_eq!(snapshot.players.len(), 2);
        assert_eq!(snapshot.players[0].total_locations, 203);
        running.server.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn launch_refuses_unnamed_players() {
        let config = SessionConfig {
            seed: Some(1),
            slots: vec![SlotConfig {
                name: " ".into(),
                game: "hollow-knight".into(),
            }],
            port: 0,
            password: None,
        };
        let err = launch(config, &std::env::temp_dir()).await.err().unwrap();
        assert!(err.contains("nom"));
    }

    #[test]
    fn bundled_configs_load() {
        let configs = game_configs().unwrap();
        assert_eq!(configs.len(), 6);
        assert!(configs.iter().any(|c| c.game_id == "hollow-knight"));
    }
}
