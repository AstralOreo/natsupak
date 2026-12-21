//! Making a version launchable: version JSON, client jar, libraries, logging
//! config, assets and Java runtime (spec §4 steps 1–4).

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use natsu_download::{DownloadItem, Downloader, Progress, ProgressFn};

use crate::{
    Error, Result,
    error::IoContext,
    assets::{AssetIndex, install_assets},
    java::ensure_runtime,
    libraries::{ResolvedLibraries, resolve_libraries},
    manifest::fetch_manifest,
    paths::DataDir,
    version::{Features, VersionJson},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Version,
    /// Installing a mod loader profile (downloads, Forge processors).
    Loader,
    Libraries,
    Assets,
    Java,
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Version => "version",
            Self::Loader => "loader",
            Self::Libraries => "libraries",
            Self::Assets => "assets",
            Self::Java => "java",
        })
    }
}

#[derive(Debug, Clone)]
pub enum TaskEvent {
    Stage(Stage),
    Progress(Stage, Progress),
    /// Something the user should know that does not stop the task.
    Warning(String),
}

/// Optional sink for task events (becomes `task:progress` in the UI).
#[derive(Clone, Default)]
pub struct Events(Option<Arc<dyn Fn(TaskEvent) + Send + Sync>>);

impl Events {
    pub fn new(f: impl Fn(TaskEvent) + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(f)))
    }

    pub fn stage(&self, stage: Stage) {
        if let Some(f) = &self.0 {
            f(TaskEvent::Stage(stage));
        }
    }

    pub fn warn(&self, text: impl Into<String>) {
        if let Some(f) = &self.0 {
            f(TaskEvent::Warning(text.into()));
        }
    }

    pub fn progress(&self, stage: Stage) -> Option<ProgressFn> {
        let f = self.0.clone()?;
        Some(Arc::new(move |p| f(TaskEvent::Progress(stage, p))))
    }
}

/// Everything needed to build the launch command for a version.
#[derive(Debug, Clone)]
pub struct PreparedVersion {
    pub version: VersionJson,
    pub client_jar: PathBuf,
    pub libraries: ResolvedLibraries,
    pub assets: Option<(String, AssetIndex)>,
    pub log_config: Option<PathBuf>,
    pub java: PathBuf,
}

fn check_id(what: &str, id: &str) -> Result<()> {
    if crate::paths::valid_id(id) {
        Ok(())
    } else {
        Err(Error::Invalid(format!("invalid {what} id `{id}`")))
    }
}

/// Resolves aliases (`release`, `snapshot`) to a concrete version id.
pub async fn resolve_version_id(dl: &Downloader, data: &DataDir, id: &str) -> Result<String> {
    let manifest = fetch_manifest(dl, data).await?;
    manifest
        .get(id)
        .map(|e| e.id.clone())
        .ok_or_else(|| Error::UnknownVersion(id.to_owned()))
}

/// Ensures `versions/<id>/<id>.json` is present and current, then parses it.
/// Versions missing from the manifest (custom/loader profiles) are loaded
/// from disk.
pub async fn load_version(dl: &Downloader, data: &DataDir, id: &str) -> Result<VersionJson> {
    check_id("version", id)?;
    let mut path = data.version_json(id);
    let manifest = fetch_manifest(dl, data).await;
    match manifest.as_ref().ok().and_then(|m| m.get(id)) {
        Some(entry) => {
            // An alias (`release`, `snapshot`) is stored under the real id.
            check_id("version", &entry.id)?;
            path = data.version_json(&entry.id);
            dl.download(DownloadItem::new(&entry.url, &path).sha1(entry.sha1.clone()))
                .await?
        }
        None if path.is_file() => {}
        None => {
            return Err(match manifest {
                Err(e) => e,
                Ok(_) => Error::UnknownVersion(id.to_owned()),
            });
        }
    }
    VersionJson::load(&path)
}

/// Loads a version and every profile it inherits from, merged into one.
/// Also returns the id of the ancestor whose client jar is used.
pub async fn resolve_version(dl: &Downloader, data: &DataDir, id: &str) -> Result<(VersionJson, String)> {
    let mut chain = vec![load_version(dl, data, id).await?];
    while let Some(parent) = chain.last().and_then(|v| v.inherits_from.clone()) {
        if chain.len() > 8 || chain.iter().any(|v| v.id == parent) {
            return Err(Error::Invalid(format!("version `{id}` has an inheritance loop")));
        }
        chain.push(load_version(dl, data, &parent).await?);
    }
    let root = chain.pop().expect("chain is never empty");
    let jar_owner = root.id.clone();
    let merged = chain.into_iter().rev().fold(root, VersionJson::merge_child);
    Ok((merged, jar_owner))
}

/// Gives a loader profile its own copy of the vanilla client jar at
/// `versions/<id>/<id>.jar`, as the vanilla launcher does. Modern Forge
/// relies on that name (`-DignoreList=…,${version_name}.jar`). Hard-linked
/// when possible, so it costs no space.
fn link_client_jar(src: &Path, dest: &Path) -> Result<PathBuf> {
    // Linked already, or a copy of the same jar (the vanilla jar for a
    // given version never changes size without changing content).
    let same = |a: &Path, b: &Path| match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.len() == y.len(),
        _ => false,
    };
    if same(src, dest) {
        return Ok(dest.to_owned());
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).at(dir)?;
    }
    let _ = std::fs::remove_file(dest);
    if std::fs::hard_link(src, dest).is_err() {
        std::fs::copy(src, dest).at(dest)?;
    }
    Ok(dest.to_owned())
}

/// Downloads everything a version needs. `java_override` skips the Mojang
/// runtime download.
pub async fn prepare_version(
    dl: &Downloader,
    data: &DataDir,
    id: &str,
    features: &Features,
    java_override: Option<PathBuf>,
    events: &Events,
) -> Result<PreparedVersion> {
    events.stage(Stage::Version);
    let (version, jar_owner) = resolve_version(dl, data, id).await?;

    events.stage(Stage::Libraries);
    let libraries = resolve_libraries(&version, data, features)?;
    let mut items = libraries.downloads.clone();

    let client_jar = data.client_jar(&jar_owner);
    let client = version
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .ok_or_else(|| Error::Invalid(format!("version `{}` has no client download", version.id)))?;
    items.push(
        DownloadItem::new(&client.url, &client_jar)
            .sha1(client.sha1.clone())
            .size(client.size),
    );

    if let Some(c) = version.logging.as_ref().and_then(|l| l.client.as_ref()) {
        check_id("logging config", &c.file.id)?;
    }
    if let Some(index) = &version.asset_index {
        check_id("asset index", &index.id)?;
    }
    let log_config = version.logging.as_ref().and_then(|l| l.client.as_ref()).map(|c| {
        let path = data.log_config(&c.file.id);
        items.push(
            DownloadItem::new(&c.file.url, &path)
                .sha1(Some(c.file.sha1.clone()))
                .size(Some(c.file.size)),
        );
        path
    });
    dl.download_all(items, events.progress(Stage::Libraries)).await?;
    let client_jar = if jar_owner == version.id {
        client_jar
    } else {
        link_client_jar(&client_jar, &data.client_jar(&version.id))?
    };

    events.stage(Stage::Assets);
    let assets = match &version.asset_index {
        Some(index_ref) => {
            let index = install_assets(dl, data, index_ref, events.progress(Stage::Assets)).await?;
            Some((index_ref.id.clone(), index))
        }
        None => None,
    };

    events.stage(Stage::Java);
    let java = match java_override {
        Some(path) => path,
        None => {
            let req = version.java_requirement();
            ensure_runtime(dl, data, &req.component, events.progress(Stage::Java)).await?
        }
    };

    Ok(PreparedVersion {
        version,
        client_jar,
        libraries,
        assets,
        log_config,
        java,
    })
}
