//! Every content source behind one Modrinth-shaped interface. Ids starting
//! with `gitea:` go to the configured Gitea server, `curseforge:` to
//! CurseForge, all others to Modrinth, so install, dependencies, updates and
//! the UI work the same for every source.

use std::collections::HashMap;

use natsu_core::{Error, Result};
use natsu_download::Downloader;

use crate::{
    cfbrowse::is_curseforge_id,
    curseforge::CurseForge,
    gitea::{Gitea, is_gitea_id},
    modrinth::{Category, Modrinth, Project, SearchQuery, SearchResults, Source, Version},
};

#[derive(Clone)]
pub struct Catalog {
    pub modrinth: Modrinth,
    pub gitea: Option<Gitea>,
    pub curseforge: Option<CurseForge>,
}

impl From<Modrinth> for Catalog {
    fn from(modrinth: Modrinth) -> Self {
        Self {
            modrinth,
            gitea: None,
            curseforge: None,
        }
    }
}

impl From<&Modrinth> for Catalog {
    fn from(modrinth: &Modrinth) -> Self {
        modrinth.clone().into()
    }
}

impl Catalog {
    pub fn new(modrinth: Modrinth, gitea: Option<Gitea>) -> Self {
        Self {
            modrinth,
            gitea,
            curseforge: None,
        }
    }

    pub fn with_curseforge(mut self, cf: Option<CurseForge>) -> Self {
        self.curseforge = cf;
        self
    }

    pub fn downloader(&self) -> &Downloader {
        self.modrinth.downloader()
    }

    pub fn gitea(&self) -> Result<&Gitea> {
        self.gitea.as_ref().ok_or_else(|| {
            Error::Invalid("This content comes from Gitea, which is not set up (Settings → Gitea)".into())
        })
    }

    pub fn curseforge(&self) -> Result<&CurseForge> {
        self.curseforge.as_ref().ok_or_else(|| {
            Error::Invalid("This content comes from CurseForge, which needs an API key (`natsu curseforge-key <key>`)".into())
        })
    }

    /// The `Authorization` header a download URL needs, if any.
    pub fn auth_for(&self, url: &str) -> Option<String> {
        self.gitea.as_ref()?.auth_for(url)
    }

    pub async fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        match q.source {
            Source::Modrinth => self.modrinth.search(q).await,
            Source::CurseForge => self.curseforge()?.search(q).await,
            Source::Gitea => self.gitea()?.search(q).await,
        }
    }

    /// Search categories of a source.
    pub async fn categories(&self, source: Source) -> Result<Vec<Category>> {
        match source {
            Source::Modrinth => self.modrinth.categories().await,
            Source::CurseForge => self.curseforge()?.categories().await,
            Source::Gitea => Ok(Vec::new()),
        }
    }

    pub async fn project(&self, id: &str) -> Result<Project> {
        if is_gitea_id(id) {
            self.gitea()?.project(id).await
        } else if is_curseforge_id(id) {
            self.curseforge()?.project(id).await
        } else {
            self.modrinth.project(id).await
        }
    }

    pub async fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        let (gitea, rest): (Vec<String>, Vec<String>) = ids.iter().cloned().partition(|i| is_gitea_id(i));
        let (cf, modrinth): (Vec<String>, Vec<String>) = rest.into_iter().partition(|i| is_curseforge_id(i));
        let mut out = self.modrinth.projects(&modrinth).await?;
        if !gitea.is_empty()
            && let Some(g) = &self.gitea
        {
            out.extend(g.projects(&gitea).await.unwrap_or_default());
        }
        if !cf.is_empty()
            && let Some(c) = &self.curseforge
        {
            out.extend(c.projects(&cf).await.unwrap_or_default());
        }
        Ok(out)
    }

    pub async fn versions(&self, id: &str, loaders: &[String], game_versions: &[String]) -> Result<Vec<Version>> {
        if is_gitea_id(id) {
            self.gitea()?.versions(id, loaders, game_versions).await
        } else if is_curseforge_id(id) {
            self.curseforge()?.versions(id, loaders, game_versions).await
        } else {
            self.modrinth.versions(id, loaders, game_versions).await
        }
    }

    pub async fn version(&self, id: &str) -> Result<Version> {
        if is_gitea_id(id) {
            self.gitea()?.version(id).await
        } else if is_curseforge_id(id) {
            self.curseforge()?.version(id).await
        } else {
            self.modrinth.version(id).await
        }
    }

    /// The project's author: the Modrinth owner, the Gitea repo owner or the
    /// first CurseForge author.
    pub async fn author(&self, project: &Project) -> Option<String> {
        if is_gitea_id(&project.id) || is_curseforge_id(&project.id) {
            return project.team.clone();
        }
        let mut members = self.modrinth.members(&project.id).await.ok()?;
        members.sort_by_key(|m| (m.role != "Owner", m.ordering));
        members.into_iter().next().map(|m| m.user.username)
    }

    /// Identifies files by SHA-1 on Modrinth, then on Gitea. Fails only if
    /// Modrinth fails (Gitea is best effort). CurseForge identifies files by
    /// fingerprint instead (`content::fill_curseforge`).
    pub async fn versions_by_hash(&self, sha1s: &[String]) -> Result<HashMap<String, Version>> {
        let mut found = self.modrinth.versions_by_hash(sha1s).await?;
        if let Some(g) = &self.gitea {
            let rest: Vec<String> = sha1s.iter().filter(|h| !found.contains_key(*h)).cloned().collect();
            if !rest.is_empty()
                && let Ok(more) = g.versions_by_hash(&rest).await
            {
                found.extend(more);
            }
        }
        Ok(found)
    }

    /// A download URL for a CurseForge file whose author turned off
    /// third-party downloads: the identical file (same SHA-1) on Modrinth.
    /// Otherwise an error that points to the page to download it by hand.
    pub async fn fill_blocked_url(&self, version: &mut Version) -> Result<()> {
        let Some(file) = version.files.iter_mut().find(|f| f.url.is_empty()) else {
            return Ok(());
        };
        if !file.hashes.sha1.is_empty()
            && let Ok(mut found) = self.modrinth.versions_by_hash(std::slice::from_ref(&file.hashes.sha1)).await
            && let Some(v) = found.remove(&file.hashes.sha1)
            && let Some(f) = v.files.iter().find(|f| f.hashes.sha1 == file.hashes.sha1)
        {
            file.url = f.url.clone();
            return Ok(());
        }
        let page = match &self.curseforge {
            Some(cf) => cf.file_page(&version.id).await,
            None => None,
        };
        Err(Error::Invalid(format!(
            "The author of {} allows downloads only on CurseForge's website. Download it from {} and add it to the instance yourself.",
            file.filename,
            page.as_deref().unwrap_or("curseforge.com")
        )))
    }
}
