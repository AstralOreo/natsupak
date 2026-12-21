//! Modrinth API v2 (https://docs.modrinth.com/api/): the parts the launcher
//! uses. Unknown fields are ignored so API additions don't break parsing.

use std::collections::HashMap;

use natsu_core::{Error, Result};
use natsu_download::Downloader;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectType {
    Mod,
    Modpack,
    #[serde(rename = "resourcepack")]
    ResourcePack,
    Shader,
    Datapack,
    Plugin,
    #[serde(other)]
    Other,
}

impl ProjectType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
            Self::Datapack => "datapack",
            Self::Plugin => "plugin",
            Self::Other => "other",
        }
    }

    /// Folder inside the game directory where this content goes.
    pub fn folder(self) -> Option<&'static str> {
        match self {
            Self::Mod => Some("mods"),
            Self::ResourcePack => Some("resourcepacks"),
            Self::Shader => Some("shaderpacks"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: Option<String>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    pub project_type: ProjectType,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub display_categories: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    pub date_modified: Option<String>,
    pub featured_gallery: Option<String>,
    pub color: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub offset: u32,
    pub limit: u32,
    pub total_hits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryImage {
    pub url: String,
    #[serde(default)]
    pub featured: bool,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct License {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Markdown (may contain HTML).
    #[serde(default)]
    pub body: String,
    pub icon_url: Option<String>,
    pub project_type: ProjectType,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
    pub source_url: Option<String>,
    pub issues_url: Option<String>,
    pub wiki_url: Option<String>,
    pub discord_url: Option<String>,
    pub license: Option<License>,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    pub team: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    /// Page to open for "Open in browser" when it is not modrinth.com
    /// (set for Gitea and CurseForge projects).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DependencyType {
    Required,
    Optional,
    Incompatible,
    Embedded,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub file_name: Option<String>,
    pub dependency_type: DependencyType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHashes {
    pub sha1: String,
    #[serde(default)]
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub hashes: FileHashes,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    pub version_number: String,
    /// Markdown.
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    /// `release`, `beta` or `alpha`.
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub files: Vec<VersionFile>,
}

impl Version {
    /// The file to install: the one marked primary, else the first.
    pub fn primary_file(&self) -> Option<&VersionFile> {
        self.files.iter().find(|f| f.primary).or_else(|| self.files.first())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMember {
    pub user: User,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub ordering: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub username: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    pub project_type: String,
    #[serde(default)]
    pub header: String,
    /// Display name when `name` is not one (CurseForge category ids).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Sort orders the search endpoint accepts.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortIndex {
    #[default]
    Relevance,
    /// Most popular first: CurseForge's own popularity ranking; Modrinth has
    /// none, so its follower count (the closest it has); Gitea: followers,
    /// then downloads.
    Popularity,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl SortIndex {
    fn as_str(self) -> &'static str {
        match self {
            Self::Relevance => "relevance",
            Self::Downloads => "downloads",
            Self::Popularity | Self::Follows => "follows",
            Self::Newest => "newest",
            Self::Updated => "updated",
        }
    }
}

/// Where a search runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Modrinth,
    CurseForge,
    Gitea,
}

/// A search request. Facets inside one group are OR-ed, groups are AND-ed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub query: String,
    pub project_type: Option<ProjectType>,
    #[serde(default)]
    pub categories: Vec<String>,
    /// Loader categories to accept (any of them).
    #[serde(default)]
    pub loaders: Vec<String>,
    pub game_version: Option<String>,
    #[serde(default)]
    pub sort: SortIndex,
    #[serde(default)]
    pub offset: u32,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    20
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            source: Source::default(),
            query: String::new(),
            project_type: None,
            categories: Vec::new(),
            loaders: Vec::new(),
            game_version: None,
            sort: SortIndex::default(),
            offset: 0,
            limit: default_limit(),
        }
    }
}

impl SearchQuery {
    /// The `facets` parameter: a JSON array of OR-groups.
    pub fn facets(&self) -> Vec<Vec<String>> {
        let mut f = Vec::new();
        if let Some(t) = self.project_type {
            f.push(vec![format!("project_type:{}", t.as_str())]);
        }
        if !self.loaders.is_empty() {
            f.push(self.loaders.iter().map(|l| format!("categories:{l}")).collect());
        }
        if let Some(v) = &self.game_version {
            f.push(vec![format!("versions:{v}")]);
        }
        for c in &self.categories {
            f.push(vec![format!("categories:{c}")]);
        }
        f
    }

    pub fn url(&self) -> String {
        let facets = serde_json::to_string(&self.facets()).unwrap_or_default();
        format!(
            "{API}/search?query={}&facets={}&index={}&offset={}&limit={}",
            enc(&self.query),
            enc(&facets),
            self.sort.as_str(),
            self.offset,
            self.limit.clamp(1, 100)
        )
    }
}

/// Percent-encodes a query-string value.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn json_list(items: &[impl AsRef<str>]) -> String {
    enc(&serde_json::to_string(&items.iter().map(|s| s.as_ref()).collect::<Vec<_>>()).unwrap_or_default())
}

/// Thin client over the launcher's HTTP client.
#[derive(Clone)]
pub struct Modrinth {
    dl: Downloader,
}

impl Modrinth {
    pub fn new(dl: Downloader) -> Self {
        Self { dl }
    }

    pub fn downloader(&self) -> &Downloader {
        &self.dl
    }

    async fn get<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        Ok(self.dl.get_json(url).await?)
    }

    async fn post<T: DeserializeOwned>(&self, url: &str, body: &serde_json::Value) -> Result<T> {
        // Hash and id lookups: safe to send again.
        let res = natsu_download::send_retrying(self.dl.client().post(url).json(body), true)
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|source| natsu_download::Error::Http {
                url: url.to_owned(),
                source,
            })?;
        let bytes = res.bytes().await.map_err(|source| natsu_download::Error::Http {
            url: url.to_owned(),
            source,
        })?;
        serde_json::from_slice(&bytes).map_err(|source| {
            Error::Download(natsu_download::Error::Json {
                url: url.to_owned(),
                source,
            })
        })
    }

    pub async fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        self.get(&q.url()).await
    }

    pub async fn project(&self, id_or_slug: &str) -> Result<Project> {
        self.get(&format!("{API}/project/{}", enc(id_or_slug))).await
    }

    pub async fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        // In pieces: a big modpack's ids in one URL are refused as too long.
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(100) {
            let part: Vec<Project> = self.get(&format!("{API}/projects?ids={}", json_list(chunk))).await?;
            out.extend(part);
        }
        Ok(out)
    }

    pub async fn members(&self, id_or_slug: &str) -> Result<Vec<TeamMember>> {
        self.get(&format!("{API}/project/{}/members", enc(id_or_slug))).await
    }

    /// Versions of a project, newest first, optionally filtered.
    pub async fn versions(&self, id_or_slug: &str, loaders: &[String], game_versions: &[String]) -> Result<Vec<Version>> {
        let mut url = format!("{API}/project/{}/version", enc(id_or_slug));
        let mut sep = '?';
        if !loaders.is_empty() {
            url.push_str(&format!("{sep}loaders={}", json_list(loaders)));
            sep = '&';
        }
        if !game_versions.is_empty() {
            url.push_str(&format!("{sep}game_versions={}", json_list(game_versions)));
        }
        self.get(&url).await
    }

    pub async fn version(&self, id: &str) -> Result<Version> {
        self.get(&format!("{API}/version/{}", enc(id))).await
    }

    /// Identifies files by SHA-1: hash → the version that file belongs to.
    pub async fn versions_by_hash(&self, sha1s: &[String]) -> Result<HashMap<String, Version>> {
        if sha1s.is_empty() {
            return Ok(HashMap::new());
        }
        let body = serde_json::json!({ "hashes": sha1s, "algorithm": "sha1" });
        self.post(&format!("{API}/version_files"), &body).await
    }

    /// For each file hash, the newest version matching the filters.
    pub async fn latest_by_hash(
        &self,
        sha1s: &[String],
        loaders: &[String],
        game_versions: &[String],
    ) -> Result<HashMap<String, Version>> {
        if sha1s.is_empty() {
            return Ok(HashMap::new());
        }
        let mut body = serde_json::json!({ "hashes": sha1s, "algorithm": "sha1" });
        if !loaders.is_empty() {
            body["loaders"] = serde_json::json!(loaders);
        }
        if !game_versions.is_empty() {
            body["game_versions"] = serde_json::json!(game_versions);
        }
        self.post(&format!("{API}/version_files/update"), &body).await
    }

    pub async fn categories(&self) -> Result<Vec<Category>> {
        self.get(&format!("{API}/tag/category")).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_facets() {
        let q = SearchQuery {
            query: "map mod".into(),
            project_type: Some(ProjectType::Mod),
            loaders: vec!["quilt".into(), "fabric".into()],
            game_version: Some("1.21.1".into()),
            categories: vec!["utility".into()],
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_string(&q.facets()).unwrap(),
            r#"[["project_type:mod"],["categories:quilt","categories:fabric"],["versions:1.21.1"],["categories:utility"]]"#
        );
        let url = q.url();
        assert!(url.starts_with("https://api.modrinth.com/v2/search?query=map%20mod&facets=%5B%5B%22project_type"));
        assert!(url.ends_with("&index=relevance&offset=0&limit=20"));
    }

    #[test]
    fn parses_unknown_enum_values() {
        let d: Dependency = serde_json::from_str(r#"{"project_id":"x","dependency_type":"something-new"}"#).unwrap();
        assert_eq!(d.dependency_type, DependencyType::Unknown);
        let t: ProjectType = serde_json::from_str(r#""minigame""#).unwrap();
        assert_eq!(t, ProjectType::Other);
    }
}
