//! Service tokens (e.g. a Gitea access token) kept in the system keyring
//! under the launcher's application name, keyed by service and host.

use crate::{
    error::{Error, Result},
    keyring,
};

/// The stored token for `service`/`key`, if any.
pub async fn load(service: &str, key: &str) -> Result<Option<String>> {
    match keyring::load(&[("service", service), ("key", key)]).await? {
        Some(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| Error::Keyring("stored token is not text".into())),
        None => Ok(None),
    }
}

/// Stores (or replaces) the token for `service`/`key`.
pub async fn save(service: &str, key: &str, label: &str, token: &str) -> Result<()> {
    keyring::save(&[("service", service), ("key", key)], label, token.as_bytes(), "text/plain").await
}

pub async fn delete(service: &str, key: &str) -> Result<()> {
    keyring::delete(&[("service", service), ("key", key)]).await
}
