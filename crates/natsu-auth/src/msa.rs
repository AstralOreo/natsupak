//! Microsoft OAuth 2.0 device-code flow and refresh (consumer accounts).

use std::{
    fmt,
    time::{Duration, Instant},
};

use serde::Deserialize;

use crate::{
    endpoints::Endpoints,
    error::{Error, Result, check, json},
};

pub const SCOPE: &str = "XboxLive.signin offline_access";

/// What the user needs to finish signing in: open `verification_uri` and
/// enter `user_code`.
#[derive(Clone, Deserialize)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    /// Microsoft's ready-made instruction sentence.
    pub message: String,
    pub expires_in: u64,
    #[serde(default = "default_interval")]
    pub interval: u64,
    device_code: String,
}

fn default_interval() -> u64 {
    5
}

impl fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceCode")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("expires_in", &self.expires_in)
            .finish_non_exhaustive()
    }
}

pub struct MsTokens {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct OAuthError {
    error: String,
    #[serde(default)]
    error_description: String,
}

pub async fn start_device_code(http: &reqwest::Client, ep: &Endpoints, client_id: &str) -> Result<DeviceCode> {
    const CTX: &str = "requesting a Microsoft sign-in code";
    let resp = http
        .post(&ep.device_code)
        .form(&[("client_id", client_id), ("scope", SCOPE)])
        .send()
        .await
        .map_err(|source| Error::Http { context: CTX, source })?;
    if !resp.status().is_success() {
        return Err(oauth_error(CTX, resp).await);
    }
    json(CTX, resp).await
}

/// Polls until the user finishes (or abandons) the sign-in.
pub async fn poll_device_code(
    http: &reqwest::Client,
    ep: &Endpoints,
    client_id: &str,
    code: &DeviceCode,
) -> Result<MsTokens> {
    const CTX: &str = "waiting for Microsoft sign-in";
    let deadline = Instant::now() + Duration::from_secs(code.expires_in);
    let mut interval = code.interval;
    loop {
        // Never sleep past the code's expiry.
        let left = deadline.saturating_duration_since(Instant::now());
        tokio::time::sleep(Duration::from_secs(interval).min(left)).await;
        if Instant::now() >= deadline {
            return Err(Error::DeviceCodeExpired);
        }
        let resp = http
            .post(&ep.token)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", code.device_code.as_str()),
            ])
            .send()
            .await
            .map_err(|source| Error::Http { context: CTX, source })?;
        if resp.status().is_success() {
            return tokens(CTX, resp).await;
        }
        match oauth_error(CTX, resp).await {
            Error::OAuth { error, .. } if error == "authorization_pending" => {}
            Error::OAuth { error, .. } if error == "slow_down" => interval += 5,
            Error::OAuth { error, .. } if error == "expired_token" => return Err(Error::DeviceCodeExpired),
            Error::OAuth { error, .. } if error == "authorization_declined" => return Err(Error::LoginDeclined),
            other => return Err(other),
        }
    }
}

/// Exchanges a refresh token for new tokens. Microsoft rotates refresh
/// tokens, so the returned one must replace the stored one.
pub async fn refresh(
    http: &reqwest::Client,
    ep: &Endpoints,
    client_id: &str,
    refresh_token: &str,
) -> Result<MsTokens> {
    const CTX: &str = "refreshing Microsoft sign-in";
    let resp = http
        .post(&ep.token)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", SCOPE),
        ])
        .send()
        .await
        .map_err(|source| Error::Http { context: CTX, source })?;
    if !resp.status().is_success() {
        return Err(oauth_error(CTX, resp).await);
    }
    let mut t = tokens(CTX, resp).await?;
    if t.refresh_token.is_empty() {
        t.refresh_token = refresh_token.to_owned();
    }
    Ok(t)
}

pub(crate) async fn tokens_from(ctx: &'static str, resp: reqwest::Response) -> Result<MsTokens> {
    if !resp.status().is_success() {
        return Err(oauth_error(ctx, resp).await);
    }
    tokens(ctx, resp).await
}

async fn tokens(ctx: &'static str, resp: reqwest::Response) -> Result<MsTokens> {
    let t: TokenResponse = json(ctx, check(ctx, resp).await?).await?;
    Ok(MsTokens {
        access_token: t.access_token,
        refresh_token: t.refresh_token.unwrap_or_default(),
    })
}

async fn oauth_error(ctx: &'static str, resp: reqwest::Response) -> Error {
    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap_or_default();
    match serde_json::from_str::<OAuthError>(&body) {
        Ok(e) => Error::OAuth {
            error: e.error,
            description: e.error_description.lines().next().unwrap_or_default().to_owned(),
        },
        Err(_) => Error::Status {
            context: ctx,
            status,
            body: crate::error::truncate(&body, 500),
        },
    }
}
