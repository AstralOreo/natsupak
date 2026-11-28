//! Modpack import (Modrinth `.mrpack`, CurseForge `.zip`) and export in
//! three formats: `.mrpack`, CurseForge `.zip`, and a full `.zip` with every
//! file bundled.

use std::path::PathBuf;

use natsu_core::instance::Instance;
use natsu_mods::{
    Modrinth,
    content::FOLDERS,
    curseforge::{self, PackKind},
    mrpack::{self, ExportOptions, ExportReport, ImportReport},
};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{
    modrinth::run_task,
    state::{AppState, CmdResult, err},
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
    let kind = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || curseforge::detect(&path))
            .await
            .map_err(|e| crate::state::CmdError(e.to_string()))??
    };
    // The instance id is only known once the pack has been read.
    match kind {
        PackKind::Modrinth => {
            run_task(&app, &state, String::new(), title, "modpack", move |progress| async move {
                mrpack::import(&mr, &data, &path, name.as_deref(), None, Some(progress)).await
            })
            .await
        }
        PackKind::CurseForge => {
            let cf = state.curseforge()?;
            run_task(&app, &state, String::new(), title, "modpack", move |progress| async move {
                curseforge::import(&cf, &mr, &data, &path, name.as_deref(), Some(progress)).await
            })
            .await
        }
    }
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
pub struct ExportEntry {
    /// Path relative to the game folder (`/`-separated).
    path: String,
    name: String,
    is_dir: bool,
    /// A folder with something inside (shows an expand arrow).
    has_children: bool,
    /// Ticked by the recommended preset (top level only).
    suggested: bool,
}

/// One level of the game folder for the export tree: `dir` is relative to it
/// (`None` for the top). Launcher files, symlinks and disabled content are
/// hidden. Sorted by name, ignoring case, as in CurseForge.
#[tauri::command]
pub fn pack_export_entries(state: State<'_, AppState>, id: String, dir: Option<String>) -> CmdResult<Vec<ExportEntry>> {
    let inst = Instance::load(&state.data()?, &id)?;
    let base = match dir.as_deref().map(|d| d.trim_matches('/')).filter(|d| !d.is_empty()) {
        None => String::new(),
        Some(d) => {
            let ok = std::path::Path::new(d)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            if !ok {
                return err("Not a folder inside the instance");
            }
            d.to_owned()
        }
    };
    let top = base.is_empty();
    let in_content = FOLDERS.iter().any(|(f, _)| base == *f || base.starts_with(&format!("{f}/")));
    let suggested = mrpack::default_selection();
    let Ok(rd) = std::fs::read_dir(inst.game_dir().join(&base)) else { return Ok(Vec::new()) };
    let mut out: Vec<ExportEntry> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_owned();
            let ft = e.file_type().ok()?;
            let hidden = ft.is_symlink()
                || (top && natsu_core::instance::LAUNCHER_ENTRIES.contains(&name.as_str()))
                || (in_content && name.ends_with(".disabled"));
            if hidden {
                return None;
            }
            let path = if top { name.clone() } else { format!("{base}/{name}") };
            let has_children = ft.is_dir() && std::fs::read_dir(e.path()).is_ok_and(|mut r| r.next().is_some());
            Some(ExportEntry {
                suggested: top && suggested.contains(&name),
                is_dir: ft.is_dir(),
                has_children,
                path,
                name,
            })
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}

/// Exports an instance. `format`: `mrpack`, `curseforge` (needs the API key)
/// or `zip` (CurseForge layout with every selected file bundled).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn pack_export(
    state: State<'_, AppState>,
    id: String,
    path: PathBuf,
    format: String,
    name: String,
    version: String,
    recommended_ram: Option<u32>,
    include: Vec<String>,
) -> CmdResult<ExportReport> {
    let inst = Instance::load(&state.data()?, &id)?;
    let opts = ExportOptions {
        name,
        version,
        summary: None,
        include,
        recommended_ram,
        author: None,
    };
    match format.as_str() {
        "mrpack" => Ok(mrpack::export(&Modrinth::new(state.dl()), &inst, &path, &opts).await?),
        "curseforge" => Ok(curseforge::export(Some(&state.curseforge()?), &inst, &path, &opts).await?),
        "zip" => Ok(curseforge::export(None, &inst, &path, &opts).await?),
        other => err(format!("Unknown export format {other}")),
    }
}
