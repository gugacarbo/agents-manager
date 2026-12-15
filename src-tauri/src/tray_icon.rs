//! Pure-Rust RGBA tray icon renderer for the C1 concentric double-hexagon design.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::tray_accounts::ProviderGaugePalette;

use agents_manager_claude_accounts::quota_icon::{
    QuotaIconPlan, QuotaThresholds, QuotaTone, QuotaTrackTone,
    resolve_weekly_bottleneck as resolve_quota_bottleneck, sanitize_pct,
};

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

/// Snapshot of current account usage state displayed by the system tray icon and tooltip.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayUsageSnapshot {
    /// No active or reachable account state.
    Offline,
    /// Active account with optional outer-ring and inner-fill utilization percentages (`0.0..=100.0`).
    Active {
        /// Optional provider prefix shown in the tooltip (omitted for Claude).
        provider_label: Option<String>,
        /// Display label for the active account (falls back to `"Claude"` when blank).
        account_label: String,
        /// Label for the outer-ring quota window (e.g. `"5h"`, `"Auto 7d"`, `"Limit"`).
        primary_label: String,
        /// Optional label for the inner-hexagon quota window (e.g. `"7d"`, `"Named 7d"`).
        secondary_label: Option<String>,
        /// Outer-ring window utilization percentage.
        five_hour: Option<f64>,
        /// Inner-hexagon window utilization percentage.
        seven_day: Option<f64>,
        /// Whether the 5:1 weekly-bottleneck heuristic applies to this pair of windows.
        apply_weekly_bottleneck: bool,
    },
}

impl TrayUsageSnapshot {
    /// Returns `true` when this snapshot carries at least one populated usage window.
    pub fn has_usage_data(&self) -> bool {
        matches!(
            self,
            Self::Active {
                five_hour: Some(_),
                ..
            } | Self::Active {
                seven_day: Some(_),
                ..
            }
        )
    }

    /// Builds an active snapshot for a Claude account (`5h` + `7d` with weekly bottleneck).
    #[cfg(test)]
    pub fn claude(
        account_label: impl Into<String>,
        five_hour: Option<f64>,
        seven_day: Option<f64>,
    ) -> Self {
        Self::claude_with_bottleneck(account_label, five_hour, seven_day, true)
    }

    /// Builds a Claude snapshot with an explicit weekly-bottleneck preference.
    pub fn claude_with_bottleneck(
        account_label: impl Into<String>,
        five_hour: Option<f64>,
        seven_day: Option<f64>,
        apply_weekly_bottleneck: bool,
    ) -> Self {
        Self::Active {
            provider_label: None,
            account_label: account_label.into(),
            primary_label: "5h".to_owned(),
            secondary_label: Some("7d".to_owned()),
            five_hour,
            seven_day,
            apply_weekly_bottleneck,
        }
    }

    /// Builds an active snapshot for a non-Claude provider account.
    pub fn provider(
        provider_label: impl Into<String>,
        account_label: impl Into<String>,
        primary_label: impl Into<String>,
        primary_pct: Option<f64>,
        secondary_label: Option<String>,
        secondary_pct: Option<f64>,
        apply_weekly_bottleneck: bool,
    ) -> Self {
        Self::Active {
            provider_label: Some(provider_label.into()),
            account_label: account_label.into(),
            primary_label: primary_label.into(),
            secondary_label,
            five_hour: primary_pct,
            seven_day: secondary_pct,
            apply_weekly_bottleneck,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    fn dist(self, other: Self) -> f64 {
        let d = self.sub(other);
        d.dot(d).sqrt()
    }

    fn normalize(self) -> Self {
        let len = self.dot(self).sqrt();
        if len > 1e-12 {
            self.scale(1.0 / len)
        } else {
            Self::new(0.0, 0.0)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Segment {
    a: Point,
    ab: Point,
    len_sq: f64,
    len: f64,
}

impl Segment {
    fn new(a: Point, b: Point) -> Self {
        let ab = b.sub(a);
        let len_sq = ab.dot(ab);
        Self {
            a,
            ab,
            len_sq,
            len: len_sq.sqrt(),
        }
    }

    fn dist_to_point(&self, p: Point) -> f64 {
        if self.len_sq <= 1e-12 {
            return p.dist(self.a);
        }
        let t = (p.sub(self.a).dot(self.ab) / self.len_sq).clamp(0.0, 1.0);
        let proj = self.a.add(self.ab.scale(t));
        p.dist(proj)
    }
}

#[derive(Debug, Clone, Copy)]
struct RgbaColor {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

impl RgbaColor {
    fn from_rgb_alpha(rgb: (u8, u8, u8), a: f64) -> Self {
        Self {
            r: f64::from(rgb.0) / 255.0,
            g: f64::from(rgb.1) / 255.0,
            b: f64::from(rgb.2) / 255.0,
            a: a.clamp(0.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct PremulPixel {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

impl PremulPixel {
    fn over(&mut self, color: RgbaColor, coverage: f64) {
        let pa = (color.a * coverage).clamp(0.0, 1.0);
        if pa <= 0.0 {
            return;
        }
        let inv = 1.0 - pa;
        self.r = color.r * pa + self.r * inv;
        self.g = color.g * pa + self.g * inv;
        self.b = color.b * pa + self.b * inv;
        self.a = pa + self.a * inv;
    }

    fn add_assign(&mut self, other: Self) {
        self.r += other.r;
        self.g += other.g;
        self.b += other.b;
        self.a += other.a;
    }

    fn to_rgba8(self, sample_count: f64) -> [u8; 4] {
        let a = (self.a / sample_count).clamp(0.0, 1.0);
        if a <= 1e-6 {
            return [0, 0, 0, 0];
        }
        let r = ((self.r / sample_count) / a).clamp(0.0, 1.0);
        let g = ((self.g / sample_count) / a).clamp(0.0, 1.0);
        let b = ((self.b / sample_count) / a).clamp(0.0, 1.0);
        [
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
            (a * 255.0).round() as u8,
        ]
    }
}

/// Formats the system tray tooltip text for the given usage snapshot.
pub fn format_tray_tooltip(snapshot: &TrayUsageSnapshot) -> String {
    match snapshot {
        TrayUsageSnapshot::Offline => "Agents Manager".to_string(),
        TrayUsageSnapshot::Active {
            provider_label,
            account_label,
            primary_label,
            secondary_label,
            five_hour,
            seven_day,
            ..
        } => {
            let trimmed_provider = provider_label
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let trimmed_account = account_label.trim();
            let subject = match (trimmed_provider, trimmed_account.is_empty()) {
                (Some(provider), false) => format!("{provider} · {trimmed_account}"),
                (Some(provider), true) => provider.to_owned(),
                (None, false) => trimmed_account.to_owned(),
                (None, true) => "Claude".to_owned(),
            };
            let p5 = format_pct(*five_hour);
            if let Some(sec_label) = secondary_label
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let p7 = format_pct(*seven_day);
                format!("Agents Manager — {subject} ({primary_label}: {p5} · {sec_label}: {p7})")
            } else {
                format!("Agents Manager — {subject} ({primary_label}: {p5})")
            }
        }
    }
}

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

enum OuterMode {
    Active {
        arc_segments: Vec<Segment>,
        arc_color: RgbaColor,
        track_color: RgbaColor,
    },
    Switching {
        primary_arc: Vec<Segment>,
        secondary_arc: Vec<Segment>,
    },
    Loading {
        arc: Vec<Segment>,
    },
    Offline {
        dash_segments: Vec<Segment>,
        dash_color: RgbaColor,
    },
}

struct RenderPlan {
    outer: OuterMode,
    inner_track_color: RgbaColor,
    inner_fill_top_y: Option<f64>,
    inner_fill_color: RgbaColor,
    show_exclamation: bool,
}

impl RenderPlan {
    fn switching_frame(frame_index: usize, outer_ring: &[Segment]) -> Self {
        let start_pct = ((frame_index % SWITCH_ANIMATION_FRAMES) as f64
            / SWITCH_ANIMATION_FRAMES as f64)
            * 100.0;
        let primary_arc = slice_polyline_wrapped(outer_ring, start_pct, SWITCH_ARC_PCT);
        let secondary_arc = slice_polyline_wrapped(outer_ring, start_pct + 50.0, SWITCH_ARC_PCT);
        Self {
            outer: OuterMode::Switching {
                primary_arc,
                secondary_arc,
            },
            inner_track_color: RgbaColor::from_rgb_alpha(COLOR_WHITE, SWITCH_INNER_ALPHA),
            inner_fill_top_y: None,
            inner_fill_color: RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0),
            show_exclamation: false,
        }
    }

    fn loading_frame(frame_index: usize, outer_ring: &[Segment]) -> Self {
        let start_pct = ((frame_index % SWITCH_ANIMATION_FRAMES) as f64
            / SWITCH_ANIMATION_FRAMES as f64)
            * 100.0;
        let arc = slice_polyline_wrapped(outer_ring, start_pct, LOADING_ARC_PCT);
        Self {
            outer: OuterMode::Loading { arc },
            inner_track_color: RgbaColor::from_rgb_alpha(COLOR_WHITE, SWITCH_INNER_ALPHA),
            inner_fill_top_y: None,
            inner_fill_color: RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0),
            show_exclamation: false,
        }
    }

    fn from_snapshot_with_palette(
        snapshot: &TrayUsageSnapshot,
        outer_ring: &[Segment],
        weekly_bottleneck: bool,
        palette: Option<&ProviderGaugePalette>,
        thresholds: QuotaThresholds,
    ) -> Self {
        match snapshot {
            TrayUsageSnapshot::Offline => Self {
                outer: OuterMode::Offline {
                    dash_segments: build_dashed_segments(
                        outer_ring,
                        OFFLINE_DASH_LEN,
                        OFFLINE_GAP_LEN,
                    ),
                    dash_color: RgbaColor::from_rgb_alpha(
                        palette.map_or(COLOR_GOLD, |p| p.offline_rgb()),
                        OFFLINE_ACCENT_ALPHA,
                    ),
                },
                inner_track_color: RgbaColor::from_rgb_alpha(
                    palette.map_or(COLOR_WHITE, |p| p.normal_rgb()),
                    OFFLINE_INNER_TRACK_ALPHA,
                ),
                inner_fill_top_y: None,
                inner_fill_color: RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0),
                show_exclamation: false,
            },
            TrayUsageSnapshot::Active {
                five_hour,
                seven_day,
                ..
            } => {
                let quota_plan = QuotaIconPlan::from_usage_with_thresholds(
                    *five_hour,
                    *seven_day,
                    weekly_bottleneck,
                    thresholds,
                );
                if quota_plan.offline {
                    return Self::from_snapshot_with_palette(
                        &TrayUsageSnapshot::Offline,
                        outer_ring,
                        false,
                        palette,
                        thresholds,
                    );
                }

                let outer_rgb = match palette {
                    Some(p) => tone_rgb_custom(quota_plan.outer_tone, p),
                    None => tone_rgb(quota_plan.outer_tone, COLOR_GREEN),
                };
                let outer_arc_segments = if quota_plan.outer_pct > 0.0 {
                    slice_polyline_by_pct(outer_ring, quota_plan.outer_pct)
                } else {
                    Vec::new()
                };
                let track_color = match palette {
                    Some(p) => outer_track_custom(quota_plan.outer_track_tone, p),
                    None => outer_track_rgba(quota_plan.outer_track_tone),
                };
                let outer_arc_color = RgbaColor::from_rgb_alpha(outer_rgb, 1.0);

                let y_bottom = CENTER + INNER_FILL_RADIUS;
                let y_top = CENTER - INNER_FILL_RADIUS;
                let inner_fill_top_y = (quota_plan.inner_pct > 0.0).then(|| {
                    let level = quota_plan.inner_pct / 100.0;
                    y_bottom - level * (y_bottom - y_top)
                });
                let inner_fill_color = if quota_plan.inner_pct > 0.0 {
                    let rgb = match palette {
                        Some(p) => tone_rgb_custom(quota_plan.inner_tone, p),
                        None => tone_rgb(quota_plan.inner_tone, COLOR_GOLD),
                    };
                    RgbaColor::from_rgb_alpha(rgb, 1.0)
                } else {
                    RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0)
                };
                let inner_track_color = match palette {
                    Some(p) => inner_track_custom(quota_plan.inner_track_tone, p),
                    None => inner_track_rgba(quota_plan.inner_track_tone),
                };

                Self {
                    outer: OuterMode::Active {
                        arc_segments: outer_arc_segments,
                        arc_color: outer_arc_color,
                        track_color,
                    },
                    inner_track_color,
                    inner_fill_top_y,
                    inner_fill_color,
                    show_exclamation: quota_plan.show_exclamation,
                }
            }
        }
    }

    fn shade_point(&self, p: Point, outer_ring: &[Segment]) -> PremulPixel {
        let mut px = PremulPixel::default();
        let outer_half = OUTER_STROKE_WIDTH * 0.5;

        match &self.outer {
            OuterMode::Active {
                arc_segments,
                arc_color,
                track_color,
            } => {
                let track_cov = stroke_coverage(min_segment_dist(outer_ring, p), outer_half);
                px.over(*track_color, track_cov);
                if !arc_segments.is_empty() {
                    let arc_cov = stroke_coverage(min_segment_dist(arc_segments, p), outer_half);
                    px.over(*arc_color, arc_cov);
                }
            }
            OuterMode::Switching {
                primary_arc,
                secondary_arc,
            } => {
                let track_cov = stroke_coverage(min_segment_dist(outer_ring, p), outer_half);
                px.over(
                    RgbaColor::from_rgb_alpha(COLOR_WHITE, SWITCH_TRACK_ALPHA),
                    track_cov,
                );
                if !primary_arc.is_empty() {
                    let cov = stroke_coverage(min_segment_dist(primary_arc, p), outer_half);
                    px.over(RgbaColor::from_rgb_alpha(COLOR_GREEN, 1.0), cov);
                }
                if !secondary_arc.is_empty() {
                    let cov = stroke_coverage(min_segment_dist(secondary_arc, p), outer_half);
                    px.over(RgbaColor::from_rgb_alpha(COLOR_GOLD, 1.0), cov);
                }
            }
            OuterMode::Loading { arc } => {
                let track_cov = stroke_coverage(min_segment_dist(outer_ring, p), outer_half);
                px.over(
                    RgbaColor::from_rgb_alpha(COLOR_WHITE, LOADING_TRACK_ALPHA),
                    track_cov,
                );
                if !arc.is_empty() {
                    let cov = stroke_coverage(min_segment_dist(arc, p), outer_half);
                    px.over(RgbaColor::from_rgb_alpha(COLOR_GOLD, 1.0), cov);
                }
            }
            OuterMode::Offline {
                dash_segments,
                dash_color,
            } => {
                let dash_cov = stroke_coverage(min_segment_dist(dash_segments, p), outer_half);
                px.over(*dash_color, dash_cov);
            }
        }

        let inner_hex_cov = signed_distance_coverage(sd_pointy_hexagon(
            p,
            INNER_FILL_RADIUS,
            INNER_FILL_CORNER_ROUND,
        ));
        if inner_hex_cov > 0.0 {
            let track_a = self.inner_track_color.a;
            let fill_cov = self
                .inner_fill_top_y
                .map_or(0.0, |top_y| signed_distance_coverage(top_y - p.y));
            let comb_a = fill_cov + track_a * (1.0 - fill_cov);
            if comb_a > 0.0 {
                let track_contrib = track_a * (1.0 - fill_cov);
                let r = (self.inner_fill_color.r * fill_cov
                    + self.inner_track_color.r * track_contrib)
                    / comb_a;
                let g = (self.inner_fill_color.g * fill_cov
                    + self.inner_track_color.g * track_contrib)
                    / comb_a;
                let b = (self.inner_fill_color.b * fill_cov
                    + self.inner_track_color.b * track_contrib)
                    / comb_a;
                px.over(RgbaColor { r, g, b, a: comb_a }, inner_hex_cov);
            }
        }

        if self.show_exclamation {
            let bar = Segment::new(
                Point::new(CENTER, EXCLAMATION_BAR_TOP),
                Point::new(CENTER, EXCLAMATION_BAR_BOTTOM),
            );
            let bar_cov = stroke_coverage(bar.dist_to_point(p), EXCLAMATION_BAR_HALF_WIDTH);
            let dot_cov = signed_distance_coverage(
                p.dist(Point::new(CENTER, EXCLAMATION_DOT_Y)) - EXCLAMATION_DOT_RADIUS,
            );
            px.over(
                RgbaColor::from_rgb_alpha(COLOR_WHITE, 1.0),
                bar_cov.max(dot_cov),
            );
        }

        px
    }
}

/// Resolves whether weekly-bottleneck mode should be active, applying hysteresis
/// when `was_active` is `true` so 1% weekly rounding steps (~5% in 5h) do not
/// cause oscillation around the 5:1 boundary.
pub fn resolve_weekly_bottleneck(snapshot: &TrayUsageSnapshot, was_active: bool) -> bool {
    let TrayUsageSnapshot::Active {
        five_hour,
        seven_day,
        apply_weekly_bottleneck,
        ..
    } = snapshot
    else {
        return false;
    };
    if !*apply_weekly_bottleneck {
        return false;
    }
    resolve_quota_bottleneck(*five_hour, *seven_day, was_active)
}

fn tone_rgb_custom(tone: QuotaTone, palette: &ProviderGaugePalette) -> (u8, u8, u8) {
    match tone {
        QuotaTone::Normal => palette.normal_rgb(),
        QuotaTone::Warning => palette.warning_rgb(),
        QuotaTone::Critical => palette.critical_rgb(),
        QuotaTone::Offline => palette.offline_rgb(),
    }
}

/// Mirrors the frontend custom track colors (`QuotaHexGauge.trackColor` + opacities).
fn outer_track_custom(track: QuotaTrackTone, palette: &ProviderGaugePalette) -> RgbaColor {
    match track {
        QuotaTrackTone::Neutral => RgbaColor::from_rgb_alpha(palette.normal_rgb(), 0.22),
        QuotaTrackTone::Warning => RgbaColor::from_rgb_alpha(palette.warning_rgb(), 0.30),
        QuotaTrackTone::Critical => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.30),
        QuotaTrackTone::Bottleneck => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.30),
        QuotaTrackTone::Offline => RgbaColor::from_rgb_alpha(palette.offline_rgb(), 0.40),
    }
}

fn inner_track_custom(track: QuotaTrackTone, palette: &ProviderGaugePalette) -> RgbaColor {
    match track {
        QuotaTrackTone::Neutral => RgbaColor::from_rgb_alpha(palette.normal_rgb(), 0.20),
        QuotaTrackTone::Warning => RgbaColor::from_rgb_alpha(palette.warning_rgb(), 0.25),
        QuotaTrackTone::Critical => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.25),
        QuotaTrackTone::Bottleneck => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.35),
        QuotaTrackTone::Offline => RgbaColor::from_rgb_alpha(palette.normal_rgb(), 0.20),
    }
}

fn tone_rgb(tone: QuotaTone, normal_color: (u8, u8, u8)) -> (u8, u8, u8) {
    match tone {
        QuotaTone::Normal => normal_color,
        QuotaTone::Warning => COLOR_ORANGE,
        QuotaTone::Critical => COLOR_RED,
        QuotaTone::Offline => COLOR_GOLD,
    }
}

fn outer_track_rgba(track: QuotaTrackTone) -> RgbaColor {
    match track {
        QuotaTrackTone::Neutral => RgbaColor::from_rgb_alpha(COLOR_WHITE, ACTIVE_TRACK_ALPHA),
        QuotaTrackTone::Warning => RgbaColor::from_rgb_alpha(COLOR_ORANGE, OUTER_DRAIN_TRACK_ALPHA),
        QuotaTrackTone::Critical => RgbaColor::from_rgb_alpha(COLOR_RED, OUTER_DRAIN_TRACK_ALPHA),
        QuotaTrackTone::Bottleneck => {
            RgbaColor::from_rgb_alpha(COLOR_RED, WEEKLY_BOTTLENECK_TRACK_ALPHA)
        }
        QuotaTrackTone::Offline => RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0),
    }
}

fn inner_track_rgba(track: QuotaTrackTone) -> RgbaColor {
    match track {
        QuotaTrackTone::Neutral => RgbaColor::from_rgb_alpha(COLOR_WHITE, ACTIVE_TRACK_ALPHA),
        QuotaTrackTone::Warning => RgbaColor::from_rgb_alpha(COLOR_ORANGE, INNER_DRAIN_TRACK_ALPHA),
        QuotaTrackTone::Critical => RgbaColor::from_rgb_alpha(COLOR_RED, INNER_DRAIN_TRACK_ALPHA),
        QuotaTrackTone::Bottleneck => {
            RgbaColor::from_rgb_alpha(COLOR_RED, WEEKLY_BOTTLENECK_INNER_ALPHA)
        }
        QuotaTrackTone::Offline => {
            RgbaColor::from_rgb_alpha(COLOR_WHITE, OFFLINE_INNER_TRACK_ALPHA)
        }
    }
}

fn sd_pointy_hexagon(p: Point, radius: f64, corner_round: f64) -> f64 {
    let h = (radius - corner_round) * (3.0_f64.sqrt() * 0.5);
    let kx: f64 = -0.866_025_403_784_438_6;
    let ky: f64 = 0.5;
    let kz: f64 = 0.577_350_269_189_625_8;
    let mut px = (p.y - CENTER).abs();
    let mut py = (p.x - CENTER).abs();
    let dot = (kx * px + ky * py).min(0.0);
    px -= 2.0 * dot * kx;
    py -= 2.0 * dot * ky;
    px -= px.clamp(-kz * h, kz * h);
    py -= h;
    (px * px + py * py).sqrt() * py.signum() - corner_round
}

fn format_pct(value: Option<f64>) -> String {
    match sanitize_pct(value) {
        Some(pct) => format!("{}%", pct.round() as u32),
        None => "--".to_string(),
    }
}

fn build_rounded_hexagon(cx: f64, cy: f64, radius: f64, inset: f64) -> Vec<Segment> {
    let mut vertices = [Point::new(0.0, 0.0); 6];
    for (idx, vertex) in vertices.iter_mut().enumerate() {
        let angle = -FRAC_PI_2 + (idx as f64) * (PI / 3.0);
        *vertex = Point::new(cx + radius * angle.cos(), cy + radius * angle.sin());
    }

    let mut corners = [(
        Point::new(0.0, 0.0),
        Point::new(0.0, 0.0),
        Point::new(0.0, 0.0),
    ); 6];
    for idx in 0..6 {
        let prev = vertices[(idx + 5) % 6];
        let curr = vertices[idx];
        let next = vertices[(idx + 1) % 6];
        let in_dir = curr.sub(prev).normalize();
        let out_dir = next.sub(curr).normalize();
        corners[idx] = (
            curr.sub(in_dir.scale(inset)),
            curr,
            curr.add(out_dir.scale(inset)),
        );
    }

    let mut points = Vec::with_capacity(6 * (BEZIER_STEPS + 1) + 1);
    let half_steps = BEZIER_STEPS / 2;

    // Start at 12 o'clock (midpoint of top corner 0) and progress clockwise.
    for step in half_steps..=BEZIER_STEPS {
        let t = step as f64 / BEZIER_STEPS as f64;
        points.push(eval_quad_bezier(
            corners[0].0,
            corners[0].1,
            corners[0].2,
            t,
        ));
    }

    for &(p_in, ctrl, p_out) in corners.iter().skip(1) {
        for step in 0..=BEZIER_STEPS {
            let t = step as f64 / BEZIER_STEPS as f64;
            points.push(eval_quad_bezier(p_in, ctrl, p_out, t));
        }
    }

    for step in 0..=half_steps {
        let t = step as f64 / BEZIER_STEPS as f64;
        points.push(eval_quad_bezier(
            corners[0].0,
            corners[0].1,
            corners[0].2,
            t,
        ));
    }

    points_to_segments(&points)
}

fn eval_quad_bezier(p0: Point, p1: Point, p2: Point, t: f64) -> Point {
    let inv = 1.0 - t;
    let a = p0.scale(inv * inv);
    let b = p1.scale(2.0 * inv * t);
    let c = p2.scale(t * t);
    a.add(b).add(c)
}

fn points_to_segments(points: &[Point]) -> Vec<Segment> {
    let mut segments = Vec::with_capacity(points.len().saturating_sub(1));
    for pair in points.windows(2) {
        let seg = Segment::new(pair[0], pair[1]);
        if seg.len > 1e-9 {
            segments.push(seg);
        }
    }
    segments
}

fn polyline_length(segments: &[Segment]) -> f64 {
    segments.iter().map(|s| s.len).sum()
}

fn slice_polyline_by_pct(segments: &[Segment], pct: f64) -> Vec<Segment> {
    let total_len = polyline_length(segments);
    let target_len = (pct.clamp(0.0, 100.0) / 100.0) * total_len;
    slice_polyline_range(segments, 0.0, target_len)
}

fn slice_polyline_wrapped(segments: &[Segment], start_pct: f64, len_pct: f64) -> Vec<Segment> {
    let total_len = polyline_length(segments);
    let len = (len_pct.clamp(0.0, 100.0) / 100.0) * total_len;
    if len <= 0.0 || total_len <= 1e-9 {
        return Vec::new();
    }
    let start = ((start_pct.rem_euclid(100.0)) / 100.0) * total_len;
    let end = start + len;
    if end <= total_len {
        slice_polyline_range(segments, start, end)
    } else {
        let mut out = slice_polyline_range(segments, start, total_len);
        out.extend(slice_polyline_range(segments, 0.0, end - total_len));
        out
    }
}

fn slice_polyline_range(segments: &[Segment], start: f64, end: f64) -> Vec<Segment> {
    if end <= start {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cursor = 0.0;
    for seg in segments {
        let seg_start = cursor;
        let seg_end = cursor + seg.len;
        cursor = seg_end;

        if seg_end <= start || seg_start >= end || seg.len <= 1e-9 {
            continue;
        }
        let local_a = ((start - seg_start) / seg.len).clamp(0.0, 1.0);
        let local_b = ((end - seg_start) / seg.len).clamp(0.0, 1.0);
        if local_b > local_a {
            let p_a = seg.a.add(seg.ab.scale(local_a));
            let p_b = seg.a.add(seg.ab.scale(local_b));
            out.push(Segment::new(p_a, p_b));
        }
    }
    out
}

fn build_dashed_segments(segments: &[Segment], dash_len: f64, gap_len: f64) -> Vec<Segment> {
    let total_len = polyline_length(segments);
    let period = dash_len + gap_len;
    if period <= 0.0 {
        return segments.to_vec();
    }

    let mut dashed = Vec::new();
    let mut pos = 0.0;
    while pos < total_len {
        let dash_end = (pos + dash_len).min(total_len);
        dashed.extend(slice_polyline_range(segments, pos, dash_end));
        pos += period;
    }
    dashed
}

fn min_segment_dist(segments: &[Segment], p: Point) -> f64 {
    let mut best = f64::INFINITY;
    for seg in segments {
        let d = seg.dist_to_point(p);
        if d < best {
            best = d;
        }
    }
    best
}

fn stroke_coverage(dist: f64, half_width: f64) -> f64 {
    signed_distance_coverage(dist - half_width)
}

fn signed_distance_coverage(sd: f64) -> f64 {
    if sd <= -FEATHER {
        1.0
    } else if sd >= FEATHER {
        0.0
    } else {
        let t = (FEATHER - sd) / (2.0 * FEATHER);
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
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
}
