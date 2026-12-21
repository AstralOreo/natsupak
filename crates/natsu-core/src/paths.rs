use std::path::{Path, PathBuf};

/// Layout of the launcher data directory, the same as CurseForge's
/// `minecraft/` folder (spec §3).
///
/// ```text
/// <root>/
///   Instances/<id>/{instance.toml, profileImage, mods/, saves/, config/, …}
///                  (the instance folder is the game folder)
///   Install/{versions/, libraries/, assets/, java/, natives/<id>/}
///   Downloads/      (download cache, installers)
///   icons/          (imported images; choosing one copies it to the instance's profileImage)
///   accounts.json   (profile metadata only; tokens live in the keyring)
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let this = Self { root: root.into() };
        this.migrate_layout();
        this
    }

    /// Moves the pre-CurseForge layout (`instances/`, `versions/`, … at the
    /// top) into place. Nothing is overwritten; per-instance `natives/` are
    /// re-extracted at launch and simply dropped.
    fn migrate_layout(&self) {
        if !self.root.is_dir() {
            return;
        }
        let r = &self.root;
        let _ = std::fs::create_dir_all(self.install());
        let tmp = r.join(".Instances-migrating");
        for (old, new) in [
            ("versions", self.versions()),
            ("libraries", self.libraries()),
            ("assets", self.assets()),
            ("runtimes", self.runtimes()),
            ("cache", self.cache()),
        ] {
            if r.join(old).is_dir() && !new.exists() {
                let _ = std::fs::rename(r.join(old), new);
            }
        }
        // `instances` → `Instances` differ in case only; go through a temp name.
        // Compare listed names: on a case-insensitive disk (Windows, macOS)
        // both spellings "exist".
        let names: Vec<String> = std::fs::read_dir(r)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        let is_old = names.iter().any(|n| n == "instances") && !names.iter().any(|n| n == "Instances");
        if is_old && std::fs::rename(r.join("instances"), &tmp).is_ok() {
            let _ = std::fs::rename(&tmp, r.join("Instances"));
        }
    }

    /// `Install/`: everything shared by all instances.
    pub fn install(&self) -> PathBuf {
        self.root.join("Install")
    }

    /// Where an instance's native libraries are extracted.
    pub fn natives(&self, id: &str) -> PathBuf {
        self.install().join("natives").join(id)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn instances(&self) -> PathBuf {
        self.root.join("Instances")
    }

    pub fn instance(&self, id: &str) -> PathBuf {
        self.instances().join(id)
    }

    pub fn versions(&self) -> PathBuf {
        self.install().join("versions")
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
        self.install().join("libraries")
    }

    pub fn assets(&self) -> PathBuf {
        self.install().join("assets")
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
        self.install().join("java")
    }

    pub fn runtime(&self, component: &str) -> PathBuf {
        self.runtimes().join(component)
    }

    pub fn cache(&self) -> PathBuf {
        self.root.join("Downloads")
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

/// Whether `id` can be one path component: ids from remote metadata
/// (inherited versions, asset indexes, runtime components) are joined onto
/// data-folder paths.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', '\0', ':'])
}

/// Joins a relative path from remote metadata onto `base`, rejecting
/// absolute paths and `..` components.
pub(crate) fn safe_join(base: &Path, rel: &str) -> Option<PathBuf> {
    use std::path::Component;
    let rel = Path::new(rel);
    // At least one real name: "" or "." would mean `base` itself.
    if rel.components().any(|c| matches!(c, Component::Normal(_)))
        && rel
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
        assert_eq!(safe_join(base, ""), None);
        assert_eq!(safe_join(base, "."), None);
    }

    #[test]
    fn ids_are_single_components() {
        for ok in ["1.21.1", "jre-legacy", "neoforge-21.1.172", "12"] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", ".", "..", "../x", "a/b", "a\\b", "C:x"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn old_layout_moves_to_curseforge_layout() {
        let root = std::env::temp_dir().join(format!("natsu-layout-{}", std::process::id()));
        std::fs::create_dir_all(root.join("instances/a")).unwrap();
        std::fs::create_dir_all(root.join("libraries")).unwrap();
        std::fs::create_dir_all(root.join("runtimes/jre")).unwrap();
        let d = DataDir::new(&root);
        assert!(d.instances().join("a").is_dir() && d.libraries().is_dir() && d.runtimes().join("jre").is_dir());
        assert!(root.join("Install/java").is_dir() && !root.join("runtimes").exists());
        std::fs::remove_dir_all(root).ok();
    }
}
