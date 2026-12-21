//! Default in-game options: `<data>/options.txt` is a template of Minecraft's
//! own `options.txt` (`key:value` lines) copied into every new instance.
//! Minecraft upgrades older files and ignores keys it does not know, so one
//! template works across versions.

use std::path::{Path, PathBuf};

use crate::{Result, error::IoContext, paths::DataDir};

const FILE: &str = "options.txt";

pub fn template_path(data: &DataDir) -> PathBuf {
    data.root().join(FILE)
}

/// `key:value` pairs in file order. Lines without a `:` are dropped.
pub fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            (!k.is_empty()).then(|| (k.to_owned(), v.to_owned()))
        })
        .collect()
}

pub fn render(pairs: &[(String, String)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}:{v}\n")).collect()
}

/// The template's options, or `None` when there is no template.
pub fn read_template(data: &DataDir) -> Result<Option<Vec<(String, String)>>> {
    let path = template_path(data);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(parse(&text))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(crate::Error::Io { path, source: e }),
    }
}

/// Sets (or, with `None`, removes) options in the template, keeping every
/// other line and the order; creates the template when needed.
pub fn update_template(data: &DataDir, changes: &[(String, Option<String>)]) -> Result<()> {
    // One `key:value` per line: a line break would add other settings.
    if let Some((k, _)) = changes
        .iter()
        .find(|(k, v)| k.contains(['\n', '\r', ':']) || v.as_deref().is_some_and(|v| v.contains(['\n', '\r'])))
    {
        return Err(crate::Error::Invalid(format!("invalid game option `{k}`")));
    }
    let mut pairs = read_template(data)?.unwrap_or_default();
    for (key, value) in changes {
        let pos = pairs.iter().position(|(k, _)| k == key);
        match (pos, value) {
            (Some(i), Some(v)) => pairs[i].1 = v.clone(),
            (Some(i), None) => {
                pairs.remove(i);
            }
            (None, Some(v)) => pairs.push((key.clone(), v.clone())),
            (None, None) => {}
        }
    }
    write_atomic(&template_path(data), &render(&pairs))
}

/// Replaces the template with a copy of an instance's `options.txt`.
pub fn capture_template(data: &DataDir, game_dir: &Path) -> Result<usize> {
    let src = game_dir.join(FILE);
    let text = std::fs::read_to_string(&src).at(&src)?;
    let pairs = parse(&text);
    write_atomic(&template_path(data), &render(&pairs))?;
    Ok(pairs.len())
}

pub fn clear_template(data: &DataDir) -> Result<()> {
    let path = template_path(data);
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(crate::Error::Io { path, source: e }),
        _ => Ok(()),
    }
}

/// Copies the template into a game directory that has no `options.txt` yet.
pub fn apply_template(data: &DataDir, game_dir: &Path) -> Result<bool> {
    let (src, dest) = (template_path(data), game_dir.join(FILE));
    if !src.is_file() || dest.exists() {
        return Ok(false);
    }
    std::fs::copy(&src, &dest).at(&dest)?;
    Ok(true)
}

fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).at(dir)?;
    }
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, text).at(&tmp)?;
    std::fs::rename(&tmp, path).at(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_template_in_place() {
        let root = std::env::temp_dir().join(format!("natsu-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = DataDir::new(&root);
        let game = root.join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(FILE), "version:3955\nfov:0.0\nkey_key.jump:key.keyboard.space\nlang:en_us\n").unwrap();

        assert_eq!(capture_template(&data, &game).unwrap(), 4);
        update_template(
            &data,
            &[("fov".into(), Some("0.5".into())), ("lang".into(), None), ("guiScale".into(), Some("2".into()))],
        )
        .unwrap();
        let t = std::fs::read_to_string(template_path(&data)).unwrap();
        assert_eq!(t, "version:3955\nfov:0.5\nkey_key.jump:key.keyboard.space\nguiScale:2\n");

        // New game folders get it; existing options are never overwritten.
        let fresh = root.join("fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        assert!(apply_template(&data, &fresh).unwrap());
        assert!(!apply_template(&data, &game).unwrap());
        assert_eq!(std::fs::read_to_string(game.join(FILE)).unwrap().lines().nth(1), Some("fov:0.0"));

        clear_template(&data).unwrap();
        assert!(read_template(&data).unwrap().is_none());
        clear_template(&data).unwrap();
        std::fs::remove_dir_all(root).ok();
    }
}
