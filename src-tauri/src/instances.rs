//! Instance CRUD, icons and content listings.

use std::{
    path::Path,
    time::UNIX_EPOCH,
};

use natsu_core::{
    install::resolve_version_id,
    instance::{Instance, InstanceConfig, Loader, Overrides},
};
use serde::Serialize;
use tauri::State;

use crate::{
    icons,
    state::{AppState, CmdResult, RunState, err},
};

#[derive(Serialize)]
pub struct InstanceDto {
    id: String,
    dir: String,
    game_dir: String,
    config: InstanceConfig,
    /// Setting groups this instance sets itself (the rest follow the
    /// global defaults); inferred for instances saved before overrides existed.
    overrides: Overrides,
    icon_path: Option<String>,
    /// Changes whenever the icon file does (cache-buster).
    icon_version: u64,
    state: RunState,
}

pub fn dto(state: &AppState, inst: &Instance) -> InstanceDto {
    let icon = state.data().ok().and_then(|data| icons::icon_path(&data, inst));
    InstanceDto {
        id: inst.id.clone(),
        dir: inst.dir.to_string_lossy().into_owned(),
        game_dir: inst.game_dir().to_string_lossy().into_owned(),
        icon_version: icon.as_deref().map(mtime_ms).unwrap_or(0),
        icon_path: icon.map(|p| p.to_string_lossy().into_owned()),
        overrides: inst.config.overrides(),
        config: inst.config.clone(),
        state: state.run_state(&inst.id),
    }
}

fn mtime_ms(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn list_instances(state: State<'_, AppState>) -> CmdResult<Vec<InstanceDto>> {
    let data = state.data()?;
    let mut list = Instance::list(&data)?;
    for inst in &mut list {
        icons::migrate_icon(&data, inst);
    }
    Ok(list.iter().map(|i| dto(&state, i)).collect())
}

#[tauri::command]
pub fn get_instance(state: State<'_, AppState>, id: String) -> CmdResult<InstanceDto> {
    Ok(dto(&state, &Instance::load(&state.data()?, &id)?))
}

#[tauri::command]
pub async fn create_instance(
    state: State<'_, AppState>,
    name: String,
    version: String,
    group: Option<String>,
    loader: Option<Loader>,
    icon: Option<String>,
) -> CmdResult<InstanceDto> {
    let data = state.data()?;
    let name = name.trim();
    if name.is_empty() {
        return err("Give the instance a name");
    }
    if let Some(icon) = &icon {
        icons::ensure_exists(&data, icon)?;
    }
    let version = resolve_version_id(&state.dl(), &data, &version).await?;
    let mut inst = Instance::create(&data, name, &version, loader)?;
    inst.config.group = group.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty());
    inst.save()?;
    icons::apply_icon(&data, &mut inst, icon)?;
    inst.save()?;
    Ok(dto(&state, &inst))
}

/// Saves edited settings. Playtime and icon are owned by the launcher and
/// keep their on-disk values.
#[tauri::command]
pub async fn update_instance(
    state: State<'_, AppState>,
    id: String,
    config: InstanceConfig,
) -> CmdResult<InstanceDto> {
    let data = state.data()?;
    let inst = Instance::load(&data, &id)?;
    if config.name.trim().is_empty() {
        return err("The name cannot be empty");
    }
    if config.minecraft_version != inst.config.minecraft_version {
        let resolved = resolve_version_id(&state.dl(), &data, &config.minecraft_version).await?;
        if resolved != config.minecraft_version {
            return err(format!("Unknown Minecraft version {}", config.minecraft_version));
        }
    }
    if let Some(loader) = &config.loader
        && (config.loader != inst.config.loader || config.minecraft_version != inst.config.minecraft_version)
    {
        // Offline the check is skipped; the install at launch reports problems.
        if let Ok(builds) = natsu_loaders::list_versions(&state.dl(), loader.kind, &config.minecraft_version).await
            && !builds.iter().any(|b| b.version == loader.version)
        {
            return err(format!(
                "{} {} is not available for Minecraft {}",
                loader.kind.display_name(),
                loader.short_version(&config.minecraft_version),
                config.minecraft_version
            ));
        }
    }
    if config.java.max_memory_mb < 512 {
        return err("Maximum memory must be at least 512 MB");
    }
    if let Some(min) = config.java.min_memory_mb
        && min > config.java.max_memory_mb
    {
        return err("Minimum memory cannot exceed maximum memory");
    }
    // Read again: playtime, icon or source may have been saved while the
    // checks above waited on the network.
    let mut inst = Instance::load(&data, &id)?;
    let keep = inst.config.clone();
    inst.config = InstanceConfig {
        name: config.name.trim().to_owned(),
        group: config.group.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty()),
        wrapper: config.wrapper.filter(|w| !w.trim().is_empty()),
        icon: keep.icon,
        source: keep.source,
        playtime_secs: keep.playtime_secs,
        last_played: keep.last_played,
        ..config
    };
    inst.save()?;
    Ok(dto(&state, &inst))
}

#[tauri::command]
pub fn delete_instance(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let _busy = state.reserve(&id, "deleting it")?;
    let inst = Instance::load(&state.data()?, &id)?;
    std::fs::remove_dir_all(&inst.dir)?;
    Ok(())
}

/// Sets the instance's icon to one from the library, or clears it.
#[tauri::command]
pub fn set_instance_icon(state: State<'_, AppState>, id: String, icon: Option<String>) -> CmdResult<InstanceDto> {
    let data = state.data()?;
    let mut inst = Instance::load(&data, &id)?;
    icons::apply_icon(&data, &mut inst, icon)?;
    inst.save()?;
    Ok(dto(&state, &inst))
}

/// Moves the instance to a group (`None` or empty: ungrouped).
#[tauri::command]
pub fn set_instance_group(state: State<'_, AppState>, id: String, group: Option<String>) -> CmdResult<InstanceDto> {
    let mut inst = Instance::load(&state.data()?, &id)?;
    inst.config.group = group.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty());
    inst.save()?;
    Ok(dto(&state, &inst))
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dest) = (e.path(), to.join(e.file_name()));
        let ft = e.file_type()?;
        if ft.is_dir() {
            copy_tree(&src, &dest)?;
        } else if ft.is_file() {
            std::fs::copy(&src, &dest)?;
        }
    }
    Ok(())
}

/// Copies the instance (worlds, mods, settings) under a new name.
#[tauri::command]
pub async fn clone_instance(state: State<'_, AppState>, id: String, name: String) -> CmdResult<InstanceDto> {
    let _busy = state.reserve(&id, "cloning it")?;
    let data = state.data()?;
    let src = Instance::load(&data, &id)?;
    let name = name.trim().to_owned();
    let slug = natsu_core::instance::slugify(&name);
    if slug.is_empty() {
        return err(format!("`{name}` is not a usable instance name"));
    }
    let dir = data.instance(&slug);
    if dir.exists() {
        return err(format!("An instance named {name} already exists"));
    }
    let mut copy = Instance {
        id: slug,
        dir: dir.clone(),
        config: src.config.clone(),
    };
    let from = src.dir.clone();
    let res = tokio::task::spawn_blocking(move || copy_tree(&from, &dir))
        .await
        .map_err(|e| crate::state::CmdError(e.to_string()))?;
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&copy.dir);
        return Err(e.into());
    }
    copy.config.name = name;
    copy.config.playtime_secs = 0;
    copy.config.last_played = None;
    copy.save()?;
    Ok(dto(&state, &copy))
}

/// Zips the game's logs and crash reports to `path`. Returns how many files.
#[tauri::command]
pub async fn export_logs(state: State<'_, AppState>, id: String, path: std::path::PathBuf) -> CmdResult<usize> {
    let inst = Instance::load(&state.data()?, &id)?;
    let game = inst.game_dir();
    tokio::task::spawn_blocking(move || -> CmdResult<usize> {
        let mut files = Vec::new();
        for folder in ["logs", "crash-reports"] {
            if let Ok(rd) = std::fs::read_dir(game.join(folder)) {
                for e in rd.filter_map(|e| e.ok()) {
                    if e.file_type().is_ok_and(|t| t.is_file()) {
                        files.push((format!("{folder}/{}", e.file_name().to_string_lossy()), e.path()));
                    }
                }
            }
        }
        if files.is_empty() {
            return err("This instance has no logs yet");
        }
        let tmp = path.with_extension("zip.tmp");
        let write = || -> CmdResult<()> {
            let file = std::fs::File::create(&tmp)?;
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, src) in &files {
                zip.start_file(name.as_str(), opts).map_err(|e| crate::state::CmdError(e.to_string()))?;
                // Streamed: a big log is not read into memory whole.
                std::io::copy(&mut std::fs::File::open(src)?, &mut zip)?;
            }
            zip.finish().map_err(|e| crate::state::CmdError(e.to_string()))?;
            std::fs::rename(&tmp, &path)?;
            Ok(())
        };
        if let Err(e) = write() {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(files.len())
    })
    .await
    .map_err(|e| crate::state::CmdError(e.to_string()))?
}

#[derive(Serialize)]
pub struct FileEntry {
    name: String,
    path: String,
    /// Unix milliseconds.
    modified: u64,
    size: u64,
}

#[derive(Serialize)]
pub struct ContentDto {
    worlds: Vec<FileEntry>,
    screenshots: Vec<FileEntry>,
    resource_packs: Vec<FileEntry>,
    shader_packs: Vec<FileEntry>,
    dirs: ContentDirs,
}

#[derive(Serialize)]
pub struct ContentDirs {
    worlds: String,
    screenshots: String,
    resource_packs: String,
    shader_packs: String,
}

fn list_dir(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<FileEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<FileEntry> = rd
        .filter_map(|e| e.ok())
        .filter(|e| keep(&e.path()))
        .map(|e| {
            let path = e.path();
            FileEntry {
                name: e.file_name().to_string_lossy().into_owned(),
                modified: mtime_ms(&path),
                size: e.metadata().map(|m| m.len()).unwrap_or(0),
                path: path.to_string_lossy().into_owned(),
            }
        })
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.modified));
    out
}

#[tauri::command]
pub fn list_content(state: State<'_, AppState>, id: String) -> CmdResult<ContentDto> {
    let inst = Instance::load(&state.data()?, &id)?;
    let g = inst.game_dir();
    let (saves, shots, rps, sps) = (
        g.join("saves"),
        g.join("screenshots"),
        g.join("resourcepacks"),
        g.join("shaderpacks"),
    );
    let s = |p: &Path| p.to_string_lossy().into_owned();
    Ok(ContentDto {
        worlds: list_dir(&saves, |p| p.join("level.dat").is_file()),
        screenshots: list_dir(&shots, |p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))),
        resource_packs: list_dir(&rps, |p| p.is_dir() || p.extension().is_some_and(|e| e == "zip")),
        shader_packs: list_dir(&sps, |p| p.is_dir() || p.extension().is_some_and(|e| e == "zip")),
        dirs: ContentDirs {
            worlds: s(&saves),
            screenshots: s(&shots),
            resource_packs: s(&rps),
            shader_packs: s(&sps),
        },
    })
}
