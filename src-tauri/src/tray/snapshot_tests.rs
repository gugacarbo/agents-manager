use super::super::*;
use crate::tray_accounts::MultiProviderTrayStore;
use agents_manager_claude_accounts::switcher::SwitcherStateView;
use agents_manager_claude_accounts::switcher::{AccountUsage, SwitcherAccount};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn store_for(state: &SwitcherStateView) -> MultiProviderTrayStore {
    MultiProviderTrayStore {
        claude: Some(state.clone()),
        ..Default::default()
    }
}

fn snapshot_from_switcher_state(state: &SwitcherStateView) -> TrayUsageSnapshot {
    store_for(state)
        .resolve_primary(None, None)
        .map_or(TrayUsageSnapshot::Offline, |entry| entry.snapshot)
}

#[cfg(target_os = "linux")]
fn build_extra_account_icons(
    state: &SwitcherStateView,
) -> Vec<(String, String, TrayUsageSnapshot, String)> {
    let store = store_for(state);
    let (active, _) = store.all_entries(None);
    store
        .resolve_extras(active.as_deref(), &[], None)
        .into_iter()
        .map(|entry| {
            let uuid = entry.key.strip_prefix("claude:").unwrap_or(&entry.key);
            (uuid.to_owned(), entry.label, entry.snapshot, entry.tooltip)
        })
        .collect()
}

fn make_account(
    uuid: &str,
    display_name: &str,
    email: &str,
    active: bool,
    usage: Option<AccountUsage>,
) -> SwitcherAccount {
    SwitcherAccount {
        uuid: uuid.to_owned(),
        org_uuid: "org-1".to_owned(),
        display_name: display_name.to_owned(),
        email: email.to_owned(),
        plan: "pro".to_owned(),
        active,
        usage,
        problem: None,
        quota_icon: agents_manager_claude_accounts::quota_icon::QuotaIconPlan::offline(),
    }
}

fn make_usage(session: Option<f64>, weekly: Option<f64>) -> AccountUsage {
    AccountUsage {
        session,
        session_reset: None,
        weekly,
        weekly_reset: None,
        checked_at: "2026-12-01T13:00:00Z".to_owned(),
    }
}

fn make_state(
    accounts: Vec<SwitcherAccount>,
    active_account_id: Option<&str>,
) -> SwitcherStateView {
    SwitcherStateView {
        accounts,
        active_account_id: active_account_id.map(str::to_owned),
        ssh_import: false,
        last_switch_at: None,
        desktop_running: false,
        persist_failed: false,
        relaunch_failed: false,
        sync_issues: vec![],
    }
}

#[test]
fn active_account_with_usage_returns_active_snapshot() {
    let state = make_state(
        vec![make_account(
            "acct-1",
            "  Work  ",
            "work@example.com",
            true,
            Some(make_usage(Some(42.5), Some(15.0))),
        )],
        Some("acct-1"),
    );

    assert_eq!(
        snapshot_from_switcher_state(&state),
        TrayUsageSnapshot::claude("Work", Some(42.5), Some(15.0))
    );
}

#[test]
fn active_account_without_usage_or_windows_returns_offline() {
    let no_usage = make_state(
        vec![make_account(
            "acct-1",
            "Work",
            "work@example.com",
            true,
            None,
        )],
        Some("acct-1"),
    );
    assert_eq!(
        snapshot_from_switcher_state(&no_usage),
        TrayUsageSnapshot::Offline
    );

    let empty_windows = make_state(
        vec![make_account(
            "acct-1",
            "Work",
            "work@example.com",
            true,
            Some(make_usage(None, None)),
        )],
        Some("acct-1"),
    );
    assert_eq!(
        snapshot_from_switcher_state(&empty_windows),
        TrayUsageSnapshot::Offline
    );
}

#[test]
fn no_active_account_returns_offline() {
    let state = make_state(
        vec![make_account(
            "acct-1",
            "Work",
            "work@example.com",
            false,
            Some(make_usage(Some(25.0), Some(10.0))),
        )],
        None,
    );
    assert_eq!(
        snapshot_from_switcher_state(&state),
        TrayUsageSnapshot::Offline
    );
}

#[test]
fn label_falls_back_from_display_name_to_email_then_uuid() {
    let email_fallback = make_state(
        vec![make_account(
            "acct-1",
            "   ",
            "  user@example.com ",
            true,
            Some(make_usage(Some(10.0), None)),
        )],
        Some("acct-1"),
    );
    assert_eq!(
        snapshot_from_switcher_state(&email_fallback),
        TrayUsageSnapshot::claude("user@example.com", Some(10.0), None)
    );

    let uuid_fallback = make_state(
        vec![make_account(
            "acct-1",
            "",
            "   ",
            true,
            Some(make_usage(None, Some(30.0))),
        )],
        Some("acct-1"),
    );
    assert_eq!(
        snapshot_from_switcher_state(&uuid_fallback),
        TrayUsageSnapshot::claude("acct-1", None, Some(30.0))
    );
}

#[test]
fn falls_back_to_active_account_id_when_active_flag_is_false() {
    let state = make_state(
        vec![
            make_account(
                "acct-1",
                "First",
                "first@example.com",
                false,
                Some(make_usage(Some(5.0), Some(10.0))),
            ),
            make_account(
                "acct-2",
                "Second",
                "second@example.com",
                false,
                Some(make_usage(Some(60.0), Some(20.0))),
            ),
        ],
        Some("acct-2"),
    );

    assert_eq!(
        snapshot_from_switcher_state(&state),
        TrayUsageSnapshot::claude("Second", Some(60.0), Some(20.0))
    );
}

#[test]
fn double_click_toggles_extra_accounts_instead_of_open_close() {
    let base = Instant::now();
    let mut last_click = None;

    assert_eq!(
        decide_tray_click_action(base, false, false, &mut last_click),
        TrayClickAction::OpenMenu
    );
    assert_eq!(
        decide_tray_click_action(
            base + Duration::from_millis(180),
            true,
            false,
            &mut last_click
        ),
        TrayClickAction::ToggleExtraAccounts
    );
    assert!(last_click.is_none());

    // Single click >= DOUBLE_CLICK_WINDOW closes an open menu cleanly.
    assert_eq!(
        decide_tray_click_action(
            base + Duration::from_millis(700),
            false,
            false,
            &mut last_click
        ),
        TrayClickAction::OpenMenu
    );
    assert_eq!(
        decide_tray_click_action(
            base + Duration::from_millis(1_300),
            true,
            false,
            &mut last_click
        ),
        TrayClickAction::CloseMenu
    );
}

#[cfg(target_os = "linux")]
#[test]
fn build_extra_account_icons_excludes_active_and_disambiguates_duplicate_names() {
    let state = make_state(
        vec![
            make_account(
                "acct-1",
                "Gustavo",
                "guga_carbo@hotmail.com",
                true,
                Some(make_usage(Some(83.0), Some(51.0))),
            ),
            make_account(
                "acct-2",
                "Gustavo",
                "guga.legnaghi@gmail.com",
                false,
                Some(make_usage(Some(59.0), Some(48.0))),
            ),
            make_account("acct-3", "Work", "work@example.com", false, None),
        ],
        Some("acct-1"),
    );

    let extras = build_extra_account_icons(&state);
    assert_eq!(extras.len(), 2);
    assert_eq!(extras[0].0, "acct-2");
    assert_eq!(extras[0].1, "Gustavo (guga.legnaghi@gmail.com)");
    assert_eq!(
        extras[0].3,
        "Agents Manager — Gustavo (guga.legnaghi@gmail.com) (5h: 59% · 7d: 48%)"
    );

    assert_eq!(extras[1].0, "acct-3");
    assert_eq!(extras[1].1, "Work");
    assert_eq!(extras[1].2, TrayUsageSnapshot::Offline);
    assert_eq!(extras[1].3, "Agents Manager — Work");
}

#[test]
fn loading_animation_is_only_active_without_prior_usage_data() {
    assert_eq!(resolve_anim_kind(0, 0, false), None);
    assert_eq!(resolve_anim_kind(0, 0, true), None);
    assert_eq!(resolve_anim_kind(0, 1, false), Some(TrayAnimKind::Loading));
    assert_eq!(resolve_anim_kind(0, 1, true), None);
    assert_eq!(resolve_anim_kind(1, 0, true), Some(TrayAnimKind::Switching));
    assert_eq!(resolve_anim_kind(1, 1, true), Some(TrayAnimKind::Switching));
    assert_eq!(
        resolve_anim_kind(1, 1, false),
        Some(TrayAnimKind::Switching)
    );
}

#[test]
fn tray_usage_snapshot_reports_whether_usage_data_exists() {
    assert!(!TrayUsageSnapshot::Offline.has_usage_data());
    assert!(!TrayUsageSnapshot::claude("Work", None, None).has_usage_data());
    assert!(TrayUsageSnapshot::claude("Work", Some(12.0), None).has_usage_data());
    assert!(TrayUsageSnapshot::claude("Work", None, Some(44.0)).has_usage_data());
    assert!(TrayUsageSnapshot::claude("Work", Some(12.0), Some(44.0)).has_usage_data());
}

#[test]
fn begin_loading_skips_animation_when_primary_usage_data_exists() {
    let prev = HAS_PRIMARY_USAGE_DATA.swap(true, Ordering::SeqCst);
    let guard = begin_loading();
    assert_eq!(guard.kind, None);
    assert_eq!(LOADING_COUNT.load(Ordering::SeqCst), 0);
    drop(guard);

    HAS_PRIMARY_USAGE_DATA.store(false, Ordering::SeqCst);
    let guard = begin_loading();
    assert_eq!(guard.kind, Some(TrayAnimKind::Loading));
    assert_eq!(LOADING_COUNT.load(Ordering::SeqCst), 1);
    drop(guard);
    assert_eq!(LOADING_COUNT.load(Ordering::SeqCst), 0);

    HAS_PRIMARY_USAGE_DATA.store(prev, Ordering::SeqCst);
}

#[cfg(not(target_os = "linux"))]
#[test]
fn native_tray_controller_renders_rgba_icon_and_tooltip_on_state_sync() {
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeSink {
        updates: Mutex<Vec<(Vec<u8>, String)>>,
    }

    impl NativeTraySink for FakeSink {
        fn update_rgba(&self, rgba: Vec<u8>, tooltip: &str) {
            self.updates
                .lock()
                .unwrap()
                .push((rgba, tooltip.to_owned()));
        }

        fn set_tooltip(&self, _tooltip: &str) {}

        fn is_closed(&self) -> bool {
            false
        }
    }

    let sink = Arc::new(FakeSink::default());
    let mut controller = TrayController::new(PrimaryTrayTarget(
        Arc::clone(&sink) as Arc<dyn NativeTraySink>
    ));

    let active_state = make_state(
        vec![make_account(
            "acct-1",
            "Work",
            "work@example.com",
            true,
            Some(make_usage(Some(42.5), Some(15.0))),
        )],
        Some("acct-1"),
    );
    controller.sync_state(active_state);
    controller.redraw();

    let offline_state = make_state(vec![], None);
    controller.sync_state(offline_state);
    controller.redraw();

    let updates = sink.updates.lock().unwrap();
    assert_eq!(updates.len(), 2);
    assert_eq!(updates[0].0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    assert_eq!(updates[0].1, "Agents Manager — Work (5h: 43% · 7d: 15%)");
    assert_eq!(updates[1].0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    assert_ne!(updates[0].0, updates[1].0);
    assert_eq!(updates[1].1, "Agents Manager");
}
