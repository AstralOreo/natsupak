//! Mojang-distributed Java runtimes (`runtimes/<component>/`).

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

use natsu_download::{DownloadItem, Downloader, ProgressFn};
use serde::Deserialize;

use crate::{
    Error, Result,
    error::IoContext,
    paths::{DataDir, safe_join},
};

pub const RUNTIME_INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// Written after a complete install; holds the manifest SHA-1.
const MARKER: &str = ".natsu-runtime";

/// platform → component → entries
type RuntimeIndex = HashMap<String, HashMap<String, Vec<RuntimeEntry>>>;

#[derive(Debug, Deserialize)]
struct RuntimeEntry {
    manifest: ManifestRef,
    version: RuntimeVersion,
}

#[derive(Debug, Deserialize)]
struct ManifestRef {
    sha1: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct RuntimeVersion {
    name: String,
}

#[derive(Debug, Deserialize)]
struct RuntimeManifest {
    files: BTreeMap<String, RuntimeFile>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum RuntimeFile {
    File {
        downloads: RuntimeDownloads,
        #[serde(default)]
        executable: bool,
    },
    Directory,
    Link {
        target: String,
    },
}

#[derive(Debug, Deserialize)]
struct RuntimeDownloads {
    raw: RawFile,
}

#[derive(Debug, Deserialize)]
struct RawFile {
    sha1: String,
    size: u64,
    url: String,
}

fn platform_key() -> &'static str {
    match (cfg!(windows), std::env::consts::ARCH) {
        (true, "x86") => "windows-x86",
        (true, "aarch64") => "windows-arm64",
        (true, _) => "windows-x64",
        (false, _) if cfg!(target_os = "macos") => {
            if std::env::consts::ARCH == "aarch64" { "mac-os-arm64" } else { "mac-os" }
        }
        (false, "x86") => "linux-i386",
        (false, "x86_64") => "linux",
        // Mojang ships no runtime for other Linux CPUs (ARM): asking for
        // one fails with "no Java runtime", so a Java path must be set.
        (false, _) => "linux-unsupported",
    }
}

/// `bin/java` (`bin\java.exe` on Windows; the game is started without a
/// console window, so the console `java.exe` still keeps its output).
pub fn java_binary(data: &DataDir, component: &str) -> PathBuf {
    data.runtime(component).join("bin").join(JAVA_EXE)
}

pub const JAVA_EXE: &str = if cfg!(windows) { "java.exe" } else { "java" };

/// Whether the link at `link` pointing to `target` (relative to the link's
/// folder) stays inside `root`, judged on the path text alone.
fn link_stays_inside(root: &Path, link: &Path, target: &str) -> bool {
    use std::path::Component;
    let t = Path::new(target);
    if t.is_absolute() || t.has_root() {
        return false;
    }
    let Some(parent) = link.parent().and_then(|p| p.strip_prefix(root).ok()) else { return false };
    let mut depth = parent.components().count() as i64;
    for c in t.components() {
        match c {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            _ => return false,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

/// Installs (or updates) a runtime component and returns its `java` binary.
/// Offline, an already-installed runtime is used as is.
pub async fn ensure_runtime(
    dl: &Downloader,
    data: &DataDir,
    component: &str,
    progress: Option<ProgressFn>,
) -> Result<PathBuf> {
    if !crate::paths::valid_id(component) {
        return Err(Error::Invalid(format!("invalid runtime component `{component}`")));
    }
    let dir = data.runtime(component);
    let java = java_binary(data, component);
    let marker = dir.join(MARKER);
    let installed = fs::read_to_string(&marker).ok();

    let index: RuntimeIndex = match dl.get_json(RUNTIME_INDEX_URL).await {
        Ok(index) => index,
        Err(_) if installed.is_some() && java.exists() => return Ok(java),
        Err(e) => return Err(e.into()),
    };
    let platform = platform_key();
    let entry = index
        .get(platform)
        .and_then(|p| p.get(component))
        .and_then(|v| v.first())
        .ok_or_else(|| Error::NoJavaRuntime {
            component: component.into(),
            platform: platform.into(),
        })?;
    if installed.as_deref().map(str::trim) == Some(entry.manifest.sha1.as_str()) && java.exists() {
        return Ok(java);
    }

    let manifest: RuntimeManifest = dl.get_json(&entry.manifest.url).await?;
    let mut items = Vec::new();
    let mut links = Vec::new();
    for (rel, file) in &manifest.files {
        let path = safe_join(&dir, rel)
            .ok_or_else(|| Error::Invalid(format!("runtime file `{rel}` has an invalid path")))?;
        match file {
            RuntimeFile::Directory => fs::create_dir_all(&path).at(&path)?,
            RuntimeFile::File { downloads, executable } => items.push(
                DownloadItem::new(&downloads.raw.url, path)
                    .sha1(Some(downloads.raw.sha1.clone()))
                    .size(Some(downloads.raw.size))
                    .executable(*executable),
            ),
            RuntimeFile::Link { target } => {
                // A link may only point inside the runtime folder.
                if !link_stays_inside(&dir, &path, target) {
                    return Err(Error::Invalid(format!("runtime link `{rel}` points outside the runtime")));
                }
                links.push((path, target.clone()))
            }
        }
    }
    dl.download_all(items, progress).await?;
    for (path, target) in links {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        let _ = fs::remove_file(&path);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &path).at(&path)?;
        // Windows runtimes have no links; should one appear, copy its target.
        #[cfg(not(unix))]
        if let Some(src) = path.parent().map(|d| d.join(&target)).filter(|p| p.is_file()) {
            fs::copy(&src, &path).at(&path)?;
        }
    }
    if !java.exists() {
        return Err(Error::Invalid(format!(
            "runtime {component} {} has no bin/{JAVA_EXE}",
            entry.version.name
        )));
    }
    fs::write(&marker, &entry.manifest.sha1).at(&marker)?;
    Ok(java)
}

#[cfg(test)]
mod tests {
    use super::link_stays_inside;
    use std::path::Path;

    #[test]
    fn links_stay_inside_the_runtime() {
        let root = Path::new("/r/jre");
        assert!(link_stays_inside(root, &root.join("lib/a"), "b"));
        assert!(link_stays_inside(root, &root.join("lib/a"), "../bin/java"));
        assert!(!link_stays_inside(root, &root.join("lib/a"), "../../etc/passwd"));
        assert!(!link_stays_inside(root, &root.join("a"), "/etc/passwd"));
    }
}
