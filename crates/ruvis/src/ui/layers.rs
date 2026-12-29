use super::*;
mod surfaces;
use tiny_skia as sk;
/// Pattern along the outline centerline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlinePattern {
    /// Continuous.
    Solid,
    /// Round dots.
    Dotted,
    /// Alternating strokes and gaps.
    Dashed,
}

/// Layer coordinate space is the physical axis-aligned border box, normalized to `[0, 1]`.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    /// Uniform color.
    Solid(Ink),

    /// Linear ramp.
    Linear {
        /// Start point.
        start: [f32; 2],
        /// End point.
        end: [f32; 2],
    },

    /// Elliptical distance ramp.
    Radial {
        /// Center in normalized coordinates.
        center: [f32; 2],
        /// Positive horizontal and vertical radii.
        radii: [f32; 2],
    },
    /// Clockwise turns measured from the positive x axis.
    Conic {
        /// Center in normalized coordinates.
        center: [f32; 2],
        /// Starting angle in turns.
        turns: f32,
    },
}
/// Premultiplied color stops. Solid fields ignore stops.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerFill {
    /// Spatial parameterization.
    pub field: Field,

    /// Ascending positions in the unit interval.
    pub stops: Vec<(f32, Ink)>,
}
impl LayerFill {
    fn valid(&self) -> bool {
        let finite = |p: [f32; 2]| p.into_iter().all(f32::is_finite);
        let geometry = match self.field {
            Field::Solid(_) => return true,
            Field::Linear { start, end } => finite(start) && finite(end) && start != end,
            Field::Radial { center, radii } => {
                finite(center) && finite(radii) && radii.iter().all(|&r| r > 0.)
            }
            Field::Conic { center, turns } => finite(center) && turns.is_finite(),
        };
        geometry
            && (2..=256).contains(&self.stops.len())
            && self.stops.iter().all(|k| (0.0..=1.).contains(&k.0))
            && self.stops.windows(2).all(|w| w[0].0 < w[1].0)
    }
    fn sample(&self, x: f32, y: f32, accent: u32) -> Ink {
        if let Field::Solid(c) = self.field {
            return c;
        }
        let t = self.field.parameter(x, y, [1., 1.]);
        let i = self.stops.partition_point(|s| s.0 <= t);
        if i == 0 {
            return self.stops[0].1;
        }
        let (l, a) = self.stops[i - 1];
        let Some(&(r, b)) = self.stops.get(i) else {
            return a;
        };
        paint::mix_ink(a, b, (t - l) / (r - l), accent)
    }
}
/// Software group compositing. Backgrounds are listed bottom to top beneath the visual.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerStyle {
    /// Bottom layer first.
    pub backgrounds: Vec<LayerFill>,

    /// Final alpha field.
    pub mask: Option<LayerFill>,

    /// Ordered subtree effects.
    pub filters: Vec<Effect>,

    /// Blur radius in logical pixels.
    pub backdrop_blur: f32,
    /// Blend against the destination.
    pub blend: BlendMode,
}
impl Default for LayerStyle {
    fn default() -> Self {
        Self {
            backgrounds: Vec::new(),
            mask: None,
            filters: Vec::new(),
            backdrop_blur: 0.,
            blend: BlendMode::SourceOver,
        }
    }
}
impl Scene {
    /// Opt into approximate pyramid blur for large native GPU effects.
    /// Defaults to false. Does not change software blur.
    pub fn set_multiscale_blur(&mut self, enabled: bool) {
        if self.multiscale != enabled {
            self.multiscale = enabled;
            self.invalidate_layers();
        }
    }
    /// Opt into native effect passes on GLES/WebGL2. Software rendering is unchanged.
    /// Inspect Stats for direct passes and any resolved fallback pixels.
    pub fn set_gpu_effects(&mut self, enabled: bool) {
        if self.native_effects != enabled {
            self.native_effects = enabled;
            self.invalidate_layers();
        }
    }
    pub(super) fn invalidate_layers(&mut self) {
        if let Some(r) = Rect::new(0, 0, self.width as i32, self.height as i32) {
            self.damage.invalidate(r);
        }
    }
    pub(super) fn has_field_viewport(&self, h: Handle) -> bool {
        self.has_fields(h)
            || self
                .effects
                .get(&h)
                .is_some_and(|s| s.mask.is_some() || !s.backgrounds.is_empty())
    }
    pub(super) fn effect_extent(&self, h: Handle) -> Option<Rect> {
        if !self.native_effects {
            return None;
        }
        self.list
            .iter()
            .position(|d| d.node == h)
            .map(|i| self.paint_region(&self.list, i))
    }
    pub(super) fn invalidate_effect(&mut self, h: Handle, old: Option<Rect>, had_viewport: bool) {
        if self.nodes[&h.1].transformed && had_viewport != self.has_field_viewport(h) {
            self.invalidate_style(h);
        }
        if let (Some(a), Some(b)) = (old, self.effect_extent(h)) {
            self.damage.invalidate(a.bounding_box(b));
        } else {
            self.invalidate_layers();
        }
    }
    /// Apply a subtree layer. GPU targets resolve tiles unless native passes are enabled.
    pub fn set_layer_style(&mut self, h: Handle, style: Option<LayerStyle>) -> Result<(), Error> {
        self.check(h)?;
        let had_viewport = self.has_field_viewport(h);
        let old_extent = self.effect_extent(h);
        if let Some(s) = style {
            if s.backgrounds.len() > 16
                || s.filters.len() > 16
                || !s.backgrounds.iter().chain(&s.mask).all(LayerFill::valid)
                || !(0.0..=128.).contains(&s.backdrop_blur)
                || !s.filters.iter().all(|f| match f {
                    Effect::ComponentTransfer(a, b) => a.iter().chain(b).all(|v| v.is_finite()),
                    Effect::GaussianBlur(r) | Effect::Blur(r) => (0.0..=128.).contains(r),
                    Effect::Shadow(p, r, _) => {
                        p.iter().all(|v| v.is_finite() && v.abs() <= 4096.)
                            && (0.0..=128.).contains(r)
                    }
                    Effect::ColorMatrix(m) => m.iter().all(|v| v.is_finite()),
                    #[allow(unreachable_patterns)]
                    _ => false,
                })
            {
                return Err(Error::Invalid);
            }
            if self.effects.get(&h).is_some_and(|old| **old == s) {
                return Ok(());
            }
            self.effects.insert(h, Arc::new(s));
        } else if self.effects.remove(&h).is_none() {
            return Ok(());
        }
        self.invalidate_effect(h, old_extent, had_viewport);
        Ok(())
    }
    // Keep the hint a no-op on platforms without the Windows LCD compositor.
    pub(super) fn has_compositing_hint(&self, h: Handle) -> bool {
        #[cfg(windows)]
        {
            self.compositing_hints.contains(&h)
        }
        #[cfg(not(windows))]
        {
            let _ = h;
            false
        }
    }

    pub(super) fn hinted_transform_active(&self, h: Handle) -> bool {
        #[cfg(windows)]
        {
            self.has_compositing_hint(h) && self.motions.active_transforms().any(|m| m == h)
        }
        #[cfg(not(windows))]
        {
            let _ = h;
            false
        }
    }

    pub(super) fn fractional_filter_motion(&self, h: Handle) -> bool {
        let n = &self.nodes[&h.1];
        n.world.is_translate()
            && (n.world.tx.fract() != 0. || n.world.ty.fract() != 0.)
            && self
                .effects
                .get(&h)
                .is_some_and(|style| !style.filters.is_empty())
            && self.hinted_transform_active(h)
    }

    pub(super) fn paint_effects(
        &mut self,
        commands: &[Draw],
        area: Rect,
        stats: &mut Stats,
        resources: &mut backend::Software,
        (first, depth): (usize, u8),
        style: &LayerStyle,
    ) -> Result<(), Error> {
        let cmd = commands[first];
        let Some(rect) = area.intersection(self.paint_region(commands, first)) else {
            return Ok(());
        };
        let [l, t, r, b] = rect.edges();
        let (w, h) = ((r - l) as u32, (b - t) as u32);
        let len = w as usize * h as usize;
        if depth >= 4 || len > 8_388_608 / (usize::from(depth) + 1) {
            return Err(Error::Surface);
        }
        if self.motions.geometry(cmd.node).is_some()
            && self.has_field_viewport(cmd.node)
            && self.paint_field_surface(commands, first, rect, stats, depth)
        {
            return Ok(());
        }
        let stride = self.width as usize;
        let offset =
            |i: usize| (t as usize + i / w as usize) * stride + l as usize + i % w as usize;
        let opacity = self.nodes[&cmd.node.1].opacity;
        if opacity == 0. {
            return Ok(());
        }
        let mut back = Pixmap::new(w, h).ok_or(Error::Surface)?;
        for (i, p) in back
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let [_, red, green, blue] = self.pixels[offset(i)].to_be_bytes();
            *p = [red, green, blue, 255];
        }

        let original =
            (self.polygons.contains_key(&cmd.node) || opacity < 1. || style.backdrop_blur > 0.)
                .then(|| back.clone());
        let mut src = Pixmap::new(w, h).ok_or(Error::Surface)?;
        // The host framebuffer is RGB. Two matte renders recover the premultiplied
        // channels and transmittance without assuming that any color is transparent.
        for matte in [0, 0xffffff] {
            self.nodes.get_mut(&cmd.node.1).unwrap().opacity = 1.;
            let rendered = self.paint_span(
                commands,
                rect,
                stats,
                resources,
                Some((first, matte, depth + 1)),
            );
            self.nodes.get_mut(&cmd.node.1).unwrap().opacity = opacity;
            rendered?;
            for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let [_, red, green, blue] = self.pixels[offset(i)].to_be_bytes();
                if matte == 0 {
                    *p = [red, green, blue, 255]
                } else {
                    p[3] = 255
                        - red
                            .saturating_sub(p[0])
                            .min(green.saturating_sub(p[1]))
                            .min(blue.saturating_sub(p[2]));
                }
            }
        }
        let precise = self.precise.get(&cmd.node);
        let local = self.nodes[&cmd.node.1].local.unwrap_or(cmd.bounds);
        let [x0, y0, x1, y1] = local.edges();
        let size = [(x1 - x0) as f32, (y1 - y0) as f32];
        let polygon = self.polygons.get(&cmd.node);
        // Percentages refer to continuous layout dimensions, even when the
        // background itself snaps to physical pixel edges before rotation.
        let triangle_size = polygon.and_then(|_| self.rotated_mask_size(cmd.node));
        let node = &self.nodes[&cmd.node.1];
        let point_at = |i: usize| {
            let px = l + (i % w as usize) as i32;
            let py = t + (i / w as usize) as i32;
            let mut point = sk::Point::from_xy(px as f32 + 0.5, py as f32 + 0.5);
            node.inverse.map_point(&mut point);
            point.x -= node.shift_phase();
            [point.x - x0 as f32, point.y - y0 as f32]
        };
        let uv = |i| {
            let [x, y] = point_at(i);
            (x / size[0], y / size[1])
        };
        let relative = self
            .relative
            .get(&cmd.node)
            .map(|f| f.resolve(local, self.scale));
        let corners = relative.as_ref().and_then(|_| {
            let radius = match node.visual {
                Visual::Panel(_, r) => r,
                _ => 0.,
            };
            let radii = if node.decoration.radii == [0.; 4] {
                [radius; 4]
            } else {
                node.decoration.radii
            };
            let radii = coverage::normalize_corners(
                [0., 0., size[0], size[1]],
                radii.map(|r| r * self.scale),
            );
            (radii != [0.; 4]).then_some(radii)
        });
        if !style.backgrounds.is_empty()
            || relative.is_some()
            || precise.is_some_and(|v| !v.backgrounds.is_empty())
        {
            let mut bg = Pixmap::new(w, h).ok_or(Error::Surface)?;
            for (i, p) in bg.pixels_mut().iter_mut().enumerate() {
                // The compositing surface may include overflowing children or ink.
                // Only the element's own local box supplies background samples.
                let px = l + (i % w as usize) as i32;
                let py = t + (i / w as usize) as i32;
                let [cl, ct, cr, cb] = cmd.clip.edges();
                if !(cl..cr).contains(&px) || !(ct..cb).contains(&py) {
                    continue;
                }
                let [x, y] = point_at(i);
                let (u, v) = (x / size[0], y / size[1]);
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                for fill in &style.backgrounds {
                    let ink = fill.sample(u, v, self.accent);
                    let [_, a, b, c] = paint::solid(ink, self.accent).to_be_bytes();
                    let color = sk::ColorU8::from_rgba(a, b, c, paint::alpha(ink)).premultiply();
                    let mix = |a: u8, b: u8| {
                        (u32::from(a) + (u32::from(b) * u32::from(255 - color.alpha()) + 127) / 255)
                            .min(255) as u8
                    };
                    *p = sk::PremultipliedColorU8::from_rgba(
                        mix(color.red(), p.red()),
                        mix(color.green(), p.green()),
                        mix(color.blue(), p.blue()),
                        mix(color.alpha(), p.alpha()),
                    )
                    .unwrap();
                }
                if relative.is_some() || precise.is_some_and(|v| !v.backgrounds.is_empty()) {
                    let mut c = [p.red(), p.green(), p.blue(), p.alpha()].map(|x| x as f32 / 255.);
                    for fill in precise.into_iter().flat_map(|v| &v.backgrounds) {
                        let f = fill.sample(u, v, size);
                        c = std::array::from_fn(|k| f[k] + c[k] * (1. - f[3]));
                    }
                    if let Some(fill) = &relative {
                        let Field::Linear { start, end } = fill.field else {
                            unreachable!()
                        };
                        let t = if start[0] != end[0] {
                            (x - start[0] * size[0]) * (end[0] - start[0]).signum()
                        } else {
                            (y - start[1] * size[1]) * (end[1] - start[1]).signum()
                        };
                        let mut f = fill.sample_at(t);
                        if let Some(radii) = corners {
                            // Only the background is clipped. Keep the existing
                            // premultiplied colors and the foreground independent.
                            let d =
                                coverage::distance_edges([0., 0., size[0], size[1]], radii, x, y);
                            let alpha = coverage::edge(d);
                            f = f.map(|v| v * alpha);
                        }
                        c = std::array::from_fn(|k| f[k] + c[k] * (1. - f[3]));
                    }
                    let a = (255. * c[3]).round() as u8;
                    let quantize = |v: f32| {
                        ((v * 255. + primitives::gradient_threshold(px, py)).floor() as u8).min(a)
                    };
                    *p = sk::PremultipliedColorU8::from_rgba(
                        quantize(c[0]),
                        quantize(c[1]),
                        quantize(c[2]),
                        a,
                    )
                    .unwrap();
                }
            }
            bg.draw_pixmap(
                0,
                0,
                src.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
            src = bg;
        }
        let apply = |p: &mut Pixmap, fx: &Effect| {
            primitives::effects::apply_group(p, fx, self.scale, self.accent)
        };
        for fx in &style.filters {
            apply(&mut src, fx)
        }
        let stack = self.mask_stacks.get(&cmd.node);
        let radial = self
            .relative_masks
            .get(&cmd.node)
            .map(|m| m.resolve(size, self.scale));
        if radial.is_some()
            || stack.is_some()
            || style.mask.is_some()
            || precise.is_some_and(|v| v.mask.is_some())
        {
            for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (u, v) = uv(i);
                let a = if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) {
                    style.mask.as_ref().map_or(1., |m| {
                        paint::alpha(m.sample(u, v, self.accent)) as f32 / 255.
                    }) * precise
                        .and_then(|v| v.mask.as_ref())
                        .map_or(1., |m| m.sample(u, v, size)[3])
                        * radial.as_ref().map_or(1., |m| m.sample(u, v, size)[3])
                        * stack.map_or(1., |layers| {
                            layers.iter().enumerate().fold(0., |dst, (i, (op, fill))| {
                                let src = fill.sample(u, v, size)[3];
                                if i == 0 {
                                    src
                                } else {
                                    match op {
                                        MaskComposite::Add => src + dst * (1. - src),
                                        MaskComposite::Subtract => src * (1. - dst),
                                        MaskComposite::Intersect => src * dst,
                                        MaskComposite::Exclude => {
                                            src * (1. - dst) + dst * (1. - src)
                                        }
                                    }
                                }
                            })
                        })
                } else {
                    0.
                };
                for c in p {
                    *c = (*c as f32 * a).round() as u8
                }
            }
        }
        if style.backdrop_blur > 0. {
            let sigma = style.backdrop_blur * self.scale;
            #[cfg(feature = "skia-cpu")]
            let applied = self.inline_skia() && skia_cpu::gaussian(&mut back, sigma, true);
            #[cfg(not(feature = "skia-cpu"))]
            let applied = false;
            if !applied {
                primitives::effects::backdrop(&mut back, sigma);
            }
            let [cl, ct, cr, cb] = cmd.clip.edges();
            for (i, p) in back.pixels_mut().iter_mut().enumerate() {
                let (u, v) = uv(i);
                if !(0.0..1.).contains(&u)
                    || !(0.0..1.).contains(&v)
                    || !(cl..cr).contains(&(l + (i % w as usize) as i32))
                    || !(ct..cb).contains(&(t + (i / w as usize) as i32))
                {
                    *p = original.as_ref().unwrap().pixels()[i];
                    continue;
                }
                let c = p.demultiply();
                *p = sk::ColorU8::from_rgba(c.red(), c.green(), c.blue(), 255).premultiply()
            }
        }
        back.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &sk::PixmapPaint {
                blend_mode: style.blend,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        // Apply the sampled alpha once, after filtering the translated surface.
        let opacity =
            if opacity < 1. && node.compositor_opacity && self.fractional_filter_motion(cmd.node) {
                self.motions
                    .sampled_opacity(cmd.node)
                    .unwrap_or(opacity)
                    .clamp(0., 1.)
            } else {
                opacity
            };
        for (i, p) in back.pixels().iter().enumerate() {
            let mut color = u32::from_be_bytes([0, p.red(), p.green(), p.blue()]);
            if let Some(bg) = &original {
                let opacity = if let (Some(poly), Some(extent)) = (polygon, triangle_size) {
                    opacity * polygon::triangle(poly, point_at(i), extent, node.inverse)
                } else if let Some(poly) = polygon {
                    let (u, v) = uv(i);
                    opacity * polygon::coverage(poly, [u, v], size, node.inverse)
                } else {
                    opacity
                };
                let base = bg.pixels()[i];
                let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * opacity).round() as u8;
                color = u32::from_be_bytes([
                    0,
                    mix(base.red(), p.red()),
                    mix(base.green(), p.green()),
                    mix(base.blue(), p.blue()),
                ]);
            }
            self.pixels[offset(i)] = color;
        }
        stats.composition_bytes = stats.composition_bytes.max(len * 12);
        Ok(())
    }
}

impl Field {
    fn parameter(&self, x: f32, y: f32, size: [f32; 2]) -> f32 {
        match *self {
            Field::Solid(_) => 0.,
            Field::Linear {
                start: [a, b],
                end: [c, d],
            } => {
                let (dx, dy) = (c - a, d - b);
                ((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)
            }
            Field::Radial {
                center: [a, b],
                radii: [rx, ry],
            } => ((x - a) / rx).hypot((y - b) / ry),
            Field::Conic {
                center: [a, b],
                turns,
            } => (((y - b) * size[1]).atan2((x - a) * size[0]) / core::f32::consts::TAU - turns)
                .rem_euclid(1.),
        }
    }
}
/// Straight sRGB and alpha in 0..=1. Conic angles use physical box dimensions.
#[derive(Clone, Debug, PartialEq)]
pub struct PreciseFill {
    /// Non-solid field geometry.
    pub field: Field,
    /// Ordered offsets and straight RGBA values.
    pub stops: Vec<(f32, [f32; 4])>,
    /// Repeat between the outer stops.
    pub repeat: bool,
}
/// Circular alpha mask reaching the farthest corner of the local border box.
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeRadialMask {
    /// X and Y as `[logical pixels, fraction of the corresponding box dimension]`.
    pub center: [[f32; 2]; 2],
    /// Two to 256 stops pairing `[logical pixels, fraction of radius]` with straight sRGB RGBA.
    /// Only alpha affects coverage. Coincident stops produce hard transitions.
    pub stops: Vec<([f32; 2], [f32; 4])>,
}

impl RelativeRadialMask {
    fn resolve(&self, [w, h]: [f32; 2], scale: f32) -> PreciseFill {
        let position = |[px, fraction]: [f32; 2], length: f64| {
            f64::from(px) * f64::from(scale) + f64::from(fraction) * length
        };
        let (w, h) = (f64::from(w), f64::from(h));
        let x = position(self.center[0], w);
        let y = position(self.center[1], h);
        let radius = x.abs().max((w - x).abs()).hypot(y.abs().max((h - y).abs()));
        let mut prev = f32::NEG_INFINITY;
        let stops = self
            .stops
            .iter()
            .map(|&(p, color)| {
                prev = prev.max((position(p, radius) / radius) as f32);
                (prev, color)
            })
            .collect();
        PreciseFill {
            field: Field::Radial {
                center: [(x / w) as f32, (y / h) as f32],
                radii: [(radius / w) as f32, (radius / h) as f32],
            },
            stops,
            repeat: false,
        }
    }
}

impl Scene {
    /// Multiply subtree alpha by a circle resolved at paint time. None removes
    /// only this mask, preserving other masks, backgrounds and hit testing.
    pub fn set_relative_mask(
        &mut self,
        h: Handle,
        value: Option<RelativeRadialMask>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if value.as_ref().is_some_and(|m| {
            !m.center.iter().flatten().all(|v| v.is_finite())
                || !(2..=256).contains(&m.stops.len())
                || !m.stops.iter().all(|(p, c)| {
                    p.iter().all(|v| v.is_finite()) && c.iter().all(|v| (0.0..=1.).contains(v))
                })
        }) {
            return Err(Error::Invalid);
        }
        if self.relative_masks.get(&h) == value.as_ref() {
            return Ok(());
        }
        let had_viewport = self.has_field_viewport(h);
        let old = self.effect_extent(h);
        if let Some(mask) = value {
            self.relative_masks.insert(h, mask);
        } else {
            self.relative_masks.remove(&h);
        }
        self.invalidate_effect(h, old, had_viewport);
        Ok(())
    }
}

/// Linear background resolved against the current local border box at paint time.
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeFill {
    /// Axis-aligned linear gradient in normalized box coordinates.
    pub field: Field,
    /// Ordered ([logical pixels, fraction of axis length], straight sRGB RGBA) pairs.
    /// Positions can extend outside the box. Descending positions advance to the previous stop.
    pub stops: Vec<([f32; 2], [f32; 4])>,
    /// Repeat between outer stops. A collapsed period paints the final color.
    pub repeat: bool,
}
impl RelativeFill {
    fn valid(&self) -> bool {
        let Field::Linear { start, end } = self.field else {
            return false;
        };
        let [x, y] = [end[0] - start[0], end[1] - start[1]];
        (x == 0.) != (y == 0.)
            && (x * x + y * y).is_normal()
            && (2..=256).contains(&self.stops.len())
            && self.stops.iter().all(|(p, c)| {
                p.iter().all(|v| v.is_finite()) && c.iter().all(|v| (0.0..=1.).contains(v))
            })
    }
    pub(super) fn resolve(&self, local: Rect, scale: f32) -> PreciseFill {
        let Field::Linear { start, end } = self.field else {
            unreachable!()
        };
        let [l, t, r, b] = local.edges();
        let length = ((end[0] - start[0]) as f64 * f64::from(r - l)).abs()
            + ((end[1] - start[1]) as f64 * f64::from(b - t)).abs();
        let mut prev = f32::NEG_INFINITY;
        let mut stops = Vec::with_capacity(self.stops.len());
        for &([px, fraction], color) in &self.stops {
            let offset = f64::from(fraction) * length + f64::from(px) * f64::from(scale);
            prev =
                prev.max(offset.clamp(-f64::from(f32::MAX) / 2., f64::from(f32::MAX) / 2.) as f32);
            stops.push((prev, color));
        }
        let mut repeat = self.repeat;
        if repeat && stops[0].0 == prev {
            let color = stops.last().unwrap().1;
            stops.clear();
            stops.extend([(0., color), (1., color)]);
            repeat = false;
        }
        PreciseFill {
            field: self.field.clone(),
            stops,
            repeat,
        }
    }
}
impl Scene {
    /// Set or clear one relative background above precise backgrounds, leaving masks intact.
    pub fn set_relative_background(
        &mut self,
        h: Handle,
        value: Option<RelativeFill>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if value.as_ref().is_some_and(|f| !f.valid()) {
            return Err(Error::Invalid);
        }
        if self.relative.get(&h) == value.as_ref() {
            return Ok(());
        }
        let had_viewport = self.has_field_viewport(h);
        let old = self.effect_extent(h);
        if let Some(fill) = value {
            self.relative.insert(h, fill);
        } else {
            self.relative.remove(&h);
        }
        self.invalidate_effect(h, old, had_viewport);
        Ok(())
    }
}
/// Additional floating-point backgrounds and alpha mask.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct PreciseLayers {
    /// Bottom first, above byte backgrounds.
    pub backgrounds: Vec<PreciseFill>,
    /// Multiplies the group alpha.
    pub mask: Option<PreciseFill>,
}
impl PreciseFill {
    fn valid(&self) -> bool {
        !matches!(self.field, Field::Solid(_))
            && self
                .stops
                .iter()
                .all(|(_, c)| c.iter().all(|v| (0.0..=1.).contains(v)))
            && (2..=256).contains(&self.stops.len())
            && self.stops.iter().all(|s| (0.0..=1.).contains(&s.0))
            && self.stops.windows(2).all(|w| w[0].0 <= w[1].0)
            && (!self.repeat || self.stops[0].0 < self.stops.last().unwrap().0)
            && LayerFill {
                field: self.field.clone(),
                stops: vec![(0., Ink::Rgb(0)), (1., Ink::Rgb(0))],
            }
            .valid()
    }
    fn sample(&self, u: f32, v: f32, size: [f32; 2]) -> [f32; 4] {
        self.sample_at(self.field.parameter(u, v, size))
    }
    fn sample_at(&self, t: f32) -> [f32; 4] {
        let (a, b) = (self.stops[0].0, self.stops.last().unwrap().0);
        // Evaluate offsets from the nearest cycle boundary. This keeps
        // short hard-stop intervals near either end in device precision.
        let (origin, base) = if self.repeat {
            let period = b - a;
            let boundary = a + ((t - a) / period).round() * period;
            (boundary, if t < boundary { b } else { a })
        } else {
            (0., 0.)
        };
        let position = |v: f32| origin + (v - base);
        let i = self
            .stops
            .partition_point(|s| position(s.0) <= t)
            .clamp(1, self.stops.len() - 1);
        let (l, c) = self.stops[i - 1];
        let (r, d) = self.stops[i];
        let (l, r) = (position(l), position(r));
        let f = if r == l {
            if t < l { 0. } else { 1. }
        } else {
            ((t - l) / (r - l)).clamp(0., 1.)
        };
        let premul = |mut c: [f32; 4]| {
            for i in 0..3 {
                c[i] *= c[3]
            }
            c
        };
        let (c, d) = (premul(c), premul(d));
        std::array::from_fn(|j| c[j] + (d[j] - c[j]) * f)
    }
}
impl Scene {
    /// Set floating point fields independently of byte layer styles. None clears them.
    pub fn set_precise_layers(
        &mut self,
        h: Handle,
        value: Option<PreciseLayers>,
    ) -> Result<(), Error> {
        self.check(h)?;
        let had_viewport = self.has_field_viewport(h);
        let old_extent = self.effect_extent(h);
        if let Some(s) = value {
            if s.backgrounds.len() > 16
                || !s.backgrounds.iter().chain(&s.mask).all(PreciseFill::valid)
            {
                return Err(Error::Invalid);
            }
            if self.precise.get(&h) == Some(&s) {
                return Ok(());
            }
            self.precise.insert(h, s);
        } else if self.precise.remove(&h).is_none() {
            return Ok(());
        }
        self.invalidate_effect(h, old_extent, had_viewport);
        Ok(())
    }
}

/// Porter-Duff combination of an incoming alpha field with the accumulated mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskComposite {
    /// Source over destination.
    Add,
    /// Source outside destination.
    Subtract,
    /// Source inside destination.
    Intersect,
    /// Non-overlapping areas.
    Exclude,
}
impl Scene {
    pub(super) fn has_fields(&self, h: Handle) -> bool {
        self.relative_masks.contains_key(&h)
            || self.relative.contains_key(&h)
            || self.precise.contains_key(&h)
            || self.polygons.contains_key(&h)
            || self.mask_stacks.contains_key(&h)
    }
    /// Set up to 16 alpha fields, bottom first. The first operator is ignored.
    /// Multiplies existing masks. An empty slice removes only this stack.
    pub fn set_mask_stack(
        &mut self,
        h: Handle,
        layers: &[(MaskComposite, PreciseFill)],
    ) -> Result<(), Error> {
        self.check(h)?;
        if layers.len() > 16 || !layers.iter().all(|(_, f)| f.valid()) {
            return Err(Error::Invalid);
        }
        if self.mask_stacks.get(&h).map_or(&[][..], Vec::as_slice) == layers {
            return Ok(());
        }
        let had_viewport = self.has_field_viewport(h);
        let old = self.effect_extent(h);
        if layers.is_empty() {
            self.mask_stacks.remove(&h);
        } else {
            self.mask_stacks.insert(h, layers.to_vec());
        }
        self.invalidate_effect(h, old, had_viewport);
        Ok(())
    }
}
