//! Library resolution: what to download, what goes on the classpath and
//! which jars hold natives to extract.

use std::{collections::HashSet, path::PathBuf};

use natsu_download::DownloadItem;

use crate::{
    Error, Result,
    paths::{DataDir, safe_join},
    version::{Features, Library, OS_NAME, VersionJson, arch_bits, rules_allow},
};

pub const MOJANG_LIBRARIES_URL: &str = "https://libraries.minecraft.net/";

#[derive(Debug, Clone, Default)]
pub struct ResolvedLibraries {
    pub downloads: Vec<DownloadItem>,
    /// Library jars in declaration order (client jar not included).
    pub classpath: Vec<PathBuf>,
    pub natives: Vec<NativeJar>,
}

#[derive(Debug, Clone)]
pub struct NativeJar {
    pub path: PathBuf,
    /// Entry-name prefixes to skip when extracting (e.g. `META-INF/`).
    pub exclude: Vec<String>,
}

pub fn resolve_libraries(
    version: &VersionJson,
    data: &DataDir,
    features: &Features,
) -> Result<ResolvedLibraries> {
    resolve_library_list(&version.libraries, data, features)
}

/// Same as [`resolve_libraries`] for a bare list (e.g. a Forge installer's
/// processor dependencies).
pub fn resolve_library_list(libraries: &[Library], data: &DataDir, features: &Features) -> Result<ResolvedLibraries> {
    let lib_root = data.libraries();
    let mut out = ResolvedLibraries::default();
    let mut on_classpath = HashSet::new();

    for lib in libraries
        .iter()
        .filter(|l| rules_allow(&l.rules, features) && l.clientreq != Some(false))
    {
        // Legacy natives (pre-1.19): a classifier jar that gets extracted.
        if let Some(classifier) = lib.natives.as_ref().and_then(|n| n.get(OS_NAME)) {
            let classifier = classifier.replace("${arch}", arch_bits());
            let file = lib
                .downloads
                .as_ref()
                .and_then(|d| d.classifiers.get(&classifier));
            let (rel, url, sha1, size) = match file {
                Some(f) => (
                    f.path.clone().or_else(|| maven_path(&lib.name, Some(&classifier))),
                    f.url.clone(),
                    f.sha1.clone(),
                    f.size,
                ),
                None => {
                    let rel = maven_path(&lib.name, Some(&classifier));
                    let url = rel.as_deref().map(|r| repo_url(lib, r)).unwrap_or_default();
                    (rel, url, None, None)
                }
            };
            let path = library_path(&lib_root, lib, rel)?;
            push_download(&mut out, &url, &path, sha1, size);
            out.natives.push(NativeJar {
                path,
                exclude: lib.extract.clone().unwrap_or_default().exclude,
            });
        }

        // Regular artifact on the classpath.
        let artifact = match &lib.downloads {
            Some(d) => d.artifact.as_ref().map(|a| {
                (
                    a.path.clone().or_else(|| maven_path(&lib.name, None)),
                    a.url.clone(),
                    a.sha1.clone(),
                    a.size,
                )
            }),
            // Old/loader style: plain maven coordinates.
            None if lib.natives.is_none() => {
                let rel = maven_path(&lib.name, None);
                let url = rel.as_deref().map(|r| repo_url(lib, r)).unwrap_or_default();
                Some((rel, url, lib.sha1.clone(), lib.size))
            }
            None => None,
        };
        if let Some((rel, url, sha1, size)) = artifact {
            let path = library_path(&lib_root, lib, rel)?;
            push_download(&mut out, &url, &path, sha1, size);
            if on_classpath.insert(path.clone()) {
                out.classpath.push(path);
            }
        }
    }
    Ok(out)
}

fn library_path(root: &std::path::Path, lib: &Library, rel: Option<String>) -> Result<PathBuf> {
    rel.and_then(|r| safe_join(root, &r))
        .ok_or_else(|| Error::Invalid(format!("library `{}` has an invalid path", lib.name)))
}

fn repo_url(lib: &Library, rel: &str) -> String {
    let base = lib.url.as_deref().unwrap_or(MOJANG_LIBRARIES_URL);
    format!("{}/{}", base.trim_end_matches('/'), rel)
}

fn push_download(
    out: &mut ResolvedLibraries,
    url: &str,
    path: &std::path::Path,
    sha1: Option<String>,
    size: Option<u64>,
) {
    // Some loader libraries have an empty URL: they are generated locally.
    if url.is_empty() {
        return;
    }
    out.downloads
        .push(DownloadItem::new(url, path).sha1(sha1).size(size));
}

/// `group:artifact:version[:classifier][@ext]` → repository-relative path.
/// An explicit `classifier` overrides one embedded in the coordinates.
pub fn maven_path(coords: &str, classifier: Option<&str>) -> Option<String> {
    let (coords, ext) = coords.split_once('@').unwrap_or((coords, "jar"));
    let mut parts = coords.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let classifier = classifier.or(parts.next());
    if group.is_empty() || artifact.is_empty() || version.is_empty() {
        return None;
    }
    let file = match classifier {
        Some(c) => format!("{artifact}-{version}-{c}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!("{}/{artifact}/{version}/{file}", group.replace('.', "/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3", None).as_deref(),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar")
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-linux", None).as_deref(),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar")
        );
        assert_eq!(
            maven_path("a.b:c:1.0@zip", Some("x")).as_deref(),
            Some("a/b/c/1.0/c-1.0-x.zip")
        );
        assert_eq!(maven_path("bad", None), None);
    }

    #[test]
    fn resolves_legacy_natives_and_rules() {
        let version: VersionJson = serde_json::from_str(
            &r#"{"id":"t","mainClass":"M","libraries":[
              {"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.0",
               "natives":{"linux":"natives-linux","osx":"natives-osx"},
               "extract":{"exclude":["META-INF/"]},
               "downloads":{"classifiers":{"natives-linux":{"path":"p/linux.jar","sha1":"aa","size":1,"url":"https://x/linux.jar"}}}},
              {"name":"a:mac-only:1","rules":[{"action":"allow","os":{"name":"osx"}}],
               "downloads":{"artifact":{"path":"a/mac.jar","url":"https://x/mac.jar"}}},
              {"name":"a:common:1","downloads":{"artifact":{"path":"a/common.jar","url":"https://x/common.jar"}}},
              {"name":"net.fabricmc:loader:0.1","url":"https://maven.fabricmc.net/"}
            ]}"#
            // The running OS's natives (the test stands for any OS).
            .replace(r#""natives":{"linux""#, &format!(r#""natives":{{"{OS_NAME}""#)),
        )
        .unwrap();
        let data = DataDir::new("/d");
        let r = resolve_libraries(&version, &data, &Features::default()).unwrap();
        assert_eq!(r.natives.len(), 1);
        assert_eq!(r.natives[0].path, PathBuf::from("/d/Install/libraries/p/linux.jar"));
        assert_eq!(r.natives[0].exclude, vec!["META-INF/".to_string()]);
        assert_eq!(
            r.classpath,
            vec![
                PathBuf::from("/d/Install/libraries/a/common.jar"),
                PathBuf::from("/d/Install/libraries/net/fabricmc/loader/0.1/loader-0.1.jar"),
            ]
        );
        assert_eq!(r.downloads.len(), 3);
        assert_eq!(
            r.downloads[2].url,
            "https://maven.fabricmc.net/net/fabricmc/loader/0.1/loader-0.1.jar"
        );
    }
}
