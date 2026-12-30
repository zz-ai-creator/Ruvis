//! A thick, mixed-radius border is stroked along its centerline. Build
//! the beveled chord mesh once when recording, with a one-device-pixel
//! interpolation strip on either side. Skia rasterizes the same triangles
//! and interpolates the same coverage on raster and Ganesh surfaces.
use super::{contour, sk};
use sk::Point as P;
use std::f32::consts::{FRAC_PI_2, SQRT_2};
use std::{vec, vec::Vec};

std::thread_local! {
    static INK: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float4 rgba;
        half4 main(float2 uv) {
            // Resolve coverage into N32 before blending with the backing.
            return half4(floor(rgba * clamp(uv.x, 0, 1) + 0.5) / 255);
        }
        "#, None).ok();
}

/// Approximate a rational quarter circle by quadratics, then subdivide
/// each quadratic until its midpoint deviates from the chord by <= .2px.
fn chords(radius: f32) -> Vec<P> {
    let mut error = radius * SQRT_2 * (SQRT_2 - 1.) / (4. * (SQRT_2 + 1.));
    let mut arcs = 1;
    while error > 0.25 && arcs < 32 {
        error *= 0.25;
        arcs *= 2;
    }
    let step = FRAC_PI_2 / arcs as f32;
    let mut path = vec![P::new(-radius, -radius), P::new(0., -radius)];
    for i in 0..arcs {
        let a = i as f32 * step;
        let u = path[path.len() - 1];
        let v = u + P::new(a.cos(), a.sin()) * (radius * (step * 0.5).tan());
        let w = if i + 1 == arcs {
            P::new(radius, 0.)
        } else {
            let angle = (i + 1) as f32 * step;
            P::new(angle.sin(), -angle.cos()) * radius
        };
        let chord = w - u;
        let deviation = 0.5 * (v - u).cross(chord).abs() / chord.length();
        let mut steps = 1;
        while deviation > 0.2 * (steps * steps) as f32 && steps < 64 {
            steps *= 2;
        }
        for j in 1..=steps {
            let t = j as f32 / steps as f32;
            path.push(u * (1. - t).powi(2) + v * (2. * t * (1. - t)) + w * (t * t));
        }
    }
    path.push(P::new(radius, radius));
    path
}

fn normal(a: P, b: P) -> P {
    let d = b - a;
    P::new(d.y, -d.x) / d.length()
}

#[derive(Default)]
struct Mesh {
    positions: Vec<P>,
    weights: Vec<P>,
}
impl Mesh {
    fn tri(&mut self, a: P, b: P, c: P, alpha: [f32; 3]) {
        self.positions.extend([a, b, c].map(|p| {
            let snap = |x: f32| (x * 256.).round_ties_even() / 256.;
            P::new(snap(p.x), snap(p.y))
        }));
        self.weights.extend(alpha.map(|a| P::new(a, 1.)));
    }
    fn arc(&mut self, radius: f32, width: f32) {
        let path = chords(radius - width * 0.5);
        let d = (width - 1.) * 0.5;
        let mut outside = Vec::with_capacity(2 * path.len());
        let mut last = None;
        for (i, pair) in path.windows(2).enumerate() {
            let [p, q] = [pair[0], pair[1]];
            let n = normal(p, q);
            // At the inside of the stroke, two offset chords meet at
            // the angle bisector. On the outside, bevel their ends.
            let bisector = |m: P| (n + m) / (1. + n.dot(m));
            let start = bisector(if i == 0 { n } else { normal(path[i - 1], p) });
            let end = bisector(path.get(i + 2).map_or(n, |&next| normal(q, next)));
            let (a, b) = (p + n * d, q + n * d);
            let (x, y) = (p - start * d, q - end * d);
            if let Some(prev) = last {
                self.tri(prev, a, x, [1.; 3]);
            }
            self.tri(a, x, b, [1.; 3]);
            self.tri(x, y, b, [1.; 3]);
            self.tri(x - start, x, y, [0., 1., 1.]);
            self.tri(y, x - start, y - end, [1., 0., 0.]);
            outside.extend([a, b]);
            last = Some(b);
        }
        outside.dedup();
        let mut last = None;
        for pair in outside.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let n = normal(a, b);
            if let Some(prev) = last {
                self.tri(a, prev, a + n, [1., 0., 0.]);
            }
            self.tri(a + n, a, b, [0., 1., 1.]);
            self.tri(b, a + n, b + n, [1., 0., 0.]);
            last = Some(b + n);
        }
    }
}

pub(super) fn stroke(c: &sk::Canvas, rr: sk::RRect, color: sk::Color, width: f32) -> bool {
    let radii = rr.radii_ref();
    if width <= 1.
        || color.a() != 255
        || !c.local_to_device_as_3x3().is_translate()
        || radii
            .iter()
            .any(|p| p.x != p.y || p.x > 0. && p.x <= width + 1.)
        || width * 2. >= rr.width().min(rr.height())
    {
        return false;
    }
    let args = [color.r(), color.g(), color.b(), color.a()].map(f32::from);
    let Some(shader) = contour::shader(&INK, &args) else {
        return false;
    };
    let mut paint = sk::Paint::default();
    paint.set_shader(shader);
    let b = rr.rect();
    let mut mesh = Mesh::default();
    let mark = c.save();
    for (i, corner) in radii.iter().enumerate() {
        let r = corner.x;
        if r <= 0. {
            continue;
        }
        let map = |p: P| {
            let (x, y) = (r - p.x, r + p.y);
            match i {
                0 => P::new(b.left + x, b.top + y),
                1 => P::new(b.right - y, b.top + x),
                2 => P::new(b.right - x, b.bottom - y),
                _ => P::new(b.left + y, b.bottom - x),
            }
        };
        let base = map(P::default());
        let out = map(P::new(r, -r));
        let clip = sk::Rect::new(
            base.x.min(out.x),
            base.y.min(out.y),
            base.x.max(out.x),
            base.y.max(out.y),
        );
        mesh.positions.clear();
        mesh.weights.clear();
        mesh.arc(r, width);
        for p in &mut mesh.positions {
            *p = map(*p);
        }
        let vertices = sk::Vertices::new_copy(
            sk::vertices::VertexMode::Triangles,
            &mesh.positions,
            &mesh.weights,
            &vec![sk::Color::WHITE; mesh.positions.len()],
            None,
        );
        let save = c.save();
        c.clip_rect(clip, None, false);
        c.draw_vertices(&vertices, sk::BlendMode::Src, &paint);
        c.restore_to_count(save);
        c.clip_rect(clip, sk::ClipOp::Difference, false);
    }
    c.draw_drrect(
        sk::RRect::new_rect(*b),
        sk::RRect::new_rect(b.with_inset((width, width))),
        sk::Paint::default().set_color(color).set_anti_alias(true),
    );
    c.restore_to_count(mark);
    true
}
