//! Where the popover goes: work-area clamping and StatusNotifier point conversion.

pub(super) const TOP_BAR_MARGIN: i32 = 36;
pub(super) const SCREEN_EDGE_MARGIN: i32 = 12;
pub(super) const POPOVER_ANCHOR_GAP: i32 = 6;

pub(super) fn compute_popover_position(
    click: Option<(i32, i32)>,
    work_area_pos: (i32, i32),
    work_area_size: (u32, u32),
    popover_size: (u32, u32),
) -> (i32, i32) {
    let (work_x, work_y) = work_area_pos;
    let work_w = i32::try_from(work_area_size.0).unwrap_or(1920);
    let work_h = i32::try_from(work_area_size.1).unwrap_or(1080);
    let pop_w = i32::try_from(popover_size.0).unwrap_or(360);
    let pop_h = i32::try_from(popover_size.1).unwrap_or(400);

    let min_x = work_x + SCREEN_EDGE_MARGIN;
    let max_x = (work_x + work_w - pop_w - SCREEN_EDGE_MARGIN).max(min_x);
    let min_y = work_y + POPOVER_ANCHOR_GAP;
    let max_y = (work_y + work_h - pop_h - SCREEN_EDGE_MARGIN).max(min_y);

    match click {
        Some((click_x, click_y)) if click_x > 0 || click_y > 0 => {
            let x = (click_x - pop_w / 2).clamp(min_x, max_x);
            let y = (click_y + POPOVER_ANCHOR_GAP).clamp(min_y, max_y);
            (x, y)
        }
        _ => {
            let fallback_y = (work_y + TOP_BAR_MARGIN).clamp(min_y, max_y);
            (max_x, fallback_y)
        }
    }
}

/// Clamps a top-left position so the whole popover fits inside the work area
/// (same bounds `compute_popover_position` applies to click positions).
pub(super) fn clamp_popover_position(
    pos: (i32, i32),
    work_area_pos: (i32, i32),
    work_area_size: (u32, u32),
    popover_size: (u32, u32),
) -> (i32, i32) {
    let (work_x, work_y) = work_area_pos;
    let work_w = i32::try_from(work_area_size.0).unwrap_or(1920);
    let work_h = i32::try_from(work_area_size.1).unwrap_or(1080);
    let pop_w = i32::try_from(popover_size.0).unwrap_or(360);
    let pop_h = i32::try_from(popover_size.1).unwrap_or(400);
    let min_x = work_x + SCREEN_EDGE_MARGIN;
    let max_x = (work_x + work_w - pop_w - SCREEN_EDGE_MARGIN).max(min_x);
    let min_y = work_y + POPOVER_ANCHOR_GAP;
    let max_y = (work_y + work_h - pop_h - SCREEN_EDGE_MARGIN).max(min_y);
    (pos.0.clamp(min_x, max_x), pos.1.clamp(min_y, max_y))
}

/// Converts a StatusNotifierItem point (logical pixels) to physical space
/// using the scale of the monitor that contains the point in logical space:
/// `physical = monitor_physical_origin + (logical - monitor_logical_origin) * monitor_scale`,
/// where a monitor's logical origin/size are its physical ones divided by its
/// own scale. Using the popover window's scale for every monitor misplaces
/// the popover on mixed-DPI setups where the clicked monitor differs from
/// the window's monitor. Returns `None` when no monitor contains the point,
/// so callers can fall back to the window-scale conversion.
///
/// Limitation: deriving logical origins as `physical_origin / scale` assumes
/// the logical layout is the physical layout scaled per monitor. A compositor
/// with a fully independent mixed-DPI logical layout (contiguous logical
/// stacking across different scales) is not perfectly modelled; under the
/// forced-XWayland configuration the app uses on Linux all monitors share one
/// scale, where this reduces to the previous absolute conversion.
pub(super) fn sni_logical_to_physical(
    point: (i32, i32),
    monitors: &[(i32, i32, u32, u32, f64)],
) -> Option<(i32, i32)> {
    let valid_scale = |s: f64| if s.is_finite() && s > 0.0 { s } else { 1.0 };
    for &(x, y, w, h, scale_factor) in monitors {
        let scale = valid_scale(scale_factor);
        let logical_origin = (
            (f64::from(x) / scale).round() as i32,
            (f64::from(y) / scale).round() as i32,
        );
        let logical_size = (
            (f64::from(w) / scale).round() as i32,
            (f64::from(h) / scale).round() as i32,
        );
        if point.0 >= logical_origin.0
            && point.0 < logical_origin.0.saturating_add(logical_size.0)
            && point.1 >= logical_origin.1
            && point.1 < logical_origin.1.saturating_add(logical_size.1)
        {
            let convert = |physical_origin: i32, logical: i32, logical_origin: i32| {
                #[allow(clippy::cast_possible_truncation)]
                {
                    (f64::from(physical_origin)
                        + (f64::from(logical - logical_origin) * scale).round())
                    .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
                }
            };
            return Some((
                convert(x, point.0, logical_origin.0),
                convert(y, point.1, logical_origin.1),
            ));
        }
    }
    None
}

/// Converts a StatusNotifierItem point (logical pixels) to physical space.
pub(super) fn sni_point_to_physical(point: (i32, i32), scale_factor: f64) -> (i32, i32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let convert = |v: i32| {
        (f64::from(v) * scale)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    };
    (convert(point.0), convert(point.1))
}

/// Index of the first rect `(x, y, w, h)` containing `point`.
pub(super) fn rect_index_containing(
    point: (i32, i32),
    rects: &[(i32, i32, u32, u32)],
) -> Option<usize> {
    let (px, py) = point;
    rects.iter().position(|&(x, y, w, h)| {
        let w = i32::try_from(w).unwrap_or(i32::MAX);
        let h = i32::try_from(h).unwrap_or(i32::MAX);
        px >= x && px < x.saturating_add(w) && py >= y && py < y.saturating_add(h)
    })
}
