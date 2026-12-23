use tauri::{AppHandle, Manager, Runtime, State};

use crate::codex_accounts::{
    CodexAccount, CodexAccountsState, CodexLoginAttempt, CodexLoginCompletion,
};

#[tauri::command]
#[specta::specta]
pub async fn get_codex_accounts<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
) -> Result<Vec<CodexAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let accounts = app.state::<CodexAccountsState>().list()?;
        crate::tray::notify_codex_accounts(&accounts);
        Ok(accounts)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn start_codex_login<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
    reconnect_account_id: Option<String>,
) -> Result<CodexLoginAttempt, String> {
    // Login spawns a process and performs RPCs; keep it off the main thread
    // so the window/tray stay responsive (the frontend polls every second).
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<CodexAccountsState>()
            .start_login(reconnect_account_id)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn complete_codex_login<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
    attempt_id: String,
    confirm_identity: bool,
) -> Result<CodexLoginCompletion, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<CodexAccountsState>();
        let completion = state.complete_login(&attempt_id, confirm_identity)?;
        if let Ok(accounts) = state.list() {
            crate::tray::notify_codex_accounts(&accounts);
        }
        Ok(completion)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_codex_login<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
    attempt_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<CodexAccountsState>().cancel_login(&attempt_id)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_codex_account<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
    account_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<CodexAccountsState>();
        state.remove_account(&account_id)?;
        let accounts = state.list()?;
        crate::tray::notify_codex_accounts(&accounts);
        Ok(())
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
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
            app.clone(),
            state.clone(),
            String::new(),
            None,
        ));
        requires_future(start_codex_login(app.clone(), state.clone(), None));
        requires_future(complete_codex_login(
            app.clone(),
            state.clone(),
            String::new(),
            false,
        ));
        requires_future(cancel_codex_login(app, state, String::new()));
    }
}
