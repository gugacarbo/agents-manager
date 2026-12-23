//! Background refresh of the quota of every saved account.

use std::time::Instant;

use tauri::Manager;

mod providers;
mod schedule;

use crate::tray::{
    begin_loading, notify_codex_accounts, notify_meta_accounts, notify_openrouter_accounts,
    notify_platon_accounts,
};
use providers::refresh_all_non_claude_accounts;

fn load_cached_provider_accounts<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(codex_state) = app.try_state::<crate::codex_accounts::CodexAccountsState>()
        && let Ok(accounts) = codex_state.list()
    {
        notify_codex_accounts(&accounts);
    }
    if let Ok(accounts) = crate::platon_accounts::list_accounts() {
        notify_platon_accounts(&accounts);
    }
    if let Ok(accounts) = crate::meta_accounts::list_accounts() {
        notify_meta_accounts(&accounts);
    }
    if let Ok(accounts) = crate::openrouter_accounts::list_accounts() {
        notify_openrouter_accounts(&accounts);
    }
}

pub(crate) fn spawn<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    is_closed: impl Fn() -> bool + Send + 'static,
) {
    use crate::commands::claude_switcher::{
        publish_switcher_state, read_current_state, refresh_all_accounts_quota,
    };
    let _ = std::thread::Builder::new()
        .name("tray-usage-sync".to_owned())
        .spawn(move || {
            {
                let _startup_loading = begin_loading();
                load_cached_provider_accounts(&app);
                if let Ok(state) = read_current_state() {
                    publish_switcher_state(&app, &state);
                }
            }

            // One sync tick; returns the configured interval, or None when disabled.
            fn tick<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<u32> {
                let mins = schedule::configured_interval_mins(app)?;
                let _refresh_loading = begin_loading();
                if let Ok(state) = refresh_all_accounts_quota().or_else(|_| read_current_state()) {
                    publish_switcher_state(app, &state);
                }
                refresh_all_non_claude_accounts(app);
                Some(mins)
            }
            loop {
                if is_closed() {
                    break;
                }
                let mins = tick(&app);
                let started = Instant::now();
                let secs = mins.map_or(60, |m| u64::from(m) * 60);
                schedule::sleep_until_next_tick(
                    started,
                    secs,
                    mins,
                    || schedule::configured_interval_mins(&app),
                    &is_closed,
                );
            }
        });
}
