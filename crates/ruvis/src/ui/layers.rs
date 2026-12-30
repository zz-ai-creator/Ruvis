use super::*;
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
    /// Opt into native effect passes on Skia GPU. Software rendering is unchanged.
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
    pub(super) fn resolve(&self, [w, h]: [f32; 2], scale: f32) -> PreciseFill {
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
    // A hard repeating field samples the continuous border box, even though
    // its destination is the snapped viewport. Work along the source axis so
    // reversed ramps use the same [start, end) convention as forward ramps.
    fn hard_stops(&self, local: Rect, scale: f32, source: [f32; 4]) -> Option<PreciseFill> {
        let Field::Linear { start, end } = self.field else {
            return None;
        };
        let i = usize::from(start[0] == end[0]);
        let reverse = end[i] < start[i];
        let dst = local.edges().map(f64::from);
        let extent = dst[i + 2] - dst[i];
        let span = f64::from(source[i + 2]) - f64::from(source[i]);
        let axis = span * (f64::from(end[i]) - f64::from(start[i])).abs();
        let origin = f64::from(source[i]) + f64::from(start[i]) * span;
        let phase = if reverse {
            dst[i + 2] - origin
        } else {
            origin - dst[i]
        };
        let scale = f64::from(scale);
        let position = |[px, part]: [f32; 2]| f64::from(px) * scale + f64::from(part) * axis;
        let (first, mut ink) = self.stops[0];
        let mut last = first;
        for &(point, color) in &self.stops[1..] {
            if position(point) > position(last) {
                if color != ink {
                    return None;
                }
                last = point;
            }
            ink = color;
        }
        let period = position(last) - position(first);
        if !axis.is_finite() || axis <= 0. || period <= 0. {
            return None;
        }
        let begin = phase + position(first);
        let from = (-begin / period).floor();
        let to = ((extent - begin) / period).ceil();
        if from >= to
            || from.abs().max(to.abs()) > 65536.
            || (to - from) * self.stops.len() as f64 > 2048.
        {
            return None;
        }
        let step = [
            f64::from(last[0]) - f64::from(first[0]),
            f64::from(last[1]) - f64::from(first[1]),
        ];
        let mut stops = Vec::new();
        let mut prior = 0.;
        for tile in from as i32..to as i32 {
            let n = f64::from(tile);
            for &([px, part], color) in &self.stops {
                let base = phase + n.mul_add(step[0], f64::from(px)) * scale;
                let relative = n.mul_add(step[1], f64::from(part)) * axis;
                let mut edge = base + relative;
                // A percentage stored as f32 can put an exact sample tie just
                // past the center. Accept the tie only when back-projecting
                // that center preserves every contributing source fraction.
                let center = edge.floor() + 0.5;
                if edge > center && relative != 0. {
                    let ratio = (center - base) / relative;
                    let same = |p: f32| (f64::from(p) * ratio) as f32 == p;
                    if same(part) && (tile == 0 || (same(first[1]) && same(last[1]))) {
                        edge = center;
                    }
                }
                prior = (edge - 0.5).ceil().clamp(prior, extent);
                stops.push(((prior / extent) as f32, color));
            }
        }
        let mut a = [0.; 2];
        let mut b = [0.; 2];
        if reverse {
            a[i] = 1.;
        } else {
            b[i] = 1.;
        }
        Some(PreciseFill {
            field: Field::Linear { start: a, end: b },
            stops,
            repeat: false,
        })
    }

    pub(super) fn linear_stops(
        &self,
        local: Rect,
        scale: f32,
        aligned: Option<[f32; 4]>,
    ) -> PreciseFill {
        if self.repeat
            && let Some(source) = aligned
            && let Some(fill) = self.hard_stops(local, scale, source)
        {
            return fill;
        }
        // Preserve the shader's original repeat and interpolation for smooth,
        // very dense or transformed fields.
        let mut fill = self.resolve(local, scale);
        let Field::Linear { start, end } = self.field else {
            unreachable!()
        };
        let i = usize::from(start[0] == end[0]);
        let [l, t, r, b] = local.edges();
        let extent = [r - l, b - t][i] as f32;
        let axis = (end[i] - start[i]).abs() * extent;

        for (stop, _) in &mut fill.stops {
            *stop /= axis;
        }
        fill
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

#[test]
fn smooth_and_dense_ramps_keep_the_shader_path() {
    let local = Rect::new(0, 0, 100, 10).unwrap();
    let source = Some([0.25, 0., 100.25, 10.]);
    let clear = [0.; 4];
    let blue = [0., 0., 1., 1.];
    let mut field = RelativeFill {
        field: Field::Linear {
            start: [0., 0.],
            end: [1., 0.],
        },
        stops: vec![([0., 0.], clear), ([0., 0.5], blue)],
        repeat: true,
    };
    for repeat in [true, false] {
        field.repeat = repeat;
        assert_eq!(
            field.linear_stops(local, 1., source),
            field.linear_stops(local, 1., None)
        );
    }
    field.repeat = true;
    field.stops = vec![
        ([0., 0.], clear),
        ([0.01, 0.], clear),
        ([0.01, 0.], blue),
        ([0.02, 0.], blue),
    ];
    assert_eq!(
        field.linear_stops(local, 1., source),
        field.linear_stops(local, 1., None)
    );
}
