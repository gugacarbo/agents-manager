use tauri::{AppHandle, Runtime};

use crate::openrouter_accounts::OpenRouterAccount;

#[tauri::command]
#[specta::specta]
pub async fn get_openrouter_accounts<R: Runtime>(
    _app: AppHandle<R>,
) -> Result<Vec<OpenRouterAccount>, String> {
    tauri::async_runtime::spawn_blocking(crate::openrouter_accounts::list_accounts)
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
        crate::openrouter_accounts::add_account(name, &key)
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
    tauri::async_runtime::spawn_blocking(move || crate::openrouter_accounts::connect_account(name))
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
) -> Result<OpenRouterAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::openrouter_accounts::refresh_account(&account_id)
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
        crate::openrouter_accounts::remove_account(&account_id)
    })
    .await
    .map_err(|_| "OpenRouter account service is unavailable.".to_owned())?
}
