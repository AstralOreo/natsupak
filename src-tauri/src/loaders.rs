//! Mod loader versions for the new-instance dialog and instance settings.

use natsu_core::instance::LoaderKind;
use natsu_loaders::LoaderVersion;
use tauri::State;

use crate::state::{AppState, CmdResult};

/// Builds of `kind` for `minecraft`, newest first; empty when unsupported.
#[tauri::command]
pub async fn list_loader_versions(
    state: State<'_, AppState>,
    kind: LoaderKind,
    minecraft: String,
) -> CmdResult<Vec<LoaderVersion>> {
    Ok(natsu_loaders::list_versions(&state.dl(), kind, &minecraft).await?)
}
