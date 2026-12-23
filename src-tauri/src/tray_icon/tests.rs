#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

fn pixel_at(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * ICON_SIZE + x) * 4) as usize;
    [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
}

fn assert_rgb_near(actual: [u8; 4], expected: (u8, u8, u8), tolerance: i16) {
    assert_eq!(actual[3], 255, "expected opaque pixel, got {actual:?}");
    assert!(
        (i16::from(actual[0]) - i16::from(expected.0)).abs() <= tolerance,
        "red mismatch: actual={}, expected={}",
        actual[0],
        expected.0
    );
    assert!(
        (i16::from(actual[1]) - i16::from(expected.1)).abs() <= tolerance,
        "green mismatch: actual={}, expected={}",
        actual[1],
        expected.1
    );
    assert!(
        (i16::from(actual[2]) - i16::from(expected.2)).abs() <= tolerance,
        "blue mismatch: actual={}, expected={}",
        actual[2],
        expected.2
    );
}

#[test]
fn render_returns_exact_rgba_byte_length() {
    let active = TrayUsageSnapshot::claude("Work", Some(42.0), Some(15.0));
    let offline = TrayUsageSnapshot::Offline;

    let expected_len = (ICON_SIZE * ICON_SIZE * 4) as usize;
    assert_eq!(render_tray_icon(&active).len(), expected_len);
    assert_eq!(render_tray_icon(&offline).len(), expected_len);
    assert_eq!(render_tray_icon_rgba(&active, false).len(), expected_len);
    assert_eq!(render_tray_icon_rgba(&active, true).len(), expected_len);

    let set = render_tray_icon_set(&active, false);
    assert_eq!(set.len(), TRAY_ICON_SIZES.len());
    for ((size, rgba), &expected_size) in set.iter().zip(TRAY_ICON_SIZES.iter()) {
        assert_eq!(*size, expected_size);
        assert_eq!(rgba.len(), (expected_size * expected_size * 4) as usize);
    }
}

#[test]
fn zero_to_two_percent_rule_produces_identical_buffers() {
    let make = |p5: f64, p7: f64| TrayUsageSnapshot::claude("Personal", Some(p5), Some(p7));

    let base = render_tray_icon(&make(0.0, 0.0));
    assert_eq!(render_tray_icon(&make(1.0, 0.0)), base);
    assert_eq!(render_tray_icon(&make(2.0, 2.0)), base);
    assert_eq!(render_tray_icon(&make(0.0, 1.5)), base);
}

#[test]
fn progress_above_two_percent_differs_from_zero() {
    let zero = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(0.0), Some(0.0)));
    let fifty = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(50.0), Some(50.0)));

    assert_ne!(zero, fifty);
}

#[test]
fn inner_fill_respects_level_and_gap() {
    let half = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(10.0), Some(50.0)));
    assert_rgb_near(pixel_at(&half, 32, 46), COLOR_GOLD, 2);
    let top_half = pixel_at(&half, 32, 22);
    assert_eq!(
        (top_half[0], top_half[1], top_half[2]),
        COLOR_WHITE,
        "expected track color in unfilled top half, got {top_half:?}"
    );
    assert!(top_half[3] > 0 && top_half[3] < 100);
    // Clean transparent gap between outer ring and inner fill.
    assert_eq!(pixel_at(&half, 32, 12), [0, 0, 0, 0]);

    let full = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(80.0), Some(90.0)));
    assert_rgb_near(pixel_at(&full, 32, 40), COLOR_RED, 2);
}

#[test]
fn inner_fill_color_tracks_seven_day_thresholds() {
    let make =
        |p7: f64| render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(80.0), Some(p7)));

    let gold_img = make(40.0);
    let orange_img = make(80.0);
    let red_img = make(90.0);

    assert_rgb_near(pixel_at(&gold_img, 32, 46), COLOR_GOLD, 2);
    assert_rgb_near(pixel_at(&orange_img, 32, 46), COLOR_ORANGE, 2);
    assert_rgb_near(pixel_at(&red_img, 32, 46), COLOR_RED, 2);
}

#[test]
fn outer_and_inner_rings_have_independent_colors() {
    let img = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(95.0), Some(40.0)));
    assert_rgb_near(pixel_at(&img, 32, 4), COLOR_RED, 2);
    assert_rgb_near(pixel_at(&img, 32, 46), COLOR_GOLD, 2);

    let green_outer =
        render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(40.0), Some(80.0)));
    assert_rgb_near(pixel_at(&green_outer, 32, 4), COLOR_GREEN, 2);
    assert_rgb_near(pixel_at(&green_outer, 32, 46), COLOR_ORANGE, 2);
}

#[test]
fn outer_ring_grows_until_threshold_then_drains() {
    let make =
        |p5: f64| render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(p5), Some(10.0)));
    // Left-middle of the ring (~83% along the clockwise path).
    let probe = |img: &[u8]| pixel_at(img, 4, 32);

    assert_rgb_near(probe(&make(74.0)), COLOR_GREEN, 2);
    assert_rgb_near(probe(&make(75.0)), COLOR_RED, 2);
    // At 90% only 40% of the ring remains, so the left side shows the translucent red track.
    let drained = probe(&make(90.0));
    assert!(
        drained[3] < 255,
        "expected translucent track at 90%, got {drained:?}"
    );
    assert_ne!(make(90.0), make(95.0));
    assert_ne!(make(95.0), make(99.0));
}

#[test]
fn inner_fill_grows_until_threshold_then_drains() {
    let make =
        |p7: f64| render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(98.0), Some(p7)));
    // 90% used -> full red hexagon (100% remaining of the final 10% window).
    let at_90 = make(90.0);
    assert_rgb_near(pixel_at(&at_90, 32, 22), COLOR_RED, 2);
    assert_rgb_near(pixel_at(&at_90, 32, 42), COLOR_RED, 2);

    // 95% used -> half drained: lower half is opaque red, upper half is translucent red track.
    let at_95 = make(95.0);
    assert_rgb_near(pixel_at(&at_95, 32, 42), COLOR_RED, 2);
    let top_95 = pixel_at(&at_95, 32, 22);
    assert!(
        top_95[3] > 0 && top_95[3] < 120,
        "expected translucent drain track in upper half, got {top_95:?}"
    );

    // 99% used -> nearly drained to translucent red track.
    let at_99 = make(99.0);
    assert!(pixel_at(&at_99, 32, 42)[3] < 120);
    assert_ne!(make(95.0), make(98.0));
}

#[test]
fn weekly_bottleneck_mode_shows_exclamation_and_drains_red_ring() {
    let snap = |p5: f64, p7: f64| TrayUsageSnapshot::claude("Claude", Some(p5), Some(p7));
    assert!(!resolve_weekly_bottleneck(&snap(0.0, 85.0), false));
    assert!(resolve_weekly_bottleneck(&snap(0.0, 95.0), false));
    assert!(resolve_weekly_bottleneck(&snap(0.0, 100.0), false));
    // When 5h runs out first (rem5=20 <= rem7*5=25), normal mode stays active.
    assert!(!resolve_weekly_bottleneck(&snap(80.0, 95.0), false));

    // Non-bottleneck providers (e.g. independent Platon pools) never enter weekly bottleneck mode.
    let independent = TrayUsageSnapshot::provider(
        "Platon",
        "gustavo-atplus",
        "Auto 7d",
        Some(12.6),
        Some("Named 7d".to_owned()),
        Some(95.0),
        false,
    );
    assert!(!resolve_weekly_bottleneck(&independent, false));

    // Hysteresis: once active at 5h=59/7d=92 (rem5=41 > 40), a 5h bump to 62%
    // (rem5=38) stays active instead of flickering out.
    assert!(resolve_weekly_bottleneck(&snap(59.0, 92.0), false));
    assert!(resolve_weekly_bottleneck(&snap(62.0, 92.0), true));
    // Exits once 5h is clearly tighter by more than the 10% exit margin (rem5=29 < 40-10).
    assert!(!resolve_weekly_bottleneck(&snap(71.0, 92.0), true));
    // Also exits immediately if the weekly window resets (rem7 >= 15%).
    assert!(!resolve_weekly_bottleneck(&snap(0.0, 85.0), true));

    let img_86 = render_tray_icon(&snap(0.0, 86.0));
    // At 86% (14% remaining of 15%), ring is ~93% full so left-middle (~83%) is bright red.
    assert_rgb_near(pixel_at(&img_86, 4, 32), COLOR_RED, 2);

    let img_95 = render_tray_icon(&snap(0.0, 95.0));
    // White exclamation bar (y=42% -> px 27) and dot (y=67% -> px 43).
    assert_rgb_near(pixel_at(&img_95, 32, 27), COLOR_WHITE, 2);
    assert_rgb_near(pixel_at(&img_95, 32, 43), COLOR_WHITE, 2);
    // Outer ring at 12 o'clock is bright red (~33% remaining), left-middle is red track.
    assert_rgb_near(pixel_at(&img_95, 32, 4), COLOR_RED, 2);
    assert!(pixel_at(&img_95, 4, 32)[3] < 255);

    let img_100 = render_tray_icon(&snap(0.0, 100.0));
    // At 100% weekly, outer ring is fully drained to translucent red track.
    assert!(pixel_at(&img_100, 32, 4)[3] < 255);
}

#[test]
fn outer_ring_touches_but_never_clips_canvas_edges() {
    let img = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(74.0), Some(10.0)));
    let last = ICON_SIZE - 1;
    for x in 0..ICON_SIZE {
        assert!(pixel_at(&img, x, 0)[3] < 128, "top row clipped at x={x}");
        assert!(
            pixel_at(&img, x, last)[3] < 128,
            "bottom row clipped at x={x}"
        );
    }
    assert!(
        (0..ICON_SIZE).any(|x| pixel_at(&img, x, 1)[3] > 128),
        "ring should reach the top"
    );
}

#[test]
fn switching_animation_frames_rotate_dual_opposite_arcs() {
    let f0 = render_switching_frame(0);
    let f3 = render_switching_frame(3);
    let f6 = render_switching_frame(6);
    assert_eq!(f0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    assert_ne!(f0, f3);
    assert_ne!(f0, f6);

    // At frame 0, 12 o'clock is green and 6 o'clock is gold.
    assert_rgb_near(pixel_at(&f0, 32, 4), COLOR_GREEN, 2);
    assert_rgb_near(pixel_at(&f0, 32, 59), COLOR_GOLD, 2);

    // Half a turn later (frame 6), the colors swap positions.
    assert_rgb_near(pixel_at(&f6, 32, 4), COLOR_GOLD, 2);
    assert_rgb_near(pixel_at(&f6, 32, 59), COLOR_GREEN, 2);

    let set = render_switching_frame_set(0);
    assert_eq!(set.len(), TRAY_ICON_SIZES.len());
}

#[test]
fn loading_spinner_frames_rotate_single_gold_arc() {
    let f0 = render_loading_frame(0);
    let f6 = render_loading_frame(6);
    assert_eq!(f0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    assert_ne!(f0, f6);

    // At frame 0, 12 o'clock is gold and 6 o'clock is translucent track.
    assert_rgb_near(pixel_at(&f0, 32, 4), COLOR_GOLD, 2);
    assert!(pixel_at(&f0, 32, 59)[3] < 255);

    // Half a turn later (frame 6), 6 o'clock is gold and 12 o'clock is track.
    assert!(pixel_at(&f6, 32, 4)[3] < 255);
    assert_rgb_near(pixel_at(&f6, 32, 59), COLOR_GOLD, 2);

    let set = render_loading_frame_set(0);
    assert_eq!(set.len(), TRAY_ICON_SIZES.len());
}

#[test]
fn offline_state_differs_from_active_state() {
    let offline = render_tray_icon(&TrayUsageSnapshot::Offline);
    let active = render_tray_icon(&TrayUsageSnapshot::claude("Claude", Some(0.0), Some(0.0)));

    assert_ne!(offline, active);
}

#[test]
fn format_tray_tooltip_covers_all_variants() {
    assert_eq!(
        format_tray_tooltip(&TrayUsageSnapshot::Offline),
        "Agents Manager"
    );

    assert_eq!(
        format_tray_tooltip(&TrayUsageSnapshot::claude("Work", Some(42.6), Some(18.2))),
        "Agents Manager — Work (5h: 43% · 7d: 18%)"
    );

    assert_eq!(
        format_tray_tooltip(&TrayUsageSnapshot::claude("Personal", None, Some(f64::NAN),)),
        "Agents Manager — Personal (5h: -- · 7d: --)"
    );

    assert_eq!(
        format_tray_tooltip(&TrayUsageSnapshot::claude("   ", Some(120.0), Some(-5.0))),
        "Agents Manager — Claude (5h: 100% · 7d: 0%)"
    );

    assert_eq!(
        format_tray_tooltip(&TrayUsageSnapshot::provider(
            "Platon",
            "gustavo-atplus",
            "Auto 7d",
            Some(12.6),
            Some("Named 7d".to_owned()),
            Some(16.0),
            false,
        )),
        "Agents Manager — Platon · gustavo-atplus (Auto 7d: 13% · Named 7d: 16%)"
    );

    assert_eq!(
        format_tray_tooltip(&TrayUsageSnapshot::provider(
            "OpenRouter",
            "Work key",
            "Limit",
            Some(64.2),
            None,
            None,
            false,
        )),
        "Agents Manager — OpenRouter · Work key (Limit: 64%)"
    );
}
