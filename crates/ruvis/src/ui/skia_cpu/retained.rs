//! Ordered Skia display list shared by the raster and external surface targets.
//! A command can move above a cached plane only if its output cannot affect
//! any later retained command (including backdrop reads and shadow extents).
use super::*;
use backend::Frame;
#[cfg(not(target_arch = "wasm32"))]
mod bands;
pub(in crate::ui) mod composite;
mod fan;
mod labels;
pub(super) mod sampling;
use labels::PreviousLabels;
mod shadows;
mod underlay;
impl Scene {
    fn viewport_color(&self) -> sk::Color {
        sk::Color::from(0xff000000 | self.viewport_background())
    }

    /// Node and operation that failed during the last Skia recording, if any.
    pub fn paint_error(&self) -> Option<(Handle, &'static str)> {
        self.paint_error
    }
}
use std::rc::Rc;

#[derive(Clone, PartialEq)]
struct Clip([f32; 4], [f32; 4]);
impl Clip {
    fn shape(&self) -> sk::RRect {
        paint::rounded_box(self.0, self.1)
    }
}
#[derive(Clone, PartialEq)]
struct TextKey {
    style: TextStyle,
    ty: Option<Rc<Shaping>>,
    runs: Vec<TextRun>,
    insets: [f32; 3],
    layout: [f32; 4],
    offset: [f32; 2],
}
#[derive(Clone, PartialEq)]
struct Key {
    // The enclosing plane will position glyphs at the final device phase.
    device_text: bool,
    lcd: bool,
    bounds: Rect,
    // A solid fill retains its logical edges separately from the scissor.
    // Two contours can share the same integer bounds after a layout change.
    fill_edges: Option<[f32; 4]>,
    clip: Rect,
    scale: f32,
    accent: u32,
    visual: Visual,
    decoration: Decoration,
    widths: [f32; 4],
    button_theme: Option<ButtonTheme>,
    fill_insets: [f32; 4],
    shadows: Vec<Shadow>,
    shadow_clip: Option<Rect>,
    full_disk: bool,
    gradient: Option<GradientFill>,
    gradient_dither: bool,
    blur: f32,
    clips: Vec<Clip>,
    text: Option<Box<TextKey>>,
    fit: ImageFit,
    position: [f32; 2],
    #[cfg(feature = "svg")]
    image_box: Option<Rc<ImageBox>>,
}
#[derive(Clone)]
enum Recording {
    Solid,
    Picture(sk::Picture),
    Label(strikes::Strike, usize),
}
#[derive(Clone)]
struct Command {
    source: usize,
    key: Key,
    recording: Recording,
    area: Rect,
    base: bool,
}
/// Cache immutable Skia recordings, never device pixels. Bound both the
/// memory held by recordings and their logical pixel footprint. A transform
/// or opacity on the parent is applied at replay, outside the recording.
#[derive(Default)]
pub(in crate::ui) struct Gradients {
    entries: std::collections::VecDeque<GradientEntry>,
    bytes: usize,
    footprint: usize,
}
struct GradientEntry {
    viewport: Rect,
    op: Command,
    bytes: usize,
    footprint: usize,
}
impl Gradients {
    pub(in crate::ui) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(in crate::ui) fn trim(&mut self, budget: usize) {
        while self.footprint > budget || self.entries.len() > 256 {
            let Some(old) = self.entries.pop_front() else {
                break;
            };
            self.footprint -= old.footprint;
            self.bytes -= old.bytes;
        }
    }

    fn record(
        &mut self,
        key: Key,
        n: &Node,
        fonts: &mut paint::Fonts,
        viewport: Rect,
        budget: usize,
        stats: &mut Stats,
    ) -> Option<Command> {
        if key.gradient.is_none()
            || !matches!(key.visual, Visual::Panel(..))
            || key.blur != 0.
            || !key.shadows.is_empty()
        {
            return key.record(n, fonts, viewport);
        }
        if let Some(i) = self
            .entries
            .iter()
            .position(|v| v.viewport == viewport && v.op.key == key)
        {
            let entry = self.entries.remove(i)?;
            let op = entry.op.clone();
            self.entries.push_back(entry);
            stats.gradient_hits += 1;
            return Some(op);
        }
        let op = key.record(n, fonts, viewport)?;
        stats.gradient_builds += 1;
        let [x, y, r, b] = op.key.bounds.edges();
        let bytes = cost(std::slice::from_ref(&op))
            + (std::mem::size_of::<GradientEntry>() - std::mem::size_of::<Command>());
        let footprint = (r.abs_diff(x) as usize)
            .saturating_mul(b.abs_diff(y) as usize)
            .saturating_mul(4)
            .max(bytes);
        if footprint <= budget {
            self.entries.push_back(GradientEntry {
                viewport,
                op: op.clone(),
                bytes,
                footprint,
            });
            self.bytes += bytes;
            self.footprint += footprint;
            self.trim(budget);
        }
        Some(op)
    }
}

enum Body<'a> {
    Panel([f32; 4], [f32; 4]),
    Label(&'a strikes::Strike, (f32, f32)),
}
struct Primitive<'a> {
    clip: Rect,
    clips: &'a [Clip],
    color: sk::Color,
    body: Body<'a>,
}
impl Primitive<'_> {
    fn play(&self, c: &sk::Canvas) {
        let mark = c.save();
        for clip in self.clips {
            let shape = clip.shape();
            if !contour::clip(c, shape) {
                c.clip_rrect(shape, None, true);
            }
        }
        // Preserve the recorded scissor for partial replay. Only a
        // fractional, unrounded rectangle can provide its own AA clip.
        let matrix = c.local_to_device_as_3x3();
        let fractional_rect = matches!(self.body, Body::Panel(bounds, radii)
            if radii == [0.; 4] && bounds == self.clip.edges().map(|v| v as f32))
            && matrix.is_translate()
            && (matrix.translate_x().fract() != 0. || matrix.translate_y().fract() != 0.);
        if !fractional_rect {
            c.clip_rect(rect(self.clip), None, false);
        }
        let mut p = sk::Paint::default();
        p.set_anti_alias(true).set_color(self.color);
        match self.body {
            Body::Panel(bounds, radii) => {
                let shape = Clip(bounds, radii).shape();
                if fractional_rect {
                    // The device clip already limits the plane. Apply the
                    // translated shape once, including the trailing span.
                    c.clip_rect(shape.rect(), None, true);
                    c.draw_paint(&p);
                } else if shape.is_rect() || !rounded_fill(c, shape, self.color) {
                    let origin = (shape.rect().left, shape.rect().top);
                    c.translate(origin);
                    c.draw_rrect(shape.with_offset((-origin.0, -origin.1)), &p);
                }
            }
            Body::Label(blob, origin) => {
                blob.draw(c, origin, self.color, false);
            }
        }
        c.restore_to_count(mark);
    }
}

impl Command {
    fn origin(&self) -> (f32, f32) {
        let [x, y, _, _] = self.key.bounds.edges();
        let label = self.key.text.as_ref().unwrap();
        let [l, t, _] = label.insets.map(|v| (v * self.key.scale).round());
        (x as f32 + l + self.key.replay_shift(label), y as f32 + t)
    }
    fn primitive(&self) -> Primitive<'_> {
        let (ink, body) = match (&self.recording, &self.key.visual) {
            (Recording::Solid, Visual::Panel(ink, _)) => (
                *ink,
                Body::Panel(
                    self.key
                        .fill_edges
                        .unwrap_or_else(|| self.key.bounds.edges().map(|v| v as f32)),
                    self.key.resolved_radii(),
                ),
            ),
            (Recording::Label(blob, _), Visual::Text(_, _, _, ink)) => {
                (*ink, Body::Label(blob, self.origin()))
            }
            _ => unreachable!("recording must match its visual"),
        };
        Primitive {
            body,
            clip: self.key.clip,
            clips: &self.key.clips,
            color: color(ink, self.key.accent),
        }
    }
    fn play(&self, c: &sk::Canvas, st: &mut Stats) {
        if let Recording::Picture(picture) = &self.recording {
            c.draw_picture(picture, None, None);
        } else {
            self.primitive().play(c);
        }
        st.painted += 1;
        match self.key.visual {
            Visual::Text(..) => st.skia_draws[1] += 1,
            Visual::Panel(..) => st.skia_draws[0] += 1,
            #[cfg(feature = "vulkan")]
            Visual::Vector(_) if c.recording_context().is_some() => st.gpu_paths += 1,
            _ => {}
        }
        st.skia_shadows += self.key.shadows.len();
        st.skia_blurs += usize::from(self.key.blur > 0.);
    }
    fn input(&self) -> Rect {
        let extra = (self.key.blur * 4.).ceil() as i32;
        let [l, t, r, b] = self.area.edges();
        Rect::new(
            l.saturating_sub(extra),
            t.saturating_sub(extra),
            r.saturating_add(extra),
            b.saturating_add(extra),
        )
        .unwrap()
    }
}
fn shader(g: GradientFill, r: sk::Rect, accent: u32) -> Option<sk::Shader> {
    let pt = |v: [f32; 2]| (r.left + v[0] * r.width(), r.top + v[1] * r.height());
    #[allow(deprecated)]
    match g {
        GradientFill::Linear(g) => sk::gradient_shader::linear(
            (pt(g.start), pt(g.end)),
            &[color(g.from, accent), color(g.to, accent)][..],
            None,
            sk::TileMode::Clamp,
            Some(sk::gradient_shader::Flags::INTERPOLATE_COLORS_IN_PREMUL),
            None,
        ),
        GradientFill::Background(g) => sk::gradient_shader::linear(
            (pt(g.start), pt(g.end)),
            &g.stops.map(|(_, c)| color(c, accent))[..],
            Some(&g.stops.map(|(x, _)| x)[..]),
            sk::TileMode::Clamp,
            Some(sk::gradient_shader::Flags::INTERPOLATE_COLORS_IN_PREMUL),
            None,
        ),
    }
}
// Use the same fitted viewport in retained and scoped replay. The outer
// clip, damage rectangle and hit geometry remain in integer device pixels.
#[cfg(feature = "svg")]
fn svg_viewport(r: sk::Rect, image_box: Option<&ImageBox>) -> sk::Rect {
    let Some(b) = image_box else { return r };
    if r.is_empty() {
        return r;
    }
    let [l, t, right, bottom] = b.phase;
    sk::Rect::new(r.left + l, r.top + t, r.right + right, r.bottom + bottom)
}

// Object-fit determines the image viewport independently of the ancestor
// damage clip. Only the fitted box may clamp sampling at a source edge.
#[cfg(feature = "svg")]
fn draw_svg(
    c: &sk::Canvas,
    img: &Image,
    r: sk::Rect,
    fit: ImageFit,
    pos: [f32; 2],
    scale: f32,
) -> Option<()> {
    let Source::Vector(image) = img.0.as_ref() else {
        return None;
    };
    let natural = image.size;
    let mut tr = fit.mapping(r.width(), r.height(), natural, scale, pos);
    if fit == ImageFit::Stretch {
        if let Some(viewport) = &image.viewport {
            tr = viewport.mapping(natural, [r.width(), r.height()]);
        }
    } else if matches!(
        fit,
        ImageFit::Contain | ImageFit::ScaleDown | ImageFit::Cover
    ) {
        // Snap both edges locally before applying ancestor transforms.
        let edges = |offset: &mut f32, factor: &mut f32, size: f32, extent: f32| {
            let span = *factor * size;
            if (span - extent).abs() <= f32::EPSILON * extent {
                return;
            }
            let a = (*offset / scale).round() * scale;
            let b = ((*offset + span) / scale).round() * scale;
            if b > a {
                *offset = a;
                *factor = (b - a) / size;
            }
        };
        edges(&mut tr.tx, &mut tr.sx, natural[0], r.width());
        edges(&mut tr.ty, &mut tr.sy, natural[1], r.height());
    }
    let restore = c.save();
    c.clip_rect(r, None, false);
    c.translate((r.left, r.top));
    c.concat(&matrix(tr));
    image.playback(c);
    c.restore_to_count(restore);
    Some(())
}

fn draw_bitmap(
    c: &sk::Canvas,
    img: &sk::Image,
    r: sk::Rect,
    fit: ImageFit,
    pos: [f32; 2],
    scale: f32,
    natural: Option<[f32; 2]>,
) {
    if r.is_empty() {
        return;
    }
    let size = [img.width() as f32, img.height() as f32];
    let dims = natural.unwrap_or(size);
    let tr = fit.mapping(r.width(), r.height(), dims, scale, pos);
    let edges = |a: f32, size: f32, extent: f32| {
        if natural.is_none()
            && matches!(fit, ImageFit::Contain | ImageFit::ScaleDown)
            && size < extent - f32::EPSILON * extent
        {
            let l = (a / scale).round() * scale;
            let h = ((a + size) / scale).round() * scale;
            if h > l {
                return (l, h);
            }
        }
        (a, a + size)
    };
    let (x, z) = edges(tr.tx, tr.sx * dims[0], r.width());
    let (y, b) = edges(tr.ty, tr.sy * dims[1], r.height());
    let dst = sk::Rect::new(
        r.left + x.max(0.),
        r.top + y.max(0.),
        r.left + z.min(r.width()),
        r.top + b.min(r.height()),
    );
    if dst.is_empty() || z <= x || b <= y {
        return;
    }
    let sx = size[0] / (z - x);
    let sy = size[1] / (b - y);
    let src = sk::Rect::new(
        (-x * sx).max(0.),
        (-y * sy).max(0.),
        ((r.width() - x) * sx).min(size[0]),
        ((r.height() - y) * sy).min(size[1]),
    );
    if (sx != 1. || sy != 1.)
        && let Some(shader) = sampling::bitmap(img, [r.left + x, r.top + y, sx, sy], src)
    {
        c.draw_rect(dst, sk::Paint::default().set_shader(shader));
        return;
    }
    c.draw_image_rect_with_sampling_options(
        img,
        Some((&src, sk::canvas::SrcRectConstraint::Strict)),
        dst,
        sk::FilterMode::Linear,
        &sk::Paint::default(),
    );
}
fn inner_border(outer: &sk::RRect, [l, t, r, b]: [f32; 4]) -> Option<sk::RRect> {
    let bounds = outer.rect();
    let inner = sk::Rect::new(
        bounds.left + l,
        bounds.top + t,
        bounds.right - r,
        bounds.bottom - b,
    );
    if inner.is_empty() {
        return None;
    }
    let sides = [(l, t), (r, t), (r, b), (l, b)];
    let corners = std::array::from_fn(|i| {
        let radius = outer.radii_ref()[i];
        sk::Vector::new(
            (radius.x - sides[i].0).max(0.),
            (radius.y - sides[i].1).max(0.),
        )
    });
    Some(sk::RRect::new_rect_radii(inner, &corners))
}

fn rounded_fill(c: &sk::Canvas, rr: sk::RRect, color: sk::Color) -> bool {
    if rr.is_complex()
        && c.local_to_device_as_3x3().is_translate()
        && let Some(alpha) = contour::conic(rr)
    {
        contour::shade(c, rr.rect().with_outset((1., 1.)), color, alpha);
        return true;
    }
    contour::fill(c, rr, color)
}

fn uniform_shrink(m: Matrix) -> bool {
    m.sx == m.sy && m.sx > 0. && m.sx < 1. && m.kx == 0. && m.ky == 0.
}

// The leading fringe is already part of the damage envelope. Clip only
// to ancestors here, leaving the layout and input rectangles unchanged.

pub(in crate::ui) fn single_strip(mut strip: sk::Rect, widths: [f32; 4]) -> Option<sk::Rect> {
    match widths {
        [w, 0., 0., 0.] if w > 0. => strip.right = strip.left + w,
        [0., w, 0., 0.] if w > 0. => strip.bottom = strip.top + w,
        [0., 0., w, 0.] if w > 0. => strip.left = strip.right - w,
        [0., 0., 0., w] if w > 0. => strip.top = strip.bottom - w,
        _ => return None,
    }
    Some(strip)
}

fn solid_border(c: &sk::Canvas, outer: sk::RRect, widths: [f32; 4], ink: Ink, accent: u32) {
    if widths == [0.; 4] || paint::alpha(ink) == 0 {
        return;
    }
    let mut p = sk::Paint::default();
    p.set_color(color(ink, accent)).set_anti_alias(true);
    if !outer.is_rect()
        && widths == [widths[0]; 4]
        && if widths[0] < 1. || outer.is_simple() || outer.is_oval() {
            contour::stroke(c, outer, p.color(), widths[0])
        } else {
            chord::stroke(c, outer, p.color(), widths[0])
        }
    {
        return;
    }
    let bounds = outer.rect();
    let mark = c.save();
    // Use the same device-space scissor for an entire border on full
    // and partial frames. Keep fractional coverage at the outer edge.
    let matrix = c.local_to_device_as_3x3();
    let (device, _) = matrix.map_rect(bounds);
    c.reset_matrix();
    c.clip_rect(
        sk::Rect::new(
            device.left.floor(),
            device.top.floor(),
            device.right.ceil(),
            device.bottom.ceil(),
        ),
        None,
        false,
    );
    c.concat(&matrix);
    if let Some(mut strip) = single_strip(*bounds, widths) {
        // A rectangular strip already covers the exterior edge once.
        // A second AA clip there would square the fringe coverage.
        if strip == *bounds {
            c.draw_rrect(outer, &p);
            c.restore_to_count(mark);
            return;
        } else if outer.is_rect() {
            if !strip.intersect(bounds) {
                c.restore_to_count(mark);
                return;
            }
        } else {
            c.clip_rrect(outer, None, true);
        }
        c.draw_rect(strip, &p);
    } else if let Some(inner) = inner_border(&outer, widths) {
        if !outer.is_rect()
            && widths != [widths[0]; 4]
            && matrix.is_translate()
            && let (Some(a), Some(b)) = (contour::distance(outer), contour::distance(inner))
        {
            let rim = sk::shaders::blend(sk::BlendMode::DstOut, a, b);
            contour::shade(c, bounds.with_outset((0.5, 0.5)), p.color(), rim);
        } else if widths.iter().all(|&w| w == widths[0]) || outer.is_rect() {
            c.draw_drrect(outer, inner, &p);
        } else {
            // Unequal insets produce nonconcentric elliptical corners.
            // Keep both contours in one coverage pass. Ganesh's double
            // rounded rectangle fast path can attenuate even straight edges.
            let mut rim = sk::PathBuilder::new();
            rim.add_rrect(outer, None, None)
                .add_rrect(inner, None, None)
                .set_fill_type(sk::PathFillType::EvenOdd);
            c.draw_path(&rim.detach(), &p);
        }
    } else {
        c.draw_rrect(outer, &p);
    }
    c.restore_to_count(mark);
}

// Resolve the shared silhouette before comparing cached paint keys.
fn inset_fill(c: &sk::Canvas, shape: &sk::RRect, insets: [f32; 4], ink: sk::Color) {
    if let Some(face) = inner_border(shape, insets)
        && (face.is_rect() || !rounded_fill(c, face, ink))
    {
        c.draw_rrect(
            face,
            sk::Paint::default().set_anti_alias(true).set_color(ink),
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ButtonTheme {
    Normal,
    Disabled,
}

impl ButtonTheme {
    fn from_node(n: &Node) -> Option<Self> {
        if !n.themed_button
            || n.gradient.is_some()
            || n.border_colors.is_some()
            || n.border_pattern != OutlinePattern::Solid
            || n.background_image.is_some()
        {
            return None;
        }
        Some(if n.disabled {
            Self::Disabled
        } else {
            Self::Normal
        })
    }
}

// Drawing the same opaque outer edge twice would accumulate AA coverage.
fn panel_decoration(n: &Node, accent: u32) -> Decoration {
    let mut decoration = n.decoration.clone();
    if let Visual::Panel(fill, _) = n.visual
        && n.background_clip == BackgroundClip::BorderBox
        && let Some(stroke) = decoration.border
        && n.gradient.is_none()
        && n.border_colors.is_none()
        && n.border_pattern == OutlinePattern::Solid
        && !n.separate_border_paint
        && !n.native
        && n.background_image.is_none()
        && n.inset_shadows.is_empty()
        && paint::alpha(fill) == 255
        && color(fill, accent) == color(stroke, accent)
    {
        decoration.border = None;
    }
    decoration
}

// A clipped footprint requires the conic clip. Derive this from the
// ancestor scissor even when a composited plane owns shadow painting.
fn full_disk(n: &Node) -> bool {
    !n.transformed
        && n.decoration.border.is_some_and(|b| paint::alpha(b) == 0)
        && n.round_bounds().is_some_and(|bounds| {
            n.effect_clip.and_then(|clip| bounds.intersection(clip)) == Some(bounds)
        })
}

impl Key {
    fn resolved_radii(&self) -> [f32; 4] {
        let radius = match self.visual {
            Visual::Panel(_, v) => v,
            _ => 0.,
        };
        if self.decoration.radii == [0.; 4] {
            [radius; 4]
        } else {
            self.decoration.radii
        }
        .map(|v| v * self.scale)
    }
    fn replay_shift(&self, label: &TextKey) -> f32 {
        // LCD partitioning rounds glyph bounds out to device pixels. A
        // fractional origin must be present when those bounds are tested,
        // just as it is when drawing the same text in a composited plane.
        let shift = text::strike_x(label.offset[0]);
        if cfg!(windows) && self.lcd {
            shift.trunc()
        } else {
            shift
        }
    }

    fn single_run(
        &self,
        n: &Node,
        fonts: &mut paint::Fonts,
        ink: Ink,
    ) -> Option<(strikes::Strike, usize)> {
        let buf = n.label_buffer(fonts, self.scale, n.label_width(self.scale));
        if buf.lines.iter().any(|line| !line.underlines.is_empty()) {
            return None;
        }
        let mut runs = label_runs(n, &buf, self.scale, self.scale, ink, false);
        if runs.len() != 1 || runs[0].2 != ink {
            return None;
        }
        let (id, size, _, ids, mut positions) = runs.pop()?;
        // Share translations only when they preserve the strike partition.
        let shift = self.replay_shift(self.text.as_ref()?);
        if shift != 0. {
            for p in &mut positions {
                p.x -= shift;
            }
        }
        let count = ids.len();
        let blob = fonts.sk_runs.blob(
            fonts.system.as_ref()?.faces.get(id)?,
            size,
            self.lcd && paint::alpha(ink) == 255,
            ids,
            positions,
        )?;
        Some((blob, count))
    }
    // Recompute the destination ink and damage bounds, even on a hit.
    fn label(self, blob: strikes::Strike, count: usize) -> Command {
        let b = *blob.bounds();
        let mut op = Command {
            source: 0,
            area: self.clip,
            key: self,
            base: false,
            recording: Recording::Label(blob, count),
        };
        let (x, y) = op.origin();

        if let Some(ink) = Rect::new(
            (x + b.left).floor() as i32,
            (y + b.top).floor() as i32,
            (x + b.right).ceil() as i32,
            (y + b.bottom).ceil() as i32,
        )
        .and_then(|r| op.area.intersection(r))
        {
            op.area = ink;
        }
        op
    }
    fn record(self, n: &Node, fonts: &mut paint::Fonts, viewport: Rect) -> Option<Command> {
        // An opaque frame covers the outside half of its centerline.
        // Stop the background there so its AA cannot bleed past the rim.
        // A merged fill and border still have just one outer silhouette.
        let centerline = self.gradient.is_none()
            && n.border_pattern == OutlinePattern::Solid
            && self.widths.iter().any(|&v| v > 0.)
            && n.border_colors
                .or_else(|| panel_decoration(n, self.accent).border.map(|ink| [ink; 4]))
                .is_some_and(|cs| cs.iter().all(|v| paint::alpha(*v) == 255))
            && self.resolved_radii() != [0.; 4];
        if matches!(self.visual, Visual::Panel(..))
            && self.fill_insets == [0.; 4]
            && self.decoration.border.is_none()
            && !centerline
            && self.gradient.is_none()
            // The scene also tracks curved-edge overflow as shadow_clip.
            // Only actual shadows need a picture and a filtering layer.
            && self.shadows.is_empty()
            && self.blur == 0.
        {
            return Some(Command {
                source: 0,
                area: self
                    .shadow_clip
                    .map_or(self.clip, |r| self.clip.bounding_box(r)),
                key: self,
                recording: Recording::Solid,
                base: false,
            });
        }
        // A plain run is already an immutable Skia drawing. Store the shared
        // blob itself instead of allocating a picture arena for every label.
        // Composite recording uses its own text layers and has no TextKey.
        if self.text.is_some()
            && let Visual::Text(_, _, _, ink) = self.visual
            && let Some((blob, count)) = self.single_run(n, fonts, ink)
        {
            return Some(self.label(blob, count));
        }
        let mut recorder = sk::PictureRecorder::new();
        let c = recorder.begin_recording(rect(viewport), true);
        let mut area = self.clip;
        let r = rect(self.bounds);
        let mut brush = sk::Paint::default();
        brush.set_anti_alias(true);
        for clip in &self.clips {
            let mask = clip.shape();
            // An AA clip can change Skia's path scan even in the opaque
            // interior. Pictures already have a hard device scissor. Only
            // skip a mask when it also encloses the scissor's AA fringe.
            if matches!(self.visual, Visual::Picture(_))
                && self.shadow_clip.is_none()
                && mask.contains(rect(self.clip).with_outset((1., 1.)))
            {
                continue;
            }
            c.clip_rrect(mask, None, true);
        }
        let mut radii = self.resolved_radii();
        // The native theme supplies the radius of the path being stroked.
        // The generic contour code consumes the outer edge of that stroke.
        let native_button = self.button_theme.is_some()
            && self.decoration.border.is_some()
            && self.widths == [self.widths[0]; 4]
            && self.widths[0] > 0.;
        if native_button {
            radii = radii.map(|r| if r > 0. { r + self.widths[0] * 0.5 } else { r });
        }
        let shape = Clip(
            self.fill_edges
                .unwrap_or([r.left, r.top, r.right, r.bottom]),
            radii,
        )
        .shape();
        if let Some(sc) = self.shadow_clip {
            area = area.bounding_box(sc);
            let mark = c.save();
            c.clip_rect(rect(sc), None, false);
            let opaque = self.fill_insets == [0.; 4]
                && matches!(self.visual, Visual::Panel(ink, _) if paint::alpha(ink) == 255 && self.gradient.is_none());
            shadows::outer(c, shape, &self.shadows, self.scale, self.accent, opaque)?;
            c.restore_to_count(mark);
        }
        // A transformed label already has a device-space scissor. Clipping
        // its recording to the rounded local envelope a second time loses
        // the first glyph's fringe when that envelope lands between pixels.
        let m = n.world;
        let shrinking_label = n.transformed
            && matches!(self.visual, Visual::Text(..))
            && uniform_shrink(m)
            && !n.has_editor();
        let translated_label = self.device_text && self.lcd && m.is_translate();
        if n.selected_break
            && let Some(bounds) = n.selection_overflow(self.scale)
        {
            c.clip_rect(rect(bounds), None, false);
        } else if (!shrinking_label && !translated_label) || n.text_background.is_some() {
            let clip = if !n.transformed
                && shape.is_oval()
                && shape.width() == shape.height()
                && self.widths.iter().any(|&v| v > 0.)
                && self.decoration.border.is_some_and(|b| paint::alpha(b) == 0)
                && self.gradient.is_none()
                && self.fill_insets == [0.; 4]
                && self.blur == 0.
            {
                // Only include the leading conic fringe inside the ancestor scissor.
                self.shadow_clip
                    .and_then(|sc| n.round_bounds()?.intersection(sc))
                    .unwrap_or(self.clip)
            } else {
                self.clip
            };
            c.clip_rect(rect(clip), None, false);
        }
        if self.blur > 0. {
            let mark = c.save();
            c.clip_rrect(shape, None, true);
            let filter = gaussian_filter(self.blur, sk::TileMode::Clamp, None)?;
            c.save_layer(&sk::canvas::SaveLayerRec::default().backdrop(&filter));
            c.restore_to_count(mark);
        }
        match &self.visual {
            Visual::Panel(ink, _) => {
                if self.fill_insets != [0.; 4] && self.gradient.is_none() {
                    inset_fill(c, &shape, self.fill_insets, color(*ink, self.accent));
                    if let Some(edge) = self.decoration.border {
                        solid_border(c, shape, self.widths, edge, self.accent);
                    }
                } else if let Some(edge) = self.decoration.border
                    && self.gradient.is_none()
                    && self.widths.iter().all(|&w| w > 0.)
                    && paint::alpha(*ink) > 0
                    && (1..255).contains(&paint::alpha(edge))
                    && !shape.is_rect()
                {
                    // Only the group gets the outer AA clip. Blend the fill
                    // and the rim together before applying that coverage.
                    let face = color(*ink, self.accent);
                    let rim = color(edge, self.accent);
                    let inset = inner_border(&shape, self.widths);
                    if !inset.is_some_and(|inner| contour::translucent(c, shape, inner, face, rim))
                    {
                        let saved = c.save();
                        if !contour::clip(c, shape) {
                            c.clip_rrect(shape, None, true);
                        }
                        c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&r));
                        c.clear(face);
                        if let Some(inner) = inset {
                            c.clip_rrect(inner, sk::ClipOp::Difference, true);
                        }
                        brush.set_color(rim);
                        c.draw_paint(&brush);
                        c.restore_to_count(saved);
                    }
                } else {
                    // A background image and its panel have a single outer
                    // edge. Applying coverage twice leaks the base at corners.
                    let shared_edge = !shape.is_rect()
                        && matches!(self.gradient, Some(GradientFill::Background(_)))
                        && paint::alpha(*ink) != 0;
                    let disabled = native_button
                        && self.button_theme == Some(ButtonTheme::Disabled)
                        && centerline;
                    if disabled {
                        // Skia draws the disabled system backing and face separately.
                        // Preserve the backdrop at every coverage, including the center.
                        let face =
                            inner_border(&shape, self.widths.map(|w| w * 0.5)).unwrap_or(shape);
                        for rgba in [0xa9a9a933, 0xefefef4d] {
                            brush.set_color(color(Ink::Rgba(rgba), self.accent));
                            if !contour::fill(c, face, brush.color()) {
                                c.draw_rrect(face, &brush);
                            }
                        }
                    } else if !shared_edge
                        && !matches!(self.gradient, Some(GradientFill::Linear(_)))
                        && paint::alpha(*ink) != 0
                    {
                        brush.set_color(color(*ink, self.accent));
                        let face = if centerline {
                            inner_border(&shape, self.widths.map(|w| w * 0.5)).unwrap_or(shape)
                        } else {
                            shape
                        };
                        let normalized =
                            paint::normalize_corners(self.bounds.edges().map(|x| x as f32), radii);
                        if shape.is_oval()
                            && shape.width() == shape.height()
                            && normalized == [shape.width() * 0.5; 4]
                            && self.widths.iter().any(|&v| v > 0.)
                            && self.decoration.border.is_some_and(|b| paint::alpha(b) == 0)
                            && let Some(alpha) = contour::disk(shape, self.full_disk)
                        {
                            contour::shade(c, r.with_outset((1., 1.)), brush.color(), alpha);
                        } else if face.is_rect()
                            || !(if centerline {
                                rounded_fill(c, face, brush.color())
                            } else {
                                contour::fill(c, face, brush.color())
                            })
                        {
                            c.draw_rrect(face, &brush);
                        }
                    }
                    if let Some(g) = self.gradient {
                        let mut ramp = shader(g, r, self.accent)?;
                        if self.gradient_dither
                            && let GradientFill::Background(bg) = g
                        {
                            ramp = sampling::background(ramp, bg, r)?;
                        }
                        if shared_edge {
                            ramp = sk::shaders::blend(
                                sk::BlendMode::SrcOver,
                                sk::shaders::color(color(*ink, self.accent)),
                                ramp,
                            );
                        }
                        if !shared_edge || !contour::fill_source(c, shape, || ramp.clone()) {
                            brush.set_color(sk::Color::WHITE).set_shader(ramp);
                            c.draw_rrect(shape, &brush);
                        }
                    }
                    if let Some(ink) = self.decoration.border {
                        let rim = if disabled { Ink::Rgba(0x7676764d) } else { ink };
                        solid_border(c, shape, self.widths, rim, self.accent);
                    }
                }
            }
            Visual::Text(_, _, _, ink) => {
                // A text background belongs to its CSS box independently
                // of the lines' ink bounds, wrapping, or an empty run.
                if let Some(bg) = n.text_background
                    && let Some(shape) = inner_border(&shape, self.fill_insets)
                {
                    brush.set_color(color(bg, self.accent));
                    if shape.is_rect() || !contour::fill(c, shape, brush.color()) {
                        c.draw_rrect(shape, &brush);
                    }
                }
                let [x, y, _, _] = self.bounds.edges();
                // For uniform shrinking, shape and snap glyphs at the
                // destination density. The recording itself stays local.
                let factor = if shrinking_label {
                    c.translate((x as f32, y as f32));
                    c.scale((1. / m.sx, 1. / m.sy));
                    c.translate((-(x as f32), -(y as f32)));
                    m.sx
                } else {
                    1.
                };
                let density = self.scale * factor;
                let [l, t, _] = n.text_insets.map(|v| (v * density).round() as i32);
                if !draw_label(
                    c,
                    n,
                    fonts,
                    density,
                    self.scale,
                    [x + l, y + t],
                    *ink,
                    self.accent,
                    self.lcd,
                    self.device_text,
                ) {
                    return None;
                }
            }
            Visual::Vector(v) => {
                if matches!(
                    v.0.as_ref(),
                    primitives::Geometry::Mixed(_) | primitives::Geometry::Canvas(_)
                ) {
                    segments(c, v, r, self.accent)?;
                } else {
                    let view = crate::ui::graphics::Transform::from_row(
                        self.scale, 0., 0., self.scale, r.left, r.top,
                    );
                    draw_vector(c, v, view, self.accent);
                }
            }
            Visual::Picture(src) => {
                #[cfg(feature = "svg")]
                if let Source::Vector(..) = src.0.as_ref() {
                    c.clip_rrect(shape, None, true);
                    let r = svg_viewport(r, self.image_box.as_deref());
                    draw_svg(c, src, r, self.fit, self.position, self.scale)?;
                    let picture = recorder.finish_recording_as_picture(None)?;
                    return Some(Command {
                        source: 0,
                        key: self,
                        recording: Recording::Picture(picture),
                        area,
                        base: false,
                    });
                }
                let img = shared_bitmap(src)?;
                c.clip_rrect(shape, None, true);
                draw_bitmap(c, &img, r, self.fit, self.position, self.scale, None);
            }
            _ => return None,
        }
        let picture = recorder.finish_recording_as_picture(None)?;
        if matches!(self.visual, Visual::Text(..)) {
            let b = picture.cull_rect();
            if let Some(ink) = Rect::new(
                b.left.floor() as i32,
                b.top.floor() as i32,
                b.right.ceil() as i32,
                b.bottom.ceil() as i32,
            )
            .and_then(|x| x.intersection(area))
            {
                area = ink;
            }
        }
        Some(Command {
            source: 0,
            key: self,
            recording: Recording::Picture(picture),
            area,
            base: false,
        })
    }
}
fn compile(
    s: &mut Scene,
    commands: &[Draw],
    old: &[Command],
    viewport: Rect,
    stats: &mut Stats,
) -> Option<Vec<Command>> {
    // Shared table separators require a per-cell clip and deferred outlines.
    if s.formatting.has_tables() {
        return None;
    }
    let mut labels = PreviousLabels::new(old, s.fonts.sk_runs.enabled(), 0);
    let mut list = Vec::with_capacity(commands.len());
    let mut resources = 0;
    let mut clips: Vec<(usize, Clip)> = Vec::new();
    for (i, d) in commands.iter().enumerate() {
        while clips.last().is_some_and(|(end, _)| *end <= i) {
            clips.pop();
        }
        let n = &s.nodes[&d.node.1];
        // The flat recording has only the snapped box. Its shader would
        // lose the phase that hit testing and scoped replay both preserve.
        if n.transformed
            // A full opaque child can contribute the one-pixel conic
            // fringe of a circular clip. Resolve it with both nodes in
            // scope; it is not an independent flat child recording.
            || (n.end == i + 2 && n.disk_envelope().is_some())
            || n.shift_phase() != 0.
            || n.has_editor()
            || n.native
            || n.opacity != 1.
            || n.clip_ratio.is_some()
            || n.clip_radius != 0.
            || n.radial_mask.is_some()
            || n.border_colors.is_some()
            || n.indicator.is_some()
            || n.inset_outline.is_some()
            || n.outer_outline.is_some()
            || s.draws_focus_ring(d.node)
            || n.text_shadows.is_some()
            || n.selected_text.is_some()
            || n.background_image.is_some()
            || !matches!(n.surface_base.as_deref(), None | Some(Visual::Empty))
            || (n.surface_base.is_some() && n.surface_size.is_some())
            || n.image_background.is_some()
            || n.image_box
                .as_ref()
                .is_some_and(|b| b.insets != [[0.; 4]; 2])
            || !n.inset_shadows.is_empty()
            || n.text_background.is_some()
            || n.prefix.is_some()
            || n.flow.is_some()
            || n.inline_flow.is_some()
            || n.runs.iter().any(|r| r.underline)
            || n.typography.as_ref().is_some_and(|t| {
                t.underline.is_some()
                    || !t.variations.is_empty()
                    || t.spans
                        .iter()
                        .any(|v| v.strike || v.overline || v.background.is_some())
            })
            || s.has_fields(d.node)
            || s.scrollbars(d.node).iter().any(Option::is_some)
            || n.border_pattern != OutlinePattern::Solid
        {
            return None;
        }
        let blur = if let Some(f) = s.effects.get(&d.node) {
            if f.mask.is_some()
                || !f.filters.is_empty()
                || !f.backgrounds.is_empty()
                || f.blend != BlendMode::SourceOver
            {
                return None;
            }
            f.backdrop_blur * s.scale
        } else {
            0.
        };
        let decorated = n.gradient.is_some()
            || n.decoration.border.is_some()
            || !n.shadows().is_empty()
            || blur > 0.;
        if n.side_frame.is_some() && (decorated || !matches!(n.visual, Visual::Panel(..))) {
            return None;
        }
        if !matches!(n.visual, Visual::Empty) || decorated {
            let text = matches!(n.visual, Visual::Text(..)).then(|| {
                Box::new(TextKey {
                    style: n.text_style.clone(),
                    ty: n.typography.clone(),
                    runs: n.runs.clone(),
                    insets: n.text_insets,
                    layout: n.layout_bounds,
                    offset: n.lcd_offset(s.scale),
                })
            });
            if decorated && !matches!(n.visual, Visual::Panel(..) | Visual::Empty) {
                return None;
            }
            let key = Key {
                device_text: false,
                lcd: text.is_some() && label_lcd(n),
                bounds: d.bounds,
                fill_edges: n.side_frame.as_deref().copied(),
                clip: n.panel_clip(d.clip),
                scale: s.scale,
                // A plain fixed-color panel has no theme dependency.
                accent: if !decorated
                    && matches!(n.visual, Visual::Panel(Ink::Rgb(_) | Ink::Rgba(_), _))
                {
                    0
                } else {
                    s.accent
                },
                visual: if matches!(n.visual, Visual::Empty) {
                    Visual::Panel(Ink::Rgba(0), 0.)
                } else {
                    n.visual.clone()
                },
                decoration: panel_decoration(n, s.accent),
                button_theme: ButtonTheme::from_node(n),
                widths: paint::widths(s.layout.layout(d.node.1).ok()?.border, s.scale),
                fill_insets: n.fill_insets.as_deref().copied().unwrap_or_default(),
                shadows: n.shadows().to_vec(),
                shadow_clip: n.shadow_clip,
                full_disk: full_disk(n),
                gradient: n.gradient.as_deref().copied(),
                gradient_dither: n.gradient_dither,
                blur,
                clips: clips.iter().map(|v| v.1.clone()).collect(),
                text,
                fit: n.fit,
                position: n.image_position,
                #[cfg(feature = "svg")]
                image_box: n.image_box.clone(),
            };
            let mut op = if let Some(hit) = old.get(list.len()).filter(|x| x.key == key) {
                Command {
                    source: i,
                    key,
                    recording: hit.recording.clone(),
                    area: hit.area,
                    base: false,
                }
            } else if let Some((blob, count)) = labels.find(&key) {
                key.label(blob, count)
            } else {
                let before = s.fonts.sk_runs.builds;
                let op =
                    s.gradients
                        .record(key, n, &mut s.fonts, viewport, s.cache_limit * 4, stats)?;
                if s.fonts.sk_runs.builds != before || matches!(op.key.visual, Visual::Picture(_)) {
                    resources += 1;
                }
                op
            };
            op.source = i;
            list.push(op);
        }
        if n.end > i + 1
            && let Some(mask) = s.child_mask(d.node)
        {
            clips.push((n.end, Clip(mask.edges, mask.radii)));
        }
    }
    stats.rasterized += resources;
    Some(list)
}

#[derive(Default)]
pub(in crate::ui) struct Retained {
    pub(in crate::ui) budget: usize,
    pub(in crate::ui) active: bool,
    list: Vec<Command>,
    size: [u32; 2],
    plane: underlay::Underlay,
    cost: usize,
}
const REVERSE_SCAN_LIMIT: usize = 4096;
fn partition(list: &mut [Command]) {
    // Bound reverse intersection tests. In a dense scene only backdrop
    // filters require earlier paint to be available outside the damage clip.
    // Keep the prefix through the last reader together. Everything on top
    // replays in document order, including shadows with expanded bounds.
    if list.len() > REVERSE_SCAN_LIMIT {
        if let Some(last) = list.iter().rposition(|op| op.key.blur > 0.) {
            for op in &mut list[..=last] {
                op.base = true;
            }
        }
        return;
    }
    let mut reads = Vec::<Rect>::new();
    for op in list.iter_mut().rev() {
        op.base = op.key.blur > 0.
            || op.key.gradient.is_some()
            || !op.key.shadows.is_empty()
            || reads.iter().any(|r| r.intersection(op.area).is_some());
        if op.base {
            reads.push(op.input());
        }
    }
}
fn differences(
    list: &[Command],
    old: &[Command],
    viewport: Rect,
    damage: &[Rect],
) -> regions::Regions {
    let mut changed = regions::Regions::empty(viewport);
    let mut a = list.iter().filter(|x| !x.base);
    let mut b = old.iter().filter(|x| !x.base);
    loop {
        let pair = (a.next(), b.next());
        if matches!(pair, (None, None)) {
            break;
        }
        if matches!(pair,(Some(x),Some(y)) if x.key==y.key) {
            continue;
        }
        // The producer already invalidated both old and new path
        // bounds or the changed texels. Do not expand an in-place
        // edit to the whole backing store. A reflow, changed clip,
        // or a transition to a different primitive stays conservative.
        if let (Some(x), Some(y)) = pair
            && x.area == y.area
            && x.key.bounds == y.key.bounds
            && x.key.clip == y.key.clip
            && x.key.clips == y.key.clips
            && x.key.scale == y.key.scale
            && matches!(
                (&x.key.visual, &y.key.visual),
                (Visual::Picture(_), Visual::Empty | Visual::Picture(_))
                    | (Visual::Vector(_), Visual::Vector(_))
            )
        {
            for r in damage.iter().filter_map(|r| r.intersection(x.area)) {
                changed.invalidate(r);
            }
        } else {
            for op in [pair.0, pair.1].into_iter().flatten() {
                changed.invalidate(op.area);
            }
        }
    }
    changed
}

fn cost(list: &[Command]) -> usize {
    list.iter()
        .map(|op| {
            (match &op.recording {
                Recording::Solid => 0,
                Recording::Picture(p) => p.approximate_bytes_used(),
                // Budget glyph storage even if the strike cache evicts this run.
                Recording::Label(blob, count) => {
                    blob.extra_bytes(*count)
                        + std::mem::size_of::<sk::Font>()
                        + count * (std::mem::size_of::<sk::Point>() + std::mem::size_of::<u16>())
                }
            }) + std::mem::size_of::<Command>()
                + op.key.clips.len() * std::mem::size_of::<Clip>()
                + op.key.shadows.len() * std::mem::size_of::<Shadow>()
                + op.key.text.as_ref().map_or(0, |k| {
                    std::mem::size_of::<TextKey>()
                        + k.runs.capacity() * std::mem::size_of::<TextRun>()
                        + k.runs.iter().map(|r| r.text.len()).sum::<usize>()
                })
                + match &op.key.visual {
                    Visual::Text(t, ..) => t.len(),
                    Visual::Picture(_) => 0, // decoded bitmap is shared, accounted by the image owner
                    _ => 0,
                }
        })
        .sum()
}
// Start row filters on the same scanline as a fresh frame. As in flat
// replay, a hard damage clip across an SVG path can change Skia's edge
// coverage. Expand both together since they can expose one another.
fn scoped_damage(s: &Scene, frame: &Frame<'_>, viewport: Rect) -> Option<Vec<Rect>> {
    if frame.regions == [viewport] || (!cfg!(feature = "svg") && s.effects.is_empty()) {
        return None;
    }
    let vector = |d: &Draw| -> Option<Rect> {
        #[cfg(feature = "svg")]
        if let Visual::Picture(img) = &s.nodes[&d.node.1].visual
            && matches!(img.0.as_ref(), Source::Vector(_))
        {
            return d.bounds.intersection(d.clip);
        }
        #[cfg(not(feature = "svg"))]
        let _ = d;
        None
    };
    let leaf = |i: usize, d: &Draw| {
        let n = &s.nodes[&d.node.1];
        n.end <= i + 1
            && s.effects
                .get(&d.node)
                .is_some_and(|fx| composite::row_filter(n, fx))
    };
    // Scene has already expanded a touched effect to cover its source.
    // An edit elsewhere on the same row must not turn into a band.
    if !frame.commands.iter().enumerate().any(|(i, d)| {
        frame.regions.iter().any(|part| {
            part.intersection(d.clip).is_some()
                && (leaf(i, d)
                    || vector(d)
                        .is_some_and(|area| part.intersection(area).is_some_and(|r| r != area)))
        })
    }) {
        return None;
    }
    let mut damage = regions::Regions::empty(viewport);
    for &part in frame.regions {
        damage.invalidate(part);
    }
    let spans = frame
        .commands
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let n = &s.nodes[&d.node.1];
            if !s.effects.contains_key(&d.node)
                && !s.has_fields(d.node)
                && n.inset_shadows.is_empty()
            {
                return vector(d);
            }
            let area = s.paint_region(frame.commands, i);
            if leaf(i, d) {
                let [_, top, _, bottom] = area.edges();
                Rect::new(0, top, s.width as i32, bottom)
            } else {
                Some(area)
            }
        })
        .chain(s.disk_damage.iter().copied())
        .collect();
    damage.expand_effects(spans);
    Some(damage.take())
}

pub(in crate::ui) fn clip_damage(c: &sk::Canvas, parts: &[Rect]) {
    let mut region = sk::Region::new();
    for r in parts {
        let [l, t, x, y] = r.edges();
        region.op_rect(sk::IRect::new(l, t, x, y), sk::region::RegionOp::Union);
    }
    c.clip_region(&region, None);
}

fn flush(pixels: &mut [u32], stride: usize, parts: &[Rect]) {
    for r in parts {
        let [l, t, x, y] = r.edges();
        for line in t..y {
            let row = line as usize * stride;
            for p in &mut pixels[row + l as usize..row + x as usize] {
                *p &= 0xffffff;
            }
        }
    }
}
impl Retained {
    // A recording owns its SkData and therefore a reference to its image.
    // Release both before the scene tries Arc::get_mut on a canvas bitmap.
    // Empty is a tombstone: compile never records an Empty command.
    pub(in crate::ui) fn release_bitmap(&mut self, image: &Image) {
        for cmd in &mut self.list {
            if matches!(&cmd.key.visual,Visual::Picture(old) if std::sync::Arc::ptr_eq(&old.0,&image.0))
            {
                cmd.recording = Recording::Solid;
                cmd.key.visual = Visual::Empty;
            }
        }
    }
    pub(in crate::ui) fn underlay_bytes(&self) -> usize {
        self.plane.bytes()
    }
    pub(in crate::ui) fn bytes(&self) -> usize {
        self.plane.bytes() + self.cost
    }
}
impl Retained {
    // Only pure paint changes can use the old draw order. Stage every
    // replacement before committing: a missing command, changed geometry
    // or budget overflow requires compiling the entire display list.
    fn patch_visuals(
        &mut self,
        s: &mut Scene,
        commands: &[Draw],
        viewport: Rect,
        stats: &mut Stats,
    ) -> Option<regions::Regions> {
        let edits = &s.damage.visuals;
        if edits.is_empty()
            || !self.active
            || self.list.is_empty()
            || self.list.iter().any(|op| op.base)
        {
            return None;
        }
        let mut labels = PreviousLabels::new(&self.list, s.fonts.sk_runs.enabled(), edits.len());
        let mut next_cost = self.cost;
        let mut changed = regions::Regions::empty(viewport);
        // The end of a leaf or small subtree provides a bounded lookup,
        // independent of scene size. If stacking moved the draw farther
        // away, use normal compilation rather than a scan per edit.
        let mut sources = Vec::with_capacity(edits.len());
        for &h in edits {
            let end = s.nodes.get(&h.1)?.end;
            let from = end.saturating_sub(32);
            let index = commands.get(from..end)?.iter().rposition(|d| d.node == h)?;
            sources.push(from + index);
        }
        sources.sort_unstable();
        sources.dedup();
        let retained = self.list.len().checked_sub(sources.len())?;
        let mut replacements = Vec::with_capacity(sources.len());
        let mut solids = Vec::new();
        let mut resources = 0;
        for source in sources {
            let h = commands[source].node;
            let index = self
                .list
                .binary_search_by_key(&source, |op| op.source)
                .ok()?;
            let old = &self.list[index];
            let d = &commands[source];
            let n = &s.nodes[&h.1];
            if s.draws_focus_ring(h)
                || old.key.bounds != d.bounds
                || old.key.fill_edges.as_ref() != n.side_frame.as_deref()
                || old.key.fill_insets != n.fill_insets.as_deref().copied().unwrap_or_default()
                || old.key.clip != n.panel_clip(d.clip)
                || old.key.scale != s.scale
                || old.key.gradient.is_some()
                || !old.key.shadows.is_empty()
                || old.key.blur > 0.
            {
                return None;
            }
            if matches!(old.recording, Recording::Solid)
                && n.decoration.border.is_none()
                && let (Visual::Panel(_, a), Visual::Panel(ink, b)) = (&old.key.visual, &n.visual)
                && a == b
            {
                if old.key.visual != n.visual {
                    changed.invalidate(old.area);
                    solids.push((index, *ink));
                }
                continue;
            }
            let mut key = old.key.clone();
            match (&key.visual, &n.visual) {
                (Visual::Text(..), Visual::Text(..)) => {
                    let t = key.text.as_ref()?;
                    if t.runs != n.runs
                        || t.ty != n.typography
                        || t.style != n.text_style
                        || t.insets != n.text_insets
                        || t.layout != n.layout_bounds
                        || t.offset != n.lcd_offset(s.scale)
                    {
                        return None;
                    }
                    key.lcd = label_lcd(n);
                    key.accent = s.accent;
                }
                (Visual::Panel(_, a), Visual::Panel(ink, b)) if a == b => {
                    key.decoration = panel_decoration(n, s.accent);
                    key.button_theme = ButtonTheme::from_node(n);
                    key.accent = if n.decoration.border.is_some() || *ink == Ink::Accent {
                        s.accent
                    } else {
                        0
                    };
                }
                _ => return None,
            }
            key.visual = n.visual.clone();
            if key == old.key {
                continue;
            }
            let before = s.fonts.sk_runs.builds;
            let mut op = if let Some((blob, count)) = labels.find(&key) {
                key.label(blob, count)
            } else {
                key.record(n, &mut s.fonts, viewport)?
            };
            op.source = source;
            resources += usize::from(s.fonts.sk_runs.builds != before);
            next_cost = next_cost
                .checked_sub(cost(std::slice::from_ref(old)))?
                .checked_add(cost(std::slice::from_ref(&op)))?;
            changed.invalidate(old.area);
            changed.invalidate(op.area);
            replacements.push((index, op));
        }
        if next_cost > self.budget.saturating_sub(s.gradients.bytes()) {
            return None;
        }
        self.cost = next_cost;
        stats.rasterized += resources;
        stats.retained_keys = retained;
        for (index, ink) in solids {
            let key = &mut self.list[index].key;
            if let Visual::Panel(color, _) = &mut key.visual {
                *color = ink;
                key.accent = if ink == Ink::Accent { s.accent } else { 0 };
            }
        }
        for (index, op) in replacements {
            self.list[index] = op;
        }
        Some(changed)
    }

    pub(in crate::ui) fn paint(
        &mut self,
        frame: Frame<'_>,
        s: &mut Scene,
        st: &mut Stats,
        pixels: &mut [u32],
    ) -> Result<(), Error> {
        let size = s.physical_size();
        let viewport = Rect::new(0, 0, size[0] as i32, size[1] as i32).ok_or(Error::Surface)?;
        let stride = size[0] as usize;
        if size != self.size {
            self.list.clear();
            self.plane = Default::default();
        }
        s.paint_error = None;
        if let Some(slide) = s.damage.motion.take()
            && self.active
            && self.list.is_empty()
            && frame.regions == [slide.viewport]
            && s.try_slide(frame.commands, &slide, st, pixels)?
        {
            flush(pixels, stride, &st.regions);
            return Ok(());
        }
        let patch = self.patch_visuals(s, frame.commands, viewport, st);
        let patched = patch.is_some();
        let compiled = if patched {
            Some(std::mem::take(&mut self.list))
        } else {
            compile(s, frame.commands, &self.list, viewport, st)
        };
        let Some(mut list) = compiled else {
            // Keep layer coordinates stable. The damage tracker already
            // expands filter footprints, but backdrop reads may still need
            // pixels outside the visible destination clip.
            let full = !self.active
                || self.size != size
                || !self.list.is_empty()
                || s.effects.values().any(|f| f.backdrop_blur > 0.);
            let all = [viewport];
            let bands = if full {
                None
            } else {
                scoped_damage(s, &frame, viewport)
            };
            let parts = if full {
                &all[..]
            } else {
                bands.as_deref().unwrap_or(frame.regions)
            };
            let mut result = Err(Error::Surface);
            if !draw(pixels, stride, viewport, |c| {
                clip_damage(c, parts);
                result = composite::render(s, frame.commands, c, st);
            }) {
                return Err(Error::Surface);
            }
            result?;
            st.damage = parts.iter().copied().reduce(Rect::bounding_box);
            st.regions = parts.to_vec();
            flush(pixels, stride, parts);
            *self = Self {
                active: true,
                size,
                ..Default::default()
            };
            return Ok(());
        };
        if !patched && self.budget != 0 {
            partition(&mut list);
        }
        // Reserve room for independent gradient recordings first. Shared
        // pictures in the list are charged conservatively in both owners.
        let available = self.budget.saturating_sub(s.gradients.bytes());
        let required = if patched { self.cost } else { cost(&list) };
        // A plain list can restore its dirty rects from the clear color.
        // Keep a sparse underlay only where foreground may need restoring.
        let needs_plane = !patched && list.iter().any(|op| op.base);
        let mut cache = available != 0 && required <= available;
        let budget = available.saturating_sub(required);
        let mut reused = patched
            || cache
                && self.active
                && !self.list.is_empty()
                && list.iter().filter(|x| x.base).map(|x| &x.key).eq(self
                    .list
                    .iter()
                    .filter(|x| x.base)
                    .map(|x| &x.key));
        if reused && needs_plane && !self.plane.extend(pixels, stride, viewport, &list, budget) {
            // Growing coverage exhausted the budget. Rebuild from the new
            // base and try again with only this frame's overlays.
            reused = false;
        }
        if !reused {
            self.plane = Default::default();
            st.damage = Some(viewport);
            st.regions.push(viewport);
            if !draw(pixels, stride, viewport, |c| {
                c.clear(s.viewport_color());
                for op in list.iter().filter(|op| op.base) {
                    op.play(c, st);
                }
            }) {
                return Err(Error::Surface);
            }
            if cache && needs_plane && !self.plane.extend(pixels, stride, viewport, &list, budget) {
                self.plane = Default::default();
                cache = false;
            }
        } else {
            let mut changed = patch.unwrap_or_else(|| {
                st.retained_draws = list.iter().filter(|x| x.base).count();
                differences(&list, &self.list, viewport, frame.regions)
            });
            // A hard damage clip through a curve can change Skia's
            // analytic edge coverage. Include the intersected corner,
            // but keep updates inside a large panel local.
            changed.include_shapes(list.iter().filter_map(|op| {
                if op.base {
                    return None;
                }
                let radius = match op.key.visual {
                    Visual::Panel(_, r) => r,
                    #[cfg(feature = "svg")]
                    Visual::Picture(ref image)
                        if matches!(image.0.as_ref(), Source::Vector(..)) =>
                    {
                        return Some((op.key.bounds, op.key.clip, None, None));
                    }
                    _ => 0.,
                };
                let radius = op.key.decoration.radii.into_iter().fold(radius, f32::max);
                if radius == 0.
                    && let Some(edges) = op.key.fill_edges
                {
                    return Some((op.area, op.area, None, Some(edges)));
                }
                (radius > 0.).then_some((
                    op.key.bounds,
                    op.key.clip,
                    Some((radius * op.key.scale).ceil() as i32),
                    None,
                ))
            }));
            st.regions = changed.take();
            if needs_plane {
                for r in &st.regions {
                    self.plane.restore(pixels, stride, *r);
                }
            }
        }
        if !st.regions.is_empty() {
            let parts = std::mem::take(&mut st.regions);
            #[cfg(not(target_arch = "wasm32"))]
            let parallel = patched
                && s.damage.visuals.len() >= 512
                && bands::submit(pixels, viewport, &list, &parts, s.viewport_color(), st)?;
            #[cfg(target_arch = "wasm32")]
            let parallel = false;
            if !parallel
                && !draw(pixels, stride, viewport, |c| {
                    clip_damage(c, &parts);
                    if reused && !needs_plane {
                        c.clear(s.viewport_color());
                    }
                    for op in list.iter().filter(|v| !v.base) {
                        let intersections = parts
                            .iter()
                            .filter(|r| r.intersection(op.area).is_some())
                            .count();
                        if intersections > 0 {
                            op.play(c, st);
                            // Report entry/region intersections independently from
                            // Skia submissions (one union clip, one playback).
                            st.painted += intersections - 1;
                        }
                    }
                })
            {
                return Err(Error::Surface);
            }
            st.damage = parts.iter().copied().reduce(|a, b| a.bounding_box(b));
            flush(pixels, stride, &parts);
            st.regions = parts;
        }
        if !patched
            && !list.iter().any(|op| op.key.text.is_some())
            && self.list.iter().any(|op| op.key.text.is_some())
        {
            s.fonts.sk_runs.clear();
        }
        self.active = true;
        self.size = size;
        self.cost = if cache { required } else { 0 };
        self.list = if cache { list } else { Vec::new() };
        Ok(())
    }
}

impl Scene {
    /// Submit a complete frame to a host-owned, physical-size Skia surface.
    /// The host owns device selection, synchronization, presentation and context recovery.
    /// This path never substitutes software rasterization for unsupported primitives.
    /// Interleaving with CPU rendering forces reconstruction on the next CPU frame.
    pub fn render_skia_surface(&mut self, target: &mut sk::Surface) -> Result<Stats, Error> {
        if target.width() != self.width as i32 || target.height() != self.height as i32 {
            return Err(Error::Surface);
        }
        self.run_frames();
        if target.width() != self.width as i32 || target.height() != self.height as i32 {
            return Err(Error::Surface);
        }
        self.invalidate_layers();
        let result = self.render_to(|s, _, st| {
            let viewport =
                Rect::new(0, 0, s.width as i32, s.height as i32).ok_or(Error::Surface)?;
            let commands = std::mem::take(&mut s.list);
            s.paint_error = None;
            let list = compile(s, &commands, &[], viewport, st);
            let c = target.canvas();
            let save = c.save();
            c.reset_matrix();
            let result = if let Some(list) = list {
                c.clear(s.viewport_color());
                for op in list {
                    op.play(c, st);
                }
                Ok(())
            } else {
                composite::render(s, &commands, c, st)
            };
            s.list = commands;
            c.restore_to_count(save);
            result
        });
        self.retained = Retained::default();
        self.invalidate_layers();
        result
    }
}
