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
#[path = "snapshot_tests.rs"]
mod snapshot_tests;
