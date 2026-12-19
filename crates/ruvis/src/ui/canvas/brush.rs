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
pub(super) enum Geometry {
    Linear(P, P),
    Radial(P, f32, P, f32),
    Conic(P, f32),
}
/// Ordered straight RGBA8 stops. Equal offsets form hard edges.
#[derive(Clone)]
pub struct Gradient {
    pub(super) geometry: Geometry,
    pub(super) stops: Vec<(f32, Rgba)>,
}
impl Gradient {
    fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            stops: Vec::new(),
        }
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
    fn sample(&self, [x, y]: P) -> Rgba {
        let t = match self.geometry {
            Geometry::Linear([a, b], [c, d]) => {
                let (u, v) = (c - a, d - b);
                ((x - a) * u + (y - b) * v) / (u * u + v * v)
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
        let i = self.stops.partition_point(|s| s.0 <= t);
        if i == 0 {
            return self.stops[0].1;
        }
        let (lo, a) = self.stops[i - 1];
        let Some(&(hi, b)) = self.stops.get(i) else {
            return a;
        };
        premix(a, b, (t - lo) / (hi - lo))
    }
}
fn premix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    core::array::from_fn(|i| (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8)
}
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
fn raster(image: &Image) -> Option<std::borrow::Cow<'_, Pixmap>> {
    match &*image.0 {
        Source::Bitmap(p) => Some(std::borrow::Cow::Borrowed(p)),
        Source::Vector(tree) => {
            let [w, h] = image.intrinsic_size().map(|v| v.ceil() as u32);
            valid_size([w, h]).ok()?;
            let mut p = Pixmap::new(w, h)?;
            resvg::render(tree, Matrix::identity(), &mut p.as_mut());
            Some(std::borrow::Cow::Owned(p))
        }
    }
}
fn sample(p: &Pixmap, [x, y]: P, repeat: Option<Repeat>, smooth: bool) -> Rgba {
    let w = p.width() as i64;
    let h = p.height() as i64;
    let at = |mut x: i64, mut y: i64| {
        if let Some(r) = repeat {
            if matches!(r, Repeat::X | Repeat::Both) {
                x = x.rem_euclid(w)
            }
            if matches!(r, Repeat::Y | Repeat::Both) {
                y = y.rem_euclid(h)
            }
            if !(0..w).contains(&x) || !(0..h).contains(&y) {
                return [0; 4];
            }
        }
        let i = 4 * (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
        p.data()[i..i + 4].try_into().unwrap()
    };
    if !smooth {
        return at(x.floor() as i64, y.floor() as i64);
    }
    let (x, y) = (x - 0.5, y - 0.5);
    let (a, b) = (x.floor() as i64, y.floor() as i64);
    let row = |j| premix(at(a, j), at(a.saturating_add(1), j), x - x.floor());
    premix(row(b), row(b.saturating_add(1)), y - y.floor())
}
fn shade(
    mut layer: Pixmap,
    mask: &sk::Mask,
    m: Matrix,
    shader: impl Fn(P) -> Rgba,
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
        let color = shader(p).map(|v| ((v as u16 * a as u16 + 127) / 255) as u8);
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
    ) -> Option<Pixmap> {
        match self {
            Self::Solid(c) => {
                let color = premultiply(*c);
                shade(layer, mask, Matrix::identity(), |_| color)
            }
            Self::Gradient(g) => shade(layer, mask, m, |p| premultiply(g.sample(p))),
            Self::Pattern(img, repeat, t) => {
                let pixels = raster(img)?;
                shade(layer, mask, m.pre_concat(*t), |p| {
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
    pub(super) fn image_layer(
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
        let layer = shade(buf, &mask, m, |p| {
            sample(&pixels, p, None, self.state.smoothing)
        });
        self.resources.recycle_mask(mask);
        if let Some(layer) = layer {
            self.composite(layer)
        }
        Ok(())
    }
}
