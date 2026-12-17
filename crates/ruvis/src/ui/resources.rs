use super::*;
use resvg::tiny_skia::{self as sk, Transform};
/// Reusable path construction and gradient primitives.
pub use resvg::tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient as PathGradient, Paint, Path, PathBuilder, Point,
    Shader, SpreadMode, Stroke,
};
use std::collections::VecDeque;
/// Image mapping inside a retained box.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub enum ImageFit {
    /// Match both dimensions.
    #[default]
    Stretch,
    /// Center and preserve the whole image.
    Contain,
    /// Fill the box with centered cropping.
    Cover,
    /// Center without scaling.
    Natural,
}
impl ImageFit {
    pub(super) fn mapping(self, w: f32, h: f32, x: f32, y: f32) -> Transform {
        let (a, b) = (w / x, h / y);
        let k = match self {
            Self::Stretch => return Transform::from_scale(a, b),
            Self::Contain => a.min(b),
            Self::Cover => a.max(b),
            Self::Natural => 1.,
        };
        Transform::from_row(k, 0., 0., k, (w - x * k) * 0.5, (h - y * k) * 0.5)
    }
}
/// Offscreen path surface in physical pixels.
pub struct Canvas(Pixmap);
impl Canvas {
    /// Allocate a transparent canvas.
    pub fn new(w: u32, h: u32) -> Result<Self, Error> {
        if u64::from(w) * u64::from(h) > 32_000_000 {
            return Err(Error::Surface);
        }
        Pixmap::new(w, h).map(Self).ok_or(Error::Surface)
    }
    /// Fill a closed path with a solid or gradient shader.
    pub fn fill(&mut self, path: &Path, paint: &Paint<'_>, rule: FillRule) {
        self.0
            .fill_path(path, paint, rule, Transform::identity(), None)
    }
    /// Stroke a path including quadratic and cubic segments.
    pub fn stroke(&mut self, path: &Path, paint: &Paint<'_>, stroke: &Stroke) {
        self.0
            .stroke_path(path, paint, stroke, Transform::identity(), None)
    }
    /// Freeze pixels for any number of picture nodes.
    pub fn finish(self) -> Image {
        Image(Arc::new(Source::Bitmap(self.0)))
    }
}
impl Image {
    /// Decode PNG, JPEG or static WebP with a bounded output size.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.starts_with(b"\x89PNG") {
            return Self::png(bytes);
        }
        let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| Error::Image)?;
        let (w, h) = reader.into_dimensions().map_err(|_| Error::Image)?;
        let mut canvas = Canvas::new(w, h)?;
        let rgba = image::load_from_memory(bytes)
            .map_err(|_| Error::Image)?
            .into_rgba8();
        for (dst, c) in canvas.0.pixels_mut().iter_mut().zip(rgba.pixels()) {
            let [r, g, b, a] = c.0;
            *dst = sk::ColorU8::from_rgba(r, g, b, a).premultiply()
        }
        Ok(canvas.finish())
    }
    /// Decode away from the UI thread. The callback runs on the worker.
    pub fn decode_async(
        bytes: Vec<u8>,
        ready: impl FnOnce(Result<Image, Error>) + Send + 'static,
    ) -> std::io::Result<std::thread::JoinHandle<()>> {
        std::thread::Builder::new().spawn(move || ready(Self::decode(&bytes)))
    }
}
/// Least-recently-used decoded image cache bounded by bitmap bytes.
pub struct ImageCache {
    budget: usize,
    used: usize,
    entries: VecDeque<(String, Image, usize)>,
}
impl ImageCache {
    /// Set the retained pixel budget.
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            used: 0,
            entries: Default::default(),
        }
    }
    /// Pixel payload retained by this cache.
    pub fn bytes(&self) -> usize {
        self.used
    }
    /// Return a shared image. Keys identify immutable resource versions.
    pub fn load(&mut self, key: &str, data: &[u8]) -> Result<Image, Error> {
        if let Some(i) = self.entries.iter().position(|e| e.0 == key) {
            let entry = self.entries.remove(i).unwrap();
            let img = entry.1.clone();
            self.entries.push_back(entry);
            return Ok(img);
        }
        let img = Image::decode(data)?;
        let Source::Bitmap(p) = img.0.as_ref() else {
            return Err(Error::Image);
        };
        let bytes = p.data().len();
        if bytes <= self.budget {
            while self.used > self.budget - bytes {
                self.used -= self.entries.pop_front().unwrap().2
            }
            self.entries.push_back((key.into(), img.clone(), bytes));
            self.used += bytes
        }
        Ok(img)
    }
}
impl Scene {
    /// Update bitmap and vector fit without changing measurement.
    pub fn set_image_fit(&mut self, h: Handle, fit: ImageFit) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].fit != fit {
            self.nodes.get_mut(&h.1).unwrap().fit = fit;
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Clip a subtree and its pointer region to a uniform logical radius.
    pub fn set_clip_radius(&mut self, h: Handle, radius: f32) -> Result<(), Error> {
        self.check(h)?;
        if !radius.is_finite() || radius < 0. {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].clip_radius != radius {
            self.nodes.get_mut(&h.1).unwrap().clip_radius = radius;
            self.invalidate_style(h);
        }
        Ok(())
    }
}
