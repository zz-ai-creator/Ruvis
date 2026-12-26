//! Device-space area of a rounded clip over an independently painted rectangle.
use super::{Point, analytic_endpoint, analytic_quad, arc_parts, sk};
use std::vec::Vec;

pub(in crate::ui) struct Mask(Vec<(Point, Point, bool)>);
impl Mask {
    pub(in crate::ui) fn new(
        world: sk::Transform,
        [l, t, r, b]: [f32; 4],
        radii: [f32; 4],
    ) -> Self {
        let map = |[x, y]: Point| {
            let mut p = sk::Point::from_xy(x, y);
            world.map_point(&mut p);
            [p.x, p.y]
        };
        let mut edges = Vec::new();
        let corners = [[l, t], [r, t], [r, b], [l, b]];
        let i = radii.iter().position(|v| *v > 0.).unwrap();
        let radius = radii[i];
        let vertex = corners[i];
        let directions = [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]];
        let a = directions[(i + 1) % 4];
        let b = directions[i];
        let point = |u: f32, v: f32| {
            map([
                vertex[0] + radius * (a[0] * u + b[0] * v),
                vertex[1] + radius * (a[1] * u + b[1] * v),
            ])
        };
        let mut prev = analytic_endpoint(point(0., 1.));
        for end in [
            map(corners[(i + 1) % 4]),
            map(corners[(i + 2) % 4]),
            map(corners[(i + 3) % 4]),
            point(1., 0.),
        ] {
            let end = analytic_endpoint(end);
            edges.push((prev, end, true));
            prev = end;
        }
        let count = arc_parts(radius);
        let step = std::f32::consts::FRAC_PI_2 / count as f32;
        let mut start = point(1., 0.);
        for j in 0..count {
            let (sin, cos) = (j as f32 * step).sin_cos();
            let tangent = (step / 2.).tan();
            let control = point(1. - sin - tangent * cos, 1. - cos + tangent * sin);
            let (sin, cos) = ((j + 1) as f32 * step).sin_cos();
            let end = if j + 1 == count {
                point(0., 1.)
            } else {
                point(1. - sin, 1. - cos)
            };
            analytic_quad(start, control, end, |p| {
                edges.push((prev, p, false));
                prev = p;
            });
            start = end;
        }
        Self(edges)
    }

    pub(in crate::ui) fn area(&self, x: f32, y: f32) -> f32 {
        let mut sum = 0.;
        for &([a, b], [c, d], line) in &self.0 {
            let lo = y.max(b.min(d));
            let hi = (y + 1.).min(b.max(d));
            if lo >= hi {
                continue;
            }
            let slope = (c - a) / (d - b);
            let mid = y + 0.5;
            let center = a + (mid - b) * slope;
            // Long straight edges use a sixteenth-pixel scanline crossing.
            let center = if line {
                (center * 16. + 0.5).floor() / 16.
            } else {
                center
            };
            let p = center - x + (lo - mid) * slope;
            let q = center - x + (hi - mid) * slope;
            let integral = |v: f32| {
                if v > 1. {
                    v - 0.5
                } else {
                    0.5 * v.max(0.).powi(2)
                }
            };
            let mean = if p.min(q) >= 1. {
                1.
            } else if (p - q).abs() < 1e-5 {
                p.clamp(0., 1.)
            } else {
                (integral(q) - integral(p)) / (q - p)
            };
            sum += (d - b).signum() * (hi - lo) * mean;
        }
        sum.clamp(0., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_corners_and_subdivided_arcs_have_finite_area() {
        for degrees in [23., -57., 119., 177.] {
            let transform = sk::Transform::from_rotate_at(degrees, 30., 30.);
            for i in 0..4 {
                let mut radii = [0.; 4];
                radii[i] = 13.;
                let mask = Mask::new(transform, [11., 13., 49., 47.], radii);
                let mut area = 0.;
                for y in 0..60 {
                    for x in 0..60 {
                        let value = mask.area(x as f32, y as f32);
                        assert!((0.0..=1.).contains(&value));
                        area += value;
                    }
                }
                let expected = 38. * 34. - 13. * 13. * (1. - std::f32::consts::FRAC_PI_4);
                assert!(
                    (area - expected).abs() < 10.,
                    "rotation {degrees} corner {i} area {area}"
                );
            }
        }
    }
}
