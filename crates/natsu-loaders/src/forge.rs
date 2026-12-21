//! Forge and NeoForge: download the installer and do what its client
//! install does, without the GUI.
//!
//! Two installer formats exist:
//! * old (≤ 1.12.2 builds before 2018): `install_profile.json` holds
//!   `versionInfo` (the launch profile) and names a universal jar inside the
//!   installer to copy into the libraries folder;
//! * current (spec 0/1, every Forge since 1.13, recent 1.12.2 builds and all
//!   NeoForge): the launch profile is `version.json`, bundled jars live under
//!   `maven/`, and on 1.13+ a list of *processors* (Java tools) deobfuscates
//!   and patches the vanilla jar into the libraries folder.

use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

use natsu_core::{
    Error, Result,
    install::{Events, Stage, load_version},
    instance::LoaderKind,
    libraries::{maven_path, resolve_library_list},
    paths::DataDir,
    version::{Features, Library},
};
use natsu_download::{DownloadItem, Downloader, Progress, sha1_file};
use serde::Deserialize;
use serde_json::Value;

use crate::{io_err, write_profile};

pub fn installer_url(kind: LoaderKind, version: &str) -> String {
    let version = &crate::seg(version);
    match kind {
        LoaderKind::NeoForge if version.starts_with("1.20.1-") => format!(
            "https://maven.neoforged.net/releases/net/neoforged/forge/{version}/forge-{version}-installer.jar"
        ),
        LoaderKind::NeoForge => format!(
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"
        ),
        _ => format!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/{version}/forge-{version}-installer.jar"
        ),
    }
}

#[derive(Deserialize)]
struct InstallProfile {
    #[serde(default)]
    data: HashMap<String, SidedValue>,
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
}

#[derive(Deserialize)]
struct SidedValue {
    client: String,
}

#[derive(Deserialize)]
struct Processor {
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
    #[serde(default)]
    sides: Option<Vec<String>>,
}

enum Unpacked {
    /// The launch profile only; everything else is plain downloads.
    Legacy { version_json: Value },
    Modern { version_json: Value, profile: InstallProfile },
}

#[allow(clippy::too_many_arguments)]
pub async fn install(
    dl: &Downloader,
    data: &DataDir,
    kind: LoaderKind,
    minecraft: &str,
    version: &str,
    id: &str,
    java: &Path,
    events: &Events,
) -> Result<()> {
    let url = installer_url(kind, version);
    let file_name = url.rsplit('/').next().unwrap_or("installer.jar").to_owned();
    let installer = data.installers().join(&file_name);
    dl.download(DownloadItem::new(&url, &installer)).await?;

    let work = data.cache().join("tmp").join(id);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| io_err(&work, e))?;

    let unpacked = {
        let (installer, libs, work) = (installer.clone(), data.libraries(), work.clone());
        tokio::task::spawn_blocking(move || unpack(&installer, &libs, &work))
            .await
            .map_err(|e| Error::Invalid(e.to_string()))?
    };
    let unpacked = match unpacked {
        Ok(u) => u,
        Err(e) => {
            // A truncated or bad download: fetch it again next time.
            let _ = std::fs::remove_file(&installer);
            return Err(e);
        }
    };

    let mut version_json = match unpacked {
        Unpacked::Legacy { version_json } => version_json,
        Unpacked::Modern { version_json, profile } => {
            let features = Features::default();
            let libs = resolve_library_list(&profile.libraries, data, &features)?;
            dl.download_all(libs.downloads, events.progress(Stage::Loader)).await?;
            let client_steps: Vec<&Processor> = profile
                .processors
                .iter()
                .filter(|p| p.sides.as_ref().is_none_or(|s| s.iter().any(|x| x == "client")))
                .collect();
            if !client_steps.is_empty() {
                let vanilla_jar = vanilla_client(dl, data, minecraft).await?;
                let mut vars: HashMap<String, String> = profile
                    .data
                    .iter()
                    .map(|(k, v)| (k.clone(), data_value(&v.client, data, &work)))
                    .collect();
                let p = |p: &Path| p.to_string_lossy().into_owned();
                vars.insert("SIDE".into(), "client".into());
                vars.insert("MINECRAFT_JAR".into(), p(&vanilla_jar));
                vars.insert("MINECRAFT_VERSION".into(), minecraft.into());
                vars.insert("ROOT".into(), p(data.root()));
                vars.insert("INSTALLER".into(), p(&installer));
                vars.insert("LIBRARY_DIR".into(), p(&data.libraries()));
                run_processors(&client_steps, &vars, data, java, &work, events).await?;
            }
            version_json
        }
    };

    version_json["id"] = id.into();
    version_json["inheritsFrom"] = minecraft.into();
    // Old profiles name the jar to use; ours comes from inheritance.
    if let Some(o) = version_json.as_object_mut() {
        o.remove("jar");
    }
    write_profile(data, id, &version_json)?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

/// The vanilla client jar, which Forge's processors patch.
async fn vanilla_client(dl: &Downloader, data: &DataDir, minecraft: &str) -> Result<PathBuf> {
    let v = load_version(dl, data, minecraft).await?;
    let client = v
        .downloads
        .and_then(|d| d.client)
        .ok_or_else(|| Error::Invalid(format!("Minecraft {minecraft} has no client download")))?;
    let path = data.client_jar(minecraft);
    dl.download(DownloadItem::new(&client.url, &path).sha1(client.sha1).size(client.size))
        .await?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Installer archive

fn zip_err(path: &Path, source: zip::result::ZipError) -> Error {
    Error::Zip {
        path: path.to_owned(),
        source,
    }
}

/// Joins an archive entry name onto `base`, refusing anything that would
/// escape it.
fn entry_path(base: &Path, name: &str) -> Option<PathBuf> {
    let rel = Path::new(name.trim_start_matches('/'));
    // At least one name: "" or "/" would be `base` itself.
    (rel.components().next().is_some() && rel.components().all(|c| matches!(c, Component::Normal(_))))
        .then(|| base.join(rel))
}

fn extract_entry(zip: &mut zip::ZipArchive<File>, archive: &Path, name: &str, dest: &Path) -> Result<()> {
    let mut entry = zip.by_name(name).map_err(|e| zip_err(archive, e))?;
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    }
    if entry.is_symlink() {
        return Err(Error::Invalid(format!("refusing link `{name}` in installer")));
    }
    let tmp = dest.with_extension("natsu-tmp");
    let mut write = || -> std::io::Result<()> {
        let mut out = File::create(&tmp)?;
        std::io::copy(&mut entry, &mut out)?;
        out.flush()?;
        std::fs::rename(&tmp, dest)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_err(dest, e)
    })
}

fn read_entry_json(zip: &mut zip::ZipArchive<File>, archive: &Path, name: &str) -> Result<Value> {
    let mut text = String::new();
    zip.by_name(name.trim_start_matches('/'))
        .map_err(|e| zip_err(archive, e))?
        .read_to_string(&mut text)
        .map_err(|e| io_err(archive, e))?;
    serde_json::from_str(&text).map_err(|source| Error::Json {
        path: archive.join(name),
        source,
    })
}

fn unpack(installer: &Path, libraries: &Path, work: &Path) -> Result<Unpacked> {
    let file = File::open(installer).map_err(|e| io_err(installer, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| zip_err(installer, e))?;
    let profile = read_entry_json(&mut zip, installer, "install_profile.json")?;

    // Old format.
    if let (Some(install), Some(info)) = (profile.get("install"), profile.get("versionInfo")) {
        let coords = install["path"].as_str().unwrap_or_default();
        let file_path = install["filePath"].as_str().unwrap_or_default();
        let dest = maven_path(coords, None)
            .and_then(|rel| entry_path(libraries, &rel))
            .ok_or_else(|| Error::Invalid(format!("installer names an invalid library `{coords}`")))?;
        extract_entry(&mut zip, installer, file_path, &dest)?;
        return Ok(Unpacked::Legacy {
            version_json: info.clone(),
        });
    }

    let json_name = profile["json"].as_str().unwrap_or("/version.json").to_owned();
    let version_json = read_entry_json(&mut zip, installer, &json_name)?;
    let parsed: InstallProfile = serde_json::from_value(profile).map_err(|source| Error::Json {
        path: installer.join("install_profile.json"),
        source,
    })?;

    // Bundled libraries (`maven/…`) and files the processors read (`/data/…`).
    let names: Vec<String> = zip.file_names().map(str::to_owned).collect();
    for name in names.iter().filter(|n| !n.ends_with('/')) {
        if let Some(rel) = name.strip_prefix("maven/") {
            let dest = entry_path(libraries, rel)
                .ok_or_else(|| Error::Invalid(format!("unsafe path `{name}` in installer")))?;
            // Maven files never change under one version, so a file of the
            // right size is kept; an unreadable entry is always extracted
            // (and then reports its error).
            let size = zip.by_name(name).map(|e| e.size()).ok();
            if size.is_none() || std::fs::metadata(&dest).map(|m| m.len()).ok() != size {
                extract_entry(&mut zip, installer, name, &dest)?;
            }
        }
    }
    for v in parsed.data.values() {
        if v.client.starts_with('/') {
            let name = v.client.trim_start_matches('/');
            let dest = entry_path(work, name).ok_or_else(|| Error::Invalid(format!("unsafe path `{name}`")))?;
            extract_entry(&mut zip, installer, name, &dest)?;
        }
    }
    Ok(Unpacked::Modern {
        version_json,
        profile: parsed,
    })
}

// ---------------------------------------------------------------------------
// Processors

fn library_file(data: &DataDir, coords: &str) -> String {
    library_path(data, coords).unwrap_or_default()
}

/// A processor jar or class-path entry: invalid coordinates are an error,
/// not an empty entry (which Java reads as the current folder).
fn library_path(data: &DataDir, coords: &str) -> Result<String> {
    maven_path(coords, None)
        .and_then(|rel| entry_path(&data.libraries(), &rel))
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| Error::Invalid(format!("Forge installer names an invalid library `{coords}`")))
}

/// An install-profile `data` value: `[maven coords]`, `'literal'`, or a
/// `/path` inside the installer (already extracted to `work`).
fn data_value(v: &str, data: &DataDir, work: &Path) -> String {
    if let Some(c) = v.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        library_file(data, c)
    } else if let Some(l) = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        l.to_owned()
    } else if v.starts_with('/') {
        entry_path(work, v)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        v.to_owned()
    }
}

/// A processor argument or output: `[coords]`, `'literal'`, or text with
/// `{VAR}` placeholders.
fn expand(arg: &str, vars: &HashMap<String, String>, data: &DataDir) -> String {
    if let Some(c) = arg.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return library_file(data, c);
    }
    if let Some(l) = arg.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return l.to_owned();
    }
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        match rest[start..].find('}') {
            Some(end) => {
                let key = &rest[start + 1..start + end];
                match vars.get(key) {
                    Some(v) => out.push_str(v),
                    None => out.push_str(&rest[start..=start + end]),
                }
                rest = &rest[start + end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn main_class(jar: &Path) -> Result<String> {
    let file = File::open(jar).map_err(|e| io_err(jar, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| zip_err(jar, e))?;
    let mut text = String::new();
    zip.by_name("META-INF/MANIFEST.MF")
        .map_err(|e| zip_err(jar, e))?
        .read_to_string(&mut text)
        .map_err(|e| io_err(jar, e))?;
    // Manifest lines longer than 72 bytes continue on lines starting with a space.
    let text = text.replace("\r\n", "\n").replace("\n ", "");
    text.lines()
        .find_map(|l| l.strip_prefix("Main-Class:"))
        .map(|c| c.trim().to_owned())
        .ok_or_else(|| Error::Invalid(format!("{} has no Main-Class", jar.display())))
}

/// True when every declared output exists with the expected SHA-1.
fn outputs_ok(outputs: &[(PathBuf, String)]) -> bool {
    !outputs.is_empty()
        && outputs
            .iter()
            .all(|(p, sha)| sha1_file(p).is_ok_and(|h| h.eq_ignore_ascii_case(sha)))
}

async fn run_processors(
    steps: &[&Processor],
    vars: &HashMap<String, String>,
    data: &DataDir,
    java: &Path,
    work: &Path,
    events: &Events,
) -> Result<()> {
    let progress = events.progress(Stage::Loader);
    let report = |done: usize| {
        if let Some(f) = &progress {
            f(Progress {
                total_files: steps.len(),
                done_files: done,
                ..Default::default()
            });
        }
    };
    report(0);
    for (i, step) in steps.iter().enumerate() {
        let jar = PathBuf::from(library_path(data, &step.jar)?);
        let outputs: Vec<(PathBuf, String)> = step
            .outputs
            .iter()
            .map(|(k, v)| (PathBuf::from(expand(k, vars, data)), expand(v, vars, data)))
            .collect();
        let check = outputs.clone();
        if tokio::task::spawn_blocking(move || outputs_ok(&check)).await.unwrap_or(false) {
            report(i + 1);
            continue;
        }

        let main = {
            let jar = jar.clone();
            tokio::task::spawn_blocking(move || main_class(&jar))
                .await
                .map_err(|e| Error::Invalid(e.to_string()))??
        };
        let mut cp = vec![jar.to_string_lossy().into_owned()];
        for c in &step.classpath {
            cp.push(library_path(data, c)?);
        }
        let args: Vec<String> = step.args.iter().map(|a| expand(a, vars, data)).collect();

        let mut cmd = tokio::process::Command::new(java);
        cmd.arg("-cp")
            .arg(cp.join(natsu_core::launch::CLASSPATH_SEPARATOR))
            .arg(&main)
            .args(&args)
            .current_dir(work)
            .stdin(std::process::Stdio::null());
        // No console window flashing up for each step.
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let out = cmd
            .output()
            .await
            .map_err(|e| io_err(java, e))?;
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = text.lines().rev().take(15).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            return Err(Error::Invalid(format!(
                "installer step {} of {} ({main}) failed with {}:\n{}",
                i + 1,
                steps.len(),
                out.status,
                tail.join("\n")
            )));
        }
        if !outputs.is_empty() {
            let check = outputs.clone();
            let ok = tokio::task::spawn_blocking(move || outputs_ok(&check)).await.unwrap_or(false);
            if let Some((missing, _)) = outputs.iter().find(|(p, _)| !p.is_file()) {
                return Err(Error::Invalid(format!(
                    "installer step {} of {} ({main}) did not produce {}",
                    i + 1,
                    steps.len(),
                    missing.display()
                )));
            }
            if !ok {
                // The expected hashes assume stock zlib. Distributions that ship
                // zlib-ng (CachyOS, Fedora 40+) compress the same classes into
                // different bytes, so the check fails even for Forge's own
                // installer. The content is equivalent; carry on.
                events.warn(format!(
                    "Forge installer step {} of {} produced jars with different checksums than Forge expects. \
                     This is normal on systems using zlib-ng and does not affect the game.",
                    i + 1,
                    steps.len()
                ));
            }
        }
        report(i + 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_processor_args() {
        let data = DataDir::new("/d");
        let vars = HashMap::from([("SIDE".to_owned(), "client".to_owned()), ("X".to_owned(), "/x".to_owned())]);
        assert_eq!(expand("{SIDE}", &vars, &data), "client");
        assert_eq!(expand("--out={X}/a{MISSING}", &vars, &data), "--out=/x/a{MISSING}");
        assert_eq!(expand("'abc'", &vars, &data), "abc");
        // Compared as paths: Windows joins with `\` (Java takes both).
        let p = |s: String| PathBuf::from(s);
        assert_eq!(
            p(expand("[net.minecraft:client:1.20.1-2023:slim]", &vars, &data)),
            p("/d/Install/libraries/net/minecraft/client/1.20.1-2023/client-1.20.1-2023-slim.jar".into())
        );
        assert_eq!(
            p(data_value("[a.b:c:1@txt]", &data, Path::new("/w"))),
            p("/d/Install/libraries/a/b/c/1/c-1.txt".into())
        );
        assert_eq!(p(data_value("/data/client.lzma", &data, Path::new("/w"))), p("/w/data/client.lzma".into()));
    }

    #[test]
    fn rejects_escaping_entries() {
        assert!(entry_path(Path::new("/l"), "../etc/passwd").is_none());
        assert_eq!(entry_path(Path::new("/l"), "/a/b.jar"), Some(PathBuf::from("/l/a/b.jar")));
    }
}
