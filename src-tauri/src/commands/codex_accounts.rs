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
    state.list()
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
    state.complete_login(&attempt_id, confirm_identity)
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
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<CodexAccountsState>().refresh_one(&account_id)
    })
    .await
    .map_err(|_| "Codex account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_all_codex_account_quotas<R: Runtime>(
    app: AppHandle<R>,
    _state: State<'_, CodexAccountsState>,
) -> Result<Vec<CodexAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<CodexAccountsState>().refresh_all())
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
        requires_future(refresh_all_codex_account_quotas(app.clone(), state.clone()));
        requires_future(refresh_codex_account_quotas(app, state, String::new()));
    }
}
