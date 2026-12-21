//! Launching and stopping instances.
//!
//! Events:
//! - `task:progress` / `task:done`: download/preparation progress (Downloads page)
//! - `game:log`: batches of parsed log entries for the console
//! - `game:state`: idle / preparing / running transitions, exit code, crash report
//!
//! A running game outlives Natsupak: each launch leaves a record in
//! `<data>/running/<instance>.json` (pid + kernel start time), and
//! `adopt_games` picks still-running games up again after a restart. Their
//! output then comes from `logs/latest.log`, since the pipes are gone.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use natsu_core::{
    account::LaunchAccount,
    install::{Events, TaskEvent, prepare_version},
    instance::Instance,
    launch::{
        GameLogs, GameProcess, LogLine, LogStream, build_command, find_crash_report, instance_features, stage_instance,
    },
    logs::{LogEntry, LogLevel, LogParser},
    paths::DataDir,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{mpsc, oneshot};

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

    let record = state.data().ok().and_then(|data| {
        let rec = RunRecord::of(game.pid()?, game.started)?;
        rec.save(&data, &id).ok()
    });

    let forwarder = tokio::spawn(forward_logs(app.clone(), id.clone(), logs, 0));
    let status = tokio::select! {
        s = game.wait() => s,
        _ = kill_rx => {
            let _ = game.kill().await;
            game.wait().await
        }
    };
    let _ = forwarder.await;
    if let Some(path) = record {
        let _ = std::fs::remove_file(path);
    }

    let (exit_code, success, error) = match &status {
        Ok(s) => (s.code(), Some(s.success()), None),
        Err(e) => (None, None, Some(e.to_string())),
    };
    finish(&app, id, game.started, SystemTime::now(), exit_code, success, error);
}

/// Saves playtime, logs the exit and tells the UI the game is over.
/// `success` is `None` when the exit status is unknown (an adopted game).
fn finish(
    app: &AppHandle,
    id: String,
    started: SystemTime,
    ended: SystemTime,
    exit_code: Option<i32>,
    success: Option<bool>,
    mut error: Option<String>,
) {
    let state = app.state::<AppState>();
    let played = ended.duration_since(started).unwrap_or(Duration::ZERO).as_secs();
    let inst = state.data().ok().and_then(|d| Instance::load(&d, &id).ok());
    if let Some(mut inst) = inst.clone() {
        let ended = ended.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if let Err(e) = inst.record_session(ended, played) {
            error = error.or(Some(format!("Could not save playtime: {e}")));
        }
    }
    let crash_report = (success != Some(true))
        .then(|| inst.and_then(|i| find_crash_report(&i.game_dir(), started)))
        .flatten()
        .map(|p| p.to_string_lossy().into_owned());

    launcher_log(
        app,
        &id,
        if exit_code == Some(0) || (success.is_none() && crash_report.is_none()) {
            LogLevel::Info
        } else {
            LogLevel::Warn
        },
        match (exit_code, success) {
            (Some(c), _) => format!("Game exited with code {c} after {played}s"),
            (None, None) => format!("Game closed after {played}s"),
            (None, Some(_)) => format!("Game was stopped after {played}s"),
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

/// What finds a game again after Natsupak restarts. `ticks` is the process
/// start time (`/proc/<pid>/stat` on Linux, the creation FILETIME on
/// Windows), so a reused pid is not mistaken for it.
#[derive(Serialize, Deserialize)]
struct RunRecord {
    pid: u32,
    ticks: u64,
    /// Unix milliseconds.
    started: u64,
}

impl RunRecord {
    fn of(pid: u32, started: SystemTime) -> Option<Self> {
        Some(Self {
            pid,
            ticks: proc_ticks(pid)?,
            started: started.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64,
        })
    }

    fn dir(data: &DataDir) -> PathBuf {
        data.root().join("running")
    }

    fn save(&self, data: &DataDir, id: &str) -> std::io::Result<PathBuf> {
        let dir = Self::dir(data);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{id}.json"));
        std::fs::write(&path, serde_json::to_vec(self).unwrap_or_default())?;
        Ok(path)
    }

    fn started(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(self.started)
    }

    fn alive(&self) -> bool {
        proc_ticks(self.pid) == Some(self.ticks)
    }
}

/// The process start time (field 22 of `/proc/<pid>/stat`); `None` once it
/// is gone or a zombie.
#[cfg(not(windows))]
fn proc_ticks(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = stat[stat.rfind(')')? + 1..].split_whitespace();
    if fields.next()? == "Z" {
        return None;
    }
    fields.nth(18)?.parse().ok()
}

/// The process creation time; `None` once it has exited or is gone.
#[cfg(windows)]
fn proc_ticks(pid: u32) -> Option<u64> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, STILL_ACTIVE},
        System::Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    // SAFETY: the handle is checked, only read from and closed here.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let mut code = 0u32;
        let ok = GetProcessTimes(h, &mut created, &mut exited, &mut kernel, &mut user) != 0
            && GetExitCodeProcess(h, &mut code) != 0
            && code == STILL_ACTIVE as u32;
        CloseHandle(h);
        ok.then_some(((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64)
    }
}

/// Ends an adopted game's process at once.
#[cfg(not(windows))]
async fn kill_pid(pid: u32) {
    let _ = tokio::process::Command::new("kill").args(["-KILL", &pid.to_string()]).status().await;
}

#[cfg(windows)]
async fn kill_pid(pid: u32) {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
    };
    // SAFETY: the handle is checked and closed here.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

/// Picks up games that were started by an earlier Natsupak and still run.
/// Records of games that ended meanwhile are cleared, and their playtime is
/// saved up to the last write of their log. Returns the adopted instance ids.
#[tauri::command]
pub async fn adopt_games(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    let data = state.data()?;
    let Ok(entries) = std::fs::read_dir(RunRecord::dir(&data)) else {
        return Ok(Vec::new());
    };
    let mut adopted = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        if state.games.lock().unwrap().contains_key(&id) {
            continue;
        }
        let rec: Option<RunRecord> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let inst = Instance::load(&data, &id).ok();
        let (Some(rec), Some(mut inst)) = (rec, inst) else {
            let _ = std::fs::remove_file(&path);
            continue;
        };
        if !rec.alive() {
            let _ = std::fs::remove_file(&path);
            // Closed while Natsupak was away: count the time up to its last log line.
            let log = inst.game_dir().join("logs/latest.log");
            if let Some(ended) = std::fs::metadata(&log).and_then(|m| m.modified()).ok()
                && let Ok(played) = ended.duration_since(rec.started())
            {
                let at = ended.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let _ = inst.record_session(at, played.as_secs());
            }
            continue;
        }
        let (kill_tx, kill_rx) = oneshot::channel();
        state.games.lock().unwrap().insert(id.clone(), GameSlot::Running { kill: Some(kill_tx) });
        tokio::spawn(watch_adopted(app.clone(), inst, rec, path, kill_rx));
        adopted.push(id);
    }
    Ok(adopted)
}

/// Follows an adopted game until its process ends.
async fn watch_adopted(app: AppHandle, inst: Instance, rec: RunRecord, record: PathBuf, kill_rx: oneshot::Receiver<()>) {
    let id = inst.id.clone();
    emit_state(&app, &id, RunState::Running);
    launcher_log(
        &app,
        &id,
        LogLevel::Info,
        format!(
            "{} was still running from an earlier Natsupak (process {}). Its output below is read from logs/latest.log.",
            inst.config.name, rec.pid
        ),
    );

    let (tx, rx) = mpsc::unbounded_channel();
    let mut tail = Tail::new(inst.game_dir().join("logs/latest.log"), rec.started());
    let backlog = tail.poll(&tx);
    let forwarder = tokio::spawn(forward_logs(app.clone(), id.clone(), rx, backlog));

    let mut kill_rx = Some(kill_rx);
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            _ = tick.tick() => {
                tail.poll(&tx);
                if !rec.alive() {
                    break;
                }
            }
            r = async { kill_rx.as_mut().unwrap().await }, if kill_rx.is_some() => {
                kill_rx = None;
                // `alive` also checks the start time, so a reused pid is left alone.
                if r.is_ok() && rec.alive() {
                    kill_pid(rec.pid).await;
                }
            }
        }
    }
    tail.poll(&tx);
    drop(tx);
    let _ = forwarder.await;
    let _ = std::fs::remove_file(record);
    finish(&app, id, rec.started(), SystemTime::now(), None, None, None);
}

/// Reads the lines appended to a log file since the last poll.
struct Tail {
    path: PathBuf,
    /// Older files belong to an earlier session and are ignored.
    since: SystemTime,
    pos: u64,
    rest: Vec<u8>,
}

impl Tail {
    fn new(path: PathBuf, since: SystemTime) -> Self {
        Self {
            path,
            since: since - Duration::from_secs(2),
            pos: 0,
            rest: Vec::new(),
        }
    }

    /// Sends the new complete lines; returns how many.
    fn poll(&mut self, tx: &mpsc::UnboundedSender<LogLine>) -> usize {
        let Some(buf) = read_from(&self.path, self.since, &mut self.pos) else {
            return 0;
        };
        self.rest.extend(buf);
        let Some(cut) = self.rest.iter().rposition(|&b| b == b'\n') else {
            // A "line" that never ends is not kept growing forever.
            if self.rest.len() > 1 << 20 {
                self.rest.clear();
            }
            return 0;
        };
        let done: Vec<u8> = self.rest.drain(..=cut).collect();
        let mut n = 0;
        for line in done.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
            let text = String::from_utf8_lossy(line).trim_end_matches('\r').to_owned();
            if tx.send(LogLine { stream: LogStream::Stdout, text }).is_ok() {
                n += 1;
            }
        }
        n
    }
}

fn read_from(path: &Path, since: SystemTime, pos: &mut u64) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.modified().ok()? < since {
        return None;
    }
    if meta.len() < *pos {
        *pos = 0; // truncated
    }
    if meta.len() == *pos {
        return None;
    }
    // Catching up on a big log (a game found again after a restart): only
    // its last 4 MB, which is more than the console keeps anyway.
    const MAX_READ: u64 = 4 << 20;
    if meta.len() - *pos > MAX_READ {
        *pos = meta.len() - MAX_READ;
    }
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(*pos)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    *pos += buf.len() as u64;
    Some(buf)
}

/// Parses output and emits it in batches (at most every 50 ms). The first
/// `unstamped` lines are old (read back from a log file): they don't get
/// the arrival time, their own time is in their text.
async fn forward_logs(app: AppHandle, id: String, mut logs: GameLogs, mut unstamped: usize) {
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
                    let old = unstamped > 0;
                    unstamped = unstamped.saturating_sub(1);
                    if let Some(mut entry) = parser.feed(&line) {
                        // Plain lines (mods printing to stdout, stack traces, or a
                        // mod replacing the XML log layout) carry no time: use arrival.
                        if !old {
                            entry.timestamp = entry.timestamp.or_else(now_ms);
                        }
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
        Some(GameSlot::Busy) | None => err("The instance is not running"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_know_a_live_process_and_a_reused_pid() {
        let me = std::process::id();
        let rec = RunRecord::of(me, SystemTime::now()).expect("own /proc entry");
        assert!(rec.alive());
        let reused = RunRecord { ticks: rec.ticks + 1, ..rec };
        assert!(!reused.alive(), "same pid, other start time");
        assert_eq!(proc_ticks(u32::MAX), None);
    }

    #[test]
    fn tail_sends_whole_lines_and_skips_old_files() {
        let dir = std::env::temp_dir().join(format!("natsupak-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("latest.log");
        std::fs::write(&path, "[12:00:00] [main/INFO]: one\n[12:00:01] [main/WARN]: tw").unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();

        let mut old = Tail::new(path.clone(), SystemTime::now() + Duration::from_secs(60));
        assert_eq!(old.poll(&tx), 0, "a log older than the game is not read");

        let mut tail = Tail::new(path.clone(), SystemTime::now() - Duration::from_secs(60));
        assert_eq!(tail.poll(&tx), 1);
        assert_eq!(rx.try_recv().unwrap().text, "[12:00:00] [main/INFO]: one");
        assert_eq!(tail.poll(&tx), 0);

        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"o\r\nthree\n").unwrap();
        assert_eq!(tail.poll(&tx), 2);
        assert_eq!(rx.try_recv().unwrap().text, "[12:00:01] [main/WARN]: two");
        assert_eq!(rx.try_recv().unwrap().text, "three");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
