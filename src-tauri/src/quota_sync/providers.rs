//! Background quota refresh of the non-Claude providers, announced to every window.

use std::sync::Arc;

use tauri::{Emitter, Manager};

use crate::tray::{
    notify_codex_accounts, notify_meta_accounts, notify_openrouter_accounts, notify_platon_accounts,
};

const ACCOUNTS_CHANGED_EVENT: &str = "provider-accounts-changed";

#[derive(Clone, serde::Serialize)]
struct ProviderAccountsChanged {
    provider: &'static str,
}

fn publish<R: tauri::Runtime>(app: &tauri::AppHandle<R>, provider: &'static str) {
    let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ProviderAccountsChanged { provider });
}

pub(super) fn refresh_all_non_claude_accounts<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // Every saved account, not only the tray-visible ones: the automatic
    // freshness window in each provider coalesces with the window queries,
    // so a tick right after a manual/query refresh reuses cached snapshots.
    if let Some(state) = app.try_state::<crate::codex_accounts::CodexAccountsState>()
        && let Ok(accounts) = state.refresh_all()
    {
        notify_codex_accounts(&accounts);
        publish(app, "codex");
    }
    if let Ok(current) = crate::platon_accounts::list_accounts() {
        for account in &current {
            let _ = crate::platon_accounts::refresh_account(&account.id);
        }
        if let Ok(accounts) = crate::platon_accounts::list_accounts() {
            notify_platon_accounts(&accounts);
            publish(app, "platon");
        }
    }
    if let Some(state) = app.try_state::<Arc<crate::meta_accounts::MetaAccountsState>>()
        && let Ok(current) = crate::meta_accounts::list_accounts()
    {
        for account in &current {
            let _ = crate::meta_accounts::refresh_account(&state, &account.id);
        }
        if let Ok(accounts) = crate::meta_accounts::list_accounts() {
            notify_meta_accounts(&accounts);
            publish(app, "meta");
        }
    }
    if let Ok(current) = crate::openrouter_accounts::list_accounts() {
        for account in &current {
            let _ = crate::openrouter_accounts::refresh_account(&account.id);
        }
        if let Ok(accounts) = crate::openrouter_accounts::list_accounts() {
            notify_openrouter_accounts(&accounts);
            publish(app, "openrouter");
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use tauri::Listener;

    #[test]
    fn publishes_the_provider_name_to_every_window() {
        let app = tauri::test::mock_app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.listen_any(super::ACCOUNTS_CHANGED_EVENT, move |event| {
            let _ = tx.send(event.payload().to_owned());
        });
        super::publish(app.handle(), "meta");
        let payload = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(payload, r#"{"provider":"meta"}"#);
    }
}
