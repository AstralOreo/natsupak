//! Microsoft accounts.

use natsu_auth::{AccountInfo, AccountsFile};
use serde::Serialize;
use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::state::{AppState, CmdResult, err};

#[derive(Serialize)]
pub struct LoginCode {
    user_code: String,
    verification_uri: String,
    message: String,
    expires_in: u64,
}

#[tauri::command]
pub fn list_accounts(state: State<'_, AppState>) -> CmdResult<AccountsFile> {
    Ok(state.auth()?.accounts()?)
}

/// Step 1: get a code for the user to enter at microsoft.com/link.
#[tauri::command]
pub async fn start_login(state: State<'_, AppState>) -> CmdResult<LoginCode> {
    let code = state.auth()?.start_login().await?;
    let out = LoginCode {
        user_code: code.user_code.clone(),
        verification_uri: code.verification_uri.clone(),
        message: code.message.clone(),
        expires_in: code.expires_in,
    };
    *state.pending_login.lock().unwrap() = Some(code);
    Ok(out)
}

/// Step 2: resolves once the user finished signing in, or fails.
#[tauri::command]
pub async fn complete_login(state: State<'_, AppState>) -> CmdResult<AccountInfo> {
    let Some(code) = state.pending_login.lock().unwrap().take() else {
        return err("No sign-in in progress");
    };
    let auth = state.auth()?;
    let task = tokio::spawn(async move { auth.complete_login(&code).await });
    *state.login_task.lock().unwrap() = Some(task.abort_handle());
    let result = task.await;
    state.login_task.lock().unwrap().take();
    match result {
        Ok(r) => Ok(r?),
        Err(e) if e.is_cancelled() => err("Sign-in cancelled"),
        Err(e) => err(e.to_string()),
    }
}

/// Browser sign-in (authorization code + PKCE): opens the system browser and
/// resolves once Microsoft redirects back and the account is stored.
#[tauri::command]
pub async fn login_browser(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<AccountInfo> {
    let auth = state.auth()?;
    let login = auth.begin_browser_login().await?;
    app.opener().open_url(login.url.clone(), None::<&str>).map_err(|e| e.to_string())?;
    let task = tokio::spawn(async move { auth.complete_browser_login(login).await });
    *state.login_task.lock().unwrap() = Some(task.abort_handle());
    let result = task.await;
    state.login_task.lock().unwrap().take();
    match result {
        Ok(r) => Ok(r?),
        Err(e) if e.is_cancelled() => err("Sign-in cancelled"),
        Err(e) => err(e.to_string()),
    }
}

#[tauri::command]
pub fn cancel_login(state: State<'_, AppState>) {
    state.pending_login.lock().unwrap().take();
    if let Some(task) = state.login_task.lock().unwrap().take() {
        task.abort();
    }
}

#[tauri::command]
pub fn set_active_account(state: State<'_, AppState>, uuid: String) -> CmdResult<AccountInfo> {
    Ok(state.auth()?.set_active(&uuid)?)
}

#[tauri::command]
pub async fn remove_account(state: State<'_, AppState>, uuid: String) -> CmdResult<AccountInfo> {
    Ok(state.auth()?.remove(&uuid).await?)
}
