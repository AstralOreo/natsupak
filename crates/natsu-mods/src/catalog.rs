//! Every content source behind one Modrinth-shaped interface. Ids starting
//! with `gitea:` go to the configured Gitea server, all others to Modrinth,
//! so install, dependencies, updates and the UI work the same for both.

use std::collections::HashMap;

use natsu_core::{Error, Result};
use natsu_download::Downloader;

use crate::{
    gitea::{Gitea, is_gitea_id},
    modrinth::{Modrinth, Project, SearchQuery, SearchResults, Source, Version},
};

#[derive(Clone)]
pub struct Catalog {
    pub modrinth: Modrinth,
    pub gitea: Option<Gitea>,
}

impl From<Modrinth> for Catalog {
    fn from(modrinth: Modrinth) -> Self {
        Self { modrinth, gitea: None }
    }
}

impl From<&Modrinth> for Catalog {
    fn from(modrinth: &Modrinth) -> Self {
        modrinth.clone().into()
    }
}

impl Catalog {
    pub fn new(modrinth: Modrinth, gitea: Option<Gitea>) -> Self {
        Self { modrinth, gitea }
    }

    pub fn downloader(&self) -> &Downloader {
        self.modrinth.downloader()
    }

    pub fn gitea(&self) -> Result<&Gitea> {
        self.gitea.as_ref().ok_or_else(|| {
            Error::Invalid("This content comes from Gitea, which is not set up (Settings → Gitea)".into())
        })
    }

    /// The `Authorization` header a download URL needs, if any.
    pub fn auth_for(&self, url: &str) -> Option<String> {
        self.gitea.as_ref()?.auth_for(url)
    }

    pub async fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        match q.source {
            Source::Modrinth => self.modrinth.search(q).await,
            Source::Gitea => self.gitea()?.search(q).await,
        }
    }

    pub async fn project(&self, id: &str) -> Result<Project> {
        if is_gitea_id(id) { self.gitea()?.project(id).await } else { self.modrinth.project(id).await }
    }

    pub async fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        let (gitea, modrinth): (Vec<String>, Vec<String>) = ids.iter().cloned().partition(|i| is_gitea_id(i));
        let mut out = self.modrinth.projects(&modrinth).await?;
        if !gitea.is_empty()
            && let Some(g) = &self.gitea
        {
            out.extend(g.projects(&gitea).await.unwrap_or_default());
        }
        Ok(out)
    }

    pub async fn versions(&self, id: &str, loaders: &[String], game_versions: &[String]) -> Result<Vec<Version>> {
        if is_gitea_id(id) {
            self.gitea()?.versions(id, loaders, game_versions).await
        } else {
            self.modrinth.versions(id, loaders, game_versions).await
        }
    }

    pub async fn version(&self, id: &str) -> Result<Version> {
        if is_gitea_id(id) { self.gitea()?.version(id).await } else { self.modrinth.version(id).await }
    }

    /// The project's author: the Modrinth owner, or the Gitea repo owner.
    pub async fn author(&self, project: &Project) -> Option<String> {
        if is_gitea_id(&project.id) {
            return project.team.clone();
        }
        let mut members = self.modrinth.members(&project.id).await.ok()?;
        members.sort_by_key(|m| (m.role != "Owner", m.ordering));
        members.into_iter().next().map(|m| m.user.username)
    }

    /// Identifies files by SHA-1 on Modrinth, then on Gitea. Fails only if
    /// Modrinth fails (Gitea is best effort).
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
}
