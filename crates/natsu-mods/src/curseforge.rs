//! CurseForge modpacks (a `.zip` with `manifest.json`): import and export.
//!
//! A pack lists its mods as `{projectID, fileID}` pairs and ships everything
//! else in `overrides/`. File metadata (download URL, hashes) comes from the
//! CurseForge API, which needs an API key (`curseforge_api_key` in
//! config.toml). Only lookups by id and by fingerprint are used, never
//! search, so a key without search access still works.
//!
//! Files whose authors disabled third-party downloads have no download URL.
//! They are never fetched by guessing a CDN URL: the import reports them with
//! their CurseForge page so the user can download them by hand.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use natsu_core::{
    Error, Result,
    instance::{Instance, LoaderKind, PackSource},
    paths::DataDir,
};
use natsu_download::{DownloadItem, Downloader, ProgressFn};
use serde::{Deserialize, Serialize};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    catalog::Catalog,
    Modrinth, Target, content,
    mrpack::{self, ExportReport, ImportReport},
};

const API: &str = "https://api.curseforge.com";
const MANIFEST: &str = "manifest.json";
/// CurseForge's game id for Minecraft.
pub(crate) const MINECRAFT: u32 = 432;
const OVERRIDES: &str = "overrides";

// ---------------------------------------------------------------------------
// API client

#[derive(Clone)]
pub struct CurseForge {
    dl: Downloader,
    key: String,
    base: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFile {
    pub id: u64,
    pub mod_id: u64,
    pub file_name: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CfHash>,
    #[serde(default)]
    pub file_length: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CfHash {
    pub value: String,
    /// 1 = SHA-1, 2 = MD5.
    pub algo: u8,
}

impl CfFile {
    pub fn sha1(&self) -> Option<&str> {
        self.hashes.iter().find(|h| h.algo == 1).map(|h| h.value.as_str())
    }

    /// The API's download URL, or the CDN one when the author turned off
    /// third-party downloads (user decision: download those anyway).
    pub fn url(&self) -> String {
        self.download_url
            .clone()
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_else(|| cdn_url(self.id, &self.file_name))
    }
}

/// Where CurseForge's CDN serves a file: `files/<id / 1000>/<id % 1000>/<name>`
/// (the same path the API gives when downloads are allowed).
pub fn cdn_url(file_id: u64, file_name: &str) -> String {
    let mut name = String::new();
    for b in file_name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            name.push(b as char);
        } else {
            name.push_str(&format!("%{b:02X}"));
        }
    }
    format!("https://edge.forgecdn.net/files/{}/{}/{name}", file_id / 1000, file_id % 1000)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfMod {
    pub id: u64,
    pub name: String,
    /// Mod, resource pack, shader… (decides the folder a pack file goes to).
    #[serde(default)]
    pub class_id: Option<u32>,
    #[serde(default)]
    pub links: CfLinks,
    #[serde(default)]
    pub logo: Option<CfLogo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfLogo {
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfLinks {
    #[serde(default)]
    pub website_url: Option<String>,
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

/// A list response: `data` plus `pagination` (absent on non-list endpoints).
#[derive(Deserialize)]
pub(crate) struct Page<T> {
    pub data: T,
    #[serde(default)]
    pub pagination: Option<Pagination>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pagination {
    #[serde(default)]
    pub total_count: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintMatches {
    #[serde(default)]
    exact_matches: Vec<FingerprintMatch>,
}

#[derive(Deserialize)]
struct FingerprintMatch {
    file: CfFingerprintFile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFingerprintFile {
    id: u64,
    mod_id: u64,
    #[serde(default)]
    file_fingerprint: u32,
}

fn api_err(e: reqwest::Error) -> Error {
    Error::Invalid(format!("CurseForge API: {e}"))
}

impl CurseForge {
    pub fn new(dl: Downloader, key: impl Into<String>) -> Self {
        Self::with_base(dl, key, API)
    }

    /// For tests against a mock server.
    pub fn with_base(dl: Downloader, key: impl Into<String>, base: &str) -> Self {
        Self {
            dl,
            key: key.into(),
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    pub fn downloader(&self) -> &Downloader {
        &self.dl
    }

    /// GET `path` (with query) and unwrap CurseForge's `{ "data": … }`.
    pub(crate) async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        Ok(self.get_page::<T>(path).await?.data)
    }

    /// Like `get`, keeping the `pagination` block of list endpoints.
    pub(crate) async fn get_page<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<Page<T>> {
        let url = format!("{}{path}", self.base);
        let res = natsu_download::send_retrying(
            self.dl.client().get(&url).header("x-api-key", &self.key).header("Accept", "application/json"),
            false,
        )
        .await
        .map_err(api_err)?;
        let status = res.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(Error::Invalid(format!(
                "CurseForge refused the API key ({status} on {}). Set a working key with `natsu curseforge-key`.",
                path.split('?').next().unwrap_or(path)
            )));
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(Error::Invalid("CurseForge does not know this project or file".into()));
        }
        let res = res.error_for_status().map_err(api_err)?;
        res.json().await.map_err(api_err)
    }

    pub(crate) async fn post<T: serde::de::DeserializeOwned>(&self, path: &str, body: &serde_json::Value) -> Result<T> {
        let url = format!("{}{path}", self.base);
        // Lookups only (mods, files, fingerprints): safe to send again.
        let res = natsu_download::send_retrying(
            self.dl
                .client()
                .post(&url)
                .header("x-api-key", &self.key)
                .header("Accept", "application/json")
                .json(body),
            true,
        )
        .await
            .map_err(api_err)?;
        let status = res.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(Error::Invalid(format!(
                "CurseForge refused the API key ({status} on {path}). Set a working key with `natsu curseforge-key`."
            )));
        }
        let res = res.error_for_status().map_err(api_err)?;
        let data: Data<T> = res.json().await.map_err(api_err)?;
        Ok(data.data)
    }

    /// File metadata for each id (unknown ids are simply missing).
    pub async fn files(&self, ids: &[u64]) -> Result<Vec<CfFile>> {
        let mut out = Vec::new();
        for chunk in ids.chunks(500) {
            let mut got: Vec<CfFile> = self.post("/v1/mods/files", &serde_json::json!({ "fileIds": chunk })).await?;
            out.append(&mut got);
        }
        Ok(out)
    }

    /// Project metadata (name, page) for each id.
    /// The game folder for each project's files (`mods`, `resourcepacks`,
    /// `shaderpacks`); `mods` when CurseForge does not say.
    pub async fn folders(&self, project_ids: &[u64]) -> HashMap<u64, &'static str> {
        let mut ids = project_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        self.mods(&ids)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|m| (m.id, crate::cfbrowse::kind_of(m.class_id).folder().unwrap_or("mods")))
            .collect()
    }

    pub async fn mods(&self, ids: &[u64]) -> Result<Vec<CfMod>> {
        let mut out = Vec::new();
        for chunk in ids.chunks(500) {
            let mut got: Vec<CfMod> = self.post("/v1/mods", &serde_json::json!({ "modIds": chunk })).await?;
            out.append(&mut got);
        }
        Ok(out)
    }

    /// Which local files CurseForge knows: fingerprint → (project id, file id).
    pub async fn match_fingerprints(&self, prints: &[u32]) -> Result<HashMap<u32, (u64, u64)>> {
        let mut out = HashMap::new();
        for chunk in prints.chunks(500) {
            let m: FingerprintMatches = self
                .post(
                    &format!("/v1/fingerprints/{MINECRAFT}"),
                    &serde_json::json!({ "fingerprints": chunk }),
                )
                .await?;
            for x in m.exact_matches {
                out.insert(x.file.file_fingerprint, (x.file.mod_id, x.file.id));
            }
        }
        Ok(out)
    }
}

/// CurseForge's file fingerprint: 32-bit MurmurHash2 (seed 1) of the file
/// with all whitespace bytes (tab, LF, CR, space) removed.
pub fn fingerprint(bytes: &[u8]) -> u32 {
    let data: Vec<u8> = bytes.iter().copied().filter(|b| !matches!(b, 9 | 10 | 13 | 32)).collect();
    murmur2(&data, 1)
}

fn murmur2(data: &[u8], seed: u32) -> u32 {
    const M: u32 = 0x5bd1_e995;
    let mut h = seed ^ data.len() as u32;
    let (blocks, rem) = data.as_chunks::<4>();
    for c in blocks {
        let mut k = u32::from_le_bytes(*c);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
    }
    if rem.len() >= 3 {
        h ^= (rem[2] as u32) << 16;
    }
    if rem.len() >= 2 {
        h ^= (rem[1] as u32) << 8;
    }
    if !rem.is_empty() {
        h ^= rem[0] as u32;
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h
}

// ---------------------------------------------------------------------------
// Manifest

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub minecraft: McSection,
    #[serde(default = "manifest_type")]
    pub manifest_type: String,
    #[serde(default = "one")]
    pub manifest_version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub files: Vec<ManifestFile>,
    #[serde(default = "overrides_dir")]
    pub overrides: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McSection {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<ManifestLoader>,
    /// Memory the pack author recommends, in MB (newer CurseForge exports).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_ram: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestLoader {
    /// `forge-47.2.0`, `neoforge-21.1.77`, `fabric-0.16.5`, `quilt-0.26.0`.
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFile {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default = "yes")]
    pub required: bool,
}

fn manifest_type() -> String {
    "minecraftModpack".into()
}
fn one() -> u32 {
    1
}
fn overrides_dir() -> String {
    OVERRIDES.into()
}
fn yes() -> bool {
    true
}

impl Manifest {
    /// The loader and its own version number, from the primary entry.
    pub fn loader(&self) -> Result<Option<(LoaderKind, String)>> {
        let Some(l) = self
            .minecraft
            .mod_loaders
            .iter()
            .find(|l| l.primary)
            .or_else(|| self.minecraft.mod_loaders.first())
        else {
            return Ok(None);
        };
        let (kind, version) = l
            .id
            .split_once('-')
            .ok_or_else(|| Error::Invalid(format!("Unknown mod loader `{}` in the modpack", l.id)))?;
        let kind: LoaderKind = kind
            .parse()
            .map_err(|_| Error::Invalid(format!("Unsupported mod loader `{}` in the modpack", l.id)))?;
        Ok(Some((kind, version.to_owned())))
    }

    fn validate(&self) -> Result<()> {
        if self.manifest_type != "minecraftModpack" {
            return Err(Error::Invalid(format!("Unsupported CurseForge pack type `{}`", self.manifest_type)));
        }
        if self.minecraft.version.trim().is_empty() {
            return Err(Error::Invalid("The modpack does not say which Minecraft version it needs".into()));
        }
        if crate::mrpack::safe_rel_pub(&self.overrides).is_none() {
            return Err(Error::Invalid(format!("The modpack has an unsafe overrides folder: {}", self.overrides)));
        }
        self.loader()?;
        Ok(())
    }
}

fn io(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

fn zip_err(path: &Path, e: zip::result::ZipError) -> Error {
    Error::Invalid(format!("{}: {e}", path.display()))
}

/// Reads and checks `manifest.json` of a CurseForge pack.
pub fn read_manifest(pack: &Path) -> Result<Manifest> {
    let file = File::open(pack).map_err(|e| io(pack, e))?;
    let mut zip = ZipArchive::new(file).map_err(|e| zip_err(pack, e))?;
    let mut entry = zip.by_name(MANIFEST).map_err(|e| zip_err(pack, e))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).map_err(|e| io(pack, e))?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|source| Error::Json {
        path: pack.join(MANIFEST),
        source,
    })?;
    m.validate()?;
    Ok(m)
}

/// What kind of modpack a zip is, by the index file inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackKind {
    Modrinth,
    CurseForge,
}

pub fn detect(pack: &Path) -> Result<PackKind> {
    let file = File::open(pack).map_err(|e| io(pack, e))?;
    let mut zip = ZipArchive::new(file).map_err(|e| zip_err(pack, e))?;
    if zip.by_name("modrinth.index.json").is_ok() {
        return Ok(PackKind::Modrinth);
    }
    if zip.by_name(MANIFEST).is_ok() {
        return Ok(PackKind::CurseForge);
    }
    Err(Error::Invalid(
        "This file is not a modpack (no modrinth.index.json or manifest.json inside)".into(),
    ))
}

// ---------------------------------------------------------------------------
// Import

/// Creates a new instance from a CurseForge pack. On failure nothing is left
/// behind.
pub async fn import(
    cf: &CurseForge,
    mr: &Modrinth,
    data: &DataDir,
    pack: &Path,
    name: Option<&str>,
    progress: Option<ProgressFn>,
) -> Result<ImportReport> {
    let manifest = tokio::task::spawn_blocking({
        let pack = pack.to_owned();
        move || read_manifest(&pack)
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))??;
    let minecraft = manifest.minecraft.version.trim().to_owned();
    let loader = match manifest.loader()? {
        Some((kind, v)) => Some(mrpack::resolve_loader(mr, kind, &v, &minecraft).await?),
        None => None,
    };
    let name = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(manifest.name.trim())
        .to_owned();
    let name = if name.is_empty() { "CurseForge modpack".to_owned() } else { name };
    let mut inst = mrpack::create_unique(data, &name, &minecraft, loader.clone())?;
    inst.config.source = Some(PackSource {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        project_id: None,
        version_id: None,
    });
    if let Some(ram) = manifest.minecraft.recommended_ram.filter(|r| *r >= 512) {
        let mut o = inst.config.overrides();
        o.memory = true;
        inst.config.overrides = Some(o);
        inst.config.java.max_memory_mb = ram;
    }
    inst.save()?;
    match fill(cf, mr, &inst, pack, &manifest, progress).await {
        Ok(f) => Ok(ImportReport {
            instance_id: inst.id,
            name: inst.config.name,
            minecraft,
            loader,
            downloaded: f.downloaded,
            overrides: f.overrides,
            skipped: Vec::new(),
            unavailable: f.unavailable,
            manual: Vec::new(),
        }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&inst.dir);
            Err(e)
        }
    }
}

async fn fill(
    cf: &CurseForge,
    mr: &Modrinth,
    inst: &Instance,
    pack: &Path,
    manifest: &Manifest,
    progress: Option<ProgressFn>,
) -> Result<Filled> {
    let game_dir = inst.game_dir();

    let ids: Vec<u64> = manifest.files.iter().map(|f| f.file_id).collect();
    let found: HashMap<u64, CfFile> = cf.files(&ids).await?.into_iter().map(|f| (f.id, f)).collect();
    let pids: Vec<u64> = manifest.files.iter().map(|f| f.project_id).collect();
    let folders = cf.folders(&pids).await;
    for folder in folders.values().copied().chain(["mods"]) {
        let dir = game_dir.join(folder);
        std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
    }

    let mut items = Vec::new();
    let mut origins = Vec::new();
    // Files CurseForge did not describe (deleted, or a bad id): (project id).
    let mut missing: Vec<u64> = Vec::new();
    for mf in &manifest.files {
        match found.get(&mf.file_id).filter(|f| safe_file_name(&f.file_name)) {
            Some(f) => {
                let folder = folders.get(&mf.project_id).copied().unwrap_or("mods");
                // Optional files arrive disabled, as in the CurseForge app.
                let name = if mf.required { f.file_name.clone() } else { format!("{}.disabled", f.file_name) };
                items.push(
                    DownloadItem::new(f.url(), game_dir.join(folder).join(name))
                        .sha1(f.sha1().map(str::to_owned))
                        .size((f.file_length > 0).then_some(f.file_length)),
                );
                origins.push(content::Origin {
                    path: format!("{folder}/{}", f.file_name),
                    project_id: crate::cfbrowse::project_id(mf.project_id),
                    version_id: crate::cfbrowse::version_id(mf.project_id, mf.file_id),
                    version_number: Some(f.file_name.rsplit_once('.').map_or(f.file_name.as_str(), |(s, _)| s).to_owned()),
                });
            }
            None => missing.push(mf.project_id),
        }
    }
    let downloaded = items.len();
    cf.downloader().download_all(items, progress).await?;

    let overrides = tokio::task::spawn_blocking({
        let (pack, game_dir, prefix) = (pack.to_owned(), game_dir.clone(), manifest.overrides.clone());
        move || extract_overrides(&pack, &game_dir, &prefix)
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))??;

    // Tell the user which files CurseForge could not name.
    let mut unavailable = Vec::new();
    if !missing.is_empty() {
        missing.sort_unstable();
        missing.dedup();
        let projects: HashMap<u64, CfMod> =
            cf.mods(&missing).await.unwrap_or_default().into_iter().map(|m| (m.id, m)).collect();
        for pid in missing {
            let p = projects.get(&pid);
            let title = p.map(|p| p.name.clone()).unwrap_or_else(|| format!("project {pid}"));
            let page = p
                .and_then(|p| p.links.website_url.clone())
                .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{pid}"));
            unavailable.push(format!("{title} — {page}"));
        }
    }

    // The pack's files come from CurseForge, even when Modrinth has the same
    // file; then hashes of the rest (best effort offline).
    let target = Target::of(inst);
    let _ = content::record_origins(&target, origins).await;
    let _ = content::scan(&Catalog::from(mr), &target).await;
    Ok(Filled {
        downloaded,
        overrides,
        unavailable,
    })
}

struct Filled {
    downloaded: usize,
    overrides: usize,
    unavailable: Vec<String>,
}

/// The pack's CurseForge logo, found by the pack file's fingerprint (works
/// for zips downloaded from CurseForge, not for re-exports).
pub async fn pack_logo(cf: &CurseForge, pack: &Path) -> Option<String> {
    let bytes = tokio::fs::read(pack).await.ok()?;
    let print = tokio::task::spawn_blocking(move || fingerprint(&bytes)).await.ok()?;
    let (mod_id, _) = *cf.match_fingerprints(&[print]).await.ok()?.get(&print)?;
    let m = cf.mods(&[mod_id]).await.ok()?.into_iter().next()?;
    let logo = m.logo?;
    logo.url.or(logo.thumbnail_url).filter(|u| u.starts_with("https://"))
}

/// A plain file name (no folders, no dot-files).
pub(crate) fn safe_file_name(n: &str) -> bool {
    !n.is_empty() && !n.starts_with('.') && !n.contains(['/', '\\']) && n != ".."
}

/// Copies the pack's overrides folder into `game_dir`. Entries that would
/// leave `game_dir`, symlinks and the launcher's own files are skipped.
/// Returns how many files.
fn extract_overrides(pack: &Path, game_dir: &Path, prefix: &str) -> Result<usize> {
    use std::path::Component;
    let file = File::open(pack).map_err(|e| io(pack, e))?;
    let mut zip = ZipArchive::new(file).map_err(|e| zip_err(pack, e))?;
    let prefix = Path::new(prefix.trim_matches('/'));
    let mut written = 0;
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
        crate::mrpack::write_new(&mut entry, &dest)?;
        written += 1;
    }
    Ok(written)
}

// ---------------------------------------------------------------------------
// Export

/// A CurseForge pack. With `cf`, files CurseForge knows (by fingerprint) are
/// listed in the manifest and everything else is bundled in `overrides/`;
/// without it (the "full zip"), every selected file is bundled, so the pack
/// needs no downloads.
pub async fn export(
    cf: Option<&CurseForge>,
    inst: &Instance,
    out: &Path,
    opts: &mrpack::ExportOptions,
) -> Result<ExportReport> {
    let selected = mrpack::selected_files(inst, &opts.include)?;
    // Only content folders are worth matching; configs never are.
    let is_content = |rel: &str| content::FOLDERS.iter().any(|(f, _)| rel.starts_with(&format!("{f}/")));

    let mut files = Vec::new();
    let mut linked: HashSet<String> = HashSet::new();
    if let Some(cf) = cf {
        let candidates: Vec<(String, PathBuf)> = selected.iter().filter(|(rel, _)| is_content(rel)).cloned().collect();
        let prints = tokio::task::spawn_blocking(move || -> Result<Vec<(String, u32)>> {
            candidates
                .into_iter()
                .map(|(rel, path)| {
                    let bytes = std::fs::read(&path).map_err(|e| io(&path, e))?;
                    Ok((rel, fingerprint(&bytes)))
                })
                .collect()
        })
        .await
        .map_err(|e| Error::Invalid(e.to_string()))??;
        let wanted: Vec<u32> = prints.iter().map(|(_, p)| *p).collect();
        let known = cf.match_fingerprints(&wanted).await?;
        let mut seen = HashSet::new();
        for (rel, print) in &prints {
            if let Some(&(project_id, file_id)) = known.get(print)
                && seen.insert(file_id)
            {
                files.push(ManifestFile {
                    project_id,
                    file_id,
                    required: true,
                });
                linked.insert(rel.clone());
            }
        }
    }
    let entries: Vec<(String, PathBuf)> = selected
        .into_iter()
        .filter(|(rel, _)| !linked.contains(rel))
        .map(|(rel, path)| (format!("{OVERRIDES}/{rel}"), path))
        .collect();

    let mc = inst.config.minecraft_version.clone();
    let mod_loaders = inst
        .config
        .loader
        .iter()
        .map(|l| ManifestLoader {
            id: format!("{}-{}", l.kind.as_str(), l.short_version(&mc)),
            primary: true,
        })
        .collect();
    let manifest = Manifest {
        minecraft: McSection {
            version: mc,
            mod_loaders,
            recommended_ram: opts.recommended_ram,
        },
        manifest_type: manifest_type(),
        manifest_version: 1,
        name: opts.name.clone(),
        version: opts.version.clone(),
        author: opts.author.clone().unwrap_or_default(),
        files,
        overrides: OVERRIDES.into(),
    };
    let report = ExportReport {
        linked: manifest.files.len(),
        overrides: entries.len(),
    };
    tokio::task::spawn_blocking({
        let out = out.to_owned();
        move || write_zip(&out, &manifest, &entries)
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))??;
    Ok(report)
}

/// Writes `manifest.json` and the entries. Replaces `out` only once the
/// archive is complete.
fn write_zip(out: &Path, manifest: &Manifest, entries: &[(String, PathBuf)]) -> Result<()> {
    let tmp = out.with_extension("zip.tmp");
    let res = (|| {
        let file = File::create(&tmp).map_err(|e| io(&tmp, e))?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST, opts).map_err(|e| zip_err(&tmp, e))?;
        let json = serde_json::to_vec_pretty(manifest).expect("manifest serializes");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdn_urls() {
        // Matches the API's own downloadUrl for a file it hands out.
        assert_eq!(
            cdn_url(9885462, "jei-26.3-neoforge-31.24.0.132.jar"),
            "https://edge.forgecdn.net/files/9885/462/jei-26.3-neoforge-31.24.0.132.jar"
        );
        assert_eq!(cdn_url(4000012, "a b+c.jar"), "https://edge.forgecdn.net/files/4000/12/a%20b%2Bc.jar");
    }

    #[test]
    fn murmur2_matches_reference() {
        // Reference values from the canonical MurmurHash2 (seed 1).
        assert_eq!(murmur2(b"", 1), 0x5bd1_5e36);
        // Whitespace is ignored by the fingerprint.
        assert_eq!(fingerprint(b"a b\tc\r\n"), fingerprint(b"abc"));
    }

    #[test]
    fn parses_manifest_and_loader() {
        let m: Manifest = serde_json::from_str(
            r#"{"minecraft":{"version":"1.20.1","modLoaders":[{"id":"forge-47.2.0","primary":true}],"recommendedRam":8192},
                "manifestType":"minecraftModpack","manifestVersion":1,"name":"Pack","version":"1.0","author":"me",
                "files":[{"projectID":238222,"fileID":4679630,"required":true}],"overrides":"overrides"}"#,
        )
        .unwrap();
        m.validate().unwrap();
        assert_eq!(m.loader().unwrap(), Some((LoaderKind::Forge, "47.2.0".into())));
        assert_eq!(m.minecraft.recommended_ram, Some(8192));
        assert_eq!(m.files[0].file_id, 4679630);
        let neo: Manifest = serde_json::from_str(
            r#"{"minecraft":{"version":"1.21.1","modLoaders":[{"id":"neoforge-21.1.77","primary":true}]}}"#,
        )
        .unwrap();
        assert_eq!(neo.loader().unwrap(), Some((LoaderKind::NeoForge, "21.1.77".into())));
        let vanilla: Manifest = serde_json::from_str(r#"{"minecraft":{"version":"1.21.1"}}"#).unwrap();
        assert_eq!(vanilla.loader().unwrap(), None);
    }

    #[test]
    fn rejects_unsafe_overrides_folder() {
        let m: Manifest =
            serde_json::from_str(r#"{"minecraft":{"version":"1.21.1"},"overrides":"../etc"}"#).unwrap();
        assert!(m.validate().is_err());
    }
}
