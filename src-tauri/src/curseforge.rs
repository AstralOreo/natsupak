//! CurseForge settings: the API key (kept in config.toml, mode 600, never
//! sent back to the UI) and a connection test.

use natsu_mods::modrinth::{ProjectType, SearchQuery, Source};
use serde::Serialize;
use tauri::State;

use crate::state::{AppState, CmdResult};

#[derive(Serialize)]
pub struct CurseForgeStatus {
    /// A key is available: the user's own or the built-in one.
    has_key: bool,
    /// The user saved a key of their own.
    own_key: bool,
}

fn status(state: &AppState) -> CurseForgeStatus {
    CurseForgeStatus {
        has_key: state.curseforge().is_ok(),
        own_key: state.config().has_own_curseforge_key(),
    }
}

#[tauri::command]
pub fn curseforge_status(state: State<'_, AppState>) -> CurseForgeStatus {
    status(&state)
}

/// Saves the key; an empty one removes it (back to the built-in key, if any).
#[tauri::command]
pub fn curseforge_save(state: State<'_, AppState>, key: String) -> CmdResult<CurseForgeStatus> {
    let key = key.trim();
    {
        state.update_config(|cfg| cfg.curseforge_api_key = (!key.is_empty()).then(|| key.to_owned()))?;
    }
    Ok(status(&state))
}

/// How many mods a search can see: proves the key works, search included.
#[tauri::command]
pub async fn curseforge_test(state: State<'_, AppState>) -> CmdResult<u32> {
    let q = SearchQuery {
        source: Source::CurseForge,
        project_type: Some(ProjectType::Mod),
        limit: 1,
        ..Default::default()
    };
    Ok(state.curseforge()?.search(&q).await?.total_hits)
}
