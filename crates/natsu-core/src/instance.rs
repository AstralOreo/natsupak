//! Instances: `instances/<id>/instance.toml` plus the game directory.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, config::GameDefaults, error::IoContext, paths::DataDir};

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
    /// Which setting groups this instance sets itself instead of following
    /// the global defaults. Missing in files from before global defaults
    /// existed; see [`InstanceConfig::overrides`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrides: Option<Overrides>,
    /// The modpack this instance was imported from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PackSource>,
}

/// Where an imported modpack came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSource {
    /// The pack's own name and version string.
    pub name: String,
    pub version: String,
    /// Project and version ids (Modrinth, or `curseforge:` ones), when it
    /// was installed from a project page rather than from a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

/// Setting groups an instance can take over from the global defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    /// Java executable and extra JVM arguments.
    #[serde(default)]
    pub java: bool,
    /// Minimum and maximum memory.
    #[serde(default)]
    pub memory: bool,
    /// Wrapper command, GPU and environment variables.
    #[serde(default)]
    pub launch: bool,
    /// Window size.
    #[serde(default)]
    pub window: bool,
}

impl InstanceConfig {
    /// The groups this instance overrides. Older files have no flags: a group
    /// counts as overridden when it differs from the old built-in defaults,
    /// so customized instances keep their settings and the rest follow the
    /// global ones.
    pub fn overrides(&self) -> Overrides {
        self.overrides.unwrap_or_else(|| {
            let j = &self.java;
            Overrides {
                java: j.path.is_some() || !j.extra_args.is_empty(),
                memory: j.min_memory_mb.is_some() || j.max_memory_mb != default_max_memory(),
                launch: self.wrapper.is_some() || self.gpu.is_some() || !self.env.is_empty(),
                window: self.resolution.is_some(),
            }
        })
    }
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
                overrides: Some(Overrides::default()),
                source: None,
            },
        };
        // Claim the folder atomically (two creations of one name cannot
        // both succeed); a half-made instance is removed again.
        if let Some(parent) = instance.dir.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        match fs::create_dir(&instance.dir) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Error::InstanceExists(instance.id)),
            r => r.at(&instance.dir)?,
        }
        let made = fs::create_dir_all(instance.game_dir())
            .at(&instance.game_dir())
            .and_then(|_| crate::options::apply_template(data, &instance.game_dir()))
            .and_then(|_| instance.save());
        if let Err(e) = made {
            let _ = fs::remove_dir_all(&instance.dir);
            return Err(e);
        }
        Ok(instance)
    }

    pub fn load(data: &DataDir, id: &str) -> Result<Self> {
        if !valid_id(id) {
            return Err(Error::InstanceNotFound(id.to_owned()));
        }
        let dir = data.instance(id);
        let path = dir.join(INSTANCE_FILE);
        if !path.is_file() {
            return Err(Error::InstanceNotFound(id.to_owned()));
        }
        Self::load_from(id.to_owned(), dir, &path)
    }

    fn load_from(id: String, dir: PathBuf, path: &Path) -> Result<Self> {
        migrate_legacy_game_dir(&dir);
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

    /// A copy with the global defaults filled into every group this instance
    /// does not override: what a launch actually uses. Not meant to be saved.
    pub fn resolved(&self, defaults: &GameDefaults) -> Instance {
        let o = self.config.overrides();
        let mut c = self.config.clone();
        if !o.java {
            c.java.path = defaults.java.path.clone();
            c.java.extra_args = defaults.java.extra_args.clone();
        }
        if !o.memory {
            c.java.min_memory_mb = defaults.java.min_memory_mb;
            c.java.max_memory_mb = defaults.java.max_memory_mb;
        }
        if !o.launch {
            c.wrapper = defaults.wrapper.clone();
            c.gpu = defaults.gpu.clone();
            c.env = defaults.env.clone();
        }
        if !o.window {
            c.resolution = defaults.resolution;
        }
        c.overrides = Some(o);
        Instance {
            id: self.id.clone(),
            dir: self.dir.clone(),
            config: c,
        }
    }

    /// The `.minecraft` equivalent: saves, mods, options, logs. Like
    /// CurseForge, the game folder is the instance folder itself, so `mods/`,
    /// `saves/` and the rest sit next to `instance.toml`.
    pub fn game_dir(&self) -> PathBuf {
        self.dir.clone()
    }

    /// The instance's own copy of its icon (`config.icon` only remembers which
    /// library icon it came from).
    pub fn icon_file(&self) -> PathBuf {
        self.dir.join(ICON_FILE)
    }

    /// `<data>/Install/natives/<id>`; the instance folder is `<data>/Instances/<id>`.
    pub fn natives_dir(&self) -> PathBuf {
        let root = self.dir.parent().and_then(Path::parent).unwrap_or(&self.dir);
        root.join("Install").join("natives").join(&self.id)
    }

    /// Adds a finished session to the playtime counters and saves.
    pub fn record_session(&mut self, ended_at_unix: u64, duration_secs: u64) -> Result<()> {
        self.config.playtime_secs += duration_secs;
        self.config.last_played = Some(ended_at_unix);
        self.save()
    }
}

/// Launcher-owned entries in an instance folder; they are not game files.
pub const LAUNCHER_ENTRIES: &[&str] = &[INSTANCE_FILE, ICON_FILE];

/// The instance's icon, stored inside its folder.
pub const ICON_FILE: &str = "profileImage";

/// Older instances kept the game in `<instance>/minecraft/`. Moves its
/// contents up into the instance folder (existing names are never overwritten).
fn migrate_legacy_game_dir(dir: &Path) {
    let old = dir.join("minecraft");
    let Ok(rd) = fs::read_dir(&old) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let dest = dir.join(e.file_name());
        if !dest.exists() {
            let _ = fs::rename(e.path(), dest);
        }
    }
    let _ = fs::remove_dir(&old);
}

/// An instance id is one plain folder name inside the instances folder: not
/// empty, no separators, not `.`/`..`, not absolute or a drive. The id is
/// joined onto paths that get written and deleted, so anything else could
/// reach outside the data folder.
pub fn valid_id(id: &str) -> bool {
    use std::path::Component;
    let mut parts = Path::new(id).components();
    matches!(parts.next(), Some(Component::Normal(p)) if p == id) && parts.next().is_none() && !id.contains(['/', '\\', ':'])
}

/// Files at the top of an instance folder that belong to the launcher, not
/// the game (the instance folder is also the game folder). Modpacks must
/// never write these: `instance.toml` holds the Java path, JVM arguments and
/// wrapper command the launcher runs.
const LAUNCHER_FILES: &[&str] = &[INSTANCE_FILE, "content.json", ICON_FILE];

/// `rel` (relative to the instance folder) is one of the launcher's own
/// files or their temporary copies. Compared without case, for Windows.
pub fn is_launcher_file(rel: &Path) -> bool {
    let mut parts = rel.components();
    let (Some(std::path::Component::Normal(name)), None) = (parts.next(), parts.next()) else {
        return false;
    };
    let name = name.to_string_lossy().to_ascii_lowercase();
    LAUNCHER_FILES.iter().any(|f| {
        let f = f.to_ascii_lowercase();
        name == f || name.starts_with(&format!("{f}."))
    })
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

    fn legacy(extra: &str) -> InstanceConfig {
        toml::from_str(&format!("name = \"A\"\nminecraft_version = \"1.21.1\"\n{extra}")).unwrap()
    }

    #[test]
    fn infers_overrides_for_old_files() {
        assert_eq!(legacy("[java]\nmax_memory_mb = 4096\nextra_args = []\n").overrides(), Overrides::default());
        let o = legacy("wrapper = \"gamemoderun\"\n[java]\nmax_memory_mb = 8192\n").overrides();
        assert!(o.memory && o.launch && !o.java && !o.window);
    }

    #[test]
    fn resolves_against_global_defaults() {
        let d = GameDefaults {
            java: JavaSettings {
                path: None,
                min_memory_mb: Some(1024),
                max_memory_mb: 6144,
                extra_args: vec!["-XX:+UseZGC".into()],
            },
            wrapper: Some("mangohud".into()),
            gpu: None,
            env: BTreeMap::from([("A".into(), "1".into())]),
            resolution: Some(Resolution { width: 1600, height: 900 }),
        };
        let mut cfg = legacy("[java]\nmax_memory_mb = 8192\n");
        cfg.env.insert("B".into(), "2".into());
        cfg.overrides = Some(Overrides { memory: true, ..Default::default() });
        let inst = Instance { id: "a".into(), dir: "/i".into(), config: cfg };
        let r = inst.resolved(&d).config;
        assert_eq!(r.java.max_memory_mb, 8192, "memory is overridden");
        assert_eq!(r.java.min_memory_mb, None);
        assert_eq!(r.java.extra_args, ["-XX:+UseZGC"], "JVM args follow the global ones");
        assert_eq!(r.wrapper.as_deref(), Some("mangohud"));
        assert_eq!(r.env, d.env, "launch group is replaced as a whole");
        assert_eq!(r.resolution, d.resolution);
    }

    #[test]
    fn saves_and_reloads_new_fields() {
        let mut cfg = legacy("");
        cfg.gpu = Some("0000:01:00.0".into());
        cfg.env.insert("A".into(), "1".into());
        cfg.resolution = Some(Resolution { width: 800, height: 600 });
        cfg.overrides = Some(Overrides { launch: true, window: true, ..Default::default() });
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: InstanceConfig = toml::from_str(&text).unwrap();
        assert_eq!(back.gpu, cfg.gpu);
        assert_eq!(back.overrides, cfg.overrides);
        assert_eq!(back.env, cfg.env);
    }

    #[test]
    fn ids_stay_inside_the_instances_folder() {
        assert!(valid_id("my-pack"));
        assert!(valid_id("All The Mods 9 (2)"));
        for bad in ["", ".", "..", "../x", "a/b", "a\\b", "/home/u/.local/share/x", "C:x", "C:\\x"] {
            assert!(!valid_id(bad), "{bad:?} should be refused");
        }
        let tmp = std::env::temp_dir().join(format!("natsu-id-test-{}", std::process::id()));
        let data = DataDir::new(tmp.clone());
        assert!(matches!(Instance::load(&data, "../escape"), Err(Error::InstanceNotFound(_))));
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn launcher_files_are_recognised() {
        for own in ["instance.toml", "Instance.TOML", "instance.toml.tmp", "content.json", "profileImage"] {
            assert!(is_launcher_file(Path::new(own)), "{own}");
        }
        for other in ["options.txt", "mods/content.json", "config/instance.toml", "instance.tomlx"] {
            assert!(!is_launcher_file(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("My Cool Pack!! 1.20"), "my-cool-pack-1-20");
        assert_eq!(slugify("  --  "), "");
    }

    #[test]
    fn legacy_minecraft_folder_moves_up() {
        let dir = std::env::temp_dir().join(format!("natsu-legacy-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("minecraft/mods")).unwrap();
        std::fs::write(dir.join("minecraft/mods/a.jar"), b"x").unwrap();
        std::fs::write(dir.join("minecraft/options.txt"), b"y").unwrap();
        migrate_legacy_game_dir(&dir);
        assert!(dir.join("mods/a.jar").is_file() && dir.join("options.txt").is_file());
        assert!(!dir.join("minecraft").exists());
        std::fs::remove_dir_all(dir).ok();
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
