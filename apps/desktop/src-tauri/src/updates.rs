//! In-app updates: Synchro checks the latest GitHub release (latest.json,
//! signed with the project's update key) and installs it in place.

use serde::Serialize;
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Serialize)]
pub struct UpdateInfo {
    pub current: String,
    /// Newer version available, if any.
    pub available: Option<String>,
    pub notes: Option<String>,
}

/// The update key is set in tauri.conf.json (plugins.updater.pubkey) once the
/// project owner has made one; until then updates are off.
fn enabled(app: &tauri::AppHandle) -> Result<(), String> {
    let pubkey = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .unwrap_or("");
    if pubkey.trim().is_empty() {
        return Err(
            "Les mises à jour automatiques ne sont pas encore activées pour cette version.".into(),
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    enabled(&app)?;
    let current = app.package_info().version.to_string();
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Impossible de vérifier les mises à jour : {e}"))?;
    Ok(UpdateInfo {
        current,
        available: update.as_ref().map(|u| u.version.clone()),
        notes: update.and_then(|u| u.body),
    })
}

/// Download, check the signature, install, then restart Synchro.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    enabled(&app)?;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Synchro est déjà à jour.")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("La mise à jour a échoué : {e}"))?;
    app.restart();
}
