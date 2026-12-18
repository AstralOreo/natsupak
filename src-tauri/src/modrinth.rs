//! Modrinth browsing and instance content (milestone M4).

use std::{future::Future, sync::Arc};

use natsu_download::ProgressFn;

use natsu_core::instance::Instance;
use natsu_mods::{
    Catalog, InstallReport, Installed, Request, Target, Update, content,
    modrinth::{Category, Project, SearchQuery, SearchResults, Source, Version},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    launch::{TaskDone, TaskProgress},
    state::{AppState, CmdError, CmdResult},
};

async fn catalog(state: &AppState) -> Catalog {
    state.catalog().await
}

fn target(state: &AppState, id: &str) -> CmdResult<Target> {
    Ok(Target::of(&Instance::load(&state.data()?, id)?))
}

#[tauri::command]
pub async fn modrinth_search(state: State<'_, AppState>, query: SearchQuery) -> CmdResult<SearchResults> {
    Ok(catalog(&state).await.search(&query).await?)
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
    let cat = catalog(&state).await;
    let project = cat.project(&id).await?;
    let author = cat.author(&project).await;
    Ok(ProjectDto { project, author })
}

/// Where a clicked link should go: a project page in the app when it points
/// at a Modrinth or CurseForge project the app can show, otherwise the
/// browser (`url`, with CurseForge's redirect page skipped).
#[derive(Serialize)]
pub struct LinkTarget {
    project: Option<String>,
    url: String,
}

#[tauri::command]
pub async fn resolve_link(state: State<'_, AppState>, url: String) -> CmdResult<LinkTarget> {
    use natsu_mods::{cfbrowse, links::{self, ProjectLink}};
    let project = match links::parse(&url) {
        Some(ProjectLink::Modrinth(id)) => Some(id),
        Some(ProjectLink::CurseForgeId(n)) => Some(cfbrowse::project_id(n)),
        Some(ProjectLink::CurseForgeSlug { slug, class }) => match catalog(&state).await.curseforge.as_ref() {
            Some(cf) => cf.project_by_slug(&slug, class).await.ok().flatten(),
            None => None,
        },
        None => None,
    };
    let url = links::unwrap_linkout(&url).unwrap_or(url);
    Ok(LinkTarget { project, url })
}

#[tauri::command]
pub async fn modrinth_versions(
    state: State<'_, AppState>,
    id: String,
    loaders: Vec<String>,
    game_versions: Vec<String>,
) -> CmdResult<Vec<Version>> {
    Ok(catalog(&state).await.versions(&id, &loaders, &game_versions).await?)
}

/// One version (for CurseForge, with its changelog, which lists leave out).
#[tauri::command]
pub async fn modrinth_version(state: State<'_, AppState>, id: String) -> CmdResult<Version> {
    Ok(catalog(&state).await.version(&id).await?)
}

/// Search categories of a source (Modrinth when none is given).
#[tauri::command]
pub async fn modrinth_categories(state: State<'_, AppState>, source: Option<Source>) -> CmdResult<Vec<Category>> {
    Ok(catalog(&state).await.categories(source.unwrap_or_default()).await?)
}

/// Installed content of an instance, identified on Modrinth where possible.
#[tauri::command]
pub async fn content_list(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Installed>> {
    let t = target(&state, &id)?;
    let mut items = content::scan(&catalog(&state).await, &t).await?;
    if let Ok(cf) = state.curseforge() {
        let _ = content::fill_curseforge_icons(&cf, &t, &mut items).await;
    }
    Ok(items)
}

#[tauri::command]
pub async fn content_updates(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Update>> {
    Ok(content::check_updates(&catalog(&state).await, &target(&state, &id)?).await?)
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
    let mr = catalog(&state).await;
    run_task(&app, &state, id, title, "content", move |progress| async move {
        content::install(&mr, &data, &target, &requests, Some(progress)).await
    })
    .await
}

/// Runs a download-heavy job as a task: progress goes to Downloads as
/// `task:progress`, it can be cancelled there, and `task:done` reports the end.
pub(crate) async fn run_task<T, F, Fut>(
    app: &AppHandle,
    state: &AppState,
    instance_id: String,
    title: String,
    stage: &str,
    job: F,
) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(ProgressFn) -> Fut,
    Fut: Future<Output = natsu_core::Result<T>> + Send + 'static,
{
    let task = state.next_task_id();
    let progress: ProgressFn = {
        let (app, id, title, stage) = (app.clone(), instance_id.clone(), title, stage.to_owned());
        Arc::new(move |p: natsu_download::Progress| {
            let _ = app.emit(
                "task:progress",
                TaskProgress {
                    id: task,
                    instance_id: id.clone(),
                    title: title.clone(),
                    stage: stage.clone(),
                    done_files: p.done_files,
                    total_files: p.total_files,
                    done_bytes: p.done_bytes,
                    total_bytes: p.total_bytes,
                },
            );
        })
    };
    progress(Default::default());
    let handle = tokio::spawn(job(progress));
    state.tasks.lock().unwrap().insert(task, handle.abort_handle());
    let result = handle.await;
    app.state::<AppState>().tasks.lock().unwrap().remove(&task);

    let (out, error, cancelled) = match result {
        Ok(Ok(v)) => (Ok(v), None, false),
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
            instance_id,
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

#[tauri::command]
pub fn content_set_locked(
    state: State<'_, AppState>,
    id: String,
    folder: String,
    file: String,
    locked: bool,
) -> CmdResult<()> {
    Ok(content::set_locked(&target(&state, &id)?, &folder, &file, locked)?)
}
