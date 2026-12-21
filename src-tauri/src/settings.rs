//! Launcher settings, data folder and the Minecraft version list.

use std::path::PathBuf;

use natsu_core::{Downloader, manifest::fetch_manifest};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::state::{AppState, CmdResult, err};

#[derive(Serialize)]
pub struct ConfigDto {
    data_dir: Option<String>,
    azure_client_id: Option<String>,
    download_concurrency: usize,
    dev_offline_account: Option<String>,
    config_path: String,
    discord_presence: bool,
    /// The user's own Discord app id, if set.
    discord_app_id: Option<String>,
    /// Whether presence can work at all (an app id is known).
    discord_available: bool,
    /// Look for a newer Natsupak release at startup.
    check_updates: bool,
}

fn dto(state: &AppState) -> CmdResult<ConfigDto> {
    let c = state.config();
    Ok(ConfigDto {
        data_dir: c.data_dir.map(|p| p.to_string_lossy().into_owned()),
        azure_client_id: c.azure_client_id,
        download_concurrency: c.download_concurrency,
        dev_offline_account: c.dev_offline_account,
        config_path: natsu_core::config::Config::path()?.to_string_lossy().into_owned(),
        discord_available: c.discord_app_id.as_deref().is_some_and(|s| !s.trim().is_empty())
            || crate::discord::DEFAULT_APP_ID.is_some(),
        discord_presence: c.discord_presence,
        discord_app_id: c.discord_app_id,
        check_updates: c.check_updates,
    })
}

#[tauri::command]
pub fn set_check_updates(state: State<'_, AppState>, enabled: bool) -> CmdResult<ConfigDto> {
    {
        let mut cfg = state.config.write().unwrap();
        cfg.check_updates = enabled;
        cfg.save()?;
    }
    dto(&state)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> CmdResult<ConfigDto> {
    dto(&state)
}

/// Suggested data folder for first run: `$XDG_DATA_HOME/natsupak`
/// (`%APPDATA%\natsupak` on Windows).
#[tauri::command]
pub fn default_data_dir() -> String {
    if cfg!(windows) {
        return std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("natsupak")
            .to_string_lossy()
            .into_owned();
    }
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
        .join("natsupak")
        .to_string_lossy()
        .into_owned()
}

#[tauri::command]
pub fn set_data_dir(app: AppHandle, state: State<'_, AppState>, path: String) -> CmdResult<ConfigDto> {
    let path = PathBuf::from(path.trim());
    if !path.is_absolute() {
        return err("Choose an absolute folder path");
    }
    if !state.games.lock().unwrap().is_empty() {
        return err("Stop running instances before changing the data folder");
    }
    std::fs::create_dir_all(&path).map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    {
        let mut cfg = state.config.write().unwrap();
        cfg.data_dir = Some(path.clone());
        cfg.save()?;
    }
    app.asset_protocol_scope().allow_directory(&path, true)?;
    dto(&state)
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    azure_client_id: Option<String>,
    download_concurrency: usize,
    dev_offline_account: Option<String>,
) -> CmdResult<ConfigDto> {
    let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let concurrency = download_concurrency.clamp(1, 64);
    let changed_concurrency = {
        let mut cfg = state.config.write().unwrap();
        let changed = cfg.download_concurrency != concurrency;
        cfg.azure_client_id = clean(azure_client_id);
        cfg.download_concurrency = concurrency;
        cfg.dev_offline_account = clean(dev_offline_account);
        cfg.save()?;
        changed
    };
    if changed_concurrency {
        state.set_downloader(Downloader::new(concurrency)?);
    }
    dto(&state)
}

#[derive(Serialize)]
pub struct VersionDto {
    id: String,
    kind: String,
    release_time: String,
}

#[derive(Serialize)]
pub struct VersionList {
    latest_release: String,
    latest_snapshot: String,
    versions: Vec<VersionDto>,
}

#[tauri::command]
pub async fn list_versions(state: State<'_, AppState>) -> CmdResult<VersionList> {
    let manifest = fetch_manifest(&state.dl(), &state.data()?).await?;
    Ok(VersionList {
        latest_release: manifest.latest.release,
        latest_snapshot: manifest.latest.snapshot,
        versions: manifest
            .versions
            .into_iter()
            .map(|v| VersionDto {
                id: v.id,
                kind: v.kind,
                release_time: v.release_time,
            })
            .collect(),
    })
}

/// Opens a file or folder inside the data directory with the desktop's default app.
#[tauri::command]
pub fn open_path(app: AppHandle, state: State<'_, AppState>, path: String) -> CmdResult<()> {
    let data = state.data()?;
    let root = data.root().canonicalize()?;
    let target = PathBuf::from(&path);
    // Judge the path before creating anything: no `..`, and the nearest
    // folder that exists must be inside the data folder (symlinks resolved).
    let plain = !target.components().any(|c| matches!(c, std::path::Component::ParentDir));
    let inside = target
        .ancestors()
        .find(|a| a.exists())
        .and_then(|a| a.canonicalize().ok())
        .is_some_and(|a| a.starts_with(&root));
    if !plain || !inside {
        return err("Only paths inside the data folder can be opened");
    }
    if !target.exists() {
        std::fs::create_dir_all(&target)?;
    }
    let target = target.canonicalize()?;
    if !target.starts_with(&root) {
        return err("Only paths inside the data folder can be opened");
    }
    Ok(crate::desktop::open(&app, &target.to_string_lossy())?)
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> CmdResult<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return err("Only web links can be opened");
    }
    Ok(crate::desktop::open(&app, &url)?)
}
