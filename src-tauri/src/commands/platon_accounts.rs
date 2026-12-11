use tauri::{AppHandle, Runtime};

use crate::platon_accounts::{PlatonAccount, PlatonCredentialInput, PlatonRateLimitSnapshot};

fn publish_platon_tray() {
    if let Ok(accounts) = crate::platon_accounts::list_accounts() {
        crate::tray::notify_platon_accounts(&accounts);
    }
}

#[tauri::command]
#[specta::specta]
pub async fn get_platon_accounts<R: Runtime>(
    _app: AppHandle<R>,
) -> Result<Vec<PlatonAccount>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let accounts = crate::platon_accounts::list_accounts()?;
        crate::tray::notify_platon_accounts(&accounts);
        Ok(accounts)
    })
    .await
    .map_err(|_| "Platon account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn add_platon_account<R: Runtime>(
    _app: AppHandle<R>,
    name: Option<String>,
    credential: PlatonCredentialInput,
) -> Result<PlatonAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = crate::platon_accounts::add_account(name, credential)?;
        publish_platon_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "Platon account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_platon_account<R: Runtime>(
    _app: AppHandle<R>,
    account_id: String,
    force: Option<bool>,
) -> Result<PlatonAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = if force.unwrap_or(false) {
            crate::platon_accounts::refresh_account_forced(&account_id)?
        } else {
            crate::platon_accounts::refresh_account(&account_id)?
        };
        publish_platon_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "Platon account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn test_platon_rate_limits<R: Runtime>(
    _app: AppHandle<R>,
    account_id: String,
) -> Result<PlatonRateLimitSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::platon_accounts::test_account_rate_limits(&account_id)
    })
    .await
    .map_err(|_| "Platon account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_platon_account<R: Runtime>(
    _app: AppHandle<R>,
    account_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::platon_accounts::remove_account(&account_id)?;
        publish_platon_tray();
        Ok(())
    })
    .await
    .map_err(|_| "Platon account service is unavailable.".to_owned())?
}
