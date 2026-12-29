use super::text::{Buffer, Color, FontSystem, GlyphCache, Line};
use super::*;
use std::{collections::VecDeque, rc::Rc};
use tiny_skia::{self as sk, Transform};
pub(super) fn draw_prefix(
    layer: &mut Pixmap,
    source: &PrefixSource,
    [w, h]: [f32; 2],
    scale: f32,
    left: f32,
    top: f32,
) {
    let mut paint = sk::PixmapPaint::default();
    let image = match source {
        PrefixSource::Single(image) => image,
        PrefixSource::Density(images) => {
            paint.quality = sk::FilterQuality::Bilinear;
            &images[usize::from(scale > 1.)]
        }
    };
    let [iw, ih] = image.intrinsic_size();
    let tr = Transform::from_scale(w * scale / iw, h * scale / ih).post_translate(left, top);
    match image.0.as_ref() {
        Source::Bitmap(data) => layer.draw_pixmap(0, 0, data.as_ref(), &paint, tr, None),
        #[cfg(feature = "svg")]
        Source::Vector(..) => primitives::images::draw_svg(image, tr, layer),
    }
}
fn panel_image(
    n: &Node,
    local: Rect,
    border: [f32; 4],
    scale: f32,
) -> Result<Option<Pixmap>, Error> {
    let Some((image, fit, position)) = n.background_image.as_deref() else {
        return Ok(None);
    };
    let [l, t, r, b] = local.edges();
    let (w, h) = (r.abs_diff(l), b.abs_diff(t));
    let [left, top, right, bottom] = border;
    let (cw, ch) = (w as f32 - left - right, h as f32 - top - bottom);
    if cw <= 0. || ch <= 0. {
        return Ok(None);
    }
    if u64::from(w) * u64::from(h) > 16777216 {
        return Err(Error::Surface);
    }
    let mut out = Pixmap::new(w, h).ok_or(Error::Surface)?;
    let tr = fit
        .mapping(cw, ch, image.intrinsic_size(), scale, *position)
        .post_translate(left, top);
    match image.0.as_ref() {
        Source::Bitmap(data) => out.draw_pixmap(
            0,
            0,
            data.as_ref(),
            &sk::PixmapPaint {
                quality: sk::FilterQuality::Bicubic,
                ..Default::default()
            },
            tr,
            None,
        ),
        #[cfg(feature = "svg")]
        Source::Vector(..) => primitives::images::draw_svg(image, tr, &mut out),
    }
    Ok(Some(out))
}

fn background_pixel(base: Ink, src: sk::ColorU8, accent: u32) -> Ink {
    let a = u32::from(src.alpha());
    if a == 0 {
        return base;
    }
    let behind = u32::from(alpha(base)) * (255 - a);
    let total = a * 255 + behind;
    let rgb = solid(base, accent);
    let c = |v: u8, shift: u32| {
        ((u32::from(v) * a * 255 + ((rgb >> shift) & 255) * behind + total / 2) / total).min(255)
    };
    Ink::Rgba(
        c(src.red(), 16) << 24
            | c(src.green(), 8) << 16
            | c(src.blue(), 0) << 8
            | ((total + 127) / 255),
    )
}

fn filtered(p: &Pixmap, x: f32, y: f32) -> sk::ColorU8 {
    let x = (x - 0.5).max(0.);
    let y = (y - 0.5).max(0.);
    let at = |i: u32, j: u32| {
        p.pixels()
            [j.min(p.height() - 1) as usize * p.width() as usize + i.min(p.width() - 1) as usize]
    };
    let (i, j) = (x as u32, y as u32);
    let (u, v) = (x.fract(), y.fract());
    if u == 0. && v == 0. {
        return at(i, j).demultiply();
    }
    let a = at(i, j);
    let b = at(i + 1, j);
    let c = at(i, j + 1);
    let d = at(i + 1, j + 1);
    let channel = |f: fn(sk::PremultipliedColorU8) -> u8| {
        let row = |s, t| f(s) as f32 * (1. - u) + f(t) as f32 * u;
        (row(a, b) * (1. - v) + row(c, d) * v).round() as u8
    };
    use sk::PremultipliedColorU8 as C;
    // A cubic filter can overshoot the alpha channel at a translucent edge.
    // Restore the premultiplied invariant before converting to straight color.
    let alpha = channel(C::alpha);
    C::from_rgba(
        channel(C::red).min(alpha),
        channel(C::green).min(alpha),
        channel(C::blue).min(alpha),
        alpha,
    )
    .unwrap()
    .demultiply()
}
pub(super) fn solid(ink: Ink, accent: u32) -> u32 {
    (match ink {
        Ink::Rgb(c) => c,
        Ink::Rgba(c) => c >> 8,
        Ink::Accent => accent,
    }) & 0xffffff
}
pub(super) fn alpha(ink: Ink) -> u8 {
    if let Ink::Rgba(v) = ink { v as u8 } else { 255 }
}
pub(super) fn mix_ink(a: Ink, b: Ink, t: f32, accent: u32) -> Ink {
    let t = t.clamp(0., 1.);
    let x = alpha(a) as f32 * (1. - t);
    let y = alpha(b) as f32 * t;
    let total = x + y;
    if total == 0. {
        return Ink::Rgba(0);
    }
    let (a, b) = (solid(a, accent), solid(b, accent));
    let c = |shift: u32| {
        ((((a >> shift) & 255) as f32 * x + ((b >> shift) & 255) as f32 * y) / total).round() as u32
    };
    Ink::Rgba(c(16) << 24 | c(8) << 16 | c(0) << 8 | total.round() as u32)
}
// Ordered 8x8 dithering spreads a one-level interpolation error across
// neighboring pixels instead of drawing stripes. Phase follows the raster
// surface, including the one-pixel guard rows of Chrome's horizontal tiles.
fn gradient_threshold(x: i32, y: i32, tile: i32) -> f32 {
    let y = y.rem_euclid(tile - 2);
    let y = if y == tile - 3 { y + 2 } else { y };
    super::primitives::gradient_threshold(x, y)
}

impl BackgroundGradient {
    // Source-over is affine in premultiplied color for a constant backdrop.
    // Composite each stop once before interpolating.
    pub(super) fn colors(self, base: Ink, accent: u32) -> [[f32; 4]; 3] {
        let rgba = |ink| {
            let [_, r, g, b] = solid(ink, accent).to_be_bytes();
            let a = alpha(ink) as f32 / 255.;
            [r as f32 * a, g as f32 * a, b as f32 * a, a * 255.]
        };
        let bg = rgba(base);
        self.stops.map(|(_, ink)| {
            let fg = rgba(ink);
            std::array::from_fn(|i| fg[i] + bg[i] * (1. - fg[3] / 255.))
        })
    }
    fn sample(
        self,
        rect: Rect,
        x: f32,
        y: f32,
        colors: &[[f32; 4]; 3],
        threshold: Option<f32>,
    ) -> Ink {
        let [l, t, r, b] = rect.edges().map(|v| v as f32);
        let (w, h) = (r - l, b - t);
        let dx = (self.end[0] - self.start[0]) * w;
        let dy = (self.end[1] - self.start[1]) * h;
        let u = ((x - l - self.start[0] * w) * dx + (y - t - self.start[1] * h) * dy)
            / (dx * dx + dy * dy);
        // Ganesh MakeLinear (crbug.com/938592) resolves pixel-center ties
        // toward the next stop before evaluating the colorizer.
        let u = if threshold.is_some() { u + 0.00001 } else { u };
        let i = usize::from(u >= self.stops[1].0);
        let v = ((u - self.stops[i].0) / (self.stops[i + 1].0 - self.stops[i].0)).clamp(0., 1.);
        let ch = |k: usize| colors[i][k] + (colors[i + 1][k] - colors[i][k]) * v;
        let a = ch(3);
        if a <= 0. {
            return Ink::Rgba(0);
        }
        let rgb = |k| {
            threshold.map_or_else(
                || (ch(k) * 255. / a).round() as u8,
                |t| super::primitives::mesh_unorm8((ch(k) / a + (t - 0.5) / 255.).clamp(0., 1.)),
            )
        };
        Ink::Rgba(u32::from_be_bytes([
            rgb(0),
            rgb(1),
            rgb(2),
            a.round() as u8,
        ]))
    }
}
// Effective UNORM8 transition model measured on independent opaque ramps
// in Chrome/ANGLE. This approximates the combined shader and framebuffer
// rounding, not an IEEE half cast after every arithmetic operation.
fn quantize_channel(value: f32, threshold: f32) -> u32 {
    let v = value + threshold;
    let boundary = v.round();
    // Express the distance to the transition in normalized half ULPs.
    // The upper binade alternates with the low bit of the destination code.
    let normalized = ((boundary - 0.5) / 255.).max(1. / 16384.);
    let binade = f32::from_bits(normalized.to_bits() & 0x7f800000);
    let ulp = binade / 1024.;
    let offset = if binade >= 0.5 {
        let parity = (boundary as u32 & 1) as f32;
        ulp * (5. - 2. * parity) / 64.
    } else {
        ulp.min(1. / 8192.) / 16.
    };
    (v.mul_add(65536. / 65535., -255. * offset)).clamp(0., 255.) as u32
}

impl LinearGradient {
    fn sample(self, rect: Rect, x: f32, y: f32, accent: u32, threshold: f32) -> Ink {
        let [l, t, r, b] = rect.edges().map(|v| v as f32);
        let (w, h) = (r - l, b - t);
        let (dx, dy) = (
            (self.end[0] - self.start[0]) * w,
            (self.end[1] - self.start[1]) * h,
        );
        let u = ((x - l - self.start[0] * w) * dx + (y - t - self.start[1] * h) * dy)
            / (dx * dx + dy * dy);
        if alpha(self.from) == 255 && alpha(self.to) == 255 {
            let a = solid(self.from, accent);
            let b = solid(self.to, accent);
            // Small forward stop bias measured independently of ramp length.
            let t = (u + 1e-5).clamp(0., 1.);
            let channel = |shift: u32| {
                let from = ((a >> shift) & 255) as f32;
                let to = ((b >> shift) & 255) as f32;
                quantize_channel((to - from).mul_add(t, from), threshold)
            };
            return Ink::Rgb(channel(16) << 16 | channel(8) << 8 | channel(0));
        }
        mix_ink(self.from, self.to, u, accent)
    }
}
// The foreground and background must have the same row length.
fn composite(foreground: &mut [u32], background: &[u32], alpha: u32) {
    for (dst, &old) in foreground.iter_mut().zip(background) {
        *dst = over(*dst, old, alpha);
    }
}

#[inline]
fn over(rgb: u32, old: u32, alpha: u32) -> u32 {
    let channel = |shift: u32| {
        // Quantize the two premultiplied contributions independently, as
        // when blending into an eight-bit surface with source-over.
        let src = ((rgb >> shift) & 255) * alpha;
        let dst = ((old >> shift) & 255) * (255 - alpha);
        (src + 127) / 255 + (dst + 127) / 255
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

impl OuterOutline {
    fn stroke_mask(
        &self,
        pattern: OutlinePattern,
        inverse: sk::Transform,
    ) -> Result<Pixmap, Error> {
        let [x, y, r, b] = self.clip.edges();
        let mut img = Pixmap::new((r - x) as u32, (b - y) as u32).ok_or(Error::Surface)?;
        let [l, t, r, b] = self.edges;
        let w = self.width;
        let (l, t, r, b) = (l + w / 2., t + w / 2., r - w / 2., b - w / 2.);
        let [a, c, d, e] = self.radii.map(|v| (v - w / 2.).max(0.));
        let mut path = sk::PathBuilder::new();
        let k = 4. * (2_f32.sqrt() - 1.) / 3.;
        path.move_to(l + a, t);
        path.line_to(r - c, t);
        path.cubic_to(r - c + k * c, t, r, t + c - k * c, r, t + c);
        path.line_to(r, b - d);
        path.cubic_to(r, b - d + k * d, r - d + k * d, b, r - d, b);
        path.line_to(l + e, b);
        path.cubic_to(l + e - k * e, b, l, b - e + k * e, l, b - e);
        path.line_to(l, t + a);
        path.cubic_to(l, t + a - k * a, l + a - k * a, t, l + a, t);
        path.close();
        let dotted = pattern == OutlinePattern::Dotted;
        let stroke = sk::Stroke {
            width: w,
            line_cap: if dotted {
                sk::LineCap::Round
            } else {
                sk::LineCap::Butt
            },
            dash: sk::StrokeDash::new(
                if dotted {
                    vec![0., 2. * w]
                } else {
                    vec![3. * w, 3. * w]
                },
                0.,
            ),
            ..Default::default()
        };
        if let Some(path) = path.finish()
            && let Some(tr) = inverse.invert()
        {
            img.stroke_path(
                &path,
                &sk::Paint::default(),
                &stroke,
                tr.post_translate(-(x as f32), -(y as f32)),
                None,
            );
        }
        Ok(img)
    }
}
impl Scene {
    // A single solid fill can combine both coverages before quantization.
    // More complex subtrees need an isolated backdrop instead.
    pub(super) fn clipped_fill(&self, h: Handle) -> Option<(Ink, [f32; 4])> {
        let n = &self.nodes[&h.1];
        let Visual::Panel(ink, radius) = n.visual else {
            return None;
        };
        if n.transformed
            || n.opacity != 1.
            || n.clip_radius != 0.
            || n.radial_mask.is_some()
            || n.indicator.is_some()
            || n.inset_outline.is_some()
            || n.outer_outline.is_some()
            || n.decoration.border.is_some()
            || !single_panel(n, self.layout.layout(h.1).unwrap().border)
            || self.draws_focus_ring(h)
            || self.scrollbars(h).iter().any(Option::is_some)
        {
            return None;
        }
        let corners = if n.decoration.radii == [0.; 4] {
            [radius; 4]
        } else {
            n.decoration.radii
        };
        Some((ink, corners.map(|v| v * self.scale)))
    }
}

pub(super) struct GroupMask {
    pub inverse: Transform,
    pub edges: [f32; 4],
    pub radii: [f32; 4],
    pub radial: Option<RadialMask>,
}
impl GroupMask {
    // With equal radii each scanline's distance is monotone away from the
    // centre. Test the extreme pixel centres with the same AA math as blend.
    fn covers_span(&self, left: i32, right: i32, y: i32) -> bool {
        self.radial.is_none()
            && self.inverse.is_identity()
            && self.radii == [self.radii[0]; 4]
            && [left, right - 1].into_iter().all(|x| {
                coverage::edge(distance_edges(
                    self.edges,
                    self.radii,
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                )) == 1.
            })
    }
}

struct Group {
    picture_clip: bool,
    mask: Option<GroupMask>,
    bars: Option<Handle>,
    end: usize,
    outline: Option<Handle>,
    backdrop: Option<(Rect, Vec<u32>, f32)>,
}
pub(super) fn widths(b: taffy::Rect<f32>, scale: f32) -> [f32; 4] {
    [b.left, b.top, b.right, b.bottom].map(|w| w * scale)
}

fn border_ink(
    colors: [Ink; 4],
    local: Rect,
    widths: [f32; 4],
    p: sk::Point,
    accent: u32,
    mesh: bool,
) -> Ink {
    let [l, t, r, b] = local.edges().map(|v| v as f32);
    let [left, top, right, bottom] = widths;
    let dist = [p.y - t, r - p.x, b - p.y, p.x - l];
    let w = [top, right, bottom, left];
    // At joins, interpolate by signed distance to the
    // diagonal between the two padding edges.
    let mut side = 0;
    let mut second = 0;
    let (mut nearest, mut next) = (f32::INFINITY, f32::INFINITY);
    for i in [0, 2, 1, 3] {
        if w[i] == 0. {
            continue;
        }
        let d = dist[i] / w[i];
        if d <= nearest {
            next = nearest;
            second = side;
            nearest = d;
            side = i;
        } else if d < next {
            next = d;
            second = i;
        }
    }
    if !next.is_finite() || side % 2 == second % 2 {
        return colors[side];
    }
    let delta = (next - nearest) * w[side] * w[second] / w[side].hypot(w[second]);
    if delta >= 0.5 {
        return colors[side];
    }
    // Horizontal borders are painted first. Composite the vertical side
    // over them with independently quantized premultiplied channels.
    let (base, over, weight) = if side % 2 == 1 {
        (second, side, 0.5 + delta)
    } else {
        (side, second, 0.5 - delta)
    };
    if alpha(colors[base]) == 255 && alpha(colors[over]) == 255 {
        if solid(colors[base], accent) == solid(colors[over], accent) {
            return colors[base];
        }
        let mut rgb = solid(colors[base], accent);
        // Match the native opaque border mesh. Rounded, translucent and
        // transformed boxes retain the analytic coverage path.
        let src = premultiplied(colors[over], accent, 1.);
        if mesh
            && left + right < r - l
            && top + bottom < b - t
            && widths.iter().all(|w| *w >= 1. && w.fract() == 0.)
            && colors.iter().all(|&ink| alpha(ink) == 255)
        {
            let poly = if over == 1 {
                [
                    [r - right, t + top],
                    [r - right, b - bottom],
                    [r, b],
                    [r, t],
                ]
            } else {
                [[l, t], [l, b], [l + left, b - bottom], [l + left, t + top]]
            };
            let coverage =
                primitives::strips::fan_edge(poly, if base == 0 { 3 } else { 1 }, [p.x, p.y])
                    .unwrap_or(weight);
            let src = mesh_source(src, coverage);
            blend_premul(&mut rgb, src, 1., 255 - u32::from(src[3]));
        } else {
            blend_single(&mut rgb, src, weight);
        }
        Ink::Rgb(rgb)
    } else {
        mix_ink(colors[base], colors[over], weight, accent)
    }
}
// Fold opacity into a single solid paint before quantizing the source.
// Multiple paints must first flatten into a group at full precision.
pub(super) fn single_panel(n: &Node, border_width: taffy::Rect<f32>) -> bool {
    if n.native
        || n.background_image.is_some()
        || n.border_pattern != OutlinePattern::Solid
        || !n.inset_shadows.is_empty()
    {
        return false;
    }
    let Visual::Panel(ink, _) = n.visual else {
        return false;
    };
    let border = widths(border_width, 1.).iter().any(|w| *w > 0.)
        && n.decoration.border.is_some_and(|c| alpha(c) > 0);
    n.border_colors.is_none()
        && n.gradient.is_none()
        && !n.has_editor()
        && n.shadows().is_empty()
        && (alpha(ink) > 0) != border
}

pub(super) fn premultiplied(ink: Ink, accent: u32, opacity: f32) -> [u8; 4] {
    let [_, r, g, b] = solid(ink, accent).to_be_bytes();
    let a = opacity * (alpha(ink) as f32 / 255.);
    [r, g, b, 255].map(|v| (v as f32 * a).round() as u8)
}

// Opaque direct draws use coverage as a blend factor. A translucent
// premultiplied layer also passes through the color attachment conversion.
fn resolve_channel(channel: u8, coverage: f32, alpha: u8) -> u32 {
    let value = channel as f32 * coverage;
    if alpha == 255 {
        value.round() as u32
    } else {
        quantize_channel(value, 0.5)
    }
}

#[cfg(test)]
use super::primitives::mesh_unorm8;

/// Apply fractional mesh coverage to premultiplied RGBA before blending.
/// The supplied coverage is in [0, 1], without an intermediate A8 conversion.
pub(super) fn mesh_source(src: [u8; 4], coverage: f32) -> [u8; 4] {
    src.map(|channel| super::primitives::truncate_unorm8((channel as f32 / 255.) * coverage))
}

/// Source-over with A8 geometric coverage. Inputs and output are premultiplied.
/// Retain both coverage and source opacity until the final channel rounding.
/// Other blend modes require their own compositing equations.
pub(super) fn source_over_a8(
    dst: sk::PremultipliedColorU8,
    src: sk::PremultipliedColorU8,
    coverage: u8,
) -> sk::PremultipliedColorU8 {
    let mask = u32::from(coverage);
    let inv = 255 * 255 - mask * u32::from(src.alpha());
    let mix =
        |d: u8, s: u8| ((u32::from(d) * inv + u32::from(s) * mask * 255 + 32512) / 65025) as u8;
    sk::PremultipliedColorU8::from_rgba(
        mix(dst.red(), src.red()),
        mix(dst.green(), src.green()),
        mix(dst.blue(), src.blue()),
        mix(dst.alpha(), src.alpha()),
    )
    .unwrap()
}

// A text layer rasterizes with the fractional device phase. Resolve the
// border over its centerline-clipped fill in each texel before sampling.
// A standalone surface clamps its trailing sample to the nearest texel
// center. The raster phase is independent of the outer quad coverage.
fn translated_edge(fill: [u8; 4], rim: [u8; 4], stroke: f32, c: f32, trailing: bool) -> [u8; 4] {
    let depth = if trailing && c < 0.5 { c + 1. } else { c };
    let border = depth.min(1.) - (depth - stroke).clamp(0., 1.);
    let face = (depth - stroke * 0.5).clamp(0., 1.) * (1. - border);
    std::array::from_fn(|i| (face * f32::from(fill[i]) + border * f32::from(rim[i])).round() as u8)
}

fn blend_single(dst: &mut u32, src: [u8; 4], coverage: f32) {
    let inv = 255 - resolve_channel(src[3], coverage, src[3]);
    blend_premul(dst, src, coverage, inv);
}

fn blend_premul(dst: &mut u32, src: [u8; 4], coverage: f32, inv: u32) {
    let [r, g, b, _] = src;
    let ch = |v: u8, shift: u32| {
        (resolve_channel(v, coverage, src[3]) + (((*dst >> shift) & 255) * inv + 127) / 255)
            .min(255)
    };
    *dst = ch(r, 16) << 16 | ch(g, 8) << 8 | ch(b, 0);
}

pub(super) fn blend(dst: &mut u32, ink: Ink, accent: u32, coverage: f32) {
    if coverage == 1. && alpha(ink) == 255 {
        *dst = solid(ink, accent);
        return;
    }
    let a = (alpha(ink) as f32 * coverage).round() as u32;
    if a == 0 {
        return;
    }
    let c = solid(ink, accent);
    let ch =
        |shift: u32| (((c >> shift) & 255) * a + ((*dst >> shift) & 255) * (255 - a) + 127) / 255;
    *dst = (ch(16) << 16) | (ch(8) << 8) | ch(0);
}
// Straight section of a stretchable rounded shadow mask. Reduce the
// coverage plane in linear steps before filtering large Gaussian kernels.
struct ShadowProfile {
    samples: Vec<f32>,
    ratio: f32,
    edge: f32,
}

impl ShadowProfile {
    fn linear(values: &[f32], center: f32) -> f32 {
        let x = (center - 0.5).clamp(0., (values.len() - 1) as f32);
        let i = x as usize;
        values[i] + (values[(i + 1).min(values.len() - 1)] - values[i]) * x.fract()
    }

    fn new(bounds: Rect, corners: [f32; 4], blur: f32) -> Option<Self> {
        const MAX_SIGMA: f32 = 4.;
        let sigma = blur * 0.5;
        let radius = corners[0];
        if sigma <= MAX_SIGMA || radius <= 0. || corners != [radius; 4] {
            return None;
        }
        let pad = 3. * (sigma - 1. / 6.).ceil();
        let span = 2. * (radius.ceil() + pad) + 1.;
        let [l, t, r, b] = bounds.edges();
        let extent = span + 2. * pad;
        // Bound temporary storage and use analytic coverage for small boxes.
        if span > (r - l).min(b - t) as f32 || extent > 4096. {
            return None;
        }
        let n = (extent * MAX_SIGMA / sigma).floor() as usize;
        let mut mask = vec![0.; extent as usize];
        mask[pad as usize..(extent - pad) as usize].fill(255.);
        while mask.len() > n {
            let next = n.max(mask.len().div_ceil(2));
            mask = (0..next)
                .map(|i| {
                    Self::linear(&mask, (i as f32 + 0.5) * mask.len() as f32 / next as f32).round()
                })
                .collect();
        }
        let ratio = n as f32 / extent;
        let sigma = sigma * ratio;
        let support = (3. * sigma).ceil() as isize;
        let kernel = primitives::tables::gaussian(sigma);
        let sum = kernel.iter().sum::<f32>();
        let samples = (0..n)
            .map(|i| {
                let total = kernel
                    .iter()
                    .enumerate()
                    .map(|(j, w)| w * mask[(i + j).saturating_sub(support as usize).min(n - 1)])
                    .sum::<f32>();
                (total / sum).round() / 255.
            })
            .collect();
        Some(Self {
            samples,
            ratio,
            edge: extent - pad,
        })
    }
    // Signed distances to the nearest vertical and horizontal edges.
    // Convolve the rectangle, then subtract the missing quarter-circle
    // corner in strips. The caller bounds the radius to one sigma.
    fn corner(&self, x: f32, y: f32, radius: f32) -> f32 {
        let (x, y) = (x.max(y), x.min(y));
        let cx = self.coverage(x);
        if cx == 0. || self.coverage(y + radius) == 1. {
            return cx;
        }
        let mut last = self.coverage(y);
        let mut sum = cx * last;
        for i in 1..=4 {
            let next = self.coverage(y + radius * i as f32 / 4.);
            let t = 1. - (i as f32 - 0.5) / 4.;
            let inset = radius * (1. - (1. - t * t).sqrt());
            sum -= (last - next) * (cx - self.coverage(x + inset));
            last = next;
        }
        sum.max(0.)
    }
    fn coverage(&self, d: f32) -> f32 {
        Self::linear(
            &self.samples,
            ((self.edge + d) * self.ratio).max(self.samples.len() as f32 * 0.5),
        )
    }
}

// Unlike a stretched corner, a short mask receives contributions from
// opposing edges. Cache the Gaussian masses along each device axis.
struct ShadowAxis {
    full: f32,
    bands: [f32; 4],
    gaps: [f32; 4],
}

impl ShadowAxis {
    fn new(lo: f32, hi: f32, radius: f32, blur: f32) -> Self {
        let mass = |d: f32| (shadow_coverage(lo + d, blur) - shadow_coverage(hi - d, blur)).max(0.);
        let full = mass(0.);
        let mut last = full;
        let bands = std::array::from_fn(|i| {
            let next = mass(radius * (i + 1) as f32 / 4.);
            let band = last - next;
            last = next;
            band
        });
        let gaps = std::array::from_fn(|i| {
            let t = 1. - (i as f32 + 0.5) / 4.;
            full - mass(radius * (1. - (1. - t * t).sqrt()))
        });
        Self { full, bands, gaps }
    }

    fn coverage(&self, other: &Self) -> f32 {
        // Subtract the four corner gaps in strips as in ShadowProfile.
        // Average both sweep directions to preserve axis symmetry.
        let mut missing = 0.;
        for i in 0..4 {
            missing += self.bands[i] * other.gaps[i] + other.bands[i] * self.gaps[i];
        }
        (self.full * other.full - missing * 0.5).clamp(0., 1.)
    }
}

// A rectangle's blurred mask is the product of two one-dimensional
// Gaussian integrals. Quantize the integral before bilinear sampling, as
// for an A8 coverage texture. Small rectangles need both opposing edges.
// A nonuniform rounded outline needs a filtered mask rather than a
// stretched corner or a continuous Gaussian evaluated on the normal.
struct MaskKernel(Vec<f32>);
impl MaskKernel {
    fn new(sigma: f32) -> Option<Self> {
        if !(0.0..=8.).contains(&sigma) || sigma == 0. {
            return None;
        }
        let mut weights = if sigma < 2. {
            // Discrete heat kernel exp(-t) I_n(t), t = variance.
            let t = sigma * sigma;
            let mut band = Vec::new();
            let mut base = (-t).exp();
            for n in 0..16 {
                let mut term = base;
                let mut sum = term;
                for k in 1..=16 {
                    term *= t * t / (4. * (k * (n + k)) as f32);
                    sum += term;
                }
                if sum < 0.01 {
                    break;
                }
                band.push(sum);
                base *= t / (2. * (n + 1) as f32);
            }
            band.iter()
                .skip(1)
                .rev()
                .chain(&band)
                .copied()
                .collect::<Vec<_>>()
        } else {
            let w = (sigma * 3. * (2. * std::f32::consts::PI).sqrt() / 4.).round() as usize;
            let mut kernel = vec![1.];
            for width in [w, w, w + 1 - w % 2] {
                let mut next = vec![0.; kernel.len() + width - 1];
                for (i, v) in kernel.into_iter().enumerate() {
                    for x in &mut next[i..i + width] {
                        *x += v
                    }
                }
                kernel = next;
            }
            kernel
        };
        let total = weights.iter().sum::<f32>();
        for v in &mut weights {
            *v /= total
        }
        Some(Self(weights))
    }
    fn sample(&self, edges: [f32; 4], radii: [f32; 4], x: f32, y: f32) -> f32 {
        let rad = (self.0.len() / 2) as f32;
        let [l, t, r, b] = edges;
        let axis = |d: f32| {
            self.0
                .iter()
                .enumerate()
                .map(|(i, w)| w * coverage::edge(d + i as f32 - rad))
                .sum()
        };
        let [a, c, e, f] = radii;
        if y >= t + a.max(c) + rad && y <= b - e.max(f) - rad && r - l > 2. * rad {
            return axis((l - x).max(x - r));
        }
        if x >= l + a.max(f) + rad && x <= r - c.max(e) - rad && b - t > 2. * rad {
            return axis((t - y).max(y - b));
        }
        let mut sum = 0.;
        for (j, wy) in self.0.iter().enumerate() {
            for (i, wx) in self.0.iter().enumerate() {
                sum += wx
                    * wy
                    * coverage::edge(distance_edges(
                        edges,
                        radii,
                        x + i as f32 - rad,
                        y + j as f32 - rad,
                    ));
            }
        }
        sum
    }
}
struct RectShadow {
    edges: [f32; 4],
    integral: Rc<[f32]>,
    scale: f32,
}
impl RectShadow {
    fn new(edges: [f32; 4], blur: f32, spread: f32) -> Self {
        let [l, t, r, b] = edges;
        let n = ((6. * blur).ceil().clamp(32., 1024.) as usize).next_power_of_two();
        let integral = primitives::tables::get(primitives::tables::Key::RectFalloff(n), || {
            let mut integral: Vec<_> = (0..n)
                .map(|i| {
                    let d = ((i as f32 + 0.5) / n as f32 - 0.5) * 3.;
                    (shadow_coverage(d, 1.) * 255.).round()
                })
                .collect();
            integral[0] = 255.;
            integral[n - 1] = 0.;
            integral
        });
        Self {
            edges: [l - spread, t - spread, r + spread, b + spread],
            integral,
            scale: n as f32 / (3. * blur),
        }
    }

    fn coverage(&self, x: f32, y: f32) -> f32 {
        let half = self.integral.len() as f32 * 0.5;
        // Bilinear sampling uses eight fractional bits in texel space.
        // Quantize the coordinate, not the A8 values or filtered product.
        let sample = |d: f32| {
            let u = half + d * self.scale;
            ShadowProfile::linear(&self.integral, primitives::tables::phase(u)) / 255.
        };
        let axis = |a: f32, b: f32| {
            if (a + b) * self.scale <= -2. * half {
                sample(a.max(b))
            } else {
                (sample(a) + sample(b) - 1.).max(0.)
            }
        };
        let [l, t, r, b] = self.edges;
        axis(l - x, x - r) * axis(t - y, y - b)
    }
}

// Gaussian half-plane coverage along the local edge normal. CSS blur
// radius is twice sigma. Approximate erfc using A&S 7.1.26.
fn shadow_coverage(distance: f32, blur: f32) -> f32 {
    if blur == 0. {
        return coverage::edge(distance);
    }
    let x = distance.abs() * std::f32::consts::SQRT_2 / blur;
    let t = 1. / (1. + 0.3275911 * x);
    let tail = 0.5
        * t
        * (0.2548296 + t * (-0.28449672 + t * (1.4214138 + t * (-1.4531521 + t * 1.0614054))))
        * (-x * x).exp();
    if distance < 0. { 1. - tail } else { tail }
}
// Estimate fwidth of the implicit circle over the same 2x2 fragment quad.
fn conic_clip([x, y]: [f32; 2], [dx, dy]: [f32; 2], radius: f32, distance: f32) -> f32 {
    let derivative =
        |v: f32, z: f32| (2. * v + if z.floor() as i32 & 1 == 0 { 1. } else { -1. }).abs();
    let gradient = derivative(dx, x) + derivative(dy, y);
    if gradient > 0. {
        coverage::edge((dx * dx + dy * dy - radius * radius) / gradient)
    } else {
        coverage::edge(distance)
    }
}

// Signed distance to a rounded box, evaluated at pixel centers.
pub(super) fn distance(b: Rect, radii: [f32; 4], x: f32, y: f32) -> f32 {
    distance_edges(b.edges().map(|v| v as f32), radii, x, y)
}
pub(super) use super::coverage::{distance_edges, normalize_corners};

pub(super) struct AlignedLine<'a> {
    line: &'a Line,
    pub line_y: f32,
    #[cfg(windows)]
    pub baseline: f32,
}
impl std::ops::Deref for AlignedLine<'_> {
    type Target = Line;
    fn deref(&self) -> &Line {
        self.line
    }
}
pub(super) fn aligned_runs(buffer: &Buffer, scale: f32) -> impl Iterator<Item = AlignedLine<'_>> {
    buffer.layout_runs().map(move |line| {
        let ascent = (line.max_ascent / scale).round();
        let descent = (line.max_descent / scale).round();
        let leading = (line.line_height / scale - ascent - descent) * 0.5;
        let baseline = line.line_top + (ascent + leading.floor()) * scale;
        AlignedLine {
            line,
            line_y: baseline.round(),
            #[cfg(windows)]
            baseline,
        }
    })
}
#[allow(clippy::too_many_arguments)]
fn draw_aligned(
    y_clip: Option<std::ops::Range<i32>>,
    buffer: &Buffer,
    origin: impl Fn(usize, f32) -> (f32, f32),
    scale: f32,
    font_system: &mut FontSystem,
    cache: &mut GlyphCache,
    color: impl Fn(usize, usize, usize, Option<Ink>) -> Color,
    callback: impl FnMut(i32, i32, u32, u32, Color),
) {
    let mut callback = callback;
    for run in aligned_runs(buffer, scale) {
        for rule in &run.underlines {
            let [l, t, r, b] = rule.bounds(origin(run.line_i, run.line_y));
            if r > l {
                callback(
                    l,
                    t,
                    (r - l) as u32,
                    (b - t) as u32,
                    color(run.line_i, 0, 0, Some(rule.ink)),
                );
            }
        }
        for glyph in &run.glyphs {
            let g = glyph.physical(origin(run.line_i, run.line_y));
            cache.with_pixels(
                font_system,
                g.cache_key,
                color(run.line_i, glyph.start, glyph.end, glyph.ink),
                y_clip
                    .as_ref()
                    .map(|r| r.start.saturating_sub(g.y)..r.end.saturating_sub(g.y)),
                |x, y, c| callback(x + g.x, y + g.y, 1, 1, c),
            );
        }
    }
}

/// Logical metrics for the first baseline and the entire shaped label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    /// First baseline measured from the top.
    pub baseline: f32,
    /// Widest shaped line.
    pub width: f32,
    /// Combined line heights.
    pub height: f32,
}
impl Scene {
    fn paint_inset_shadow(&mut self, h: Handle, clip: Rect, shadow: Shadow) -> Result<(), Error> {
        let spread = shadow.spread * self.scale;
        let ink = shadow.color;
        let Some(mask) = self.padding_mask(h) else {
            return Ok(());
        };
        let [x, y, u, v] = mask.edges;
        if x >= u || y >= v {
            return Ok(());
        }
        let dx = shadow.x * self.scale;
        let dy = shadow.y * self.scale;
        let hole = [
            x + spread + dx,
            y + spread + dy,
            u - spread + dx,
            v - spread + dy,
        ];
        let inner = mask
            .radii
            .map(|r| if r == 0. { 0. } else { (r - spread).max(0.) });
        let distance = |a, b| {
            if hole[0] >= hole[2] || hole[1] >= hole[3] {
                f32::INFINITY
            } else {
                distance_edges(hole, inner, a, b)
            }
        };
        let [l, t, r, b] = clip.edges();
        let sigma = shadow.blur * self.scale * 0.5;
        let blurred = if sigma > 0. {
            let pad = (3. * sigma).ceil() + 1.;
            let (left, top) = (x.floor() - pad, y.floor() - pad);
            let (w, h) = (
                (u.ceil() - left + pad) as u32,
                (v.ceil() - top + pad) as u32,
            );
            if u64::from(w) * u64::from(h) > 16777216 {
                return Err(Error::Surface);
            }
            let mut img = Pixmap::new(w, h).ok_or(Error::Surface)?;
            for (k, p) in img.pixels_mut().iter_mut().enumerate() {
                let a = coverage::edge(distance(
                    left + (k as u32 % w) as f32 + 0.5,
                    top + (k as u32 / w) as f32 + 0.5,
                ));
                *p = sk::ColorU8::from_rgba(0, 0, 0, (255. * a).round() as u8).premultiply();
            }
            primitives::effects::apply_group(
                &mut img,
                &Effect::GaussianBlur(sigma),
                1.,
                self.accent,
            );
            Some((img, left, top))
        } else {
            None
        };
        for j in t..b {
            for i in l..r {
                let mut p = sk::Point::from_xy(i as f32 + 0.5, j as f32 + 0.5);
                mask.inverse.map_point(&mut p);
                let d = distance_edges(mask.edges, mask.radii, p.x, p.y);
                let outer = coverage::edge(d);
                if outer <= 0. {
                    continue;
                }
                let inside = if let Some((img, left, top)) = &blurred {
                    outer
                        * img
                            .pixel((p.x - left) as u32, (p.y - top) as u32)
                            .map_or(0., |v| v.alpha() as f32 / 255.)
                } else {
                    coverage::edge(d.max(distance(p.x, p.y)))
                };
                if outer > inside {
                    blend_single(
                        &mut self.pixels[j as usize * self.width as usize + i as usize],
                        premultiplied(ink, self.accent, 1.),
                        outer - inside,
                    );
                }
            }
        }
        Ok(())
    }
    // The texture quad clips the rasterized contour only where the panel
    // reaches the source layer boundary. Use the full pre-filter draw list:
    // damage and the filter kernel can both change the scratch rectangle.
    fn filtered_text_edges(&self, commands: &[Draw], index: usize) -> Option<[bool; 2]> {
        let cmd = commands[index];
        let n = &self.nodes[&cmd.node.1];
        let style = self.effects.get(&cmd.node)?;
        if style.filters.is_empty()
            || style.mask.is_some()
            || !style.backgrounds.is_empty()
            || style.backdrop_blur != 0.
            || style.blend != BlendMode::SourceOver
            || !cfg!(windows)
            || self.has_compositing_hint(cmd.node)
            || !self.motions.translates_depth_layer(cmd.node)
        {
            return None;
        }
        let axis = usize::from(n.world.ty.fract() != 0.);
        let mut extent = cmd.clip;
        let mut text = false;
        let mut next = index + 1;
        let subtree = commands.get(..n.end)?;
        while next < subtree.len() {
            let child = &subtree[next];
            let c = &self.nodes[&child.node.1];
            next += 1;
            if c.opacity == 0. {
                next = next.max(c.end);
                continue;
            }
            let paints = match &c.visual {
                Visual::Empty => false,
                Visual::Text(label, _, _, ink) => {
                    let visible = !label.trim().is_empty() && alpha(*ink) != 0;
                    text |= visible;
                    visible || c.text_border() || c.prefix.is_some()
                }
                Visual::Panel(ink, _) => {
                    alpha(*ink) != 0
                        || c.decoration.border.is_some()
                        || c.border_colors.is_some()
                        || c.gradient.is_some()
                }
                _ => true,
            };
            if paints {
                extent = extent.bounding_box(child.clip);
            }
            if let Some(shadow) = c.shadow_clip {
                extent = extent.bounding_box(shadow);
            }
        }
        let edges = extent.edges();
        let bounds = cmd.bounds.edges();
        text.then_some([
            edges[axis] == bounds[axis],
            edges[axis + 2] == bounds[axis + 2],
        ])
    }

    pub(super) fn paint_region(&self, commands: &[Draw], index: usize) -> Rect {
        let cmd = commands[index];
        let n = &self.nodes[&cmd.node.1];
        let mut region = n.shadow_clip.map_or(cmd.clip, |r| r.bounding_box(cmd.clip));
        if (n.opacity < 1.
            || n.radial_mask.is_some()
            || self.effects.contains_key(&cmd.node)
            || self.has_fields(cmd.node))
            && n.visible_axes != [false; 2]
            && n.clip_radius == 0.
        {
            for child in &commands[index + 1..n.end.min(commands.len())] {
                region = region.bounding_box(child.clip);
                if let Some(shadow) = self.nodes[&child.node.1].shadow_clip {
                    region = region.bounding_box(shadow);
                }
            }
        }
        if let Some(style) = self.effects.get(&cmd.node) {
            let mut pad = 3. * style.backdrop_blur;
            for f in &style.filters {
                pad += match *f {
                    Effect::Blur(v) | Effect::GaussianBlur(v) => v * 3.,
                    Effect::Shadow([x, y], r, _) => x.abs().max(y.abs()) + r * 1.5,
                    _ => 0.,
                }
            }
            let pad = (pad * self.scale).ceil() as i32;
            let [l, t, r, b] = region.edges();
            if pad > 0
                && let Some(expanded) = Rect::new(
                    l.saturating_sub(pad),
                    t.saturating_sub(pad),
                    r.saturating_add(pad),
                    b.saturating_add(pad),
                )
                && let Some(clip) = n.effect_clip.and_then(|c| c.intersection(expanded))
            {
                return clip;
            }
        }
        region
    }
    /// Inspect shaped text with the same fallback and wrapping as label layout.
    pub fn text_metrics(&mut self, h: Handle, width: Option<f32>) -> Result<TextMetrics, Error> {
        self.check(h)?;
        if width.is_some_and(|w| !w.is_finite() || w <= 0.) {
            return Err(Error::Invalid);
        }
        let n = &self.nodes[&h.1];
        let Visual::Text(t, size, weight, _) = &n.visual else {
            return Err(Error::Invalid);
        };
        if n.prefix.is_some() {
            let f = flow::Flow::prefixed(n, &mut self.fonts, width);
            return Ok(TextMetrics {
                baseline: f.first,
                width: f.advance,
                height: f.height,
            });
        }
        if let Some(f) = &n.flow
            && width.is_none_or(|w| w == f.width)
        {
            return Ok(TextMetrics {
                baseline: f.first,
                width: f.advance,
                height: f.height,
            });
        }
        let b = self.fonts.styled_runs(
            &n.typography,
            t,
            *size,
            *weight,
            &n.text_style,
            width,
            &n.runs,
            1.,
        );
        let mut m = TextMetrics {
            baseline: 0.,
            width: 0.,
            height: 0.,
        };
        for run in aligned_runs(&b, 1.) {
            if m.height == 0. {
                m.baseline = run.line_y
            }
            m.width = m.width.max(run.line_w);
            m.height += run.line_height;
        }
        Ok(m)
    }
}
impl Default for Fonts {
    fn default() -> Self {
        Self {
            #[cfg(windows)]
            lcd: Default::default(),
            #[cfg(all(windows, feature = "skia-glyphs"))]
            sk_faces: Default::default(),
            system: None,
            #[cfg(feature = "window")]
            pending: None,
            #[cfg(feature = "window")]
            wait: Default::default(),
            shapes: VecDeque::new(),
            metrics: Default::default(),
            metric_order: Default::default(),
            measure_work: None,
            cache: GlyphCache::new(),
        }
    }
}
// Retain numerical results independently of the much larger glyph buffers.
// Keys include all inputs to shaping. A digest collision is always a miss.
#[derive(Clone, Copy)]
pub(super) struct LeafMetrics {
    pub size: Size<f32>,
    pub first: Option<f32>,
    pub last: Option<f32>,
}
struct MetricEntry {
    text: Box<str>,
    size: f32,
    weight: u16,
    typography: Option<Rc<Shaping>>,
    style: TextStyle,
    width: Option<f32>,
    result: LeafMetrics,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum BidiGrid {
    Continuous,
    Logical,
    Device,
}
struct Shaped {
    bidi_grid: BidiGrid,
    scale: f32,
    text: String,
    size: f32,
    weight: u16,
    buffer: Rc<Buffer>,
    typography: Option<Rc<Shaping>>,
    style: TextStyle,
    width: Option<f32>,
}
#[derive(Default)]
pub(super) struct MeasureWork {
    pub hits: usize,
    pub misses: usize,
    pub bypasses: usize,
    pub evictions: usize,
    pub shapes: usize,
}
// Only windows with overlapping warmups share the immutable discovery seed.
// Keep a weak reference so closing a batch cannot pin installed fonts.
#[cfg(feature = "window")]
#[derive(Default)]
struct Discovery {
    task: Option<std::thread::JoinHandle<FontSystem>>,
    seed: Option<parley::FontContext>,
}
#[cfg(feature = "window")]
impl Discovery {
    fn acquire(&mut self, last: bool) -> FontSystem {
        if let Some(seed) = self.seed.take() {
            if last {
                return FontSystem::from_seed(seed);
            }
            self.seed = Some(seed.clone());
            return FontSystem::from_seed(seed);
        }
        // new() configures platform generic families, unlike Default.
        let fonts = match self.task.take().and_then(|job| job.join().ok()) {
            Some(system) => system,
            None => FontSystem::new(),
        };
        if !last {
            self.seed = Some(fonts.context.clone());
        }
        fonts
    }
}
pub(super) struct Fonts {
    #[cfg(all(windows, feature = "skia-glyphs"))]
    pub(super) sk_faces: std::collections::HashMap<usize, skia_safe::Typeface>,
    pub(super) measure_work: Option<MeasureWork>,
    #[cfg(windows)]
    pub(super) lcd: lcd::Cache,
    #[cfg(feature = "window")]
    pending: Option<Rc<std::cell::RefCell<Discovery>>>,
    #[cfg(feature = "window")]
    pub(super) wait: std::time::Duration,
    shapes: VecDeque<Shaped>,
    metrics: std::collections::HashMap<u64, MetricEntry>,
    metric_order: VecDeque<u64>,
    pub(super) system: Option<FontSystem>,
    pub(super) cache: GlyphCache,
}
#[cfg(feature = "text-input")]
pub(super) struct EditorMetrics {
    pub width: f32,
    pub line: f32,
    physical_size: f32,
}

impl Fonts {
    #[cfg(feature = "text-input")]
    pub(super) fn editor_measure(&mut self, n: &Node, dpr: f32) -> Option<EditorMetrics> {
        let e = n.editor.as_ref()?;
        let (size, weight) = e.font();
        let columns = e.columns.unwrap_or(1);
        // Resolve exactly the face used by the editor, including family fallback.
        let sample = self.styled_runs(
            &n.typography,
            "x",
            size,
            weight,
            &n.text_style,
            None,
            &[],
            1.,
        );
        let glyph = sample.layout_runs().next()?.glyphs.first()?;
        let face = self.system.as_ref()?.faces.get(glyph.font_id)?;
        let font = face.font();
        let head = font.table(u32::from_be_bytes(*b"head"))?;
        let word = |i: usize| Some(i16::from_be_bytes(head.get(i..i + 2)?.try_into().ok()?));
        let units = font.metrics(&face.coords).units_per_em;
        if units == 0 {
            return None;
        }
        // Round the advance and final column in device pixels, then return CSS units.
        let scale = size * dpr / f32::from(units);
        let advance = font
            .glyph_metrics(&face.coords)
            .advance_width(glyph.glyph_id)
            * scale;
        // Blink rounds ascent, descent and line gap separately at the target DPI.
        let line = if let Some(height) = n.text_style.line_height {
            height
        } else if let Some(hhea) = font
            .table(u32::from_be_bytes(*b"hhea"))
            .filter(|t| t.len() >= 10)
        {
            let metric =
                |i: usize| (f32::from(i16::from_be_bytes([hhea[i], hhea[i + 1]])) * scale).round();
            ((metric(4) - metric(6) + metric(8)) / dpr).max(1.)
        } else {
            size
        };
        // A monochrome strike supplies integer advances at its actual ppem.
        // The bounding box and line metrics still use the requested size.
        let bitmap = e.web_rows.is_some() && face.monochrome(size * dpr);
        let physical_size = if bitmap {
            (size * dpr).round()
        } else {
            size * dpr
        };
        let advance = if bitmap {
            (font
                .glyph_metrics(&face.coords)
                .advance_width(glyph.glyph_id)
                * physical_size
                / f32::from(units))
            .round()
        } else {
            advance
        };
        if e.multi {
            let gutter = if e.web_rows.is_some_and(|v| v.1) {
                (15. * dpr).round()
            } else {
                0.
            };
            return Some(EditorMetrics {
                width: ((f32::from(columns) * advance.max(advance.round())).ceil() + gutter) / dpr,
                line,
                physical_size,
            });
        }
        // A single wide glyph supplies the final column, using the font bbox.
        let widest = (f32::from(word(40)?) - f32::from(word(36)?)) * scale;
        let prefix = (f32::from(columns - 1) * advance.max(advance.round())).ceil();
        Some(EditorMetrics {
            width: (prefix + widest.round()) / dpr,
            line,
            physical_size,
        })
    }

    #[cfg(test)]
    pub(super) fn shape(&mut self, text: &str, size: f32, weight: u16) -> Rc<Buffer> {
        self.styled(text, size, weight, &TextStyle::default(), None)
    }
    pub(super) fn styled(
        &mut self,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Rc<Buffer> {
        self.styled_runs(&None, text, size, weight, style, width, &[], 1.)
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn styled_runs(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[TextRun],
        scale: f32,
    ) -> Rc<Buffer> {
        // With no styled spans, a directional label still has inline
        // fragments. Do not use its rounded buffer for editing the same text.
        use unicode_bidi::BidiClass::{AL, R, RLE, RLI, RLO};
        // An explicit RTL base can split an all-ASCII label too: neutral
        // punctuation at either edge may belong to the paragraph direction.
        let grid = if runs.is_empty()
            && (typography
                .as_ref()
                .is_some_and(|t| t.direction == Some(taffy::Direction::Rtl))
                || (!text.is_ascii()
                    && text
                        .chars()
                        .any(|c| matches!(unicode_bidi::bidi_class(c), R | AL | RLE | RLI | RLO))))
        {
            BidiGrid::Logical
        } else {
            BidiGrid::Continuous
        };
        self.cached_runs(
            typography, text, size, weight, style, width, runs, scale, grid,
        )
    }
    #[cfg(feature = "text-input")]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn field_runs(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        field: &Editor,
        scale: f32,
    ) -> Rc<Buffer> {
        self.cached_runs(
            typography,
            text,
            size,
            weight,
            style,
            width,
            &[],
            scale,
            if field.web_rows.is_some() && !field.multi {
                BidiGrid::Device
            } else {
                BidiGrid::Continuous
            },
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn cached_runs(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[TextRun],
        scale: f32,
        bidi_grid: BidiGrid,
    ) -> Rc<Buffer> {
        if runs.is_empty()
            && let Some(hit) = self.shapes.iter().rev().find(|s| {
                s.size == size
                    && s.bidi_grid == bidi_grid
                    && s.scale == scale
                    && s.weight == weight
                    && s.text == text
                    && s.typography == *typography
                    && s.style == *style
                    && s.width == width
            })
        {
            return Rc::clone(&hit.buffer);
        }
        #[cfg(feature = "window")]
        if let Some(job) = self.pending.take() {
            let start = std::time::Instant::now();
            self.system = Some(match Rc::try_unwrap(job) {
                Ok(cell) => cell.into_inner().acquire(true),
                Err(shared) => shared.borrow_mut().acquire(false),
            });
            self.wait += start.elapsed();
        }
        let system = self.system.get_or_insert_with(FontSystem::new);
        use unicode_segmentation::UnicodeSegmentation;
        let scaled;
        let runs = if scale != 1. && !runs.is_empty() {
            scaled = runs
                .iter()
                .cloned()
                .map(|mut r| {
                    r.size *= scale;
                    r
                })
                .collect::<Vec<_>>();
            scaled.as_slice()
        } else {
            runs
        };
        let mut build = |value: &str| {
            if let Some(w) = &mut self.measure_work {
                w.shapes += 1;
            }
            system.shape_content(
                typography.as_deref(),
                value,
                size,
                weight,
                style,
                width,
                (bidi_grid != BidiGrid::Logical).then_some(runs),
                scale,
            )
        };
        let line = if style.ellipsis {
            text.lines().next().unwrap_or("")
        } else {
            text
        };
        let mut buffer = build(line);
        if let Some(limit) = width.filter(|_| style.ellipsis) {
            let fits = |b: &Buffer| b.layout_runs().all(|r| r.line_w <= limit);
            if !fits(&buffer) {
                let ends: Vec<_> = line.grapheme_indices(true).map(|(i, _)| i).collect();
                let candidate = |i: usize| format!("{}…", &line[..i]);
                let count = ends.partition_point(|&i| fits(&build(&candidate(i))));
                buffer = if count == 0 {
                    build("")
                } else {
                    build(&candidate(ends[count - 1]))
                };
            }
        }
        if bidi_grid == BidiGrid::Device {
            for line in &mut buffer.lines {
                line.align_directional_runs();
            }
        }
        let buffer = Rc::new(buffer);
        if runs.is_empty() && text.len() <= 256 {
            if self.shapes.len() == 32 {
                self.shapes.pop_front();
            }
            self.shapes.push_back(Shaped {
                bidi_grid,
                scale,
                text: text.to_owned(),
                size,
                weight,
                buffer: Rc::clone(&buffer),
                typography: typography.clone(),
                style: style.clone(),
                width,
            });
        }
        buffer
    }
    // A max-content box must enclose the shaped advance. Use the next
    // 1/64 logical pixel, leaving glyph positions and metrics untouched.
    fn intrinsic_width(advance: f32) -> f32 {
        (advance * 64.).ceil() / 64.
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn leaf_metrics(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[TextRun],
    ) -> LeafMetrics {
        use std::hash::{Hash, Hasher};
        const CAPACITY: usize = 1024;
        // Neither the advance nor the vertical metrics of unwrapped,
        // untruncated text depend on horizontal alignment space.
        let width = width.filter(|_| style.wrap || style.ellipsis);
        let cacheable = runs.is_empty()
            && text.len() <= 128
            && style.families.len() <= 16
            && style
                .families
                .iter()
                .map(|s| s.len() + std::mem::size_of::<String>())
                .sum::<usize>()
                <= 512;
        let key = if cacheable {
            let mut h = std::hash::DefaultHasher::new();
            (
                text,
                size.to_bits(),
                weight,
                width.map(f32::to_bits),
                &style.families,
                style.line_height.map(f32::to_bits),
                style.align as u8,
                style.wrap,
                style.ellipsis,
            )
                .hash(&mut h);
            if let Some(t) = typography {
                t.language.as_ref().map(|v| v.as_str()).hash(&mut h);
                t.paragraph.is_some().hash(&mut h);
                let p = t.paragraph.unwrap_or_default();
                (
                    p.word_spacing.to_bits(),
                    p.word_break as u8,
                    p.overflow_wrap as u8,
                    p.line_break as u8,
                )
                    .hash(&mut h);
                t.underline.map(f32::to_bits).hash(&mut h);
                t.tab
                    .map(|v| match v {
                        TabSize::Spaces(x) => (0, x.to_bits()),
                        TabSize::Length(x) => (1, x.to_bits()),
                    })
                    .hash(&mut h);
                t.letter_spacing.to_bits().hash(&mut h);
                t.features.hash(&mut h);
                for (tag, value) in &t.variations {
                    (tag, value.to_bits()).hash(&mut h);
                }
            }
            let key = h.finish();
            if let Some(hit) = self.metrics.get(&key)
                && hit.text.as_ref() == text
                && hit.size == size
                && hit.weight == weight
                && hit.width == width
                && hit.typography == *typography
                && hit.style == *style
            {
                if let Some(w) = &mut self.measure_work {
                    w.hits += 1;
                }
                return hit.result;
            }
            Some(key)
        } else {
            None
        };
        if let Some(w) = &mut self.measure_work {
            if cacheable {
                w.misses += 1;
            } else {
                w.bypasses += 1;
            }
        }
        let buffer = self.styled_runs(typography, text, size, weight, style, width, runs, 1.);
        let mut m = Size::<f32>::ZERO;
        for line in buffer.layout_runs() {
            m.width = m.width.max(line.line_w);
            m.height += line.line_height;
        }
        m.width = Self::intrinsic_width(m.width);
        m.height = m.height.ceil();
        let mut first = None;
        let mut last = None;
        for run in aligned_runs(&buffer, 1.) {
            first.get_or_insert(run.line_y);
            last = Some(run.line_y);
        }
        let result = LeafMetrics {
            size: m,
            first,
            last,
        };
        if let Some(key) = key {
            if self.metrics.len() == CAPACITY {
                if let Some(w) = &mut self.measure_work {
                    w.evictions += 1;
                }
                self.metrics.remove(&self.metric_order.pop_front().unwrap());
            }
            if self
                .metrics
                .insert(
                    key,
                    MetricEntry {
                        text: text.into(),
                        size,
                        weight,
                        typography: typography.clone(),
                        style: style.clone(),
                        width,
                        result,
                    },
                )
                .is_none()
            {
                self.metric_order.push_back(key);
            }
        }
        result
    }
    pub(super) fn measure(&mut self, v: &Visual) -> Size<f32> {
        match v {
            Visual::Text(text, size, w, _) => {
                self.leaf_metrics(&None, text, *size, *w, &TextStyle::default(), None, &[])
                    .size
            }
            Visual::Picture(image) => {
                let [width, height] = image.intrinsic_size();
                Size { width, height }
            }
            _ => Size::ZERO,
        }
    }
    fn raster(
        &mut self,
        node: &Node,
        width: u32,
        height: u32,
        scale: f32,
        accent: u32,
    ) -> Result<Pixmap, Error> {
        if u64::from(width) * u64::from(height) > 32_000_000 {
            return Err(Error::Surface);
        }
        let v = if node.has_editor() && matches!(node.visual, Visual::Panel(..)) {
            &Visual::Empty
        } else {
            &node.visual
        };
        let mut layer = Pixmap::new(width, height).ok_or(Error::Surface)?;
        let rgb = |ink: &Ink| {
            let c = match ink {
                Ink::Rgb(c) => *c,
                Ink::Rgba(c) => c >> 8,
                Ink::Accent => accent,
            };
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        };
        let w = width as f32;
        let h = height as f32;
        match v {
            Visual::Vector(vector) if node.vector_fringe().is_some() => vector.paint_at(
                &mut layer,
                Matrix::from_scale(scale, scale).post_translate(1., 1.),
                accent,
            ),
            Visual::Vector(vector) => vector.paint(&mut layer, scale, accent),
            Visual::Empty => {}
            Visual::Panel(ink, r) => {
                let [red, green, blue] = rgb(ink);
                let mut p = sk::Paint::default();
                p.set_color_rgba8(red, green, blue, alpha(*ink));
                let r = (r * scale).min(w / 2.).min(h / 2.);
                let mut path = sk::PathBuilder::new();
                path.move_to(r, 0.);
                path.line_to(w - r, 0.);
                let k = r * 0.447715;
                path.cubic_to(w - k, 0., w, k, w, r);
                path.line_to(w, h - r);
                path.cubic_to(w, h - k, w - k, h, w - r, h);
                path.line_to(r, h);
                path.cubic_to(k, h, 0., h - k, 0., h - r);
                path.line_to(0., r);
                path.cubic_to(0., k, k, 0., r, 0.);
                path.close();
                layer.fill_path(
                    &path.finish().ok_or(Error::Surface)?,
                    &p,
                    sk::FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            Visual::Text(_, _, _, ink) => {
                let [left, top, _] = node.text_insets.map(|v| (v * scale).round());
                if let Some((image, [w, h])) = node.prefix.as_deref() {
                    draw_prefix(&mut layer, image, [*w, *h], scale, left, top);
                }
                let limit = node.label_width(scale);
                let buffer = node.label_buffer(self, scale, limit);
                let mut p = sk::Paint {
                    anti_alias: false,
                    ..Default::default()
                };
                if let Some(range) = &node.selected_text {
                    let [r, g, b] = rgb(&Ink::Accent);
                    p.set_color_rgba8(r, g, b, 88);
                    for line in &buffer.lines {
                        let base = node.source_line_start(line.line_i);
                        let (x, y) = node.text_origin(line.line_i, scale, line.line_top);
                        for c in &line.clusters {
                            if c.start + base < range.end
                                && c.end + base > range.start
                                && let Some(rect) = sk::Rect::from_xywh(
                                    left + x + c.x,
                                    top + y,
                                    c.w,
                                    line.line_height,
                                )
                            {
                                layer.fill_rect(rect, &p, Transform::identity(), None);
                            }
                        }
                    }
                }
                let background = node
                    .text_shadows
                    .as_ref()
                    .map(|_| std::mem::replace(&mut layer, Pixmap::new(width, height).unwrap()));
                draw_aligned(
                    None,
                    &buffer,
                    |line, y| node.text_origin(line, scale, y),
                    scale,
                    self.system.as_mut().unwrap(),
                    &mut self.cache,
                    |_, _, _, span| {
                        let ink = span.unwrap_or(*ink);
                        let [r, g, b] = rgb(&ink);
                        Color::rgba(r, g, b, alpha(ink))
                    },
                    |x, y, w, h, c| {
                        let (x, y) = (x + left as i32, y + top as i32);
                        // Swash usually emits one coverage pixel at a time. Avoid
                        // constructing a fill pipeline unless glyphs overlap.
                        if w == 1 && h == 1 && (x as u32) < width && (y as u32) < height {
                            let dst =
                                &mut layer.pixels_mut()[y as usize * width as usize + x as usize];
                            if dst.alpha() == 0 || c.a() == 255 {
                                *dst = sk::ColorU8::from_rgba(c.r(), c.g(), c.b(), c.a())
                                    .premultiply();
                                return;
                            }
                        }
                        p.set_color_rgba8(c.r(), c.g(), c.b(), c.a());
                        if let Some(rect) =
                            sk::Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)
                        {
                            layer.fill_rect(rect, &p, Transform::identity(), None);
                        }
                    },
                );
                if let Some(mut dst) = background {
                    // shadow_only overwrites every pixel. Share one scratch image
                    // across the stack and keep the original glyph coverage intact.
                    let mut mask = Pixmap::new(width, height).ok_or(Error::Surface)?;
                    for shadow in node.text_shadows.iter().flat_map(|v| v.iter()).rev() {
                        primitives::effects::shadow_only(
                            &mut mask,
                            &layer,
                            [shadow.x, shadow.y],
                            shadow.blur,
                            shadow.color,
                            scale,
                            accent,
                        );
                        dst.draw_pixmap(
                            0,
                            0,
                            mask.as_ref(),
                            &Default::default(),
                            Matrix::identity(),
                            None,
                        );
                    }
                    dst.draw_pixmap(
                        0,
                        0,
                        layer.as_ref(),
                        &Default::default(),
                        Matrix::identity(),
                        None,
                    );
                    layer = dst;
                }
            }
            Visual::Picture(image) => {
                let [edges, insets] = node.image_box.as_deref().copied().unwrap_or_default();
                let [left, top, right, bottom] = insets.map(|x| (x * scale).round());
                let (cw, ch) = (w - left - right, h - top - bottom);
                let draw = |surface: &mut Pixmap| {
                    let natural = if node.surface_base.is_some() {
                        node.surface_size.unwrap_or_else(|| image.intrinsic_size())
                    } else {
                        image.intrinsic_size()
                    };
                    let transform = node
                        .fit
                        .mapping(cw, ch, natural, scale, node.image_position);
                    // Snap fitted image edges in logical space before raster scaling.
                    // Preserve the constrained axis and subpixel strips that would collapse.
                    let mut transform = transform;
                    if node.surface_base.is_some() {
                        let [iw, ih] = image.intrinsic_size();
                        transform.sx *= natural[0] / iw;
                        transform.sy *= natural[1] / ih;
                    } else if matches!(node.fit, ImageFit::Contain | ImageFit::ScaleDown) {
                        let snap =
                            |origin: &mut f32, factor: &mut f32, pixels: f32, extent: f32| {
                                let size = pixels * *factor;
                                if size < extent - f32::EPSILON * extent {
                                    let start = (*origin / scale).round() * scale;
                                    let end = ((*origin + size) / scale).round() * scale;
                                    if end > start {
                                        *origin = start;
                                        *factor = (end - start) / pixels;
                                    }
                                }
                            };
                        snap(&mut transform.tx, &mut transform.sx, natural[0], cw);
                        snap(&mut transform.ty, &mut transform.sy, natural[1], ch);
                    }
                    match image.0.as_ref() {
                        Source::Bitmap(p)
                            if transform.is_identity()
                                && node.surface_base.is_none()
                                && node.image_background.is_none()
                                && p.width() == surface.width()
                                && p.height() == surface.height() =>
                        {
                            surface.data_mut().copy_from_slice(p.data());
                        }
                        Source::Bitmap(p)
                            if node.surface_base.is_none()
                                && transform.sx >= 1.
                                && transform.sy >= 1.
                                && (transform.sx > 1. || transform.sy > 1.) =>
                        {
                            primitives::images::enlarge_bitmap(p.as_ref(), transform, surface);
                        }
                        Source::Bitmap(p) => surface.draw_pixmap(
                            0,
                            0,
                            p.as_ref(),
                            &sk::PixmapPaint {
                                quality: sk::FilterQuality::Bicubic,
                                ..Default::default()
                            },
                            transform,
                            None,
                        ),
                        #[cfg(feature = "svg")]
                        Source::Vector(_, viewport, _) => {
                            if node.fit == ImageFit::Stretch
                                && let Some(viewport) = viewport
                            {
                                transform = viewport.mapping(natural, [cw, ch]);
                            }
                            if node.fit == ImageFit::Cover && node.surface_base.is_none() {
                                let crop = |pos: &mut f32, k: &mut f32, n: f32, extent: f32| {
                                    let span = *k * n / scale;
                                    let start = *pos / scale;
                                    let width = (start + span).round() - start.round();
                                    if span > extent / scale && width > 0. {
                                        // Map the crop origin through the rounded SVG viewport,
                                        // then rasterize between the snapped destination edges.
                                        *pos = start.round() * scale
                                            + *pos * (1. - span.round() / span);
                                        *k = width * scale / n;
                                    }
                                };
                                crop(&mut transform.tx, &mut transform.sx, natural[0], cw);
                                crop(&mut transform.ty, &mut transform.sy, natural[1], ch);
                            }
                            primitives::images::draw_svg(image, transform, surface)
                        }
                    }
                };
                let colors = node
                    .border_colors
                    .or(node.decoration.border.map(|ink| [ink; 4]));
                let background = node
                    .image_background
                    .or(match node.surface_base.as_deref() {
                        Some(Visual::Panel(ink, _)) => Some(*ink),
                        _ => None,
                    });
                if let Some(ink) = background {
                    let [r, g, b] = rgb(&ink);
                    layer.fill(sk::Color::from_rgba8(r, g, b, alpha(ink)));
                }
                if cw > 0. && ch > 0. {
                    if cw == w && ch == h && background.is_none() {
                        draw(&mut layer);
                    } else {
                        let mut content =
                            Pixmap::new(cw as u32, ch as u32).ok_or(Error::Surface)?;
                        draw(&mut content);
                        layer.draw_pixmap(
                            left as i32,
                            top as i32,
                            content.as_ref(),
                            &sk::PixmapPaint::default(),
                            Transform::identity(),
                            None,
                        );
                    }
                }
                if let Some(colors) = colors {
                    let widths = edges.map(|v| v * scale);
                    let [l, t, r, b] = widths;
                    let rect =
                        Rect::new(0, 0, width as i32, height as i32).ok_or(Error::Surface)?;
                    let (start, end) = (
                        (l.round() as u32).min(width),
                        width.saturating_sub(r.round() as u32),
                    );
                    for (row, pixels) in layer
                        .pixels_mut()
                        .chunks_exact_mut(width as usize)
                        .enumerate()
                    {
                        let y = row as f32 + 0.5;
                        let left_end = if y < t || y >= h - b { width } else { start };
                        for col in (0..left_end).chain(end.max(left_end)..width) {
                            let ink = border_ink(
                                colors,
                                rect,
                                widths,
                                sk::Point::from_xy(col as f32 + 0.5, y),
                                accent,
                                false,
                            );
                            let [r, g, b] = rgb(&ink);
                            let src = sk::ColorU8::from_rgba(r, g, b, alpha(ink)).premultiply();
                            let dst = &mut pixels[col as usize];
                            let over = |s: u8, d: u8| {
                                s + ((u16::from(d) * u16::from(255 - src.alpha()) + 127) / 255)
                                    as u8
                            };
                            *dst = sk::PremultipliedColorU8::from_rgba(
                                over(src.red(), dst.red()),
                                over(src.green(), dst.green()),
                                over(src.blue(), dst.blue()),
                                over(src.alpha(), dst.alpha()),
                            )
                            .unwrap();
                        }
                    }
                }
            }
        }
        Ok(layer)
    }
}
impl Scene {
    /// Start discovery while the native host is opening. Empty windows stay lazy.
    #[cfg(feature = "window")]
    pub(crate) fn warm_fonts(&mut self) {
        if self.fonts.system.is_none()
            && self.fonts.pending.is_none()
            && self
                .nodes
                .values()
                .any(|n| matches!(&n.visual, Visual::Text(s,..) if !s.is_empty()) || n.has_editor())
        {
            std::thread_local! {
                static ACTIVE:std::cell::RefCell<std::rc::Weak<std::cell::RefCell<Discovery>>>=const {std::cell::RefCell::new(std::rc::Weak::new())};
            }
            self.fonts.pending = Some(ACTIVE.with(|slot| {
                if let Some(existing) = slot.borrow().upgrade() {
                    return existing;
                }
                let task = std::thread::Builder::new()
                    .name("ruvis-fonts".into())
                    .spawn(FontSystem::new)
                    .ok();
                let pool = Rc::new(std::cell::RefCell::new(Discovery { task, seed: None }));
                *slot.borrow_mut() = Rc::downgrade(&pool);
                pool
            }));
        }
    }
    /// Byte limit for retired plain label rasters. Zero disables recycling.
    /// Only the Windows software LCD path retains these rasters.
    pub fn set_label_reuse_budget(&mut self, bytes: usize) {
        #[cfg(windows)]
        {
            self.fonts.lcd.budget = Some(bytes);
            self.fonts.lcd.trim(bytes);
        }
        #[cfg(not(windows))]
        let _ = bytes;
    }
    /// Estimated retained label payload including keys, excluding allocator overhead.
    pub fn recycled_label_bytes(&self) -> usize {
        #[cfg(windows)]
        return self.fonts.lcd.retained;
        #[cfg(not(windows))]
        0
    }
    /// Discard derived scene rasters, text metrics and glyph caches on memory pressure.
    /// Registered fonts, live images and GPU device resources are unaffected.
    pub fn trim_window_caches(&mut self) {
        // Only derived data owned by this scene. Other windows may still
        // need shared image sources, font registrations and device objects.
        self.software.discard();
        #[cfg(all(windows, feature = "skia-renderer"))]
        {
            self.retained = Default::default();
            self.invalidate_layers();
        }
        for n in self.nodes.values_mut() {
            n.clear_layer();
        }
        self.clear_text_entries();
    }
    pub(super) fn text_entries(&self) -> usize {
        let (layouts, glyphs) = self.text_cache_entries();
        #[cfg(windows)]
        let layouts = layouts + self.fonts.lcd.extra_entries();
        layouts + glyphs + self.fonts.metrics.len()
    }
    pub(super) fn trim_text_entries(&mut self, limit: usize) {
        if self.text_entries() > limit {
            self.clear_text_entries()
        }
    }
    fn clear_text_entries(&mut self) {
        #[cfg(feature = "large-editor")]
        for n in self.nodes.values_mut() {
            if let Some(rows) = n.editor.as_mut().and_then(|e| e.window.as_mut()) {
                rows.wraps = WrapIndex::default();
            }
        }
        #[cfg(all(windows, feature = "skia-glyphs"))]
        self.fonts.sk_faces.clear();
        self.fonts.cache = GlyphCache::new();
        self.fonts.shapes = Default::default();
        self.fonts.metrics = Default::default();
        self.fonts.metric_order = Default::default();
        #[cfg(windows)]
        {
            let budget = self.fonts.lcd.budget;
            self.fonts.lcd = Default::default();
            self.fonts.lcd.budget = budget;
        }
    }
    /// Count of cached short text layouts and glyph images.
    pub fn text_cache_entries(&self) -> (usize, usize) {
        let count = self.fonts.cache.image_cache.len();
        #[cfg(windows)]
        let count = count + self.fonts.lcd.len();
        (self.fonts.shapes.len(), count)
    }
    #[cfg(windows)]
    fn overlap_text(&self, next: &mut std::collections::HashSet<Handle>) {
        if self.compositing_hints.is_empty() {
            return;
        }
        // A promoted transform separates subsequent positioned paint from normal flow.
        let mut promoted = None;
        let mut lower = None;
        let mut skip = 0;
        for (i, d) in self.list.iter().enumerate() {
            if i < skip {
                continue;
            }
            let n = &self.nodes[&d.node.1];
            if self.compositing_hints.contains(&d.node) {
                if n.visible_axes == [true; 2]
                    && let Some(p) = self.layout.parent(d.node.1)
                    && self.nodes[&p].positioned_paint
                    && !self.nodes[&p].transformed
                    && self.nodes[&p].visible_axes == [true; 2]
                    && !self.nodes[&p].clip_children
                {
                    promoted = Some(p);
                }
                lower = None;
                skip = n.end;
                continue;
            }
            // An intervening stacking context cannot be skipped when combining chunks.
            if lower.is_some()
                && (n.transformed
                    || n.opacity != 1.
                    || n.z_index < 0
                    || (n.positioned_paint && n.z_index == 0))
            {
                lower = None;
            }
            if promoted.is_none()
                || !matches!(n.visual, Visual::Panel(..))
                || n.transformed
                || n.opacity != 1.
            {
                continue;
            }
            let Some(t) = self.list.get(i + 1).filter(|t| {
                n.end == i + 2
                    && !self.nodes[&t.node.1].transformed
                    && matches!(self.nodes[&t.node.1].visual, Visual::Text(..))
            }) else {
                continue;
            };
            if n.positioned_paint && n.z_index == 0 {
                lower = Some((n.layout_bounds, t.node));
            }
            if n.z_index > 0
                && let Some((a, h)) = lower.take()
            {
                // Stay within one branch next to the higher stacking layer.
                let Some(root) = self.layout.parent(d.node.1) else {
                    continue;
                };
                let branch = |mut k| loop {
                    let parent = self.layout.parent(k)?;
                    if parent == root {
                        break Some(k);
                    }
                    let ancestor = &self.nodes[&parent];
                    if ancestor.clip_children
                        || ancestor.z_index != 0
                        || ancestor.opacity != 1.
                        || ancestor.visible_axes != [true; 2]
                        || ancestor.transformed
                    {
                        break None;
                    }
                    k = parent;
                };
                let Some(anchor) = promoted.and_then(branch) else {
                    continue;
                };
                if self.nodes[&anchor].end > i
                    || self.layout.parent(h.1).and_then(branch) != Some(anchor)
                {
                    continue;
                }
                let pad = n
                    .outer_outline
                    .map_or(0., |(w, _)| (w + n.outline_offset).max(0.));
                let [x, y, w, height] = n.layout_bounds;
                let b = [x - pad, y - pad, w + 2. * pad, height + 2. * pad];
                let span = |j: usize| (a[j] + a[j + 2]).max(b[j] + b[j + 2]) - a[j].min(b[j]);
                // Logical area includes outline ink. Below 1.5x lower text keeps LCD.
                let waste = span(0) * span(1) - a[2] * a[3] - b[2] * b[3];
                if waste > 0. && waste <= 10000. * self.scale * self.scale {
                    if self.scale >= 1.5 {
                        next.insert(h);
                    }
                    next.insert(t.node);
                }
            }
        }
    }

    // A separately animated transform can move across later positioned
    // siblings. A clipped ancestor bounds that motion. Ordinary in-flow
    // text in the originating group remains on its original backing.
    #[cfg(windows)]
    pub(super) fn refresh_positioned_text(&mut self) {
        use std::collections::HashSet;
        let mut sources = HashMap::new();
        for h in self.motions.active_transforms() {
            let Some(n) = self.nodes.get(&h.1) else {
                continue;
            };
            if n.draw.is_none() {
                continue;
            }
            let mut id = Some(h.1);
            while let Some(k) = id {
                let node = &self.nodes[&k];
                if k != h.1 && node.visible_axes == [false; 2] {
                    break;
                }
                if node.positioned_paint {
                    sources
                        .entry(k)
                        .and_modify(|end: &mut usize| *end = (*end).min(n.end))
                        .or_insert(n.end);
                }
                id = self.layout.parent(k);
            }
        }
        let mut promoted = HashSet::new();
        // Even an invisible native control contributes focus ink to the
        // composited layer bounds. Keep hit testing and layout unchanged.
        if !self.compositing_hints.is_empty()
            && let Some(h) = self.focused()
            && self.native_focus(h)
            && self.nodes[&h.1].opacity == 0.
            && let Some(clip) = self.nodes[&h.1].shadow_clip
            && !self.nodes[&h.1].transformed
            && let Some(outline) = self.outer_outline(h, clip)
            && let [l, t, r, b] = outline.edges
            && let Some(ink) = Rect::new(
                l.floor() as i32,
                t.floor() as i32,
                r.ceil() as i32,
                b.ceil() as i32,
            )
            .and_then(|rect| rect.intersection(clip))
        {
            let mut ancestor = self.layout.parent(h.1);
            while let Some(id) = ancestor {
                let layer = &self.nodes[&id];
                if self.compositing_hints.contains(&Handle(self.id, id))
                    && let Some(draw) = layer.draw
                {
                    let overflow = draw.bounds.bounding_box(ink);
                    if overflow != draw.bounds {
                        for d in self.list.iter().skip(layer.end) {
                            if self.nodes[&d.node.1].positioned_paint
                                && d.clip.intersection(overflow).is_some()
                                && d.clip.intersection(draw.bounds).is_none()
                            {
                                promoted.insert(d.node);
                            }
                        }
                    }
                    break;
                }
                ancestor = self.layout.parent(id);
            }
        }
        // An in-flow editor paints its caret before positioned descendants.
        // A later overlapping outline joins these chunks on a transparent layer,
        // including positioned descendants of earlier static siblings.
        #[cfg(feature = "text-input")]
        if let Some((end, bounds)) = self.overlay_start
            && let Some(editor) = self.focused()
        {
            let mut key = Some(editor.1);
            while let Some(id) = key {
                let ancestor = &self.nodes[&id];
                if ancestor.end == end
                    && ancestor.outer_outline.is_some()
                    && let Some(prefix) = self.list.get(..end)
                {
                    for cmd in prefix.iter().rev() {
                        if cmd.node.1 == id {
                            break;
                        }
                        let child = &self.nodes[&cmd.node.1];
                        if child.positioned_paint
                            && child.z_index >= 0
                            && cmd.bounds.intersection(bounds).is_some()
                            && self.popup_contains(Handle(self.id, id), cmd.node)
                        {
                            promoted.insert(cmd.node);
                        }
                    }
                    break;
                }
                if ancestor.positioned_paint {
                    break;
                }
                key = self.layout.parent(id);
            }
        }
        // An anchored surface overlapping a composited caret foreground
        // is painted onto a transparent layer even without will-change.
        #[cfg(feature = "text-input")]
        if let Some((start, bounds)) = self.overlay_start
            && !self.popup.is_empty()
        {
            for d in self.list.iter().skip(start) {
                let n = &self.nodes[&d.node.1];
                if !n.shadows().is_empty()
                    && n.shadow_clip
                        .is_some_and(|r| r.intersection(bounds).is_some())
                    && self
                        .popup
                        .iter()
                        .any(|p| !p.modal && self.popup_contains(p.root, d.node))
                {
                    promoted.insert(d.node);
                }
            }
        }
        #[cfg(feature = "text-input")]
        let caret_labels = self.overlay_labels.as_slice();
        #[cfg(not(feature = "text-input"))]
        let caret_labels: &[Handle] = &[];
        if caret_labels.is_empty()
            && sources.is_empty()
            && self.foreground_text.is_empty()
            && self.compositing_hints.is_empty()
            && promoted.is_empty()
        {
            return;
        }
        let mut next = HashSet::new();
        let mut backed = HashSet::new();
        if !self.compositing_hints.is_empty() || !promoted.is_empty() {
            // At LCD-preferred scales a vector viewport splits the paint
            // stream. Later opaque positioned backings can rasterize text
            // independently. An overlapping foreground joins its backing.
            // A positioned overlay can own a translated surface. A bare
            // compositing hint on an in-flow box is not such a surface.
            let anchored: HashSet<_> = self
                .compositing_hints
                .iter()
                .filter(|&&h| {
                    self.popup
                        .iter()
                        .any(|p| !p.modal && self.popup_contains(p.root, h))
                })
                .map(|h| h.1)
                .collect();
            let split = self.scale < 1.5;
            let collect = split || !anchored.is_empty();
            #[derive(Default)]
            struct Backing {
                labels: Vec<Handle>,
                leading: bool,
                vector: Option<Rect>,
                overlap: bool,
                complex: bool,
                glyph_run: Option<Handle>,
                prefix: Option<Rect>,
                suffix: bool,
                ink: Option<Rect>,
                unproven: bool,
            }
            struct PositionedRow {
                area: u64,
                subsequence: bool,
                leading: bool,
                trailing: bool,
            }
            let viewport = |visual: &Visual| match visual {
                Visual::Vector(_) => true,
                #[cfg(feature = "svg")]
                Visual::Picture(image) => matches!(image.0.as_ref(), Source::Vector(..)),
                _ => false,
            };
            let opaque_insets = |node: &Node, radius: f32, edges| {
                let radii = if node.decoration.radii == [0.; 4] {
                    [radius; 4]
                } else {
                    node.decoration.radii
                };
                let [a, b, c, d] = normalize_corners(edges, radii.map(|v| v * self.scale));
                [a.max(d), a.max(b), b.max(c), c.max(d)]
                    .map(|r| r * (1. - std::f32::consts::FRAC_1_SQRT_2))
            };
            // A shared fractional translation rounds both draw bounds outward.
            // Touching boxes then overlap by one pixel in the damage grid but
            // remain disjoint on the layer. Never compare different grids.
            let proof_bounds = |surface: &Node, item: &Node| {
                let draw = item.draw?;
                if surface.opacity < 1. && surface.world.is_translate() {
                    if item.world != surface.world {
                        return None;
                    }
                    item.local
                } else {
                    Some(draw.bounds)
                }
            };
            // Preserve a leading opaque text backing when the rest of a
            // promoted surface splits into transparent sibling foreground.
            let mut first_ink = HashMap::new();
            let mut trailing_rows = HashSet::new();
            let mut mixed_streams = HashSet::new();
            let mut streams: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
            let mut backings: HashMap<NodeId, Backing> = HashMap::new();
            for cmd in &self.list {
                let n = &self.nodes[&cmd.node.1];
                let text = matches!(n.visual, Visual::Text(..)) || n.has_editor();
                // Empty labels can still own a positioned border or an
                // inline box. Keep them in the legacy stream, but only
                // actual text participates in subsequence opacity proofs.
                let empty = matches!(&n.visual, Visual::Text(t, ..) if t.is_empty())
                    && !n.has_editor()
                    && n.prefix.is_none()
                    && n.flow.is_none()
                    && n.inline_flow.is_none()
                    && n.runs.iter().all(|run| run.text.is_empty())
                    && !self.formatting.lines.contains_key(&cmd.node.1);
                let vector = viewport(&n.visual);
                if !text && !(collect && (vector || n.positioned_paint)) {
                    continue;
                }
                let mut key = Some(cmd.node.1);
                let mut backing = None;
                let mut solid = None;
                let mut positioned_row = None;
                let mut positioned_backing = false;
                let mut isolated = false;
                while let Some(id) = key {
                    let part = &self.nodes[&id];
                    let handle = Handle(self.id, id);
                    isolated |= part.radial_mask.is_some()
                        || self.effects.contains_key(&handle)
                        || self.polygons.contains_key(&handle)
                        || part.world.sx != 1.
                        || part.world.sy != 1.
                        || part.world.kx != 0.
                        || part.world.ky != 0.;
                    // Descendant opacity breaks the backing proof. The surface's
                    // own animated alpha is applied after its children are painted.
                    let content_isolated = isolated;
                    isolated |= part.opacity != 1.;
                    if self.compositing_hints.contains(&Handle(self.id, id))
                        || promoted.contains(&Handle(self.id, id))
                    {
                        // A scrolling hint can supply its own opaque text backing.
                        // A configured but empty scroll range cannot split the layer.
                        let owner = Handle(self.id, id);
                        let panel = &self.nodes[&id];
                        // A positioned paint chunk may retain a local opaque text backing.
                        if split
                            && text
                            && !isolated
                            && positioned_backing
                            // An outer shadow extending the layer beyond its opaque backing
                            // requires grayscale text on the translucent surface.
                            // Determine layer opacity before viewport clipping.
                            // shadow_clip only describes visible damage.
                            && !panel.local.is_some_and(|bounds| {
                                panel.shadows().iter().any(|sh| {
                                    alpha(sh.color) != 0 && sh.bounds(bounds, self.scale)
                                        .is_some_and(|outer| outer.intersection(bounds) != Some(outer))
                                })
                            })
                            && !promoted.contains(&owner)
                        {
                            break;
                        }
                        // A single opaque descendant spanning the clipped layer supplies
                        // a backing even when its own container is transparent.
                        if text
                            && !isolated
                            && !promoted.contains(&owner)
                            // The root always fills the viewport. A matching descendant
                            // rectangle alone does not establish an isolated clip there.
                            && (id != self.root || panel.clip_children)
                            && panel.visible_axes == [false; 2]
                            && solid.is_some()
                            && solid == panel.draw.map(|d| d.bounds)
                        {
                            break;
                        }
                        if id != cmd.node.1
                            && (self.scroll_range(owner).is_some_and(|(_, max)| max > 0.)
                                || self
                                    .horizontal_range(owner)
                                    .is_some_and(|(_, max)| max > 0.))
                            && matches!(panel.visual, Visual::Panel(ink, _) if alpha(ink) == 255)
                            && panel.opacity == 1.
                            && panel.gradient.is_none()
                            && panel.radial_mask.is_none()
                            && !self.effects.contains_key(&owner)
                        {
                            break;
                        }
                        if text {
                            // A transform isolates its own foreground. Earlier text on
                            // the same opaque backing stays in the base layer.
                            if backing
                                .and_then(|bg| sources.get(&bg))
                                .is_some_and(|&end| n.end < end)
                            {
                                backed.insert(cmd.node);
                            } else {
                                next.insert(cmd.node);
                            }
                        }
                        if split && promoted.contains(&owner) && ((text && !empty) || vector) {
                            let plain = text && !isolated && !n.has_editor();
                            let first = first_ink.entry(id).or_insert_with(|| {
                                let row = backing?;
                                (plain
                                    && positioned_row == Some(row)
                                    && solid.is_some()
                                    && solid == self.nodes[&row].draw.map(|d| d.bounds))
                                .then_some((row, cmd.node))
                            });
                            if let Some((row, _)) = *first
                                && plain
                                && backing.is_none()
                                && let Some(other) = positioned_row
                                && self.layout.parent(row) == self.layout.parent(other)
                                && let (Some(a), Some(b)) =
                                    (self.nodes[&row].draw, self.nodes[&other].draw)
                                && a.bounds.intersection(b.bounds).is_none()
                            {
                                trailing_rows.insert(id);
                            }
                        }
                        if (split || anchored.contains(&id))
                            && backing.is_none()
                            && ((text && !empty) || vector)
                        {
                            mixed_streams.insert(id);
                        }
                        if (split || anchored.contains(&id))
                            && let Some(bg) = backing
                        {
                            let chunk = backings.entry(bg).or_insert_with(|| {
                                streams.entry(id).or_default().push(bg);
                                Backing::default()
                            });
                            if text {
                                if !empty {
                                    chunk.complex |=
                                        isolated || n.has_editor() || chunk.glyph_run.is_some();
                                    if anchored.contains(&id) {
                                        // Several disjoint labels may share a single backing.
                                        // Reject an off-edge run, interleaved viewports,
                                        // or a second opaque source inside the row.
                                        let rect = self.nodes[&bg].draw.map(|d| d.bounds);
                                        let bounds = proof_bounds(panel, n);
                                        chunk.unproven |= content_isolated
                                            || bounds.is_none()
                                            || n.has_editor()
                                            || chunk.suffix
                                            || rect.is_none()
                                            || solid != rect;
                                        if let Some(bounds) = bounds {
                                            chunk.unproven |= chunk.ink.is_some_and(|ink| {
                                                ink.intersection(bounds).is_some()
                                            });
                                            chunk.ink = Some(
                                                chunk
                                                    .ink
                                                    .map_or(bounds, |r| r.bounding_box(bounds)),
                                            );
                                        }
                                    }
                                    chunk.glyph_run = Some(cmd.node);
                                }
                                chunk.labels.push(cmd.node);
                            }
                            if vector {
                                if chunk.glyph_run.is_none() {
                                    chunk.unproven |= chunk.prefix.replace(cmd.bounds).is_some();
                                } else {
                                    chunk.unproven |= chunk.suffix;
                                    chunk.suffix = true;
                                }
                                chunk.leading |= chunk.labels.is_empty();
                                chunk.vector = Some(cmd.bounds);
                            } else if n.positioned_paint
                                && bg != cmd.node.1
                                && !chunk.labels.is_empty()
                            {
                                let backing_rect = chunk
                                    .vector
                                    .or_else(|| self.nodes[&bg].draw.map(|d| d.bounds));
                                chunk.overlap |= backing_rect
                                    .is_some_and(|r| r.intersection(cmd.bounds).is_some());
                            }
                        }
                        break;
                    }
                    let parent = &self.nodes[&id];
                    if parent.positioned_paint {
                        positioned_row.get_or_insert(id);
                    }
                    positioned_backing |=
                        solid.is_some() && parent.positioned_paint && backing.is_none();
                    if text
                        && let Visual::Panel(ink, radius) = parent.visual
                        && alpha(ink) == 255
                        && parent.gradient.is_none()
                        && let Some(draw) = parent.draw
                        && {
                            // Use the inscribed opaque rectangle, reserving one logical
                            // pixel around text for raster overhang at curved corners.
                            let edges = draw.bounds.edges().map(|v| v as f32);
                            let [a, b, c, d] = opaque_insets(parent, radius, edges)
                                .map(|v| if v > 0. { v + self.scale } else { 0. });
                            let [l, t, r, bottom] = cmd.bounds.edges().map(|v| v as f32);
                            l >= edges[0] + a
                                && t >= edges[1] + b
                                && r <= edges[2] - c
                                && bottom <= edges[3] - d
                        }
                    {
                        solid = parent.draw.map(|d| d.bounds);
                    }

                    if (collect || !sources.is_empty())
                        && backing.is_none()
                        && parent.positioned_paint
                        && matches!(parent.visual,Visual::Panel(ink,_) if alpha(ink)==255)
                        && parent.opacity == 1.
                        && parent.gradient.is_none()
                    {
                        backing = Some(id);
                    }
                    key = self.layout.parent(id);
                }
            }
            for (&owner, stream) in &streams {
                if let [row] = stream.as_slice()
                    && trailing_rows.contains(&owner)
                    && let Some(Some((bg, label))) = first_ink.get(&owner)
                    && bg == row
                    && !backings[row].complex
                    && backings[row].vector.is_none()
                    && next.remove(label)
                    && !sources.is_empty()
                {
                    backed.insert(*label);
                }
                let mut vector_rows = stream
                    .iter()
                    .map(|k| &backings[k])
                    .filter(|row| row.vector.is_some());
                let vector_row = vector_rows.next();
                // The prefix separates the glyphs from their backing. The suffix
                // starts a new chunk which can independently retain LCD below
                // the high-density threshold. Neither split changes paint order.
                let split_around_text =
                    split && vector_row.is_some_and(|row| row.prefix.is_some() && row.suffix);
                let panel = &self.nodes[&owner];
                let translated = anchored.contains(&owner)
                    && !promoted.contains(&Handle(self.id, owner))
                    // Only retain LCD through animated group opacity for
                    // a translated surface with one uninterrupted text chunk.
                    && (panel.opacity == 1.
                        || (vector_row.is_none()
                            && panel.opacity > 0.
                            && panel.compositor_opacity
                            && panel.transformed
                            && panel.world.is_translate()
                            && self.motions.sampled_opacity(Handle(self.id, owner)).is_some()))
                    && vector_row.is_none_or(|row| row.prefix.is_none() || split_around_text)
                    && vector_rows.next().is_none()
                    && stream.iter().all(|k| {
                        let chunk = &backings[k];
                        !chunk.unproven
                            && chunk.ink.is_some_and(|ink| {
                                chunk.vector.is_none_or(|v| v.intersection(ink).is_none())
                                    && chunk.prefix.is_none_or(|v| v.intersection(ink).is_none())
                            })
                    });
                let split_vector = vector_row.filter(|_| split);
                if split_vector.is_none() && !translated {
                    continue;
                }
                // A promoted surface with a sequence of sibling backings
                // can retain opaque text chunks independently of the root.
                // Keep display-list order, including reversed flex order.
                let sibling_chunks = || -> Option<Vec<PositionedRow>> {
                    use taffy::TraversePartialTree;
                    if owner == self.root
                        || stream.len() < 2
                        || mixed_streams.contains(&owner)
                        || !self.compositing_hints.contains(&Handle(self.id, owner))
                    {
                        return None;
                    }
                    let mut parent = None;
                    let mut rows = Vec::with_capacity(stream.len());
                    let mut previous: Option<Rect> = None;
                    let mut pending = Vec::new();
                    for key in stream {
                        let chunk = &backings[key];
                        let row = &self.nodes[key];
                        let rect = proof_bounds(panel, row)?;
                        // A positioned backing and its vector viewport form
                        // two paint layers inside a positioned wrapper. Plain
                        // text siblings must still share a direct parent.
                        let (container, boundary) = if translated && chunk.vector.is_some() {
                            self.vector_backing_parent(*key, owner)?
                        } else {
                            (self.layout.parent(*key)?, false)
                        };
                        if *parent.get_or_insert(container) != container
                            || (chunk.complex && !translated)
                            || row.radial_mask.is_some()
                            || previous.is_some_and(|r| r.intersection(rect).is_some())
                        {
                            return None;
                        }
                        previous = Some(previous.map_or(rect, |r| r.bounding_box(rect)));
                        let label = proof_bounds(panel, &self.nodes[&chunk.glyph_run?.1])?;
                        if rect.intersection(label) != Some(label) {
                            return None;
                        }
                        // Subsequence boundaries depend on paint-layer
                        // descendants, even when they have no visible ink.
                        // A display:none subtree contributes no boxes.
                        let mut layers = 0;
                        let separate_ends =
                            translated && split_around_text && chunk.vector.is_some();
                        let mut vectors = 0;
                        pending.extend(self.layout.child_ids(*key));
                        while let Some(child) = pending.pop() {
                            if self.layout.style(child).ok()?.display == taffy::Display::None {
                                continue;
                            }
                            let item = self.nodes.get(&child)?;
                            let viewport = viewport(&item.visual);
                            if viewport && (!separate_ends || item.visible) {
                                vectors += 1;
                                if vectors > 1 + usize::from(separate_ends) {
                                    return None;
                                }
                            }
                            if viewport || item.positioned_paint {
                                layers += 1;
                            }
                            pending.extend(self.layout.child_ids(child));
                        }
                        let [l, t, r, b] = rect.edges();
                        let (mut width, mut height) = (r.abs_diff(l), b.abs_diff(t));
                        if vector_row.is_none() {
                            // Only prove an uninterrupted text chunk. Hidden viewports
                            // and extra paint layers can split it.
                            if vectors != 0 || layers >= 2 {
                                return None;
                            }
                            let Visual::Panel(_, radius) = row.visual else {
                                return None;
                            };
                            // Compare opaque areas in paint order. Round each curved
                            // corner inset inward in logical units before rasterization.
                            let [left, top, right, bottom] =
                                opaque_insets(row, radius, rect.edges().map(|v| v as f32))
                                    .map(|v| ((v / self.scale).ceil() * self.scale).ceil() as u32);
                            width = width.saturating_sub(left).saturating_sub(right);
                            height = height.saturating_sub(top).saturating_sub(bottom);
                        }
                        let area = u64::from(width) * u64::from(height);
                        rows.push(PositionedRow {
                            area,
                            subsequence: boundary || layers >= 2,
                            leading: chunk.prefix.is_some(),
                            trailing: chunk.suffix,
                        });
                    }
                    Some(rows)
                };
                if let Some(rows) = sibling_chunks() {
                    // One unbacked glyph run disables LCD for its entire
                    // chunk. Disjoint fills replace the known opaque rect
                    // only when strictly larger, with ties keeping the first.
                    let mut covered = Vec::new();
                    let mut resolve = |start: usize, end: usize| {
                        let mut largest = 0;
                        for row in &rows[start..end] {
                            if row.leading || row.area <= largest {
                                return;
                            }
                            largest = row.area;
                        }
                        covered.extend_from_slice(&stream[start..end]);
                    };
                    let mut start = 0;
                    let mut after_vector = false;
                    for (i, row) in rows.iter().enumerate() {
                        let cut = row.subsequence || after_vector;
                        after_vector = row.trailing;
                        if cut || row.leading {
                            resolve(start, i);
                            start = i;
                        }
                        if cut || row.trailing {
                            resolve(start, i + 1);
                            start = i + 1;
                        }
                    }
                    resolve(start, stream.len());
                    // At high density the compositor keeps one surface,
                    // so every text chunk must prove opaque coverage. At
                    // low density individually backed chunks can split.
                    if translated && (covered.len() == stream.len() || split_around_text) {
                        for key in &covered {
                            for label in &backings[key].labels {
                                if next.remove(label) && !sources.is_empty() {
                                    backed.insert(*label);
                                }
                            }
                        }
                        continue;
                    }
                    if split_vector.is_some() && !stream.iter().any(|k| backings[k].complex) {
                        for key in covered {
                            if let Some(label) = backings[&key].glyph_run
                                && next.remove(&label)
                                && !sources.is_empty()
                            {
                                backed.insert(label);
                            }
                        }
                        continue;
                    }
                }
                let Some(vector_row) = split_vector else {
                    continue;
                };
                // A vector before the first glyph separates it from its opaque
                // backing. Retain an already opaque leading run independently.
                // Adjacent, disjoint trailing viewports split the transparent
                // foreground into independent runs. Each run can retain its
                // positioned opaque backing on both sides of the split.
                let trailing = |k: &NodeId| {
                    let chunk = &backings[k];
                    chunk
                        .vector
                        .filter(|_| !chunk.leading && !chunk.labels.is_empty())
                };
                let mut independent = false;
                let mut opaque = vector_row.leading;
                let mut split_seen = false;
                let mut prior_text = false;
                let mut foreground = None;
                for (index, key) in stream.iter().enumerate() {
                    if let Some(current) = trailing(key)
                        && let Some(next) = stream.get(index + 1).and_then(trailing)
                        && current.intersection(next).is_none()
                    {
                        opaque = true;
                        independent = true;
                    }
                    let chunk = &backings[key];
                    split_seen |= chunk.vector.is_some();
                    let rect = self.nodes[key].draw.map(|d| d.bounds);
                    let area = rect.map_or(0, |r| {
                        let [x, y, right, bottom] = r.edges();
                        u64::from(right.abs_diff(x)) * u64::from(bottom.abs_diff(y))
                    });
                    // A split foreground retains its largest opaque rectangle.
                    // Equal areas keep the earlier backing. Only glyph boxes
                    // covered by the new winner can use subpixel coverage.
                    let replaces = chunk.leading && foreground.is_some_and(|old| area > old);
                    if chunk.leading {
                        opaque = false;
                    } else if chunk.overlap && split_seen {
                        opaque = true;
                        foreground = Some(0);
                    }
                    if opaque || replaces {
                        for label in &chunk.labels {
                            let covered = opaque
                                || self.nodes[&label.1].draw.is_some_and(|d| {
                                    rect.and_then(|r| r.intersection(d.bounds)) == Some(d.bounds)
                                });
                            if covered && next.remove(label) && !sources.is_empty() {
                                backed.insert(*label);
                            }
                        }
                    }
                    if independent && chunk.vector.is_none() && !chunk.labels.is_empty() {
                        // The first uninterrupted text backing after a split
                        // starts a new largest-opaque-rectangle comparison.
                        foreground.get_or_insert(area);
                    }
                    foreground = foreground.map(|old| area.max(old));
                    if chunk.vector.is_some() {
                        foreground = None;
                        // A trailing viewport ends a backed text run. A leading
                        // viewport leaves transparent foreground until an
                        // overlapping paint separates it from earlier text.
                        opaque = !chunk.leading || (chunk.overlap && prior_text) || independent;
                        if chunk.leading {
                            independent = false;
                        }
                    }
                    prior_text |= !chunk.labels.is_empty();
                }
            }
        }
        if !sources.is_empty() {
            let mut active = HashMap::new();
            for cmd in &self.list {
                let key = cmd.node.1;
                if sources.contains_key(&key)
                    && let Some(parent) = self.layout.parent(key)
                {
                    active.entry(parent).or_insert(key);
                }
                if active.is_empty()
                    || backed.contains(&cmd.node)
                    || !matches!(self.nodes[&key].visual, Visual::Text(..))
                {
                    continue;
                }
                let mut k = key;
                while let Some(parent) = self.layout.parent(k) {
                    let n = &self.nodes[&k];
                    if matches!(n.visual,Visual::Panel(ink,0.) if alpha(ink)==255)
                        && n.opacity == 1.
                        && n.gradient.is_none()
                        && n.decoration.radii == [0.; 4]
                        && n.draw
                            .is_some_and(|d| d.bounds.intersection(cmd.bounds) == Some(cmd.bounds))
                    {
                        break;
                    }
                    if n.positioned_paint && active.get(&parent).is_some_and(|first| *first != k) {
                        next.insert(cmd.node);
                        break;
                    }
                    k = parent;
                }
            }
        }
        self.overlap_text(&mut next);
        next.extend(caret_labels.iter().copied());
        for h in self.foreground_text.symmetric_difference(&next) {
            if let Some(n) = self.nodes.get_mut(&h.1) {
                n.gray_foreground = next.contains(h);
                if n.has_editor() {
                    n.clear_layer();
                }
                n.lcd_layer = None;
                if let Some(draw) = n.draw {
                    self.damage.invalidate(draw.clip);
                }
            }
        }
        self.foreground_text = next;
    }

    #[cfg(windows)]
    #[cfg(feature = "text-input")]
    pub(super) fn refresh_caret_overlay(&mut self, layout_changed: bool) {
        // A blinking caret is composited independently. An outline painted
        // over its subtree starts a transparent foreground paint group,
        // even when the outline ink itself has zero alpha.
        let start = self.focused().and_then(|h| {
            let e = self.editor(h)?;
            // Read-only fields still have a composited caret when their
            // selection is collapsed. Painting the caret ink is independent.
            if !e.selected().is_empty() {
                return None;
            }
            let clip = self.nodes[&h.1].draw?.clip;
            let mut id = Some(h.1);
            while let Some(k) = id {
                let n = &self.nodes[&k];
                if let Some((width, _)) = n.outer_outline
                    && let Some(draw) = n.draw
                    && draw.bounds.intersection(clip).is_some()
                {
                    let margin = ((width + n.outline_offset) * self.scale).ceil() as i32;
                    let [x, y, r, b] = draw.bounds.edges();
                    let bounds = Rect::new(
                        x.saturating_sub(margin),
                        y.saturating_sub(margin),
                        r.saturating_add(margin),
                        b.saturating_add(margin),
                    )?;
                    // A lost anchor or hint can shorten the list after collect.
                    // Treat a stale range as no foreground, including cache cleanup.
                    return (n.end <= self.list.len()).then_some((n.end, bounds));
                }
                id = self.layout.parent(k);
            }
            None
        });
        if self.overlay_start == start
            && (start.is_none() || (!layout_changed && self.damage.pending().is_none()))
        {
            return;
        }
        self.overlay_start = start;
        self.overlay_editors.clear();
        self.overlay_labels.clear();
        // Track the largest continuous opaque backing independently from
        // paint bounds. A smaller disjoint fill cannot extend that backing.
        struct Group {
            bounds: Rect,
            with_labels: Option<Rect>,
            opaque: f64,
            lcd: Option<bool>,
        }
        let mut groups = Vec::new();
        if let Some((_, bounds)) = start {
            groups.push(Group {
                bounds,
                with_labels: None,
                opaque: 0.,
                lcd: None,
            });
        }
        let area = |rect: Rect| {
            let [l, t, r, b] = rect.edges();
            (r as f64 - l as f64) * (b as f64 - t as f64)
        };
        // PendingLayer::CanMerge uses logical area and a DPR-squared
        // tolerance. The rectangles here are already in physical pixels.
        let budget = 10000. * f64::from(self.scale).powi(4);
        // WidgetBase::ComputeLCDTextPreference prefers compositing at high DPI.
        let prefer_lcd = self.scale < 1.5;
        // At high density the merged editors share one pending foreground.
        // An uncovered later run also disqualifies the earlier glyphs.
        let mut retain_lcd = !prefer_lcd;
        for (i, cmd) in self.list.iter().enumerate() {
            let n = &self.nodes[&cmd.node.1];
            let Some(e) = &n.editor else { continue };
            if start.is_some_and(|(s, _)| i >= s)
                && let Some(clip) = cmd.bounds.intersection(cmd.clip)
            {
                let parent = self
                    .layout
                    .parent(cmd.node.1)
                    .and_then(|k| self.nodes.get(&k));
                let backing = parent.filter(|p| {
                    matches!(p.visual, Visual::Panel(_, _))
                        && !p.transformed
                        && p.draw
                            .is_some_and(|d| d.bounds.intersection(clip) == Some(clip))
                });
                let guest = backing
                    .and_then(|p| p.draw)
                    .and_then(|d| d.bounds.intersection(d.clip))
                    .unwrap_or(clip);
                let opaque = backing.is_some_and(|p| {
                    let Visual::Panel(c, radius) = p.visual else {
                        return false;
                    };
                    if alpha(c) != 255 || p.opacity != 1. || p.gradient.is_some() {
                        return false;
                    }
                    // A scrolling multiline text chunk can touch every edge
                    // of its viewport, including transparent rounded corners.
                    if !e.multi {
                        // A translucent border on a rounded box clips the backing
                        // separately. It cannot establish an opaque text layer.
                        if radius > 0. || p.decoration.radii.iter().any(|&r| r > 0.) {
                            let border = self.layout.layout(p.draw.unwrap().node.1).unwrap().border;
                            let colors = p
                                .border_colors
                                .unwrap_or([p.decoration.border.unwrap_or(Ink::Rgba(0)); 4]);
                            return [border.top, border.right, border.bottom, border.left]
                                .into_iter()
                                .zip(colors)
                                .all(|(w, c)| w == 0. || alpha(c) == 255);
                        }
                        return true;
                    }
                    let bounds = p.draw.unwrap().bounds;
                    let radii = if p.decoration.radii == [0.; 4] {
                        [radius; 4]
                    } else {
                        p.decoration.radii
                    };
                    let radii = normalize_corners(
                        bounds.edges().map(|v| v as f32),
                        radii.map(|v| v * self.scale),
                    );
                    let [l, t, r, b] = clip.edges();
                    [(l, t), (r, t), (l, b), (r, b)]
                        .into_iter()
                        .all(|(x, y)| distance(bounds, radii, x as f32, y as f32) <= 0.)
                });
                for g in groups.iter_mut().rev() {
                    let merged = g.bounds.bounding_box(guest);
                    if area(merged) - area(g.bounds) - area(guest) > budget {
                        continue;
                    }
                    g.bounds = merged;
                    let covered = opaque && area(guest) > g.opaque;
                    if covered {
                        g.opaque = area(guest);
                    }
                    if retain_lcd {
                        retain_lcd = covered
                            && !e.multi
                            && !e.is_password()
                            && !e.composing()
                            && (!e.text().is_empty()
                                || e.placeholder.as_ref().is_some_and(|v| !v.0.is_empty()))
                            && clip == cmd.bounds
                            && self.can_defer_editor_lcd(cmd.node)
                            && std::iter::successors(Some(cmd.node.1), |id| {
                                self.layout.parent(*id)
                            })
                            .all(|id| !self.compositing_hints.contains(&Handle(self.id, id)));
                    }
                    let gray = if prefer_lcd && g.lcd == Some(true) && !covered {
                        // Splitting the glyphs from the background protects
                        // earlier LCD text. Only the ink run joins the new layer.
                        let mut bounds = clip;
                        if !e.multi && !e.is_password() && !e.composing() {
                            let text = if e.text().is_empty() {
                                e.placeholder.as_ref().map_or("", |v| v.0.as_str())
                            } else {
                                e.text()
                            };
                            let (size, weight) = e.font();
                            let [l, t, r, b] = cmd.bounds.edges();
                            let [pl, pt, pr, pb] = e.padding(self.scale);
                            let buf = self.fonts.field_runs(
                                &n.typography,
                                text,
                                size * self.scale,
                                weight,
                                &n.text_style,
                                None,
                                e,
                                self.scale,
                            );
                            if let Some(run) = buf.layout_runs().next() {
                                let w = run.line_w;
                                let h = n
                                    .text_style
                                    .line_height
                                    .map_or(run.line_height, |h| h * self.scale);
                                let x = l as f32
                                    + pl
                                    + e.offset(n.text_style.align, (r - l) as f32 - pl - pr, w)
                                    - e.scroll;
                                let y = t as f32 + pt + ((b - t) as f32 - pt - pb - h) * 0.5;
                                if let Some(rect) = Rect::new(
                                    x.floor() as i32,
                                    y.floor() as i32,
                                    (x + w).ceil() as i32,
                                    (y + h).ceil() as i32,
                                )
                                .and_then(|v| v.intersection(clip))
                                {
                                    bounds = rect;
                                }
                            }
                        }
                        groups.push(Group {
                            bounds,
                            with_labels: None,
                            opaque: 0.,
                            lcd: Some(false),
                        });
                        true
                    } else {
                        !*g.lcd.get_or_insert(prefer_lcd && covered)
                    };
                    if gray {
                        self.overlay_editors.push(i);
                    }
                    break;
                }
            }
        }
        if retain_lcd {
            self.overlay_editors.clear();
        }
        // Invalidate against the final group decision, including recovery
        // when an uncovered sibling is removed or gains an opaque backing.
        for (i, cmd) in self.list.iter().enumerate() {
            if let Some(e) = &self.nodes[&cmd.node.1].editor
                && e.deferred_lcd
                && e.grayscale_layer != self.overlay_editors.binary_search(&i).is_ok()
                && let Some(area) = cmd.clip.intersection(cmd.bounds)
            {
                self.damage.invalidate(area);
            }
        }

        // A later positioned text run may share the transparent caret foreground.
        // Only inspect trailing labels, so no editor's backing decision can change.
        let Some((end, _)) = start else { return };
        let Some(focus) = self.focused() else { return };
        let Some(tail) = self.list.get(end..) else {
            return;
        };
        let after_editor = tail
            .iter()
            .rposition(|d| self.nodes[&d.node.1].has_editor())
            .map_or(0, |i| i + 1);
        for cmd in tail.iter().skip(after_editor) {
            let n = &self.nodes[&cmd.node.1];
            let Visual::Text(text, size, weight, _) = &n.visual else {
                continue;
            };
            if text.is_empty()
                || self.compositing_hints.contains(&cmd.node)
                || n.prefix.is_some()
                || n.inline_flow.is_some()
                || n.transformed
                || n.opacity != 1.
                || n.z_index != 0
                || self.layout.style(cmd.node.1).unwrap().position
                    != taffy::prelude::Position::Absolute
            {
                continue;
            }
            // Require a shared paint ancestry. A separate positioned backing
            // or intermediate clip needs its own layer accounting.
            let Some(parent) = self.layout.parent(cmd.node.1) else {
                continue;
            };
            if !self.popup_contains(Handle(self.id, parent), focus)
                || cmd.bounds.intersection(cmd.clip) != Some(cmd.bounds)
                || self.nodes[&parent].transformed
                || self.nodes[&parent].clip_children
            {
                continue;
            }
            let [x, y, w, h] = n.layout_bounds;
            let buf = self.fonts.styled_runs(
                &n.typography,
                text,
                *size,
                *weight,
                &n.text_style,
                Some(w),
                &n.runs,
                1.,
            );
            let mut lines = aligned_runs(&buf, 1.);
            let Some(line) = lines.next() else { continue };
            if lines.next().is_some()
                || line.line_w.round() != w.round()
                || line.line_height.round() != h.round()
            {
                continue;
            }
            // Glyph metrics can extend on both sides of the CSS line box.
            let top = y + line.line_y - line.max_ascent.round();
            let bottom = y + line.line_y + line.max_descent.round();
            let Some(label) = Rect::new(
                (x * self.scale).floor() as i32,
                (top * self.scale).floor() as i32,
                ((x + w) * self.scale).ceil() as i32,
                (bottom * self.scale).ceil() as i32,
            ) else {
                continue;
            };
            for g in groups.iter_mut().rev() {
                if g.bounds.intersection(label).is_some() {
                    break;
                }
                // Earlier labels extend the pending layer in paint order, but
                // never enlarge its opaque backing or another group's bounds.
                let prior = g.with_labels.unwrap_or(g.bounds);
                let merged = prior.bounding_box(label);
                if area(merged) - area(prior) - area(label) <= budget {
                    if !prefer_lcd || g.lcd == Some(false) {
                        g.with_labels = Some(merged);
                        self.overlay_labels.push(cmd.node);
                    }
                    break;
                }
            }
        }
    }
    // A translated surface can contain additional layout boxes between
    // consecutive backings. Cross only a coextensive, unpainted box whose
    // sole displayed child is the backing. Never cross a layer or clip.
    #[cfg(windows)]
    fn vector_backing_parent(&self, mut child: NodeId, owner: NodeId) -> Option<(NodeId, bool)> {
        use taffy::TraversePartialTree;
        let bounds = self.nodes.get(&child)?.layout_bounds;
        let mut boundary = false;
        loop {
            let parent = self.layout.parent(child)?;
            let n = self.nodes.get(&parent)?;
            let handle = Handle(self.id, parent);
            if parent == owner
                || !matches!(n.visual, Visual::Empty)
                || n.native
                || n.has_editor()
                || n.layout_bounds != bounds
                || n.clip_ratio.is_some()
                || n.outer_outline.is_some()
                || !n.shadows().is_empty()
                || n.z_index != 0
                || n.opacity != 1.
                || n.transformed
                || n.visible_axes != [true; 2]
                || n.clip_children
                || n.radial_mask.is_some()
                || self.polygons.contains_key(&handle)
                || self.effects.contains_key(&handle)
                || self.compositing_hints.contains(&handle)
                || self.layout.child_ids(parent).any(|id| {
                    id != child
                        && !self
                            .layout
                            .style(id)
                            .is_ok_and(|s| s.display == taffy::Display::None)
                })
            {
                return Some((parent, boundary));
            }
            boundary |= n.positioned_paint;
            child = parent;
        }
    }

    #[cfg(all(windows, feature = "text-input"))]
    fn can_defer_editor_lcd(&self, h: Handle) -> bool {
        let n = &self.nodes[&h.1];
        if !n
            .editor
            .as_ref()
            .is_some_and(|e| e.subpixel && e.layout_padding)
            || !(matches!(n.visual, Visual::Empty)
                || matches!(n.visual,Visual::Panel(bg,_) if alpha(bg)==0))
        {
            return false;
        }
        let mut id = Some(h.1);
        while let Some(k) = id {
            let a = &self.nodes[&k];
            if a.transformed
                || a.shift_phase() != 0.
                || a.gradient.is_some()
                || a.opacity != 1.
                || a.radial_mask.is_some()
                || a.clip_radius != 0.
            {
                return false;
            }
            id = self.layout.parent(k);
        }
        true
    }

    pub(super) fn prepare_layer(
        &mut self,
        cmd: Draw,
        local: Rect,
        transformed: bool,
        _focused: Option<Handle>,
        stats: &mut Stats,
        _software: bool,
    ) -> Result<u32, Error> {
        #[cfg(windows)]
        #[cfg(feature = "text-input")]
        if self.nodes[&cmd.node.1].has_editor() {
            let defer = _software && self.can_defer_editor_lcd(cmd.node);
            let n = self.nodes.get_mut(&cmd.node.1).unwrap();
            let e = n.editor.as_mut().unwrap();
            if e.deferred_lcd != defer {
                e.deferred_lcd = defer;
                n.layer = None;
            }
        }
        let native = if self.nodes[&cmd.node.1].native {
            Some((
                match self.nodes[&cmd.node.1].native_indicator {
                    Some(indicator) => indicator.paint_role(),
                    None => self.semantics(cmd.node).ok_or(Error::Invalid)?.1.clone(),
                },
                ControlState {
                    hover: self.input.native_hover == Some(cmd.node),
                    ..self.control_state(cmd.node)?
                },
            ))
        } else {
            None
        };
        let n = self.nodes.get_mut(&cmd.node.1).unwrap();
        let [x, y, right, bottom] = local.edges();
        let w = right.abs_diff(x);
        let h = bottom.abs_diff(y);
        // Rasterize enlarged labels and paths at their effective device density.
        let density = if transformed
            && !n.has_editor()
            && matches!(n.visual, Visual::Text(..) | Visual::Vector(_))
        {
            let factor = n
                .world
                .sx
                .hypot(n.world.ky)
                .max(n.world.kx.hypot(n.world.sy))
                .ceil()
                .clamp(1., 4.) as u32;
            if u64::from(w) * u64::from(h) <= 32_000_000 / u64::from(factor * factor) {
                factor
            } else {
                1
            }
        } else {
            1
        };
        if n.layer_density != density {
            n.layer = None;
            n.layer_density = density
        }
        let (w, h) = (w * density, h * density);
        // A fractional translation can change outward-rounded dimensions
        // by one pixel. Unwrapped text is independent of the clip extent.
        let text = n.text_style == TextStyle::default()
            && !n.has_editor()
            && matches!(n.visual, Visual::Text(..));
        if n.layer.as_ref().is_none_or(|p| {
            if text {
                p.width() < w || p.height() < h || p.width() - w > 2 || p.height() - h > 2
            } else {
                p.width() != w || p.height() != h
            }
        }) {
            let pad = u32::from(text && (u64::from(w) + 1) * (u64::from(h) + 1) <= 32_000_000);
            n.layer = if let Some((role, state)) = native {
                if u64::from(w) * u64::from(h) > 32_000_000 {
                    return Err(Error::Surface);
                }
                let mut layer = Pixmap::new(w, h).ok_or(Error::Surface)?;
                forms::draw(
                    &mut layer,
                    ([x as f32, y as f32], n.native_edges(self.scale)),
                    &role,
                    state,
                    n.progress.as_deref(),
                    self.scale,
                    self.appearance == Appearance::Dark,
                );
                Some(layer)
            } else {
                Some(self.fonts.raster(
                    n,
                    w + pad,
                    h + pad,
                    self.scale * density as f32,
                    self.accent,
                )?)
            };
            #[cfg(feature = "text-input")]
            if n.has_editor() {
                let border = self.layout.layout(cmd.node.1).unwrap().border;
                self.fonts.field(
                    n,
                    self.scale,
                    _focused == Some(cmd.node),
                    self.accent,
                    border,
                    None,
                );
                if n.editor.as_ref().unwrap().resize != ResizeMode::None {
                    let web = n.editor.as_ref().unwrap().web_rows.is_some();
                    resize::paint_grip(n.layer.as_mut().unwrap(), self.scale, border, web);
                }
            }
            if self.fonts.cache.image_cache.len() > 1024
                || matches!(n.visual,Visual::Text(_,size,_,_) if size*self.scale>128.)
            {
                #[cfg(all(windows, feature = "skia-glyphs"))]
                self.fonts.sk_faces.clear();
                self.fonts.cache = GlyphCache::new();
            }
            stats.rasterized += 1;
        }
        Ok(density)
    }
    pub(super) fn paint(
        &mut self,
        commands: &[Draw],
        area: Rect,
        stats: &mut Stats,
        resources: &mut backend::Software,
    ) -> Result<(), Error> {
        self.paint_span(commands, area, stats, resources, None)
    }
    pub(super) fn paint_span(
        &mut self,
        commands: &[Draw],
        area: Rect,
        stats: &mut Stats,
        resources: &mut backend::Software,
        pass: Option<(usize, u32, u8)>,
    ) -> Result<(), Error> {
        let focused = self.focused();
        let inline_skia = self.inline_skia();
        let (first, background, depth) = pass.unwrap_or((0, 0xffffff, 0));
        // The filter rasterizes its descendants together, even without a
        // compositing hint. Only share its phase on the same translation.
        // The surface's own edges still depend on its transform source.
        let moving_filter = pass.and_then(|_| {
            let owner = commands[first].node;
            let matrix = self.nodes[&owner.1].world;
            (cfg!(windows)
                && matrix.is_translate()
                && self
                    .effects
                    .get(&owner)
                    .is_some_and(|s| !s.filters.is_empty())
                && self.motions.independent_translation(owner))
            .then_some(matrix)
        });
        let mut skip = first;

        let stride = self.width as usize;
        // GPU tiles include a guard texel on either side and are rounded
        // up in blocks of 32. Wide surfaces split horizontally.
        let width = if self.width > 1280 {
            self.width.div_ceil(2)
        } else {
            self.width
        };
        let arc_tile = [
            ((width + 2).div_ceil(32) * 32).min(self.width.div_ceil(64) * 64) as f32,
            ((self.height.div_ceil(4) + 2).div_ceil(32) * 32).clamp(256, 512) as f32,
        ];
        let tile = (self.height.div_ceil(128) * 32).clamp(256, 512) as i32;
        let [left, top, right, bottom] = area.edges();
        let base = match self.nodes[&self.root].visual {
            Visual::Panel(ink, 0.)
                if pass.is_none()
                    && alpha(ink) == 255
                    && self.nodes[&self.root].gradient.is_none()
                    && self.nodes[&self.root].border_colors.is_none()
                    && self.nodes[&self.root].opacity == 1.
                    && self.nodes[&self.root].radial_mask.is_none()
                    && !self.nodes[&self.root].transformed
                    && self.nodes[&self.root].decoration == Decoration::default()
                    && !self.nodes[&self.root].has_editor()
                    && self.nodes[&self.root]
                        .draw
                        .is_some_and(|d| d.clip.intersection(area) == Some(area)) =>
            {
                Some(solid(ink, self.accent))
            }
            _ => None,
        };
        for y in top..bottom {
            let row = y as usize * stride;
            self.pixels[row + left as usize..row + right as usize].fill(base.unwrap_or(background));
        }
        let mut ancestors = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        let mut bytes = 0;
        // A uniform clear needs only one saved scanline, replayed on every row.
        let snapshot = |rect: Rect,
                        uniform: bool,
                        pixels: &[u32],
                        resources: &mut backend::Software,
                        stats: &mut Stats,
                        bytes: &mut usize|
         -> Result<Vec<u32>, Error> {
            let [l, t, r, b] = rect.edges();
            let b = if uniform { t + 1 } else { b };
            let count = (r - l) as usize * (b - t) as usize;
            *bytes += count * 4;
            if *bytes > 128_000_000 {
                return Err(Error::Surface);
            }
            stats.composition_bytes = stats.composition_bytes.max(*bytes);
            let mut back = resources.snapshot(count, stats);
            for j in t..b {
                let row = j as usize * stride;
                back.extend_from_slice(&pixels[row + l as usize..row + r as usize]);
            }
            Ok(back)
        };
        let mut pending: Option<(Rect, GroupMask, usize)> = None;
        let mut inset: Option<(Handle, Rect)> = None;
        // Only propagate the clear through commands proven to leave it intact.
        // Inset shadows and closing groups can draw before the next command.
        let mut clear = true;
        for index in first..=commands.len() {
            if index < skip {
                continue;
            }
            let mut pristine = std::mem::take(&mut clear) && inset.is_none();
            // Finish the previous background before opening its child clip or
            // restoring an enclosing opacity group.
            if let Some((h, rect)) = inset.take() {
                for i in (0..self.nodes[&h.1].inset_shadows.len()).rev() {
                    let shadow = self.nodes[&h.1].inset_shadows[i];
                    self.paint_inset_shadow(h, rect, shadow)?;
                }
            }
            while groups
                .last()
                .is_some_and(|g| g.end <= index || index == commands.len())
            {
                let g = groups.pop().unwrap();
                pristine &= g.bars.is_none() && g.outline.is_none();
                if let Some(h) = g.bars {
                    self.paint_bars(h, area)
                }
                if let Some(h) = g.outline {
                    self.paint_indicator(h, area);
                    if let Some((stroke, color, radii)) = self.inset_outline(h) {
                        let n = &self.nodes[&h.1];
                        let local = n.local.unwrap();
                        if let Some(clip) = n.draw.and_then(|d| d.clip.intersection(area)) {
                            let [l, t, r, b] = clip.edges();
                            for y in t..b {
                                for x in l..r {
                                    if n.transformed && !self.inside_clip(h, x, y) {
                                        continue;
                                    }
                                    let p = self.unmap_pixel(h, x, y);
                                    let d = distance(local, radii, p.x, p.y);
                                    let edge = coverage::band(d, d + stroke);
                                    if edge > 0. {
                                        blend(
                                            &mut self.pixels[y as usize * stride + x as usize],
                                            color,
                                            self.accent,
                                            edge,
                                        );
                                    }
                                }
                            }
                        }
                    } else if self.draws_focus_ring(h) && !self.native_focus(h) {
                        self.paint_focus(area)
                    }
                    if let Some(outline) = self.outer_outline(h, area) {
                        let [l, t, r, b] = outline.clip.edges();
                        let [l0, t0, r0, b0] = outline.edges;
                        let w = outline.width;
                        let pattern = self.nodes[&h.1].outline_pattern;
                        let dashed = if pattern != OutlinePattern::Solid {
                            Some(outline.stroke_mask(pattern, self.nodes[&h.1].inverse)?)
                        } else {
                            None
                        };
                        let stroke_ring = (outline.radii != [outline.radii[0]; 4]
                            && dashed.is_none()
                            && !self.nodes[&h.1].transformed)
                            .then(|| coverage::corner::Ring::new(outline.edges, outline.radii, w));
                        let inner = [l0 + w, t0 + w, r0 - w, b0 - w];
                        let inverse = self.nodes[&h.1].inverse;
                        let radii = outline.radii.map(|v| (v - outline.width).max(0.));
                        for y in t..b {
                            for x in l..r {
                                let mut p = sk::Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
                                inverse.map_point(&mut p);
                                let px = p.x;
                                let radius = outline.radii[0];
                                let edge = if let Some(img) = &dashed {
                                    img.pixel((x - l) as u32, (y - t) as u32).unwrap().alpha()
                                        as f32
                                        / 255.
                                } else if let Some(a) =
                                    stroke_ring.as_ref().and_then(|ring| ring.sample(px, p.y))
                                {
                                    a
                                } else if outline.radii == [radius; 4]
                                    && radius >= w + 0.5
                                    && w >= 1.
                                {
                                    coverage::round_stroke(outline.edges, radius, w, px, p.y)
                                } else {
                                    let outer =
                                        distance_edges(outline.edges, outline.radii, px, p.y);
                                    let inside = distance_edges(inner, radii, px, p.y);
                                    coverage::band(outer, inside)
                                };
                                if edge > 0. {
                                    blend(
                                        &mut self.pixels[y as usize * stride + x as usize],
                                        outline.ink,
                                        self.accent,
                                        edge,
                                    );
                                }
                            }
                        }
                    }
                }
                if let Some((rect, back, opacity)) = g.backdrop {
                    let [l, t, r, b] = rect.edges();
                    bytes -= back.len() * 4;
                    // No command in this group changed the clear. Its saved
                    // background and foreground are therefore identical.
                    if pristine {
                        resources.recycle(back);
                        continue;
                    }
                    let alpha = (opacity * 255.).round() as u32;
                    for (j, background) in (t..b).zip(back.chunks_exact((r - l) as usize).cycle()) {
                        let row = j as usize * stride;
                        let foreground = &mut self.pixels[row + l as usize..row + r as usize];
                        if let Some(mask) = &g.mask {
                            if opacity == 1. && mask.covers_span(l, r, j) {
                                continue;
                            }
                            for (i, (dst, &old)) in
                                foreground.iter_mut().zip(background).enumerate()
                            {
                                // Mask coverage cannot change an unchanged RGB pixel.
                                if *dst == old {
                                    continue;
                                }
                                let mut p =
                                    sk::Point::from_xy(l as f32 + i as f32 + 0.5, j as f32 + 0.5);
                                mask.inverse.map_point(&mut p);
                                let edge = coverage::edge(distance_edges(
                                    mask.edges, mask.radii, p.x, p.y,
                                ));
                                // Replaced content clips to its own rounded box before
                                // the mask layer clips the flattened group.
                                let content = if g.picture_clip { edge } else { 1. };
                                let coverage = content
                                    * edge
                                    * mask.radial.map_or(1., |m| m.coverage(mask.edges, p.x, p.y));
                                let color = *dst;
                                *dst = old;
                                blend(dst, Ink::Rgb(color), self.accent, opacity * coverage);
                            }
                        } else {
                            composite(foreground, background, alpha);
                        }
                    }
                    resources.recycle(back);
                }
            }
            let Some(&cmd) = commands.get(index) else {
                break;
            };
            // Start the child group only after the parent's own paint.
            if let Some((rect, mask, end)) = pending.take() {
                if end == index + 1
                    && !self.effects.contains_key(&cmd.node)
                    && !self.has_fields(cmd.node)
                    && let Some((ink, radii)) = self.clipped_fill(cmd.node)
                {
                    let parent = &self.nodes[&commands[index - 1].node.1];
                    if radii == [0.; 4]
                        && alpha(ink) == 255
                        && parent.clear_disk_surface()
                        && let Some(env) = parent.disk_envelope()
                        && let Some(clip) = parent
                            .shadow_clip
                            .and_then(|c| c.intersection(env))
                            .and_then(|c| c.intersection(area))
                        && let Some(local) = parent.local
                        && mask.edges == parent.paint_edges()
                        && mask.radii == [(mask.edges[2] - mask.edges[0]) * 0.5; 4]
                        && cmd.clip == local
                        && self.nodes[&cmd.node.1].shift_phase() == 0.
                    {
                        // Fragment centres use the half-open raster domain, including
                        // the minimum edge. Axis tangencies belong to straight spans.
                        let [l, t, r, b] = local.edges();
                        let [x0, y0, x1, y1] = clip.edges();
                        let radius = (r - l) as f32 * 0.5;
                        let mut shade = |u: i32, v: i32| {
                            let dx = (u - l) as f32 + 0.5 - radius;
                            let dy = (v - t) as f32 + 0.5 - radius;
                            if dx == 0. || dy == 0. {
                                return;
                            }
                            let coverage = conic_clip([u as f32, v as f32], [dx, dy], radius, 1.);
                            if coverage > 0. {
                                blend(
                                    &mut self.pixels[v as usize * stride + u as usize],
                                    ink,
                                    self.accent,
                                    coverage,
                                );
                            }
                        };
                        if x0 < l {
                            for y in t.max(y0)..b.min(y1) {
                                shade(l - 1, y)
                            }
                        }
                        if y0 < t {
                            for x in l.max(x0)..r.min(x1) {
                                shade(x, t - 1)
                            }
                        }
                    }
                    if let Some(region) = cmd.clip.intersection(rect) {
                        let [l, t, r, b] = region.edges();
                        let bounds = self.nodes[&cmd.node.1].paint_edges();
                        let color = premultiplied(ink, self.accent, 1.);
                        for y in t..b {
                            for x in l..r {
                                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                                let clip =
                                    coverage::edge(distance_edges(mask.edges, mask.radii, px, py));
                                let fill = coverage::edge(distance_edges(bounds, radii, px, py));
                                blend_single(
                                    &mut self.pixels[y as usize * stride + x as usize],
                                    color,
                                    coverage::clip_mask(clip) * fill,
                                );
                            }
                        }
                        stats.painted += 1;
                    }
                    continue;
                }
                let back = snapshot(rect, pristine, &self.pixels, resources, stats, &mut bytes)?;
                groups.push(Group {
                    mask: Some(mask),
                    picture_clip: false,
                    bars: None,
                    end,
                    outline: None,
                    backdrop: Some((rect, back, 1.)),
                });
            }
            if !(index == first && pass.is_some())
                && let Some(style) = self
                    .effects
                    .get(&cmd.node)
                    .cloned()
                    .or_else(|| self.has_fields(cmd.node).then(Arc::default))
            {
                skip = self.nodes[&cmd.node.1]
                    .end
                    .min(commands.len())
                    .max(index + 1);
                self.paint_effects(
                    &commands[..skip],
                    area,
                    stats,
                    resources,
                    (index, depth),
                    &style,
                )?;
                continue;
            }
            let node = &self.nodes[&cmd.node.1];
            if !node.inset_shadows.is_empty()
                && let Some(rect) = cmd.clip.intersection(area)
            {
                inset = Some((cmd.node, rect));
            }
            if node.clip_children
                && node.end > index + 1
                && let Some(rect) = cmd.clip.intersection(area)
                && let Some(mask) = self.child_mask(cmd.node)
            {
                pending = Some((rect, mask, node.end));
            }
            let local = node.local.unwrap();
            let transformed = node.transformed;
            let translated_content = index > first && moving_filter == Some(node.world);
            let focus = node.indicator.is_some()
                || node.inset_outline.is_some()
                || node.outer_outline.is_some()
                || self.draws_focus_ring(cmd.node);
            let bars = self
                .scrollbars(cmd.node)
                .iter()
                .any(Option::is_some)
                .then_some(cmd.node);
            let mask = (node.clip_radius > 0. || node.radial_mask.is_some()).then_some(GroupMask {
                inverse: node.inverse,
                edges: node.paint_edges(),
                radii: [node.clip_radius * self.scale; 4],
                radial: node
                    .radial_mask
                    .map(|m| m.resolve(node.paint_edges(), self.scale)),
            });
            // A leaf has no children to flatten. Blend its cached fill directly.
            let direct = node.inset_shadows.is_empty()
                && node.end == index + 1
                && !focus
                && bars.is_none()
                && mask.is_none();
            let single = direct
                && node.opacity < 1.
                && single_panel(node, self.layout.layout(cmd.node.1).unwrap().border);
            let accent = self.accent;
            let fill = |resources: &mut backend::Software,
                        stats: &mut Stats,
                        target: &mut [u32],
                        opacity: f32| {
                let cached = if !inline_skia
                    && matches!(node.visual, Visual::Panel(_, 0.))
                    && !transformed
                    && !node.has_editor()
                    && node.border_colors.is_none()
                    && node.shadows().is_empty()
                    && node.decoration == Decoration::default()
                    && node.background_image.is_none()
                    && node.shift_phase() == 0.
                    && let Some(GradientFill::Linear(g)) = node.gradient
                    && alpha(g.from) == 255
                    && alpha(g.to) == 255
                    && let Some(clip) = cmd.clip.intersection(area)
                    && local.intersection(clip) == Some(clip)
                {
                    let [x, y, r, b] = local.edges();
                    let w = r.abs_diff(x) as usize;
                    let h = b.abs_diff(y) as usize;

                    resources
                        .layer(
                            backend::Key(g, accent, w, h, [x & 7, y.rem_euclid(tile - 2), tile]),
                            stats,
                            || {
                                let mut pixels = Vec::with_capacity(w * h);
                                for j in y..b {
                                    for i in x..r {
                                        pixels.push(solid(
                                            g.sample(
                                                local,
                                                i as f32 + 0.5,
                                                j as f32 + 0.5,
                                                accent,
                                                gradient_threshold(i, j, tile),
                                            ),
                                            accent,
                                        ));
                                    }
                                }
                                pixels.into_boxed_slice()
                            },
                        )
                        .map(|pixels| (pixels, clip, x, y, w))
                } else {
                    None
                };
                if let Some((pixels, clip, x, y, w)) = cached {
                    let [l, t, r, b] = clip.edges();
                    let a = (opacity * 255.).round() as u32;
                    {
                        for j in t..b {
                            let offset = j.abs_diff(y) as usize * w + l.abs_diff(x) as usize;
                            let row = j as usize * stride;
                            let dst = &mut target[row + l as usize..row + r as usize];
                            let src = &pixels[offset..offset + dst.len()];
                            if a == 255 {
                                dst.copy_from_slice(src);
                            } else {
                                for (d, &c) in dst.iter_mut().zip(src) {
                                    *d = over(c, *d, a);
                                }
                            }
                        }
                        return true;
                    }
                }
                false
            };
            if direct && fill(resources, stats, &mut self.pixels, node.opacity) {
                stats.painted += 1;
                continue;
            }
            if focus || bars.is_some() || (node.opacity < 1. && !single) || mask.is_some() {
                let region = self.paint_region(commands, index);
                let backdrop = if (node.opacity < 1. || mask.is_some())
                    && let Some(rect) = region.intersection(area)
                {
                    let back =
                        snapshot(rect, pristine, &self.pixels, resources, stats, &mut bytes)?;
                    Some((rect, back, node.opacity))
                } else {
                    None
                };
                let end = if focus
                    && bars.is_none()
                    && mask.is_none()
                    && backdrop.is_none()
                    && node.indicator.is_none()
                    && node.inset_outline.is_none()
                {
                    self.table_outline_end(
                        cmd.node.1,
                        groups.last().map_or(commands.len(), |g| g.end),
                        commands,
                        index,
                    )
                } else {
                    node.end
                };
                groups.push(Group {
                    mask,
                    picture_clip: matches!(node.visual, Visual::Picture(_))
                        && node.radial_mask.is_some()
                        && node.clip_radius > 0.,
                    bars,
                    end,
                    outline: focus.then_some(cmd.node),
                    backdrop,
                });
            }
            if !direct && fill(resources, stats, &mut self.pixels, 1.) {
                stats.painted += 1;
                continue;
            }
            ancestors.clear();
            if transformed {
                let mut parent = self.layout.parent(cmd.node.1);
                while let Some(id) = parent {
                    let a = &self.nodes[&id];
                    if !a.transformed {
                        break;
                    }
                    // A fully overflowing ancestor imposes no rectangular clip.
                    // Its own box may be empty. Still visit outer clip owners.
                    if a.visible_axes == [true; 2] && !a.clip_children && a.clip_radius == 0. {
                        parent = self.layout.parent(id);
                        continue;
                    }
                    // A constrained ancestor without a box has empty coverage.
                    let Some(local) = a.local else {
                        ancestors.push((a.inverse, [0.; 4]));
                        break;
                    };
                    let mut edges = local.edges().map(|x| x as f32);
                    if a.clip_radius == 0. {
                        for axis in 0..2 {
                            if a.visible_axes[axis] {
                                edges[axis] = f32::NEG_INFINITY;
                                edges[axis + 2] = f32::INFINITY;
                            }
                        }
                    }
                    ancestors.push((a.inverse, edges));
                    parent = self.layout.parent(id)
                }
            }
            let inverse = node.inverse;
            let rotated = inverse.kx.abs() > 0.0001 || inverse.ky.abs() > 0.0001;
            let footprint = if rotated {
                [
                    inverse.sx.hypot(inverse.kx).max(0.001),
                    inverse.ky.hypot(inverse.sy).max(0.001),
                ]
            } else {
                [1., 1.]
            };
            let [ll, tt, rr, bb] = local.edges().map(|x| x as f32);
            let phase = node.shift_phase();
            // A rotated or translated solid panel can partially cover a pixel even when
            // its center falls outside. Ancestor clips still apply.
            let aa_rect = (rotated || coverage::Quad::fractional_translation(inverse))
                && matches!(node.visual, Visual::Panel(_, 0.))
                && node.decoration == Decoration::default()
                && node.border_colors.is_none()
                && !node.has_editor()
                && node.gradient.is_none();
            let rotated_mask = rotated && self.rotated_mask_size(cmd.node).is_some();
            let fringe = if aa_rect {
                coverage::Quad::new(node.world, [ll + phase, tt, rr + phase, bb], footprint)
            } else {
                None
            };
            let contour = node
                .continuous_panel()
                .then(|| node.panel_edges(self.scale));
            // A text box paints its decoration through the same panel path.
            // The pixel center may lie outside even when its border covers
            // part of the pixel. The ancestor clip still applies below.
            let fractional_panel = coverage::Quad::fractional_translation(inverse)
                && (matches!(node.visual, Visual::Panel(..)) || node.text_border());
            // A translation reuses local texels. Keep scaled contours at device resolution.
            let animated_panel = transformed
                && self.motions.geometry(cmd.node).is_some()
                && node.rounded_fill()
                && node.world.sx == 1.
                && node.world.sy == 1.
                && node.world.kx == 0.
                && node.world.ky == 0.;
            let sample = |x: i32, y: i32, shadow: bool| {
                let world = sk::Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
                if !transformed {
                    return Some(sk::Point::from_xy(world.x - phase, world.y));
                }
                let mut p = world;
                inverse.map_point(&mut p);
                p.x -= phase;
                if !shadow
                    && !aa_rect
                    && contour.is_none()
                    && !rotated_mask
                    && !animated_panel
                    && !fractional_panel
                    && (!(ll..rr).contains(&p.x) || !(tt..bb).contains(&p.y))
                {
                    return None;
                }
                for &(matrix, [l, t, r, b]) in &ancestors {
                    let mut q = world;
                    matrix.map_point(&mut q);
                    if !(l..r).contains(&q.x) || !(t..b).contains(&q.y) {
                        return None;
                    }
                }
                Some(p)
            };
            if let Some(region) = node.shadow_clip.and_then(|r| r.intersection(area)) {
                for sh in node.shadows().iter().rev() {
                    let radii = node.decoration.radii.map(|v| v * self.scale);
                    let blur = sh.blur * self.scale;
                    #[cfg(feature = "skia-cpu")]
                    if inline_skia
                        && !transformed
                        && phase == 0.
                        && sh.spread == 0.
                        && blur > 0.
                        && let Visual::Panel(ink, _) = node.visual
                        && alpha(ink) == 255
                        && radii.iter().all(|r| *r == radii[0])
                        && skia_cpu::shadow(
                            &mut self.pixels,
                            stride,
                            region,
                            local,
                            radii[0],
                            *sh,
                            self.scale,
                            accent,
                        )
                    {
                        stats.skia_shadows += 1;
                        continue;
                    }
                    let profile = ShadowProfile::new(local, radii, blur);
                    // For a circular blur the radial lookup begins at a texel
                    // center. The mean recession of a circular boundary under
                    // a tangential Gaussian is sigma squared over twice the
                    // radius. At large radii the profile becomes a flat edge.
                    let radius = (rr - ll) * 0.5;
                    let sigma = blur * 0.5;
                    let disk_offset = if sigma > 0.
                        && sigma < radius
                        && rr - ll == bb - tt
                        && radii.iter().all(|r| *r >= radius)
                        && sh.spread == 0.
                    {
                        0.5 + if sigma * 10. <= radius {
                            0.
                        } else {
                            sigma * sigma / (2. * radius)
                        }
                    } else {
                        0.
                    };
                    // Small asymmetric masks use discrete filtering. Beyond the
                    // 64-device-pixel mask tile, retain the analytic profile.
                    let mask = if radii != [radii[0]; 4]
                        && sh.spread == 0.
                        && !transformed
                        && (rr - ll).max(bb - tt) <= 64.
                    {
                        MaskKernel::new(blur * 0.5)
                    } else {
                        None
                    };
                    let rect = (radii == [0.; 4] && blur > 0.)
                        .then(|| RectShadow::new([ll, tt, rr, bb], blur, sh.spread * self.scale));
                    let shadow_color = premultiplied(sh.color, self.accent, 1.);
                    let [l, t, r, b] = region.edges();
                    let radius = radii[0];
                    let axes = (profile.is_none()
                        && !transformed
                        && sh.spread == 0.
                        && sigma > 4.
                        && radii == [radius; 4]
                        && radius > 0.
                        && radius <= sigma
                        && 2. * radius < (rr - ll).min(bb - tt))
                    .then(|| {
                        let axis = |lo: f32, hi: f32, pos: f32| {
                            ShadowAxis::new(lo - pos, hi - pos, radius, blur)
                        };
                        let xs: Vec<_> = (l..r)
                            .map(|x| axis(ll, rr, x as f32 + 0.5 - phase - sh.x * self.scale))
                            .collect();
                        let ys: Vec<_> = (t..b)
                            .map(|y| axis(tt, bb, y as f32 + 0.5 - sh.y * self.scale))
                            .collect();
                        (xs, ys)
                    });
                    for y in t..b {
                        for x in l..r {
                            let Some(p) = sample(x, y, true) else {
                                continue;
                            };
                            let (px, py) = (p.x, p.y);
                            // Keep the shadow behind partial coverage of an opaque
                            // rounded or translated silhouette, including the inner AA half.
                            let inset = if (fractional_panel || radii != [0.; 4])
                                && (matches!(node.visual,Visual::Panel(ink,_) if alpha(ink)==255)
                                    || node.text_background.is_some_and(|ink| alpha(ink) == 255))
                                && node.gradient.is_none()
                            {
                                -0.5
                            } else {
                                0.
                            };
                            let edge_distance = distance(local, radii, px, py);
                            // A translucent face exposes the inner edge of an outer
                            // shadow. Use complementary coverage for the rounded cutout.
                            let translucent = match node.visual {
                                Visual::Empty => true,
                                Visual::Panel(ink, _) => alpha(ink) < 255,
                                _ => false,
                            };
                            let cutout = if translucent && radii != [0.; 4] {
                                coverage::edge(-edge_distance)
                            } else if edge_distance < inset {
                                0.
                            } else {
                                1.
                            };
                            if cutout == 0. {
                                continue;
                            }
                            if let Some(mask) = &rect {
                                let coverage =
                                    mask.coverage(px - sh.x * self.scale, py - sh.y * self.scale);
                                // A filtered mask modulates the destination by the
                                // inverse alpha before conversion to UNORM8.
                                let inv = (255. - shadow_color[3] as f32 * coverage).round() as u32;
                                blend_premul(
                                    &mut self.pixels[y as usize * stride + x as usize],
                                    shadow_color,
                                    coverage,
                                    inv,
                                );
                                continue;
                            }
                            if let Some((xs, ys)) = &axes {
                                let coverage = xs[(x - l) as usize].coverage(&ys[(y - t) as usize]);
                                blend(
                                    &mut self.pixels[y as usize * stride + x as usize],
                                    sh.color,
                                    self.accent,
                                    coverage * cutout,
                                );
                                continue;
                            }
                            let spread = sh.spread * self.scale;
                            let [a, b, c, e] = local.edges().map(|v| v as f32);
                            if a - spread >= c + spread || b - spread >= e + spread {
                                continue;
                            }
                            let d = distance_edges(
                                [a - spread, b - spread, c + spread, e + spread],
                                radii.map(|v| if v == 0. { 0. } else { (v + spread).max(0.) }),
                                px - sh.x * self.scale,
                                py - sh.y * self.scale,
                            );
                            let a = if let Some(kernel) = &mask {
                                if d > kernel.0.len() as f32 {
                                    continue;
                                }
                                kernel.sample(
                                    [a, b, c, e],
                                    normalize_corners([a, b, c, e], radii),
                                    px - sh.x * self.scale,
                                    py - sh.y * self.scale,
                                )
                            } else {
                                profile.as_ref().map_or_else(
                                    || shadow_coverage(d + disk_offset, blur),
                                    |profile| {
                                        if radii[0] <= blur * 0.5 && spread == 0. {
                                            let x = px - sh.x * self.scale;
                                            let y = py - sh.y * self.scale;
                                            profile.corner(
                                                (a - x).max(x - c),
                                                (b - y).max(y - e),
                                                radii[0],
                                            )
                                        } else {
                                            profile.coverage(d)
                                        }
                                    },
                                )
                            };
                            blend(
                                &mut self.pixels[y as usize * stride + x as usize],
                                sh.color,
                                self.accent,
                                a * cutout,
                            );
                        }
                    }
                }
            }
            let paint_clip = node
                .arc_bounds()
                .and_then(|bounds| bounds.intersection(node.shadow_clip?))
                .map_or(cmd.clip, |r| cmd.clip.bounding_box(r));
            let pristine = pristine && node.shadows().is_empty();
            let mut strips = Vec::new();
            let panel_clip = paint_clip
                .intersection(area)
                .and_then(|clip| self.table_background_clip(cmd.node.1, clip, &mut strips));
            if !strips.is_empty()
                && let Visual::Panel(ink, _) = node.visual
            {
                let src = premultiplied(ink, accent, 1.);
                for rect in strips {
                    let [x, y, r, b] = rect.edges();
                    for line in y..b {
                        let offset = line as usize * stride;
                        for dst in &mut self.pixels[offset + x as usize..offset + r as usize] {
                            blend_single(dst, src, 1.);
                        }
                    }
                }
            }
            let Some(clip) = panel_clip else {
                // An off-damage command with no shadows left the clear untouched.
                clear = pristine;
                continue;
            };
            let n = node;
            if !n.native && matches!(n.visual, Visual::Empty) && !n.has_editor() {
                clear = pristine;
                continue;
            }
            #[cfg(feature = "skia-cpu")]
            if inline_skia
                && let Visual::Panel(ink, radius) = n.visual
                && !transformed
                && !n.native
                && !n.has_editor()
                && !single
                && n.decoration == Decoration::default()
                && n.background_image.is_none()
                && n.border_colors.is_none()
                && n.shift_phase() == 0.
                && n.opacity == 1.
                && self.layout.layout(cmd.node.1).unwrap().border == taffy::Rect::zero()
                && skia_cpu::panel(
                    &mut self.pixels,
                    stride,
                    clip,
                    local,
                    ink,
                    radius * self.scale,
                    n.gradient,
                    self.accent,
                )
            {
                stats.skia_draws[0] += 1;
                stats.painted += 1;
                clear = false;
                continue;
            }
            let text_border = n.text_border();
            let panel = match n.visual {
                Visual::Panel(ink, radius) => Some((ink, radius)),
                _ if text_border => Some((n.text_background.unwrap_or(Ink::Rgba(0)), 0.)),
                _ => None,
            };
            if let Some((ink, radius)) = panel
                && !n.native
                && (radius > 0.
                    || text_border
                    || n.background_image.is_some()
                    || single
                    || n.has_editor()
                    || n.border_colors.is_some()
                    || n.decoration != Decoration::default()
                    || alpha(ink) != 255
                    || transformed
                    || n.gradient.is_some())
            {
                let [l, t, r, b] = if text_border {
                    clip.intersection(cmd.bounds).map_or([0; 4], |v| v.edges())
                } else {
                    clip.edges()
                };
                let radii = if n.decoration.radii == [0.; 4] {
                    [radius * self.scale; 4]
                } else {
                    n.decoration.radii.map(|v| v * self.scale)
                };
                let radii = normalize_corners(local.edges().map(|v| v as f32), radii);
                if rotated_mask {
                    let mask = coverage::rotated::Mask::new(
                        n.world,
                        [ll + phase, tt, rr + phase, bb],
                        radii,
                    );
                    let src = premultiplied(ink, accent, 1.);
                    for y in t..b {
                        for x in l..r {
                            let Some(p) = sample(x, y, false) else {
                                continue;
                            };
                            let d = (p.x - ll).min(rr - p.x).min(p.y - tt).min(bb - p.y);
                            if d > -0.5 {
                                // Integrate only the boundary band. The circular distance
                                // leaves room for both chord error and device snapping.
                                let amount = match distance(local, radii, p.x, p.y) {
                                    v if v < -2. => 1.,
                                    v if v > 2. => continue,
                                    _ => (0.5 + d).min(1.) * mask.area(x as f32, y as f32),
                                };
                                blend_single(
                                    &mut self.pixels[y as usize * stride + x as usize],
                                    src,
                                    amount,
                                );
                            }
                        }
                    }
                    stats.painted += 1;
                    continue;
                }
                let widths = widths(self.layout.layout(cmd.node.1).unwrap().border, self.scale);
                // An opaque border matching the fill shares its outer coverage.
                // Painting it twice would darken the antialiased silhouette.
                let patterned = n.border_pattern != OutlinePattern::Solid;
                let image = panel_image(n, local, widths, self.scale)?;
                let stroke = if !patterned
                    && image.is_none()
                    && n.gradient.is_none()
                    && n.border_colors.is_none()
                    && !n.separate_border_paint
                    && n.decoration.border == Some(ink)
                    && alpha(ink) == 255
                {
                    0.
                } else {
                    widths.into_iter().fold(0., f32::max)
                };
                // Native buttons stroke a rounded centerline.
                let button = !patterned
                    && image.is_none()
                    && !single
                    && n.inset_shadows.is_empty()
                    && widths == [self.scale; 4]
                    && stroke == self.scale
                    && radii == [2. * self.scale; 4]
                    && n.gradient.is_none()
                    && n.border_colors.is_none()
                    && alpha(ink) == 255
                    && n.decoration.border.is_some_and(|c| alpha(c) == 255)
                    && matches!(self.semantics(cmd.node), Some((_, Role::Button)));
                let radii = if button {
                    normalize_corners(
                        local.edges().map(|v| v as f32),
                        [radii[0] + stroke * 0.5; 4],
                    )
                } else {
                    radii
                };
                #[cfg(feature = "text-input")]
                let native_frame = n
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.web_rows.is_some_and(|v| v.2))
                    && !transformed
                    && !patterned
                    && image.is_none()
                    && n.gradient.is_none()
                    && n.border_colors.is_none()
                    && n.inset_shadows.is_empty()
                    && stroke > 0.
                    && widths == [stroke; 4]
                    && n.decoration.border.is_some();
                #[cfg(not(feature = "text-input"))]
                let native_frame = false;
                let bevel = native_frame
                    || !transformed
                        && (n.has_editor() || n.indicator.is_some())
                        && radii == [self.scale; 4]
                        && widths == [self.scale; 4];
                // Tangent quarters sharing a center form one semicircle.
                // A chord mesh introduces a kink where the two halves meet.
                let [tl, tr, br, bl] = radii;
                let hairline_arc = stroke == 1.
                    && [
                        (tl, bl, bb - tt),
                        (tr, br, bb - tt),
                        (tl, tr, rr - ll),
                        (bl, br, rr - ll),
                    ]
                    .iter()
                    .any(|&(a, b, extent)| a == b && 2. * a == extent);
                let ring = (!hairline_arc
                    && radii != [radii[0]; 4]
                    && stroke >= 1.
                    && !transformed
                    && widths == [stroke; 4]
                    // A side override may resolve to the same ink as the other sides.
                    && n.border_colors.is_none_or(|colors| colors == [colors[0]; 4]))
                .then(|| {
                    coverage::corner::Ring::new(local.edges().map(|v| v as f32), radii, stroke)
                });
                // A lone solid side is a strip clipped by the outer contour.
                // A circular inset would leave ink on the absent adjacent side.
                // Count transparent sides too: their widths still affect joins.
                let strip = !patterned
                    && !transformed
                    && radii != [0.; 4]
                    && widths.iter().filter(|&&w| w > 0.).count() == 1;
                let inner = |x: f32, y: f32, d: f32| {
                    if strip {
                        let depth = match widths {
                            [w, _, _, _] if w > 0. => x - ll,
                            [_, w, _, _] if w > 0. => y - tt,
                            [_, _, w, _] if w > 0. => rr - x,
                            _ => bb - y,
                        };
                        return coverage::edge(d) * coverage::edge(stroke - depth);
                    }
                    if widths == [stroke; 4] {
                        return coverage::edge(d + stroke);
                    }
                    let [l, t, r, b] = local.edges().map(|v| v as f32);
                    let [a, c, e, f] = widths;
                    let bounds = [l + a, t + c, r - e, b - f];
                    if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
                        return 0.;
                    }
                    let corners = [a.max(c), e.max(c), e.max(f), a.max(f)];
                    let rs = std::array::from_fn(|i| (radii[i] - corners[i]).max(0.));
                    coverage::edge(distance_edges(bounds, rs, x, y).max(d))
                };
                let background = match n.gradient {
                    Some(GradientFill::Background(g)) => Some((g, g.colors(ink, self.accent))),
                    _ => None,
                };
                let source = single.then(|| {
                    premultiplied(
                        if alpha(ink) > 0 {
                            ink
                        } else {
                            n.decoration.border.unwrap()
                        },
                        accent,
                        n.opacity,
                    )
                });
                if let Some(src) = source
                    && alpha(ink) > 0
                    && !transformed
                    && radii == [0.; 4]
                {
                    for y in t..b {
                        let row = y as usize * stride;
                        for dst in &mut self.pixels[row + l as usize..row + r as usize] {
                            blend_single(dst, src, 1.);
                        }
                    }
                    stats.painted += 1;
                    continue;
                }
                // A background behind a transparent border is clipped to the
                // outer contour. An exact disk has a single implicit conic,
                // without the four separate corner mesh boundaries.
                let [x0, y0, x1, y1] = local.edges();
                let disk = !transformed
                    && radii == [radii[0]; 4]
                    && (x1 - x0) as f32 == 2. * radii[0]
                    && (y1 - y0) as f32 == 2. * radii[0];
                let disk_clip = disk
                    && stroke > 0.
                    && n.border_colors.map_or_else(
                        || n.decoration.border.is_some_and(|c| alpha(c) == 0),
                        |cs| cs.iter().all(|c| alpha(*c) == 0),
                    );
                // Avoid double coverage at the silhouette by ending the fill
                // on the centerline of the opaque stroke.
                let rect_dashes = n.border_pattern == OutlinePattern::Dashed
                    && radii == [0.; 4]
                    && widths == [stroke; 4]
                    && stroke > 0.;
                let dashed = if patterned && !rect_dashes && stroke > 0. && widths == [stroke; 4] {
                    Some(
                        OuterOutline {
                            clip,
                            ink,
                            width: stroke,
                            edges: local.edges().map(|x| x as f32),
                            radii,
                        }
                        .stroke_mask(n.border_pattern, n.inverse)?,
                    )
                } else {
                    None
                };
                // Restrict translated ring coverage to a promoted running animation.
                let moving = stroke >= 1.
                    && transformed
                    && n.world.is_translate()
                    && (n.world.tx.fract() != 0. || n.world.ty.fract() != 0.)
                    && (translated_content || {
                        let mut key = Some(cmd.node.1);
                        while let Some(id) = key {
                            let h = Handle(self.id, id);
                            if self.hinted_transform_active(h) {
                                break;
                            }
                            key = self.layout.parent(id);
                        }
                        key.is_some()
                    });
                let uniform_ring = !patterned
                    && image.is_none()
                    && !button
                    && !bevel
                    && !single
                    && (!transformed
                        || moving
                        || (n.world.is_translate()
                            && n.world.tx.fract() == 0.
                            && n.world.ty.fract() == 0.))
                    && stroke >= 1.
                    && widths == [stroke; 4]
                    && radii == [radii[0]; 4]
                    && radii[0] >= stroke
                    && n.gradient.is_none();
                let concentric = uniform_ring
                    && n.border_colors.map_or_else(
                        || n.decoration.border.is_some_and(|c| alpha(c) == 255),
                        |cs| cs.iter().all(|c| alpha(*c) == 255),
                    );
                // A rounded, opaque ring with different inks is clipped per side.
                // Keep degenerate inner arcs (smaller than a pixel diagonal)
                // and transformed boxes on the original coverage path.
                let miters = n.border_colors.filter(|cs| {
                    concentric
                        && !transformed
                        && alpha(ink) == 255
                        && radii[0] - stroke >= std::f32::consts::SQRT_2
                        && n.inset_shadows.is_empty()
                        && *cs != [cs[0]; 4]
                });
                // At a uniform rim at least one pixel wide, the outer AA
                // band cannot overlap the inner edge. Mask the combined
                // border and fill once to avoid darkening the silhouette.
                let rim_pixel = if uniform_ring && alpha(ink) > 0 {
                    let border = match n.border_colors {
                        Some(cs) => cs.iter().all(|c| *c == cs[0]).then_some(cs[0]),
                        None => n.decoration.border,
                    };
                    border.filter(|c| (1..255).contains(&alpha(*c))).map(|c| {
                        let fill = premultiplied(ink, accent, 1.);
                        let rim = premultiplied(c, accent, 1.);
                        std::array::from_fn(|i| {
                            (u32::from(rim[i])
                                + (u32::from(fill[i]) * (255 - u32::from(rim[3])) + 127) / 255)
                                .min(255) as u8
                        })
                    })
                } else {
                    None
                };
                let padding_arc = rim_pixel
                    .filter(|_| radii[0] > stroke && radii[0].fract() == 0. && stroke.fract() == 0.)
                    .map(|_| coverage::PaddingArc::new(radii[0] - stroke));
                // Composite concentric inset rings before the border.
                let clear_border = n.border_colors.map_or_else(
                    || n.decoration.border.is_some_and(|c| alpha(c) == 0),
                    |cs| cs.iter().all(|c| alpha(*c) == 0),
                );
                let transparent_rim = uniform_ring && clear_border;
                // Borderless rounded boxes also clip each inset layer to the corner conic.
                let rounded_inset = !transformed
                    && radii[0] > 0.
                    && radii == [radii[0]; 4]
                    && widths == [0.; 4]
                    && !single
                    && !bevel
                    && !button
                    && n.gradient.is_none();
                let rings = (concentric || transparent_rim || rounded_inset)
                    && !n.inset_shadows.is_empty()
                    && n.inset_shadows.iter().all(|s| {
                        s.x == 0.
                            && s.y == 0.
                            && s.blur == 0.
                            && s.spread >= 0.
                            && (rounded_inset || s.spread * self.scale + stroke <= radii[0])
                    });
                let phase_candidate = transformed
                    && n.world.is_translate()
                    && ((n.world.tx.fract() != 0.) != (n.world.ty.fract() != 0.))
                    && image.is_none()
                    && n.gradient.is_none()
                    && !button
                    && !bevel
                    && !patterned
                    && n.inset_shadows.is_empty()
                    && n.shadows().is_empty();
                let phase_rim = if phase_candidate
                    && radii == [radii[0]; 4]
                    && alpha(ink) == 255
                    && (widths == [0.; 4] || clear_border)
                    && let Some(edges) = self.filtered_text_edges(commands, index)
                {
                    // A transparent border exposes the same fill as a bare edge.
                    Some((premultiplied(ink, accent, 1.), [0; 4], 0., edges))
                } else if phase_candidate
                    && !self.effects.contains_key(&cmd.node)
                    && (concentric || (stroke == 0. && widths == [0.; 4] && radii == [radii[0]; 4]))
                    && self.hinted_transform_active(cmd.node)
                    && commands[index + 1..n.end.min(commands.len())]
                        .iter()
                        .any(|child| {
                            let visual = &self.nodes[&child.node.1].visual;
                            matches!(visual, Visual::Text(text, ..) if !text.trim().is_empty())
                        })
                {
                    let color = match n.border_colors {
                        Some(cs) => cs.iter().all(|v| *v == cs[0]).then_some(cs[0]),
                        None => n.decoration.border,
                    };
                    color.or((stroke == 0.).then_some(ink)).map(|c| {
                        (
                            premultiplied(ink, accent, 1.),
                            premultiplied(c, accent, 1.),
                            stroke,
                            [true; 2],
                        )
                    })
                } else {
                    None
                };
                let filtered_rim =
                    moving && transparent_rim && self.fractional_filter_motion(cmd.node);
                if rings {
                    inset = None;
                }
                // For a solid box with concentric edges, every pixel between
                // the two corner bands has the same coverage on a scanline.
                // Use the original edge equations for fractional strokes.
                let band = if !patterned
                    && image.is_none()
                    && !rings
                    && !transformed
                    && !single
                    && alpha(ink) == 255
                    && n.gradient.is_none()
                    && n.border_colors.is_none()
                    && radii == [radii[0]; 4]
                    && widths == [widths[0]; 4]
                {
                    let [x0, y0, x1, y1] = local.edges();
                    let margin = (radii[0].min((y1 - y0) as f32 * 0.5).max(stroke).ceil() as i32)
                        .saturating_add(1);
                    let a = x0.saturating_add(margin).max(l);
                    let z = x1.saturating_sub(margin).min(r);
                    (a < z).then_some((a, z))
                } else {
                    None
                };
                for y in t..b {
                    let (a, z) = if let Some((a, z)) = band {
                        // Between the corner bands a borderless convex box
                        // covers the full clipped scanline, including both ends.
                        let [x0, y0, x1, y1] = local.edges();
                        if stroke == 0.
                            && l >= x0
                            && r <= x1
                            && (y - y0).min(y1 - y - 1) as f32 >= radii[0]
                        {
                            let row = y as usize * stride;
                            self.pixels[row + l as usize..row + r as usize]
                                .fill(solid(ink, accent));
                            continue;
                        }
                        let px = a as f32 + 0.5;
                        let py = y as f32 + 0.5;
                        let d = distance(local, radii, px, py);
                        let mut color = solid(ink, accent);
                        if stroke > 0.
                            && let Some(border) = n.decoration.border
                        {
                            blend(&mut color, border, accent, 1. - inner(px, py, d));
                        }
                        let offset = y as usize * stride;
                        self.pixels[offset + a as usize..offset + z as usize].fill(color);
                        (a, z)
                    } else {
                        (r, r)
                    };
                    for x in (l..a).chain(z..r) {
                        let Some(p) = sample(x, y, false) else {
                            continue;
                        };
                        if let Some(edges) = contour {
                            let d = distance_edges(edges, radii, p.x, p.y);
                            let amount = coverage::edge(d / footprint[0].max(footprint[1]));
                            let dst = &mut self.pixels[y as usize * stride + x as usize];
                            if let Some(src) = source {
                                blend_single(dst, src, amount);
                            } else {
                                blend(dst, ink, accent, amount);
                            }
                            continue;
                        }
                        if let Some((fill, rim, edge_stroke, edges)) = phase_rim {
                            let (near, far, cross) = if n.world.tx.fract() != 0. {
                                (p.x - ll, rr - p.x, (p.y - tt).min(bb - p.y))
                            } else {
                                (p.y - tt, bb - p.y, (p.x - ll).min(rr - p.x))
                            };
                            let c = near.min(far) + 0.5;
                            if c > 0.
                                && c < 1.
                                && cross >= radii[0].max(edge_stroke)
                                && edges[usize::from(far < near)]
                            {
                                let src = translated_edge(fill, rim, edge_stroke, c, far < near);
                                blend_single(
                                    &mut self.pixels[y as usize * stride + x as usize],
                                    src,
                                    c,
                                );
                                continue;
                            }
                        }
                        if image.is_none()
                            && animated_panel
                            && radii == [radii[0]; 4]
                            && stroke == 0.
                        {
                            let mut a = 0.;
                            let u = p.x - 0.5;
                            let v = p.y - 0.5;
                            for yy in [v.floor(), v.floor() + 1.] {
                                for xx in [u.floor(), u.floor() + 1.] {
                                    let weight = (1. - (u - xx).abs()) * (1. - (v - yy).abs());
                                    a += weight
                                        * coverage::edge(distance(
                                            local,
                                            radii,
                                            xx + 0.5,
                                            yy + 0.5,
                                        ));
                                }
                            }
                            let dst = &mut self.pixels[y as usize * stride + x as usize];
                            if let Some(src) = source {
                                blend_single(dst, src, a);
                            } else {
                                blend(dst, ink, accent, a);
                            }
                            continue;
                        }
                        if let Some(src) = source {
                            let d = distance(local, radii, p.x, p.y);
                            let mut coverage = if let Some(quad) = &fringe {
                                quad.coverage([x as f32 + 0.5, y as f32 + 0.5])
                            } else if aa_rect {
                                let dx = (p.x - ll).min(rr - p.x) / footprint[0];
                                let dy = (p.y - tt).min(bb - p.y) / footprint[1];
                                (0.5 + dx.min(dy)).clamp(0., 1.)
                            } else if alpha(ink) > 0 {
                                coverage::path_cover(
                                    local.edges().map(|v| v as f32),
                                    radii,
                                    p.x,
                                    p.y,
                                    d,
                                    arc_tile,
                                )
                            } else {
                                coverage::edge(d)
                            };
                            if alpha(ink) == 0 {
                                coverage -= inner(p.x, p.y, d);
                            }
                            blend_single(
                                &mut self.pixels[y as usize * stride + x as usize],
                                src,
                                coverage,
                            );
                            continue;
                        }
                        let ink = if let Some((g, colors)) = &background {
                            g.sample(
                                local,
                                p.x,
                                p.y,
                                colors,
                                n.gradient_dither.then(|| gradient_threshold(x, y, tile)),
                            )
                        } else if let Some(GradientFill::Linear(g)) = n.gradient {
                            g.sample(local, p.x, p.y, self.accent, gradient_threshold(x, y, tile))
                        } else {
                            ink
                        };
                        let ink = if let Some(img) = &image {
                            background_pixel(ink, filtered(img, p.x - ll, p.y - tt), accent)
                        } else {
                            ink
                        };
                        if radii == [0.; 4]
                            && n.decoration.border.is_none()
                            && n.border_colors.is_none()
                        {
                            let coverage = if let Some(quad) = &fringe {
                                quad.coverage([x as f32 + 0.5, y as f32 + 0.5])
                            } else if rotated || aa_rect {
                                let horizontal = (p.x - ll).min(rr - p.x) / footprint[0];
                                let vertical = (p.y - tt).min(bb - p.y) / footprint[1];
                                (0.5 + horizontal.min(vertical)).clamp(0., 1.)
                            } else {
                                1.
                            };
                            blend(
                                &mut self.pixels[y as usize * stride + x as usize],
                                ink,
                                self.accent,
                                coverage,
                            );
                            continue;
                        }
                        let d = distance(local, radii, p.x, p.y);
                        let dst = &mut self.pixels[y as usize * stride + x as usize];
                        if native_frame {
                            // The unstyled text field has a hard-edged rounded
                            // centerline, inset by half the snapped stroke.
                            let radius = (2. * self.scale).floor().max(1.) + stroke * 0.5;
                            let d = distance(local, [radius; 4], p.x, p.y);
                            if d <= 0. {
                                let color = if d > -stroke {
                                    n.decoration.border.unwrap()
                                } else {
                                    ink
                                };
                                blend(dst, color, self.accent, 1.);
                            }
                            continue;
                        }
                        let cover = if disk_clip && d.abs() < 1. {
                            let radius = radii[0];
                            let dx = p.x - x0 as f32 - radius;
                            let dy = p.y - y0 as f32 - radius;
                            conic_clip([p.x, p.y], [dx, dy], radius, d)
                        } else if concentric
                            || (!transformed && stroke >= 1. && radii != [radii[0]; 4] && {
                                let xi = if p.x - ll < rr - p.x { 0 } else { 2 };
                                let yi = if p.y - tt < bb - p.y { 1 } else { 3 };
                                widths[xi] == stroke
                                    && widths[yi] == stroke
                                    && n.border_colors.map_or_else(
                                        || n.decoration.border.is_some_and(|c| alpha(c) == 255),
                                        |colors| {
                                            alpha(colors[if xi == 0 { 3 } else { 1 }]) == 255
                                                && alpha(colors[yi - 1]) == 255
                                        },
                                    )
                            })
                        {
                            // Clip the fill to the centerline of the adjacent opaque
                            // sides, even if the opposite side has a different color.
                            let half = stroke * 0.5;
                            coverage::path_cover(
                                [ll + half, tt + half, rr - half, bb - half],
                                radii.map(|r| (r - half).max(0.)),
                                p.x,
                                p.y,
                                d + half,
                                arc_tile,
                            )
                        } else if stroke == 0. {
                            coverage::path_cover(
                                local.edges().map(|v| v as f32),
                                radii,
                                p.x,
                                p.y,
                                d,
                                arc_tile,
                            )
                        } else {
                            coverage::edge(d)
                        };
                        // The filtered surface clips its antialiased fill again at the transparent rim.
                        let cover = if filtered_rim { cover * cover } else { cover };
                        if bevel
                            && (p.x - ll).min(rr - p.x) + (p.y - tt).min(bb - p.y)
                                < 1.5 * self.scale
                        {
                            continue;
                        }
                        if button && cover > 0. && d > -stroke - 0.5 {
                            // Native buttons fill the centerline path before stroking it.
                            let face = coverage::edge(d + stroke * 0.5);
                            let rim = coverage::band(d, d + stroke);
                            let border = n.decoration.border.unwrap();
                            if rim >= 1. {
                                *dst = solid(border, accent);
                            } else if n.disabled && n.themed_button {
                                let layer = coverage::gray_layers(&[
                                    (169, 51, face),
                                    (239, 77, face),
                                    (118, 77, rim),
                                ]);
                                let pixel =
                                    [layer.red(), layer.green(), layer.blue(), layer.alpha()];
                                blend_single(dst, pixel, 1.);
                            } else {
                                blend_single(dst, premultiplied(ink, accent, 1.), face);
                                blend_single(dst, premultiplied(border, accent, 1.), rim);
                            }
                            continue;
                        }
                        if cover > 0. && cover < 1. {
                            if let Some(pixel) = rim_pixel {
                                blend_single(dst, pixel, cover);
                                continue;
                            }
                            let color = premultiplied(ink, self.accent, 1.);
                            if stroke == 0. && radii != [radii[0]; 4] {
                                let src = mesh_source(color, cover);
                                blend_premul(dst, src, 1., 255 - u32::from(src[3]));
                            } else {
                                blend_single(dst, color, cover);
                            }
                        } else {
                            blend(dst, ink, self.accent, cover);
                        }
                        if rings {
                            // The rounded padding clip uses the implicit circle gradient over a fragment quad.
                            let [x0, y0, x1, y1] = local.edges();
                            let radius = radii[0];
                            let axis = |v: f32, l: i32, r: i32| {
                                (v - (r as f32 - radius)).max(0.)
                                    + (v - (l as f32 + radius)).min(0.)
                            };
                            let dx = axis(p.x, x0, x1);
                            let dy = axis(p.y, y0, y1);
                            // A transparent rim exposes the padding clip's AA fringe. The
                            // raster quad extends half a pixel and excludes its far edges.
                            let inset = stroke - 0.5;
                            let outer = if transparent_rim
                                && !transformed
                                && (!(ll + inset..rr - inset).contains(&p.x)
                                    || !(tt + inset..bb - inset).contains(&p.y))
                            {
                                0.
                            } else if dx != 0. && dy != 0. {
                                conic_clip([p.x, p.y], [dx, dy], radius - stroke, d + stroke)
                            } else {
                                coverage::edge(d + stroke)
                            };
                            for shadow in n.inset_shadows.iter().rev() {
                                let inset_width = stroke + shadow.spread * self.scale;
                                let inside = if inset_width <= radius {
                                    coverage::edge(d + inset_width)
                                } else {
                                    coverage::edge(
                                        inset_width
                                            - (p.x - ll).min(rr - p.x).min(p.y - tt).min(bb - p.y),
                                    )
                                };
                                if outer > inside {
                                    blend_single(
                                        dst,
                                        premultiplied(shadow.color, accent, 1.),
                                        outer - inside,
                                    );
                                }
                            }
                        }
                        let edge = if d.abs() < 1. || (d + stroke).abs() < 1. {
                            ring.as_ref().and_then(|ring| ring.sample(p.x, p.y))
                        } else {
                            None
                        };
                        let coverage = edge.unwrap_or_else(|| {
                            if let Some(arc) = &padding_arc
                                && (d + stroke).abs() < 1.
                            {
                                let x = radii[0] - (p.x - ll).min(rr - p.x);
                                let y = (p.y - tt).min(bb - p.y);
                                if x > 0. && y < radii[0] && y >= stroke {
                                    return 1. - arc.sample(x, y - stroke);
                                }
                            }
                            coverage::edge(d) - inner(p.x, p.y, d)
                        });
                        let coverage = if rect_dashes {
                            // Restart each side with a full dash and distribute gaps evenly.
                            let on = |p: f32, span: f32| {
                                let dash = 3. * stroke;
                                let gaps = ((span - dash) / (5. * stroke)).round();
                                gaps < 1. || p.rem_euclid((span - dash) / gaps) < dash
                            };
                            if (p.y - tt).min(bb - p.y) < stroke && on(p.x - ll, rr - ll)
                                || (p.x - ll).min(rr - p.x) < stroke && on(p.y - tt, bb - tt)
                            {
                                coverage
                            } else {
                                0.
                            }
                        } else if let Some(mask) = &dashed {
                            mask.pixel((x - l) as u32, (y - t) as u32).unwrap().alpha() as f32
                                / 255.
                        } else {
                            coverage
                        };
                        if coverage > 0.
                            && let Some(cs) = miters
                        {
                            let dx = (p.x - ll).min(rr - p.x);
                            let dy = (p.y - tt).min(bb - p.y);
                            let h = if p.y - tt < bb - p.y { 0 } else { 2 };
                            let v = if p.x - ll < rr - p.x { 3 } else { 1 };
                            if dx.max(dy) < radii[0]
                                && solid(cs[h], self.accent) != solid(cs[v], self.accent)
                            {
                                // Blink BoxBorderPainter::ClipBorderSidePolygon:
                                // dissimilar miter modes extend the soft clip along
                                // the side by 0.1 logical pixels before projection.
                                let clip = |side: usize, adjacent: usize, offset: f32| {
                                    let extension = if solid(cs[side], self.accent)
                                        == solid(cs[adjacent ^ 2], self.accent)
                                    {
                                        0.1 * self.scale
                                    } else {
                                        0.
                                    };
                                    coverage
                                        * coverage::edge(
                                            (offset - extension) * std::f32::consts::FRAC_1_SQRT_2,
                                        )
                                };
                                blend(dst, cs[h], self.accent, clip(h, v, dy - dx));
                                blend(dst, cs[v], self.accent, clip(v, h, dx - dy));
                                continue;
                            }
                        }
                        if stroke > 0.
                            && coverage > 0.
                            && let Some(color) = n
                                .border_colors
                                .map(|colors| {
                                    border_ink(
                                        colors,
                                        local,
                                        widths,
                                        p,
                                        self.accent,
                                        !transformed && radii == [0.; 4],
                                    )
                                })
                                .or(n.decoration.border)
                        {
                            if edge.is_some() {
                                let src =
                                    mesh_source(premultiplied(color, self.accent, 1.), coverage);
                                blend_premul(dst, src, 1., 255 - u32::from(src[3]));
                            } else if alpha(ink) == 0 && n.border_colors.is_none() && coverage < 1.
                            {
                                blend_single(dst, premultiplied(color, self.accent, 1.), coverage);
                            } else {
                                blend(dst, color, self.accent, coverage);
                            }
                        }
                    }
                }
                if !n.has_editor() && !text_border {
                    stats.painted += 1;
                    continue;
                }
            }
            if let Visual::Panel(ink, 0.) = n.visual
                && !n.native
                && !n.has_editor()
            {
                let rgb = solid(ink, self.accent);
                clear = pristine && rgb == base.unwrap_or(background);
                if !clear && (cmd.node.1 != self.root || base.is_none()) {
                    let [l, t, r, b] = clip.edges();
                    for j in t..b {
                        let row = j as usize * stride;
                        self.pixels[row + l as usize..row + r as usize].fill(rgb);
                    }
                }
                stats.painted += 1;
                continue;
            }
            #[cfg(windows)]
            let [x, y, _, _] = local.edges();
            let text_start = (self.render_timing
                && (n.has_editor() || matches!(n.visual, Visual::Text(..))))
            .then(std::time::Instant::now);
            #[cfg(windows)]
            if transformed
                && matches!(n.visual, Visual::Text(..))
                && !n.has_editor()
                && n.text_shadows.is_none()
                && n.selected_text.is_none()
                && n.prefix.is_none()
                && ancestors.iter().all(|&(m, [l, t, r, b])| {
                    let [x, y, right, bottom] = clip.edges();
                    m.kx == 0.
                        && m.ky == 0.
                        && m.sx > 0.
                        && m.sy > 0.
                        && (x as f32 + 0.5) * m.sx + m.tx >= l
                        && (y as f32 + 0.5) * m.sy + m.ty >= t
                        && (right as f32 - 0.5) * m.sx + m.tx < r
                        && (bottom as f32 - 0.5) * m.sy + m.ty < b
                })
                && n.world.sx == n.world.sy
                && (0.0..1.).contains(&n.world.sx)
                && n.world.kx == 0.
                && n.world.ky == 0.
                && {
                    let mut key = Some(cmd.node.1);
                    while let Some(id) = key {
                        let h = Handle(self.id, id);
                        if self.hinted_transform_active(h) {
                            break;
                        }
                        key = self.layout.parent(id);
                    }
                    key.is_some()
                }
            {
                let scale = self.scale * n.world.sx;
                let ox = (n.layout_bounds[0] + n.text_insets[0]) * scale + n.world.tx;
                let oy = (n.layout_bounds[1] + n.text_insets[1]) * scale + n.world.ty;
                if let Some(layer) = lcd::Layer::build(
                    n,
                    &mut self.fonts,
                    scale,
                    n.label_width(scale),
                    true,
                    [ox - ox.round(), oy - oy.round()],
                    self.accent,
                ) {
                    let touched = layer.paint(
                        &mut self.pixels,
                        stride,
                        clip,
                        [ox.round() as i32, oy.round() as i32],
                    );
                    clear = pristine && !text_border && !touched;
                    stats.painted += 1;
                    stats.rasterized += 1;
                    if let Some(t) = text_start {
                        stats.text_paint_time += t.elapsed();
                    }
                    continue;
                }
            }
            #[cfg(windows)]
            // A translated compositing surface keeps its glyph raster scale.
            // Preserve horizontal subpixel phase and snap the baseline once.
            let hinted_translation =
                transformed && n.world.is_translate() && matches!(n.visual, Visual::Text(..)) && {
                    let mut key = Some(cmd.node.1);
                    while let Some(id) = key {
                        if self.compositing_hints.contains(&Handle(self.id, id)) {
                            break;
                        }
                        key = self.layout.parent(id);
                    }
                    key.is_some()
                };
            #[cfg(windows)]
            let filtered_glyphs =
                translated_content && ancestors.iter().all(|(m, _)| m.is_translate());
            // A whole-device-pixel translation preserves the raster grid even
            // without a promoted layer. Do not bypass transformed child clips.
            #[cfg(windows)]
            let translated = hinted_translation
                || filtered_glyphs
                || (transformed
                    && n.world.is_translate()
                    && n.world.tx.fract() == 0.
                    && n.world.ty.fract() == 0.
                    && ancestors.is_empty());
            #[cfg(windows)]
            if let Visual::Text(_, _, _, ink) = &n.visual
                && (!transformed || translated)
                && !n.has_editor()
                && n.text_shadows.is_none()
                && n.selected_text.is_none()
                && (alpha(*ink) == 255 || n.runs.is_empty())
            {
                let [left, top, _] = n.text_insets.map(|v| (v * self.scale).round() as i32);
                #[cfg(feature = "skia-glyphs")]
                if inline_skia
                    && !transformed
                    && n.plain_label()
                    && !text_border
                    && n.opacity == 1.
                    && skia_cpu::label(
                        &mut self.pixels,
                        stride,
                        clip,
                        n,
                        &mut self.fonts,
                        self.scale,
                        [x + left, y + top],
                        *ink,
                        self.accent,
                    )
                {
                    stats.skia_draws[1] += 1;
                    stats.painted += 1;
                    clear = false;
                    if let Some(t) = text_start {
                        stats.text_paint_time += t.elapsed();
                    }
                    continue;
                }
                let width = n.label_width(self.scale);
                // Keep glyph phase on both mattes. Channel-specific LCD masks
                // cannot be reconstructed as a single alpha for a later backdrop.
                let grayscale = pass.is_some()
                    || groups
                        .iter()
                        .any(|g| g.mask.as_ref().is_some_and(|m| m.radial.is_some()))
                    || n.gray_foreground
                    || !hinted_translation
                        && groups.iter().any(|g| {
                            g.backdrop
                                .as_ref()
                                .is_some_and(|(_, _, opacity)| *opacity < 1.)
                        });
                // Retain the unsnapped text origin relative to the raster box.
                let mut offset = n.lcd_offset(self.scale);
                if translated {
                    let tx = n.world.tx + n.paint_shift;
                    offset[0] += tx - tx.round();
                }
                if n.lcd_layer.as_ref().is_none_or(|cache| {
                    cache.grayscale != grayscale || cache.width != width || cache.offset != offset
                }) {
                    let layer = self
                        .fonts
                        .lcd
                        .reuse(n, self.scale, width, grayscale, offset)
                        .or_else(|| {
                            let layer = lcd::Layer::build(
                                n,
                                &mut self.fonts,
                                self.scale,
                                width,
                                grayscale,
                                offset,
                                self.accent,
                            );
                            stats.rasterized += usize::from(layer.is_some());
                            layer
                        });
                    self.nodes.get_mut(&cmd.node.1).unwrap().lcd_layer = layer.map(Box::new);
                }
                if let Some(layer) = &self.nodes[&cmd.node.1].lcd_layer {
                    let (x, y) = if translated {
                        let n = &self.nodes[&cmd.node.1];
                        let snap = |v: f32| ((v + 0.5).floor() * self.scale).round() as i32;
                        (
                            snap(n.layout_bounds[0])
                                .saturating_add((n.world.tx + n.paint_shift).round() as i32),
                            snap(n.layout_bounds[1]).saturating_add(n.world.ty.round() as i32),
                        )
                    } else {
                        (x, y)
                    };
                    let mut clip = clip;
                    if filtered_glyphs && !hinted_translation {
                        // Match the fallback sampler's half-open pixel-center test.
                        // Rounded masks are applied when the group is composited.
                        let [mut l, mut t, mut r, mut b] = clip.edges();
                        for &(m, [x0, y0, x1, y1]) in &ancestors {
                            let edge = |v: f32, d: f32| (v - d - 0.5).ceil() as i32;
                            l = l.max(edge(x0, m.tx));
                            t = t.max(edge(y0, m.ty));
                            r = r.min(edge(x1, m.tx));
                            b = b.min(edge(y1, m.ty));
                        }
                        let Some(rect) = Rect::new(l, t, r, b) else {
                            continue;
                        };
                        clip = rect;
                    }
                    let clip = if self.nodes[&cmd.node.1].prefix.is_some() {
                        let Some(rect) = clip.intersection(cmd.bounds) else {
                            continue;
                        };
                        rect
                    } else {
                        clip
                    };
                    let touched = layer.paint(&mut self.pixels, stride, clip, [x + left, y + top]);
                    clear = pristine && !text_border && !touched;
                    stats.painted += 1;
                    if let Some(t) = text_start {
                        stats.text_paint_time += t.elapsed();
                    }
                    continue;
                }
            }
            // A fallback pixmap is limited to its own box even when the LCD
            // glyphs would have covered a fractional edge outside that box.
            let fringe = self.nodes[&cmd.node.1].vector_fringe();
            let local = fringe.unwrap_or(local);
            let [x, y, _, _] = local.edges();
            #[cfg(windows)]
            let Some(clip) = clip.intersection(fringe.unwrap_or(cmd.bounds)) else {
                // A layer's inherited clip can cover the entire window even
                // when its raster box misses the damage. Editors and text
                // borders may already have painted underneath this layer.
                clear = pristine && panel.is_none() && !self.nodes[&cmd.node.1].has_editor();
                continue;
            };
            // Recheck on paint for editors returning from a culled subtree.
            #[cfg(all(windows, feature = "text-input"))]
            if self.nodes[&cmd.node.1].has_editor() {
                let gray = self.overlay_editors.binary_search(&index).is_ok();
                let node = self.nodes.get_mut(&cmd.node.1).unwrap();
                let e = node.editor.as_mut().unwrap();
                if e.grayscale_layer != gray {
                    e.grayscale_layer = gray;
                    node.layer = None;
                }
            }
            // Keep the SVG viewport in local coordinates but rasterize its paths
            // at the animated device phase. Filtering the snapped bitmap again
            // softens both sides of diagonal strokes and holes.
            #[cfg(feature = "svg")]
            let n = &self.nodes[&cmd.node.1];
            #[cfg(feature = "svg")]
            if transformed
                && n.world.is_translate()
                && (n.world.tx.fract() != 0. || n.world.ty.fract() != 0.)
                && let Visual::Picture(image) = &n.visual
                && let Source::Vector(_, viewport, _) = image.0.as_ref()
                && n.surface_base.is_none()
                && n.image_background.is_none()
                && n.image_box.is_none()
                && n.decoration.border.is_none()
                && n.border_colors.is_none()
                && n.clip_radius == 0.
                && n.fit != ImageFit::Cover
                && std::iter::successors(Some(cmd.node.1), |id| self.layout.parent(*id)).any(|id| {
                    let h = Handle(self.id, id);
                    self.hinted_transform_active(h)
                })
            {
                #[cfg(not(windows))]
                let Some(clip) = clip.intersection(cmd.bounds) else {
                    continue;
                };
                let [l, t, r, b] = cmd.bounds.edges();
                let mut layer = Pixmap::new(r.abs_diff(l), b.abs_diff(t)).ok_or(Error::Surface)?;
                let [_, _, x2, y2] = local.edges();
                let (w, h) = ((x2 - x) as f32, (y2 - y) as f32);
                let natural = image.intrinsic_size();
                let mut tr = n.fit.mapping(w, h, natural, self.scale, n.image_position);
                if n.fit == ImageFit::Stretch
                    && let Some(viewport) = viewport
                {
                    tr = viewport.mapping(natural, [w, h]);
                }
                primitives::images::draw_svg(
                    image,
                    tr.post_translate(
                        (x - l) as f32 + n.world.tx + phase,
                        (y - t) as f32 + n.world.ty,
                    ),
                    &mut layer,
                );
                let [left, top, right, bottom] = clip.edges();
                for j in top..bottom {
                    for i in left..right {
                        if sample(i, j, false).is_none() {
                            continue;
                        }
                        let c = layer.pixels()
                            [(j - t) as usize * layer.width() as usize + (i - l) as usize]
                            .demultiply();
                        blend(
                            &mut self.pixels[j as usize * stride + i as usize],
                            Ink::Rgba(u32::from_be_bytes([
                                c.red(),
                                c.green(),
                                c.blue(),
                                c.alpha(),
                            ])),
                            self.accent,
                            1.,
                        );
                    }
                }
                stats.painted += 1;
                continue;
            }
            let density = self.prepare_layer(cmd, local, transformed, focused, stats, true)?;
            stats.painted += 1;
            let pixmap = self.nodes[&cmd.node.1].layer.as_ref().unwrap();
            let w = pixmap.width();
            let layer = pixmap.pixels();
            let [left, top, right, bottom] = clip.edges();
            if transformed {
                for j in top..bottom {
                    for i in left..right {
                        let Some(p) = sample(i, j, false) else {
                            continue;
                        };
                        let c = filtered(
                            pixmap,
                            (p.x - x as f32) * density as f32,
                            (p.y - y as f32) * density as f32,
                        );
                        let ink = Ink::Rgba(u32::from_be_bytes([
                            c.red(),
                            c.green(),
                            c.blue(),
                            c.alpha(),
                        ]));
                        blend(
                            &mut self.pixels[j as usize * stride + i as usize],
                            ink,
                            self.accent,
                            1.,
                        );
                    }
                }
                if let Some(t) = text_start {
                    stats.text_paint_time += t.elapsed();
                }
                continue;
            }
            for j in top..bottom {
                let start = j.abs_diff(y) as usize * w as usize + left.abs_diff(x) as usize;
                let offset = j as usize * stride;
                let dst = &mut self.pixels[offset + left as usize..offset + right as usize];
                // A premultiplied transparent texel is all zeros. Skip entire
                // transparent spans before entering the scalar blend loop.
                let len = dst.len().min(layer.len() - start);
                for (index, block) in dst[..len].chunks_mut(32).enumerate() {
                    let pos = start + index * 32;
                    if block.len() == 32 && pixmap.data()[pos * 4..pos * 4 + 128] == [0u8; 128] {
                        continue;
                    }
                    for (to, p) in block.iter_mut().zip(&layer[pos..]) {
                        if p.alpha() == 0 {
                            continue;
                        }
                        if p.alpha() == 255 {
                            *to = (u32::from(p.red()) << 16)
                                | (u32::from(p.green()) << 8)
                                | u32::from(p.blue());
                            continue;
                        }
                        let a = 255 - u32::from(p.alpha());
                        let mix = |c: u8, shift: u32| {
                            u32::from(c) + (((*to >> shift) & 255) * a + 127) / 255
                        };
                        *to =
                            (mix(p.red(), 16) << 16) | (mix(p.green(), 8) << 8) | mix(p.blue(), 0);
                    }
                }
            }
            #[cfg(all(windows, feature = "text-input"))]
            {
                let n = &self.nodes[&cmd.node.1];
                if let Some(bounds) = n.editor.as_ref().and_then(|e| e.lcd_clip)
                    && let Some(glyphs) = &n.lcd_layer
                {
                    let [l, t, r, b] = bounds.edges();
                    if let Some(region) =
                        Rect::new(x + l, y + t, x + r, y + b).and_then(|r| r.intersection(clip))
                    {
                        glyphs.paint_over_field(&mut self.pixels, stride, region, [x, y], pixmap);
                    }
                }
            }
            if let Some(t) = text_start {
                stats.text_paint_time += t.elapsed();
            }
        }
        Ok(())
    }
}

// Only restart shaping after a measured wrap at a context-independent
// boundary. Leave contextual scripts and bidi paragraphs together.
#[cfg(feature = "large-editor")]
type WrapKey = (Option<Rc<Shaping>>, TextStyle, f32, u16, f32, f32);
#[cfg(feature = "large-editor")]
#[derive(Default)]
pub(super) struct WrapIndex {
    key: Option<WrapKey>,
    safe: Option<bool>,
    // Ordered global byte offsets of restartable visual lines and their ranks.
    points: Vec<(usize, usize)>,
    scanned: usize,
}
#[cfg(feature = "large-editor")]
impl WrapIndex {
    fn independent(s: &str) -> bool {
        s.chars().all(|c| c.is_ascii() || matches!(c,'\u{3400}'..='\u{9fff}'|'\u{3000}'..='\u{303f}'|'\u{1f300}'..='\u{1faff}'|'\u{200d}'|'\u{fe0f}'|'\u{300}'..='\u{36f}'))
    }
    pub(super) fn invalidate(&mut self, at: usize, insert: &str) {
        if self.safe != Some(true) || !Self::independent(insert) {
            *self = Self::default();
            return;
        }
        let n = self.points.partition_point(|p| p.0 < at);
        // Reflow the preceding line as a changed word can now fit there.
        self.points.truncate(n.saturating_sub(1));
        self.scanned = self.points.last().map_or(0, |p| p.0);
    }
    fn slice(
        &mut self,
        s: &str,
        caret: usize,
        pad: usize,
        mut shape: impl FnMut(&str) -> Rc<Buffer>,
    ) -> (usize, std::ops::Range<usize>) {
        if !*self.safe.get_or_insert_with(|| Self::independent(s)) {
            return (0, 0..s.len());
        }
        let mut chunk = 4096;
        loop {
            let before = self.points.partition_point(|p| p.0 <= caret);
            let row = before.checked_sub(1).map_or(0, |i| self.points[i].1);
            let lower = self
                .points
                .partition_point(|p| p.1 <= row.saturating_sub(pad));
            let (start, first) = lower.checked_sub(1).map_or((0, 0), |i| self.points[i]);
            if let Some(end) = self.points.get(before + pad) {
                return (first, start..end.0);
            }
            if self.scanned == s.len() {
                return (first, start..s.len());
            }
            let (base, rank) = self.points.last().copied().unwrap_or_default();
            let mut end = s.floor_char_boundary((base + chunk).min(s.len()));
            if end < s.len() && !selection::boundary(s, end) {
                end = unicode_segmentation::GraphemeCursor::new(end, s.len(), true)
                    .prev_boundary(s, 0)
                    .ok()
                    .flatten()
                    .unwrap_or(base);
            }
            if end <= base {
                chunk = chunk.saturating_mul(2);
                continue;
            }
            let buf = shape(&s[base..end]);
            let old = self.points.len();
            // Exclude the unfinished last line and its lookahead.
            for (i, r) in buf
                .lines
                .iter()
                .enumerate()
                .take(buf.lines.len().saturating_sub(2))
                .skip(1)
            {
                let Some(c) = r.clusters.first() else {
                    continue;
                };
                let at = base + c.start;
                if at > base
                    && selection::boundary(s, at)
                    && (s.as_bytes()[at - 1] == b' '
                        || (s.as_bytes()[at - 1] >= 128 && s.as_bytes()[at] >= 128))
                {
                    self.points.push((at, rank + i));
                }
            }
            if end == s.len() {
                self.scanned = end
            } else if old == self.points.len() {
                chunk = chunk.saturating_mul(2)
            } else {
                self.scanned = self.points.last().unwrap().0;
                chunk = 4096
            }
        }
    }
}
/// Physical glyph (or solid rectangle), local clip and straight RGBA.
#[cfg(feature = "text-input")]
pub(super) type FieldSink<'a> = dyn FnMut(Option<super::text::PhysicalGlyph>, [i32; 4], Color) + 'a;
impl Fonts {
    #[cfg(feature = "text-input")]
    pub(super) fn field(
        &mut self,
        node: &mut Node,
        scale: f32,
        focused: bool,
        accent: u32,
        _border: taffy::Rect<f32>,
        mut sink: Option<&mut FieldSink<'_>>,
    ) {
        use unicode_segmentation::UnicodeSegmentation;
        let direct = sink.is_some();
        let [width, height] = if direct {
            let [l, t, r, b] = node.local.unwrap().edges();
            [(r - l) as u32, (b - t) as u32]
        } else {
            let p = node.layer.as_ref().unwrap();
            [p.width(), p.height()]
        };
        let web = if node.editor.as_ref().is_some_and(|e| e.web_rows.is_some()) {
            self.editor_measure(node, scale)
        } else {
            None
        };
        let mut layer = node.layer.as_mut().filter(|_| !direct);
        let e = node.editor.as_mut().unwrap();
        let style = &node.text_style;

        let [pl, pt, pr, pb] = e.padding(scale);
        let right = width as f32 - pr;
        let bottom = height as f32 - pb;
        let avail = (right - pl).max(1.);
        let (size, weight) = e.font();
        let physical_size = web.as_ref().map_or(size * scale, |m| m.physical_size);
        let web_line = web.map(|m| m.line);
        let line = style.line_height.or(web_line).unwrap_or_else(|| {
            self.styled_runs(&node.typography, " ", size, weight, style, None, &[], 1.)
                .layout_runs()
                .next()
                .map_or(size, |run| run.line_height)
        }) * scale;
        #[cfg(feature = "large-editor")]
        let overscan = (((bottom - pt) / line).ceil() as usize)
            .saturating_add(3)
            .min(1 << 20);
        let field_style = TextStyle {
            align: style.align,
            wrap: e.multi,
            families: style.families.clone(),
            line_height: Some(line),
            ellipsis: false,
        };
        #[cfg(feature = "large-editor")]
        let (source, mut view) = e.view(overscan);
        #[cfg(not(feature = "large-editor"))]
        let (source, view) = e.view();
        #[cfg(feature = "large-editor")]
        if view.len() > 4096 && !e.composing() {
            let caret = e.position();
            if let Some(rows) = &mut e.window
                && rows.single()
            {
                let key = (
                    node.typography.clone(),
                    field_style.clone(),
                    size,
                    weight,
                    scale,
                    avail,
                );
                let wraps = &mut rows.wraps;
                if wraps.key.as_ref() != Some(&key) {
                    *wraps = WrapIndex {
                        key: Some(key),
                        ..Default::default()
                    };
                }
                (rows.first, view) = wraps.slice(&source, caret, overscan, |t| {
                    self.cached_runs(
                        &node.typography,
                        t,
                        physical_size,
                        weight,
                        &field_style,
                        Some(avail),
                        &[],
                        scale,
                        BidiGrid::Continuous,
                    )
                });
            }
        }
        let base_offset = view.start;
        let text = if e.composing() || e.is_password() {
            source.as_str()
        } else {
            &source[view.clone()]
        };
        let empty = source.is_empty();
        // Rebase the baseline and the scroll translation separately. Rounding
        // after dropping a fractional row origin changes the strike position.
        #[cfg(feature = "large-editor")]
        let phase = e.window.as_ref().map_or(0., |rows| {
            (rows.first as f64 * f64::from(line)).fract() as f32
        });
        #[cfg(not(feature = "large-editor"))]
        let phase = 0.0_f32;
        e.painted_line_height = line;
        let mut shape = |t: &str| {
            self.field_runs(
                &node.typography,
                t,
                physical_size,
                weight,
                &field_style,
                e.multi.then_some(avail),
                e,
                scale,
            )
        };
        #[cfg(feature = "large-editor")]
        let buf = if e.window.is_some() && text.contains('\n') {
            // Hard paragraphs have independent shaping context. Share the
            // bounded short-run cache, rebuilding only placement for hits.
            let mut lines = Vec::new();
            let mut top = 0.;
            for (row, part) in text.split('\n').enumerate() {
                let shaped = shape(part);
                for mut r in shaped.lines.iter().cloned() {
                    r.line_i = row;
                    r.line_top = top;
                    top += r.line_height;
                    lines.push(r);
                }
            }
            Rc::new(Buffer { lines })
        } else {
            shape(text)
        };
        #[cfg(not(feature = "large-editor"))]
        let buf = shape(text);
        let (cursor, selection, pre) = e.geometry();
        let starts: Vec<_> = std::iter::once(base_offset)
            .chain(text.match_indices('\n').map(|(i, _)| base_offset + i + 1))
            .collect();
        #[cfg(feature = "large-editor")]
        if e.window.is_some() && view.start != e.painted.start {
            if let Some((_, _, y)) = e.stops.iter().find(|v| v.0 == view.start) {
                e.scroll = (e.scroll - y).max(0.);
            } else if let Some(row) = buf.layout_runs().find(|r| {
                starts[r.line_i] + r.clusters.first().map_or(0, |c| c.start) == e.painted.start
            }) {
                e.scroll += row.line_top;
            } else if view.start < e.painted.start {
                e.scroll = f32::MAX;
            } else {
                e.scroll = 0.;
            }
        }
        e.painted = view;
        e.stops.clear();
        e.cells.clear();
        e.row_offsets.clear();
        let expose = !e.is_password() && !e.composing();
        let selected = |start: usize, end: usize| {
            focused && !selection.is_empty() && selection.start < end && start < selection.end
        };
        let mut highlights: Vec<(f32, f32, f32)> = Vec::new();
        let mut marks = Vec::new();
        for run in buf.layout_runs() {
            let base = starts[run.line_i];
            if expose {
                e.row_offsets
                    .push(base + run.clusters.iter().map(|c| c.start).min().unwrap_or(0));
            }
            let y = run.line_top;
            if run.clusters.is_empty() {
                e.stops.push((
                    base,
                    if e.multi {
                        e.offset(style.align, avail, 0.)
                    } else {
                        0.
                    },
                    y,
                ));
            }
            for g in &run.clusters {
                let start = base + g.start;
                let end = base + g.end;
                let cluster = &text[start - base_offset..end - base_offset];
                let count = cluster.graphemes(true).count().max(1);
                for (i, k) in cluster
                    .grapheme_indices(true)
                    .map(|(k, _)| k)
                    .chain([cluster.len()])
                    .enumerate()
                {
                    let f = i as f32 / count as f32;
                    let x = g.x + g.w * if g.rtl { 1. - f } else { f };
                    if expose && i < count {
                        let w = g.w / count as f32;
                        e.cells
                            .push((start + k, [if g.rtl { x - w } else { x }, y, w]));
                    }
                    e.stops.push((start + k, x, y));
                }
                if selected(start, end) && g.w > 0. {
                    // Coalesce adjacent visual runs so translucent highlights
                    // never accumulate at shared glyph boundaries.
                    if let Some((l, t, r)) = highlights.last_mut()
                        && *t == y
                        && g.x <= *r + 0.001
                        && g.x + g.w >= *l - 0.001
                    {
                        *l = l.min(g.x);
                        *r = r.max(g.x + g.w);
                    } else {
                        highlights.push((g.x, y, g.x + g.w));
                    }
                }
                if pre.start < end && start < pre.end {
                    marks.push((
                        g.x,
                        y + line - 2.,
                        g.w,
                        scale.max(1.),
                        Color::rgb(74, 53, 185),
                    ))
                }
            }
        }
        #[cfg(feature = "accessibility")]
        {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(1);
            e.extra_rows
                .resize_with(e.row_offsets.len().saturating_sub(1), || {
                    (3u64 << 62) | NEXT.fetch_add(1, Ordering::Relaxed) as u64
                });
        }
        e.stops
            .sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.total_cmp(&b.1)));
        // Multiple font runs can contribute glyphs to the same grapheme.
        let mut boundaries: std::collections::HashSet<_> = text
            .grapheme_indices(true)
            .map(|(i, _)| i + base_offset)
            .chain([text.len() + base_offset])
            .collect();
        // At soft wraps prefer the downstream line for the insertion point.
        if e.multi {
            e.stops.reverse();
        }
        e.stops.retain(|v| boundaries.remove(&v.0));
        if e.multi {
            e.stops.reverse();
        }
        let pos = cursor.unwrap_or(pre.end);
        let (_, cx, cy) = e
            .stops
            .iter()
            .min_by_key(|v| v.0.abs_diff(pos))
            .copied()
            .unwrap_or_default();
        let viewport = (bottom - pt).max(line);
        let (left, top) = if e.multi {
            let max = e.stops.last().map_or(0., |v| v.2 + line - viewport).max(0.);
            e.scroll = e.scroll.min(max).min(cy).max(cy + line - viewport).max(0.);
            (pl, pt - e.scroll)
        } else {
            let width = buf.layout_runs().next().map_or(0., |r| r.line_w);
            let max = (width - avail).max(0.);
            e.scroll = e.scroll.min(max).min(cx).max(cx - avail).max(0.);
            (
                pl + e.offset(style.align, avail, width) - e.scroll,
                (pt + (bottom - pt - line) * 0.5).round(),
            )
        };
        // Shape hints separately after computing real caret stops, scroll and
        // selection. A hint never becomes editable text or an IME anchor.
        let (buf, paint_left, ink) = if empty
            && !e.composing()
            && let Some((hint, color)) = &e.placeholder
        {
            let hint = self.field_runs(
                &node.typography,
                hint,
                physical_size,
                weight,
                &field_style,
                e.multi.then_some(avail),
                e,
                scale,
            );
            let x = if e.multi {
                left
            } else {
                pl + e.offset(
                    style.align,
                    avail,
                    hint.layout_runs().next().map_or(0., |r| r.line_w),
                )
            };
            (hint, x, Some(*color))
        } else {
            (buf, left, e.ink)
        };
        // Normal line-height and stretched fields center the line box first.
        // Split odd leading toward the line bottom before snapping the baseline.
        let baseline_shift = if web_line.is_some() {
            buf.lines
                .first()
                .zip(aligned_runs(&buf, scale).next())
                .map_or(0., |(metrics, run)| {
                    // Glyph advances may come from a bitmap strike, but the
                    // CSS baseline uses the requested physical em.
                    let ratio = size * scale / physical_size;
                    let ascent = (metrics.max_ascent * ratio).round();
                    let descent = (metrics.max_descent * ratio).round();
                    let leading = ((line - ascent - descent) * 0.5).floor();
                    let y = if e.multi {
                        top
                    } else {
                        (pt + bottom - line) * 0.5
                    };
                    let baseline = ((y + ascent + leading) * 64.).round() / 64.;
                    baseline.round() - top - run.line_y
                })
        } else if e.multi {
            0.
        } else {
            buf.lines
                .first()
                .zip(aligned_runs(&buf, scale).next())
                .map_or(0., |(metrics, run)| {
                    let ascent = (metrics.max_ascent / scale).round();
                    let descent = (metrics.max_descent / scale).round();
                    let baseline = if (e.stretched && style.line_height.is_some())
                        || (e.layout_padding && style.line_height.is_none())
                    {
                        let height = line / scale;
                        (((pt + bottom) / scale - height) * 0.5 + 0.5).floor()
                            + ((height - ascent - descent) * 0.5).floor()
                            + ascent
                    } else {
                        (((pt + bottom) / scale + ascent - descent) * 0.5).round()
                    };
                    (baseline * scale).round() - top - run.line_y
                })
        };
        let mut buf = buf;
        if phase != 0. {
            for row in &mut Rc::make_mut(&mut buf).lines {
                row.line_top += phase;
            }
        }
        e.origin = [left, top];
        let caret_x = (left + cx).min((right - scale.max(1.)).max(pl));
        e.caret = [
            caret_x.round() as i32,
            (top + cy).round() as i32,
            line.ceil() as i32,
        ];
        let mut paint = sk::Paint {
            anti_alias: false,
            ..Default::default()
        };
        let mut rect = |sink: &mut Option<&mut FieldSink>,
                        layer: &mut Option<&mut Pixmap>,
                        x: f32,
                        y: f32,
                        w: f32,
                        h: f32,
                        c: Color| {
            let x0 = (left + x).max(pl);
            let y0 = (top + y).max(pt);
            let x1 = (left + x + w).min(right);
            let y1 = (top + y + h).min(bottom);
            if x0 < x1
                && y0 < y1
                && let Some(r) = sk::Rect::from_ltrb(x0, y0, x1, y1)
            {
                if let Some(emit) = sink {
                    if let Some(px) = r.round() {
                        emit(None, [px.left(), px.top(), px.right(), px.bottom()], c);
                    }
                    return;
                }
                paint.set_color_rgba8(c.r(), c.g(), c.b(), c.a());
                layer
                    .as_mut()
                    .unwrap()
                    .fill_rect(r, &paint, Transform::identity(), None);
            }
        };
        let color = |ink| {
            let c = solid(ink, accent);
            Color::rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, alpha(ink))
        };
        // One translucent highlight above the actual panel or ancestor surface.
        for (x, y, end) in highlights {
            rect(
                &mut sink,
                &mut layer,
                x,
                y,
                end - x,
                line,
                e.colors
                    .highlight
                    .map(color)
                    .unwrap_or(Color::rgba(0, 65, 198, 204)),
            );
        }
        for (x, y, w, h, c) in marks {
            rect(&mut sink, &mut layer, x, y, w, h, c)
        }
        // Include the fractional origin in the glyph cache key. Applying
        // it after rasterization loses the subpixel phase of aligned text.
        #[cfg(windows)]
        let panel = match node.visual {
            Visual::Panel(bg, radius) => Some((bg, radius)),
            Visual::Empty if e.deferred_lcd => Some((Ink::Rgba(0), 0.)),
            _ => None,
        };
        #[cfg(windows)]
        {
            e.lcd_clip = None;
            node.lcd_layer = None;
        }
        #[cfg(windows)]
        let horizontal_clip = if e.multi && e.web_rows.is_some() {
            // A textarea clips horizontal glyph overhang at the padding box.
            // Retain the content origin, wrap width and vertical scroll clip.
            [_border.left * scale, width as f32 - _border.right * scale]
        } else {
            [pl - e.phase[0] * scale, right - e.phase[1] * scale]
        };
        #[cfg(windows)]
        let lcd = if !direct
            && let Some((bg, radius)) = panel
            && (e.subpixel || e.is_password())
            && e.colors.selected.is_none_or(|c| alpha(c) == 255)
            && e.layout_padding
            && (alpha(bg) == 255 || e.deferred_lcd)
            && node.gradient.is_none()
            && !node.transformed
            && (ink.is_none_or(|v| alpha(v) == 255) || empty)
            && let Some(clip) = Rect::new(
                // Clip at snapped padding edges, independent of glyph phase.
                horizontal_clip[0].round() as i32,
                pt.round() as i32,
                horizontal_clip[1].round() as i32,
                bottom.round() as i32,
            ) {
            let [l, t, r, b] = clip.edges();
            let insets = [l, t, width as i32 - r, height as i32 - b];
            let radius = node.decoration.radii.into_iter().fold(radius, f32::max) * scale;
            let inside = insets
                .into_iter()
                .zip(widths(_border, scale))
                .all(|(v, border)| v as f32 >= border);
            let clear_of_corners =
                l.min(insets[2]) as f32 >= radius || t.min(insets[3]) as f32 >= radius;
            inside
                && lcd::Layer::shape(
                    Some(clip),
                    self,
                    &buf,
                    node.gray_foreground
                        || (e.deferred_lcd && e.grayscale_layer)
                        || ink.is_some_and(|v| alpha(v) < 255),
                    scale,
                    accent,
                    |_, y| (paint_left, y.round() + top + baseline_shift - phase),
                    |row, glyph| {
                        if selected(starts[row] + glyph.start, starts[row] + glyph.end) {
                            e.colors.selected.map_or(0xffffff, |v| solid(v, accent))
                        } else {
                            ink.map_or(0x202139, |v| solid(v, accent))
                        }
                    },
                )
                .is_some_and(|mut glyphs| {
                    // An unpadded field can extend into the rounded corners
                    // while the visible glyph samples remain inside the face.
                    if !clear_of_corners && glyphs.touches_corner(clip, width, height, radius) {
                        return false;
                    }
                    glyphs.opacity = ink.map_or(255, alpha);
                    if e.deferred_lcd {
                        node.lcd_layer = Some(Box::new(glyphs));
                        e.lcd_clip = Some(clip);
                    } else {
                        glyphs.paint_field(layer.as_mut().unwrap(), clip, solid(bg, accent));
                    }
                    true
                })
        } else {
            false
        };
        #[cfg(not(windows))]
        let lcd = false;
        let foreground = |row: usize, start: usize, end: usize, _: Option<Ink>| {
            if !selection.is_empty() && selected(starts[row] + start, starts[row] + end) {
                e.colors
                    .selected
                    .map(color)
                    .unwrap_or(Color::rgb(255, 255, 255))
            } else {
                ink.map(color).unwrap_or(Color::rgb(32, 33, 57))
            }
        };
        if let Some(emit) = &mut sink {
            let bounds = [pl, pt, right, bottom].map(|v| v.round() as i32);
            for run in aligned_runs(&buf, scale) {
                for glyph in &run.glyphs {
                    let mut g = glyph.physical((paint_left, run.line_y));
                    g.y += (top + baseline_shift - phase).round() as i32;
                    emit(
                        Some(g),
                        bounds,
                        foreground(run.line_i, glyph.start, glyph.end, glyph.ink),
                    );
                }
            }
        } else if !lcd {
            // Clip the actual strike, including overshoots, before walking its pixels.
            draw_aligned(
                Some(
                    (pt - top - baseline_shift + phase).floor() as i32
                        ..(bottom - top - baseline_shift + phase).ceil() as i32,
                ),
                &buf,
                |_, y| (paint_left, y),
                scale,
                self.system.as_mut().unwrap(),
                &mut self.cache,
                foreground,
                |x, y, w, h, c| {
                    rect(
                        &mut sink,
                        &mut layer,
                        x as f32 - left,
                        y as f32 + baseline_shift - phase,
                        w as f32,
                        h as f32,
                        c,
                    )
                },
            );
        }
        if focused
            && !e.is_read_only()
            && cursor.is_some()
            && (selection.is_empty() || !pre.is_empty())
        {
            rect(
                &mut sink,
                &mut layer,
                caret_x - left,
                cy,
                scale.max(1.),
                line,
                e.colors
                    .caret
                    .or(e.ink)
                    .map(color)
                    .unwrap_or(Color::rgb(74, 53, 185)),
            )
        }
    }
}
#[cfg(test)]
mod tests {
    #[cfg(feature = "text-input")]
    #[test]
    fn bidi_field_cache_distinguishes_single_line_web_metrics() {
        use super::{Editor, Fonts, Rc, Shaping, TextStyle};
        let mut fonts = Fonts::default();
        let typography = Some(Rc::new(Shaping {
            direction: Some(taffy::Direction::Rtl),
            ..Default::default()
        }));
        let style = TextStyle::default();
        let text = "ABC!";
        let mut field = Editor::new(text);
        let mut shape =
            |e: &Editor| fonts.field_runs(&typography, text, 28., 400, &style, None, e, 2.);
        let native = shape(&field);
        field.web_rows = Some((1, false, false));
        let web = shape(&field);
        assert!(!Rc::ptr_eq(&native, &web));
        assert!(Rc::ptr_eq(&web, &shape(&field)));
        field.web_rows = None;
        assert!(Rc::ptr_eq(&native, &shape(&field)));
        let mut multi = Editor::multiline(text);
        multi.web_rows = Some((2, false, false));
        assert!(Rc::ptr_eq(&native, &shape(&multi)));
        let label = fonts.styled_runs(&typography, text, 28., 400, &style, None, &[], 2.);
        // In RTL the exclamation mark forms its own visual fragment. Only
        // the static label rounds on the logical grid, even for ASCII.
        assert!(!Rc::ptr_eq(&native, &label));
        assert!(!Rc::ptr_eq(&web, &label));
        assert!(Rc::ptr_eq(
            &native,
            &fonts.field_runs(&typography, text, 28., 400, &style, None, &field, 2.)
        ));
        let ltr = Some(Rc::new(Shaping {
            direction: Some(taffy::Direction::Ltr),
            ..Default::default()
        }));
        let continuous = fonts.field_runs(&ltr, text, 28., 400, &style, None, &field, 2.);
        assert!(Rc::ptr_eq(
            &continuous,
            &fonts.styled_runs(&ltr, text, 28., 400, &style, None, &[], 2.)
        ));

        let mixed = "ABC (אב 2)";
        let label = fonts.styled_runs(&typography, mixed, 28., 400, &style, None, &[], 2.);
        let mut field_shape =
            |e: &Editor| fonts.field_runs(&typography, mixed, 28., 400, &style, None, e, 2.);
        let native = field_shape(&Editor::new(mixed));
        assert!(!Rc::ptr_eq(&native, &label));
        assert!(Rc::ptr_eq(&native, &field_shape(&Editor::multiline(mixed))));
        let mut web = Editor::new(mixed);
        web.web_rows = Some((1, false, false));
        let device = field_shape(&web);
        assert!(!Rc::ptr_eq(&device, &native));
        assert!(!Rc::ptr_eq(&device, &label));
        assert!(Rc::ptr_eq(
            &label,
            &fonts.styled_runs(&typography, mixed, 28., 400, &style, None, &[], 2.)
        ));
    }

    #[test]
    fn anonymous_bidi_label_uses_the_same_fragment_grid_as_a_single_span() {
        use super::{Fonts, Ink, Rc, Shaping, TextAlign, TextRun, TextStyle};
        let mut fonts = Fonts::default();
        for direction in [taffy::Direction::Ltr, taffy::Direction::Rtl] {
            let shape = Some(Rc::new(Shaping {
                direction: Some(direction),
                ..Default::default()
            }));
            let neutral_edges = [
                "Final status.",
                "(Item 42)",
                "!Ready",
                "One? Two!",
                "File 7",
            ];
            for text in [
                "פריטי ארכיון (2025)",
                "PDF (גרסה 3)",
                "ملفات المشروع (PDF 12)",
            ]
            .into_iter()
            .chain(
                neutral_edges
                    .into_iter()
                    .filter(|_| direction == taffy::Direction::Rtl),
            ) {
                let run = TextRun {
                    text: text.into(),
                    size: 12.,
                    weight: 600,
                    ink: Ink::Rgb(0),
                    italic: false,
                    underline: false,
                };
                for scale in [1., 1.25, 2.] {
                    for align in [TextAlign::Left, TextAlign::Right, TextAlign::Center] {
                        let style = TextStyle {
                            wrap: true,
                            align,
                            families: vec!["Segoe UI".into()],
                            ..Default::default()
                        };
                        for width in [None, Some(140. * scale), Some(67. * scale)] {
                            let mut layout = |runs: &[TextRun]| {
                                fonts.styled_runs(
                                    &shape,
                                    text,
                                    12. * scale,
                                    600,
                                    &style,
                                    width,
                                    runs,
                                    scale,
                                )
                            };
                            let plain = layout(&[]);
                            let rich = layout(std::slice::from_ref(&run));
                            assert_eq!(plain.lines.len(), rich.lines.len());
                            for (a, b) in plain.lines.iter().zip(&rich.lines) {
                                assert_eq!(
                                    a.line_w, b.line_w,
                                    "{text} {direction:?} {scale} {width:?}"
                                );
                                assert!(
                                    a.glyphs
                                        .iter()
                                        .map(|g| g.x)
                                        .eq(b.glyphs.iter().map(|g| g.x))
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn translated_edge_samples_the_nearest_clamped_texel_before_quad_coverage() {
        use super::translated_edge;
        let white = [255; 4];
        // At phase .4 the preceding texel straddles the inner border.
        // At phase .6 the outer texel is nearer. A two-pixel rim covers
        // the preceding texel entirely, even with a transparent fill.
        for (phase, single, double) in [
            (0.4, [153, 0, 92, 245], [255, 0, 0, 255]),
            (0.5, [128, 0, 0, 128], [128, 0, 0, 128]),
            (0.6, [153, 0, 10, 163], [153, 0, 0, 153]),
            (0.8, [204, 0, 15, 219], [204, 0, 0, 204]),
        ] {
            let rim = [255, 0, 0, 255];
            assert_eq!(
                translated_edge([0, 0, 255, 255], rim, 1., phase, true),
                single
            );
            assert_eq!(translated_edge([0; 4], rim, 2., phase, true), double);
            assert_eq!(
                translated_edge(white, rim, 0., phase, false),
                [(255_f32 * phase).round() as u8; 4]
            );
        }
    }

    #[test]
    fn span_shortcut_only_accepts_fully_covered_pixels() {
        use super::{GroupMask, Transform, coverage, distance_edges};
        for radius in [0., 0.25, 1., 4.75, 14., 100.] {
            for phase in [-0.75, 0., 0.125, 0.5] {
                let mut mask = GroupMask {
                    inverse: Transform::identity(),
                    edges: [phase, 0.25, 29. + phase, 18.75],
                    radii: [radius; 4],
                    radial: None,
                };
                for y in 0..21 {
                    for left in 0..32 {
                        let mut full = true;
                        for x in left..32 {
                            full &= coverage::edge(distance_edges(
                                mask.edges,
                                mask.radii,
                                x as f32 + 0.5,
                                y as f32 + 0.5,
                            )) == 1.;
                            assert_eq!(mask.covers_span(left, x + 1, y), full);
                        }
                    }
                }
                mask.inverse = Transform::from_translate(0.5, 0.);
                assert!(!mask.covers_span(10, 15, 9));
                mask.inverse = Transform::identity();
                mask.radii[0] += 1.;
                assert!(!mask.covers_span(10, 15, 9));
            }
        }
    }

    #[test]
    fn mesh_quantization_respects_grid_boundaries() {
        for code in 0..255 {
            let threshold = (code as f32 + 0.5) / 255.;
            // The transition approaches the grid point from below.
            let binade = f32::from_bits(threshold.next_down().to_bits() & 0x7f80_0000);
            let step = binade.max(1. / 16.) / 16384.;
            let upper = (threshold / step).ceil() * step;
            let transition = if binade < 1. / 16. {
                upper
            } else {
                upper - step / 128.
            };
            assert_eq!(super::mesh_unorm8(transition.next_down()), code as u8);
            assert_eq!(super::mesh_unorm8(transition), code as u8 + 1);
        }
    }

    #[test]
    fn a8_source_over_rounds_translucent_channels_once() {
        use super::sk::PremultipliedColorU8 as Color;
        let dst = Color::from_rgba(0, 0, 128, 128).unwrap();
        let src = Color::from_rgba(128, 0, 0, 128).unwrap();
        assert_eq!(super::source_over_a8(dst, src, 0), dst);
        assert_eq!(
            super::source_over_a8(dst, src, 128),
            Color::from_rgba(64, 0, 96, 160).unwrap()
        );
        assert_eq!(
            super::source_over_a8(dst, src, 255),
            Color::from_rgba(128, 0, 64, 192).unwrap()
        );
        for mask in 0..=255u8 {
            let opaque = Color::from_rgba(255, 0, 0, 255).unwrap();
            let pixel = super::source_over_a8(dst, opaque, mask);
            assert_eq!(pixel.red(), mask);
            assert_eq!(
                pixel.blue(),
                ((128 * (255 - u32::from(mask)) + 127) / 255) as u8
            );
        }
    }

    #[test]
    fn full_precision_mesh_output_truncates_before_unorm_conversion() {
        for code in 0..255 {
            let threshold = (code as f32 + 0.5) / 255.;
            let binade = f32::from_bits(threshold.next_down().to_bits() & 0x7f80_0000);
            let step = binade.max(1. / 16.) / 16384.;
            let boundary = (threshold / step).ceil() * step;
            assert_eq!(
                super::mesh_source([255; 4], boundary.next_down()),
                [code; 4]
            );
            assert_eq!(super::mesh_source([255; 4], boundary), [code + 1; 4]);
        }
    }

    #[test]
    fn mesh_source_uses_fixed_spacing_in_dark_range() {
        // Adjacent grid points bracketing each half-code boundary.
        let step = 1. / 262144.;
        for code in 0..15u8 {
            let threshold = (code as f32 + 0.5) / 255.;
            let lower = (threshold / step).floor() * step;
            assert_eq!(super::mesh_source([255; 4], lower), [code; 4]);
            assert_eq!(super::mesh_source([255; 4], lower + step), [code + 1; 4]);
        }
    }

    #[test]
    fn mesh_source_preserves_endpoints_and_premultiplication() {
        for alpha in 0..=255u8 {
            let src = [alpha, alpha / 2, 0, alpha];
            assert_eq!(super::mesh_source(src, 0.), [0; 4]);
            assert_eq!(super::mesh_source(src, 1.), src);
            let mut previous = 0;
            for n in 0..=256 {
                let [r, g, b, a] = super::mesh_source(src, n as f32 / 256.);
                assert!(a >= previous && a <= alpha);
                assert_eq!(r, a);
                assert!(g <= r);
                assert_eq!(b, 0);
                previous = a;
            }
        }
    }

    #[test]
    fn dither_is_balanced_and_repeats_across_tiles() {
        let mut seen = [false; 64];
        for y in 0..8 {
            for x in 0..8 {
                let t = super::gradient_threshold(x, y, 288);
                for code in 0..=255 {
                    assert_eq!(super::quantize_channel(code as f32, t), code);
                }
                seen[(64. * t) as usize] = true;
                assert_eq!(t, super::gradient_threshold(x + 8, y + 286, 288));
            }
        }
        assert!(seen.into_iter().all(|v| v));
    }

    #[test]
    fn asymmetric_shadow_mask_preserves_straight_edge_and_corner_falloff() {
        for (scale, expected) in [(1., [67, 13, 0]), (2., [105, 64, 32])] {
            let mask = super::MaskKernel::new(scale).unwrap();
            let edges = [0., 0., 24. * scale, 32. * scale];
            let radii = [0., 4. * scale, 4. * scale, 0.];
            let sample = |x, y| (mask.sample(edges, radii, x, y) * 255.).round() as i32;
            for (i, expected) in expected.into_iter().enumerate() {
                assert_eq!(sample(-0.5 - i as f32, 16. * scale), expected);
            }
            assert!(sample(-0.5, -0.5) < sample(-0.5, 16. * scale));
            assert!(sample(24. * scale + 0.5, -0.5) < sample(-0.5, -0.5));
        }
    }

    #[test]
    fn rectangular_blur_integrates_both_axes() {
        let shadow = super::RectShadow::new([0., 0., 100., 100.], 8., 0.);
        assert!((shadow.coverage(0., 0.) - 0.25).abs() < 0.001);
        assert!((shadow.coverage(0., 50.) - 0.5).abs() < 0.001);
        assert_eq!(shadow.coverage(102., 10.), shadow.coverage(-2., 90.));
        let thin = super::RectShadow::new([0., 0., 1., 100.], 8., 0.);
        assert!(thin.coverage(0.5, 50.) < 0.15);
    }

    #[test]
    fn cached_first_and_last_baselines_match_fresh_shaping() {
        use super::*;
        let mut fonts = Fonts::default();
        for (text, family) in [
            ("Left middle right", "Arial"),
            ("אב גד הו זח טי", "Segoe UI"),
        ] {
            for width in [140., 40., 73., 40., 140.] {
                for (wrap, ellipsis) in [(true, false), (false, true), (false, false)] {
                    let style = TextStyle {
                        wrap,
                        ellipsis,
                        families: vec![family.into()],
                        line_height: Some(21.),
                        ..Default::default()
                    };
                    let sample = |f: &mut Fonts| {
                        f.leaf_metrics(&None, text, 15., 600, &style, Some(width), &[])
                    };
                    let a = sample(&mut fonts);
                    let b = sample(&mut Fonts::default());
                    assert_eq!((a.first, a.last, a.size), (b.first, b.last, b.size));
                    if wrap && width == 40. {
                        assert!(a.last > a.first);
                    }
                }
            }
        }
    }

    #[test]
    fn overlapping_corners_share_the_tightest_side_scale() {
        let corners = [32., 8., 4., 16.];
        for (w, h) in [(20., 80.), (80., 24.)] {
            assert_eq!(
                super::normalize_corners([0., 0., w, h], corners),
                [16., 4., 2., 8.]
            );
        }
        let edges = [0., 0., 24., 32.];
        let right = [0., 10000., 10000., 0.];
        let expected = (4.5_f32.powi(2) + 15.5_f32.powi(2)).sqrt() - 16.;
        assert_eq!(super::distance_edges(edges, right, 12.5, 0.5), expected);
        assert_eq!(
            super::distance_edges(edges, [10000., 0., 0., 10000.], 11.5, 0.5),
            expected
        );
    }

    use super::*;
    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn caret_stale_end_after_anchor_and_hint_loss_clears_cached_labels() {
        use taffy::prelude::*;
        let at = |x: f32, y: f32, w: f32, h: f32| Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(h),
            },
            ..Default::default()
        };
        for hint in [false, true] {
            let mut s = Scene::new(640, 400, 2.).unwrap();
            let panel = || Visual::Panel(Ink::Rgb(0xffffff), 0.);
            let owner = s
                .append(s.root(), at(245., 130., 40., 20.), panel())
                .unwrap();
            let field = s
                .append(s.root(), at(10., 10., 220., 32.), panel())
                .unwrap();
            let editor = s
                .append(field, at(4., 2., 150., 24.), Visual::Empty)
                .unwrap();
            s.text_field(editor, "Entry", "abc").unwrap();
            let mut style = at(10., 80., 0., 0.);
            style.size = Size::auto();
            let label = s
                .append(
                    s.root(),
                    style,
                    Visual::Text("Output".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_positioned_paint(label, true).unwrap();
            s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
                .unwrap();
            s.focus_preserving_modality(editor).unwrap();
            s.set_editor_selection(editor, 3, 3).unwrap();
            s.render().unwrap();
            assert!(s.foreground_text.contains(&label));
            let floating = if hint {
                s.anchored_hint(
                    owner,
                    panel(),
                    HintOptions {
                        width: Some(40.),
                        height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap()
            } else {
                s.anchored_overlay_with(
                    owner,
                    panel(),
                    OverlayOptions {
                        width: Some(40.),
                        height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap()
            };
            s.render().unwrap();
            let previous_len = s.list.len();
            s.apply(vec![Change::Layout(
                owner,
                Box::new(Style {
                    display: Display::None,
                    ..Default::default()
                }),
            )])
            .unwrap();
            s.resolve_layout(&mut Stats::default()).unwrap();
            assert!(!s.nodes.contains_key(&floating.1));
            assert!(previous_len > s.list.len());
            // Force the stale boundary independently of popup stacking order.
            let valid = s.nodes[&field.1].end;
            s.nodes.get_mut(&field.1).unwrap().end = previous_len;
            s.refresh_caret_overlay(true);
            s.refresh_positioned_text();
            assert!(s.overlay_start.is_none());
            assert!(s.overlay_labels.is_empty());
            assert!(!s.foreground_text.contains(&label));
            s.nodes.get_mut(&field.1).unwrap().end = valid;
            s.refresh_caret_overlay(true);
            s.refresh_positioned_text();
            assert!(s.foreground_text.contains(&label));
        }
    }

    #[test]
    fn rounded_single_side_stays_in_its_strip() {
        use taffy::prelude::*;
        for side in 0..4 {
            for width in [2., 2.5] {
                let mut scene = Scene::new(24, 24, 1.).unwrap();
                let mut edges = [0.; 4];
                edges[side] = width;
                let [left, top, right, bottom] = edges.map(length);
                let node = scene
                    .append(
                        scene.root(),
                        Style {
                            size: Size {
                                width: length(24.),
                                height: length(24.),
                            },
                            border: Rect {
                                left,
                                top,
                                right,
                                bottom,
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgba(0), 8.),
                    )
                    .unwrap();
                scene
                    .set_border_colors(node, Some([Ink::Rgb(0); 4]))
                    .unwrap();
                scene.render().unwrap();
                let sample = |u: usize, v: usize| {
                    let (x, y) = [(v, u), (u, v), (23 - v, u), (u, 23 - v)][side];
                    scene.pixels()[24 * y + x] & 255
                };
                assert_eq!(sample(0, 0), 255);
                assert_eq!(sample(1, 3), 255);
                assert_eq!(sample(12, 1), 0);
                if width == 2. {
                    assert_eq!(sample(12, 2), 255);
                } else {
                    assert!((126..=129).contains(&sample(12, 2)));
                }
            }
        }
    }

    #[test]
    fn transparent_border_clips_disk_background_without_changing_its_radius() {
        use taffy::prelude::*;
        for scale in [1., 2.] {
            let side = (40. * scale) as u32;
            let mut scene = Scene::new(side, side, scale).unwrap();
            for width in [0., 1., 2.] {
                let h = scene
                    .append(
                        scene.root(),
                        Style {
                            size: Size {
                                width: length(40.),
                                height: length(40.),
                            },
                            border: Rect {
                                left: length(width),
                                right: length(width),
                                top: length(width),
                                bottom: length(width),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0), 20.),
                    )
                    .unwrap();
                scene
                    .set_decoration(
                        h,
                        Decoration {
                            border: Some(Ink::Rgba(0)),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                scene.render().unwrap();
                // Chrome 159 D3D11, black on white, first row at the silhouette.
                let (x, ref_gray) = match (side, width == 0.) {
                    (40, true) => (13, 255),
                    (40, false) => (13, 236),
                    (_, true) => (31, 231),
                    (_, false) => (31, 213),
                };
                assert!((scene.pixels()[x] & 255).abs_diff(ref_gray) <= 3);
                scene.remove(h).unwrap();
            }
        }
    }

    #[test]
    fn short_rounded_shadow_integrates_opposing_edges() {
        for scale in [1., 2.] {
            let axis =
                |lo: f32, hi: f32| ShadowAxis::new(lo * scale, hi * scale, 6. * scale, 40. * scale);
            let x = axis(0., 200.);
            let y = axis(0., 20.);
            let corner = x.coverage(&y);
            assert_eq!(corner, y.coverage(&x));
            // Gaussian mass over [0, inf) x [0, sigma], minus two corner gaps.
            assert!(corner < 0.17068 && corner > 0.16);
            assert!(corner < x.coverage(&axis(0., 40.)));
            assert!((corner - x.coverage(&axis(-20., 0.))).abs() < 1e-6);
            assert!((x.coverage(&axis(-200., 200.)) - 0.5).abs() < 1e-5);
        }
    }

    #[test]
    fn rounded_shadow_preserves_filtered_edge_across_scales() {
        let bounds = Rect::new(0, 0, 400, 400).unwrap();
        for (scale, alpha) in [(1., 26.), (2., 27.)] {
            let profile = ShadowProfile::new(bounds, [4. * scale; 4], 16. * scale).unwrap();
            assert_eq!((36. * profile.coverage(0.5 - 5. * scale)).round(), alpha);
            let corner = profile.corner(0., 0., 4. * scale);
            assert!(corner > 0.20 && corner < profile.coverage(0.).powi(2));
            assert_eq!(
                profile.corner(2., -3., 4. * scale),
                profile.corner(-3., 2., 4. * scale)
            );
            assert_eq!(profile.corner(2., -100., 4. * scale), profile.coverage(2.));
            let line: Vec<_> = (-100..100).map(|i| profile.coverage(i as f32)).collect();
            assert!(line.windows(2).all(|v| v[0] >= v[1]));
            assert_eq!((line[0], line[199]), (1., 0.));
        }
    }
    #[test]
    #[cfg(feature = "svg")]
    fn vector_area_resolve_preserves_translucent_diagonal_coverage() {
        let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><path d="M0 0 L8 8 H0 Z" fill="red" opacity="0.5"/></svg>"#;
        let tree = resvg::usvg::Tree::from_data(svg, &Default::default()).unwrap();
        let mut p = Pixmap::new(8, 8).unwrap();
        primitives::images::raster_vector(&tree, Transform::identity(), &mut p);
        let diagonal = p.pixel(4, 4).unwrap();
        assert_eq!(diagonal.red(), diagonal.alpha());
        assert!(diagonal.alpha() > 0 && diagonal.alpha() < p.pixel(0, 7).unwrap().alpha());
        assert_eq!(p.pixel(7, 0).unwrap().alpha(), 0);
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn fractional_layout_does_not_wrap_again_at_paint_time() {
        use taffy::prelude::*;
        for scale in [1., 2.] {
            let mut scene = Scene::new(320, 120, scale).unwrap();
            let h = scene
                .append(
                    scene.root(),
                    Style {
                        position: Position::Absolute,
                        ..Default::default()
                    },
                    Visual::Text("After".into(), 14., 600, Ink::Rgb(0)),
                )
                .unwrap();
            let style = TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(20.),
                wrap: true,
                ..Default::default()
            };
            scene.set_text_style(h, style.clone()).unwrap();
            scene.render().unwrap();
            let wrapped = scene.pixels().to_vec();
            let logical = scene.layout_bounds(h).unwrap().unwrap()[2];
            let measured = scene.text_metrics(h, None).unwrap().width;
            assert!(logical >= measured);
            let n = &scene.nodes[&h.1];
            assert_eq!(n.label_width(scale), Some(logical * scale));
            assert_eq!(
                n.label_buffer(&mut scene.fonts, scale, n.label_width(scale))
                    .layout_runs()
                    .count(),
                1
            );
            scene
                .set_text_style(
                    h,
                    TextStyle {
                        wrap: false,
                        ..style
                    },
                )
                .unwrap();
            scene.render().unwrap();
            assert_eq!(wrapped, scene.pixels());
        }
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn system_face_for_shaped_label() {
        let mut fonts = Fonts::default();
        for (size, height) in [(14., 20.), (32., 44.)] {
            let style = TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(height),
                ..Default::default()
            };
            let b = fonts.styled("H", size, 400, &style, Some(100.));
            let run = aligned_runs(&b, 1.).next().unwrap();
            let glyph = &run.glyphs[0];
            let system = fonts.system.as_mut().unwrap();
            if system
                .context
                .collection
                .family_by_name("Segoe UI")
                .is_some()
            {
                let face = &system.faces[glyph.font_id];
                let font = face.font();
                assert_eq!(
                    font.localized_strings()
                        .find_by_id(swash::StringId::PostScript, None)
                        .unwrap()
                        .to_string(),
                    "SegoeUI"
                );
                assert_eq!(font.attributes().weight().0, 400);
                assert!(
                    fonts
                        .lcd
                        .glyph(
                            fonts.system.as_ref().unwrap(),
                            glyph.physical((0., run.line_y))
                        )
                        .is_some()
                );
            }
        }
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn normal_line_height_uses_logical_font_metrics() {
        let mut fonts = Fonts::default();
        let mut style = TextStyle {
            families: vec!["Microsoft YaHei".into()],
            ..Default::default()
        };
        let _ = fonts.styled("Hg", 16., 400, &style, None);
        if fonts
            .system
            .as_mut()
            .unwrap()
            .context
            .collection
            .family_by_name("Microsoft YaHei")
            .is_none()
        {
            return;
        }
        for scale in [1., 1.5, 2.] {
            for (size, height) in [(16., 21.), (24., 31.), (32., 42.)] {
                let buf =
                    fonts.styled_runs(&None, "Hg", size * scale, 700, &style, None, &[], scale);
                assert_eq!(
                    buf.layout_runs().next().unwrap().line_height,
                    height * scale
                );
            }
        }
        style.line_height = Some(18.5);
        let buf = fonts.styled("Hg", 24., 700, &style, None);
        assert_eq!(buf.layout_runs().next().unwrap().line_height, 18.5);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn browser_line_boxes_at_multiple_scales() {
        let mut fonts = Fonts::default();
        for (family, size, text, expected) in [
            ("Segoe UI", 14., "Action", [13., 14., 15., 15., 16.]),
            (
                "Segoe UI",
                14.,
                "Action\u{4e2d}\u{6587}",
                [13., 14., 15., 15., 16.],
            ),
            ("Arial", 14., "Action", [13., 13., 15., 15., 16.]),
            (
                "Microsoft YaHei",
                14.,
                "\u{4e2d}\u{6587}",
                [13., 14., 15., 15., 16.],
            ),
            ("Segoe UI", 16., "ABC", [14., 15., 16., 16., 17.]),
        ] {
            fonts.shape("A", size, 400);
            if fonts
                .system
                .as_mut()
                .unwrap()
                .context
                .collection
                .family_by_name(family)
                .is_none()
            {
                continue;
            }
            for (height, baseline) in [16., 17., 20., 20.5, 22.4].into_iter().zip(expected) {
                for scale in [1., 1.25, 2.] {
                    let style = TextStyle {
                        families: vec![family.into()],
                        line_height: Some(height * scale),
                        ..Default::default()
                    };
                    let buf = fonts.styled(text, size * scale, 400, &style, None);
                    let run = aligned_runs(&buf, scale).next().unwrap();
                    assert_eq!(
                        run.line_y,
                        (baseline * scale).round(),
                        "{family} {text} {size}/{height} {scale}"
                    );
                }
            }
        }
    }

    #[test]
    fn baseline_and_system_fallback() {
        let mut fonts = Fonts::default();
        for size in [16., 32.] {
            let buf = fonts.shape("Hg\u{4e2d}\u{6587}", size, 400);
            let line = aligned_runs(&buf, 1.).next().unwrap();
            assert!(line.line_y > 0. && line.line_y < line.line_height);
            assert!(line.glyphs.len() >= 4);
            let has_cjk = fonts
                .system
                .as_mut()
                .unwrap()
                .context
                .collection
                .family_by_name("Microsoft YaHei")
                .is_some();
            if has_cjk {
                assert!(line.glyphs.iter().all(|g| g.glyph_id != 0));
            }
        }
    }
}

#[cfg(all(feature = "window", test))]
#[test]
fn overlapping_discovery_keeps_independent_layouts() {
    let make = || {
        let mut s = Scene::new(120, 48, 1.).unwrap();
        s.warm_fonts();
        assert!(s.fonts.pending.is_none());
        s.append(
            s.root(),
            Default::default(),
            Visual::Text("Hello".into(), 18., 400, Ink::Rgb(0)),
        )
        .unwrap();
        s.warm_fonts();
        s
    };
    let mut a = make();
    let mut b = make();
    assert!(Rc::ptr_eq(
        a.fonts.pending.as_ref().unwrap(),
        b.fonts.pending.as_ref().unwrap()
    ));
    a.render().unwrap();
    b.render().unwrap();
    assert_eq!(a.pixels(), b.pixels());
    assert!(a.pixels().iter().any(|&x| x != 0xffffff));
    a.resize(180, 60, 1.).unwrap();
    a.set_render_timing(true);
    assert!(a.render().unwrap().layout_passes > 0);
    assert_eq!(
        a.bounds(a.root()).unwrap().unwrap().edges(),
        [0, 0, 180, 60]
    );
}
