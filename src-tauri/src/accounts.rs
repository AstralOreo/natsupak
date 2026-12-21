//! Microsoft accounts.

use natsu_auth::{AccountInfo, AccountsFile};
use serde::Serialize;
use tauri::State;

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
    let mine = start_login_task(&state, &task);
    let result = task.await;
    end_login_task(&state, mine);
    match result {
        Ok(r) => Ok(r?),
        Err(e) if e.is_cancelled() => err("Sign-in cancelled"),
        Err(e) => err(e.to_string()),
    }
}

/// Records a sign-in task, stopping any earlier one (only one sign-in runs).
fn start_login_task<T>(state: &AppState, task: &tokio::task::JoinHandle<T>) -> tokio::task::Id {
    if let Some(old) = state.login_task.lock().unwrap().replace(task.abort_handle()) {
        old.abort();
    }
    task.id()
}

/// Forgets the sign-in task, unless a newer one has replaced it.
fn end_login_task(state: &AppState, id: tokio::task::Id) {
    let mut slot = state.login_task.lock().unwrap();
    if slot.as_ref().is_some_and(|h| h.id() == id) {
        slot.take();
    }
}

/// Browser sign-in (authorization code + PKCE): opens the system browser and
/// resolves once Microsoft redirects back and the account is stored.
#[tauri::command]
pub async fn login_browser(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<AccountInfo> {
    let auth = state.auth()?;
    let login = auth.begin_browser_login().await?;
    crate::desktop::open(&app, &login.url)?;
    let task = tokio::spawn(async move { auth.complete_browser_login(login).await });
    let mine = start_login_task(&state, &task);
    let result = task.await;
    end_login_task(&state, mine);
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
