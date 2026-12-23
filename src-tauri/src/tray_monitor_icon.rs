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
pub(crate) fn render_metric_icon_set(metric: &str, percent: Option<f64>) -> Vec<(u32, Vec<u8>)> {
    TRAY_ICON_SIZES
        .iter()
        .copied()
        .map(|size| {
            let mut canvas = Canvas::new(size);
            canvas.draw_glyph(metric);
            canvas.draw_usage_bar(percent);
            (size, canvas.pixels)
        })
        .collect()
}

/// What the pixels of a sensor icon depend on: the usage bar's right edge at each size and
/// its colour. Readings that map to the same edges and colour draw the same picture.
pub(crate) fn metric_image_key(metric: &str, percent: Option<f64>) -> (String, Vec<i32>, [u8; 4]) {
    let Some(percent) = percent.filter(|value| value.is_finite()) else {
        return (metric.to_owned(), Vec::new(), TRACK);
    };
    let fraction = percent.clamp(0.0, 100.0) / 100.0;
    let edges = TRAY_ICON_SIZES
        .iter()
        .map(|&size| (usage_bar_right(fraction) * (f64::from(size) / 22.0)).ceil() as i32)
        .collect();
    (metric.to_owned(), edges, usage_color(fraction))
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

struct Canvas {
    size: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![0; (size * size * 4) as usize],
        }
    }

    fn draw_glyph(&mut self, metric: &str) {
        match metric {
            "cpu" => self.draw_cpu(),
            "ram" => self.draw_ram(),
            "swap" => self.draw_swap(),
            "gpu" => self.draw_gpu(),
            "network" => self.draw_network(),
            "storage" => self.draw_storage(),
            "power" => self.draw_power(),
            _ => self.draw_cpu(),
        }
    }

    fn draw_cpu(&mut self) {
        self.rect(5.0, 3.0, 17.0, 15.5);
        self.rect(8.0, 6.0, 14.0, 12.5);
        for offset in [7.0, 11.0, 15.0] {
            self.stroke(offset, 1.0, offset, 3.0, GOLD);
            self.stroke(offset, 15.5, offset, 17.5, GOLD);
            self.stroke(3.0, offset, 5.0, offset, GOLD);
            self.stroke(17.0, offset, 19.0, offset, GOLD);
        }
    }

    fn draw_ram(&mut self) {
        self.rect(3.0, 5.0, 19.0, 15.5);
        for left in [6.0, 11.0, 16.0] {
            self.rect(left, 8.0, left + 3.0, 12.5);
            self.stroke(left + 1.5, 15.5, left + 1.5, 18.0, GOLD);
        }
    }

    fn draw_swap(&mut self) {
        self.stroke(4.0, 7.0, 18.0, 7.0, GOLD);
        self.stroke(18.0, 7.0, 15.0, 4.0, GOLD);
        self.stroke(18.0, 7.0, 15.0, 10.0, GOLD);
        self.stroke(18.0, 15.0, 4.0, 15.0, GOLD);
        self.stroke(4.0, 15.0, 7.0, 12.0, GOLD);
        self.stroke(4.0, 15.0, 7.0, 18.0, GOLD);
    }

    fn draw_gpu(&mut self) {
        self.rect(3.0, 4.0, 17.0, 16.0);
        self.rect(5.5, 6.5, 14.0, 13.5);
        self.circle(10.0, 10.0, 2.2);
        self.stroke(17.0, 8.0, 19.5, 8.0, GOLD);
        self.stroke(17.0, 12.0, 19.5, 12.0, GOLD);
        self.stroke(6.0, 16.0, 6.0, 18.0, GOLD);
        self.stroke(10.0, 16.0, 10.0, 18.0, GOLD);
        self.stroke(14.0, 16.0, 14.0, 18.0, GOLD);
    }

    fn draw_network(&mut self) {
        self.stroke(11.0, 5.0, 4.0, 15.0, GOLD);
        self.stroke(11.0, 5.0, 18.0, 15.0, GOLD);
        self.stroke(5.0, 16.0, 17.0, 16.0, GOLD);
        self.circle(11.0, 4.0, 2.2);
        self.circle(4.0, 16.0, 2.2);
        self.circle(18.0, 16.0, 2.2);
    }

    fn draw_storage(&mut self) {
        self.rect(4.0, 2.5, 18.0, 18.0);
        self.stroke(7.0, 7.0, 15.0, 7.0, GOLD);
        self.stroke(7.0, 10.0, 15.0, 10.0, GOLD);
        self.circle(8.0, 15.5, 1.0);
    }

    fn draw_power(&mut self) {
        let points = [
            (12.5, 2.0),
            (6.0, 11.0),
            (10.0, 11.0),
            (9.0, 18.0),
            (16.0, 9.0),
            (12.0, 9.0),
            (12.5, 2.0),
        ];
        for pair in points.windows(2) {
            self.stroke(pair[0].0, pair[0].1, pair[1].0, pair[1].1, GOLD);
        }
    }

    fn draw_usage_bar(&mut self, percent: Option<f64>) {
        self.fill_rect(2.0, 19.5, 20.0, 21.0, TRACK);
        let Some(percent) = percent.filter(|value| value.is_finite()) else {
            return;
        };
        let fraction = percent.clamp(0.0, 100.0) / 100.0;
        let right = usage_bar_right(fraction);
        self.fill_rect(2.0, 19.5, right, 21.0, usage_color(fraction));
    }

    fn rect(&mut self, left: f64, top: f64, right: f64, bottom: f64) {
        self.stroke(left, top, right, top, GOLD);
        self.stroke(right, top, right, bottom, GOLD);
        self.stroke(right, bottom, left, bottom, GOLD);
        self.stroke(left, bottom, left, top, GOLD);
    }

    fn circle(&mut self, cx: f64, cy: f64, radius: f64) {
        let mut previous = (cx + radius, cy);
        for step in 1..=20 {
            let angle = std::f64::consts::TAU * f64::from(step) / 20.0;
            let point = (cx + radius * angle.cos(), cy + radius * angle.sin());
            self.stroke(previous.0, previous.1, point.0, point.1, GOLD);
            previous = point;
        }
    }

    fn stroke(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, color: [u8; 4]) {
        let scale = f64::from(self.size) / 22.0;
        let mut x0 = (x0 * scale).round() as i32;
        let mut y0 = (y0 * scale).round() as i32;
        let x1 = (x1 * scale).round() as i32;
        let y1 = (y1 * scale).round() as i32;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            self.disc(x0, y0, 0.65 * scale, OUTLINE);
            self.disc(x0, y0, 0.35 * scale, color);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let twice_error = 2 * error;
            if twice_error >= dy {
                error += dy;
                x0 += sx;
            }
            if twice_error <= dx {
                error += dx;
                y0 += sy;
            }
        }
    }

    fn fill_rect(&mut self, left: f64, top: f64, right: f64, bottom: f64, color: [u8; 4]) {
        let scale = f64::from(self.size) / 22.0;
        let left = (left * scale).floor() as i32;
        let top = (top * scale).floor() as i32;
        let right = (right * scale).ceil() as i32;
        let bottom = (bottom * scale).ceil() as i32;
        for y in top..bottom {
            for x in left..right {
                self.set_pixel(x, y, color);
            }
        }
    }

    fn disc(&mut self, cx: i32, cy: i32, radius: f64, color: [u8; 4]) {
        let radius = radius.ceil() as i32;
        for y in -radius..=radius {
            for x in -radius..=radius {
                if f64::from(x * x + y * y) <= (radius as f64).powi(2) {
                    self.set_pixel(cx + x, cy + y, color);
                }
            }
        }
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.size as i32 || y >= self.size as i32 {
            return;
        }
        let index = ((y as u32 * self.size + x as u32) * 4) as usize;
        self.pixels[index..index + 4].copy_from_slice(&color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_that_paint_the_same_bar_share_a_picture() {
        let key = |percent| metric_image_key("cpu", Some(percent));
        assert_eq!(key(52.0), key(52.01));
        assert_ne!(key(50.0), key(60.0));
        assert_ne!(key(74.99), key(75.0));
        assert_ne!(metric_image_key("cpu", None), key(0.0));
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

    #[test]
    fn equal_keys_mean_equal_pixels() {
        assert_eq!(
            render_metric_icon_set("ram", Some(52.0)),
            render_metric_icon_set("ram", Some(52.01))
        );
    }
}
