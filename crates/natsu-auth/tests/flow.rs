//! Full sign-in chain against a mock server.

use base64::Engine;
use natsu_auth::{AccountSecrets, Authenticator, Endpoints, Error, MemoryStore, SecretStore};
use natsu_core::paths::DataDir;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_string_contains, header, method, path},
};

const UUID: &str = "069a79f444e94726a5befca90e38aaf5";

fn mc_jwt() -> String {
    let p = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"xuid":"2535411111111111"}"#);
    format!("eyJhbGciOiJIUzI1NiJ9.{p}.sig")
}

struct Env {
    server: MockServer,
    auth: Authenticator<MemoryStore>,
    _dir: TempDir,
}

struct TempDir(std::path::PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn env(name: &str) -> Env {
    let server = MockServer::start().await;
    let dir = std::env::temp_dir().join(format!("natsu-auth-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let auth = Authenticator::new(reqwest::Client::new(), Some("client-123"), &DataDir::new(&dir), MemoryStore::default())
        .with_endpoints(Endpoints::with_base(&server.uri()));

    // Happy-path defaults (priority 5); tests override with lower numbers.
    Mock::given(method("POST"))
        .and(path("/consumers/oauth2/v2.0/devicecode"))
        .and(body_string_contains("client_id=client-123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user_code": "ABCD-EFGH", "device_code": "dev-1",
            "verification_uri": "https://microsoft.com/link", "expires_in": 60, "interval": 0,
            "message": "Go to https://microsoft.com/link and enter ABCD-EFGH"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/consumers/oauth2/v2.0/token"))
        .and(body_string_contains("device_code=dev-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "ms-access", "refresh_token": "ms-refresh-1", "expires_in": 3600
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/consumers/oauth2/v2.0/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "ms-access-2", "refresh_token": "ms-refresh-2", "expires_in": 3600
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/user/authenticate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "Token": "xbl-token", "DisplayClaims": {"xui": [{"uhs": "userhash"}]}
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/xsts/authorize"))
        .and(body_string_contains("xbl-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "Token": "xsts-token", "DisplayClaims": {"xui": [{"uhs": "userhash"}]}
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/authentication/login_with_xbox"))
        .and(body_string_contains("XBL3.0 x=userhash;xsts-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": mc_jwt(), "expires_in": 86400, "token_type": "Bearer"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/minecraft/profile"))
        .and(header("authorization", format!("Bearer {}", mc_jwt()).as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": UUID, "name": "Steve",
            "skins": [{"url": "http://textures/skin", "state": "ACTIVE"}]
        })))
        .mount(&server)
        .await;

    Env { server, auth, _dir: TempDir(dir) }
}

async fn login(e: &Env) -> natsu_auth::AccountInfo {
    let code = e.auth.start_login().await.unwrap();
    assert_eq!(code.user_code, "ABCD-EFGH");
    e.auth.complete_login(&code).await.unwrap()
}

#[tokio::test]
async fn device_login_waits_for_user_and_stores_account() {
    let e = env("login").await;
    // The user hasn't entered the code for the first two polls.
    Mock::given(method("POST"))
        .and(path("/consumers/oauth2/v2.0/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": "authorization_pending", "error_description": "pending"
        })))
        .up_to_n_times(2)
        .with_priority(1)
        .mount(&e.server)
        .await;

    let info = login(&e).await;
    assert_eq!(info.uuid, UUID);
    assert_eq!(info.username, "Steve");
    assert_eq!(info.skin_url.as_deref(), Some("http://textures/skin"));

    let file = e.auth.accounts().unwrap();
    assert_eq!(file.active.as_deref(), Some(UUID));
    assert_eq!(file.accounts.len(), 1);
    let raw = std::fs::read_to_string(e._dir.0.join("accounts.json")).unwrap();
    assert!(!raw.contains("ms-refresh") && !raw.contains("eyJ"), "tokens leaked into accounts.json");
}

#[tokio::test]
async fn launch_reuses_fresh_token_without_network() {
    let e = env("fresh").await;
    login(&e).await;
    Mock::given(path("/consumers/oauth2/v2.0/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .expect(0)
        .mount(&e.server)
        .await;

    let acc = e.auth.launch_account(None).await.unwrap();
    assert_eq!(acc.username, "Steve");
    assert_eq!(acc.uuid, UUID);
    assert_eq!(acc.user_type, "msa");
    assert_eq!(acc.xuid, "2535411111111111");
    assert_eq!(acc.access_token, mc_jwt());
    assert!(e.auth.accounts().unwrap().accounts[0].last_used.is_some());
}

#[tokio::test]
async fn launch_refreshes_expired_token_and_rotates_refresh_token() {
    let e = env("refresh").await;
    let info = login(&e).await;
    let store_secrets = AccountSecrets {
        ms_refresh_token: "ms-refresh-1".into(),
        mc_access_token: "stale".into(),
        mc_expires_at: 0,
    };
    // Simulate a day passing: the stored Minecraft token has expired.
    let auth_store = store_of(&e.auth);
    auth_store.save(&info.uuid, &info.username, &store_secrets).await.unwrap();

    let acc = e.auth.launch_account(Some("steve")).await.unwrap();
    assert_eq!(acc.access_token, mc_jwt());
    let saved = auth_store.load(UUID).await.unwrap().unwrap();
    assert_eq!(saved.ms_refresh_token, "ms-refresh-2");
    assert!(saved.mc_expires_at > 0);
}

#[tokio::test]
async fn revoked_refresh_token_asks_for_reauth() {
    let e = env("revoked").await;
    let info = login(&e).await;
    store_of(&e.auth)
        .save(&info.uuid, &info.username, &AccountSecrets {
            ms_refresh_token: "ms-refresh-1".into(),
            mc_access_token: "stale".into(),
            mc_expires_at: 0,
        })
        .await
        .unwrap();
    Mock::given(path("/consumers/oauth2/v2.0/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": "invalid_grant", "error_description": "AADSTS70000: revoked"
        })))
        .with_priority(1)
        .mount(&e.server)
        .await;

    let err = e.auth.launch_account(None).await.unwrap_err();
    assert!(matches!(err, Error::ReauthRequired { ref username } if username == "Steve"), "{err}");
}

#[tokio::test]
async fn xsts_errors_are_explained() {
    let e = env("xerr").await;
    Mock::given(path("/xsts/authorize"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "Identity": "0", "XErr": 2148916233u64, "Message": "", "Redirect": "https://start.ui.xboxlive.com/CreateAccount"
        })))
        .with_priority(1)
        .mount(&e.server)
        .await;
    let code = e.auth.start_login().await.unwrap();
    let err = e.auth.complete_login(&code).await.unwrap_err();
    assert!(matches!(err, Error::Xbox { code: 2148916233, ref message } if message.contains("no Xbox profile")), "{err}");
}

#[tokio::test]
async fn unapproved_app_is_reported() {
    let e = env("approval").await;
    Mock::given(path("/authentication/login_with_xbox"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "path": "/authentication/login_with_xbox",
            "errorMessage": "Invalid app registration, see https://aka.ms/AppRegInfo for more information"
        })))
        .with_priority(1)
        .mount(&e.server)
        .await;
    let code = e.auth.start_login().await.unwrap();
    let err = e.auth.complete_login(&code).await.unwrap_err();
    assert!(matches!(err, Error::AppNotApproved(ref m) if m.contains("Invalid app registration")), "{err}");
    assert!(e.auth.accounts().unwrap().accounts.is_empty());
}

#[tokio::test]
async fn account_without_game_is_rejected() {
    let e = env("noprofile").await;
    Mock::given(path("/minecraft/profile"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({"error": "NOT_FOUND"})))
        .with_priority(1)
        .mount(&e.server)
        .await;
    let code = e.auth.start_login().await.unwrap();
    assert!(matches!(e.auth.complete_login(&code).await, Err(Error::NoMinecraftProfile)));
}

#[tokio::test]
async fn remove_deletes_tokens_and_metadata() {
    let e = env("remove").await;
    login(&e).await;
    let removed = e.auth.remove("Steve").await.unwrap();
    assert_eq!(removed.uuid, UUID);
    assert!(store_of(&e.auth).load(UUID).await.unwrap().is_none());
    let file = e.auth.accounts().unwrap();
    assert!(file.accounts.is_empty() && file.active.is_none());
    assert!(matches!(e.auth.launch_account(None).await, Err(Error::NoAccount)));
}

#[tokio::test]
async fn blank_client_id_falls_back_to_the_built_in_app() {
    let e = env("blank").await;
    let auth = Authenticator::new(reqwest::Client::new(), Some("  "), &DataDir::new("/nonexistent"), MemoryStore::default())
        .with_endpoints(Endpoints::with_base(&e.server.uri()));
    let login = auth.begin_browser_login().await.unwrap();
    assert!(login.url.contains(&format!("client_id={}", natsu_auth::DEFAULT_CLIENT_ID)));
    assert!(login.url.contains("code_challenge_method=S256"));
    assert!(login.url.contains("scope=XboxLive.signin%20offline_access"));
}

fn query(url: &str, key: &str) -> String {
    let q = url.split_once('?').unwrap().1;
    let v = q.split('&').find_map(|kv| kv.strip_prefix(&format!("{key}="))).unwrap();
    v.replace("%3A", ":").replace("%2F", "/")
}

async fn hit(redirect: &str, q: &str) {
    let port = redirect.rsplit(':').next().unwrap();
    let _ = reqwest::get(format!("http://127.0.0.1:{port}/?{q}")).await;
}

#[tokio::test]
async fn browser_login_validates_state_and_uses_pkce() {
    let e = env("browser").await;
    Mock::given(method("POST"))
        .and(path("/consumers/oauth2/v2.0/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(body_string_contains("code=the-code"))
        .and(body_string_contains("code_verifier="))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "ms-access", "refresh_token": "ms-refresh-1", "expires_in": 3600
        })))
        .with_priority(1)
        .mount(&e.server)
        .await;

    let login = e.auth.begin_browser_login().await.unwrap();
    let redirect = query(&login.url, "redirect_uri");
    let state = query(&login.url, "state");
    assert!(redirect.starts_with("http://localhost:"));
    let task = tokio::spawn({
        let redirect = redirect.clone();
        async move {
            // A forged callback with the wrong state is ignored...
            hit(&redirect, "code=evil&state=wrong").await;
            // ...and the real one completes the sign-in.
            hit(&redirect, &format!("code=the-code&state={state}")).await;
        }
    });
    let info = e.auth.complete_browser_login(login).await.unwrap();
    task.await.unwrap();
    assert_eq!(info.username, "Steve");
    assert_eq!(e.auth.accounts().unwrap().active.as_deref(), Some(UUID));
}

#[tokio::test]
async fn browser_login_reports_denial() {
    let e = env("denied").await;
    let login = e.auth.begin_browser_login().await.unwrap();
    let redirect = query(&login.url, "redirect_uri");
    let state = query(&login.url, "state");
    tokio::spawn(async move { hit(&redirect, &format!("error=access_denied&state={state}")).await });
    assert!(matches!(e.auth.complete_browser_login(login).await, Err(Error::LoginDeclined)));
}

fn store_of(auth: &Authenticator<MemoryStore>) -> &MemoryStore {
    auth.store()
}
