#[cfg(all(test, debug_assertions, target_os = "linux"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::*;
    #[test]
    fn dev_desktop_entry_writes_icon_and_desktop_file() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("agents-manager");
        write_dev_desktop_entry_in(temp.path(), &exe).unwrap();

        let icon = temp
            .path()
            .join("icons/hicolor/512x512/apps/agents-manager.png");
        let desktop = temp
            .path()
            .join("applications/dev.agentsmanager.app.dev.desktop");

        assert_eq!(std::fs::read(&icon).unwrap(), APP_ICON_PNG);
        let content = std::fs::read_to_string(&desktop).unwrap();
        assert!(content.contains("Name=Agents Manager (Dev)\n"));
        assert!(content.contains("NoDisplay=true\n"));
        assert!(content.contains("Icon=agents-manager"));
        assert!(content.contains("StartupWMClass=agents-manager"));
        assert!(content.contains(&format!("Exec=env GDK_BACKEND=x11 {}", exe.display())));
    }

    #[test]
    fn dev_desktop_entry_removes_previous_debug_entry_but_keeps_installed_one() {
        let temp = tempfile::tempdir().unwrap();
        let apps = temp.path().join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        let legacy = apps.join("dev.agentsmanager.app.desktop");

        std::fs::write(
            &legacy,
            "Exec=/home/u/agents-manager/target/release/agents-manager\n",
        )
        .unwrap();
        remove_previous_dev_desktop_entry(&apps);
        assert!(legacy.exists());

        std::fs::write(
            &legacy,
            "Exec=env GDK_BACKEND=x11 /home/u/agents-manager/target/debug/agents-manager\n",
        )
        .unwrap();
        remove_previous_dev_desktop_entry(&apps);
        assert!(!legacy.exists());
    }
}

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used)]
mod legacy_cleanup_tests {
    use super::super::*;

    #[test]
    fn removes_only_leaked_login_entries() {
        let temp = tempfile::tempdir().unwrap();
        let leaked = temp
            .path()
            .join("agents-manager-claude-login-iDowLz.desktop");
        let kept = temp.path().join("dev.agentsmanager.app.desktop");
        std::fs::write(&leaked, "").unwrap();
        std::fs::write(&kept, "").unwrap();

        remove_legacy_login_entries_in(temp.path());

        assert!(!leaked.exists());
        assert!(kept.exists());
    }

    #[test]
    fn strips_login_handlers_from_mimeapps() {
        let temp = tempfile::tempdir().unwrap();
        let mimeapps = temp.path().join("mimeapps.list");
        std::fs::write(
            &mimeapps,
            "[Default Applications]\nx-scheme-handler/http=google-chrome.desktop\nx-scheme-handler/claude=agents-manager-claude-login-iDowLz.desktop\n\n[Added Associations]\nx-scheme-handler/claude=agents-manager-claude-login-nkW1Fm.desktop;com.anthropic.Claude.desktop;\n",
        )
        .unwrap();

        strip_legacy_login_associations(&mimeapps).unwrap();

        assert_eq!(
            std::fs::read_to_string(&mimeapps).unwrap(),
            "[Default Applications]\nx-scheme-handler/http=google-chrome.desktop\n\n[Added Associations]\nx-scheme-handler/claude=com.anthropic.Claude.desktop;\n",
        );
    }

    #[test]
    fn leaves_mimeapps_untouched_without_login_handlers() {
        let temp = tempfile::tempdir().unwrap();
        let mimeapps = temp.path().join("mimeapps.list");
        let original =
            "[Default Applications]\nx-scheme-handler/claude=com.anthropic.Claude.desktop";
        std::fs::write(&mimeapps, original).unwrap();

        strip_legacy_login_associations(&mimeapps).unwrap();

        assert_eq!(std::fs::read_to_string(&mimeapps).unwrap(), original);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod positioning_tests {
    use super::super::*;

    #[test]
    fn clamp_popover_position_keeps_pinned_popover_inside_work_area() {
        // Pinned near the right/bottom edges (e.g. after a resolution change).
        assert_eq!(
            clamp_popover_position((1900, 1000), (0, 32), (1920, 1048), (320, 400)),
            (
                1920 - 320 - SCREEN_EDGE_MARGIN,
                32 + 1048 - 400 - SCREEN_EDGE_MARGIN
            )
        );
        // Inside positions are unchanged.
        assert_eq!(
            clamp_popover_position((500, 100), (0, 32), (1920, 1048), (320, 400)),
            (500, 100)
        );
    }

    #[test]
    fn compute_popover_position_anchors_near_click_and_clamps_to_monitor() {
        // Click near top-right bar clamps right edge inside work area margin and places top at y + gap.
        let pos = compute_popover_position(Some((1880, 32)), (0, 32), (1920, 1048), (320, 400));
        assert_eq!(
            pos,
            (1920 - 320 - SCREEN_EDGE_MARGIN, 32 + POPOVER_ANCHOR_GAP)
        );

        // Click near center of top bar centers popover horizontally around click_x and opens below panel y.
        let centered =
            compute_popover_position(Some((1000, 32)), (0, 32), (1920, 1048), (320, 400));
        assert_eq!(centered, (1000 - 160, 32 + POPOVER_ANCHOR_GAP));

        // Click near left edge of work area (with left dock inset) clamps to work_x + SCREEN_EDGE_MARGIN.
        let left_clamped =
            compute_popover_position(Some((90, 32)), (70, 32), (1850, 1048), (320, 400));
        assert_eq!(
            left_clamped,
            (70 + SCREEN_EDGE_MARGIN, 32 + POPOVER_ANCHOR_GAP)
        );

        // Click near bottom edge clamps y so popover fits inside work area.
        let bottom_clamped =
            compute_popover_position(Some((1000, 1060)), (0, 32), (1920, 1048), (320, 400));
        assert_eq!(
            bottom_clamped,
            (1000 - 160, 32 + 1048 - 400 - SCREEN_EDGE_MARGIN)
        );

        // (0, 0) or None falls back to top-right anchor.
        let fallback_zero =
            compute_popover_position(Some((0, 0)), (100, 50), (1920, 1080), (320, 400));
        assert_eq!(
            fallback_zero,
            (100 + 1920 - 320 - SCREEN_EDGE_MARGIN, 50 + TOP_BAR_MARGIN)
        );
        let fallback_none = compute_popover_position(None, (0, 0), (1920, 1080), (320, 400));
        assert_eq!(
            fallback_none,
            (1920 - 320 - SCREEN_EDGE_MARGIN, TOP_BAR_MARGIN)
        );
    }

    #[test]
    fn sni_click_is_scaled_to_physical_before_monitor_lookup() {
        // Mixed scaling under XWayland native scaling: laptop eDP (1536 logical wide)
        // at the left, external HDMI (1920 logical wide, primary) at the right.
        // XWayland exposes both at 2x physical pixels.
        let monitors = [(0, 0, 3072, 1728), (3072, 0, 3840, 2160)];
        // GNOME Shell reports a click on the HDMI top bar in logical coordinates.
        let logical_click = (2400, 16);

        // Without scaling the click would be wrongly matched to the laptop.
        assert_eq!(rect_index_containing(logical_click, &monitors), Some(0));

        let physical = sni_point_to_physical(logical_click, 2.0);
        assert_eq!(physical, (4800, 32));
        assert_eq!(rect_index_containing(physical, &monitors), Some(1));

        let pos = compute_popover_position(Some(physical), (3072, 0), (3840, 2160), (720, 800));
        assert_eq!(pos, (4800 - 360, 32 + POPOVER_ANCHOR_GAP));
    }

    #[test]
    fn sni_point_to_physical_ignores_invalid_scale() {
        assert_eq!(sni_point_to_physical((100, 20), 1.0), (100, 20));
        assert_eq!(sni_point_to_physical((100, 20), 1.25), (125, 25));
        assert_eq!(sni_point_to_physical((100, 20), 0.0), (100, 20));
        assert_eq!(sni_point_to_physical((100, 20), f64::NAN), (100, 20));
    }

    #[test]
    fn sni_logical_to_physical_uses_containing_monitors_scale_and_origin() {
        // Mixed DPI: left monitor 2x at physical origin 0, right monitor 1x
        // whose physical origin follows the left monitor's physical width.
        // Logical rects: (0,0,1920,1080) and (3840,0,1920,1080).
        let monitors = [(0, 0, 3840, 2160, 2.0), (3840, 0, 1920, 1080, 1.0)];
        // On the 2x monitor: offset (100, 20) logical -> (200, 40) physical.
        assert_eq!(
            sni_logical_to_physical((100, 20), &monitors),
            Some((200, 40))
        );
        // On the 1x monitor: physical origin (3840, 0) + offset (160, 16).
        assert_eq!(
            sni_logical_to_physical((4000, 16), &monitors),
            Some((4000, 16))
        );
        // Outside every monitor: caller falls back to the window scale.
        assert_eq!(sni_logical_to_physical((2000, 20), &monitors), None);
        assert_eq!(sni_logical_to_physical((100, 20), &[]), None);
    }

    #[test]
    fn rect_index_containing_rejects_points_outside_every_monitor() {
        let monitors = [(0, 0, 1920, 1080)];
        assert_eq!(rect_index_containing((1919, 1079), &monitors), Some(0));
        assert_eq!(rect_index_containing((1920, 10), &monitors), None);
        assert_eq!(rect_index_containing((-1, 10), &monitors), None);
    }

    #[test]
    fn tray_position_round_trips_to_disk() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("nested/tray-position.json");

        assert_eq!(load_tray_pos_from(&path), None);

        save_tray_pos_to(&path, (1420, 38)).unwrap();
        assert_eq!(load_tray_pos_from(&path), Some((1420, 38)));

        save_tray_pos_to(&path, (980, 44)).unwrap();
        assert_eq!(load_tray_pos_from(&path), Some((980, 44)));

        std::fs::write(&path, "not-valid-json").unwrap();
        assert_eq!(load_tray_pos_from(&path), None);
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod snapshot_tests {
    use super::super::*;
    use crate::tray_accounts::MultiProviderTrayStore;
    use agents_manager_claude_accounts::switcher::{AccountUsage, SwitcherAccount};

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

        let offline_state = make_state(vec![], None);
        controller.sync_state(offline_state);

        let updates = sink.updates.lock().unwrap();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        assert_eq!(updates[0].1, "Agents Manager — Work (5h: 43% · 7d: 15%)");
        assert_eq!(updates[1].0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        assert_ne!(updates[0].0, updates[1].0);
        assert_eq!(updates[1].1, "Agents Manager");
    }
}
