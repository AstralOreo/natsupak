//! Fabric and Quilt: the meta servers hand out a ready-made launch profile.

use natsu_core::{Result, instance::LoaderKind, paths::DataDir};
use natsu_download::Downloader;
use serde_json::Value;

use crate::{
    versions::{FABRIC_META, QUILT_META},
    write_profile,
};

pub async fn install(
    dl: &Downloader,
    data: &DataDir,
    kind: LoaderKind,
    minecraft: &str,
    version: &str,
    id: &str,
) -> Result<()> {
    let base = if kind == LoaderKind::Quilt { QUILT_META } else { FABRIC_META };
    let mut profile: Value = dl
        .get_json(&format!(
            "{base}/versions/loader/{}/{}/profile/json",
            crate::seg(minecraft),
            crate::seg(version)
        ))
        .await?;
    profile["id"] = id.into();
    profile["inheritsFrom"] = minecraft.into();
    write_profile(data, id, &profile)
}
