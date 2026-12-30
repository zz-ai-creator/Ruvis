//! Immediate drawing in backing pixels. The path is independent of saved state.
//!
//! ```
//! # #[cfg(windows)] include!(concat!(env!("CARGO_MANIFEST_DIR"),"/build_support/doctest.rs"));
//! use ruvis::ui::{Canvas2D,canvas::Brush};
//! let mut c = Canvas2D::new(120, 60).unwrap();
//! c.state.fill = Brush::Solid([16, 80, 160, 255]);
//! c.fill_rect([8., 8., 104., 44.]);
//! assert_eq!(c.get_image_data([12,12],[1,1]).unwrap(), [16,80,160,255]);
//! let image = c.finish();
//! ```
pub use super::resources::{Stroke, StrokeDash};
use super::*;
use crate::ui::graphics as sk;
pub use sk::{FillRule, LineCap, LineJoin, Path, PathBuilder};
pub(super) mod brush;
mod export;
pub use export::Encoding;
#[cfg(not(target_arch = "wasm32"))]
mod worker;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::{FrameWorker, WorkerFrame};
/// Color filter constructors for the ordered effect chain.
pub mod filters;
mod lettering;
mod paths;
pub(super) mod program;
mod recording;
mod resources;
pub use self::resources::{CanvasFallback, CanvasStats};
pub use brush::{Brush, Gradient, GradientDither, Repeat};
pub use lettering::{Baseline, Font, Metrics};
pub use recording::CanvasSubmission;
type P = [f32; 2];
type Box4 = [f32; 4];
type Rgba = [u8; 4];
fn map(m: Matrix, [x, y]: P) -> P {
    let mut p = sk::Point::from_xy(x, y);
    m.map_point(&mut p);
    [p.x, p.y]
}
fn valid_size([w, h]: [u32; 2]) -> Result<usize, Error> {
    let n = w as u64 * h as u64;
    if n == 0 || n > 32_000_000 {
        return Err(Error::Surface);
    }
    Ok(n as usize * 4)
}
/// Properties copied by save, including the current clipping region.
#[derive(Clone)]
pub struct State {
    /// User to backing pixel transform.
    pub transform: Matrix,
    /// Fill paint.
    pub fill: Brush,
    /// Stroke paint.
    pub stroke: Brush,
    /// Width, join, cap, miter limit and optional dashes.
    pub line: Stroke,
    /// Overall opacity in 0..=1.
    pub alpha: f32,
    /// Source corresponds to copy and Plus to lighter.
    pub composite: BlendMode,
    /// Shadow offset, blur radius and color in backing pixels.
    pub shadow: Option<(P, f32, Ink)>,
    /// Ordered filters in backing pixels.
    pub filters: Vec<Effect>,
    /// Color used by Ink::Accent.
    pub accent: u32,
    /// Bilinear image and pattern sampling.
    pub smoothing: bool,
    /// Single-line text settings.
    pub font: Font,
    /// Request Skia raster masks for small, axis-aligned solid text.
    /// Accelerated canvases composite the masks as images. Defaults to false.
    pub text_masks: bool,
    pub(super) clip_paths: Vec<(Option<Path>, FillRule)>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            transform: Matrix::identity(),
            fill: Brush::Solid([0, 0, 0, 255]),
            stroke: Brush::Solid([0, 0, 0, 255]),
            line: Stroke {
                miter_limit: 10.,
                ..Stroke::default()
            },
            alpha: 1.,
            composite: BlendMode::SourceOver,
            shadow: None,
            filters: Vec::new(),
            accent: 0,
            smoothing: true,
            font: Font::default(),
            text_masks: false,
            clip_paths: Vec::new(),
        }
    }
}
/// Immediate software context. Snapshot or finish to present as a scene picture.
pub struct Canvas2D {
    pub(super) pixels: Pixmap,
    resources: resources::Resources,
    recording: Option<recording::Recording>,
    /// Currently active drawing properties.
    pub state: State,
    stack: Vec<State>,
    path: PathBuilder,
    start: Option<P>,
    circle: Option<primitives::Boundary>,
    current: Option<P>,
    pub(super) fonts: Option<text::FontSystem>,
}
impl Canvas2D {
    /// Allocate an immediate canvas with Skia rasterization for supported paths.
    pub fn new_skia(width: u32, height: u32) -> Result<Self, Error> {
        Self::new(width, height)
    }
    /// Physical dimensions covering a logical box at the specified pixel scale.
    /// Round outward once. Canvas limits are enforced by the selected constructor.
    pub fn covering_size(logical: [f32; 2], scale: f32) -> Option<[u32; 2]> {
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        let size = logical.map(|n| (n * scale).ceil());
        size.iter()
            .all(|&n| n > 0. && n < u32::MAX as f32)
            .then(|| size.map(|n| n as u32))
    }
    /// Allocate up to 32 million transparent pixels.
    pub fn new(width: u32, height: u32) -> Result<Self, Error> {
        valid_size([width, height])?;
        super::prepare_text_data()?;
        Ok(Self {
            recording: None,
            resources: Default::default(),
            pixels: Pixmap::new(width, height).ok_or(Error::Surface)?,
            state: State::default(),
            stack: Vec::new(),
            path: PathBuilder::new(),
            circle: None,
            current: None,
            start: None,
            fonts: None,
        })
    }
    /// Backing width and height.
    pub fn size(&self) -> [u32; 2] {
        [self.pixels.width(), self.pixels.height()]
    }
    /// Clear pixels, stack, path and properties.
    pub fn reset(&mut self) {
        self.clear_storage();
        self.state = State::default();
        self.stack.clear();
        self.begin_path()
    }
    /// Save drawing properties. Pixels and the current path are shared across saves.
    pub fn save(&mut self) {
        self.stack.push(self.state.clone())
    }
    /// Pop drawing properties if available.
    pub fn restore(&mut self) {
        if let Some(s) = self.stack.pop() {
            self.state = s
        }
    }
    /// Append a user-space transform.
    pub fn transform(&mut self, m: Matrix) {
        if m.is_finite() {
            self.state.transform = self.state.transform.pre_concat(m)
        }
    }
    /// Translate in user units.
    pub fn translate(&mut self, x: f32, y: f32) {
        self.transform(Matrix::from_translate(x, y))
    }
    /// Scale user coordinates independently.
    pub fn scale(&mut self, x: f32, y: f32) {
        self.transform(Matrix::from_scale(x, y))
    }
    /// Clockwise angle in radians.
    pub fn rotate(&mut self, radians: f32) {
        self.transform(Matrix::from_rotate(radians.to_degrees()))
    }
    /// Restore identity.
    pub fn reset_transform(&mut self) {
        self.state.transform = Matrix::identity()
    }
    /// Replace dash intervals. Odd lists repeat and an all-zero list draws solid.
    pub fn set_line_dash(&mut self, d: &[f32], offset: f32) -> Result<(), Error> {
        if d.iter().any(|x| !x.is_finite() || *x < 0.) || !offset.is_finite() {
            return Err(Error::Invalid);
        }
        self.state.line.dash = if d.iter().all(|x| *x == 0.) {
            None
        } else {
            Some(
                StrokeDash::new(
                    if d.len() % 2 == 1 {
                        d.repeat(2)
                    } else {
                        d.to_vec()
                    },
                    offset,
                )
                .ok_or(Error::Invalid)?,
            )
        };
        Ok(())
    }
    /// Copy the current pixels into an immutable image.
    pub fn snapshot(&self) -> Image {
        self.cached_snapshot().clone()
    }
    /// Transfer pixels without copying.
    pub fn finish(mut self) -> Image {
        if let Some(snapshot) = self.resources.snapshot.take() {
            return snapshot;
        }
        self.materialize();
        Image(Arc::new(Source::Bitmap(self.pixels)))
    }
    /// Read the whole backing store in premultiplied RGBA8, top row first.
    /// Recorded commands are replayed into the cached software snapshot.
    pub fn premultiplied_pixels(&self) -> &[u8] {
        self.read_pixels().data()
    }
    /// Read straight RGBA8, with transparent black outside the bitmap.
    pub fn get_image_data(&self, at: [i32; 2], size: [u32; 2]) -> Result<Vec<u8>, Error> {
        let mut data = std::vec![0;valid_size(size)?];
        if self.read_region(at, size, &mut data) {
            return Ok(data);
        }
        skia_cpu::read_rgba(self.read_pixels(), at, size, &mut data)?;
        Ok(data)
    }
    /// Write straight RGBA8 directly. Drawing state is ignored.
    pub fn put_image_data(
        &mut self,
        at: [i32; 2],
        size: [u32; 2],
        data: &[u8],
    ) -> Result<(), Error> {
        if valid_size(size)? != data.len() {
            return Err(Error::Invalid);
        }
        if self.recording.as_ref().is_some_and(|r| !r.raster) {
            self.resources.fallback(CanvasFallback::PixelAccess);
        }
        self.materialize();
        skia_cpu::write_rgba(&mut self.pixels, at, size, data)
    }
}
