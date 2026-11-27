//! Xbox Live user token and XSTS token for Minecraft services.

use serde::Deserialize;
use serde_json::json;

use crate::{
    endpoints::Endpoints,
    error::{Error, Result, json},
};

pub const MINECRAFT_RELYING_PARTY: &str = "rp://api.minecraftservices.com/";

#[derive(Debug, Clone)]
pub struct XboxToken {
    pub token: String,
    /// User hash, needed to build the Minecraft identity token.
    pub uhs: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxResponse {
    token: String,
    display_claims: DisplayClaims,
}

#[derive(Deserialize)]
struct DisplayClaims {
    xui: Vec<Xui>,
}

#[derive(Deserialize)]
struct Xui {
    uhs: String,
}

#[derive(Deserialize)]
struct XboxError {
    #[serde(rename = "XErr")]
    xerr: u64,
    #[serde(rename = "Message", default)]
    message: String,
}

pub async fn authenticate(http: &reqwest::Client, ep: &Endpoints, ms_access_token: &str) -> Result<XboxToken> {
    let body = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access_token}"),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });
    post(http, &ep.xbl, &body, "signing in to Xbox Live").await
}

pub async fn authorize_xsts(http: &reqwest::Client, ep: &Endpoints, xbl: &XboxToken) -> Result<XboxToken> {
    let body = json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl.token] },
        "RelyingParty": MINECRAFT_RELYING_PARTY,
        "TokenType": "JWT",
    });
    post(http, &ep.xsts, &body, "authorizing with Xbox Live (XSTS)").await
}

async fn post(
    http: &reqwest::Client,
    url: &str,
    body: &serde_json::Value,
    ctx: &'static str,
) -> Result<XboxToken> {
    let resp = http
        .post(url)
        .header("Accept", "application/json")
        .header("x-xbl-contract-version", "1")
        .json(body)
        .send()
        .await
        .map_err(|source| Error::Http { context: ctx, source })?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        if let Ok(e) = serde_json::from_str::<XboxError>(&text) {
            return Err(Error::Xbox {
                code: e.xerr,
                message: xerr_message(e.xerr).map(str::to_owned).unwrap_or(e.message),
            });
        }
        return Err(Error::Status {
            context: ctx,
            status: status.as_u16(),
            body: crate::error::truncate(&text, 500),
        });
    }
    let r: XboxResponse = json(ctx, resp).await?;
    let uhs = r
        .display_claims
        .xui
        .into_iter()
        .next()
        .map(|x| x.uhs)
        .ok_or(Error::Status {
            context: ctx,
            status: status.as_u16(),
            body: "response has no user hash".into(),
        })?;
    Ok(XboxToken { token: r.token, uhs })
}

/// Human explanations for the documented XSTS error codes.
pub fn xerr_message(code: u64) -> Option<&'static str> {
    Some(match code {
        2148916227 => "this account is banned from Xbox Live",
        2148916229 => "a parent must allow this child account to play online (Xbox family settings)",
        2148916233 => "this Microsoft account has no Xbox profile; sign in once at xbox.com to create one",
        2148916234 => "the Xbox Live terms of use have not been accepted; sign in at xbox.com",
        2148916235 => "Xbox Live is not available in this account's country or region",
        2148916236 | 2148916237 => "this account needs adult verification on xbox.com (South Korea)",
        2148916238 => "this is a child account; it must be added to a Microsoft family by an adult",
        _ => return None,
    })
}
