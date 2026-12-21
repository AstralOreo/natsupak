//! Installed content of one instance: mods, resource packs and shader packs.
//!
//! `<instance>/content.json` remembers, per file, its SHA-1 (re-hashed only
//! when size or mtime change), the Modrinth project/version it belongs to
//! (from installs or a hash lookup), whether updates are pinned and whether
//! the file is locked (no updates, no enabling/disabling, no removal). Files are
//! stored once in `<data>/cache/content/<sha1>` and hard-linked into
//! instances.
//!
//! What a file *is* depends only on its bytes, so the lookups are also kept
//! launcher-wide by SHA-1 in `<data>/Downloads/content-ids.json`: a file
//! already known from another instance (or from a lost `content.json`) is
//! not asked about online again.

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use natsu_core::{
    Error, Result,
    instance::{Instance, LoaderKind},
    paths::DataDir,
};
use natsu_download::{DownloadItem, ProgressFn, sha1_file};
use serde::{Deserialize, Serialize};

use crate::{
    catalog::Catalog,
    cfbrowse::{self, is_curseforge_id},
    gitea::is_gitea_id,
    modrinth::{DependencyType, ProjectType, Version},
};

const LOCK_FILE: &str = "content.json";
/// The launcher-wide identity cache, in `<data>/Downloads` (`DataDir::cache`).
const SHARED_FILE: &str = "content-ids.json";
pub const DISABLED: &str = ".disabled";
/// Extension of half-placed files; never listed as content.
const TMP_EXT: &str = "natsu-tmp";

/// The content folders and the project type each holds.
pub const FOLDERS: [(&str, ProjectType); 3] = [
    ("mods", ProjectType::Mod),
    ("resourcepacks", ProjectType::ResourcePack),
    ("shaderpacks", ProjectType::Shader),
];

/// What a piece of content must be compatible with.
#[derive(Debug, Clone)]
pub struct Target {
    pub instance_dir: PathBuf,
    pub game_dir: PathBuf,
    pub minecraft: String,
    pub loader: Option<LoaderKind>,
    /// The launcher-wide identity cache file; `None` keeps lookups per instance.
    pub shared: Option<PathBuf>,
}

impl Target {
    pub fn of(instance: &Instance) -> Self {
        // Instances live in `<data>/Instances/<id>`; the cache in `<data>/Downloads`.
        let shared = instance
            .dir
            .parent()
            .filter(|p| p.ends_with("Instances"))
            .and_then(Path::parent)
            .map(|root| root.join("Downloads").join(SHARED_FILE));
        Self {
            instance_dir: instance.dir.clone(),
            game_dir: instance.game_dir(),
            minecraft: instance.config.minecraft_version.clone(),
            loader: instance.config.loader.as_ref().map(|l| l.kind),
            shared,
        }
    }

    /// Modrinth loader names whose mods run here, best match first.
    /// Quilt runs Fabric mods; NeoForge for 1.20.1 runs Forge mods.
    pub fn mod_loaders(&self) -> Vec<String> {
        let v: &[&str] = match self.loader {
            None => &[],
            Some(LoaderKind::Fabric) => &["fabric"],
            Some(LoaderKind::Quilt) => &["quilt", "fabric"],
            Some(LoaderKind::Forge) => &["forge"],
            Some(LoaderKind::NeoForge) if self.minecraft == "1.20.1" => &["neoforge", "forge"],
            Some(LoaderKind::NeoForge) => &["neoforge"],
        };
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Loader filter for a project type (only mods are loader-specific).
    fn loaders_for(&self, kind: ProjectType) -> Vec<String> {
        if kind == ProjectType::Mod { self.mod_loaders() } else { Vec::new() }
    }
}

// ---------------------------------------------------------------------------
// Lock file

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LockEntry {
    pub sha1: String,
    pub size: u64,
    pub mtime: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_number: Option<String>,
    /// Asked Modrinth about this hash already (avoids repeat lookups).
    #[serde(default)]
    pub identified: bool,
    #[serde(default)]
    pub pinned: bool,
    /// Frozen: never updated, enabled/disabled or removed until unlocked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Where the project runs: "client", "server" or "both" (from Modrinth/Gitea).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    /// The project's icon, for jars that carry none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    /// Asked CurseForge (by fingerprint) for an icon already.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cf_checked: bool,
    /// The CurseForge project of a file Modrinth doesn't know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curseforge_id: Option<u64>,
    /// Asked the catalog for the project's sides already.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub env_checked: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Lock {
    /// Key: `<folder>/<file name without .disabled>`.
    #[serde(default)]
    files: BTreeMap<String, LockEntry>,
}

fn io(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

impl Lock {
    fn load(dir: &Path) -> Lock {
        std::fs::read(dir.join(LOCK_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self, dir: &Path) -> Result<()> {
        let path = dir.join(LOCK_FILE);
        let tmp = dir.join(format!("{LOCK_FILE}.{}.tmp", unique()));
        let text = serde_json::to_vec_pretty(self).expect("lock serializes");
        std::fs::write(&tmp, text).map_err(|e| io(&tmp, e)).and_then(|_| {
            std::fs::rename(&tmp, &path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                io(&path, e)
            })
        })
    }
}

/// What the catalogs said about one file (by SHA-1), shared by all instances.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Identity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version_number: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    identified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    env_checked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cf_checked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    curseforge_id: Option<u64>,
}

impl Identity {
    fn of(l: &LockEntry) -> Self {
        Self {
            project_id: l.project_id.clone(),
            version_id: l.version_id.clone(),
            version_number: l.version_number.clone(),
            identified: l.identified,
            env: l.env.clone(),
            icon_url: l.icon_url.clone(),
            env_checked: l.env_checked,
            cf_checked: l.cf_checked,
            curseforge_id: l.curseforge_id,
        }
    }

    /// Worth keeping: some lookup has answered for this file.
    fn known(&self) -> bool {
        self.identified || self.env_checked || self.cf_checked || self.project_id.is_some()
    }

    /// Fills in what the instance has not looked up yet; never overrides
    /// what the instance itself recorded (installs, its own lookups).
    /// Returns whether anything changed.
    fn adopt_into(&self, l: &mut LockEntry) -> bool {
        // A file on both sites is recorded under the one it came from in
        // that instance. Another instance's CurseForge record says nothing
        // about where this copy came from, so files without a record of
        // their own are identified the same way as everywhere else
        // (Modrinth by hash first, then CurseForge by fingerprint).
        if self.project_id.as_deref().is_some_and(is_curseforge_id) && l.project_id != self.project_id {
            return false;
        }
        let mut changed = false;
        if l.project_id.is_none() && !l.identified && (self.identified || self.project_id.is_some()) {
            l.identified = self.identified;
            l.project_id = self.project_id.clone();
            l.version_id = self.version_id.clone();
            l.version_number = self.version_number.clone();
            changed = true;
        }
        // Sides and icon belong to a project: only take them for the same one.
        if !l.env_checked && self.env_checked && l.project_id == self.project_id {
            l.env = self.env.clone();
            l.icon_url = self.icon_url.clone().or(l.icon_url.take());
            l.env_checked = true;
            changed = true;
        }
        if !l.cf_checked && self.cf_checked {
            l.cf_checked = true;
            l.curseforge_id = self.curseforge_id;
            if l.project_id.is_none() || l.project_id == self.project_id {
                l.project_id = self.project_id.clone();
                l.version_id = l.version_id.take().or(self.version_id.clone());
                l.version_number = l.version_number.take().or(self.version_number.clone());
                l.icon_url = l.icon_url.take().or(self.icon_url.clone());
            }
            changed = true;
        }
        changed
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Shared {
    /// Key: SHA-1 of the file.
    #[serde(default)]
    files: BTreeMap<String, Identity>,
}

impl Shared {
    fn load(path: Option<&Path>) -> Shared {
        path.and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Fills each lock entry from the cache; returns whether any changed.
    fn adopt(path: Option<&Path>, lock: &mut Lock) -> bool {
        if path.is_none() {
            return false;
        }
        let shared = Shared::load(path);
        let mut changed = false;
        for l in lock.files.values_mut() {
            if let Some(id) = shared.files.get(&l.sha1) {
                changed |= id.adopt_into(l);
            }
        }
        changed
    }

    /// Records what the lock knows. Best effort: it is only a cache, and a
    /// write lost to another instance saving at the same time is asked again.
    fn remember(path: Option<&Path>, lock: &Lock) {
        let Some(path) = path else { return };
        let mut shared = Shared::load(Some(path));
        let mut changed = false;
        for l in lock.files.values() {
            let id = Identity::of(l);
            if id.known() && shared.files.get(&l.sha1) != Some(&id) {
                shared.files.insert(l.sha1.clone(), id);
                changed = true;
            }
        }
        if changed {
            shared.save(path);
        }
    }

    /// Best effort, like the rest of the cache.
    fn save(&self, path: &Path) {
        let Some(dir) = path.parent() else { return };
        let tmp = path.with_extension(format!("json.{}.tmp", unique()));
        let text = serde_json::to_vec(self).expect("cache serializes");
        let ok = std::fs::create_dir_all(dir)
            .and_then(|_| std::fs::write(&tmp, text))
            .and_then(|_| std::fs::rename(&tmp, path));
        if ok.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// A temp-file suffix no other writer (thread or process) uses at once.
fn unique() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    format!("{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

fn base_name(file: &str) -> &str {
    file.strip_suffix(DISABLED).unwrap_or(file)
}

fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// One installed file as the UI sees it.
#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    /// Actual file name (with `.disabled` when disabled).
    pub file: String,
    pub folder: &'static str,
    pub kind: ProjectType,
    pub enabled: bool,
    pub sha1: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub version_number: Option<String>,
    pub pinned: bool,
    pub locked: bool,
    pub env: Option<String>,
    pub icon_url: Option<String>,
    /// Set when only CurseForge knows the file.
    pub curseforge_id: Option<u64>,
}

/// Hashes what changed on disk and refreshes the lock (no network).
fn scan_local(target: &Target, lock: &mut Lock) -> Vec<Installed> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (folder, kind) in FOLDERS {
        let Ok(rd) = std::fs::read_dir(target.game_dir.join(folder)) else { continue };
        let entries: Vec<std::fs::DirEntry> = rd.filter_map(|e| e.ok()).collect();
        let names: HashSet<String> = entries.iter().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        for e in entries {
            let file = e.file_name().to_string_lossy().into_owned();
            // `foo.jar` and `foo.jar.disabled` side by side share one entry:
            // the enabled one counts (else they would overwrite each other's
            // record and be hashed again on every scan).
            if file.ends_with(DISABLED) && names.contains(base_name(&file)) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file()
                || file.starts_with('.')
                || [".tmp", ".part", ".natsu-tmp"].iter().any(|x| file.ends_with(x))
            {
                continue;
            }
            let key = format!("{folder}/{}", base_name(&file));
            let (size, mtime) = (meta.len(), mtime_ms(&meta));
            let stale = lock.files.get(&key).is_none_or(|l| l.size != size || l.mtime != mtime);
            if stale {
                let Ok(sha1) = sha1_file(&e.path()) else { continue };
                let entry = lock.files.entry(key.clone()).or_default();
                if entry.sha1 != sha1 {
                    let (pinned, locked) = (entry.pinned, entry.locked);
                    *entry = LockEntry {
                        sha1,
                        pinned,
                        locked,
                        ..Default::default()
                    };
                }
                entry.size = size;
                entry.mtime = mtime;
            }
            let l = &lock.files[&key];
            seen.insert(key);
            out.push(Installed {
                enabled: !file.ends_with(DISABLED),
                folder,
                kind,
                sha1: l.sha1.clone(),
                project_id: l.project_id.clone(),
                version_id: l.version_id.clone(),
                version_number: l.version_number.clone(),
                pinned: l.pinned,
                locked: l.locked,
                env: l.env.clone(),
                icon_url: l.icon_url.clone(),
                curseforge_id: l.curseforge_id,
                file,
            });
        }
    }
    lock.files.retain(|k, _| seen.contains(k));
    out
}

/// Where an imported file came from, as the import knew it.
#[derive(Debug, Clone)]
pub struct Origin {
    /// Relative to the game folder, e.g. `mods/sodium.jar`.
    pub path: String,
    pub project_id: String,
    pub version_id: String,
    pub version_number: Option<String>,
}

/// Records the project of files a modpack import placed, before any lookup
/// by hash could name a different site for the same file. Files outside
/// the content folders are ignored.
pub async fn record_origins(target: &Target, origins: Vec<Origin>) -> Result<()> {
    if origins.is_empty() {
        return Ok(());
    }
    let t = target.clone();
    tokio::task::spawn_blocking(move || {
        let mut lock = Lock::load(&t.instance_dir);
        scan_local(&t, &mut lock);
        for o in origins {
            let Some((folder, file)) = o.path.split_once('/') else { continue };
            let Some(l) = lock.files.get_mut(&format!("{folder}/{}", base_name(file))) else { continue };
            let cf = is_curseforge_id(&o.project_id);
            if l.project_id.as_deref() != Some(o.project_id.as_str()) {
                // Sides and icon belong to the old project.
                l.env = None;
                l.env_checked = false;
                l.icon_url = None;
            }
            l.identified = true;
            l.cf_checked |= cf;
            if cf {
                l.curseforge_id = cfbrowse::mod_of(&o.project_id).ok();
            }
            l.project_id = Some(o.project_id);
            l.version_id = Some(o.version_id);
            l.version_number = o.version_number;
        }
        lock.save(&t.instance_dir)
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))?
}

/// Forgets what was looked up about the instance's files (icons, sides,
/// and which files no site knew), here and in the shared cache, so the next
/// [`scan`] and CurseForge pass ask again. Where each file came from is kept.
pub async fn refresh(target: &Target) -> Result<()> {
    let t = target.clone();
    tokio::task::spawn_blocking(move || {
        let mut lock = Lock::load(&t.instance_dir);
        scan_local(&t, &mut lock);
        let mut shared = t.shared.as_deref().map(|p| Shared::load(Some(p)));
        for l in lock.files.values_mut() {
            l.icon_url = None;
            l.env = None;
            l.env_checked = false;
            if l.project_id.is_none() {
                // Nothing knew it: ask Modrinth and CurseForge again.
                l.identified = false;
                l.cf_checked = false;
                l.curseforge_id = None;
            }
            if let Some(id) = shared.as_mut().and_then(|s| s.files.get_mut(&l.sha1)) {
                id.icon_url = None;
                id.env = None;
                id.env_checked = false;
                if id.project_id.is_none() {
                    id.identified = false;
                    id.cf_checked = false;
                    id.curseforge_id = None;
                }
            }
        }
        if let (Some(path), Some(shared)) = (t.shared.as_deref(), shared) {
            shared.save(path);
        }
        lock.save(&t.instance_dir)
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))?
}

/// Lists installed content, identifying unknown files on Modrinth by hash
/// (offline, unknown files simply stay unidentified).
pub async fn scan(mr: &Catalog, target: &Target) -> Result<Vec<Installed>> {
    let t = target.clone();
    let (mut items, mut lock) = tokio::task::spawn_blocking(move || {
        let mut lock = Lock::load(&t.instance_dir);
        let mut items = scan_local(&t, &mut lock);
        // Files another instance already identified need no lookup.
        if Shared::adopt(t.shared.as_deref(), &mut lock) {
            items = scan_local(&t, &mut lock);
        }
        (items, lock)
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))?;

    let unknown: Vec<String> = lock
        .files
        .values()
        .filter(|l| !l.identified && l.project_id.is_none())
        .map(|l| l.sha1.clone())
        .collect();
    if !unknown.is_empty()
        && let Ok(found) = mr.versions_by_hash(&unknown).await
    {
        for l in lock.files.values_mut().filter(|l| unknown.contains(&l.sha1)) {
            l.identified = true;
            if let Some(v) = found.get(&l.sha1) {
                l.project_id = Some(v.project_id.clone());
                l.version_id = Some(v.id.clone());
                l.version_number = Some(v.version_number.clone());
            }
        }
        for i in &mut items {
            if let Some(v) = found.get(&i.sha1) {
                i.project_id = Some(v.project_id.clone());
                i.version_id = Some(v.id.clone());
                i.version_number = Some(v.version_number.clone());
            }
        }
    }
    fill_env(mr, &mut lock, &mut items).await;
    lock.save(&target.instance_dir)?;
    Shared::remember(target.shared.as_deref(), &lock);
    Ok(items)
}

/// Every file is looked up on CurseForge by fingerprint once, so the browser
/// can tell a CurseForge project is installed even when the file is linked
/// to Modrinth or Gitea. Files nothing else knows also get a `curseforge:`
/// project and version (so updates and the project page work) and the
/// project's logo. Offline nothing is recorded.
pub async fn fill_curseforge_icons(cf: &crate::CurseForge, target: &Target, items: &mut [Installed]) -> Result<()> {
    let lock = Lock::load(&target.instance_dir);
    let todo: Vec<(String, PathBuf)> = items
        .iter()
        .map(|i| (format!("{}/{}", i.folder, base_name(&i.file)), target.game_dir.join(i.folder).join(&i.file)))
        .filter(|(k, _)| {
            lock.files.get(k).is_some_and(|l| {
                // Before every file was asked, only unknown files were, and
                // older matches have a CurseForge id or icon but no project.
                let legacy = l.project_id.is_none() && (l.icon_url.is_some() || l.curseforge_id.is_some());
                !l.cf_checked || legacy
            })
        })
        .collect();
    if todo.is_empty() {
        return Ok(());
    }
    let prints: Vec<(String, u32)> = tokio::task::spawn_blocking(move || {
        todo.into_iter()
            .filter_map(|(k, p)| Some((k, crate::curseforge::fingerprint(&std::fs::read(p).ok()?))))
            .collect()
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))?;
    let found = cf.match_fingerprints(&prints.iter().map(|(_, f)| *f).collect::<Vec<_>>()).await?;
    let mut ids: Vec<u64> = found.values().map(|(m, _)| *m).collect();
    ids.sort_unstable();
    ids.dedup();
    let logos: HashMap<u64, String> = if ids.is_empty() {
        HashMap::new()
    } else {
        cf.mods(&ids)
            .await?
            .into_iter()
            .filter_map(|m| {
                let l = m.logo?;
                Some((m.id, l.thumbnail_url.or(l.url).filter(|u| u.starts_with("https://"))?))
            })
            .collect()
    };
    let file_ids: Vec<u64> = found.values().map(|(_, f)| *f).collect();
    let names: HashMap<u64, String> = if file_ids.is_empty() {
        HashMap::new()
    } else {
        cf.files(&file_ids)
            .await
            .map(|fs| fs.into_iter().map(|f| (f.id, f.file_name)).collect())
            .unwrap_or_default()
    };
    // Read again: an install or removal may have saved while CurseForge answered.
    let mut lock = Lock::load(&target.instance_dir);
    for (key, print) in prints {
        let Some(l) = lock.files.get_mut(&key) else { continue };
        l.cf_checked = true;
        let hit = found.get(&print).copied();
        l.curseforge_id = hit.map(|(m, _)| m);
        // Files Modrinth or Gitea know keep their project, icon and version.
        if l.project_id.as_deref().is_none_or(is_curseforge_id) {
            let logo = l.curseforge_id.and_then(|m| logos.get(&m)).cloned();
            // An unknown file loses any old icon, so it is not asked again.
            l.icon_url = if l.project_id.is_some() { logo.or(l.icon_url.take()) } else { logo };
            if let Some((m, f)) = hit {
                l.project_id = Some(cfbrowse::project_id(m));
                l.version_id = Some(cfbrowse::version_id(m, f));
                l.version_number =
                    names.get(&f).map(|n| n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_owned());
            }
        }
        if let Some(i) = items.iter_mut().find(|i| format!("{}/{}", i.folder, base_name(&i.file)) == key) {
            i.icon_url = l.icon_url.clone();
            i.curseforge_id = l.curseforge_id;
            i.project_id = l.project_id.clone();
            i.version_id = l.version_id.clone();
            i.version_number = l.version_number.clone();
        }
    }
    lock.save(&target.instance_dir)?;
    Shared::remember(target.shared.as_deref(), &lock);
    Ok(())
}

/// "client", "server" or "both" from Modrinth's side fields.
pub fn env_of(client: Option<&str>, server: Option<&str>) -> Option<String> {
    let runs = |s: Option<&str>| s.map(|s| s != "unsupported");
    Some(
        match (runs(client)?, runs(server)?) {
            (true, false) => "client",
            (false, true) => "server",
            _ => "both",
        }
        .to_owned(),
    )
}

/// Looks up the client/server sides of identified projects once per file.
async fn fill_env(cat: &Catalog, lock: &mut Lock, items: &mut [Installed]) {
    let mut ids: Vec<String> = lock
        .files
        .values()
        .filter(|l| !l.env_checked)
        .filter_map(|l| l.project_id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return;
    }
    let Ok(projects) = cat.projects(&ids).await else { return };
    let info: HashMap<String, (Option<String>, Option<String>)> = projects
        .into_iter()
        .map(|p| (p.id, (env_of(p.client_side.as_deref(), p.server_side.as_deref()), p.icon_url)))
        .collect();
    for l in lock.files.values_mut().filter(|l| !l.env_checked) {
        if let Some((env, icon)) = l.project_id.as_ref().and_then(|id| info.get(id)) {
            l.env = env.clone();
            l.icon_url = icon.clone();
            l.env_checked = true;
        }
    }
    for i in items {
        if let Some((env, icon)) = i.project_id.as_ref().and_then(|id| info.get(id)) {
            i.env = env.clone();
            i.icon_url = icon.clone();
        }
    }
}

// ---------------------------------------------------------------------------
// Choosing versions

fn type_rank(v: &Version) -> u8 {
    match v.version_type.as_str() {
        "release" => 0,
        "beta" => 1,
        _ => 2,
    }
}

/// The best version of a project for `target`: compatible game version and
/// loader, most stable channel, newest (the API lists newest first), and
/// among equals the one for the preferred loader.
pub fn pick_version<'a>(versions: &'a [Version], target: &Target, kind: ProjectType) -> Option<&'a Version> {
    let loaders = target.loaders_for(kind);
    let loader_rank = |v: &Version| {
        loaders
            .iter()
            .position(|l| v.loaders.iter().any(|x| x == l))
            .unwrap_or(usize::MAX)
    };
    versions
        .iter()
        .enumerate()
        // Gitea releases may not state versions or loaders: accept those.
        .filter(|(_, v)| v.game_versions.is_empty() || v.game_versions.contains(&target.minecraft))
        .filter(|(_, v)| loaders.is_empty() || v.loaders.is_empty() || loader_rank(v) != usize::MAX)
        .filter(|(_, v)| v.primary_file().is_some())
        .min_by_key(|(i, v)| (type_rank(v), *i, loader_rank(v)))
        .map(|(_, v)| v)
}

// ---------------------------------------------------------------------------
// Installing

#[derive(Debug, Clone, Serialize)]
pub struct InstalledItem {
    pub project_id: String,
    pub title: String,
    pub version_number: String,
    pub file: String,
    /// Pulled in as a dependency of the requested project.
    pub dependency: bool,
    /// Replaced an older version.
    pub updated: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InstallReport {
    pub installed: Vec<InstalledItem>,
    /// Things the user should know (missing optional matches etc.).
    pub notes: Vec<String>,
}

/// A request: a project, optionally pinned to a version.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub project_id: String,
    pub version_id: Option<String>,
}

pub fn cache_path(data: &DataDir, sha1: &str) -> PathBuf {
    // Hashes come from packs and servers: anything that is not a SHA-1 is
    // turned into hex first, so it can never hold `/`, `..` or a drive.
    let name = if is_sha1(sha1) {
        sha1.to_owned()
    } else {
        let hex: String = sha1.bytes().map(|b| format!("{b:02x}")).collect();
        format!("x{hex}")
    };
    // ASCII only, so the slice is on a character boundary.
    let dir = name.get(..2).unwrap_or("x0");
    data.cache().join("content").join(dir).join(&name)
}

/// 40 hex digits.
pub fn is_sha1(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Hard-links (or copies) a cached file to `dest`, replacing what's there.
#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.ino() == b.ino() && a.dev() == b.dev(),
        _ => false,
    }
}

/// Windows renames onto a hard link of the same file without trouble, so
/// there is nothing to detect.
#[cfg(not(unix))]
fn same_file(_: &Path, _: &Path) -> bool {
    false
}

pub(crate) fn place(src: &Path, dest: &Path) -> Result<()> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    // Already a link to the cached file. (Renaming a link onto another link
    // of the same file is a no-op, so this must be checked up front.)
    if same_file(src, dest) {
        return Ok(());
    }
    let tmp = dest.with_extension(TMP_EXT);
    let _ = std::fs::remove_file(&tmp);
    if std::fs::hard_link(src, &tmp).is_err() {
        std::fs::copy(src, &tmp).map_err(|e| io(&tmp, e))?;
    }
    let res = std::fs::rename(&tmp, dest).map_err(|e| io(dest, e));
    let _ = std::fs::remove_file(&tmp);
    res
}

/// Installs projects (and their required dependencies) into `target`.
/// Already-installed dependencies are kept; a requested project that is
/// installed in another version is replaced, keeping its enabled state.
pub async fn install(
    mr: &Catalog,
    data: &DataDir,
    target: &Target,
    requests: &[Request],
    progress: Option<ProgressFn>,
) -> Result<InstallReport> {
    let mut installed = scan(mr, target).await?;
    // CurseForge ids too, so a CurseForge project (or dependency) whose file
    // is linked to Modrinth counts as installed. Best effort offline.
    if let Some(cf) = &mr.curseforge {
        let _ = fill_curseforge_icons(cf, target, &mut installed).await;
    }
    let cf_keys: Vec<(String, usize)> = installed
        .iter()
        .enumerate()
        .filter_map(|(n, i)| Some((cfbrowse::project_id(i.curseforge_id?), n)))
        .collect();
    let mut by_project: HashMap<&str, &Installed> = installed
        .iter()
        .filter_map(|i| Some((i.project_id.as_deref()?, i)))
        .collect();
    for (key, n) in &cf_keys {
        by_project.entry(key.as_str()).or_insert(&installed[*n]);
    }

    // Resolve the full set of versions to install.
    let mut report = InstallReport::default();
    let mut plan: Vec<(Version, ProjectType, bool)> = Vec::new();
    let mut queue: VecDeque<(String, Option<String>, bool)> = requests
        .iter()
        .map(|r| (r.project_id.clone(), r.version_id.clone(), false))
        .collect();
    let mut seen = HashSet::new();
    let mut types: HashMap<String, ProjectType> = HashMap::new();
    while let Some((project, version_id, dependency)) = queue.pop_front() {
        // Dependencies (always ids) that are already present stay as they
        // are; a disabled one is pointed out, since the mod needs it.
        if dependency && let Some(i) = by_project.get(project.as_str()) {
            if !i.enabled {
                report.notes.push(format!("{} is needed but disabled; enable it", base_name(&i.file)));
            }
            continue;
        }
        // Requests may use slugs; everything below works with ids.
        let (project, kind) = match types.get(&project) {
            Some(k) => (project, *k),
            None => {
                let p = mr.project(&project).await?;
                types.insert(p.id.clone(), p.project_type);
                (p.id, p.project_type)
            }
        };
        if !seen.insert(project.clone()) {
            continue;
        }
        if kind.folder().is_none() {
            return Err(Error::Invalid(format!(
                "This project is a {}. Only mods, resource packs and shaders can be installed into an instance.",
                kind.as_str()
            )));
        }
        if kind == ProjectType::Mod && target.loader.is_none() {
            return Err(Error::Invalid(
                "This instance is vanilla. Choose a mod loader in its settings to install mods.".into(),
            ));
        }
        let version = match version_id {
            Some(id) => {
                let v = mr.version(&id).await?;
                if v.primary_file().is_none() {
                    return Err(Error::Invalid(format!("Version {} of {project} has no file to install", v.version_number)));
                }
                v
            }
            None => {
                let all = mr
                    .versions(&project, &target.loaders_for(kind), std::slice::from_ref(&target.minecraft))
                    .await?;
                match pick_version(&all, target, kind) {
                    Some(v) => v.clone(),
                    None if dependency => {
                        report.notes.push(format!(
                            "A required dependency ({project}) has no version for Minecraft {}; install it yourself.",
                            target.minecraft
                        ));
                        continue;
                    }
                    None => {
                        return Err(Error::Invalid(format!(
                            "No version of this project supports Minecraft {}{}",
                            target.minecraft,
                            if kind == ProjectType::Mod {
                                format!(" with {}", target.mod_loaders().join("/"))
                            } else {
                                String::new()
                            }
                        )));
                    }
                }
            }
        };
        // Already installed with this exact file (or version): nothing to do.
        if let Some(i) = by_project.get(project.as_str())
            && i.locked
        {
            report.notes.push(format!("{} is locked; unlock it to change its version", i.file));
            continue;
        }
        if let Some(i) = by_project.get(project.as_str())
            && (i.version_id.as_deref() == Some(version.id.as_str())
                || version.primary_file().is_some_and(|f| f.hashes.sha1 == i.sha1))
        {
            report.notes.push(format!("{} is already installed", version.name));
            continue;
        }
        for d in &version.dependencies {
            match d.dependency_type {
                DependencyType::Required => {
                    if let Some(pid) = &d.project_id {
                        queue.push_back((pid.clone(), d.version_id.clone(), true));
                    } else if let Some(vid) = &d.version_id {
                        let v = mr.version(vid).await?;
                        queue.push_back((v.project_id, Some(v.id), true));
                    }
                }
                DependencyType::Incompatible => {
                    if let Some(pid) = &d.project_id
                        && let Some(i) = by_project.get(pid.as_str())
                    {
                        return Err(Error::Invalid(format!(
                            "{} is incompatible with {} which is installed. Remove it first.",
                            version.name, i.file
                        )));
                    }
                    // Also against what this install is about to add.
                    if let Some(pid) = &d.project_id
                        && let Some((other, _, _)) = plan.iter().find(|(v, _, _)| &v.project_id == pid)
                    {
                        return Err(Error::Invalid(format!(
                            "{} is incompatible with {}, which this install would also add.",
                            version.name, other.name
                        )));
                    }
                }
                _ => {}
            }
        }
        plan.push((version, kind, dependency));
    }

    // Download into the shared cache, then place into the instance. Files
    // without a known SHA-1 (Gitea releases made by hand) go to a temporary
    // name first and are moved into the cache once hashed.
    for (v, _, _) in &plan {
        if let Some(f) = v.primary_file() {
            check_file_name(&f.filename)?;
        }
    }
    let unhashed = |i: usize, f: &crate::modrinth::VersionFile| {
        data.cache().join("content").join("incoming").join(format!("{i}-{}", f.filename))
    };
    let items: Vec<DownloadItem> = plan
        .iter()
        .enumerate()
        .filter_map(|(i, (v, _, _))| Some((i, v.primary_file()?)))
        .map(|(i, f)| {
            let dest = if f.hashes.sha1.is_empty() { unhashed(i, f) } else { cache_path(data, &f.hashes.sha1) };
            DownloadItem::new(&f.url, dest)
                .sha1(Some(f.hashes.sha1.clone()).filter(|h| !h.is_empty()))
                .size((f.size > 0).then_some(f.size))
                .auth(mr.auth_for(&f.url))
        })
        .collect();
    mr.downloader().download_all(items, progress).await?;
    for (i, (v, _, _)) in plan.iter_mut().enumerate() {
        let idx = v.files.iter().position(|f| f.primary).unwrap_or(0);
        if let Some(f) = v.files.get_mut(idx)
            && f.hashes.sha1.is_empty()
        {
            f.hashes.sha1 = hash_into_cache(data, &unhashed(i, f))?;
        }
    }

    let titles: HashMap<String, String> = mr
        .projects(&plan.iter().map(|(v, _, _)| v.project_id.clone()).collect::<Vec<_>>())
        .await
        .map(|ps| ps.into_iter().map(|p| (p.id, p.title)).collect())
        .unwrap_or_default();

    let mut lock = Lock::load(&target.instance_dir);
    for (version, kind, dependency) in plan {
        let file = version.primary_file().expect("filtered above").clone();
        let folder = kind.folder().expect("checked above");
        let dir = target.game_dir.join(folder);
        let old = by_project.get(version.project_id.as_str());
        let enabled = old.is_none_or(|o| o.enabled);
        let name = if enabled { file.filename.clone() } else { format!("{}{DISABLED}", file.filename) };
        let dest = dir.join(&name);
        let src = cache_path(data, &file.hashes.sha1);
        tokio::task::spawn_blocking({
            let (src, dest) = (src.clone(), dest.clone());
            move || place(&src, &dest)
        })
        .await
        .map_err(|e| Error::Invalid(e.to_string()))??;
        if let Some(o) = old
            && o.file != name
        {
            let _ = std::fs::remove_file(target.game_dir.join(o.folder).join(&o.file));
            lock.files.remove(&format!("{}/{}", o.folder, base_name(&o.file)));
        }
        let meta = std::fs::metadata(&dest).map_err(|e| io(&dest, e))?;
        let pinned = old.is_some_and(|o| o.pinned);
        let env = old.and_then(|o| o.env.clone());
        let icon_url = old.and_then(|o| o.icon_url.clone());
        lock.files.insert(
            format!("{folder}/{}", file.filename),
            LockEntry {
                sha1: file.hashes.sha1.clone(),
                size: meta.len(),
                mtime: mtime_ms(&meta),
                project_id: Some(version.project_id.clone()),
                version_id: Some(version.id.clone()),
                version_number: Some(version.version_number.clone()),
                identified: true,
                pinned,
                env_checked: env.is_some(),
                env,
                icon_url,
                locked: false,
                // Installed from CurseForge: no fingerprint lookup needed.
                cf_checked: is_curseforge_id(&version.project_id),
                curseforge_id: cfbrowse::mod_of(&version.project_id).ok(),
            },
        );
        report.installed.push(InstalledItem {
            title: titles
                .get(&version.project_id)
                .cloned()
                .unwrap_or_else(|| version.name.clone()),
            project_id: version.project_id,
            version_number: version.version_number,
            file: name,
            dependency,
            updated: old.is_some(),
        });
    }
    lock.save(&target.instance_dir)?;
    Ok(report)
}

/// Hashes a downloaded file and moves it to its place in the cache.
fn hash_into_cache(data: &DataDir, tmp: &Path) -> Result<String> {
    let sha1 = sha1_file(tmp)?;
    let dest = cache_path(data, &sha1);
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    std::fs::rename(tmp, &dest).map_err(|e| io(&dest, e))?;
    Ok(sha1)
}

/// Records where an installed file comes from (after uploading it).
pub fn set_source(
    target: &Target,
    folder: &str,
    file: &str,
    project_id: &str,
    version_id: &str,
    version_number: &str,
) -> Result<()> {
    folder_ok(folder)?;
    check_file_name(file)?;
    let path = target.game_dir.join(folder).join(file);
    let meta = std::fs::metadata(&path).map_err(|e| io(&path, e))?;
    let mut lock = Lock::load(&target.instance_dir);
    let key = format!("{folder}/{}", base_name(file));
    let entry = lock.files.entry(key).or_default();
    if entry.sha1.is_empty() || entry.size != meta.len() || entry.mtime != mtime_ms(&meta) {
        entry.sha1 = sha1_file(&path)?;
        entry.size = meta.len();
        entry.mtime = mtime_ms(&meta);
    }
    entry.project_id = Some(project_id.to_owned());
    entry.version_id = Some(version_id.to_owned());
    entry.version_number = Some(version_number.to_owned());
    entry.identified = true;
    lock.save(&target.instance_dir)
}

// ---------------------------------------------------------------------------
// Updates, pins, removal

#[derive(Debug, Clone, Serialize)]
pub struct Update {
    pub file: String,
    pub folder: &'static str,
    pub project_id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub current: Option<String>,
    pub latest: Version,
}

/// Newer compatible versions for every identified, unpinned file.
pub async fn check_updates(cat: &Catalog, target: &Target) -> Result<Vec<Update>> {
    let installed = scan(cat, target).await?;
    let mr = &cat.modrinth;
    let mut updates = Vec::new();
    for (_, kind) in FOLDERS {
        let (gitea, files): (Vec<&Installed>, Vec<&Installed>) = installed
            .iter()
            .filter(|i| i.kind == kind && i.project_id.is_some() && !i.pinned && !i.locked)
            .partition(|i| i.project_id.as_deref().is_some_and(is_gitea_id));
        let (curse, files): (Vec<&Installed>, Vec<&Installed>) =
            files.into_iter().partition(|i| i.project_id.as_deref().is_some_and(is_curseforge_id));
        if kind == ProjectType::Mod && target.loader.is_none() {
            continue;
        }
        let loaders = target.loaders_for(kind);
        let mc = [target.minecraft.clone()];
        if let Some(cf) = &cat.curseforge {
            let pairs: Vec<(u64, u64)> =
                curse.iter().filter_map(|i| cfbrowse::file_of(i.version_id.as_deref()?).ok()).collect();
            // Offline or refused: no CurseForge updates this time.
            let latest = cf.latest_versions(&pairs, &target.minecraft, &loaders).await.unwrap_or_default();
            for i in curse {
                let Some(Ok((m, current))) = i.version_id.as_deref().map(cfbrowse::file_of) else { continue };
                let Some(v) = latest.get(&m) else { continue };
                // File ids only grow: never "update" to an older file.
                if cfbrowse::file_of(&v.id).is_ok_and(|(_, f)| f <= current) {
                    continue;
                }
                let same_file = v.primary_file().is_some_and(|f| !f.hashes.sha1.is_empty() && f.hashes.sha1 == i.sha1);
                if i.version_id.as_deref() != Some(v.id.as_str()) && !same_file {
                    updates.push((i.clone(), v.clone()));
                }
            }
        }
        if cat.gitea.is_some() {
            for i in gitea {
                let pid = i.project_id.as_deref().unwrap_or_default();
                let Ok(versions) = cat.versions(pid, &loaders, &mc).await else { continue };
                if let Some(v) = gitea_update(&versions, i, target, kind) {
                    updates.push((i.clone(), v.clone()));
                }
            }
        }
        if files.is_empty() {
            continue;
        }
        let hashes: Vec<String> = files.iter().map(|i| i.sha1.clone()).collect();
        let latest = mr.latest_by_hash(&hashes, &loaders, &mc).await?;
        // The update endpoint ignores release channels; never move a file to
        // a less stable channel than the one it is on.
        let current = mr.versions_by_hash(&hashes).await.unwrap_or_default();
        for i in files {
            let Some(mut v) = latest.get(&i.sha1).cloned() else { continue };
            if let Some(cur) = current.get(&i.sha1)
                && type_rank(&v) > type_rank(cur)
            {
                let all = mr.versions(&cur.project_id, &loaders, &mc).await.unwrap_or_default();
                match all
                    .into_iter()
                    .filter(|c| type_rank(c) <= type_rank(cur) && c.primary_file().is_some())
                    .find(|c| c.date_published > cur.date_published || c.id == cur.id)
                {
                    Some(c) => v = c,
                    None => continue,
                }
            }
            let newer = i.version_id.as_deref() != Some(v.id.as_str())
                && v.primary_file().is_some_and(|f| f.hashes.sha1 != i.sha1);
            if newer {
                updates.push((i.clone(), v));
            }
        }
    }
    let ids: Vec<String> = updates.iter().filter_map(|(i, _)| i.project_id.clone()).collect();
    let projects: HashMap<String, (String, Option<String>)> = cat
        .projects(&ids)
        .await
        .map(|ps| ps.into_iter().map(|p| (p.id, (p.title, p.icon_url))).collect())
        .unwrap_or_default();
    Ok(updates
        .into_iter()
        .map(|(i, v)| {
            let pid = i.project_id.clone().unwrap_or_default();
            let (title, icon_url) = projects.get(&pid).cloned().unwrap_or_else(|| (i.file.clone(), None));
            Update {
                file: i.file,
                folder: i.folder,
                project_id: pid,
                title,
                icon_url,
                current: i.version_number,
                latest: v,
            }
        })
        .collect())
}

/// The newest compatible Gitea version that is no less stable than the
/// installed one, if it differs from what is installed.
fn gitea_update<'a>(versions: &'a [Version], i: &Installed, target: &Target, kind: ProjectType) -> Option<&'a Version> {
    let current_rank = versions
        .iter()
        .find(|v| i.version_id.as_deref() == Some(v.id.as_str()))
        .map(type_rank)
        .unwrap_or(0);
    let loaders = target.loaders_for(kind);
    let v = versions
        .iter()
        .filter(|v| type_rank(v) <= current_rank && v.primary_file().is_some())
        .filter(|v| v.game_versions.is_empty() || v.game_versions.contains(&target.minecraft))
        .find(|v| loaders.is_empty() || v.loaders.is_empty() || v.loaders.iter().any(|l| loaders.contains(l)))?;
    let same_file = v.primary_file().is_some_and(|f| !f.hashes.sha1.is_empty() && f.hashes.sha1 == i.sha1);
    (i.version_id.as_deref() != Some(v.id.as_str()) && !same_file).then_some(v)
}

/// Rejects a file name that is not a plain name in the folder it is placed
/// in (empty, hidden, or with a path separator).
pub fn check_file_name(file: &str) -> Result<()> {
    if file.is_empty() || file.starts_with('.') || file.contains(['/', '\\', '\0']) {
        return Err(Error::Invalid(format!("not a content file: {file}")));
    }
    Ok(())
}

fn folder_ok(folder: &str) -> Result<()> {
    if FOLDERS.iter().any(|(f, _)| *f == folder) {
        Ok(())
    } else {
        Err(Error::Invalid(format!("not a content folder: {folder}")))
    }
}

/// Deletes an installed file (and forgets it).
pub fn remove(target: &Target, folder: &str, file: &str) -> Result<()> {
    folder_ok(folder)?;
    check_file_name(file)?;
    if is_locked(target, folder, file) {
        return Err(Error::Invalid(format!("{file} is locked. Unlock it first.")));
    }
    let path = target.game_dir.join(folder).join(file);
    std::fs::remove_file(&path).map_err(|e| io(&path, e))?;
    let mut lock = Lock::load(&target.instance_dir);
    lock.files.remove(&format!("{folder}/{}", base_name(file)));
    lock.save(&target.instance_dir)
}

/// Excludes a file from update checks (or includes it again).
pub fn set_pinned(target: &Target, folder: &str, file: &str, pinned: bool) -> Result<()> {
    edit_entry(target, folder, file, |e| e.pinned = pinned)
}

/// Locks a file (no updates, enabling/disabling or removal) or unlocks it.
pub fn set_locked(target: &Target, folder: &str, file: &str, locked: bool) -> Result<()> {
    edit_entry(target, folder, file, |e| e.locked = locked)
}

/// Whether the file (enabled or disabled) is locked.
/// The `folder/file` keys of every locked file, read once.
pub fn locked_files(target: &Target) -> HashSet<String> {
    Lock::load(&target.instance_dir).files.into_iter().filter(|(_, e)| e.locked).map(|(k, _)| k).collect()
}

pub fn is_locked(target: &Target, folder: &str, file: &str) -> bool {
    Lock::load(&target.instance_dir)
        .files
        .get(&format!("{folder}/{}", base_name(file)))
        .is_some_and(|e| e.locked)
}

fn edit_entry(target: &Target, folder: &str, file: &str, f: impl FnOnce(&mut LockEntry)) -> Result<()> {
    folder_ok(folder)?;
    check_file_name(file)?;
    let mut lock = Lock::load(&target.instance_dir);
    let key = format!("{folder}/{}", base_name(file));
    if !lock.files.contains_key(&key) {
        // Not scanned yet: hash it now so the flag has something to hold.
        let path = target.game_dir.join(folder).join(file);
        let meta = std::fs::metadata(&path).map_err(|e| io(&path, e))?;
        lock.files.insert(
            key.clone(),
            LockEntry {
                sha1: sha1_file(&path)?,
                size: meta.len(),
                mtime: mtime_ms(&meta),
                ..Default::default()
            },
        );
    }
    f(lock.files.get_mut(&key).expect("inserted above"));
    lock.save(&target.instance_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_paths_stay_in_the_cache() {
        let data = DataDir::new(PathBuf::from("/d"));
        let good = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(cache_path(&data, good), data.cache().join("content/01").join(good));
        for bad in ["../../../etc/passwd", "/abs", "", "é", "C:\\x"] {
            let p = cache_path(&data, bad);
            assert!(p.starts_with(data.cache().join("content")), "{bad:?} -> {p:?}");
            assert_eq!(p.components().count(), data.cache().join("content").components().count() + 2, "{bad:?}");
        }
    }
    use crate::modrinth::{FileHashes, VersionFile};

    fn v(id: &str, kind: &str, games: &[&str], loaders: &[&str]) -> Version {
        Version {
            id: id.into(),
            project_id: "p".into(),
            name: id.into(),
            version_number: id.into(),
            changelog: None,
            dependencies: vec![],
            game_versions: games.iter().map(|s| s.to_string()).collect(),
            version_type: kind.into(),
            loaders: loaders.iter().map(|s| s.to_string()).collect(),
            date_published: String::new(),
            downloads: 0,
            files: vec![VersionFile {
                url: "u".into(),
                filename: format!("{id}.jar"),
                hashes: FileHashes {
                    sha1: "00".into(),
                    sha512: None,
                },
                primary: true,
                size: 1,
            }],
        }
    }

    fn target(mc: &str, loader: Option<LoaderKind>) -> Target {
        Target {
            instance_dir: "/i".into(),
            game_dir: "/i".into(),
            minecraft: mc.into(),
            loader,
            shared: None,
        }
    }

    #[test]
    fn picks_stable_compatible_versions() {
        let versions = vec![
            v("beta-new", "beta", &["1.21.1"], &["fabric"]),
            v("forge-rel", "release", &["1.21.1"], &["forge"]),
            v("rel", "release", &["1.21.1"], &["fabric"]),
            v("old-rel", "release", &["1.20.1"], &["fabric"]),
        ];
        let fabric = target("1.21.1", Some(LoaderKind::Fabric));
        assert_eq!(pick_version(&versions, &fabric, ProjectType::Mod).unwrap().id, "rel");
        let forge = target("1.21.1", Some(LoaderKind::Forge));
        assert_eq!(pick_version(&versions, &forge, ProjectType::Mod).unwrap().id, "forge-rel");
        let quilt = target("1.21.1", Some(LoaderKind::Quilt));
        assert_eq!(pick_version(&versions, &quilt, ProjectType::Mod).unwrap().id, "rel");
        assert!(pick_version(&versions, &target("1.19.2", Some(LoaderKind::Fabric)), ProjectType::Mod).is_none());
        // Resource packs ignore loaders.
        let packs = vec![v("pack", "release", &["1.21.1"], &["minecraft"])];
        assert_eq!(pick_version(&packs, &target("1.21.1", None), ProjectType::ResourcePack).unwrap().id, "pack");
    }

    #[test]
    fn quilt_accepts_fabric_builds() {
        let versions = vec![
            v("fab", "release", &["1.21.1"], &["fabric"]),
            v("qui", "release", &["1.21.1"], &["quilt"]),
        ];
        // Same channel: newest wins regardless of loader…
        let quilt = target("1.21.1", Some(LoaderKind::Quilt));
        assert_eq!(pick_version(&versions, &quilt, ProjectType::Mod).unwrap().id, "fab");
        assert_eq!(target("1.20.1", Some(LoaderKind::NeoForge)).mod_loaders(), ["neoforge", "forge"]);
        assert_eq!(target("1.21.1", Some(LoaderKind::NeoForge)).mod_loaders(), ["neoforge"]);
    }

    #[test]
    fn scans_and_tracks_renames() {
        let dir = std::env::temp_dir().join(format!("natsu-content-{}", std::process::id()));
        let t = Target {
            instance_dir: dir.clone(),
            game_dir: dir.clone(),
            minecraft: "1.21.1".into(),
            loader: Some(LoaderKind::Fabric),
            shared: None,
        };
        std::fs::create_dir_all(t.game_dir.join("mods")).unwrap();
        std::fs::write(t.game_dir.join("mods/a.jar"), b"hello").unwrap();
        let mut lock = Lock::default();
        let items = scan_local(&t, &mut lock);
        assert_eq!(items.len(), 1);
        assert_eq!(env_of(Some("required"), Some("unsupported")).as_deref(), Some("client"));
        assert_eq!(env_of(Some("unsupported"), Some("required")).as_deref(), Some("server"));
        assert_eq!(env_of(Some("optional"), Some("required")).as_deref(), Some("both"));
        assert_eq!(env_of(None, Some("required")), None);
        assert_eq!(items[0].sha1, "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d");
        lock.files.get_mut("mods/a.jar").unwrap().pinned = true;
        std::fs::rename(t.game_dir.join("mods/a.jar"), t.game_dir.join("mods/a.jar.disabled")).unwrap();
        let items = scan_local(&t, &mut lock);
        assert!(!items[0].enabled);
        assert!(items[0].pinned, "pin survives disabling");

        set_locked(&t, "mods", "a.jar.disabled", true).unwrap();
        assert!(is_locked(&t, "mods", "a.jar"));
        assert!(remove(&t, "mods", "a.jar.disabled").is_err(), "locked files are not removed");
        set_locked(&t, "mods", "a.jar", false).unwrap();
        remove(&t, "mods", "a.jar.disabled").unwrap();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn shares_identities_by_sha1() {
        let dir = std::env::temp_dir().join(format!("natsu-shared-{}", std::process::id()));
        let cache = dir.join("Downloads").join(SHARED_FILE);
        let inst = |name: &str| Target {
            instance_dir: dir.join(name),
            game_dir: dir.join(name),
            minecraft: "1.21.1".into(),
            loader: Some(LoaderKind::Fabric),
            shared: Some(cache.clone()),
        };
        let (a, b) = (inst("a"), inst("b"));
        for t in [&a, &b] {
            std::fs::create_dir_all(t.game_dir.join("mods")).unwrap();
            std::fs::write(t.game_dir.join("mods/x.jar"), b"same bytes").unwrap();
        }

        // Instance a looked the file up (and pinned it, which stays its own).
        let mut lock = Lock::default();
        scan_local(&a, &mut lock);
        let l = lock.files.get_mut("mods/x.jar").unwrap();
        (l.identified, l.project_id, l.version_number) = (true, Some("P".into()), Some("1.0".into()));
        (l.env_checked, l.env, l.cf_checked, l.curseforge_id) = (true, Some("client".into()), true, Some(7));
        l.pinned = true;
        Shared::remember(a.shared.as_deref(), &lock);

        // Instance b knows it without asking anyone.
        let mut lock = Lock::default();
        scan_local(&b, &mut lock);
        assert!(Shared::adopt(b.shared.as_deref(), &mut lock));
        let items = scan_local(&b, &mut lock);
        assert_eq!(items[0].project_id.as_deref(), Some("P"));
        assert_eq!(items[0].version_number.as_deref(), Some("1.0"));
        assert_eq!(items[0].env.as_deref(), Some("client"));
        assert_eq!(items[0].curseforge_id, Some(7));
        assert!(!items[0].pinned, "pins are per instance");
        let l = &lock.files["mods/x.jar"];
        assert!(l.identified && l.env_checked && l.cf_checked, "nothing left to look up");
        assert!(!Shared::adopt(b.shared.as_deref(), &mut lock), "adopting twice changes nothing");

        // What an instance recorded itself wins over the cache.
        let mut own = LockEntry { sha1: lock.files["mods/x.jar"].sha1.clone(), project_id: Some("Q".into()), ..Default::default() };
        Identity::of(&lock.files["mods/x.jar"]).adopt_into(&mut own);
        assert_eq!(own.project_id.as_deref(), Some("Q"));
        assert_eq!(own.env, None, "sides of another project are not taken");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn curseforge_records_are_not_handed_to_other_copies() {
        // Instance a installed the file from CurseForge; it is on Modrinth too.
        let from_cf = Identity {
            project_id: Some("curseforge:238222".into()),
            version_id: Some("curseforge:238222#5".into()),
            identified: true,
            cf_checked: true,
            curseforge_id: Some(238222),
            ..Default::default()
        };
        // Another instance's copy (from a Modrinth pack, or added by hand)
        // is looked up itself, Modrinth first.
        let mut other = LockEntry { sha1: "s".into(), ..Default::default() };
        assert!(!from_cf.adopt_into(&mut other));
        assert!(other.project_id.is_none() && !other.identified && !other.cf_checked);
        // The same CurseForge project still shares its sides and icon.
        let mut same = LockEntry { sha1: "s".into(), project_id: from_cf.project_id.clone(), ..Default::default() };
        let with_icon = Identity { env_checked: true, icon_url: Some("https://i".into()), ..from_cf };
        assert!(with_icon.adopt_into(&mut same));
        assert_eq!(same.icon_url.as_deref(), Some("https://i"));
    }

    #[tokio::test]
    async fn refresh_forgets_icons_but_keeps_sources() {
        let dir = std::env::temp_dir().join(format!("natsu-refresh-{}", std::process::id()));
        let cache = dir.join("Downloads").join(SHARED_FILE);
        let t = Target {
            instance_dir: dir.join("i"),
            game_dir: dir.join("i"),
            minecraft: "1.21.1".into(),
            loader: Some(LoaderKind::Fabric),
            shared: Some(cache.clone()),
        };
        std::fs::create_dir_all(t.game_dir.join("mods")).unwrap();
        std::fs::write(t.game_dir.join("mods/known.jar"), b"known").unwrap();
        std::fs::write(t.game_dir.join("mods/unknown.jar"), b"unknown").unwrap();
        let mut lock = Lock::default();
        scan_local(&t, &mut lock);
        let k = lock.files.get_mut("mods/known.jar").unwrap();
        (k.identified, k.project_id, k.icon_url, k.env, k.env_checked) =
            (true, Some("curseforge:1".into()), Some("https://old".into()), Some("both".into()), true);
        let u = lock.files.get_mut("mods/unknown.jar").unwrap();
        (u.identified, u.cf_checked) = (true, true);
        lock.save(&t.instance_dir).unwrap();
        Shared::remember(t.shared.as_deref(), &lock);

        refresh(&t).await.unwrap();
        let lock = Lock::load(&t.instance_dir);
        let k = &lock.files["mods/known.jar"];
        assert_eq!(k.project_id.as_deref(), Some("curseforge:1"), "the source stays");
        assert!(k.icon_url.is_none() && !k.env_checked);
        let u = &lock.files["mods/unknown.jar"];
        assert!(!u.identified && !u.cf_checked, "asked again");
        let shared = Shared::load(Some(&cache));
        assert!(shared.files.values().all(|i| i.icon_url.is_none() && !i.env_checked), "the cache cannot bring the old icon back");
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn pack_origins_name_the_site_the_file_came_from() {
        let dir = std::env::temp_dir().join(format!("natsu-origins-{}", std::process::id()));
        let t = Target {
            instance_dir: dir.clone(),
            game_dir: dir.clone(),
            minecraft: "1.21.1".into(),
            loader: Some(LoaderKind::Fabric),
            shared: None,
        };
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        std::fs::write(dir.join("mods/jei.jar"), b"jar").unwrap();
        // An earlier lookup had named the Modrinth project.
        let mut lock = Lock::default();
        scan_local(&t, &mut lock);
        let l = lock.files.get_mut("mods/jei.jar").unwrap();
        (l.identified, l.project_id, l.icon_url, l.env_checked) =
            (true, Some("u6dRKJwZ".into()), Some("https://cdn.modrinth.com/i.png".into()), true);
        lock.save(&dir).unwrap();

        let origin = Origin {
            path: "mods/jei.jar".into(),
            project_id: "curseforge:238222".into(),
            version_id: "curseforge:238222#5".into(),
            version_number: Some("jei-1.21.1".into()),
        };
        record_origins(&t, vec![origin]).await.unwrap();
        let lock = Lock::load(&dir);
        let l = &lock.files["mods/jei.jar"];
        assert_eq!(l.project_id.as_deref(), Some("curseforge:238222"));
        assert_eq!(l.curseforge_id, Some(238222));
        assert!(l.cf_checked && l.identified, "no lookup will rename it");
        assert!(l.icon_url.is_none() && !l.env_checked, "the Modrinth icon is dropped and fetched again");
        std::fs::remove_dir_all(dir).ok();
    }
}

/// Install, dependencies, updates and fingerprint linking against the real
/// CurseForge API: `NATSU_CF_KEY=… cargo test -p natsu-mods cf_install_live -- --ignored --nocapture`.
#[cfg(test)]
mod cf_live {
    use super::*;
    use crate::{CurseForge, Modrinth, modrinth::SearchQuery};

    #[tokio::test]
    #[ignore]
    async fn cf_install_live() {
        let key = std::env::var("NATSU_CF_KEY").expect("NATSU_CF_KEY");
        let dl = natsu_download::Downloader::new(4).unwrap();
        let cf = CurseForge::new(dl.clone(), key);
        let cat = Catalog::from(Modrinth::new(dl)).with_curseforge(Some(cf.clone()));
        let root = std::env::temp_dir().join(format!("natsu-cf-live-{}", std::process::id()));
        let data = DataDir::new(root.join("data"));
        let target = |name: &str| Target {
            instance_dir: root.join(name),
            game_dir: root.join(name),
            minecraft: "1.21.1".into(),
            loader: Some(LoaderKind::Fabric),
            shared: None,
        };
        let a = target("a");
        std::fs::create_dir_all(&a.game_dir).unwrap();

        let q = SearchQuery { query: "sodium extra".into(), project_type: Some(ProjectType::Mod), ..Default::default() };
        let hit = cf.search(&q).await.unwrap().hits.into_iter().find(|h| h.slug.as_deref() == Some("sodium-extra")).unwrap();
        let report = install(&cat, &data, &a, &[Request { project_id: hit.project_id.clone(), version_id: None }], None)
            .await
            .unwrap();
        for i in &report.installed {
            println!("installed {} {} ({}) dependency={}", i.title, i.version_number, i.file, i.dependency);
        }
        assert!(report.installed.iter().any(|i| !i.dependency && i.project_id == hit.project_id));
        assert!(report.installed.iter().any(|i| i.dependency), "Sodium comes along as a dependency");

        let listed = scan(&cat, &a).await.unwrap();
        assert!(listed.iter().all(|i| i.project_id.as_deref().is_some_and(is_curseforge_id)));
        let updates = check_updates(&cat, &a).await.unwrap();
        println!("updates right after install: {}", updates.len());
        assert!(updates.is_empty());

        // A copy of the file in another instance is recognised by fingerprint.
        let b = target("b");
        std::fs::create_dir_all(b.game_dir.join("mods")).unwrap();
        let main = report.installed.iter().find(|i| !i.dependency).unwrap();
        std::fs::copy(a.game_dir.join("mods").join(&main.file), b.game_dir.join("mods").join(&main.file)).unwrap();
        // Local scan only: Modrinth would know this exact file by SHA-1 first.
        let mut lock = Lock::load(&b.instance_dir);
        let mut items = scan_local(&b, &mut lock);
        lock.save(&b.instance_dir).unwrap();
        fill_curseforge_icons(&cf, &b, &mut items).await.unwrap();
        println!("fingerprint match: {:?} {:?}", items[0].project_id, items[0].version_number);
        assert_eq!(items[0].project_id.as_deref(), Some(hit.project_id.as_str()));

        // Sodium from Modrinth, then Sodium Extra from CurseForge: the
        // dependency counts as installed (no second Sodium).
        let c = target("c");
        std::fs::create_dir_all(&c.game_dir).unwrap();
        install(&cat, &data, &c, &[Request { project_id: "AANobbMI".into(), version_id: None }], None).await.unwrap();
        let r = install(&cat, &data, &c, &[Request { project_id: hit.project_id.clone(), version_id: None }], None)
            .await
            .unwrap();
        println!("after Modrinth Sodium: {:?}", r.installed.iter().map(|i| &i.file).collect::<Vec<_>>());
        assert!(r.installed.iter().all(|i| !i.dependency), "Sodium is not installed twice");
        let listed = scan(&cat, &c).await.unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|i| i.project_id.as_deref() == Some("AANobbMI") && i.curseforge_id == Some(394468)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
