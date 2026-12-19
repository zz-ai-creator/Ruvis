//! Shared path packets. A standalone vector never allocates an object list.
//! Only viewport tiles and recorded canvases use the ordered packet variant.
pub(super) mod analytic;
pub(super) mod batch;
mod reciprocal;
pub(super) mod strips;
pub(super) use analytic::Boundary;
pub(super) mod effects;
pub(super) mod images;
pub(super) mod tables;
use super::vector::Shape;
use super::*;
pub use effects::Effect;
pub(super) use effects::apply;
use resvg::tiny_skia as sk;
#[derive(Default, Clone)]
pub(super) struct Packet(pub Vec<(Vector, Matrix)>);
pub(super) struct RasterLayer {
    #[allow(dead_code)]
    pub id: u64,
    pub pixels: Pixmap,
}
pub(super) enum Segment {
    Paths(Vector, f32, [i32; 4], Matrix, Option<Rect>),
    Layer(Arc<RasterLayer>, i32, i32, f32),
}
pub(super) enum Geometry {
    Mixed(Vec<Segment>),
    Path(Vec<Shape>),
    Packet(Packet),
    Canvas(batch::Program),
}
impl Packet {
    pub fn visual(self) -> Visual {
        Visual::Vector(Vector(Arc::new(Geometry::Packet(self))))
    }
    pub fn paint(&self, dst: &mut Pixmap, accent: u32) {
        for (v, m) in &self.0 {
            v.paint_at(dst, *m, accent);
        }
    }
}
pub(super) fn stroke_path(mut path: sk::Path, style: &sk::Stroke, scale: f32) -> Option<sk::Path> {
    if let Some(dash) = &style.dash {
        path = path.dash(dash, scale)?;
    }
    path.stroke(style, scale)
}

impl Shape {
    pub(super) fn device_boundary(&self, m: Matrix) -> Option<Boundary> {
        if let Some((center, radius)) = self.circle {
            return Boundary::circle(m, center, radius);
        }
        if self.path.len() > 5 {
            return None;
        }
        if self.raster.is_none()
            && let Some(triangle) = Boundary::triangle(&self.path, m)
        {
            return Some(triangle);
        }
        Boundary::mapped(&self.path, m)
    }
}

impl Vector {
    pub(super) fn instances(&self) -> impl Iterator<Item = (&Shape, Matrix)> {
        let parts = match self.0.as_ref() {
            Geometry::Packet(packet) => packet.0.as_slice(),
            _ => &[],
        };
        self.shapes().iter().map(|s| (s, Matrix::identity())).chain(
            parts
                .iter()
                .flat_map(|(v, m)| v.shapes().iter().map(move |s| (s, *m))),
        )
    }
    pub(super) fn paint_at(&self, target: &mut Pixmap, view: Matrix, accent: u32) {
        for (shape, m) in self.instances() {
            let color = paint::solid(shape.ink, accent);
            let device = view.pre_concat(m);
            let rgba = [
                (color >> 16) as u8,
                (color >> 8) as u8,
                color as u8,
                paint::alpha(shape.ink),
            ];
            if shape.path.len() <= 6
                && (device.kx == 0. && device.ky == 0.)
                && let Some(bounds) = effects::axis_rect(&shape.path)
            {
                let [l, t, r, b] = bounds;
                let (l, r) = (l * device.sx + device.tx, r * device.sx + device.tx);
                let (t, b) = (t * device.sy + device.ty, b * device.sy + device.ty);
                analytic::solid_rect(target, [l.min(r), t.min(b), l.max(r), t.max(b)], rgba, 1.);
                continue;
            }
            if device.is_identity()
                && let Some(raster) = shape.raster
                && raster.draw(target, &shape.path, shape.rule, rgba)
            {
                continue;
            }
            if let Some(boundary) = shape.device_boundary(device)
                && let Some(bounds) = shape.path.bounds().transform(device)
            {
                boundary.paint(target, bounds, rgba);
                continue;
            }
            if shape.raster.is_none()
                && let Some(path) = shape.path.clone().transform(device)
                && analytic::paint_outline(target, &path, shape.rule, rgba).is_some()
            {
                continue;
            }
            let mut p = sk::Paint::default();
            p.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
            target.fill_path(&shape.path, &p, shape.rule, device, None);
        }
    }
}

// D3DCompiler ps_5_0 atan2 reduces to the first octant and evaluates
// an odd polynomial. Keep the same coefficients and multiply-add order.
pub(super) fn shader_atan2(y: f32, x: f32) -> f32 {
    use core::f32::consts::{FRAC_PI_2, PI};
    let hi = x.abs().max(y.abs());
    if hi == 0. {
        return 0.;
    }
    let t = x.abs().min(y.abs()) * hi.recip();
    let s = t * t;
    let p = 0.0208351_f32.mul_add(s, -0.085133);
    let p = p.mul_add(s, 0.180141);
    let p = p.mul_add(s, -0.3302995);
    let p = p.mul_add(s, 0.999866);
    let mut a = t * p;
    if y.abs() > x.abs() {
        a = FRAC_PI_2 - a;
    }
    if x < 0. {
        a = PI - a;
    }
    a.copysign(y)
}

// Disperse RGB quantization error in raster space. The normalized 8-bit
// threshold texture is indexed by interleaving reversed coordinate bits.
pub(super) fn gradient_threshold(x: i32, y: i32) -> f32 {
    let bits = |n: i32| ((n & 1) << 4) | ((n & 2) << 1) | ((n & 4) >> 2);
    tables::DITHER[(bits(x) | (bits(y) << 1)) as usize]
}

// Approximate the fixed-function blend input for interpolated coverage.
// The blend grid has 14 fraction bits relative to the binade, with
// a fixed minimum spacing of 2^-18. For normalized products keep six
// guard bits before truncation. At the fixed spacing the GPU ramp
// truncates directly, without first rounding to the guard grid.
pub(super) fn mesh_unorm8(v: f32) -> u8 {
    let bits = v.to_bits();
    let rounded = if v < 1. / 16. {
        v
    } else {
        f32::from_bits(bits + 3 + ((bits >> 3) & 1))
    };
    truncate_unorm8(rounded)
}

/// Resolve a full-precision fragment output to the fixed-function blend grid.
pub(super) fn truncate_unorm8(v: f32) -> u8 {
    let product = if v < 1. / 16. {
        const SCALE: f32 = (1 << 18) as f32;
        (v * SCALE).floor() / SCALE
    } else {
        f32::from_bits(v.to_bits() & !0x1ff)
    };
    (product * 255.).round_ties_even() as u8
}
