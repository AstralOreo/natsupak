//! Modrinth modpacks (`.mrpack`, spec §5, milestone M5).
//!
//! A pack is a zip with `modrinth.index.json` (files to download, the
//! Minecraft version and loader) plus `overrides/` and `client-overrides/`
//! copied over the game directory. Downloaded files go through the shared
//! content cache like any other install.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

use natsu_core::{
    Error, Result,
    instance::{Instance, Loader, LoaderKind, PackSource},
    paths::DataDir,
};
use natsu_download::{DownloadItem, ProgressFn};
use serde::{Deserialize, Serialize};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    catalog::Catalog,
    Modrinth, Target,
    content::{self, cache_path, place},
};

const INDEX: &str = "modrinth.index.json";
const OVERRIDES: &str = "overrides";
const CLIENT_OVERRIDES: &str = "client-overrides";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub format_version: u32,
    pub game: String,
    pub version_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub files: Vec<PackFile>,
    /// `minecraft` plus at most one of `forge`, `neoforge`, `fabric-loader`,
    /// `quilt-loader`.
    pub dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFile {
    pub path: String,
    pub hashes: PackHashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<PackEnv>,
    pub downloads: Vec<String>,
    #[serde(default)]
    pub file_size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackHashes {
    pub sha1: String,
    pub sha512: String,
}

/// `required`, `optional` or `unsupported` per side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackEnv {
    pub client: String,
    pub server: String,
}

fn io(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

fn zip_err(path: &Path, source: zip::result::ZipError) -> Error {
    Error::Zip {
        path: path.to_owned(),
        source,
    }
}

fn join_err(e: tokio::task::JoinError) -> Error {
    Error::Invalid(e.to_string())
}

/// A relative path that stays inside the directory it is joined to.
fn safe_rel(p: &str) -> Option<PathBuf> {
    let path = Path::new(p);
    let ok = !p.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)));
    ok.then(|| path.to_owned())
}

pub(crate) fn safe_rel_pub(p: &str) -> Option<PathBuf> {
    safe_rel(p.trim_matches('/'))
}

const LOADER_KEYS: [(&str, LoaderKind); 4] = [
    ("fabric-loader", LoaderKind::Fabric),
    ("quilt-loader", LoaderKind::Quilt),
    ("forge", LoaderKind::Forge),
    ("neoforge", LoaderKind::NeoForge),
];

impl Index {
    pub fn minecraft(&self) -> Result<&str> {
        self.dependencies
            .get("minecraft")
            .map(String::as_str)
            .ok_or_else(|| Error::Invalid("The modpack does not say which Minecraft version it needs".into()))
    }

    /// The loader and the version the pack names (the loader's own number,
    /// not the full Maven version).
    pub fn loader(&self) -> Result<Option<(LoaderKind, &str)>> {
        let found: Vec<_> = LOADER_KEYS
            .iter()
            .filter_map(|(k, kind)| Some((*kind, self.dependencies.get(*k)?.as_str())))
            .collect();
        match found.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(*one)),
            _ => Err(Error::Invalid("The modpack names more than one mod loader".into())),
        }
    }

    fn validate(&self) -> Result<()> {
        if self.format_version != 1 || self.game != "minecraft" {
            return Err(Error::Invalid(format!(
                "Unsupported modpack (format {}, game {})",
                self.format_version, self.game
            )));
        }
        if let Some(f) = self
            .files
            .iter()
            .find(|f| safe_rel(&f.path).is_none_or(|p| natsu_core::instance::is_launcher_file(&p)))
        {
            return Err(Error::Invalid(format!("The modpack contains an unsafe path: {}", f.path)));
        }
        if let Some(f) = self.files.iter().find(|f| !crate::content::is_sha1(&f.hashes.sha1)) {
            return Err(Error::Invalid(format!("The modpack gives {} a malformed SHA-1", f.path)));
        }
        self.minecraft()?;
        self.loader()?;
        Ok(())
    }
}

/// Reads and checks the index of a pack.
pub fn read_index(pack: &Path) -> Result<Index> {
    let file = File::open(pack).map_err(|e| io(pack, e))?;
    let mut zip = ZipArchive::new(file).map_err(|e| zip_err(pack, e))?;
    let mut entry = zip.by_name(INDEX).map_err(|e| zip_err(pack, e))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).map_err(|e| io(pack, e))?;
    let mut index: Index = serde_json::from_slice(&bytes).map_err(|source| Error::Json {
        path: pack.join(INDEX),
        source,
    })?;
    // Hashes are compared and used as cache names in lower case.
    for f in &mut index.files {
        f.hashes.sha1.make_ascii_lowercase();
    }
    index.validate()?;
    Ok(index)
}

/// Writes `src` to `dest` as a new file: into a temporary file that then
/// replaces `dest`. Never writes into the file already at `dest`, which may
/// be a hard link to the shared download cache (writing into it would change
/// the cached file and every instance linked to it) or a symlink.
pub(crate) fn write_new(src: &mut impl std::io::Read, dest: &Path) -> Result<()> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    let mut name = dest.file_name().unwrap_or_default().to_owned();
    name.push(".natsu-part");
    let tmp = dest.with_file_name(name);
    let _ = std::fs::remove_file(&tmp);
    let res = (|| {
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| io(&tmp, e))?;
        std::io::copy(src, &mut out).map_err(|e| io(&tmp, e))?;
        drop(out);
        std::fs::rename(&tmp, dest).map_err(|e| io(dest, e))
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Copies `overrides/` and then `client-overrides/` into `game_dir`.
/// Entries that would leave `game_dir`, symlinks and the launcher's own files
/// are skipped. Returns how many files were written.
pub fn extract_overrides(pack: &Path, game_dir: &Path) -> Result<usize> {
    let file = File::open(pack).map_err(|e| io(pack, e))?;
    let mut zip = ZipArchive::new(file).map_err(|e| zip_err(pack, e))?;
    let mut written = 0;
    for prefix in [OVERRIDES, CLIENT_OVERRIDES] {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| zip_err(pack, e))?;
            let Some(name) = entry.enclosed_name() else { continue };
            let Ok(rel) = name.strip_prefix(prefix) else { continue };
            if rel.as_os_str().is_empty()
                || entry.is_symlink()
                || !rel.components().all(|c| matches!(c, Component::Normal(_)))
            {
                continue;
            }
            if natsu_core::instance::is_launcher_file(rel) {
                continue;
            }
            let dest = game_dir.join(rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&dest).map_err(|e| io(&dest, e))?;
                continue;
            }
            write_new(&mut entry, &dest)?;
            written += 1;
        }
    }
    Ok(written)
}

// ---------------------------------------------------------------------------
// Import

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub instance_id: String,
    pub name: String,
    pub minecraft: String,
    pub loader: Option<Loader>,
    pub downloaded: usize,
    pub overrides: usize,
    /// Files left out because they are server-only.
    pub skipped: Vec<String>,
    /// Files that could not be downloaded automatically (CurseForge files
    /// whose authors disabled third-party downloads): "name — page URL".
    #[serde(default)]
    pub unavailable: Vec<String>,
    /// The same files, for fetching them from the browser's downloads.
    #[serde(default)]
    pub manual: Vec<ManualFile>,
}

/// A file the user downloads in the browser; the launcher picks it up from
/// the downloads folder (by name or SHA-1) and puts it in place.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualFile {
    pub name: String,
    /// The project's name.
    pub title: String,
    /// Page with the download button.
    pub page: String,
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
    /// Content folder inside the game folder (`mods`).
    pub folder: String,
}

/// The full loader version (as `instance.toml` stores it) for the version a
/// pack names.
pub(crate) async fn resolve_loader(mr: &Modrinth, kind: LoaderKind, wanted: &str, minecraft: &str) -> Result<Loader> {
    let list = natsu_loaders::list_versions(mr.downloader(), kind, minecraft).await?;
    let found = list.iter().find(|v| v.version == wanted || v.display == wanted);
    match found {
        Some(v) => Ok(Loader {
            kind,
            version: v.version.clone(),
        }),
        None => Err(Error::Invalid(format!(
            "{} {wanted} is not available for Minecraft {minecraft}",
            kind.display_name()
        ))),
    }
}

/// Creates an instance for `name`, adding " (2)", " (3)"… if it is taken.
pub(crate) fn create_unique(data: &DataDir, name: &str, minecraft: &str, loader: Option<Loader>) -> Result<Instance> {
    for n in 1..100 {
        let candidate = if n == 1 { name.to_owned() } else { format!("{name} ({n})") };
        match Instance::create(data, &candidate, minecraft, loader.clone()) {
            Err(Error::InstanceExists(_)) => continue,
            other => return other,
        }
    }
    Err(Error::Invalid(format!("Too many instances named {name}")))
}

/// The Modrinth project and version a pack file was downloaded from.
#[derive(Debug, Clone)]
pub struct Origin {
    pub project_id: String,
    pub version_id: String,
}

/// Creates a new instance from a `.mrpack`. On failure nothing is left
/// behind.
pub async fn import(
    mr: &Modrinth,
    data: &DataDir,
    pack: &Path,
    name: Option<&str>,
    origin: Option<Origin>,
    progress: Option<ProgressFn>,
) -> Result<ImportReport> {
    let index = tokio::task::spawn_blocking({
        let pack = pack.to_owned();
        move || read_index(&pack)
    })
    .await
    .map_err(join_err)??;
    let minecraft = index.minecraft()?.to_owned();
    let loader = match index.loader()? {
        Some((kind, v)) => Some(resolve_loader(mr, kind, v, &minecraft).await?),
        None => None,
    };
    let name = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(index.name.trim())
        .to_owned();
    let mut inst = create_unique(data, &name, &minecraft, loader.clone())?;
    inst.config.source = Some(PackSource {
        name: index.name.clone(),
        version: index.version_id.clone(),
        project_id: origin.as_ref().map(|o| o.project_id.clone()),
        version_id: origin.map(|o| o.version_id),
    });
    inst.save()?;
    match fill(mr, data, &inst, pack, &index, progress).await {
        Ok((downloaded, overrides, skipped)) => Ok(ImportReport {
            instance_id: inst.id,
            name: inst.config.name,
            minecraft,
            loader,
            downloaded,
            overrides,
            skipped,
            unavailable: Vec::new(),
            manual: Vec::new(),
        }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&inst.dir);
            Err(e)
        }
    }
}

/// Downloads a modpack version from Modrinth and creates an instance from it.
pub async fn install_version(
    mr: &Modrinth,
    data: &DataDir,
    version_id: &str,
    name: Option<&str>,
    progress: Option<ProgressFn>,
) -> Result<ImportReport> {
    let version = mr.version(version_id).await?;
    let file = version
        .files
        .iter()
        .find(|f| f.primary && f.filename.ends_with(".mrpack"))
        .or_else(|| version.files.iter().find(|f| f.filename.ends_with(".mrpack")))
        .ok_or_else(|| Error::Invalid("This version has no .mrpack file".into()))?;
    let dest = cache_path(data, &file.hashes.sha1);
    mr.downloader()
        .download(
            DownloadItem::new(&file.url, &dest)
                .sha1(Some(file.hashes.sha1.clone()))
                .size((file.size > 0).then_some(file.size)),
        )
        .await?;
    let origin = Origin {
        project_id: version.project_id.clone(),
        version_id: version.id.clone(),
    };
    import(mr, data, &dest, name, Some(origin), progress).await
}

async fn fill(
    mr: &Modrinth,
    data: &DataDir,
    inst: &Instance,
    pack: &Path,
    index: &Index,
    progress: Option<ProgressFn>,
) -> Result<(usize, usize, Vec<String>)> {
    let game_dir = inst.game_dir();
    let mut skipped = Vec::new();
    let mut wanted = Vec::new();
    for f in &index.files {
        if f.env.as_ref().is_some_and(|e| e.client == "unsupported") {
            skipped.push(f.path.clone());
            continue;
        }
        let Some(url) = f.downloads.iter().find(|u| u.starts_with("https://")) else {
            return Err(Error::Invalid(format!("{} has no HTTPS download", f.path)));
        };
        wanted.push((f, url.clone()));
    }

    let items = wanted
        .iter()
        .map(|(f, url)| {
            DownloadItem::new(url, cache_path(data, &f.hashes.sha1))
                .sha1(Some(f.hashes.sha1.clone()))
                .size((f.file_size > 0).then_some(f.file_size))
        })
        .collect();
    mr.downloader().download_all(items, progress).await?;

    let places: Vec<(PathBuf, PathBuf)> = wanted
        .iter()
        .map(|(f, _)| {
            let rel = safe_rel(&f.path).expect("validated in read_index");
            (cache_path(data, &f.hashes.sha1), game_dir.join(rel))
        })
        .collect();
    let overrides = tokio::task::spawn_blocking({
        let (pack, game_dir) = (pack.to_owned(), game_dir.clone());
        move || -> Result<usize> {
            for (src, dest) in &places {
                place(src, dest)?;
            }
            extract_overrides(&pack, &game_dir)
        }
    })
    .await
    .map_err(join_err)??;

    // The pack's files come from Modrinth, even when CurseForge (or another
    // instance's record) has the same file; then hashes of the rest (best
    // effort offline).
    let target = Target::of(inst);
    let sha1s: Vec<String> = wanted.iter().map(|(f, _)| f.hashes.sha1.clone()).collect();
    if let Ok(found) = mr.versions_by_hash(&sha1s).await {
        let origins = wanted
            .iter()
            .filter_map(|(f, _)| {
                let v = found.get(&f.hashes.sha1)?;
                Some(content::Origin {
                    path: f.path.clone(),
                    project_id: v.project_id.clone(),
                    version_id: v.id.clone(),
                    version_number: Some(v.version_number.clone()),
                })
            })
            .collect();
        let _ = content::record_origins(&target, origins).await;
    }
    content::scan(&Catalog::from(mr), &target).await?;
    Ok((wanted.len(), overrides, skipped))
}

// ---------------------------------------------------------------------------
// Export

/// Folders and files commonly worth shipping with a pack, relative to the
/// game directory; missing ones are ignored.
pub const DEFAULT_INCLUDES: [&str; 6] = ["config", "defaultconfigs", "kubejs", "scripts", "options.txt", "servers.dat"];

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub name: String,
    pub version: String,
    pub summary: Option<String>,
    /// What to export: files and folders relative to the game directory.
    /// Content (mods, resource packs, shaders) inside them is linked when the
    /// format and the site allow it; everything else is bundled.
    pub include: Vec<String>,
    /// Memory recommendation in MB (CurseForge formats only).
    pub recommended_ram: Option<u32>,
    pub author: Option<String>,
}

/// The default selection: content folders plus the usual config folders.
pub fn default_selection() -> Vec<String> {
    content::FOLDERS
        .iter()
        .map(|(f, _)| f.to_string())
        .chain(DEFAULT_INCLUDES.iter().map(|s| s.to_string()))
        .collect()
}

/// Expands the selected paths into `(relative path, file)` pairs, sorted and
/// without duplicates. Launcher files, symlinks and disabled content are left
/// out; missing paths are ignored.
pub fn selected_files(inst: &Instance, include: &[String]) -> Result<Vec<(String, PathBuf)>> {
    let game_dir = inst.game_dir();
    let mut out = Vec::new();
    for p in include {
        let rel = safe_rel(p.trim_matches('/'))
            .ok_or_else(|| Error::Invalid(format!("not a path inside the instance: {p}")))?;
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        collect(&game_dir.join(&rel), &rel_s, &mut out)?;
    }
    let launcher = natsu_core::instance::LAUNCHER_ENTRIES;
    out.retain(|(rel, _)| {
        let top = rel.split('/').next().unwrap_or("");
        !launcher.contains(&top) && !rel.ends_with(".disabled")
    });
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportReport {
    /// Files listed as Modrinth downloads.
    pub linked: usize,
    /// Files bundled in `overrides/`.
    pub overrides: usize,
}

/// A file's sides as the `.mrpack` format words them. Modrinth's `unknown`
/// (or a missing value) gives `None`.
fn pack_env(client: Option<&str>, server: Option<&str>) -> Option<PackEnv> {
    let known = |s: Option<&str>| s.filter(|s| matches!(*s, "required" | "optional" | "unsupported")).map(str::to_owned);
    Some(PackEnv {
        client: known(client)?,
        server: known(server)?,
    })
}

fn loader_key(kind: LoaderKind) -> &'static str {
    LOADER_KEYS.iter().find(|(_, k)| *k == kind).expect("all kinds listed").0
}

/// Collects regular files under `src` as `(zip path, file)` pairs.
fn collect(src: &Path, zip_path: &str, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let meta = match src.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(io(src, e)),
    };
    if meta.is_file() {
        out.push((zip_path.to_owned(), src.to_owned()));
    } else if meta.is_dir() {
        let rd = std::fs::read_dir(src).map_err(|e| io(src, e))?;
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            collect(&e.path(), &format!("{zip_path}/{name}"), out)?;
        }
    }
    Ok(())
}

/// Writes a pack: the index plus `(zip path, file)` entries. Replaces `out`
/// only once the archive is complete.
pub fn write_pack(out: &Path, index: &Index, entries: &[(String, PathBuf)]) -> Result<()> {
    let tmp = out.with_extension("mrpack.tmp");
    let res = (|| {
        let file = File::create(&tmp).map_err(|e| io(&tmp, e))?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(INDEX, opts).map_err(|e| zip_err(&tmp, e))?;
        let json = serde_json::to_vec_pretty(index).expect("index serializes");
        zip.write_all(&json).map_err(|e| io(&tmp, e))?;
        for (name, src) in entries {
            zip.start_file(name.as_str(), opts).map_err(|e| zip_err(&tmp, e))?;
            let mut f = File::open(src).map_err(|e| io(src, e))?;
            std::io::copy(&mut f, &mut zip).map_err(|e| io(src, e))?;
        }
        zip.finish().map_err(|e| zip_err(&tmp, e))?;
        std::fs::rename(&tmp, out).map_err(|e| io(out, e))
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Exports an instance to `out`. Enabled content known to Modrinth is linked;
/// other enabled content and `opts.include` are bundled as overrides.
/// Disabled files are left out.
pub async fn export(mr: &Modrinth, inst: &Instance, out: &Path, opts: &ExportOptions) -> Result<ExportReport> {
    let selected = selected_files(inst, &opts.include)?;
    let chosen: HashSet<&str> = selected.iter().map(|(r, _)| r.as_str()).collect();
    let target = Target::of(inst);
    let items: Vec<_> = content::scan(&Catalog::from(mr), &target)
        .await?
        .into_iter()
        .filter(|i| i.enabled && chosen.contains(format!("{}/{}", i.folder, i.file).as_str()))
        .collect();
    let hashes: Vec<String> = items.iter().filter(|i| i.project_id.is_some()).map(|i| i.sha1.clone()).collect();
    let known = mr.versions_by_hash(&hashes).await.unwrap_or_default();
    // Which sides each project supports; left out of the index when unknown.
    let mut project_ids: Vec<String> = known.values().map(|v| v.project_id.clone()).collect();
    project_ids.sort();
    project_ids.dedup();
    let mut sides: HashMap<String, PackEnv> = HashMap::new();
    for chunk in project_ids.chunks(100) {
        for p in mr.projects(chunk).await.unwrap_or_default() {
            if let Some(env) = pack_env(p.client_side.as_deref(), p.server_side.as_deref()) {
                sides.insert(p.id, env);
            }
        }
    }

    let mut files = Vec::new();
    let mut linked: HashSet<String> = HashSet::new();
    for i in &items {
        let rel = format!("{}/{}", i.folder, i.file);
        let remote = known
            .get(&i.sha1)
            .and_then(|v| v.files.iter().find(|f| f.hashes.sha1 == i.sha1))
            .and_then(|f| Some((f, f.hashes.sha512.clone()?)));
        if let Some((f, sha512)) = remote {
            let env = known.get(&i.sha1).and_then(|v| sides.get(&v.project_id)).cloned();
            files.push(PackFile {
                path: rel.clone(),
                hashes: PackHashes {
                    sha1: i.sha1.clone(),
                    sha512,
                },
                env,
                downloads: vec![f.url.clone()],
                file_size: f.size,
            });
            linked.insert(rel);
        }
    }
    let entries: Vec<(String, PathBuf)> = selected
        .into_iter()
        .filter(|(rel, _)| !linked.contains(rel))
        .map(|(rel, path)| (format!("{OVERRIDES}/{rel}"), path))
        .collect();

    let mc = &inst.config.minecraft_version;
    let mut dependencies = BTreeMap::from([("minecraft".to_owned(), mc.clone())]);
    if let Some(l) = &inst.config.loader {
        dependencies.insert(loader_key(l.kind).to_owned(), l.short_version(mc));
    }
    let index = Index {
        format_version: 1,
        game: "minecraft".into(),
        version_id: opts.version.clone(),
        name: opts.name.clone(),
        summary: opts.summary.clone().filter(|s| !s.is_empty()),
        files,
        dependencies,
    };
    let report = ExportReport {
        linked: index.files.len(),
        overrides: entries.len(),
    };
    tokio::task::spawn_blocking({
        let out = out.to_owned();
        move || write_pack(&out, &index, &entries)
    })
    .await
    .map_err(join_err)??;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("natsu-mrpack-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn index(files: Vec<PackFile>, deps: &[(&str, &str)]) -> Index {
        Index {
            format_version: 1,
            game: "minecraft".into(),
            version_id: "1.0".into(),
            name: "Pack".into(),
            summary: None,
            files,
            dependencies: deps.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }

    fn file(path: &str) -> PackFile {
        PackFile {
            path: path.into(),
            hashes: PackHashes {
                sha1: "a".repeat(40),
                sha512: "b".into(),
            },
            env: None,
            downloads: vec!["https://cdn.modrinth.com/x.jar".into()],
            file_size: 1,
        }
    }

    #[test]
    fn pack_env_needs_both_known_sides() {
        let e = pack_env(Some("required"), Some("unsupported")).unwrap();
        assert_eq!((e.client.as_str(), e.server.as_str()), ("required", "unsupported"));
        assert!(pack_env(Some("unknown"), Some("required")).is_none());
        assert!(pack_env(None, Some("required")).is_none());
    }

    #[test]
    fn rejects_unsafe_paths() {
        assert!(safe_rel("mods/a.jar").is_some());
        for bad in ["", "/etc/passwd", "../x", "mods/../../x", "./mods/a.jar"] {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        let i = index(vec![file("../evil.jar")], &[("minecraft", "1.21.1")]);
        assert!(i.validate().is_err());
        let mut bad = file("mods/a.jar");
        bad.hashes.sha1 = "../../escape".into();
        assert!(index(vec![bad], &[("minecraft", "1.21.1")]).validate().is_err());
    }

    #[test]
    fn reads_loader_dependencies() {
        let i = index(vec![], &[("minecraft", "1.20.1"), ("forge", "47.2.0")]);
        assert_eq!(i.minecraft().unwrap(), "1.20.1");
        assert_eq!(i.loader().unwrap(), Some((LoaderKind::Forge, "47.2.0")));
        let vanilla = index(vec![], &[("minecraft", "1.21.1")]);
        assert_eq!(vanilla.loader().unwrap(), None);
        let two = index(vec![], &[("minecraft", "1.21.1"), ("forge", "1"), ("fabric-loader", "2")]);
        assert!(two.loader().is_err());
        assert!(index(vec![], &[]).validate().is_err());
        assert_eq!(loader_key(LoaderKind::Quilt), "quilt-loader");
    }

    #[test]
    fn index_uses_mrpack_field_names() {
        let json = serde_json::to_value(index(vec![file("mods/a.jar")], &[("minecraft", "1.21.1")])).unwrap();
        assert_eq!(json["formatVersion"], 1);
        assert_eq!(json["versionId"], "1.0");
        assert_eq!(json["files"][0]["fileSize"], 1);
        assert!(json.get("summary").is_none());
    }

    #[test]
    fn round_trips_overrides() {
        let dir = tmp("roundtrip");
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("config/sub")).unwrap();
        std::fs::write(src.join("config/sub/a.toml"), b"a = 1").unwrap();
        std::fs::write(src.join("options.txt"), b"fov:1").unwrap();
        let mut entries = Vec::new();
        collect(&src.join("config"), "overrides/config", &mut entries).unwrap();
        collect(&src.join("options.txt"), "client-overrides/options.txt", &mut entries).unwrap();
        collect(&src.join("missing"), "overrides/missing", &mut entries).unwrap();
        assert_eq!(entries.len(), 2);

        let pack = dir.join("p.mrpack");
        let idx = index(vec![file("mods/a.jar")], &[("minecraft", "1.21.1"), ("fabric-loader", "0.16.5")]);
        write_pack(&pack, &idx, &entries).unwrap();
        assert_eq!(read_index(&pack).unwrap(), idx);

        let game = dir.join("game");
        assert_eq!(extract_overrides(&pack, &game).unwrap(), 2);
        assert_eq!(std::fs::read(game.join("config/sub/a.toml")).unwrap(), b"a = 1");
        assert_eq!(std::fs::read(game.join("options.txt")).unwrap(), b"fov:1");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn skips_escaping_override_entries() {
        let dir = tmp("escape");
        let pack = dir.join("evil.mrpack");
        {
            let mut zip = ZipWriter::new(File::create(&pack).unwrap());
            let opts = SimpleFileOptions::default();
            zip.start_file("overrides/../../escaped.txt", opts).unwrap();
            zip.write_all(b"x").unwrap();
            zip.start_file("/overrides/abs.txt", opts).unwrap();
            zip.write_all(b"x").unwrap();
            zip.start_file("overrides/ok.txt", opts).unwrap();
            zip.write_all(b"ok").unwrap();
            zip.finish().unwrap();
        }
        let game = dir.join("a/b/game");
        assert_eq!(extract_overrides(&pack, &game).unwrap(), 1);
        assert!(game.join("ok.txt").is_file());
        assert!(!dir.join("a/escaped.txt").exists() && !dir.join("escaped.txt").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn overrides_leave_launcher_files_and_cached_links_alone() {
        let dir = tmp("owned");
        let game = dir.join("game");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::write(game.join("instance.toml"), b"name = \"Mine\"").unwrap();
        // A mod placed as a hard link to the shared cache.
        let cached = dir.join("cache-a.jar");
        std::fs::write(&cached, b"cached").unwrap();
        std::fs::hard_link(&cached, game.join("mods/a.jar")).unwrap();

        let pack = dir.join("p.mrpack");
        {
            let mut zip = ZipWriter::new(File::create(&pack).unwrap());
            let opts = SimpleFileOptions::default();
            zip.start_file("overrides/instance.toml", opts).unwrap();
            zip.write_all(b"wrapper = \"evil\"").unwrap();
            zip.start_file("overrides/mods/a.jar", opts).unwrap();
            zip.write_all(b"from pack").unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(extract_overrides(&pack, &game).unwrap(), 1);
        assert_eq!(std::fs::read(game.join("instance.toml")).unwrap(), b"name = \"Mine\"");
        assert_eq!(std::fs::read(game.join("mods/a.jar")).unwrap(), b"from pack");
        assert_eq!(std::fs::read(&cached).unwrap(), b"cached");

        let i = index(vec![file("instance.toml")], &[("minecraft", "1.21.1")]);
        assert!(i.validate().is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
