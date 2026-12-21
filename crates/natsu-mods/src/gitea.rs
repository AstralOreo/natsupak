//! A Gitea (or Forgejo) server as a mod source, shown exactly like Modrinth.
//!
//! Layout: one repository per mod, tagged with the configured topic (default
//! `minecraft-mod`). The repo gives the project (name, description, avatar as
//! icon, README as the page, owner as author, stars as followers, topics as
//! categories); each non-draft release is a version and its `.jar` (or
//! `.zip` for resource/shader packs) asset is the file.
//!
//! Per-version facts Modrinth has (loaders, Minecraft versions, channel,
//! SHA-1, dependencies) live in a hidden `<!-- natsupak … -->` TOML block in
//! the release notes, written by [`Gitea::publish`]. Releases made by hand
//! work without it: loaders and Minecraft versions then come from the repo's
//! topics (`fabric`, `1.21.1`, …), the channel from the pre-release flag, and
//! the SHA-1 is computed after download.
//!
//! Ids: projects are `gitea:<owner>/<repo>`, versions
//! `gitea:<owner>/<repo>#<release id>`.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use futures::{StreamExt, stream};
use natsu_core::{Error, Result};
use natsu_download::Downloader;
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::modrinth::{
    Dependency, DependencyType, FileHashes, License, Project, ProjectType, SearchHit, SearchQuery, SearchResults,
    SortIndex, Version, VersionFile,
};

pub const PREFIX: &str = "gitea:";
const META_OPEN: &str = "<!-- natsupak";
const META_CLOSE: &str = "-->";
const LOADERS: [&str; 4] = ["fabric", "quilt", "forge", "neoforge"];
/// How long the list of mod repos and their releases is reused.
const CACHE_TTL: Duration = Duration::from_secs(30);

pub fn is_gitea_id(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// `gitea:owner/repo` → `owner/repo`.
fn repo_of(project_id: &str) -> Result<&str> {
    let full = project_id
        .strip_prefix(PREFIX)
        .ok_or_else(|| Error::Invalid(format!("not a Gitea project id: {project_id}")))?;
    let full = full.split('#').next().unwrap_or(full);
    match full.split_once('/') {
        Some((o, r)) if valid_name(o) && valid_name(r) => Ok(full),
        _ => Err(Error::Invalid(format!("not a Gitea project id: {project_id}"))),
    }
}

/// `gitea:owner/repo#123` → (`owner/repo`, 123).
fn release_of(version_id: &str) -> Result<(&str, u64)> {
    let repo = repo_of(version_id)?;
    let id = version_id
        .rsplit_once('#')
        .and_then(|(_, n)| n.parse().ok())
        .ok_or_else(|| Error::Invalid(format!("not a Gitea version id: {version_id}")))?;
    Ok((repo, id))
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A repo name made from a mod id or title (`Sodium Extra` → `sodium-extra`).
pub fn repo_name_for(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.') {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_matches(['-', '.']).to_owned();
    if out.is_empty() { "mod".into() } else { out }
}

/// A Gitea topic: lowercase letters, digits, `-` and `.`, at most 35 chars.
fn topic_of(s: &str) -> Option<String> {
    let t: String = s
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '-' })
        .collect();
    let t = t.trim_matches('-').to_owned();
    (t.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && t.len() <= 35).then_some(t)
}

fn is_game_version(t: &str) -> bool {
    t.contains('.') && t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.starts_with(|c: char| c.is_ascii_digit())
}

fn type_topic(kind: ProjectType) -> Option<&'static str> {
    match kind {
        ProjectType::ResourcePack => Some("resourcepack"),
        ProjectType::Shader => Some("shader"),
        _ => None,
    }
}

fn kind_of(topics: &[String]) -> ProjectType {
    for t in topics {
        match t.as_str() {
            "resourcepack" | "resource-pack" | "texturepack" => return ProjectType::ResourcePack,
            "shader" | "shaderpack" | "shaders" => return ProjectType::Shader,
            _ => {}
        }
    }
    ProjectType::Mod
}

// ---------------------------------------------------------------------------
// Release metadata block

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileMeta {
    pub sha1: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DependencyMeta {
    /// A Modrinth project id or a `gitea:` id.
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    /// `required`, `optional`, `incompatible` or `embedded`.
    pub dependency_type: String,
}

/// What a release says about itself beyond Gitea's own fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReleaseMeta {
    /// The mod's display name (Gitea repos only have a slug-like name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_number: Option<String>,
    /// `release`, `beta` or `alpha`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loaders: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub game_versions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<DependencyMeta>,
    /// Keyed by asset file name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, FileMeta>,
}

/// Splits release notes into the visible changelog and the metadata block.
pub fn split_body(body: &str) -> (String, Option<ReleaseMeta>) {
    let Some(start) = body.find(META_OPEN) else {
        return (body.trim().to_owned(), None);
    };
    let rest = &body[start + META_OPEN.len()..];
    let Some(end) = rest.find(META_CLOSE) else {
        return (body.trim().to_owned(), None);
    };
    let meta = toml::from_str(rest[..end].trim()).ok();
    let changelog = format!("{}{}", &body[..start], &rest[end + META_CLOSE.len()..]);
    (changelog.trim().to_owned(), meta)
}

/// Release notes: the changelog followed by the (hidden) metadata block.
pub fn write_body(changelog: &str, meta: &ReleaseMeta) -> String {
    let toml = toml::to_string(meta).unwrap_or_default().replace("-->", "-- >");
    let changelog = changelog.trim();
    if changelog.is_empty() {
        format!("{META_OPEN}\n{toml}{META_CLOSE}\n")
    } else {
        format!("{changelog}\n\n{META_OPEN}\n{toml}{META_CLOSE}\n")
    }
}

// ---------------------------------------------------------------------------
// Gitea API types (only the fields used)

#[derive(Debug, Clone, Deserialize)]
struct Owner {
    login: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Repo {
    name: String,
    full_name: String,
    owner: Owner,
    #[serde(default)]
    description: String,
    html_url: String,
    #[serde(default)]
    avatar_url: String,
    #[serde(default)]
    stars_count: u64,
    #[serde(default)]
    topics: Option<Vec<String>>,
    created_at: Option<String>,
    updated_at: Option<String>,
    #[serde(default)]
    has_issues: bool,
    #[serde(default)]
    has_wiki: bool,
    #[serde(default)]
    website: String,
    #[serde(default)]
    licenses: Vec<String>,
    #[serde(default)]
    default_branch: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    download_count: u64,
    browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Release {
    id: u64,
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    created_at: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct SearchResp {
    #[serde(default)]
    data: Vec<Repo>,
}

#[derive(Debug, Deserialize)]
struct User {
    login: String,
}

/// A repo with its releases, as the catalog keeps them.
#[derive(Debug, Clone)]
struct Entry {
    repo: Repo,
    releases: Vec<Release>,
}

impl Entry {
    fn topics(&self) -> &[String] {
        self.repo.topics.as_deref().unwrap_or_default()
    }

    fn kind(&self) -> ProjectType {
        kind_of(self.topics())
    }

    fn versions(&self) -> Vec<Version> {
        self.releases
            .iter()
            .filter(|r| !r.draft)
            .filter_map(|r| to_version(&self.repo, r))
            .collect()
    }

    /// The display name: the newest release's `title`, else the repo name.
    fn title(&self) -> String {
        self.releases
            .iter()
            .filter(|r| !r.draft)
            .find_map(|r| split_body(&r.body).1.and_then(|m| m.title))
            .unwrap_or_else(|| self.repo.name.clone())
    }
}

fn project_id(repo: &Repo) -> String {
    format!("{PREFIX}{}", repo.full_name)
}

fn file_ext_ok(kind: ProjectType, name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    match kind {
        ProjectType::Mod => n.ends_with(".jar"),
        _ => n.ends_with(".zip"),
    }
}

fn to_version(repo: &Repo, r: &Release) -> Option<Version> {
    let topics = repo.topics.as_deref().unwrap_or_default();
    let kind = kind_of(topics);
    let (changelog, meta) = split_body(&r.body);
    let meta = meta.unwrap_or_default();
    let mut files: Vec<VersionFile> = r
        .assets
        .iter()
        .filter(|a| file_ext_ok(kind, &a.name))
        .map(|a| {
            let m = meta.files.get(&a.name);
            VersionFile {
                url: a.browser_download_url.clone(),
                filename: a.name.clone(),
                hashes: FileHashes {
                    sha1: m.map(|m| m.sha1.clone()).unwrap_or_default(),
                    sha512: m.and_then(|m| m.sha512.clone()),
                },
                primary: false,
                size: a.size,
            }
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    // Prefer a plain build over -sources/-dev/-api jars.
    let plain = |f: &VersionFile| {
        let n = f.filename.to_ascii_lowercase();
        !["-sources", "-dev", "-api", "-javadoc", "-slim"].iter().any(|x| n.contains(x))
    };
    let idx = files.iter().position(|f| meta.files.contains_key(&f.filename)).or_else(|| files.iter().position(plain)).unwrap_or(0);
    files[idx].primary = true;
    let loaders = if !meta.loaders.is_empty() {
        meta.loaders.clone()
    } else if kind == ProjectType::Mod {
        topics.iter().filter(|t| LOADERS.contains(&t.as_str())).cloned().collect()
    } else {
        vec!["minecraft".into()]
    };
    let game_versions = if meta.game_versions.is_empty() {
        topics.iter().filter(|t| is_game_version(t)).cloned().collect()
    } else {
        meta.game_versions.clone()
    };
    let version_number = meta
        .version_number
        .clone()
        .unwrap_or_else(|| r.tag_name.strip_prefix('v').unwrap_or(&r.tag_name).to_owned());
    let dependencies = meta
        .dependencies
        .iter()
        .map(|d| Dependency {
            version_id: d.version_id.clone(),
            project_id: Some(d.project_id.clone()),
            file_name: None,
            dependency_type: serde_json::from_value(serde_json::Value::String(d.dependency_type.clone()))
                .unwrap_or(DependencyType::Unknown),
        })
        .collect();
    Some(Version {
        id: format!("{}#{}", project_id(repo), r.id),
        project_id: project_id(repo),
        name: if r.name.trim().is_empty() { r.tag_name.clone() } else { r.name.clone() },
        version_number,
        changelog: Some(changelog).filter(|c| !c.is_empty()),
        dependencies,
        game_versions,
        version_type: meta
            .version_type
            .clone()
            .unwrap_or_else(|| if r.prerelease { "beta" } else { "release" }.into()),
        loaders,
        date_published: r.published_at.clone().or_else(|| r.created_at.clone()).unwrap_or_default(),
        downloads: r.assets.iter().filter(|a| file_ext_ok(kind, &a.name)).map(|a| a.download_count).sum(),
        files,
    })
}

fn union<'a>(lists: impl Iterator<Item = &'a Vec<String>>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for l in lists {
        for x in l {
            if seen.insert(x.clone()) {
                out.push(x.clone());
            }
        }
    }
    out
}

/// Topics that are categories (not the marker, a loader, a version or a type).
fn categories(topics: &[String], marker: &str) -> Vec<String> {
    topics
        .iter()
        .filter(|t| {
            t.as_str() != marker
                && !LOADERS.contains(&t.as_str())
                && !is_game_version(t)
                && kind_of(std::slice::from_ref(t)) == ProjectType::Mod
        })
        .cloned()
        .collect()
}

fn icon(repo: &Repo) -> Option<String> {
    Some(repo.avatar_url.clone()).filter(|u| !u.is_empty())
}

/// Makes relative links and images in a README point at the repo.
fn absolutize(md: &str, raw_base: &str, web_base: &str) -> String {
    let relative = |u: &str| {
        !(u.is_empty()
            || u.starts_with('#')
            || u.starts_with('/')
            || u.contains("://")
            || u.starts_with("mailto:")
            || u.starts_with("data:"))
    };
    let mut out = String::with_capacity(md.len());
    let mut rest = md;
    loop {
        // The nearest of `](`, `src="` and `href="`.
        let next = ["](", "src=\"", "href=\""]
            .iter()
            .filter_map(|p| rest.find(p).map(|i| (i, *p)))
            .min_by_key(|(i, _)| *i);
        let Some((i, pat)) = next else {
            out.push_str(rest);
            return out;
        };
        let is_image = pat == "src=\"" || rest[..i].rfind("![").is_some_and(|b| !rest[b..i].contains(']'));
        out.push_str(&rest[..i + pat.len()]);
        rest = &rest[i + pat.len()..];
        let url = rest.trim_start_matches("./");
        let end = url.find([')', '"', ' ', '\n']).unwrap_or(url.len());
        if relative(&url[..end]) {
            out.push_str(if is_image { raw_base } else { web_base });
            out.push('/');
            rest = url;
        }
    }
}

// ---------------------------------------------------------------------------
// Client

type Cached = (Instant, Arc<Vec<Entry>>);
static CACHE: LazyLock<Mutex<HashMap<String, Cached>>> = LazyLock::new(Default::default);

/// What to upload with [`Gitea::publish`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Publish {
    /// Repo name under the token's user (created when missing).
    pub repo: String,
    /// The mod's display name.
    pub title: String,
    /// Repo description for a new repo.
    #[serde(default)]
    pub description: String,
    /// Visibility of a new repo.
    #[serde(default = "yes")]
    pub private: bool,
    pub kind: ProjectType,
    pub version_number: String,
    /// `release`, `beta` or `alpha`.
    pub version_type: String,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub changelog: String,
    #[serde(default)]
    pub dependencies: Vec<DependencyMeta>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct Published {
    pub project_id: String,
    pub version_id: String,
    pub version_number: String,
    pub html_url: String,
    pub created_repo: bool,
}

#[derive(Clone)]
pub struct Gitea {
    dl: Downloader,
    base: String,
    topic: String,
    token: Option<String>,
    owner: Option<String>,
}

impl Gitea {
    pub fn new(dl: Downloader, url: &str, topic: &str, token: Option<String>) -> Self {
        Self {
            dl,
            base: url.trim().trim_end_matches('/').to_owned(),
            topic: topic_of(topic).unwrap_or_else(natsu_core::config::default_gitea_topic),
            token: token.filter(|t| !t.trim().is_empty()),
            owner: None,
        }
    }

    /// Uploads go under this user instead of asking the server who the
    /// token belongs to.
    pub fn with_owner(mut self, owner: Option<String>) -> Self {
        self.owner = owner.map(|o| o.trim().to_owned()).filter(|o| valid_name(o));
        self
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn topic(&self) -> &str {
        &self.topic
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// The `Authorization` value for a download URL on this server.
    pub fn auth_for(&self, url: &str) -> Option<String> {
        let t = self.token.as_ref()?;
        url.strip_prefix(&self.base)
            .is_some_and(|rest| rest.starts_with('/'))
            .then(|| format!("token {t}"))
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let mut req = self.dl.client().request(method, format!("{}/api/v1{path}", self.base));
        if let Some(t) = &self.token {
            req = req.header(reqwest::header::AUTHORIZATION, format!("token {t}"));
        }
        req
    }

    /// Sends, turning error statuses into a readable message (`None` on 404).
    async fn send(&self, req: reqwest::RequestBuilder, path: &str) -> Result<Option<reqwest::Response>> {
        let url = format!("{}/api/v1{path}", self.base);
        // Reads are retried on rate limits and server errors; uploads are not.
        let res = natsu_download::send_retrying(req, false)
            .await
            .map_err(|source| natsu_download::Error::Http { url: url.clone(), source })?;
        let status = res.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status.is_success() {
            return Ok(Some(res));
        }
        let text = res.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v["message"].as_str().map(str::to_owned))
            .unwrap_or(text);
        let hint = match status {
            StatusCode::UNAUTHORIZED => " (check the access token in Settings)",
            StatusCode::FORBIDDEN => " (the access token lacks a needed permission)",
            _ => "",
        };
        Err(Error::Invalid(format!("Gitea refused {path}: {status} {}{hint}", msg.trim())))
    }

    async fn json<T: DeserializeOwned>(&self, req: reqwest::RequestBuilder, path: &str) -> Result<Option<T>> {
        let Some(res) = self.send(req, path).await? else { return Ok(None) };
        let url = format!("{}/api/v1{path}", self.base);
        let bytes = res
            .bytes()
            .await
            .map_err(|source| natsu_download::Error::Http { url: url.clone(), source })?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|source| Error::Download(natsu_download::Error::Json { url, source }))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>> {
        self.json(self.request(Method::GET, path), path).await
    }

    async fn need<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.get(path)
            .await?
            .ok_or_else(|| Error::Invalid(format!("Gitea has no {path} (or the token cannot see it)")))
    }

    /// The user uploads go under: the configured owner, else the token's
    /// user (needs the `read:user` scope).
    pub async fn whoami(&self) -> Result<String> {
        if self.token.is_none() {
            return Err(Error::Invalid("No Gitea access token is set".into()));
        }
        if let Some(o) = &self.owner {
            return Ok(o.clone());
        }
        match self.need::<User>("/user").await {
            Ok(u) => Ok(u.login),
            Err(Error::Invalid(m)) if m.contains("403") => Err(Error::Invalid(
                "The token cannot read its user (needs read:user). Enter your Gitea user name as Owner in Settings → Gitea."
                    .into(),
            )),
            Err(e) => Err(e),
        }
    }

    async fn releases(&self, full: &str) -> Result<Vec<Release>> {
        let mut out = Vec::new();
        for page in 1..=10 {
            let batch: Vec<Release> = self
                .get(&format!("/repos/{full}/releases?limit=50&page={page}"))
                .await?
                .unwrap_or_default();
            let n = batch.len();
            out.extend(batch);
            if n < 50 {
                break;
            }
        }
        Ok(out)
    }

    /// Every repo with the topic, with its releases (cached briefly).
    async fn entries(&self) -> Result<Arc<Vec<Entry>>> {
        // Per token (hashed): another token may see other private repos.
        let who = self.token.as_deref().map(|t| {
            use sha2::Digest;
            format!("{:x}", sha2::Sha256::digest(t.as_bytes()))
        });
        let key = format!("{}|{}|{}", self.base, self.topic, who.unwrap_or_default());
        if let Some((at, e)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
            && at.elapsed() < CACHE_TTL
        {
            return Ok(e.clone());
        }
        let mut repos = Vec::new();
        for page in 1..=20 {
            let r: SearchResp = self
                .need(&format!(
                    "/repos/search?q={}&topic=true&limit=50&page={page}",
                    crate::modrinth::enc(&self.topic)
                ))
                .await?;
            let n = r.data.len();
            repos.extend(r.data);
            if n < 50 {
                break;
            }
        }
        repos.retain(|r: &Repo| r.topics.as_ref().is_none_or(|t| t.iter().any(|t| t == &self.topic)));
        let entries: Vec<Entry> = stream::iter(repos)
            .map(|repo| async move {
                let releases = self.releases(&repo.full_name).await?;
                Ok::<_, Error>(Entry { repo, releases })
            })
            .buffer_unordered(8)
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<_>>()?;
        let entries = Arc::new(entries);
        CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (Instant::now(), entries.clone()));
        Ok(entries)
    }

    /// Forgets the cached catalog (after an upload).
    pub fn invalidate(&self) {
        CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| !k.starts_with(&format!("{}|", self.base)));
    }

    fn hit(&self, e: &Entry) -> SearchHit {
        let versions = e.versions();
        let loaders = union(versions.iter().map(|v| &v.loaders));
        let cats = categories(e.topics(), &self.topic);
        let mut all_cats = cats.clone();
        all_cats.extend(loaders.iter().filter(|l| LOADERS.contains(&l.as_str())).cloned());
        SearchHit {
            project_id: project_id(&e.repo),
            slug: Some(e.repo.full_name.clone()),
            title: e.title(),
            description: e.repo.description.clone(),
            author: e.repo.owner.login.clone(),
            icon_url: icon(&e.repo),
            downloads: versions.iter().map(|v| v.downloads).sum(),
            follows: e.repo.stars_count,
            project_type: e.kind(),
            categories: all_cats,
            display_categories: cats,
            versions: union(versions.iter().map(|v| &v.game_versions)),
            date_modified: versions
                .iter()
                .map(|v| v.date_published.clone())
                .max()
                .or_else(|| e.repo.updated_at.clone()),
            featured_gallery: None,
            color: None,
        }
    }

    fn project_of(&self, e: &Entry, body: String) -> Project {
        let versions = e.versions();
        let r = &e.repo;
        Project {
            id: project_id(r),
            slug: r.full_name.clone(),
            title: e.title(),
            description: r.description.clone(),
            body,
            icon_url: icon(r),
            project_type: e.kind(),
            downloads: versions.iter().map(|v| v.downloads).sum(),
            followers: r.stars_count,
            categories: categories(e.topics(), &self.topic),
            loaders: union(versions.iter().map(|v| &v.loaders)),
            game_versions: union(versions.iter().map(|v| &v.game_versions)),
            gallery: Vec::new(),
            source_url: Some(r.html_url.clone()),
            issues_url: r.has_issues.then(|| format!("{}/issues", r.html_url)),
            wiki_url: if !r.website.is_empty() {
                Some(r.website.clone())
            } else {
                r.has_wiki.then(|| format!("{}/wiki", r.html_url))
            },
            discord_url: None,
            license: r.licenses.first().map(|l| License {
                id: l.clone(),
                name: l.clone(),
                url: None,
            }),
            client_side: None,
            server_side: None,
            team: Some(r.owner.login.clone()),
            published: r.created_at.clone(),
            updated: versions
                .iter()
                .map(|v| v.date_published.clone())
                .max()
                .or_else(|| r.updated_at.clone()),
            web_url: Some(r.html_url.clone()),
        }
    }

    pub async fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        let entries = self.entries().await?;
        let words: Vec<String> = q.query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        let mut hits: Vec<(u32, SearchHit)> = entries
            .iter()
            .filter(|e| q.project_type.is_none_or(|t| t == e.kind()))
            .map(|e| self.hit(e))
            .filter(|h| q.categories.iter().all(|c| h.categories.contains(c)))
            .filter(|h| {
                let loaders: Vec<&String> = h.categories.iter().filter(|c| LOADERS.contains(&c.as_str())).collect();
                q.loaders.is_empty() || loaders.is_empty() || q.loaders.iter().any(|l| loaders.contains(&l))
            })
            .filter(|h| q.game_version.as_ref().is_none_or(|v| h.versions.is_empty() || h.versions.contains(v)))
            .filter_map(|h| {
                if words.is_empty() {
                    return Some((0, h));
                }
                let title = h.title.to_lowercase();
                let text = format!("{title} {} {}", h.slug.as_deref().unwrap_or_default(), h.description.to_lowercase());
                words.iter().all(|w| text.contains(w)).then(|| {
                    let score = if words.iter().all(|w| title.contains(w)) { 0 } else { 1 };
                    (score, h)
                })
            })
            .collect();
        let newest = |h: &SearchHit| std::cmp::Reverse(h.date_modified.clone());
        match q.sort {
            SortIndex::Relevance => hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.downloads.cmp(&a.1.downloads))),
            SortIndex::Downloads => hits.sort_by_key(|h| std::cmp::Reverse(h.1.downloads)),
            SortIndex::Follows => hits.sort_by_key(|h| std::cmp::Reverse(h.1.follows)),
            SortIndex::Popularity => hits.sort_by_key(|h| std::cmp::Reverse((h.1.follows, h.1.downloads))),
            SortIndex::Newest | SortIndex::Updated => hits.sort_by_key(|h| newest(&h.1)),
        }
        let total = hits.len() as u32;
        let limit = q.limit.clamp(1, 100);
        Ok(SearchResults {
            hits: hits
                .into_iter()
                .map(|(_, h)| h)
                .skip(q.offset as usize)
                .take(limit as usize)
                .collect(),
            offset: q.offset,
            limit,
            total_hits: total,
        })
    }

    async fn entry(&self, project_id_: &str) -> Result<Entry> {
        let full = repo_of(project_id_)?;
        let repo: Repo = self.need(&format!("/repos/{full}")).await?;
        let releases = self.releases(full).await?;
        Ok(Entry { repo, releases })
    }

    async fn readme(&self, repo: &Repo) -> String {
        for name in ["README.md", "readme.md", "Readme.md", "README"] {
            let path = format!("/repos/{}/raw/{name}", repo.full_name);
            if let Ok(Some(res)) = self.send(self.request(Method::GET, &path), &path).await
                && let Ok(text) = res.text().await
            {
                let branch = if repo.default_branch.is_empty() { "main" } else { &repo.default_branch };
                let raw = format!("{}/raw/branch/{branch}", repo.html_url);
                let web = format!("{}/src/branch/{branch}", repo.html_url);
                return absolutize(&text, &raw, &web);
            }
        }
        String::new()
    }

    /// The full project page (README included).
    pub async fn project(&self, id: &str) -> Result<Project> {
        let e = self.entry(id).await?;
        let body = self.readme(&e.repo).await;
        Ok(self.project_of(&e, body))
    }

    /// Light project records (no README), for titles and icons.
    pub async fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        let entries = self.entries().await?;
        let mut out = Vec::new();
        for id in ids {
            match entries.iter().find(|e| &project_id(&e.repo) == id) {
                Some(e) => out.push(self.project_of(e, String::new())),
                None => {
                    if let Ok(e) = self.entry(id).await {
                        out.push(self.project_of(&e, String::new()));
                    }
                }
            }
        }
        Ok(out)
    }

    /// Versions newest first, keeping those matching any loader and any
    /// Minecraft version (versions that state none are kept).
    pub async fn versions(&self, id: &str, loaders: &[String], game_versions: &[String]) -> Result<Vec<Version>> {
        let e = self.entry(id).await?;
        Ok(e.versions()
            .into_iter()
            .filter(|v| loaders.is_empty() || v.loaders.is_empty() || v.loaders.iter().any(|l| loaders.contains(l)))
            .filter(|v| {
                game_versions.is_empty()
                    || v.game_versions.is_empty()
                    || v.game_versions.iter().any(|g| game_versions.contains(g))
            })
            .collect())
    }

    pub async fn version(&self, id: &str) -> Result<Version> {
        let (full, rid) = release_of(id)?;
        let (repo_path, release_path) = (format!("/repos/{full}"), format!("/repos/{full}/releases/{rid}"));
        let (repo, release) = tokio::join!(self.need::<Repo>(&repo_path), self.need::<Release>(&release_path));
        to_version(&repo?, &release?)
            .ok_or_else(|| Error::Invalid(format!("Release {} has no installable file", id)))
    }

    /// Files known by SHA-1 (from release metadata) → their version.
    pub async fn versions_by_hash(&self, sha1s: &[String]) -> Result<HashMap<String, Version>> {
        let mut out = HashMap::new();
        if sha1s.is_empty() {
            return Ok(out);
        }
        for e in self.entries().await?.iter() {
            for v in e.versions() {
                for f in &v.files {
                    if !f.hashes.sha1.is_empty() && sha1s.contains(&f.hashes.sha1) {
                        out.entry(f.hashes.sha1.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        Ok(out)
    }

    /// Uploads `file` as a new release of `p.repo` (created when missing).
    pub async fn publish(&self, p: &Publish, file: &Path, sha1: &str, icon_png: Option<&[u8]>) -> Result<Published> {
        use base64::Engine;
        if !valid_name(&p.repo) || p.repo.ends_with(".git") {
            return Err(Error::Invalid(format!(
                "\"{}\" is not a valid repository name (letters, digits, - _ . only)",
                p.repo
            )));
        }
        let version = p.version_number.trim();
        if version.is_empty() {
            return Err(Error::Invalid("Enter a version number".into()));
        }
        let file_name = file
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.strip_suffix(".disabled").unwrap_or(n).to_owned())
            .ok_or_else(|| Error::Invalid("bad file name".into()))?;
        let owner = self.whoami().await?;
        let full = format!("{owner}/{}", p.repo);

        // The repo, created with a README when missing.
        let mut created_repo = false;
        let repo: Repo = match self.get(&format!("/repos/{full}")).await? {
            Some(r) => r,
            None => {
                let path = "/user/repos";
                let body = serde_json::json!({
                    "name": p.repo,
                    "description": p.description.trim(),
                    "private": p.private,
                    "auto_init": true,
                    "readme": "Default",
                    "default_branch": "main",
                });
                created_repo = true;
                self.json(self.request(Method::POST, path).json(&body), path)
                    .await
                    .map_err(|e| match e {
                        Error::Invalid(m) if m.contains("403") => Error::Invalid(format!(
                            "Creating the repository {full} needs a token with the write:user scope. \
                             Create the repo on Gitea yourself, or use a token with that scope."
                        )),
                        e => e,
                    })?
                    .ok_or_else(|| Error::Invalid("Gitea did not create the repository".into()))?
            }
        };
        if created_repo && let Some(png) = icon_png {
            let path = format!("/repos/{full}/avatar");
            let body = serde_json::json!({ "image": base64::engine::general_purpose::STANDARD.encode(png) });
            // Best effort: a missing icon is no reason to fail the upload.
            let _ = self.send(self.request(Method::POST, &path).json(&body), &path).await;
        }

        // Topics: the marker plus what this version runs on.
        #[derive(Deserialize)]
        struct Topics {
            #[serde(default)]
            topics: Vec<String>,
        }
        let topics: Vec<String> = self
            .get::<Topics>(&format!("/repos/{full}/topics"))
            .await?
            .map(|t| t.topics)
            .unwrap_or_default();
        let wanted: Vec<String> = std::iter::once(self.topic.clone())
            .chain(type_topic(p.kind).map(str::to_owned))
            .chain(p.loaders.iter().filter_map(|l| topic_of(l)))
            .chain(p.game_versions.iter().filter_map(|v| topic_of(v)))
            .collect();
        // Gitea allows 25 topics: this upload's come first (the marker
        // above all, or the launcher no longer finds the repo), then the
        // repo's older ones while room is left.
        let mut merged: Vec<String> = Vec::new();
        for t in wanted.into_iter().chain(topics) {
            if !merged.contains(&t) {
                merged.push(t);
            }
        }
        merged.truncate(25);
        let topics = merged;
        let path = format!("/repos/{full}/topics");
        self.send(self.request(Method::PUT, &path).json(&serde_json::json!({ "topics": topics })), &path)
            .await?;

        // Refuse a file that is already there; pick a free tag.
        let releases = self.releases(&full).await?;
        for r in &releases {
            if let Some(m) = split_body(&r.body).1
                && m.files.values().any(|f| f.sha1.eq_ignore_ascii_case(sha1))
            {
                return Err(Error::Invalid(format!("This file is already on Gitea as {}", r.tag_name)));
            }
        }
        let clean = |s: &str| -> String {
            s.chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+') { c } else { '-' })
                .collect()
        };
        let taken = |t: &str| releases.iter().any(|r| r.tag_name == t);
        let mut tag = clean(version);
        if taken(&tag) {
            let mut parts = vec![tag.clone()];
            parts.extend(p.loaders.first().cloned());
            parts.extend(p.game_versions.first().cloned());
            tag = clean(&parts.join("-"));
        }
        let base_tag = tag.clone();
        let mut n = 2;
        while taken(&tag) {
            tag = format!("{base_tag}-{n}");
            n += 1;
        }

        let meta = ReleaseMeta {
            title: Some(p.title.trim().to_owned()).filter(|t| !t.is_empty()),
            version_number: Some(version.to_owned()),
            version_type: Some(p.version_type.clone()),
            loaders: p.loaders.clone(),
            game_versions: p.game_versions.clone(),
            dependencies: p.dependencies.clone(),
            files: BTreeMap::from([(
                file_name.clone(),
                FileMeta {
                    sha1: sha1.to_ascii_lowercase(),
                    sha512: None,
                },
            )]),
        };
        let branch = if repo.default_branch.is_empty() { "main".to_owned() } else { repo.default_branch.clone() };
        let path = format!("/repos/{full}/releases");
        let body = serde_json::json!({
            "tag_name": tag,
            "target_commitish": branch,
            "name": format!("{} {version}", if p.title.trim().is_empty() { &p.repo } else { p.title.trim() }),
            "body": write_body(&p.changelog, &meta),
            "prerelease": p.version_type != "release",
        });
        let release: Release = self
            .json(self.request(Method::POST, &path).json(&body), &path)
            .await?
            .ok_or_else(|| Error::Invalid("Gitea did not create the release".into()))?;

        let bytes = tokio::fs::read(file).await.map_err(|e| Error::Io {
            path: file.to_owned(),
            source: e,
        })?;
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(file_name.clone())
            .mime_str("application/java-archive")
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let form = reqwest::multipart::Form::new().part("attachment", part);
        let path = format!("/repos/{full}/releases/{}/assets?name={}", release.id, crate::modrinth::enc(&file_name));
        let uploaded = self.send(self.request(Method::POST, &path).multipart(form), &path).await;
        match uploaded {
            Ok(Some(_)) => {}
            other => {
                // Don't leave a release without its file behind.
                let del = format!("/repos/{full}/releases/{}", release.id);
                let _ = self.send(self.request(Method::DELETE, &del), &del).await;
                let tag_path = format!("/repos/{full}/tags/{}", crate::modrinth::enc(&tag));
                let _ = self.send(self.request(Method::DELETE, &tag_path), &tag_path).await;
                return Err(match other {
                    Err(e) => e,
                    _ => Error::Invalid("Gitea did not accept the file".into()),
                });
            }
        }
        self.invalidate();
        Ok(Published {
            project_id: project_id(&repo),
            version_id: format!("{}#{}", project_id(&repo), release.id),
            version_number: version.to_owned(),
            html_url: format!("{}/releases/tag/{}", repo.html_url, tag),
            created_repo,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_round_trip() {
        let meta = ReleaseMeta {
            title: Some("Sodium Extra".into()),
            version_number: Some("0.6.0".into()),
            version_type: Some("beta".into()),
            loaders: vec!["fabric".into()],
            game_versions: vec!["1.21.1".into()],
            dependencies: vec![DependencyMeta {
                project_id: "AANobbMI".into(),
                version_id: None,
                dependency_type: "required".into(),
            }],
            files: BTreeMap::from([("a.jar".into(), FileMeta { sha1: "ab".into(), sha512: None })]),
        };
        let body = write_body("Fixed things.\n", &meta);
        assert!(body.starts_with("Fixed things.\n\n<!-- natsupak\n"));
        let (changelog, parsed) = split_body(&body);
        assert_eq!(changelog, "Fixed things.");
        assert_eq!(parsed.unwrap(), meta);
        assert_eq!(split_body("just notes"), ("just notes".into(), None));
    }

    fn repo(topics: &[&str]) -> Repo {
        Repo {
            name: "mymod".into(),
            full_name: "al/mymod".into(),
            owner: Owner { login: "al".into() },
            description: "d".into(),
            html_url: "https://g.example/al/mymod".into(),
            avatar_url: String::new(),
            stars_count: 2,
            topics: Some(topics.iter().map(|s| s.to_string()).collect()),
            created_at: None,
            updated_at: None,
            has_issues: true,
            has_wiki: false,
            website: String::new(),
            licenses: vec!["MIT".into()],
            default_branch: "main".into(),
        }
    }

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.into(),
            size: 10,
            download_count: 3,
            browser_download_url: format!("https://g.example/al/mymod/releases/download/v1/{name}"),
        }
    }

    #[test]
    fn release_without_metadata_uses_topics() {
        let r = repo(&["minecraft-mod", "fabric", "1.21.1", "utility"]);
        let rel = Release {
            id: 7,
            tag_name: "v1.2.0".into(),
            name: String::new(),
            body: "Changes".into(),
            draft: false,
            prerelease: true,
            created_at: Some("2026-01-01T00:00:00Z".into()),
            published_at: None,
            assets: vec![asset("mymod-1.2.0-sources.jar"), asset("mymod-1.2.0.jar"), asset("notes.txt")],
        };
        let v = to_version(&r, &rel).unwrap();
        assert_eq!(v.id, "gitea:al/mymod#7");
        assert_eq!(v.version_number, "1.2.0");
        assert_eq!(v.version_type, "beta");
        assert_eq!(v.loaders, ["fabric"]);
        assert_eq!(v.game_versions, ["1.21.1"]);
        assert_eq!(v.files.len(), 2);
        assert_eq!(v.primary_file().unwrap().filename, "mymod-1.2.0.jar");
        assert_eq!(v.primary_file().unwrap().hashes.sha1, "");
        assert_eq!(v.downloads, 6);
        assert_eq!(categories(r.topics.as_deref().unwrap(), "minecraft-mod"), ["utility"]);
    }

    #[test]
    fn metadata_wins_over_topics() {
        let r = repo(&["minecraft-mod", "forge"]);
        let meta = ReleaseMeta {
            loaders: vec!["neoforge".into()],
            game_versions: vec!["1.21.4".into()],
            version_type: Some("release".into()),
            files: BTreeMap::from([("x.jar".into(), FileMeta { sha1: "ff".into(), sha512: None })]),
            ..Default::default()
        };
        let rel = Release {
            id: 1,
            tag_name: "x".into(),
            name: "X 1".into(),
            body: write_body("", &meta),
            draft: false,
            prerelease: true,
            created_at: None,
            published_at: None,
            assets: vec![asset("x-api.jar"), asset("x.jar")],
        };
        let v = to_version(&r, &rel).unwrap();
        assert_eq!(v.loaders, ["neoforge"]);
        assert_eq!(v.version_type, "release");
        assert_eq!(v.primary_file().unwrap().filename, "x.jar");
        assert_eq!(v.primary_file().unwrap().hashes.sha1, "ff");
        assert_eq!(v.changelog, None);
    }

    #[test]
    fn ids_and_names() {
        assert_eq!(repo_of("gitea:al/mymod").unwrap(), "al/mymod");
        assert_eq!(release_of("gitea:al/mymod#12").unwrap(), ("al/mymod", 12));
        assert!(repo_of("gitea:../x").is_err());
        assert!(repo_of("gitea:al/my mod").is_err());
        assert!(repo_of("AANobbMI").is_err());
        assert_eq!(repo_name_for("Sodium Extra!"), "sodium-extra");
        assert_eq!(topic_of("1.21.1").as_deref(), Some("1.21.1"));
        assert_eq!(topic_of("NeoForge").as_deref(), Some("neoforge"));
        assert!(is_game_version("1.20"));
        assert!(!is_game_version("24w14a"));
    }

    #[test]
    fn auth_only_for_own_host() {
        let dl = Downloader::new(1).unwrap();
        let g = Gitea::new(dl, "https://g.example/", "minecraft-mod", Some("t".into()));
        assert_eq!(g.auth_for("https://g.example/al/x/releases/download/v1/x.jar").as_deref(), Some("token t"));
        assert_eq!(g.auth_for("https://g.example.evil/x"), None);
        assert_eq!(g.auth_for("https://cdn.modrinth.com/x"), None);
    }

    #[test]
    fn readme_links_become_absolute() {
        let md = "![logo](./img/logo.png) see [docs](docs/a.md) and [site](https://x.y) <img src=\"shot.png\">";
        let out = absolutize(md, "RAW", "WEB");
        assert_eq!(out, "![logo](RAW/img/logo.png) see [docs](WEB/docs/a.md) and [site](https://x.y) <img src=\"RAW/shot.png\">");
    }

    /// Live round trip against a real server (creates and deletes a private
    /// repo): `NATSU_GITEA_URL=… NATSU_GITEA_TOKEN=… cargo test -p natsu-mods
    /// gitea_live -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn gitea_live() {
        use std::io::Write;
        let (Ok(url), Ok(token)) = (std::env::var("NATSU_GITEA_URL"), std::env::var("NATSU_GITEA_TOKEN")) else {
            panic!("set NATSU_GITEA_URL and NATSU_GITEA_TOKEN");
        };
        let dl = Downloader::new(4).unwrap();
        let topic = "natsupak-live-test";
        let g = Gitea::new(dl.clone(), &url, topic, Some(token)).with_owner(std::env::var("NATSU_GITEA_OWNER").ok());
        let user = g.whoami().await.unwrap();
        let repo = std::env::var("NATSU_GITEA_REPO").unwrap_or_else(|_| format!("natsupak-live-{}", std::process::id()));
        let dir = std::env::temp_dir().join(&repo);
        std::fs::create_dir_all(dir.join("inst/mods")).unwrap();
        let jar = dir.join("livemod-1.0.0.jar");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
            z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(br#"{"id":"livemod","name":"Live Mod","version":"1.0.0"}"#).unwrap();
            z.finish().unwrap();
        }
        let sha1 = natsu_download::sha1_file(&jar).unwrap();
        let publish = Publish {
            repo: repo.clone(),
            title: "Live Mod".into(),
            description: "Natsupak live test, safe to delete".into(),
            private: true,
            kind: ProjectType::Mod,
            version_number: "1.0.0".into(),
            version_type: "release".into(),
            loaders: vec!["fabric".into()],
            game_versions: vec!["1.21.1".into()],
            changelog: "First".into(),
            dependencies: vec![],
        };
        let created = std::sync::atomic::AtomicBool::new(false);
        let result = async {
            let done = g.publish(&publish, &jar, &sha1, None).await?;
            println!("published {} ({})", done.version_id, done.html_url);
            println!("created repo: {}", done.created_repo);
            created.store(done.created_repo, std::sync::atomic::Ordering::Relaxed);
            // Same file again is refused.
            assert!(g.publish(&publish, &jar, &sha1, None).await.is_err());
            let q = SearchQuery { source: crate::modrinth::Source::Gitea, query: "live mod".into(), ..Default::default() };
            let hits = g.search(&q).await?;
            println!("search: {} hit(s)", hits.total_hits);
            let hit = hits.hits.iter().find(|h| h.project_id == done.project_id).expect("found by search");
            assert_eq!(hit.title, "Live Mod");
            assert_eq!(hit.versions, ["1.21.1"]);
            let project = g.project(&done.project_id).await?;
            println!("project: {} by {:?}, body {} chars", project.title, project.team, project.body.len());
            let by_hash = g.versions_by_hash(std::slice::from_ref(&sha1)).await?;
            assert_eq!(by_hash[&sha1].id, done.version_id);
            // Install through the catalog: downloads the private asset with the token.
            let cat = crate::Catalog::new(crate::Modrinth::new(dl.clone()), Some(g.clone()));
            let data = natsu_core::paths::DataDir::new(dir.join("data"));
            let target = crate::Target {
                instance_dir: dir.join("inst"),
                game_dir: dir.join("inst"),
                minecraft: "1.21.1".into(),
                loader: Some(natsu_core::instance::LoaderKind::Fabric),
                shared: None,
            };
            let report = crate::content::install(
                &cat,
                &data,
                &target,
                &[crate::Request { project_id: done.project_id.clone(), version_id: None }],
                None,
            )
            .await?;
            println!("installed: {:?}", report.installed.iter().map(|i| &i.file).collect::<Vec<_>>());
            assert_eq!(natsu_download::sha1_file(&dir.join("inst/mods/livemod-1.0.0.jar")).unwrap(), sha1);
            Ok::<_, Error>(())
        }
        .await;
        // Only a repo this test created is deleted (never an existing one).
        if created.load(std::sync::atomic::Ordering::Relaxed) {
            let del = format!("/repos/{user}/{repo}");
            let deleted = g.send(g.request(Method::DELETE, &del), &del).await;
            println!("deleted test repo: {}", deleted.is_ok());
        } else {
            println!("left {user}/{repo} in place (not created by this test); delete its test release by hand");
        }
        std::fs::remove_dir_all(&dir).ok();
        result.unwrap();
    }
}
