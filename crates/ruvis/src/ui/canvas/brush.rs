use super::*;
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
/// RGB quantization for gradient stops interpolated into an 8-bit canvas.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum GradientDither {
    /// Quantize directly, without dithering.
    #[default]
    Off,
    /// Use a fixed 8 by 8 threshold texture in backing coordinates.
    Ordered,
    /// Use the drawing backend's own dither pattern and quantization.
    Native,
}
/// Ordered straight RGBA8 stops. Equal offsets form hard edges.
#[derive(Clone)]
pub struct Gradient {
    pub(in crate::ui) dither: GradientDither,
    pub(in crate::ui) geometry: Geometry,
    pub(in crate::ui) stops: Vec<(f32, Rgba)>,
}
impl Gradient {
    fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            dither: GradientDither::Off,
            stops: Vec::new(),
        }
    }
    /// Enable ordered RGB dithering in backing coordinates. Disabled by
    /// default to preserve exact channel interpolation for pixel queries.
    pub fn set_dither(&mut self, enabled: bool) {
        self.dither = if enabled {
            GradientDither::Ordered
        } else {
            GradientDither::Off
        };
    }
    /// Select a dither policy. Native output can vary across devices.
    pub fn set_dither_mode(&mut self, mode: GradientDither) {
        self.dither = mode;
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
        self.materialize();
        let pattern = Brush::Pattern(image.clone(), Repeat::None, Matrix::identity());
        if !skia_cpu::canvas_path(
            &mut self.pixels,
            &self.state,
            path,
            FillRule::Winding,
            (&pattern, m),
            false,
            None,
        ) {
            return Err(Error::Surface);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projected(mut gradient: Gradient) -> Canvas2D {
        gradient.set_dither(true);
        draw_gradient(gradient)
    }

    fn draw_gradient(mut gradient: Gradient) -> Canvas2D {
        gradient.add_stop(0., [255, 0, 0, 255]).unwrap();
        gradient.add_stop(1., [0, 0, 255, 255]).unwrap();
        let mut canvas = Canvas2D::new(64, 64).unwrap();
        canvas.state.fill = Brush::Gradient(gradient);
        canvas.fill_rect([0., 0., 64., 64.]);
        canvas
    }

    #[test]
    #[allow(deprecated)]
    fn dithered_projection_matches_skia_for_every_pixel() {
        use skia_safe as sk;
        let colors = [sk::Color::RED, sk::Color::BLUE];
        let stops = [0., 1.];
        let clamp = sk::TileMode::Clamp;
        for (gradient, shader) in [
            (
                Gradient::linear([0., 0.], [64., 0.]),
                sk::gradient_shader::linear(
                    ((0., 0.), (64., 0.)),
                    colors.as_slice(),
                    Some(stops.as_slice()),
                    clamp,
                    None,
                    None,
                ),
            ),
            (
                Gradient::conic([32., 32.], 0.),
                sk::gradient_shader::sweep(
                    (32., 32.),
                    colors.as_slice(),
                    Some(stops.as_slice()),
                    clamp,
                    None,
                    None,
                    None,
                ),
            ),
        ] {
            let mut expected = Pixmap::new(64, 64).unwrap();
            assert!(skia_cpu::on_pixmap(&mut expected, |c| {
                let mut paint = sk::Paint::default();
                paint
                    .set_shader(shader.unwrap())
                    .set_dither(true)
                    .set_anti_alias(true);
                c.draw_rect(sk::Rect::from_wh(64., 64.), &paint);
            }));
            let mut gradient = gradient;
            gradient.set_dither_mode(GradientDither::Native);
            assert_eq!(
                draw_gradient(gradient).premultiplied_pixels(),
                expected.data()
            );
        }
    }

    #[test]
    fn dithered_projection_matches_chrome_rgba8() {
        let sample = |canvas: &Canvas2D, x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            <[u8; 4]>::try_from(&canvas.premultiplied_pixels()[i..i + 4]).unwrap()
        };
        let linear = projected(Gradient::linear([0., 0.], [64., 0.]));
        let conic = projected(Gradient::conic([32., 32.], 0.));
        assert_eq!(
            [
                sample(&linear, 0, 0),
                sample(&linear, 43, 0),
                sample(&conic, 10, 14)
            ],
            [[253, 0, 2, 255], [81, 0, 173, 255], [99, 0, 155, 255]]
        );
    }
}
