//! Mojang version manifest, cached on disk for offline use.

use natsu_download::Downloader;
use serde::{Deserialize, Serialize};

use crate::{
    error::{IoContext, Result, read_json},
    paths::DataDir,
};

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: Latest,
    pub versions: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub id: String,
    /// `release`, `snapshot`, `old_beta` or `old_alpha`.
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub time: String,
    pub release_time: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

impl VersionManifest {
    /// Looks up a version id; `release`/`latest` and `snapshot` are aliases
    /// for the newest of each.
    pub fn get(&self, id: &str) -> Option<&ManifestEntry> {
        let id = match id {
            "release" | "latest" => self.latest.release.as_str(),
            "snapshot" => self.latest.snapshot.as_str(),
            other => other,
        };
        self.versions.iter().find(|v| v.id == id)
    }
}

/// Fetches the manifest and refreshes the on-disk copy; falls back to the
/// cached copy when the network is unavailable.
pub async fn fetch_manifest(dl: &Downloader, data: &DataDir) -> Result<VersionManifest> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    // One launch reads it once per inherited profile: reuse a fresh copy.
    static RECENT: Mutex<Option<(Instant, VersionManifest)>> = Mutex::new(None);
    if let Some((at, m)) = RECENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        && at.elapsed() < Duration::from_secs(60)
    {
        return Ok(m.clone());
    }
    let path = data.version_manifest();
    match dl.get_bytes(VERSION_MANIFEST_URL).await {
        Ok(bytes) => {
            let manifest: VersionManifest =
                serde_json::from_slice(&bytes).map_err(|source| crate::Error::Json {
                    path: path.clone(),
                    source,
                })?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).at(parent)?;
            }
            std::fs::write(&path, &bytes).at(&path)?;
            *RECENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), manifest.clone()));
            Ok(manifest)
        }
        Err(net) if path.exists() => read_json(&path).or(Err(net.into())),
        Err(net) => Err(net.into()),
    }
}
