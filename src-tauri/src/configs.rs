//! Mod config files of an instance (`config/`, `defaultconfigs/`): listed,
//! read as text and saved from the Configs tab's editor.
//!
//! Paths from the UI are relative to the game folder and must stay inside
//! one of [`ROOTS`]; symlinks that lead out of the game folder are refused.
//! Saves go through a temporary file and a rename, and are refused when the
//! file changed on disk since it was read (the game rewrites many configs).

use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

use natsu_core::instance::Instance;
use serde::Serialize;
use tauri::State;

use crate::state::{AppState, CmdResult, err};

/// Folders of the game directory whose files can be edited.
pub const ROOTS: [&str; 2] = ["config", "defaultconfigs"];
/// Larger files are not opened in the editor.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Listing stops here (a broken mod writing thousands of files).
const MAX_FILES: usize = 10_000;
const MAX_DEPTH: usize = 12;

#[derive(Serialize, Debug, PartialEq)]
pub struct ConfigFile {
    /// Relative to the game folder, `/`-separated, e.g. `config/jei/jei-client.ini`.
    path: String,
    size: u64,
    /// Milliseconds since the epoch.
    modified: u64,
}

#[derive(Serialize)]
pub struct ConfigText {
    text: String,
    modified: u64,
}

fn mtime_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// Every regular file under the editable folders, sorted by path.
pub fn list(game_dir: &Path) -> Vec<ConfigFile> {
    let mut out = Vec::new();
    for root in ROOTS {
        if root_dir(game_dir, root).is_some() {
            walk(&game_dir.join(root), root, 0, &mut out);
        }
    }
    out.sort_by_key(|f| f.path.to_lowercase());
    out
}

fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<ConfigFile>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if out.len() >= MAX_FILES {
            return;
        }
        let Ok(name) = e.file_name().into_string() else { continue };
        // symlink_metadata: links are not followed out of the folder.
        let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
        let path = format!("{rel}/{name}");
        if meta.is_dir() {
            walk(&e.path(), &path, depth + 1, out);
        } else if meta.is_file() {
            out.push(ConfigFile { path, size: meta.len(), modified: mtime_ms(&meta) });
        }
    }
}

/// The real path of an editable folder, if it is inside the game folder (a
/// `config` folder that is a link to elsewhere is not offered).
fn root_dir(game_dir: &Path, root: &str) -> Option<PathBuf> {
    let base = game_dir.join(root).canonicalize().ok()?;
    let game = game_dir.canonicalize().ok()?;
    base.starts_with(&game).then_some(base)
}

/// The file `rel` names inside `game_dir`, if it is allowed: relative, no
/// `..`, under one of [`ROOTS`], and (once links are resolved) still inside
/// that root.
pub fn resolve(game_dir: &Path, rel: &str) -> CmdResult<PathBuf> {
    let p = Path::new(rel);
    let mut parts = p.components();
    let root = match parts.next() {
        Some(Component::Normal(r)) => r.to_str().unwrap_or_default(),
        _ => return err("Not a config file"),
    };
    if !ROOTS.contains(&root) || parts.clone().next().is_none() || !parts.all(|c| matches!(c, Component::Normal(_))) {
        return err("Not a config file");
    }
    let full = game_dir.join(p);
    let base = root_dir(game_dir, root).ok_or_else(|| crate::state::CmdError("Not a config file".into()))?;
    // The file may not exist yet only when saving; check its folder then.
    let probe = if full.exists() { full.clone() } else { full.parent().map(Path::to_path_buf).unwrap_or_default() };
    match probe.canonicalize() {
        Ok(real) if real.starts_with(&base) => Ok(full),
        _ => err("Not a config file"),
    }
}

pub fn read(path: &Path) -> CmdResult<ConfigText> {
    let meta = fs::metadata(path).map_err(|e| crate::state::CmdError(format!("Cannot open: {e}")))?;
    if !meta.is_file() {
        return err("Not a file");
    }
    if meta.len() > MAX_BYTES {
        return err(format!("Too large to edit here ({} MB)", meta.len() / 1024 / 1024));
    }
    let bytes = fs::read(path).map_err(|e| crate::state::CmdError(format!("Cannot open: {e}")))?;
    let text = String::from_utf8(bytes).map_err(|_| crate::state::CmdError("Not a text file".into()))?;
    Ok(ConfigText { text, modified: mtime_ms(&meta) })
}

/// Saves `text`. With `expected` set, refuses when the file's modification
/// time is no longer that (changed on disk since it was opened). Returns the
/// new modification time.
pub fn write(path: &Path, text: &str, expected: Option<u64>) -> CmdResult<u64> {
    if let (Some(want), Ok(meta)) = (expected, fs::metadata(path))
        && mtime_ms(&meta) != want
    {
        return err("changed-on-disk");
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("config");
    let tmp = path.with_file_name(format!(".{name}.natsupak-tmp"));
    let io = |e: std::io::Error| crate::state::CmdError(format!("Cannot save: {e}"));
    // A new file: never write through something already there (a link).
    let _ = fs::remove_file(&tmp);
    {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(io)?;
        f.write_all(text.as_bytes()).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        fs::remove_file(&tmp).ok();
        return Err(io(e));
    }
    Ok(fs::metadata(path).map(|m| mtime_ms(&m)).unwrap_or(0))
}

fn game_dir(state: &AppState, id: &str) -> CmdResult<PathBuf> {
    Ok(Instance::load(&state.data()?, id)?.game_dir())
}

#[tauri::command]
pub async fn config_list(state: State<'_, AppState>, id: String) -> CmdResult<Vec<ConfigFile>> {
    let dir = game_dir(&state, &id)?;
    tokio::task::spawn_blocking(move || list(&dir))
        .await
        .map_err(|e| crate::state::CmdError(e.to_string()))
}

#[tauri::command]
pub fn config_read(state: State<'_, AppState>, id: String, path: String) -> CmdResult<ConfigText> {
    read(&resolve(&game_dir(&state, &id)?, &path)?)
}

#[tauri::command]
pub fn config_write(
    state: State<'_, AppState>,
    id: String,
    path: String,
    text: String,
    expected: Option<u64>,
) -> CmdResult<u64> {
    write(&resolve(&game_dir(&state, &id)?, &path)?, &text, expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("natsu-configs-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join("config/sub")).unwrap();
        fs::create_dir_all(dir.join("defaultconfigs")).unwrap();
        fs::create_dir_all(dir.join("mods")).unwrap();
        dir
    }

    #[test]
    fn lists_only_config_folders() {
        let dir = tmp("list");
        fs::write(dir.join("config/b.toml"), "x").unwrap();
        fs::write(dir.join("config/sub/A.json"), "{}").unwrap();
        fs::write(dir.join("defaultconfigs/c-server.toml"), "y").unwrap();
        fs::write(dir.join("mods/x.jar"), "jar").unwrap();
        fs::write(dir.join("options.txt"), "o").unwrap();
        let paths: Vec<_> = list(&dir).into_iter().map(|f| f.path).collect();
        assert_eq!(paths, ["config/b.toml", "config/sub/A.json", "defaultconfigs/c-server.toml"]);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn refuses_paths_outside_the_roots() {
        let dir = tmp("resolve");
        fs::write(dir.join("config/a.toml"), "x").unwrap();
        assert!(resolve(&dir, "config/a.toml").is_ok());
        assert!(resolve(&dir, "config/new.toml").is_ok(), "a new file in an existing folder");
        for bad in ["mods/x.jar", "options.txt", "config", "config/../options.txt", "/etc/passwd", "../x", "config/../../x"] {
            assert!(resolve(&dir, bad).is_err(), "{bad} must be refused");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("mods"), dir.join("config/out")).unwrap();
            assert!(resolve(&dir, "config/out/x.jar").is_err(), "links out of the root are refused");
        }
        fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_config_folder_is_not_offered() {
        let dir = tmp("linked-root");
        let outside = tmp("linked-root-target");
        fs::write(outside.join("secret.txt"), "s").unwrap();
        fs::remove_dir_all(dir.join("config")).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("config")).unwrap();
        assert!(resolve(&dir, "config/secret.txt").is_err());
        assert!(list(&dir).iter().all(|f| !f.path.starts_with("config/")));
        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(outside).ok();
    }

    #[test]
    fn saves_and_detects_changes_on_disk() {
        let dir = tmp("write");
        let f = dir.join("config/a.toml");
        fs::write(&f, "old").unwrap();
        let opened = read(&f).unwrap();
        assert_eq!(opened.text, "old");
        let saved = write(&f, "new\n", Some(opened.modified)).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "new\n");
        assert!(!dir.join("config/.a.toml.natsupak-tmp").exists());

        // The game rewrites it: a save based on the old copy is refused.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&f, "game").unwrap();
        let e = write(&f, "mine", Some(saved)).unwrap_err();
        assert_eq!(e.0, "changed-on-disk");
        assert_eq!(fs::read_to_string(&f).unwrap(), "game");
        // Overwrite on purpose.
        write(&f, "mine", None).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "mine");

        fs::write(dir.join("config/bin.dat"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(read(&dir.join("config/bin.dat")).is_err(), "binary files are not opened");
        fs::remove_dir_all(dir).ok();
    }
}
