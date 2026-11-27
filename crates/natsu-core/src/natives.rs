//! Extraction of legacy native-library jars (pre-1.19 LWJGL and friends).

use std::{fs, io, path::Path};

use crate::{
    Error, Result,
    error::IoContext,
    libraries::NativeJar,
};

/// Recreates `dest` and extracts every native jar into it.
pub fn extract_natives(jars: &[NativeJar], dest: &Path) -> Result<()> {
    if dest.exists() {
        fs::remove_dir_all(dest).at(dest)?;
    }
    fs::create_dir_all(dest).at(dest)?;

    for jar in jars {
        let zip_err = |source| Error::Zip {
            path: jar.path.clone(),
            source,
        };
        let file = fs::File::open(&jar.path).at(&jar.path)?;
        let mut archive = zip::ZipArchive::new(file).map_err(zip_err)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(zip_err)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_owned();
            if name.starts_with("META-INF/") || jar.exclude.iter().any(|e| name.starts_with(e)) {
                continue;
            }
            // `enclosed_name` rejects absolute paths and `..` traversal.
            let Some(rel) = entry.enclosed_name() else {
                continue;
            };
            let out_path = dest.join(rel);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).at(parent)?;
            }
            let mut out = fs::File::create(&out_path).at(&out_path)?;
            io::copy(&mut entry, &mut out).at(&out_path)?;
        }
    }
    Ok(())
}
