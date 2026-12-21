//! Version JSON (`versions/<id>/<id>.json`) data model and rule evaluation.

use std::{collections::BTreeMap, path::Path};

use serde::{Deserialize, Serialize};

use crate::error::{Result, read_json};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    #[serde(default)]
    pub inherits_from: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    pub main_class: String,
    /// Pre-1.13 space-separated game arguments.
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
    /// 1.13+ structured arguments.
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub downloads: Option<VersionDownloads>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub logging: Option<Logging>,
}

impl VersionJson {
    pub fn load(path: &Path) -> Result<Self> {
        read_json(path)
    }

    /// Applies a child profile (`inheritsFrom` = this version) on top, the
    /// way the vanilla launcher does: the child's main class and libraries
    /// come first, argument lists are concatenated, and anything the child
    /// leaves out is inherited. Parent libraries the child redefines (same
    /// group, artifact and classifier) are dropped.
    pub fn merge_child(self, child: VersionJson) -> VersionJson {
        let parent = self;
        // Only a child library that applies on this system replaces the
        // parent's: one for another OS must not drop this OS's library.
        let here = Features::default();
        let child_keys: std::collections::HashSet<String> = child
            .libraries
            .iter()
            .filter(|l| rules_allow(&l.rules, &here))
            .map(Library::key)
            .collect();
        let mut libraries = child.libraries;
        libraries.extend(parent.libraries.into_iter().filter(|l| !child_keys.contains(&l.key())));
        let arguments = match (parent.arguments, child.arguments) {
            (Some(mut p), Some(c)) => {
                p.game.extend(c.game);
                p.jvm.extend(c.jvm);
                Some(p)
            }
            (p, c) => c.or(p),
        };
        VersionJson {
            id: child.id,
            inherits_from: None,
            kind: child.kind.or(parent.kind),
            main_class: child.main_class,
            minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
            arguments,
            asset_index: child.asset_index.or(parent.asset_index),
            assets: child.assets.or(parent.assets),
            // An empty `downloads`/`logging` in a child does not hide the parent's.
            downloads: child.downloads.filter(|d| d.client.is_some()).or(parent.downloads),
            libraries,
            java_version: child.java_version.or(parent.java_version),
            logging: child.logging.filter(|l| l.client.is_some()).or(parent.logging),
        }
    }

    /// Mojang runtime component and major version. Versions that predate
    /// `javaVersion` (≤ 1.6-era and some pre-1.17 jsons) run on Java 8.
    pub fn java_requirement(&self) -> JavaVersion {
        self.java_version.clone().unwrap_or(JavaVersion {
            component: "jre-legacy".into(),
            major_version: 8,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional { rules: Vec<Rule>, value: ArgValue },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

impl ArgValue {
    pub fn as_slice(&self) -> &[String] {
        match self {
            Self::One(s) => std::slice::from_ref(s),
            Self::Many(v) => v,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRef {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    #[serde(default)]
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDownloads {
    #[serde(default)]
    pub client: Option<FileRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    /// Maven repository base for libraries without `downloads` (loaders).
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Legacy natives: OS name → classifier (may contain `${arch}`).
    #[serde(default)]
    pub natives: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub extract: Option<Extract>,
    /// Checksum and size for `url`-style libraries (Fabric/Quilt meta).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Legacy Forge: `false` marks server-only libraries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clientreq: Option<bool>,
}

impl Library {
    /// `group:artifact[:classifier]`, the identity used to let a child
    /// profile's library replace its parent's regardless of version.
    pub fn key(&self) -> String {
        let (coords, ext) = self.name.split_once('@').unwrap_or((&self.name, "jar"));
        let parts: Vec<&str> = coords.split(':').collect();
        match parts.as_slice() {
            [g, a, _v, c, ..] => format!("{g}:{a}:{c}@{ext}"),
            [g, a, ..] => format!("{g}:{a}@{ext}"),
            _ => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<FileRef>,
    #[serde(default)]
    pub classifiers: BTreeMap<String, FileRef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Logging {
    #[serde(default)]
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingClient {
    /// JVM argument template containing `${path}`.
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

// ---------------------------------------------------------------------------
// Rules

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub action: RuleAction,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<BTreeMap<String, bool>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    Allow,
    Disallow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    /// Regex on the OS version; only ever used for macOS/Windows, ignored here.
    #[serde(default)]
    pub version: Option<String>,
}

/// Launcher feature flags referenced by argument rules.
#[derive(Debug, Clone, Default)]
pub struct Features {
    pub is_demo_user: bool,
    pub has_custom_resolution: bool,
}

impl Features {
    fn get(&self, name: &str) -> bool {
        match name {
            "is_demo_user" => self.is_demo_user,
            "has_custom_resolution" => self.has_custom_resolution,
            // quick play, etc. are not supported yet
            _ => false,
        }
    }
}

/// Mojang's OS name for the running platform.
pub const OS_NAME: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "osx"
} else {
    "linux"
};

/// Mojang's arch name for the running platform (`x86` means 32-bit only).
pub fn os_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86" => "x86",
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// Value substituted for `${arch}` in legacy native classifiers.
pub fn arch_bits() -> &'static str {
    if cfg!(target_pointer_width = "64") { "64" } else { "32" }
}

impl Rule {
    fn matches(&self, features: &Features) -> bool {
        if let Some(os) = &self.os {
            if os.name.as_deref().is_some_and(|n| n != OS_NAME) {
                return false;
            }
            if os.arch.as_deref().is_some_and(|a| a != os_arch()) {
                return false;
            }
        }
        if let Some(wanted) = &self.features
            && wanted.iter().any(|(k, v)| features.get(k) != *v)
        {
            return false;
        }
        true
    }
}

/// Mojang semantics: no rules means allowed; otherwise start disallowed and
/// let the last matching rule decide.
pub fn rules_allow(rules: &[Rule], features: &Features) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule.matches(features) {
            allowed = rule.action == RuleAction::Allow;
        }
    }
    allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "linux" in the tests stands for the OS running them.
    fn rules(json: &str) -> Vec<Rule> {
        serde_json::from_str(&json.replace("\"linux\"", &format!("\"{OS_NAME}\""))).unwrap()
    }

    #[test]
    fn rule_semantics() {
        let f = Features::default();
        assert!(rules_allow(&[], &f));
        assert!(rules_allow(&rules(r#"[{"action":"allow","os":{"name":"linux"}}]"#), &f));
        assert!(!rules_allow(&rules(r#"[{"action":"allow","os":{"name":"osx"}}]"#), &f));
        assert!(rules_allow(
            &rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#),
            &f
        ));
        assert!(!rules_allow(
            &rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"linux"}}]"#),
            &f
        ));
        #[cfg(target_arch = "x86_64")]
        assert!(!rules_allow(&rules(r#"[{"action":"allow","os":{"arch":"x86"}}]"#), &f));
    }

    #[test]
    fn feature_rules() {
        let r = rules(r#"[{"action":"allow","features":{"has_custom_resolution":true}}]"#);
        assert!(!rules_allow(&r, &Features::default()));
        let f = Features {
            has_custom_resolution: true,
            ..Default::default()
        };
        assert!(rules_allow(&r, &f));
    }

    #[test]
    fn merges_child_profile() {
        let parent: VersionJson = serde_json::from_str(
            r#"{"id":"1.20.1","mainClass":"net.minecraft.client.main.Main","type":"release",
                "arguments":{"game":["--username","${auth_player_name}"],"jvm":["-cp","${classpath}"]},
                "javaVersion":{"component":"java-runtime-gamma","majorVersion":17},
                "downloads":{"client":{"url":"https://x/client.jar","sha1":"aa","size":1}},
                "libraries":[{"name":"org.ow2.asm:asm:9.3"},{"name":"org.lwjgl:lwjgl:3.3.1"},
                             {"name":"org.lwjgl:lwjgl:3.3.1:natives-linux"}]}"#,
        )
        .unwrap();
        let child: VersionJson = serde_json::from_str(
            r#"{"id":"1.20.1-fabric","inheritsFrom":"1.20.1","mainClass":"Knot",
                "arguments":{"game":[],"jvm":["-DFabric=1"]},
                "libraries":[{"name":"org.ow2.asm:asm:9.7","url":"https://maven.fabricmc.net/","sha1":"bb","size":2}]}"#,
        )
        .unwrap();
        let m = parent.merge_child(child);
        assert_eq!(m.id, "1.20.1-fabric");
        assert_eq!(m.main_class, "Knot");
        assert!(m.inherits_from.is_none());
        assert_eq!(m.kind.as_deref(), Some("release"));
        assert_eq!(m.java_requirement().major_version, 17);
        let names: Vec<&str> = m.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["org.ow2.asm:asm:9.7", "org.lwjgl:lwjgl:3.3.1", "org.lwjgl:lwjgl:3.3.1:natives-linux"]);
        let a = m.arguments.unwrap();
        assert_eq!(a.jvm.len(), 3);
        assert_eq!(a.game.len(), 2);
        assert!(m.downloads.is_some());
    }

    #[test]
    fn child_for_another_os_or_empty_keeps_parent() {
        let parent: VersionJson = serde_json::from_str(
            r#"{"id":"p","mainClass":"M","downloads":{"client":{"url":"https://x/c.jar","sha1":"aa","size":1}},
                "libraries":[{"name":"a:b:1"}]}"#,
        )
        .unwrap();
        let other = if cfg!(windows) { "osx" } else { "windows" };
        let child: VersionJson = serde_json::from_str(&format!(
            r#"{{"id":"c","inheritsFrom":"p","mainClass":"M","downloads":{{}},
                "libraries":[{{"name":"a:b:2","rules":[{{"action":"allow","os":{{"name":"{other}"}}}}]}}]}}"#
        ))
        .unwrap();
        let m = parent.merge_child(child);
        let names: Vec<&str> = m.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["a:b:2", "a:b:1"]);
        assert!(m.downloads.and_then(|d| d.client).is_some());
    }

    #[test]
    fn parses_mixed_arguments() {
        let args: Arguments = serde_json::from_str(
            r#"{"game":["--username","${auth_player_name}",
                {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],
               "jvm":[{"rules":[{"action":"allow","os":{"name":"osx"}}],"value":["-XstartOnFirstThread"]},"-cp","${classpath}"]}"#,
        )
        .unwrap();
        assert_eq!(args.game.len(), 3);
        assert!(matches!(&args.game[2], Argument::Conditional { value: ArgValue::One(v), .. } if v == "--demo"));
        assert!(matches!(&args.jvm[0], Argument::Conditional { value: ArgValue::Many(v), .. } if v.len() == 1));
    }
}
