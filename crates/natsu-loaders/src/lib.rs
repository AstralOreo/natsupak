//! Mod loaders (spec §1, milestone M3): which builds exist for a Minecraft
//! version, and installing a build as a launch profile
//! `versions/<id>/<id>.json` that inherits from the vanilla version.
//! `natsu_core::install::prepare_version` then launches that profile like
//! any other version.

mod fabric;
mod forge;
mod versions;

use std::path::{Path, PathBuf};

use natsu_core::{
    Error, Result,
    install::{Events, Stage, load_version},
    instance::{Instance, Loader, LoaderKind},
    java::ensure_runtime,
    paths::DataDir,
};
use natsu_download::Downloader;
use serde_json::Value;

pub use forge::installer_url;
pub use versions::{LoaderVersion, compare_versions, list_versions, neoforge_prefix};

/// Written after a profile installed completely (Forge processors included).
const MARKER: &str = ".natsu-installed";

/// Percent-encodes one URL path segment (old version ids contain spaces).
pub(crate) fn seg(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~+".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn io_err(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

pub(crate) fn write_profile(data: &DataDir, id: &str, profile: &Value) -> Result<()> {
    let dir = data.version_dir(id);
    std::fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
    let path = data.version_json(id);
    let text = serde_json::to_vec_pretty(profile).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    std::fs::write(&path, text).map_err(|e| io_err(&path, e))
}

pub fn is_installed(data: &DataDir, id: &str) -> bool {
    data.version_dir(id).join(MARKER).is_file() && data.version_json(id).is_file()
}

/// Installs `loader` for `minecraft` unless already done and returns the
/// profile id to launch. `java` runs Forge's installer tools; by default the
/// Mojang runtime the Minecraft version asks for.
pub async fn ensure_installed(
    dl: &Downloader,
    data: &DataDir,
    minecraft: &str,
    loader: &Loader,
    java: Option<PathBuf>,
    events: &Events,
) -> Result<String> {
    let id = loader.profile_id(minecraft);
    if is_installed(data, &id) {
        return Ok(id);
    }
    events.stage(Stage::Loader);
    let _ = std::fs::remove_file(data.version_dir(&id).join(MARKER));
    match loader.kind {
        LoaderKind::Fabric | LoaderKind::Quilt => {
            fabric::install(dl, data, loader.kind, minecraft, &loader.version, &id).await?
        }
        LoaderKind::Forge | LoaderKind::NeoForge => {
            let java = match java {
                Some(j) => j,
                None => {
                    let req = load_version(dl, data, minecraft).await?.java_requirement();
                    ensure_runtime(dl, data, &req.component, events.progress(Stage::Loader)).await?
                }
            };
            forge::install(dl, data, loader.kind, minecraft, &loader.version, &id, &java, events).await?
        }
    }
    let marker = data.version_dir(&id).join(MARKER);
    std::fs::write(&marker, format!("{}\n", loader.version)).map_err(|e| io_err(&marker, e))?;
    Ok(id)
}

/// The version id to prepare and launch for an instance, installing its
/// loader first if needed.
pub async fn launch_version(dl: &Downloader, data: &DataDir, instance: &Instance, events: &Events) -> Result<String> {
    let cfg = &instance.config;
    match &cfg.loader {
        None => Ok(cfg.minecraft_version.clone()),
        Some(loader) => {
            ensure_installed(dl, data, &cfg.minecraft_version, loader, cfg.java.path.clone(), events).await
        }
    }
}
