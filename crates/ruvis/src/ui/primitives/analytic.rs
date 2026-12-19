//! Device-space implicit boundaries shared by raster and fragment evaluation.
use super::*;
#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum Boundary {
    Circle([f32; 2], f32),
    Triangle([[f32; 2]; 3]),
    Box([f32; 2], [f32; 2], [f32; 2]),
    Quadratic([f32; 2], [f32; 2], [f32; 2]),
}
fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
impl Boundary {
    // Recover straight edges after degree elevation to cubic interpolation keys.
    // A control outside the chord can create a reversal and must stay a curve.
    pub(super) fn triangle(path: &sk::Path, m: Matrix) -> Option<Self> {
        use sk::PathSegment::*;
        let mut it = path.segments();
        let MoveTo(a) = it.next()? else { return None };
        let mut points = [[0.; 2]; 3];
        let mut last = a;
        for (i, point) in points.iter_mut().enumerate() {
            let mut p = last;
            m.map_point(&mut p);
            *point = [p.x, p.y];
            if i == 2 {
                break;
            }
            last = match it.next()? {
                LineTo(end) => end,
                CubicTo(b, c, end) => {
                    let dir = [end.x - last.x, end.y - last.y];
                    let len = dot(dir, dir);
                    for q in [b, c] {
                        let v = [q.x - last.x, q.y - last.y];
                        let cross = dir[0] * v[1] - dir[1] * v[0];
                        if !(0.0..=len).contains(&dot(dir, v))
                            || cross.abs() > 8. * f32::EPSILON * len
                        {
                            return None;
                        }
                    }
                    end
                }
                _ => return None,
            };
        }
        if !matches!(it.next(), None | Some(Close)) || it.next().is_some() {
            return None;
        }
        let [a, b, c] = points;
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let perimeter = (0..3)
            .map(|i| {
                let p = points[i];
                let q = points[(i + 1) % 3];
                (p[0] - q[0]).hypot(p[1] - q[1])
            })
            .sum::<f32>();
        if area.abs() <= 0.5 * perimeter {
            return None;
        }
        if area < 0. {
            points.swap(1, 2);
        }
        Some(Self::Triangle(points))
    }
    pub(in crate::ui) fn circle(m: Matrix, [x, y]: [f32; 2], radius: f32) -> Option<Self> {
        let scale = m.sx.hypot(m.ky);
        let r = radius * scale;
        let mut center = sk::Point::from_xy(x, y);
        m.map_point(&mut center);
        (r >= 0.5 && r.is_finite() && m.sx * m.kx + m.ky * m.sy == 0. && scale == m.kx.hypot(m.sy))
            .then_some(Self::Circle([center.x, center.y], r))
    }
    pub(in crate::ui) fn path(path: &sk::Path) -> Option<Self> {
        Self::mapped(path, Matrix::identity())
    }
    pub(in crate::ui) fn mapped(path: &sk::Path, m: Matrix) -> Option<Self> {
        use sk::PathSegment::*;
        let map = |mut p: sk::Point| {
            m.map_point(&mut p);
            p
        };
        let mut it = path.segments();
        let MoveTo(a) = it.next()? else { return None };
        let a = map(a);
        let end = |mut it: sk::PathSegmentsIter<'_>| {
            matches!(it.next(), None | Some(Close)) && it.next().is_none()
        };
        match it.next()? {
            QuadTo(b, c) if end(it.clone()) => {
                let (b, c) = (map(b), map(c));
                // Map the quadratic to (t,t²). Its implicit function divided
                // by the gradient magnitude gives a first-order edge distance.
                let (x, y) = (2. * (b.x - a.x), 2. * (b.y - a.y));
                let (u, v) = (c.x - a.x - x, c.y - a.y - y);
                let det = x * v - y * u;
                if det == 0. || !det.is_finite() || det.abs() < x.hypot(y).max(u.hypot(v)) {
                    return None;
                }
                Some(Self::Quadratic(
                    [a.x, a.y],
                    [v / det, -u / det],
                    [-y / det, x / det],
                ))
            }
            LineTo(b) => {
                let (LineTo(c), LineTo(d)) = (it.next()?, it.next()?) else {
                    return None;
                };
                if !end(it) {
                    return None;
                }
                let (b, c, d) = (map(b), map(c), map(d));
                let x = [b.x - a.x, b.y - a.y];
                let y = [d.x - a.x, d.y - a.y];
                let w = x[0].hypot(x[1]);
                let h = y[0].hypot(y[1]);
                let eps = 8. * f32::EPSILON * w.max(h);
                if !w.is_finite()
                    || !h.is_finite()
                    || w.min(h) <= 1.
                    || x.contains(&0.)
                    || (x[0] * y[1] - x[1] * y[0]).abs() <= w.max(h)
                    || (c.x - b.x - y[0]).abs() > eps
                    || (c.y - b.y - y[1]).abs() > eps
                {
                    return None;
                }
                Some(Self::Box([a.x, a.y], x, y))
            }
            _ => None,
        }
    }
    pub(in crate::ui) fn records(self) -> Vec<[f32; 4]> {
        let (kind, p, u, v) = match self {
            Self::Triangle(points) => {
                // The inner fan and each outer strip have independent distance
                // gradients after vertex snapping. Share their planes with GLES.
                let snap = |x: f32| (x * 256.).round_ties_even() / 256.;
                let center = points
                    .into_iter()
                    .fold([0.; 2], |[x, y], [u, v]| [x + u, y + v])
                    .map(|v| snap(v / 3.));
                let mut records = std::vec![[4., center[0], center[1], 0.]];
                let normal = |[x, y]: [f32; 2], [u, v]: [f32; 2]| {
                    let len = (u - x).hypot(v - y);
                    [(y - v) / len, (u - x) / len]
                };
                for i in 0..3 {
                    let a = points[i];
                    let b = points[(i + 1) % 3];
                    let [nx, ny] = normal(a, b);
                    let outer = |[x, y]: [f32; 2]| [snap(x - nx), snap(y - ny)];
                    let c = outer(a);
                    let e = outer(b);
                    let [x, y] = a.map(snap);
                    let [u, v] = b.map(snap);
                    let [dx, dy] = normal([x, y], [u, v]);
                    let [ox, oy] = normal(c, e);
                    records.push([x, y, dx, dy]);
                    records.push([c[0], c[1], ox, oy]);
                    records.push([u, v, e[0], e[1]]);
                    // Bridge consecutive outer normals with two bevel triangles.
                    let [px, py] = normal(points[(i + 2) % 3], a);
                    let len = (px + nx).hypot(py + ny);
                    let prev = [snap(a[0] - px), snap(a[1] - py)];
                    let mid = [snap(a[0] - (px + nx) / len), snap(a[1] - (py + ny) / len)];
                    records.push([prev[0], prev[1], mid[0], mid[1]]);
                    let [ix, iy] = normal(prev, mid);
                    let [jx, jy] = normal(mid, c);
                    records.push([ix, iy, jx, jy]);
                }
                return records;
            }
            Self::Circle(p, r) => (1., p, [r, 0.], [0.; 2]),
            Self::Box(p, u, v) => (2., p, u, v),
            Self::Quadratic(p, u, v) => (3., p, u, v),
        };
        let mut result = std::vec![[kind, p[0], p[1], 0.], [u[0], u[1], v[0], v[1]]];
        // Rasterization snaps device vertices before interpolation, while
        // the distance attributes remain in the original coordinate system.
        let snap = |x: f32| (x * 256.).round_ties_even() / 256.;
        match self {
            Self::Triangle(_) => unreachable!(),
            Self::Circle(_, radius) => {
                let a = 1.;
                let b = (std::f64::consts::SQRT_2 - 1.) as f32;
                let outer = radius + 0.5;
                for [x, y] in [
                    [a, b],
                    [b, a],
                    [-b, a],
                    [-a, b],
                    [-a, -b],
                    [-b, -a],
                    [b, -a],
                    [a, -b],
                ] {
                    result.push([snap(p[0] + x * outer), snap(p[1] + y * outer), x, y]);
                }
                for j in 0..8 {
                    let [x, y, ..] = result[2 + j];
                    let [u, v, ..] = result[2 + (j + 1) % 8];
                    result.push(strips::planes([x, y], [u, v], p.map(snap)));
                }
            }
            Self::Box(..) => {
                // Translate parallel sides by half a device pixel along their
                // normals. Under skew the altitudes determine the change of basis.
                // Skia uses an additional geometry subset only for non-rectilinear quads.
                let eps = 8. * f32::EPSILON * dot(u, u).sqrt() * dot(v, v).sqrt();
                result[0][3] = f32::from(dot(u, v).abs() > eps);
                let area = (u[0] * v[1] - u[1] * v[0]).abs();
                let w = area / dot(v, v).sqrt();
                let h = area / dot(u, u).sqrt();
                for [x, y] in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
                    let corner = |i: usize, d: f32| {
                        snap(
                            p[i] + u[i] * (x + d * (2. * x - 1.) / w)
                                + v[i] * (y + d * (2. * y - 1.) / h),
                        )
                    };
                    result.push([
                        corner(0, 0.5),
                        corner(1, 0.5),
                        corner(0, -0.5),
                        corner(1, -0.5),
                    ]);
                }
            }
            Self::Quadratic(..) => {
                // Inverse image of the canonical control triangle. Extend
                // along both endpoint normals to cover the exterior fringe.
                let det = u[0] * v[1] - u[1] * v[0];
                let b = [0.5 * v[1] / det, -0.5 * v[0] / det];
                let c = [(v[1] - u[1]) / det, (u[0] - v[0]) / det];
                let normal = |[x, y]: [f32; 2]| {
                    let len = x.hypot(y) * (-det.signum());
                    [-y / len, x / len]
                };
                let n = normal(b);
                let m = normal([c[0] - b[0], c[1] - b[1]]);
                let sum = [n[0] + m[0], n[1] + m[1]];
                let len = sum[0].hypot(sum[1]);
                let middle = [b[0] + sum[0] / len, b[1] + sum[1] / len];
                let end = [c[0] + m[0], c[1] + m[1]];
                for point in [[0., 0.], c, n, end, middle] {
                    result.push([
                        snap(p[0] + point[0]),
                        snap(p[1] + point[1]),
                        dot(u, point),
                        dot(v, point),
                    ]);
                }
            }
        }
        result
    }
    fn coverage(self, records: &[[f32; 4]], x: f32, y: f32) -> f32 {
        let local = |p: [f32; 2]| [x - p[0], y - p[1]];
        let cross = |a: [f32; 2], b: [f32; 2]| a[0] * b[1] - a[1] * b[0];
        let sub = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
        let d = match self {
            Self::Triangle(_) => {
                let [_, cx, cy, _] = records[0];
                let f = local([cx, cy]);
                for edge in records[1..].as_chunks::<5>().0 {
                    let [x, y, nx, ny] = edge[0];
                    let [u, v, ex, ey] = edge[2];
                    let [cx, cy, ox, oy] = edge[1];
                    let a = local([x, y]);
                    let b = local([u, v]);
                    let c = local([cx, cy]);
                    let [px, py, mx, my] = edge[3];
                    let prev = local([px, py]);
                    let mid = local([mx, my]);
                    let [ix, iy, jx, jy] = edge[4];
                    if cross(a, prev) >= 0. && cross(c, a) >= 0. {
                        let n = if cross(mid, a) >= 0. {
                            [ix, iy]
                        } else {
                            [jx, jy]
                        };
                        return (0.5 + dot(a, n)).clamp(0., 1.);
                    }
                    let d = dot(a, [nx, ny]);
                    if d >= 0. {
                        if cross(b, f) >= 0. && cross(f, a) >= 0. {
                            return (0.5 + d).min(1.);
                        }
                    } else if cross(c, b) >= 0. {
                        if cross(a, c) >= 0. {
                            return (0.5 + d).max(0.);
                        }
                    } else if cross(local([ex, ey]), b) >= 0. && cross(c, local([ex, ey])) >= 0. {
                        return (0.5 + dot(b, [ox, oy])).clamp(0., 1.);
                    }
                }
                return 0.;
            }
            Self::Circle(p, r) => {
                let m = p.map(|v| (v * 256.).round_ties_even() / 256.);
                let q = local(m);
                for j in 0..8 {
                    let [x0, y0, u0, v0] = records[2 + j];
                    let [x1, y1, u1, v1] = records[2 + (j + 1) % 8];
                    let a = sub([x0, y0], m);
                    let b = sub([x1, y1], m);
                    let s = cross(q, b);
                    let t = cross(a, q);
                    if s >= 0. && t >= 0. {
                        let [u, v] = strips::interpolate(
                            [x, y],
                            [x0, y0, u0, v0],
                            [x1, y1, u1, v1],
                            [m[0], m[1], 0., 0.],
                            records[10 + j],
                        );
                        return ((r + 0.5) * (1. - (u * u + v * v).sqrt())).clamp(0., 1.);
                    }
                }
                return 0.;
            }
            Self::Box(origin, u, v) => {
                let limit = |i: usize, p: f32| {
                    let z = p - origin[i];
                    let lo = u[i].min(0.) + v[i].min(0.);
                    let hi = u[i].max(0.) + v[i].max(0.);
                    (z - lo + 0.5).clamp(0., 1.) + (hi - z + 0.5).clamp(0., 1.) - 1.
                };
                let winding = cross(u, v).signum();
                let area = |a, b, c| winding * cross(sub(b, a), sub(c, a));
                let q = [x, y];
                let mut f = if records[0][3] > 0. {
                    (limit(0, x) * limit(1, y)).max(0.)
                } else {
                    1.
                };
                for j in 0..4 {
                    let [ax, ay, dx, dy] = records[2 + j];
                    let [bx, by, cx, cy] = records[2 + (j + 1) % 4];
                    let (a, b, c, d) = ([ax, ay], [bx, by], [cx, cy], [dx, dy]);
                    let outer = area(a, b, q);
                    if outer <= 0. {
                        return 0.;
                    }
                    if area(d, c, q) >= 0. {
                        continue;
                    }
                    // Split the ring consistently with the indexed quad strip.
                    let (i, o, first) = if j == 1 {
                        (c, a, area(a, c, q) <= 0.)
                    } else {
                        (d, b, area(b, d, q) >= 0.)
                    };
                    let alpha = if first {
                        outer / area(a, b, i)
                    } else {
                        1. - area(c, d, q) / area(c, d, o)
                    };
                    f = f.min(alpha);
                }
                return f.clamp(0., 1.);
            }
            Self::Quadratic(p, a, b) => {
                for [i, j, k] in [[4, 2, 3], [5, 4, 3], [6, 4, 5]] {
                    let [x0, y0, u0, v0] = records[i];
                    let [x1, y1, u1, v1] = records[j];
                    let [x2, y2, u2, v2] = records[k];
                    let h = [x1 - x0, y1 - y0];
                    let l = [x2 - x0, y2 - y0];
                    let det = cross(h, l);
                    if det == 0. {
                        continue;
                    }
                    let q = [x - x0, y - y0];
                    let s = cross(q, l) / det;
                    let t = cross(h, q) / det;
                    if s < 0. || t < 0. || s + t > 1. {
                        continue;
                    }
                    let u = u0 + s * (u1 - u0) + t * (u2 - u0);
                    let v = v0 + s * (v1 - v0) + t * (v2 - v0);
                    let ds = 2. * u * (u1 - u0) - (v1 - v0);
                    let dt = 2. * u * (u2 - u0) - (v2 - v0);
                    let grad = (ds * l[1] - dt * h[1]).hypot(dt * h[0] - ds * l[0]) / det.abs();
                    return (0.5 + (v - u * u) / grad).clamp(0., 1.);
                }
                let u = dot(a, local(p));
                let v = dot(b, local(p));
                if !(0.0..=1.).contains(&u) || u >= v {
                    return 0.;
                }
                (u - v) / (a[0] - b[0]).hypot(a[1] - b[1])
            }
        };
        (0.5 + d).clamp(0., 1.)
    }
    pub(in crate::ui) fn paint(self, pixels: &mut Pixmap, b: sk::Rect, rgba: [u8; 4]) {
        let records = self.records();
        let w = pixels.width() as usize;
        let h = pixels.height() as usize;
        let [r, g, b0, a] = rgba;
        let src = sk::ColorU8::from_rgba(r, g, b0, a).premultiply();
        let cols = (b.left() - 0.5) as usize..w.min((b.right() + 0.5).ceil() as usize);
        for y in (b.top() - 0.5) as usize..h.min((b.bottom() + 0.5).ceil() as usize) {
            for x in cols.clone() {
                let f = self.coverage(&records, x as f32 + 0.5, y as f32 + 0.5);
                let [r, g, b, a] = paint::mesh_source([src.red(), src.green(), src.blue(), a], f);
                let dst = &mut pixels.pixels_mut()[y * w + x];
                *dst = paint::source_over_a8(
                    *dst,
                    sk::PremultipliedColorU8::from_rgba(r, g, b, a).unwrap(),
                    255,
                );
            }
        }
    }
}
/// Rectilinear clips select pixel centers. Snap all contours together
/// before both the software mask and the shader clip records are built.
pub(in crate::ui) fn snap_clip(path: &sk::Path) -> Option<sk::Path> {
    use sk::PathSegment::*;
    let mut out = sk::PathBuilder::new();
    let snap = |v: f32| (v - 0.5).ceil();
    let mut first = sk::Point::from_xy(0., 0.);
    let mut last = first;
    let axis = |a: sk::Point, b: sk::Point| a.x == b.x || a.y == b.y;
    for segment in path.segments() {
        match segment {
            MoveTo(p) if axis(first, last) => {
                first = p;
                last = p;
                out.move_to(snap(p.x), snap(p.y));
            }
            LineTo(p) if axis(last, p) => {
                last = p;
                out.line_to(snap(p.x), snap(p.y));
            }
            Close if axis(first, last) => {
                out.close();
                last = first;
            }
            _ => return None,
        }
    }
    if !axis(first, last) {
        return None;
    }
    out.finish()
}

/// Apply opacity before the premultiplied paint is quantized. The AA
/// fringe is a second operation on the resulting source bytes.
pub(in crate::ui) fn solid_rect(
    dst: &mut Pixmap,
    [l, t, r, b]: [f32; 4],
    color: [u8; 4],
    opacity: f32,
) {
    blend_rect(dst, [l, t, r, b], color, opacity, sk::BlendMode::SourceOver)
}
pub(in crate::ui) fn rect_source(color: [u8; 4], opacity: f32) -> [u8; 4] {
    let alpha = color[3] as f32 * opacity.clamp(0., 1.);
    let premul = |x: u8| (x as f32 * alpha / 255.).round() as u8;
    [
        premul(color[0]),
        premul(color[1]),
        premul(color[2]),
        alpha.round() as u8,
    ]
}
pub(in crate::ui) fn blend_rect(
    dst: &mut Pixmap,
    [l, t, r, b]: [f32; 4],
    color: [u8; 4],
    opacity: f32,
    mode: sk::BlendMode,
) {
    let src = rect_source(color, opacity);
    let width = dst.width() as usize;
    let cols = l as usize..width.min(r.ceil() as usize);
    if cols.is_empty() {
        return;
    }
    for y in t as usize..(dst.height() as usize).min(b.ceil() as usize) {
        for x in cols.clone() {
            let cov = strips::rect([l, t, r, b], [x as f32 + 0.5, y as f32 + 0.5]);
            let pixel = &mut dst.pixels_mut()[y * width + x];
            if mode == sk::BlendMode::Multiply {
                // Blend first, then interpolate with the destination by coverage.
                // A separate 8-bit source surface would round the edge twice.
                let d = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
                    .map(|v| v as f32 / 255.);
                let s = src.map(|v| v as f32 / 255.);
                let [r, g, b, a] = std::array::from_fn(|i| {
                    let product = s[i] * d[i] + s[i] * (1. - d[3]) + d[i] * (1. - s[3]);
                    truncate_unorm8(d[i] + cov * (product - d[i]))
                });
                *pixel = sk::PremultipliedColorU8::from_rgba(r, g, b, a).unwrap();
                continue;
            }
            let [red, green, blue, a] = paint::mesh_source(src, cov);
            let ink = sk::PremultipliedColorU8::from_rgba(red, green, blue, a).unwrap();
            *pixel = paint::source_over_a8(*pixel, ink, 255);
        }
    }
}

/// Paint an outline using device-space A8 spans. Keep separate contours
/// to preserve winding holes and the edges of stroked outlines.
pub(in crate::ui) fn paint_outline(
    dst: &mut Pixmap,
    path: &sk::Path,
    rule: sk::FillRule,
    rgba: [u8; 4],
) -> Option<()> {
    if let Some(records) = strips::strips(path, rule) {
        strips::paint_strips(dst, path, &records, rgba);
        return Some(());
    }
    // Use one contour-local origin for full images and clipped tiles.
    // The scan converter must see the same floating-point intersections.
    let bounds = path.bounds();
    let [ox, oy] = [bounds.left().floor(), bounds.top().floor()];
    let [cols, rows] = [
        (bounds.right() - ox).ceil() as usize,
        (bounds.bottom() - oy).ceil() as usize,
    ];
    if cols > 32768 || rows > 32768 || cols.saturating_mul(rows) > 32_000_000 {
        return None;
    }
    let local = path.clone().transform(Matrix::from_translate(-ox, -oy))?;
    let edges = vector::flattened(&local).ok()?;
    let mut points = Vec::with_capacity(edges.len());
    let mut ends = Vec::new();
    for [x, y, u, v] in edges {
        if points.last() != Some(&[x, y]) {
            ends.push(points.len());
            points.push([x, y]);
        }
        points.push([u, v]);
    }
    ends.push(points.len());
    let contours: Vec<_> = ends.windows(2).map(|i| &points[i[0]..i[1]]).collect();
    let [r, g, b, a] = rgba;
    let src = sk::ColorU8::from_rgba(r, g, b, a).premultiply();
    let w = dst.width() as usize;
    let height = dst.height() as usize;
    let left = (-ox) as usize;
    let start = ox as usize;
    if start >= w || left >= cols || oy >= height as f32 || oy + rows as f32 <= 0. {
        return Some(());
    }
    coverage::polygon_rows([cols, rows], &contours, rule, |y, row| {
        let y = y as f32 + oy;
        if y < 0. || y >= height as f32 {
            return;
        }
        let y = y as usize;
        let pixels = &mut dst.pixels_mut()[y * w + start..(y + 1) * w];
        for (p, &alpha) in pixels.iter_mut().zip(&row[left..]) {
            if alpha != 0 {
                *p = paint::source_over_a8(*p, src, alpha)
            }
        }
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum Raster {
    Implicit(Boundary),
    Outline,
}
impl Raster {
    pub(in crate::ui) fn select(path: &sk::Path, boundary: Option<Boundary>) -> Option<Self> {
        if let Some(b) = boundary {
            Some(Self::Implicit(b))
        } else if super::effects::axis_rect(path).is_none() {
            Some(Self::Outline)
        } else {
            None
        }
    }
    pub(in crate::ui) fn draw(
        self,
        target: &mut Pixmap,
        path: &sk::Path,
        rule: sk::FillRule,
        color: [u8; 4],
    ) -> bool {
        match self {
            Self::Implicit(b) => {
                b.paint(target, path.bounds(), color);
                true
            }
            Self::Outline => paint_outline(target, path, rule, color).is_some(),
        }
    }
}
