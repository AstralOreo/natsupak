//! The icon library: imported images live in `<data>/icons/` as 512×512
//! PNGs. Choosing one copies it to the instance's own `profileImage`; the
//! instance.toml keeps the library name it came from. Imports are
//! center-cropped to a square and deduplicated by content hash.

use std::path::{Path, PathBuf};

use natsu_core::{
    instance::{Instance, slugify},
    paths::DataDir,
};
use serde::Serialize;
use tauri::State;

use crate::state::{AppState, CmdError, CmdResult, err};

const ICON_SIZE: u32 = 512;
/// Small sources with few distinct colors are pixel art and are scaled up with
/// hard edges; everything else (including small smooth logos, such as most
/// modpack icons) is resampled smoothly.
const PIXEL_ART_MAX: u32 = 128;
const PIXEL_ART_COLORS: usize = 64;

fn looks_like_pixel_art(img: &image::DynamicImage) -> bool {
    if img.width().max(img.height()) > PIXEL_ART_MAX {
        return false;
    }
    let mut seen = std::collections::HashSet::new();
    for p in img.to_rgba8().pixels() {
        seen.insert(p.0);
        if seen.len() > PIXEL_ART_COLORS {
            return false;
        }
    }
    true
}

#[derive(Serialize)]
pub struct IconDto {
    /// File name in the icons folder; what `instance.toml` stores.
    name: String,
    path: String,
    /// Changes with the file (cache-buster for the webview).
    version: u64,
}

fn mtime_ms(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dto(path: &Path) -> IconDto {
    IconDto {
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        path: path.to_string_lossy().into_owned(),
        version: mtime_ms(path),
    }
}

/// A plain file name inside the icons folder (no separators, no dot-files).
fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\'])
}

/// Where an instance's icon is on disk: its own `profileImage`.
pub fn icon_path(_data: &DataDir, inst: &Instance) -> Option<PathBuf> {
    Some(inst.icon_file()).filter(|p| p.is_file())
}

/// Makes the instance's icon a copy of library icon `name` (or removes it).
/// `config.icon` remembers the library name; the image lives in the instance.
pub fn apply_icon(data: &DataDir, inst: &mut Instance, name: Option<String>) -> CmdResult<()> {
    match &name {
        Some(n) => {
            ensure_exists(data, n)?;
            std::fs::copy(data.icons().join(n), inst.icon_file())?;
        }
        None => {
            let _ = std::fs::remove_file(inst.icon_file());
        }
    }
    inst.config.icon = name;
    Ok(())
}

/// Brings older instances up to date: the icon used to live only in the
/// shared library (or as a differently named file in the instance folder).
pub fn migrate_icon(data: &DataDir, inst: &mut Instance) {
    let Some(name) = inst.config.icon.clone() else { return };
    if !valid_name(&name) || inst.icon_file().is_file() {
        return;
    }
    let shared = data.icons().join(&name);
    if shared.is_file() {
        let _ = std::fs::copy(shared, inst.icon_file());
        return;
    }
    let local = inst.dir.join(&name);
    if local.is_file()
        && let Ok(new) = store_png(data, &local, &inst.id)
    {
        let _ = std::fs::copy(data.icons().join(&new), inst.icon_file());
        inst.config.icon = Some(new);
        if inst.save().is_ok() && name != natsu_core::instance::ICON_FILE {
            let _ = std::fs::remove_file(local);
        }
    }
}

/// Center-crops an image to a square and scales it to 512×512. Small
/// sources (pixel art) keep hard edges; everything else is resampled smoothly,
/// so the webview never has to upscale or pixelate it.
fn square_icon(src: &Path) -> CmdResult<image::DynamicImage> {
    // Sniff the format from the content: file names lie (a WebP saved as .png).
    let img = image::ImageReader::open(src)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| format!("Cannot read {}: {e}", src.display()))?
        .decode()
        .map_err(|e| format!("Cannot read {}: {e}", src.display()))?;
    square_of(img)
}

fn square_of(img: image::DynamicImage) -> CmdResult<image::DynamicImage> {
    let side = img.width().min(img.height());
    if side == 0 {
        return err("That image is empty");
    }
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let filter = if looks_like_pixel_art(&square) {
        image::imageops::FilterType::Nearest
    } else {
        image::imageops::FilterType::Lanczos3
    };
    Ok(square.resize_exact(ICON_SIZE, ICON_SIZE, filter))
}

/// Square-crops and resizes `src`, writing the result to `dest` as a PNG.
fn encode_square_png(src: &Path, dest: &Path) -> CmdResult<()> {
    let icon = square_icon(src)?;
    icon.save_with_format(dest, image::ImageFormat::Png)
        .map_err(|e| CmdError(format!("Cannot save icon: {e}")))
}

/// Encodes `src` as a library icon and returns its file name,
/// `<slug>-<sha1 prefix>.png`. Importing the same picture twice reuses
/// the existing file.
fn store_png(data: &DataDir, src: &Path, fallback_slug: &str) -> CmdResult<String> {
    let dir = data.icons();
    std::fs::create_dir_all(&dir)?;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!(".import-{}-{n}.png", std::process::id()));
    encode_square_png(src, &tmp)?;
    let hash = natsu_download::sha1_file(&tmp).map_err(|e| CmdError(e.to_string()))?;
    let stem = src.file_stem().map(|s| slugify(&s.to_string_lossy())).unwrap_or_default();
    let stem = if stem.is_empty() { slugify(fallback_slug) } else { stem };
    let stem: String = stem.chars().take(40).collect();
    // Same picture imported before (any name): reuse it.
    let short = &hash[..10];
    if let Ok(rd) = std::fs::read_dir(&dir)
        && let Some(existing) = rd
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.ends_with(&format!("-{short}.png")))
    {
        let _ = std::fs::remove_file(&tmp);
        return Ok(existing);
    }
    let name = format!("{}-{short}.png", if stem.is_empty() { "icon" } else { &stem });
    std::fs::rename(&tmp, dir.join(&name))?;
    Ok(name)
}

/// Gives `inst` the icon in `bytes` (any image format), straight from a
/// modpack's own metadata. This never touches the icons library: it is not
/// something the user picked, so it must not show up there to pick again.
pub(crate) fn set_icon_from_bytes(_data: &DataDir, inst: &mut Instance, bytes: &[u8], _stem: &str) -> CmdResult<()> {
    let img = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| CmdError(format!("Cannot read the pack icon: {e}")))?
        .decode()
        .map_err(|e| CmdError(format!("Cannot read the pack icon: {e}")))?;
    square_of(img)?
        .save_with_format(inst.icon_file(), image::ImageFormat::Png)
        .map_err(|e| CmdError(format!("Cannot save icon: {e}")))
}

#[tauri::command]
pub fn list_icons(state: State<'_, AppState>) -> CmdResult<Vec<IconDto>> {
    let dir = state.data()?.icons();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut icons: Vec<IconDto> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))
                && p.file_name().is_some_and(|n| valid_name(&n.to_string_lossy()))
        })
        .map(|p| dto(&p))
        .collect();
    icons.sort_by_key(|i| std::cmp::Reverse(i.version));
    Ok(icons)
}

/// Imports an image file into the library and returns the new icon.
#[tauri::command]
pub async fn import_icon(state: State<'_, AppState>, source: String) -> CmdResult<IconDto> {
    let data = state.data()?;
    let src = expand_home(&source);
    let name = {
        let data = data.clone();
        tokio::task::spawn_blocking(move || store_png(&data, &src, "icon")).await??
    };
    Ok(dto(&data.icons().join(name)))
}

/// `~/…` as the home folder (pasted paths often start that way).
fn expand_home(path: &str) -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

/// Deletes a library icon that no instance uses.
#[tauri::command]
pub fn delete_icon(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    if !valid_name(&name) {
        return err("Not an icon");
    }
    let data = state.data()?;
    let users: Vec<String> = Instance::list(&data)?
        .into_iter()
        .filter(|i| i.config.icon.as_deref() == Some(name.as_str()))
        .map(|i| i.config.name)
        .collect();
    if !users.is_empty() {
        return err(format!("This icon is used by {}", users.join(", ")));
    }
    std::fs::remove_file(data.icons().join(&name))?;
    Ok(())
}

/// Checks that `name` is an icon in the library.
pub fn ensure_exists(data: &DataDir, name: &str) -> CmdResult<()> {
    if valid_name(name) && data.icons().join(name).is_file() {
        Ok(())
    } else {
        err(format!("Icon {name} is not in the icon library"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_to_centered_square() {
        let dir = std::env::temp_dir().join(format!("natsu-icon-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 300×100: red left third, green middle, blue right third.
        let img = image::RgbImage::from_fn(300, 100, |x, _| match x / 100 {
            0 => image::Rgb([255, 0, 0]),
            1 => image::Rgb([0, 255, 0]),
            _ => image::Rgb([0, 0, 255]),
        });
        let src = dir.join("wide.png");
        img.save(&src).unwrap();
        let out = square_icon(&src).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (ICON_SIZE, ICON_SIZE));
        // Only the centered middle square survives.
        assert_eq!(out.get_pixel(0, ICON_SIZE / 2), &image::Rgb([0, 255, 0]));
        assert_eq!(out.get_pixel(ICON_SIZE - 1, ICON_SIZE / 2), &image::Rgb([0, 255, 0]));

        let data = DataDir::new(&dir);
        let a = store_png(&data, &src, "x").unwrap();
        let b = store_png(&data, &src, "x").unwrap();
        assert_eq!(a, b, "same picture is stored once");
        assert!(a.starts_with("wide-") && a.ends_with(".png"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn pixel_art_keeps_hard_edges() {
        let dir = std::env::temp_dir().join(format!("natsu-icon-px-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 16×16 checkerboard of 8×8 cells.
        let img = image::RgbImage::from_fn(16, 16, |x, y| {
            if (x / 8 + y / 8) % 2 == 0 { image::Rgb([0, 0, 0]) } else { image::Rgb([255, 255, 255]) }
        });
        let src = dir.join("px.png");
        img.save(&src).unwrap();
        let out = square_icon(&src).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (ICON_SIZE, ICON_SIZE));
        // Right at the cell border there is no blended grey.
        let half = ICON_SIZE / 2;
        assert_eq!(out.get_pixel(half - 1, 0), &image::Rgb([0, 0, 0]));
        assert_eq!(out.get_pixel(half, 0), &image::Rgb([255, 255, 255]));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn small_smooth_logo_is_not_blocky() {
        let dir = std::env::temp_dir().join(format!("natsu-icon-smooth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 100×100 horizontal gradient: hundreds of colors, so it is not pixel art.
        let img = image::RgbImage::from_fn(100, 100, |x, _| image::Rgb([(x * 255 / 99) as u8, 80, 120]));
        let src = dir.join("smooth.png");
        img.save(&src).unwrap();
        let out = square_icon(&src).unwrap().to_rgb8();
        // Neighboring output pixels differ by at most a couple of levels (no 5px-wide steps).
        let jump = (0..ICON_SIZE - 1)
            .map(|x| (out.get_pixel(x, 10)[0] as i32 - out.get_pixel(x + 1, 10)[0] as i32).abs())
            .max()
            .unwrap();
        assert!(jump <= 3, "blocky: jump {jump}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn webp_content_with_png_name_is_read() {
        let dir = std::env::temp_dir().join(format!("natsu-icon-webp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbaImage::from_fn(96, 96, |x, y| image::Rgba([(x * 2) as u8, (y * 2) as u8, 90, 255]));
        let src = dir.join("pack.png");
        let mut bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::WebP).unwrap();
        std::fs::write(&src, bytes).unwrap();
        assert_eq!(square_icon(&src).unwrap().width(), ICON_SIZE);
        std::fs::remove_dir_all(dir).ok();
    }
}
