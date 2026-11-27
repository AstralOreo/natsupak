//! Modrinth browsing and instance content (milestone M4).

use std::sync::Arc;

use natsu_core::instance::Instance;
use natsu_mods::{
    InstallReport, Installed, Modrinth, Request, Target, Update, content,
    modrinth::{Category, Project, SearchQuery, SearchResults, Version},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    launch::{TaskDone, TaskProgress},
    state::{AppState, CmdError, CmdResult},
};

fn client(state: &AppState) -> Modrinth {
    Modrinth::new(state.dl())
}

fn target(state: &AppState, id: &str) -> CmdResult<Target> {
    Ok(Target::of(&Instance::load(&state.data()?, id)?))
}

#[tauri::command]
pub async fn modrinth_search(state: State<'_, AppState>, query: SearchQuery) -> CmdResult<SearchResults> {
    Ok(client(&state).search(&query).await?)
}

#[derive(Serialize)]
pub struct ProjectDto {
    #[serde(flatten)]
    project: Project,
    /// Owner's username (or the first team member's).
    author: Option<String>,
}

#[tauri::command]
pub async fn modrinth_project(state: State<'_, AppState>, id: String) -> CmdResult<ProjectDto> {
    let mr = client(&state);
    let (project, members) = tokio::join!(mr.project(&id), mr.members(&id));
    let mut members = members.unwrap_or_default();
    members.sort_by_key(|m| (m.role != "Owner", m.ordering));
    Ok(ProjectDto {
        project: project?,
        author: members.into_iter().next().map(|m| m.user.username),
    })
}

#[tauri::command]
pub async fn modrinth_versions(
    state: State<'_, AppState>,
    id: String,
    loaders: Vec<String>,
    game_versions: Vec<String>,
) -> CmdResult<Vec<Version>> {
    Ok(client(&state).versions(&id, &loaders, &game_versions).await?)
}

#[tauri::command]
pub async fn modrinth_categories(state: State<'_, AppState>) -> CmdResult<Vec<Category>> {
    Ok(client(&state).categories().await?)
}

/// Installed content of an instance, identified on Modrinth where possible.
#[tauri::command]
pub async fn content_list(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Installed>> {
    Ok(content::scan(&client(&state), &target(&state, &id)?).await?)
}

#[tauri::command]
pub async fn content_updates(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Update>> {
    Ok(content::check_updates(&client(&state), &target(&state, &id)?).await?)
}

/// Installs (or updates) projects with their required dependencies. Shows
/// up in Downloads and can be cancelled there.
#[tauri::command]
pub async fn content_install(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    requests: Vec<Request>,
    title: String,
) -> CmdResult<InstallReport> {
    let data = state.data()?;
    let target = target(&state, &id)?;
    let mr = client(&state);
    let task = state.next_task_id();

    let progress = {
        let (app, id, title) = (app.clone(), id.clone(), title.clone());
        Arc::new(move |p: natsu_download::Progress| {
            let _ = app.emit(
                "task:progress",
                TaskProgress {
                    id: task,
                    instance_id: id.clone(),
                    title: title.clone(),
                    stage: "content".into(),
                    done_files: p.done_files,
                    total_files: p.total_files,
                    done_bytes: p.done_bytes,
                    total_bytes: p.total_bytes,
                },
            );
        })
    };
    progress(Default::default());
    let handle = tokio::spawn(async move { content::install(&mr, &data, &target, &requests, Some(progress)).await });
    state.tasks.lock().unwrap().insert(task, handle.abort_handle());
    let result = handle.await;
    app.state::<AppState>().tasks.lock().unwrap().remove(&task);

    let (out, error, cancelled) = match result {
        Ok(Ok(report)) => (Ok(report), None, false),
        Ok(Err(e)) => {
            let msg = e.to_string();
            (Err(CmdError(msg.clone())), Some(msg), false)
        }
        Err(e) if e.is_cancelled() => (Err(CmdError("Cancelled".into())), None, true),
        Err(e) => (Err(CmdError(e.to_string())), Some(e.to_string()), false),
    };
    let _ = app.emit(
        "task:done",
        TaskDone {
            id: task,
            instance_id: id,
            error,
            cancelled,
        },
    );
    out
}

#[tauri::command]
pub fn content_remove(state: State<'_, AppState>, id: String, folder: String, file: String) -> CmdResult<()> {
    Ok(content::remove(&target(&state, &id)?, &folder, &file)?)
}

#[tauri::command]
pub fn content_set_pinned(
    state: State<'_, AppState>,
    id: String,
    folder: String,
    file: String,
    pinned: bool,
) -> CmdResult<()> {
    Ok(content::set_pinned(&target(&state, &id)?, &folder, &file, pinned)?)
}
