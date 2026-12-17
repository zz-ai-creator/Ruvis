use super::*;
use resvg::tiny_skia::{Point, Transform};
use std::time::Duration;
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
    pub(super) fn matrix(self, r: Rect, s: f32) -> Transform {
        if self == Self::default() {
            return Transform::identity();
        }
        let [l, t, r, b] = r.edges().map(|x| x as f32);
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
    let [l, t, r, b] = r.edges().map(|v| v as f32);
    let mut points = [
        Point::from_xy(l, t),
        Point::from_xy(r, t),
        Point::from_xy(r, b),
        Point::from_xy(l, b),
    ];
    m.map_points(&mut points);
    let [mut x, mut y, mut u, mut v] = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for p in points {
        x = x.min(p.x);
        y = y.min(p.y);
        u = u.max(p.x);
        v = v.max(p.y)
    }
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
        if self.nodes[&h.1].gradient != value {
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().gradient = value;
        }
        Ok(())
    }
    /// Set opacity for the entire subtree, including its shadow.
    pub fn set_opacity(&mut self, h: Handle, value: f32) -> Result<(), Error> {
        self.check(h)?;
        if !(0.0..=1.).contains(&value) {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].opacity != value {
            self.invalidate_overflow(h);
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().opacity = value;
        }
        Ok(())
    }
    /// Set a paint-only transform inherited by descendants. Singular nodes are invisible.
    pub fn set_transform(&mut self, h: Handle, value: Affine) -> Result<(), Error> {
        self.check(h)?;
        if !value.valid() {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].affine != value {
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
        p
    }
    pub(super) fn contains_pixel(&self, h: Handle, x: i32, y: i32) -> bool {
        let mut id = Some(h.1);
        while let Some(k) = id {
            let Some(n) = self.nodes.get(&k) else {
                return false;
            };
            if k != h.1 && n.visible_axes != [false; 2] && n.clip_radius == 0. {
                // The target clip already includes every constrained ancestor axis.
                id = self.layout.parent(k);
                continue;
            }
            let Some(d) = n.draw else { return false };
            let [l, t, r, b] = d.clip.edges();
            if !(l..r).contains(&x) || !(t..b).contains(&y) {
                return false;
            }
            let p = self.unmap_pixel(d.node, x, y);
            if n.clip_radius > 0.
                && paint::distance(n.local.unwrap(), [n.clip_radius * self.scale; 4], p.x, p.y) > 0.
            {
                return false;
            }
            let [l, t, r, b] = n.local.unwrap().edges().map(|v| v as f32);
            if !(l..r).contains(&p.x) || !(t..b).contains(&p.y) {
                return false;
            }
            id = self.layout.parent(k)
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
        let lerp = |a: f32, b: f32, t: f32| a * (1. - t) + b * t;
        let index = match target {
            Transition::Opacity(_) => 0,
            Transition::Transform(_) => 1,
            Transition::Color(_) => 2,
        };
        let next = match target {
            Transition::Opacity(end) if (0.0..=1.).contains(&end) => {
                let start = n.opacity;
                self.animate(h, duration, move |s, h, t| {
                    let t = ease.sample(t);
                    let _ = s.set_opacity(h, lerp(start, end, t));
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
        if let Some(old) = self.nodes.get_mut(&h.1).unwrap().tracks[index].replace(next) {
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
}
impl Easing {
    /// Evaluate a normalized time.
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Linear => t,
            Self::In => t * t,
            Self::Out => t * (2. - t),
            Self::Smooth => t * t * (3. - 2. * t),
        }
    }
}
