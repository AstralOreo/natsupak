use std::path::{Path, PathBuf};

/// Layout of the launcher data directory (spec §3).
///
/// ```text
/// <root>/
///   instances/<id>/{instance.toml, minecraft/, natives/}
///   versions/<id>/{<id>.json, <id>.jar}
///   libraries/  assets/{indexes,objects,virtual,log_configs}/
///   runtimes/<component>/  cache/{installers}/
///   icons/      (instance icons, shared; instance.toml refers by file name)
///   accounts.json   (profile metadata only; tokens live in the keyring)
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn instance(&self, id: &str) -> PathBuf {
        self.instances().join(id)
    }

    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn version_manifest(&self) -> PathBuf {
        self.versions().join("version_manifest_v2.json")
    }

    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }

    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }

    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }

    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn asset_index(&self, id: &str) -> PathBuf {
        self.assets().join("indexes").join(format!("{id}.json"))
    }

    pub fn asset_objects(&self) -> PathBuf {
        self.assets().join("objects")
    }

    pub fn asset_virtual(&self, id: &str) -> PathBuf {
        self.assets().join("virtual").join(id)
    }

    pub fn log_config(&self, id: &str) -> PathBuf {
        self.assets().join("log_configs").join(id)
    }

    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn runtime(&self, component: &str) -> PathBuf {
        self.runtimes().join(component)
    }

    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Downloaded Forge/NeoForge installers.
    pub fn installers(&self) -> PathBuf {
        self.cache().join("installers")
    }

    pub fn icons(&self) -> PathBuf {
        self.root.join("icons")
    }

    pub fn accounts(&self) -> PathBuf {
        self.root.join("accounts.json")
    }
}

/// Joins a relative path from remote metadata onto `base`, rejecting
/// absolute paths and `..` components.
pub(crate) fn safe_join(base: &Path, rel: &str) -> Option<PathBuf> {
    use std::path::Component;
    let rel = Path::new(rel);
    if rel
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        Some(base.join(rel))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_rejects_escapes() {
        let base = Path::new("/data");
        assert_eq!(safe_join(base, "a/b.ogg"), Some(PathBuf::from("/data/a/b.ogg")));
        assert_eq!(safe_join(base, "../etc/passwd"), None);
        assert_eq!(safe_join(base, "/etc/passwd"), None);
    }
}
