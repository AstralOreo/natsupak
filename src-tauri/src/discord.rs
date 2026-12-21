//! Discord Rich Presence. The UI says what is on screen (`discord_set_activity`);
//! a background thread owns the Discord connection, connects when Discord is
//! running (and again whenever it restarts) and sends each change at once,
//! skipping identical ones, as CurseForge does. Changes arriving within
//! `SETTLE` of each other (fast clicking) are merged: only the newest is sent.
//!
//! Nothing is sent without an application id, or when the user turned
//! presence off in Settings.

use std::{
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::State;

use crate::{
    discord_ipc::Client,
    state::{AppState, CmdResult},
};

/// Natsupak's Discord application (public; not a secret);
/// `discord_app_id` in config.toml overrides it.
pub const DEFAULT_APP_ID: Option<&str> = Some("1576197154903687192");

/// Image key of the logo uploaded to the Discord application's Rich Presence
/// assets.
const LOGO: &str = "logo";
/// Updates sent to Discord so far (checked by the live tests).
static SENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Quiet time after a change before it is sent, so a burst of changes
/// becomes one update.
const SETTLE: Duration = Duration::from_millis(150);
/// How often to look for Discord when it is not running.
const RETRY: Duration = Duration::from_secs(5);

/// What the UI wants shown, already worded.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Presence {
    /// First line.
    pub details: String,
    /// Second line.
    pub state: Option<String>,
    /// Large picture: an `https://` image (a project icon) or an asset key;
    /// the logo when `None`.
    pub image: Option<String>,
    pub image_text: Option<String>,
    /// Small corner picture (asset key or URL).
    pub small_image: Option<String>,
    pub small_text: Option<String>,
    /// Unix time in milliseconds; Discord shows "elapsed" from it.
    pub start: Option<i64>,
    /// "Playing" instead of the plain status.
    #[serde(default)]
    pub playing: bool,
    /// At most two `(label, https URL)` buttons.
    #[serde(default)]
    pub buttons: Vec<(String, String)>,
}

enum Msg {
    /// New app id (or none: disconnect and stay quiet).
    AppId(Option<String>),
    Show(Option<Presence>),
}

pub struct Discord {
    tx: Mutex<mpsc::Sender<Msg>>,
}

impl Discord {
    pub fn start(app_id: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("discord-presence".into())
            .spawn(move || run(rx, app_id))
            .expect("spawn discord thread");
        Self { tx: Mutex::new(tx) }
    }

    pub fn set_app_id(&self, id: Option<String>) {
        let _ = self.tx.lock().unwrap().send(Msg::AppId(id));
    }

    pub fn show(&self, p: Option<Presence>) {
        let _ = self.tx.lock().unwrap().send(Msg::Show(p));
    }
}

/// The app id in effect: the user's, else the built-in one; none when off.
pub fn effective_app_id(cfg: &natsu_core::config::Config) -> Option<String> {
    if !cfg.discord_presence {
        return None;
    }
    cfg.discord_app_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or(DEFAULT_APP_ID.map(str::to_owned))
}

/// `NATSU_DISCORD_DEBUG=1` logs the presence thread's steps to stderr.
fn debug(msg: impl FnOnce() -> String) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("NATSU_DISCORD_DEBUG").is_some()) {
        eprintln!("natsupak discord: {}", msg());
    }
}

fn run(rx: mpsc::Receiver<Msg>, mut app_id: Option<String>) {
    let mut client: Option<Client> = None;
    let mut wanted: Option<Presence> = None;
    // What Discord shows for us; nothing until we send something.
    let mut shown: Option<Presence> = None;
    let mut last_try: Option<Instant> = None;
    // Connect right away: Vesktop can take seconds to accept a connection,
    // so the handshake overlaps with the launcher starting up. Changes sent
    // meanwhile queue up and are merged afterwards.
    if let Some(id) = app_id.as_deref() {
        last_try = Some(Instant::now());
        match Client::connect(id) {
            Ok(c) => client = Some(c),
            Err(e) => debug(|| format!("startup connect failed: {e}")),
        }
    }
    loop {
        // Wait for a change; with one pending, wait until it settles (or until
        // it is time to look for Discord again).
        let pending = app_id.is_some() && shown != wanted;
        let wait = match (pending, client.is_none(), last_try) {
            (false, ..) => None,
            (true, true, Some(t)) if t.elapsed() < RETRY => Some(RETRY.saturating_sub(t.elapsed()).max(SETTLE)),
            (true, ..) => Some(SETTLE),
        };
        let msg = match wait {
            None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            Some(d) => rx.recv_timeout(d),
        };
        match msg {
            Ok(Msg::AppId(id)) => {
                if id != app_id {
                    client = None; // closes the old connection
                    app_id = id;
                    shown = None;
                    last_try = None;
                }
                continue;
            }
            Ok(Msg::Show(p)) => {
                wanted = p;
                continue; // send once no newer change arrives within SETTLE
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let Some(id) = app_id.as_deref() else { continue };
        if shown == wanted {
            continue;
        }
        if client.is_none() {
            if last_try.is_some_and(|t| t.elapsed() < RETRY) {
                continue;
            }
            last_try = Some(Instant::now());
            let t = Instant::now();
            match Client::connect(id) {
                Ok(c) => {
                    debug(|| format!("connected in {:?}", t.elapsed()));
                    client = Some(c);
                }
                Err(e) => {
                    debug(|| format!("connect failed after {:?}: {e}", t.elapsed()));
                    continue; // Discord is not running or stuck; try again later.
                }
            }
        }
        let c = client.as_mut().expect("connected above");
        let t = Instant::now();
        let res = c.set_activity(wanted.as_ref().map(activity));
        debug(|| format!("set_activity {:?} in {:?}", res.as_ref().err().map(|e| e.to_string()), t.elapsed()));
        SENT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match res {
            Ok(_) => shown = wanted.clone(),
            Err(_) => {
                // Discord closed or stopped answering: drop the connection
                // (it shows nothing for us now) and reconnect after RETRY,
                // not in a tight loop.
                client = None;
                shown = None;
                last_try = Some(Instant::now());
            }
        }
    }
    drop(client);
}

/// The `activity` object of a SET_ACTIVITY request.
fn activity(p: &Presence) -> Value {
    let mut assets = json!({
        "large_image": p.image.as_deref().unwrap_or(LOGO),
        "large_text": p.image_text.as_deref().unwrap_or("Natsupak"),
    });
    if let Some(s) = &p.small_image {
        assets["small_image"] = json!(s);
        if let Some(t) = &p.small_text {
            assets["small_text"] = json!(t);
        }
    }
    let mut a = json!({ "details": clip(&p.details), "assets": assets });
    if let Some(s) = p.state.as_deref().filter(|s| !s.is_empty()) {
        a["state"] = json!(clip(s));
    }
    if let Some(start) = p.start {
        a["timestamps"] = json!({ "start": start });
    }
    if p.playing {
        a["type"] = json!(0); // "Playing"
    }
    let buttons: Vec<Value> = p
        .buttons
        .iter()
        .filter(|(_, url)| url.starts_with("https://"))
        .take(2)
        .map(|(label, url)| json!({ "label": clip_to(label, 32), "url": url }))
        .collect();
    if !buttons.is_empty() {
        a["buttons"] = json!(buttons);
    }
    a
}

/// Discord rejects text over 128 characters.
fn clip(s: &str) -> String {
    clip_to(s, 128)
}

fn clip_to(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        s.chars().take(max - 1).chain(['…']).collect()
    }
}

/// Shows (or with `None`, clears) the launcher's activity in Discord.
#[tauri::command]
pub fn discord_set_activity(state: State<'_, AppState>, presence: Option<Presence>) {
    state.discord.show(presence);
}

/// Turns presence on or off and sets a custom application id.
#[tauri::command]
pub fn set_discord(
    state: State<'_, AppState>,
    enabled: bool,
    app_id: Option<String>,
) -> CmdResult<crate::settings::ConfigDto> {
    let id = {
        state.update_config(|cfg| {
            cfg.discord_presence = enabled;
            cfg.discord_app_id = app_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            effective_app_id(cfg)
        })?
    };
    state.discord.set_app_id(id);
    crate::settings::get_config(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows a test activity in the real Discord for 10 s, then clears it,
    /// and checks that Discord kept the timer.
    /// `cargo test -p natsupak -- --ignored discord_live --nocapture`
    #[test]
    #[ignore]
    fn discord_live() {
        let t = Instant::now();
        let mut c = Client::connect(DEFAULT_APP_ID.unwrap()).expect("Discord is not running or refuses Rich Presence");
        eprintln!("connected in {:?}", t.elapsed());
        let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
            - 90_000;
        let p = Presence {
            details: "Testing Natsupak".into(),
            state: Some("Minecraft 1.21.1 · NeoForge".into()),
            small_image: Some("neoforged".into()),
            small_text: Some("NeoForge".into()),
            start: Some(start),
            buttons: vec![("View on Modrinth".into(), "https://modrinth.com/mod/sodium".into())],
            ..Default::default()
        };
        let applied = c.set_activity(Some(activity(&p))).expect("set_activity");
        eprintln!("applied in {:?}: {applied}", t.elapsed());
        assert!(applied["timestamps"]["start"].is_number(), "Discord dropped the timer: {applied}");
        std::thread::sleep(Duration::from_secs(10));
        c.set_activity(None).expect("clear");
    }

    /// The thread as the app drives it: an empty presence at startup, then
    /// a burst of screen changes (fast clicking). Discord must show the last
    /// one at once, with the session timer at about 2:00 and counting.
    /// `cargo test -p natsupak -- --ignored discord_thread_live`
    #[test]
    #[ignore]
    fn discord_thread_live() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let d = Discord::start(DEFAULT_APP_ID.map(str::to_owned));
        d.show(None);
        for i in 0..12 {
            d.show(Some(Presence {
                details: format!("Fast click {i}"),
                start: Some(now - 120_000),
                ..Default::default()
            }));
            std::thread::sleep(Duration::from_millis(40));
        }
        d.show(Some(Presence {
            details: "In the launcher".into(),
            state: Some("Home (thread test)".into()),
            start: Some(now - 120_000),
            ..Default::default()
        }));
        std::thread::sleep(Duration::from_secs(1));
        let sent = SENT.load(std::sync::atomic::Ordering::Relaxed);
        eprintln!("13 changes in ~0.5 s -> {sent} update(s) sent");
        assert!(sent <= 2, "the burst was not merged: {sent} updates");
        std::thread::sleep(Duration::from_secs(14));
        d.show(None);
        std::thread::sleep(Duration::from_secs(1));
    }

    #[test]
    fn clips_long_text() {
        assert_eq!(clip_to("abcdef", 4), "abc…");
        assert_eq!(clip_to("abc", 4), "abc");
    }

    #[test]
    fn app_id_follows_config() {
        let mut cfg = natsu_core::config::Config {
            discord_app_id: Some("123".into()),
            ..Default::default()
        };
        assert_eq!(effective_app_id(&cfg).as_deref(), Some("123"));
        cfg.discord_presence = false;
        assert_eq!(effective_app_id(&cfg), None);
    }
}
