//! Turns a snapshot or animation frame into the shapes and colours to paint.

use super::*;

pub(super) enum OuterMode {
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

pub(super) struct RenderPlan {
    pub(super) outer: OuterMode,
    pub(super) inner_track_color: RgbaColor,
    pub(super) inner_fill_top_y: Option<f64>,
    pub(super) inner_fill_color: RgbaColor,
    pub(super) show_exclamation: bool,
}

impl RenderPlan {
    pub(super) fn switching_frame(frame_index: usize, outer_ring: &[Segment]) -> Self {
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

    pub(super) fn loading_frame(frame_index: usize, outer_ring: &[Segment]) -> Self {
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

    pub(super) fn from_snapshot_with_palette(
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

    pub(super) fn shade_point(&self, p: Point, outer_ring: &[Segment]) -> PremulPixel {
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

pub(super) fn tone_rgb_custom(tone: QuotaTone, palette: &ProviderGaugePalette) -> (u8, u8, u8) {
    match tone {
        QuotaTone::Normal => palette.normal_rgb(),
        QuotaTone::Warning => palette.warning_rgb(),
        QuotaTone::Critical => palette.critical_rgb(),
        QuotaTone::Offline => palette.offline_rgb(),
    }
}

/// Mirrors the frontend custom track colors (`QuotaHexGauge.trackColor` + opacities).
pub(super) fn outer_track_custom(
    track: QuotaTrackTone,
    palette: &ProviderGaugePalette,
) -> RgbaColor {
    match track {
        QuotaTrackTone::Neutral => RgbaColor::from_rgb_alpha(palette.normal_rgb(), 0.22),
        QuotaTrackTone::Warning => RgbaColor::from_rgb_alpha(palette.warning_rgb(), 0.30),
        QuotaTrackTone::Critical => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.30),
        QuotaTrackTone::Bottleneck => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.30),
        QuotaTrackTone::Offline => RgbaColor::from_rgb_alpha(palette.offline_rgb(), 0.40),
    }
}

pub(super) fn inner_track_custom(
    track: QuotaTrackTone,
    palette: &ProviderGaugePalette,
) -> RgbaColor {
    match track {
        QuotaTrackTone::Neutral => RgbaColor::from_rgb_alpha(palette.normal_rgb(), 0.20),
        QuotaTrackTone::Warning => RgbaColor::from_rgb_alpha(palette.warning_rgb(), 0.25),
        QuotaTrackTone::Critical => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.25),
        QuotaTrackTone::Bottleneck => RgbaColor::from_rgb_alpha(palette.critical_rgb(), 0.35),
        QuotaTrackTone::Offline => RgbaColor::from_rgb_alpha(palette.normal_rgb(), 0.20),
    }
}

pub(super) fn tone_rgb(tone: QuotaTone, normal_color: (u8, u8, u8)) -> (u8, u8, u8) {
    match tone {
        QuotaTone::Normal => normal_color,
        QuotaTone::Warning => COLOR_ORANGE,
        QuotaTone::Critical => COLOR_RED,
        QuotaTone::Offline => COLOR_GOLD,
    }
}

pub(super) fn outer_track_rgba(track: QuotaTrackTone) -> RgbaColor {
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

pub(super) fn inner_track_rgba(track: QuotaTrackTone) -> RgbaColor {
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
