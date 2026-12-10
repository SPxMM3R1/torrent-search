//! Actualizaciones automáticas: comprueba si hay una versión nueva publicada
//! en GitHub Releases, la descarga (firmada) y reinicia la app.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: String,
    pub date: String,
}

#[derive(Clone, Serialize)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

#[tauri::command]
pub fn version_app(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// `None` si ya tienes la última versión.
#[tauri::command]
pub async fn buscar_actualizacion(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let up = updater.check().await.map_err(|e| format!("no se pudo comprobar: {e}"))?;
    Ok(up.map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().unwrap_or_default(),
        date: u.date.map(|d| d.date().to_string()).unwrap_or_default(),
    }))
}

/// Descarga e instala la actualización; emite "actualizacion-progreso" y reinicia.
#[tauri::command]
pub async fn instalar_actualizacion(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(up) = updater.check().await.map_err(|e| format!("no se pudo comprobar: {e}"))? else {
        return Err("Ya tienes la última versión.".into());
    };
    let mut downloaded: u64 = 0;
    let a = app.clone();
    up.download_and_install(
        move |chunk, total| {
            downloaded += chunk as u64;
            let _ = a.emit("actualizacion-progreso", UpdateProgress { downloaded, total });
        },
        || {},
    )
    .await
    .map_err(|e| format!("no se pudo instalar: {e}"))?;
    app.restart();
}
