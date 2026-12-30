use super::*;
pub use crate::ui::graphics::Rect as PathRect;
use crate::ui::graphics::Transform;
/// Reusable path construction and gradient primitives.
pub use crate::ui::graphics::{
    Color, FillRule, LineCap, LineJoin, Path, PathBuilder, Point, SpreadMode,
};
use skia_safe as gs;
use std::collections::VecDeque;

/// Stroke style shared by vectors, Canvas2D and path hit testing.
#[derive(Clone, PartialEq, Debug)]
pub struct Stroke {
    /// Thickness in local units.
    pub width: f32,
    /// Maximum miter length in multiples of the stroke radius.
    pub miter_limit: f32,
    /// Shape at the ends of each open contour.
    pub line_cap: LineCap,
    /// Shape joining adjacent segments.
    pub line_join: LineJoin,
    /// Alternating painted and clear intervals.
    pub dash: Option<StrokeDash>,
}
impl Default for Stroke {
    fn default() -> Self {
        Self {
            width: 1.,
            miter_limit: 4.,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash: None,
        }
    }
}

/// Immutable dash intervals, shared across canvas saves and recordings.
#[derive(Clone, PartialEq, Debug)]
pub struct StrokeDash {
    pub(super) intervals: Arc<[f32]>,
    pub(super) phase: f32,
}
impl StrokeDash {
    /// Create an even, non-empty on/off sequence with a finite positive period.
    pub fn new(intervals: Vec<f32>, phase: f32) -> Option<Self> {
        if intervals.len() < 2
            || intervals.len() > i32::MAX as usize
            || intervals.len() & 1 != 0
            || !phase.is_finite()
            || intervals.iter().any(|v| !v.is_finite() || *v < 0.)
        {
            return None;
        }
        let period = intervals.iter().sum::<f32>();
        if !period.is_finite() || period <= 0. {
            return None;
        }
        Some(Self {
            intervals: intervals.into(),
            phase,
        })
    }
}

/// A color stop in the unit interval.
#[derive(Clone, Copy, Debug)]
pub struct GradientStop(f32, Color);
impl GradientStop {
    /// Create a stop clamped to the unit interval.
    pub fn new(position: f32, color: Color) -> Self {
        Self(position.clamp(0., 1.), color)
    }
}
fn rgba(c: Color) -> gs::Color4f {
    gs::Color4f::new(c.red(), c.green(), c.blue(), c.alpha())
}
/// An immutable Skia shader or a solid fill.
#[derive(Clone, Debug)]
pub enum Shader {
    /// Uniform color.
    SolidColor(Color),
    /// A shader in local path coordinates.
    Gradient(gs::Shader),
}
/// Constructs linear gradients in path coordinates.
pub struct PathGradient;
impl PathGradient {
    #[allow(clippy::new_ret_no_self)]
    /// Return a shader for a non-empty sequence of stops.
    pub fn new(
        a: Point,
        b: Point,
        stops: Vec<GradientStop>,
        spread: SpreadMode,
        transform: Transform,
    ) -> Option<Shader> {
        let mut colors = Vec::with_capacity(stops.len());
        let mut at = Vec::with_capacity(stops.len());
        let mut last = 0f32;
        for GradientStop(x, c) in stops {
            colors.push(gs::Color4f::from(rgba(c).to_color()));
            last = last.max(x);
            at.push(last);
        }
        let mode = match spread {
            SpreadMode::Pad => gs::TileMode::Clamp,
            SpreadMode::Reflect => gs::TileMode::Mirror,
            SpreadMode::Repeat => gs::TileMode::Repeat,
        };
        if colors.is_empty() {
            return None;
        }
        let stops = gs::gradient::Colors::new(&colors, Some(&at), mode, None);
        let gradient = gs::gradient::Gradient::new(stops, gs::gradient::Interpolation::default());
        gs::gradient::shaders::linear_gradient(
            ((a.x, a.y), (b.x, b.y)),
            &gradient,
            Some(&skia_cpu::matrix(transform)),
        )
        .map(Shader::Gradient)
    }
}
#[derive(Clone, Debug)]
/// Brush and compositing settings for a physical pixel surface.
pub struct Paint {
    /// Solid ink or gradient.
    pub shader: Shader,
    /// Smooth geometry edges.
    pub anti_alias: bool,
    /// Combine the source with existing pixels.
    pub blend_mode: BlendMode,
}
impl Default for Paint {
    fn default() -> Self {
        Self {
            shader: Shader::SolidColor(Color::BLACK),
            anti_alias: true,
            blend_mode: BlendMode::SourceOver,
        }
    }
}
impl Paint {
    /// Select a solid color.
    pub fn set_color(&mut self, c: Color) {
        self.shader = Shader::SolidColor(c);
    }
    /// Select a solid color from unpremultiplied RGBA bytes.
    pub fn set_color_rgba8(&mut self, r: u8, g: u8, b: u8, a: u8) {
        self.set_color(Color::from_rgba8(r, g, b, a));
    }
    fn native(&self) -> gs::Paint {
        let mut p = gs::Paint::default();
        match &self.shader {
            Shader::SolidColor(c) => {
                p.set_color4f(rgba(*c), None);
            }
            Shader::Gradient(sh) => {
                p.set_shader(sh.clone());
            }
        }
        p.set_anti_alias(self.anti_alias)
            .set_blend_mode(skia_cpu::blend(self.blend_mode));
        p
    }
}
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
    pub fn fill(&mut self, path: &Path, paint: &Paint, rule: FillRule) {
        let geometry = skia_cpu::device_path(path, rule, Transform::identity());
        skia_cpu::on_pixmap(&mut self.0, |c| {
            c.draw_path(&geometry, &paint.native());
        });
    }
    /// Stroke a path including quadratic and cubic segments.
    pub fn stroke(&mut self, path: &Path, paint: &Paint, stroke: &Stroke) {
        if let Some(path) = primitives::stroke_path(path.clone(), stroke, 1.) {
            self.fill(&path, paint, FillRule::Winding);
        }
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
        skia_cpu::write_rgba(&mut pix, [0, 0], [w, h], bytes)?;
        Ok(Self(Arc::new(Source::Bitmap(pix))))
    }
    /// Intrinsic dimensions in logical pixels before layout.
    pub fn intrinsic_size(&self) -> [f32; 2] {
        match self.0.as_ref() {
            Source::Bitmap(p) => [p.width() as f32, p.height() as f32],
            #[cfg(feature = "svg")]
            Source::Vector(image) => image.size,
        }
    }
    /// Decode a PNG, JPEG, static WebP or UTF-8 SVG when enabled.
    /// The animation feature also accepts the first display frame of a GIF.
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
        // Restrict each entry point even if a dependency enables extra Skia codecs.
        #[cfg(feature = "jpeg")]
        if bytes.starts_with(b"\xff\xd8\xff") {
            return Self::decode_skia(bytes, gs::codec::jpeg_decoder::decoder());
        }
        #[cfg(feature = "webp")]
        if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            return Self::decode_skia(bytes, gs::codec::webp_decoder::decoder());
        }
        #[cfg(feature = "animation")]
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Self::decode_skia(bytes, gs::codec::gif_decoder::decoder());
        }
        Err(Error::Image)
    }
    #[cfg(any(feature = "png", feature = "jpeg", feature = "webp"))]
    pub(super) fn decode_skia(
        bytes: &[u8],
        decoder: gs::codec::codecs::Decoder,
    ) -> Result<Self, Error> {
        // The seekable stream borrows the original encoded buffer until the
        // synchronous decode finishes, including the Vec moved to decode_async.
        let mut stream = std::io::Cursor::new(bytes);
        let mut codec =
            gs::Codec::from_stream(&mut stream, &[decoder], None).map_err(|_| Error::Image)?;
        Self::decode_frame(&mut codec, 0, None)
    }
    #[cfg(any(feature = "png", feature = "jpeg", feature = "webp"))]
    pub(super) fn decode_frame(
        codec: &mut gs::Codec<'_>,
        frame_index: usize,
        prior: Option<(usize, &Image)>,
    ) -> Result<Self, Error> {
        let size = codec.dimensions();
        if size.width <= 0
            || size.height <= 0
            || i64::from(size.width) * i64::from(size.height) > 32_000_000
        {
            return Err(Error::Surface);
        }
        let mut out = match prior {
            Some((_, frame)) => frame.0.bitmap().ok_or(Error::Image)?.clone(),
            None => Pixmap::new(size.width as u32, size.height as u32).ok_or(Error::Surface)?,
        };
        let info = gs::ImageInfo::new(size, gs::ColorType::RGBA8888, gs::AlphaType::Premul, None);
        let options = gs::codec::Options {
            frame_index,
            prior_frame: prior.map(|(index, _)| index),
            ..Default::default()
        };
        if codec.get_pixels_with_options(
            &info,
            out.data_mut(),
            info.min_row_bytes(),
            Some(&options),
        ) != gs::codec::Result::Success
        {
            return Err(Error::Image);
        }
        Ok(Self(Arc::new(Source::Bitmap(out))))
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
    /// Look up an immutable version before opening its source. A hit refreshes
    /// the LRU position. An expired weak vector entry is a miss.
    pub fn get(&mut self, key: &str) -> Option<Image> {
        if let Some(i) = self.entries.iter().rposition(|e| e.0 == key) {
            let entry = self.entries.remove(i).unwrap();
            let existing = match &entry.1 {
                CachedImage::Bitmap(img) => Some(img.clone()),
                #[cfg(feature = "svg")]
                CachedImage::Vector(tree) => tree.upgrade().map(Image),
            };
            if let Some(img) = existing {
                self.entries.push_back(entry);
                return Some(img);
            }
            self.used -= entry.2;
        }
        None
    }
    /// Return a shared image. Keys identify immutable resource versions.
    pub fn load(&mut self, key: &str, data: &[u8]) -> Result<Image, Error> {
        if let Some(image) = self.get(key) {
            return Ok(image);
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
    pub(super) fn parse(root: &gs::svg::Svg) -> Option<Self> {
        use gs::svg::preserve_aspect_ratio::{Align, Scale};
        let view = root.view_box()?;
        let aspect = root.preserve_aspect_ratio();
        let alignment = match aspect.align {
            Align::None => return None,
            Align::XMinYMin => [0., 0.],
            Align::XMinYMid => [0., 0.5],
            Align::XMinYMax => [0., 1.],
            Align::XMidYMin => [0.5, 0.],
            Align::XMidYMid => [0.5, 0.5],
            Align::XMidYMax => [0.5, 1.],
            Align::XMaxYMin => [1., 0.],
            Align::XMaxYMid => [1., 0.5],
            Align::XMaxYMax => [1., 1.],
        };
        let dimensions = [view.width(), view.height()];
        dimensions
            .iter()
            .all(|n| n.is_finite() && *n > 0.)
            .then_some(Self {
                dimensions,
                alignment,
                slice: aspect.scale == Scale::Slice,
            })
    }
    // Skia has already applied the intrinsic viewBox transform. Map that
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
