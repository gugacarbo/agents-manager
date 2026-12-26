//! Supersampled rasterizer and sensor glyphs for the monitor tray icons.

use super::{
    CORE_RADIUS, FONT_PX, GOLD, LOGICAL, OUTLINE, OUTLINE_RADIUS, SUPERSAMPLE, TRACK,
    glyph_pattern, glyph_width, usage_bar_right, usage_color,
};

/// Rasterizer working in logical coordinates (22 units tall) over a supersampled buffer. over a supersampled buffer.
///
/// Drawing straight onto the 22px pixmap made every stroke a 3px cross: the disc
/// radii collapsed to 1px each, swallowing the outline and filling glyph interiors.
/// Supersampling by 4 and box-downsampling keeps strokes proportionate and soft.
pub(super) struct Canvas {
    /// Final pixmap width in pixels.
    width: u32,
    /// Final pixmap height in pixels.
    height: u32,
    /// Logical layout width the glyph/text coordinates were authored against.
    logical_width: f64,
    hi_width: u32,
    hi_height: u32,
    hi_pixels: Vec<u8>,
}

impl Canvas {
    pub(super) fn new(height: u32, logical_width: f64) -> Self {
        let width = (logical_width * f64::from(height) / LOGICAL).round() as u32;
        let hi_width = width * SUPERSAMPLE;
        let hi_height = height * SUPERSAMPLE;
        Self {
            width,
            height,
            logical_width,
            hi_width,
            hi_height,
            hi_pixels: vec![0; (hi_width * hi_height * 4) as usize],
        }
    }

    pub(super) fn dims(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(super) fn finish(self) -> Vec<u8> {
        let width = self.width as usize;
        let height = self.height as usize;
        let ss = SUPERSAMPLE as usize;
        let hi_width = self.hi_width as usize;
        let mut out = vec![0_u8; width * height * 4];
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0_u32; 4];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let i = ((y * ss + sy) * hi_width + (x * ss + sx)) * 4;
                        for (c, channel) in sum.iter_mut().enumerate() {
                            *channel += u32::from(self.hi_pixels[i + c]);
                        }
                    }
                }
                let n = (ss * ss) as u32;
                let o = (y * width + x) * 4;
                for c in 0..4 {
                    out[o + c] = ((sum[c] + n / 2) / n) as u8;
                }
            }
        }
        out
    }

    fn scale_x(&self) -> f64 {
        f64::from(self.hi_width) / self.logical_width
    }

    fn scale_y(&self) -> f64 {
        f64::from(self.hi_height) / LOGICAL
    }

    fn hi_scale(&self) -> f64 {
        self.scale_y()
    }

    /// Draws the compact reading with a dark halo pass so it stays legible on light panels.
    pub(super) fn draw_text(&mut self, x: f64, y: f64, value: &str, color: [u8; 4]) {
        self.draw_text_pass(x, y, value, OUTLINE, 0.45);
        self.draw_text_pass(x, y, value, color, 0.0);
    }

    fn draw_text_pass(&mut self, x: f64, y: f64, value: &str, color: [u8; 4], expand: f64) {
        let mut origin_x = x;
        for ch in value.chars() {
            let width = glyph_width(ch);
            let pattern = glyph_pattern(ch);
            for (row, bits) in pattern.iter().enumerate() {
                for col in 0..width {
                    if bits & (1 << (width - 1 - col)) != 0 {
                        let left = origin_x + f64::from(col) * FONT_PX - expand;
                        let top = y + row as f64 * FONT_PX - expand;
                        self.fill_rect(
                            left,
                            top,
                            left + FONT_PX + expand * 2.0,
                            top + FONT_PX + expand * 2.0,
                            color,
                        );
                    }
                }
            }
            origin_x += f64::from(width) * FONT_PX + FONT_PX;
        }
    }

    pub(super) fn draw_glyph(&mut self, metric: &str) {
        match metric {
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
        self.rect(4.0, 4.0, 18.0, 16.0);
        self.fill_rect(9.0, 8.0, 13.0, 12.0, GOLD);
        // Top/bottom pins only: side pins scallop into a gear at tray size.
        for offset in [7.0, 11.0, 15.0] {
            self.stroke(offset, 2.0, offset, 4.0, GOLD);
            self.stroke(offset, 16.0, offset, 18.0, GOLD);
        }
    }

    fn draw_ram(&mut self) {
        self.rect(2.5, 6.0, 19.5, 14.0);
        for left in [4.5, 9.5, 14.5] {
            self.fill_rect(left, 9.0, left + 2.5, 12.0, GOLD);
            self.stroke(left + 1.25, 14.0, left + 1.25, 17.5, GOLD);
        }
    }

    fn draw_swap(&mut self) {
        self.stroke(4.0, 7.0, 18.0, 7.0, GOLD);
        self.stroke(18.0, 7.0, 15.0, 3.5, GOLD);
        self.stroke(18.0, 7.0, 15.0, 10.5, GOLD);
        self.stroke(18.0, 15.0, 4.0, 15.0, GOLD);
        self.stroke(4.0, 15.0, 7.0, 11.5, GOLD);
        self.stroke(4.0, 15.0, 7.0, 18.5, GOLD);
    }

    fn draw_gpu(&mut self) {
        self.rect(3.0, 5.0, 16.0, 15.0);
        self.circle(9.5, 10.0, 3.0);
        self.dot(9.5, 10.0, 0.9, GOLD);
        self.stroke(16.0, 8.0, 19.5, 8.0, GOLD);
        self.stroke(16.0, 12.0, 19.5, 12.0, GOLD);
    }

    fn draw_network(&mut self) {
        // Bidirectional vertical arrows: the node triangle read as a warning sign at tray size.
        self.stroke(8.0, 4.0, 8.0, 15.0, GOLD);
        self.stroke(8.0, 18.0, 4.5, 14.5, GOLD);
        self.stroke(8.0, 18.0, 11.5, 14.5, GOLD);
        self.stroke(14.0, 18.0, 14.0, 7.0, GOLD);
        self.stroke(14.0, 4.0, 10.5, 7.5, GOLD);
        self.stroke(14.0, 4.0, 17.5, 7.5, GOLD);
    }

    fn draw_storage(&mut self) {
        self.rect(4.0, 2.5, 18.0, 18.0);
        self.stroke(7.0, 7.0, 15.0, 7.0, GOLD);
        self.stroke(7.0, 10.5, 15.0, 10.5, GOLD);
        self.dot(8.0, 15.0, 1.2, GOLD);
    }

    fn draw_power(&mut self) {
        let points = [
            (12.5, 2.0),
            (6.0, 11.0),
            (10.0, 11.0),
            (9.0, 18.5),
            (16.0, 9.0),
            (12.0, 9.0),
            (12.5, 2.0),
        ];
        for pair in points.windows(2) {
            self.stroke(pair[0].0, pair[0].1, pair[1].0, pair[1].1, GOLD);
        }
    }

    pub(super) fn draw_usage_bar(&mut self, percent: Option<f64>) {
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
        for step in 1..=24 {
            let angle = std::f64::consts::TAU * f64::from(step) / 24.0;
            let point = (cx + radius * angle.cos(), cy + radius * angle.sin());
            self.stroke(previous.0, previous.1, point.0, point.1, GOLD);
            previous = point;
        }
    }

    fn dot(&mut self, cx: f64, cy: f64, radius: f64, color: [u8; 4]) {
        self.disc(
            (cx * self.scale_x()).round() as i32,
            (cy * self.scale_y()).round() as i32,
            radius * self.scale_y(),
            color,
        );
    }

    fn stroke(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, color: [u8; 4]) {
        let scale = self.hi_scale();
        let mut x0 = (x0 * self.scale_x()).round() as i32;
        let mut y0 = (y0 * scale).round() as i32;
        let x1 = (x1 * self.scale_x()).round() as i32;
        let y1 = (y1 * scale).round() as i32;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        // Two passes: paint every outline disc before any core disc, otherwise a
        // later step's wider outline disc covers earlier steps' cores and the
        // stroke renders mostly in the outline colour.
        let mut points = Vec::new();
        let mut error = dx + dy;
        loop {
            points.push((x0, y0));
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
        for &(px, py) in &points {
            self.disc(px, py, OUTLINE_RADIUS * scale, OUTLINE);
        }
        for &(px, py) in &points {
            self.disc(px, py, CORE_RADIUS * scale, color);
        }
    }

    fn fill_rect(&mut self, left: f64, top: f64, right: f64, bottom: f64, color: [u8; 4]) {
        let left = (left * self.scale_x()).floor() as i32;
        let top = (top * self.scale_y()).floor() as i32;
        let right = (right * self.scale_x()).ceil() as i32;
        let bottom = (bottom * self.scale_y()).ceil() as i32;
        for y in top..bottom {
            for x in left..right {
                self.set_pixel(x, y, color);
            }
        }
    }

    fn disc(&mut self, cx: i32, cy: i32, radius: f64, color: [u8; 4]) {
        let extent = radius.ceil() as i32;
        for y in -extent..=extent {
            for x in -extent..=extent {
                let dist_sq = f64::from(x * x + y * y);
                if dist_sq <= radius * radius {
                    self.set_pixel(cx + x, cy + y, color);
                }
            }
        }
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.hi_width as i32 || y >= self.hi_height as i32 {
            return;
        }
        let index = ((y as u32 * self.hi_width + x as u32) * 4) as usize;
        self.hi_pixels[index..index + 4].copy_from_slice(&color);
    }
}
