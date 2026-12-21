//! Repairing an instance made from a modpack: every file the pack lists is
//! checked against the pack's hash and downloaded again when it is missing
//! or different, and every pack file is recorded under the site the pack
//! took it from. Overrides (configs and the like) are left alone: those are
//! the files players change.

use std::path::{Path, PathBuf};

use natsu_core::{Error, Result, instance::Instance, paths::DataDir};
use natsu_download::{DownloadItem, ProgressFn, sha1_file};
use serde::Serialize;

use crate::{
    Catalog, CurseForge, Modrinth, Target, cfbrowse,
    content::{self, Origin, cache_path, is_sha1},
    curseforge::{self, PackKind},
    mrpack,
};

#[derive(Debug, Default, Serialize)]
pub struct RepairReport {
    /// Pack files that were checked.
    pub checked: usize,
    /// Files downloaded again (relative to the game folder).
    pub restored: Vec<String>,
    /// Locked files that differ from the pack, left as they are.
    pub kept_locked: Vec<String>,
}

/// The pack file of a modpack version on Modrinth or CurseForge, downloaded
/// into the content cache.
pub async fn fetch_pack(cat: &Catalog, data: &DataDir, version_id: &str) -> Result<PathBuf> {
    let version = cat.version(version_id).await?;
    let ext = if cfbrowse::is_curseforge_id(version_id) { ".zip" } else { ".mrpack" };
    let file = version
        .files
        .iter()
        .find(|f| f.primary && f.filename.ends_with(ext))
        .or_else(|| version.files.iter().find(|f| f.filename.ends_with(ext)))
        .ok_or_else(|| Error::Invalid(format!("This modpack version has no {ext} file")))?;
    let dest = if is_sha1(&file.hashes.sha1) {
        cache_path(data, &file.hashes.sha1)
    } else {
        crate::content::check_file_name(&file.filename)?;
        data.cache().join("content").join("incoming").join(&file.filename)
    };
    cat.downloader()
        .download(
            DownloadItem::new(&file.url, &dest)
                .sha1(Some(file.hashes.sha1.clone()).filter(|h| is_sha1(h)))
                .size((file.size > 0).then_some(file.size)),
        )
        .await?;
    Ok(dest)
}

/// Where a pack file is now: its own name, or the disabled copy.
fn present(game_dir: &Path, rel: &str) -> Option<PathBuf> {
    let p = game_dir.join(rel);
    if p.is_file() {
        return Some(p);
    }
    let off = game_dir.join(format!("{rel}{}", content::DISABLED));
    off.is_file().then_some(off)
}

/// A pack file that needs downloading: (relative path, where to put it).
struct Todo {
    rel: String,
    dest: PathBuf,
}

/// Decides for each `(relative path, sha1)` whether the file is fine, must
/// be downloaded again (to its current name, so a disabled mod stays
/// disabled), or is locked.
fn plan(inst: &Instance, files: &[(String, String)], report: &mut RepairReport) -> Vec<Todo> {
    let game_dir = inst.game_dir();
    let target = Target::of(inst);
    let mut todo = Vec::new();
    for (rel, sha1) in files {
        report.checked += 1;
        let now = present(&game_dir, rel);
        if let Some(p) = &now
            && sha1_file(p).is_ok_and(|h| h.eq_ignore_ascii_case(sha1))
        {
            continue;
        }
        if let Some((folder, file)) = rel.split_once('/')
            && content::is_locked(&target, folder, file)
        {
            report.kept_locked.push(rel.clone());
            continue;
        }
        todo.push(Todo { rel: rel.clone(), dest: now.unwrap_or_else(|| game_dir.join(rel)) });
    }
    todo
}

/// Repairs an instance from its Modrinth `.mrpack`.
pub async fn repair_mrpack(
    mr: &Modrinth,
    data: &DataDir,
    inst: &Instance,
    pack: &Path,
    progress: Option<ProgressFn>,
) -> Result<RepairReport> {
    let index = {
        let pack = pack.to_owned();
        tokio::task::spawn_blocking(move || mrpack::read_index(&pack))
            .await
            .map_err(|e| Error::Invalid(e.to_string()))??
    };
    let wanted: Vec<&mrpack::PackFile> =
        index.files.iter().filter(|f| f.env.as_ref().is_none_or(|e| e.client != "unsupported")).collect();
    // As the import: a file with no HTTPS link cannot be restored.
    if let Some(f) = wanted.iter().find(|f| !f.downloads.iter().any(|u| u.starts_with("https://"))) {
        return Err(Error::Invalid(format!("{} has no HTTPS download", f.path)));
    }
    let mut report = RepairReport::default();
    let files: Vec<(String, String)> = wanted.iter().map(|f| (f.path.clone(), f.hashes.sha1.clone())).collect();
    let todo = plan(inst, &files, &mut report);

    // Through the cache, as the import does.
    let items = todo
        .iter()
        .filter_map(|t| {
            let f = wanted.iter().find(|f| f.path == t.rel)?;
            let url = f.downloads.iter().find(|u| u.starts_with("https://"))?;
            Some(
                DownloadItem::new(url, cache_path(data, &f.hashes.sha1))
                    .sha1(Some(f.hashes.sha1.clone()))
                    .size((f.file_size > 0).then_some(f.file_size)),
            )
        })
        .collect();
    mr.downloader().download_all(items, progress).await?;
    for t in &todo {
        let Some(f) = wanted.iter().find(|f| f.path == t.rel) else { continue };
        let (src, dest) = (cache_path(data, &f.hashes.sha1), t.dest.clone());
        tokio::task::spawn_blocking(move || content::place(&src, &dest))
            .await
            .map_err(|e| Error::Invalid(e.to_string()))??;
        report.restored.push(t.rel.clone());
    }

    let target = Target::of(inst);
    let sha1s: Vec<String> = wanted.iter().map(|f| f.hashes.sha1.clone()).collect();
    if let Ok(found) = mr.versions_by_hash(&sha1s).await {
        let origins = wanted
            .iter()
            .filter_map(|f| {
                let v = found.get(&f.hashes.sha1)?;
                Some(Origin {
                    path: f.path.clone(),
                    project_id: v.project_id.clone(),
                    version_id: v.id.clone(),
                    version_number: Some(v.version_number.clone()),
                })
            })
            .collect();
        content::record_origins(&target, origins).await?;
    }
    content::scan(&Catalog::from(mr), &target).await?;
    Ok(report)
}

/// Repairs an instance from its CurseForge `.zip`.
pub async fn repair_curseforge(
    cf: &CurseForge,
    mr: &Modrinth,
    inst: &Instance,
    pack: &Path,
    progress: Option<ProgressFn>,
) -> Result<RepairReport> {
    let manifest = {
        let pack = pack.to_owned();
        tokio::task::spawn_blocking(move || curseforge::read_manifest(&pack))
            .await
            .map_err(|e| Error::Invalid(e.to_string()))??
    };
    let ids: Vec<u64> = manifest.files.iter().map(|f| f.file_id).collect();
    let found = cf.files(&ids).await?;
    // Optional files are the user's choice: not brought back.
    let described: Vec<(u64, &curseforge::CfFile)> = manifest
        .files
        .iter()
        .filter(|mf| mf.required)
        .filter_map(|mf| {
            let f = found.iter().find(|f| f.id == mf.file_id)?;
            curseforge::safe_file_name(&f.file_name).then_some((mf.project_id, f))
        })
        .collect();
    let folders = cf.folders(&described.iter().map(|(pid, _)| *pid).collect::<Vec<_>>()).await;
    let rel = |pid: &u64, f: &curseforge::CfFile| format!("{}/{}", folders.get(pid).copied().unwrap_or("mods"), f.file_name);
    let mut report = RepairReport::default();
    // Without a hash from CurseForge only a missing file can be told apart.
    let files: Vec<(String, String)> = described
        .iter()
        .map(|(pid, f)| (rel(pid, f), f.sha1().unwrap_or_default().to_owned()))
        .collect();
    let todo: Vec<Todo> = plan(inst, &files, &mut report)
        .into_iter()
        .filter(|t| {
            let known = files.iter().any(|(rel, sha1)| rel == &t.rel && !sha1.is_empty());
            known || !t.dest.is_file()
        })
        .collect();

    let items = todo
        .iter()
        .filter_map(|t| {
            let (_, f) = described.iter().find(|(pid, f)| rel(pid, f) == t.rel)?;
            Some(
                DownloadItem::new(f.url(), &t.dest)
                    .sha1(f.sha1().map(str::to_owned))
                    .size((f.file_length > 0).then_some(f.file_length)),
            )
        })
        .collect();
    cf.downloader().download_all(items, progress).await?;
    report.restored = todo.into_iter().map(|t| t.rel).collect();

    let origins = described
        .iter()
        .map(|(pid, f)| Origin {
            path: rel(pid, f),
            project_id: cfbrowse::project_id(*pid),
            version_id: cfbrowse::version_id(*pid, f.id),
            version_number: Some(f.file_name.rsplit_once('.').map_or(f.file_name.as_str(), |(s, _)| s).to_owned()),
        })
        .collect();
    let target = Target::of(inst);
    content::record_origins(&target, origins).await?;
    content::scan(&Catalog::from(mr), &target).await?;
    Ok(report)
}

/// Repairs `inst` from `pack`, whichever kind of pack it is.
pub async fn repair(
    cat: &Catalog,
    data: &DataDir,
    inst: &Instance,
    pack: &Path,
    progress: Option<ProgressFn>,
) -> Result<RepairReport> {
    let kind = {
        let pack = pack.to_owned();
        tokio::task::spawn_blocking(move || curseforge::detect(&pack))
            .await
            .map_err(|e| Error::Invalid(e.to_string()))??
    };
    match kind {
        PackKind::Modrinth => repair_mrpack(&cat.modrinth, data, inst, pack, progress).await,
        PackKind::CurseForge => repair_curseforge(cat.curseforge()?, &cat.modrinth, inst, pack, progress).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_only_missing_and_changed_files() {
        let root = std::env::temp_dir().join(format!("natsu-repair-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = DataDir::new(root.clone());
        let inst = Instance::create(&data, "Pack", "1.21.1", None).unwrap();
        let g = inst.game_dir();
        std::fs::create_dir_all(g.join("mods")).unwrap();
        std::fs::write(g.join("mods/ok.jar"), b"ok").unwrap();
        std::fs::write(g.join("mods/changed.jar"), b"edited").unwrap();
        std::fs::write(g.join("mods/off.jar.disabled"), b"old").unwrap();
        std::fs::write(g.join("mods/kept.jar"), b"mine").unwrap();
        content::set_locked(&Target::of(&inst), "mods", "kept.jar", true).unwrap();

        let sha = |b: &[u8]| {
            let p = root.join("probe");
            std::fs::write(&p, b).unwrap();
            sha1_file(&p).unwrap()
        };
        let files = vec![
            ("mods/ok.jar".to_owned(), sha(b"ok")),
            ("mods/changed.jar".to_owned(), sha(b"pack")),
            ("mods/off.jar".to_owned(), sha(b"new")),
            ("mods/gone.jar".to_owned(), sha(b"gone")),
            ("mods/kept.jar".to_owned(), sha(b"pack")),
        ];
        let mut report = RepairReport::default();
        let todo = plan(&inst, &files, &mut report);
        let got: Vec<(&str, PathBuf)> = todo.iter().map(|t| (t.rel.as_str(), t.dest.clone())).collect();
        assert_eq!(
            got,
            vec![
                ("mods/changed.jar", g.join("mods/changed.jar")),
                ("mods/off.jar", g.join("mods/off.jar.disabled")),
                ("mods/gone.jar", g.join("mods/gone.jar")),
            ],
            "a disabled mod is restored disabled"
        );
        assert_eq!(report.checked, 5);
        assert_eq!(report.kept_locked, ["mods/kept.jar"]);
        std::fs::remove_dir_all(root).ok();
    }
}

/// Against the real Modrinth API (downloads one small mod):
/// `cargo test -p natsu-mods repair_live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;
    use crate::mrpack::{Index, PackFile, PackHashes};

    #[tokio::test]
    #[ignore]
    async fn repair_live() {
        let mr = Modrinth::new(natsu_download::Downloader::new(4).unwrap());
        let v = mr.versions("modmenu", &["fabric".into()], &["1.21.1".into()]).await.unwrap().remove(0);
        let f = v.primary_file().unwrap().clone();
        let root = std::env::temp_dir().join(format!("natsu-repair-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = DataDir::new(root.clone());
        let inst = Instance::create(&data, "Live", "1.21.1", None).unwrap();

        let index = Index {
            format_version: 1,
            game: "minecraft".into(),
            version_id: "1".into(),
            name: "Live".into(),
            summary: None,
            files: vec![PackFile {
                path: format!("mods/{}", f.filename),
                hashes: PackHashes { sha1: f.hashes.sha1.clone(), sha512: f.hashes.sha512.clone().unwrap_or_default() },
                env: None,
                downloads: vec![f.url.clone()],
                file_size: f.size,
            }],
            dependencies: [("minecraft".to_owned(), "1.21.1".to_owned())].into(),
        };
        let pack = root.join("live.mrpack");
        mrpack::write_pack(&pack, &index, &[]).unwrap();

        // The mod is missing: downloaded and recorded as Modrinth's.
        let r = repair_mrpack(&mr, &data, &inst, &pack, None).await.unwrap();
        println!("{r:?}");
        assert_eq!(r.restored, [format!("mods/{}", f.filename)]);
        let items = content::scan(&Catalog::from(&mr), &Target::of(&inst)).await.unwrap();
        assert_eq!(items[0].project_id.as_deref(), Some(v.project_id.as_str()));
        // Nothing left to do.
        let again = repair_mrpack(&mr, &data, &inst, &pack, None).await.unwrap();
        assert!(again.restored.is_empty() && again.checked == 1);
        std::fs::remove_dir_all(root).ok();
    }
}
