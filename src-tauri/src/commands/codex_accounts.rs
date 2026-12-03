use tauri::{AppHandle, Runtime, State};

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
pub fn refresh_codex_account_quotas<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, CodexAccountsState>,
    account_id: String,
) -> Result<CodexAccount, String> {
    state.refresh_one(&account_id)
}

#[tauri::command]
#[specta::specta]
pub fn refresh_all_codex_account_quotas<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, CodexAccountsState>,
) -> Result<Vec<CodexAccount>, String> {
    state.refresh_all()
}
