//! Device-space boundary strips following GrAATriangulator::strokeBoundary.
//! Each strip stores outer and inner endpoints followed by two pairs of weight planes.
use super::*;
mod mesh;
// With the miter cutoff below, the maximum displacement is
// 0.5 / sqrt((1 - 0.97) / 2), plus two quarter-grid rounding steps.
pub(in crate::ui) const FRINGE: f32 = 4.5;
type P = [f32; 2];
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn det(a: P, b: P) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn quarter(p: P) -> P {
    p.map(|x| (x * 4. + 0.5).floor() * 0.25)
}
fn inside(p: P, a: P, b: P) -> bool {
    (a[1] > p[1]) != (b[1] > p[1]) && (det(sub(b, a), sub(p, a)) > 0.) == (b[1] > a[1])
}
// GrTriangulator uses the distance to the finite chord, in device pixels.
// Keep subdivision vertices unrounded until the contour is complete.
fn cubic(out: &mut Vec<P>, [a, b, c, d]: [P; 4], depth: u8) -> Option<()> {
    if out.len() > 256 {
        return None;
    }
    let v = sub(d, a);
    let dot = |u: P, v: P| u[0] * v[0] + u[1] * v[1];
    let flat = |p: P| {
        let w = sub(p, a);
        let t = if dot(v, v) == 0. {
            0.
        } else {
            (dot(w, v) / dot(v, v)).clamp(0., 1.)
        };
        let e = sub(w, [v[0] * t, v[1] * t]);
        dot(e, e) < 0.25 * 0.25
    };
    if depth == 0 || (flat(b) && flat(c)) {
        out.push(d);
        return Some(());
    }
    let mid = |p: P, q: P| [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5];
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (l, r) = (mid(ab, bc), mid(bc, cd));
    let m = mid(l, r);
    cubic(out, [a, ab, l, m], depth - 1)?;
    cubic(out, [m, r, cd, d], depth - 1)
}
pub(in crate::ui) fn strips(path: &sk::Path, rule: sk::FillRule) -> Option<Vec<[f32; 4]>> {
    let mut rings: Vec<Vec<P>> = vec![];
    for s in path.segments() {
        match s {
            sk::PathSegment::MoveTo(p) => rings.push(vec![[p.x, p.y]]),
            sk::PathSegment::LineTo(p) => rings.last_mut()?.push([p.x, p.y]),
            sk::PathSegment::CubicTo(b, c, d) => {
                let ring = rings.last_mut()?;
                let a = *ring.last()?;
                // GrPathUtils::cubicPointCount uses Wang's bound, rounded
                // up to a power of two, before adaptive subdivision.
                let points = [a, [b.x, b.y], [c.x, c.y], [d.x, d.y]];
                let mut power = 0.;
                for w in points.windows(3) {
                    let [x, y] = sub(sub(w[2], w[1]), sub(w[1], w[0]));
                    power = f32::max(power, 9. * (x * x + y * y));
                }
                let mut depth = 0;
                while power > 1. && depth < 10 {
                    power /= 16.;
                    depth += 1;
                }
                cubic(ring, points, depth)?;
            }
            sk::PathSegment::Close => (),
            _ => return None,
        }
    }
    let count: usize = rings.iter().map(Vec::len).sum();
    if !(4..=256).contains(&count) || (rings.len() > 1 && rule != sk::FillRule::EvenOdd) {
        return None;
    }
    for p in rings.iter_mut().flatten() {
        *p = quarter(*p);
    }
    // Split a transverse crossing into its two lobes before stroking.
    // More complex winding arrangements still need the winding rasterizer.
    let mut split = None;
    let mut segments = Vec::with_capacity(count);
    for ring in &rings {
        for (i, (&a, &b)) in ring.iter().zip(ring.iter().cycle().skip(1)).enumerate() {
            let ab = sub(b, a);
            for &(j, c, d) in &segments {
                let cd = sub(d, c);
                let den = det(ab, cd);
                if den == 0. {
                    continue;
                }
                let t = det(sub(c, a), cd) / den;
                let v = det(sub(c, a), ab) / den;
                if t > 0. && t < 1. && v > 0. && v < 1. {
                    if rings.len() != 1 || split.is_some() {
                        return None;
                    }
                    let x = std::array::from_fn(|k| {
                        (f64::from(a[k])
                            + f64::from(ab[k]) * f64::from(det(sub(c, a), cd)) / f64::from(den))
                            as f32
                    });
                    split = Some((j, i, x));
                }
            }
            segments.push((i, a, b));
        }
    }
    let lobes = split.is_some();
    if let Some((j, i, x)) = split {
        let r = rings.pop()?;
        let mut a = r[..=j].to_vec();
        a.push(x);
        a.extend_from_slice(&r[i + 1..]);
        let mut b = r[j + 1..=i].to_vec();
        b.push(x);
        rings.extend([a, b]);
    }
    for q in &mut rings {
        q.dedup();
        if q.first() == q.last() {
            q.pop();
        }
        // GrAATriangulator::simplifyBoundary removes reversals whose
        // adjacent vertex lies within a quarter pixel of the other edge.
        while q.len() >= 3 {
            let n = q.len();
            let Some(i) = (0..n).find(|&i| {
                let a = sub(q[i], q[(i + n - 1) % n]);
                let b = sub(q[(i + 1) % n], q[i]);
                let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1];
                a == [0.; 2]
                    || dot(a, b) < 0. && det(a, b).powi(2) <= 0.0625 * dot(a, a).max(dot(b, b))
            }) else {
                break;
            };
            q.remove(i);
        }
    }
    rings.retain(|r| r.len() >= 3);
    let horizontal = path.bounds().width() > path.bounds().height();
    // StrokeRectOp::MakeNested emits rectangular rings as triangle fans.
    // The zero-alpha loop runs counterclockwise around the outer contour,
    // clockwise around a hole. Other paths use the triangulator sweep.
    let rect_rings = rings.len() == 2
        && rings.iter().all(|r| {
            let n = if r.first() == r.last() {
                r.len().saturating_sub(1)
            } else {
                r.len()
            };
            n == 4
                && (0..4).all(|i| {
                    let [x, y] = sub(r[i], r[(i + 1) % 4]);
                    (x == 0.) != (y == 0.)
                })
        });
    let mut mesh = mesh::Mesh::default();
    let mut complex = lobes;
    let mut out = Vec::with_capacity(count * 2);
    let mut concave = rings.len() > 1;
    for (idx, ring) in rings.iter().enumerate() {
        let mut q = ring.clone();
        q.dedup();
        if q.first() == q.last() {
            q.pop();
        }
        let n = q.len();
        if n < 3 {
            return None;
        }
        let hole = !lobes
            && rings
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != idx)
                .flat_map(|(_, r)| r.iter().zip(r.iter().cycle().skip(1)))
                .fold(false, |parity, (&a, &b)| parity ^ inside(q[0], a, b));
        let area = (0..n)
            .map(|i| det(sub(q[i], q[0]), sub(q[(i + 1) % n], q[0])))
            .sum::<f32>();
        if area == 0. {
            return None;
        }
        let side = if hole { -area.signum() } else { area.signum() };
        let mut normals = Vec::with_capacity(n);
        for i in 0..n {
            let [x, y] = sub(q[(i + 1) % n], q[i]).map(f64::from);
            let k = f64::from(side) / x.hypot(y);
            normals.push([-y * k, x * k]);
        }
        let mut pairs = Vec::with_capacity(n);
        for i in 0..n {
            let a = normals[(i + n - 1) % n];
            let b = normals[i];
            let cos = a[0] * b[0] + a[1] * b[1];
            if (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5 {
                continue;
            }
            if cos <= -1. {
                return None;
            }
            concave |= (a[0] * b[1] - a[1] * b[0]) * f64::from(side) < 0.;
            let offset = |r: f64| {
                quarter(std::array::from_fn(|j| {
                    (f64::from(q[i][j]) + r * (a[j] + b[j]) / (1. + cos)) as f32
                }))
            };
            for j in [(i + n - 1) % n, (i + 1) % n] {
                let v = sub(q[j], q[i]);
                for p in [offset(-0.5), offset(0.5)] {
                    let w = sub(q[j], p);
                    complex |= v[0] * w[0] + v[1] * w[1] < 0.;
                }
            }
            if cos < -0.97 {
                let m = (2. * (1. + cos)).sqrt();
                let v = sub(offset(0.5), offset(-0.5)).map(f64::from);
                let bis = v.map(|x| x / v[0].hypot(v[1]));
                let convex = (a[0] * b[1] - a[1] * b[0]) * f64::from(side) > 0.;
                let sign = if convex { 1. } else { -1. };
                let mut reach = 0.5 / m * 2.;
                for j in [(i + n - 1) % n, (i + 1) % n] {
                    let d = sub(q[j], q[i]).map(f64::from);
                    let proj = sign * (bis[0] * d[0] + bis[1] * d[1]);
                    if proj > 0. {
                        reach = reach.min((d[0] * d[0] + d[1] * d[1]) / proj);
                    }
                }
                let tip = quarter(std::array::from_fn(|k| {
                    (f64::from(q[i][k]) + sign * reach * bis[k]) as f32
                }));
                for normal in [a, b] {
                    let cut = quarter(std::array::from_fn(|k| {
                        (f64::from(q[i][k])
                            - sign * 0.5 * (normal[k] + bis[k])
                                / (1. + normal[0] * bis[0] + normal[1] * bis[1]))
                            as f32
                    }));
                    pairs.push(if convex { [cut, tip] } else { [tip, cut] });
                }
            } else {
                pairs.push([offset(-0.5), offset(0.5)]);
            }
        }
        if complex || rings.len() > 1 {
            mesh.contour(&pairs, side);
        }
        let n = pairs.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let [mut a, mut d] = pairs[i];
            let [mut b, mut c] = pairs[j];
            let swap = if rect_rings {
                side > 0.
            } else if horizontal {
                a[0] > b[0] || (a[0] == b[0] && a[1] < b[1])
            } else {
                a[1] > b[1] || (a[1] == b[1] && a[0] > b[0])
            };
            if swap {
                std::mem::swap(&mut a, &mut b);
                std::mem::swap(&mut c, &mut d);
            }
            out.push([a[0], a[1], b[0], b[1]]);
            out.push([c[0], c[1], d[0], d[1]]);
            out.push(planes(a, b, c));
            out.push(planes(c, d, a));
        }
    }
    if complex {
        let tris = mesh.build(horizontal)?;
        if !tris.is_empty() {
            return Some(tris);
        }
    }
    concave.then_some(out)
}
// Evaluate each barycentric plane with one rounding after the dot product.
// The anchor is the first vertex in screen scan order. Keep cyclic order.
fn ordered(a: P, b: P, c: P, alpha: f32) -> [(P, f32); 3] {
    let (mut a, mut b, mut c) = ((a, alpha), (b, alpha), (c, 1. - alpha));
    let earlier = |p: P, q: P| (p[1], p[0]) < (q[1], q[0]);
    if earlier(b.0, a.0) && earlier(b.0, c.0) {
        (a, b, c) = (b, c, a)
    } else if earlier(c.0, a.0) {
        (a, b, c) = (c, a, b)
    }
    [a, b, c]
}
// The Intel D3D11 rasterizer rounds reciprocal setup separately from both
// gradient multiplies. Model its normalized transfer function with 256
// quadratic intervals. The coefficients come from independent triangle
// attributes, without scene colors, positions, or reference images.
fn raster_reciprocal(area: f32) -> f64 {
    let bits = f64::from(area.abs()).to_bits();
    let exponent = bits >> 52;
    let fraction = bits & ((1 << 52) - 1);
    let bin = (fraction >> 44) as usize;
    let x = (fraction & ((1 << 44) - 1)) as f64 / (1u64 << 40) as f64 - 8.;
    let [a, b, c] = reciprocal::COEFFICIENTS[bin].map(|v| v as f64);
    let mantissa = ((a + x * (b + x * c)) / 65536.).round_ties_even();
    let scale = f64::from_bits((2046 - 28 - exponent) << 52);
    (mantissa * scale).copysign(f64::from(area))
}
pub(super) fn planes(a: P, b: P, c: P) -> [f32; 4] {
    let [(a, _), (b, _), (c, _)] = ordered(a, b, c, 0.);
    let u = sub(b, a);
    let v = sub(c, a);
    let (den, _) = coverage::interpolation_determinant(u, v);
    if den == 0. {
        return [0.; 4];
    }
    let r = raster_reciprocal(den);
    [v[1], -v[0], -u[1], u[0]].map(|x| (f64::from(x) * r) as f32)
}
pub(super) fn interpolate(p: P, a: [f32; 4], b: [f32; 4], c: [f32; 4], weights: [f32; 4]) -> P {
    let mut tri = [a, b, c];
    let start = (0..3)
        .min_by(|&i, &j| {
            tri[i][1]
                .total_cmp(&tri[j][1])
                .then(tri[i][0].total_cmp(&tri[j][0]))
        })
        .unwrap();
    tri.rotate_left(start);
    let [a, b, c] = tri;
    let [s, t] = barycentric(sub(p, [a[0], a[1]]), weights);
    [2, 3].map(|i| t.mul_add(c[i] - a[i], s.mul_add(b[i] - a[i], a[i])))
}
fn barycentric(w: P, weights: [f32; 4]) -> P {
    let plane =
        |l: f32, h: f32| (f64::from(l) * f64::from(w[0]) + f64::from(h) * f64::from(w[1])) as f32;
    [plane(weights[0], weights[1]), plane(weights[2], weights[3])]
}
// Interior half of a convex antialiased edge. As in the GLES side mesh,
// the centroid carries its distance to the edge. Snap positions only
// after computing that attribute. The outer half uses a linear fringe.
pub(in crate::ui) fn fan_edge(poly: [P; 4], edge: usize, p: P) -> Option<f32> {
    let a = poly[edge];
    let b = poly[(edge + 1) % 4];
    let v = sub(b, a);
    let side = det(sub(p, a), v);
    // A shared edge belongs to the top-left triangle in scan order.
    if side < 0. || (side == 0. && v[1] < 0.) {
        return None;
    }
    let origin = poly[1];
    let mut center = [0.; 2];
    let mut area = 0.;
    for j in 2..4 {
        let u = sub(poly[j], origin);
        let w = sub(poly[(j + 1) % 4], origin);
        let weight = det(u, w);
        area += weight;
        for i in 0..2 {
            center[i] += (u[i] + w[i]) * weight;
        }
    }
    if area == 0. {
        return None;
    }
    for i in 0..2 {
        center[i] = origin[i] + center[i] / (3. * area);
    }
    let distance = (det(sub(center, a), v).powi(2) / (v[0] * v[0] + v[1] * v[1])).sqrt();
    let center = center.map(|x| (x * 256.).round_ties_even() / 256.);
    let weights = planes(center, b, a);
    if weights == [0.; 4] {
        return None;
    }
    let [s, t] = barycentric(sub(p, center), weights);
    if s < 0. || t < 0. {
        return None;
    }
    let sample = |p| {
        interpolate(
            p,
            [center[0], center[1], distance, 0.],
            [b[0], b[1], 0., 0.],
            [a[0], a[1], 0., 0.],
            weights,
        )[0]
    };
    let d = sample(p);
    let dx = sample([p[0] + 1., p[1]]) - d;
    let dy = sample([p[0], p[1] + 1.]) - d;
    let slope = dx.hypot(dy);
    (slope > 0.).then(|| (0.5 + d / slope).clamp(0., 1.))
}
fn triangle(p: P, a: P, b: P, c: P, alpha: f32, weights: [f32; 4]) -> Option<f32> {
    let [a, b, c] = ordered(a, b, c, alpha);
    let u = sub(b.0, a.0);
    let v = sub(c.0, a.0);
    let w = sub(p, a.0);
    let den = det(u, v);
    let x = det(w, v) * den.signum();
    let y = det(u, w) * den.signum();
    if den == 0. || x < 0. || y < 0. || x + y > den.abs() {
        return None;
    }

    let [s, t] = barycentric(w, weights);
    Some((a.1 + s * (b.1 - a.1) + t * (c.1 - a.1)).clamp(0., 1.))
}
pub(in crate::ui) fn rect([l, t, r, b]: [f32; 4], p: P) -> f32 {
    let v = [p[0] - l, p[1] - t, r - p[0], b - p[1]];
    let d = v.into_iter().fold(f32::INFINITY, f32::min) + 0.5;
    if d <= 0. || d >= 1. || r - l <= 1. || b - t <= 1. {
        return d.min(r - l).min(b - t).clamp(0., 1.);
    }
    // A shared corner belongs to the triangle with the top-left edge.
    let i = [2, 1, 3, 0].into_iter().find(|&i| v[i] + 0.5 == d).unwrap();
    let (a, b, c, d) = rect_edge([l, t, r, b], i);
    // Apply the top-left rule to the shared diagonal.
    let ac = sub(c, a);
    let second = det(ac, sub(p, a)) == 0. && ((ac[1] > 0.) == (det(sub(b, a), ac) < 0.));
    if second {
        return triangle(p, c, d, a, 1., planes(c, d, a)).unwrap_or(0.);
    }
    triangle(p, a, b, c, 0., planes(a, b, c))
        .or_else(|| triangle(p, c, d, a, 1., planes(c, d, a)))
        .unwrap_or(0.)
}
fn rect_edge([l, t, r, b]: [f32; 4], i: usize) -> (P, P, P, P) {
    match i {
        0 => (
            [l - 0.5, t - 0.5],
            [l - 0.5, b + 0.5],
            [l + 0.5, b - 0.5],
            [l + 0.5, t + 0.5],
        ),
        1 => (
            [r + 0.5, t - 0.5],
            [l - 0.5, t - 0.5],
            [l + 0.5, t + 0.5],
            [r - 0.5, t + 0.5],
        ),
        2 => (
            [r + 0.5, t - 0.5],
            [r + 0.5, b + 0.5],
            [r - 0.5, b - 0.5],
            [r - 0.5, t + 0.5],
        ),
        _ => (
            [l - 0.5, b + 0.5],
            [r + 0.5, b + 0.5],
            [r - 0.5, b - 0.5],
            [l + 0.5, b - 0.5],
        ),
    }
}
#[cfg(any(
    all(feature = "webgl2", target_arch = "wasm32"),
    all(
        feature = "gles",
        any(windows, target_os = "macos", target_os = "linux")
    )
))]
pub(in crate::ui) fn rect_mesh(path: &sk::Path) -> Option<Vec<[f32; 4]>> {
    let bounds = effects::axis_rect(path)?;
    let [l, t, r, b] = bounds;
    if r - l <= 1. || b - t <= 1. || bounds.iter().all(|x| x.fract() == 0.) {
        return None;
    }
    let mut records = Vec::with_capacity(16);
    for i in 0..4 {
        let (a, b, c, d) = rect_edge(bounds, i);
        records.extend([
            [a[0], a[1], b[0], b[1]],
            [c[0], c[1], d[0], d[1]],
            planes(a, b, c),
            planes(c, d, a),
        ]);
    }
    Some(records)
}
pub(in crate::ui) fn rect_planes(bounds: [f32; 4]) -> impl Iterator<Item = [f32; 4]> {
    (0..4).flat_map(move |i| {
        let (a, b, c, d) = rect_edge(bounds, i);
        [planes(a, b, c), planes(c, d, a)]
    })
}
fn coverage(records: &[[f32; 4]], p: P) -> f32 {
    if records.starts_with(&[[0.; 4]; 4]) {
        for e in records[4..].as_chunks::<4>().0 {
            let [ax, ay, bx, by] = e[0];
            let [cx, cy, x, y] = e[1];
            let z = e[2][0];
            let (a, b, c) = ([ax, ay], [bx, by], [cx, cy]);
            let owns = |a, b| {
                let [dx, dy] = sub(b, a);
                let t = det([dx, dy], sub(p, a));
                t > 0. || t == 0. && (dy < 0. || dy == 0. && dx > 0.)
            };
            if owns(a, b) && owns(b, c) && owns(c, a) {
                let [s, t] = barycentric(sub(p, a), e[3]);
                return (x + s * (y - x) + t * (z - x)).clamp(0., 1.);
            }
        }
        return 0.;
    }
    let mut fill = false;
    for e in records.as_chunks::<4>().0 {
        let [ax, ay, bx, by] = e[0];
        let [cx, cy, dx, dy] = e[1];
        let (a, b, c, d) = ([ax, ay], [bx, by], [cx, cy], [dx, dy]);
        fill ^= inside(p, c, d);
        if p[1] < ay.min(by).min(cy).min(dy) || p[1] > ay.max(by).max(cy).max(dy) {
            continue;
        }
        let owns = |u: P, v: P, w: P| {
            let edge = sub(v, u);
            det(edge, sub(p, u)) != 0.
                || ((edge[1] < 0. || (edge[1] == 0. && edge[0] > 0.))
                    == (det(edge, sub(w, u)) > 0.))
        };
        // A miter can collapse one of the two triangles. Evaluate edge
        // ownership against each triangle's own opposite vertex so a
        // zero-area neighbor cannot discard a covered sample.
        if owns(b, c, a)
            && owns(c, a, b)
            && let Some(t) = triangle(p, a, b, c, 0., e[2])
        {
            return t;
        }
        if owns(d, a, c)
            && owns(a, c, d)
            && let Some(t) = triangle(p, c, d, a, 1., e[3])
        {
            return t;
        }
    }
    f32::from(fill)
}
pub(super) fn paint_strips(dst: &mut Pixmap, path: &sk::Path, records: &[[f32; 4]], rgba: [u8; 4]) {
    let [r, g, b, a] = rgba;
    let src = sk::ColorU8::from_rgba(r, g, b, a).premultiply();
    let bounds = path.bounds();
    let w = dst.width() as usize;
    for y in (bounds.top() - FRINGE) as usize
        ..(dst.height() as usize).min((bounds.bottom() + FRINGE).ceil() as usize)
    {
        for x in (bounds.left() - FRINGE) as usize..w.min((bounds.right() + FRINGE).ceil() as usize)
        {
            let f = coverage(records, [x as f32 + 0.5, y as f32 + 0.5]);
            if f == 0. {
                continue;
            }
            let [r, g, b, a] = paint::mesh_source([src.red(), src.green(), src.blue(), a], f);
            let pixel = &mut dst.pixels_mut()[y * w + x];
            *pixel = paint::source_over_a8(
                *pixel,
                sk::PremultipliedColorU8::from_rgba(r, g, b, a).unwrap(),
                255,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reciprocal_tracks_area_across_binades() {
        for i in 0..65536 {
            let d = 1. + i as f32 / 65536.;
            let r = raster_reciprocal(d);
            assert!((f64::from(d) * r - 1.).abs() < 2f64.powi(-26));
            assert_eq!(raster_reciprocal(-d), -r);
            assert_eq!(raster_reciprocal(d * 256.), r / 256.);
        }
    }

    #[test]
    fn shared_edges_and_integer_translation() {
        let bounds = [0.5, 1., 17., 12.5];
        for j in 0..15 {
            for i in 0..20 {
                let p = [i as f32 + 0.5, j as f32 + 0.5];
                let v = rect(bounds, p);
                assert_eq!(v, rect(bounds.map(|x| x + 256.), p.map(|x| x + 256.)));
                let expected = (p[0] - bounds[0])
                    .min(bounds[2] - p[0])
                    .min(p[1] - bounds[1])
                    .min(bounds[3] - p[1]);
                assert!((v - (expected + 0.5).clamp(0., 1.)).abs() < 1e-5);
            }
        }
    }
    #[test]
    fn collapsed_strip_keeps_the_surviving_triangles_left_edge() {
        let (a, b, c) = ([0., 0.], [3., 0.], [1., 1.]);
        let mesh = [
            [0., 0., 3., 0.],
            [1., 1., 1., 1.],
            planes(a, b, c),
            planes(c, c, a),
        ];
        assert_eq!(coverage(&mesh, [0.5, 0.5]), 0.5);
        assert_eq!(coverage(&mesh, [1.5, 0.5]), 0.5);
        assert_eq!(coverage(&mesh, [2.5, 0.5]), 0.);
    }
    #[test]
    fn single_crossing_fills_both_lobes() {
        let mut path = sk::PathBuilder::new();
        path.move_to(0., 0.);
        path.line_to(40., 32.);
        path.line_to(0., 32.);
        path.line_to(30., 0.);
        path.close();
        let path = path.finish().unwrap();
        for rule in [sk::FillRule::Winding, sk::FillRule::EvenOdd] {
            let mesh = strips(&path, rule).unwrap();
            for x in 0..40 {
                for y in 0..32 {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    let a = p[0] - p[1] * 40. / 32.;
                    let b = p[0] - (32. - p[1]) * 30. / 32.;
                    if a.abs().min(b.abs()) > 2. && y > 0 && y < 31 {
                        assert_eq!(coverage(&mesh, p), f32::from(a * b < 0.), "{p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn multiple_crossings_keep_winding_fallback() {
        let mut path = sk::PathBuilder::new();
        path.move_to(0., 0.);
        path.line_to(40., 32.);
        path.line_to(0., 32.);
        path.line_to(30., 0.);
        path.line_to(15., 40.);
        path.close();
        assert!(strips(&path.finish().unwrap(), sk::FillRule::Winding).is_none());
    }
}
