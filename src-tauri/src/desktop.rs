//! Opening folders, files and links with the desktop's default app.
//!
//! Inside an AppImage the process environment points at the AppImage's own
//! libraries (`LD_LIBRARY_PATH`, `PATH`, `GTK_PATH`, ...). A file manager or
//! browser started with that environment loads those libraries instead of the
//! system's and can crash at once (Dolphin: "liblzma.so.5: version `XZ_5.4'
//! not found"). So under an AppImage we run `xdg-open` ourselves with every
//! AppImage path removed from its environment.

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// Opens a path or URL with the default app.
pub fn open(app: &AppHandle, target: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if let Some(appdir) = std::env::var_os("APPDIR").filter(|_| std::env::var_os("APPIMAGE").is_some()) {
        return linux::xdg_open(target, &appdir.to_string_lossy());
    }
    let opener = app.opener();
    let result = if target.starts_with("https://") || target.starts_with("http://") {
        opener.open_url(target, None::<&str>)
    } else {
        opener.open_path(target, None::<&str>)
    };
    result.map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
pub mod linux {
    use std::process::{Command, Stdio};

    /// Variables the AppImage runtime sets only for itself.
    const APPIMAGE_ONLY: &[&str] = &["APPDIR", "APPIMAGE", "ARGV0", "OWD", "PYTHONHOME", "PYTHONPATH", "PYTHONDONTWRITEBYTECODE", "PERLLIB"];

    pub fn xdg_open(target: &str, appdir: &str) -> Result<(), String> {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        clean_env(&mut cmd, appdir);
        let mut child = cmd.spawn().map_err(|e| format!("Could not run xdg-open: {e}"))?;
        // Reap it so it does not stay a zombie; xdg-open exits once the app is started.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// Removes the AppImage runtime's variables and path entries from `cmd`'s
    /// environment, so it runs with the system's libraries.
    pub fn clean_env(cmd: &mut Command, appdir: &str) {
        for (key, value) in std::env::vars_os() {
            let (Some(key), Some(value)) = (key.to_str(), value.to_str()) else { continue };
            if APPIMAGE_ONLY.contains(&key) {
                cmd.env_remove(key);
            } else if value.contains(appdir) {
                // Keep the system entries of path lists (PATH, XDG_DATA_DIRS);
                // drop variables that only point into the AppImage.
                let kept = clean_list(value, appdir);
                if kept.is_empty() { cmd.env_remove(key) } else { cmd.env(key, kept) };
            }
        }
    }

    /// `value` without the `:`-separated entries inside `appdir`.
    pub(super) fn clean_list(value: &str, appdir: &str) -> String {
        value.split(':').filter(|p| !p.is_empty() && !p.contains(appdir)).collect::<Vec<_>>().join(":")
    }

    #[cfg(test)]
    mod tests {
        use super::clean_list;

        #[test]
        fn drops_appimage_entries() {
            let app = "/tmp/.mount_X";
            assert_eq!(clean_list("/tmp/.mount_X/usr/bin/:/usr/bin:/bin", app), "/usr/bin:/bin");
            assert_eq!(clean_list("/tmp/.mount_X/usr/lib/:/tmp/.mount_X/lib", app), "");
            assert_eq!(clean_list("/tmp/.mount_X//usr/lib/gio/modules", app), "");
        }
    }
}

/// Keeps the app window on the app: a web page it is asked to load (a link
/// the page did not catch, a redirect) is refused and handed to the page as
/// `open-link`, which opens project links in the app and the rest in the
/// browser.
pub fn navigation_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri::Emitter;
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|webview, url| {
            if is_app_url(url.as_str()) {
                return true;
            }
            if matches!(url.scheme(), "http" | "https") {
                let _ = webview.emit("open-link", url.as_str());
            }
            false
        })
        .build()
}

/// The app's own pages: the bundled UI, the dev server, a blank page
/// (not `data:`/`blob:` pages, which could stand in for the app).
fn is_app_url(url: &str) -> bool {
    let host_is = |prefix: &str| {
        url.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
    };
    url.starts_with("tauri://")
        || url == "about:blank"
        || host_is("http://tauri.localhost")
        || host_is("https://tauri.localhost")
        || (cfg!(debug_assertions) && host_is("http://localhost:1420"))
}

#[cfg(test)]
mod tests {
    use super::is_app_url;

    #[test]
    fn only_the_app_itself_may_load_in_the_window() {
        assert!(is_app_url("tauri://localhost/index.html"));
        assert!(is_app_url("http://tauri.localhost/"));
        assert!(is_app_url("http://tauri.localhost"));
        assert!(is_app_url("about:blank"));
        assert!(!is_app_url("data:text/html,<h1>x</h1>"));
        assert!(!is_app_url("https://modrinth.com/mod/sodium"));
        assert!(!is_app_url("http://tauri.localhost.evil.example/"));
        assert!(!is_app_url("https://www.curseforge.com/minecraft/mc-mods/jei"));
    }
}
