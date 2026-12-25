//! Small, theme-resilient sensor glyphs for the Linux StatusNotifier tray.

use crate::{
    native_text::{Language, Text},
    system_monitor::SystemMetricsSnapshot,
    tray_icon::TRAY_ICON_SIZES,
};

const GOLD: [u8; 4] = [234, 193, 123, 255];
const OUTLINE: [u8; 4] = [56, 47, 34, 255];
const TRACK: [u8; 4] = [125, 116, 98, 255];
const GREEN: [u8; 4] = [172, 218, 181, 255];
const ORANGE: [u8; 4] = [249, 115, 22, 255];
const RED: [u8; 4] = [239, 68, 68, 255];

/// Renders one sensor-specific icon per supported StatusNotifier pixmap size.
///
/// Each pixmap is `height` pixels tall and wide enough for the glyph plus, when
/// `value` is non-empty, the compact reading drawn to its right in the usage colour.
pub(crate) fn render_metric_icon_set(
    metric: &str,
    percent: Option<f64>,
    value: &str,
) -> Vec<((u32, u32), Vec<u8>)> {
    let logical_width = if value.is_empty() {
        LOGICAL
    } else {
        VALUE_GAP_X + text_width(value) + 2.0
    };
    let color = value_color(percent, value);
    TRAY_ICON_SIZES
        .iter()
        .copied()
        .map(|size| {
            let mut canvas = Canvas::new(size, logical_width);
            canvas.draw_glyph(metric);
            canvas.draw_usage_bar(percent);
            if !value.is_empty() {
                canvas.draw_text(VALUE_GAP_X, 6.0, value, color);
            }
            let dims = canvas.dims();
            (dims, canvas.finish())
        })
        .collect()
}

/// Colour of the value text: the usage scale, or gold when there is no percentage.
fn value_color(percent: Option<f64>, value: &str) -> [u8; 4] {
    match percent.filter(|value| value.is_finite()) {
        Some(percent) => usage_color(percent.clamp(0.0, 100.0) / 100.0),
        None if value.is_empty() => TRACK,
        None => GOLD,
    }
}

/// Compact reading shown beside the glyph, or `None` while the sensor has no data.
pub(crate) fn metric_value(metric: &str, snapshot: &SystemMetricsSnapshot) -> Option<String> {
    match metric {
        "cpu" => snapshot
            .cpu
            .as_ref()
            .and_then(|v| v.usage_percent)
            .filter(|v| v.is_finite())
            .map(format_percent),
        "ram" => snapshot
            .ram
            .as_ref()
            .map(|v| v.usage_percent)
            .filter(|v| v.is_finite())
            .map(format_percent),
        "swap" => snapshot
            .swap
            .as_ref()
            .map(|v| v.usage_percent)
            .filter(|v| v.is_finite())
            .map(format_percent),
        "storage" => snapshot
            .storage
            .as_ref()
            .map(|v| v.usage_percent)
            .filter(|v| v.is_finite())
            .map(format_percent),
        "gpu" => snapshot
            .gpu
            .as_ref()
            .and_then(|v| v.usage_percent)
            .filter(|v| v.is_finite())
            .map(format_percent)
            .or_else(|| {
                snapshot
                    .gpu
                    .as_ref()
                    .and_then(|v| v.temperature_celsius)
                    .filter(|v| v.is_finite())
                    .map(|v| format!("{:.0}C", v.clamp(0.0, 999.0)))
            }),
        "network" => {
            let network = snapshot.network.as_ref()?;
            let total = match (network.rx_bytes_per_sec, network.tx_bytes_per_sec) {
                (Some(rx), Some(tx)) => rx + tx,
                (Some(rx), None) => rx,
                (None, Some(tx)) => tx,
                (None, None) => return None,
            };
            Some(format_rate_short(total))
        }
        "power" => snapshot
            .power
            .as_ref()
            .filter(|v| !v.sources.is_empty())
            .filter(|v| v.total_watts.is_finite())
            .map(|v| format!("{:.0}W", v.total_watts.clamp(0.0, 9999.0))),
        _ => None,
    }
}

fn format_rate_short(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec < 0.0 {
        return "0".to_owned();
    }
    // Clamp absurd readings so the baked-in text can never blow up the pixmap width.
    let value = bytes_per_sec.min(999_950_000_000.0);
    if value >= 999_500_000.0 {
        trim_tenths(format!("{:.1}G", value / 1_000_000_000.0))
    } else if value >= 999_500.0 {
        trim_tenths(format!("{:.1}M", value / 1_000_000.0))
    } else if value >= 1_000.0 {
        format!("{:.0}K", value / 1_000.0)
    } else {
        format!("{value:.0}")
    }
}

/// Drops a trailing `.0` before a unit suffix (`2.0M` renders as `2M`).
fn trim_tenths(text: String) -> String {
    text.replace(".0G", "G").replace(".0M", "M")
}

/// What the pixels of a sensor icon depend on: the reading text, the usage bar's right
/// edge at each size and the usage colour. Readings that map to the same text, edges and
/// colour draw the same picture.
pub(crate) fn metric_image_key(
    metric: &str,
    percent: Option<f64>,
    value: &str,
) -> (String, Vec<i32>, [u8; 4]) {
    let color = value_color(percent, value);
    let edges = match percent.filter(|value| value.is_finite()) {
        Some(percent) => {
            let fraction = percent.clamp(0.0, 100.0) / 100.0;
            TRAY_ICON_SIZES
                .iter()
                .map(|&size| (usage_bar_right(fraction) * (f64::from(size) / 22.0)).ceil() as i32)
                .collect()
        }
        None => Vec::new(),
    };
    (format!("{metric}|{value}"), edges, color)
}

fn usage_bar_right(fraction: f64) -> f64 {
    2.0 + 18.0 * fraction
}

fn usage_color(fraction: f64) -> [u8; 4] {
    if fraction >= 0.9 {
        RED
    } else if fraction >= 0.75 {
        ORANGE
    } else if fraction >= 0.4 {
        GOLD
    } else {
        GREEN
    }
}

/// Formats a concise tooltip title and reading for a system-monitor sensor.
pub(crate) fn metric_tooltip(
    metric: &str,
    snapshot: &SystemMetricsSnapshot,
    language: Language,
) -> String {
    let label = metric_label(metric, language);
    let unavailable = || Text::Unavailable.in_language(language).to_owned();
    let value = match metric {
        "cpu" => snapshot
            .cpu
            .as_ref()
            .and_then(|v| v.usage_percent)
            .map(format_percent)
            .unwrap_or_else(unavailable),
        "ram" => snapshot
            .ram
            .as_ref()
            .map(|v| format_percent(v.usage_percent))
            .unwrap_or_else(unavailable),
        "swap" => snapshot
            .swap
            .as_ref()
            .map(|v| format_percent(v.usage_percent))
            .unwrap_or_else(unavailable),
        "gpu" => snapshot
            .gpu
            .as_ref()
            .and_then(|v| v.usage_percent)
            .map(format_percent)
            .or_else(|| {
                snapshot
                    .gpu
                    .as_ref()
                    .and_then(|v| v.temperature_celsius)
                    .map(|v| format!("{v:.0}°C"))
            })
            .unwrap_or_else(unavailable),
        "network" => snapshot
            .network
            .as_ref()
            .map(|v| {
                format!(
                    "↓{} ↑{}",
                    format_rate(v.rx_bytes_per_sec),
                    format_rate(v.tx_bytes_per_sec)
                )
            })
            .unwrap_or_else(unavailable),
        "storage" => snapshot
            .storage
            .as_ref()
            .map(|v| format_percent(v.usage_percent))
            .unwrap_or_else(unavailable),
        "power" => snapshot
            .power
            .as_ref()
            .filter(|v| !v.sources.is_empty())
            .filter(|v| v.total_watts.is_finite())
            .map(|v| format_watts(v.total_watts))
            .unwrap_or_else(unavailable),
        _ => unavailable(),
    };
    format!("Agents Manager — {label}: {value}")
}

fn metric_label(metric: &str, language: Language) -> &'static str {
    match metric {
        "cpu" => "CPU",
        "ram" => "RAM",
        "swap" => "Swap",
        "gpu" => "GPU",
        "network" => Text::Network.in_language(language),
        "storage" => Text::Storage.in_language(language),
        "power" => Text::Power.in_language(language),
        _ => Text::SystemMonitor.in_language(language),
    }
}

pub(crate) fn metric_percent(metric: &str, snapshot: &SystemMetricsSnapshot) -> Option<f64> {
    match metric {
        "cpu" => snapshot.cpu.as_ref()?.usage_percent,
        "ram" => Some(snapshot.ram.as_ref()?.usage_percent),
        "swap" => Some(snapshot.swap.as_ref()?.usage_percent),
        "gpu" => snapshot.gpu.as_ref()?.usage_percent,
        "storage" => Some(snapshot.storage.as_ref()?.usage_percent),
        _ => None,
    }
}

fn format_percent(value: f64) -> String {
    format!("{:.0}%", value.clamp(0.0, 100.0))
}

fn format_rate(value: Option<f64>) -> String {
    let Some(value) = value.filter(|v| v.is_finite() && *v >= 0.0) else {
        return "—".to_owned();
    };
    let units = ["B/s", "KiB/s", "MiB/s", "GiB/s"];
    let mut scaled = value;
    let mut unit = 0;
    while scaled >= 1024.0 && unit < units.len() - 1 {
        scaled /= 1024.0;
        unit += 1;
    }
    format!("{scaled:.1} {}", units[unit])
}

fn format_watts(value: f64) -> String {
    if value.abs() >= 1000.0 {
        format!("{:.1} kW", value / 1000.0)
    } else {
        format!("{value:.1} W")
    }
}

/// Logical width of `value` in the pixel font (2-unit pixels, 1 tracking unit between
/// characters). `M` and `W` get a 5-wide cell: at 3 wide they collapse into `H`.
fn text_width(value: &str) -> f64 {
    value
        .chars()
        .map(|ch| f64::from(glyph_width(ch)) * FONT_PX + FONT_PX)
        .sum::<f64>()
        .max(0.0)
        - if value.is_empty() { 0.0 } else { FONT_PX }
}

fn glyph_width(ch: char) -> u32 {
    match ch {
        'M' | 'W' => 5,
        _ => 3,
    }
}

fn glyph_pattern(ch: char) -> [u8; 5] {
    match ch {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '%' => [0b101, 0b001, 0b010, 0b100, 0b101],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        'W' => [0b10001, 0b10001, 0b10101, 0b10101, 0b01010],
        'M' => [0b10001, 0b11011, 0b10101, 0b10001, 0b10001],
        'K' => [0b101, 0b110, 0b100, 0b110, 0b101],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        _ => [0b000, 0b000, 0b000, 0b000, 0b000],
    }
}

/// Subpixels per final pixel edge when rasterizing.
const SUPERSAMPLE: u32 = 4;
const LOGICAL: f64 = 22.0;
const CORE_RADIUS: f64 = 0.72;
const OUTLINE_RADIUS: f64 = 1.05;
/// Logical units per pixel of the 3x5 value font.
const FONT_PX: f64 = 2.0;
/// Logical x where the value text starts (glyph box is 0..22).
const VALUE_GAP_X: f64 = 24.0;

mod canvas;

use canvas::Canvas;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_that_paint_the_same_bar_share_a_picture() {
        let key = |percent| metric_image_key("cpu", Some(percent), &format_percent(percent));
        assert_eq!(key(52.0), key(52.01));
        assert_ne!(key(50.0), key(60.0));
        assert_ne!(key(74.99), key(75.0));
        assert_ne!(metric_image_key("cpu", None, ""), key(0.0));
    }

    #[test]
    fn the_tooltip_follows_the_language() {
        let snapshot = SystemMetricsSnapshot::default();
        assert_eq!(
            metric_tooltip("storage", &snapshot, Language::En),
            "Agents Manager — Storage: Unavailable"
        );
        assert_eq!(
            metric_tooltip("storage", &snapshot, Language::PtBr),
            "Agents Manager — Armazenamento: Indisponível"
        );
    }

    fn icon_22(set: &[((u32, u32), Vec<u8>)]) -> &((u32, u32), Vec<u8>) {
        set.iter()
            .find(|((_, height), _)| *height == 22)
            .unwrap_or_else(|| panic!("22px icon missing"))
    }

    #[test]
    fn small_icons_keep_transparent_glyph_interiors() {
        let set = render_metric_icon_set("cpu", Some(50.0), "50%");
        let ((width, _), pixels) = icon_22(&set);
        let alpha = |x: usize, y: usize| pixels[(y * *width as usize + x) * 4 + 3];
        // Between the CPU outline (x=4) and the filled core (x=9): must stay clear.
        assert_eq!(alpha(7, 9), 0);
        // The filled core itself is opaque.
        assert_eq!(alpha(11, 10), 255);
    }

    #[test]
    fn small_icons_are_strokes_not_blobs() {
        for metric in ["cpu", "ram", "swap", "gpu", "network", "storage", "power"] {
            let set = render_metric_icon_set(metric, Some(50.0), "50%");
            let ((width, height), pixels) = icon_22(&set);
            // Coverage measured over the glyph box only; the value text lives right of it.
            let covered = (0..*height)
                .flat_map(|y| (0..22_u32).map(move |x| (x, y)))
                .filter(|&(x, y)| pixels[(y as usize * *width as usize + x as usize) * 4 + 3] > 128)
                .count();
            let fraction = covered as f64 / f64::from(22 * height);
            assert!(
                (0.03..0.40).contains(&fraction),
                "{metric} covers {fraction:.2} of the 22px canvas"
            );
        }
    }

    #[test]
    fn value_text_sits_right_of_the_glyph_in_the_usage_colour() {
        let set = render_metric_icon_set("cpu", Some(85.0), "85%");
        let ((width, height), pixels) = icon_22(&set);
        assert!(*width > 22, "value widens the pixmap");
        let orange_text = (0..*height).any(|y| {
            (24..*width).any(|x| {
                let i = (y as usize * *width as usize + x as usize) * 4;
                let (r, g, b, a) = (pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]);
                a == 255 && r > 200 && (80..=170).contains(&g) && b < 80
            })
        });
        assert!(
            orange_text,
            "85% text should render in the orange usage band"
        );
    }

    #[test]
    fn missing_value_keeps_the_square_glyph_only_icon() {
        let set = render_metric_icon_set("cpu", None, "");
        let ((width, height), _) = icon_22(&set);
        assert_eq!((*width, *height), (22, 22));
    }

    #[test]
    fn non_finite_readings_have_no_value_text() {
        use crate::system_monitor::{CpuMetrics, MemoryMetrics};
        let snapshot = SystemMetricsSnapshot {
            cpu: Some(CpuMetrics {
                usage_percent: Some(f64::NAN),
                core_count: 0,
                load_avg_1m: None,
                load_avg_5m: None,
                load_avg_15m: None,
            }),
            ram: Some(MemoryMetrics {
                used_bytes: 0.0,
                total_bytes: 0.0,
                usage_percent: f64::INFINITY,
            }),
            ..SystemMetricsSnapshot::default()
        };
        assert_eq!(metric_value("cpu", &snapshot), None);
        assert_eq!(metric_value("ram", &snapshot), None);
        assert_eq!(metric_value("swap", &snapshot), None);
    }

    #[test]
    fn rate_text_is_bounded_and_trimmed() {
        assert_eq!(format_rate_short(0.0), "0");
        assert_eq!(format_rate_short(850.0), "850");
        assert_eq!(format_rate_short(340_000.0), "340K");
        assert_eq!(format_rate_short(999_500.0), "1M");
        assert_eq!(format_rate_short(1_200_000.0), "1.2M");
        assert_eq!(format_rate_short(2_000_000.0), "2M");
        assert_eq!(format_rate_short(3_000_000_000.0), "3G");
        assert_eq!(format_rate_short(f64::NAN), "0");
        assert!(format_rate_short(1e18).len() <= 6);
    }

    #[test]
    fn equal_keys_mean_equal_pixels() {
        assert_eq!(
            render_metric_icon_set("ram", Some(52.0), "52%"),
            render_metric_icon_set("ram", Some(52.01), "52%")
        );
    }
}
