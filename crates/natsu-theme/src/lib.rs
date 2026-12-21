//! The desktop's GTK theme colors, for the launcher UI (spec §1, §6).
//!
//! Sources, later ones winning:
//! 1. the GTK 3 theme's own `gtk.css` / `gtk-dark.css` (`@define-color`s),
//! 2. the accent color from the XDG settings portal,
//! 3. the user's `~/.config/gtk-3.0/gtk.css` and `~/.config/gtk-4.0/gtk.css`
//!    (and their imports), which tools such as Noctalia, Matugen, pywal and
//!    KDE's colors.css generator write.
//!
//! Dark/light comes from the portal's `color-scheme`, else the background's
//! luminance. [`watch`] re-reads on portal `SettingChanged` signals and when
//! any CSS or `settings.ini` file it depends on changes.

mod css;

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use futures::StreamExt;
use serde::Serialize;
use zbus::zvariant::Value;

pub use css::Color;
use css::Defines;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    Dark,
    Light,
}

/// Theme colors as CSS strings. Any of them may be missing; the UI keeps
/// its built-in value for those.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Theme {
    pub scheme: Option<Scheme>,
    pub bg: Option<String>,
    pub fg: Option<String>,
    pub card: Option<String>,
    pub sidebar: Option<String>,
    pub accent: Option<String>,
    pub accent_fg: Option<String>,
    pub danger: Option<String>,
    pub success: Option<String>,
    /// GTK theme name, when known.
    pub gtk_theme: Option<String>,
    /// CSS files the colors came from, for display.
    pub sources: Vec<String>,
}

const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_IFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const GNOME_IFACE: &str = "org.gnome.desktop.interface";

/// Session-bus handle to the settings portal.
pub struct Portal {
    proxy: zbus::Proxy<'static>,
}

impl Portal {
    pub async fn connect() -> zbus::Result<Self> {
        let conn = zbus::Connection::session().await?;
        let proxy = zbus::Proxy::new_owned(conn, PORTAL_DEST, PORTAL_PATH, PORTAL_IFACE).await?;
        Ok(Self { proxy })
    }

    async fn read(&self, ns: &str, key: &str) -> Option<zbus::zvariant::OwnedValue> {
        // ReadOne (portal v2) returns the value itself; the older Read wraps
        // it in an extra variant, which `unwrap_variant` strips.
        match self.proxy.call("ReadOne", &(ns, key)).await {
            Ok(v) => Some(v),
            Err(_) => self.proxy.call("Read", &(ns, key)).await.ok(),
        }
    }
}

fn unwrap_variant<'a>(v: &'a Value<'a>) -> &'a Value<'a> {
    match v {
        Value::Value(inner) => unwrap_variant(inner),
        other => other,
    }
}

struct PortalSettings {
    scheme: Option<Scheme>,
    accent: Option<Color>,
    gtk_theme: Option<String>,
}

async fn portal_settings(portal: Option<&Portal>) -> PortalSettings {
    let mut out = PortalSettings {
        scheme: None,
        accent: None,
        gtk_theme: None,
    };
    let Some(p) = portal else { return out };
    if let Some(v) = p.read(APPEARANCE, "color-scheme").await
        && let Value::U32(n) = unwrap_variant(&v)
    {
        out.scheme = match n {
            1 => Some(Scheme::Dark),
            2 => Some(Scheme::Light),
            _ => None,
        };
    }
    if let Some(v) = p.read(APPEARANCE, "accent-color").await
        && let Value::Structure(s) = unwrap_variant(&v)
    {
        let f: Vec<f64> = s
            .fields()
            .iter()
            .filter_map(|x| match unwrap_variant(x) {
                Value::F64(n) => Some(*n),
                _ => None,
            })
            .collect();
        // Out-of-range channels mean "no accent set".
        if f.len() == 3 && f.iter().all(|c| (0.0..=1.0).contains(c)) {
            out.accent = Some(Color::rgb(f[0], f[1], f[2]));
        }
    }
    if let Some(v) = p.read(GNOME_IFACE, "gtk-theme").await
        && let Value::Str(s) = unwrap_variant(&v)
        && !s.is_empty()
    {
        out.gtk_theme = Some(s.to_string());
    }
    out
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".config")))
}

fn user_gtk_dirs() -> Vec<PathBuf> {
    config_home()
        .map(|c| vec![c.join("gtk-3.0"), c.join("gtk-4.0")])
        .unwrap_or_default()
}

/// `gtk-theme-name` and `gtk-application-prefer-dark-theme` from settings.ini.
fn settings_ini() -> (Option<String>, bool) {
    let (mut name, mut dark) = (None, false);
    for dir in user_gtk_dirs() {
        let Ok(text) = std::fs::read_to_string(dir.join("settings.ini")) else {
            continue;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "gtk-theme-name" if name.is_none() => name = Some(v.trim().to_owned()),
                "gtk-application-prefer-dark-theme" => dark |= matches!(v.trim(), "1" | "true"),
                _ => {}
            }
        }
    }
    (name.filter(|n| !n.is_empty()), dark)
}

fn theme_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(h) = home() {
        dirs.push(h.join(".themes"));
    }
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".local/share")));
    if let Some(d) = data_home {
        dirs.push(d.join("themes"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(data_dirs.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("themes")));
    dirs
}

fn theme_css(name: &str, dark: bool) -> Option<PathBuf> {
    let files: &[&str] = if dark { &["gtk-dark.css", "gtk.css"] } else { &["gtk.css"] };
    theme_dirs().into_iter().find_map(|d| {
        files
            .iter()
            .map(|f| d.join(name).join("gtk-3.0").join(f))
            .find(|p| p.is_file())
    })
}

/// A read theme plus the files to watch for changes.
pub struct Snapshot {
    pub theme: Theme,
    watched: Vec<PathBuf>,
}

/// Reads the current theme. Never fails: missing sources leave fields empty.
pub async fn read(portal: Option<&Portal>) -> Snapshot {
    let ps = portal_settings(portal).await;
    let (ini_theme, ini_dark) = settings_ini();

    // GTK_THEME=Name[:dark] overrides everything, as it does for GTK apps.
    let env = std::env::var("GTK_THEME").ok().filter(|v| !v.is_empty());
    // An explicit `:dark` or `:light` variant decides, over the desktop.
    let (env_name, env_variant) = match env.as_deref().map(|v| v.split_once(':').unwrap_or((v, ""))) {
        Some((n, variant)) => (
            Some(n.to_owned()).filter(|n| !n.is_empty()),
            match variant {
                "dark" => Some(true),
                "light" => Some(false),
                _ => None,
            },
        ),
        None => (None, None),
    };
    let name = env_name.or(ps.gtk_theme).or(ini_theme);
    let want_dark =
        env_variant.unwrap_or_else(|| ps.scheme == Some(Scheme::Dark) || (ps.scheme.is_none() && ini_dark));

    let mut defs = Defines::default();
    if let Some(n) = &name
        && let Some(p) = theme_css(n, want_dark)
    {
        defs.load_file(&p);
    }
    let portal_accent = ps.accent.is_some();
    if let Some(a) = ps.accent {
        defs.set("accent_bg_color", a.css());
        defs.set("accent_color", a.css());
        defs.raw.remove("accent_fg_color");
    }
    for dir in user_gtk_dirs() {
        defs.load_file(&dir.join("gtk.css"));
    }

    let bg = defs.first(&["window_bg_color", "theme_bg_color", "bg_color"]);
    let fg = defs.first(&["window_fg_color", "theme_fg_color", "fg_color"]);
    let accent = defs.first(&["accent_bg_color", "theme_selected_bg_color", "accent_color", "selected_bg_color"]);
    // With the desktop's accent the theme's own selected-text colour was
    // made for another background: only a user override (gtk.css) counts.
    let fg_names: &[&str] = if portal_accent {
        &["accent_fg_color"]
    } else {
        &["accent_fg_color", "theme_selected_fg_color", "selected_fg_color"]
    };
    let accent_fg = defs.first(fg_names).or_else(|| accent.map(|a| a.contrasting()));
    let scheme = ps
        .scheme
        .or_else(|| bg.map(|b| if b.luminance() < 0.2 { Scheme::Dark } else { Scheme::Light }))
        .or(if want_dark { Some(Scheme::Dark) } else { None });

    let mut watched: Vec<PathBuf> = defs.files.clone();
    for dir in user_gtk_dirs() {
        for f in ["gtk.css", "settings.ini"] {
            let p = dir.join(f);
            if !watched.contains(&p) {
                watched.push(p);
            }
        }
    }

    let s = |c: Option<Color>| c.map(|c| c.css());
    Snapshot {
        theme: Theme {
            scheme,
            bg: s(bg),
            fg: s(fg),
            card: s(defs.first(&["card_bg_color", "view_bg_color", "theme_base_color", "base_color"])),
            sidebar: s(defs.first(&["sidebar_bg_color", "headerbar_bg_color"])),
            accent: s(accent),
            accent_fg: s(accent_fg),
            danger: s(defs.first(&[
                "error_color",
                "destructive_color",
                "error_bg_color",
                "destructive_bg_color",
            ])),
            success: s(defs.first(&["success_color", "success_bg_color"])),
            gtk_theme: name,
            sources: defs.files.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        },
        watched,
    }
}

fn stamps(files: &[PathBuf]) -> Vec<Option<SystemTime>> {
    files
        .iter()
        .map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok())
        .collect()
}

/// Calls `on_change` with the initial theme and then on every change.
/// Runs until the task is dropped.
pub async fn watch(mut on_change: impl FnMut(Theme) + Send) {
    let portal = Portal::connect().await.ok();
    let mut signals = match &portal {
        Some(p) => p.proxy.receive_signal("SettingChanged").await.ok(),
        None => None,
    };
    let mut snap = read(portal.as_ref()).await;
    let mut stamp = stamps(&snap.watched);
    on_change(snap.theme.clone());

    // Theme generators rewrite files in bursts; polling mtimes at this pace
    // is cheap and needs no inotify dependency.
    let mut tick = tokio::time::interval(Duration::from_millis(1200));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if stamps(&snap.watched) == stamp {
                    continue;
                }
            }
            msg = async {
                match signals.as_mut() {
                    Some(s) => s.next().await,
                    None => std::future::pending().await,
                }
            } => {
                if msg.is_none() {
                    signals = None;
                    continue;
                }
            }
        }
        // Let a burst of writes or signals settle.
        tokio::time::sleep(Duration::from_millis(150)).await;
        let next = read(portal.as_ref()).await;
        stamp = stamps(&next.watched);
        if next.theme != snap.theme {
            on_change(next.theme.clone());
        }
        snap = next;
    }
}
