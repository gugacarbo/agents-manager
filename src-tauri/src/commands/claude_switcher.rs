use agents_manager_claude_accounts::STORE_NAME;
use agents_manager_claude_accounts::switcher::{
    ClaudeDesktopSwitcher, SwitcherError, SwitcherStateView,
};
use agents_manager_core::error::CoreError;
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use tauri::{AppHandle, Emitter, Manager, Runtime};

#[derive(Default)]
pub(crate) struct PublishedSwitcherState(Mutex<Option<SwitcherStateView>>);

pub(crate) fn publish_switcher_state<R: Runtime>(app: &AppHandle<R>, state: &SwitcherStateView) {
    let published = app.state::<PublishedSwitcherState>();
    if let Ok(mut previous) = published.0.lock() {
        if previous.as_ref() == Some(state) {
            return;
        }
        *previous = Some(state.clone());
    }
    crate::tray::notify_switcher_state(state);
    let _ = app.emit("claude-switcher-state-changed", state);
}

pub(super) fn private_store() -> Result<PathBuf, CoreError> {
    Ok(super::data_dir()?.join(STORE_NAME))
}

fn service() -> Result<&'static ClaudeDesktopSwitcher, SwitcherError> {
    static SWITCHER: OnceLock<ClaudeDesktopSwitcher> = OnceLock::new();
    if let Some(switcher) = SWITCHER.get() {
        apply_weekly_bottleneck_preference(switcher);
        return Ok(switcher);
    }
    let store = private_store().map_err(|_| SwitcherError::StorageUnavailable)?;
    let switcher = ClaudeDesktopSwitcher::system(store)?;
    let switcher = SWITCHER.get_or_init(|| switcher);
    apply_weekly_bottleneck_preference(switcher);
    Ok(switcher)
}

/// Applies the persisted Claude weekly-bottleneck preference before building views.
fn apply_weekly_bottleneck_preference(switcher: &ClaudeDesktopSwitcher) {
    let config = crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path));
    switcher.set_weekly_bottleneck_enabled(crate::tray_accounts::weekly_bottleneck_enabled(
        config.as_ref(),
        "claude",
    ));
    switcher.set_gauge_thresholds(crate::tray_accounts::gauge_thresholds_for(
        config.as_ref(),
        "claude",
    ));
}

pub(crate) fn read_current_state() -> Result<SwitcherStateView, SwitcherError> {
    service()?.get_state()
}

/// Refreshes every saved Claude account (automatic freshness window applied).
pub(crate) fn refresh_all_accounts_quota() -> Result<SwitcherStateView, SwitcherError> {
    service()?.refresh_quotas_automatic(None)
}

async fn run_switcher<R, F>(app: AppHandle<R>, op: F) -> Result<SwitcherStateView, SwitcherError>
where
    R: Runtime,
    F: FnOnce(&ClaudeDesktopSwitcher) -> Result<SwitcherStateView, SwitcherError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let switcher = service()?;
        let result = op(switcher);
        match &result {
            Ok(state) => publish_switcher_state(&app, state),
            // A failed refresh can still save usage or a problem for an account.
            Err(_) => {
                if let Ok(state) = switcher.get_state() {
                    publish_switcher_state(&app, &state);
                }
            }
        }
        result
    })
    .await
    .map_err(|_| SwitcherError::StorageUnavailable)?
}

/// Returns the current Claude Desktop switcher state and active account.
#[tauri::command]
#[specta::specta]
pub async fn get_claude_switcher_state<R: Runtime>(
    app: AppHandle<R>,
) -> Result<SwitcherStateView, SwitcherError> {
    run_switcher(app, ClaudeDesktopSwitcher::get_state).await
}

/// Saves the signed-in Claude Desktop profile, clears active sign-in, and relaunches Desktop.
#[tauri::command]
#[specta::specta]
pub async fn add_claude_desktop_account<R: Runtime>(
    app: AppHandle<R>,
) -> Result<SwitcherStateView, SwitcherError> {
    let _loading = crate::tray::begin_loading();
    run_switcher(app, ClaudeDesktopSwitcher::add_account).await
}

/// Switches Claude Desktop to the saved account identified by `account_id`.
#[tauri::command]
#[specta::specta]
pub async fn switch_claude_desktop_account<R: Runtime>(
    app: AppHandle<R>,
    account_id: String,
) -> Result<SwitcherStateView, SwitcherError> {
    let _switching = crate::tray::begin_account_switch();
    run_switcher(app, move |switcher| switcher.switch_account(&account_id)).await
}

/// Refreshes usage quotas for `account_id`, or all saved accounts when `None`.
#[tauri::command]
#[specta::specta]
pub async fn refresh_claude_desktop_quotas<R: Runtime>(
    app: AppHandle<R>,
    account_id: Option<String>,
    force: Option<bool>,
) -> Result<SwitcherStateView, SwitcherError> {
    let _loading = crate::tray::begin_loading();
    run_switcher(app, move |switcher| {
        if force.unwrap_or(false) {
            switcher.refresh_quotas(account_id.as_deref())
        } else {
            switcher.refresh_quotas_automatic(account_id.as_deref())
        }
    })
    .await
}

/// Syncs local sessions, spaces, and optional SSH chats into the active account.
#[tauri::command]
#[specta::specta]
pub async fn import_claude_desktop_chats<R: Runtime>(
    app: AppHandle<R>,
) -> Result<SwitcherStateView, SwitcherError> {
    run_switcher(app, ClaudeDesktopSwitcher::import_chats).await
}

/// Enables or disables automatic SSH chat discovery during switches and imports.
#[tauri::command]
#[specta::specta]
pub async fn set_claude_ssh_import<R: Runtime>(
    app: AppHandle<R>,
    enabled: bool,
) -> Result<SwitcherStateView, SwitcherError> {
    run_switcher(app, move |switcher| switcher.set_ssh_import(enabled)).await
}

/// Removes a saved non-active Claude Desktop account snapshot and state entry.
#[tauri::command]
#[specta::specta]
pub async fn remove_claude_desktop_account<R: Runtime>(
    app: AppHandle<R>,
    account_id: String,
) -> Result<SwitcherStateView, SwitcherError> {
    run_switcher(app, move |switcher| switcher.remove_account(&account_id)).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use agents_manager_claude_accounts::switcher::{AccountUsage, SwitcherAccount};
    use std::path::Path;
    use tauri::ipc::{InvokeError, InvokeResponse, InvokeResponseBody};

    #[test]
    fn switcher_publication_notifies_windows_only_when_the_state_changes() {
        use tauri::Listener;

        let app = tauri::test::mock_app();
        app.manage(PublishedSwitcherState::default());
        let (events, received) = std::sync::mpsc::channel();
        app.listen("claude-switcher-state-changed", move |event| {
            events.send(event.payload().to_string()).unwrap();
        });
        let mut state = SwitcherStateView {
            accounts: vec![],
            active_account_id: None,
            ssh_import: false,
            last_switch_at: None,
            desktop_running: false,
            persist_failed: false,
            relaunch_failed: false,
            sync_issues: vec![],
        };

        publish_switcher_state(app.handle(), &state);
        publish_switcher_state(app.handle(), &state);
        state.ssh_import = true;
        publish_switcher_state(app.handle(), &state);

        let payloads: Vec<SwitcherStateView> = received
            .try_iter()
            .map(|payload| serde_json::from_str(&payload).unwrap())
            .collect();
        assert_eq!(payloads.len(), 2);
        assert!(!payloads[0].ssh_import);
        assert!(payloads[1].ssh_import);
    }

    #[test]
    fn private_store_uses_switcher_store_name() {
        let store = private_store().unwrap();
        assert_eq!(store.file_name().and_then(|n| n.to_str()), Some(STORE_NAME));
        assert_eq!(
            store,
            super::super::data_dir()
                .unwrap()
                .join("claude-desktop-switcher")
        );
    }

    #[test]
    fn account_private_path_blocks_current_and_legacy_stores() {
        let data = super::super::data_dir().unwrap();
        let current = private_store().unwrap().join("state.json");
        let legacy_accounts = data.join("claude-accounts/profiles.json");
        let legacy_quotas = data.join("claude-desktop-quotas/profiles/default/config.json");
        let public = data.join("library/shared-rule.md");

        assert!(super::super::account_private_path(&current).unwrap());
        assert!(super::super::account_private_path(&legacy_accounts).unwrap());
        assert!(super::super::account_private_path(&legacy_quotas).unwrap());
        assert!(!super::super::account_private_path(&public).unwrap());
    }

    #[test]
    fn switcher_state_and_error_serialize_with_camel_case_wire_keys() {
        let view = SwitcherStateView {
            accounts: vec![SwitcherAccount {
                uuid: "acct-1".into(),
                org_uuid: "org-1".into(),
                display_name: "Personal".into(),
                email: "user@example.com".into(),
                plan: "pro".into(),
                active: true,
                usage: Some(AccountUsage {
                    session: Some(42.5),
                    session_reset: Some("2026-12-01T18:00:00Z".into()),
                    weekly: Some(15.0),
                    weekly_reset: Some("2026-12-07T00:00:00Z".into()),
                    checked_at: "2026-12-01T13:00:00Z".into(),
                }),
                problem: None,
                quota_icon: agents_manager_claude_accounts::quota_icon::QuotaIconPlan::offline(),
            }],
            active_account_id: Some("acct-1".into()),
            ssh_import: true,
            last_switch_at: Some("2026-12-01T12:00:00Z".into()),
            desktop_running: false,
            persist_failed: false,
            relaunch_failed: false,
            sync_issues: vec![],
        };

        let ok_response = InvokeResponse::from(Ok::<_, SwitcherError>(view));
        let InvokeResponse::Ok(InvokeResponseBody::Json(json)) = ok_response else {
            panic!("expected Ok JSON InvokeResponse");
        };
        let parsed = tauri::utils::config::parse::parse_json_value(&json, Path::new("state.json"))
            .expect("valid JSON");
        assert_eq!(parsed["activeAccountId"], "acct-1");
        assert_eq!(parsed["sshImport"], true);
        assert_eq!(parsed["desktopRunning"], false);
        assert_eq!(parsed["accounts"][0]["displayName"], "Personal");
        assert_eq!(parsed["accounts"][0]["orgUuid"], "org-1");
        assert_eq!(parsed["accounts"][0]["usage"]["session"], 42.5);

        let err_response = InvokeResponse::from(Err::<SwitcherStateView, _>(
            SwitcherError::CannotRemoveActiveAccount,
        ));
        let InvokeResponse::Err(InvokeError(err_val)) = err_response else {
            panic!("expected Err InvokeResponse");
        };
        assert_eq!(err_val, "cannotRemoveActiveAccount");
    }
}
