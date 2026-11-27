//! Live GTK theme colors for the UI (`theme:changed` events) and the
//! follow-system / built-in palette choice.

use std::sync::Mutex;

use natsu_core::config::ThemeMode;
use natsu_theme::Theme;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{AppState, CmdResult};

/// Latest theme read from the desktop; `None` until the watcher's first read.
#[derive(Default)]
pub struct ThemeState(Mutex<Option<Theme>>);

#[derive(Serialize)]
pub struct ThemeDto {
    mode: ThemeMode,
    system: Option<Theme>,
}

pub fn start_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        natsu_theme::watch(move |theme| {
            *app.state::<ThemeState>().0.lock().unwrap() = Some(theme.clone());
            let _ = app.emit("theme:changed", theme);
        })
        .await;
    });
}

#[tauri::command]
pub async fn get_theme(state: State<'_, AppState>, theme: State<'_, ThemeState>) -> CmdResult<ThemeDto> {
    let mode = state.config().theme;
    let cached = theme.0.lock().unwrap().clone();
    // The watcher may not have finished its first read yet.
    let system = match cached {
        Some(t) => Some(t),
        None => {
            let portal = natsu_theme::Portal::connect().await.ok();
            Some(natsu_theme::read(portal.as_ref()).await.theme)
        }
    };
    Ok(ThemeDto { mode, system })
}

#[tauri::command]
pub fn set_theme_mode(state: State<'_, AppState>, mode: ThemeMode) -> CmdResult<()> {
    let mut cfg = state.config.write().unwrap();
    cfg.theme = mode;
    cfg.save()?;
    Ok(())
}
