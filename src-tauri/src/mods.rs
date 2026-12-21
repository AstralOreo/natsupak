//! Installed mods: metadata read from each jar (Fabric, Quilt, Forge,
//! NeoForge, legacy `mcmod.info`) and enable/disable via the `.disabled`
//! suffix (spec §5).

use std::{
    collections::HashMap,
    fs::File,
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use base64::Engine;
use natsu_core::instance::Instance;
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::state::{AppState, CmdResult, err};

const DISABLED: &str = ".disabled";
const ICON_PX: u32 = 64;
/// Some mods ship 4096² or 16-bit logos of several MB.
const MAX_ICON_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Serialize)]
pub struct ModEntry {
    /// File name on disk, including any `.disabled` suffix.
    file: String,
    path: String,
    enabled: bool,
    name: String,
    version: Option<String>,
    authors: Vec<String>,
    description: Option<String>,
    /// "fabric", "quilt", "forge", "neoforge" or None when unrecognised.
    loader: Option<&'static str>,
    /// PNG data URL, at most 64×64.
    icon: Option<String>,
    /// "client", "server" or "both" when the jar says (Fabric, Quilt).
    env: Option<&'static str>,
    /// The mod's id (and ids it provides), as other mods name it.
    ids: Vec<String>,
    /// Ids of the mods this one cannot work without.
    requires: Vec<String>,
    size: u64,
    /// Unix milliseconds.
    modified: u64,
}

#[derive(Serialize)]
pub struct ModsDto {
    dir: String,
    mods: Vec<ModEntry>,
}

#[derive(Default, Clone)]
struct Meta {
    /// Mod id, used to find an icon the metadata does not name.
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    authors: Vec<String>,
    description: Option<String>,
    loader: Option<&'static str>,
    icon_path: Option<String>,
    env: Option<&'static str>,
    provides: Vec<String>,
    requires: Vec<String>,
}

fn mods_dir(state: &AppState, id: &str) -> CmdResult<PathBuf> {
    let inst = Instance::load(&state.data()?, id)?;
    Ok(inst.game_dir().join("mods"))
}

fn is_mod_file(name: &str) -> bool {
    let base = name.strip_suffix(DISABLED).unwrap_or(name);
    base.len() > 4 && base[base.len() - 4..].eq_ignore_ascii_case(".jar")
}

#[tauri::command]
pub async fn list_mods(state: State<'_, AppState>, id: String) -> CmdResult<ModsDto> {
    let dir = mods_dir(&state, &id)?;
    let d = dir.clone();
    let mods = tokio::task::spawn_blocking(move || read_mods(&d))
        .await
        .map_err(|e| crate::state::CmdError(e.to_string()))?;
    Ok(ModsDto {
        dir: dir.to_string_lossy().into_owned(),
        mods,
    })
}

#[derive(Serialize, Debug, Default)]
pub struct AddReport {
    /// File names now in the mods folder.
    added: Vec<String>,
    /// (file name, reason) for files not copied.
    skipped: Vec<(String, String)>,
}

/// Copies mod jars the user picked on their computer into `mods_dir`. A file
/// already there with the same contents is left alone; a different file with
/// the same name is not replaced (nor a locked one); anything that is not a
/// `.jar` is skipped.
pub fn add_files(mods_dir: &Path, paths: &[PathBuf], locked: impl Fn(&str) -> bool) -> AddReport {
    let mut report = AddReport::default();
    let _ = std::fs::create_dir_all(mods_dir);
    for src in paths {
        let Some(name) = src.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
        let skip = |r: &mut AddReport, why: &str| r.skipped.push((name.clone(), why.to_owned()));
        if !src.is_file() {
            skip(&mut report, "not a file");
            continue;
        }
        if !is_mod_file(&name) || name.ends_with(DISABLED) || name.starts_with('.') {
            skip(&mut report, "not a .jar mod");
            continue;
        }
        let dest = mods_dir.join(&name);
        let off = mods_dir.join(format!("{name}{DISABLED}"));
        if locked(&name) {
            skip(&mut report, "a locked mod has that name");
            continue;
        }
        if let Some(existing) = [&dest, &off].into_iter().find(|p| p.exists()) {
            let same = std::fs::read(existing).ok().zip(std::fs::read(src).ok()).is_some_and(|(a, b)| a == b);
            if same {
                report.added.push(name);
            } else {
                skip(&mut report, "a different file with that name is already installed");
            }
            continue;
        }
        let tmp = mods_dir.join(format!(".{name}.natsupak-tmp"));
        match std::fs::copy(src, &tmp).and_then(|_| std::fs::rename(&tmp, &dest)) {
            Ok(()) => report.added.push(name),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                skip(&mut report, &e.to_string());
            }
        }
    }
    report
}

/// Adds mod jars from the user's computer to an instance (Mods tab → Add
/// More Content ▾ → From file).
#[tauri::command]
pub async fn add_mod_files(state: State<'_, AppState>, id: String, paths: Vec<String>) -> CmdResult<AddReport> {
    let inst = Instance::load(&state.data()?, &id)?;
    let dir = inst.game_dir().join("mods");
    let target = natsu_mods::content::Target::of(&inst);
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tokio::task::spawn_blocking(move || {
        add_files(&dir, &paths, |name| natsu_mods::content::is_locked(&target, "mods", name))
    })
    .await
    .map_err(|e| crate::state::CmdError(e.to_string()))
}

/// Renames `file` to add or remove the `.disabled` suffix. Returns the new
/// file name.
#[tauri::command]
pub fn set_mod_enabled(state: State<'_, AppState>, id: String, file: String, enabled: bool) -> CmdResult<String> {
    if file.contains(['/', '\\']) || file.starts_with('.') || !is_mod_file(&file) {
        return err("Not a mod file");
    }
    let inst = Instance::load(&state.data()?, &id)?;
    if natsu_mods::content::is_locked(&natsu_mods::content::Target::of(&inst), "mods", &file) {
        return err(format!("{file} is locked. Unlock it to enable or disable it."));
    }
    let dir = inst.game_dir().join("mods");
    let from = dir.join(&file);
    if !from.is_file() {
        return err(format!("{file} is no longer in the mods folder"));
    }
    let base = file.strip_suffix(DISABLED).unwrap_or(&file);
    let to_name = if enabled { base.to_owned() } else { format!("{base}{DISABLED}") };
    if to_name == file {
        return Ok(to_name);
    }
    let to = dir.join(&to_name);
    if to.exists() {
        return err(format!("{to_name} already exists in the mods folder"));
    }
    std::fs::rename(&from, &to)?;
    Ok(to_name)
}

/// What was read from a jar, kept per file so reopening an instance does not
/// unzip every mod again. Keyed by the file's path without `.disabled`, size
/// and modification time, so edits and replacements are noticed.
#[derive(Clone)]
struct Parsed {
    meta: Meta,
    icon: Option<String>,
}

type CacheKey = (String, u64, u64);

static JAR_CACHE: LazyLock<Mutex<HashMap<CacheKey, Arc<Parsed>>>> = LazyLock::new(Default::default);

/// Forgets what was read from the jars in `dir`, so their names and icons
/// are read again.
pub fn forget_jars(dir: &Path) {
    let prefix = dir.to_string_lossy().into_owned();
    JAR_CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(path, _, _), _| !path.starts_with(&prefix));
}

fn millis(md: &std::fs::Metadata) -> u64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Reads the mods folder. Jars not seen before are parsed on all cores.
pub(crate) fn read_mods(dir: &Path) -> Vec<ModEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    struct Found {
        file: String,
        path: PathBuf,
        size: u64,
        modified: u64,
        key: CacheKey,
    }
    let found: Vec<Found> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let md = e.metadata().ok()?;
            if !md.is_file() || !is_mod_file(&file) {
                return None;
            }
            let path = e.path();
            let base = file.strip_suffix(DISABLED).unwrap_or(&file);
            let key = (dir.join(base).to_string_lossy().into_owned(), md.len(), millis(&md));
            Some(Found {
                size: md.len(),
                modified: key.2,
                file,
                path,
                key,
            })
        })
        .collect();

    let missing: Vec<&Found> = {
        let cache = JAR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        found.iter().filter(|f| !cache.contains_key(&f.key)).collect()
    };
    if !missing.is_empty() {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(missing.len());
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(f) = missing.get(i) else { break };
                        let (meta, icon) = read_jar(&f.path).unwrap_or_default();
                        JAR_CACHE
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(f.key.clone(), Arc::new(Parsed { meta, icon }));
                    }
                });
            }
        });
    }

    let cache = JAR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<ModEntry> = found
        .into_iter()
        .filter_map(|f| {
            let parsed = cache.get(&f.key)?.as_ref().clone();
            let base = f.file.strip_suffix(DISABLED).unwrap_or(&f.file);
            let stem = &base[..base.len() - 4];
            let Parsed { meta, icon } = parsed;
            Some(ModEntry {
                enabled: !f.file.ends_with(DISABLED),
                name: meta.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| stem.to_owned()),
                version: meta.version,
                authors: meta.authors,
                description: meta.description,
                loader: meta.loader,
                icon,
                env: meta.env,
                ids: meta.id.into_iter().chain(meta.provides).collect(),
                requires: meta.requires,
                size: f.size,
                modified: f.modified,
                path: f.path.to_string_lossy().into_owned(),
                file: f.file,
            })
        })
        .collect();
    out.sort_by_cached_key(|m| m.name.to_lowercase());
    out
}

type Jar<R> = zip::ZipArchive<R>;

/// Nested jars bigger than this are not unpacked to look for metadata.
const MAX_NESTED_BYTES: u64 = 64 * 1024 * 1024;

fn entry_bytes<R: Read + Seek>(jar: &mut Jar<R>, name: &str, limit: u64) -> Option<Vec<u8>> {
    let f = jar.by_name(name).ok()?;
    if f.size() > limit {
        return None;
    }
    let mut buf = Vec::with_capacity(f.size() as usize);
    f.take(limit).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn entry_text<R: Read + Seek>(jar: &mut Jar<R>, name: &str) -> Option<String> {
    let b = entry_bytes(jar, name, 1024 * 1024)?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// What the Gitea upload needs from a jar.
pub(crate) struct JarInfo {
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub loader: Option<&'static str>,
    /// The icon as PNG (at most 64×64).
    pub icon_png: Option<Vec<u8>>,
}

pub(crate) fn jar_info(path: &Path) -> Option<JarInfo> {
    let (m, icon) = read_jar(path)?;
    let icon_png = icon.and_then(|url| {
        let b64 = url.strip_prefix("data:image/png;base64,")?;
        base64::engine::general_purpose::STANDARD.decode(b64).ok()
    });
    Some(JarInfo {
        id: m.id,
        name: m.name,
        version: m.version,
        description: m.description,
        loader: m.loader,
        icon_png,
    })
}

fn read_jar(path: &Path) -> Option<(Meta, Option<String>)> {
    let mut jar = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    if let Some(found) = read_archive(&mut jar) {
        return Some(found);
    }
    // A container jar (Kotlin for Forge "-all", Sinytra Connector "-full",
    // Essential, "-standalone" builds) carries its mod in a nested jar.
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    nested_jars(&mut jar, &stem)
        .into_iter()
        .find_map(|name| {
            let bytes = entry_bytes(&mut jar, &name, MAX_NESTED_BYTES)?;
            read_archive(&mut zip::ZipArchive::new(Cursor::new(bytes)).ok()?)
        })
}

/// Jars inside a jar (jar-in-jar folders, or the root for Essential), the
/// ones whose name looks most like the outer file first.
fn nested_jars<R: Read + Seek>(jar: &mut Jar<R>, outer_stem: &str) -> Vec<String> {
    let mut names: Vec<String> = jar
        .file_names()
        .filter(|n| {
            n.to_ascii_lowercase().ends_with(".jar")
                && (n.starts_with("META-INF/jarjar/") || n.starts_with("META-INF/jars/") || !n.contains('/'))
        })
        .map(str::to_owned)
        .collect();
    let shared = |n: &str| {
        let base = n.rsplit('/').next().unwrap_or(n).to_lowercase();
        let base = base.rsplit_once('.').map_or(base.as_str(), |(b, _)| b).to_owned();
        // Compare after a "group." prefix such as "org.sinytra.".
        let tail = base.rsplit('.').find(|p| p.chars().next().is_some_and(char::is_alphabetic));
        let common = |a: &str| a.chars().zip(outer_stem.chars()).take_while(|(x, y)| x == y).count();
        common(&base).max(tail.map_or(0, common))
    };
    names.sort_by_cached_key(|n| std::cmp::Reverse(shared(n)));
    names
}

/// Metadata and icon from the mod files at the root of one archive.
fn read_archive<R: Read + Seek>(jar: &mut Jar<R>) -> Option<(Meta, Option<String>)> {
    let mut meta = None;
    if let Some(t) = entry_text(jar, "fabric.mod.json") {
        meta = fabric(&t);
    }
    if meta.is_none()
        && let Some(t) = entry_text(jar, "quilt.mod.json")
    {
        meta = quilt(&t);
    }
    for (file, loader) in [
        ("META-INF/neoforge.mods.toml", "neoforge"),
        ("META-INF/mods.toml", "forge"),
    ] {
        if meta.is_none()
            && let Some(t) = entry_text(jar, file)
        {
            meta = forge(&t, loader);
            if let Some(m) = meta.as_mut()
                && m.version.as_deref().is_some_and(|v| v.contains("${"))
            {
                m.version = entry_text(jar, "META-INF/MANIFEST.MF").and_then(|mf| {
                    mf.lines()
                        .find_map(|l| l.strip_prefix("Implementation-Version:"))
                        .map(|v| v.trim().to_owned())
                });
            }
        }
    }
    if meta.is_none()
        && let Some(t) = entry_text(jar, "mcmod.info")
    {
        meta = mcmod(&t);
    }
    let meta = meta?;
    let icon = icon_candidates(&meta).iter().find_map(|c| {
        let name = if c == ROOT_IMAGE {
            root_image(jar, meta.id.as_deref())?
        } else {
            find_entry(jar, c)?
        };
        entry_bytes(jar, &name, MAX_ICON_BYTES).and_then(|b| icon_data_url(&b))
    });
    Some((meta, icon))
}

/// Where a mod's icon may be, best first: the declared path (tidied: Forge
/// mods write "/logo.png" or "../assets/x/logo.png"), then the places mods
/// commonly keep one when they declare none or a wrong one.
fn icon_candidates(meta: &Meta) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(p) = meta.icon_path.as_deref() {
        let mut p = p.trim();
        loop {
            let next = p.trim_start_matches('/').trim_start_matches("./").trim_start_matches("../");
            if next == p {
                break;
            }
            p = next;
        }
        if !p.is_empty() {
            out.push(p.to_owned());
            // The declared name in another folder, e.g. a renamed assets folder.
            let base = p.rsplit('/').next().unwrap_or(p);
            out.push(format!("*/{base}"));
        }
    }
    if let Some(id) = meta.id.as_deref() {
        for c in [
            format!("assets/{id}/icon.png"),
            format!("assets/{id}/logo.png"),
            format!("{id}.png"),
            format!("{id}_logo.png"),
            format!("{id}_icon.png"),
            format!("logo_{id}.png"),
        ] {
            out.push(c);
        }
    }
    for c in ["icon.png", "logo.png", "icon/icon.png", "*/icon.png", "*/logo.png", ROOT_IMAGE, "pack.png"] {
        out.push(c.to_owned());
    }
    out
}

/// Candidate meaning "an image at the root or in META-INF named like the mod
/// or a logo" (`jei-icon.png`, `oceans_delight_logo.png`, `META-INF/x.png`).
const ROOT_IMAGE: &str = "<root image>";

fn root_image<R: Read + Seek>(jar: &Jar<R>, id: Option<&str>) -> Option<String> {
    let squash = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    let id = id.map(squash).filter(|i| i.len() >= 3);
    jar.file_names()
        .filter_map(|n| {
            let l = n.to_lowercase();
            let base = l.strip_prefix("meta-inf/").unwrap_or(&l);
            let stem = base.strip_suffix(".png").filter(|b| !b.contains('/'))?;
            let named = stem.contains("logo") || stem.contains("icon");
            let ours = id.as_deref().is_some_and(|i| squash(stem).contains(i));
            (named || ours).then(|| (ours as u8 * 2 + named as u8, n.to_owned()))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, n)| n)
}

/// The entry named `want`, ignoring case; `*/name` finds `name` in any
/// folder.
fn find_entry<R: Read + Seek>(jar: &mut Jar<R>, want: &str) -> Option<String> {
    if jar.index_for_name(want).is_some() {
        return Some(want.to_owned());
    }
    let want = want.to_lowercase();
    let mut names = jar.file_names();
    match want.strip_prefix("*/") {
        Some(base) => names
            .find(|n| {
                let l = n.to_lowercase();
                // A plain "icon.png" in the game textures is a GUI sprite;
                // a declared name like "mod_logo.png" is the mod's own.
                l.rsplit('/').next() == Some(base)
                    && (!l.contains("/textures/") || !matches!(base, "icon.png" | "logo.png"))
            })
            .map(str::to_owned),
        None => names.find(|n| n.to_lowercase() == want).map(str::to_owned),
    }
}

/// Mod metadata as the loaders read it: they accept raw line breaks and tabs
/// inside JSON strings, which a strict parser rejects.
fn lenient_json(text: &str) -> Option<Value> {
    let text = text.trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str(text) {
        return Some(v);
    }
    let mut out = String::with_capacity(text.len() + 16);
    let (mut in_str, mut escaped) = (false, false);
    for c in text.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            } else if c.is_control() {
                match c {
                    '\n' => out.push_str("\\n"),
                    '\r' => {}
                    '\t' => out.push_str("\\t"),
                    _ => {}
                }
                continue;
            }
        } else if c == '"' {
            in_str = true;
        }
        out.push(c);
    }
    serde_json::from_str(&out).ok()
}

fn icon_data_url(bytes: &[u8]) -> Option<String> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > ICON_PX || img.height() > ICON_PX {
        img.resize(ICON_PX, ICON_PX, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    ))
}

fn str_of(v: &Value) -> Option<String> {
    v.as_str().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Fabric `icon` is a path or a `{ "size": "path" }` map; pick the largest.
fn icon_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(m) => m
            .iter()
            .max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0))
            .and_then(|(_, v)| str_of(v)),
        _ => None,
    }
}

fn fabric(text: &str) -> Option<Meta> {
    let v = lenient_json(text)?;
    let authors = v["authors"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| str_of(x).or_else(|| str_of(&x["name"])))
                .collect()
        })
        .unwrap_or_default();
    Some(Meta {
        id: str_of(&v["id"]),
        name: str_of(&v["name"]).or_else(|| str_of(&v["id"])),
        version: str_of(&v["version"]),
        authors,
        description: str_of(&v["description"]),
        loader: Some("fabric"),
        icon_path: icon_of(&v["icon"]),
        env: side(str_of(&v["environment"]).as_deref()),
        provides: v["provides"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| str_of(x).or_else(|| str_of(&x["id"]))).collect())
            .unwrap_or_default(),
        requires: v["depends"]
            .as_object()
            .map(|m| m.keys().filter(|k| !PLATFORM.contains(&k.as_str())).cloned().collect())
            .unwrap_or_default(),
    })
}

/// Fabric `environment` / Quilt `minecraft.environment`.
fn side(v: Option<&str>) -> Option<&'static str> {
    match v? {
        "client" => Some("client"),
        "server" | "dedicated_server" => Some("server"),
        "*" => Some("both"),
        _ => None,
    }
}

fn quilt(text: &str) -> Option<Meta> {
    let v = lenient_json(text)?;
    let ql = &v["quilt_loader"];
    let md = &ql["metadata"];
    let authors = md["contributors"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    Some(Meta {
        id: str_of(&ql["id"]),
        name: str_of(&md["name"]).or_else(|| str_of(&ql["id"])),
        version: str_of(&ql["version"]),
        authors,
        description: str_of(&md["description"]),
        loader: Some("quilt"),
        icon_path: icon_of(&md["icon"]),
        env: side(str_of(&v["minecraft"]["environment"]).as_deref()),
        provides: Vec::new(),
        requires: ql["depends"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|d| d["optional"].as_bool() != Some(true))
                    .filter_map(|d| str_of(d).or_else(|| str_of(&d["id"])))
                    .map(|d| d.rsplit(':').next().unwrap_or(&d).to_owned())
                    .filter(|d| !PLATFORM.contains(&d.as_str()))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// Ids that are the game or the loader, not mods in the folder.
const PLATFORM: [&str; 8] = ["minecraft", "java", "forge", "neoforge", "fabricloader", "fabric", "quilt_loader", "javafml"];

/// Required dependencies of mod `id` in a (Neo)Forge `mods.toml`:
/// `[[dependencies.<id>]]` with `mandatory = true` (Forge) or
/// `type = "required"` (NeoForge, also the default there).
fn forge_requires(v: &toml::Value, id: Option<&str>) -> Vec<String> {
    let Some(list) = id.and_then(|id| v.get("dependencies")?.get(id)?.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .filter(|d| match d.get("type").and_then(|t| t.as_str()) {
            Some(t) => t.eq_ignore_ascii_case("required"),
            None => d.get("mandatory").and_then(|m| m.as_bool()).unwrap_or(true),
        })
        .filter_map(|d| d.get("modId")?.as_str().map(str::to_owned))
        .filter(|d| !PLATFORM.contains(&d.as_str()))
        .collect()
}

fn forge(text: &str, loader: &'static str) -> Option<Meta> {
    let v: toml::Value = toml::from_str(text).ok()?;
    let m = v.get("mods")?.as_array()?.first()?;
    let s = |k: &str| {
        m.get(k)
            .or_else(|| v.get(k))
            .and_then(|x| x.as_str())
            .map(|x| x.trim().to_owned())
            .filter(|x| !x.is_empty())
    };
    let authors = s("authors")
        .map(|a| a.split(',').map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();
    Some(Meta {
        id: s("modId"),
        name: s("displayName").or_else(|| s("modId")),
        version: s("version"),
        authors,
        description: s("description"),
        loader: Some(loader),
        icon_path: s("logoFile"),
        env: None,
        provides: Vec::new(),
        requires: forge_requires(&v, s("modId").as_deref()),
    })
}

fn mcmod(text: &str) -> Option<Meta> {
    let v = lenient_json(text)?;
    let m = v.as_array().and_then(|a| a.first()).or_else(|| v["modList"].as_array()?.first())?;
    let authors = m["authorList"]
        .as_array()
        .or_else(|| m["authors"].as_array())
        .map(|a| a.iter().filter_map(str_of).collect())
        .unwrap_or_default();
    Some(Meta {
        id: str_of(&m["modid"]),
        name: str_of(&m["name"]).or_else(|| str_of(&m["modid"])),
        version: str_of(&m["version"]),
        authors,
        description: str_of(&m["description"]),
        loader: Some("forge"),
        icon_path: str_of(&m["logoFile"]),
        env: None,
        provides: Vec::new(),
        requires: m["requiredMods"]
            .as_array()
            .map(|a| a.iter().filter_map(str_of).filter(|d| !PLATFORM.contains(&d.as_str())).collect())
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_jars_from_the_computer() {
        let dir = std::env::temp_dir().join(format!("natsu-addmods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("picked");
        let mods = dir.join("mods");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        for (n, b) in [("a.jar", "A"), ("b.jar", "B"), ("c.jar", "C"), ("d.jar", "D"), ("readme.txt", "x")] {
            std::fs::write(src.join(n), b).unwrap();
        }
        std::fs::write(mods.join("b.jar"), "B").unwrap(); // same file
        std::fs::write(mods.join("c.jar.disabled"), "old C").unwrap(); // other file, same name
        let picked: Vec<PathBuf> = ["a.jar", "b.jar", "c.jar", "d.jar", "readme.txt", "gone.jar"].iter().map(|n| src.join(n)).collect();
        let r = add_files(&mods, &picked, |n| n == "d.jar");
        assert_eq!(r.added, ["a.jar", "b.jar"]);
        let skipped: Vec<_> = r.skipped.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(skipped, ["c.jar", "d.jar", "readme.txt", "gone.jar"]);
        assert_eq!(std::fs::read_to_string(mods.join("a.jar")).unwrap(), "A");
        assert_eq!(std::fs::read_to_string(mods.join("c.jar.disabled")).unwrap(), "old C");
        assert!(!mods.join("c.jar").exists() && !mods.join("d.jar").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn parses_fabric() {
        let m = fabric(
            r#"{"id":"sodium","name":"Sodium","version":"0.5.8","authors":["JellySquid",{"name":"IMS"}],
                "icon":{"16":"a.png","128":"b.png"}}"#,
        )
        .unwrap();
        assert_eq!(m.name.as_deref(), Some("Sodium"));
        assert_eq!(m.authors, ["JellySquid", "IMS"]);
        assert_eq!(m.icon_path.as_deref(), Some("b.png"));
    }

    #[test]
    fn reads_required_dependencies() {
        let m = forge(
            "[[mods]]\nmodId=\"addon\"\n[[dependencies.addon]]\nmodId=\"neoforge\"\ntype=\"required\"\n[[dependencies.addon]]\nmodId=\"create\"\ntype=\"required\"\n[[dependencies.addon]]\nmodId=\"jei\"\ntype=\"optional\"\n",
            "neoforge",
        )
        .unwrap();
        assert_eq!(m.requires, ["create"]);
        let f = fabric(r#"{"id":"a","depends":{"fabricloader":"*","minecraft":"*","b":"*"},"suggests":{"c":"*"}}"#).unwrap();
        assert_eq!(f.requires, ["b"]);
    }

    #[test]
    fn parses_forge_toml() {
        let m = forge(
            "modLoader=\"javafml\"\nlogoFile=\"logo.png\"\n[[mods]]\nmodId=\"jei\"\ndisplayName=\"Just Enough Items\"\nversion=\"${file.jarVersion}\"\nauthors=\"mezz, x\"\n",
            "forge",
        )
        .unwrap();
        assert_eq!(m.name.as_deref(), Some("Just Enough Items"));
        assert_eq!(m.authors, ["mezz", "x"]);
        assert_eq!(m.icon_path.as_deref(), Some("logo.png"));
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn png() -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbaImage::new(128, 128).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// A custom mod: metadata with raw line breaks (accepted by Fabric), no
    /// declared icon, the icon at the usual place, inside a container jar.
    #[test]
    fn custom_jar_name_and_icon() {
        let inner = zip_of(&[
            (
                "fabric.mod.json",
                b"{\"id\":\"mymod\",\"name\":\"My Mod\",\"description\":\"line one\nline\ttwo\"}",
            ),
            ("assets/mymod/icon.png", &png()),
            ("assets/mymod/textures/gui/icon.png", b"not this"),
        ]);
        let outer = zip_of(&[
            ("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\n"),
            ("META-INF/jarjar/other-lib-1.0.jar", &zip_of(&[])),
            ("META-INF/jarjar/mymod-1.0.jar", &inner),
        ]);
        let dir = std::env::temp_dir().join(format!("natsu-jar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mymod-1.0-all.jar");
        std::fs::write(&path, outer).unwrap();
        let (meta, icon) = read_jar(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(meta.name.as_deref(), Some("My Mod"));
        assert_eq!(meta.description.as_deref(), Some("line one\nline\ttwo"));
        let icon = icon.expect("icon found without a declared path");
        assert!(icon.starts_with("data:image/png;base64,"));
    }

    #[test]
    fn icon_paths_are_tidied() {
        let meta = Meta {
            id: Some("x".into()),
            icon_path: Some("../assets/x/logo.png".into()),
            ..Meta::default()
        };
        let c = icon_candidates(&meta);
        assert_eq!(c[0], "assets/x/logo.png");
        assert_eq!(c[1], "*/logo.png");
        assert!(c.contains(&"assets/x/icon.png".to_owned()));
        let mut jar = zip::ZipArchive::new(Cursor::new(zip_of(&[("jei-icon.png", b""), ("Assets/X/Logo.png", b"")])))
            .unwrap();
        assert_eq!(find_entry(&mut jar, "assets/x/logo.png").as_deref(), Some("Assets/X/Logo.png"));
        assert_eq!(root_image(&jar, Some("jei")).as_deref(), Some("jei-icon.png"));
    }

    /// Reads every jar under `NATSU_SCAN_DIR` and lists the ones that end up
    /// without a name from their metadata or without an icon.
    #[test]
    #[ignore]
    fn scan_real_jars() {
        let root = std::env::var("NATSU_SCAN_DIR").expect("NATSU_SCAN_DIR");
        let mut stack = vec![PathBuf::from(root)];
        let (mut total, mut no_meta, mut no_icon) = (0, Vec::new(), Vec::new());
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                let n = e.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    stack.push(p);
                } else if is_mod_file(&n) && p.parent().is_some_and(|d| d.ends_with("mods")) {
                    total += 1;
                    match read_jar(&p) {
                        None => no_meta.push(p.display().to_string()),
                        Some((m, None)) => no_icon.push(format!("{} (icon: {:?})", p.display(), m.icon_path)),
                        Some(_) => {}
                    }
                }
            }
        }
        println!("jars {total}, no metadata {}, no icon {}", no_meta.len(), no_icon.len());
        for p in &no_meta {
            println!("NOMETA {p}");
        }
        for p in &no_icon {
            println!("NOICON {p}");
        }
    }

    #[test]
    fn mod_file_names() {
        assert!(is_mod_file("a.jar"));
        assert!(is_mod_file("a.JAR.disabled"));
        assert!(!is_mod_file("a.zip"));
        assert!(!is_mod_file(".jar"));
    }
}
