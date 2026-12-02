//! Pure-Rust RGBA tray icon renderer for the C1 concentric double-hexagon design.

use std::f64::consts::{FRAC_PI_2, PI};

/// Width and height of the rendered RGBA tray icon in pixels.
pub const ICON_SIZE: u32 = 64;

const LOGICAL_SIZE: f64 = 100.0;
const CENTER: f64 = 50.0;
const SUPERSAMPLE: usize = 4;
const FEATHER: f64 = 0.35;
const BEZIER_STEPS: usize = 8;

const OUTER_RADIUS: f64 = 45.8;
const OUTER_CORNER_INSET: f64 = 6.2;
const OUTER_STROKE_WIDTH: f64 = 11.0;

const INNER_FILL_RADIUS: f64 = 30.0;
const INNER_FILL_CORNER_ROUND: f64 = 4.5;

const OFFLINE_DASH_LEN: f64 = 10.0;
const OFFLINE_GAP_LEN: f64 = 8.0;

const MIN_VISIBLE_PCT: f64 = 2.0;

const COLOR_GOLD: (u8, u8, u8) = (234, 193, 123); // #EAC17B
const COLOR_GREEN: (u8, u8, u8) = (172, 218, 181); // #ACDAB5
const COLOR_ORANGE: (u8, u8, u8) = (249, 115, 22); // #F97316
const COLOR_RED: (u8, u8, u8) = (239, 68, 68); // #EF4444
const COLOR_WHITE: (u8, u8, u8) = (255, 255, 255);

const ACTIVE_TRACK_ALPHA: f64 = 0.22;
const OFFLINE_INNER_TRACK_ALPHA: f64 = 0.18;
const OFFLINE_ACCENT_ALPHA: f64 = 0.42;

/// Snapshot of current Claude usage state displayed by the system tray icon and tooltip.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayUsageSnapshot {
    /// No active or reachable account state.
    Offline,
    /// Active account with optional 5-hour and 7-day utilization percentages (`0.0..=100.0`).
    Active {
        /// Display label for the active account (falls back to `"Claude"` when blank).
        account_label: String,
        /// Five-hour window utilization percentage.
        five_hour: Option<f64>,
        /// Seven-day window utilization percentage.
        seven_day: Option<f64>,
    },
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
            account_label,
            five_hour,
            seven_day,
        } => {
            let trimmed = account_label.trim();
            let label = if trimmed.is_empty() {
                "Claude"
            } else {
                trimmed
            };
            let p5 = format_pct(*five_hour);
            let p7 = format_pct(*seven_day);
            format!("Agents Manager — {label} (5h: {p5} · 7d: {p7})")
        }
    }
}

/// Renders the `64x64` RGBA8 system tray icon for the given usage snapshot.
pub fn render_tray_icon(snapshot: &TrayUsageSnapshot) -> Vec<u8> {
    let outer_ring = build_rounded_hexagon(CENTER, CENTER, OUTER_RADIUS, OUTER_CORNER_INSET);

    let plan = RenderPlan::from_snapshot(snapshot, &outer_ring);

    let size = ICON_SIZE as usize;
    let mut out = Vec::with_capacity(size * size * 4);
    let sample_count = (SUPERSAMPLE * SUPERSAMPLE) as f64;
    let inv_total = 1.0 / (f64::from(ICON_SIZE) * SUPERSAMPLE as f64);

    for py in 0..size {
        for px in 0..size {
            let mut accum = PremulPixel::default();
            for sy in 0..SUPERSAMPLE {
                let y = ((py * SUPERSAMPLE + sy) as f64 + 0.5) * inv_total * LOGICAL_SIZE;
                for sx in 0..SUPERSAMPLE {
                    let x = ((px * SUPERSAMPLE + sx) as f64 + 0.5) * inv_total * LOGICAL_SIZE;
                    let sample = plan.shade_point(Point::new(x, y), &outer_ring);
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
    },
    Offline {
        dash_segments: Vec<Segment>,
        dash_color: RgbaColor,
    },
}

struct RenderPlan {
    outer: OuterMode,
    inner_track_alpha: f64,
    inner_fill_top_y: Option<f64>,
    inner_fill_color: RgbaColor,
}

impl RenderPlan {
    fn from_snapshot(snapshot: &TrayUsageSnapshot, outer_ring: &[Segment]) -> Self {
        match snapshot {
            TrayUsageSnapshot::Offline => Self {
                outer: OuterMode::Offline {
                    dash_segments: build_dashed_segments(
                        outer_ring,
                        OFFLINE_DASH_LEN,
                        OFFLINE_GAP_LEN,
                    ),
                    dash_color: RgbaColor::from_rgb_alpha(COLOR_GOLD, OFFLINE_ACCENT_ALPHA),
                },
                inner_track_alpha: OFFLINE_INNER_TRACK_ALPHA,
                inner_fill_top_y: None,
                inner_fill_color: RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0),
            },
            TrayUsageSnapshot::Active {
                five_hour,
                seven_day,
                ..
            } => {
                let p5 = sanitize_pct(*five_hour);
                let p7 = sanitize_pct(*seven_day);

                let outer_arc_segments = match p5 {
                    Some(pct) if pct > MIN_VISIBLE_PCT => slice_polyline_by_pct(outer_ring, pct),
                    _ => Vec::new(),
                };
                let outer_arc_color =
                    RgbaColor::from_rgb_alpha(ring_color(p5.unwrap_or(0.0), COLOR_GREEN), 1.0);

                let (inner_fill_top_y, inner_fill_color) = match p7 {
                    Some(pct) if pct > MIN_VISIBLE_PCT => {
                        let y_bottom = CENTER + INNER_FILL_RADIUS;
                        let y_top = CENTER - INNER_FILL_RADIUS;
                        let top_y = y_bottom - (pct / 100.0) * (y_bottom - y_top);
                        (
                            Some(top_y),
                            RgbaColor::from_rgb_alpha(ring_color(pct, COLOR_GOLD), 1.0),
                        )
                    }
                    _ => (None, RgbaColor::from_rgb_alpha(COLOR_GOLD, 0.0)),
                };

                Self {
                    outer: OuterMode::Active {
                        arc_segments: outer_arc_segments,
                        arc_color: outer_arc_color,
                    },
                    inner_track_alpha: ACTIVE_TRACK_ALPHA,
                    inner_fill_top_y,
                    inner_fill_color,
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
            } => {
                let track_cov = stroke_coverage(min_segment_dist(outer_ring, p), outer_half);
                px.over(
                    RgbaColor::from_rgb_alpha(COLOR_WHITE, ACTIVE_TRACK_ALPHA),
                    track_cov,
                );
                if !arc_segments.is_empty() {
                    let arc_cov = stroke_coverage(min_segment_dist(arc_segments, p), outer_half);
                    px.over(*arc_color, arc_cov);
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
            let track_a = self.inner_track_alpha;
            let fill_cov = self
                .inner_fill_top_y
                .map_or(0.0, |top_y| signed_distance_coverage(top_y - p.y));
            let comb_a = fill_cov + track_a * (1.0 - fill_cov);
            if comb_a > 0.0 {
                let track_contrib = track_a * (1.0 - fill_cov);
                let r = (self.inner_fill_color.r * fill_cov + track_contrib) / comb_a;
                let g = (self.inner_fill_color.g * fill_cov + track_contrib) / comb_a;
                let b = (self.inner_fill_color.b * fill_cov + track_contrib) / comb_a;
                px.over(RgbaColor { r, g, b, a: comb_a }, inner_hex_cov);
            }
        }

        px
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

fn sanitize_pct(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 100.0))
}

fn format_pct(value: Option<f64>) -> String {
    match sanitize_pct(value) {
        Some(pct) => format!("{}%", pct.round() as u32),
        None => "--".to_string(),
    }
}

fn ring_color(pct: f64, base_color: (u8, u8, u8)) -> (u8, u8, u8) {
    if pct >= 90.0 {
        COLOR_RED
    } else if pct >= 75.0 {
        COLOR_ORANGE
    } else {
        base_color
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
        let active = TrayUsageSnapshot::Active {
            account_label: "Work".to_string(),
            five_hour: Some(42.0),
            seven_day: Some(15.0),
        };
        let offline = TrayUsageSnapshot::Offline;

        let expected_len = (ICON_SIZE * ICON_SIZE * 4) as usize;
        assert_eq!(render_tray_icon(&active).len(), expected_len);
        assert_eq!(render_tray_icon(&offline).len(), expected_len);
    }

    #[test]
    fn zero_to_two_percent_rule_produces_identical_buffers() {
        let make = |p5: f64, p7: f64| TrayUsageSnapshot::Active {
            account_label: "Personal".to_string(),
            five_hour: Some(p5),
            seven_day: Some(p7),
        };

        let base = render_tray_icon(&make(0.0, 0.0));
        assert_eq!(render_tray_icon(&make(1.0, 0.0)), base);
        assert_eq!(render_tray_icon(&make(2.0, 2.0)), base);
        assert_eq!(render_tray_icon(&make(0.0, 1.5)), base);
    }

    #[test]
    fn progress_above_two_percent_differs_from_zero() {
        let zero = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(0.0),
            seven_day: Some(0.0),
        });
        let fifty = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(50.0),
            seven_day: Some(50.0),
        });

        assert_ne!(zero, fifty);
    }

    #[test]
    fn inner_fill_respects_level_and_gap() {
        let half = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(10.0),
            seven_day: Some(50.0),
        });
        assert_rgb_near(pixel_at(&half, 32, 42), COLOR_GOLD, 2);
        let top_half = pixel_at(&half, 32, 22);
        assert_eq!(
            (top_half[0], top_half[1], top_half[2]),
            COLOR_WHITE,
            "expected track color in unfilled top half, got {top_half:?}"
        );
        assert!(top_half[3] > 0 && top_half[3] < 100);
        // Clean transparent gap between outer ring and inner fill.
        assert_eq!(pixel_at(&half, 32, 10), [0, 0, 0, 0]);

        let full = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(10.0),
            seven_day: Some(100.0),
        });
        assert_rgb_near(pixel_at(&full, 32, 32), COLOR_RED, 2);
    }

    #[test]
    fn inner_fill_color_tracks_seven_day_thresholds() {
        let make = |p7: f64| {
            render_tray_icon(&TrayUsageSnapshot::Active {
                account_label: "Claude".to_string(),
                five_hour: Some(10.0),
                seven_day: Some(p7),
            })
        };

        let gold_img = make(40.0);
        let orange_img = make(80.0);
        let red_img = make(95.0);

        assert_rgb_near(pixel_at(&gold_img, 32, 45), COLOR_GOLD, 2);
        assert_rgb_near(pixel_at(&orange_img, 32, 45), COLOR_ORANGE, 2);
        assert_rgb_near(pixel_at(&red_img, 32, 45), COLOR_RED, 2);
    }

    #[test]
    fn outer_and_inner_rings_have_independent_colors() {
        let img = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(95.0),
            seven_day: Some(40.0),
        });
        assert_rgb_near(pixel_at(&img, 32, 4), COLOR_RED, 2);
        assert_rgb_near(pixel_at(&img, 32, 45), COLOR_GOLD, 2);

        let green_outer = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(40.0),
            seven_day: Some(95.0),
        });
        assert_rgb_near(pixel_at(&green_outer, 32, 4), COLOR_GREEN, 2);
        assert_rgb_near(pixel_at(&green_outer, 32, 45), COLOR_RED, 2);
    }

    #[test]
    fn offline_state_differs_from_active_state() {
        let offline = render_tray_icon(&TrayUsageSnapshot::Offline);
        let active = render_tray_icon(&TrayUsageSnapshot::Active {
            account_label: "Claude".to_string(),
            five_hour: Some(0.0),
            seven_day: Some(0.0),
        });

        assert_ne!(offline, active);
    }

    #[test]
    fn format_tray_tooltip_covers_all_variants() {
        assert_eq!(
            format_tray_tooltip(&TrayUsageSnapshot::Offline),
            "Agents Manager"
        );

        assert_eq!(
            format_tray_tooltip(&TrayUsageSnapshot::Active {
                account_label: "Work".to_string(),
                five_hour: Some(42.6),
                seven_day: Some(18.2),
            }),
            "Agents Manager — Work (5h: 43% · 7d: 18%)"
        );

        assert_eq!(
            format_tray_tooltip(&TrayUsageSnapshot::Active {
                account_label: "Personal".to_string(),
                five_hour: None,
                seven_day: Some(f64::NAN),
            }),
            "Agents Manager — Personal (5h: -- · 7d: --)"
        );

        assert_eq!(
            format_tray_tooltip(&TrayUsageSnapshot::Active {
                account_label: "   ".to_string(),
                five_hour: Some(120.0),
                seven_day: Some(-5.0),
            }),
            "Agents Manager — Claude (5h: 100% · 7d: 0%)"
        );
    }
}
