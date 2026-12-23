//! Launcher config at `~/.config/natsupak/config.toml`.

use std::{collections::BTreeMap, fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    error::IoContext,
    instance::{JavaSettings, Resolution},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Chosen by the user on first run; `None` until then.
    #[serde(default)]
    pub data_dir: Option<PathBuf>,
    /// Azure app client ID used for Microsoft login (M2).
    #[serde(default)]
    pub azure_client_id: Option<String>,
    #[serde(default = "default_concurrency")]
    pub download_concurrency: usize,
    /// Development only: when set, every launch uses an offline account with
    /// this name instead of a Microsoft account (spec §8).
    #[serde(default)]
    pub dev_offline_account: Option<String>,
    /// The user's own CurseForge API key (from console.curseforge.com).
    /// Secret: lives only in this file, never in the repository. Overrides
    /// the built-in one; read it through [`Config::curseforge_key`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curseforge_api_key: Option<String>,
    /// UI colors: the Natsupak palette (default; light/dark follows the
    /// desktop), the desktop's GTK colors, or the palette forced dark/light.
    #[serde(default)]
    pub theme: ThemeMode,
    /// Launch settings every instance uses unless it overrides that group.
    #[serde(default)]
    pub game: GameDefaults,
    /// Show what the launcher is doing in Discord (Rich Presence).
    #[serde(default = "yes")]
    pub discord_presence: bool,
    /// Discord application id for Rich Presence; the built-in one when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord_app_id: Option<String>,
    /// A Gitea (or Forgejo) server used as an extra mod source. Its access
    /// token lives in the keyring, never here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gitea: Option<GiteaSource>,
    /// Look for a newer Natsupak release (on Gitea) at startup.
    #[serde(default = "yes")]
    pub check_updates: bool,
}

/// A Gitea server whose repos tagged with `topic` are mods (one repo per
/// mod, one release per version).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiteaSource {
    /// Base URL, e.g. `https://gitea.example.net`.
    pub url: String,
    #[serde(default = "default_gitea_topic")]
    pub topic: String,
    /// User that uploads go under. When unset it is asked from the server,
    /// which needs a token with the `read:user` scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

pub fn default_gitea_topic() -> String {
    "minecraft-mod".into()
}

fn yes() -> bool {
    true
}

/// Global launch settings. Instances follow them per group (Java, memory,
/// launch, window) unless they override that group (`instance::Overrides`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameDefaults {
    /// Java executable and extra JVM arguments (group "java"); memory
    /// (group "memory").
    #[serde(default)]
    pub java: JavaSettings,
    /// Group "launch": wrapper command, GPU and environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapper: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Group "window": the game window size; Minecraft's default when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<Resolution>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// The Natsupak palette, light or dark following the desktop preference.
    #[default]
    Natsupak,
    /// Live colors from the GTK theme and XDG settings portal.
    System,
    /// The Natsupak palette, always dark.
    Dark,
    /// The Natsupak palette, always light.
    Light,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_dir: None,
            azure_client_id: None,
            download_concurrency: default_concurrency(),
            dev_offline_account: None,
            curseforge_api_key: None,
            theme: ThemeMode::default(),
            game: GameDefaults::default(),
            discord_presence: true,
            discord_app_id: None,
            gitea: None,
            check_updates: true,
        }
    }
}

fn default_concurrency() -> usize {
    16
}

/// CurseForge key put into release builds: `NATSUPAK_CURSEFORGE_KEY` in the
/// environment at compile time (a CI secret). Absent from ordinary builds.
const BUILT_IN_CURSEFORGE_KEY: Option<&str> = option_env!("NATSUPAK_CURSEFORGE_KEY");

/// The first key that is not blank, trimmed.
fn pick_key<'a>(own: Option<&'a str>, built_in: Option<&'a str>) -> Option<&'a str> {
    [own, built_in].into_iter().flatten().map(str::trim).find(|k| !k.is_empty())
}

/// Config folder name.
const APP_DIR: &str = "natsupak";

/// `%APPDATA%` on Windows; `$XDG_CONFIG_HOME`, else `~/.config`, elsewhere.
fn config_base() -> Result<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| Error::Invalid("APPDATA is not set".into()));
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| Error::Invalid("neither XDG_CONFIG_HOME nor HOME is set".into()))
}

impl Config {
    /// The CurseForge API key to use: the user's own, else the built-in one.
    pub fn curseforge_key(&self) -> Option<&str> {
        pick_key(self.curseforge_api_key.as_deref(), BUILT_IN_CURSEFORGE_KEY)
    }

    /// Whether the user saved a key of their own.
    pub fn has_own_curseforge_key(&self) -> bool {
        pick_key(self.curseforge_api_key.as_deref(), None).is_some()
    }

    /// `$XDG_CONFIG_HOME/natsupak/config.toml`, else `~/.config/…`.
    pub fn path() -> Result<PathBuf> {
        Ok(config_base()?.join(APP_DIR).join("config.toml"))
    }

    /// Loads the config, or the defaults if the file does not exist yet.
    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|e| Error::Toml {
                path,
                message: e.to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Io { path, source }),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| Error::Toml {
            path: path.clone(),
            message: e.to_string(),
        })?;
        // Written next to it and renamed over it, so a crash never leaves a
        // half-written file. The config can hold the CurseForge API key, so
        // the file is owner-only from the start.
        let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut o = fs::OpenOptions::new();
            o.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
            let mut f = o.open(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(Error::Io { path: tmp, source: e });
        }
        fs::rename(&tmp, &path).at(&path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_curseforge_key_wins_over_the_built_in_one() {
        assert_eq!(pick_key(Some(" own "), Some("built-in")), Some("own"));
        assert_eq!(pick_key(None, Some("built-in\n")), Some("built-in"));
        assert_eq!(pick_key(Some("  "), Some("built-in")), Some("built-in"));
        // An unset CI secret arrives as an empty string.
        assert_eq!(pick_key(None, Some("")), None);
        assert_eq!(pick_key(None, None), None);
    }

    #[test]
    fn game_defaults_round_trip() {
        let mut c = Config::default();
        c.game.java.extra_args = vec!["-XX:+UseZGC".into()];
        c.game.wrapper = Some("gamemoderun".into());
        c.game.env.insert("A".into(), "1".into());
        c.game.resolution = Some(Resolution { width: 1600, height: 900 });
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.game, c.game);
        // Files from before the section existed still load.
        let old: Config = toml::from_str("theme = \"dark\"\n").unwrap();
        assert_eq!(old.game, GameDefaults::default());
    }
}
