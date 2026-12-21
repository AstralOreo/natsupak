//! Microsoft account sign-in for Minecraft: Microsoft (device code) → Xbox
//! Live → XSTS → Minecraft services. Tokens are kept in the system keyring;
//! `accounts.json` holds only public profile data.

pub mod browser;
pub mod endpoints;
mod error;
mod keyring;
pub mod minecraft;
pub mod msa;
pub mod store;
pub mod tokens;
pub mod xbox;

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use natsu_core::{account::LaunchAccount, paths::DataDir};

pub use endpoints::Endpoints;
pub use error::{Error, Result};
pub use browser::BrowserLogin;
pub use msa::DeviceCode;
pub use store::{AccountInfo, AccountSecrets, AccountsFile, KeyringStore, MemoryStore, SecretStore};

/// Natsupak's public (secret-less) Azure app registration; `azure_client_id` in
/// config.toml overrides it.
pub const DEFAULT_CLIENT_ID: &str = "1ad5ceaf-634e-4581-ba22-90649458be74";

/// Refresh the Minecraft token when it has less than this left.
const REFRESH_MARGIN_SECS: u64 = 10 * 60;

pub struct Authenticator<S: SecretStore> {
    http: reqwest::Client,
    client_id: Option<String>,
    endpoints: Endpoints,
    store: S,
    accounts_path: PathBuf,
}

impl<S: SecretStore> Authenticator<S> {
    /// `client_id` is the user's Azure app ID from config.toml. It is only
    /// required for calls that reach Microsoft (sign-in, token refresh).
    pub fn new(http: reqwest::Client, client_id: Option<&str>, data: &DataDir, store: S) -> Self {
        let client_id = client_id
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .unwrap_or(DEFAULT_CLIENT_ID)
            .to_owned();
        let client_id = Some(client_id);
        Self {
            http,
            client_id,
            endpoints: Endpoints::default(),
            store,
            accounts_path: data.accounts(),
        }
    }

    fn client_id(&self) -> Result<&str> {
        self.client_id.as_deref().ok_or(Error::NoClientId)
    }

    pub fn with_endpoints(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = endpoints;
        self
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn accounts(&self) -> Result<AccountsFile> {
        AccountsFile::load(&self.accounts_path)
    }

    /// Browser sign-in (PKCE): open `.url`, then pass it to `complete_browser_login`.
    pub async fn begin_browser_login(&self) -> Result<BrowserLogin> {
        browser::begin(&self.endpoints, self.client_id()?).await
    }

    pub async fn complete_browser_login(&self, login: BrowserLogin) -> Result<AccountInfo> {
        let ms = login.finish(&self.http, &self.endpoints, self.client_id()?).await?;
        self.store_login(&ms).await
    }

    /// Step 1 of adding an account (device code): show `user_code` and `verification_uri`.
    pub async fn start_login(&self) -> Result<DeviceCode> {
        msa::start_device_code(&self.http, &self.endpoints, self.client_id()?).await
    }

    /// Step 2: waits for the user to finish, then signs in to Minecraft and
    /// stores the account. Signing in again with the same account updates it.
    pub async fn complete_login(&self, code: &DeviceCode) -> Result<AccountInfo> {
        let ms = msa::poll_device_code(&self.http, &self.endpoints, self.client_id()?, code).await?;
        self.store_login(&ms).await
    }

    async fn store_login(&self, ms: &msa::MsTokens) -> Result<AccountInfo> {
        let (info, secrets) = self.sign_in_minecraft(ms).await?;
        self.store.save(&info.uuid, &info.username, &secrets).await?;
        let mut file = self.accounts()?;
        file.upsert(info.clone());
        file.save(&self.accounts_path)?;
        Ok(info)
    }

    pub fn set_active(&self, query: &str) -> Result<AccountInfo> {
        let mut file = self.accounts()?;
        let info = file.find(query).cloned().ok_or_else(|| Error::AccountNotFound(query.to_owned()))?;
        file.active = Some(info.uuid.clone());
        file.save(&self.accounts_path)?;
        Ok(info)
    }

    /// Forgets an account and deletes its tokens from the keyring.
    pub async fn remove(&self, query: &str) -> Result<AccountInfo> {
        let file = self.accounts()?;
        let uuid = file
            .find(query)
            .map(|a| a.uuid.clone())
            .ok_or_else(|| Error::AccountNotFound(query.to_owned()))?;
        self.store.delete(&uuid).await?;
        // Read again: the file may have changed while the keyring was busy.
        let mut file = self.accounts()?;
        let removed = file.remove(&uuid).ok_or_else(|| Error::AccountNotFound(query.to_owned()))?;
        file.save(&self.accounts_path)?;
        Ok(removed)
    }

    /// Credentials for launching: `query` (UUID or name) or the active
    /// account. Refreshes tokens when the Minecraft token is close to expiry.
    pub async fn launch_account(&self, query: Option<&str>) -> Result<LaunchAccount> {
        let file = self.accounts()?;
        let info = match query {
            Some(q) => file.find(q).cloned().ok_or_else(|| Error::AccountNotFound(q.to_owned()))?,
            None => file.active().cloned().ok_or(Error::NoAccount)?,
        };
        let reauth = || Error::ReauthRequired {
            username: info.username.clone(),
        };
        let secrets = self.store.load(&info.uuid).await?.ok_or_else(reauth)?;

        let (info, secrets) = if secrets.mc_expires_at > now() + REFRESH_MARGIN_SECS {
            (info, secrets)
        } else {
            let ms = match msa::refresh(&self.http, &self.endpoints, self.client_id()?, &secrets.ms_refresh_token).await
            {
                Ok(ms) => ms,
                Err(Error::OAuth { error, .. }) if error == "invalid_grant" => return Err(reauth()),
                Err(e) => return Err(e),
            };
            // The refresh token rotates: keep the new one even when the
            // Xbox/Minecraft steps fail, or the next launch needs a new sign-in.
            let (fresh, secrets) = match self.sign_in_minecraft(&ms).await {
                Ok(r) => r,
                Err(e) => {
                    let kept = AccountSecrets {
                        ms_refresh_token: ms.refresh_token.clone(),
                        ..secrets
                    };
                    let _ = self.store.save(&info.uuid, &info.username, &kept).await;
                    return Err(e);
                }
            };
            if fresh.uuid != info.uuid {
                return Err(Error::Keyring(format!(
                    "saved sign-in for {} now belongs to a different profile ({})",
                    info.username, fresh.username
                )));
            }
            self.store.save(&fresh.uuid, &fresh.username, &secrets).await?;
            (fresh, secrets)
        };

        // Read again: a sign-in or removal may have saved meanwhile.
        let mut file = self.accounts()?;
        file.upsert(AccountInfo {
            last_used: Some(now()),
            ..info.clone()
        });
        file.save(&self.accounts_path)?;

        Ok(LaunchAccount {
            username: info.username,
            uuid: info.uuid,
            xuid: minecraft::xuid_from_token(&secrets.mc_access_token).unwrap_or_else(|| "0".into()),
            access_token: secrets.mc_access_token,
            user_type: "msa".into(),
        })
    }

    /// Xbox → XSTS → Minecraft → profile.
    async fn sign_in_minecraft(&self, ms: &msa::MsTokens) -> Result<(AccountInfo, AccountSecrets)> {
        let xbl = xbox::authenticate(&self.http, &self.endpoints, &ms.access_token).await?;
        let xsts = xbox::authorize_xsts(&self.http, &self.endpoints, &xbl).await?;
        let mc = minecraft::login_with_xbox(&self.http, &self.endpoints, &xsts).await?;
        let profile = minecraft::profile(&self.http, &self.endpoints, &mc.access_token)
            .await?
            .ok_or(Error::NoMinecraftProfile)?;
        let now = now();
        let info = AccountInfo {
            uuid: profile.id.replace('-', "").to_lowercase(),
            username: profile.name.clone(),
            skin_url: profile.active_skin_url().map(str::to_owned),
            added_at: now,
            last_used: None,
        };
        let secrets = AccountSecrets {
            ms_refresh_token: ms.refresh_token.clone(),
            mc_access_token: mc.access_token,
            mc_expires_at: now.saturating_add(mc.expires_in),
        };
        Ok((info, secrets))
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
