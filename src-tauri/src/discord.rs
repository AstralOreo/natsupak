//! Discord Rich Presence. The UI says what is on screen (`discord_set_activity`);
//! a background thread owns the Discord connection, connects when Discord is
//! running (and again whenever it restarts), and sends the latest activity
//! right away while within Discord's rate limit (5 updates per 20 s); past
//! it, only the newest pending activity is sent once a slot frees up.
//!
//! Nothing is sent without an application id, or when the user turned
//! presence off in Settings.

use std::{
    collections::VecDeque,
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

use discord_rich_presence::{
    DiscordIpc, DiscordIpcClient,
    activity::{Activity, ActivityType, Assets, Button, Timestamps},
};
use serde::Deserialize;
use tauri::State;

use crate::state::{AppState, CmdResult};

/// Natsupak's Discord application (public; not a secret);
/// `discord_app_id` in config.toml overrides it.
pub const DEFAULT_APP_ID: Option<&str> = Some("1576197154903687192");

/// Image key of the logo uploaded to the Discord application's Rich Presence
/// assets.
const LOGO: &str = "logo";
/// Discord accepts 5 activity updates per 20 s.
const BURST: usize = 5;
const WINDOW: Duration = Duration::from_secs(20);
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

fn run(rx: mpsc::Receiver<Msg>, mut app_id: Option<String>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut wanted: Option<Presence> = None;
    // What Discord shows for us; nothing until we send something.
    let mut shown: Option<Presence> = None;
    let mut sends: VecDeque<Instant> = VecDeque::new();
    let mut last_try: Option<Instant> = None;
    loop {
        let now = Instant::now();
        while sends.front().is_some_and(|t| now.duration_since(*t) >= WINDOW) {
            sends.pop_front();
        }
        // How long until there is something to do.
        let wait = if app_id.is_none() || shown == wanted {
            None
        } else if client.is_none() && last_try.is_some_and(|t| now.duration_since(t) < RETRY) {
            last_try.map(|t| RETRY - now.duration_since(t))
        } else if sends.len() >= BURST {
            sends.front().map(|t| WINDOW - now.duration_since(*t))
        } else {
            Some(Duration::ZERO)
        };
        let msg = match wait {
            None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            Some(d) if d.is_zero() => rx.try_recv().map_err(|e| match e {
                mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout,
                mpsc::TryRecvError::Disconnected => mpsc::RecvTimeoutError::Disconnected,
            }),
            Some(d) => rx.recv_timeout(d),
        };
        match msg {
            Ok(Msg::AppId(id)) => {
                if id != app_id {
                    if let Some(mut c) = client.take() {
                        let _ = c.close();
                    }
                    app_id = id;
                    shown = None;
                    last_try = None;
                }
                continue;
            }
            Ok(Msg::Show(p)) => {
                wanted = p;
                // Take every message already queued: only the newest counts.
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let Some(id) = app_id.as_deref() else { continue };
        if shown == wanted || sends.len() >= BURST {
            continue;
        }
        if client.is_none() {
            if last_try.is_some_and(|t| t.elapsed() < RETRY) {
                continue;
            }
            last_try = Some(Instant::now());
            let mut c = DiscordIpcClient::new(id);
            if c.connect().is_err() {
                continue; // Discord is not running; try again later.
            }
            client = Some(c);
        }
        let c = client.as_mut().expect("connected above");
        let res = match &wanted {
            Some(p) => c.set_activity(activity(p)),
            None => c.clear_activity(),
        };
        sends.push_back(Instant::now());
        match res {
            Ok(()) => shown = wanted.clone(),
            Err(_) => {
                // Discord closed: it shows nothing now; reconnect next round.
                let _ = c.close();
                client = None;
                shown = None;
                last_try = None;
            }
        }
    }
    if let Some(mut c) = client {
        let _ = c.close();
    }
}

fn activity(p: &Presence) -> Activity<'_> {
    let mut assets = Assets::new()
        .large_image(p.image.as_deref().unwrap_or(LOGO))
        .large_text(p.image_text.as_deref().unwrap_or("Natsupak"));
    if let Some(s) = &p.small_image {
        assets = assets.small_image(s.as_str());
        if let Some(t) = &p.small_text {
            assets = assets.small_text(t.as_str());
        }
    }
    let mut a = Activity::new().details(clip(&p.details)).assets(assets);
    if let Some(s) = p.state.as_deref().filter(|s| !s.is_empty()) {
        a = a.state(clip(s));
    }
    if let Some(start) = p.start {
        a = a.timestamps(Timestamps::new().start(start));
    }
    if p.playing {
        a = a.activity_type(ActivityType::Playing);
    }
    let buttons: Vec<Button> = p
        .buttons
        .iter()
        .filter(|(_, url)| url.starts_with("https://"))
        .take(2)
        .map(|(label, url)| Button::new(clip_to(label, 32), url.as_str()))
        .collect();
    if !buttons.is_empty() {
        a = a.buttons(buttons);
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
        let mut cfg = state.config.write().unwrap();
        cfg.discord_presence = enabled;
        cfg.discord_app_id = app_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        cfg.save()?;
        effective_app_id(&cfg)
    };
    state.discord.set_app_id(id);
    crate::settings::get_config(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows a test activity in the real Discord for 10 s, then clears it.
    /// `cargo test -p natsupak -- --ignored discord_live`
    #[test]
    #[ignore]
    fn discord_live() {
        let t = Instant::now();
        let mut c = DiscordIpcClient::new(DEFAULT_APP_ID.unwrap());
        c.connect().expect("Discord is not running or refuses Rich Presence");
        eprintln!("connected in {:?}", t.elapsed());
        let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let p = Presence {
            details: "Testing Natsupak".into(),
            state: Some("Minecraft 1.21.1 · NeoForge".into()),
            small_image: Some("neoforged".into()),
            small_text: Some("NeoForge".into()),
            start: Some(start),
            playing: true,
            buttons: vec![("View on Modrinth".into(), "https://modrinth.com/mod/sodium".into())],
            ..Default::default()
        };
        c.set_activity(activity(&p)).expect("set_activity");
        eprintln!("activity set {:?} after start", t.elapsed());
        std::thread::sleep(Duration::from_secs(10));
        c.clear_activity().expect("clear_activity");
        c.close().ok();
    }

    /// The thread path as the app uses it at startup: an empty presence
    /// first, then the real one, which must go out at once.
    /// `cargo test -p natsupak -- --ignored discord_thread_live --nocapture`
    #[test]
    #[ignore]
    fn discord_thread_live() {
        let d = Discord::start(DEFAULT_APP_ID.map(str::to_owned));
        d.show(None);
        d.show(Some(Presence {
            details: "In the launcher".into(),
            state: Some("Home (thread test)".into()),
            ..Default::default()
        }));
        std::thread::sleep(Duration::from_secs(6));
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
