//! What this machine offers games: installed wrappers and GPUs.

use std::collections::BTreeMap;

use natsu_core::{
    launch::KNOWN_WRAPPERS,
    system::{self, Gpu},
};
use serde::Serialize;

#[derive(Serialize)]
pub struct SystemInfo {
    /// Wrapper command → installed.
    wrappers: BTreeMap<&'static str, bool>,
    /// Default GPU first.
    gpus: Vec<Gpu>,
}

#[tauri::command]
pub async fn system_info() -> SystemInfo {
    tauri::async_runtime::spawn_blocking(|| SystemInfo {
        wrappers: KNOWN_WRAPPERS.iter().map(|w| (*w, system::find_program(w).is_some())).collect(),
        gpus: system::gpus(),
    })
    .await
    .expect("system scan does not panic")
}
