//! Scoped Skia commands for groups which cannot be flattened into independent recordings.
//! Child transforms are absolute. Device clips survive a reset of the current matrix.
use super::*;
type ResultAt<T = ()> = Result<T, &'static str>;
/// Display-list clips are in device coordinates, even when a moving
/// subtree is recorded in a local Skia layer. Apply the inverse exactly
/// once for descendant commands. The outer device clip remains in force
/// when the filter is restored.
#[derive(Clone, Copy, Default)]
struct Plane(Option<Matrix>);

impl Plane {
    fn device(self, c: &sk::Canvas) {
        c.reset_matrix();
        if let Some(inv) = self.0 {
            c.concat(&matrix(inv));
        }
    }

    fn spatial(self, c: &sk::Canvas, n: &Node) {
        c.reset_matrix();
        c.concat(&matrix(
            self.0.map_or(n.world, |inv| inv.pre_concat(n.world)),
        ));
        c.translate((n.shift_phase(), 0.));
    }

    fn for_motion(self, s: &Scene, draws: &[Draw], c: &sk::Canvas) -> ResultAt<Self> {
        let h = draws[0].node;
        let n = &s.nodes[&h.1];
        let m = n.world;
        // Scaling is painted at the destination resolution. Never sample
        // another moving layer twice or sample a backdrop against clear.
        if self.0.is_some()
            || !n.transformed
            || m.is_identity()
            || !s.motions.samples_rigid_transform(h)
            || (m.is_translate() && m.tx.fract() == 0. && m.ty.fract() == 0.)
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
        let Some(inverse) = m.invert() else {
            return Ok(self);
        };
        let filtered = s.effects.get(&h).is_some_and(|f| !f.filters.is_empty());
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
                || (!filtered && s.hinted_transform_active(h)))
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
        c.reset_matrix();
        c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&paint));
        Ok(Self(Some(inverse)))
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
            sk::gradient_shader::sweep(
                point,
                colors,
                at,
                mode,
                Some((a * 360., b * 360.)),
                flags,
                Some(&local),
            )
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

fn mask(s: &Scene, h: Handle, c: &sk::Canvas, plane: Plane) -> ResultAt {
    let n = &s.nodes[&h.1];
    let Some(local) = n.local else { return Ok(()) };
    let r = rect(local);
    plane.spatial(c, n);
    if let Some(m) = s.effects.get(&h).and_then(|v| v.mask.as_ref()) {
        intersect(c, r, &fill(r, m, s.accent)?);
    }
    if let Some(m) = s.precise.get(&h).and_then(|v| v.mask.as_ref()) {
        intersect(c, r, &precise(r, m)?);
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
            c.draw_rect(r, &p);
        }
        c.restore();
    }
    Ok(())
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

struct Scope {
    plane: Plane,
    end: usize,
    h: Handle,
    mark: usize,
    content: usize,
    masked: bool,
    isolated: bool,
    lcd_layer: bool,
    rounded_clip: bool,
    children: usize,
    defer_outline: bool,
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
    let r = if n.continuous_panel() {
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
    let fx = s.effects.get(&h);
    let masked = n.radial_mask.is_some()
        || s.mask_stacks.contains_key(&h)
        || s.relative_masks.contains_key(&h)
        || s.precise.get(&h).is_some_and(|v| v.mask.is_some())
        || fx.is_some_and(|v| v.mask.is_some());
    #[cfg(windows)]
    let fade_backed = n.lcd_fade_backed;
    #[cfg(not(windows))]
    let fade_backed = false;
    let lcd_fade = fade_backed
        && n.opacity < 1.
        && !masked
        && fx.is_none()
        && plane.0.is_none()
        && !parent.is_some_and(|p| p.isolated)
        && s.has_compositing_hint(h)
        && c.props()
            .is_some_and(|p| p.pixel_geometry() == sk::PixelGeometry::RGBH);
    // Device subpixels cannot be bilinearly resampled after rasterization.
    let plane = if lcd_fade {
        plane
    } else {
        plane.for_motion(s, draws, c)?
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
    if let Some(poly) = s.polygons.get(&h) {
        let points: Vec<sk::Point> = poly
            .iter()
            .map(|[x, y]| sk::Point::new(r.left + x * r.width(), r.top + y * r.height()))
            .collect();
        c.clip_path(&sk::Path::polygon(&points, true, None, None), None, true);
    }
    let mut p = sk::Paint::default();
    if let Some(f) = fx {
        p.set_blend_mode(blend(f.blend));
    }
    let isolate = masked
        || n.opacity != 1.
        || fx.is_some_and(|v| v.blend != BlendMode::SourceOver || !v.filters.is_empty());
    let isolated = parent.is_some_and(|p| p.isolated) || isolate || plane.0.is_some();
    // A compositor fade can contain independently proven opaque text
    // backings. Preserve the device geometry only through that layer.
    // The backing proof in paint still decides eligibility for each label.
    let lcd_layer =
        lcd_fade || (!isolate && parent.is_some_and(|p| p.lcd_layer) && plane.0.is_none());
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
        && plane.0.is_none()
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
    if isolate {
        let mut layer = sk::canvas::SaveLayerRec::default().paint(&p);
        if lcd_layer {
            layer = layer.flags(sk::canvas::SaveLayerFlags::PRESERVE_LCD_TEXT);
        }
        c.save_layer(&layer);
        #[cfg(feature = "vulkan")]
        if gpu {
            st.gpu_isolations += 1;
            // The scope resolves its own layer and, when present, applies
            // the mask separately before blending into the parent.
            st.gpu_effect_passes += 1 + usize::from(masked);
        }
        st.composition_bytes = st
            .composition_bytes
            .max((r.width() * r.height() * 4.) as usize);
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
    let inside = c.save();
    plane.device(c);
    c.clip_rect(rect(d.clip), None, false);
    plane.spatial(c, n);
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
            c.draw_rrect(rr, &fill(r, layer, s.accent)?);
        }
    }
    if let Some(f) = s.precise.get(&h) {
        for layer in &f.backgrounds {
            c.draw_rrect(rr, &precise(r, layer)?);
        }
    }
    if let Some(f) = s.relative.get(&h) {
        let resolved = f.linear_stops(local, s.scale, c.local_to_device_as_3x3().is_identity());
        c.draw_rrect(rr, &precise(r, &resolved)?);
    }
    c.restore_to_count(inside);
    let mut rounded_clip = parent.is_some_and(|scope| scope.rounded_clip);
    let mut key = Key {
        rounded_content: n.clip_children || rounded_clip,
        lcd: label_lcd(n)
            && (!isolated || (lcd_layer && fade_backed))
            && (n.world.is_identity() || n.world.is_translate()),
        bounds: local,
        clip: if n.transformed { local } else { d.clip },
        scale: s.scale,
        accent: s.accent,
        visual: n.visual.clone(),
        decoration: panel_decoration(n, s.accent),
        widths: paint::widths(
            s.layout.layout(h.1).map_err(|_| "border layout")?.border,
            s.scale,
        ),
        shadows: n.shadows().to_vec(),
        shadow_clip: n.shadow_clip,
        gradient: n.gradient.as_deref().copied(),
        blur: 0.,
        clips: vec![],
        text: None,
        fit: n.fit,
        position: n.image_position,
    };
    let widths = key.widths;
    // A solid panel can share the same recording as flat scene replay.
    // Keep a border separate when intervening images, insets or other
    // sources need to appear between the background and the border.
    let shared_border = matches!(n.visual, Visual::Panel(..))
        && n.surface_base.is_none()
        && !n.native
        && n.image_background.is_none()
        && n.background_image.is_none()
        && n.inset_shadows.is_empty()
        && n.border_colors.is_none()
        && n.border_pattern == OutlinePattern::Solid
        && key
            .decoration
            .border
            .is_some_and(|ink| paint::alpha(ink) < 255 || rr.is_oval() && n.gradient.is_none());
    if !shared_border {
        key.decoration.border = key.decoration.border.filter(|ink| paint::alpha(*ink) == 0);
    }
    if matches!(n.visual, Visual::Empty) {
        key.visual = Visual::Panel(Ink::Rgba(0), 0.);
    }
    let visual_save = c.save();
    plane.device(c);
    let mut strips = Vec::new();
    let fill_clip = s.table_background_clip(h.1, d.clip, &mut strips);
    if strips.is_empty() {
        c.clip_rect(fill_clip.map(rect).unwrap_or_default(), None, false);
    } else {
        strips.extend(fill_clip);
        clip_damage(c, &strips);
    }
    plane.spatial(c, n);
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
    } else if n.continuous_panel()
        && let Visual::Panel(ink, _) = n.visual
    {
        round_fill(c, rr, &brush(ink, s.accent), false);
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
    if !shared_border {
        decorate(s, d, c, r, rr, widths)?;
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
        rounded_clip = true;
        round_clip(c, Clip(m.edges, m.radii).shape(), sk::ClipOp::Intersect);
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
        lcd_layer,
        rounded_clip,
        children,
        defer_outline: false,
    })
}
fn finish(s: &Scene, scope: Scope, c: &sk::Canvas) -> ResultAt {
    c.restore_to_count(scope.children);
    scope.plane.spatial(c, &s.nodes[&scope.h.1]);
    adorn(s, scope.h, c);
    if !scope.defer_outline {
        outer_outline(s, scope.h, c, scope.plane);
    }
    c.restore_to_count(scope.content);
    if scope.masked {
        mask(s, scope.h, c, scope.plane)?;
    }
    let opacity = s.nodes[&scope.h.1].opacity;
    if opacity != 1. {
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
    c.clear(sk::Color::WHITE);
    let mut stack: Vec<Scope> = Vec::new();
    let mut pending = Vec::<(usize, Handle)>::new();
    for i in 0..=commands.len() {
        while stack.last().is_some_and(|v| v.end <= i) {
            let scope = stack.pop().unwrap();
            let h = scope.h;
            finish(s, scope, c).map_err(|e| {
                s.paint_error = Some((h, e));
                Error::Invalid
            })?;
        }
        pending.retain(|&(end, h)| {
            if end > i {
                return true;
            }
            outer_outline(s, h, c, Plane::default());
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

fn stroke(ink: Ink, width: f32, pattern: OutlinePattern, accent: u32) -> sk::Paint {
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
    p
}
fn decorate(
    s: &Scene,
    d: &Draw,
    c: &sk::Canvas,
    r: sk::Rect,
    rr: sk::RRect,
    w: [f32; 4],
) -> ResultAt {
    let n = &s.nodes[&d.node.1];
    let [l, t, right, b] = w;
    if let Some(padding) = inner_border(&rr, w)
        && (n.background_image.is_some() || !n.inset_shadows.is_empty())
    {
        let inside = c.save();
        // Background images and inset shadows start at the padding edge.
        c.clip_rrect(padding, None, true);
        if let Some((image, fit, pos)) = n.background_image.as_deref() {
            let dest = sk::Rect::new(r.left + l, r.top + t, r.right - right, r.bottom - b);
            picture(c, image, dest, *fit, *pos, s.scale)?;
        }
        for sh in n.inset_shadows.iter().rev() {
            let mut p = brush(sh.color, s.accent);
            let mut hole = padding;
            hole.inset((sh.spread * s.scale, sh.spread * s.scale));
            hole.offset((sh.x * s.scale, sh.y * s.scale));
            let mut path = sk::PathBuilder::new();
            // An inverse path has no finite mask bounds. Some Skia raster
            // backends blur the hole itself instead of its complement. Clip
            // the result at the padding edge, with the outer edge safely
            // beyond the mask filter's sampling radius.
            let pad = (sh.blur * s.scale * 1.5).ceil() + 2.;
            path.add_rect(padding.rect().with_outset((pad, pad)), None, None);
            if !hole.is_empty() {
                path.add_rrect(hole, None, None);
            }
            path.set_fill_type(sk::PathFillType::EvenOdd);
            if sh.blur > 0. {
                p.set_mask_filter(
                    sk::MaskFilter::blur(sk::BlurStyle::Normal, sh.blur * s.scale * 0.5, None)
                        .ok_or("inset shadow")?,
                );
            }
            c.draw_path(&path.detach(), &p);
        }
        c.restore_to_count(inside);
    }
    if let Some(cols) = n
        .border_colors
        .or_else(|| panel_decoration(n, s.accent).border.map(|ink| [ink; 4]))
    {
        if w == [0.; 4] {
            return Ok(());
        }
        if n.border_pattern == OutlinePattern::Solid && cols.iter().all(|ink| *ink == cols[0]) {
            solid_border(c, rr, w, cols[0], s.accent);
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
                    c.draw_line(a, b, &stroke(cols[0], width, n.border_pattern, s.accent));
                }
            }
            c.restore_to_count(mark);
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
        if solid {
            if let Some(hole) = inner_border(&rr, w) {
                c.clip_rrect(hole, sk::ClipOp::Difference, true);
            }
            // Coverage from neighboring sides partitions a single border.
            // Accumulate premultiplied contributions before the source-over
            // composite, or the destination bleeds through diagonal joins.
            c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&r));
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
            if width <= 0. {
                continue;
            }
            let j = (i + 1) % 4;
            let path = sk::Path::polygon(
                &[outer[i], outer[j], inner[j], inner[i]].map(|(x, y)| sk::Point::new(x, y)),
                true,
                None,
                None,
            );
            if solid {
                let wedge = sk::Path::polygon(
                    &[outer[i], outer[j], joins[j], joins[i]].map(|(x, y)| sk::Point::new(x, y)),
                    true,
                    None,
                    None,
                );
                let mut fill = brush(cols[i], s.accent);
                fill.set_blend_mode(sk::BlendMode::Plus);
                c.draw_path(&wedge, &fill);
            } else {
                let mut edge = rr;
                edge.inset((width * 0.5, width * 0.5));
                let mark = c.save();
                c.clip_path(&path, None, true);
                c.draw_rrect(edge, &stroke(cols[i], width, n.border_pattern, s.accent));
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
fn outer_outline(s: &Scene, h: Handle, c: &sk::Canvas, plane: Plane) {
    let n = &s.nodes[&h.1];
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
    } else {
        let mut center = edge;
        center.inset((out.width * 0.5, out.width * 0.5));
        c.draw_rrect(
            center,
            &stroke(out.ink, out.width, n.outline_pattern, s.accent),
        );
    }
    c.restore_to_count(save);
}
fn adorn(s: &Scene, h: Handle, c: &sk::Canvas) {
    let n = &s.nodes[&h.1];
    let Some(local) = n.local else { return };
    let rr = shape(n, rect(local), s.scale);
    if let Some((ink, x, y, side)) = s.indicator_geometry(h) {
        let unit = side as f32 / 12.;
        let mut path = sk::PathBuilder::new();
        let pt = |x0: f32, y0: f32| (x as f32 + x0 * unit, y as f32 + y0 * unit);
        path.move_to(pt(2., 4.))
            .line_to(pt(6., 8.))
            .line_to(pt(10., 4.));
        c.draw_path(
            &path.detach(),
            &stroke(ink, 2. * unit, OutlinePattern::Solid, s.accent),
        );
    }
    if let Some((w, ink, radii)) = s.inset_outline(h) {
        let r = rect(local);
        let edge = Clip([r.left, r.top, r.right, r.bottom], radii).shape();
        solid_border(c, edge, [w; 4], ink, s.accent);
    }
    if s.draws_focus_ring(h) && !s.native_focus(h) && n.inset_outline.is_none() {
        let w = 2. * s.scale;
        let mut edge = rr;
        edge.inset((w * 0.5, w * 0.5));
        c.draw_rrect(edge, &stroke(Ink::Accent, w, n.outline_pattern, s.accent));
    }
    for thumb in s.scrollbars(h).into_iter().flatten() {
        let r = rect(thumb);
        let radius = r.width().min(r.height()) * 0.5;
        c.draw_round_rect(r, radius, radius, &brush(Ink::Rgba(0x666666aa), s.accent));
    }
}
