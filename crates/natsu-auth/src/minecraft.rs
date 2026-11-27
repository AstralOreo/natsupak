//! Minecraft services: Xbox login and the player profile.

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    endpoints::Endpoints,
    error::{Error, Result, check, json},
    xbox::XboxToken,
};

pub struct McToken {
    pub access_token: String,
    /// Seconds (normally 86400).
    pub expires_in: u64,
}

#[derive(Deserialize)]
struct LoginResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    /// UUID without dashes.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub skins: Vec<Skin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skin {
    pub url: String,
    #[serde(default)]
    pub state: String,
}

impl Profile {
    pub fn active_skin_url(&self) -> Option<&str> {
        self.skins
            .iter()
            .find(|s| s.state == "ACTIVE")
            .or(self.skins.first())
            .map(|s| s.url.as_str())
    }
}

pub async fn login_with_xbox(http: &reqwest::Client, ep: &Endpoints, xsts: &XboxToken) -> Result<McToken> {
    const CTX: &str = "signing in to Minecraft services";
    let resp = http
        .post(&ep.mc_login)
        .json(&json!({ "identityToken": format!("XBL3.0 x={};{}", xsts.uhs, xsts.token) }))
        .send()
        .await
        .map_err(|source| Error::Http { context: CTX, source })?;
    if resp.status() == reqwest::StatusCode::FORBIDDEN {
        let body = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("errorMessage").and_then(|m| m.as_str()).map(str::to_owned))
            .unwrap_or(body);
        return Err(Error::AppNotApproved(crate::error::truncate(&msg, 300)));
    }
    let r: LoginResponse = json(CTX, check(CTX, resp).await?).await?;
    Ok(McToken {
        access_token: r.access_token,
        expires_in: r.expires_in,
    })
}

/// The player's profile, or `None` if the account has no Java Edition
/// profile (doesn't own the game, or never picked a name).
pub async fn profile(http: &reqwest::Client, ep: &Endpoints, mc_access_token: &str) -> Result<Option<Profile>> {
    const CTX: &str = "fetching Minecraft profile";
    let resp = http
        .get(&ep.mc_profile)
        .bearer_auth(mc_access_token)
        .send()
        .await
        .map_err(|source| Error::Http { context: CTX, source })?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    json(CTX, check(CTX, resp).await?).await.map(Some)
}

/// The `xuid` claim of a Minecraft access token (a JWT), if present.
pub fn xuid_from_token(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    match claims.get("xuid")? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xuid_from_jwt() {
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"xuid":"2535400000000000","sub":"x"}"#);
        assert_eq!(xuid_from_token(&format!("h.{payload}.s")).as_deref(), Some("2535400000000000"));
        assert_eq!(xuid_from_token("not-a-jwt"), None);
    }
}
