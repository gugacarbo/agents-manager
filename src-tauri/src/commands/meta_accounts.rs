use std::sync::Arc;

use tauri::{AppHandle, Runtime, State};

use crate::meta_accounts::{
    MetaAccount, MetaCredentialInput, MetaLoginAttempt, MetaLoginCompletion,
};

fn publish_meta_tray() {
    if let Ok(accounts) = crate::meta_accounts::list_accounts() {
        crate::tray::notify_meta_accounts(&accounts);
    }
}

#[tauri::command]
#[specta::specta]
pub async fn get_meta_accounts<R: Runtime>(_app: AppHandle<R>) -> Result<Vec<MetaAccount>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let accounts = crate::meta_accounts::list_accounts()?;
        crate::tray::notify_meta_accounts(&accounts);
        Ok(accounts)
    })
    .await
    .map_err(|_| "Meta account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn add_meta_account<R: Runtime>(
    _app: AppHandle<R>,
    name: Option<String>,
    credential: MetaCredentialInput,
) -> Result<MetaAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = crate::meta_accounts::add_account(name, credential)?;
        publish_meta_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "Meta account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_meta_account<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, Arc<crate::meta_accounts::MetaAccountsState>>,
    account_id: String,
    force: Option<bool>,
) -> Result<MetaAccount, String> {
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let account = if force.unwrap_or(false) {
            crate::meta_accounts::refresh_account_forced(&state, &account_id)?
        } else {
            crate::meta_accounts::refresh_account(&state, &account_id)?
        };
        publish_meta_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "Meta account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_meta_account<R: Runtime>(
    _app: AppHandle<R>,
    account_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::meta_accounts::remove_account(&account_id)?;
        publish_meta_tray();
        Ok(())
    })
    .await
    .map_err(|_| "Meta account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn start_meta_login<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, Arc<crate::meta_accounts::MetaAccountsState>>,
) -> Result<MetaLoginAttempt, String> {
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || state.start_login())
        .await
        .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn complete_meta_login<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, Arc<crate::meta_accounts::MetaAccountsState>>,
    attempt_id: String,
) -> Result<MetaLoginCompletion, String> {
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let completion = state.complete_login(&attempt_id)?;
        publish_meta_tray();
        Ok(completion)
    })
    .await
    .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_meta_login<R: Runtime>(
    _app: AppHandle<R>,
    state: State<'_, Arc<crate::meta_accounts::MetaAccountsState>>,
    attempt_id: String,
) -> Result<(), String> {
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || state.cancel_login(&attempt_id))
        .await
        .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?
}
