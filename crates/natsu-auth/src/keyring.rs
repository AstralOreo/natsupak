//! The system's secret storage, keyed by attribute pairs (`application` is
//! always added).
//!
//! - Linux: the freedesktop Secret Service (GNOME Keyring, KWallet, KeePassXC, …).
//! - Windows: files under `%LOCALAPPDATA%\natsupak\secrets`, encrypted with
//!   DPAPI for the signed-in Windows user. Credential Manager is not used:
//!   its 2.5 KB limit is smaller than a Microsoft refresh token can be.

use crate::error::Result;

pub const APP: &str = "natsupak";

pub async fn load(attrs: &[(&str, &str)]) -> Result<Option<Vec<u8>>> {
    imp::load(attrs).await
}

/// Stores (or replaces) the secret for `attrs`.
pub async fn save(attrs: &[(&str, &str)], label: &str, secret: &[u8], content_type: &str) -> Result<()> {
    imp::save(attrs, label, secret, content_type).await
}

pub async fn delete(attrs: &[(&str, &str)]) -> Result<()> {
    imp::delete(attrs).await
}

#[cfg(not(windows))]
mod imp {
    use std::collections::HashMap;

    use secret_service::{EncryptionType, SecretService};

    use super::APP;
    use crate::error::{Error, Result};

    fn map<'a>(attrs: &[(&'a str, &'a str)]) -> HashMap<&'a str, &'a str> {
        let mut m: HashMap<&str, &str> = attrs.iter().copied().collect();
        m.insert("application", APP);
        m
    }

    fn ks(e: secret_service::Error) -> Error {
        Error::Keyring(e.to_string())
    }

    pub async fn load(attrs: &[(&str, &str)]) -> Result<Option<Vec<u8>>> {
        let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
        let found = ss.search_items(map(attrs)).await.map_err(ks)?;
        let item = match (found.unlocked.first(), found.locked.first()) {
            (Some(item), _) => item,
            (None, Some(item)) => {
                item.unlock().await.map_err(ks)?;
                item
            }
            (None, None) => return Ok(None),
        };
        item.get_secret().await.map(Some).map_err(ks)
    }

    pub async fn save(attrs: &[(&str, &str)], label: &str, secret: &[u8], content_type: &str) -> Result<()> {
        let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
        let collection = match ss.get_default_collection().await {
            Ok(c) => c,
            Err(_) => ss.get_any_collection().await.map_err(ks)?,
        };
        collection.ensure_unlocked().await.map_err(ks)?;
        collection
            .create_item(label, map(attrs), secret, true, content_type)
            .await
            .map_err(ks)?;
        Ok(())
    }

    pub async fn delete(attrs: &[(&str, &str)]) -> Result<()> {
        let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
        let found = ss.search_items(map(attrs)).await.map_err(ks)?;
        for item in found.unlocked.iter().chain(found.locked.iter()) {
            item.delete().await.map_err(ks)?;
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;

    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    };

    use super::APP;
    use crate::error::{Error, Result};

    /// One file per secret, named by the hex of its attributes; a name that
    /// would be too long for Windows is the SHA-256 of the attributes
    /// instead (shorter names keep their old form, so nothing moves).
    fn path(attrs: &[(&str, &str)]) -> Result<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| Error::Keyring("LOCALAPPDATA is not set".into()))?;
        let mut sorted = attrs.to_vec();
        sorted.sort();
        let key: String = sorted.iter().map(|(k, v)| format!("{k}={v};")).collect();
        let mut name: String = key.bytes().map(|b| format!("{b:02x}")).collect();
        if name.len() > 120 {
            use sha2::Digest;
            name = format!("h-{:x}", sha2::Sha256::digest(key.as_bytes()));
        }
        Ok(PathBuf::from(base).join(APP).join("secrets").join(format!("{name}.bin")))
    }

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    /// Runs CryptProtectData (`protect`) or CryptUnprotectData on `data`.
    fn dpapi(data: &[u8], protect: bool) -> Result<Vec<u8>> {
        let input = blob(data);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: `input` points at `data`, alive for the call; `out` is
        // filled by the call and freed with LocalFree below.
        let ok = unsafe {
            if protect {
                CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            }
        };
        if ok == 0 {
            return Err(Error::Keyring(format!("DPAPI failed: {}", std::io::Error::last_os_error())));
        }
        if out.pbData.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: on success `out` holds `cbData` bytes allocated with
        // LocalAlloc (a null pointer, possible for an empty secret, is
        // handled above).
        let bytes = if out.cbData == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() }
        };
        unsafe { LocalFree(out.pbData.cast()) };
        Ok(bytes)
    }

    pub async fn load(attrs: &[(&str, &str)]) -> Result<Option<Vec<u8>>> {
        let p = path(attrs)?;
        match std::fs::read(&p) {
            Ok(enc) => dpapi(&enc, false).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Keyring(format!("{}: {e}", p.display()))),
        }
    }

    pub async fn save(attrs: &[(&str, &str)], _label: &str, secret: &[u8], _content_type: &str) -> Result<()> {
        let p = path(attrs)?;
        let enc = dpapi(secret, true)?;
        let fail = |e: std::io::Error| Error::Keyring(format!("{}: {e}", p.display()));
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        let tmp = p.with_extension(format!("{}.tmp", crate::store::unique()));
        std::fs::write(&tmp, enc).map_err(fail)?;
        std::fs::rename(&tmp, &p).map_err(fail)
    }

    pub async fn delete(attrs: &[(&str, &str)]) -> Result<()> {
        let p = path(attrs)?;
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Keyring(format!("{}: {e}", p.display()))),
            _ => Ok(()),
        }
    }
}
