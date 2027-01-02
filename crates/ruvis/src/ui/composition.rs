use super::*;
use crate::ui::graphics::{Point, Transform};
use std::time::Duration;

fn inside_rounded([l, t, r, b]: [f32; 4], radii: [f32; 4], x: f32, y: f32) -> bool {
    // A consumed padding box is empty. Skia otherwise sorts inverted edges.
    if l >= r || t >= b {
        return false;
    }
    paint::rounded_box([l, t, r, b], radii).contains_point((x, y))
}

#[test]
fn rounded_hits_handle_consumed_boxes_and_asymmetric_corners() {
    let radii = [0., 10000., 10000., 0.];
    let hit = |x, y| inside_rounded([0., 0., 24., 32.], radii, x, y);
    assert!(hit(0.5, 0.5));
    assert!(!hit(12.5, 0.5));
    assert!(hit(23.5, 16.));
    assert!(!inside_rounded([10., 0., 5., 20.], [0.; 4], 7., 10.));
}

/// A panel gradient. Endpoints are fractions of the local border box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearGradient {
    /// Start point.
    pub start: [f32; 2],
    /// End point.
    pub end: [f32; 2],
    /// Start color.
    pub from: Ink,
    /// End color.
    pub to: Ink,
}
/// Three-stop linear gradient composited over the panel's current color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundGradient {
    /// Start point in border-box fractions.
    pub start: [f32; 2],
    /// End point in border-box fractions.
    pub end: [f32; 2],
    /// Strictly increasing positions from zero to one and their colors.
    pub stops: [(f32, Ink); 3],
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum GradientFill {
    Linear(LinearGradient),
    Background(BackgroundGradient),
}
/// Scale then rotate about the center, then translate in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// Signed horizontal and vertical scale.
    pub scale: [f32; 2],
    /// Clockwise rotation in degrees.
    pub degrees: f32,
    /// Logical offset after rotation.
    pub translate: [f32; 2],
}
impl Default for Affine {
    fn default() -> Self {
        Self {
            scale: [1.; 2],
            degrees: 0.,
            translate: [0.; 2],
        }
    }
}
impl Affine {
    fn valid(self) -> bool {
        self.scale
            .into_iter()
            .chain(self.translate)
            .chain([self.degrees])
            .all(f32::is_finite)
    }
    pub(super) fn matrix(self, edges: [i32; 4], s: f32) -> Transform {
        self.logical_matrix(edges.map(|x| x as f32), s)
    }
    pub(super) fn logical_matrix(self, [l, t, r, b]: [f32; 4], s: f32) -> Transform {
        if self == Self::default() {
            return Transform::identity();
        }
        let (x, y) = ((l + r) * 0.5, (t + b) * 0.5);
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let (a, b, c, d) = (
            self.scale[0] * cos,
            self.scale[0] * sin,
            -self.scale[1] * sin,
            self.scale[1] * cos,
        );
        Transform::from_row(
            a,
            b,
            c,
            d,
            x - a * x - c * y + self.translate[0] * s,
            y - b * x - d * y + self.translate[1] * s,
        )
    }
}
/// Target for a frame-clock transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transition {
    /// Explicit logical layout height.
    Height(f32),
    /// Subtree opacity.
    Opacity(f32),
    /// Local transform.
    Transform(Affine),
    /// Solid panel fill.
    Color(Ink),
}
pub(super) fn mapped(m: Transform, r: Rect) -> Option<Rect> {
    if m.is_identity() {
        return Some(r);
    }
    let [x, y, u, v] = m.map_bounds(r.edges().map(|v| v as f32));
    Rect::new(
        x.floor() as i32,
        y.floor() as i32,
        u.ceil() as i32,
        v.ceil() as i32,
    )
}
impl Scene {
    /// Replace a panel's fill with a two-stop gradient, or restore its solid color.
    pub fn set_gradient(&mut self, h: Handle, value: Option<LinearGradient>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some_and(|g| {
            g.start == g.end || !g.start.into_iter().chain(g.end).all(f32::is_finite)
        }) {
            return Err(Error::Invalid);
        }
        self.update_gradient(h, value.map(GradientFill::Linear))
    }
    /// Overlay the current panel color. None restores the solid fill.
    pub fn set_background_gradient(
        &mut self,
        h: Handle,
        value: Option<BackgroundGradient>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some_and(|g| {
            g.start == g.end
                || !g.start.into_iter().chain(g.end).all(f32::is_finite)
                || !g.stops.iter().all(|s| (0. ..=1.).contains(&s.0))
                || !g.stops.windows(2).all(|p| p[0].0 < p[1].0)
        }) {
            return Err(Error::Invalid);
        }
        self.update_gradient(h, value.map(GradientFill::Background))
    }
    /// Enable ordered RGB dithering for three-stop backgrounds. Disabled by default.
    pub fn set_gradient_dither(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].gradient_dither != enabled {
            self.nodes.get_mut(&h.1).unwrap().gradient_dither = enabled;
            self.invalidate_paint(h);
        }
        Ok(())
    }
    pub(super) fn update_gradient(
        &mut self,
        h: Handle,
        value: Option<GradientFill>,
    ) -> Result<(), Error> {
        if self.nodes[&h.1].gradient.as_deref() != value.as_ref() {
            self.invalidate_paint(h);
            replace_optional(&mut self.nodes.get_mut(&h.1).unwrap().gradient, value);
        }
        Ok(())
    }
    /// Set opacity for the entire subtree, including its shadow.
    pub fn set_opacity(&mut self, h: Handle, value: f32) -> Result<(), Error> {
        self.check(h)?;
        if !(0.0..=1.).contains(&value) {
            return Err(Error::Invalid);
        }
        if self.motions.opacity(h, value) {
            return Ok(());
        }
        if self.nodes[&h.1].opacity != value {
            self.invalidate_descendants(h, true);
            self.invalidate_paint_area(h, true);
            let n = self.nodes.get_mut(&h.1).unwrap();
            if n.stacking_auto && (n.opacity == 1. || value == 1.) {
                self.dirty.invalidate();
            }
            n.opacity = value;
        }
        Ok(())
    }
    /// Keep the logical pivot and contour of a solid rounded panel rotated with
    /// [Scene::set_transform]. Defaults to false (snap its local box first).
    /// Decorated panels, images, gradients and editors keep their usual geometry.
    pub fn set_panel_subpixel(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].subpixel_panel != enabled {
            self.invalidate_overflow(h);
            self.nodes.get_mut(&h.1).unwrap().subpixel_panel = enabled;
            self.invalidate_style(h);
        }
        Ok(())
    }

    /// Set a paint-only transform inherited by descendants. Singular nodes are invisible.
    pub fn set_transform(&mut self, h: Handle, value: Affine) -> Result<(), Error> {
        self.check(h)?;
        if !value.valid() {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].affine != value || self.nodes[&h.1].matrix.is_some() {
            self.nodes.get_mut(&h.1).unwrap().matrix = None;
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().affine = value;
        }
        Ok(())
    }
    /// Return the node-local physical point for a physical pixel inside the clipped node.
    pub fn local_point(&self, h: Handle, x: i32, y: i32) -> Option<[f32; 2]> {
        let d = self.nodes.get(&h.1)?.draw?;
        if d.node != h || !self.contains_pixel(h, x, y) {
            return None;
        }
        let p = self.unmap_pixel(h, x, y);
        let [l, t, _, _] = self.nodes[&h.1].local?.edges();
        Some([p.x - l as f32, p.y - t as f32])
    }
    pub(super) fn unmap_pixel(&self, h: Handle, x: i32, y: i32) -> Point {
        let mut p = Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
        self.nodes[&h.1].inverse.map_point(&mut p);
        p.x -= self.nodes[&h.1].shift_phase();
        p
    }
    /// Clip descendants and their pointer hits to the rounded padding box.
    /// The node's own background, border and scrollbars retain their own coverage.
    pub fn set_clip_children(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].clip_children != enabled {
            self.invalidate_overflow(h);
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().clip_children = enabled;
            self.dirty.invalidate();
        }
        Ok(())
    }

    pub(super) fn child_mask(&self, h: Handle) -> Option<paint::GroupMask> {
        let n = &self.nodes[&h.1];
        if !n.clip_children {
            return None;
        }
        let mask = self.padding_mask(h)?;
        if mask.radii == [0.; 4] && mask.edges == n.paint_edges() {
            return None;
        }
        Some(mask)
    }
    pub(super) fn padding_mask(&self, h: Handle) -> Option<paint::GroupMask> {
        let n = &self.nodes[&h.1];
        n.local?;
        let [l, t, r, b] = n.paint_edges();
        let [left, top, right, bottom] =
            paint::widths(self.layout.layout(h.1).ok()?.border, self.scale);
        let edges = [l + left, t + top, r - right, b - bottom];
        let corners = if n.decoration.radii == [0.; 4]
            && let Visual::Panel(_, radius) = n.visual
        {
            [radius; 4]
        } else {
            n.decoration.radii
        };
        let inset = [
            left.max(top),
            right.max(top),
            right.max(bottom),
            left.max(bottom),
        ];
        let outer = paint::normalize_corners([l, t, r, b], corners.map(|v| v * self.scale));
        let radii = std::array::from_fn(|i| (outer[i] - inset[i]).max(0.));
        Some(paint::GroupMask { edges, radii })
    }
    pub(super) fn contains_pixel(&self, h: Handle, x: i32, y: i32) -> bool {
        // Glyph ink outside a collapsed line does not create a hit target.
        let Some(n) = self.nodes.get(&h.1) else {
            return false;
        };
        if n.layout_bounds[3] == 0. {
            return false;
        }
        if let Visual::Vector(v) = &n.visual
            && matches!(v.0.as_ref(), primitives::Geometry::Path(_))
            && let Some(local) = n.local
        {
            let p = self.unmap_pixel(h, x, y);
            let [l, t, _, _] = local.edges();
            if !v.contains([(p.x - l as f32) / self.scale, (p.y - t as f32) / self.scale]) {
                return false;
            }
        }
        self.inside_clip(h, x, y)
    }
    pub(super) fn inside_clip(&self, h: Handle, x: i32, y: i32) -> bool {
        let mut id = Some(h.1);
        while let Some(k) = id {
            let Some(n) = self.nodes.get(&k) else {
                return false;
            };
            if !self.polygons.is_empty()
                && let Some(poly) = self.polygons.get(&Handle(self.id, k))
            {
                let Some(local) = n.local else { return false };
                let [l, t, r, b] = local.edges().map(|v| v as f32);
                let p = self.unmap_pixel(Handle(self.id, k), x, y);
                if let Some([x0, y0, x1, y1]) = polygon::inset_edges(n, poly, self.scale) {
                    if x0 >= x1 || y0 >= y1 || p.x < x0 || p.y < y0 || p.x > x1 || p.y > y1 {
                        return false;
                    }
                } else if let polygon::ClipPath::Polygon(points) = poly
                    && !polygon::contains(points, [(p.x - l) / (r - l), (p.y - t) / (b - t)])
                {
                    return false;
                }
            }
            if k != h.1 && !n.clip_children && n.visible_axes != [false; 2] && n.clip_radius == 0. {
                // The target clip already includes every constrained ancestor axis.
                id = self
                    .layout
                    .parent(k)
                    .filter(|_| !self.top_layers.contains(&Handle(self.id, k)));
                continue;
            }
            if let Some(d) = n.draw {
                let [l, t, r, b] = d.clip.edges();
                if !(l..r).contains(&x) || !(t..b).contains(&y) {
                    return false;
                }
            } else if k == h.1 || n.visible || n.local.is_none() {
                return false;
            }
            // A hidden ancestor still clips explicitly visible descendants.
            let ancestor = Handle(self.id, k);
            let p = self.unmap_pixel(ancestor, x, y);
            if k != h.1
                && n.clip_children
                && let Some(mask) = self.child_mask(ancestor)
                && !inside_rounded(mask.edges, mask.radii, p.x + n.shift_phase(), p.y)
            {
                return false;
            }
            let edges = n.local.unwrap().edges().map(|v| v as f32);
            if n.clip_radius > 0.
                && !inside_rounded(edges, [n.clip_radius * self.scale; 4], p.x, p.y)
            {
                return false;
            }
            let [l, t, r, b] = edges;
            if k == h.1
                && n.continuous_panel()
                && let Visual::Panel(_, radius) = n.visual
                && !inside_rounded(
                    n.panel_edges(self.scale),
                    [radius * self.scale; 4],
                    p.x,
                    p.y,
                )
            {
                return false;
            }
            if k == h.1
                && n.decoration.radii != [0.; 4]
                && !inside_rounded(
                    n.paint_edges(),
                    n.decoration.radii.map(|v| v * self.scale),
                    p.x + n.shift_phase(),
                    p.y,
                )
            {
                return false;
            }
            if !(l..r).contains(&p.x) || !(t..b).contains(&p.y) {
                return false;
            }
            id = self
                .layout
                .parent(k)
                .filter(|_| !self.top_layers.contains(&Handle(self.id, k)))
        }
        true
    }
    /// Animate from the current value. Stop the returned clock to interrupt.
    pub fn transition(
        &mut self,
        h: Handle,
        target: Transition,
        duration: Duration,
    ) -> Result<ClockId, Error> {
        self.transition_eased(h, target, duration, Easing::Linear)
    }
    /// Animate from a logical width to the applied style. The last sample
    /// restores the original dimension, including auto and percentage widths.
    pub fn transition_width(
        &mut self,
        h: Handle,
        from: f32,
        duration: Duration,
        ease: Easing,
    ) -> Result<ClockId, Error> {
        self.width_track(h, from, duration, ease, false)
    }

    /// Interpolate fractions against the current containing block. Apply a
    /// percentage width first. A start of 0.25 represents 25 percent.
    pub fn transition_width_percent(
        &mut self,
        h: Handle,
        from: f32,
        duration: Duration,
        ease: Easing,
    ) -> Result<ClockId, Error> {
        self.width_track(h, from, duration, ease, true)
    }

    fn width_track(
        &mut self,
        h: Handle,
        from: f32,
        duration: Duration,
        ease: Easing,
        relative: bool,
    ) -> Result<ClockId, Error> {
        if !ease.valid() || !from.is_finite() || from < 0. || duration.is_zero() {
            return Err(Error::Invalid);
        }
        self.check(h)?;
        let end = if relative {
            self.sampled_width_percent(h)
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or(Error::Invalid)?
        } else {
            self.resolved_width(h)?;
            self.width_dimension(h)
        };
        let target = self.layout.style(h.1).unwrap().size.width;
        let dimension = if relative {
            taffy::Dimension::percent
        } else {
            taffy::Dimension::length
        };
        let next = self.animate(h, duration, move |s, h, t| {
            let width = if t >= 1. {
                target
            } else {
                let v = ease.sample(t);
                dimension((from * (1. - v) + end * v).max(0.))
            };
            let _ = s.apply_width_sample(h, width);
        })?;
        if let Some(old) = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .tracks
            .get_or_insert_with(Default::default)[4]
            .replace(next)
        {
            self.stop(old);
        }
        self.apply_width_sample(h, dimension(from))?;
        Ok(next)
    }

    fn apply_width_sample(&mut self, h: Handle, width: taffy::Dimension) -> Result<(), Error> {
        let mut style = self.layout.style(h.1).unwrap().clone();
        if let Some((replaced, ratio)) = self.nodes[&h.1].picture_style {
            style.item_is_replaced = replaced;
            style.aspect_ratio = ratio;
        }
        style.size.width = width;
        self.apply(vec![Change::Layout(h, Box::new(style))])
    }

    /// Measure the current target style without painting, animate from a
    /// logical height, and restore the target dimension on the last frame.
    pub fn transition_height(
        &mut self,
        h: Handle,
        from: f32,
        duration: Duration,
        ease: Easing,
    ) -> Result<ClockId, Error> {
        if !ease.valid() || !from.is_finite() || from < 0. || duration.is_zero() {
            return Err(Error::Invalid);
        }
        self.resolved_height(h)?;
        let end = self.height_dimension(h);
        let target = self.layout.style(h.1).unwrap().size.height;
        let next = self.animate(h, duration, move |s, h, t| {
            let mut style = s.layout.style(h.1).unwrap().clone();
            let v = ease.sample(t);
            style.size.height = if t >= 1. {
                target
            } else {
                taffy::Dimension::length((from * (1. - v) + end * v).max(0.))
            };
            let _ = s.apply(vec![Change::Layout(h, Box::new(style))]);
        })?;
        if let Some(old) = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .tracks
            .get_or_insert_with(Default::default)[3]
            .replace(next)
        {
            self.stop(old);
        }
        let mut style = self.layout.style(h.1).unwrap().clone();
        style.size.height = taffy::Dimension::length(from);
        self.apply(vec![Change::Layout(h, Box::new(style))])?;
        Ok(next)
    }
    /// Replace the clock for this property while retaining the last sampled value.
    pub fn transition_eased(
        &mut self,
        h: Handle,
        target: Transition,
        duration: Duration,
        ease: Easing,
    ) -> Result<ClockId, Error> {
        self.check(h)?;
        let n = &self.nodes[&h.1];
        if !ease.valid() {
            return Err(Error::Invalid);
        }
        let lerp = |a: f32, b: f32, t: f32| a * (1. - t) + b * t;
        let index = match target {
            Transition::Opacity(_) => 0,
            Transition::Transform(_) => 1,
            Transition::Color(_) => 2,
            Transition::Height(_) => 3,
        };
        let next = match target {
            Transition::Opacity(end) if (0.0..=1.).contains(&end) => {
                let start = n.opacity;
                self.animate(h, duration, move |s, h, t| {
                    let t = ease.sample(t);
                    let _ = s.set_opacity(h, lerp(start, end, t).clamp(0., 1.));
                })
            }
            Transition::Transform(end) if end.valid() => {
                let start = n.affine;
                self.animate(h, duration, move |s, h, t| {
                    let t = ease.sample(t);
                    let pair =
                        |a: [f32; 2], b: [f32; 2]| [lerp(a[0], b[0], t), lerp(a[1], b[1], t)];
                    let _ = s.set_transform(
                        h,
                        Affine {
                            scale: pair(start.scale, end.scale),
                            translate: pair(start.translate, end.translate),
                            degrees: lerp(start.degrees, end.degrees, t),
                        },
                    );
                })
            }
            Transition::Height(end) if end.is_finite() && end >= 0. => {
                let start = self.sampled_height(h).ok_or(Error::Invalid)?;
                self.animate(h, duration, move |s, h, t| {
                    let mut style = s.layout.style(h.1).unwrap().clone();
                    style.size.height =
                        taffy::Dimension::length(lerp(start, end, ease.sample(t)).max(0.));
                    let _ = s.apply(vec![Change::Layout(h, Box::new(style))]);
                })
            }
            Transition::Color(end) => {
                let Visual::Panel(start, _) = n.visual else {
                    return Err(Error::Invalid);
                };
                if n.gradient.is_some() {
                    return Err(Error::Invalid);
                }
                self.animate(h, duration, move |s, h, t| {
                    let t = ease.sample(t);
                    if let Visual::Panel(_, radius) = s.nodes[&h.1].visual {
                        let ink = if t >= 1. {
                            end
                        } else {
                            paint::mix_ink(start, end, t, s.accent)
                        };
                        let _ = s.apply(vec![Change::Visual(h, Visual::Panel(ink, radius))]);
                    }
                })
            }
            _ => Err(Error::Invalid),
        }?;
        if let Some(old) = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .tracks
            .get_or_insert_with(Default::default)[index]
            .replace(next)
        {
            self.stop(old);
        }
        Ok(next)
    }
}
/// Time curves for independently composable property tracks.
#[derive(Clone, Copy, Default, Debug)]
pub enum Easing {
    /// Uniform velocity.
    #[default]
    Linear,
    /// Quadratic acceleration.
    In,
    /// Quadratic deceleration.
    Out,
    /// Smooth cubic interpolation.
    Smooth,
    /// CSS cubic Bézier timing with control points (x1, y1), (x2, y2).
    CubicBezier(f32, f32, f32, f32),
}
impl Easing {
    pub(super) fn valid(self) -> bool {
        match self {
            Self::CubicBezier(a, b, c, d) => {
                (0.0..=1.).contains(&a) && (0.0..=1.).contains(&c) && b.is_finite() && d.is_finite()
            }
            _ => true,
        }
    }
    /// Evaluate a normalized time.
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Linear => t,
            Self::In => t * t,
            Self::Out => t * (2. - t),
            Self::Smooth => t * t * (3. - 2. * t),
            Self::CubicBezier(..) => self.sample_curve(f64::from(t)) as f32,
        }
    }

    pub(super) fn sample_curve(self, t: f64) -> f64 {
        match self {
            Self::CubicBezier(x1, y1, x2, y2) => {
                if t == 0. || t == 1. || !self.valid() {
                    return t;
                }
                let cubic = |u: f64, a: f32, b: f32| {
                    let inv = 1. - u;
                    3. * u * inv * (inv * f64::from(a) + u * f64::from(b)) + u * u * u
                };
                // Monotone x, including stationary points with a zero derivative.
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..32 {
                    let u = (lo + hi) * 0.5;
                    let x = cubic(u, x1, x2);
                    if x == t {
                        return cubic(u, y1, y2);
                    }
                    if x < t {
                        lo = u;
                    } else {
                        hi = u;
                    }
                }
                cubic((lo + hi) * 0.5, y1, y2)
            }
            _ => f64::from(self.sample(t as f32)),
        }
    }
}
