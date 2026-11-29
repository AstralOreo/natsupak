//! Launching and stopping instances.
//!
//! Events:
//! - `task:progress` / `task:done`: download/preparation progress (Downloads page)
//! - `game:log`: batches of parsed log entries for the console
//! - `game:state`: idle / preparing / running transitions, exit code, crash report

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use natsu_core::{
    account::LaunchAccount,
    install::{Events, TaskEvent, prepare_version},
    instance::Instance,
    launch::{GameLogs, GameProcess, LogStream, build_command, find_crash_report, instance_features, stage_instance},
    logs::{LogEntry, LogLevel, LogParser},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::oneshot;

use crate::state::{AppState, CmdResult, GameSlot, RunState, err};

#[derive(Clone, Serialize)]
pub(crate) struct TaskProgress {
    pub id: u64,
    pub instance_id: String,
    pub title: String,
    pub stage: String,
    pub done_files: usize,
    pub total_files: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Serialize)]
pub(crate) struct TaskDone {
    pub id: u64,
    pub instance_id: String,
    pub error: Option<String>,
    pub cancelled: bool,
}

#[derive(Clone, Serialize)]
struct GameLog<'a> {
    instance_id: &'a str,
    entries: &'a [LogEntry],
}

#[derive(Clone, Serialize)]
struct GameState {
    instance_id: String,
    state: RunState,
    exit_code: Option<i32>,
    crash_report: Option<String>,
    error: Option<String>,
}

fn emit_state(app: &AppHandle, id: &str, state: RunState) {
    let _ = app.emit(
        "game:state",
        GameState {
            instance_id: id.to_owned(),
            state,
            exit_code: None,
            crash_report: None,
            error: None,
        },
    );
}

fn now_ms() -> Option<u64> {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).ok()
}

fn launcher_log(app: &AppHandle, id: &str, level: LogLevel, text: impl Into<String>) {
    let entry = LogEntry {
        level,
        timestamp: now_ms(),
        thread: None,
        logger: Some("launcher".into()),
        text: text.into(),
        stream: LogStream::Stdout,
    };
    let _ = app.emit("game:log", GameLog { instance_id: id, entries: &[entry] });
}

/// Starts preparing and launching; returns the download task id at once.
/// (Async so it runs on the Tokio runtime, which the spawned tasks need.)
#[tauri::command]
pub async fn launch_instance(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<u64> {
    let data = state.data()?;
    let inst = Instance::load(&data, &id)?;
    let task = state.next_task_id();
    {
        let mut games = state.games.lock().unwrap();
        if games.contains_key(&id) {
            return err(format!("{} is already running", inst.config.name));
        }
        games.insert(id.clone(), GameSlot::Preparing { task });
    }
    emit_state(&app, &id, RunState::Preparing);

    let title = format!("{} · Minecraft {}", inst.config.name, inst.config.minecraft_version);
    let prep = tokio::spawn(prepare(app.clone(), inst, task, title));
    state.tasks.lock().unwrap().insert(task, prep.abort_handle());

    let app2 = app.clone();
    tokio::spawn(async move {
        let result = prep.await;
        let state = app2.state::<AppState>();
        state.tasks.lock().unwrap().remove(&task);
        let (error, cancelled) = match &result {
            Ok(Ok(_)) => (None, false),
            Ok(Err(e)) => (Some(e.0.clone()), false),
            Err(_) => (Some("Cancelled".to_owned()), true),
        };
        let _ = app2.emit(
            "task:done",
            TaskDone {
                id: task,
                instance_id: id.clone(),
                error: error.clone(),
                cancelled,
            },
        );
        match result {
            Ok(Ok((game, logs))) => run(app2.clone(), id, game, logs).await,
            _ => {
                state.games.lock().unwrap().remove(&id);
                if let Some(e) = &error {
                    launcher_log(&app2, &id, LogLevel::Error, format!("Launch failed: {e}"));
                }
                let _ = app2.emit(
                    "game:state",
                    GameState {
                        instance_id: id,
                        state: RunState::Idle,
                        exit_code: None,
                        crash_report: None,
                        error: if cancelled { None } else { error },
                    },
                );
            }
        }
    });
    Ok(task)
}

/// Account → downloads → natives → spawn.
async fn prepare(app: AppHandle, inst: Instance, task: u64, title: String) -> CmdResult<(GameProcess, GameLogs)> {
    let state = app.state::<AppState>();
    let data = state.data()?;
    let dl = state.dl();
    let id = inst.id.clone();
    // Global defaults for every group the instance does not override. Never
    // saved: playtime is recorded on a freshly loaded instance.
    let inst = inst.resolved(&state.config().game);

    let account = match state.config().dev_offline_account {
        Some(name) => {
            launcher_log(&app, &id, LogLevel::Warn, format!("Using offline development account “{name}”"));
            LaunchAccount::offline_dev(&name)
        }
        None => state.auth()?.launch_account(inst.config.default_account.as_deref()).await?,
    };
    launcher_log(
        &app,
        &id,
        LogLevel::Info,
        match &inst.config.loader {
            Some(l) => format!(
                "Preparing Minecraft {} with {} {} for {}",
                inst.config.minecraft_version,
                l.kind.display_name(),
                l.short_version(&inst.config.minecraft_version),
                account.username
            ),
            None => format!("Preparing Minecraft {} for {}", inst.config.minecraft_version, account.username),
        },
    );

    let events = {
        let app = app.clone();
        let id = id.clone();
        Events::new(move |ev| {
            let (stage, p) = match ev {
                TaskEvent::Stage(s) => (s, Default::default()),
                TaskEvent::Progress(s, p) => (s, p),
                TaskEvent::Warning(w) => {
                    launcher_log(&app, &id, LogLevel::Warn, w);
                    return;
                }
            };
            let _ = app.emit(
                "task:progress",
                TaskProgress {
                    id: task,
                    instance_id: id.clone(),
                    title: title.clone(),
                    stage: stage.to_string(),
                    done_files: p.done_files,
                    total_files: p.total_files,
                    done_bytes: p.done_bytes,
                    total_bytes: p.total_bytes,
                },
            );
        })
    };
    let features = instance_features(&inst);
    let version_id = natsu_loaders::launch_version(&dl, &data, &inst, &events).await?;
    let prepared = prepare_version(
        &dl,
        &data,
        &version_id,
        &features,
        inst.config.java.path.clone(),
        &events,
    )
    .await?;
    stage_instance(&data, &inst, &prepared)?;
    let cmd = build_command(&data, &inst, &prepared, &account)?;
    for w in &cmd.warnings {
        launcher_log(&app, &id, LogLevel::Warn, w.clone());
    }
    launcher_log(&app, &id, LogLevel::Info, format!("Starting: {}", cmd.display()));
    Ok(cmd.spawn()?)
}

/// Owns a running game until it exits.
async fn run(app: AppHandle, id: String, mut game: GameProcess, logs: GameLogs) {
    let state = app.state::<AppState>();
    let (kill_tx, kill_rx) = oneshot::channel();
    state.games.lock().unwrap().insert(id.clone(), GameSlot::Running { kill: Some(kill_tx) });
    emit_state(&app, &id, RunState::Running);

    let forwarder = tokio::spawn(forward_logs(app.clone(), id.clone(), logs));
    let status = tokio::select! {
        s = game.wait() => s,
        _ = kill_rx => {
            let _ = game.kill().await;
            game.wait().await
        }
    };
    let _ = forwarder.await;

    let started = game.started;
    let now = SystemTime::now();
    let played = now.duration_since(started).unwrap_or(Duration::ZERO).as_secs();
    let mut error = None;
    if let Ok(data) = state.data()
        && let Ok(mut inst) = Instance::load(&data, &id)
    {
        let ended = now.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if let Err(e) = inst.record_session(ended, played) {
            error = Some(format!("Could not save playtime: {e}"));
        }
    }

    let (exit_code, crash_report) = match &status {
        Ok(s) => {
            let report = (!s.success())
                .then(|| {
                    state.data().ok().and_then(|d| {
                        Instance::load(&d, &id).ok().and_then(|i| find_crash_report(&i.game_dir(), started))
                    })
                })
                .flatten();
            (s.code(), report.map(|p| p.to_string_lossy().into_owned()))
        }
        Err(e) => {
            error = Some(e.to_string());
            (None, None)
        }
    };
    launcher_log(
        &app,
        &id,
        if exit_code == Some(0) { LogLevel::Info } else { LogLevel::Warn },
        match exit_code {
            Some(c) => format!("Game exited with code {c} after {played}s"),
            None => format!("Game was stopped after {played}s"),
        },
    );
    state.games.lock().unwrap().remove(&id);
    let _ = app.emit(
        "game:state",
        GameState {
            instance_id: id,
            state: RunState::Idle,
            exit_code,
            crash_report,
            error,
        },
    );
}

/// Parses output and emits it in batches (at most every 50 ms).
async fn forward_logs(app: AppHandle, id: String, mut logs: GameLogs) {
    let mut parser = LogParser::new();
    let mut batch: Vec<LogEntry> = Vec::new();
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    let flush = |batch: &mut Vec<LogEntry>| {
        if !batch.is_empty() {
            let _ = app.emit("game:log", GameLog { instance_id: &id, entries: batch });
            batch.clear();
        }
    };
    loop {
        tokio::select! {
            line = logs.recv() => match line {
                Some(line) => {
                    if let Some(mut entry) = parser.feed(&line) {
                        // Plain lines (mods printing to stdout, stack traces, or a
                        // mod replacing the XML log layout) carry no time: use arrival.
                        entry.timestamp = entry.timestamp.or_else(now_ms);
                        batch.push(entry);
                        if batch.len() >= 500 {
                            flush(&mut batch);
                        }
                    }
                }
                None => break,
            },
            _ = tick.tick() => flush(&mut batch),
        }
    }
    batch.extend(parser.flush().map(|mut e| {
        e.timestamp = e.timestamp.or_else(now_ms);
        e
    }));
    flush(&mut batch);
}

#[tauri::command]
pub fn stop_instance(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let mut games = state.games.lock().unwrap();
    match games.get_mut(&id) {
        Some(GameSlot::Running { kill }) => {
            if let Some(tx) = kill.take() {
                let _ = tx.send(());
            }
            Ok(())
        }
        Some(GameSlot::Preparing { task }) => {
            if let Some(handle) = state.tasks.lock().unwrap().get(task) {
                handle.abort();
            }
            Ok(())
        }
        None => err("The instance is not running"),
    }
}

#[tauri::command]
pub fn cancel_task(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    match state.tasks.lock().unwrap().get(&id) {
        Some(handle) => {
            handle.abort();
            Ok(())
        }
        None => err("That task has already finished"),
    }
}
