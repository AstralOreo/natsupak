//! Asset index and objects, including the legacy `virtual` and
//! `map_to_resources` layouts used by pre-1.7.3 versions.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use natsu_download::{DownloadItem, Downloader, ProgressFn};
use serde::Deserialize;

use crate::{
    Error, Result,
    error::{IoContext, read_json},
    paths::{DataDir, safe_join},
    version::AssetIndexRef,
};

pub const RESOURCES_URL: &str = "https://resources.download.minecraft.net";

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndex {
    #[serde(default)]
    pub objects: BTreeMap<String, AssetObject>,
    /// 1.6-era: objects are also laid out by name under `assets/virtual/<id>`.
    #[serde(default, rename = "virtual")]
    pub is_virtual: bool,
    /// Pre-1.6: objects are laid out by name under `<gameDir>/resources`.
    #[serde(default)]
    pub map_to_resources: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

impl AssetObject {
    fn rel_path(&self) -> String {
        // Hashes are checked at install; never panic on a bad one anyway.
        format!("{}/{}", self.hash.get(..2).unwrap_or("00"), self.hash)
    }
}

/// Downloads the index and every object it lists.
pub async fn install_assets(
    dl: &Downloader,
    data: &DataDir,
    index_ref: &AssetIndexRef,
    progress: Option<ProgressFn>,
) -> Result<AssetIndex> {
    let index_path = data.asset_index(&index_ref.id);
    dl.download(
        DownloadItem::new(&index_ref.url, &index_path)
            .sha1(Some(index_ref.sha1.clone()))
            .size(Some(index_ref.size)),
    )
    .await?;
    let index: AssetIndex = read_json(&index_path)?;

    let objects = data.asset_objects();
    let mut items = Vec::with_capacity(index.objects.len());
    for (name, obj) in &index.objects {
        if obj.hash.len() != 40 || !obj.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Invalid(format!("asset `{name}` has an invalid hash")));
        }
        let rel = obj.rel_path();
        items.push(
            // Named by their hash and checked when downloaded: an existing
            // object of the right size is not hashed again on every launch.
            DownloadItem::new(format!("{RESOURCES_URL}/{rel}"), objects.join(&rel))
                .sha1(Some(obj.hash.clone()))
                .size(Some(obj.size))
                .trust_size(true),
        );
    }
    dl.download_all(items, progress).await?;
    Ok(index)
}

/// Directory passed as `${game_assets}`: where legacy versions expect assets
/// laid out by name. For modern versions this is the assets root.
pub fn game_assets_dir(data: &DataDir, index_id: &str, index: &AssetIndex, game_dir: &Path) -> PathBuf {
    if index.map_to_resources {
        game_dir.join("resources")
    } else if index.is_virtual {
        data.asset_virtual(index_id)
    } else {
        data.assets()
    }
}

/// Lays out objects by name for legacy versions (hard link, copy fallback).
pub fn materialize_legacy_assets(
    data: &DataDir,
    index_id: &str,
    index: &AssetIndex,
    game_dir: &Path,
) -> Result<()> {
    if !index.is_virtual && !index.map_to_resources {
        return Ok(());
    }
    let target = game_assets_dir(data, index_id, index, game_dir);
    let objects = data.asset_objects();
    for (name, obj) in &index.objects {
        let Some(dest) = safe_join(&target, name) else {
            continue;
        };
        if fs::metadata(&dest).is_ok_and(|m| m.len() == obj.size) {
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        let src = objects.join(obj.rel_path());
        let _ = fs::remove_file(&dest);
        // `resources/` in the game folder belongs to the game, which may
        // change files there: a copy, so the shared cache stays intact.
        if index.map_to_resources || fs::hard_link(&src, &dest).is_err() {
            fs::copy(&src, &dest).at(&dest)?;
        }
    }
    Ok(())
}
