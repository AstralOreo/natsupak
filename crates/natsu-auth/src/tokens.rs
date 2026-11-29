//! Service tokens (e.g. a Gitea access token) kept in the Secret Service
//! keyring under the launcher's application name, keyed by service and host.

use std::collections::HashMap;

use secret_service::{EncryptionType, SecretService};

use crate::{
    error::{Error, Result},
    store::KEYRING_APP,
};

fn attrs<'a>(service: &'a str, key: &'a str) -> HashMap<&'a str, &'a str> {
    HashMap::from([("application", KEYRING_APP), ("service", service), ("key", key)])
}

fn ks(e: secret_service::Error) -> Error {
    Error::Keyring(e.to_string())
}

/// The stored token for `service`/`key`, if any.
pub async fn load(service: &str, key: &str) -> Result<Option<String>> {
    let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
    let found = ss.search_items(attrs(service, key)).await.map_err(ks)?;
    let item = match (found.unlocked.first(), found.locked.first()) {
        (Some(item), _) => item,
        (None, Some(item)) => {
            item.unlock().await.map_err(ks)?;
            item
        }
        (None, None) => return Ok(None),
    };
    let bytes = item.get_secret().await.map_err(ks)?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| Error::Keyring("stored token is not text".into()))
}

/// Stores (or replaces) the token for `service`/`key`.
pub async fn save(service: &str, key: &str, label: &str, token: &str) -> Result<()> {
    let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
    let collection = match ss.get_default_collection().await {
        Ok(c) => c,
        Err(_) => ss.get_any_collection().await.map_err(ks)?,
    };
    collection.ensure_unlocked().await.map_err(ks)?;
    collection
        .create_item(label, attrs(service, key), token.as_bytes(), true, "text/plain")
        .await
        .map_err(ks)?;
    Ok(())
}

pub async fn delete(service: &str, key: &str) -> Result<()> {
    let ss = SecretService::connect(EncryptionType::Dh).await.map_err(ks)?;
    let found = ss.search_items(attrs(service, key)).await.map_err(ks)?;
    for item in found.unlocked.iter().chain(found.locked.iter()) {
        item.delete().await.map_err(ks)?;
    }
    Ok(())
}
