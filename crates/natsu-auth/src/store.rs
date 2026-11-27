//! Account metadata (`accounts.json`) and token storage (system keyring).

use std::{
    collections::HashMap,
    fmt, fs,
    future::Future,
    path::Path,
    sync::Mutex,
};

use secret_service::{EncryptionType, SecretService};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

// ---------------------------------------------------------------------------
// accounts.json

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountsFile {
    /// UUID of the active account.
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub accounts: Vec<AccountInfo>,
}

/// Public profile data only; never tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    /// UUID without dashes.
    pub uuid: String,
    pub username: String,
    #[serde(default)]
    pub skin_url: Option<String>,
    /// Unix seconds.
    pub added_at: u64,
    #[serde(default)]
    pub last_used: Option<u64>,
}

impl AccountsFile {
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|source| {
                Error::Core(natsu_core::Error::Json {
                    path: path.to_owned(),
                    source,
                })
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(io_err(path, source)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
        }
        let text = serde_json::to_vec_pretty(self).expect("accounts serialize");
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|e| io_err(&tmp, e))?;
        fs::rename(&tmp, path).map_err(|e| io_err(path, e))
    }

    /// Matches a UUID (with or without dashes) or a username (any case).
    pub fn find(&self, query: &str) -> Option<&AccountInfo> {
        let q = query.replace('-', "").to_lowercase();
        self.accounts
            .iter()
            .find(|a| a.uuid == q)
            .or_else(|| self.accounts.iter().find(|a| a.username.to_lowercase() == query.to_lowercase()))
    }

    pub fn active(&self) -> Option<&AccountInfo> {
        self.active.as_deref().and_then(|u| self.accounts.iter().find(|a| a.uuid == u))
    }

    /// Inserts or updates by UUID; the first account becomes active.
    pub fn upsert(&mut self, info: AccountInfo) {
        match self.accounts.iter_mut().find(|a| a.uuid == info.uuid) {
            Some(existing) => {
                existing.username = info.username;
                existing.skin_url = info.skin_url;
                existing.last_used = info.last_used.or(existing.last_used);
            }
            None => self.accounts.push(info.clone()),
        }
        if self.active().is_none() {
            self.active = Some(info.uuid);
        }
    }

    /// Removes by UUID; if it was active, the first remaining one takes over.
    pub fn remove(&mut self, uuid: &str) -> Option<AccountInfo> {
        let pos = self.accounts.iter().position(|a| a.uuid == uuid)?;
        let removed = self.accounts.remove(pos);
        if self.active.as_deref() == Some(uuid) {
            self.active = self.accounts.first().map(|a| a.uuid.clone());
        }
        Some(removed)
    }
}

fn io_err(path: &Path, source: std::io::Error) -> Error {
    Error::Core(natsu_core::Error::Io {
        path: path.to_owned(),
        source,
    })
}

// ---------------------------------------------------------------------------
// Secrets

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSecrets {
    pub ms_refresh_token: String,
    pub mc_access_token: String,
    /// Unix seconds.
    pub mc_expires_at: u64,
}

impl fmt::Debug for AccountSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountSecrets")
            .field("mc_expires_at", &self.mc_expires_at)
            .finish_non_exhaustive()
    }
}

/// Where tokens are kept, keyed by account UUID.
pub trait SecretStore: Send + Sync {
    fn load(&self, uuid: &str) -> impl Future<Output = Result<Option<AccountSecrets>>> + Send;
    fn save(
        &self,
        uuid: &str,
        username: &str,
        secrets: &AccountSecrets,
    ) -> impl Future<Output = Result<()>> + Send;
    fn delete(&self, uuid: &str) -> impl Future<Output = Result<()>> + Send;
}

/// Freedesktop Secret Service (GNOME Keyring, KWallet, KeePassXC, …).
#[derive(Debug, Clone, Default)]
pub struct KeyringStore;

pub const KEYRING_APP: &str = "natsupak";
/// Entries saved before the rename from NatsuLauncher; moved on first read.
const LEGACY_KEYRING_APP: &str = "natsu-launcher";

fn attrs(uuid: &str) -> HashMap<&str, &str> {
    app_attrs(KEYRING_APP, uuid)
}

fn app_attrs<'a>(app: &'a str, uuid: &'a str) -> HashMap<&'a str, &'a str> {
    HashMap::from([("application", app), ("account", uuid)])
}

fn ks(e: secret_service::Error) -> Error {
    Error::Keyring(e.to_string())
}

impl SecretStore for KeyringStore {
    async fn load(&self, uuid: &str) -> Result<Option<AccountSecrets>> {
        let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
        let mut found = ss.search_items(attrs(uuid)).await.map_err(ks)?;
        let mut legacy = false;
        if found.unlocked.is_empty() && found.locked.is_empty() {
            found = ss.search_items(app_attrs(LEGACY_KEYRING_APP, uuid)).await.map_err(ks)?;
            legacy = true;
        }
        let item = match (found.unlocked.first(), found.locked.first()) {
            (Some(item), _) => item,
            (None, Some(item)) => {
                item.unlock().await.map_err(ks)?;
                item
            }
            (None, None) => return Ok(None),
        };
        let bytes = item.get_secret().await.map_err(ks)?;
        if legacy {
            // Re-file under the new name; the old entry goes once that worked.
            let label = item.get_label().await.unwrap_or_default();
            let username = label.rsplit(": ").next().unwrap_or(uuid).to_owned();
            if let Ok(secrets) = serde_json::from_slice::<AccountSecrets>(&bytes)
                && self.save(uuid, &username, &secrets).await.is_ok()
            {
                let _ = item.delete().await;
            }
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| Error::Keyring(format!("stored secret is unreadable: {e}")))
    }

    async fn save(&self, uuid: &str, username: &str, secrets: &AccountSecrets) -> Result<()> {
        let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
        let collection = match ss.get_default_collection().await {
            Ok(c) => c,
            Err(_) => ss.get_any_collection().await.map_err(ks)?,
        };
        collection.ensure_unlocked().await.map_err(ks)?;
        let payload = serde_json::to_vec(secrets).expect("secrets serialize");
        collection
            .create_item(
                &format!("Natsupak: {username}"),
                attrs(uuid),
                &payload,
                true,
                "application/json",
            )
            .await
            .map_err(ks)?;
        Ok(())
    }

    async fn delete(&self, uuid: &str) -> Result<()> {
        let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
        let mut found = ss.search_items(attrs(uuid)).await.map_err(ks)?;
        let old = ss.search_items(app_attrs(LEGACY_KEYRING_APP, uuid)).await.map_err(ks)?;
        found.unlocked.extend(old.unlocked);
        found.locked.extend(old.locked);
        for item in found.unlocked.iter().chain(found.locked.iter()) {
            item.delete().await.map_err(ks)?;
        }
        Ok(())
    }
}

/// In-process store for tests.
#[derive(Debug, Default)]
pub struct MemoryStore(Mutex<HashMap<String, AccountSecrets>>);

impl SecretStore for MemoryStore {
    async fn load(&self, uuid: &str) -> Result<Option<AccountSecrets>> {
        Ok(self.0.lock().unwrap().get(uuid).cloned())
    }

    async fn save(&self, uuid: &str, _username: &str, secrets: &AccountSecrets) -> Result<()> {
        self.0.lock().unwrap().insert(uuid.to_owned(), secrets.clone());
        Ok(())
    }

    async fn delete(&self, uuid: &str) -> Result<()> {
        self.0.lock().unwrap().remove(uuid);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(uuid: &str, name: &str) -> AccountInfo {
        AccountInfo {
            uuid: uuid.into(),
            username: name.into(),
            skin_url: None,
            added_at: 0,
            last_used: None,
        }
    }

    #[test]
    fn accounts_file_ops() {
        let mut f = AccountsFile::default();
        f.upsert(info("aa11", "Alice"));
        f.upsert(info("bb22", "Bob"));
        assert_eq!(f.active.as_deref(), Some("aa11"));
        assert_eq!(f.find("bob").unwrap().uuid, "bb22");
        assert_eq!(f.find("AA-11").unwrap().username, "Alice");
        f.upsert(info("aa11", "Alicia"));
        assert_eq!(f.accounts.len(), 2);
        assert_eq!(f.find("aa11").unwrap().username, "Alicia");
        f.remove("aa11");
        assert_eq!(f.active.as_deref(), Some("bb22"));
    }

    #[test]
    fn secrets_debug_is_redacted() {
        let s = AccountSecrets {
            ms_refresh_token: "SECRET-R".into(),
            mc_access_token: "SECRET-A".into(),
            mc_expires_at: 1,
        };
        assert!(!format!("{s:?}").contains("SECRET"));
    }

    /// Round-trips through the real Secret Service. Run manually:
    /// `cargo test -p natsu-auth -- --ignored keyring_roundtrip`
    #[tokio::test]
    #[ignore = "touches the desktop keyring"]
    async fn keyring_roundtrip() {
        let store = KeyringStore;
        let uuid = "00000000000000000000000000natsu0";
        let s = AccountSecrets {
            ms_refresh_token: "r".into(),
            mc_access_token: "a".into(),
            mc_expires_at: 42,
        };
        store.save(uuid, "test", &s).await.unwrap();
        assert_eq!(store.load(uuid).await.unwrap(), Some(s.clone()));
        let s2 = AccountSecrets { mc_expires_at: 43, ..s };
        store.save(uuid, "test", &s2).await.unwrap();
        assert_eq!(store.load(uuid).await.unwrap(), Some(s2));
        store.delete(uuid).await.unwrap();
        assert_eq!(store.load(uuid).await.unwrap(), None);
    }
}
