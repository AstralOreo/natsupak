//! Global Minecraft settings: launch defaults every instance follows unless
//! it overrides a group, and the in-game `options.txt` template for new
//! instances.

use std::collections::BTreeMap;

use natsu_core::{config::GameDefaults, instance::Instance, options};
use serde::Serialize;
use tauri::State;

use crate::state::{AppState, CmdResult, err};

#[tauri::command]
pub fn get_game_defaults(state: State<'_, AppState>) -> GameDefaults {
    state.config().game
}

#[tauri::command]
pub fn set_game_defaults(state: State<'_, AppState>, game: GameDefaults) -> CmdResult<GameDefaults> {
    let mut game = game;
    if game.java.max_memory_mb < 512 {
        return err("Maximum memory must be at least 512 MB");
    }
    if game.java.min_memory_mb.is_some_and(|m| m > game.java.max_memory_mb) {
        return err("Minimum memory cannot exceed maximum memory");
    }
    let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    game.wrapper = clean(game.wrapper);
    game.gpu = clean(game.gpu);
    game.java.path = game.java.path.filter(|p| !p.as_os_str().is_empty());
    game.java.extra_args.retain(|a| !a.trim().is_empty());
    let mut cfg = state.config.write().unwrap();
    cfg.game = game;
    cfg.save()?;
    Ok(cfg.game.clone())
}

#[derive(Serialize)]
pub struct GameOptions {
    /// A template exists (new instances get it).
    exists: bool,
    /// Every option in the template; the UI edits a few well-known ones.
    values: BTreeMap<String, String>,
}

#[tauri::command]
pub fn get_game_options(state: State<'_, AppState>) -> CmdResult<GameOptions> {
    let t = options::read_template(&state.data()?)?;
    Ok(GameOptions {
        exists: t.is_some(),
        values: t.unwrap_or_default().into_iter().collect(),
    })
}

/// Sets (value) or removes (null) options in the template.
#[tauri::command]
pub fn set_game_options(
    state: State<'_, AppState>,
    changes: BTreeMap<String, Option<String>>,
) -> CmdResult<GameOptions> {
    if let Some(k) = changes.keys().find(|k| k.is_empty() || k.contains([':', '\n'])) {
        return err(format!("Not an option name: {k}"));
    }
    if changes.values().flatten().any(|v| v.contains('\n')) {
        return err("Option values cannot span lines");
    }
    let changes: Vec<_> = changes.into_iter().collect();
    options::update_template(&state.data()?, &changes)?;
    get_game_options(state)
}

/// Takes all options (keybinds included) from an instance that has been played.
#[tauri::command]
pub fn capture_game_options(state: State<'_, AppState>, id: String) -> CmdResult<GameOptions> {
    let data = state.data()?;
    let inst = Instance::load(&data, &id)?;
    if !inst.game_dir().join("options.txt").is_file() {
        return err(format!("{} has no game options yet. Start it once first.", inst.config.name));
    }
    options::capture_template(&data, &inst.game_dir())?;
    get_game_options(state)
}

#[tauri::command]
pub fn clear_game_options(state: State<'_, AppState>) -> CmdResult<GameOptions> {
    options::clear_template(&state.data()?)?;
    get_game_options(state)
}
