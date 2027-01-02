use crate::Rect;
mod composition;
mod polygon;
pub use composition::*;
mod graphics;
use crate::ui::graphics::Transform;
mod stacking;
mod style;
pub use style::*;
mod regions;
mod reuse;
use crate::ui::graphics::Pixmap;
use regions::Regions;
use std::{
    collections::HashMap,
    prelude::rust_2021::*,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use taffy::{AvailableSpace, NodeId, Size};
mod icu;
mod layout_tree;
pub use icu::{TextDataError, prepare_text_data, text_data_profile};
mod contract;
mod forms;
#[cfg(feature = "svg")]
mod svg_image;
pub use forms::NativeIndicator;
#[cfg(feature = "inspector")]
mod inspector;
#[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
mod live;
pub use contract::*;
mod clock;
mod motion;
pub use motion::*;
mod layers;
pub use layers::*;
mod foundation;
pub use foundation::*;
mod popup;
pub use popup::{
    HintOptions, OverlayAlign, OverlayCandidate, OverlayGeometry, OverlayOptions, OverlayPlacement,
    OverlayShift, OverlaySide, PopupCloseReason,
};
#[cfg(feature = "authoring")]
pub mod authoring;
/// Immediate two-dimensional drawing on an owned pixel buffer.
pub mod canvas;
/// Indexed vector scenes, cameras and transparent region rendering.
pub mod drawing;
#[cfg(feature = "animation")]
pub mod media;
pub use canvas::Canvas2D;
mod primitives;
#[cfg(feature = "text-input")]
mod resize;
/// Bitmap decoding and vector canvas primitives.
pub mod resources;
mod vector;
pub use drawing::{BlendMode, Camera, Drawing, DrawingFrame, Effect, Graphic, Matrix};
pub use vector::Vector;
pub(crate) mod surface;
#[cfg(feature = "text-input")]
pub use resize::ResizeMode;
pub use surface::{
    Surface, SurfaceBitmap, SurfaceDiagnostics, SurfaceLayout, SurfaceMapping, SurfaceTarget,
};
mod preview;
pub use preview::*;
mod callbacks;
mod flex;
mod grid;
pub use callbacks::*;
mod route;
mod rows;
pub use grid::{GridAxis, GridCell, GridRange, GridStyle, VirtualGrid};
#[cfg(feature = "svg")]
use resources::SvgViewport;
pub use resources::{Canvas, ImageCache, ImageFit};
pub use route::{Gesture, KeyInput};
mod budgets;
pub use budgets::*;
pub use rows::{RowPatch, RowStats};
mod scroll;
pub use clock::ClockId;

/// Query the Windows desktop animation preference. Other builds default to motion.
pub fn prefers_reduced_motion() -> bool {
    #[cfg(all(windows, feature = "window"))]
    {
        ruvis_surface_win::prefers_reduced_motion()
    }
    #[cfg(not(all(windows, feature = "window")))]
    {
        false
    }
}
pub use scroll::{ListAlign, ScrollChain, ScrollKey};
mod command;
mod devices;
pub use command::Edit;
#[cfg(feature = "text-input")]
mod edit;
#[cfg(feature = "text-input")]
pub use edit::EditorColors;
mod input;
mod selection;
pub use devices::*;
mod environment;
pub use environment::*;
mod intersection;
pub use intersection::IntersectionGeometry;
mod drag_effects;
pub use drag_effects::*;
#[cfg(feature = "text-input")]
pub use edit::Editor;
pub use selection::{DocumentText, SelectionChange, SelectionSnapshot};
mod backend;
mod flow;
mod inline;
pub use inline::*;
#[cfg(all(
    feature = "vulkan",
    any(windows, target_os = "macos", target_os = "linux")
))]
pub(crate) mod gpu;
#[cfg(all(
    feature = "vulkan",
    any(windows, target_os = "linux", target_os = "macos")
))]
pub use gpu::{GpuBudget, Readback, SkiaGpuRenderer};
#[cfg(all(windows, feature = "vulkan"))]
pub use ruvis_skia::{DisplayLease, PreparedDisplay};
mod paint;
mod runs;
mod skia_cpu;
mod text;
pub use input::{
    ActivationModifiers, AriaAutoComplete, AriaChecked, AriaCurrent, AriaSort, Input,
    InputModality, Role, SliderRequest, SliderValue, SpinValue, TabBoundary,
};
pub use paint::TextMetrics;
pub use runs::TextRun;
/// Flex and grid style types, using logical pixels.
pub use taffy;
pub use taffy::Style;
pub use text::Typeface;
/// Opaque node identity scoped to one scene. Removed handles stay invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Handle(u64, NodeId);

/// A solid RGB value or a live reference to the scene accent.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ink {
    /// Low 24 bits contain red, green, blue.
    Rgb(u32),
    /// Packed RRGGBBAA.
    Rgba(u32),
    /// Resolve from the current theme.
    Accent,
}
/// Decoded image data shared by any number of views.
#[derive(Clone)]
pub struct Image(Arc<Source>);
impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
enum Source {
    Bitmap(Pixmap),
    #[cfg(feature = "svg")]
    Vector(svg_image::VectorImage),
}
impl Source {
    fn bitmap(&self) -> Option<&Pixmap> {
        match self {
            Self::Bitmap(p) => Some(p),
            #[cfg(feature = "svg")]
            Self::Vector(..) => None,
        }
    }
}
impl Image {
    /// Decode a PNG once, ready for reuse.
    #[cfg(feature = "png")]
    pub fn png(data: &[u8]) -> Result<Self, Error> {
        if data.get(..8) != Some(b"\x89PNG\r\n\x1a\n")
            || data.get(12..16) != Some(b"IHDR")
            || data.len() < 24
        {
            return Err(Error::Image);
        }
        let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(data[20..24].try_into().unwrap());
        if u64::from(width) * u64::from(height) > 32_000_000 {
            return Err(Error::Surface);
        }
        Self::decode_skia(data, skia_safe::codec::png_decoder::decoder())
    }
    /// This build lacks the required image format.
    #[cfg(not(feature = "png"))]
    pub fn png(_data: &[u8]) -> Result<Self, Error> {
        Err(Error::Image)
    }
    /// Parse an SVG with external resource resolution disabled.
    #[cfg(feature = "svg")]
    pub fn svg(data: &[u8]) -> Result<Self, Error> {
        let image = svg_image::decode(data, false)?;
        Ok(Self(Arc::new(Source::Vector(image))))
    }
    /// Parse an SVG for web presentation, with external resources disabled.
    ///
    /// Pictures retain the CSS viewport phase between device pixels. Small,
    /// opaque convex paths also support device-space conic coverage.
    pub fn svg_for_web(data: &[u8]) -> Result<Self, Error> {
        #[cfg(feature = "svg")]
        {
            let image = svg_image::decode(data, true)?;
            Ok(Self(Arc::new(Source::Vector(image))))
        }
        #[cfg(not(feature = "svg"))]
        Self::svg(data)
    }
    /// This build lacks the required image format.
    #[cfg(not(feature = "svg"))]
    pub fn svg(_data: &[u8]) -> Result<Self, Error> {
        Err(Error::Image)
    }
}
/// A retained drawing primitive. Child clipping defaults to the parent bounds.
#[derive(Clone, PartialEq)]
pub enum Visual {
    /// Layout-only container.
    Empty,
    /// Filled panel with logical corner radius.
    Panel(Ink, f32),
    /// Unwrapped text, logical font size, weight and foreground.
    Text(String, f32, u16, Ink),
    /// Image scaled into its layout bounds.
    Picture(Image),
    /// A retained vector in local logical coordinates.
    Vector(Vector),
}
impl Visual {
    fn valid(&self) -> bool {
        match self {
            Self::Panel(_, r) => r.is_finite() && *r >= 0.,
            Self::Text(_, s, w, _) => {
                s.is_finite() && *s > 0. && *s <= 512. && (1..=1000).contains(w)
            }
            _ => true,
        }
    }
    fn accent(&self) -> bool {
        if let Self::Vector(v) = self {
            return v.instances().any(|(s, _)| s.ink == Ink::Accent);
        }
        matches!(
            self,
            Self::Panel(Ink::Accent, _) | Self::Text(_, _, _, Ink::Accent)
        )
    }
}
/// One typed property write.
pub enum Change {
    /// Replace content. Text and image changes can affect intrinsic size.
    Visual(Handle, Visual),
    /// Replace flex/grid layout properties.
    Layout(Handle, Box<Style>),
    /// Change the accent for all dependent nodes.
    Accent(u32),
}
/// Rejected scene operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Dead handle or a handle from another scene.
    Stale,
    /// Invalid size, scale, visual or root operation.
    Invalid,
    /// Missing or invalid data required by the text backend.
    TextData(TextDataError),
    /// Unsupported or corrupt image.
    Image,
    /// The requested physical surface is too large.
    Surface,
}
/// One entry in paint order, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draw {
    /// Retained visual to draw.
    pub node: Handle,
    /// Position and size before clipping.
    pub bounds: Rect,
    /// Visible bounds after intersecting all ancestors.
    pub clip: Rect,
}
/// Work performed in the most recent frame.
#[cfg_attr(feature = "inspector-live", derive(Clone))]
#[derive(Default, Debug)]
pub struct Stats {
    /// Always false. Unsupported submissions return an error without switching renderers.
    pub skia_fallback: bool,
    /// Number of static commands not repainted due to reusable background.
    pub retained_draws: usize,
    /// Display-list entries reused without rebuilding their paint keys.
    pub retained_keys: usize,
    /// Number of backdrop filters actually executed.
    pub skia_blurs: usize,
    /// Panels and labels rasterized by the optional Skia CPU paths.
    pub skia_draws: [usize; 2],
    /// Box shadows rasterized with Skia.
    pub skia_shadows: usize,
    /// Queue to draw entry, excluding frame work.
    pub queue_time: Option<std::time::Duration>,
    /// Host time submitting the window image to Vulkan, included in swap_time.
    pub vk_present_time: std::time::Duration,
    /// Latest available previous device sample in nanoseconds, when enabled.
    pub device_ns: Option<u32>,
    /// Frame time acquiring the warmed Skia font manager and creating the local collection.
    pub font_wait: std::time::Duration,
    /// Desktop time inside the successful present or swap call.
    pub swap_time: std::time::Duration,
    /// Software buffer copy and damage preparation, included in swap_time.
    pub copy_time: std::time::Duration,
    /// Software presentation call, including any host wait, included in swap_time.
    pub post_time: std::time::Duration,
    /// Software presentation while a Windows Skia GPU device is being prepared.
    pub provisional: bool,
    /// Time spent opening desktop GPU contexts in this submitted frame, including retries.
    pub gpu_open_time: std::time::Duration,
    /// True when the current desktop context joined a live display.
    pub gpu_display_reused: bool,
    /// Number of failed desktop submissions replayed before this frame succeeded.
    pub gpu_retries: usize,
    /// Process memory subset of program_hits.
    pub program_memory_hits: usize,
    /// Program binaries reused in this desktop context since creation.
    pub program_hits: usize,
    /// Source links in this desktop context since creation.
    pub program_links: usize,
    /// Time inside layout computation, including text leaf callbacks. Only recorded with render timing enabled.
    pub compute_time: std::time::Duration,
    /// Time resolving float exclusions and text flow. Only recorded with render timing enabled.
    pub flow_time: std::time::Duration,
    /// Time synchronizing scroll ranges and managed rows. Only recorded with render timing enabled.
    pub scroll_time: std::time::Duration,
    /// Time collecting the display list. Only recorded with render timing enabled.
    pub collect_time: std::time::Duration,
    /// Time updating and retiring anchored overlays. Only recorded with render timing enabled.
    pub popup_time: std::time::Duration,
    /// Time reconciling pointer and focus state. Only recorded with render timing enabled.
    pub reconcile_time: std::time::Duration,
    /// Layout computation passes. Only recorded with render timing enabled.
    pub layout_passes: usize,
    /// Nodes visited during display list collection, including clipped nodes. Only recorded with render timing enabled.
    pub collected: usize,
    /// Fully clipped roots whose descendants were skipped. Only recorded with render timing enabled.
    pub culled_roots: usize,
    /// Shared text measurement cache hits. Only recorded with render timing enabled.
    pub metric_hits: usize,
    /// Cacheable text measurement misses. Only recorded with render timing enabled.
    pub metric_misses: usize,
    /// Measurements ineligible for the shared cache. Only recorded with render timing enabled.
    pub metric_bypasses: usize,
    /// Text measurement entries evicted for capacity. Only recorded with render timing enabled.
    pub metric_evictions: usize,
    /// Text shaping calls during layout, including ellipsis candidates. Only recorded with render timing enabled.
    pub shape_calls: usize,
    /// Inclusive time resolving layout and collecting visible nodes when timing is enabled.
    pub layout_time: std::time::Duration,
    /// Inclusive time submitting damaged regions, excluding window presentation.
    pub paint_time: std::time::Duration,
    /// Text leaf callbacks including baseline calculation, nested in layout time.
    pub text_layout_time: std::time::Duration,
    /// Software label and editor content work, nested in paint time.
    pub text_paint_time: std::time::Duration,
    /// Active hardware renderer string for a successful Skia GPU presentation.
    #[cfg(feature = "vulkan")]
    pub gpu_renderer: Option<String>,
    /// Instanced draw calls issued by the GPU backend.
    #[cfg(feature = "vulkan")]
    pub gpu_batches: usize,
    /// Allocated RGBA8 glyph and image atlas payload.
    #[cfg(feature = "vulkan")]
    pub gpu_atlas_bytes: usize,
    /// Atlas entries replaced without resetting storage.
    #[cfg(feature = "vulkan")]
    pub gpu_atlas_replacements: usize,
    /// Existing atlas textures reset or grown during this frame.
    #[cfg(feature = "vulkan")]
    pub gpu_atlas_resets: usize,
    /// Previously packed geometry reused after atlas eviction.
    #[cfg(feature = "vulkan")]
    pub gpu_geometry_hits: usize,

    /// Whether the window uses incremental presentation.
    #[cfg(feature = "vulkan")]
    pub gpu_partial: bool,
    /// Number of atlas uploads in this frame.
    #[cfg(feature = "vulkan")]
    pub gpu_uploads: usize,
    /// Vector display records played on GPU, including repeated damage passes.
    #[cfg(feature = "vulkan")]
    pub gpu_paths: usize,
    /// Bytes uploaded into the atlas, including geometry and sprites.
    #[cfg(feature = "vulkan")]
    pub gpu_upload_bytes: usize,
    /// Subset of atlas upload bytes used by packed Canvas2D programs.
    #[cfg(feature = "vulkan")]
    pub gpu_canvas_upload_bytes: usize,
    /// Bytes uploaded for CPU-rasterized scene layers.
    #[cfg(feature = "vulkan")]
    pub gpu_layer_bytes: usize,
    /// Atlas uploads covering a subregion of an existing entry.
    #[cfg(feature = "vulkan")]
    pub gpu_partial_uploads: usize,
    /// Layer upload bytes avoided by reusing mirrored pixels.
    #[cfg(feature = "vulkan")]
    pub gpu_saved_bytes: usize,
    /// Offscreen isolation groups visited during presentation.
    #[cfg(feature = "vulkan")]
    pub gpu_isolations: usize,
    /// Logical GPU effect steps submitted without CPU pixel replay. Ganesh
    /// may fuse or split filters, masks and layer resolves in its driver.
    pub gpu_effect_passes: usize,
    /// Intermediate texture hits on this frame.
    pub gpu_effect_hits: usize,
    /// Allocated scratch storage including the retained intermediate.
    pub gpu_scratch_bytes: usize,
    /// Number of downsample levels built during this frame.
    pub gpu_blur_levels: usize,
    /// Client pixels resolved on the CPU for fallback effect tiles.
    pub gpu_effect_fallback_pixels: usize,
    /// Storage bytes for the atlas, CPU mirrors and cached program data.
    #[cfg(feature = "vulkan")]
    pub gpu_resident_bytes: usize,
    /// Diagnostic framebuffer transfer bytes, independent of atlas uploads.
    #[cfg(feature = "vulkan")]
    pub gpu_readback_bytes: usize,
    /// Reason for software fallback, if requested hardware presentation failed.
    #[cfg(feature = "vulkan")]
    pub gpu_fallback: Option<String>,
    /// Peak RGBA8 footprint of simultaneous logical isolation boxes.
    /// Ganesh may allocate a different number of physical scratch bytes.
    pub composition_bytes: usize,
    /// Reused gradient recordings across damaged regions.
    pub gradient_hits: usize,
    /// Newly generated gradient recordings.
    pub gradient_builds: usize,
    /// Backdrop buffers reused without growing their allocation.
    pub backdrop_hits: usize,
    /// Desktop draw entry through software present or GPU swap return.
    /// Includes resize and the frame hook. Excludes subsequent accessibility
    /// and IME updates. This does not measure display scanout.
    #[cfg(feature = "window")]
    pub present_time: Option<std::time::Duration>,
    /// Oldest processed Wake::input enqueue through present return.
    /// Native input and Wake::update do not start this timer.
    #[cfg(feature = "window")]
    pub queued_latency: Option<std::time::Duration>,
    /// Number of intrinsic measurement callbacks, including multiple passes.
    pub measurements: usize,
    /// Raster resource rebuilds, including new Skia glyph runs and image recordings.
    pub rasterized: usize,
    /// Entry/region intersections, including submissions batched into a single clip.
    pub painted: usize,
    /// Repaint bounds, absent on an idle frame.
    pub damage: Option<Rect>,
    /// Disjoint presentation regions, in physical pixels.
    pub regions: Vec<Rect>,
}
/// Untransformed geometry from a completed layout, independent of paint visibility.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutBoxes {
    /// Logical border-box width and height.
    pub border_size: [f32; 2],
    /// Content x and y relative to the padding edge, then logical width and height.
    pub content_rect: [f32; 4],
    /// Difference of independently snapped content edges in physical pixels.
    pub device_content_size: [u32; 2],
}

#[derive(PartialEq)]
enum PrefixSource {
    Single(Image),
    Density([Image; 2]),
}

#[derive(Clone, Copy, Default, PartialEq)]
struct ImageBox {
    insets: [[f32; 4]; 2],
    #[cfg(feature = "svg")]
    phase: [f32; 4],
}

struct Node {
    grid_box: Option<Box<grid::GridBox>>,
    pointer_excluded: bool,
    has_layout_box: bool,
    // A full walk saw an empty clip throughout this branch. Every node in a
    // certified branch carries this bit, so invalidation can stop at a gap.
    clipped_branch: bool,
    tracks: Option<Box<[Option<ClockId>; 6]>>,
    layer_density: u32,
    fit: ImageFit,
    image_box: Option<std::rc::Rc<ImageBox>>,
    // The scissor encloses whole pixels. Side colors share a continuous
    // frame whose CSS grid can land between two of those pixels.
    side_frame: Option<Box<[f32; 4]>>,
    image_background: Option<Ink>,
    image_position: [f32; 2],
    clip_ratio: Option<f32>,
    clip_children: bool,
    radial_mask: Option<Box<RadialMask>>,
    clip_radius: f32,
    gradient: Option<Box<GradientFill>>,
    positioned_paint: bool,
    #[cfg(windows)]
    gray_foreground: bool,
    separate_border_paint: bool,
    gradient_dither: bool,
    compositor_opacity: bool,
    opacity: f32,
    translate_fraction: f32,
    paint_shift: f32,
    matrix: Option<Transform>,
    affine: Affine,
    subpixel_panel: bool,
    world: Transform,
    inverse: Transform,
    transformed: bool,
    local: Option<Rect>,
    end: usize,
    z_index: i32,
    stacking_auto: bool,
    ordered_children: usize,
    decoration: Decoration,
    typography: Option<std::rc::Rc<Shaping>>,
    text_shadows: Option<Box<[Shadow]>>,
    text_style: TextStyle,
    collapse_empty_text: bool,
    runs: Vec<TextRun>,
    prefix: Option<Box<(PrefixSource, [f32; 2])>>,
    inline_flow: Option<Box<flow::Flow>>,
    flow: Option<Box<flow::Flow>>,
    shadows: Box<[Shadow]>,
    shadow_clip: Option<Rect>,
    disabled: bool,
    accessibility_hidden: bool,
    native: bool,
    native_indicator: Option<NativeIndicator>,
    themed_button: bool,
    indicator: Option<Ink>,
    progress: Option<Box<forms::Progress>>,
    focus_ring: bool,
    web_focus_ring: bool,
    automatic_outline: bool,
    inset_shadows: Box<[Shadow]>,
    background_image: Option<Box<(Image, ImageFit, [f32; 2])>>,
    border_pattern: OutlinePattern,
    background_clip: BackgroundClip,
    fill_insets: Option<Box<[f32; 4]>>,
    outline_pattern: OutlinePattern,
    effect_clip: Option<Rect>,
    inset_outline: Option<(f32, Ink)>,
    outline_offset: f32,
    outer_outline: Option<(f32, Ink)>,
    visible_axes: [bool; 2],
    selected_text: Option<std::ops::Range<usize>>,
    document_text: Option<DocumentText>,
    selected_break: bool,
    text_insets: [f32; 3],
    text_origin: [f32; 2],
    device_metrics: bool,
    text_background: Option<Ink>,
    visibility: Option<bool>,
    visible: bool,
    border_colors: Option<[Ink; 4]>,
    invalid: bool,
    #[cfg(feature = "text-input")]
    editor: Option<Box<Editor>>,
    visual: Visual,
    intrinsic: Intrinsic,
    text_basis: f32,
    picture_style: Option<(bool, Option<f32>)>,
    surface_base: Option<Box<Visual>>,
    surface_size: Option<[f32; 2]>,
    layer: Option<Box<Pixmap>>,
    draw: Option<Draw>,
    layout_bounds: [f32; 4],
    measures: usize,
}
// Reuse the existing intrinsic slot across Taffy's size and layout passes.
// Plain and wrapping labels are mutually exclusive. Only exactly representable
// single-line results fit the spare bytes beside the enum discriminant.
#[derive(Clone, Copy)]
enum Intrinsic {
    Empty,
    Plain(Size<f32>),
    Line {
        width: f32,
        advance: f32,
        height: u8,
        baseline: u8,
    },
}
const _: () = assert!(std::mem::size_of::<Intrinsic>() <= std::mem::size_of::<Option<Size<f32>>>());

impl Intrinsic {
    fn line(self, constraint: Option<f32>) -> Option<paint::LeafMetrics> {
        if let Self::Line {
            width,
            advance,
            height,
            baseline,
        } = self
            && constraint == Some(width)
        {
            let first = Some(f32::from(baseline));
            return Some(paint::LeafMetrics {
                size: Size {
                    width: advance,
                    height: f32::from(height),
                },
                first,
                last: first,
            });
        }
        None
    }
    fn remember(&mut self, width: Option<f32>, m: paint::LeafMetrics) {
        if let (Some(width), Some(first)) = (width, m.first)
            && m.first == m.last
            && first == f32::from(first as u8)
            && m.size.height == f32::from(m.size.height as u8)
        {
            *self = Self::Line {
                width,
                advance: m.size.width,
                height: m.size.height as u8,
                baseline: first as u8,
            };
        }
    }
}

impl Node {
    fn simple_wrap(&self) -> bool {
        self.text_style.wrap
            && !self.text_style.ellipsis
            && self
                .typography
                .as_ref()
                .is_none_or(|t| t.spans.is_empty() && t.breaks.is_empty() && t.per_run.is_empty())
            && self.runs.is_empty()
            && self.prefix.is_none()
            && self.grid_box.is_none()
            && self.flow.is_none()
            && self.inline_flow.is_none()
            && !self.has_editor()
    }
}
// Keep rarely used paint payloads off plain nodes. Animation updates
// reuse the previous allocation until the property is cleared.
fn replace_optional<T>(slot: &mut Option<Box<T>>, next: Option<T>) {
    match (slot.as_deref_mut(), next) {
        (Some(dst), Some(value)) => *dst = value,
        (_, value) => *slot = value.map(Box::new),
    }
}

impl Node {
    // A fixed or independently stretched content width and unchanged line metrics form a
    // layout boundary for a leaf. Always invalidate Taffy's intrinsic cache
    // for a future resize. Never carry this proof over to runs or editors.
    fn stable_label(
        &self,
        stretched: bool,
        next: &Visual,
        style: &Style,
        layout: &taffy::Layout,
        fonts: &mut paint::Fonts,
    ) -> bool {
        let (
            Visual::Text(before, size, weight, ink),
            Visual::Text(after, new_size, new_weight, new_ink),
        ) = (&self.visual, next)
        else {
            return false;
        };
        if size != new_size
            || weight != new_weight
            || before.is_empty()
            || after.is_empty()
            || before == after
            || paint::alpha(*ink) != paint::alpha(*new_ink)
            || self.prefix.is_some()
            || !self.runs.is_empty()
            || self.flow.is_some()
            || self.inline_flow.is_some()
            || self.grid_box.is_some()
            || self.has_editor()
            || self.transformed
            || self.native
            || self.text_style.ellipsis
            || self.typography.as_ref().is_some_and(|p| {
                !p.spans.is_empty() || !p.breaks.is_empty() || !p.per_run.is_empty()
            })
            || layout.scrollbar_size.width != 0.
            || !stretched && style.size.width.tag() != taffy::Dimension::length(0.).tag()
            || style.aspect_ratio.is_some()
            || self.collapse_empty_text && (before.trim().is_empty() || after.trim().is_empty())
        {
            return false;
        }
        let inset = layout.padding + layout.border;
        let content = layout.size.width - inset.left - inset.right;
        let declared = if style.box_sizing == taffy::BoxSizing::ContentBox {
            content
        } else {
            layout.size.width
        };
        if content <= 0. || !stretched && declared != style.size.width.value() {
            return false;
        }
        let mut measure = |text: &str, width| {
            fonts.leaf_metrics(
                &self.typography,
                text,
                *size,
                *weight,
                &self.text_style,
                width,
                &[],
            )
        };
        let a = measure(before, None);
        let b = measure(after, None);
        if a.size.width > content
            || b.size.width > content
            || a.size.height != b.size.height
            || a.first != b.first
            || a.last != b.last
        {
            return false;
        }
        if stretched || self.text_style != TextStyle::default() {
            let x = measure(before, Some(content));
            let y = measure(after, Some(content));
            if x.size.height != y.size.height || x.first != y.first || x.last != y.last {
                return false;
            }
        }
        true
    }
    fn plain_label(&self) -> bool {
        matches!(&self.visual,Visual::Text(s,..) if !s.is_empty())
            && self.prefix.is_none()
            && self.runs.is_empty()
            && self.flow.is_none()
            && self.inline_flow.is_none()
            && self.typography.is_none()
            && self.text_style == TextStyle::default()
            && self.grid_box.is_none()
            && !self.has_editor()
    }

    fn editor_password(&self) -> bool {
        #[cfg(feature = "text-input")]
        {
            self.editor.as_ref().is_some_and(|e| e.is_password())
        }
        #[cfg(not(feature = "text-input"))]
        {
            false
        }
    }
    fn editor_accent(&self) -> bool {
        #[cfg(feature = "text-input")]
        {
            self.editor.as_ref().is_some_and(|e| {
                e.ink == Some(Ink::Accent) || matches!(e.placeholder, Some((_, Ink::Accent)))
            })
        }
        #[cfg(not(feature = "text-input"))]
        {
            false
        }
    }
    fn has_editor(&self) -> bool {
        #[cfg(feature = "text-input")]
        {
            self.editor.is_some()
        }
        #[cfg(not(feature = "text-input"))]
        {
            false
        }
    }
    // The top-left fill convention includes centers on the leading edge
    // of the expanded AA mesh. Keep overflow separate from hit testing.
    fn vector_fringe(&self) -> Option<Rect> {
        if self.transformed || self.native || self.has_editor() || self.clip_radius > 0. {
            return None;
        }
        let Visual::Vector(v) = &self.visual else {
            return None;
        };
        let primitives::Geometry::Path(shapes) = v.0.as_ref() else {
            return None;
        };
        // Only the AA fringe of contained paths can extend beyond the box.
        // An explicitly oversized path still clips at the viewport.
        let [_, _, width, height] = self.layout_bounds;
        if !shapes.iter().all(|shape| {
            let b = shape.path.bounds();
            b.left() >= 0. && b.top() >= 0. && b.right() <= width && b.bottom() <= height
        }) {
            return None;
        }
        let [l, t, r, b] = self.local?.edges();
        Rect::new(
            l.saturating_sub(1),
            t.saturating_sub(1),
            r.saturating_add(1),
            b.saturating_add(1),
        )
    }
    // A circular overflow mask may cover fragments outside the layout box.
    // Track a conservative one-pixel paint envelope, never a pointer target.
    fn disk_envelope(&self) -> Option<Rect> {
        if !self.clip_children {
            return None;
        }
        self.round_bounds()
    }
    fn round_bounds(&self) -> Option<Rect> {
        let r = match self.visual {
            Visual::Panel(_, r) => r,
            Visual::Empty => 0.,
            _ => return None,
        };
        let [_, _, w, h] = self.layout_bounds;
        let [x, y, u, v] = self.local?.edges();
        if w != h || u - x != v - y || w <= 0. {
            return None;
        }
        let radii = if self.decoration.radii == [0.; 4] {
            [r; 4]
        } else {
            self.decoration.radii
        };
        if radii != [radii[0]; 4] || radii[0] < w * 0.5 {
            return None;
        }
        Rect::new(x.saturating_sub(1), y.saturating_sub(1), u, v)
    }
    // A strongly anisotropic animation uses a bounded aspect ratio for
    // rasterization. A nonempty layer still needs at least one texel per axis.
    fn raster_ratio(&self, width: f32, height: f32) -> Option<[f32; 2]> {
        const MAX_RATIO: f32 = 5.;
        let m = self.world;
        let limit = MAX_RATIO * m.sx.min(m.sy);
        if !self.transformed
            || limit <= 0.
            || limit >= m.sx.max(m.sy)
            || m.kx != 0.
            || m.ky != 0.
            || !matches!(self.visual, Visual::Panel(..))
        {
            return None;
        }
        Some([
            (limit.max(1. / width) / m.sx).min(1.),
            (limit.max(1. / height) / m.sy).min(1.),
        ])
    }

    fn raster_envelope(&self, clip: Rect, widths: [f32; 4]) -> Option<Rect> {
        let [x, y, r, b] = self.local?.edges().map(|p| p as f32);
        let [sx, sy] = self.raster_ratio(r - x, b - y)?;
        let m = self.world;
        let extent = |[sx, sy]: [f32; 2]| {
            [
                x * m.sx + m.tx + ((r - x) * m.sx * sx).ceil() / sx,
                y * m.sy + m.ty + ((b - y) * m.sy * sy).ceil() / sy,
            ]
        };
        let [mut right, mut bottom] = extent([sx, sy]);
        // Damage must cover both possible grids when a background appears
        // or disappears behind a single border.
        if let Some(strip) =
            skia_cpu::retained::single_strip(skia_safe::Rect::new(x, y, r, b), widths)
            && let Some(ratio) = self.raster_ratio(strip.width(), strip.height())
        {
            let [u, v] = extent(ratio);
            right = right.max(u);
            bottom = bottom.max(v);
        }
        let [l, t, _, _] = clip.edges();
        Rect::new(l, t, right.ceil() as i32, bottom.ceil() as i32)
    }

    // For ordinary page boxes the parent scissor and logical edges are
    // already present. Other effects share shadow_clip and need collection.
    fn refresh_face(&mut self, painted: bool, scale: f32) -> bool {
        let [_, _, w, h] = self.layout_bounds;
        if self.transformed
            || self.paint_shift != 0.
            || self.native
            || self.has_editor()
            || w < 1.
            || h < 1.
            || self.effect_clip.is_none()
            || self.decoration != Decoration::default()
            || self.border_colors.is_some()
            || self.outer_outline.is_some()
            || self.web_focus_ring
            || self.selected_break
            || self.gradient.is_some()
            || self.background_image.is_some()
            || !self.inset_shadows.is_empty()
            || !self.shadows().is_empty()
            || self.surface_base.is_some()
            || self.border_pattern != OutlinePattern::Solid
            || self.vector_fringe().is_some()
            || self.disk_envelope().is_some()
            || !matches!(
                self.visual,
                Visual::Panel(_, 0.) | Visual::Empty | Visual::Text(..)
            )
        {
            return false;
        }
        let edges = self.native_edges(scale);
        self.side_frame =
            (painted && edges.iter().any(|x| x.fract() != 0.)).then(|| Box::new(edges));
        self.shadow_clip = self
            .arc_bounds()
            .and_then(|r| r.intersection(self.effect_clip?));
        self.clear_layer();
        true
    }

    fn panel_clip(&self, clip: Rect) -> Rect {
        if self.selected_break
            && let Some(scissor) = self.shadow_clip
        {
            return clip.bounding_box(scissor);
        }
        if let (Some(arc), Some(scissor)) = (self.arc_bounds(), self.shadow_clip)
            && let Some(fringe) = arc.intersection(scissor)
        {
            return clip.bounding_box(fringe);
        }
        clip
    }

    fn arc_bounds(&self) -> Option<Rect> {
        if let Some(&[l, t, r, b]) = self.side_frame.as_deref() {
            return Rect::new(
                l.floor() as i32,
                t.floor() as i32,
                r.ceil() as i32,
                b.ceil() as i32,
            );
        }
        if let Some(rect) = self.vector_fringe() {
            return Some(rect);
        }
        let radii = self.decoration.radii;
        if self.native
            || self.transformed
            || radii == [radii[0]; 4]
            || self.decoration.border.is_some()
            || self.border_colors.is_some()
            || self.gradient.is_some()
            || self.shift_phase() != 0.
            || !matches!(self.visual, Visual::Panel(_, _))
        {
            return None;
        }
        let [l, t, r, b] = self.local?.edges();
        Rect::new(l.saturating_sub(1), t.saturating_sub(1), r, b)
    }

    // Pixel centers on the left edge are inside a half-open box.
    fn shift_pixels(physical: f32) -> f32 {
        (physical - 0.5).ceil()
    }
    fn shift_phase(&self) -> f32 {
        self.paint_shift - Self::shift_pixels(self.paint_shift)
    }
    // Layout allocates integer physical pixels. Native vectors keep
    // the subpixel remainder of the scaled logical bounds inside that clip.
    fn native_edges(&self, scale: f32) -> [f32; 4] {
        let [x, y, w, h] = self.layout_bounds;
        if self.transformed || w < 1. || h < 1. {
            return self.paint_edges();
        }
        let dx = self.paint_shift;
        let device = |v: f32| (v + 0.5).floor() * scale;
        [device(x) + dx, device(y), device(x + w) + dx, device(y + h)]
    }
    // Retain an integer envelope for damage but sample the logical contour.
    fn continuous_panel(&self) -> bool {
        self.subpixel_panel
            && self.affine.degrees != 0.
            && self.matrix.is_none()
            && matches!(self.visual, Visual::Panel(_, r) if r > 0.)
            && self.decoration == Decoration::default()
            && self.border_colors.is_none()
            && self.gradient.is_none()
            && self.background_image.is_none()
            && self.shadows().is_empty()
            && self.inset_shadows.is_empty()
            && !self.has_editor()
            && !self.native
    }
    fn panel_edges(&self, scale: f32) -> [f32; 4] {
        let [x, y, w, h] = self.layout_bounds;
        let dx = Self::shift_pixels(self.paint_shift);
        [
            x * scale + dx,
            y * scale,
            (x + w) * scale + dx,
            (y + h) * scale,
        ]
    }
    fn paint_edges(&self) -> [f32; 4] {
        let [l, t, r, b] = self.local.unwrap().edges().map(|v| v as f32);
        let phase = self.shift_phase();
        [l + phase, t, r + phase, b]
    }

    fn refresh_picture_layout(&mut self, style: &mut Style) {
        if let Some((replaced, ratio)) = self.picture_style.take() {
            style.item_is_replaced = replaced;
            style.aspect_ratio = ratio;
        }
        if self.surface_base.is_none() {
            self.picture_style = Self::picture_layout(style, &self.visual);
        }
    }

    // Store authored properties separately so replacing or removing an image
    // never leaves its intrinsic ratio on the next visual.
    fn picture_layout(style: &mut Style, visual: &Visual) -> Option<(bool, Option<f32>)> {
        let Visual::Picture(image) = visual else {
            return None;
        };
        let original = (style.item_is_replaced, style.aspect_ratio);
        style.item_is_replaced = true;
        let [w, h] = image.intrinsic_size();
        if style.size.width.is_auto() || style.size.height.is_auto() {
            style.aspect_ratio.get_or_insert(w / h);
        }
        Some(original)
    }

    fn clear_layer(&mut self) {
        self.layer = None;
        if let Some(b) = &mut self.grid_box {
            *b.label.get_mut() = None;
        }
    }
    fn layer_bytes(&self) -> usize {
        self.layer.as_ref().map_or(0, |p| p.data().len())
    }
    fn new(visual: Visual) -> Self {
        Self {
            pointer_excluded: false,
            has_layout_box: false,
            clipped_branch: false,
            tracks: None,
            layer_density: 1,
            fit: Default::default(),
            image_box: None,
            side_frame: None,
            image_background: None,
            image_position: [0.5; 2],
            clip_ratio: None,
            clip_children: false,
            radial_mask: None,
            clip_radius: 0.,
            gradient: None,
            positioned_paint: false,
            #[cfg(windows)]
            gray_foreground: false,
            separate_border_paint: false,
            gradient_dither: false,
            compositor_opacity: false,
            opacity: 1.,
            translate_fraction: 0.,
            paint_shift: 0.,
            matrix: None,
            affine: Default::default(),
            subpixel_panel: false,
            world: Transform::identity(),
            inverse: Transform::identity(),
            transformed: false,
            local: None,
            end: 0,
            z_index: 0,
            stacking_auto: false,
            ordered_children: 0,
            #[cfg(feature = "text-input")]
            editor: None,
            decoration: Default::default(),
            typography: None,
            text_shadows: None,
            text_style: Default::default(),
            collapse_empty_text: false,
            runs: Vec::new(),
            prefix: None,
            inline_flow: None,
            flow: None,
            shadows: Box::default(),
            shadow_clip: None,
            disabled: false,
            accessibility_hidden: false,
            native: false,
            native_indicator: None,
            themed_button: false,
            indicator: None,
            progress: None,
            focus_ring: true,
            web_focus_ring: false,
            automatic_outline: false,
            inset_shadows: Box::default(),
            background_image: None,
            border_pattern: OutlinePattern::Solid,
            background_clip: BackgroundClip::BorderBox,
            fill_insets: None,
            outline_pattern: OutlinePattern::Solid,
            effect_clip: None,
            inset_outline: None,
            outline_offset: 0.,
            outer_outline: None,
            visible_axes: [false; 2],
            selected_text: None,
            document_text: None,
            selected_break: false,
            text_insets: [0.; 3],
            text_origin: [0.; 2],
            device_metrics: false,
            text_background: None,
            visibility: None,
            visible: true,
            border_colors: None,
            invalid: false,
            grid_box: None,
            visual,
            intrinsic: Intrinsic::Empty,
            text_basis: 0.,
            picture_style: None,
            surface_base: None,
            surface_size: None,
            layer: None,
            draw: None,
            layout_bounds: [0.; 4],
            measures: 0,
        }
    }
}
#[test]
fn node_storage_reserves_slots_and_reuses_paint_payloads() {
    let mut scene = Scene::with_capacity(32, 16, 1., 65).unwrap();
    let reserved = scene.nodes.capacity();
    assert!(reserved >= 65);
    let root = scene.root();
    for _ in 1..65 {
        scene.append(root, Style::default(), Visual::Empty).unwrap();
    }
    assert_eq!(scene.nodes.capacity(), reserved);
    assert_eq!(scene.layout.total_node_count(), 65);
    let mut gradient = LinearGradient {
        start: [0., 0.],
        end: [1., 0.],
        from: Ink::Accent,
        to: Ink::Rgb(0),
    };
    let mut mask = RadialMask {
        center: [0.5, 0.5],
        offset: [0.; 2],
        radii: [1., 4.],
        alpha: [1., 0.],
    };
    let slots = |s: &Scene| {
        let node = &s.nodes[&root.1];
        (
            node.gradient.as_deref().map(std::ptr::from_ref),
            node.radial_mask.as_deref().map(std::ptr::from_ref),
        )
    };
    assert_eq!(slots(&scene), (None, None));
    scene.set_gradient(root, Some(gradient)).unwrap();
    scene.set_radial_mask(root, Some(mask)).unwrap();
    let initial = slots(&scene);
    assert!(matches!(initial, (Some(_), Some(_))));
    gradient.end[1] = 1.;
    mask.radii[1] = 5.;
    scene.set_gradient(root, Some(gradient)).unwrap();
    scene.set_radial_mask(root, Some(mask)).unwrap();
    assert_eq!(slots(&scene), initial);
    let node = &scene.nodes[&root.1];
    assert!(node.gradient.as_deref() == Some(&GradientFill::Linear(gradient)));
    assert_eq!(node.radial_mask.as_deref(), Some(&mask));
    scene.set_gradient(root, None).unwrap();
    scene.set_radial_mask(root, None).unwrap();
    assert_eq!(slots(&scene), (None, None));
}

// Geometry can be invalidated independently of Taffy (scroll, transforms,
// visibility). Only an isolated resize may reuse the previous draw order.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Geometry {
    Clean,
    Resize,
    Full,
}
impl Geometry {
    pub(crate) fn pending(self) -> bool {
        self != Self::Clean
    }
    fn invalidate(&mut self) {
        *self = Self::Full;
    }
}

/// Retained UI state and its CPU backing store. Own on the UI thread.
pub struct Scene {
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    gpu_budget: gpu::GpuBudget,
    formatting: inline::Formatting,
    wrapped: std::collections::HashSet<NodeId>,
    preview: preview::Preview,
    callbacks: callbacks::Callbacks,
    router: route::Router,
    environment: environment::State,
    appearance: Appearance,
    viewport_background: [u32; 2],
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    live: Option<Box<live::Live>>,
    trace: contract::Trace,
    effects: HashMap<Handle, Arc<LayerStyle>>,
    polygons: HashMap<Handle, polygon::ClipPath>,
    mask_stacks: HashMap<Handle, Vec<(MaskComposite, PreciseFill)>>,
    precise: HashMap<Handle, PreciseLayers>,
    relative: HashMap<Handle, RelativeFill>,
    relative_masks: HashMap<Handle, RelativeRadialMask>,
    native_effects: bool,
    multiscale: bool,
    top_layers: Vec<Handle>,
    clocks: clock::Clocks,
    motions: motion::Motions,
    popup: Vec<popup::Popup>,
    hint: Option<popup::Popup>,
    popup_events: popup::PopupEvents,
    hint_closed: Option<Box<dyn FnMut(Handle)>>,
    hint_escape: bool,
    clear_on_dismiss: Option<(Handle, bool)>,
    pub(crate) surfaces: HashMap<Handle, Surface>,
    grids: HashMap<Handle, grid::Grid>,
    devices: devices::Devices,
    grid_drag: Option<grid::Drag>,
    rows: HashMap<Handle, rows::Rows>,
    scrolls: HashMap<Handle, scroll::Scroll>,
    input: input::Interaction,
    id: u64,
    root: NodeId,
    layout: layout_tree::Tree,
    centered_rows: std::cell::RefCell<HashMap<NodeId, f32>>,
    shrink_rows: std::cell::RefCell<flex::Rows>,
    nodes: HashMap<NodeId, Node>,
    reserved_nodes: usize,
    mounted_peak: usize,
    #[cfg(all(windows, feature = "text-input"))]
    overlay_start: Option<(usize, Rect)>,
    #[cfg(windows)]
    compositing_hints: std::collections::HashSet<Handle>,
    #[cfg(windows)]
    foreground_text: std::collections::HashSet<Handle>,
    #[cfg(windows)]
    layer_text: std::collections::HashSet<Handle>,
    #[cfg(all(windows, feature = "text-input"))]
    overlay_editors: Vec<usize>,
    #[cfg(all(windows, feature = "text-input"))]
    overlay_labels: Vec<Handle>,
    list: Vec<Draw>,
    stacking: stacking::Order,
    disk_damage: Vec<Rect>,
    semantic_overflow: HashMap<Handle, Rect>,
    navigation: Vec<Handle>,
    document_order: HashMap<Handle, usize>,
    scroll_navigation: bool,
    width: u32,
    height: u32,
    layout_scale: f32,
    scale: f32,
    device_grid: bool,
    render_timing: bool,
    paint_only_updates: bool,
    prune_clipped: bool,
    culled: usize,
    lifecycle: [u64; 2],
    visited: usize,
    pub(crate) dirty: Geometry,
    damage: Regions,
    accent: u32,
    pixels: Vec<u32>,
    paint_error: Option<(Handle, &'static str)>,
    retained: skia_cpu::retained::Retained,
    gradients: skia_cpu::retained::Gradients,
    direct_present: bool,
    #[cfg(feature = "window")]
    pub(crate) capture_next: bool,
    cache_limit: usize,
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    skia_gpu: bool,
    #[cfg(all(windows, feature = "vulkan"))]
    skia_gpu_prewarm: bool,
    #[cfg(all(windows, feature = "vulkan"))]
    skia_gpu_delay: u32,
    #[cfg(all(windows, feature = "vulkan"))]
    skia_gpu_retention: std::time::Duration,
    #[cfg(all(windows, feature = "vulkan"))]
    pub(crate) skia_gpu_reset: bool,
    #[cfg(all(windows, feature = "vulkan"))]
    progressive: bool,
    #[cfg(all(windows, feature = "vulkan"))]
    immediate: bool,
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    skia_gpu_adapter: Option<u64>,
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    readback: bool,
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    offscreen_frame: u64,
    fonts: paint::Fonts,
}
type LayoutFrame = ([f64; 2], [f32; 2]);

impl Scene {
    /// Create an empty, opaque white viewport. Pass physical dimensions.
    pub fn new(width: u32, height: u32, scale: f32) -> Result<Self, Error> {
        Self::with_capacity(width, height, scale, 0)
    }

    /// Create a scene that snaps viewport edges and painted label metrics
    /// directly on the device grid. Use this when the scale represents a
    /// display DPI, rather than magnification of a logical-pixel page.
    /// Logical measurements and editor metrics keep their own contracts.
    /// The choice persists through resizes, including a change of DPI.
    pub fn with_device_grid(width: u32, height: u32, scale: f32) -> Result<Self, Error> {
        let mut scene = Self::new(width, height, scale)?;
        scene.device_grid = true;
        Ok(scene)
    }

    /// Render a logical page at an independent output resolution. Web field
    /// metrics use the same logical grid as the page. Glyphs are still
    /// rasterized at the output scale. Native editor defaults are unchanged.
    pub fn with_page_grid(width: u32, height: u32, scale: f32) -> Result<Self, Error> {
        let mut scene = Self::new(width, height, scale)?;
        scene.fonts.page_grid = true;
        Ok(scene)
    }

    /// Create a viewport like [`Scene::new`], reserving both layout and scene
    /// storage for `nodes` nodes including the root. Zero uses the default
    /// capacities. Hints above 32,768 return [`Error::Invalid`] to bound the
    /// initial allocation. Appending more nodes than reserved is allowed.
    pub fn with_capacity(width: u32, height: u32, scale: f32, nodes: usize) -> Result<Self, Error> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self::validate_viewport(width, height, scale)?;
        if nodes > 32_768 {
            return Err(Error::Invalid);
        }
        prepare_text_data()?;
        let mut layout = layout_tree::Tree::new(nodes);
        let root = layout.new_leaf(Style::default())?;
        let reserved_nodes = nodes;
        let mut nodes = HashMap::with_capacity(nodes.max(1));
        nodes.insert(root, Node::new(Visual::Empty));
        let mut scene = Self {
            #[cfg(all(
                feature = "vulkan",
                any(windows, target_os = "macos", target_os = "linux")
            ))]
            gpu_budget: Default::default(),
            formatting: Default::default(),
            wrapped: Default::default(),
            surfaces: Default::default(),
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
            live: None,
            trace: Default::default(),
            environment: Default::default(),
            appearance: Default::default(),
            viewport_background: [0xffffff; 2],
            input: Default::default(),
            effects: Default::default(),
            polygons: Default::default(),
            mask_stacks: Default::default(),
            precise: Default::default(),
            relative: Default::default(),
            relative_masks: Default::default(),
            native_effects: false,
            multiscale: false,
            top_layers: Vec::new(),
            clocks: Default::default(),
            motions: Default::default(),
            popup: Vec::new(),
            hint: None,
            popup_events: Default::default(),
            hint_closed: None,
            hint_escape: false,
            clear_on_dismiss: None,
            preview: Default::default(),
            callbacks: Default::default(),
            router: Default::default(),
            grids: Default::default(),
            devices: Default::default(),
            grid_drag: None,
            rows: Default::default(),
            scrolls: HashMap::new(),
            root,
            layout,
            centered_rows: Default::default(),
            shrink_rows: Default::default(),
            nodes,
            reserved_nodes,
            mounted_peak: 0,
            #[cfg(all(windows, feature = "text-input"))]
            overlay_start: None,
            #[cfg(windows)]
            compositing_hints: Default::default(),
            #[cfg(windows)]
            foreground_text: Default::default(),
            #[cfg(windows)]
            layer_text: Default::default(),
            #[cfg(all(windows, feature = "text-input"))]
            overlay_editors: Vec::new(),
            #[cfg(all(windows, feature = "text-input"))]
            overlay_labels: Vec::new(),
            list: Vec::new(),
            stacking: Default::default(),
            disk_damage: Vec::new(),
            semantic_overflow: HashMap::new(),
            navigation: Vec::new(),
            document_order: HashMap::new(),
            scroll_navigation: false,
            width: 0,
            height: 0,
            layout_scale: 1.,
            scale: 1.,
            device_grid: false,
            render_timing: false,
            paint_only_updates: true,
            prune_clipped: true,
            culled: 0,
            lifecycle: [0; 2],
            visited: 0,
            dirty: Geometry::Full,
            damage: Regions::default(),
            accent: 0x16655d,
            pixels: vec![],
            paint_error: None,
            retained: Default::default(),
            gradients: Default::default(),
            direct_present: true,
            #[cfg(feature = "window")]
            capture_next: false,
            cache_limit: 4 * 1024 * 1024,
            #[cfg(all(
                feature = "vulkan",
                any(windows, target_os = "macos", target_os = "linux")
            ))]
            skia_gpu: false,
            #[cfg(all(windows, feature = "vulkan"))]
            skia_gpu_prewarm: true,
            #[cfg(all(windows, feature = "vulkan"))]
            skia_gpu_delay: 0,
            #[cfg(all(windows, feature = "vulkan"))]
            skia_gpu_retention: std::time::Duration::ZERO,
            #[cfg(all(windows, feature = "vulkan"))]
            skia_gpu_reset: false,
            #[cfg(all(windows, feature = "vulkan"))]
            progressive: false,
            #[cfg(all(windows, feature = "vulkan"))]
            immediate: false,
            #[cfg(all(
                feature = "vulkan",
                any(windows, target_os = "macos", target_os = "linux")
            ))]
            skia_gpu_adapter: None,
            #[cfg(all(
                feature = "vulkan",
                any(windows, target_os = "macos", target_os = "linux")
            ))]
            readback: false,
            #[cfg(all(
                feature = "vulkan",
                any(windows, target_os = "macos", target_os = "linux")
            ))]
            offscreen_frame: 0,
            fonts: Default::default(),
        };
        scene.resize(width, height, scale)?;
        Ok(scene)
    }
    /// Root always fills the viewport. Its layout controls child placement.
    pub fn root(&self) -> Handle {
        Handle(self.id, self.root)
    }
    fn check(&self, h: Handle) -> Result<(), Error> {
        if h.0 != self.id || !self.nodes.contains_key(&h.1) {
            return Err(Error::Stale);
        }
        Ok(())
    }
    fn validate_viewport(w: u32, h: u32, scale: f32) -> Result<(), Error> {
        if !(0.1..=16.).contains(&scale) || w == 0 || h == 0 {
            return Err(Error::Invalid);
        }
        if u64::from(w) * u64::from(h) > 32_000_000 {
            return Err(Error::Surface);
        }
        Ok(())
    }
    /// Reconfigure the viewport. Hidden or minimized windows should skip zero sizes.
    pub fn resize(&mut self, w: u32, h: u32, scale: f32) -> Result<(), Error> {
        Self::validate_viewport(w, h, scale)?;
        if (w, h, scale) == (self.width, self.height, self.scale) {
            return Ok(());
        }
        if scale != self.scale {
            for (&_id, n) in &mut self.nodes {
                #[cfg(feature = "text-input")]
                if n.editor
                    .as_ref()
                    .is_some_and(|e| e.columns.is_some() || e.web_rows.is_some())
                {
                    self.layout.mark_dirty(_id).unwrap();
                }
                n.clear_layer();
            }
        }
        self.layout.mark_dirty(self.root).unwrap();
        self.width = w;
        self.height = h;
        self.scale = scale;
        if self.direct_present {
            // A snapshot belongs to the old viewport. Never grow it for a window resize.
            self.pixels = Vec::new();
        } else {
            self.resize_backing();
        }
        self.damage
            .reset(Rect::new(0, 0, w as i32, h as i32).unwrap());
        self.dirty.invalidate();
        Ok(())
    }
    fn resize_backing(&mut self) {
        let len = (self.width * self.height) as usize;
        self.pixels
            .reserve_exact(len.saturating_sub(self.pixels.len()));
        self.pixels.resize(len, self.viewport_background());
        if self.pixels.capacity() > len * 2 {
            self.pixels.shrink_to_fit();
        }
    }
    /// Append a child. Keep the returned handle for future updates.
    pub fn append(
        &mut self,
        parent: Handle,
        style: Style,
        visual: Visual,
    ) -> Result<Handle, Error> {
        self.check(parent)?;
        if self.owns_grid_children(parent)
            || self.rows.contains_key(&parent)
            || self.virtual_rows(parent).is_some()
        {
            return Err(Error::Invalid);
        }
        if !visual.valid() || style.flex_line_count == 0 {
            return Err(Error::Invalid);
        }
        let mut style = style;
        let mut node = Node::new(visual);
        node.picture_style = Node::picture_layout(&mut style, &node.visual);
        let key = self.layout.new_leaf(style)?;
        self.wake_branch(parent.1);
        self.layout.add_child(parent.1, key).unwrap();
        self.nodes.insert(key, node);
        self.dirty.invalidate();
        let h = Handle(self.id, key);
        self.lifecycle[0] = self.lifecycle[0].wrapping_add(1);
        self.record(Event::Mount(h));
        Ok(h)
    }
    /// Immediate layout parent, including anonymous and accessibility-hidden nodes.
    /// Returns None for the root, a stale handle or a handle from another scene.
    pub fn node_parent(&self, h: Handle) -> Option<Handle> {
        self.check(h).ok()?;
        self.layout.parent(h.1).map(|id| Handle(self.id, id))
    }

    /// Direct children in layout order, for a parent with application-owned order.
    /// Virtual lists and the scene root while hosting floating layers are excluded.
    pub fn child_order(&self, parent: Handle) -> Result<impl Iterator<Item = Handle> + '_, Error> {
        use taffy::TraversePartialTree;
        self.check(parent)?;
        if self.owns_grid_children(parent)
            || self.rows.contains_key(&parent)
            || self.virtual_rows(parent).is_some()
            || (parent == self.root()
                && (self.active_popup().is_some() || self.active_hint().is_some()))
        {
            return Err(Error::Invalid);
        }
        Ok(self
            .layout
            .child_ids(parent.1)
            .map(|id| Handle(self.id, id)))
    }

    /// Move an existing subtree to the end of another application-owned parent.
    /// A same-parent move is a no-op. The host decides whether to blur before moving.
    pub fn reparent(&mut self, h: Handle, parent: Handle) -> Result<(), Error> {
        self.check(h)?;
        self.check(parent)?;
        let old = self.node_parent(h).ok_or(Error::Invalid)?;
        if old == parent {
            return Ok(());
        }
        drop(self.child_order(old)?);
        drop(self.child_order(parent)?);
        let mut cursor = Some(parent);
        while let Some(node) = cursor {
            if node == h {
                return Err(Error::Invalid);
            }
            cursor = self.node_parent(node);
        }
        self.wake_branch(h.1);
        self.wake_branch(parent.1);
        if self.nodes[&h.1].z_index != 0 {
            self.nodes.get_mut(&old.1).unwrap().ordered_children -= 1;
            self.nodes.get_mut(&parent.1).unwrap().ordered_children += 1;
        }
        self.layout.remove_child(old.1, h.1).unwrap();
        self.layout.add_child(parent.1, h.1).unwrap();
        self.layout.mark_dirty(h.1).unwrap();
        // Ancestor clips and stacking can change even for identical layout boxes.
        self.damage
            .invalidate(Rect::new(0, 0, self.width as i32, self.height as i32).unwrap());
        self.dirty.invalidate();
        Ok(())
    }

    /// Apply a complete permutation atomically. No reparenting, mount or dispose.
    pub fn reorder_children(&mut self, parent: Handle, order: &[Handle]) -> Result<(), Error> {
        use taffy::TraversePartialTree;
        if self.child_order(parent)?.eq(order.iter().copied()) {
            return Ok(());
        }
        if self.layout.child_count(parent.1) != order.len() {
            return Err(Error::Invalid);
        }
        let mut seen = std::collections::HashSet::with_capacity(order.len());
        let mut ids = Vec::with_capacity(order.len());
        for &h in order {
            self.check(h)?;
            if self.layout.parent(h.1) != Some(parent.1) || !seen.insert(h.1) {
                return Err(Error::Invalid);
            }
            ids.push(h.1);
        }

        // Overlapping siblings can swap paint order without any bounds changing.
        // Include prior overflow here. New geometry is damaged during collection.
        for (old, new) in self.layout.child_ids(parent.1).zip(&ids) {
            if old == *new {
                continue;
            }
            let node = &self.nodes[&old];
            if node.visible_axes != [false; 2] {
                // Even a zero-sized child can have visible descendants.
                self.damage
                    .invalidate(Rect::new(0, 0, self.width as i32, self.height as i32).unwrap());
                break;
            }
            for clip in [node.draw.map(|d| d.clip), node.shadow_clip]
                .into_iter()
                .flatten()
            {
                self.damage.invalidate(clip);
            }
        }
        self.wake_branch(parent.1);
        self.layout.set_children(parent.1, &ids).unwrap();
        self.dirty.invalidate();
        Ok(())
    }

    /// Dispose a subtree, invalidate its previous bounds and retire every handle.
    pub fn remove(&mut self, h: Handle) -> Result<(), Error> {
        self.remove_with_reason(h, PopupCloseReason::Removed)
    }
    fn remove_with_reason(&mut self, h: Handle, reason: PopupCloseReason) -> Result<(), Error> {
        self.check(h)?;
        if h.1 == self.root {
            return Err(Error::Invalid);
        }
        if self.layout.parent(h.1).is_some_and(|id| {
            self.owns_grid_children(Handle(self.id, id))
                || self.rows.contains_key(&Handle(self.id, id))
                || self.virtual_rows(Handle(self.id, id)).is_some()
        }) {
            return Err(Error::Invalid);
        }
        self.wake_branch(h.1);
        self.set_z_index(h, 0)?;
        let closed = self.close_scope(h);
        self.retire_devices(h);
        self.polygons.remove(&h);
        self.mask_stacks.remove(&h);
        self.precise.remove(&h);
        self.relative.remove(&h);
        self.relative_masks.remove(&h);
        #[cfg(windows)]
        self.compositing_hints.remove(&h);
        self.top_layers.retain(|&k| k != h);
        if self.effects.remove(&h).is_some() {
            self.invalidate_layers();
        }
        self.clocks.retire(h);
        if self.motions.observed(h) {
            self.motions.retire(h, self.clock_now());
        } else {
            self.motions.retire_silent(h);
        }
        self.surfaces.remove(&h);
        self.grids.remove(&h);
        if self.grid_drag.is_some_and(|v| v.owner() == h) {
            self.grid_drag = None;
        }
        self.rows.remove(&h);
        self.release_raw_owner(h);
        self.callbacks.remove(h);
        self.scrolls.remove(&h);
        for child in self.layout.children(h.1).unwrap() {
            self.remove(Handle(self.id, child))?
        }
        self.clear_route(h);
        if self.nodes[&h.1].has_editor() {
            self.retiring_field(h);
        }
        self.forget(h);
        self.formatting.remove(h.1);
        self.wrapped.remove(&h.1);
        let removed = self.nodes.remove(&h.1).unwrap();
        self.document_order.remove(&h);
        if removed.has_editor() {
            self.sync_selection(h);
        }
        if let Some(rect) = removed.shadow_clip {
            self.damage.invalidate(rect)
        }
        if let Some(old) = removed.draw {
            self.damage.invalidate(old.clip)
        }
        self.layout.remove(h.1).unwrap();
        self.lifecycle[1] = self.lifecycle[1].wrapping_add(1);
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        self.inspect_forget(h);
        self.record(Event::Dispose(h));
        if closed && let Some(f) = &mut self.popup_events.closed {
            f(h, reason);
        }
        if self.active_hint() == Some(h) {
            self.hint = None;
            self.navigation.retain(|h| self.nodes.contains_key(&h.1));
            self.list.retain(|d| self.nodes.contains_key(&d.node.1));
            if let Some(closed) = &mut self.hint_closed {
                closed(h);
            }
        }
        self.dirty.invalidate();
        Ok(())
    }
    /// Validate the complete batch before applying any writes. Later writes win.
    pub fn apply(&mut self, changes: Vec<Change>) -> Result<(), Error> {
        self.apply_changes(changes, false)
    }

    // Only a block leaf in a chain of full-width blocks / single-line
    // column flexboxes can borrow the viewport width. A row flexbox or a
    // grid can redistribute width among siblings based on intrinsic size.
    fn stretched_label(&self, mut key: NodeId) -> bool {
        use taffy::{AlignItems, Dimension, Display, FlexDirection, FlexWrap, Position};
        if self.layout.style(key).unwrap().display != Display::Block {
            return false;
        }
        while key != self.root {
            let Some(parent) = self.layout.parent(key) else {
                return false;
            };
            let child = self.layout.style(key).unwrap();
            let container = self.layout.style(parent).unwrap();
            let l = self.layout.layout(key).unwrap();
            let p = self.layout.layout(parent).unwrap();
            let inset = p.padding + p.border;
            if !matches!(child.position, Position::Relative | Position::Static)
                || child.float != taffy::Float::None
                || child.size.width != Dimension::auto()
                || child.aspect_ratio.is_some()
                || self.nodes[&key].grid_box.is_some()
                || child.margin.left == taffy::LengthPercentageAuto::auto()
                || child.margin.right == taffy::LengthPercentageAuto::auto()
                || l.size.width != p.size.width - inset.left - inset.right - p.scrollbar_size.width
                || self.formatting.lines.contains_key(&parent)
                || self.transparent_box(parent)
            {
                return false;
            }
            match container.display {
                Display::Block => (),
                Display::Flex
                    if container.flex_direction == FlexDirection::Column
                        && container.flex_wrap == FlexWrap::NoWrap
                        && matches!(
                            child.align_self.unwrap_or(container.align_items),
                            AlignItems::STRETCH | AlignItems::NORMAL
                        ) => {}
                _ => return false,
            }
            key = parent;
        }
        true
    }

    // Taffy writes order zero and a fresh origin when solving a subtree
    // as a root. Certify an identical containing block before doing so.
    fn resize_boundary(&self, key: NodeId, next: &Style) -> Option<NodeId> {
        use taffy::{Dimension, Display, Overflow, Position, TraversePartialTree};
        if self.dirty.pending()
            || !self.prune_clipped
            || self.layout.child_count(key) != 0
            || !self.top_layers.is_empty()
            || !self.wrapped.is_empty()
            || !self.formatting.lines.is_empty()
            || !self.formatting.contents.is_empty()
            || !matches!(next.position, Position::Static | Position::Relative)
            || next.display == Display::None
        {
            return None;
        }
        let old = self.layout.style(key).ok()?;
        if old.size == next.size {
            return None;
        }
        let mut resized = old.clone();
        resized.size = next.size;
        if resized != *next {
            return None;
        }
        let parent = self.layout.parent(key)?;
        if self.layout.parent(parent) != Some(self.root) {
            return None;
        }
        let style = self.layout.style(parent).ok()?;
        let l = self.layout.layout(parent).ok()?;
        let length = Dimension::length(0.).tag();
        (style.position == Position::Absolute
            && style.display == Display::Flex
            && style.size.width.tag() == length
            && style.size.height.tag() == length
            && style.overflow.x == Overflow::Clip
            && style.overflow.y == Overflow::Clip
            && l.order == 0
            && l.location.x == 0.
            && l.location.y == 0.
            && self.layout.style(self.root).ok()?.display == Display::Flex
            && self.nodes[&parent].grid_box.is_none()
            && !self.scrolls.contains_key(&Handle(self.id, parent))
            && self.layout.child_ids(parent).all(|id| {
                self.layout.child_count(id) == 0
                    && self
                        .layout
                        .style(id)
                        .is_ok_and(|s| matches!(s.position, Position::Static | Position::Relative))
            }))
        .then_some(parent)
    }

    fn apply_changes(&mut self, changes: Vec<Change>, fixed_row: bool) -> Result<(), Error> {
        for op in &changes {
            match op {
                Change::Visual(h, v) => {
                    self.check(*h)?;
                    if self.nodes[&h.1].grid_box.is_some() || !v.valid() {
                        return Err(Error::Invalid);
                    }
                }
                Change::Layout(h, style) => {
                    self.check(*h)?;
                    if self.nodes[&h.1].grid_box.is_some() || style.flex_line_count == 0 {
                        return Err(Error::Invalid);
                    }
                }
                Change::Accent(_) => {}
            }
        }
        // Avoid measuring a dense rewrite twice before the normal layout pass.
        let sparse = changes.len() <= 32;
        for op in changes {
            match op {
                Change::Layout(h, mut style) => {
                    #[cfg(feature = "text-input")]
                    if let Some(editor) = &self.nodes[&h.1].editor {
                        editor.user_size.apply(&mut style);
                    }
                    let n = self.nodes.get_mut(&h.1).unwrap();
                    n.picture_style = if n.surface_base.is_some() {
                        None
                    } else {
                        Node::picture_layout(&mut style, &n.visual)
                    };
                    self.record(Event::Layout(h));
                    if self.layout.style(h.1).unwrap() == &*style {
                        continue;
                    }
                    if self.layout.style(h.1).unwrap().border != style.border {
                        self.invalidate_style(h);
                    }
                    let scope = self.resize_boundary(h.1, &style);
                    self.wake_branch(h.1);
                    self.layout.set_style(h.1, *style).unwrap();
                    self.layout.pending_root = scope;
                    self.dirty = if scope.is_some() {
                        Geometry::Resize
                    } else {
                        Geometry::Full
                    };
                }
                Change::Visual(h, v) => {
                    if self.nodes[&h.1].native && !matches!(v, Visual::Panel(..) | Visual::Empty) {
                        self.set_native_appearance(h, false)?;
                    }
                    self.record(Event::Visual(h));
                    let n = self.nodes.get_mut(&h.1).unwrap();
                    if let Some(base) = &mut n.surface_base {
                        if **base != v {
                            **base = v;
                            self.invalidate_style(h);
                        }
                        continue;
                    }
                    if n.visual == v {
                        continue;
                    }
                    // Paint-only checks below assume pending geometry covers this face.
                    if self.dirty == Geometry::Resize {
                        self.dirty.invalidate();
                    }
                    if (n.selected_text.is_some() || self.devices.selection.endpoint(h))
                        && !matches!((&n.visual,&v),(Visual::Text(a,..),Visual::Text(b,..)) if a==b)
                    {
                        self.clear_text_selection();
                    }
                    let stretched = sparse
                        && !self.dirty.pending()
                        && !fixed_row
                        && self.paint_only_updates
                        && matches!(&v, Visual::Text(..))
                        && self.stretched_label(h.1);
                    let n = self.nodes.get_mut(&h.1).unwrap();
                    let independent = self.paint_only_updates
                        && n.plain_label()
                        && matches!((&n.visual,&v),(Visual::Text(_,s,w,_),Visual::Text(b,t,q,_)) if !b.is_empty() && s==t && w==q)
                        && taffy::TraversePartialTree::child_count(&self.layout, h.1) == 0
                        && {
                            let style = self.layout.style(h.1).unwrap();
                            style.position == taffy::Position::Absolute
                                && style.size.width.into_option().is_some()
                                && style.size.height.into_option().is_some()
                        };
                    let stable = !independent
                        && self.paint_only_updates
                        && !fixed_row
                        && !self.dirty.pending()
                        && taffy::TraversePartialTree::child_count(&self.layout, h.1) == 0
                        && !self.formatting.lines.contains_key(&h.1)
                        && n.stable_label(
                            stretched,
                            &v,
                            self.layout.style(h.1).unwrap(),
                            self.layout.layout(h.1).unwrap(),
                            &mut self.fonts,
                        );
                    let same_metrics = matches!((&n.visual,&v),(Visual::Text(a,s,w,_),Visual::Text(b,t,q,_)) if a==b&&s==t&&w==q);
                    if let Some(old) = n.draw {
                        if self.paint_only_updates
                            && !self.dirty.pending()
                            && (matches!((&n.visual, &v), (Visual::Panel(_, a), Visual::Panel(_, b)) if a == b)
                                || stable
                                || independent
                                // The recording still verifies runs, shaping, insets,
                                // style and layout. Ink alone cannot move a glyph.
                                || (same_metrics && !n.has_editor()))
                        {
                            let clip = if same_metrics
                                && matches!(v,Visual::Text(_,_,_,ink) if paint::alpha(ink)==255)
                            {
                                n.panel_clip(skia_cpu::ink_damage(
                                    n,
                                    old,
                                    &mut self.fonts,
                                    self.scale,
                                ))
                            } else {
                                n.panel_clip(old.clip)
                            };
                            self.damage.invalidate_visual(h, clip);
                        } else {
                            self.damage.invalidate(n.panel_clip(old.clip));
                        }
                    }
                    if !same_metrics
                        && (matches!(n.visual, Visual::Text(..) | Visual::Picture(_))
                            || matches!(v, Visual::Text(..) | Visual::Picture(_)))
                    {
                        if !matches!(v, Visual::Text(..)) {
                            n.prefix = None;
                        }
                        n.flow = None;
                        n.intrinsic = crate::ui::Intrinsic::Empty;
                        // Absolute generated rows have no baseline contribution.
                        if !independent {
                            if !fixed_row {
                                self.layout.mark_dirty(h.1).unwrap();
                            }
                            if !stable {
                                self.dirty.invalidate();
                            }
                        }
                    }
                    if !matches!((&n.visual, &v), (Visual::Text(a,..), Visual::Text(b,..)) if a == b)
                    {
                        n.runs.clear();
                        if let Some(shape) = &mut n.typography {
                            let style = std::rc::Rc::make_mut(shape);
                            style.spans.clear();
                            style.per_run.clear();
                            style.breaks.clear();
                        }
                    }
                    let previous_fringe = n.vector_fringe().or_else(|| n.disk_envelope());
                    // Switching between a transparent border carrier and a
                    // painted face can change the fractional damage envelope.
                    // Page-grid edges are snapped before scaling. At integral scales
                    // both paint states have the same (absent) fractional frame.
                    let border = (!self.device_grid
                        && self.scale.fract() != 0.
                        && !self.dirty.pending()
                        && n.draw.is_some()
                        && matches!(n.visual, Visual::Panel(..) | Visual::Empty))
                    .then(|| self.layout.layout(h.1).unwrap().border);
                    let face = border.is_some_and(|b| n.fractional_face(b));
                    n.visual = v;
                    if previous_fringe != n.vector_fringe().or_else(|| n.disk_envelope()) {
                        self.dirty.invalidate();
                    } else if face != border.is_some_and(|b| n.fractional_face(b)) {
                        let old_clip = n.shadow_clip;
                        if self.paint_only_updates
                            && h.1 != self.root
                            && self.popup.is_empty()
                            && self.hint.is_none()
                            && n.refresh_face(!face, self.scale)
                        {
                            for r in [old_clip, n.shadow_clip].into_iter().flatten() {
                                self.damage.invalidate(r)
                            }
                        } else {
                            self.dirty.invalidate();
                        }
                    }
                    if previous_fringe.is_some()
                        && let Some(clip) = n.shadow_clip
                    {
                        self.damage.invalidate(clip);
                    }
                    if n.picture_style.is_some() || matches!(n.visual, Visual::Picture(_)) {
                        let mut style = self.layout.style(h.1).unwrap().clone();
                        n.refresh_picture_layout(&mut style);
                        self.layout.set_style(h.1, style).unwrap();
                    }
                    n.clear_layer();
                }
                Change::Accent(rgb) => {
                    if self.accent != rgb {
                        self.invalidate_control(self.focused());
                        self.record(Event::Accent(rgb));
                        self.accent = rgb;
                        for n in self.nodes.values_mut().filter(|n| {
                            n.gradient.as_deref().is_some_and(|g| match g {
                                GradientFill::Linear(g) => {
                                    g.from == Ink::Accent || g.to == Ink::Accent
                                }
                                GradientFill::Background(g) => {
                                    g.stops.iter().any(|v| v.1 == Ink::Accent)
                                }
                            }) || n.visual.accent()
                                || n.runs.iter().any(|r| r.ink == Ink::Accent)
                                || n.image_background == Some(Ink::Accent)
                                || n.editor_accent()
                                || n.inset_shadows.iter().any(|s| s.color == Ink::Accent)
                                || matches!(n.inset_outline, Some((_, Ink::Accent)))
                                || matches!(n.outer_outline, Some((_, Ink::Accent)))
                                || n.decoration.border == Some(Ink::Accent)
                                || n.border_colors.is_some_and(|c| c.contains(&Ink::Accent))
                                || n.shadows().iter().any(|s| s.color == Ink::Accent)
                        }) {
                            n.clear_layer();
                            if let Some(r) = n.shadow_clip {
                                self.damage.invalidate(r)
                            }
                            if let Some(draw) = n.draw {
                                self.damage.invalidate(draw.clip)
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    /// Untransformed client dimensions in logical pixels, including padding
    /// but excluding borders and scrollbar gutters. Returns None without a
    /// layout box and never forces a layout pass.
    pub fn client_size(&self, h: Handle) -> Result<Option<[f32; 2]>, Error> {
        let Some((_, size)) = self.layout_frame(h, false)? else {
            return Ok(None);
        };
        let l = self.layout.layout(h.1).unwrap();
        Ok(Some([
            (size[0] - l.border.left - l.border.right - l.scrollbar_size.width).max(0.),
            (size[1] - l.border.top - l.border.bottom - l.scrollbar_size.height).max(0.),
        ]))
    }
    /// Width of the last layout's horizontal scrolling area in logical pixels.
    /// Includes padding, excluding borders and the vertical scrollbar. Does not
    /// register scrolling or force layout. Missing layout boxes return None.
    pub fn scroll_width(&self, h: Handle) -> Result<Option<f32>, Error> {
        let Some([client, _]) = self.client_size(h)? else {
            return Ok(None);
        };
        let l = self.layout.layout(h.1).unwrap();
        let overflow = l.scrollable_overflow_rect;
        let rtl = self.layout.style(h.1).unwrap().direction == taffy::Direction::Rtl;
        let extent = if overflow.is_reversed().x || rtl {
            client - overflow.left()
        } else {
            overflow.right()
        };
        // The editable line is painted inside a leaf and is absent from the
        // layout engine's scrollable overflow. Ignore the caret's pan offset.
        #[cfg(feature = "text-input")]
        if let Some(e) = &self.nodes[&h.1].editor
            && !e.multi
        {
            let padding = if e.layout_padding {
                l.padding.left + l.padding.right
            } else {
                let [left, _, right, _] = e.padding(1.);
                left + right
            };
            return Ok(Some(client.max(extent).max(e.line_width + padding)));
        }
        Ok(Some(client.max(extent)))
    }
    /// Height of the last layout's vertical scrolling area in logical pixels.
    /// Includes padding, excluding borders and the horizontal scrollbar. Does not
    /// register scrolling or force layout. Missing layout boxes return None.
    pub fn scroll_height(&self, h: Handle) -> Result<Option<f32>, Error> {
        let Some([_, client]) = self.client_size(h)? else {
            return Ok(None);
        };
        let overflow = self.layout.layout(h.1).unwrap().scrollable_overflow_rect;
        let extent = if overflow.is_reversed().y {
            client - overflow.top()
        } else {
            overflow.bottom()
        };
        Ok(Some(client.max(extent)))
    }
    /// Read the last layout without forcing a pass. Returns None before first
    /// layout or under display:none. A zero-sized or clipped box remains observable.
    /// Walks ancestors for the unscrolled pixel phase, ignoring paint transforms.
    pub fn layout_boxes(&self, h: Handle) -> Result<Option<LayoutBoxes>, Error> {
        let Some((origin, size)) = self.layout_frame(h, false)? else {
            return Ok(None);
        };
        let l = self.layout.layout(h.1).unwrap();
        let p = l.padding;
        let b = l.border;
        let w = (size[0] - p.left - p.right - b.left - b.right - l.scrollbar_size.width).max(0.);
        let height =
            (size[1] - p.top - p.bottom - b.top - b.bottom - l.scrollbar_size.height).max(0.);
        let snap = |start: f64, inset: f32, length: f32| {
            let x = start + f64::from(inset);
            let scale = f64::from(self.layout_scale);
            let edge = |v: f64| (v * scale + 0.5).floor();
            (edge(x + f64::from(length)) - edge(x)) as u32
        };
        Ok(Some(LayoutBoxes {
            border_size: size,
            content_rect: [p.left, p.top, w, height],
            device_content_size: [
                snap(origin[0], b.left + p.left, w),
                snap(origin[1], b.top + p.top, height),
            ],
        }))
    }

    /// Return the logical border box including ancestor scrolling before transforms
    /// and clipping. No layout is forced. Hidden layout subtrees have no box.
    pub fn scroll_layout_bounds(&self, h: Handle) -> Result<Option<[f32; 4]>, Error> {
        Ok(self
            .layout_frame(h, true)?
            .map(|([x, y], [w, height])| [x as f32, y as f32, w, height]))
    }

    // A centered row shares one leading gap. Resolve it once per layout so
    // measuring each child's placement does not rescan the entire line.
    fn centered_row_shift(&self, parent: NodeId) -> f32 {
        use taffy::{Direction, Display, Position, TraversePartialTree};
        let grid = |v: f32| (v * 64.).fract() == 0.;
        let p = self.layout.layout(parent).unwrap();
        let start = p.padding.left + p.border.left;
        let end = p.size.width - p.padding.right - p.border.right - p.scrollbar_size.width;
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        for id in self.layout.child_ids(parent) {
            let s = self.layout.style(id).unwrap();
            if s.display == Display::None || s.position == Position::Absolute {
                continue;
            }
            let r = self.layout.layout(id).unwrap();
            // Fractional flex sizing, relative positioning and auto margins
            // may create half-unit coordinates unrelated to centering.
            if !s.inset.left.is_auto()
                || !s.inset.right.is_auto()
                || s.margin.left.is_auto()
                || s.margin.right.is_auto()
                || !grid(r.margin.left)
                || !grid(r.margin.right)
                || !grid(r.size.width)
                || (r.location.x * 64.).fract().abs() != 0.5
            {
                return 0.;
            }
            left = left.min(r.location.x - r.margin.left);
            right = right.max(r.location.x + r.size.width + r.margin.right);
        }
        let gap = left - start;
        if !grid(start) || !grid(end) || gap <= 0. || gap != end - right {
            return 0.;
        }
        let shift = (gap * 64.).floor() / 64. - gap;
        if self.layout.style(parent).unwrap().direction == Direction::Rtl {
            -shift
        } else {
            shift
        }
    }

    // Flex centering can split an odd number of layout units. Resolve that
    // half unit locally, before accumulating positions through ancestors.
    // Preserve measured sizes when distributing fractional free space.
    fn placed_layout(&self, key: NodeId) -> taffy::Layout {
        use taffy::{
            AlignItems, Display, FlexDirection, JustifyContent, Position, TraversePartialTree,
        };
        let mut l = *self.layout.layout(key).unwrap();
        if (l.size.width * 64.).fract() != 0. {
            self.place_shrunk_item(key, &mut l);
        }
        let half = |v: f32| (v * 64.).fract().abs() == 0.5;
        if (l.location.x * 64.).fract() == 0. && (l.location.y * 64.).fract() == 0. {
            return l;
        }
        let Some(parent) = self.layout.parent(key) else {
            return l;
        };
        let style = self.layout.style(parent).unwrap();
        let item = self.layout.style(key).unwrap();
        if style.display != Display::Flex || item.position == Position::Absolute {
            return l;
        }
        let row = matches!(
            style.flex_direction,
            FlexDirection::Row | FlexDirection::RowReverse
        );
        // Round cumulative gap distances, so leftover units are distributed
        // across the line instead of rounding each gap independently. Ties
        // advance from logical start, regardless of flex-direction reversal.
        if style.justify_content == JustifyContent::SPACE_BETWEEN {
            let (v, size, fixed) = if row {
                (
                    &mut l.location.x,
                    l.size.width,
                    item.inset.left.is_auto()
                        && item.inset.right.is_auto()
                        && !item.margin.left.is_auto()
                        && !item.margin.right.is_auto(),
                )
            } else {
                (
                    &mut l.location.y,
                    l.size.height,
                    item.inset.top.is_auto()
                        && item.inset.bottom.is_auto()
                        && !item.margin.top.is_auto()
                        && !item.margin.bottom.is_auto(),
                )
            };
            if fixed && (size * 64.).fract() == 0. {
                let units = *v * 64.;
                *v = if row && style.direction == taffy::Direction::Rtl {
                    (units - 0.5).ceil() / 64.
                } else {
                    (units + 0.5).floor() / 64.
                };
            }
        }
        let cross = item.align_self.unwrap_or(style.align_items) == AlignItems::CENTER;
        let main = style.justify_content == JustifyContent::CENTER
            && self.layout.child_ids(parent).all(|id| {
                if id == key {
                    return true;
                }
                let sibling = self.layout.style(id).unwrap();
                sibling.display == Display::None || sibling.position == Position::Absolute
            });
        if row
            && !main
            && half(l.location.x)
            && style.justify_content == JustifyContent::CENTER
            && style.flex_wrap == taffy::FlexWrap::NoWrap
            && item.display != Display::None
        {
            l.location.x += *self
                .centered_rows
                .borrow_mut()
                .entry(parent)
                .or_insert_with(|| self.centered_row_shift(parent));
        }
        let (cx, cy) = if row { (main, cross) } else { (cross, main) };
        let p = self.layout.layout(parent).unwrap();
        let center = |v: f32, start: f32, free: f32, rtl: bool| {
            if half(v) && (start * 64.).fract() == 0. && v == start + free * 0.5 {
                // Split the free space from inline-start, independently of flex reversal.
                let offset = (free * 32.).trunc() / 64.;
                start + if rtl { free - offset } else { offset }
            } else {
                v
            }
        };
        if cx
            && item.inset.left.is_auto()
            && item.inset.right.is_auto()
            && !item.margin.left.is_auto()
            && !item.margin.right.is_auto()
        {
            let start = p.padding.left + p.border.left + l.margin.left;
            l.location.x = center(
                l.location.x,
                start,
                p.size.width
                    - start
                    - p.padding.right
                    - p.border.right
                    - p.scrollbar_size.width
                    - l.margin.right
                    - l.size.width,
                style.direction == taffy::Direction::Rtl,
            );
        }
        if cy
            && item.inset.top.is_auto()
            && item.inset.bottom.is_auto()
            && !item.margin.top.is_auto()
            && !item.margin.bottom.is_auto()
        {
            let start = p.padding.top + p.border.top + l.margin.top;
            l.location.y = center(
                l.location.y,
                start,
                p.size.height
                    - start
                    - p.padding.bottom
                    - p.border.bottom
                    - p.scrollbar_size.height
                    - l.margin.bottom
                    - l.size.height,
                false,
            );
        }
        l
    }

    fn layout_frame(&self, h: Handle, scrolled: bool) -> Result<Option<LayoutFrame>, Error> {
        self.check(h)?;
        if self.transparent_box(h.1) {
            return Ok(None);
        }
        let l = self.layout.layout(h.1).unwrap();
        let mut size = [l.size.width, l.size.height];
        let mut origin = [0f64; 2];
        let mut key = h.1;
        loop {
            if self.transparent_box(key) {
                key = self.layout.parent(key).unwrap();
                continue;
            }
            let n = &self.nodes[&key];
            if !n.has_layout_box {
                return Ok(None);
            }
            let a = self.placed_layout(key);
            let overlay = self.popup.iter().chain(&self.hint).any(|p| p.root.1 == key);
            let [x, y, w, height] = if overlay || n.grid_box.is_some() {
                n.layout_bounds
            } else {
                [a.location.x, a.location.y, a.size.width, a.size.height]
            };
            if key == h.1 {
                size = [w, height];
            }
            origin[0] += f64::from(x);
            origin[1] += f64::from(y);
            if overlay || (scrolled && self.top_layers.contains(&Handle(self.id, key))) {
                break;
            }
            let Some(parent) = self.layout.parent(key) else {
                break;
            };
            let container = Handle(self.id, parent);
            if scrolled && !self.grids.contains_key(&container) {
                origin[0] -= self
                    .horizontal_range(container)
                    .map_or(0., |r| f64::from(r.0 as f32));
                if !self.rows.contains_key(&container) {
                    origin[1] -= self
                        .scrolls
                        .get(&container)
                        .map_or(0., |s| f64::from(s.translation()));
                }
            }
            key = parent;
        }
        Ok(Some((origin, size)))
    }

    /// Last visible layout box in absolute logical coordinates [x, y, width, height].
    /// Includes scrolling and popup placement, before transforms and pixel snapping.
    pub fn layout_bounds(&self, h: Handle) -> Result<Option<[f32; 4]>, Error> {
        self.check(h)?;
        let node = &self.nodes[&h.1];
        Ok(node.draw.map(|_| node.layout_bounds))
    }
    /// Last computed bounds, absent if clipped away.
    pub fn bounds(&self, h: Handle) -> Result<Option<Rect>, Error> {
        self.check(h)?;
        Ok(self.nodes[&h.1].draw.map(|d| d.bounds))
    }
    /// Physical transformed border box for a rendered node or a clipped
    /// semantic ancestor with visible overflow. Never used for hit testing.
    pub fn semantic_bounds(&self, h: Handle) -> Result<Option<Rect>, Error> {
        if let Some(b) = self.bounds(h)? {
            return Ok(Some(b));
        }
        let Some(&b) = self.semantic_overflow.get(&h) else {
            return Ok(None);
        };
        Ok((self.semantics(h).is_some()
            && !self.accessibility_hidden(h)
            && self.list.iter().any(|d| {
                self.popup_contains(h, d.node)
                    && !self.accessibility_hidden(d.node)
                    && self.in_scope(d.node)
            }))
        .then_some(b))
    }
    /// Physical rectangular clip of the last collected [Draw], or None when
    /// the node has no draw record. Like [Self::bounds], this does not force
    /// layout or account for occlusion by siblings or per-pixel masks.
    pub fn clip_bounds(&self, h: Handle) -> Result<Option<Rect>, Error> {
        self.check(h)?;
        Ok(self.nodes[&h.1].draw.map(|d| d.clip))
    }
    /// Read the current visual and layout slots, including pending writes.
    pub fn properties(&self, h: Handle) -> Result<(&Visual, &Style), Error> {
        self.check(h)?;
        let n = &self.nodes[&h.1];
        Ok((
            n.surface_base.as_deref().unwrap_or(&n.visual),
            self.layout.style(h.1).unwrap(),
        ))
    }
    /// Current scene accent in RGB.
    pub fn accent(&self) -> u32 {
        self.accent
    }
    /// Cumulative measurement callbacks for one node.
    pub fn measurements(&self, h: Handle) -> Result<usize, Error> {
        self.check(h)?;
        Ok(self.nodes[&h.1].measures)
    }
    /// Number of bytes in the backing store and retained pixel layers, excluding resources.
    pub fn pixel_bytes(&self) -> usize {
        self.recycled_label_bytes()
            + self.pixels.capacity() * 4
            + self.retained.underlay_bytes()
            + self.nodes.values().map(Node::layer_bytes).sum::<usize>()
    }
    /// Preserve document traversal when layout attaches a box to another parent.
    /// Unlisted nodes follow in layout order. Empty restores ordinary traversal.
    /// This changes neither paint nor hit order. Overlay tab policies still apply.
    pub fn set_navigation_order(&mut self, order: &[Handle]) -> Result<(), Error> {
        if self.document_order.len() == order.len()
            && order
                .iter()
                .enumerate()
                .all(|(i, h)| self.document_order.get(h) == Some(&i))
        {
            return Ok(());
        }
        let mut ranks = HashMap::with_capacity(order.len());
        for (i, &h) in order.iter().enumerate() {
            self.check(h)?;
            if ranks.insert(h, i).is_some() {
                return Err(Error::Invalid);
            }
        }
        self.document_order = ranks;
        self.dirty.invalidate();
        Ok(())
    }

    /// Mounted views in navigation order, including empty structural grid
    /// cells with a layout box. Unlike the display list this is not a hit
    /// target list. Consumers still apply accessibility hiding and scope.
    pub fn semantic_order(&self) -> impl Iterator<Item = Handle> + '_ {
        let mut seen = std::collections::HashSet::new();
        self.navigation
            .iter()
            .copied()
            .filter(|&h| {
                let Some(n) = self.nodes.get(&h.1) else {
                    return false;
                };
                n.draw.is_some()
                    || (n.has_layout_box
                        && (n.layout_bounds[2] == 0. || n.layout_bounds[3] == 0.)
                        && matches!(
                            self.semantics(h),
                            Some((_, Role::GridCell(_) | Role::GridColumnHeader(_)))
                        )
                        && !self.hidden(h)
                        && self.scroll_layout_bounds(h).ok().flatten().is_some())
            })
            .flat_map(move |h| {
                let mut ancestors = Vec::new();
                if !self.semantic_overflow.is_empty() && !self.accessibility_hidden(h) {
                    let mut parent = self.layout.parent(h.1);
                    while let Some(k) = parent {
                        if self.nodes[&k].draw.is_some() {
                            break;
                        }
                        let p = Handle(self.id, k);
                        if self.semantic_overflow.contains_key(&p)
                            && seen.insert(p)
                            && self.semantic_bounds(p).ok().flatten().is_some()
                        {
                            ancestors.push(p);
                        }
                        parent = self.layout.parent(k);
                    }
                }
                ancestors.into_iter().rev().chain(std::iter::once(h))
            })
    }
    /// Last display list, including transparent containers.
    pub fn display_list(&self) -> &[Draw] {
        &self.list
    }
    /// The last owned frame or GPU readback in row-major 0x00RRGGBB order.
    /// Empty before rendering and after direct CPU presentation. Use [`Scene::render`]
    /// offscreen or [`Scene::set_direct_present`] with `false` for continuous CPU readback.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }
    /// Save the backing store to a PNG. A direct window needs an explicit render first.
    #[cfg(feature = "png")]
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> Result<(), Error> {
        if self.pixels.is_empty() {
            return Err(Error::Surface);
        }
        let png = skia_cpu::encode_frame(&self.pixels, self.width, self.height)?;
        std::fs::write(path, png).map_err(|_| Error::Image)
    }
    /// This build lacks the required image format.
    #[cfg(not(feature = "png"))]
    pub fn save(&self, _path: impl AsRef<std::path::Path>) -> Result<(), Error> {
        Err(Error::Image)
    }
    /// Enable skipping descendants of proven empty clips (default). Disable
    /// before a layout or scroll change to collect every retained node.
    pub fn set_collection_pruning(&mut self, enabled: bool) {
        self.prune_clipped = enabled;
    }

    fn wake_branch(&mut self, mut key: NodeId) {
        while let Some(n) = self.nodes.get_mut(&key) {
            if !std::mem::take(&mut n.clipped_branch) {
                break;
            }
            let Some(parent) = self.layout.parent(key) else {
                break;
            };
            key = parent;
        }
    }

    // An empty paint clip does not remove a scroll descendant from the
    // keyboard sequence. Reuse only retired, plain leaves. Their current
    // logical coordinates come from placed_layout, including for reveal.
    fn retain_clipped_navigation(&mut self, key: NodeId) -> bool {
        use taffy::TraversePartialTree;
        let start = self.navigation.len();
        let parent_visible = self.nodes[&key].visible;
        for child in self.layout.child_ids(key) {
            let h = Handle(self.id, child);
            let n = &self.nodes[&child];
            let l = self.layout.layout(child).unwrap();
            if !n.clipped_branch
                || n.draw.is_some()
                || !n.has_layout_box
                || n.visible != n.visibility.unwrap_or(parent_visible)
                || self.layout.child_count(child) != 0
                || n.grid_box.is_some()
                || l.size.width <= 0.
                || l.size.height <= 0.
                || !matches!(n.visual, Visual::Text(..) | Visual::Empty)
                || n.matrix.is_some()
                || n.affine != Affine::default()
                || n.translate_fraction != 0.
                || n.has_editor()
                || n.native
                || n.selected_break
                || self.motions.geometry(h).is_some()
                || self.top_layers.contains(&h)
                || self.scrolls.contains_key(&h)
                || self.surfaces.contains_key(&h)
                || n.outer_outline.is_some()
                || !n.shadows().is_empty()
                || self.transparent_box(child)
                || self.layout.style(child).unwrap().display == taffy::Display::None
            {
                self.navigation.truncate(start);
                return false;
            }
            if n.visible {
                self.navigation.push(h);
            }
        }
        true
    }

    // resize_boundary certified a fixed, clipped first-level flex box with
    // leaf children. Retain navigation and paint order only if every slot
    // still contributes one draw. A failed attempt falls through to the
    // regular walk with the damage accumulated so far.
    fn recollect_resize(&mut self, key: NodeId) -> bool {
        use taffy::TraversePartialTree;
        let root = &self.nodes[&self.root];
        if self.dirty != Geometry::Resize
            || !self.popup.is_empty()
            || self.hint.is_some()
            || !self.stacking.raised.is_empty()
            || !self.top_layers.is_empty()
            || !self.scrolls.is_empty()
            || !self.grids.is_empty()
            || root.affine != Affine::default()
            || root.matrix.is_some()
            || self.motions.geometry(Handle(self.id, self.root)).is_some()
            || root.draw.is_none()
            || root.ordered_children != 0
        {
            return false;
        }
        let group = &self.nodes[&key];
        if group.layout_bounds[..2] != [0.; 2] {
            return false;
        }
        let end = group.end;
        let count = self.layout.child_count(key) + 1;
        let Some(start) = end.checked_sub(count) else {
            return false;
        };
        let Some(slots) = self.list.get(start..end) else {
            return false;
        };
        for (slot, id) in slots
            .iter()
            .zip(std::iter::once(key).chain(self.layout.child_ids(key)))
        {
            let n = &self.nodes[&id];
            if slot.node.1 != id
                || n.draw != Some(*slot)
                || n.ordered_children != 0
                || n.positioned_paint
                || n.stacking_auto
                || n.grid_box.is_some()
                || !matches!(n.visual, Visual::Empty | Visual::Panel(..))
                || n.affine != Affine::default()
                || n.matrix.is_some()
                || self.motions.geometry(slot.node).is_some()
                || n.disk_envelope().is_some()
            {
                return false;
            }
        }
        let clip = group.effect_clip;
        let disks = self.disk_damage.len();
        self.collect(key, [0.; 2], true, clip, [0.; 2], None);
        if self.disk_damage.len() != disks
            || self.list[start..end]
                .iter()
                .any(|slot| self.nodes[&slot.node.1].draw.is_none())
        {
            return false;
        }
        for slot in &mut self.list[start..end] {
            let draw = self.nodes[&slot.node.1].draw.unwrap();
            if *slot != draw {
                *slot = draw;
            }
        }
        true
    }

    fn collect(
        &mut self,
        key: NodeId,
        [x, y]: [f32; 2],
        patch: bool,
        parent: Option<Rect>,
        grid: [f32; 2],
        navigation: Option<(bool, Option<Rect>)>,
    ) -> bool {
        let (in_scroll, layout_clip) = navigation.unwrap_or((false, parent));
        if self.render_timing {
            self.visited += 1;
        }
        let transparent = self.transparent_box(key);
        let mut l = if transparent {
            taffy::Layout::default()
        } else {
            self.placed_layout(key)
        };
        // Virtual slots are resolved in viewport space, independently of the
        // total scroll extent. Keep huge logical offsets out of f32 layout.
        if let Some([left, top, w, h]) = self.nodes[&key].grid_box.as_ref().map(|b| b.rect) {
            l.location.x = left;
            l.location.y = top;
            l.size = Size {
                width: w,
                height: h,
            };
        }
        let position = self.popup_position(key, l.size.width, l.size.height);
        let (x, y) = position.unwrap_or((x + l.location.x, y + l.location.y));
        let s = self.scale;
        let p = self
            .layout
            .parent(key)
            .filter(|_| !self.top_layers.contains(&Handle(self.id, key)))
            .map(|id| &self.nodes[&id]);
        let affine = self.nodes[&key].affine;
        let matrix = self.nodes[&key].matrix;
        let geometry = self
            .motions
            .geometry(Handle(self.id, key))
            .map(|g| (motion::local_matrix(g, l.size, s), g));
        // Translate paint and hit geometry together, without feeding the shift
        // into the next layout pass or forcing a transformed GPU subtree.
        let shift = self.nodes[&key].translate_fraction * l.size.width * s;
        let paint_shift = p.map_or(0., |node| node.paint_shift) + shift;
        let dx = Node::shift_pixels(paint_shift) as i32;
        let transformed = p.is_some_and(|v| v.transformed)
            || affine != Affine::default()
            || matrix.is_some()
            // A retained identity sample still owns its track, but needs
            // neither outward rounding nor a transformed glyph surface.
            || geometry.is_some_and(|(m,_)| !m.is_identity());
        // Snap shared layout edges in logical space before device scaling.
        // Keep conservative coverage for transforms, hairlines and the viewport.
        // A snapped overlay is positioned in physical pixels. Quantize its
        // contents relative to that origin, not the window logical grid.
        let snap_origin = if position.is_some() {
            if self
                .popup
                .iter()
                .chain(&self.hint)
                .any(|p| p.root.1 == key && p.pixel_snap)
            {
                [x, y]
            } else {
                [0.; 2]
            }
        } else {
            grid
        };
        // Translation changes the destination, not the panel viewport.
        // Snap rounded border edges before composing the local transform.
        let translated_panel = geometry.is_none_or(|(m, _)| m.is_identity() || m.is_translate())
            && affine.degrees == 0.
            && affine.scale == [1.; 2]
            && matrix.is_none_or(|m| m.is_identity() || m.is_translate())
            && p.is_none_or(|parent| parent.world.is_identity() || parent.world.is_translate())
            && (self.nodes[&key].decoration.radii != [0.; 4]
                || matches!(self.nodes[&key].visual, Visual::Panel(_, r) if r > 0.));
        let painted_viewport = transformed
            && (self.has_field_viewport(Handle(self.id, key))
                || (matches!(self.nodes[&key].visual, Visual::Panel(..))
                    && geometry.is_some_and(|(_, g)| motion::has_rotation(g))));
        let snap_viewport = !transformed
            || translated_panel
            || (geometry.is_some() && self.nodes[&key].rounded_fill())
            || painted_viewport
            || matches!(self.nodes[&key].visual, Visual::Picture(_));
        let rotated_panel = (affine.degrees != 0. || p.is_some_and(|parent| parent.world.ky != 0.))
            && matches!(self.nodes[&key].visual, Visual::Panel(..));
        let continuous = self.nodes[&key].continuous_panel();
        #[cfg(feature = "text-input")]
        let web_snap = !transformed
            && self.nodes[&key]
                .editor
                .as_ref()
                .is_some_and(|e| e.web_rows.is_some());
        // A constrained popup can meet a fractional viewport edge exactly.
        // Use its nearest device origin as the grid for the entire surface.
        let project = |v: f32, origin: f32| {
            if self.device_grid {
                ((v - origin) * s + 0.5).floor() + (origin * s).round()
            } else {
                (v - origin + 0.5).floor() * s + (origin * s).round()
            }
        };
        let edges = |start: f32, size: f32, origin: f32| {
            if continuous {
                return (
                    (start * s).floor() as i32,
                    ((start + size) * s).ceil() as i32,
                );
            }
            if rotated_panel && size >= 1. {
                let a = (start - origin).round() + origin;
                return (
                    (a * s).round() as i32,
                    ((a + size.round()) * s).round() as i32,
                );
            }
            let end = start + size;
            // Pictures and gradient fields use the snapped local viewport before the world transform.
            // Outward rounding here would rescale its source when only the origin moves.
            if snap_viewport && key != self.root && size >= 1. {
                // A CSS editor already has physical font advances. Do not round
                // its coordinates to a second, logical grid before painting.
                #[cfg(feature = "text-input")]
                if web_snap {
                    let snap =
                        |v: f32| (((v - origin) * s + 0.5).floor() + (origin * s).round()) as i32;
                    return (snap(start), snap(end));
                }
                let snap = |v: f32| project(v, origin).round() as i32;
                let pair = (snap(start), snap(end));
                if pair.0 < pair.1 {
                    return pair;
                }
            }
            ((start * s).floor() as i32, (end * s).ceil() as i32)
        };
        // Snap the unshifted box once, then move both edges by the same amount.
        let horizontal_edges = |x, w| {
            let (left, right) = edges(x, w, snap_origin[0]);
            (left.saturating_add(dx), right.saturating_add(dx))
        };
        let (left, right) = horizontal_edges(x, l.size.width);
        let (top, bottom) = edges(y, l.size.height, snap_origin[1]);
        let bounds = Rect::new(left, top, right, bottom);
        // A collapsed box has no drawable Rect, but its transform still applies
        // to overflowing descendants. Keep the origin and both edge pairs.
        let base = if let Some(mut m) = matrix {
            let (x, y) = (left as f32, top as f32);
            m.tx *= s;
            m.ty *= s;
            m.pre_translate(-x, -y).post_translate(x, y)
        } else {
            if continuous {
                let dx = dx as f32;
                affine.logical_matrix(
                    [
                        x * s + dx,
                        y * s,
                        (x + l.size.width) * s + dx,
                        (y + l.size.height) * s,
                    ],
                    s,
                )
            } else if rotated_panel && affine.degrees != 0. {
                let (x, y) = (left as f32, top as f32);
                affine.logical_matrix([x, y, x + l.size.width * s, y + l.size.height * s], s)
            } else {
                affine.matrix([left, top, right, bottom], s)
            }
        };
        let local_transform = geometry.map_or(base, |(m, g)| {
            // Fields and rotating panels use a snapped local viewport. Carry the
            // pivot with that viewport, otherwise a fractional layout origin
            // makes the mask orbit as the transform changes. An outward
            // damage envelope is not a viewport. Intersection queries still
            // use the unsnapped logical box.
            let origin = if painted_viewport
                && !continuous
                && key != self.root
                && l.size.width >= 1.
                && l.size.height >= 1.
            {
                [left as f32, top as f32]
            } else {
                [x * s + dx as f32, y * s]
            };
            motion::compose(m, g, l.size, s, origin, base)
        });
        let world = p
            .map_or(Transform::identity(), |p| p.world)
            .pre_concat(local_transform);
        let inverse = world.invert();
        // Zero advance collapses the line box, not the font's ascent and
        // descent. Use those metrics only for collecting visible glyph ink.
        // Keep the transform origin and layout size on the original box.
        let n = &self.nodes[&key];
        let overflow_line = l.size.height == 0.
            && l.size.width > 0.
            && n.visible_axes[1]
            && n.text_style.line_height == Some(0.)
            && !n.has_editor()
            && matches!(&n.visual, Visual::Text(t, ..) if !t.is_empty());
        let bounds = if overflow_line {
            let buf = n.label_buffer(&mut self.fonts, s, Some(l.size.width * s));
            let mut ink_top = top;
            let mut ink_bottom = top;
            let grid = if self.device_grid { 1. } else { s };
            for run in paint::aligned_runs(&buf, grid) {
                let (_, baseline) = n.text_origin(run.line_i, s, run.baseline);
                ink_top =
                    ink_top.min(top.saturating_add((baseline - run.max_ascent).floor() as i32));
                ink_bottom =
                    ink_bottom.max(top.saturating_add((baseline + run.max_descent).ceil() as i32));
            }
            Rect::new(left, ink_top, right, ink_bottom)
        } else {
            bounds
        };
        let draw = bounds
            .filter(|_| inverse.is_some())
            .and_then(|b| composition::mapped(world, b))
            .filter(|_| overflow_line || (l.size.width > 0. && l.size.height > 0.))
            .and_then(|bounds| {
                let clip = parent?.intersection(bounds)?;
                // Fractional text can cover both adjacent pixels at a snapped edge.
                // Keep hit geometry unchanged and respect the ancestor clip.
                #[cfg(windows)]
                let clip = if !transformed
                    && !self.nodes[&key].has_editor()
                    && matches!(self.nodes[&key].visual, Visual::Text(_, _, _, ink) if paint::alpha(ink) == 255)
                {
                    let [left, top, right, bottom] = bounds.edges();
                    // Visible overflow allows glyph side bearings and descenders
                    // beyond the line box. Only the ancestor can then clip ink.
                    let [a,b,c,d] = parent?.edges();
                    let [horizontal,vertical] = self.nodes[&key].visible_axes;
                    let ink = Rect::new(
                        if horizontal { a } else { left.min(((x * s).floor() as i32).saturating_add(dx)) },
                        if vertical { b } else { top },
                        if horizontal { c } else { right.max((((x + l.size.width) * s).ceil() as i32).saturating_add(dx)) },
                        if vertical { d } else { bottom },
                    )?;
                    parent?.intersection(ink)?
                } else {
                    clip
                };
                Some(Draw {
                    node: Handle(self.id, key),
                    bounds,
                    clip,
                })
            });
        let visible = self.nodes[&key]
            .visibility
            .unwrap_or_else(|| p.is_none_or(|a| a.visible));
        let geometry_draw = draw;
        let draw = draw.filter(|_| visible);
        let focused = self.focused() == Some(Handle(self.id, key));
        let n = self.nodes.get_mut(&key).unwrap();
        if self.input.retain_hover
            && (n.visible != visible || n.layout_bounds != [x, y, l.size.width, l.size.height])
        {
            self.input.reset_hover();
        }
        n.visible = visible;
        #[cfg(feature = "text-input")]
        if let Some(e) = &mut n.editor {
            let pad = l.padding;
            let border = l.border;
            let mut insets = [
                pad.left + border.left,
                pad.top + border.top,
                pad.right + border.right,
                pad.bottom + border.bottom,
            ];
            let style = self.layout.style(key).unwrap();
            let stretched = !e.multi
                && e.layout_padding
                && style.position != taffy::Position::Absolute
                && style.size.height.is_auto()
                && !style.margin.top.is_auto()
                && !style.margin.bottom.is_auto()
                && self.layout.parent(key).is_some_and(|id| {
                    let parent = self.layout.style(id).unwrap();
                    parent.display == taffy::Display::Flex
                        && matches!(
                            parent.flex_direction,
                            taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse
                        )
                        && matches!(
                            style.align_self.unwrap_or(parent.align_items),
                            taffy::AlignItems::NORMAL | taffy::AlignItems::STRETCH
                        )
                });
            // Keep the fractional content edges relative to the snapped layer.
            // A layout change can move glyphs without moving the raster box.
            let phase = if web_snap && e.layout_padding {
                // Preserve the unsnapped content origin inside the device-pixel
                // viewport. Round the final glyph baseline only once.
                let residual = |v: f32| (v * s - (v * s + 0.5).floor()) / s;
                insets[1] += residual(y);
                insets[3] -= residual(y + l.size.height);
                [residual(x), residual(x + l.size.width)]
            } else if !e.multi && e.layout_padding && !transformed && l.size.width >= 1. {
                let offset = |v: f32| (v * 64.).floor() / 64. - (v + 0.5).floor();
                [offset(x), offset(x + l.size.width)]
            } else {
                [0.; 2]
            };
            let declared_height =
                (!e.multi && e.web_rows.is_some() && !style.size.height.is_auto())
                    .then_some(style.size.height);
            if e.stretched != stretched
                || e.declared_height != declared_height
                || e.phase != phase
                || (e.layout_padding && e.insets != insets)
            {
                e.phase = phase;
                e.stretched = stretched;
                e.declared_height = declared_height;
                n.layer = None;
                e.stops.clear();
                if let Some(d) = draw {
                    self.damage.invalidate(d.clip);
                }
            }
            e.insets = insets;
        }
        // Percentage padding can change when the containing block resizes
        // even if the border box and its style stay unchanged.
        if n.background_clip != BackgroundClip::BorderBox || n.fill_insets.is_some() {
            let next = match n.background_clip {
                BackgroundClip::BorderBox => None,
                BackgroundClip::PaddingBox => Some(paint::widths(l.border, s)),
                BackgroundClip::ContentBox => Some(paint::widths(l.border + l.padding, s)),
            };
            if n.fill_insets.as_deref() != next.as_ref() {
                n.fill_insets = next.map(Box::new);
                n.clear_layer();
                if let Some(d) = draw {
                    self.damage.invalidate(d.clip);
                }
            }
        }
        if matches!(n.visual, Visual::Text(..)) {
            let insets = l.padding + l.border;
            let next = [insets.left, insets.top, insets.right];
            // Snap block starts on the same logical grid as their containing
            // box. A pixel-snapped overlay can have a fractional grid origin.
            let [ox, oy] = snap_origin;
            let text_origin = [
                (ox * s).round() - ox * s,
                if self.device_grid {
                    (y - oy) * s + (oy * s).round()
                } else {
                    project(y, oy)
                },
            ];
            n.device_metrics = self.device_grid;
            if n.text_insets != next
                || n.text_origin != text_origin
                || (cfg!(windows)
                    && (n.layout_bounds[0] != x || n.layout_bounds[1] != y)
                    && n.local == bounds)
                || (n.text_style != TextStyle::default() && n.layout_bounds[2] != l.size.width)
            {
                n.text_insets = next;
                n.text_origin = text_origin;
                n.clear_layer();
                if let Some(d) = draw {
                    self.damage.invalidate(d.clip);
                }
            }
        }
        // A stepped field can change phase without leaving its snapped
        // viewport, even when its host has no other painted content.
        if n.layout_bounds != [x, y, l.size.width, l.size.height]
            && self
                .relative
                .get(&Handle(self.id, key))
                .is_some_and(|f| f.repeat)
        {
            for d in [n.draw, draw].into_iter().flatten() {
                self.damage.invalidate(d.clip);
            }
        }
        let shifted = n.paint_shift != paint_shift;
        // A face and any rim or shadow share one logical contour.
        // Even without decoration its straight edges can land inside a
        // physical pixel. Keep the integer scissor for damage only.
        // The viewport already has physical dimensions. Projecting its
        // logical size a second time can leave the last row partly unpainted.
        let frame = if key != self.root
            && !self.device_grid
            && !transformed
            && !n.native
            && !n.has_editor()
            && paint_shift == 0.
            && n.border_pattern == OutlinePattern::Solid
            && n.fractional_face(l.border)
            && n.gradient.is_none()
            && n.surface_base.is_none()
            && n.background_image.is_none()
        {
            let [ox, oy] = snap_origin;
            let rect = [
                project(x, ox),
                project(y, oy),
                project(x + l.size.width, ox),
                project(y + l.size.height, oy),
            ];
            rect.iter().any(|v| v.fract() != 0.).then_some(rect)
        } else {
            None
        };
        if n.side_frame.as_deref() != frame.as_ref() {
            n.side_frame = frame.map(Box::new);
            for d in [n.draw, draw].into_iter().flatten() {
                self.damage.invalidate(d.clip);
            }
        }
        // Native path vertices are quantized in device space before caching.
        if n.native
            && (n.local != bounds
                || n.layout_bounds != [x, y, l.size.width, l.size.height]
                || n.transformed != transformed
                || shifted)
        {
            n.clear_layer();
            if let Some(d) = draw {
                self.damage.invalidate(d.clip);
            }
        }
        let moved = n.world != world
            || n.local != bounds
            || shifted
            || (continuous && n.layout_bounds != [x, y, l.size.width, l.size.height]);
        if moved {
            for r in [n.draw, draw].into_iter().flatten() {
                if transformed || n.transformed || shifted {
                    self.damage.invalidate(r.clip)
                }
            }
        }
        n.world = world;
        n.inverse = inverse.unwrap_or_default();
        if matches!(n.visual, Visual::Picture(_)) {
            // Retain both CSS-snapped edges before the integer scissor. An
            // anchored overlay can supply its own grid, so deriving the
            // subpixel phase from the final device rectangle is ambiguous.
            #[cfg(feature = "svg")]
            let phase = if !transformed
                && key != self.root
                && l.size.width >= 1.
                && l.size.height >= 1.
                && let Visual::Picture(img) = &n.visual
                && let Source::Vector(image) = img.0.as_ref()
                && image.web
            {
                let [ox, oy] = snap_origin;
                let edges = [
                    project(x, ox),
                    project(y, oy),
                    project(x + l.size.width, ox),
                    project(y + l.size.height, oy),
                ];
                let [a, b, c, d] = edges.map(f32::round);
                if a < c && b < d {
                    // Both grids snap the origin, never the SVG source size.
                    // Subtracting snapped device edges can lose a pixel even
                    // for an integral span when the origin is a half-pixel.
                    let [left, top, ..] = edges;
                    [
                        left - a,
                        top - b,
                        left + l.size.width * s - c,
                        top + l.size.height * s - d,
                    ]
                } else {
                    [0.; 4]
                }
            } else {
                [0.; 4]
            };
            let next = ImageBox {
                insets: [
                    paint::widths(l.border, 1.),
                    paint::widths(l.border + l.padding, 1.),
                ],
                #[cfg(feature = "svg")]
                phase,
            };
            if n.image_box.as_deref().copied().unwrap_or_default() != next {
                n.image_box = (next != ImageBox::default()).then(|| std::rc::Rc::new(next));
                n.clear_layer();
                if let Some(d) = draw {
                    self.damage.invalidate(d.clip);
                }
            }
        }
        n.local = bounds;
        n.effect_clip = parent;
        if let Some(ratio) = n.clip_ratio {
            n.clip_radius = ratio * l.size.width.min(l.size.height);
        }
        n.paint_shift = paint_shift;
        n.has_layout_box =
            !transparent && self.layout.style(key).unwrap().display != taffy::Display::None;
        n.layout_bounds = [x, y, l.size.width, l.size.height];
        n.transformed = transformed;
        // Outer outlines share the ancestor-clipped overflow and damage path
        // with shadows. Neither expands the layout or pointer target.
        let shadow_clip = draw.and_then(|d| {
            n.shadows()
                .iter()
                .filter_map(|sh| {
                    composition::mapped(world, sh.bounds(bounds?, s)?)?.intersection(parent?)
                })
                .chain(
                    n.outer_outline
                        .map(|(width, _)| (width + n.outline_offset).max(0.))
                        .or_else(|| n.web_focus_ring.then_some(2.))
                        .or_else(|| n.native.then_some(style::FOCUS_EXTENT))
                        .and_then(|width| {
                            let [l, t, r, b] = n.paint_edges();
                            let w = width * s;
                            let outer = Rect::new(
                                (l - w).floor() as i32,
                                (t - w).floor() as i32,
                                (r + w).ceil() as i32,
                                (b + w).ceil() as i32,
                            )?;
                            composition::mapped(world, outer)?.intersection(parent?)
                        }),
                )
                .chain(
                    (!transformed
                        && n.decoration.border.is_some_and(|b| paint::alpha(b) == 0)
                        && paint::widths(l.border, s).iter().any(|&w| w > 0.)
                        && n.gradient.is_none()
                        && matches!(n.visual, Visual::Panel(_, _)))
                    .then(|| n.round_bounds())
                    .flatten()
                    .and_then(|bounds| bounds.intersection(parent?)),
                )
                .chain(
                    n.arc_bounds()
                        .and_then(|bounds| bounds.intersection(parent?)),
                )
                .chain(
                    n.selection_overflow(s)
                        .and_then(|b| composition::mapped(world, b)?.intersection(parent?)),
                )
                .chain(
                    if transformed
                        && self.motions.scales_layer(d.node)
                        && !self.polygons.contains_key(&d.node)
                    {
                        n.raster_envelope(d.clip, paint::widths(l.border, s))
                            .and_then(|r| r.intersection(parent?))
                    } else {
                        None
                    },
                )
                .chain(
                    n.disk_envelope()
                        .and_then(|bounds| bounds.intersection(parent?))
                        .inspect(|r| self.disk_damage.push(*r)),
                )
                .reduce(|a, b| a.bounding_box(b))
        });
        if moved || shadow_clip != n.shadow_clip || n.draw != draw {
            for r in [n.shadow_clip, shadow_clip].into_iter().flatten() {
                self.damage.invalidate(r)
            }
            n.shadow_clip = shadow_clip;
        }
        if n.draw != draw {
            if focused
                || !n.inset_shadows.is_empty()
                || n.inset_outline.is_some()
                || n.has_editor()
                || n.indicator.is_some()
                || n.native
                || !matches!(n.visual, Visual::Empty)
            {
                for d in [n.draw, draw].into_iter().flatten() {
                    self.damage.invalidate(d.clip)
                }
            }
            if draw.is_none() {
                n.clear_layer();
            }
            n.draw = draw;
        }
        // A translated layer can leave the viewport while its layout and
        // keyboard targets remain in place. Never expose this clip to hits.
        let layout_draw = if self.scroll_navigation && transformed && inverse.is_some() {
            bounds.and_then(|bounds| {
                Some(Draw {
                    node: Handle(self.id, key),
                    bounds,
                    clip: layout_clip?.intersection(bounds)?,
                })
            })
        } else {
            None
        };
        if !patch {
            if let Some(d) = draw {
                self.list.push(d);
                self.navigation.push(d.node);
            } else if visible
                && !transparent
                && inverse.is_some()
                && (in_scroll
                    || layout_draw.is_some()
                    || (parent.is_some() && (l.size.width == 0. || l.size.height == 0.)))
                && self.layout.style(key).unwrap().display != taffy::Display::None
            {
                self.navigation.push(Handle(self.id, key));
            }
        }
        // Reserve the same gutter for child paint and hit testing as for layout.
        let axes = self.nodes[&key].visible_axes;
        let clip_children = |parent: Option<Rect>,
                             world: Transform,
                             geometry_draw: Option<Draw>| {
            if transparent {
                parent
            } else if axes != [false; 2]
                && inverse.is_some()
                && self.nodes[&key].clip_radius == 0.
                && !self.nodes[&key].clip_children
                && self.layout.style(key).unwrap().display != taffy::Display::None
            {
                parent.and_then(|parent| {
                    let [a, b, c, d] = parent.edges();
                    if axes == [true, true] {
                        return Some(parent);
                    }
                    let gutter = l.scrollbar_size;
                    let border = l.border;
                    let (left, right) = horizontal_edges(
                        x + border.left,
                        l.size.width - border.left - border.right,
                    );
                    let (top, bottom) = edges(
                        y + border.top,
                        l.size.height - border.top - border.bottom,
                        snap_origin[1],
                    );
                    let [l, t, r, bottom] =
                        composition::mapped(world, Rect::new(left, top, right, bottom)?)?.edges();
                    let x = if axes[0] {
                        (a, c)
                    } else {
                        (l, r.saturating_sub((gutter.width * s).round() as i32))
                    };
                    let y = if axes[1] {
                        (b, d)
                    } else {
                        (t, bottom.saturating_sub((gutter.height * s).round() as i32))
                    };
                    Rect::new(x.0, y.0, x.1, y.1)?.intersection(parent)
                })
            } else {
                geometry_draw.and_then(|d| {
                    let gutter = l.scrollbar_size;
                    if gutter.width == 0.
                        && gutter.height == 0.
                        && !self.scrolls.contains_key(&d.node)
                        && self.layout.style(key).unwrap().overflow == taffy::Point::default()
                    {
                        return Some(d.clip);
                    }
                    let b = l.border;
                    let w = l.size.width - b.left - b.right - gutter.width;
                    let h = l.size.height - b.top - b.bottom - gutter.height;
                    if w <= 0. || h <= 0. {
                        return None;
                    }
                    let (left, right) = horizontal_edges(x + b.left, w);
                    let (top, bottom) = edges(y + b.top, h, snap_origin[1]);
                    composition::mapped(world, Rect::new(left, top, right, bottom)?)?
                        .intersection(d.clip)
                })
            }
        };
        let child_clip = clip_children(parent, world, geometry_draw);
        let navigation_clip = if self.scroll_navigation && transformed {
            clip_children(layout_clip, Transform::identity(), layout_draw)
        } else {
            child_clip
        };
        use taffy::TraversePartialTree;
        // First exit always walks descendants to retire old clips, layers
        // and hits. An empty ancestor clip cannot be escaped, even by a
        // positioned child. The scene root owns independent overlay clips.
        let h = Handle(self.id, key);
        let node = &self.nodes[&key];
        let mut clipped = !transparent
            && self.prune_clipped
            && key != self.root
            && geometry_draw.is_none()
            && !transformed
            && paint_shift == 0.
            && node.grid_box.is_none()
            && (axes == [false; 2] || self.layout.child_count(key) == 0 || {
                // Only certify overflow that Taffy propagates to ancestors.
                let style = self.layout.style(key).unwrap();
                style.overflow.x == taffy::Overflow::Visible
                    && style.overflow.y == taffy::Overflow::Visible
                    && !style.contain.contains_scrollable_overflow()
            })
            && !node.has_editor()
            && node.outer_outline.is_none()
            && node.shadows().is_empty()
            && node.surface_base.is_none()
            && !self.surfaces.contains_key(&h)
            && !self.scrolls.contains_key(&h);
        // The previous walk retired every descendant. Recheck the current
        // layout because an ancestor resize can bring protruding children
        // into view without any local mutation. Include negative overflow
        // and bound both logical snapping and subpixel hairline coverage.
        let outside = |clip: Rect| {
            let [a, b, c, d] = clip.edges();
            let rect = l.scrollable_overflow_rect.rect();
            let left = x + l.border.left;
            let top = y + l.border.top;
            ((left + rect.right + 0.5) * s).ceil() <= a as f32
                || ((top + rect.bottom + 0.5) * s).ceil() <= b as f32
                || ((left + rect.left - 0.5) * s).floor() >= c as f32
                || ((top + rect.top - 0.5) * s).floor() >= d as f32
        };
        // A hidden overflow box is still a programmatic scroll container.
        // It may collapse to zero before its focused descendant is detached.
        // Keep keyboard order through that layout without exposing painted
        // bounds or pointer hits. Overflow::Clip has no such scroll range.
        let in_scroll = in_scroll
            || (self.scroll_navigation && parent.is_some() && {
                let overflow = self.layout.style(key).unwrap().overflow;
                self.scrolls.contains_key(&h)
                    || overflow.x == taffy::Overflow::Hidden
                    || overflow.y == taffy::Overflow::Hidden
            });
        if !patch
            && clipped
            && node.clipped_branch
            && self.layout.child_count(key) > 0
            && child_clip.is_none_or(outside)
            && (!in_scroll || self.retain_clipped_navigation(key))
        {
            if self.render_timing {
                self.culled += 1;
            }
            self.nodes.get_mut(&key).unwrap().end = self.list.len();
            return true;
        }
        let grid = self.grids.contains_key(&h);
        let x = if grid {
            x
        } else {
            x - self
                .horizontal_range(Handle(self.id, key))
                .map_or(0., |r| r.0 as f32)
        };
        let y = if grid || self.rows.contains_key(&Handle(self.id, key)) {
            y
        } else {
            y - self
                .scrolls
                .get(&Handle(self.id, key))
                .map_or(0., scroll::Scroll::translation)
        };
        let overlays = if key == self.root {
            self.top_layers
                .iter()
                .map(|h| h.1)
                .chain(self.popup.iter().chain(&self.hint).map(|p| p.root.1))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        // Preserve allocation-free traversal for the default stacking order.
        let count = self.layout.child_count(key);
        let paint_start = self.list.len();
        let start = self.navigation.len();
        let mut ranges = Vec::new();
        let order = (self.nodes[&key].ordered_children != 0 && count > 1).then(|| {
            let mut children: Vec<_> = self
                .layout
                .children(key)
                .unwrap()
                .into_iter()
                .enumerate()
                .collect();
            children.sort_by_key(|&(_, id)| self.nodes[&id].z_index);
            ranges.resize(count, start..start);
            children
        });
        for i in 0..count {
            let (source, child) = order.as_ref().map_or_else(
                || (i, self.layout.child_at_index(key, i).unwrap()),
                |v| v[i],
            );
            if !overlays.contains(&child) && !self.top_layers.contains(&Handle(self.id, child)) {
                let before = self.navigation.len();
                clipped &= self.collect(
                    child,
                    [x, y],
                    patch,
                    child_clip,
                    snap_origin,
                    Some((in_scroll, navigation_clip)),
                );
                if order.is_some() {
                    ranges[source] = before..self.navigation.len();
                }
            }
        }
        if patch {
            self.nodes.get_mut(&key).unwrap().clipped_branch = clipped;
            return clipped;
        }
        // Record overflow ancestors separately: the box is not a hit or
        // navigation target merely because one of its children is visible.
        if draw.is_none()
            && visible
            && !transparent
            && inverse.is_some()
            && self.list.len() > paint_start
            && let Some(rect) = bounds.and_then(|b| composition::mapped(world, b))
        {
            self.semantic_overflow.insert(h, rect);
        }
        self.stack_table_row(key, paint_start);
        // A stacking change must not move the next Tab stop. Preserve each
        // child's own filtered navigation sequence, including zero-area nodes.
        if order.is_some() {
            let tail = self.navigation.len();
            self.navigation.reserve(tail - start);
            for range in ranges {
                self.navigation.extend_from_within(range);
            }
            self.navigation.copy_within(tail.., start);
            self.navigation.truncate(tail);
        }
        if count > 1 {
            self.stack_flow(key, paint_start);
        }
        self.stack_decorations(key, paint_start, start);
        for child in overlays {
            if self.top_layers.contains(&Handle(self.id, child)) {
                let mut k = Some(child);
                let mut visible = true;
                while let Some(id) = k {
                    if self.layout.style(id).unwrap().display == taffy::Display::None {
                        visible = false;
                        break;
                    }
                    k = self.layout.parent(id);
                }
                self.collect(
                    child,
                    [0.; 2],
                    false,
                    if visible {
                        Rect::new(0, 0, self.width as i32, self.height as i32)
                    } else {
                        None
                    },
                    [0.; 2],
                    None,
                );
                continue;
            }
            self.collect(
                child,
                [x, y],
                false,
                Rect::new(0, 0, self.width as i32, self.height as i32),
                [0.; 2],
                None,
            );
        }
        let node = self.nodes.get_mut(&key).unwrap();
        node.end = self.list.len();
        node.clipped_branch = clipped;
        clipped
    }
    /// Cumulative handle mounts and disposals, excluding the scene root.
    /// A handle that only changes position does not increment either count.
    pub fn lifecycle_counts(&self) -> [u64; 2] {
        self.lifecycle
    }

    /// Allow paint-only style changes to bypass layout and collection (default).
    /// Disable before applying changes to compare against full invalidation.
    pub fn set_paint_only_updates(&mut self, enabled: bool) {
        self.paint_only_updates = enabled;
    }

    /// Enable optional per-render wall times. Disabled by default.
    pub fn set_render_timing(&mut self, enabled: bool) {
        self.render_timing = enabled && !cfg!(target_arch = "wasm32");
    }
    /// Flush layout and paint once. Clean frames perform neither pass.
    pub fn render(&mut self) -> Result<Stats, Error> {
        self.run_frames();
        self.render_owned()
    }

    pub(crate) fn render_owned(&mut self) -> Result<Stats, Error> {
        if self.pixels.is_empty() {
            self.resize_backing();
            self.retained = Default::default();
            self.invalidate_layers();
        }
        self.render_to(Self::submit)
    }
    /// Resolve pending layout without consuming damage or painting. Returns
    /// the logical border-box width even for clipped and zero-width boxes.
    pub fn resolved_width(&mut self, h: Handle) -> Result<f32, Error> {
        self.check(h)?;
        self.resolve_layout(&mut Stats::default())?;
        self.check(h)?;
        Ok(self.layout.layout(h.1).unwrap().size.width)
    }
    /// Current absolute width track value, or last layout width for automatic sizes.
    pub fn sampled_width(&self, h: Handle) -> Option<f32> {
        self.check(h).ok()?;
        let width = self.layout.style(h.1).ok()?.size.width;
        if width.tag() == taffy::Dimension::length(0.).tag() {
            Some(width.value())
        } else {
            Some(self.width_dimension(h))
        }
    }
    fn width_dimension(&self, h: Handle) -> f32 {
        let layout = self.layout.layout(h.1).unwrap();
        let size = layout.size.width;
        if self.layout.style(h.1).unwrap().box_sizing == taffy::BoxSizing::ContentBox {
            let edges = layout.padding + layout.border;
            (size - edges.left - edges.right).max(0.)
        } else {
            size
        }
    }
    /// Current percentage track as a fraction of the containing block.
    /// Unlike sampled_width, this needs no layout pass after a clock tick.
    pub fn sampled_width_percent(&self, h: Handle) -> Option<f32> {
        self.check(h).ok()?;
        let w = self.layout.style(h.1).ok()?.size.width;
        (w.tag() == taffy::Dimension::percent(0.).tag()).then(|| w.value())
    }
    /// Resolve pending layout without consuming damage or painting. Returns
    /// the logical border-box height even for clipped and zero-height boxes.
    pub fn resolved_height(&mut self, h: Handle) -> Result<f32, Error> {
        self.check(h)?;
        self.resolve_layout(&mut Stats::default())?;
        self.check(h)?;
        Ok(self.layout.layout(h.1).unwrap().size.height)
    }
    /// Current absolute height track value, or last layout height for automatic sizes.
    pub fn sampled_height(&self, h: Handle) -> Option<f32> {
        self.check(h).ok()?;
        let height = self.layout.style(h.1).ok()?.size.height;
        if height.tag() == taffy::Dimension::length(0.).tag() {
            Some(height.value())
        } else {
            Some(self.height_dimension(h))
        }
    }
    fn height_dimension(&self, h: Handle) -> f32 {
        let layout = self.layout.layout(h.1).unwrap();
        let size = layout.size.height;
        if self.layout.style(h.1).unwrap().box_sizing == taffy::BoxSizing::ContentBox {
            let edges = layout.padding + layout.border;
            (size - edges.top - edges.bottom).max(0.)
        } else {
            size
        }
    }
    // Virtual views retire their old cells during layout, not during resize.
    // Track the peak across small consecutive resizes. HashMap::capacity alone
    // can underestimate storage after many removals. Keep the caller's reserve
    // and the original scene keys.
    fn trim_retired_nodes(&mut self) {
        let live = self.nodes.len();
        self.mounted_peak = self.mounted_peak.max(live);
        if self.mounted_peak < 512 || live > self.mounted_peak / 2 {
            return;
        }
        self.mounted_peak = live;
        self.nodes.shrink_to(self.reserved_nodes);
        self.input.controls.shrink_to_fit();
        self.list.shrink_to(self.list.len() + self.list.len() / 4);
        self.navigation
            .shrink_to(self.navigation.len() + self.navigation.len() / 4);
        self.semantic_overflow.shrink_to_fit();
    }

    fn resolve_layout(&mut self, stats: &mut Stats) -> Result<(), Error> {
        if self.dirty.pending() {
            let size = Size {
                width: self.width as f32 / self.scale,
                height: self.height as f32 / self.scale,
            };
            let mut root = self.layout.style(self.root).unwrap().clone();
            let fixed = size.map(taffy::style_helpers::length);
            if root.size != fixed {
                root.size = fixed;
                self.layout.set_style(self.root, root).unwrap();
            }
            let mut pass = 0;
            let mut flow_passes = 0;
            while pass <= 1 + (self.popup.len() + usize::from(self.hint.is_some())) {
                let phase = self.render_timing.then(std::time::Instant::now);
                // A virtual view may have released its children in the previous
                // pass. Compact before projecting or measuring any boxes.
                if self
                    .layout
                    .compact_if_sparse(&self.nodes, self.reserved_nodes)
                {
                    // Retained commands own their blobs. Retire excess lookup
                    // entries once after a large view collapses.
                    self.trim_text_entries(self.nodes.len().saturating_mul(2));
                }
                let mut projection = self.project_boxes();
                // Scroll offsets and paint transforms can require collection
                // without invalidating any Taffy measurements.
                let mut local = self.layout.pending_root.take();
                let mut resized = None;
                while self.layout.dirty(self.root).unwrap() {
                    let solve = local.take().unwrap_or(self.root);
                    let previous = *self.layout.layout(solve).unwrap();
                    self.centered_rows.get_mut().clear();
                    self.shrink_rows.get_mut().clear();
                    if phase.is_some() {
                        stats.layout_passes += 1;
                    }
                    self.layout
                        .compute_layout_with_measure(
                            solve,
                            size.map(AvailableSpace::Definite),
                            |input, key, _, style| {
                                let text_start = (self.render_timing
                                    && matches!(self.nodes[&key].visual, Visual::Text(..)))
                                .then(std::time::Instant::now);
                                let mut output = taffy::compute_leaf_layout(
                                    input,
                                    style,
                                    |_, _| 0.,
                                    |known, available| {
                                        let n = self.nodes.get_mut(&key).unwrap();
                                        n.measures += 1;
                                        #[cfg(all(
                                            feature = "inspector-live",
                                            not(target_arch = "wasm32")
                                        ))]
                                        if let Some(l) = self.live.as_mut().filter(|l| l.active) {
                                            l.depth.work(Handle(self.id, key), 1, 0);
                                        }
                                        stats.measurements += 1;
                                        // Suppress only the intrinsic strut of a bare empty label.
                                        // Taffy still resolves the box and all explicit constraints.
                                        if n.collapse_empty_text
                                            && matches!(&n.visual, Visual::Text(t, ..) if t.is_empty())
                                            && !n.has_editor()
                                            && n.prefix.is_none()
                                            && n.flow.is_none()
                                            && n.inline_flow.is_none()
                                            && (n.runs.is_empty()
                                                || matches!(n.runs.as_slice(), [r] if r.text.is_empty()))
                                            && !self.formatting.lines.contains_key(&key)
                                        {
                                            return Size {
                                                width: known.width.unwrap_or(0.),
                                                height: known.height.unwrap_or(0.),
                                            };
                                        }
                                        #[cfg(feature = "text-input")]
                                        if let Some(e) = n.editor.as_ref()
                                            && (e.columns.is_some() || e.web_rows.is_some())
                                            && let Some(paint::EditorMetrics {width, line, ..}) = self.fonts.editor_measure(n, self.scale)
                                        {
                                            return Size {
                                                width: known.width.unwrap_or(if e.columns.is_some() { width } else { 0. }),
                                                height: known.height.unwrap_or_else(|| e.web_rows.map_or_else(
                                                    || self.fonts.measure(&n.visual).height,
                                                    |(rows, ..)| f32::from(rows) * line,
                                                )),
                                            };
                                        }
                                        if let Visual::Text(text, size, weight, _) = &n.visual
                                            && (n.prefix.is_some()
                                                || n.typography.is_some()
                                                || n.text_style != TextStyle::default()
                                                || !n.runs.is_empty())
                                        {
                                            let width = known.width.or(match available.width {
                                                AvailableSpace::Definite(w) => Some(w),
                                                AvailableSpace::MinContent
                                                    if n.text_style.wrap
                                                        || n.text_style.ellipsis =>
                                                {
                                                    Some(1.)
                                                }
                                                _ => None,
                                            });
                                            if n.prefix.is_some() {
                                                let m =
                                                    flow::Flow::prefixed(n, &mut self.fonts, width);
                                                return Size {
                                                    width: known.width.unwrap_or(m.advance),
                                                    height: known.height.unwrap_or(m.height.ceil()),
                                                };
                                            }
                                            if let Some(flow) = &n.flow {
                                                return Size {
                                                    width: known.width.unwrap_or(flow.width),
                                                    height: known
                                                        .height
                                                        .unwrap_or(flow.height.ceil()),
                                                };
                                            }
                                            // BreakWord permits emergency wrapping at used width but
                                            // does not reduce the intrinsic minimum to one cluster.
                                            let mut shape = n.typography.clone();
                                            if known.width.is_none()
                                                && available.width == AvailableSpace::MinContent
                                                && let Some(t) = &mut shape
                                                && t.paragraph.is_some_and(|p| {
                                                    p.overflow_wrap == OverflowWrap::BreakWord
                                                })
                                            {
                                                std::rc::Rc::make_mut(t)
                                                    .paragraph
                                                    .as_mut()
                                                    .unwrap()
                                                    .overflow_wrap = OverflowWrap::Normal;
                                            }
                                            // In Taffy's size pass the known width is the border
                                            // box. Available space already excludes both insets,
                                            // as it does during layout and painting.
                                            let width = match available.width {
                                                AvailableSpace::Definite(content) if n.text_style.wrap => Some(content.max(0.)),
                                                _ => width,
                                            };
                                            // Min-content may override BreakWord for this call only.
                                            let reuse = n.simple_wrap() && shape == n.typography;
                                            let m = if reuse && let Some(m) = n.intrinsic.line(width) { m } else {
                                                let m = self.fonts.leaf_metrics(
                                                &shape,
                                                text,
                                                *size,
                                                *weight,
                                                &n.text_style,
                                                width,
                                                &n.runs,
                                            );
                                                if reuse { n.intrinsic.remember(width,m); }
                                                m
                                            };
                                            if width.is_none() && available.width == AvailableSpace::MaxContent {
                                                n.text_basis = m.size.width;
                                            }
                                            return Size {
                                                width: known.width.unwrap_or(m.size.width),
                                                height: known.height.unwrap_or(m.size.height),
                                            };
                                        }
                                        if let Some([w, h]) =
                                            n.natural_surface_size().or_else(|| match &n.visual {
                                                Visual::Picture(image) => {
                                                    Some(image.intrinsic_size())
                                                }
                                                _ => None,
                                            })
                                        {
                                            return Size {
                                                width: known.width.unwrap_or_else(|| {
                                                    known.height.map_or(w, |y| y * w / h)
                                                }),
                                                height: known.height.unwrap_or_else(|| {
                                                    known.width.map_or(h, |x| x * h / w)
                                                }),
                                            };
                                        }
                                        let m = if let Intrinsic::Plain(size)=n.intrinsic { size } else {
                                            let size=self.fonts.measure(&n.visual);
                                            n.intrinsic=Intrinsic::Plain(size);
                                            size
                                        };
                                        Size {
                                            width: known.width.unwrap_or(m.width),
                                            height: known.height.unwrap_or(m.height),
                                        }
                                    },
                                );
                                let n = &self.nodes[&key];
                                if let Visual::Text(text, size, weight, _) = &n.visual
                                    && !text.is_empty()
                                    && !n.has_editor()
                                {
                                    use taffy::util::ResolveOrZero;
                                    let padding = style
                                        .padding
                                        .resolve_or_zero(input.parent_size.width, |_, _| 0.);
                                    let border = style
                                        .border
                                        .resolve_or_zero(input.parent_size.width, |_, _| 0.);
                                    let inset = padding + border;
                                    if let Some(flow) = &n.flow {
                                        output.baselines.first = Some(inset.top + flow.first);
                                        output.baselines.last = Some(inset.top + flow.last);
                                        if let Some(t) = text_start {
                                            stats.text_layout_time += t.elapsed();
                                        }
                                        return output;
                                    }
                                    let width = (n.text_style != TextStyle::default()).then_some(
                                        (output.size.width - inset.left - inset.right).max(1.),
                                    );
                                    let m = if n.simple_wrap() && let Some(m)=n.intrinsic.line(width) { m } else { self.fonts.leaf_metrics(
                                        &n.typography,
                                        text,
                                        *size,
                                        *weight,
                                        &n.text_style,
                                        width,
                                        &n.runs,
                                    )
                                    };
                                    output.baselines.first = m.first.map(|v| inset.top + v);
                                    output.baselines.last = m.last.map(|v| inset.top + v);
                                }
                                if let Some(t) = text_start {
                                    stats.text_layout_time += t.elapsed();
                                }
                                output
                            },
                        )
                        .unwrap();
                    if solve != self.root {
                        // Clip contains all child overflow. If any other field
                        // changed, solve the normal root before exposing geometry.
                        let mut current = *self.layout.layout(solve).unwrap();
                        current.scrollable_overflow_rect = previous.scrollable_overflow_rect;
                        if current == previous {
                            resized = Some(solve);
                            break;
                        }
                        self.layout.mark_dirty(solve).unwrap();
                        continue;
                    }
                    if !self.next_projection(&mut projection) {
                        break;
                    }
                }
                self.restore_boxes(projection);
                if let Some(t) = phase {
                    stats.compute_time += t.elapsed();
                }
                let phase = self.render_timing.then(std::time::Instant::now);
                let again = flow_passes < self.wrapped.len() && self.sync_flow();
                if let Some(t) = phase {
                    stats.flow_time += t.elapsed();
                }
                if again {
                    flow_passes += 1;
                    continue;
                }
                let phase = self.render_timing.then(std::time::Instant::now);
                let again = pass == 0 && self.sync_scrolls()?;
                if let Some(t) = phase {
                    stats.scroll_time += t.elapsed();
                }
                if again {
                    pass += 1;
                    continue;
                }
                let phase = self.render_timing.then(std::time::Instant::now);
                let motion = self.damage.motion.take();
                if !resized.is_some_and(|id| self.recollect_resize(id)) {
                    let previous = std::mem::take(&mut self.stacking.raised);
                    self.list.clear();
                    self.disk_damage.clear();
                    self.navigation.clear();
                    self.semantic_overflow.clear();
                    self.collect(
                        self.root,
                        [0.; 2],
                        false,
                        Rect::new(0, 0, self.width as i32, self.height as i32),
                        [0.; 2],
                        None,
                    );
                    self.finish_stacking(previous);
                    if !self.document_order.is_empty() {
                        self.navigation.sort_by_key(|h| {
                            self.document_order.get(h).copied().unwrap_or(usize::MAX)
                        });
                    }
                    self.order_overlay_navigation();
                }
                self.damage.motion = motion;
                if let Some(t) = phase {
                    stats.collect_time += t.elapsed();
                }
                let phase = self.render_timing.then(std::time::Instant::now);
                let finished = pass > (self.popup.len() + usize::from(self.hint.is_some()))
                    || !self.sync_anchored_popups();
                if let Some(t) = phase {
                    stats.popup_time += t.elapsed();
                }
                if finished {
                    break;
                }
                pass += 1;
            }
            let phase = self.render_timing.then(std::time::Instant::now);
            while let Some(i) = self
                .popup
                .iter()
                .position(|p| !p.viewport && self.nodes[&p.owner.1].draw.is_none())
            {
                let h = self.popup[i].root;
                self.remove(h)?;
                self.navigation.retain(|h| self.nodes.contains_key(&h.1));
                self.list.retain(|d| self.nodes.contains_key(&d.node.1));
            }
            if self
                .hint
                .as_ref()
                .is_some_and(|p| self.nodes[&p.owner.1].draw.is_none() || self.hidden(p.owner))
            {
                self.dismiss_hint();
            }
            if let Some(t) = phase {
                stats.popup_time += t.elapsed();
            }
            let phase = self.render_timing.then(std::time::Instant::now);
            self.finish_hover();
            self.reconcile();
            self.refresh_edge_selection();
            if let Some(t) = phase {
                stats.reconcile_time += t.elapsed();
            }
            self.layout_scale = self.scale;
            self.dirty = Geometry::Clean;
            self.trim_retired_nodes();
        }
        Ok(())
    }
    // Entry points drain the current callback batch before choosing the target.
    // Retrying a frame or switching backends must not drain the next batch.
    fn render_to(
        &mut self,
        submit: impl FnOnce(&mut Self, &[Rect], &mut Stats) -> Result<(), Error>,
    ) -> Result<Stats, Error> {
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        if std::mem::take(&mut self.offscreen_frame) != 0 {
            self.redraw_all();
        }
        let mut stats = Stats::default();
        let start = self.render_timing.then(std::time::Instant::now);
        if self.render_timing {
            self.culled = 0;
            self.visited = 0;
            self.fonts.measure_work = Some(Default::default());
        }
        let layout_changed = self.dirty.pending();
        let layout = self.resolve_layout(&mut stats);
        if let Some(work) = self.fonts.measure_work.take() {
            stats.collected = self.visited;
            stats.culled_roots = self.culled;
            stats.metric_hits = work.hits;
            stats.metric_misses = work.misses;
            stats.metric_bypasses = work.bypasses;
            stats.metric_evictions = work.evictions;
            stats.shape_calls = work.shapes;
        }
        layout?;
        if let Some(t) = start {
            stats.layout_time = t.elapsed();
        }
        self.notify_scroll();
        #[cfg(all(windows, feature = "text-input"))]
        self.refresh_caret_overlay(layout_changed);
        #[cfg(windows)]
        self.refresh_positioned_text();
        if (self.native_effects
            || !self.effects.is_empty()
            || !self.precise.is_empty()
            || !self.relative.is_empty()
            || !self.relative_masks.is_empty()
            || !self.polygons.is_empty()
            || !self.mask_stacks.is_empty())
            && self.damage.pending().is_some()
        {
            if layout_changed || !self.native_effects {
                self.invalidate_layers();
            } else {
                let spans = self
                    .list
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| {
                        self.effects.contains_key(&d.node)
                            || self.has_fields(d.node)
                            || !self.nodes[&d.node.1].inset_shadows.is_empty()
                    })
                    .map(|(i, _)| self.paint_region(&self.list, i))
                    .collect();
                self.damage.expand_effects(spans);
            }
        }
        if !self.disk_damage.is_empty() && self.damage.pending().is_some() {
            self.damage.expand_effects(self.disk_damage.clone());
        }
        if let Some(area) = self.damage.pending() {
            stats.damage = Some(area);
            if layout_changed || self.dirty.pending() || !self.paint_only_updates {
                self.damage.visuals.clear();
            }
            let parts = self.damage.take();
            let start = self.render_timing.then(std::time::Instant::now);
            if let Err(e) = submit(self, &parts, &mut stats) {
                self.damage.invalidate(area);
                return Err(e);
            }
            if let Some(t) = start {
                stats.paint_time = t.elapsed();
            }
            self.damage.visuals.clear();
            self.damage.motion = None;
            if stats.regions.is_empty() {
                stats.regions = parts;
            }
            self.record(Event::Frame(area));
        }
        #[cfg(feature = "window")]
        {
            stats.font_wait = std::mem::take(&mut self.fonts.wait);
        }
        Ok(stats)
    }
}

impl Scene {
    /// Current client surface dimensions in physical pixels.
    pub fn physical_size(&self) -> [u32; 2] {
        [self.width, self.height]
    }

    /// Viewport size in logical pixels.
    pub fn logical_size(&self) -> [f32; 2] {
        [
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        ]
    }
}

impl Scene {
    pub(crate) fn has_editor(&self, h: Handle) -> bool {
        h.0 == self.id && self.nodes.get(&h.1).is_some_and(Node::has_editor)
    }
    fn editor_composing(&self, h: Handle) -> bool {
        #[cfg(feature = "text-input")]
        {
            self.editor(h).is_some_and(Editor::composing)
        }
        #[cfg(not(feature = "text-input"))]
        {
            let _ = h;
            false
        }
    }
}

impl Node {
    pub(super) fn lcd_offset(&self, scale: f32) -> [f32; 2] {
        // Keep the continuous inline start until the font strike selects a
        // device phase. The snapped box and inset are already in the canvas
        // origin, including any rounding across a fractional device grid.
        let start = self.layout_bounds[0] + self.text_insets[0];
        let box_start = (self.layout_bounds[0] + 0.5).floor();
        let x = start * scale + self.text_origin[0]
            - (box_start * scale).round()
            - (self.text_insets[0] * scale).round();
        // Retain the vertical device-pixel phase until the combined baseline
        // is snapped. A cached layer must follow both axes when moved.
        let top = self.text_origin[1];
        let inset = self.text_insets[1] * scale;
        // A pixel-snapped overlay can have a different raster origin than
        // the window grid. Keep the glyph at its logical device coordinate.
        let mut offset = [x, top - top.round() + inset - inset.round()];
        if !self.transformed
            && let Some(local) = self.local
        {
            let [left, y, _, _] = local.edges();
            offset[0] +=
                (box_start * scale).round() + Self::shift_pixels(self.paint_shift) - left as f32;
            offset[1] += top.round() - y as f32;
        } else if self.layout_bounds[3] == 0.
            && let Some(local) = self.local
        {
            offset[1] += top.round() - local.edges()[1] as f32;
        }
        offset
    }
}

/// Whether a secondary pointer button triggers the native context menu on release.
pub const CONTEXT_MENU_ON_RELEASE: bool = cfg!(windows);
