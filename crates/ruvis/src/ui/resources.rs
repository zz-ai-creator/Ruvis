use super::*;
use std::collections::VecDeque;
use tiny_skia::Transform;
/// Reusable path construction and gradient primitives.
pub use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient as PathGradient, Paint, Path,
    PathBuilder, Point, Shader, SpreadMode, Stroke,
};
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
    /// Preserve natural dimensions unless containment requires shrinking.
    ScaleDown,
}
impl ImageFit {
    pub(super) fn mapping(
        self,
        w: f32,
        h: f32,
        [x, y]: [f32; 2],
        scale: f32,
        [px, py]: [f32; 2],
    ) -> Transform {
        let (a, b) = (w / x, h / y);
        let k = match self {
            Self::Stretch => return Transform::from_scale(a, b),
            Self::Contain => a.min(b),
            Self::Cover => a.max(b),
            Self::Natural => scale,
            Self::ScaleDown => scale.min(a).min(b),
        };
        Transform::from_row(k, 0., 0., k, (w - x * k) * px, (h - y * k) * py)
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
    /// Copy straight RGBA8 rows into a premultiplied bitmap.
    pub fn from_rgba8(w: u32, h: u32, bytes: &[u8]) -> Result<Self, Error> {
        if u64::from(w) * u64::from(h) > 32_000_000
            || bytes.len() as u64 != 4 * u64::from(w) * u64::from(h)
        {
            return Err(Error::Invalid);
        }
        let mut pix = Pixmap::new(w, h).ok_or(Error::Surface)?;
        for (dst, src) in pix.pixels_mut().iter_mut().zip(bytes.as_chunks::<4>().0) {
            *dst = tiny_skia::ColorU8::from_rgba(src[0], src[1], src[2], src[3]).premultiply();
        }
        Ok(Self(Arc::new(Source::Bitmap(pix))))
    }
    /// Intrinsic dimensions in logical pixels before layout.
    pub fn intrinsic_size(&self) -> [f32; 2] {
        match self.0.as_ref() {
            Source::Bitmap(p) => [p.width() as f32, p.height() as f32],
            #[cfg(feature = "svg")]
            Source::Vector(t, _, _) => [t.size().width(), t.size().height()],
        }
    }
    /// Decode a PNG, JPEG, static WebP or UTF-8 SVG.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.starts_with(b"\x89PNG") {
            return Self::png(bytes);
        }
        let xml = bytes
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(bytes)
            .trim_ascii_start();
        if xml.starts_with(b"<") {
            return Self::svg(xml);
        }
        #[cfg(not(any(feature = "jpeg", feature = "webp")))]
        return Err(Error::Image);
        #[cfg(any(feature = "jpeg", feature = "webp"))]
        Self::decode_extra(bytes)
    }
    #[cfg(any(feature = "jpeg", feature = "webp"))]
    fn decode_extra(bytes: &[u8]) -> Result<Self, Error> {
        let format = match image::guess_format(bytes) {
            #[cfg(feature = "jpeg")]
            Ok(image::ImageFormat::Jpeg) => image::ImageFormat::Jpeg,
            #[cfg(feature = "webp")]
            Ok(image::ImageFormat::WebP) => image::ImageFormat::WebP,
            #[cfg(feature = "media")]
            Ok(image::ImageFormat::Gif) => image::ImageFormat::Gif,
            _ => return Err(Error::Image),
        };
        let reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
        let (w, h) = reader.into_dimensions().map_err(|_| Error::Image)?;
        let mut canvas = Canvas::new(w, h)?;
        let rgba = image::load_from_memory_with_format(bytes, format)
            .map_err(|_| Error::Image)?
            .into_rgba8();
        for (dst, c) in canvas.0.pixels_mut().iter_mut().zip(rgba.pixels()) {
            let [r, g, b, a] = c.0;
            *dst = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply()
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
/// Live SVG handles share their tree without keeping it alive after the last
/// caller drops it. At most 1,024 entries with keys up to 4,096 bytes are kept.
/// Use an immutable version key and share via an Arc and a Mutex on workers.
pub struct ImageCache {
    budget: usize,
    used: usize,
    entries: VecDeque<(String, CachedImage, usize)>,
}
enum CachedImage {
    Bitmap(Image),
    #[cfg(feature = "svg")]
    Vector(std::sync::Weak<Source>),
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
    pub(super) fn visit_bitmaps(&self, mut visit: impl FnMut(&Image)) {
        for (_, entry, _) in &self.entries {
            match entry {
                CachedImage::Bitmap(img) => visit(img),
                #[cfg(feature = "svg")]
                CachedImage::Vector(_) => {}
            }
        }
    }
    /// Pixel payload retained by this cache.
    pub fn bytes(&self) -> usize {
        self.used
    }
    /// Resize the pixel budget immediately, retaining the most recently used images.
    /// Zero also drops weak SVG entries. Live image handles remain valid.
    pub fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
        while self.used > bytes || (bytes == 0 && !self.entries.is_empty()) {
            self.used -= self.entries.pop_front().unwrap().2;
        }
    }
    /// Return a shared image. Keys identify immutable resource versions.
    pub fn load(&mut self, key: &str, data: &[u8]) -> Result<Image, Error> {
        if let Some(i) = self.entries.iter().rposition(|e| e.0 == key) {
            let entry = self.entries.remove(i).unwrap();
            let existing = match &entry.1 {
                CachedImage::Bitmap(img) => Some(img.clone()),
                #[cfg(feature = "svg")]
                CachedImage::Vector(tree) => tree.upgrade().map(Image),
            };
            if let Some(img) = existing {
                self.entries.push_back(entry);
                return Ok(img);
            }
            self.used -= entry.2;
        }
        let img = Image::decode(data)?;
        // SVG trees have no reliable heap-size metric. Share live trees without
        // extending their lifetime. Bound keys and metadata separately.
        let (entry, bytes) = match img.0.as_ref() {
            Source::Bitmap(p) => (CachedImage::Bitmap(img.clone()), p.data().len()),
            #[cfg(feature = "svg")]
            Source::Vector(..) => (CachedImage::Vector(Arc::downgrade(&img.0)), 0),
        };
        if self.budget > 0 && bytes <= self.budget && key.len() <= 4096 {
            while self.used > self.budget - bytes || self.entries.len() >= 1024 {
                self.used -= self.entries.pop_front().unwrap().2
            }
            self.entries.push_back((key.into(), entry, bytes));
            self.used += bytes;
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
    /// Position the image within free space. Center is [0.5, 0.5].
    pub fn set_image_position(&mut self, h: Handle, position: [f32; 2]) -> Result<(), Error> {
        self.check(h)?;
        if !position.into_iter().all(f32::is_finite) {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].image_position != position {
            self.nodes.get_mut(&h.1).unwrap().image_position = position;
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Set the color beneath a picture, including transparent letterbox areas.
    pub fn set_image_background(
        &mut self,
        h: Handle,
        background: Option<Ink>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].image_background != background {
            self.nodes.get_mut(&h.1).unwrap().image_background = background;
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Resolve a uniform clipping radius against the shorter side on each layout.
    pub fn set_clip_radius_ratio(&mut self, h: Handle, ratio: f32) -> Result<(), Error> {
        self.check(h)?;
        if !ratio.is_finite() || ratio < 0. {
            return Err(Error::Invalid);
        }
        let ratio = ratio.min(0.5);
        if self.nodes[&h.1].clip_ratio != Some(ratio) {
            self.nodes.get_mut(&h.1).unwrap().clip_ratio = Some(ratio);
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
        if self.nodes[&h.1].clip_radius != radius || self.nodes[&h.1].clip_ratio.is_some() {
            self.nodes.get_mut(&h.1).unwrap().clip_ratio = None;
            self.nodes.get_mut(&h.1).unwrap().clip_radius = radius;
            self.invalidate_style(h);
        }
        Ok(())
    }
}

#[cfg(feature = "svg")]
pub(super) struct SvgViewport {
    dimensions: [f32; 2],
    alignment: [f32; 2],
    slice: bool,
}

#[cfg(feature = "svg")]
impl SvgViewport {
    pub(super) fn parse(root: usvg::roxmltree::Node<'_, '_>) -> Option<Self> {
        use svgtypes::Align::*;
        let view = root
            .attribute("viewBox")?
            .parse::<svgtypes::ViewBox>()
            .ok()?;
        let aspect = root
            .attribute("preserveAspectRatio")
            .and_then(|a| a.parse::<svgtypes::AspectRatio>().ok())
            .unwrap_or_default();
        let alignment = match aspect.align {
            None => return Option::None,
            XMinYMin => [0., 0.],
            XMinYMid => [0., 0.5],
            XMinYMax => [0., 1.],
            XMidYMin => [0.5, 0.],
            XMidYMid => [0.5, 0.5],
            XMidYMax => [0.5, 1.],
            XMaxYMin => [1., 0.],
            XMaxYMid => [1., 0.5],
            XMaxYMax => [1., 1.],
        };
        let dimensions = [view.w as f32, view.h as f32];
        dimensions
            .iter()
            .all(|n| n.is_finite() && *n > 0.)
            .then_some(Self {
                dimensions,
                alignment,
                slice: aspect.slice,
            })
    }
    // usvg has already applied the intrinsic viewBox transform. Map that
    // viewport to the concrete object size without applying the origin twice.
    pub(super) fn mapping(&self, natural: [f32; 2], target: [f32; 2]) -> Transform {
        let scale = |[w, h]: [f32; 2]| {
            let x = w / self.dimensions[0];
            let y = h / self.dimensions[1];
            if self.slice { x.max(y) } else { x.min(y) }
        };
        let k = scale(target) / scale(natural);
        let [ax, ay] = self.alignment;
        Transform::from_row(
            k,
            0.,
            0.,
            k,
            (target[0] - natural[0] * k) * ax,
            (target[1] - natural[1] * k) * ay,
        )
    }
}
