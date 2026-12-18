//! Device-space coverage for curved edges, rings and joined strokes.
use resvg::tiny_skia as sk;
use std::{vec, vec::Vec};
type Point = [f32; 2];

/// Signed distances are in physical pixels. Resolve the two sides of
/// a stroke independently, retaining fractional coverage until blending.
#[inline]
pub(super) fn edge(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

#[inline]
pub(super) fn band(outer: f32, inner: f32) -> f32 {
    (edge(outer) - edge(inner)).max(0.)
}

/// Scale all corners together when adjacent radii overlap.
pub(super) fn normalize_corners([l, t, r, b]: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    let [tl, tr, br, bl] = c;
    let mut f = 1.0_f32;
    for (span, sum) in [
        (r - l, (tl + tr).max(bl + br)),
        (b - t, (tl + bl).max(tr + br)),
    ] {
        if sum > span && sum > 0. {
            f = f.min(span / sum);
        }
    }
    c.map(|v| v * f.max(0.))
}

pub(super) fn distance_edges(edges: [f32; 4], radii: [f32; 4], x: f32, y: f32) -> f32 {
    let [l, t, r, d] = edges;
    if radii != [radii[0]; 4] {
        // A corner can cross either midline. Test its own tangent square.
        let mut dist = (l - x).max(x - r).max(t - y).max(y - d);
        for (rad, (u, v)) in normalize_corners(edges, radii).into_iter().zip([
            (x - l, y - t),
            (r - x, y - t),
            (r - x, d - y),
            (x - l, d - y),
        ]) {
            if u < rad && v < rad {
                dist = dist.max(((rad - u).powi(2) + (rad - v).powi(2)).sqrt() - rad);
            }
        }
        return dist;
    }
    let (w, h) = ((r - l) * 0.5, (d - t) * 0.5);
    let radius = radii[0].min(w).min(h);
    let (x, y) = (x - l - w, y - t - h);
    let (a, b) = (x.abs() - w + radius, y.abs() - h + radius);
    a.max(b).min(0.) + (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() - radius
}

// Project a square pixel onto the normal of an asymmetric rounded path.
pub(super) fn path_cover(edges: [f32; 4], radii: [f32; 4], x: f32, y: f32, d: f32) -> f32 {
    if d.abs() < 0.71 && radii != [radii[0]; 4] {
        let [l, t, r, b] = edges;
        for (rad, (u, v)) in radii.into_iter().zip([
            (x - l, y - t),
            (r - x, y - t),
            (r - x, b - y),
            (x - l, b - y),
        ]) {
            if u < rad && v < rad && rad + d > 0. {
                return edge(d * (rad + d) / (2. * rad - u - v));
            }
        }
    }
    edge(d)
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn offset(a: Point, b: Point, t: f32) -> Point {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}
fn cross(a: Point, b: Point) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn normal(a: Point, b: Point) -> Option<Point> {
    let [x, y] = sub(b, a);
    let len = x.hypot(y);
    (len > 0.).then(|| [-y / len, x / len])
}
/// Source-over for neutral layers. Store the premultiplied complement
/// (alpha - gray), so independent rounding of coverage and opacity
/// preserves the contribution of light colors over transparent pixels.
pub(super) fn gray_layers(layers: &[(u8, u8, f32)]) -> sk::PremultipliedColorU8 {
    let (mut alpha, mut dark) = (0u32, 0u32);
    for &(gray, opacity, coverage) in layers {
        let color = (u32::from(gray) * u32::from(opacity) + 127) / 255;
        let quantize = |v: u32| (v as f32 * coverage).round_ties_even() as u32;
        let a = quantize(opacity.into());
        let over = |v: u32| (v * (255 - a) + 127) / 255;
        dark = a - quantize(color) + over(dark);
        alpha = a + over(alpha);
    }
    let gray = (alpha - dark) as u8;
    sk::PremultipliedColorU8::from_rgba(gray, gray, gray, alpha as u8).unwrap()
}

// Scan a non-zero winding polygon as horizontal trapezoids. Use the
// subpixel conventions of Skia's CPU analytic rasterizer (SkAnalyticEdge
// and SkScan_AAAPath). Coordinates below are physical pixels.
#[derive(Clone, Copy)]
struct Line {
    start: Point,
    end_y: f32,
    slope: f32,
    inverse: f32,
    winding: i32,
}

fn ratio(a: i64, b: i64) -> f32 {
    // 26.6 deltas, 16.16 result. Short edges use a fixed-point reciprocal.
    // Integer slopes are exactly representable. Preserve aligned
    // endpoints instead of losing a bit to the reciprocal approximation.
    let fixed = if a % b == 0 {
        (a / b) << 16
    } else if (8..1024).contains(&b.abs()) && a.abs() < 4096 {
        (a * ((1 << 22) / b)) >> 6
    } else {
        (a << 16) / b
    };
    fixed as f32 / 65536.
}
impl Line {
    fn new(mut a: Point, mut b: Point) -> Option<Self> {
        let winding = if a[1] > b[1] {
            std::mem::swap(&mut a, &mut b);
            -1
        } else {
            1
        };
        let dy = ((b[1] - a[1]) * 64.) as i64;
        if dy == 0 {
            return None;
        }
        let dx = ((b[0] - a[0]) * 64.).floor() as i64;
        Some(Self {
            start: a,
            end_y: b[1],
            slope: ratio(dx, dy),
            inverse: if dx == 0 { 0. } else { ratio(dy, dx).abs() },
            winding,
        })
    }
    fn x(&self, y: f32) -> f32 {
        self.start[0] + (y - self.start[1]) * self.slope
    }
}

// Coverage to the right of a left edge, or left of a right edge.
// A boundary crossing two columns produces complementary triangles.
// Quantize the triangle legs before multiplying, not just the final area.
fn wedge([l, r]: Point, inv: f32, x: f32, full: i32, right: bool, overlap: bool) -> i32 {
    let v = if x >= r {
        full
    } else if x + 1. <= l {
        0
    } else {
        let first = x + 1. - l;
        let last = r - x;
        let triangle = |base: f32| {
            let q = (base * 32.) as i64;
            ((q * q * (inv * 32.) as i64) >> 8) as i32
        };
        match (r.ceil() - l.floor()) as i32 {
            1 => {
                let dx = (l - x + r - x) * 0.5;
                let extent = if right { dx } else { 1. - dx };
                // When both boundary wedges touch the same column, remove
                // each excluded area from the full mask before accumulation.
                if overlap {
                    return full - ((((1. - extent) * 256.) as i32 * full) >> 8);
                }
                return ((extent * 256.) as i32 * if full == 255 { 256 } else { full }) >> 8;
            }
            2 => {
                if first <= 1. {
                    triangle(first)
                } else {
                    full - triangle(last)
                }
            }
            _ if first <= 1. => (128. * first * first * inv) as i32,
            _ if last <= 1. => full - (128. * last * last * inv) as i32,
            _ => ((first - 0.5) * inv * 256.) as i32,
        }
    }
    .clamp(0, full);
    if right { full - v } else { v }
}

fn span(row: &mut [u8], left: Line, right: Line, y: f32, h: f32) {
    let (a, c) = (left.x(y), right.x(y));
    let (mut b, mut d) = (left.x(y + h), right.x(y + h));
    if b > d {
        // Collapse a crossing inside the last subrow to a shared endpoint.
        b = (a.min(b).max(c.min(d)) + a.max(b).min(c.max(d))) * 0.5;
        d = b;
    }
    let lo = a.min(b).floor();
    let hi = c.max(d).ceil();
    let full = ((h * 256.) as i32).min(255);
    let overlap = a.max(b).ceil() > c.min(d).floor();
    let end = (hi as usize).min(row.len());
    for (i, pixel) in row[..end].iter_mut().enumerate().skip(lo as usize) {
        let x = i as f32;
        let alpha = if hi - lo == 1. {
            (((c - a + d - b) * 128.) as i32 * full) >> 8
        } else {
            wedge([a.min(b), a.max(b)], left.inverse, x, full, false, overlap)
                + wedge([c.min(d), c.max(d)], right.inverse, x, full, true, overlap)
                - full
        };
        *pixel = pixel.saturating_add(alpha.clamp(0, full) as u8);
    }
}

fn fill_polygon(map: &mut sk::Pixmap, path: &[Point], ink: u32) {
    let snap = |[x, y]: Point| [(x * 256.).floor() / 256., (y * 4. + 0.5).floor() / 4.];
    let lines: Vec<_> = path
        .iter()
        .zip(path.iter().cycle().skip(1))
        .filter_map(|(&a, &b)| Line::new(snap(a), snap(b)))
        .collect();
    let mut active = Vec::with_capacity(lines.len());
    let stride = map.width() as usize;
    let mut row = vec![0u8; stride];
    let top = lines.iter().map(|l| l.start[1] as usize).min().unwrap_or(0);
    let bottom = lines
        .iter()
        .map(|l| l.end_y.ceil() as usize)
        .max()
        .unwrap_or(0)
        .min(map.height() as usize);
    for j in top..bottom {
        row.fill(0);
        let mut y = j as f32;
        while y < (j + 1) as f32 {
            active.clear();
            let mut h = (j + 1) as f32 - y;
            for &line in &lines {
                if line.start[1] > y {
                    h = h.min(line.start[1] - y);
                } else if line.end_y > y {
                    active.push(line);
                    h = h.min(line.end_y - y);
                }
            }
            active.sort_unstable_by(|a, b| {
                a.x(y).total_cmp(&b.x(y)).then(a.slope.total_cmp(&b.slope))
            });
            if h == 0.75 || active.windows(2).any(|p| p[0].x(y + 1.) > p[1].x(y + 1.)) {
                h = 0.25;
            }
            let mut winding = 0;
            let mut start = None;
            for &line in &active {
                if winding == 0 {
                    start = Some(line);
                }
                winding += line.winding;
                if winding == 0
                    && let Some(left) = start.take()
                {
                    span(&mut row, left, line, y, h);
                }
            }
            y += h;
        }
        for (dst, &alpha) in map.pixels_mut()[j * stride..(j + 1) * stride]
            .iter_mut()
            .zip(&row)
        {
            if alpha == 0 {
                continue;
            }
            // Source-over on premultiplied channels, one rounding per channel.
            let a = u32::from(alpha);
            let mix =
                |d: u8, s: u8| ((u32::from(d) * (255 - a) + u32::from(s) * a + 127) / 255) as u8;
            let [_, r, g, b] = ink.to_be_bytes();
            *dst = sk::PremultipliedColorU8::from_rgba(
                mix(dst.red(), r),
                mix(dst.green(), g),
                mix(dst.blue(), b),
                mix(dst.alpha(), 255),
            )
            .unwrap();
        }
    }
}

pub(super) fn stroke_join(
    map: &mut sk::Pixmap,
    origin: Point,
    p: [Point; 3],
    width: f32,
    ink: u32,
) -> Option<()> {
    if !width.is_finite() || width <= 0. || !p.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let [a, b, c] = p;
    let (u, v) = (normal(a, b)?, normal(b, c)?);
    let k = 1. + u[0] * v[0] + u[1] * v[1];
    if k < 0.125 {
        return None;
    } // miter limit of four
    let r = if cross(u, v) > 0. {
        -width * 0.5
    } else {
        width * 0.5
    };
    // The two inside edges overlap. Let winding resolve their intersection
    // after quantization instead of rounding an extra join vertex.
    let path = [
        offset(a, u, r),
        offset(b, [u[0] + v[0], u[1] + v[1]], r / k),
        offset(c, v, r),
        offset(c, v, -r),
        offset(b, v, -r),
        b,
        offset(b, u, -r),
        offset(a, u, -r),
    ];
    // Stroke in device coordinates. Translate only after offsetting:
    // the rounding of a miter depends on the precision of the device point.
    let path = path.map(|p| sub(p, origin));
    if !path
        .iter()
        .flatten()
        .all(|v| v.is_finite() && v.abs() < 32768.)
    {
        return None;
    }
    fill_polygon(map, &path, ink);
    Some(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_ring_matches_parallel_curve() {
        for scale in [0.75, 1.25, 1.5, 1.75, 2.25] {
            let w = 1.25 * scale;
            let r = 4. * scale;
            for i in 0..30 {
                let x = i as f32 * 0.25;
                let outer = distance_edges([0., 0., 24., 24.], [r; 4], x, x);
                let inner = distance_edges([w, w, 24. - w, 24. - w], [r - w; 4], x, x);
                assert!((band(outer, inner) - band(outer, outer + w)).abs() < 1e-5);
                assert_eq!(band(inner, outer), 0.);
            }
        }
        assert_eq!(band(-0.125, 0.125), 0.25);
    }
    #[test]
    fn scan_clips_and_reverses() {
        let mut a = sk::Pixmap::new(11, 9).unwrap();
        let mut b = a.clone();
        let mut path = [[-1., -1.], [12., -1.], [-1., 12.]];
        fill_polygon(&mut a, &path, 0xffffff);
        path.reverse();
        fill_polygon(&mut b, &path, 0xffffff);
        assert_eq!(a.data(), b.data());
        assert_eq!(a.pixels()[0].alpha(), 255);
        assert_eq!(a.pixels()[98].alpha(), 0);
        assert!((126..=129).contains(&a.pixels()[10].alpha()));
    }
    #[test]
    fn neutral_compositing_preserves_transparency_and_premultiplication() {
        assert_eq!(gray_layers(&[(255, 255, 0.)]).alpha(), 0);
        let white = gray_layers(&[(255, 128, 0.5)]);
        assert_eq!((white.red(), white.alpha()), (64, 64));
        for step in 0..=256 {
            let t = step as f32 / 256.;
            let pixel = gray_layers(&[(40, 127, t), (200, 85, 1. - t)]);
            assert!(pixel.red() <= pixel.alpha());
            assert_eq!(pixel.red(), pixel.green());
        }
    }

    #[test]
    fn translated_joins_are_independent_of_path_direction() {
        for size in [11., 17., 23., 37., 53.] {
            let origin = [107.25, 83.75];
            let mut points =
                [[0.1, 0.4], [0.6, 0.8], [0.88, 0.18]].map(|v| offset(origin, v, size));
            let mut a = sk::Pixmap::new(64, 64).unwrap();
            let mut b = a.clone();
            stroke_join(&mut a, origin, points, 0.12 * size, 0xadbcef).unwrap();
            points.reverse();
            stroke_join(&mut b, origin, points, 0.12 * size, 0xadbcef).unwrap();
            assert_eq!(a.data(), b.data());
            assert!(a.pixels().iter().any(|p| p.alpha() > 0));
        }
    }

    #[test]
    fn joined_stroke_preserves_area_and_winding() {
        let mut a = sk::Pixmap::new(23, 19).unwrap();
        let mut b = a.clone();
        let mut points = [[2.25, 3.5], [14.25, 3.5], [14.25, 12.5]];
        stroke_join(&mut a, [0.; 2], points, 2.5, 0x80ff20).unwrap();
        points.reverse();
        stroke_join(&mut b, [0.; 2], points, 2.5, 0x80ff20).unwrap();
        assert_eq!(a.data(), b.data());
        let sum = a
            .pixels()
            .iter()
            .map(|p| p.alpha() as f32 / 255.)
            .sum::<f32>();
        assert!((sum - 21. * 2.5).abs() < 0.1);
        assert!(stroke_join(&mut b, [0.; 2], [[0.; 2]; 3], 1., 0).is_none());
        assert_eq!(a.data(), b.data());
    }
}
