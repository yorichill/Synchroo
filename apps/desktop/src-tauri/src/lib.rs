mod commands;
mod settings;
mod updates;
mod worlds;

use tracing_subscriber::EnvFilter;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::detect_games,
            commands::list_games,
            commands::create_session,
            commands::stop_server,
            commands::get_session_state,
            commands::list_sessions,
            commands::get_settings,
            commands::save_settings,
            commands::add_manual_game,
            commands::remove_manual_game,
            commands::network_info,
            commands::list_history,
            commands::resume_session,
            commands::read_spoiler,
            commands::open_session_folder,
            commands::list_worlds,
            commands::install_world,
            commands::open_url,
            commands::connections_status,
            updates::check_update,
            updates::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error running Synchro");
}
