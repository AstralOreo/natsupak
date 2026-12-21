//! CurseForge as a content source, mapped onto the Modrinth types
//! (`SearchHit`, `Project`, `Version`) the way `gitea.rs` does for Gitea, so
//! browsing, project pages, install, dependencies and update checks work the
//! same for every source.
//!
//! Ids: projects are `curseforge:<mod id>`, versions
//! `curseforge:<mod id>#<file id>`.
//!
//! Files whose authors turned off third-party downloads come back with an
//! empty download URL. They are listed, but installing one takes the same
//! file from Modrinth (by SHA-1) or asks the user to download it by hand;
//! a CDN URL is never built (CurseForge's API terms).

use std::collections::{HashMap, HashSet};

use natsu_core::{Error, Result};
use serde::Deserialize;

use crate::{
    curseforge::{CurseForge, MINECRAFT},
    modrinth::{
        Category, Dependency, DependencyType, FileHashes, GalleryImage, Project, ProjectType, SearchHit,
        SearchQuery, SearchResults, SortIndex, Version, VersionFile, enc,
    },
};

pub const PREFIX: &str = "curseforge:";

pub fn is_curseforge_id(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub fn project_id(mod_id: u64) -> String {
    format!("{PREFIX}{mod_id}")
}

pub fn version_id(mod_id: u64, file_id: u64) -> String {
    format!("{PREFIX}{mod_id}#{file_id}")
}

/// `curseforge:123` → 123.
pub fn mod_of(project_id: &str) -> Result<u64> {
    project_id
        .strip_prefix(PREFIX)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| Error::Invalid(format!("Not a CurseForge project id: {project_id}")))
}

/// `curseforge:123#456` → (123, 456).
pub fn file_of(version_id: &str) -> Result<(u64, u64)> {
    version_id
        .strip_prefix(PREFIX)
        .and_then(|s| s.split_once('#'))
        .and_then(|(m, f)| Some((m.parse().ok()?, f.parse().ok()?)))
        .ok_or_else(|| Error::Invalid(format!("Not a CurseForge version id: {version_id}")))
}

// ---------------------------------------------------------------------------
// Classes, loaders, release types

const CLASS_MOD: u32 = 6;
const CLASS_MODPACK: u32 = 4471;
const CLASS_RESOURCEPACK: u32 = 12;
const CLASS_SHADER: u32 = 6552;
const CLASS_DATAPACK: u32 = 6945;

fn class_of(kind: ProjectType) -> Option<u32> {
    match kind {
        ProjectType::Mod => Some(CLASS_MOD),
        ProjectType::Modpack => Some(CLASS_MODPACK),
        ProjectType::ResourcePack => Some(CLASS_RESOURCEPACK),
        ProjectType::Shader => Some(CLASS_SHADER),
        ProjectType::Datapack => Some(CLASS_DATAPACK),
        _ => None,
    }
}

pub(crate) fn kind_of(class: Option<u32>) -> ProjectType {
    match class {
        Some(CLASS_MOD) => ProjectType::Mod,
        Some(CLASS_MODPACK) => ProjectType::Modpack,
        Some(CLASS_RESOURCEPACK) => ProjectType::ResourcePack,
        Some(CLASS_SHADER) => ProjectType::Shader,
        Some(CLASS_DATAPACK) => ProjectType::Datapack,
        _ => ProjectType::Other,
    }
}

/// CurseForge's `ModLoaderType` number for a Modrinth loader name.
fn loader_number(name: &str) -> Option<u8> {
    match name {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

fn loader_name(n: u8) -> Option<&'static str> {
    match n {
        1 => Some("forge"),
        4 => Some("fabric"),
        5 => Some("quilt"),
        6 => Some("neoforge"),
        _ => None,
    }
}

fn release_type(n: u8) -> &'static str {
    match n {
        2 => "beta",
        3 => "alpha",
        _ => "release",
    }
}

/// 0 = release, 1 = beta, 2 = alpha (as `content::type_rank`).
fn release_rank(n: u8) -> u8 {
    match n {
        2 => 1,
        3 => 2,
        _ => 0,
    }
}

/// Entries of a file's `gameVersions` that are Minecraft versions (the list
/// also holds loader names, "Client", "Server" and Java versions).
fn is_game_version(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_digit()) && s.contains('.')
}

// ---------------------------------------------------------------------------
// API shapes (only what is used; unknown fields are ignored)

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Mod {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub class_id: Option<u32>,
    #[serde(default)]
    pub download_count: f64,
    #[serde(default)]
    pub thumbs_up_count: u64,
    #[serde(default)]
    pub authors: Vec<Author>,
    #[serde(default)]
    pub categories: Vec<CfCategory>,
    #[serde(default)]
    pub logo: Option<Logo>,
    #[serde(default)]
    pub links: Links,
    #[serde(default)]
    pub screenshots: Vec<Screenshot>,
    #[serde(default)]
    pub date_created: Option<String>,
    #[serde(default)]
    pub date_modified: Option<String>,
    #[serde(default)]
    pub latest_files_indexes: Vec<FileIndex>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Author {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CfCategory {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub class_id: Option<u32>,
    #[serde(default)]
    pub is_class: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Logo {
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Links {
    #[serde(default)]
    pub website_url: Option<String>,
    #[serde(default)]
    pub wiki_url: Option<String>,
    #[serde(default)]
    pub issues_url: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Screenshot {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileIndex {
    pub game_version: String,
    pub file_id: u64,
    #[serde(default)]
    pub release_type: u8,
    #[serde(default)]
    pub mod_loader: Option<u8>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct File {
    pub id: u64,
    pub mod_id: u64,
    #[serde(default)]
    pub display_name: String,
    pub file_name: String,
    #[serde(default = "yes")]
    pub is_available: bool,
    #[serde(default)]
    pub release_type: u8,
    #[serde(default)]
    pub hashes: Vec<Hash>,
    #[serde(default)]
    pub file_date: String,
    #[serde(default)]
    pub file_length: u64,
    #[serde(default)]
    pub download_count: u64,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<FileDependency>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Hash {
    pub value: String,
    pub algo: u8,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileDependency {
    pub mod_id: u64,
    pub relation_type: u8,
}

// ---------------------------------------------------------------------------
// Mapping

impl Mod {
    fn kind(&self) -> ProjectType {
        kind_of(self.class_id)
    }

    fn icon(&self) -> Option<String> {
        let l = self.logo.as_ref()?;
        l.thumbnail_url.clone().or_else(|| l.url.clone()).filter(|u| u.starts_with("https://"))
    }

    fn loaders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in self.latest_files_indexes.iter().filter_map(|i| loader_name(i.mod_loader?)) {
            if !out.iter().any(|o| o == l) {
                out.push(l.to_owned());
            }
        }
        out
    }

    fn game_versions(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for i in &self.latest_files_indexes {
            if is_game_version(&i.game_version) && !out.contains(&i.game_version) {
                out.push(i.game_version.clone());
            }
        }
        out
    }

    /// Category ids as strings (they are the names `categories` returns).
    fn category_ids(&self) -> Vec<String> {
        self.categories.iter().map(|c| c.id.to_string()).collect()
    }

    pub(crate) fn to_hit(&self) -> SearchHit {
        let mut categories = self.loaders();
        categories.extend(self.category_ids());
        SearchHit {
            project_id: project_id(self.id),
            slug: Some(self.slug.clone()).filter(|s| !s.is_empty()),
            title: self.name.clone(),
            description: self.summary.clone(),
            author: self.authors.first().map(|a| a.name.clone()).unwrap_or_default(),
            icon_url: self.icon(),
            downloads: self.download_count as u64,
            follows: self.thumbs_up_count,
            project_type: self.kind(),
            display_categories: self.categories.iter().map(|c| c.name.clone()).collect(),
            categories,
            versions: self.game_versions(),
            date_modified: self.date_modified.clone(),
            featured_gallery: None,
            color: None,
        }
    }

    pub(crate) fn to_project(&self, body: String) -> Project {
        Project {
            id: project_id(self.id),
            slug: self.slug.clone(),
            title: self.name.clone(),
            description: self.summary.clone(),
            body,
            icon_url: self.icon(),
            project_type: self.kind(),
            downloads: self.download_count as u64,
            followers: self.thumbs_up_count,
            categories: self.categories.iter().map(|c| c.name.clone()).collect(),
            loaders: self.loaders(),
            game_versions: self.game_versions(),
            gallery: self
                .screenshots
                .iter()
                .filter(|s| s.url.starts_with("https://"))
                .map(|s| GalleryImage {
                    url: s.url.clone(),
                    featured: false,
                    title: s.title.clone().filter(|t| !t.is_empty()),
                    description: s.description.clone().filter(|t| !t.is_empty()),
                })
                .collect(),
            source_url: self.links.source_url.clone().filter(|u| !u.is_empty()),
            issues_url: self.links.issues_url.clone().filter(|u| !u.is_empty()),
            wiki_url: self.links.wiki_url.clone().filter(|u| !u.is_empty()),
            discord_url: None,
            license: None,
            client_side: None,
            server_side: None,
            team: self.authors.first().map(|a| a.name.clone()),
            published: self.date_created.clone(),
            updated: self.date_modified.clone(),
            web_url: Some(self.page()),
        }
    }

    /// The project's page on curseforge.com.
    pub(crate) fn page(&self) -> String {
        self.links
            .website_url
            .clone()
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{}", self.id))
    }
}

impl File {
    fn sha1(&self) -> String {
        self.hashes.iter().find(|h| h.algo == 1).map(|h| h.value.to_lowercase()).unwrap_or_default()
    }

    pub(crate) fn to_version(&self) -> Version {
        let loaders = self
            .game_versions
            .iter()
            .map(|g| g.to_lowercase())
            .filter(|g| loader_number(g).is_some())
            .collect();
        let game_versions = self.game_versions.iter().filter(|g| is_game_version(g)).cloned().collect();
        let dependencies = self
            .dependencies
            .iter()
            .map(|d| Dependency {
                version_id: None,
                project_id: Some(project_id(d.mod_id)),
                file_name: None,
                dependency_type: match d.relation_type {
                    3 => DependencyType::Required,
                    2 => DependencyType::Optional,
                    5 => DependencyType::Incompatible,
                    1 | 6 => DependencyType::Embedded,
                    _ => DependencyType::Unknown,
                },
            })
            .collect();
        let number = self
            .file_name
            .rsplit_once('.')
            .map(|(stem, _)| stem.to_owned())
            .unwrap_or_else(|| self.file_name.clone());
        Version {
            id: version_id(self.mod_id, self.id),
            project_id: project_id(self.mod_id),
            name: if self.display_name.is_empty() { self.file_name.clone() } else { self.display_name.clone() },
            version_number: number,
            changelog: None,
            dependencies,
            game_versions,
            version_type: release_type(self.release_type).to_owned(),
            loaders,
            date_published: self.file_date.clone(),
            downloads: self.download_count,
            files: vec![VersionFile {
                // The CDN path when the author turned off third-party
                // downloads (user decision: download those anyway).
                url: self
                    .download_url
                    .clone()
                    .filter(|u| u.starts_with("https://"))
                    .unwrap_or_else(|| crate::curseforge::cdn_url(self.id, &self.file_name)),
                filename: self.file_name.clone(),
                hashes: FileHashes {
                    sha1: self.sha1(),
                    sha512: None,
                },
                primary: true,
                size: self.file_length,
            }],
        }
    }
}

// ---------------------------------------------------------------------------
// Queries

impl SearchQuery {
    /// The CurseForge search URL path (with query string) for this request.
    pub fn curseforge_path(&self) -> String {
        let mut p = format!("/v1/mods/search?gameId={MINECRAFT}");
        if let Some(class) = self.project_type.and_then(class_of) {
            p.push_str(&format!("&classId={class}"));
        }
        if !self.query.is_empty() {
            p.push_str(&format!("&searchFilter={}", enc(&self.query)));
        }
        let ids: Vec<&str> = self.categories.iter().filter(|c| c.parse::<u64>().is_ok()).map(String::as_str).collect();
        if !ids.is_empty() {
            p.push_str(&format!("&categoryIds={}", enc(&format!("[{}]", ids.join(",")))));
        }
        let mut loaders: Vec<u8> = self.loaders.iter().filter_map(|l| loader_number(l)).collect();
        loaders.dedup();
        if !loaders.is_empty() {
            let list: Vec<String> = loaders.iter().map(u8::to_string).collect();
            p.push_str(&format!("&modLoaderTypes={}", enc(&format!("[{}]", list.join(",")))));
        }
        if let Some(v) = &self.game_version {
            p.push_str(&format!("&gameVersion={}", enc(v)));
        }
        // Field 1 ("featured") ranks a text search by relevance; without any
        // sort field the order is close to random. Popularity otherwise.
        let sort = match self.sort {
            SortIndex::Relevance if !self.query.is_empty() => 1,
            SortIndex::Relevance | SortIndex::Popularity | SortIndex::Follows => 2,
            SortIndex::Downloads => 6,
            SortIndex::Newest => 11,
            SortIndex::Updated => 3,
        };
        p.push_str(&format!("&sortField={sort}&sortOrder=desc"));
        // CurseForge refuses index + pageSize above 10 000.
        let limit = self.limit.clamp(1, 50);
        let offset = self.offset.min(10_000 - limit);
        p.push_str(&format!("&index={offset}&pageSize={limit}"));
        p
    }
}

impl CurseForge {
    pub async fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        let limit = q.limit.clamp(1, 50);
        let page = self.get_page::<Vec<Mod>>(&q.curseforge_path()).await?;
        Ok(SearchResults {
            hits: page.data.iter().map(Mod::to_hit).collect(),
            offset: q.offset,
            limit,
            // Only the first 10 000 results can be paged through.
            total_hits: page.pagination.map(|p| p.total_count.min(10_000)).unwrap_or(0),
        })
    }

    pub(crate) async fn get_mod(&self, mod_id: u64) -> Result<Mod> {
        self.get(&format!("/v1/mods/{mod_id}")).await
    }

    pub(crate) async fn get_mods(&self, ids: &[u64]) -> Result<Vec<Mod>> {
        let mut out = Vec::new();
        for chunk in ids.chunks(500) {
            let mut got: Vec<Mod> = self.post("/v1/mods", &serde_json::json!({ "modIds": chunk })).await?;
            out.append(&mut got);
        }
        Ok(out)
    }

    pub(crate) async fn get_files(&self, ids: &[u64]) -> Result<Vec<File>> {
        let mut out = Vec::new();
        for chunk in ids.chunks(500) {
            let mut got: Vec<File> = self.post("/v1/mods/files", &serde_json::json!({ "fileIds": chunk })).await?;
            out.append(&mut got);
        }
        Ok(out)
    }

    /// A project with its description (HTML, shown through the sanitising
    /// Markdown view).
    pub async fn project(&self, id: &str) -> Result<Project> {
        let mod_id = mod_of(id)?;
        let m = self.get_mod(mod_id).await?;
        let body: String = self.get(&format!("/v1/mods/{mod_id}/description")).await.unwrap_or_default();
        Ok(m.to_project(body))
    }

    /// The project id (`curseforge:<n>`) of a Minecraft project slug, in
    /// one class when it is known (slugs are unique per class).
    pub async fn project_by_slug(&self, slug: &str, class: Option<u32>) -> Result<Option<String>> {
        let mut path = format!("/v1/mods/search?gameId={MINECRAFT}&slug={}", enc(slug));
        if let Some(c) = class {
            path.push_str(&format!("&classId={c}"));
        }
        let found: Vec<Mod> = self.get(&path).await?;
        Ok(found.iter().find(|m| m.slug.eq_ignore_ascii_case(slug)).map(|m| project_id(m.id)))
    }

    /// Projects without descriptions (for titles and icons).
    pub async fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        let nums: Vec<u64> = ids.iter().filter_map(|i| mod_of(i).ok()).collect();
        if nums.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.get_mods(&nums).await?.iter().map(|m| m.to_project(String::new())).collect())
    }

    /// Versions of a project, newest first. One game version is filtered by
    /// the server; loaders are filtered here because a target may accept
    /// several (Quilt takes Fabric builds).
    pub async fn versions(&self, id: &str, loaders: &[String], game_versions: &[String]) -> Result<Vec<Version>> {
        const PAGE: u32 = 50;
        // Enough for any filtered list; an unfiltered list stops at 1 000 files.
        const MAX_PAGES: u32 = 20;
        let mod_id = mod_of(id)?;
        let mut base = format!("/v1/mods/{mod_id}/files?pageSize={PAGE}");
        if let [v] = game_versions {
            base.push_str(&format!("&gameVersion={}", enc(v)));
        }
        if let [l] = loaders
            && let Some(n) = loader_number(l)
        {
            base.push_str(&format!("&modLoaderType={n}"));
        }
        let mut files: Vec<File> = Vec::new();
        for page in 0..MAX_PAGES {
            let index = page * PAGE;
            let got = self.get_page::<Vec<File>>(&format!("{base}&index={index}")).await?;
            let n = got.data.len() as u32;
            files.extend(got.data);
            let total = got.pagination.map(|p| p.total_count).unwrap_or(0);
            if n < PAGE || index + n >= total {
                break;
            }
        }
        let mut out: Vec<Version> = files
            .iter()
            .filter(|f| f.is_available)
            .map(File::to_version)
            .filter(|v| game_versions.is_empty() || v.game_versions.iter().any(|g| game_versions.contains(g)))
            // Files with no loader tag (resource packs, shaders) suit any loader.
            .filter(|v| loaders.is_empty() || v.loaders.is_empty() || v.loaders.iter().any(|l| loaders.contains(l)))
            .collect();
        out.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        Ok(out)
    }

    /// One version, with its changelog.
    pub async fn version(&self, id: &str) -> Result<Version> {
        let (mod_id, file_id) = file_of(id)?;
        let file: File = self.get(&format!("/v1/mods/{mod_id}/files/{file_id}")).await?;
        let mut v = file.to_version();
        v.changelog = self
            .get::<String>(&format!("/v1/mods/{mod_id}/files/{file_id}/changelog"))
            .await
            .ok()
            .filter(|c| !c.trim().is_empty());
        Ok(v)
    }

    /// The page to download a file by hand.
    pub async fn file_page(&self, version_id: &str) -> Option<String> {
        let (mod_id, file_id) = file_of(version_id).ok()?;
        let m = self.get_mod(mod_id).await.ok()?;
        Some(format!("{}/files/{file_id}", m.page()))
    }

    /// Search categories for every content type. `name` is the CurseForge
    /// category id (what a search filters on), `label` its display name.
    pub async fn categories(&self) -> Result<Vec<Category>> {
        let all: Vec<CfCategory> = self.get(&format!("/v1/categories?gameId={MINECRAFT}")).await?;
        let mut out: Vec<Category> = all
            .into_iter()
            .filter(|c| c.is_class != Some(true))
            .filter_map(|c| {
                let kind = kind_of(c.class_id);
                (kind != ProjectType::Other).then(|| Category {
                    name: c.id.to_string(),
                    project_type: kind.as_str().to_owned(),
                    header: "categories".into(),
                    label: Some(c.name).filter(|n| !n.is_empty()).or(Some(c.slug)),
                })
            })
            .collect();
        out.sort_by(|a, b| a.label.cmp(&b.label));
        Ok(out)
    }

    /// For each installed CurseForge file `(mod id, file id)`, the newest file
    /// for `minecraft` and one of `loaders` that is no less stable than the
    /// installed one. Uses each project's latest-file index, so the whole
    /// check takes three requests however many files there are.
    pub async fn latest_versions(
        &self,
        installed: &[(u64, u64)],
        minecraft: &str,
        loaders: &[String],
    ) -> Result<HashMap<u64, Version>> {
        if installed.is_empty() {
            return Ok(HashMap::new());
        }
        let mut mod_ids: Vec<u64> = installed.iter().map(|(m, _)| *m).collect();
        mod_ids.sort_unstable();
        mod_ids.dedup();
        let mods = self.get_mods(&mod_ids).await?;
        let current: HashMap<u64, u8> = self
            .get_files(&installed.iter().map(|(_, f)| *f).collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|f| (f.id, release_rank(f.release_type)))
            .collect();
        let wanted: Vec<u8> = loaders.iter().filter_map(|l| loader_number(l)).collect();
        let mut pick: HashMap<u64, u64> = HashMap::new();
        for (mod_id, file_id) in installed {
            let Some(m) = mods.iter().find(|m| m.id == *mod_id) else { continue };
            let rank = current.get(file_id).copied().unwrap_or(0);
            let best = m
                .latest_files_indexes
                .iter()
                .filter(|i| i.game_version == minecraft)
                .filter(|i| wanted.is_empty() || i.mod_loader.is_none_or(|l| l == 0 || wanted.contains(&l)))
                .filter(|i| release_rank(i.release_type) <= rank)
                // File ids grow over time: the highest is the newest.
                .map(|i| i.file_id)
                .max();
            if let Some(best) = best {
                pick.insert(*mod_id, best);
            }
        }
        let ids: HashSet<u64> = pick.values().copied().collect();
        let files = self.get_files(&ids.into_iter().collect::<Vec<_>>()).await?;
        Ok(files
            .into_iter()
            .filter(|f| f.is_available)
            .filter(|f| pick.get(&f.mod_id) == Some(&f.id))
            .map(|f| (f.mod_id, f.to_version()))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        assert!(is_curseforge_id("curseforge:394468"));
        assert!(!is_curseforge_id("AANobbMI"));
        assert_eq!(mod_of("curseforge:394468").unwrap(), 394468);
        assert_eq!(file_of(&version_id(394468, 9877477)).unwrap(), (394468, 9877477));
        assert!(mod_of("gitea:a/b").is_err());
        assert!(file_of("curseforge:12").is_err());
    }

    #[test]
    fn builds_search_path() {
        let q = SearchQuery {
            query: "map mod".into(),
            project_type: Some(ProjectType::Mod),
            loaders: vec!["quilt".into(), "fabric".into()],
            game_version: Some("1.21.1".into()),
            categories: vec!["406".into(), "utility".into()],
            sort: SortIndex::Downloads,
            offset: 40,
            ..Default::default()
        };
        assert_eq!(
            q.curseforge_path(),
            "/v1/mods/search?gameId=432&classId=6&searchFilter=map%20mod&categoryIds=%5B406%5D\
             &modLoaderTypes=%5B5%2C4%5D&gameVersion=1.21.1&sortField=6&sortOrder=desc&index=40&pageSize=20"
        );
        let plain = SearchQuery { offset: 99_999, ..Default::default() };
        assert!(plain.curseforge_path().ends_with("&sortField=2&sortOrder=desc&index=9980&pageSize=20"));
    }

    #[test]
    fn popularity_uses_curseforge_popularity_even_with_text() {
        let q = SearchQuery { query: "jei".into(), sort: SortIndex::Popularity, ..Default::default() };
        assert!(q.curseforge_path().contains("&sortField=2&"));
        let q = SearchQuery { sort: SortIndex::Popularity, ..Default::default() };
        assert!(q.url().contains("&index=follows&"), "{}", q.url());
        let parsed: SortIndex = serde_json::from_str("\"popularity\"").unwrap();
        assert!(matches!(parsed, SortIndex::Popularity));
    }

    #[test]
    fn maps_a_file() {
        let f: File = serde_json::from_str(
            r#"{"id":9877477,"modId":394468,"isAvailable":true,"displayName":"Sodium 0.8.14 for Fabric",
            "fileName":"sodium-fabric-0.8.14-mc1.21.1.jar","releaseType":2,
            "hashes":[{"value":"1291977C6ADF83781E8580C6BB7315E0322D7064","algo":1},{"value":"ed27","algo":2}],
            "fileDate":"2026-11-28T21:19:28.4Z","fileLength":1578363,"downloadCount":1941,
            "downloadUrl":null,"gameVersions":["Client","Fabric","1.21.1"],
            "dependencies":[{"modId":306612,"relationType":3},{"modId":1,"relationType":2}]}"#,
        )
        .unwrap();
        let v = f.to_version();
        assert_eq!(v.id, "curseforge:394468#9877477");
        assert_eq!(v.project_id, "curseforge:394468");
        assert_eq!(v.version_number, "sodium-fabric-0.8.14-mc1.21.1");
        assert_eq!(v.version_type, "beta");
        assert_eq!(v.loaders, ["fabric"]);
        assert_eq!(v.game_versions, ["1.21.1"]);
        let file = v.primary_file().unwrap();
        assert_eq!(file.hashes.sha1, "1291977c6adf83781e8580c6bb7315e0322d7064");
        // Third-party downloads off: the CDN path instead.
        assert_eq!(file.url, "https://edge.forgecdn.net/files/9877/477/sodium-fabric-0.8.14-mc1.21.1.jar");
        assert_eq!(v.dependencies[0].project_id.as_deref(), Some("curseforge:306612"));
        assert_eq!(v.dependencies[0].dependency_type, DependencyType::Required);
        assert_eq!(v.dependencies[1].dependency_type, DependencyType::Optional);
    }

    #[test]
    fn maps_a_mod() {
        let m: Mod = serde_json::from_str(
            r#"{"id":394468,"name":"Sodium","slug":"sodium","summary":"Fast","classId":6,
            "downloadCount":167972844.0,"thumbsUpCount":3,"authors":[{"name":"JellySquid"}],
            "categories":[{"id":6814,"name":"Performance","slug":"performance","classId":6}],
            "logo":{"thumbnailUrl":"https://media.forgecdn.net/t.png","url":"https://media.forgecdn.net/l.png"},
            "links":{"websiteUrl":"https://www.curseforge.com/minecraft/mc-mods/sodium","sourceUrl":""},
            "latestFilesIndexes":[{"gameVersion":"1.21.1","fileId":2,"releaseType":1,"modLoader":6},
                {"gameVersion":"1.21.1","fileId":1,"releaseType":1,"modLoader":4},
                {"gameVersion":"Fabric","fileId":1,"releaseType":1,"modLoader":4}]}"#,
        )
        .unwrap();
        let h = m.to_hit();
        assert_eq!(h.project_id, "curseforge:394468");
        assert_eq!(h.author, "JellySquid");
        assert_eq!(h.categories, ["neoforge", "fabric", "6814"]);
        assert_eq!(h.versions, ["1.21.1"]);
        assert_eq!(h.icon_url.as_deref(), Some("https://media.forgecdn.net/t.png"));
        let p = m.to_project("<p>Hi</p>".into());
        assert_eq!(p.project_type, ProjectType::Mod);
        assert_eq!(p.web_url.as_deref(), Some("https://www.curseforge.com/minecraft/mc-mods/sodium"));
        assert_eq!(p.source_url, None);
        assert_eq!(p.team.as_deref(), Some("JellySquid"));
    }
}

/// Against the real API: `NATSU_CF_KEY=… cargo test -p natsu-mods cf_live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn cf_live() {
        let key = std::env::var("NATSU_CF_KEY").expect("NATSU_CF_KEY");
        let cf = CurseForge::new(natsu_download::Downloader::new(4).unwrap(), key);
        let q = SearchQuery {
            query: "sodium".into(),
            project_type: Some(ProjectType::Mod),
            loaders: vec!["fabric".into()],
            game_version: Some("1.21.1".into()),
            limit: 5,
            ..Default::default()
        };
        let r = cf.search(&q).await.unwrap();
        println!("search: {} hits of {}", r.hits.len(), r.total_hits);
        let hit = r.hits.iter().find(|h| h.slug.as_deref() == Some("sodium")).expect("sodium in results");
        let p = cf.project(&hit.project_id).await.unwrap();
        println!("project: {} by {:?}, body {} bytes, {} images, loaders {:?}", p.title, p.team, p.body.len(), p.gallery.len(), p.loaders);
        assert!(!p.body.is_empty());
        let vs = cf.versions(&p.id, &["fabric".into()], &["1.21.1".into()]).await.unwrap();
        println!("versions for fabric 1.21.1: {}", vs.len());
        let v = vs.first().expect("a version");
        assert!(v.loaders.contains(&"fabric".to_owned()) && v.game_versions.contains(&"1.21.1".to_owned()));
        assert!(!v.primary_file().unwrap().hashes.sha1.is_empty());
        let full = cf.version(&v.id).await.unwrap();
        println!("version {}: changelog {} bytes, url {}", full.version_number, full.changelog.as_deref().map_or(0, str::len), full.files[0].url);
        let all = cf.versions(&p.id, &[], &[]).await.unwrap();
        println!("all versions: {}", all.len());
        let oldest = all.iter().rev().find(|x| x.loaders.contains(&"fabric".to_owned()) && x.game_versions.contains(&"1.21.1".to_owned()));
        if let Some(old) = oldest {
            let (m, f) = file_of(&old.id).unwrap();
            let latest = cf.latest_versions(&[(m, f)], "1.21.1", &["fabric".into()]).await.unwrap();
            println!("update from {} → {:?}", old.version_number, latest.get(&m).map(|v| &v.version_number));
        }
        let cats = cf.categories().await.unwrap();
        println!("categories: {} (mods: {})", cats.len(), cats.iter().filter(|c| c.project_type == "mod").count());
        let packs = cf
            .search(&SearchQuery { project_type: Some(ProjectType::Modpack), limit: 3, ..Default::default() })
            .await
            .unwrap();
        println!("modpacks: {:?}", packs.hits.iter().map(|h| (&h.title, h.project_type)).collect::<Vec<_>>());
        assert!(packs.hits.iter().all(|h| h.project_type == ProjectType::Modpack));
    }
}
