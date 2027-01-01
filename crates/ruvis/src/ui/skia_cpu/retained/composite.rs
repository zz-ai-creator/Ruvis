//! Scoped Skia commands for groups which cannot be flattened into independent recordings.
//! Child transforms are absolute. Device clips survive a reset of the current matrix.
use super::*;
type ResultAt<T = ()> = Result<T, &'static str>;
/// Display-list clips are in device coordinates, even when a moving
/// subtree is recorded in a local Skia layer. Apply the inverse exactly
/// once for descendant commands. The outer device clip remains in force
/// when the filter is restored.
#[derive(Clone, Copy, Default)]
enum Plane {
    #[default]
    Device,
    Scaled(Matrix),
    Filtered {
        inverse: Matrix,
        world: Matrix,
    },
    Repaint(Matrix, [f32; 2]),
}

impl Plane {
    fn inverse(self) -> Option<Matrix> {
        match self {
            Self::Filtered { inverse: m, .. } | Self::Scaled(m) => Some(m),
            _ => None,
        }
    }

    fn device(self, c: &sk::Canvas) {
        c.reset_matrix();
        if let Some(inv) = self.inverse() {
            c.concat(&matrix(inv));
        }
    }

    fn spatial(self, c: &sk::Canvas, n: &Node) {
        c.reset_matrix();
        // Preserve exact identity for a shared transform. Even a small
        // inversion residual can move a hard stop across a sample centre.
        if !matches!(self, Self::Filtered { world, .. } if world == n.world) {
            c.concat(&matrix(
                self.inverse()
                    .map_or(n.world, |inv| inv.pre_concat(n.world)),
            ));
        }
        c.translate((n.shift_phase(), 0.));
    }

    // The compositor limits the ratio of the two animated raster scales.
    // Rasterize an isolated face in that grid, then stretch its premultiplied
    // texels over the device quad. Anchor to the clipped layer,
    // never the damage rectangle.
    fn scaled_face(s: &Scene, d: &Draw, c: &sk::Canvas, mut r: sk::Rect) -> ResultAt<Self> {
        let h = d.node;
        let n = &s.nodes[&h.1];
        let m = n.world;
        if n.native
            || n.has_editor()
            || !n.shadows().is_empty()
            || n.outer_outline.is_some()
            || s.draws_focus_ring(h)
            || s.effects.get(&h).is_some_and(|fx| {
                fx.mask.is_some()
                    || !fx.filters.is_empty()
                    || fx.backdrop_blur != 0.
                    || fx.blend != BlendMode::SourceOver
            })
            || n.surface_base.is_some()
            || n.background_image.is_some()
        {
            return Ok(Self::Device);
        }
        // An unfilled rectangular panel with only one edge records just that
        // strip. It needs one texel even when the rest of the layer is empty.
        // Keep the origin and the destination quad on the full clipped box.
        let mut recorded = bare_strip(s, h, shape(n, r, s.scale)).unwrap_or(r);
        if let Some(clip) = s.polygons.get(&h) {
            let Some([l, t, x, y]) = polygon::inset_edges(n, clip, s.scale) else {
                return Ok(Self::Device);
            };
            if !r.intersect(sk::Rect::new(l, t, x, y)) || !recorded.intersect(r) {
                return Ok(Self::Device);
            }
        }
        let dst = sk::Rect::new(
            m.sx * r.left + m.tx,
            m.sy * r.top + m.ty,
            m.sx * r.right + m.tx,
            m.sy * r.bottom + m.ty,
        );
        let (x, y) = (dst.left.floor(), dst.top.floor());
        let Some([sx, sy]) = n.raster_ratio(recorded.width(), recorded.height()) else {
            return Ok(Self::Device);
        };
        let inv = Matrix::from_row(sx, 0., 0., sy, x - sx * dst.left, y - sy * dst.top);
        let Some(restore) = inv.invert() else {
            return Ok(Self::Device);
        };
        let tile = sk::Rect::from_xywh(x, y, (dst.width() * sx).ceil(), (dst.height() * sy).ceil());
        let edge = sk::image_filters::crop(tile, sk::TileMode::Clamp, None)
            .ok_or("scaled layer bounds")?;
        let sample =
            sk::image_filters::matrix_transform(&matrix(restore), sk::FilterMode::Linear, edge)
                .ok_or("scaled layer sampling")?;
        let mut paint = sk::Paint::default();
        paint.set_image_filter(sample);
        c.reset_matrix();
        // An inset clips the resolved quad. Otherwise the final fractional
        // texel can extend past the layout edge but not past an ancestor clip.
        let (clip, quad) = if s.polygons.contains_key(&h) {
            (d.clip, dst)
        } else {
            let extent =
                sk::Rect::from_xywh(dst.left, dst.top, tile.width() / sx, tile.height() / sy);
            (n.shadow_clip.unwrap_or(d.clip), extent)
        };
        c.clip_rect(rect(clip), None, false);
        if !contour::clip_inset(c, [quad.left, quad.top, quad.right, quad.bottom]) {
            c.clip_rect(quad, None, true);
        }
        c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&paint));
        Ok(Self::Scaled(inv))
    }

    fn for_motion(
        self,
        s: &Scene,
        draws: &[Draw],
        c: &sk::Canvas,
        r: sk::Rect,
        resolve_mask: bool,
    ) -> ResultAt<Self> {
        let h = draws[0].node;
        let n = &s.nodes[&h.1];
        let m = n.world;
        if matches!(self, Self::Device)
            && draws.len() == 1
            && n.transformed
            && m.kx == 0.
            && m.ky == 0.
            && (m.sx != 1. || m.sy != 1.)
            && s.motions.scales_layer(h)
        {
            return Self::scaled_face(s, &draws[0], c, r);
        }
        if !s.motions.samples_rigid_transform(h) {
            return Ok(self);
        }
        // An independently animated gradient in a rotating surface is
        // sampled in that surface's coordinates. The inverse for drawing
        // the contents remains absolute, like the display-list transforms.
        let m = match self {
            Self::Filtered {
                inverse: inv,
                world,
            } if world != m && s.has_field_viewport(h) => {
                let local = inv.pre_concat(m);
                if local.kx == 0. && local.ky == 0. {
                    return Ok(self);
                }
                local
            }
            Self::Filtered { .. } | Self::Scaled(_) => return Ok(self),
            _ => m,
        };
        if m.is_identity()
            || (m.sx.hypot(m.ky) - 1.).abs() > f32::EPSILON
            || (m.sy.hypot(m.kx) - 1.).abs() > f32::EPSILON
            || (m.sx * m.kx + m.sy * m.ky).abs() > f32::EPSILON
            || (!s.effects.is_empty()
                && draws.iter().any(|d| {
                    s.effects
                        .get(&d.node)
                        .is_some_and(|f| f.backdrop_blur > 0. || f.blend != BlendMode::SourceOver)
                }))
        {
            return Ok(self);
        }
        let Some(inverse) = n.world.invert() else {
            return Ok(self);
        };
        let filtered = s.effects.get(&h).is_some_and(|f| !f.filters.is_empty());
        // A moving text surface with an exterior shadow paints through
        // the destination clip. Filtering the entire resolved group again
        // blurs its glyphs and samples clear pixels at the viewport edge.
        // Independent translations need the same phase at integral offsets:
        // the label origin inside a snapped surface can still be fractional.
        if !filtered
            && m.is_translate()
            && !s.has_compositing_hint(h)
            && n.shadows().iter().any(|v| paint::alpha(v.color) != 0)
            && draws[1..].iter().any(|d| {
                let child = &s.nodes[&d.node.1];
                child.world == m
                    && child.opacity > 0.
                    && matches!(&child.visual, Visual::Text(t, ..) if !t.trim().is_empty())
            })
        {
            // Record the translation into the shadow-expanded raster surface.
            // Its integral placement on the device is applied at composition.
            let [x, y, ..] = n.local.unwrap_or(draws[0].bounds).edges();
            let mut origin = [x as f32, y as f32];
            for sh in n.shadows() {
                let extent = sh.blur * 1.5 + sh.spread;
                for (i, offset) in [sh.x, sh.y].iter().enumerate() {
                    origin[i] =
                        origin[i].min([x, y][i] as f32 - (extent - offset).ceil() * s.scale);
                }
            }
            let shift = [m.tx, m.ty];
            let offset =
                core::array::from_fn(|i| (origin[i] + shift[i]).rem_euclid(1.) - origin[i]);
            return Ok(Self::Repaint(m, offset));
        }
        if m.is_translate() && m.tx.fract() == 0. && m.ty.fract() == 0. {
            return Ok(self);
        }
        // A text surface with a proven backing paints at the destination
        // phase. Resampling its resolved LCD texels would blend the channels
        // with neighbouring rows. Keep geometric edges continuous.
        #[cfg(windows)]
        if !filtered
            && m.is_translate()
            && !s.layer_text.is_empty()
            && draws.iter().any(|d| s.layer_text.contains(&d.node))
        {
            return Ok(self);
        }
        // Descendant groups under a filter paint at device phase.
        // Changing a child clip must not re-sample the remaining group,
        // and filtering a resolved AA clip again expands its ink.
        if filtered
            && draws[1..].iter().any(|d| {
                let child = &s.nodes[&d.node.1];
                child.clip_children || s.layout.parent(d.node.1) != Some(h.1)
            })
        {
            return Ok(self);
        }
        // A promoted or independently translated 3D text layer has a source quad
        // as well as the filtered contents. Visible overflow expands that
        // quad, while an inherited transform cannot create one here.
        if m.is_translate()
            && ((filtered && !s.has_compositing_hint(h) && s.motions.translates_depth_layer(h))
                || (!filtered
                    && (s.hinted_transform_active(h) || s.motions.independent_translation(h))))
            && draws[1..].iter().any(|d| {
                let child = &s.nodes[&d.node.1];
                child.opacity > 0.
                    && matches!(&child.visual, Visual::Text(t, ..) if !t.trim().is_empty())
            })
            && let Some(local) = n.local
        {
            let extent = draws[1..]
                .iter()
                .filter_map(|d| {
                    let child = &s.nodes[&d.node.1];
                    if child.opacity <= 0. || child.world != m {
                        return None;
                    }
                    child.local
                })
                .fold(local, Rect::bounding_box);
            let mut quad = rect(local);
            let extra = rect(extent);
            if n.visible_axes[0] {
                quad.left = extra.left;
                quad.right = extra.right;
            }
            if n.visible_axes[1] {
                quad.top = extra.top;
                quad.bottom = extra.bottom;
            }
            c.reset_matrix();
            c.translate((m.tx, m.ty));
            c.clip_rect(quad, None, true);
        }
        // Filter the group's premultiplied texels, including its rim,
        // masks and children. Skia allocates on the active backend.
        let filter = sk::image_filters::matrix_transform(&matrix(m), sk::FilterMode::Linear, None)
            .ok_or("motion sampling")?;
        let mut paint = sk::Paint::default();
        paint.set_image_filter(filter);
        if resolve_mask {
            masked_over(&mut paint)?;
        }
        c.reset_matrix();
        c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&paint));
        Ok(Self::Filtered {
            inverse,
            world: n.world,
        })
    }
}
pub(in crate::ui::skia_cpu) fn shape(n: &Node, r: sk::Rect, scale: f32) -> sk::RRect {
    if let Some(ratio) = n.clip_ratio {
        let radius = r.width().min(r.height()) * ratio;
        return sk::RRect::new_rect_xy(r, radius, radius);
    }
    let radius = match n.surface_base.as_deref().unwrap_or(&n.visual) {
        Visual::Panel(_, v) => *v,
        _ if matches!(n.visual, Visual::Picture(_)) => {
            n.clip_ratio.map_or(n.clip_radius, |ratio| {
                r.width().min(r.height()) * ratio / scale
            })
        }
        _ => 0.,
    };
    let radii = if n.decoration.radii == [0.; 4] {
        [radius; 4]
    } else {
        n.decoration.radii
    };
    Clip([r.left, r.top, r.right, r.bottom], radii.map(|v| v * scale)).shape()
}
fn brush(ink: Ink, accent: u32) -> sk::Paint {
    let mut p = sk::Paint::default();
    p.set_anti_alias(true).set_color(color(ink, accent));
    p
}

#[allow(deprecated)]
fn ramp(
    r: sk::Rect,
    field: &Field,
    stops: impl Iterator<Item = (f32, sk::Color4f)>,
    repeat: bool,
    accent: u32,
) -> ResultAt<sk::Paint> {
    if let Field::Solid(ink) = field {
        return Ok(brush(*ink, accent));
    }
    let (mut pos, colors): (Vec<_>, Vec<_>) = stops.unzip();
    let lo = *pos.first().ok_or("gradient stops")?;
    let hi = *pos.last().ok_or("gradient stops")?;
    let (a, b) = if repeat {
        (lo, hi)
    } else if matches!(field, Field::Linear { .. }) {
        (lo.min(0.), hi.max(1.))
    } else {
        (0., 1.)
    };
    if a >= b {
        return Err("gradient range");
    }
    let pt = |[x, y]: [f32; 2]| (r.left + x * r.width(), r.top + y * r.height());
    for p in &mut pos {
        *p = ((*p - a) / (b - a)).clamp(0., 1.);
    }
    let mode = if repeat {
        sk::TileMode::Repeat
    } else {
        sk::TileMode::Clamp
    };
    let colors = colors.as_slice();
    let at = Some(pos.as_slice());
    let flags = Some(sk::gradient_shader::Flags::INTERPOLATE_COLORS_IN_PREMUL);
    let sh = match *field {
        Field::Solid(_) => unreachable!(),
        Field::Linear { start, end } => {
            let (x, y) = pt(start);
            let (u, v) = pt(end);
            let point = |t: f32| (x + t * (u - x), y + t * (v - y));
            sk::gradient_shader::linear((point(a), point(b)), colors, at, mode, flags, None)
        }
        Field::Radial {
            center,
            radii: [rx, ry],
        } => {
            let (x, y) = pt(center);
            let local =
                sk::Matrix::new_all(rx * r.width(), 0., x, 0., ry * r.height(), y, 0., 0., 1.);
            sk::gradient_shader::two_point_conical(
                (0., 0.),
                a,
                (0., 0.),
                b,
                colors,
                at,
                mode,
                flags,
                Some(&local),
            )
        }
        Field::Conic { center, turns } => {
            let point = pt(center);
            let local = sk::Matrix::rotate_deg_pivot(turns * 360., point);
            // Keep the angle and stop selection identical to the ordered
            // canvas pipeline, including pixels exactly on a hard stop.
            let ramp =
                sk::gradient_shader::linear(((a, 0.), (b, 0.)), colors, at, mode, flags, None)
                    .ok_or("conic ramp")?;
            sampling::sweep(ramp, [point.0, point.1], &local)
        }
    }
    .ok_or("gradient")?;
    let mut p = sk::Paint::default();
    p.set_shader(sh).set_anti_alias(true);
    Ok(p)
}
fn precise(r: sk::Rect, f: &PreciseFill) -> ResultAt<sk::Paint> {
    ramp(
        r,
        &f.field,
        f.stops
            .iter()
            .map(|&(x, [r, g, b, a])| (x, sk::Color4f::new(r, g, b, a))),
        f.repeat,
        0,
    )
}
fn fill(r: sk::Rect, f: &LayerFill, accent: u32) -> ResultAt<sk::Paint> {
    ramp(
        r,
        &f.field,
        f.stops
            .iter()
            .map(|&(x, c)| (x, sk::Color4f::from(color(c, accent)))),
        false,
        accent,
    )
}
fn intersect(c: &sk::Canvas, r: sk::Rect, p: &sk::Paint) {
    let mut mask = sk::Paint::default();
    mask.set_blend_mode(sk::BlendMode::DstIn);
    c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&mask));
    c.draw_rect(r, p);
    c.restore();
}
fn radial_mask(r: sk::Rect, m: &RadialMask, scale: f32) -> ResultAt<sk::Paint> {
    let rr = m.radii[1] * scale;
    let f = Field::Radial {
        center: std::array::from_fn(|i| {
            m.center[i] + m.offset[i] * scale / [r.width(), r.height()][i]
        }),
        radii: [rr / r.width(), rr / r.height()],
    };
    ramp(
        r,
        &f,
        (0..2).map(|i| {
            (
                m.radii[i] / m.radii[1],
                sk::Color4f::new(1., 1., 1., m.alpha[i]),
            )
        }),
        false,
        0,
    )
}

#[test]
fn radial_coordinates_preserve_stops_and_off_center_placement() {
    let mask = RadialMask {
        center: [0.25, 0.5],
        offset: [1., -2.],
        radii: [2., 6.],
        alpha: [1., 0.],
    };
    let info = sk::ImageInfo::new((1, 1), sk::ColorType::RGBAF32, sk::AlphaType::Premul, None);
    let mut surface = sk::surfaces::raster(&info, None, None).unwrap();
    for scale in [1., 1.25, 1.5, 2.] {
        let bounds = sk::Rect::from_xywh(12., 10., 40. * scale, 30. * scale);
        let shader = radial_mask(bounds, &mask, scale).unwrap();
        for (r, a) in [(0., 1.), (2., 1.), (3., 0.75), (6., 0.), (8., 0.)] {
            // Position the requested coordinate exactly at the sample center.
            let c = surface.canvas();
            c.clear(sk::Color::TRANSPARENT);
            c.save();
            c.translate((0.5 - (12. + (11. + r) * scale), 0.5 - (10. + 13. * scale)));
            c.draw_rect(bounds, &shader);
            c.restore();
            let value = surface.peek_pixels().unwrap().get_alpha_f((0, 0));
            assert!((value - a).abs() < 1e-5, "{scale} {r} {value}");
        }
    }
}

pub(in crate::ui) fn row_filter(n: &Node, fx: &LayerStyle) -> bool {
    matches!(n.visual, Visual::Panel(..))
        && !n.transformed
        && n.shift_phase() == 0.
        && n.outer_outline.is_none()
        && n.shadows().is_empty()
        && fx.blend == BlendMode::SourceOver
        && fx.backdrop_blur == 0.
        && match fx.filters.as_slice() {
            [Effect::GaussianBlur(sigma)] => *sigma > 0.,
            [Effect::Shadow(..)] => true,
            _ => false,
        }
}

fn mask(s: &Scene, h: Handle, c: &sk::Canvas, plane: Plane) -> ResultAt {
    let n = &s.nodes[&h.1];
    let Some(local) = n.local else { return Ok(()) };
    let r = rect(local);
    plane.spatial(c, n);
    if let Some(m) = s.effects.get(&h).and_then(|v| v.mask.as_ref()) {
        intersect(c, r, &fill(r, m, s.accent)?);
    }
    if let Some(m) = s.precise.get(&h).and_then(|v| v.mask.as_ref()) {
        let mut p = precise(r, m)?;
        if matches!(n.visual, Visual::Empty) {
            p.set_anti_alias(false);
        }
        intersect(c, r, &p);
    }
    if let Some(m) = s.relative_masks.get(&h) {
        intersect(
            c,
            r,
            &precise(r, &m.resolve([r.width(), r.height()], s.scale))?,
        );
    }
    if let Some(m) = &n.radial_mask {
        let p = radial_mask(r, m, s.scale)?;
        intersect(c, r, &p);
    }
    if let Some(stack) = s.mask_stacks.get(&h) {
        let mut m = sk::Paint::default();
        m.set_blend_mode(sk::BlendMode::DstIn);
        c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&m));
        for (i, (blend, f)) in stack.iter().enumerate() {
            let mut p = precise(r, f)?;
            p.set_blend_mode(if i == 0 {
                sk::BlendMode::Src
            } else {
                match blend {
                    MaskComposite::Add => sk::BlendMode::SrcOver,
                    MaskComposite::Subtract => sk::BlendMode::SrcOut,
                    MaskComposite::Intersect => sk::BlendMode::SrcIn,
                    MaskComposite::Exclude => sk::BlendMode::Xor,
                }
            });
            if let Some((bounds, edge)) = sampling::quad(c, r)
                && let Some(source) = p.shader()
            {
                p.set_shader(sk::shaders::blend(sk::BlendMode::DstIn, source, edge))
                    .set_anti_alias(false);
                c.draw_rect(bounds, &p);
            } else {
                c.draw_rect(r, &p);
            }
        }
        c.restore();
    }
    Ok(())
}

struct Scope {
    plane: Plane,
    end: usize,
    h: Handle,
    mark: usize,
    content: usize,
    masked: bool,
    isolated: bool,
    scope_bytes: usize,
    opacity_on_restore: bool,
    children: usize,
    defer_outline: bool,
}
/// A fully covered disk on a clear backing has a single analytic clip.
/// Reuse the conservative damage envelope for the leading conic fringe
/// only. The ordinary child clip and hit rectangle stay unchanged.
fn disk_fringe(s: &Scene, draws: &[Draw], c: &sk::Canvas, mask: sk::RRect) {
    let [outer, fill] = draws else {
        return;
    };
    let parent = &s.nodes[&outer.node.1];
    let child = &s.nodes[&fill.node.1];
    let Visual::Panel(ink, 0.) = child.visual else {
        return;
    };
    let Some(area) = parent
        .disk_envelope()
        .and_then(|r| r.intersection(parent.shadow_clip?))
    else {
        return;
    };
    if !mask.is_oval()
        || mask.width() != mask.height()
        || Some(fill.clip) != parent.local
        || *mask.rect() != rect(fill.clip)
        || paint::alpha(ink) != 255
        || child.decoration.radii != [0.; 4]
        || !(matches!(parent.visual, Visual::Empty)
            || matches!(parent.visual, Visual::Panel(v, _) if paint::alpha(v) == 0))
        || [outer, fill].iter().any(|d| {
            let n = &s.nodes[&d.node.1];
            n.transformed
                || n.native
                || n.opacity != 1.
                || n.shift_phase() != 0.
                || n.gradient.is_some()
                || n.decoration.border.is_some()
                || n.border_colors.is_some()
                || n.clip_radius != 0.
                || n.clip_ratio.is_some()
                || n.radial_mask.is_some()
                || !n.shadows().is_empty()
                || !n.inset_shadows.is_empty()
                || n.outer_outline.is_some()
                || n.inset_outline.is_some()
                || n.background_image.is_some()
                || n.surface_base.is_some()
                || s.effects.contains_key(&d.node)
                || s.has_fields(d.node)
        })
    {
        return;
    }
    if let Some(alpha) = contour::conic(mask) {
        let mark = c.save();
        c.clip_rect(mask.rect(), sk::ClipOp::Difference, false);
        contour::shade(c, rect(area), color(ink, s.accent), alpha);
        c.restore_to_count(mark);
    }
}

// A clip containing every source pixel of a leaf must not attenuate
// its silhouette a second time. A rounded partial border, on the other
// hand, has an independent curved join and still needs the clip.
fn contains_leaf(
    s: &Scene,
    h: Handle,
    rr: sk::RRect,
    [x, y, r, b]: [f32; 4],
    scaled: bool,
) -> bool {
    let n = &s.nodes[&h.1];
    let Visual::Panel(..) = n.visual else {
        return false;
    };
    if n.native
        || n.has_editor()
        || n.outer_outline.is_some()
        || s.draws_focus_ring(h)
        || !n.shadows().is_empty()
        || s.effects.contains_key(&h)
        || n.border_pattern != OutlinePattern::Solid
    {
        return false;
    }
    let contains = |a: &sk::Rect| x <= a.left && y <= a.top && r >= a.right && b >= a.bottom;
    contains(rr.rect())
        || bare_strip(s, h, rr).is_some_and(|side| {
            // The scaled quad already clips a strip covering every source
            // texel. Applying the same scissor in the tile would attenuate it twice.
            contains(&side)
                || (scaled
                    && x >= side.left
                    && y >= side.top
                    && r <= side.right
                    && b <= side.bottom)
        })
}

fn bare_strip(s: &Scene, h: Handle, rr: sk::RRect) -> Option<sk::Rect> {
    let n = &s.nodes[&h.1];
    let Visual::Panel(ink, _) = n.visual else {
        return None;
    };
    if !rr.is_rect()
        || paint::alpha(ink) != 0
        || n.border_pattern != OutlinePattern::Solid
        || n.inset_outline.is_some()
        || !n.inset_shadows.is_empty()
        || n.gradient.is_some()
        || n.background_image.is_some()
        || n.image_background.is_some()
        || n.surface_base.is_some()
        || s.effects
            .get(&h)
            .is_some_and(|fx| !fx.backgrounds.is_empty())
        || s.precise.contains_key(&h)
        || s.relative.contains_key(&h)
    {
        return None;
    }
    s.layout
        .layout(h.1)
        .ok()
        .and_then(|layout| single_strip(*rr.rect(), paint::widths(layout.border, s.scale)))
}

// Restoring a raster layer can use different integer source-over paths
// for a bitmap and a filtered bitmap. Keep the same premultiplied blend
// until the destination write, including at identity animation endpoints.
fn masked_over(p: &mut sk::Paint) -> ResultAt {
    std::thread_local! {
        static OVER: Option<sk::Blender> = sk::RuntimeEffect::make_for_blender(
            "half4 main(half4 src, half4 dst) { return src + dst * (1. - src.a); }",
            None,
        ).ok().and_then(|effect| effect.make_blender(sk::Data::new_empty(), None));
    }
    p.set_blender(OVER.with(Clone::clone).ok_or("masked source-over")?);
    Ok(())
}

fn begin(
    _index: usize,
    parent: Option<&Scope>,
    s: &mut Scene,
    draws: &[Draw],
    c: &sk::Canvas,
    st: &mut Stats,
) -> ResultAt<Scope> {
    let d = &draws[0];
    let h = d.node;
    let n = &s.nodes[&h.1];
    let mark = c.save();
    let local = n.local.unwrap_or(d.bounds);
    let r = if let Some(&[l, t, r, b]) = n.side_frame.as_deref() {
        sk::Rect::new(l, t, r, b)
    } else if n.continuous_panel() {
        let [l, t, r, b] = n.panel_edges(s.scale);
        sk::Rect::new(l, t, r, b)
    } else {
        rect(local)
    };
    let rr = shape(n, r, s.scale);
    // Apply the inherited overflow clip in device space to the complete
    // subtree, including decorations drawn after restoring the content clip.
    let plane = parent.map_or(Plane::default(), |scope| scope.plane);
    if let Some(clip) = n.effect_clip {
        plane.device(c);
        c.clip_rect(rect(clip), None, false);
    }
    let phased = if plane.inverse().is_none() && n.background_clip == BackgroundClip::BorderBox {
        sampling::translated_panel(s, n, draws, rr)
    } else {
        None
    };
    let fx = s.effects.get(&h);
    let masked = n.radial_mask.is_some()
        || s.mask_stacks.contains_key(&h)
        || s.relative_masks.contains_key(&h)
        || s.precise.get(&h).is_some_and(|v| v.mask.is_some())
        || fx.is_some_and(|v| v.mask.is_some());
    // Composite the mask once, on the outermost layer that restores it
    // onto the destination. A moving layer already includes its mask.
    let resolve_mask = masked
        && matches!(plane, Plane::Device)
        && !parent.is_some_and(|p| p.isolated)
        && fx.is_none_or(|f| f.blend == BlendMode::SourceOver);
    let plane = if phased.is_some() {
        plane
    } else {
        plane.for_motion(s, draws, c, r, resolve_mask)?
    };
    plane.spatial(c, n);
    // Explicit clip-radius applies to the whole subtree, independently of
    // overflow clipping (padding box) and the panel's own border radii.
    let clip_radius = n.clip_ratio.map_or(n.clip_radius * s.scale, |ratio| {
        r.width().min(r.height()) * ratio
    });
    if clip_radius > 0. {
        c.clip_rrect(
            sk::RRect::new_rect_xy(r, clip_radius, clip_radius),
            None,
            true,
        );
    }
    let clipped_face = s.polygons.get(&h).is_some_and(|clip| {
        let polygon::ClipPath::Polygon(poly) = clip else {
            return false;
        };
        let [_, _, w, h] = n.layout_bounds;
        n.transformed
            && n.world.kx != 0.
            && !rr.is_rect()
            && !n.native
            && matches!(n.visual, Visual::Panel(..))
            && n.decoration
                .border
                .is_some_and(|ink| paint::alpha(ink) == 0)
            && n.border_colors.is_none()
            && n.gradient.is_none()
            && n.background_image.is_none()
            && n.surface_base.is_none()
            && contour::clip_triangle(c, poly, (r.left, r.top).into(), [w * s.scale, h * s.scale])
    });
    if !clipped_face && let Some(clip) = s.polygons.get(&h) {
        if let Some(bounds) = polygon::inset_edges(n, clip, s.scale) {
            if !(draws.len() == 1
                && (!n.transformed || matches!(plane, Plane::Scaled(_)))
                && contains_leaf(s, h, rr, bounds, matches!(plane, Plane::Scaled(_))))
                && !contour::clip_inset(c, bounds)
            {
                let [l, t, r, b] = bounds;
                let area = sk::Rect::new(l, t, r, b);
                if matches!(plane, Plane::Scaled(_)) {
                    let m = c.local_to_device_as_3x3();
                    let (box_, _) = m.map_rect(area);
                    c.reset_matrix();
                    if !contour::clip_inset(c, [box_.left, box_.top, box_.right, box_.bottom]) {
                        c.clip_rect(box_, None, true);
                    }
                    c.concat(&m);
                } else {
                    c.clip_rect(area, None, true);
                }
            }
        } else if let polygon::ClipPath::Polygon(poly) = clip {
            let points: Vec<sk::Point> = poly
                .iter()
                .map(|[x, y]| sk::Point::new(r.left + x * r.width(), r.top + y * r.height()))
                .collect();
            c.clip_path(&sk::Path::polygon(&points, true, None, None), None, true);
        }
    }
    let mut p = sk::Paint::default();
    if let Some(f) = fx {
        p.set_blend_mode(blend(f.blend));
    }
    let isolate = masked
        || n.opacity != 1.
        || fx.is_some_and(|v| v.blend != BlendMode::SourceOver || !v.filters.is_empty());
    let isolated = parent.is_some_and(|p| p.isolated) || isolate || plane.inverse().is_some();
    #[cfg(feature = "vulkan")]
    let gpu =
        (isolate || fx.is_some_and(|v| v.backdrop_blur > 0.)) && c.recording_context().is_some();
    #[cfg(all(
        feature = "vulkan",
        feature = "inspector-live",
        not(target_arch = "wasm32")
    ))]
    if gpu && let Some(live) = s.live.as_mut().filter(|l| l.active) {
        let kind = if masked {
            "mask"
        } else if fx.is_some_and(|f| f.backdrop_blur > 0. || !f.filters.is_empty()) {
            "effect"
        } else {
            "group"
        };
        live.depth.isolation(h, kind, d.bounds);
    }
    // Bound the output before either saveLayer. Only an isolated leaf with
    // a transparent exterior can be narrowed independently of its children.
    // Keep the device scanline origin: moving it can change both Skia path
    // coverage and the sampling phase of a fractional shadow.
    #[cfg(not(feature = "vulkan"))]
    let gpu = false;
    if !gpu
        && draws.len() == 1
        && plane.inverse().is_none()
        && !masked
        && fx.is_some_and(|f| row_filter(n, f))
    {
        let area = rect(s.paint_region(draws, 0));
        c.clip_rect(
            sk::Rect::new(0., area.top, s.width as f32, area.bottom),
            None,
            false,
        );
    }
    // Preserve the source precision of a single solid paint through opacity.
    // Groups, masks and filters must resolve their premultiplied input first.
    let single_paint = n.opacity < 1.
        && !n.transformed
        && draws.len() == 1
        && !masked
        && fx.is_none()
        && n.shadows().is_empty()
        && n.inset_shadows.is_empty()
        && !n.native
        && !n.has_editor()
        && n.gradient.is_none()
        && n.background_image.is_none()
        && n.image_background.is_none()
        && n.border_colors.is_none()
        && n.surface_base.is_none()
        && n.outer_outline.is_none()
        && n.inset_outline.is_none()
        && !s.draws_focus_ring(h)
        && !s.precise.contains_key(&h)
        && !s.relative.contains_key(&h)
        && matches!(n.visual, Visual::Panel(ink,_) if (paint::alpha(ink)>0)
            != n.decoration.border.is_some_and(|v| paint::alpha(v)>0));
    // For a non-normal blend, feed the compositor a floating point source
    // alpha. Premultiplying an N32 layer before blending loses that precision.
    let high_precision =
        single_paint || (n.opacity < 1. && fx.is_some_and(|f| f.blend != BlendMode::SourceOver));
    // A translating surface already resolves coverage into premultiplied texels.
    // Apply its concurrent fade during source-over, without an extra N32 DstIn
    // write between coverage and the destination blend.
    let opacity_on_restore = high_precision
        || (n.opacity < 1. && !masked && phased.as_ref().is_some_and(|(_, fading)| *fading));
    if resolve_mask && plane.inverse().is_none() {
        masked_over(&mut p)?;
    }
    let mut scope_bytes = parent.map_or(0, |scope| scope.scope_bytes);
    if isolate {
        if opacity_on_restore {
            // Preserve the floating-point factor until the final conversion to N32.
            p.set_color_filter(sk::color_filters::matrix_row_major(
                &[
                    1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0.,
                    n.opacity, 0.,
                ],
                None,
            ));
        }
        let mut layer = sk::canvas::SaveLayerRec::default().paint(&p);
        if high_precision {
            layer = layer.flags(sk::canvas::SaveLayerFlags::F16_COLOR_TYPE);
            if single_paint {
                layer = layer.bounds(&r);
            }
        }
        #[cfg(windows)]
        let layer = if !opacity_on_restore
            && !s.layer_text.is_empty()
            && draws.iter().any(|d| s.layer_text.contains(&d.node))
            && !masked
            && fx.is_none()
            && !parent.is_some_and(|p| p.isolated)
        {
            layer.flags(sk::canvas::SaveLayerFlags::PRESERVE_LCD_TEXT)
        } else {
            layer
        };
        c.save_layer(&layer);
        #[cfg(feature = "vulkan")]
        if gpu {
            st.gpu_isolations += 1;
            // The scope resolves its own layer and, when present, applies
            // the mask separately before blending into the parent.
            st.gpu_effect_passes += 1 + usize::from(masked);
        }
        scope_bytes =
            scope_bytes.saturating_add((r.width().ceil() * r.height().ceil() * 4.) as usize);
        st.composition_bytes = st.composition_bytes.max(scope_bytes);
    }
    let content = c.save();
    if let Some(f) = fx
        && !f.filters.is_empty()
    {
        let mut p = sk::Paint::default();
        let mut chain = None;
        for op in &f.filters {
            if matches!(op, Effect::Blur(v) | Effect::GaussianBlur(v) if *v == 0.) {
                continue;
            }
            chain = Some(filter(op, s.scale, s.accent, chain).ok_or("layer filter")?);
            #[cfg(feature = "vulkan")]
            if gpu {
                st.gpu_effect_passes += 1;
            }
        }
        p.set_image_filter(chain);
        c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&p));
    }
    // The node's own scissor only encloses its face. Draw the shadow in
    // the same effect group, but use the inherited, device-space overflow
    // limit before restoring the local transform for the actual shape.
    if !n.shadows().is_empty()
        && let Some(clip) = n.shadow_clip
    {
        let save = c.save();
        plane.device(c);
        c.clip_rect(rect(clip), None, false);
        plane.spatial(c, n);
        let opaque = n.background_clip == BackgroundClip::BorderBox
            && matches!(n.visual, Visual::Panel(ink, _) if paint::alpha(ink) == 255 && n.gradient.is_none());
        shadows::outer(c, rr, n.shadows(), s.scale, s.accent, opaque).ok_or("outer shadow")?;
        c.restore_to_count(save);
        st.skia_shadows += n.shadows().len();
    }
    let inside = c.save();
    plane.device(c);
    if !matches!(plane, Plane::Scaled(_)) {
        c.clip_rect(rect(d.clip), None, false);
    }
    plane.spatial(c, n);
    // Rectangular fields sample the shader at pixel centers. A second
    // antialiased boundary attenuates the edge of an analytic mask.
    let field = |mut paint: sk::Paint| {
        if rr.is_rect() && matches!(n.visual, Visual::Empty) {
            paint.set_anti_alias(false);
        }
        if matches!(plane, Plane::Scaled(_))
            && !rr.is_rect()
            && let Some(clip) = contour::scaled(rr, c)
        {
            let mark = c.save();
            c.clip_shader(clip, None);
            c.draw_paint(&paint);
            c.restore_to_count(mark);
        } else {
            c.draw_rrect(rr, &paint);
        }
    };
    if let Some(f) = fx {
        let sigma = f.backdrop_blur * s.scale;
        if sigma > 0. {
            let t = c.save();
            c.clip_rrect(rr, None, true);
            let filter =
                gaussian_filter(sigma, sk::TileMode::Clamp, None).ok_or("backdrop blur")?;
            c.save_layer(&sk::canvas::SaveLayerRec::default().backdrop(&filter));
            c.restore_to_count(t);
            st.skia_blurs += 1;
            #[cfg(feature = "vulkan")]
            if gpu {
                st.gpu_effect_passes += 1;
            }
        }
        for layer in &f.backgrounds {
            field(fill(r, layer, s.accent)?);
        }
    }
    if let Some(f) = s.precise.get(&h) {
        for layer in &f.backgrounds {
            let mut p = precise(r, layer)?;
            if let Some(sh) = p.shader().and_then(sampling::dither) {
                p.set_shader(sh);
            }
            field(p);
        }
    }
    if let Some(f) = s.relative.get(&h) {
        #[cfg(feature = "vulkan")]
        if c.recording_context().is_some() {
            st.gpu_effect_passes += 1;
        }
        let source = c
            .local_to_device_as_3x3()
            .is_identity()
            .then(|| n.panel_edges(s.scale));
        let resolved = f.linear_stops(local, s.scale, source);
        c.draw_rrect(rr, &precise(r, &resolved)?);
    }
    c.restore_to_count(inside);
    #[cfg(windows)]
    let allow_text = !isolated || s.layer_text.contains(&h);
    #[cfg(not(windows))]
    let allow_text = !isolated;
    let mut key = Key {
        device_text: matches!(plane, Plane::Repaint(m, _) if m == n.world) && !allow_text,
        lcd: label_lcd(n) && allow_text && (n.world.is_identity() || n.world.is_translate()),
        bounds: local,
        fill_edges: n.side_frame.as_deref().copied(),
        clip: if n.transformed {
            local
        } else {
            n.panel_clip(d.clip)
        },
        scale: s.scale,
        accent: s.accent,
        visual: n.visual.clone(),
        decoration: panel_decoration(n, s.accent),
        button_theme: ButtonTheme::from_node(n),
        fill_insets: n.fill_insets.as_deref().copied().unwrap_or_default(),
        widths: paint::widths(
            s.layout.layout(h.1).map_err(|_| "border layout")?.border,
            s.scale,
        ),
        shadows: Vec::new(),
        shadow_clip: None,
        full_disk: full_disk(n),
        gradient: n.gradient.as_deref().copied(),
        gradient_dither: n.gradient_dither,
        blur: 0.,
        clips: vec![],
        text: None,
        fit: n.fit,
        position: n.image_position,
        #[cfg(feature = "svg")]
        image_box: None,
    };
    let widths = key.widths;
    // Side colors override the base decoration, including during a transition.
    // A uniform translucent rim must share the fill's outer coverage.
    if let Some(colors) = n.border_colors {
        key.decoration.border = colors.iter().all(|&v| v == colors[0]).then_some(colors[0]);
    }
    // A solid panel can share the same recording as flat scene replay.
    // The button theme needs the rim to compute the centerline radius
    // and disabled backing even when only a sibling needs compositing.
    // Keep a border separate when intervening images, insets or other
    // sources need to appear between the background and the border.
    let shared_border = matches!(n.visual, Visual::Panel(..))
        && key.fill_insets == [0.; 4]
        && n.surface_base.is_none()
        && !n.native
        && n.image_background.is_none()
        && n.background_image.is_none()
        && n.inset_shadows.is_empty()
        && n.border_pattern == OutlinePattern::Solid
        && key
            .decoration
            .border
            .is_some_and(|ink| key.button_theme.is_some() || paint::alpha(ink) < 255);
    if !shared_border {
        key.decoration.border = key.decoration.border.filter(|ink| paint::alpha(*ink) == 0);
    }
    if matches!(n.visual, Visual::Empty) {
        key.visual = Visual::Panel(Ink::Rgba(0), 0.);
    }
    let visual_save = c.save();
    plane.device(c);
    let mut strips = Vec::new();
    let fill_clip = s.table_background_clip(h.1, n.panel_clip(d.clip), &mut strips);
    if !strips.is_empty() {
        strips.extend(fill_clip);
        clip_damage(c, &strips);
    } else if !matches!(plane, Plane::Scaled(_)) || fill_clip != Some(d.clip) {
        c.clip_rect(fill_clip.map(rect).unwrap_or_default(), None, false);
    }
    plane.spatial(c, n);
    #[cfg(windows)]
    if key.lcd && plane.inverse().is_none() && s.layer_text.contains(&h) && n.world.is_translate() {
        // Snap the baseline, but let the font strike select its inline
        // phase from the combined local origin and device translation.
        key.device_text = true;
        c.reset_matrix();
        c.translate((n.world.tx + n.shift_phase(), n.world.ty.round()));
    }
    if let Some(base) = n.surface_base.as_deref() {
        match base {
            Visual::Panel(ink, _) => {
                c.draw_rrect(rr, &brush(*ink, s.accent));
            }
            Visual::Picture(image) => {
                picture(c, image, r, n.fit, n.image_position, s.scale)?;
            }
            Visual::Empty => {}
            _ => {
                let frame = std::mem::replace(&mut key.visual, base.clone());
                let background = key
                    .record(n, &mut s.fonts, local.bounding_box(d.clip))
                    .ok_or("surface background")?;
                background.play(c, st);
                key = background.key;
                key.visual = frame;
            }
        }
    }
    if let Some(bg) = n.image_background {
        c.draw_rrect(rr, &brush(bg, s.accent));
    }
    let mut image_base = None;
    if n.native {
        let role = if let Some(ind) = n.native_indicator {
            ind.paint_role()
        } else {
            s.semantics(h).ok_or("native semantics")?.1.clone()
        };
        let state = ControlState {
            hover: s.input.native_hover == Some(h),
            ..s.control_state(h).map_err(|_| "native state")?
        };
        let mark = c.save();
        c.translate((r.left, r.top));
        forms::draw_skia(
            c,
            (r, n.native_edges(s.scale)),
            &role,
            state,
            n.progress.as_deref(),
            s.scale,
            s.appearance == Appearance::Dark,
        );
        c.restore_to_count(mark);
    } else if key.fill_insets != [0.; 4]
        && key.gradient.is_none()
        && let Visual::Panel(ink, _) = n.visual
    {
        inset_fill(c, &rr, key.fill_insets, color(ink, s.accent));
    } else if let Some((sh, _)) = phased.as_ref() {
        c.draw_rect(
            r.with_outset((1., 1.)),
            sk::Paint::default().set_shader(sh.clone()),
        );
    } else if n.background_image.is_some()
        && !rr.is_rect()
        && n.surface_base.is_none()
        && key.gradient.is_none()
        && let Visual::Panel(ink, _) = n.visual
        && paint::alpha(ink) > 0
        && inner_border(&rr, widths).is_some()
    {
        image_base = Some(ink);
    } else if rr.is_rect()
        && key.gradient.is_none()
        && !shared_border
        && let Visual::Panel(ink, _) = n.visual
        && let Some((bounds, mask)) = sampling::quad(c, r)
    {
        contour::shade(c, bounds, color(ink, s.accent), mask);
    } else if clipped_face && let Visual::Panel(ink, _) = n.visual {
        // A transparent border separates the transformed rectangular
        // background from its rounded AA clip. Both coverages are
        // independent of the percentage clip already in effect.
        let mark = c.save();
        c.clip_rrect(rr, None, true);
        if !contour::fill(c, sk::RRect::new_rect(r), color(ink, s.accent)) {
            c.draw_rect(r, &brush(ink, s.accent));
        }
        c.restore_to_count(mark);
    } else if (matches!(plane, Plane::Repaint(m, _) if m == n.world)
        || (matches!(plane, Plane::Device) && (uniform_shrink(n.world) || n.world.is_translate())))
        && shared_border
        && key.decoration.border.is_some_and(|v| paint::alpha(v) == 0)
        && key.gradient.is_none()
        && !rr.is_rect()
        && let Visual::Panel(ink, _) = n.visual
    {
        // The device scissor already bounds this fill. A second integer clip
        // in local space would drop the partially visible leading/trailing pixel.
        if !contour::fill(c, rr, color(ink, s.accent)) {
            c.draw_rrect(rr, &brush(ink, s.accent));
        }
    } else if matches!(plane, Plane::Scaled(_))
        && let Visual::Panel(ink, _) = n.visual
        && key.gradient.is_none()
        && !shared_border
    {
        c.draw_rrect(rr, &brush(ink, s.accent));
    } else if n.side_frame.is_some()
        && let Visual::Panel(ink, _) = n.visual
    {
        let face = inner_border(&rr, widths.map(|w| w * 0.5)).unwrap_or(rr);
        if !rounded_fill(c, face, color(ink, s.accent)) {
            c.draw_rrect(face, &brush(ink, s.accent));
        }
    } else if n.continuous_panel()
        && let Visual::Panel(ink, _) = n.visual
    {
        if !contour::fill(c, rr, color(ink, s.accent)) {
            c.draw_rrect(rr, &brush(ink, s.accent));
        }
    } else if let Visual::Picture(img) = &n.visual {
        if clip_radius == 0. {
            c.clip_rrect(rr, None, true);
        }
        let layout = s.layout.layout(h.1).map_err(|_| "picture layout")?;
        let [l, t, right, b] =
            paint::widths(layout.border + layout.padding, s.scale).map(f32::round);
        let dst = sk::Rect::new(r.left + l, r.top + t, r.right - right, r.bottom - b);
        if img.0.bitmap().is_some() {
            let natural = n.surface_base.as_ref().and(n.surface_size);
            draw_bitmap(
                c,
                &shared_bitmap(img).ok_or("bitmap")?,
                dst,
                n.fit,
                n.image_position,
                s.scale,
                natural,
            );
        } else {
            #[cfg(feature = "svg")]
            let dst = svg_viewport(dst, n.image_box.as_deref());
            picture(c, img, dst, n.fit, n.image_position, s.scale)?;
        }
    } else {
        let op = s
            .gradients
            .record(
                key,
                n,
                &mut s.fonts,
                local
                    .bounding_box(d.clip)
                    .bounding_box(n.shadow_clip.unwrap_or(d.clip)),
                s.cache_limit * 4,
                st,
            )
            .ok_or("visual")?;
        op.play(c, st);
    }
    c.restore_to_count(visual_save);
    if !shared_border && phased.is_none() {
        if n.background_image.is_some() || !n.inset_shadows.is_empty() {
            background_layers(s, d, c, plane, rr, widths, image_base)?;
        }
        border(s, d, c, plane, rr, widths, st)?;
    }
    if let Some((prefix, [w, h])) = n.prefix.as_deref() {
        let img = match prefix {
            PrefixSource::Single(img) => img,
            PrefixSource::Density(imgs) => &imgs[usize::from(s.scale > 1.)],
        };
        let [x, y, _] = n.text_insets;
        let dst = sk::Rect::from_xywh(
            r.left + x * s.scale,
            r.top + y * s.scale,
            w * s.scale,
            h * s.scale,
        );
        let mark = c.save();
        c.clip_rect(r, None, false);
        // A single prefix is a pixel image. A density set is sampled at
        // the requested logical size even when the current DPR is 1.
        if let (PrefixSource::Single(_), Source::Bitmap(_)) = (prefix, img.0.as_ref()) {
            c.draw_image_rect_with_sampling_options(
                shared_bitmap(img).ok_or("prefix image")?,
                None,
                dst,
                sk::FilterMode::Nearest,
                &sk::Paint::default(),
            );
        } else {
            picture(c, img, dst, ImageFit::Stretch, [0.5, 0.5], s.scale)?;
        }
        c.restore_to_count(mark);
    }
    let end = n.end;
    #[cfg(feature = "text-input")]
    if n.has_editor() {
        let mark = c.save();
        editor(s, h, c, _index).ok_or("text field")?;
        st.rasterized += 1;
        if let Some(e) = &s.nodes[&h.1].editor
            && e.resize != ResizeMode::None
        {
            resize::grip(
                c,
                r.width(),
                r.height(),
                s.scale,
                s.layout.layout(h.1).map_err(|_| "grip")?.border,
                e.web_rows.is_some(),
            );
        }
        c.restore_to_count(mark);
    }
    let n = &s.nodes[&h.1];
    let children = c.save();
    if let Some(m) = s.child_mask(h) {
        let mask = Clip(m.edges, m.radii).shape();
        if !isolated {
            disk_fringe(s, draws, c, mask);
        }
        if !contour::clip(c, mask) {
            c.clip_rrect(mask, None, true);
        }
    } else if n.visible_axes == [false; 2]
        && n.clip_radius == 0.
        && n.clip_ratio.is_none()
        && (n.world.kx != 0. || n.world.ky != 0.)
    {
        // The bounding rectangle in Draw::clip is only a coarse scissor
        // for a rotated or skewed ancestor. Restrict its children in the
        // ancestor's local space, with the same pixel-center test as input.
        c.clip_rect(rect(local), None, false);
    }
    Ok(Scope {
        plane,
        h,
        end,
        mark,
        content,
        masked,
        isolated,
        scope_bytes,
        opacity_on_restore,
        children,
        defer_outline: false,
    })
}
fn finish(s: &Scene, scope: Scope, c: &sk::Canvas, st: &mut Stats) -> ResultAt {
    c.restore_to_count(scope.children);
    scope.plane.spatial(c, &s.nodes[&scope.h.1]);
    adorn(s, scope.h, c, st);
    if !scope.defer_outline {
        outer_outline(s, scope.h, c, scope.plane, st);
    }
    c.restore_to_count(scope.content);
    if scope.masked {
        mask(s, scope.h, c, scope.plane)?;
    }
    let opacity = s.nodes[&scope.h.1].opacity;
    if !scope.opacity_on_restore && opacity != 1. {
        // Apply element opacity exactly once, after the filters and mask,
        // while the premultiplied group is still isolated. A restore-time
        // alpha shortcut can also change rounding on the parent surface.
        let mut fade = sk::Paint::default();
        fade.set_blend_mode(sk::BlendMode::DstIn)
            .set_alpha_f(opacity);
        c.draw_paint(&fade);
    }
    c.restore_to_count(scope.mark);
    Ok(())
}
pub(in crate::ui) fn render(
    s: &mut Scene,
    commands: &[Draw],
    c: &sk::Canvas,
    st: &mut Stats,
) -> Result<(), Error> {
    c.clear(s.viewport_color());
    let mut stack: Vec<Scope> = Vec::new();
    let mut pending = Vec::<(usize, Handle)>::new();
    for i in 0..=commands.len() {
        while stack.last().is_some_and(|v| v.end <= i) {
            let scope = stack.pop().unwrap();
            let h = scope.h;
            finish(s, scope, c, st).map_err(|e| {
                s.paint_error = Some((h, e));
                Error::Invalid
            })?;
        }
        pending.retain(|&(end, h)| {
            if end > i {
                return true;
            }
            outer_outline(s, h, c, Plane::default(), st);
            false
        });
        let Some(d) = commands.get(i) else {
            break;
        };
        let end = s.nodes[&d.node.1].end.max(i + 1).min(commands.len());
        let mut scope = begin(i, stack.last(), s, &commands[i..end], c, st).map_err(|e| {
            s.paint_error = Some((d.node, e));
            Error::Invalid
        })?;
        let n = &s.nodes[&d.node.1];
        if n.outer_outline.is_some()
            && s.formatting.has_tables()
            && !scope.isolated
            && !n.clip_children
            && n.indicator.is_none()
            && n.inset_outline.is_none()
        {
            let limit = stack
                .iter()
                .rev()
                .find(|item| {
                    let ancestor = &s.nodes[&item.h.1];
                    item.isolated
                        || ancestor.clip_children
                        || ancestor.transformed
                        || ancestor.z_index != 0
                        || s.child_mask(item.h).is_some()
                })
                .map_or(commands.len(), |item| item.end);
            let end = s.table_outline_end(d.node.1, limit, commands, i);
            if end != scope.end {
                scope.defer_outline = true;
                pending.push((end, d.node));
            }
        }
        stack.push(scope);
    }
    Ok(())
}

// At less than one texel, integrate the strip as an AA hairline on
// the raster grid. The two opposing edges share a single coverage ramp.
fn scaled_strip(c: &sk::Canvas, outer: sk::RRect, widths: [f32; 4], ink: Ink, accent: u32) -> bool {
    let Some(strip) = single_strip(*outer.rect(), widths) else {
        return false;
    };
    if !outer.is_rect() {
        // A curved inner contour cuts the panel independently of the
        // side scissor. A square interior needs only the strip itself.
        if let Some(inner) = inner_border(&outer, widths)
            && !inner.is_rect()
        {
            let save = c.save();
            c.clip_rrect(outer, None, true);
            c.clip_rrect(inner, sk::ClipOp::Difference, true);
            // The outer contour already covers the exterior edges. Only
            // the inward edge of the side clip can further trim the rim.
            let mut side = c.local_clip_bounds().unwrap_or(*outer.rect());
            let [left, top, right, bottom] = widths;
            if left > 0. {
                side.right = strip.right;
            }
            if top > 0. {
                side.bottom = strip.bottom;
            }
            if right > 0. {
                side.left = strip.left;
            }
            if bottom > 0. {
                side.top = strip.top;
            }
            c.clip_rect(side, None, true);
            c.draw_rect(outer.rect(), &brush(ink, accent));
            c.restore_to_count(save);
            return true;
        }
        return false;
    }
    let (r, _) = c.local_to_device_as_3x3().map_rect(strip);
    let width = r.width().min(r.height());
    if width >= 1. || width <= 0. {
        return false;
    }
    let (start, end) = if r.width() > r.height() {
        ((r.left, r.center_y()), (r.right, r.center_y()))
    } else {
        ((r.center_x(), r.top), (r.center_x(), r.bottom))
    };
    let save = c.save();
    c.reset_matrix();
    let mut paint = brush(ink, accent);
    paint.set_stroke_width(width);
    c.draw_line(start, end, &paint);
    c.restore_to_count(save);
    true
}

fn stroke(
    ink: Ink,
    width: f32,
    pattern: OutlinePattern,
    accent: u32,
    _c: &sk::Canvas,
    _st: &mut Stats,
) -> sk::Paint {
    let mut p = brush(ink, accent);
    p.set_style(sk::PaintStyle::Stroke).set_stroke_width(width);
    match pattern {
        OutlinePattern::Solid => {}
        OutlinePattern::Dotted => {
            p.set_stroke_cap(sk::PaintCap::Round);
            p.set_path_effect(sk::PathEffect::dash(&[0., width * 2.], 0.));
        }
        OutlinePattern::Dashed => {
            p.set_path_effect(sk::PathEffect::dash(&[width * 3., width * 2.], 0.));
        }
    }
    // Count the submitted Skia path effect, not the driver draw calls.
    #[cfg(feature = "vulkan")]
    if p.path_effect().is_some() && _c.recording_context().is_some() {
        _st.gpu_effect_passes += 1;
    }
    p
}
// Submit each straight side to Skia's line stroker. This preserves
// round caps on zero-length dashes and avoids phase carry between sides.
fn patterned_rect(
    c: &sk::Canvas,
    r: sk::Rect,
    [l, t, right, b]: [f32; 4],
    ink: Ink,
    pattern: OutlinePattern,
    accent: u32,
    st: &mut Stats,
) {
    let mark = c.save();
    c.clip_rect(r, None, true);
    for (a, b, width) in [
        ((r.left, r.top + t / 2.), (r.right, r.top + t / 2.), t),
        (
            (r.right - right / 2., r.top),
            (r.right - right / 2., r.bottom),
            right,
        ),
        ((r.left, r.bottom - b / 2.), (r.right, r.bottom - b / 2.), b),
        ((r.left + l / 2., r.top), (r.left + l / 2., r.bottom), l),
    ] {
        if width > 0. {
            c.draw_line(a, b, &stroke(ink, width, pattern, accent, c, st));
        }
    }
    c.restore_to_count(mark);
}
// Fit complete dash periods around a closed curve in layout units. Thin
// strokes use a longer dash and a wider gap so they remain distinct.
fn closed_dashes(length: f32, width: f32) -> Option<[f32; 2]> {
    let dash = width * if width < 3. { 3. } else { 2. };
    let gap = dash - width;
    if length <= 2. * dash {
        return None;
    }
    let period = dash + gap;
    if length <= 2. * period {
        let ratio = length / (2. * period);
        return Some([dash * ratio, gap * ratio]);
    }
    let count = (length / period).floor();
    let low = length / (count + 1.) - dash;
    let high = length / count - dash;
    let spacing = if low > 0. && gap - low <= high - gap {
        low
    } else {
        high
    };
    Some([dash, spacing])
}

#[test]
fn rounded_dash_caps_do_not_move_when_repainting_a_tile() {
    for scale in [1., 1.25, 2.] {
        let size = (20. * scale) as i32;
        let paint = |tiles: i32| {
            let mut s = sk::surfaces::raster_n32_premul((size + 24, size + 24)).unwrap();
            let c = s.canvas();
            c.clear(sk::Color::WHITE);
            let r = sk::Rect::from_xywh(12., 12., size as f32, size as f32);
            let rr = sk::RRect::new_rect_xy(r, 10. * scale, 10. * scale);
            for i in 0..tiles {
                let save = c.save();
                if tiles > 1 {
                    c.clip_rect(
                        sk::Rect::new(
                            (12 + i * size / tiles) as f32,
                            r.top,
                            (12 + (i + 1) * size / tiles) as f32,
                            r.bottom,
                        ),
                        None,
                        false,
                    );
                }
                assert!(dashed_curve(
                    c,
                    rr,
                    4. * scale,
                    scale,
                    sk::Color::from(0xbe216572),
                    &mut Stats::default()
                ));
                c.restore_to_count(save);
            }
            s.peek_pixels().unwrap().bytes().unwrap().to_vec()
        };
        let full = paint(1);
        assert!(full.iter().any(|v| *v < 200));
        for tiles in [2, 5] {
            let partial = paint(tiles);
            let delta = full
                .iter()
                .zip(partial)
                .map(|(a, b)| a.abs_diff(b))
                .max()
                .unwrap();
            assert_eq!(delta, 0, "scale {scale}, {tiles} tiles");
        }
    }
}

// The CPU path rasterizer clips the widened path to the current damage
// rect before scan conversion. That changes the slopes at dash caps. Fit
// the full stroke in an alpha mask and apply damage only at composition.
fn dash_coverage(
    c: &sk::Canvas,
    path: &sk::Path,
    stroke: &sk::Paint,
    scale: f32,
) -> Option<(sk::Image, sk::Point)> {
    #[cfg(feature = "vulkan")]
    if c.recording_context().is_some() {
        return None;
    }
    let matrix = c.local_to_device_as_3x3();
    let dx = matrix.translate_x();
    let dy = matrix.translate_y();
    let pad = (stroke.stroke_width() * scale * 0.5).ceil() + 1.;
    let x = pad + (dx - dx.floor());
    let y = pad + (dy - dy.floor());
    let w = (path.bounds().width() * scale + x + pad).ceil() as i32;
    let h = (path.bounds().height() * scale + y + pad).ceil() as i32;
    // Keep very large or off-screen outlines on the direct path.
    if w.checked_mul(h)? > 4 * 1024 * 1024 {
        return None;
    }
    let mut mask = sk::surfaces::raster(&sk::ImageInfo::new_a8((w, h)), None, None)?;
    let canvas = mask.canvas();
    canvas.clear(sk::Color::TRANSPARENT);
    canvas.translate((x, y));
    canvas.scale((scale, scale));
    let mut p = stroke.clone();
    p.set_color(sk::Color::BLACK);
    canvas.draw_path(path, &p);
    Some((mask.image_snapshot(), sk::Point::new(-x, -y)))
}

fn dashed_curve(
    c: &sk::Canvas,
    rr: sk::RRect,
    width: f32,
    scale: f32,
    ink: sk::Color,
    _stats: &mut Stats,
) -> bool {
    let radius = rr.radii_ref()[0].x;
    if width <= 0.
        || radius <= width
        || !c.local_to_device_as_3x3().is_translate()
        || rr
            .radii_ref()
            .iter()
            .any(|v| v.x != radius || v.y != radius)
    {
        return false;
    }
    let Some(inner) = inner_border(&rr, [width; 4]) else {
        return false;
    };
    let (Some(outer_mask), Some(inner_mask)) = (contour::distance(rr), contour::distance(inner))
    else {
        return false;
    };
    let logical = width / scale;
    let inset = (logical * 0.5).floor();
    let size = rr.rect();
    let r = radius / scale - inset;
    let bounds = sk::Rect::from_wh(
        size.width() / scale - 2. * inset,
        size.height() / scale - 2. * inset,
    );
    let path = sk::Path::rrect_with_start_index(
        sk::RRect::new_rect_xy(bounds, r, r),
        sk::PathDirection::CW,
        0,
    );
    let length = sk::PathMeasure::new(&path, false, None).length().floor();
    // The path can lie on the outside edge. Overdraw both contours
    // slightly so only the two clips determine the border thickness.
    let mut p = sk::Paint::default();
    p.set_color(ink)
        .set_anti_alias(true)
        .set_style(sk::PaintStyle::Stroke)
        .set_stroke_width(2.2 * logical);
    if let Some(intervals) = closed_dashes(length, logical) {
        p.set_path_effect(sk::PathEffect::dash(&intervals, 0.));
        #[cfg(feature = "vulkan")]
        if c.recording_context().is_some() {
            _stats.gpu_effect_passes += 1;
        }
    }
    let save = c.save();
    c.clip_shader(outer_mask, None);
    c.clip_shader(inner_mask, sk::ClipOp::Difference);
    c.translate((size.left + inset * scale, size.top + inset * scale));
    if let Some((mask, origin)) = dash_coverage(c, &path, &p, scale) {
        let mut paint = sk::Paint::default();
        paint.set_color(ink);
        c.draw_image(&mask, origin, Some(&paint));
    } else {
        c.scale((scale, scale));
        c.draw_path(&path, &p);
    }
    c.restore_to_count(save);
    true
}

fn background_layers(
    s: &Scene,
    d: &Draw,
    c: &sk::Canvas,
    plane: Plane,
    rr: sk::RRect,
    w: [f32; 4],
    base: Option<Ink>,
) -> ResultAt {
    let n = &s.nodes[&d.node.1];
    if let Some(padding) = inner_border(&rr, w) {
        let save = c.save();
        if let Some(ink) = base {
            // Composite the color, image and inner shadows before applying
            // the outer AA mask. Independent clips leak the backing color.
            if !contour::clip(c, rr) {
                c.clip_rrect(rr, None, true);
            }
            c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(rr.rect()));
            c.draw_rect(rr.rect(), &brush(ink, s.accent));
        }
        if let Some((image, fit, pos)) = n.background_image.as_deref() {
            let inside = c.save();
            if base.is_none() && !contour::clip(c, rr) {
                c.clip_rrect(rr, None, true);
            }
            let origin = padding.rect();
            let size = image.intrinsic_size();
            let tr = fit.mapping(origin.width(), origin.height(), size, s.scale, *pos);
            let tile = sk::Rect::from_xywh(
                origin.left + tr.tx,
                origin.top + tr.ty,
                size[0] * tr.sx,
                size[1] * tr.sy,
            );
            picture(c, image, tile, ImageFit::Stretch, [0.; 2], s.scale)?;
            c.restore_to_count(inside);
        }
        if !n.inset_shadows.is_empty() {
            // Only elide the rounded inner shadow clip when its bounds
            // still contain the raster footprint mapped back to local space.
            if let Plane::Repaint(m, [x, y]) = plane
                && m == n.world
                && !padding.is_rect()
                && n.inset_shadows
                    .iter()
                    .all(|sh| sh.blur == 0. && sh.x == 0. && sh.y == 0.)
            {
                let edge = padding.rect();
                let footprint = edge.with_offset((x, y)).with_offset((-x, -y));
                if footprint.left < edge.left
                    || footprint.top < edge.top
                    || footprint.right > edge.right
                    || footprint.bottom > edge.bottom
                {
                    contour::clip(c, padding);
                }
            }
            // Only a direct clip shares the device derivative grid. A
            // translucent rim can isolate its background in a local layer.
            let direct = w == [0.; 4]
                || (n.border_pattern == OutlinePattern::Solid
                    && n.border_colors.map_or_else(
                        || n.decoration.border.is_some_and(|v| paint::alpha(v) == 255),
                        |colors| colors.iter().all(|&v| paint::alpha(v) == 255),
                    ));
            shadows::inset(c, padding, &n.inset_shadows, s.scale, s.accent, direct)
                .ok_or("inset shadow")?;
        }
        c.restore_to_count(save);
    }
    Ok(())
}

fn border(
    s: &Scene,
    d: &Draw,
    c: &sk::Canvas,
    plane: Plane,
    rr: sk::RRect,
    w: [f32; 4],
    st: &mut Stats,
) -> ResultAt {
    let n = &s.nodes[&d.node.1];
    let r = *rr.rect();
    let [l, t, right, b] = w;
    if let Some(cols) = n
        .border_colors
        .or_else(|| panel_decoration(n, s.accent).border.map(|ink| [ink; 4]))
    {
        if w == [0.; 4] {
            return Ok(());
        }
        if n.border_pattern == OutlinePattern::Solid {
            // A single side can use one strip unless its inner contour
            // turns up into a rounded corner. Keep those joins on the
            // per-side path even when the adjacent widths are zero.
            let strip = single_strip(r, w)
                // In a resampled plane only the painted side contributes
                // coverage. Zero-width neighbours cannot split that side.
                .filter(|rect| rr.is_rect() || *rect == r || matches!(plane, Plane::Scaled(_)))
                .and_then(|_| [t, right, b, l].into_iter().position(|width| width > 0.));
            if let Some(i) = strip {
                if matches!(plane, Plane::Scaled(_)) && scaled_strip(c, rr, w, cols[i], s.accent) {
                    return Ok(());
                }
                solid_border(c, rr, w, cols[i], s.accent);
                return Ok(());
            }
            if cols.iter().all(|ink| *ink == cols[0]) {
                // The unstyled single-pixel editor frame leaves the four
                // corner pixels unpainted. Author borders use normal AA.
                #[cfg(feature = "text-input")]
                if n.editor
                    .as_ref()
                    .and_then(|e| e.web_rows)
                    .is_some_and(|(_, _, native)| native)
                    && w == [1.; 4]
                    && rr.radii_ref().iter().all(|p| p.x == 1. && p.y == 1.)
                    && r.width() >= 2.
                    && r.height() >= 2.
                    && c.local_to_device_as_3x3().is_translate()
                    && [r.left, r.top, r.right, r.bottom]
                        .iter()
                        .all(|v| v.fract() == 0.)
                {
                    let mut paint = sk::Paint::default();
                    paint.set_color(color(cols[0], s.accent));
                    for y in [r.top, r.bottom - 1.] {
                        c.draw_rect(sk::Rect::new(r.left + 1., y, r.right - 1., y + 1.), &paint);
                    }
                    for x in [r.left, r.right - 1.] {
                        c.draw_rect(sk::Rect::new(x, r.top + 1., x + 1., r.bottom - 1.), &paint);
                    }
                    return Ok(());
                }
                solid_border(c, rr, w, cols[0], s.accent);
                return Ok(());
            }
        }
        if n.border_pattern == OutlinePattern::Solid
            && w == [w[0]; 4]
            && cols.iter().all(|&ink| paint::alpha(ink) == 255)
            && contour::sides(c, rr, w[0], cols.map(|ink| color(ink, s.accent)), s.scale)
        {
            return Ok(());
        }
        if n.border_pattern == OutlinePattern::Dashed
            && w == [w[0]; 4]
            && cols.iter().all(|ink| *ink == cols[0])
            && dashed_curve(c, rr, w[0], s.scale, color(cols[0], s.accent), st)
        {
            return Ok(());
        }
        // A rectangular dashed edge restarts its pattern at the origin
        // of each side. Stroking one closed path would carry the residual
        // dash length around the corners and phase-shift the opposite edge.
        if rr.is_rect()
            && n.border_pattern == OutlinePattern::Dashed
            && cols
                .iter()
                .all(|c| *c == cols[0] && paint::alpha(*c) == 255)
        {
            patterned_rect(c, r, w, cols[0], n.border_pattern, s.accent, st);
            return Ok(());
        }
        let rim = c.save();
        c.clip_rrect(rr, None, true);
        let outer = [
            (r.left, r.top),
            (r.right, r.top),
            (r.right, r.bottom),
            (r.left, r.bottom),
        ];
        let ir = sk::Rect::new(r.left + l, r.top + t, r.right - right, r.bottom - b);
        let inner = [
            (ir.left, ir.top),
            (ir.right, ir.top),
            (ir.right, ir.bottom),
            (ir.left, ir.bottom),
        ];
        let solid = n.border_pattern == OutlinePattern::Solid;
        // For opaque, integral rectangular sides, paint the horizontal
        // strips underneath the vertical ones. Skia then computes only
        // one AA coverage at each diagonal instead of summing two
        // independently rounded coverages.
        let square_join = solid
            && rr.is_rect()
            && cols.iter().all(|ink| paint::alpha(*ink) == 255)
            && !ir.is_empty()
            && [r.left, r.top, r.right, r.bottom, l, t, right, b]
                .iter()
                .all(|x| x.fract() == 0.)
            && c.local_to_device_as_3x3().is_identity();
        if square_join
            && w == [w[0]; 4]
            && fan::draw(c, r, w[0], cols.map(|ink| color(ink, s.accent)))
        {
            c.restore_to_count(rim);
            return Ok(());
        }
        if solid {
            if let Some(hole) = inner_border(&rr, w) {
                c.clip_rrect(hole, sk::ClipOp::Difference, true);
            }
            // Coverage from neighboring sides partitions a single border.
            // Accumulate premultiplied contributions before the source-over
            // composite, or the destination bleeds through diagonal joins.
            if square_join {
                c.draw_rect(
                    sk::Rect::new(r.left, r.top, r.right, ir.top),
                    &brush(cols[0], s.accent),
                );
                c.draw_rect(
                    sk::Rect::new(r.left, ir.bottom, r.right, r.bottom),
                    &brush(cols[2], s.accent),
                );
            } else {
                c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&r));
            }
        }
        // Extend the CSS corner bisectors to their first intersection.
        // This covers the curved inner edge without gaps on non-square boxes.
        let factor = (r.width() / (l + right)).min(r.height() / (t + b));
        let joins = [
            (r.left + l * factor, r.top + t * factor),
            (r.right - right * factor, r.top + t * factor),
            (r.right - right * factor, r.bottom - b * factor),
            (r.left + l * factor, r.bottom - b * factor),
        ];
        for (i, width) in [t, right, b, l].into_iter().enumerate() {
            if width <= 0. || (square_join && i % 2 == 0) {
                continue;
            }
            let j = (i + 1) % 4;
            let ends = if solid && !square_join {
                &joins
            } else {
                &inner
            };
            let path = sk::Path::polygon(
                &[outer[i], outer[j], ends[j], ends[i]].map(|(x, y)| sk::Point::new(x, y)),
                true,
                None,
                None,
            );
            if solid {
                let mut fill = brush(cols[i], s.accent);
                if !square_join {
                    fill.set_blend_mode(sk::BlendMode::Plus);
                }
                c.draw_path(&path, &fill);
            } else {
                let mut edge = rr;
                edge.inset((width * 0.5, width * 0.5));
                let mark = c.save();
                c.clip_path(&path, None, true);
                c.draw_rrect(
                    edge,
                    &stroke(cols[i], width, n.border_pattern, s.accent, c, st),
                );
                c.restore_to_count(mark);
            }
        }
        c.restore_to_count(rim);
    }
    Ok(())
}
fn picture(
    c: &sk::Canvas,
    img: &Image,
    dst: sk::Rect,
    fit: ImageFit,
    pos: [f32; 2],
    scale: f32,
) -> ResultAt {
    if dst.is_empty() {
        return Ok(());
    }
    match img.0.as_ref() {
        Source::Bitmap(_) => draw_bitmap(
            c,
            &shared_bitmap(img).ok_or("bitmap")?,
            dst,
            fit,
            pos,
            scale,
            None,
        ),
        #[cfg(feature = "svg")]
        Source::Vector(..) => draw_svg(c, img, dst, fit, pos, scale).ok_or("SVG")?,
    }
    Ok(())
}
fn outer_outline(s: &Scene, h: Handle, c: &sk::Canvas, plane: Plane, st: &mut Stats) {
    let n = &s.nodes[&h.1];
    let automatic = if n.automatic_outline {
        n.outer_outline.map(|(_, ink)| (ink, n.outline_offset))
    } else if n.web_focus_ring
        && !n.native
        && n.outer_outline.is_none()
        && n.inset_outline.is_none()
        && s.draws_focus_ring(h)
    {
        Some((Ink::Rgb(0x101010), 0.))
    } else {
        None
    };
    if let Some((foreground, offset)) = automatic
        && let Some(clip) = n.shadow_clip
        && let Ok(layout) = s.layout.layout(h.1)
    {
        // The dark stroke straddles the inside of a thin border. Without
        // a border it moves out one unit. Keep the white contrast edge
        // outside the stroke and paint both after descendants.
        let border = layout.border;
        let inset = border
            .left
            .min(border.right)
            .min(border.top)
            .min(border.bottom)
            .clamp(0., 1.)
            * s.scale;
        let [l, t, r, b] = n.paint_edges();
        // Resolve over-sized radii against the border box before offsetting.
        // Square corners retain the minimum focus radius at any distance.
        let base = shape(n, sk::Rect::new(l, t, r, b), s.scale);
        let corners = base.radii_ref().map(|r| {
            let shifted = if r.x > 0. { r.x + offset * s.scale } else { 0. };
            shifted.max(3. * s.scale)
        });
        let save = c.save();
        plane.device(c);
        c.clip_rect(rect(clip), None, false);
        c.concat(&matrix(n.world));
        // Both strokes use the same corner radius. Their centres move
        // with the stroke rectangles, including along the curved edges.
        for (extra, ink) in [(s.scale, Ink::Rgb(0xffffff)), (0., foreground)] {
            let d = extra - inset + offset * s.scale;
            // Use a single distance field for both edges. The device
            // contour describes the outside of the stroke, not its centre.
            let outer = d + s.scale;
            let rim = Clip(
                [l - outer, t - outer, r + outer, b + outer],
                corners.map(|r| r + s.scale),
            )
            .shape();
            if contour::stroke(c, rim, color(ink, s.accent), 2. * s.scale) {
                continue;
            }
            let edge = Clip([l - d, t - d, r + d, b + d], corners).shape();
            c.draw_rrect(
                edge,
                &stroke(ink, 2. * s.scale, OutlinePattern::Solid, s.accent, c, st),
            );
        }
        c.restore_to_count(save);
        return;
    }
    if n.outer_outline.is_none() && !s.native_focus(h) {
        return;
    }
    let Some(clip) = n.shadow_clip else { return };
    let Some(out) = s.outer_outline(h, clip) else {
        return;
    };
    let save = c.save();
    plane.device(c);
    c.clip_rect(rect(out.clip), None, false);
    // OuterOutline edges already include the fractional translation.
    c.concat(&matrix(n.world));
    let edge = Clip(out.edges, out.radii).shape();
    if n.outline_pattern == OutlinePattern::Solid {
        solid_border(c, edge, [out.width; 4], out.ink, s.accent);
    } else if edge.is_rect() && paint::alpha(out.ink) == 255 {
        patterned_rect(
            c,
            *edge.rect(),
            [out.width; 4],
            out.ink,
            n.outline_pattern,
            s.accent,
            st,
        );
    } else {
        let mut center = edge;
        center.inset((out.width * 0.5, out.width * 0.5));
        c.draw_rrect(
            center,
            &stroke(out.ink, out.width, n.outline_pattern, s.accent, c, st),
        );
    }
    c.restore_to_count(save);
}
fn adorn(s: &Scene, h: Handle, c: &sk::Canvas, st: &mut Stats) {
    let n = &s.nodes[&h.1];
    let Some(local) = n.local else { return };
    let rr = shape(n, rect(local), s.scale);
    if let Some((ink, x, y, side)) = s.indicator_geometry(h) {
        let unit = side as f32 / 12.;
        let pt = |x0: f32, y0: f32| (x as f32 + x0 * unit, y as f32 + y0 * unit);
        let points = [pt(2., 4.), pt(6., 8.), pt(10., 4.)];
        if !indicator::bend(c, points, 2. * unit, color(ink, s.accent)) {
            let mut path = sk::PathBuilder::new();
            path.move_to(points[0])
                .line_to(points[1])
                .line_to(points[2]);
            c.draw_path(
                &path.detach(),
                &stroke(ink, 2. * unit, OutlinePattern::Solid, s.accent, c, st),
            );
        }
    }
    if let Some((w, ink, radii)) = s.inset_outline(h) {
        let r = rect(local);
        let edge = Clip([r.left, r.top, r.right, r.bottom], radii).shape();
        solid_border(c, edge, [w; 4], ink, s.accent);
    }
    if s.draws_focus_ring(h)
        && !n.automatic_outline
        && (!n.web_focus_ring || n.native)
        && !s.native_focus(h)
        && n.inset_outline.is_none()
    {
        let w = 2. * s.scale;
        let mut edge = rr;
        edge.inset((w * 0.5, w * 0.5));
        c.draw_rrect(
            edge,
            &stroke(Ink::Accent, w, n.outline_pattern, s.accent, c, st),
        );
    }
    for thumb in s.scrollbars(h).into_iter().flatten() {
        let r = rect(thumb);
        let radius = r.width().min(r.height()) * 0.5;
        c.draw_round_rect(r, radius, radius, &brush(Ink::Rgba(0x666666aa), s.accent));
    }
}
