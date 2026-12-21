//! Modpack import (Modrinth `.mrpack`, CurseForge `.zip`) and export in
//! three formats: `.mrpack`, CurseForge `.zip`, and a full `.zip` with every
//! file bundled.

use std::path::PathBuf;

use natsu_core::instance::Instance;
use natsu_mods::{
    Modrinth, Target,
    cfbrowse::is_curseforge_id,
    content::{self, FOLDERS},
    curseforge::{self, PackKind},
    modrinth::{ProjectType, SearchQuery},
    mrpack::{self, ExportOptions, ExportReport, ImportReport, ManualFile},
    repair::{self, RepairReport},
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
    let report = match kind {
        PackKind::Modrinth => {
            let (mr, data, path) = (mr.clone(), data.clone(), path.clone());
            run_task(&app, &state, String::new(), title, "modpack", move |progress| async move {
                mrpack::import(&mr, &data, &path, name.as_deref(), None, Some(progress)).await
            })
            .await?
        }
        PackKind::CurseForge => {
            let cf = state.curseforge()?;
            let (mr, data, path) = (mr.clone(), data.clone(), path.clone());
            run_task(&app, &state, String::new(), title, "modpack", move |progress| async move {
                curseforge::import(&cf, &mr, &data, &path, name.as_deref(), Some(progress)).await
            })
            .await?
        }
    };
    // Best effort: the pack works without an icon.
    if let Ok(mut inst) = Instance::load(&data, &report.instance_id) {
        let url = import_icon_url(&state, &mr, &mut inst, &path, kind).await;
        let stem = inst.id.clone();
        if let Some(url) = url
            && let Ok(bytes) = mr.downloader().get_bytes(&url).await
            && let Err(e) = crate::icons::set_icon_from_bytes(&data, &mut inst, &bytes, &stem)
        {
            eprintln!("natsupak: could not set the pack icon: {}", e.0);
        }
    }
    Ok(report)
}

/// Where an imported pack file's icon is: Modrinth knows `.mrpack` files by
/// SHA-1 (and then the pack is linked to its project), CurseForge knows its
/// zips by fingerprint; otherwise a Modrinth modpack with the same name.
async fn import_icon_url(
    state: &AppState,
    mr: &Modrinth,
    inst: &mut Instance,
    path: &std::path::Path,
    kind: PackKind,
) -> Option<String> {
    match kind {
        PackKind::Modrinth => {
            let p = path.to_owned();
            let sha1 = tokio::task::spawn_blocking(move || natsu_download::sha1_file(&p)).await.ok()?.ok()?;
            if let Some(v) = mr.versions_by_hash(std::slice::from_ref(&sha1)).await.ok()?.remove(&sha1)
                && let Ok(project) = mr.project(&v.project_id).await
            {
                if let Some(src) = inst.config.source.as_mut()
                    && src.project_id.is_none()
                {
                    src.project_id = Some(project.id.clone());
                    src.version_id = Some(v.id.clone());
                    let _ = inst.save();
                }
                if project.icon_url.is_some() {
                    return project.icon_url;
                }
            }
        }
        PackKind::CurseForge => {
            if let Ok(cf) = state.curseforge()
                && let Some(url) = curseforge::pack_logo(&cf, path).await
            {
                return Some(url);
            }
        }
    }
    let name = inst.config.source.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| inst.config.name.clone());
    let q = SearchQuery {
        query: name.clone(),
        project_type: Some(ProjectType::Modpack),
        limit: 5,
        ..Default::default()
    };
    mr.search(&q)
        .await
        .ok()?
        .hits
        .into_iter()
        .find(|h| h.title.trim().eq_ignore_ascii_case(name.trim()))
        .and_then(|h| h.icon_url)
}

/// The browser's download folder (`XDG_DOWNLOAD_DIR`, else ~/Downloads;
/// `%USERPROFILE%\Downloads` on Windows).
fn download_dir() -> PathBuf {
    if cfg!(windows) {
        return std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Downloads");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    if let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs"))
        && let Some(v) = text.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))
    {
        let v = v.trim().trim_matches('"');
        let v = v.replace("$HOME", &home.to_string_lossy());
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    home.join("Downloads")
}

/// How long the downloads folder is watched.
const WATCH_FOR: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Waits for files the user downloads in the browser and moves each into the
/// instance once it is complete (matched by name or size, checked by SHA-1).
/// Shows in Downloads and can be cancelled there. Returns the names placed.
#[tauri::command]
pub async fn pack_fetch_manual(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    files: Vec<ManualFile>,
) -> CmdResult<Vec<String>> {
    let inst = Instance::load(&state.data()?, &id)?;
    for f in &files {
        if f.name.is_empty() || f.name.starts_with('.') || f.name.contains(['/', '\\']) {
            return err(format!("not a file name: {}", f.name));
        }
        if !FOLDERS.iter().any(|(d, _)| *d == f.folder) {
            return err(format!("not a content folder: {}", f.folder));
        }
    }
    let game_dir = inst.game_dir();
    let target = Target::of(&inst);
    let title = format!(
        "Waiting for {} file{} from your browser",
        files.len(),
        if files.len() == 1 { "" } else { "s" }
    );
    let emit_app = app.clone();
    let instance_id = id.clone();
    // The app's catalog: its downloader and every configured site.
    let cat = state.catalog().await;
    run_task(&app, &state, id, title, "manual", move |progress| async move {
        let dir = download_dir();
        let total = files.len();
        let mut placed: Vec<String> = Vec::new();
        // (path, size, mtime) → SHA-1, so a file is hashed once.
        let mut hashed: std::collections::HashMap<(PathBuf, u64, std::time::SystemTime), String> = Default::default();
        let started = std::time::Instant::now();
        while placed.len() < total && started.elapsed() < WATCH_FOR {
            progress(natsu_download::Progress {
                total_files: total,
                done_files: placed.len(),
                ..Default::default()
            });
            let entries: Vec<_> = std::fs::read_dir(&dir)
                .map(|rd| rd.filter_map(|e| e.ok()).collect())
                .unwrap_or_default();
            for e in entries {
                let name = e.file_name().to_string_lossy().into_owned();
                if [".part", ".crdownload", ".tmp", ".download"].iter().any(|x| name.ends_with(x)) {
                    continue;
                }
                let Ok(meta) = e.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let path = e.path();
                for f in files.iter().filter(|f| !placed.contains(&f.name)) {
                    let by_name = name == f.name;
                    let by_size = f.size > 0 && meta.len() == f.size;
                    if !by_name && !by_size {
                        continue;
                    }
                    if f.size > 0 && meta.len() != f.size {
                        continue; // still being written, or another file
                    }
                    if let Some(want) = &f.sha1 {
                        let key = (path.clone(), meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH));
                        let sha = match hashed.get(&key) {
                            Some(s) => s.clone(),
                            None => match hash_off_thread(&path).await {
                                Ok(s) => {
                                    hashed.insert(key, s.clone());
                                    s
                                }
                                Err(_) => continue,
                            },
                        };
                        if !sha.eq_ignore_ascii_case(want) {
                            continue;
                        }
                    } else if !by_name {
                        continue;
                    }
                    let dest_dir = game_dir.join(&f.folder);
                    let _ = std::fs::create_dir_all(&dest_dir);
                    let dest = dest_dir.join(&f.name);
                    let moved = std::fs::rename(&path, &dest)
                        .or_else(|_| std::fs::copy(&path, &dest).and_then(|_| std::fs::remove_file(&path)));
                    if moved.is_ok() {
                        placed.push(f.name.clone());
                        let _ = tauri::Emitter::emit(
                            &emit_app,
                            "manual:found",
                            serde_json::json!({ "instance_id": instance_id, "name": f.name }),
                        );
                    }
                    break;
                }
            }
            if placed.len() < total {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            }
        }
        progress(natsu_download::Progress {
            total_files: total,
            done_files: placed.len(),
            ..Default::default()
        });
        let _ = content::scan(&cat, &target).await;
        Ok(placed)
    })
    .await
}

/// SHA-1 of a file, on a blocking thread: a big jar must not hold up the
/// async runtime.
async fn hash_off_thread(path: &std::path::Path) -> natsu_download::Result<String> {
    let p = path.to_owned();
    tokio::task::spawn_blocking(move || natsu_download::sha1_file(&p))
        .await
        .unwrap_or_else(|e| Err(natsu_download::Error::io(path, std::io::Error::other(e.to_string()))))
}

/// Fetches the icons and sides of the instance's content again (and asks
/// again about files no site knew). Where each file came from is kept.
#[tauri::command]
pub async fn instance_refresh(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let inst = Instance::load(&state.data()?, &id)?;
    content::refresh(&Target::of(&inst)).await?;
    crate::mods::forget_jars(&inst.game_dir().join("mods"));
    Ok(())
}

/// Repairs an instance made from a modpack: pack files that are missing or
/// changed are downloaded again and every pack file is recorded under the
/// site it came from. The pack is downloaded again from its page, or read
/// from `path` (instances imported from a file; the error `needs-pack-file`
/// asks for one).
#[tauri::command]
pub async fn pack_repair(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: Option<PathBuf>,
) -> CmdResult<RepairReport> {
    let _busy = state.reserve(&id, "repairing it")?;
    let data = state.data()?;
    let inst = Instance::load(&data, &id)?;
    let Some(source) = inst.config.source.clone() else {
        return err("This instance was not made from a modpack");
    };
    if path.is_none() && source.version_id.is_none() {
        return err("needs-pack-file");
    }
    let cat = state.catalog().await;
    let title = format!("Repairing {}", inst.config.name);
    run_task(&app, &state, id, title, "modpack", move |progress| async move {
        let pack = match (path, source.version_id) {
            (Some(p), _) => p,
            (None, Some(v)) => repair::fetch_pack(&cat, &data, &v).await?,
            (None, None) => return Err(natsu_core::Error::Invalid("needs-pack-file".into())),
        };
        repair::repair(&cat, &data, &inst, &pack, Some(progress)).await
    })
    .await
}

/// Creates an instance from a modpack version on Modrinth or CurseForge.
#[tauri::command]
pub async fn pack_install(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    title: String,
) -> CmdResult<ImportReport> {
    let data = state.data()?;
    let mr = Modrinth::new(state.dl());
    if is_curseforge_id(&version_id) {
        return curseforge_pack_install(&app, &state, &data, &mr, &version_id, title).await;
    }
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

/// A CurseForge modpack version: downloads its zip into the content cache,
/// imports it like a pack file, and links the instance to the project.
async fn curseforge_pack_install(
    app: &AppHandle,
    state: &AppState,
    data: &natsu_core::paths::DataDir,
    mr: &Modrinth,
    version_id: &str,
    title: String,
) -> CmdResult<ImportReport> {
    let cat = state.catalog().await;
    let cf = cat.curseforge()?.clone();
    let version = cat.version(version_id).await?;
    let file = version
        .primary_file()
        .filter(|f| f.filename.ends_with(".zip"))
        .cloned()
        .ok_or_else(|| crate::state::CmdError("This version has no modpack .zip".into()))?;
    let report = run_task(app, state, String::new(), format!("Installing {title}"), "modpack", {
        let (cf, mr, data) = (cf.clone(), mr.clone(), data.clone());
        move |progress| async move {
            let dest = if file.hashes.sha1.is_empty() {
                content::check_file_name(&file.filename)?;
                data.cache().join("content").join("incoming").join(&file.filename)
            } else {
                content::cache_path(&data, &file.hashes.sha1)
            };
            mr.downloader()
                .download(
                    natsu_download::DownloadItem::new(&file.url, &dest)
                        .sha1(Some(file.hashes.sha1.clone()).filter(|h| !h.is_empty()))
                        .size((file.size > 0).then_some(file.size)),
                )
                .await?;
            curseforge::import(&cf, &mr, &data, &dest, Some(&title), Some(progress)).await
        }
    })
    .await?;
    // Link the instance to its CurseForge project and set the pack's logo.
    // Best effort: the pack works without either.
    if let Ok(mut inst) = Instance::load(data, &report.instance_id) {
        if let Some(src) = inst.config.source.as_mut() {
            src.project_id = Some(version.project_id.clone());
            src.version_id = Some(version.id.clone());
            let _ = inst.save();
        }
        if let Ok(project) = cat.project(&version.project_id).await
            && let Some(url) = project.icon_url
            && let Ok(bytes) = mr.downloader().get_bytes(&url).await
            && let Err(e) = crate::icons::set_icon_from_bytes(data, &mut inst, &bytes, &project.slug)
        {
            eprintln!("natsupak: could not set the pack icon: {}", e.0);
        }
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
