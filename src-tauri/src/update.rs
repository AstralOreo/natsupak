//! Updates Natsupak itself from its releases (user request, 2026-12-06).
//!
//! Both release pages are asked, Gitea and GitHub; the newer release wins
//! (Gitea on a tie, or when GitHub can't be reached) and is compared with
//! this build's version. How an update
//! is applied depends on how Natsupak was installed:
//! - AppImage: the new AppImage is downloaded next to the running one,
//!   checked against the release's SHA256SUMS.txt and renamed over it; a
//!   restart runs the new file.
//! - Windows installer (an `uninstall.exe` next to the program): the new
//!   setup program is downloaded, checked, and started on restart.
//! - Anything else (.deb, .rpm, pacman, the portable exe, a dev build): the
//!   release page is opened to download it by hand.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use natsu_core::{Downloader, Error};
use natsu_download::{DownloadItem, ProgressFn};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};

use crate::state::{AppState, CmdError, CmdResult};

const LATEST: &str = "https://gitea.natsuchan.net/api/v1/repos/alexys/Natsupak/releases/latest";
const LATEST_GITHUB: &str = "https://api.github.com/repos/AstralOreo/natsupak/releases/latest";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The file to run on restart once an update has been downloaded.
static PENDING: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Deserialize, Clone)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
    /// "gitea" or "github"; set after reading.
    #[serde(skip)]
    source: &'static str,
}

#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Appimage,
    Installer,
    Manual,
}

#[derive(Serialize)]
pub struct UpdateInfo {
    current: String,
    latest: String,
    /// The release is newer than this build.
    available: bool,
    /// Release notes (Markdown).
    notes: String,
    /// The release page.
    url: String,
    published: Option<String>,
    method: Method,
    /// The file that would be downloaded (None for manual updates).
    asset: Option<String>,
    size: Option<u64>,
    /// An update was downloaded and waits for a restart.
    ready: bool,
    /// Where the release was found: "gitea" or "github".
    source: &'static str,
}

/// `v1.2.3`, `1.2.3-beta` → [1, 2, 3].
fn parse(v: &str) -> Vec<u64> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split(['-', '+']).next().unwrap_or("");
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn newer(latest: &str, current: &str) -> bool {
    let (mut a, mut b) = (parse(latest), parse(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    // The same numbers: a final release is newer than its pre-release.
    let pre = |v: &str| v.trim().contains('-');
    a > b || (a == b && pre(current) && !pre(latest))
}

/// How this copy of Natsupak can update itself.
fn method() -> Method {
    if cfg!(target_os = "linux") && appimage_path().is_some() {
        return Method::Appimage;
    }
    if cfg!(windows)
        && std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("uninstall.exe").is_file()))
            .unwrap_or(false)
    {
        return Method::Installer;
    }
    Method::Manual
}

fn appimage_path() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPIMAGE")?);
    p.is_file().then_some(p)
}

fn pick(method: Method, assets: &[Asset]) -> Option<&Asset> {
    let suffix = match method {
        Method::Appimage => ".AppImage",
        Method::Installer => "-setup.exe",
        Method::Manual => return None,
    };
    assets.iter().find(|a| a.name.ends_with(suffix))
}

/// The SHA-256 listed for `name` in a `sha256sum` output.
/// The public half of the release signing key (minisign, Ed25519). The
/// secret half stays with the maintainer and signs each release's
/// SHA256SUMS.txt (see README "Releases").
const RELEASE_KEY: &str = "RWS8xBKEX0H3yug0waZZUjPzUgzzCHK92RniDkb4BByUz9obLRN7TZd6";

fn verify_sums(sums: &[u8], minisig: &str) -> natsu_core::Result<()> {
    let bad = |what: &str| Error::Invalid(format!("The release's SHA256SUMS.txt signature {what}; not updating."));
    let key = minisign_verify::PublicKey::from_base64(RELEASE_KEY).map_err(|_| bad("key is unreadable"))?;
    let sig = minisign_verify::Signature::decode(minisig).map_err(|_| bad("is unreadable"))?;
    key.verify(sums, &sig, false).map_err(|_| bad("does not match"))
}

fn expected_sha(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.trim().to_ascii_lowercase())
    })
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The newest release on Gitea and GitHub (asked at the same time).
async fn latest(state: &AppState) -> CmdResult<Release> {
    let dl = state.dl();
    let (gitea, github) = tokio::join!(dl.get_json::<Release>(LATEST), dl.get_json::<Release>(LATEST_GITHUB));
    let gitea = gitea.map(|r| Release { source: "gitea", ..r });
    let github = github.map(|r| Release { source: "github", ..r });
    match (gitea, github) {
        (Ok(a), Ok(b)) => Ok(choose(a, b)),
        (Ok(a), Err(_)) => Ok(a),
        (Err(_), Ok(b)) => Ok(b),
        (Err(e), Err(_)) => Err(CmdError::from(Error::from(e))),
    }
}

/// The newer of the two releases; Gitea when they are the same version.
fn choose(gitea: Release, github: Release) -> Release {
    if newer(&github.tag_name, &gitea.tag_name) { github } else { gitea }
}

/// The SHA-256 the release lists for `asset` in its SHA256SUMS.txt.
async fn release_sha(dl: &Downloader, r: &Release, asset: &Asset) -> natsu_core::Result<String> {
    let sums_url = r
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| Error::Invalid("The release has no SHA256SUMS.txt, so the download can't be checked.".into()))?;
    let sums = dl.get_bytes(&sums_url).await?;
    // The list is only trusted when signed with the release key, so a
    // changed release (files and list together) is refused.
    let sig_url = r
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt.minisig")
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| Error::Invalid("The release has no SHA256SUMS.txt.minisig, so the download can't be trusted.".into()))?;
    let sig = dl.get_bytes(&sig_url).await?;
    verify_sums(&sums, &String::from_utf8_lossy(&sig))?;
    expected_sha(&String::from_utf8_lossy(&sums), &asset.name)
        .ok_or_else(|| Error::Invalid(format!("SHA256SUMS.txt does not list {}.", asset.name)))
}

/// Downloads `asset` to `part`, checks its SHA-256, makes it executable and
/// renames it to `target`.
async fn fetch_verified(
    dl: Downloader,
    asset: Asset,
    sha: String,
    part: PathBuf,
    target: PathBuf,
    progress: Option<ProgressFn>,
) -> natsu_core::Result<()> {
    /// Removes the partial file unless the update got to the end (also
    /// when the task is cancelled mid-download).
    struct Cleanup<'a>(&'a Path, bool);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            if !self.1 {
                let _ = std::fs::remove_file(self.0);
                let _ = std::fs::remove_file(self.0.with_extension("part.part"));
            }
        }
    }
    let mut cleanup = Cleanup(&part, false);
    let _ = std::fs::remove_file(&part);
    let item = DownloadItem::new(asset.browser_download_url, &part).size(Some(asset.size));
    dl.download_all(vec![item], progress).await?;
    let at = |e: std::io::Error| Error::Io { path: part.clone(), source: e };
    let got = {
        let p = part.clone();
        tokio::task::spawn_blocking(move || sha256_file(&p)).await.map_err(|e| Error::Invalid(e.to_string()))?.map_err(at)?
    };
    if got != sha {
        let _ = std::fs::remove_file(&part);
        return Err(Error::Invalid(format!("The download's SHA-256 does not match the release ({got} ≠ {sha}).")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755)).map_err(at)?;
    }
    // On Linux a running AppImage can be replaced: it keeps the old file open.
    std::fs::rename(&part, &target).map_err(at)?;
    cleanup.1 = true;
    Ok(())
}

#[tauri::command]
pub async fn check_update(state: State<'_, AppState>) -> CmdResult<UpdateInfo> {
    let r = latest(&state).await?;
    let method = method();
    let asset = pick(method, &r.assets);
    // Without a matching file (e.g. no AppImage in that release) it is a manual update.
    let method = if asset.is_none() { Method::Manual } else { method };
    Ok(UpdateInfo {
        current: CURRENT.to_owned(),
        latest: r.tag_name.trim_start_matches('v').to_owned(),
        available: newer(&r.tag_name, CURRENT),
        notes: r.body.unwrap_or_default(),
        url: r.html_url,
        published: r.published_at,
        method,
        asset: asset.map(|a| a.name.clone()),
        size: asset.map(|a| a.size),
        ready: PENDING.lock().unwrap().is_some(),
        source: r.source,
    })
}

/// Downloads the update (shown in Downloads) and puts it in place. Restart
/// with `restart_to_update` afterwards.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    // One update download at a time.
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err(CmdError("The update is already downloading.".into()));
    }
    let _running = Running;
    let r = latest(&state).await?;
    if !newer(&r.tag_name, CURRENT) {
        return Err(CmdError("Natsupak is already up to date.".into()));
    }
    let method = method();
    let Some(asset) = pick(method, &r.assets).cloned() else {
        return Err(CmdError("This copy of Natsupak can't update itself; download the new version from the release page.".into()));
    };
    // The name comes from the server and is joined onto a local folder.
    if !natsu_core::paths::valid_id(&asset.name) {
        return Err(CmdError(format!("The release lists an invalid file name: {}", asset.name)));
    }
    let sha = release_sha(&state.dl(), &r, &asset).await?;

    // AppImage: download next to the running file so the final rename stays
    // on one file system. Installer: into the temp folder.
    let (part, target) = match method {
        Method::Appimage => {
            let target = appimage_path().ok_or_else(|| CmdError("The AppImage was not found.".into()))?;
            let dir = target.parent().unwrap_or(Path::new(".")).to_path_buf();
            (dir.join(".natsupak-update.part"), target)
        }
        _ => {
            let dir = std::env::temp_dir();
            (dir.join(format!("{}.part", asset.name)), dir.join(&asset.name))
        }
    };
    let dl = state.dl();
    let title = format!("Natsupak {}", r.tag_name.trim_start_matches('v'));
    let job_target = target.clone();
    crate::modrinth::run_task(&app, &state, "natsupak".into(), title, "Updating Natsupak", move |progress| {
        fetch_verified(dl, asset, sha, part, job_target, Some(progress))
    })
    .await?;
    *PENDING.lock().unwrap() = Some(target);
    Ok(())
}

/// Starts the downloaded update and quits.
#[tauri::command]
pub fn restart_to_update(app: AppHandle) -> CmdResult<()> {
    let Some(path) = PENDING.lock().unwrap().clone() else {
        return Err(CmdError("No update has been downloaded.".into()));
    };
    let mut cmd = std::process::Command::new(&path);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        if let Some(appdir) = std::env::var_os("APPDIR") {
            crate::desktop::linux::clean_env(&mut cmd, &appdir.to_string_lossy());
        }
        // Its own process group, so it outlives this one.
        cmd.process_group(0);
    }
    cmd.spawn().map_err(|e| CmdError(format!("Could not start {}: {e}", path.display())))?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signed with the release key: `rsign sign -t test` over the text below.
    const SIG: &str = "untrusted comment: signature from rsign secret key\nRUS8xBKEX0H3ymaMW2pmdXw24gQPnx/oPkTmdH9VzqdAN7PDqsauKksNtjx+uHkNhzE2gXl05OVOTWi42umN/CsqivDf+U8OtgI=\ntrusted comment: test\nq8cCvhkZzDAp59vF1I6ZZLO9/q3XqPYyOwUOLL9Y9WFQbg3lCBqZO5Of/m+2TMhM/W87YSZLUr1Km5e7OT94CQ==\n";

    #[test]
    fn sums_need_the_release_signature() {
        let sums = b"abc  natsupak.AppImage\n";
        assert!(verify_sums(sums, SIG).is_ok());
        assert!(verify_sums(b"abd  natsupak.AppImage\n", SIG).is_err());
        assert!(verify_sums(sums, "garbage").is_err());
    }

    #[test]
    fn compares_versions() {
        assert!(newer("v0.2.0", "0.1.2"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("v0.1.2", "0.1.2"));
        assert!(!newer("v0.1.0", "0.1.2"));
        assert!(!newer("0.2.0-beta", "0.2.0"));
        assert!(newer("v0.2.0", "0.2.0-rc.1"));
    }

    #[test]
    fn newer_release_site_wins() {
        let r = |tag: &str, source| Release {
            tag_name: tag.into(),
            html_url: String::new(),
            body: None,
            published_at: None,
            assets: vec![],
            source,
        };
        assert_eq!(choose(r("v0.3.0", "gitea"), r("v0.3.0", "github")).source, "gitea");
        assert_eq!(choose(r("v0.3.0", "gitea"), r("v0.3.1", "github")).source, "github");
        assert_eq!(choose(r("v0.4.0", "gitea"), r("v0.3.1", "github")).source, "gitea");
    }

    #[test]
    fn reads_sha256sums() {
        let sums = "aa11  Natsupak_0.2.0_amd64.AppImage\nbb22 *Natsupak_0.2.0_x64-setup.exe\n";
        assert_eq!(expected_sha(sums, "Natsupak_0.2.0_amd64.AppImage").as_deref(), Some("aa11"));
        assert_eq!(expected_sha(sums, "Natsupak_0.2.0_x64-setup.exe").as_deref(), Some("bb22"));
        assert_eq!(expected_sha(sums, "other"), None);
    }

    #[test]
    fn picks_the_file_for_the_install_kind() {
        let a = |n: &str| Asset { name: n.into(), size: 1, browser_download_url: String::new() };
        let assets = [a("Natsupak_0.2.0_amd64.deb"), a("Natsupak_0.2.0_amd64.AppImage"), a("Natsupak_0.2.0_x64-setup.exe")];
        assert_eq!(pick(Method::Appimage, &assets).unwrap().name, "Natsupak_0.2.0_amd64.AppImage");
        assert_eq!(pick(Method::Installer, &assets).unwrap().name, "Natsupak_0.2.0_x64-setup.exe");
        assert!(pick(Method::Manual, &assets).is_none());
    }

    /// Downloads the newest Gitea release's AppImage into a temp folder the
    /// way an update does (SHA-256 from SHA256SUMS.txt, rename into place).
    /// `cargo test -p natsupak update_live -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn update_live() {
        let dl = Downloader::new(4).unwrap();
        let r: Release = dl.get_json(LATEST).await.unwrap();
        let asset = pick(Method::Appimage, &r.assets).cloned().expect("release has an AppImage");
        let sha = release_sha(&dl, &r, &asset).await.unwrap();
        let dir = std::env::temp_dir().join(format!("natsupak-update-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("Natsupak.AppImage");
        std::fs::write(&target, b"old").unwrap();
        fetch_verified(dl, asset.clone(), sha.clone(), dir.join(".natsupak-update.part"), target.clone(), None)
            .await
            .unwrap();
        assert_eq!(sha256_file(&target).unwrap(), sha);
        assert_eq!(std::fs::metadata(&target).unwrap().len(), asset.size);
        assert!(!dir.join(".natsupak-update.part").exists());
        println!("{} {} → {}", r.tag_name, asset.name, target.display());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
