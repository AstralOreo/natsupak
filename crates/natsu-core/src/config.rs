//! Launcher config at `~/.config/natsupak/config.toml`.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, error::IoContext};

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
    /// UI colors: follow the desktop's GTK theme (default) or use the
    /// launcher's own palette.
    #[serde(default)]
    pub theme: ThemeMode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Live colors from the GTK theme and XDG settings portal.
    #[default]
    System,
    Dark,
    Light,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_dir: None,
            azure_client_id: None,
            download_concurrency: default_concurrency(),
            dev_offline_account: None,
            theme: ThemeMode::default(),
        }
    }
}

fn default_concurrency() -> usize {
    16
}

/// Config folder name (the app was called NatsuLauncher before).
const APP_DIR: &str = "natsupak";
const LEGACY_APP_DIR: &str = "natsu-launcher";

fn config_base() -> Result<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| Error::Invalid("neither XDG_CONFIG_HOME nor HOME is set".into()))
}

/// Moves `~/.config/natsu-launcher` to `~/.config/natsupak` once.
fn migrate_legacy_dir() {
    let Ok(base) = config_base() else { return };
    let (old, new) = (base.join(LEGACY_APP_DIR), base.join(APP_DIR));
    if old.is_dir() && !new.exists() {
        let _ = fs::rename(&old, &new);
    }
}

impl Config {
    /// `$XDG_CONFIG_HOME/natsupak/config.toml`, else `~/.config/…`.
    pub fn path() -> Result<PathBuf> {
        Ok(config_base()?.join(APP_DIR).join("config.toml"))
    }

    /// Loads the config, or the defaults if the file does not exist yet.
    pub fn load() -> Result<Self> {
        migrate_legacy_dir();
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
        fs::write(&path, text).at(&path)
    }
}
