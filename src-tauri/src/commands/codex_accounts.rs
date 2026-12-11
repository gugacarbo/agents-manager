use tauri::{AppHandle, Manager, Runtime, State};

use crate::codex_accounts::{
    CodexAccount, CodexAccountsState, CodexLoginAttempt, CodexLoginCompletion,
};

#[tauri::command]
#[specta::specta]
pub fn get_codex_accounts<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, CodexAccountsState>,
) -> Result<Vec<CodexAccount>, String> {
    let accounts = state.list()?;
    crate::tray::notify_codex_accounts(&accounts);
    Ok(accounts)
}

#[tauri::command]
#[specta::specta]
pub fn start_codex_login<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, CodexAccountsState>,
    reconnect_account_id: Option<String>,
) -> Result<CodexLoginAttempt, String> {
    state.start_login(reconnect_account_id)
}

#[tauri::command]
#[specta::specta]
pub fn complete_codex_login<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, CodexAccountsState>,
    attempt_id: String,
    confirm_identity: bool,
) -> Result<CodexLoginCompletion, String> {
    let completion = state.complete_login(&attempt_id, confirm_identity)?;
    if let Ok(accounts) = state.list() {
        crate::tray::notify_codex_accounts(&accounts);
    }
    Ok(completion)
}

#[tauri::command]
#[specta::specta]
pub fn cancel_codex_login<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, CodexAccountsState>,
    attempt_id: String,
) -> Result<(), String> {
    state.cancel_login(&attempt_id)
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_codex_account_quotas<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
    account_id: String,
    force: Option<bool>,
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<CodexAccountsState>();
        let account = if force.unwrap_or(false) {
            state.refresh_one_forced(&account_id)?
        } else {
            state.refresh_one(&account_id)?
        };
        if let Ok(accounts) = state.list() {
            crate::tray::notify_codex_accounts(&accounts);
        }
        Ok(account)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_all_codex_account_quotas<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
    force: Option<bool>,
) -> Result<Vec<CodexAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let accounts = if force.unwrap_or(false) {
            app.state::<CodexAccountsState>().refresh_all_forced()?
        } else {
            app.state::<CodexAccountsState>().refresh_all()?
        };
        crate::tray::notify_codex_accounts(&accounts);
        Ok(accounts)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use tauri::test::MockRuntime;

    // Type-check the IPC handlers: blocking operations must return a future to Tauri.
    #[allow(dead_code)]
    fn quota_refresh_handlers_are_async(
        app: AppHandle<MockRuntime>,
        state: State<'_, CodexAccountsState>,
    ) {
        fn requires_future(_: impl Future) {}
        requires_future(refresh_all_codex_account_quotas(
            app.clone(),
            state.clone(),
            None,
        ));
        requires_future(refresh_codex_account_quotas(
            app,
            state,
            String::new(),
            None,
        ));
    }
}
