//! Modrinth modpack (`.mrpack`) import and export (milestone M5).

use std::path::PathBuf;

use natsu_core::instance::Instance;
use natsu_mods::{
    Modrinth,
    content::FOLDERS,
    mrpack::{self, DEFAULT_INCLUDES, ExportOptions, ExportReport, ImportReport},
};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{
    modrinth::run_task,
    state::{AppState, CmdResult},
};

/// Creates an instance from a pack file. Downloads show up in Downloads.
#[tauri::command]
pub async fn pack_import(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    name: Option<String>,
) -> CmdResult<ImportReport> {
    let data = state.data()?;
    let mr = Modrinth::new(state.dl());
    let title = path
        .file_stem()
        .map(|s| format!("Importing {}", s.to_string_lossy()))
        .unwrap_or_else(|| "Importing modpack".into());
    // The instance id is only known once the pack has been read.
    run_task(&app, &state, String::new(), title, "modpack", move |progress| async move {
        mrpack::import(&mr, &data, &path, name.as_deref(), None, Some(progress)).await
    })
    .await
}

/// Creates an instance from a modpack version on Modrinth.
#[tauri::command]
pub async fn pack_install(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    title: String,
) -> CmdResult<ImportReport> {
    let data = state.data()?;
    let mr = Modrinth::new(state.dl());
    let report = run_task(&app, &state, String::new(), format!("Installing {title}"), "modpack", {
        let (mr, data) = (mr.clone(), data.clone());
        move |progress| async move { mrpack::install_version(&mr, &data, &version_id, Some(&title), Some(progress)).await }
    })
    .await?;
    // The pack's icon from its Modrinth page, written straight into the instance
    // (never the icons library: it wasn't picked by the user). Best effort: the
    // pack works without it.
    if let Ok(mut inst) = Instance::load(&data, &report.instance_id)
        && let Some(pid) = inst.config.source.as_ref().and_then(|s| s.project_id.clone())
        && let Ok(project) = mr.project(&pid).await
        && let Some(url) = project.icon_url
        && let Ok(bytes) = mr.downloader().get_bytes(&url).await
        && let Err(e) = crate::icons::set_icon_from_bytes(&data, &mut inst, &bytes, &project.slug)
    {
        eprintln!("natsupak: could not set the pack icon: {}", e.0);
    }
    Ok(report)
}

#[derive(Serialize)]
pub struct ExportCandidate {
    /// Path relative to the game folder.
    path: String,
    is_dir: bool,
    /// Ticked by default.
    suggested: bool,
}

/// Top-level entries of the game folder that can be bundled with a pack.
/// Content folders are left out: their files are handled one by one.
#[tauri::command]
pub fn pack_export_candidates(state: State<'_, AppState>, id: String) -> CmdResult<Vec<ExportCandidate>> {
    let inst = Instance::load(&state.data()?, &id)?;
    let Ok(rd) = std::fs::read_dir(inst.game_dir()) else { return Ok(Vec::new()) };
    let mut out: Vec<ExportCandidate> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_owned();
            let ft = e.file_type().ok()?;
            let skip = name.starts_with('.') || natsu_core::instance::LAUNCHER_ENTRIES.contains(&name.as_str()) || ft.is_symlink() || FOLDERS.iter().any(|(f, _)| *f == name);
            (!skip).then(|| ExportCandidate {
                suggested: DEFAULT_INCLUDES.contains(&name.as_str()),
                is_dir: ft.is_dir(),
                path: name,
            })
        })
        .collect();
    out.sort_by(|a, b| (!a.suggested, !a.is_dir, &a.path).cmp(&(!b.suggested, !b.is_dir, &b.path)));
    Ok(out)
}

#[tauri::command]
pub async fn pack_export(
    state: State<'_, AppState>,
    id: String,
    path: PathBuf,
    name: String,
    version: String,
    summary: Option<String>,
    include: Vec<String>,
) -> CmdResult<ExportReport> {
    let inst = Instance::load(&state.data()?, &id)?;
    let mr = Modrinth::new(state.dl());
    let opts = ExportOptions {
        name,
        version,
        summary,
        include,
    };
    Ok(mrpack::export(&mr, &inst, &path, &opts).await?)
}
