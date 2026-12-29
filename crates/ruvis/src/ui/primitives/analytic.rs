//! Device-space geometry for path selection and damage bounds.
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
        let native = path.native();
        let mut it = crate::ui::graphics::Path::segments(&native);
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
        let native = path.native();
        let mut it = crate::ui::graphics::Path::segments(&native);
        let MoveTo(a) = it.next()? else { return None };
        let a = map(a);
        let end = |it: &mut dyn Iterator<Item = sk::PathSegment>| {
            matches!(it.next(), None | Some(Close)) && it.next().is_none()
        };
        match it.next()? {
            QuadTo(b, c) if end(&mut it) => {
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
                if !end(&mut it) {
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
}
