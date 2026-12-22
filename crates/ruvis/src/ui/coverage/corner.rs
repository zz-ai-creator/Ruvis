//! Convex stroke coverage for circular corners of a mixed-radius border.
//! Subdivide the rational centerline, then offset its chords. A filled pair
//! of concentric circles does not have the same antialiasing fringe.
use std::{vec, vec::Vec};
type P = [f32; 2];
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: P, b: P) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn offset(p: P, n: P, d: f32) -> P {
    [p[0] + d * n[0], p[1] + d * n[1]]
}
fn normal(a: P, b: P) -> P {
    let [x, y] = sub(b, a);
    let length = x.hypot(y);
    [y / length, -x / length]
}
fn normals(path: &[P]) -> Vec<P> {
    path.windows(2).map(|w| normal(w[0], w[1])).collect()
}
fn inset(path: &[P], d: f32) -> Vec<P> {
    let ns = normals(path);
    (0..path.len())
        .map(|i| {
            let [x, y] = ns[i.saturating_sub(1)];
            let [u, v] = ns[i.min(ns.len() - 1)];
            offset(path[i], [x + u, y + v], -d / (1. + x * u + y * v))
        })
        .collect()
}

struct Triangle {
    a: P,
    u: P,
    v: P,
    inv: f32,
    apex: f32,
}
pub(super) struct Arc(Vec<Triangle>, Vec<P>, f32);
impl Arc {
    fn push(&mut self, a: P, b: P, c: P, apex: f32) {
        let [a, b, c] = [a, b, c].map(|p| p.map(|v| (v * 256.).round_ties_even() / 256.));
        let (u, v) = (sub(b, a), sub(c, a));
        let det = cross(u, v);
        if det != 0. {
            self.0.push(Triangle {
                a,
                u,
                v,
                inv: det.recip(),
                apex,
            });
        }
    }
    pub(super) fn new(radius: f32, width: f32) -> Option<Self> {
        if width < 1. || radius <= width + 1. {
            return None;
        }
        let r = radius - width * 0.5;
        // Each conic bisection quarters the quadratic approximation error.
        let mut error = r * std::f32::consts::SQRT_2 * (std::f32::consts::SQRT_2 - 1.)
            / (4. * (std::f32::consts::SQRT_2 + 1.));
        let mut arcs = 1;
        while error > 0.25 && arcs < 32 {
            arcs *= 2;
            error *= 0.25;
        }
        let step = std::f32::consts::FRAC_PI_2 / arcs as f32;
        let mut path = vec![[-r, -r], [0., -r]];
        for i in 0..arcs {
            let a = i as f32 * step;
            let u = [r * a.sin(), -r * a.cos()];
            let v = offset(u, [a.cos(), a.sin()], r * (step / 2.).tan());
            let w = if i + 1 == arcs {
                [r, 0.]
            } else {
                [r * (a + step).sin(), -r * (a + step).cos()]
            };
            let mut n = 1;
            let chord = sub(w, u);
            // The maximum normal deviation occurs at t=1/2, halfway
            // between the control point and the chord midpoint.
            let deviation = 0.5 * cross(sub(v, u), chord).abs() / chord[0].hypot(chord[1]);
            while deviation > 0.2 * (n * n) as f32 {
                n *= 2;
                if n > 64 {
                    return None;
                }
            }
            for j in 1..=n {
                let t = j as f32 / n as f32;
                path.push(std::array::from_fn(|k| {
                    (1. - t).powi(2) * u[k] + 2. * t * (1. - t) * v[k] + t * t * w[k]
                }));
            }
        }
        path.push([r, r]);
        let d = (width - 1.) * 0.5;
        let mut outer = Vec::new();
        for w in path.windows(2) {
            let n = normal(w[0], w[1]);
            for p in w {
                let q = offset(*p, n, d);
                if outer.last() != Some(&q) {
                    outer.push(q)
                }
            }
        }
        let mut mesh = Self(Vec::new(), Vec::new(), d);
        let mut last = None;
        // Outer joins are beveled. Inside, adjacent normals meet at the bisector.
        for pair in outer.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            let n = normal(p, q);
            let (a, b) = (offset(p, n, 1.), offset(q, n, 1.));
            if let Some(prev) = last {
                mesh.push(p, prev, a, 1.);
            }
            mesh.push(a, p, q, 0.);
            mesh.push(q, a, b, 1.);
            last = Some(b);
        }
        let inside = inset(&path, d);
        let hole = inset(&path, d + 1.);
        for (p, q) in inside.windows(2).zip(hole.windows(2)) {
            mesh.push(q[0], p[0], p[1], 0.);
            mesh.push(p[1], q[0], q[1], 1.);
        }
        mesh.1 = path;
        Some(mesh)
    }
    fn sample(&self, p: P) -> Option<f32> {
        for t in &self.0 {
            let d = sub(p, t.a);
            let x = cross(d, t.v) * t.inv;
            let y = cross(t.u, d) * t.inv;
            if x >= 0. && y >= 0. && x + y <= 1. {
                return Some(if t.apex == 1. { 1. - (x + y) } else { x + y });
            }
        }
        // A point between the two opaque rings needs no fringe interpolation.
        let dist = self
            .1
            .windows(2)
            .map(|w| {
                let n = normal(w[0], w[1]);
                let [x, y] = sub(p, w[0]);
                x * n[0] + y * n[1]
            })
            .fold(f32::NEG_INFINITY, f32::max);
        Some(if dist.abs() <= self.2 { 1. } else { 0. })
    }
}
pub(in crate::ui) struct Ring {
    arcs: [Option<Arc>; 4],
    radii: [f32; 4],
    edges: [f32; 4],
}
impl Ring {
    pub(in crate::ui) fn new(edges: [f32; 4], radii: [f32; 4], width: f32) -> Self {
        Self {
            edges,
            radii,
            arcs: radii.map(|r| Arc::new(r, width)),
        }
    }
    pub(in crate::ui) fn sample(&self, x: f32, y: f32) -> Option<f32> {
        let [l, t, r, b] = self.edges;
        for (i, [a, b]) in [
            [x - l, y - t],
            [y - t, r - x],
            [r - x, b - y],
            [b - y, x - l],
        ]
        .into_iter()
        .enumerate()
        {
            let radius = self.radii[i];
            if a < radius && b < radius {
                return self.arcs[i].as_ref()?.sample([radius - a, b - radius]);
            }
        }
        None
    }
}
