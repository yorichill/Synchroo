use crate::settings::{ManualGame, Settings};
use detector::DetectedGame;
use engine_generator::config::{GameConfig, GeneratorKind};
use engine_generator::{generate_session, PlayerSettings};
use net_server::multidata::ServerOptions;
use net_server::overlay::{spawn_overlay, OverlayHandle};
use net_server::protocol::{client_status, permission};
use net_server::room::RoomState;
use net_server::{MultiData, RoomSnapshot, ServerHandle, SynchroServer};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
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
    include_str!("../../../../packages/game-configs/breath-of-the-wild/config.yml"),
    include_str!("../../../../packages/game-configs/horizon-zero-dawn/config.yml"),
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
    overlay: Option<OverlayHandle>,
    port: u16,
    dir: PathBuf,
}

impl RunningSession {
    async fn stop(self) {
        if let Some(o) = self.overlay {
            o.stop().await;
        }
        self.server.stop().await;
    }

    fn overlay_url(&self) -> Option<String> {
        self.overlay
            .as_ref()
            .map(|o| format!("http://localhost:{}/", o.addr.port()))
    }
}

fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

fn sessions_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("sessions"))
}

// ── Settings ────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_settings(app: tauri::AppHandle) -> Result<Settings, String> {
    Ok(Settings::load(&data_dir(&app)?))
}

#[tauri::command]
pub async fn save_settings(app: tauri::AppHandle, settings: Settings) -> Result<Settings, String> {
    settings.save(&data_dir(&app)?)?;
    Ok(settings)
}

// ── Library ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn detect_games(app: tauri::AppHandle) -> Result<Vec<DetectedGame>, String> {
    let settings = Settings::load(&data_dir(&app)?);
    let c = &settings.connections;
    let sources = detector::Sources {
        steam: c.steam,
        epic: c.epic,
        gog: c.gog,
        catalogue: game_configs()?
            .into_iter()
            .map(|g| (g.game_id, g.name))
            .collect(),
    };
    let mut games = tokio::task::spawn_blocking(move || detector::detect_all(&sources))
        .await
        .map_err(|e| e.to_string())?;
    games.extend(manual_games(&settings.manual_games)?);
    Ok(games)
}

/// Games added by hand, shown like detected ones (launcher "manual").
fn manual_games(list: &[ManualGame]) -> Result<Vec<DetectedGame>, String> {
    let configs = game_configs()?;
    Ok(list
        .iter()
        .map(|m| DetectedGame {
            game_id: m.game_id.clone(),
            name: configs
                .iter()
                .find(|c| c.game_id == m.game_id)
                .map_or_else(|| m.game_id.clone(), |c| c.name.clone()),
            install_path: m.install_path.clone(),
            launcher: detector::LauncherType::Manual,
        })
        .collect())
}

#[tauri::command]
pub async fn add_manual_game(
    app: tauri::AppHandle,
    game_id: String,
    install_path: String,
) -> Result<Settings, String> {
    if !game_configs()?.iter().any(|c| c.game_id == game_id) {
        return Err(format!("Jeu inconnu : {game_id}"));
    }
    let path = install_path.trim();
    if path.is_empty() {
        return Err("Indique le dossier du jeu.".into());
    }
    if !Path::new(path).is_dir() {
        return Err(format!("Le dossier {path} n'existe pas."));
    }
    let dir = data_dir(&app)?;
    let mut settings = Settings::load(&dir);
    settings.manual_games.retain(|g| g.game_id != game_id);
    settings.manual_games.push(ManualGame {
        game_id,
        install_path: path.to_string(),
    });
    settings.save(&dir)?;
    Ok(settings)
}

#[tauri::command]
pub async fn remove_manual_game(
    app: tauri::AppHandle,
    game_id: String,
) -> Result<Settings, String> {
    let dir = data_dir(&app)?;
    let mut settings = Settings::load(&dir);
    settings.manual_games.retain(|g| g.game_id != game_id);
    settings.save(&dir)?;
    Ok(settings)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GameSummary {
    pub game_id: String,
    pub name: String,
    pub locations: usize,
    pub items: usize,
    /// "native" or "archipelago" (generated by the user's Archipelago install).
    pub generator: GeneratorKind,
    pub notes: Option<String>,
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
            generator: c.generator,
            notes: c.notes,
        })
        .collect())
}

// ── Archipelago worlds ──────────────────────────────────────────────────────

#[tauri::command]
pub async fn list_worlds(app: tauri::AppHandle) -> Result<crate::worlds::WorldsReport, String> {
    let settings = Settings::load(&data_dir(&app)?);
    tokio::task::spawn_blocking(move || crate::worlds::report(&settings))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_world(
    app: tauri::AppHandle,
    game_id: String,
) -> Result<crate::worlds::WorldsReport, String> {
    let settings = Settings::load(&data_dir(&app)?);
    tokio::task::spawn_blocking(move || {
        crate::worlds::install_game_world(&settings, &game_id)?;
        crate::worlds::report(&settings)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// https pages, and Steam's own install/run links for the bundled Steam games.
fn allowed_url(url: &str) -> bool {
    if url.contains(['"', '\'', ' ', '\n']) {
        return false;
    }
    if url.starts_with("https://") {
        return true;
    }
    ["steam://install/", "steam://run/", "steam://store/"]
        .iter()
        .any(|prefix| {
            url.strip_prefix(prefix)
                .and_then(|id| id.parse::<u32>().ok())
                .is_some_and(|id| {
                    detector::steam::SYNCHRO_STEAM_GAMES
                        .iter()
                        .any(|g| g.0 == id)
                })
        })
}

/// Open a project page in the browser, or a Steam link in Steam.
#[tauri::command]
pub async fn open_url(url: String) -> Result<(), String> {
    if !allowed_url(&url) {
        return Err("Adresse refusée.".into());
    }
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", &url]);
        c
    } else {
        let mut c = std::process::Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        });
        c.arg(&url);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct ConnectionsStatus {
    /// None when the Steam connection is off.
    pub steam: Option<detector::steam::SteamStatus>,
    pub emulators: Vec<detector::emulator::FoundEmulator>,
}

/// What each connection finds on this PC, as the user set them up.
#[tauri::command]
pub async fn connections_status(app: tauri::AppHandle) -> Result<ConnectionsStatus, String> {
    let c = Settings::load(&data_dir(&app)?).connections;
    tokio::task::spawn_blocking(move || ConnectionsStatus {
        steam: c
            .steam
            .then(|| detector::steam::status(c.steam_account, &c.steam_account_id)),
        emulators: detector::emulator::find_all(
            &c.emulators
                .iter()
                .map(|e| (e.kind, e.path.clone()))
                .collect::<Vec<_>>(),
        ),
    })
    .await
    .map_err(|e| e.to_string())
}

// ── Network ─────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct NetworkInfo {
    /// This computer's address on the local network, for players at home.
    pub local_ip: Option<String>,
}

/// The local IPv4 the system would use to reach the internet. Connecting a UDP
/// socket sends nothing: it only asks the system for its route.
pub fn local_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}

#[tauri::command]
pub async fn network_info() -> Result<NetworkInfo, String> {
    Ok(NetworkInfo {
        local_ip: local_ip(),
    })
}

// ── Sessions ────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionConfig {
    pub seed: Option<u64>,
    pub slots: Vec<SlotConfig>,
    pub port: u16,
    pub password: Option<String>,
    /// Archipelago install folder, for sessions with a game it generates (Elden Ring).
    /// Found in the usual folders when missing.
    #[serde(default)]
    pub archipelago_dir: Option<String>,
    /// Turn on each game's DeathLink option.
    #[serde(default)]
    pub death_link: bool,
    /// Hints cost nothing.
    #[serde(default)]
    pub free_hints: bool,
    /// Hint price in % of the player's locations (Archipelago's hint_cost);
    /// None keeps 10, `free_hints` makes it 0.
    #[serde(default)]
    pub hint_cost: Option<u32>,
    /// With DeathLink, only one death in this many is sent to the others.
    #[serde(default = "one")]
    pub death_link_amnesty: u32,
    /// A `!path` hint costs this many normal hints; 0 turns path hints off.
    #[serde(default = "three")]
    pub path_hint_cost: u32,
    /// No spoiler log is kept.
    #[serde(default)]
    pub race: bool,
    /// When a player reaches their goal, the items left in their world are sent out.
    #[serde(default = "yes")]
    pub release_on_goal: bool,
}

fn yes() -> bool {
    true
}
fn one() -> u32 {
    1
}
fn three() -> u32 {
    3
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SlotConfig {
    pub name: String,
    pub game: String,
    /// The player's own game options, like which checks Horizon Zero Dawn counts.
    /// Only options the game's config declares are kept.
    #[serde(default)]
    pub options: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub seed: u64,
    pub port: u16,
    /// Folder holding multidata.json, spoiler.txt and the saved room state.
    pub dir: String,
    pub overlay_url: Option<String>,
}

/// Generate a seed for the given slots and host it.
#[tauri::command]
pub async fn create_session(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    config: SessionConfig,
) -> Result<SessionInfo, String> {
    let settings = Settings::load(&data_dir(&app)?);
    let (info, running) = launch(config, &sessions_dir(&app)?, &settings).await?;
    state
        .sessions
        .lock()
        .await
        .insert(info.session_id.clone(), running);
    Ok(info)
}

/// Player options for one slot from the session switches.
fn slot_options(
    config: &GameConfig,
    session: &SessionConfig,
    slot: &SlotConfig,
) -> BTreeMap<String, serde_json::Value> {
    let declared = config.option_defaults();
    let mut options: BTreeMap<String, serde_json::Value> = slot
        .options
        .iter()
        .filter(|(k, _)| declared.contains_key(*k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if session.death_link {
        if let Some(name) = &config.death_link_option {
            options.insert(name.clone(), serde_json::Value::Bool(true));
        }
    }
    options
}

/// Generate, save under `sessions_dir/<seed name>/` and start the server.
async fn launch(
    config: SessionConfig,
    sessions_dir: &Path,
    settings: &Settings,
) -> Result<(SessionInfo, RunningSession), String> {
    if config.slots.is_empty() {
        return Err("Ajoute au moins un joueur.".into());
    }
    if let Some(s) = config.slots.iter().find(|s| s.name.trim().is_empty()) {
        return Err(format!("Un joueur sur {} n'a pas de nom.", s.game));
    }
    let configs = game_configs()?;
    let seed = config.seed.unwrap_or_else(rand_seed);
    let players: Vec<PlayerSettings> = config
        .slots
        .iter()
        .map(|s| {
            let game = configs
                .iter()
                .find(|c| c.game_id == s.game)
                .ok_or_else(|| format!("Jeu inconnu : {}", s.game))?;
            Ok(PlayerSettings {
                name: s.name.trim().to_string(),
                game: s.game.clone(),
                options: slot_options(game, &config, s),
            })
        })
        .collect::<Result<_, String>>()?;
    let server_options = ServerOptions {
        password: config.password.clone().filter(|p| !p.is_empty()),
        hint_cost: if config.free_hints {
            0
        } else {
            config.hint_cost.unwrap_or(10).min(100)
        },
        death_link_amnesty: config.death_link_amnesty.clamp(1, 10),
        path_hint_cost: config.path_hint_cost.min(10),
        release: if config.release_on_goal {
            permission::AUTO
        } else {
            permission::GOAL
        },
        ..Default::default()
    };
    let archipelago = config
        .archipelago_dir
        .clone()
        .or_else(|| Some(settings.archipelago_dir.clone()))
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from);
    let work = sessions_dir.join(format!("generating-{seed}"));
    let work_dir = work.clone();
    let result = tokio::task::spawn_blocking(move || {
        generate_session(
            &configs,
            &players,
            seed,
            server_options,
            archipelago.as_deref(),
            &work_dir,
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    let session_id = result.multidata.seed_name.clone();
    let dir = sessions_dir.join(&session_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if work.exists() {
        // Archipelago's player files, output, patches and log, kept with the session.
        let _ = std::fs::rename(&work, dir.join("archipelago"));
        if config.race {
            // its output holds the spoiler
            let _ = std::fs::remove_dir_all(dir.join("archipelago").join("archipelago-output"));
        }
    }
    let json = serde_json::to_string_pretty(&result.multidata).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("multidata.json"), json).map_err(|e| e.to_string())?;
    if !config.race {
        std::fs::write(dir.join("spoiler.txt"), &result.spoiler).map_err(|e| e.to_string())?;
    }

    let running = host(result.multidata, dir, config.port, settings).await?;
    let info = SessionInfo {
        session_id,
        seed,
        port: running.port,
        dir: running.dir.display().to_string(),
        overlay_url: running.overlay_url(),
    };
    Ok((info, running))
}

/// Start the game server (and the overlay) for a saved session folder.
async fn host(
    multidata: MultiData,
    dir: PathBuf,
    port: u16,
    settings: &Settings,
) -> Result<RunningSession, String> {
    let server = SynchroServer::bind(
        ([0, 0, 0, 0], port).into(),
        multidata,
        Some(dir.join("room.json")),
    )
    .await
    .map_err(|e| format!("Impossible d'ouvrir le port {port} : {e}"))?
    .spawn()
    .map_err(|e| e.to_string())?;
    let overlay = if settings.overlay_enabled {
        let room = server.room.clone();
        // the overlay is for OBS on this computer: localhost only
        match spawn_overlay(([127, 0, 0, 1], settings.overlay_port).into(), room.clone()).await {
            Ok(o) => Some(o),
            // port taken (another session): any free port
            Err(_) => spawn_overlay(([127, 0, 0, 1], 0).into(), room).await.ok(),
        }
    } else {
        None
    };
    Ok(RunningSession {
        port: server.addr.port(),
        server,
        overlay,
        dir,
    })
}

#[tauri::command]
pub async fn stop_server(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    let session = state.sessions.lock().await.remove(&session_id);
    match session {
        Some(s) => {
            s.stop().await;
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
    pub overlay_url: Option<String>,
    pub has_patches: bool,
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
        overlay_url: s.overlay_url(),
        has_patches: patches_dir(&s.dir).is_dir(),
        room,
    })
}

#[tauri::command]
pub async fn list_sessions(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.sessions.lock().await.keys().cloned().collect())
}

fn patches_dir(session_dir: &Path) -> PathBuf {
    session_dir.join("archipelago").join("patches")
}

// ── History ─────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct PastPlayer {
    pub name: String,
    pub game: String,
    pub checked: usize,
    pub total: usize,
    pub goal: bool,
}

#[derive(Debug, Serialize)]
pub struct PastSession {
    pub session_id: String,
    /// Unix time (seconds) the session folder was created.
    pub created: u64,
    pub players: Vec<PastPlayer>,
    pub running: bool,
    pub has_spoiler: bool,
    pub has_patches: bool,
}

/// Saved sessions, newest first.
fn read_history(sessions_dir: &Path, running: &[String]) -> Vec<PastSession> {
    let Ok(entries) = std::fs::read_dir(sessions_dir) else {
        return vec![];
    };
    let mut out: Vec<PastSession> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let dir = e.path();
            let multidata = std::fs::read_to_string(dir.join("multidata.json")).ok()?;
            let data: MultiData = serde_json::from_str(&multidata).ok()?;
            let state: RoomState = std::fs::read_to_string(dir.join("room.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let created = e
                .metadata()
                .ok()
                .and_then(|m| m.created().or_else(|_| m.modified()).ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let players = data
                .slots
                .iter()
                .map(|s| {
                    let progress = state.slots.get(&s.slot);
                    PastPlayer {
                        name: s.name.clone(),
                        game: s.game.clone(),
                        checked: progress.map_or(0, |p| p.checked.len()),
                        total: data.locations.get(&s.slot).map_or(0, |l| l.len()),
                        goal: progress.is_some_and(|p| p.status >= client_status::GOAL),
                    }
                })
                .collect();
            Some(PastSession {
                running: running.contains(&data.seed_name),
                session_id: data.seed_name,
                created,
                players,
                has_spoiler: dir.join("spoiler.txt").is_file(),
                has_patches: patches_dir(&dir).is_dir(),
            })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.created));
    out
}

#[tauri::command]
pub async fn list_history(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<PastSession>, String> {
    let running: Vec<String> = state.sessions.lock().await.keys().cloned().collect();
    let dir = sessions_dir(&app)?;
    tokio::task::spawn_blocking(move || read_history(&dir, &running))
        .await
        .map_err(|e| e.to_string())
}

/// A session folder by id, refusing anything that is not a plain folder name.
fn session_dir(sessions_dir: &Path, session_id: &str) -> Result<PathBuf, String> {
    if session_id.is_empty()
        || !session_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(format!("Session invalide : {session_id}"));
    }
    let dir = sessions_dir.join(session_id);
    if !dir.join("multidata.json").is_file() {
        return Err(format!("Session {session_id} introuvable."));
    }
    Ok(dir)
}

/// Host a saved session again, where it was left.
#[tauri::command]
pub async fn resume_session(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    session_id: String,
    port: u16,
) -> Result<SessionInfo, String> {
    if state.sessions.lock().await.contains_key(&session_id) {
        return Err("Cette session est déjà en cours.".into());
    }
    let settings = Settings::load(&data_dir(&app)?);
    let dir = session_dir(&sessions_dir(&app)?, &session_id)?;
    let json = std::fs::read_to_string(dir.join("multidata.json")).map_err(|e| e.to_string())?;
    let multidata = MultiData::from_json(&json)?;
    let running = host(multidata, dir, port, &settings).await?;
    let info = SessionInfo {
        session_id: session_id.clone(),
        seed: 0,
        port: running.port,
        dir: running.dir.display().to_string(),
        overlay_url: running.overlay_url(),
    };
    state.sessions.lock().await.insert(session_id, running);
    Ok(info)
}

#[tauri::command]
pub async fn read_spoiler(app: tauri::AppHandle, session_id: String) -> Result<String, String> {
    let dir = session_dir(&sessions_dir(&app)?, &session_id)?;
    std::fs::read_to_string(dir.join("spoiler.txt"))
        .map_err(|_| "Pas de spoiler pour cette session (mode course).".into())
}

/// Open a session's folder (or its patches folder) in the file manager.
#[tauri::command]
pub async fn open_session_folder(
    app: tauri::AppHandle,
    session_id: String,
    patches: bool,
) -> Result<(), String> {
    let dir = session_dir(&sessions_dir(&app)?, &session_id)?;
    let target = if patches { patches_dir(&dir) } else { dir };
    if !target.is_dir() {
        return Err("Ce dossier n'existe pas pour cette session.".into());
    }
    open_in_file_manager(&target)
}

fn open_in_file_manager(path: &Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Impossible d'ouvrir {} : {e}", path.display()))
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

    #[test]
    fn only_safe_links_open() {
        assert!(allowed_url("https://peliarch.ca/downloads"));
        assert!(allowed_url("steam://install/1245620"));
        assert!(allowed_url("steam://run/367520"));
        assert!(!allowed_url("steam://install/570"));
        assert!(!allowed_url("steam://install/1245620/../x"));
        assert!(!allowed_url("file:///C:/Windows"));
        assert!(!allowed_url("https://a.b/\" x"));
    }

    fn config(slots: &[(&str, &str)]) -> SessionConfig {
        SessionConfig {
            seed: Some(5),
            slots: slots
                .iter()
                .map(|(name, game)| SlotConfig {
                    name: (*name).into(),
                    game: (*game).into(),
                    options: BTreeMap::new(),
                })
                .collect(),
            port: 0,
            password: None,
            archipelago_dir: None,
            death_link: false,
            free_hints: false,
            hint_cost: None,
            death_link_amnesty: 1,
            path_hint_cost: 3,
            race: false,
            release_on_goal: true,
        }
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("synchro-{name}-{}", rand_seed()))
    }

    fn settings_without_overlay() -> Settings {
        Settings {
            overlay_port: 0,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn launch_generates_saves_and_hosts_a_hollow_knight_session() {
        let dir = temp("launch");
        let cfg = config(&[("Alice", "hollow-knight"), ("Bob", "hollow-knight")]);
        let (info, running) = launch(cfg, &dir, &settings_without_overlay())
            .await
            .unwrap();
        assert!(dir.join(&info.session_id).join("multidata.json").exists());
        assert!(dir.join(&info.session_id).join("spoiler.txt").exists());
        assert_ne!(info.port, 0);
        assert!(info.overlay_url.is_some());
        let snapshot = running.server.room.lock().await.snapshot();
        assert_eq!(snapshot.players.len(), 2);
        assert_eq!(snapshot.players[0].total_locations, 203);
        running.stop().await;

        let history = read_history(&dir, &[]);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].session_id, info.session_id);
        assert_eq!(history[0].players[0].total, 203);
        assert!(history[0].has_spoiler);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn session_switches_reach_the_seed() {
        let dir = temp("switches");
        let mut cfg = config(&[("Alice", "hollow-knight")]);
        cfg.death_link = true;
        cfg.free_hints = true;
        cfg.race = true;
        cfg.release_on_goal = false;
        cfg.death_link_amnesty = 3;
        cfg.path_hint_cost = 0;
        let (info, running) = launch(cfg, &dir, &settings_without_overlay())
            .await
            .unwrap();
        let session = dir.join(&info.session_id);
        assert!(
            !session.join("spoiler.txt").exists(),
            "race mode keeps no spoiler"
        );
        let data: MultiData =
            serde_json::from_str(&std::fs::read_to_string(session.join("multidata.json")).unwrap())
                .unwrap();
        assert_eq!(data.options.hint_cost, 0);
        assert_eq!(data.options.release, permission::GOAL);
        assert_eq!(data.options.death_link_amnesty, 3);
        assert_eq!(data.options.path_hint_cost, 0);
        assert!(!data.spheres.is_empty(), "native seeds carry their spheres");
        assert_eq!(data.slots[0].slot_data["options"]["DeathLink"], true);
        running.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn launch_refuses_unnamed_players() {
        let err = launch(
            config(&[(" ", "hollow-knight")]),
            &temp("unnamed"),
            &Settings::default(),
        )
        .await
        .err()
        .unwrap();
        assert!(err.contains("nom"));
    }

    #[test]
    fn slot_options_keep_only_declared_options() {
        let configs = game_configs().unwrap();
        let hzd = configs
            .iter()
            .find(|c| c.game_id == "horizon-zero-dawn")
            .unwrap();
        let mut session = config(&[("Aloy", "horizon-zero-dawn")]);
        session.death_link = true;
        let slot = &mut session.slots[0];
        slot.options
            .insert("enemy_checks".into(), serde_json::json!(false));
        slot.options
            .insert("not_an_option".into(), serde_json::json!(true));
        let options = slot_options(hzd, &session, &session.slots[0]);
        assert_eq!(options.get("enemy_checks"), Some(&serde_json::json!(false)));
        assert!(!options.contains_key("not_an_option"));
    }

    #[tokio::test]
    async fn elden_ring_sessions_ask_for_archipelago() {
        let mut cfg = config(&[("Bob", "elden-ring")]);
        cfg.archipelago_dir = Some("/nonexistent/archipelago".into());
        let err = launch(cfg, &temp("er"), &Settings::default())
            .await
            .err()
            .unwrap();
        assert!(err.contains("Archipelago"), "{err}");
    }

    #[test]
    fn session_ids_cannot_escape_the_sessions_folder() {
        let dir = temp("ids");
        assert!(session_dir(&dir, "../etc").is_err());
        assert!(session_dir(&dir, "a/b").is_err());
        assert!(session_dir(&dir, "").is_err());
        assert!(session_dir(&dir, "123").is_err(), "missing session");
    }

    #[test]
    fn bundled_configs_load() {
        let configs = game_configs().unwrap();
        assert_eq!(configs.len(), 8);
        assert!(configs.iter().any(|c| c.game_id == "horizon-zero-dawn"));
        assert!(configs.iter().any(|c| c.game_id == "hollow-knight"));
    }
}
