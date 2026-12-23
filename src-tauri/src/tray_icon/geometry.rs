//! Points, polylines, colours and coverage used to rasterize the icons.

use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) struct Point {
    pub(super) x: f64,
    pub(super) y: f64,
}

impl Point {
    pub(super) const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub(super) fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    pub(super) fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    pub(super) fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    pub(super) fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub(super) fn dist(self, other: Self) -> f64 {
        let d = self.sub(other);
        d.dot(d).sqrt()
    }

    pub(super) fn normalize(self) -> Self {
        let len = self.dot(self).sqrt();
        if len > 1e-12 {
            self.scale(1.0 / len)
        } else {
            Self::new(0.0, 0.0)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Segment {
    pub(super) a: Point,
    pub(super) ab: Point,
    pub(super) len_sq: f64,
    pub(super) len: f64,
}

impl Segment {
    pub(super) fn new(a: Point, b: Point) -> Self {
        let ab = b.sub(a);
        let len_sq = ab.dot(ab);
        Self {
            a,
            ab,
            len_sq,
            len: len_sq.sqrt(),
        }
    }

    pub(super) fn dist_to_point(&self, p: Point) -> f64 {
        if self.len_sq <= 1e-12 {
            return p.dist(self.a);
        }
        let t = (p.sub(self.a).dot(self.ab) / self.len_sq).clamp(0.0, 1.0);
        let proj = self.a.add(self.ab.scale(t));
        p.dist(proj)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RgbaColor {
    pub(super) r: f64,
    pub(super) g: f64,
    pub(super) b: f64,
    pub(super) a: f64,
}

impl RgbaColor {
    pub(super) fn from_rgb_alpha(rgb: (u8, u8, u8), a: f64) -> Self {
        Self {
            r: f64::from(rgb.0) / 255.0,
            g: f64::from(rgb.1) / 255.0,
            b: f64::from(rgb.2) / 255.0,
            a: a.clamp(0.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct PremulPixel {
    pub(super) r: f64,
    pub(super) g: f64,
    pub(super) b: f64,
    pub(super) a: f64,
}

impl PremulPixel {
    pub(super) fn over(&mut self, color: RgbaColor, coverage: f64) {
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

    pub(super) fn add_assign(&mut self, other: Self) {
        self.r += other.r;
        self.g += other.g;
        self.b += other.b;
        self.a += other.a;
    }

    pub(super) fn to_rgba8(self, sample_count: f64) -> [u8; 4] {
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

pub(super) fn sd_pointy_hexagon(p: Point, radius: f64, corner_round: f64) -> f64 {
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

pub(super) fn build_rounded_hexagon(cx: f64, cy: f64, radius: f64, inset: f64) -> Vec<Segment> {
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

pub(super) fn eval_quad_bezier(p0: Point, p1: Point, p2: Point, t: f64) -> Point {
    let inv = 1.0 - t;
    let a = p0.scale(inv * inv);
    let b = p1.scale(2.0 * inv * t);
    let c = p2.scale(t * t);
    a.add(b).add(c)
}

pub(super) fn points_to_segments(points: &[Point]) -> Vec<Segment> {
    let mut segments = Vec::with_capacity(points.len().saturating_sub(1));
    for pair in points.windows(2) {
        let seg = Segment::new(pair[0], pair[1]);
        if seg.len > 1e-9 {
            segments.push(seg);
        }
    }
    segments
}

pub(super) fn polyline_length(segments: &[Segment]) -> f64 {
    segments.iter().map(|s| s.len).sum()
}

pub(super) fn slice_polyline_by_pct(segments: &[Segment], pct: f64) -> Vec<Segment> {
    let total_len = polyline_length(segments);
    let target_len = (pct.clamp(0.0, 100.0) / 100.0) * total_len;
    slice_polyline_range(segments, 0.0, target_len)
}

pub(super) fn slice_polyline_wrapped(
    segments: &[Segment],
    start_pct: f64,
    len_pct: f64,
) -> Vec<Segment> {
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

pub(super) fn slice_polyline_range(segments: &[Segment], start: f64, end: f64) -> Vec<Segment> {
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

pub(super) fn build_dashed_segments(
    segments: &[Segment],
    dash_len: f64,
    gap_len: f64,
) -> Vec<Segment> {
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

pub(super) fn min_segment_dist(segments: &[Segment], p: Point) -> f64 {
    let mut best = f64::INFINITY;
    for seg in segments {
        let d = seg.dist_to_point(p);
        if d < best {
            best = d;
        }
    }
    best
}

pub(super) fn stroke_coverage(dist: f64, half_width: f64) -> f64 {
    signed_distance_coverage(dist - half_width)
}

pub(super) fn signed_distance_coverage(sd: f64) -> f64 {
    if sd <= -FEATHER {
        1.0
    } else if sd >= FEATHER {
        0.0
    } else {
        let t = (FEATHER - sd) / (2.0 * FEATHER);
        t * t * (3.0 - 2.0 * t)
    }
}
