#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{context}: {source}")]
    Http {
        context: &'static str,
        #[source]
        source: reqwest::Error,
    },
    #[error("{context}: HTTP {status}: {body}")]
    Status {
        context: &'static str,
        status: u16,
        body: String,
    },
    #[error("{context}: unexpected response: {source}")]
    Json {
        context: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("Microsoft sign-in failed: {error}: {description}")]
    OAuth { error: String, description: String },
    #[error("the sign-in code expired before it was used; start again")]
    DeviceCodeExpired,
    #[error("the browser sign-in did not complete in time; start again")]
    BrowserTimeout,
    #[error("the browser sign-in failed: {0}")]
    BrowserLogin(String),
    #[error("sign-in was declined")]
    LoginDeclined,
    #[error("Xbox Live refused the sign-in: {message} (XErr {code})")]
    Xbox { code: u64, message: String },
    #[error(
        "Minecraft services rejected this Azure app ({0}). New app IDs must be approved by \
         Mojang for Minecraft API access; see docs/AZURE.md"
    )]
    AppNotApproved(String),
    #[error("this Microsoft account does not own Minecraft: Java Edition (or has no profile name yet)")]
    NoMinecraftProfile,
    #[error("no Azure client ID configured; set `azure_client_id` in config.toml (see docs/AZURE.md)")]
    NoClientId,
    #[error("no account selected; add one with `natsu account add`")]
    NoAccount,
    #[error("no account matches `{0}`")]
    AccountNotFound(String),
    #[error("the saved sign-in for {username} is no longer valid; sign in again")]
    ReauthRequired { username: String },
    #[error("system keyring: {0}")]
    Keyring(String),
    #[error(transparent)]
    Core(#[from] natsu_core::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Turns a response into an error unless it is a success.
pub(crate) async fn check(context: &'static str, resp: reqwest::Response) -> Result<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    Err(Error::Status {
        context,
        status: status.as_u16(),
        body: truncate(&body, 500),
    })
}

pub(crate) async fn json<T: serde::de::DeserializeOwned>(
    context: &'static str,
    resp: reqwest::Response,
) -> Result<T> {
    let bytes = resp
        .bytes()
        .await
        .map_err(|source| Error::Http { context, source })?;
    serde_json::from_slice(&bytes).map_err(|source| Error::Json { context, source })
}

pub(crate) fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}
