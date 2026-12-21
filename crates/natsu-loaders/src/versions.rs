//! Available loader versions for a Minecraft version, newest first.

use std::{cmp::Ordering, collections::HashMap};

use natsu_core::{Result, instance::LoaderKind};
use natsu_download::Downloader;
use serde::{Deserialize, Serialize};

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3";
const FORGE_METADATA: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
const FORGE_PROMOTIONS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEOFORGE_VERSIONS: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
/// NeoForge for 1.20.1 was published under the old `forge` artifact.
const NEOFORGE_1201_VERSIONS: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LoaderVersion {
    /// Stored in `instance.toml` (full Maven version for Forge/NeoForge).
    pub version: String,
    /// What to show: the loader's own version number.
    pub display: String,
    pub stable: bool,
    /// The one to preselect: Forge's promoted build, else the newest stable.
    pub recommended: bool,
}

#[derive(Deserialize)]
struct MetaEntry {
    loader: MetaLoader,
}

#[derive(Deserialize)]
struct MetaLoader {
    version: String,
}

#[derive(Deserialize)]
struct Promotions {
    promos: HashMap<String, String>,
}

#[derive(Deserialize)]
struct MavenVersions {
    versions: Vec<String>,
}

/// Lists the loader builds for `minecraft`. An empty list means the loader
/// does not support that Minecraft version.
pub async fn list_versions(dl: &Downloader, kind: LoaderKind, minecraft: &str) -> Result<Vec<LoaderVersion>> {
    let mut out = match kind {
        LoaderKind::Fabric | LoaderKind::Quilt => {
            let base = if kind == LoaderKind::Fabric { FABRIC_META } else { QUILT_META };
            let entries: Vec<MetaEntry> = match dl.get_json(&format!("{base}/versions/loader/{}", crate::seg(minecraft))).await {
                Ok(e) => e,
                // The meta servers answer 400/404 for versions they don't support.
                Err(natsu_download::Error::Http { source, .. })
                    if source.status().is_some_and(|s| s.is_client_error()) =>
                {
                    return Ok(Vec::new());
                }
                Err(e) => return Err(e.into()),
            };
            let mut v: Vec<LoaderVersion> = entries
                .into_iter()
                .map(|e| LoaderVersion {
                    // Fabric's `stable` flag only marks the newest build.
                    stable: !is_prerelease(&e.loader.version),
                    display: e.loader.version.clone(),
                    version: e.loader.version,
                    recommended: false,
                })
                .collect();
            // Quilt's list is not ordered by version.
            v.sort_by(|a, b| compare_versions(&b.version, &a.version));
            v
        }
        LoaderKind::Forge => {
            let all: HashMap<String, Vec<String>> = dl.get_json(FORGE_METADATA).await?;
            let promos = dl.get_json::<Promotions>(FORGE_PROMOTIONS).await.map(|p| p.promos).unwrap_or_default();
            let recommended = promos
                .get(&format!("{minecraft}-recommended"))
                .or_else(|| promos.get(&format!("{minecraft}-latest")));
            all.get(minecraft)
                .into_iter()
                .flatten()
                .rev()
                .map(|full| {
                    let display = short(full, minecraft);
                    LoaderVersion {
                        recommended: recommended == Some(&display),
                        version: full.clone(),
                        display,
                        stable: true,
                    }
                })
                .collect()
        }
        LoaderKind::NeoForge => {
            let (url, prefix) = if minecraft == "1.20.1" {
                (NEOFORGE_1201_VERSIONS, "1.20.1-".to_owned())
            } else {
                match neoforge_prefix(minecraft) {
                    Some(p) => (NEOFORGE_VERSIONS, p),
                    None => return Ok(Vec::new()),
                }
            };
            let list: MavenVersions = dl.get_json(url).await?;
            let mut v: Vec<LoaderVersion> = list
                .versions
                .into_iter()
                .filter(|v| v.starts_with(&prefix))
                .map(|v| LoaderVersion {
                    display: short(&v, minecraft),
                    stable: !is_prerelease(&v),
                    version: v,
                    recommended: false,
                })
                .collect();
            v.sort_by(|a, b| compare_versions(&b.version, &a.version));
            v
        }
    };
    if !out.iter().any(|v| v.recommended)
        && let Some(v) = out.iter_mut().find(|v| v.stable)
    {
        v.recommended = true;
    }
    if !out.iter().any(|v| v.recommended)
        && let Some(v) = out.first_mut()
    {
        v.recommended = true;
    }
    Ok(out)
}

fn short(full: &str, minecraft: &str) -> String {
    let v = full.strip_prefix(&format!("{minecraft}-")).unwrap_or(full);
    v.strip_suffix(&format!("-{minecraft}")).unwrap_or(v).to_owned()
}

/// NeoForge numbers releases after Minecraft: 1.21.1 → `21.1.x`,
/// 1.21 → `21.0.x`, and since the year-based scheme 26.1.2 → `26.1.2.x`,
/// 26.3 → `26.3.0.x`.
pub fn neoforge_prefix(minecraft: &str) -> Option<String> {
    let parts: Vec<&str> = minecraft.split('.').collect();
    if parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None; // snapshots and pre-releases
    }
    match parts.as_slice() {
        ["1", major, rest @ ..] if rest.len() <= 1 => {
            if major.parse::<u32>().ok()? < 20 {
                return None;
            }
            Some(format!("{major}.{}.", rest.first().unwrap_or(&"0")))
        }
        [year, minor, rest @ ..] if *year != "1" && rest.len() <= 1 => {
            Some(format!("{year}.{minor}.{}.", rest.first().unwrap_or(&"0")))
        }
        _ => None,
    }
}

fn is_prerelease(v: &str) -> bool {
    let l = v.to_ascii_lowercase();
    ["alpha", "beta", "pre", "rc", "snapshot"].iter().any(|t| l.contains(t))
}

/// Numeric-aware version ordering; a release sorts after its pre-releases.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn split(v: &str) -> (Vec<u64>, Option<&str>) {
        let (core, pre) = match v.find(['-', '+']) {
            Some(i) if v[i..].starts_with('-') => (&v[..i], Some(&v[i + 1..])),
            Some(i) => (&v[..i], None),
            None => (v, None),
        };
        (core.split('.').map(|n| n.parse().unwrap_or(0)).collect(), pre)
    }
    fn nums(s: &str) -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
    }
    /// alpha < beta < pre < rc; other tags sort with their numbers only.
    fn stage(s: &str) -> u8 {
        let l = s.to_ascii_lowercase();
        if l.starts_with("alpha") {
            0
        } else if l.starts_with("beta") {
            1
        } else if l.starts_with("pre") {
            2
        } else if l.starts_with("rc") {
            3
        } else {
            4
        }
    }
    let (ca, pa) = split(a);
    let (cb, pb) = split(b);
    ca.cmp(&cb).then_with(|| match (pa, pb) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => stage(x).cmp(&stage(y)).then_with(|| nums(x).cmp(&nums(y))).then_with(|| x.cmp(y)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_prefixes() {
        assert_eq!(neoforge_prefix("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_prefix("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_prefix("1.20.4").as_deref(), Some("20.4."));
        assert_eq!(neoforge_prefix("26.3").as_deref(), Some("26.3.0."));
        assert_eq!(neoforge_prefix("26.1.2").as_deref(), Some("26.1.2."));
        assert_eq!(neoforge_prefix("1.12.2"), None);
        assert_eq!(neoforge_prefix("24w14a"), None);
    }

    #[test]
    fn version_order() {
        assert_eq!(compare_versions("0.27.1", "0.20.0-beta.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.20.0", "0.20.0-beta.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.20.0-beta.10", "0.20.0-beta.9"), Ordering::Greater);
        assert_eq!(compare_versions("21.1.100", "21.1.99"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0-beta.2", "1.0.0-alpha.10"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0-beta.9"), Ordering::Greater);
        assert_eq!(short("1.7.10-10.13.4.1614-1.7.10", "1.7.10"), "10.13.4.1614");
    }
}
