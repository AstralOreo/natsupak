//! Instances: `instances/<id>/instance.toml` plus the game directory.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, error::IoContext, paths::DataDir};

const INSTANCE_FILE: &str = "instance.toml";

/// Fields not needed until later milestones (hooks, mod lock list, source
/// modpack) will be added with `#[serde(default)]` so existing files keep
/// loading.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceConfig {
    pub name: String,
    /// File name in the data folder's `icons/` (older instances: a file in
    /// the instance folder).
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    pub minecraft_version: String,
    /// Mod loader; `None` is vanilla.
    #[serde(default)]
    pub loader: Option<Loader>,
    /// UUID of the account to launch with; the active account when unset.
    #[serde(default)]
    pub default_account: Option<String>,
    /// Command prepended to the Java invocation, e.g. `gamemoderun mangohud`.
    #[serde(default)]
    pub wrapper: Option<String>,
    #[serde(default)]
    pub playtime_secs: u64,
    /// Unix timestamp (seconds).
    #[serde(default)]
    pub last_played: Option<u64>,
    #[serde(default)]
    pub java: JavaSettings,
    #[serde(default)]
    pub resolution: Option<Resolution>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// PCI address of the GPU to render on (`system::gpus`); the desktop's
    /// default GPU when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl LoaderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
        }
    }
}

impl std::str::FromStr for LoaderKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "fabric" => Ok(Self::Fabric),
            "quilt" => Ok(Self::Quilt),
            "forge" => Ok(Self::Forge),
            "neoforge" => Ok(Self::NeoForge),
            _ => Err(Error::Invalid(format!("unknown mod loader `{s}`"))),
        }
    }
}

/// A mod loader and its version. For Forge and NeoForge `version` is the
/// full Maven version (e.g. `1.20.1-47.3.0`, `21.1.77`), which is what the
/// installer URL needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loader {
    pub kind: LoaderKind,
    pub version: String,
}

impl Loader {
    /// The loader's own version number without Minecraft-version affixes
    /// (`1.7.10-10.13.4.1614-1.7.10` → `10.13.4.1614`).
    pub fn short_version(&self, minecraft: &str) -> String {
        let v = self.version.as_str();
        let v = v.strip_prefix(&format!("{minecraft}-")).unwrap_or(v);
        v.strip_suffix(&format!("-{minecraft}")).unwrap_or(v).to_owned()
    }

    /// Id of the installed launch profile, `versions/<id>/<id>.json`.
    pub fn profile_id(&self, minecraft: &str) -> String {
        format!("{minecraft}-{}-{}", self.kind.as_str(), self.short_version(minecraft))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaSettings {
    /// Overrides the Mojang runtime picked from the version's `javaVersion`.
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub min_memory_mb: Option<u32>,
    #[serde(default = "default_max_memory")]
    pub max_memory_mb: u32,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

impl Default for JavaSettings {
    fn default() -> Self {
        Self {
            path: None,
            min_memory_mb: None,
            max_memory_mb: default_max_memory(),
            extra_args: Vec::new(),
        }
    }
}

fn default_max_memory() -> u32 {
    4096
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub id: String,
    pub dir: PathBuf,
    pub config: InstanceConfig,
}

impl Instance {
    pub fn create(data: &DataDir, name: &str, minecraft_version: &str, loader: Option<Loader>) -> Result<Self> {
        let id = slugify(name);
        if id.is_empty() {
            return Err(Error::Invalid(format!("`{name}` is not a usable instance name")));
        }
        let dir = data.instance(&id);
        if dir.exists() {
            return Err(Error::InstanceExists(id));
        }
        let instance = Self {
            id,
            dir,
            config: InstanceConfig {
                name: name.to_owned(),
                icon: None,
                group: None,
                minecraft_version: minecraft_version.to_owned(),
                loader,
                default_account: None,
                wrapper: None,
                playtime_secs: 0,
                last_played: None,
                java: JavaSettings::default(),
                resolution: None,
                env: BTreeMap::new(),
                gpu: None,
            },
        };
        fs::create_dir_all(instance.game_dir()).at(&instance.game_dir())?;
        instance.save()?;
        Ok(instance)
    }

    pub fn load(data: &DataDir, id: &str) -> Result<Self> {
        let dir = data.instance(id);
        let path = dir.join(INSTANCE_FILE);
        if !path.is_file() {
            return Err(Error::InstanceNotFound(id.to_owned()));
        }
        Self::load_from(id.to_owned(), dir, &path)
    }

    fn load_from(id: String, dir: PathBuf, path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).at(path)?;
        let config = toml::from_str(&text).map_err(|e| Error::Toml {
            path: path.to_owned(),
            message: e.to_string(),
        })?;
        Ok(Self { id, dir, config })
    }

    /// All instances, sorted by name. Unreadable ones are skipped.
    pub fn list(data: &DataDir) -> Result<Vec<Self>> {
        let root = data.instances();
        let entries = match fs::read_dir(&root) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::Io { path: root, source: e }),
        };
        let mut out: Vec<Self> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let id = e.file_name().to_str()?.to_owned();
                let path = e.path().join(INSTANCE_FILE);
                Self::load_from(id, e.path(), &path).ok()
            })
            .collect();
        out.sort_by_key(|i| i.config.name.to_lowercase());
        Ok(out)
    }

    pub fn save(&self) -> Result<()> {
        let path = self.dir.join(INSTANCE_FILE);
        let text = toml::to_string_pretty(&self.config).map_err(|e| Error::Toml {
            path: path.clone(),
            message: e.to_string(),
        })?;
        let tmp = self.dir.join(format!("{INSTANCE_FILE}.tmp"));
        fs::write(&tmp, text).at(&tmp)?;
        fs::rename(&tmp, &path).at(&path)
    }

    /// The `.minecraft` equivalent: saves, mods, options, logs.
    pub fn game_dir(&self) -> PathBuf {
        self.dir.join("minecraft")
    }

    pub fn natives_dir(&self) -> PathBuf {
        self.dir.join("natives")
    }

    /// Adds a finished session to the playtime counters and saves.
    pub fn record_session(&mut self, ended_at_unix: u64, duration_secs: u64) -> Result<()> {
        self.config.playtime_secs += duration_secs;
        self.config.last_played = Some(ended_at_unix);
        self.save()
    }
}

/// Lowercase ASCII alphanumerics with single dashes.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("My Cool Pack!! 1.20"), "my-cool-pack-1-20");
        assert_eq!(slugify("  --  "), "");
    }

    #[test]
    fn loader_ids() {
        let l = Loader {
            kind: LoaderKind::Forge,
            version: "1.7.10-10.13.4.1614-1.7.10".into(),
        };
        assert_eq!(l.short_version("1.7.10"), "10.13.4.1614");
        assert_eq!(l.profile_id("1.7.10"), "1.7.10-forge-10.13.4.1614");
        let n = Loader {
            kind: LoaderKind::NeoForge,
            version: "21.1.77".into(),
        };
        assert_eq!(n.profile_id("1.21.1"), "1.21.1-neoforge-21.1.77");
        let cfg: InstanceConfig = toml::from_str(
            "name = \"A\"\nminecraft_version = \"1.21.1\"\n[loader]\nkind = \"neoforge\"\nversion = \"21.1.77\"\n",
        )
        .unwrap();
        assert_eq!(cfg.loader, Some(n));
    }

    #[test]
    fn config_roundtrip_and_defaults() {
        let cfg: InstanceConfig =
            toml::from_str("name = \"A\"\nminecraft_version = \"1.20.1\"\n").unwrap();
        assert_eq!(cfg.java.max_memory_mb, 4096);
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: InstanceConfig = toml::from_str(&text).unwrap();
        assert_eq!(back.minecraft_version, "1.20.1");
    }
}
