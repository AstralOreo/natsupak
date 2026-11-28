//! Discord Rich Presence. The UI says what is on screen (`discord_set_activity`);
//! a background thread owns the Discord connection, connects when Discord is
//! running (and again whenever it restarts), and sends at most one update
//! every few seconds, always the latest one (Discord rate-limits updates).
//!
//! Nothing is sent without an application id, or when the user turned
//! presence off in Settings.

use std::{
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
const MIN_GAP: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(15);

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
    // What Discord currently shows (`Some(None)`: cleared).
    let mut shown: Option<Option<Presence>> = None;
    let mut last_send = Instant::now() - MIN_GAP;
    let mut last_try = Instant::now() - RETRY;
    loop {
        let wait = if shown.as_ref() == Some(&wanted) { RETRY } else { MIN_GAP / 4 };
        match rx.recv_timeout(wait) {
            Ok(Msg::AppId(id)) => {
                if id != app_id {
                    if let Some(mut c) = client.take() {
                        let _ = c.close();
                    }
                    app_id = id;
                    shown = None;
                    last_try = Instant::now() - RETRY;
                }
            }
            Ok(Msg::Show(p)) => wanted = p,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let Some(id) = app_id.as_deref() else { continue };
        if shown.as_ref() == Some(&wanted) || last_send.elapsed() < MIN_GAP {
            continue;
        }
        if client.is_none() {
            if last_try.elapsed() < RETRY {
                continue;
            }
            last_try = Instant::now();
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
        last_send = Instant::now();
        match res {
            Ok(()) => shown = Some(wanted.clone()),
            Err(_) => {
                // Discord closed: reconnect on the next round.
                let _ = c.close();
                client = None;
                shown = None;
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
        let mut c = DiscordIpcClient::new(DEFAULT_APP_ID.unwrap());
        c.connect().expect("Discord is not running or refuses Rich Presence");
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
        std::thread::sleep(Duration::from_secs(10));
        c.clear_activity().expect("clear_activity");
        c.close().ok();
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
