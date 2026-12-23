//! Renders the quota gauges shown as tray icons.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::tray_accounts::ProviderGaugePalette;

use agents_manager_claude_accounts::quota_icon::{
    QuotaIconPlan, QuotaThresholds, QuotaTone, QuotaTrackTone,
};

mod geometry;
mod plan;
mod snapshot;

use geometry::*;
use plan::*;
pub use snapshot::{TrayUsageSnapshot, format_tray_tooltip, resolve_weekly_bottleneck};

/// Width and height of the default rendered RGBA tray icon in pixels.
#[cfg(any(test, not(target_os = "linux")))]
pub const ICON_SIZE: u32 = 64;

/// Native pixel sizes rendered for multi-resolution `StatusNotifierItem` `IconPixmap`.
#[cfg(any(test, target_os = "linux"))]
pub const TRAY_ICON_SIZES: &[u32] = &[22, 32, 64, 128];

/// Number of frames in one full rotation of the tray animations.
pub const SWITCH_ANIMATION_FRAMES: usize = 12;

/// Tray tooltip shown while switching Claude accounts.
pub const SWITCHING_TOOLTIP: &str = "Agents Manager — Switching account…";

/// Tray tooltip shown while loading the app or refreshing account data.
pub const LOADING_TOOLTIP: &str = "Agents Manager — Loading…";

const LOGICAL_SIZE: f64 = 100.0;

const CENTER: f64 = 50.0;

const SUPERSAMPLE: usize = 4;

const FEATHER: f64 = 0.35;

const BEZIER_STEPS: usize = 8;

const OUTER_CORNER_INSET: f64 = 10.0;

const OUTER_STROKE_WIDTH: f64 = 16.0;

/// Safety margin (logical units) kept between the stroke's outer edge and the canvas edge.
const OUTER_EDGE_MARGIN: f64 = 0.6;

/// Largest radius whose rounded top/bottom corners still fit inside the canvas.
/// The quadratic corner apex sits `inset / 4` inside the sharp vertex.
const OUTER_RADIUS: f64 =
    CENTER - OUTER_STROKE_WIDTH * 0.5 - FEATHER - OUTER_EDGE_MARGIN + OUTER_CORNER_INSET * 0.25;

const INNER_FILL_RADIUS: f64 = 28.5;

const INNER_FILL_CORNER_ROUND: f64 = 4.2;

const OFFLINE_DASH_LEN: f64 = 10.0;

const OFFLINE_GAP_LEN: f64 = 8.0;

const OUTER_DRAIN_TRACK_ALPHA: f64 = 0.32;

const INNER_DRAIN_TRACK_ALPHA: f64 = 0.25;

const WEEKLY_BOTTLENECK_TRACK_ALPHA: f64 = 0.30;

const WEEKLY_BOTTLENECK_INNER_ALPHA: f64 = 0.36;

const EXCLAMATION_BAR_TOP: f64 = 33.0;

const EXCLAMATION_BAR_BOTTOM: f64 = 52.5;

const EXCLAMATION_BAR_HALF_WIDTH: f64 = 4.5;

const EXCLAMATION_DOT_Y: f64 = 65.5;

const EXCLAMATION_DOT_RADIUS: f64 = 4.6;

const COLOR_GOLD: (u8, u8, u8) = (234, 193, 123); // #EAC17B
const COLOR_GREEN: (u8, u8, u8) = (172, 218, 181); // #ACDAB5
const COLOR_ORANGE: (u8, u8, u8) = (249, 115, 22); // #F97316
const COLOR_RED: (u8, u8, u8) = (239, 68, 68); // #EF4444
const COLOR_WHITE: (u8, u8, u8) = (255, 255, 255);

const ACTIVE_TRACK_ALPHA: f64 = 0.22;

const OFFLINE_INNER_TRACK_ALPHA: f64 = 0.18;

const OFFLINE_ACCENT_ALPHA: f64 = 0.42;

const SWITCH_ARC_PCT: f64 = 24.0;

const SWITCH_TRACK_ALPHA: f64 = 0.18;

const SWITCH_INNER_ALPHA: f64 = 0.16;

const LOADING_ARC_PCT: f64 = 30.0;

const LOADING_TRACK_ALPHA: f64 = 0.20;

/// Renders the default `64x64` RGBA8 system tray icon for the given usage snapshot.
#[cfg(test)]
pub fn render_tray_icon(snapshot: &TrayUsageSnapshot) -> Vec<u8> {
    let bottleneck = resolve_weekly_bottleneck(snapshot, false);
    render_tray_icon_rgba(snapshot, bottleneck)
}

/// Renders the `64x64` RGBA8 system tray icon for the given usage snapshot and bottleneck state.
#[cfg(any(test, not(target_os = "linux")))]
pub fn render_tray_icon_rgba(snapshot: &TrayUsageSnapshot, weekly_bottleneck: bool) -> Vec<u8> {
    render_tray_icon_rgba_with_palette(
        snapshot,
        weekly_bottleneck,
        None,
        QuotaThresholds::default(),
    )
}

/// Renders the `64x64` RGBA8 tray icon with an optional custom provider palette.
/// `None` keeps the legacy green/gold rendering (frontend shows theme tokens then).
#[cfg(any(test, not(target_os = "linux")))]
pub fn render_tray_icon_rgba_with_palette(
    snapshot: &TrayUsageSnapshot,
    weekly_bottleneck: bool,
    palette: Option<&ProviderGaugePalette>,
    thresholds: QuotaThresholds,
) -> Vec<u8> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);
    let plan = RenderPlan::from_snapshot_with_palette(
        snapshot,
        &outer_ring,
        weekly_bottleneck,
        palette,
        thresholds,
    );
    rasterize_plan(&plan, &outer_ring, ICON_SIZE)
}

/// Renders the multi-resolution icon set (`TRAY_ICON_SIZES`) sharing one geometry/plan pass.
#[cfg(any(test, target_os = "linux"))]
pub fn render_tray_icon_set(
    snapshot: &TrayUsageSnapshot,
    weekly_bottleneck: bool,
) -> Vec<(u32, Vec<u8>)> {
    render_tray_icon_set_with_palette(
        snapshot,
        weekly_bottleneck,
        None,
        QuotaThresholds::default(),
    )
}

/// Renders the multi-resolution icon set with an optional custom provider palette.
#[cfg(any(test, target_os = "linux"))]
pub fn render_tray_icon_set_with_palette(
    snapshot: &TrayUsageSnapshot,
    weekly_bottleneck: bool,
    palette: Option<&ProviderGaugePalette>,
    thresholds: QuotaThresholds,
) -> Vec<(u32, Vec<u8>)> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);
    let plan = RenderPlan::from_snapshot_with_palette(
        snapshot,
        &outer_ring,
        weekly_bottleneck,
        palette,
        thresholds,
    );
    TRAY_ICON_SIZES
        .iter()
        .map(|&size| (size, rasterize_plan(&plan, &outer_ring, size)))
        .collect()
}

/// Renders one frame (`0..SWITCH_ANIMATION_FRAMES`) of the opposite dual-arc swap animation
/// across all `TRAY_ICON_SIZES`.
#[cfg(any(test, target_os = "linux"))]
pub fn render_switching_frame_set(frame_index: usize) -> Vec<(u32, Vec<u8>)> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);
    let plan = RenderPlan::switching_frame(frame_index, &outer_ring);
    TRAY_ICON_SIZES
        .iter()
        .map(|&size| (size, rasterize_plan(&plan, &outer_ring, size)))
        .collect()
}

/// Renders one frame (`0..SWITCH_ANIMATION_FRAMES`) of the hexagonal loading spinner
/// across all `TRAY_ICON_SIZES`.
#[cfg(any(test, target_os = "linux"))]
pub fn render_loading_frame_set(frame_index: usize) -> Vec<(u32, Vec<u8>)> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);
    let plan = RenderPlan::loading_frame(frame_index, &outer_ring);
    TRAY_ICON_SIZES
        .iter()
        .map(|&size| (size, rasterize_plan(&plan, &outer_ring, size)))
        .collect()
}

/// Renders one `64x64` RGBA8 frame (`0..SWITCH_ANIMATION_FRAMES`) of the hexagonal loading spinner.
#[cfg(any(test, not(target_os = "linux")))]
pub fn render_loading_frame(frame_index: usize) -> Vec<u8> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);
    let plan = RenderPlan::loading_frame(frame_index, &outer_ring);
    rasterize_plan(&plan, &outer_ring, ICON_SIZE)
}

/// Renders one `64x64` RGBA8 frame (`0..SWITCH_ANIMATION_FRAMES`) of the opposite dual-arc swap animation.
#[cfg(any(test, not(target_os = "linux")))]
pub fn render_switching_frame(frame_index: usize) -> Vec<u8> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);
    let plan = RenderPlan::switching_frame(frame_index, &outer_ring);
    rasterize_plan(&plan, &outer_ring, ICON_SIZE)
}

fn rasterize_plan(plan: &RenderPlan, outer_ring: &[Segment], icon_size: u32) -> Vec<u8> {
    let size = icon_size as usize;
    let supersample = if icon_size >= 128 { 2 } else { SUPERSAMPLE };
    let mut out = Vec::with_capacity(size * size * 4);
    let sample_count = (supersample * supersample) as f64;
    let inv_total = 1.0 / (f64::from(icon_size) * supersample as f64);

    for py in 0..size {
        for px in 0..size {
            let mut accum = PremulPixel::default();
            for sy in 0..supersample {
                let y = ((py * supersample + sy) as f64 + 0.5) * inv_total * LOGICAL_SIZE;
                for sx in 0..supersample {
                    let x = ((px * supersample + sx) as f64 + 0.5) * inv_total * LOGICAL_SIZE;
                    let sample = plan.shade_point(Point::new(x, y), outer_ring);
                    accum.add_assign(sample);
                }
            }
            out.extend_from_slice(&accum.to_rgba8(sample_count));
        }
    }

    out
}

#[cfg(test)]
mod tests;
