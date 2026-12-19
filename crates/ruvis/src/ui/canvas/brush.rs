use super::*;
use core::f32::consts::TAU;
/// Tiling outside the source image.
#[derive(Clone, Copy, PartialEq)]
pub enum Repeat {
    /// Repeat both axes.
    Both,
    /// Repeat horizontally.
    X,
    /// Repeat vertically.
    Y,
    /// Transparent outside the image.
    None,
}
#[derive(Clone)]
pub(in crate::ui) enum Geometry {
    Linear(P, P),
    Radial(P, f32, P, f32),
    Conic(P, f32),
}
/// Ordered straight RGBA8 stops. Equal offsets form hard edges.
#[derive(Clone)]
pub struct Gradient {
    pub(in crate::ui) dither: bool,
    pub(in crate::ui) geometry: Geometry,
    pub(in crate::ui) stops: Vec<(f32, Rgba)>,
}
impl Gradient {
    fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            dither: false,
            stops: Vec::new(),
        }
    }
    /// Enable ordered RGB dithering in backing coordinates. Disabled by
    /// default to preserve exact channel interpolation for pixel queries.
    pub fn set_dither(&mut self, enabled: bool) {
        self.dither = enabled
    }
    /// Gradient along a line segment.
    pub fn linear(start: P, end: P) -> Self {
        Self::new(Geometry::Linear(start, end))
    }
    /// Two moving circles. Negative radii are invalid.
    pub fn radial(a: P, r: f32, b: P, s: f32) -> Result<Self, Error> {
        if !r.is_finite() || !s.is_finite() || r < 0. || s < 0. {
            return Err(Error::Invalid);
        }
        Ok(Self::new(Geometry::Radial(a, r, b, s)))
    }
    /// Clockwise sweep starting at the given angle from the positive horizontal axis.
    pub fn conic(center: P, radians: f32) -> Self {
        Self::new(Geometry::Conic(center, radians))
    }
    /// Add a color at a normalized offset.
    pub fn add_stop(&mut self, at: f32, color: Rgba) -> Result<(), Error> {
        if !(0.0..=1.).contains(&at) {
            return Err(Error::Invalid);
        }
        let i = self.stops.partition_point(|s| s.0 <= at);
        self.stops.insert(i, (at, color));
        Ok(())
    }
    fn sample(&self, p: P, threshold: f32) -> Rgba {
        self.covered(p, threshold, 1.)
    }
    fn covered(&self, [x, y]: P, threshold: f32, coverage: f32) -> Rgba {
        let t = match self.geometry {
            Geometry::Linear([a, b], [c, d]) => {
                let (u, v) = (c - a, d - b);
                // Skia linear layout advances the projected parameter before
                // selecting color stops, including coincident hard stops.
                let projected = ((x - a) * u + (y - b) * v) / (u * u + v * v);
                if self.dither {
                    projected + 1e-5
                } else {
                    projected
                }
            }
            Geometry::Conic([a, b], angle) if self.dither => {
                (primitives::shader_atan2(y - b, x - a) - angle).rem_euclid(TAU) / TAU
            }
            Geometry::Conic([a, b], angle) => ((y - b).atan2(x - a) - angle).rem_euclid(TAU) / TAU,
            Geometry::Radial([a, b], r, [c, d], s) => {
                let (u, v, w) = (c - a, d - b, s - r);
                let (px, py) = (x - a, y - b);
                let aa = u * u + v * v - w * w;
                let bb = px * u + py * v + r * w;
                let cc = px * px + py * py - r * r;
                if aa == 0. {
                    let t = cc / (2. * bb);
                    if r + w * t < 0. {
                        return [0; 4];
                    }
                    t
                } else {
                    let det = (bb * bb - aa * cc).sqrt();
                    let t = (bb + det.copysign(aa)) / aa;
                    if r + w * t >= 0. {
                        t
                    } else {
                        let other = (bb - det.copysign(aa)) / aa;
                        if r + w * other < 0. {
                            return [0; 4];
                        }
                        other
                    }
                }
            }
        };
        if !t.is_finite() || self.stops.is_empty() {
            return [0; 4];
        }
        let resolve = |a: Rgba, b: Rgba, u: f32| {
            if !self.dither {
                return premix(a, b, u);
            }
            let value = |i: usize| a[i] as f32 + (b[i] as f32 - a[i] as f32) * u;
            core::array::from_fn(|i| {
                if i == 3 {
                    return if coverage == 1. {
                        value(i).round() as u8
                    } else {
                        primitives::truncate_unorm8(value(i) / 255. * coverage)
                    };
                }
                let v = ((value(i) + threshold - 0.5) / 255.).clamp(0., 1.) * coverage;
                if coverage == 1. {
                    primitives::mesh_unorm8(v)
                } else {
                    primitives::truncate_unorm8(v)
                }
            })
        };
        let i = self.stops.partition_point(|s| s.0 <= t);
        if i == 0 {
            return resolve(self.stops[0].1, self.stops[0].1, 0.);
        }
        let (lo, a) = self.stops[i - 1];
        let Some(&(hi, b)) = self.stops.get(i) else {
            return resolve(a, a, 0.);
        };
        resolve(a, b, (t - lo) / (hi - lo))
    }
    pub(super) fn paint_rect(&self, layer: &mut Pixmap, bounds: Box4, m: Matrix) -> Option<()> {
        let inv = m.invert()?;
        let [l, t, r, b] = bounds;
        let w = layer.width() as usize;
        for y in t as usize..(layer.height() as usize).min(b.ceil() as usize) {
            for x in l as usize..w.min(r.ceil() as usize) {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let cov = primitives::strips::rect(bounds, p);
                let color = self.covered(
                    map(inv, p),
                    primitives::gradient_threshold(x as i32, y as i32),
                    cov,
                );
                let i = (y * w + x) * 4;
                layer.data_mut()[i..i + 4].copy_from_slice(&color);
            }
        }
        Some(())
    }
}
use primitives::images::{premix, raster, sample};
/// Paint in current user coordinates.
#[derive(Clone)]
pub enum Brush {
    /// Straight RGBA8.
    Solid(Rgba),
    /// Linear, two-circle radial or conic.
    Gradient(Gradient),
    /// Image tiles with an additional source-to-user transform.
    Pattern(Image, Repeat, Matrix),
}
fn premultiply([r, g, b, a]: Rgba) -> Rgba {
    let p = sk::ColorU8::from_rgba(r, g, b, a).premultiply();
    [p.red(), p.green(), p.blue(), a]
}
fn shade(
    mut layer: Pixmap,
    mask: &sk::Mask,
    m: Matrix,
    shader: impl Fn(P, i32, i32) -> Rgba,
) -> Option<Pixmap> {
    let inverse = m.invert()?;
    let w = mask.width();
    for (i, &a) in mask.data().iter().enumerate() {
        if a == 0 {
            continue;
        }
        let p = map(
            inverse,
            [(i % w as usize) as f32 + 0.5, (i / w as usize) as f32 + 0.5],
        );
        let color = shader(p, (i % w as usize) as i32, (i / w as usize) as i32)
            .map(|v| ((v as u16 * a as u16 + 127) / 255) as u8);
        layer.data_mut()[4 * i..4 * i + 4].copy_from_slice(&color);
    }
    Some(layer)
}
impl Brush {
    pub(super) fn layer(
        &self,
        layer: Pixmap,
        mask: &sk::Mask,
        m: Matrix,
        smooth: bool,
        pad: u32,
    ) -> Option<Pixmap> {
        match self {
            Self::Solid(c) => {
                let color = premultiply(*c);
                shade(layer, mask, Matrix::identity(), |_, _, _| color)
            }
            Self::Gradient(g) => shade(layer, mask, m, |p, x, y| {
                premultiply(g.sample(
                    p,
                    primitives::gradient_threshold(x - pad as i32, y - pad as i32),
                ))
            }),
            Self::Pattern(img, repeat, t) => {
                let pixels = raster(img)?;
                shade(layer, mask, m.pre_concat(*t), |p, _, _| {
                    sample(&pixels, p, Some(*repeat), smooth)
                })
            }
        }
    }
}
fn normalize([x, y, w, h]: Box4) -> Box4 {
    [x.min(x + w), y.min(y + h), w.abs(), h.abs()]
}
impl Canvas2D {
    /// Draw an entire image at its intrinsic size.
    pub fn draw_image_at(&mut self, image: &Image, [x, y]: P) -> Result<(), Error> {
        let [w, h] = image.intrinsic_size();
        self.draw_image(image, None, [x, y, w, h])
    }
    /// Draw a cropped or full image into a destination rectangle. Rectangles use x, y, width, height.
    pub fn draw_image(
        &mut self,
        image: &Image,
        source: Option<Box4>,
        dest: Box4,
    ) -> Result<(), Error> {
        let [iw, ih] = image.intrinsic_size();
        let src = source.unwrap_or([0., 0., iw, ih]);
        if src.iter().chain(&dest).any(|v| !v.is_finite()) {
            return Err(Error::Invalid);
        }
        let [x, y, w, h] = normalize(src);
        let [u, v, dw, dh] = normalize(dest);
        let (left, top) = (x.max(0.), y.max(0.));
        let Some(r) = sk::Rect::from_xywh(left, top, (x + w).min(iw) - left, (y + h).min(ih) - top)
        else {
            return Ok(());
        };
        if dw == 0. || dh == 0. {
            return Ok(());
        }
        let m = self
            .state
            .transform
            .pre_translate(u, v)
            .pre_scale(dw / w, dh / h)
            .pre_translate(-x, -y);
        let Some(path) = PathBuilder::from_rect(r).transform(m) else {
            return Ok(());
        };
        if self.record_image(&path, image, m) {
            return Ok(());
        }
        self.image_layer(&path, image, m)
    }
    pub(in crate::ui) fn image_layer(
        &mut self,
        path: &Path,
        image: &Image,
        m: Matrix,
    ) -> Result<(), Error> {
        let pad = self.padding();
        let mask = self
            .resources
            .coverage(self.size(), Some(path), FillRule::Winding, pad);
        let m = Matrix::from_translate(pad as f32, pad as f32).pre_concat(m);
        let pixels = raster(image).ok_or(Error::Surface)?;
        let buf = self.resources.layer(&mask).ok_or(Error::Surface)?;
        let layer = shade(buf, &mask, m, |p, _, _| {
            sample(&pixels, p, None, self.state.smoothing)
        });
        self.resources.recycle_mask(mask);
        if let Some(layer) = layer {
            self.composite(layer, None)
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dithered_projection_matches_chrome_rgba8() {
        let sample = |mut gradient: Gradient, x: i32, y: i32| {
            gradient.set_dither(true);
            gradient.add_stop(0., [255, 0, 0, 255]).unwrap();
            gradient.add_stop(1., [0, 0, 255, 255]).unwrap();
            gradient.sample(
                [x as f32 + 0.5, y as f32 + 0.5],
                primitives::gradient_threshold(x, y),
            )
        };
        let linear = Gradient::linear([0., 0.], [64., 0.]);
        assert_eq!(sample(linear.clone(), 0, 0), [253, 0, 2, 255]);
        assert_eq!(sample(linear, 43, 0), [81, 0, 173, 255]);
        assert_eq!(
            sample(Gradient::conic([32., 32.], 0.), 10, 14),
            [99, 0, 155, 255]
        );
    }
}
