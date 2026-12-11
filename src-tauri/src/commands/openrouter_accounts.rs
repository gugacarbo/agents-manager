use tauri::{AppHandle, Runtime};

use crate::openrouter_accounts::OpenRouterAccount;

fn publish_openrouter_tray() {
    if let Ok(accounts) = crate::openrouter_accounts::list_accounts() {
        crate::tray::notify_openrouter_accounts(&accounts);
    }
}

#[tauri::command]
#[specta::specta]
pub async fn get_openrouter_accounts<R: Runtime>(
    _app: AppHandle<R>,
) -> Result<Vec<OpenRouterAccount>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let accounts = crate::openrouter_accounts::list_accounts()?;
        crate::tray::notify_openrouter_accounts(&accounts);
        Ok(accounts)
    })
    .await
    .map_err(|_| "OpenRouter account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn add_openrouter_account<R: Runtime>(
    _app: AppHandle<R>,
    name: Option<String>,
    key: String,
) -> Result<OpenRouterAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = crate::openrouter_accounts::add_account(name, &key)?;
        publish_openrouter_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "OpenRouter account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn connect_openrouter_account<R: Runtime>(
    _app: AppHandle<R>,
    name: Option<String>,
) -> Result<OpenRouterAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = crate::openrouter_accounts::connect_account(name)?;
        publish_openrouter_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "OpenRouter sign-in service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_openrouter_connection<R: Runtime>(_app: AppHandle<R>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(crate::openrouter_accounts::cancel_connection)
        .await
        .map_err(|_| "OpenRouter sign-in service is unavailable.".to_owned())
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_openrouter_account<R: Runtime>(
    _app: AppHandle<R>,
    account_id: String,
    force: Option<bool>,
) -> Result<OpenRouterAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = if force.unwrap_or(false) {
            crate::openrouter_accounts::refresh_account_forced(&account_id)?
        } else {
            crate::openrouter_accounts::refresh_account(&account_id)?
        };
        publish_openrouter_tray();
        Ok(account)
    })
    .await
    .map_err(|_| "OpenRouter account service is unavailable.".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_openrouter_account<R: Runtime>(
    _app: AppHandle<R>,
    account_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::openrouter_accounts::remove_account(&account_id)?;
        publish_openrouter_tray();
        Ok(())
    })
    .await
    .map_err(|_| "OpenRouter account service is unavailable.".to_owned())?
}
