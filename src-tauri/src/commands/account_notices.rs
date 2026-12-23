use std::path::PathBuf;

use tauri::{AppHandle, Manager, Runtime};

use crate::account_store::notices::{self, AccountProvider, AccountRegistryNotice};

const UNAVAILABLE: &str = "Account notices are unavailable.";

fn store_dirs() -> Vec<(AccountProvider, Result<PathBuf, String>)> {
    vec![
        (AccountProvider::Codex, crate::codex_accounts::store_root()),
        (
            AccountProvider::Platon,
            crate::platon_accounts::private_store(),
        ),
        (AccountProvider::Meta, crate::meta_accounts::private_store()),
        (
            AccountProvider::OpenRouter,
            crate::openrouter_accounts::private_store(),
        ),
    ]
}

/// Damaged account registries that were set aside and not yet dismissed.
#[tauri::command]
#[specta::specta]
pub async fn get_account_registry_notices<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Vec<AccountRegistryNotice>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Reading is what sets a damaged file aside, so read first; a registry
        // that cannot be read at all is reported by its own account list.
        let _ = app
            .state::<crate::codex_accounts::CodexAccountsState>()
            .list();
        let _ = crate::platon_accounts::list_accounts();
        let _ = crate::meta_accounts::list_accounts();
        let _ = crate::openrouter_accounts::list_accounts();
        Ok(store_dirs()
            .into_iter()
            .filter_map(|(provider, dir)| Some((provider, dir.ok()?)))
            .flat_map(|(provider, dir)| notices::pending(provider, &dir))
            .collect())
    })
    .await
    .map_err(|_| UNAVAILABLE.to_owned())?
}

#[tauri::command]
#[specta::specta]
pub async fn dismiss_account_registry_notice<R: Runtime>(
    _app: AppHandle<R>,
    provider: AccountProvider,
    file_name: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, dir) = store_dirs()
            .into_iter()
            .find(|(candidate, _)| *candidate == provider)
            .ok_or_else(|| UNAVAILABLE.to_owned())?;
        notices::dismiss(&dir?, &file_name)
    })
    .await
    .map_err(|_| UNAVAILABLE.to_owned())?
}
