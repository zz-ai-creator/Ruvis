//! Typed animation tracks shared by live and deterministic scene clocks.
use super::*;
use clock::Instant;
use std::{collections::BTreeMap, time::Duration};

/// A length in logical pixels plus a fraction of the reference dimension.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MotionLength {
    /// Absolute term.
    pub px: f32,
    /// Relative term. One means 100%.
    pub fraction: f32,
}
impl MotionLength {
    /// A fixed length in logical pixels.
    pub const fn px(px: f32) -> Self {
        Self { px, fraction: 0. }
    }
    /// A relative length.
    pub const fn fraction(fraction: f32) -> Self {
        Self { px: 0., fraction }
    }
    fn resolve(self, size: f32) -> f32 {
        self.fraction.mul_add(size, self.px)
    }
    fn valid(self) -> bool {
        self.px.is_finite() && self.fraction.is_finite()
    }
}

/// One transform function. Composition preserves list order.
#[derive(Clone, Debug, PartialEq)]
pub enum MotionTransform {
    /// Logical offsets relative to the current border box.
    Translate([MotionLength; 2]),
    /// Translation from a three-dimensional operation with zero depth.
    /// Retains the source operation even at the origin. Geometry is planar.
    Translate3d([MotionLength; 2]),
    /// Unwrapped clockwise radians.
    Rotate(f32),
    /// Signed horizontal and vertical factors.
    Scale([f32; 2]),
    /// Row coefficients in CSS matrix order.
    Matrix([f32; 6]),
}

/// An independently replaceable property.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum MotionProperty {
    /// Subtree opacity.
    Opacity,
    /// Independent translation.
    Translate,
    /// Independent rotation.
    Rotate,
    /// Independent scale.
    Scale,
    /// Ordered transform list.
    Transform,
    /// Transform pivot in the border box.
    Origin,
    /// Foreground of a text run.
    Color,
    /// Panel fill.
    Background,
    /// Uniform border ink.
    BorderColor,
    /// Three-stop background gradient.
    Gradient,
    /// Outer shadows, front to back.
    Shadow,
    /// Layout width.
    Width,
    /// Layout height.
    Height,
    /// Left inset.
    Left,
    /// Top inset.
    Top,
    /// Right inset.
    Right,
    /// Bottom inset.
    Bottom,
    /// Horizontal gap.
    ColumnGap,
    /// Vertical gap.
    RowGap,
    /// Padding on all sides.
    Padding,
    /// Margin on all sides.
    Margin,
    /// Left padding.
    PaddingLeft,
    /// Top padding.
    PaddingTop,
    /// Right padding.
    PaddingRight,
    /// Bottom padding.
    PaddingBottom,
    /// Left margin.
    MarginLeft,
    /// Top margin.
    MarginTop,
    /// Right margin.
    MarginRight,
    /// Bottom margin.
    MarginBottom,

    /// Corner radius in logical pixels.
    Radius,
    /// Cubic path geometry.
    Path,
    /// Travel along a cubic path.
    OffsetPath,
    /// Upper constraint on layout height. Uses a length, independently of height.
    MaxHeight,
}

/// A contour defined by an initial point and cubic control/control/end triples.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionPath {
    /// Initial point.
    pub start: [f32; 2],
    /// Each segment is [control1.x, control1.y, control2.x, control2.y, end.x, end.y].
    pub cubics: Vec<[f32; 6]>,
    /// Connect the last point back to the first.
    pub closed: bool,
}

/// A property endpoint or interpolated presentation value.
#[derive(Clone, Debug, PartialEq)]
pub enum MotionValue {
    /// Opacity, radius or radians.
    Scalar(f32),
    /// Scale.
    Pair([f32; 2]),
    /// Translation or transform origin.
    Position([MotionLength; 2]),
    /// Ordered list with matching operations at each endpoint.
    Transform(Vec<MotionTransform>),
    /// Solid color.
    Ink(Ink),
    /// Top, right, bottom and left.
    BorderColors([Ink; 4]),
    /// Fractional geometry and three color stops.
    Gradient(BackgroundGradient),
    /// Switch gradient images at the eased midpoint, including mixed endpoints.
    DiscreteGradient(BackgroundGradient),
    /// Outer shadows.
    Shadows(Vec<Shadow>),
    /// Layout length.
    Length(MotionLength),
    /// Compatible filled contours and their ink.
    Path(Vec<MotionPath>, Ink),
    /// Path, normalized arc distance and whether to rotate with the tangent.
    OffsetPath(MotionPath, f32, bool),
}

/// One stop. The last easing is unused.
#[derive(Clone, Debug)]
pub struct MotionKey {
    /// Normalized time.
    pub offset: f64,
    /// Typed endpoint.
    pub value: MotionValue,
    /// Outgoing segment easing.
    pub easing: Easing,
}
/// Strictly increasing stops with explicit endpoints at zero and one.
#[derive(Clone, Debug)]
pub struct MotionTrack {
    /// Target channel.
    pub property: MotionProperty,
    /// Stops in timeline order.
    pub frames: Vec<MotionKey>,
}
/// Playback order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionDirection {
    /// Play forward.
    #[default]
    Normal,
    /// Play backward.
    Reverse,
    /// Reverse odd iterations.
    Alternate,
    /// Reverse even iterations.
    AlternateReverse,
}
/// When to retain endpoint samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionFill {
    /// Apply only while active.
    None,
    /// Hold the final value.
    #[default]
    Forwards,
    /// Apply the initial value during the delay.
    Backwards,
    /// Apply both endpoints.
    Both,
}
/// Playback timing for a synchronized group of tracks.
#[derive(Clone, Copy, Debug)]
pub struct MotionTiming {
    /// Duration per iteration.
    pub duration: Duration,
    /// Signed start delay, in nanoseconds.
    pub delay_ns: i64,
    /// Nonnegative, fractional, or positive infinity.
    pub iterations: f64,
    /// Iteration order.
    pub direction: MotionDirection,
    /// Endpoint behavior.
    pub fill: MotionFill,
    /// Higher layers replace lower layers while contributing.
    pub layer: u32,
}
impl Default for MotionTiming {
    fn default() -> Self {
        Self {
            duration: Duration::ZERO,
            delay_ns: 0,
            iterations: 1.,
            direction: MotionDirection::Normal,
            fill: MotionFill::Forwards,
            layer: 0,
        }
    }
}
/// Time relative to the active interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionPhase {
    /// Waiting for a positive delay.
    Before,
    /// Inside the active interval.
    Active,
    /// Finished, possibly still filling.
    After,
}
/// How to remove a motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionCancel {
    /// Commit the visible sample to the underlying style.
    Freeze,
    /// Reveal the lower layer or latest underlying style.
    Restore,
}
/// One track at the requested time.
#[derive(Clone, Debug)]
pub struct MotionTrackSample {
    /// Property identity.
    pub property: MotionProperty,
    /// Index of the outgoing key.
    pub segment: usize,
    /// Local time in the segment.
    pub linear: f64,
    /// Local easing output before property clamping.
    pub eased: f64,
    /// Typed sample.
    pub value: MotionValue,
}
/// Snapshot independent of the most recent paint.
#[derive(Clone, Debug)]
pub struct MotionSample {
    /// Playback phase.
    pub phase: MotionPhase,
    /// Elapsed timeline time excluding pauses.
    pub elapsed: Duration,
    /// Surviving tracks in request order.
    pub tracks: Vec<MotionTrackSample>,
}

use MotionProperty as P;
use MotionTransform as Op;
use MotionValue as V;
fn valid_path(p: &MotionPath) -> bool {
    !p.cubics.is_empty()
        && p.cubics.len() <= 4095
        && p.start
            .iter()
            .chain(p.cubics.iter().flatten())
            .all(|v| v.abs() <= 1e6)
}
fn compatible(a: &MotionPath, b: &MotionPath) -> bool {
    a.closed == b.closed && a.cubics.len() == b.cubics.len()
}
fn valid(p: P, v: &V, first: &V) -> bool {
    match (p, v, first) {
        (P::Opacity, V::Scalar(n), _) => (0.0..=1.0).contains(n),
        (P::Radius, V::Scalar(n), _) => n.is_finite() && *n >= 0.,
        (P::Rotate, V::Scalar(n), _) => n.is_finite(),
        (P::Scale, V::Pair(n), _) => n.iter().all(|v| v.is_finite()),
        (P::Translate | P::Origin, V::Position(x), _) => x.iter().all(|v| v.valid()),
        (P::Transform, V::Transform(a), V::Transform(b)) => {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| {
                    (core::mem::discriminant(a) == core::mem::discriminant(b)
                        || matches!(
                            (a, b),
                            (Op::Translate(_), Op::Translate3d(_))
                                | (Op::Translate3d(_), Op::Translate(_))
                        ))
                        && match a {
                            Op::Translate(x) | Op::Translate3d(x) => x.iter().all(|v| v.valid()),
                            Op::Rotate(r) => r.is_finite(),
                            Op::Scale(x) => x.iter().all(|v| v.is_finite()),
                            Op::Matrix(x) => x.iter().all(|v| v.is_finite()),
                        }
                })
        }
        (P::Color | P::Background | P::BorderColor, V::Ink(_), V::Ink(_)) => true,
        (P::BorderColor, V::BorderColors(_), V::BorderColors(_)) => true,
        (P::Gradient, V::Gradient(g) | V::DiscreteGradient(g), _) => {
            g.start != g.end
                && g.start.iter().chain(&g.end).all(|x| x.is_finite())
                && g.stops.iter().all(|s| (0.0..=1.).contains(&s.0))
                && g.stops.windows(2).all(|s| s[0].0 < s[1].0)
        }
        (P::Shadow, V::Shadows(a), _) => a.iter().all(|v| v.valid()),
        (P::Path, V::Path(a, _), V::Path(b, _)) => {
            !a.is_empty()
                && a.iter()
                    .map(|p| p.cubics.len() + 1 + usize::from(p.closed))
                    .sum::<usize>()
                    <= 4096
                && a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(a, b)| valid_path(a) && compatible(a, b))
        }
        (P::OffsetPath, V::OffsetPath(a, t, r), V::OffsetPath(b, _, s)) => {
            valid_path(a) && compatible(a, b) && t.is_finite() && r == s
        }
        (
            P::Width
            | P::Height
            | P::MaxHeight
            | P::Left
            | P::Top
            | P::Right
            | P::Bottom
            | P::Margin
            | P::Padding
            | P::PaddingLeft
            | P::PaddingTop
            | P::PaddingRight
            | P::PaddingBottom
            | P::MarginLeft
            | P::MarginTop
            | P::MarginRight
            | P::MarginBottom
            | P::ColumnGap
            | P::RowGap,
            V::Length(l),
            _,
        ) => l.valid(),
        _ => false,
    }
}
fn mix(a: &V, b: &V, progress: f64, accent: u32) -> V {
    let t = progress as f32;
    if t == 0. {
        return a.clone();
    }
    if t == 1. {
        return b.clone();
    }
    let f = |a: f32, b: f32| a + (b - a) * t;
    let distance =
        |a: f32, b: f32| (f64::from(a) + (f64::from(b) - f64::from(a)) * progress) as f32;
    let len = |a: MotionLength, b: MotionLength| MotionLength {
        px: distance(a.px, b.px),
        fraction: distance(a.fraction, b.fraction),
    };
    let pos =
        |a: &[MotionLength; 2], b: &[MotionLength; 2]| core::array::from_fn(|i| len(a[i], b[i]));
    let pair = |a: &[f32; 2], b: &[f32; 2]| core::array::from_fn(|i| f(a[i], b[i]));
    let six = |a: &[f32; 6], b: &[f32; 6]| core::array::from_fn(|i| f(a[i], b[i]));
    let path = |a: &MotionPath, b: &MotionPath| MotionPath {
        start: pair(&a.start, &b.start),
        closed: a.closed,
        cubics: a
            .cubics
            .iter()
            .zip(&b.cubics)
            .map(|(a, b)| six(a, b))
            .collect(),
    };
    let ink = |a, b| paint::mix_ink(a, b, t.clamp(0., 1.), accent);
    match (a, b) {
        (V::Scalar(a), V::Scalar(b)) => V::Scalar(f(*a, *b)),
        (V::Pair(a), V::Pair(b)) => V::Pair(pair(a, b)),
        (V::Length(a), V::Length(b)) => V::Length(len(*a, *b)),
        (V::Position(a), V::Position(b)) => V::Position(pos(a, b)),
        (V::BorderColors(a), V::BorderColors(b)) => {
            V::BorderColors(core::array::from_fn(|i| ink(a[i], b[i])))
        }
        (V::DiscreteGradient(_), V::Gradient(_) | V::DiscreteGradient(_))
        | (V::Gradient(_), V::DiscreteGradient(_)) => {
            if t >= 0.5 {
                b.clone()
            } else {
                a.clone()
            }
        }
        (V::Gradient(a), V::Gradient(b)) => {
            let mut g = BackgroundGradient {
                start: pair(&a.start, &b.start),
                end: pair(&a.end, &b.end),
                stops: core::array::from_fn(|i| {
                    (
                        f(a.stops[i].0, b.stops[i].0),
                        ink(a.stops[i].1, b.stops[i].1),
                    )
                }),
            };
            if g.start == g.end
                || g.stops.iter().any(|s| !(0.0..=1.).contains(&s.0))
                || g.stops.windows(2).any(|s| s[0].0 >= s[1].0)
            {
                g = if t < 0.5 { *a } else { *b }
            }
            V::Gradient(g)
        }
        (V::Ink(a), V::Ink(b)) => V::Ink(ink(*a, *b)),
        (V::Transform(a), V::Transform(b)) => V::Transform(
            a.iter()
                .zip(b)
                .map(|(a, b)| match (a, b) {
                    (Op::Translate(a), Op::Translate(b)) => Op::Translate(pos(a, b)),
                    (Op::Translate3d(a), Op::Translate3d(b) | Op::Translate(b))
                    | (Op::Translate(a), Op::Translate3d(b)) => Op::Translate3d(pos(a, b)),
                    (Op::Rotate(a), Op::Rotate(b)) => Op::Rotate(f(*a, *b)),
                    (Op::Scale(a), Op::Scale(b)) => Op::Scale(pair(a, b)),
                    (Op::Matrix(a), Op::Matrix(b)) => Op::Matrix(six(a, b)),
                    _ => unreachable!(),
                })
                .collect(),
        ),
        (V::Shadows(a), V::Shadows(b)) => V::Shadows(
            (0..a.len().max(b.len()))
                .map(|i| {
                    let a = a.get(i).copied().unwrap_or_default();
                    let b = b.get(i).copied().unwrap_or_default();
                    Shadow {
                        x: f(a.x, b.x),
                        y: f(a.y, b.y),
                        blur: f(a.blur, b.blur).max(0.),
                        spread: f(a.spread, b.spread),
                        color: ink(a.color, b.color),
                    }
                })
                .collect(),
        ),
        (V::Path(a, c), V::Path(b, d)) => V::Path(
            a.iter().zip(b).map(|(a, b)| path(a, b)).collect(),
            ink(*c, *d),
        ),
        (V::OffsetPath(a, x, r), V::OffsetPath(b, y, _)) => {
            V::OffsetPath(path(a, b), f(*x, *y), *r)
        }
        _ => unreachable!(),
    }
}
struct Player {
    offset: Duration,
    owner: Handle,
    tracks: Vec<MotionTrack>,
    timing: MotionTiming,
    start: Instant,
    paused: Option<Instant>,
    due: Option<Instant>,
    last: Instant,
}
impl MotionTiming {
    // Keep whole iterations in integer nanoseconds, including beyond 2^53 ns.
    fn active_ns(self) -> i128 {
        let d = self.duration.as_nanos() as i128;
        if d == 0 {
            return 0;
        }
        if self.iterations.is_infinite() {
            return i128::MAX;
        }
        d.saturating_mul(self.iterations.trunc() as i128)
            .saturating_add((d as f64 * self.iterations.fract()).round() as i128)
    }
}
impl MotionTrack {
    fn translation_only(&self) -> bool {
        match self.property {
            P::Translate => true,
            P::Transform => self.frames.iter().all(|key| match &key.value {
                V::Transform(ops) => {
                    !ops.is_empty()
                        && ops
                            .iter()
                            .all(|op| matches!(op, Op::Translate(_) | Op::Translate3d(_)))
                }
                _ => false,
            }),
            _ => false,
        }
    }
}

impl Player {
    fn position(&self, now: Instant) -> (Duration, MotionPhase, f64) {
        let elapsed = self
            .offset
            .saturating_add(clock::since(self.paused.unwrap_or(now), self.start));
        let t = self.timing;
        let ns = elapsed.as_nanos() as i128 - i128::from(t.delay_ns);
        let d = t.duration.as_nanos();
        let (phase, index, mut progress) = if ns < 0 {
            (MotionPhase::Before, 0., 0.)
        } else if ns >= t.active_ns() {
            let n = if t.iterations.is_infinite() {
                1.
            } else {
                t.iterations
            };
            let i = (n.ceil() - 1.).max(0.);
            (MotionPhase::After, i, n - i)
        } else {
            (
                MotionPhase::Active,
                (ns as u128 / d) as f64,
                (ns as u128 % d) as f64 / d as f64,
            )
        };
        use MotionDirection::*;
        if match t.direction {
            Normal => false,
            Reverse => true,
            Alternate => index % 2. == 1.,
            AlternateReverse => index % 2. == 0.,
        } {
            progress = 1. - progress
        }
        (elapsed, phase, progress)
    }
    fn sample(&self, now: Instant, accent: u32) -> MotionSample {
        let (elapsed, phase, x) = self.position(now);
        let tracks = self
            .tracks
            .iter()
            .map(|track| {
                let keys = &track.frames;
                let segment = keys
                    .partition_point(|k| k.offset <= x)
                    .saturating_sub(1)
                    .min(keys.len() - 2);
                let (a, b) = (&keys[segment], &keys[segment + 1]);
                let linear = (x - a.offset) / (b.offset - a.offset);
                let eased = if matches!(a.easing, Easing::Linear) {
                    linear
                } else if matches!(track.property, P::Transform | P::Translate) {
                    a.easing.sample_curve(linear)
                } else {
                    a.easing.sample(linear as f32) as f64
                };
                // Keep timeline precision through the subtraction in a fade
                // out. Rounding progress first can move an exact 8-bit alpha
                // below its quantisation boundary.
                let mut value = match (track.property, &a.value, &b.value) {
                    (P::Opacity, V::Scalar(l), V::Scalar(r)) => {
                        V::Scalar((f64::from(*l) + (f64::from(*r) - f64::from(*l)) * eased) as f32)
                    }
                    _ => mix(&a.value, &b.value, eased, accent),
                };
                if let V::Scalar(n) = &mut value {
                    match track.property {
                        P::Opacity => *n = n.clamp(0., 1.),
                        P::Radius => *n = n.max(0.),
                        _ => (),
                    }
                }
                MotionTrackSample {
                    property: track.property,
                    segment,
                    linear,
                    eased,
                    value,
                }
            })
            .collect();
        MotionSample {
            elapsed,
            phase,
            tracks,
        }
    }
    fn schedule(&mut self, now: Instant) -> bool {
        let (elapsed, phase, _) = self.position(now);
        self.last = now;
        let t = self.timing;
        self.due = if self.paused.is_some() || phase == MotionPhase::After {
            None
        } else {
            let at = elapsed.as_nanos() as i128 - i128::from(t.delay_ns);
            let step = if at < 0 {
                -at
            } else {
                let d = t.duration.as_nanos() as i128;
                let end = t.active_ns();
                (end - at).min(d - at % d).min(16_000_000)
            };
            now.checked_add(Duration::from_nanos(step.max(1) as u64))
        };
        match phase {
            MotionPhase::Active => true,
            MotionPhase::Before => matches!(t.fill, MotionFill::Both | MotionFill::Backwards),
            MotionPhase::After => matches!(t.fill, MotionFill::Both | MotionFill::Forwards),
        }
    }
}

enum Base {
    Gradient(Option<GradientFill>),
    Value(V),
    Layout(Box<Style>),
    Visual(Visual),
    Border(Option<Ink>, Option<[Ink; 4]>),
    Radii([f32; 4]),
    Shadows(Vec<Shadow>, Option<Shadow>),
    Absent,
}
#[derive(Default)]
struct State {
    #[cfg(windows)]
    rotating_layer: bool,
    base: BTreeMap<P, Base>,
    active: BTreeMap<P, V>,
    geometry: BTreeMap<P, V>,
}
/// Reason a timeline was observed. Natural completion is a sample in the After phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionEventKind {
    /// Installed, updated or sampled during playback.
    Sample,
    /// Explicit cancellation, including freeze.
    Cancel,
    /// The last track was replaced by another timeline.
    Replaced,
    /// Owner removed from the scene.
    Removed,
}
/// Timing at the actual observation, independent of the host frame rate.
#[derive(Clone, Copy, Debug)]
pub struct MotionEvent {
    /// Scene clock identity.
    pub id: ClockId,
    /// Animated node.
    pub owner: Handle,
    /// Observation cause.
    pub kind: MotionEventKind,
    /// Time since installation excluding pauses.
    pub elapsed: Duration,
    /// Delay-adjusted time clamped to the entire active interval in nanoseconds.
    pub active_ns: u128,
    /// Phase at this instant even when no track contributes.
    pub phase: MotionPhase,
    /// Effective timing used to recover crossed iteration boundaries.
    pub timing: MotionTiming,
}
impl Player {
    fn report(
        &self,
        observer: &mut Option<Box<dyn FnMut(MotionEvent)>>,
        id: ClockId,
        now: Instant,
        kind: MotionEventKind,
    ) {
        if let Some(cb) = observer {
            let (elapsed, phase, _) = self.position(now);
            let timing = self.timing;
            let active_ns = (elapsed.as_nanos() as i128 - i128::from(timing.delay_ns))
                .clamp(0, timing.active_ns()) as u128;
            cb(MotionEvent {
                id,
                owner: self.owner,
                kind,
                elapsed,
                active_ns,
                phase,
                timing,
            });
        }
    }
}
impl Scene {
    /// Observe timing synchronously. Installation can report before play_motion returns.
    /// Derive crossed boundaries from successive samples rather than counting frames.
    pub fn on_motion_event(&mut self, f: impl FnMut(MotionEvent) + 'static) {
        self.motions.observer = Some(Box::new(f));
    }
    /// Stop observing without cancelling playback.
    pub fn clear_motion_event(&mut self) {
        self.motions.observer = None;
    }
}
#[derive(Default)]
pub(super) struct Motions {
    observer: Option<Box<dyn FnMut(MotionEvent)>>,
    jobs: BTreeMap<ClockId, Player>,
    owners: HashMap<Handle, Vec<ClockId>>,
    nodes: HashMap<Handle, State>,
}
impl Motions {
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    pub(super) fn inspect_busy(&self, h: Handle) -> bool {
        self.owners.contains_key(&h)
    }
    pub(super) fn observed(&self, h: Handle) -> bool {
        self.observer.is_some() && self.owners.contains_key(&h)
    }
    pub(super) fn retire(&mut self, h: Handle, now: Instant) {
        if let Some(ids) = self.owners.get(&h) {
            for &id in ids {
                self.jobs[&id].report(&mut self.observer, id, now, MotionEventKind::Removed);
            }
        }
        self.retire_silent(h);
    }
    pub(super) fn retire_silent(&mut self, h: Handle) {
        if let Some(ids) = self.owners.remove(&h) {
            for id in ids {
                self.jobs.remove(&id);
            }
        }
        self.nodes.remove(&h);
    }
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.jobs.values().filter_map(|j| j.due).min()
    }
    pub(super) fn opacity(&mut self, h: Handle, v: f32) -> bool {
        if let Some(b) = self
            .nodes
            .get_mut(&h)
            .and_then(|n| n.base.get_mut(&P::Opacity))
        {
            *b = Base::Value(V::Scalar(v));
            true
        } else {
            false
        }
    }
}
fn geom(p: P) -> bool {
    matches!(
        p,
        P::Translate | P::Rotate | P::Scale | P::Origin | P::Transform | P::OffsetPath
    )
}
impl Scene {
    fn validate_motion(
        &self,
        h: Handle,
        tracks: &[MotionTrack],
        t: MotionTiming,
    ) -> Result<(), Error> {
        self.check(h)?;
        if tracks.is_empty() || t.iterations.is_nan() || t.iterations < 0. {
            return Err(Error::Invalid);
        }
        for (i, tr) in tracks.iter().enumerate() {
            let k = &tr.frames;
            if tracks[..i].iter().any(|v| {
                v.property == tr.property
                    || matches!(
                        (v.property, tr.property),
                        (P::Path, P::Background) | (P::Background, P::Path)
                    )
            }) || k.len() < 2
                || k[0].offset != 0.
                || k.last().unwrap().offset != 1.
                || k.windows(2).any(|w| w[0].offset >= w[1].offset)
                || k.iter().any(|a| {
                    !a.offset.is_finite()
                        || !a.easing.valid()
                        || !valid(tr.property, &a.value, &k[0].value)
                })
            {
                return Err(Error::Invalid);
            }
            self.check_channel(h, tr.property)?;
        }
        Ok(())
    }
    fn check_channel(&self, h: Handle, p: P) -> Result<(), Error> {
        if self.nodes[&h.1].grid_box.is_some() {
            return Err(Error::Invalid);
        }
        let v = &self.nodes[&h.1].visual;
        if match p {
            P::Color => !matches!(v, Visual::Text(..)),
            P::Background => !matches!(v, Visual::Panel(..) | Visual::Empty),
            P::Path => !matches!(v, Visual::Vector(_) | Visual::Empty),
            _ => false,
        } {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    /// Start synchronized tracks, replacing overlapping channels at this layer.
    pub fn play_motion(
        &mut self,
        h: Handle,
        tracks: &[MotionTrack],
        timing: MotionTiming,
    ) -> Result<ClockId, Error> {
        self.validate_motion(h, tracks, timing)?;
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        self.release_inspector_fields(h);
        let id = self.clocks.allocate(self.id);
        let now = self.clock_now();
        self.install_motion(
            id,
            Player {
                offset: Duration::ZERO,
                owner: h,
                tracks: tracks.to_vec(),
                timing,
                start: now,
                paused: None,
                due: None,
                last: now,
            },
            now,
        );
        Ok(id)
    }
    fn install_motion(&mut self, id: ClockId, j: Player, now: Instant) {
        let h = j.owner;
        let ids = self.motions.owners.entry(h).or_default();
        let jobs = &mut self.motions.jobs;
        ids.retain(|k| {
            if *k == id {
                return false;
            }
            let old = jobs.get_mut(k).unwrap();
            if old.timing.layer == j.timing.layer {
                old.tracks
                    .retain(|a| !j.tracks.iter().any(|b| a.property == b.property))
            }
            if old.tracks.is_empty() {
                old.report(
                    &mut self.motions.observer,
                    *k,
                    now,
                    MotionEventKind::Replaced,
                );
                jobs.remove(k);
                false
            } else {
                true
            }
        });
        ids.push(id);
        self.motions.jobs.insert(id, j);
        self.refresh_motion(h, now);
    }
    /// Replace the track set without restarting its timeline or resuming a pause.
    pub fn update_motion(
        &mut self,
        id: ClockId,
        tracks: &[MotionTrack],
        timing: MotionTiming,
    ) -> Result<(), Error> {
        let j = self.motions.jobs.get(&id).ok_or(Error::Stale)?;
        self.validate_motion(j.owner, tracks, timing)?;
        let j = Player {
            timing,
            tracks: tracks.to_vec(),
            ..*j
        };
        self.install_motion(id, j, self.clock_now());
        Ok(())
    }
    /// Seek a finite timeline to its end and hold its clock there.
    /// The track's fill mode determines whether the final sample contributes.
    /// Other clocks and the underlying style are unchanged.
    pub fn finish_motion(&mut self, id: ClockId) -> Result<(), Error> {
        let now = self.clock_now();
        let job = self.motions.jobs.get_mut(&id).ok_or(Error::Stale)?;
        let timing = job.timing;
        if !timing.iterations.is_finite() {
            return Err(Error::Invalid);
        }
        let ns = timing
            .active_ns()
            .saturating_add(i128::from(timing.delay_ns))
            .max(0);
        let seconds = (ns / 1_000_000_000)
            .try_into()
            .map_err(|_| Error::Invalid)?;
        job.offset = Duration::new(seconds, (ns % 1_000_000_000) as u32);
        job.start = now;
        job.paused = Some(now);
        let owner = job.owner;
        self.refresh_motion(owner, now);
        Ok(())
    }
    /// Freeze elapsed time or resume from that instant.
    pub fn pause_motion(&mut self, id: ClockId, paused: bool) -> Result<(), Error> {
        let now = self.clock_now();
        let j = self.motions.jobs.get_mut(&id).ok_or(Error::Stale)?;
        if paused == j.paused.is_some() {
            return Ok(());
        }
        if let Some(at) = j.paused {
            j.start = j
                .start
                .checked_add(clock::since(now, at))
                .ok_or(Error::Invalid)?;
        }
        j.paused = paused.then_some(now);
        let h = j.owner;
        self.refresh_motion(h, now);
        Ok(())
    }
    /// Sample the time most recently applied to the scene, even after a slow present.
    pub fn presented_motion(&self, id: ClockId) -> Option<MotionSample> {
        let j = self.motions.jobs.get(&id)?;
        Some(j.sample(j.last, self.accent))
    }
    /// Read surviving tracks, including completed tracks, until cancellation.
    pub fn sample_motion(&self, id: ClockId) -> Option<MotionSample> {
        Some(
            self.motions
                .jobs
                .get(&id)?
                .sample(self.clock_now(), self.accent),
        )
    }
    /// Remove a timeline and either retain its visible sample or restore underlying values.
    pub fn cancel_motion(&mut self, id: ClockId, mode: MotionCancel) -> bool {
        let Some(j) = self.motions.jobs.get(&id) else {
            return false;
        };
        let h = j.owner;
        let now = self.clock_now();
        if mode == MotionCancel::Freeze {
            let winners = self.refresh_motion(h, now);
            if let Some(state) = self.motions.nodes.get_mut(&h) {
                for (p, winner) in winners {
                    if winner == id {
                        state.base.insert(p, Base::Value(state.active[&p].clone()));
                    }
                }
            }
        }
        self.motions.jobs[&id].report(&mut self.motions.observer, id, now, MotionEventKind::Cancel);
        self.motions.jobs.remove(&id);
        if let Some(ids) = self.motions.owners.get_mut(&h) {
            ids.retain(|old| *old != id);
            if ids.is_empty() {
                self.motions.owners.remove(&h);
            }
        }
        self.refresh_motion(h, now);
        true
    }
    pub(super) fn tick_motion(&mut self, now: Instant) -> usize {
        // A deadline wakes the scene. It must not select which owners
        // contribute to a frame, even when iteration boundaries differ.
        if self.clocks.time.is_none()
            && !self
                .motions
                .jobs
                .values()
                .any(|j| j.due.is_some_and(|d| d <= now))
        {
            return 0;
        }
        let mut owners = Vec::new();
        let mut n = 0;
        for (&h, ids) in &self.motions.owners {
            let count = ids
                .iter()
                .filter(|id| {
                    let j = &self.motions.jobs[id];
                    j.due.is_some() && j.last < now
                })
                .count();
            if count > 0 {
                n += count;
                owners.push(h)
            }
        }
        owners.sort_unstable_by_key(|h| self.motions.owners[h][0]);
        for h in owners {
            self.compose_motion(h, now, true);
        }
        n
    }
    /// Use an eight-bit compositor alpha for motion tracks. Static styles and
    /// reported samples retain full precision. Disabled by default.
    pub fn set_compositor_opacity(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].compositor_opacity != enabled {
            self.nodes.get_mut(&h.1).unwrap().compositor_opacity = enabled;
            if let Some(V::Scalar(a)) = self
                .motions
                .nodes
                .get(&h)
                .and_then(|s| s.active.get(&P::Opacity))
            {
                let value = if enabled {
                    (*a * 255.).floor() / 255.
                } else {
                    *a
                };
                self.nodes.get_mut(&h.1).unwrap().opacity = value;
                self.invalidate_overflow(h);
                self.invalidate_paint(h);
            }
        }
        Ok(())
    }
    fn refresh_motion(&mut self, h: Handle, now: Instant) -> BTreeMap<P, ClockId> {
        self.compose_motion(h, now, false)
    }
    fn compose_motion(&mut self, h: Handle, now: Instant, tick: bool) -> BTreeMap<P, ClockId> {
        let mut selected = BTreeMap::new();
        for &id in self.motions.owners.get(&h).into_iter().flatten() {
            let j = self.motions.jobs.get_mut(&id).unwrap();
            // Keep the last presentation timestamp for completed and paused
            // effects that still contribute to the same owner.
            let at = if tick && j.due.is_none() { j.last } else { now };
            if !tick || j.due.is_some() {
                j.report(&mut self.motions.observer, id, at, MotionEventKind::Sample);
            }
            if !j.schedule(at) {
                continue;
            }
            for s in j.sample(at, self.accent).tracks {
                if selected
                    .get(&s.property)
                    .is_none_or(|&(l, _, _)| l < j.timing.layer)
                {
                    selected.insert(s.property, (j.timing.layer, id, s.value));
                }
            }
        }
        // Only winning tracks contribute. A non-filling endpoint or cancellation
        // removes its channel even if the restored transform looks identical.
        if self.input.tracks_hover() {
            let mut translating = false;
            for (property, (_, id, _)) in &selected {
                if !geom(*property) {
                    continue;
                }
                let job = &self.motions.jobs[id];
                if !job
                    .tracks
                    .iter()
                    .any(|t| t.property == *property && t.translation_only())
                {
                    translating = false;
                    break;
                }
                translating = true;
            }
            if !translating {
                self.input.release_hover_layer(h);
            } else if tick {
                self.sample_hover(h);
            }
        }
        let mut state = self.motions.nodes.remove(&h).unwrap_or_default();
        let mut winners = BTreeMap::new();
        let old = core::mem::take(&mut state.active);
        // Creating or releasing an opacity context can change paint and hit
        // order without changing the sampled alpha (including held endpoints).
        if self.nodes[&h.1].stacking_auto
            && old.contains_key(&P::Opacity) != selected.contains_key(&P::Opacity)
        {
            self.dirty.invalidate();
        }
        for p in old.keys() {
            if !selected.contains_key(p)
                && let Some(b) = state.base.remove(p)
            {
                self.restore_motion(h, *p, b, &mut state);
            }
        }
        #[cfg(windows)]
        {
            // Keep a sampled rotation's compositing scope through forwards fill.
            // A static base or an interval already past at creation has no such scope.
            state.rotating_layer = selected.iter().any(|(prop, (_, id, value))| {
                let job = &self.motions.jobs[id];
                let t = job.timing;
                !t.duration.is_zero()
                    && t.active_ns() > -i128::from(t.delay_ns)
                    && job.position(job.last).1 != MotionPhase::Before
                    && (matches!(value, V::Transform(ops) if ops.iter().any(|op| matches!(op, Op::Rotate(_))))
                        || *prop == P::Rotate)
            });
        }
        for (p, (_, id, v)) in selected {
            winners.insert(p, id);
            state
                .base
                .entry(p)
                .or_insert_with(|| self.capture_motion(h, p, &state.geometry));
            if old.get(&p) != Some(&v) {
                // Quantize only the compositor's animated alpha. Keep the
                // track sample and the underlying static style at full precision.
                if let (P::Opacity, V::Scalar(alpha)) = (p, &v) {
                    let _ = self.set_opacity(
                        h,
                        if self.nodes[&h.1].compositor_opacity {
                            (alpha * 255.).floor() / 255.
                        } else {
                            *alpha
                        },
                    );
                } else {
                    self.write_motion(h, p, &v, &mut state);
                }
            }
            state.active.insert(p, v);
        }
        if !state.active.is_empty() || !state.geometry.is_empty() {
            self.motions.nodes.insert(h, state);
        }
        winners
    }
    /// Change the underlying value without overriding an active effect.
    pub fn set_motion_base(
        &mut self,
        h: Handle,
        p: MotionProperty,
        v: MotionValue,
    ) -> Result<(), Error> {
        self.check(h)?;
        self.check_channel(h, p)?;
        if !valid(p, &v, &v) {
            return Err(Error::Invalid);
        }
        let mut state = self.motions.nodes.remove(&h).unwrap_or_default();
        if let Some(b) = state.base.get_mut(&p) {
            *b = Base::Value(v)
        } else {
            self.write_motion(h, p, &v, &mut state);
        }
        if !state.active.is_empty() || !state.geometry.is_empty() {
            self.motions.nodes.insert(h, state);
        }
        Ok(())
    }
    fn capture_motion(&self, h: Handle, p: P, g: &BTreeMap<P, V>) -> Base {
        let n = &self.nodes[&h.1];
        match p {
            P::Opacity => Base::Value(V::Scalar(n.opacity)),
            P::Gradient => Base::Gradient(n.gradient.as_deref().copied()),
            P::BorderColor => Base::Border(n.decoration.border, n.border_colors),
            P::Radius => Base::Radii(n.decoration.radii),
            P::Shadow => Base::Shadows(n.shadows.to_vec(), n.decoration.shadow),
            P::Color | P::Background | P::Path => match n.visual {
                Visual::Panel(i, _) | Visual::Text(_, _, _, i) => Base::Value(V::Ink(i)),
                _ => Base::Visual(n.visual.clone()),
            },
            _ if geom(p) => g.get(&p).cloned().map_or(Base::Absent, Base::Value),
            _ => Base::Layout(Box::new(self.layout.style(h.1).unwrap().clone())),
        }
    }
    fn restore_motion(&mut self, h: Handle, p: P, b: Base, s: &mut State) {
        let mut d = self.nodes[&h.1].decoration.clone();
        match b {
            Base::Value(v) => self.write_motion(h, p, &v, s),
            Base::Absent => {
                s.geometry.remove(&p);
                self.invalidate_style(h);
            }
            Base::Visual(v) => {
                let _ = self.apply(std::vec![Change::Visual(h, v)]);
            }
            Base::Border(i, c) => {
                d.border = i;
                let _ = self.set_decoration(h, d);
                let _ = self.set_border_colors(h, c);
            }
            Base::Gradient(g) => {
                let _ = self.update_gradient(h, g);
            }
            Base::Radii(r) => {
                d.radii = r;
                let _ = self.set_decoration(h, d);
            }
            Base::Shadows(list, one) => {
                d.shadow = one;
                let _ = self.set_decoration(h, d);
                let _ = self.set_box_shadows(h, &list);
            }
            Base::Layout(old) => self.layout_motion(h, p, None, Some(&old)),
        }
    }
    fn write_motion(&mut self, h: Handle, p: P, v: &V, s: &mut State) {
        let mut d = self.nodes[&h.1].decoration.clone();
        match (p, v) {
            (P::Opacity, V::Scalar(n)) => {
                let _ = self.set_opacity(h, *n);
            }
            (P::Radius, V::Scalar(n)) => {
                d.radii = [*n; 4];
                let _ = self.set_decoration(h, d);
            }
            (_, V::Gradient(g) | V::DiscreteGradient(g)) => {
                let _ = self.set_background_gradient(h, Some(*g));
            }
            (_, V::BorderColors(c)) => {
                let _ = self.set_border_colors(h, Some(*c));
            }
            (P::BorderColor, V::Ink(i)) => {
                let _ = self.set_border_colors(h, Some([*i; 4]));
            }
            (_, V::Ink(i)) => {
                let mut visual = self.nodes[&h.1].visual.clone();
                match &mut visual {
                    Visual::Text(_, _, _, c) | Visual::Panel(c, _) => *c = *i,
                    Visual::Empty => visual = Visual::Panel(*i, 0.),
                    _ => return,
                }
                let _ = self.apply(std::vec![Change::Visual(h, visual)]);
            }
            (_, V::Shadows(list)) => {
                d.shadow = None;
                let _ = self.set_decoration(h, d);
                let _ = self.set_box_shadows(h, list);
            }
            (_, V::Length(l)) => self.layout_motion(h, p, Some(*l), None),
            (_, V::Path(paths, ink)) => {
                let mut b = resources::PathBuilder::new();
                for path in paths {
                    b.move_to(path.start[0], path.start[1]);
                    for &[a, c, d, e, x, y] in &path.cubics {
                        b.cubic_to(a, c, d, e, x, y)
                    }
                    if path.closed {
                        b.close()
                    }
                }
                if let Some(path) = b.finish()
                    && let Ok(vector) =
                        Vector::path(path, Some((*ink, resources::FillRule::Winding)), None)
                {
                    let _ = self.apply(std::vec![Change::Visual(h, Visual::Vector(vector))]);
                }
            }
            _ => {
                s.geometry.insert(p, v.clone());
                self.invalidate_style(h);
            }
        }
    }

    fn layout_motion(&mut self, h: Handle, p: P, l: Option<MotionLength>, old: Option<&Style>) {
        let mut st = self.layout.style(h.1).unwrap().clone();
        let mut len = l.unwrap_or_default();
        if len.px != 0. && len.fraction != 0. {
            let size = self
                .layout
                .parent(h.1)
                .and_then(|id| self.layout.layout(id).ok())
                .map(|l| l.size)
                .unwrap_or_default();
            len = MotionLength::px(len.resolve(
                if matches!(p, P::Height | P::MaxHeight | P::Top | P::Bottom | P::RowGap) {
                    size.height
                } else {
                    size.width
                },
            ));
        }
        if !matches!(
            p,
            P::Left
                | P::Right
                | P::Top
                | P::Bottom
                | P::Margin
                | P::MarginLeft
                | P::MarginTop
                | P::MarginRight
                | P::MarginBottom
        ) {
            len.px = len.px.max(0.);
            len.fraction = len.fraction.max(0.)
        }
        macro_rules! assign {
            ($field:ident.$axis:ident,$ty:ty) => {
                st.$field.$axis = if let Some(prev) = old {
                    prev.$field.$axis
                } else if len.fraction != 0. {
                    <$ty>::percent(len.fraction)
                } else {
                    <$ty>::length(len.px)
                }
            };
        }
        use taffy::{Dimension, LengthPercentage as L, LengthPercentageAuto as A};
        match p {
            P::Width => assign!(size.width, Dimension),
            P::Height => assign!(size.height, Dimension),
            P::MaxHeight => assign!(max_size.height, A),
            P::Left => assign!(inset.left, A),
            P::Top => assign!(inset.top, A),
            P::Right => assign!(inset.right, A),
            P::Bottom => assign!(inset.bottom, A),
            P::ColumnGap => assign!(gap.width, L),
            P::RowGap => assign!(gap.height, L),
            P::PaddingLeft => assign!(padding.left, L),
            P::PaddingTop => assign!(padding.top, L),
            P::PaddingRight => assign!(padding.right, L),
            P::PaddingBottom => assign!(padding.bottom, L),
            P::MarginLeft => assign!(margin.left, A),
            P::MarginTop => assign!(margin.top, A),
            P::MarginRight => assign!(margin.right, A),
            P::MarginBottom => assign!(margin.bottom, A),
            P::Padding => {
                assign!(padding.left, L);
                assign!(padding.right, L);
                assign!(padding.top, L);
                assign!(padding.bottom, L);
            }
            P::Margin => {
                assign!(margin.left, A);
                assign!(margin.right, A);
                assign!(margin.top, A);
                assign!(margin.bottom, A);
            }
            _ => return,
        }
        let _ = self.apply(std::vec![Change::Layout(h, Box::new(st))]);
    }
}
impl Motions {
    #[cfg(windows)]
    pub(super) fn active_transforms(&self) -> impl Iterator<Item = Handle> + '_ {
        self.jobs
            .values()
            .filter(|job| {
                job.tracks.iter().any(|t| {
                    matches!(
                        t.property,
                        P::Translate | P::Rotate | P::Scale | P::Transform
                    )
                }) && job.position(job.last).1 == MotionPhase::Active
            })
            .map(|job| job.owner)
    }
    pub(super) fn samples_rigid_transform(&self, h: Handle) -> bool {
        self.independent_translation(h)
            || self.nodes.get(&h).is_some_and(|state| {
                state.active.contains_key(&P::Rotate) || state.active.contains_key(&P::Transform)
            })
    }

    pub(super) fn scales_layer(&self, h: Handle) -> bool {
        self.nodes.get(&h).is_some_and(|node| {
            node.active.contains_key(&P::Transform) || node.active.contains_key(&P::Scale)
        })
    }

    #[cfg(windows)]
    pub(super) fn static_depth_layers(&self) -> impl Iterator<Item = Handle> + '_ {
        self.nodes.iter().filter_map(|(&h, state)| {
            (!state.active.contains_key(&P::Translate)
                && !state.active.contains_key(&P::Transform)
                && matches!(state.geometry.get(&P::Transform), Some(V::Transform(ops))
                    if ops.iter().any(|op| matches!(op, Op::Translate3d(_)))
                        && ops.iter().all(|op| matches!(op, Op::Translate(_) | Op::Translate3d(_)))))
                .then_some(h)
        })
    }

    // Independent translate is sampled separately from the transform list.
    pub(super) fn independent_translation(&self, h: Handle) -> bool {
        self.nodes
            .get(&h)
            .is_some_and(|state| state.active.contains_key(&P::Translate))
    }

    // Only the winning, presented transform list on this node owns the
    // source operation. An inherited matrix cannot distinguish the two forms.
    pub(super) fn translates_depth_layer(&self, h: Handle) -> bool {
        self.nodes.get(&h).is_some_and(|state| {
            state.active.contains_key(&P::Translate)
                && matches!(state.geometry.get(&P::Transform), Some(V::Transform(ops))
                    if ops.iter().any(|op| matches!(op, Op::Translate3d(_)))
                        && ops.iter().all(|op| matches!(op, Op::Translate(_) | Op::Translate3d(_))))
        })
    }

    #[cfg(windows)]
    pub(super) fn rotating_layers(&self) -> impl Iterator<Item = Handle> + '_ {
        self.nodes
            .iter()
            .filter_map(|(&h, state)| state.rotating_layer.then_some(h))
    }

    // Sampling keeps only the winning channels, including held endpoints.
    // Static base values and cancelled or non-filling tracks must not promote a layer.
    #[cfg(windows)]
    pub(super) fn compositing_timelines(&self) -> impl Iterator<Item = Handle> + '_ {
        self.nodes.iter().filter_map(|(&h, state)| {
            (state.active.contains_key(&P::Opacity) || state.active.contains_key(&P::Translate))
                .then_some(h)
        })
    }

    pub(super) fn sampled_opacity(&self, h: Handle) -> Option<f32> {
        match self.nodes.get(&h)?.active.get(&P::Opacity)? {
            V::Scalar(a) => Some(*a),
            _ => None,
        }
    }
    pub(super) fn geometry(&self, h: Handle) -> Option<&BTreeMap<P, V>> {
        self.nodes
            .get(&h)
            .map(|s| &s.geometry)
            .filter(|g| !g.is_empty())
    }
}
pub(super) fn has_rotation(g: &BTreeMap<P, V>) -> bool {
    g.contains_key(&P::Rotate)
        || matches!(g.get(&P::Transform), Some(V::Transform(ops))
            if ops.iter().any(|op| matches!(op, Op::Rotate(_))))
}

pub(super) fn local_matrix(g: &BTreeMap<P, V>, size: Size<f32>, s: f32) -> Transform {
    let resolve =
        |v: &[MotionLength; 2]| [v[0].resolve(size.width) * s, v[1].resolve(size.height) * s];
    let mut m = Transform::identity();
    let translation = |v: &[MotionLength; 2]| {
        let [dx, dy] = resolve(v);
        Transform::from_translate(dx, dy)
    };
    if let Some(V::Position(v)) = g.get(&P::Translate) {
        m = translation(v)
    }
    if let Some(V::Scalar(r)) = g.get(&P::Rotate) {
        m = m.pre_concat(Transform::from_rotate(r.to_degrees()))
    }
    if let Some(V::Pair([a, b])) = g.get(&P::Scale) {
        m = m.pre_concat(Transform::from_scale(*a, *b))
    }
    if let Some(V::OffsetPath(path, t, rotate)) = g.get(&P::OffsetPath) {
        let ([a, b], r) = path.point(*t);
        m = m.pre_concat(Transform::from_translate(a * s, b * s));
        if *rotate {
            m = m.pre_concat(Transform::from_rotate(r.to_degrees()))
        }
    }
    if let Some(V::Transform(ops)) = g.get(&P::Transform) {
        for op in ops {
            m = m.pre_concat(match op {
                Op::Translate(v) | Op::Translate3d(v) => translation(v),
                Op::Scale([a, b]) => Transform::from_scale(*a, *b),
                Op::Rotate(r) => Transform::from_rotate(r.to_degrees()),
                Op::Matrix([a, b, c, d, e, f]) => {
                    Transform::from_row(*a, *b, *c, *d, *e * s, *f * s)
                }
            })
        }
    }
    m
}
pub(super) fn compose(
    m: Transform,
    g: &BTreeMap<P, V>,
    size: Size<f32>,
    s: f32,
    [x, y]: [f32; 2],
    base: Transform,
) -> Transform {
    let resolve =
        |v: &[MotionLength; 2]| [v[0].resolve(size.width) * s, v[1].resolve(size.height) * s];
    let [ox, oy] = if let Some(V::Position(v)) = g.get(&P::Origin) {
        resolve(v)
    } else {
        [size.width * s * 0.5, size.height * s * 0.5]
    };
    // A translation is independent of the pivot. Avoid rounding the
    // sampled distance twice on the way to and from the pivot.
    let out = if m.is_translate() {
        m
    } else {
        m.pre_translate(-x - ox, -y - oy)
            .post_translate(x + ox, y + oy)
    };
    if g.contains_key(&P::Transform) {
        out
    } else {
        out.pre_concat(base)
    }
}
impl MotionPath {
    fn point(&self, t: f32) -> ([f32; 2], f32) {
        type Pt = [f32; 2];
        type Curve = [Pt; 4];
        fn lerp(a: Pt, b: Pt, t: f32) -> Pt {
            core::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
        }
        fn split([a, b, c, d]: Curve, t: f32) -> (Curve, Curve) {
            let (e, f, g) = (lerp(a, b, t), lerp(b, c, t), lerp(c, d, t));
            let (h, i) = (lerp(e, f, t), lerp(f, g, t));
            let p = lerp(h, i, t);
            ([a, e, h, p], [p, i, g, d])
        }
        fn visit(curve: Curve, depth: u8, f: &mut dyn FnMut(Curve, f32) -> bool) -> bool {
            let [a, b, c, d] = curve;
            // Bound each control's deviation from a uniformly parameterized chord.
            // Chords measure distance only. Evaluate the original curve for position and tangent.
            if depth > 0
                && (0..2).any(|i| {
                    (b[i] - lerp(a, d, 1. / 3.)[i]).abs() > 0.5
                        || (c[i] - lerp(a, d, 2. / 3.)[i]).abs() > 0.5
                })
            {
                let (l, r) = split(curve, 0.5);
                return visit(l, depth - 1, f) || visit(r, depth - 1, f);
            }
            let length = (d[0] - a[0]).hypot(d[1] - a[1]);
            length > 0. && f(curve, length)
        }
        let walk = |f: &mut dyn FnMut(Curve, f32) -> bool| {
            let mut start = self.start;
            for &[a, b, c, d, x, y] in &self.cubics {
                if visit([start, [a, b], [c, d], [x, y]], 12, f) {
                    return;
                }
                start = [x, y];
            }
            if self.closed {
                visit(
                    [
                        start,
                        lerp(start, self.start, 1. / 3.),
                        lerp(start, self.start, 2. / 3.),
                        self.start,
                    ],
                    0,
                    f,
                );
            }
        };
        let mut total = 0f64;
        walk(&mut |_, len| {
            total += f64::from(len);
            false
        });
        let mut distance = total
            * f64::from(if self.closed {
                t.rem_euclid(1.)
            } else {
                t.clamp(0., 1.)
            });
        let mut result = (self.start, 0.);
        walk(&mut |curve, len| {
            let n = f64::from(len);
            if distance > n {
                distance -= n;
                let [a, _, _, d] = curve;
                result = (d, (d[1] - a[1]).atan2(d[0] - a[0]));
                return false;
            }
            let (l, r) = split(curve, (distance / n) as f32);
            let mut v = [r[1][0] - l[2][0], r[1][1] - l[2][1]];
            if v == [0.; 2] {
                v = [curve[3][0] - curve[0][0], curve[3][1] - curve[0][1]];
            }
            result = (l[3], v[1].atan2(v[0]));
            true
        });
        result
    }
}

impl Scene {
    /// Return an explicit underlying value, independent of the current animation.
    /// Absent transforms, auto sizes and unrepresentable styles have no typed value.
    pub fn motion_base(&self, h: Handle, p: MotionProperty) -> Option<MotionValue> {
        self.check(h).ok()?;
        let state = self.motions.nodes.get(&h);
        let g = BTreeMap::new();
        let captured;
        let base = if let Some(base) = state.and_then(|s| s.base.get(&p)) {
            base
        } else {
            captured = self.capture_motion(h, p, state.map_or(&g, |s| &s.geometry));
            &captured
        };
        match base {
            Base::Value(v) => Some(v.clone()),
            Base::Gradient(Some(GradientFill::Background(g))) => Some(V::Gradient(*g)),
            Base::Radii(r) if r.iter().all(|v| *v == r[0]) => Some(V::Scalar(r[0])),
            Base::Border(_, Some(c)) => Some(V::BorderColors(*c)),
            Base::Border(Some(i), None) => Some(V::Ink(*i)),
            Base::Shadows(list, one) => Some(V::Shadows(if list.is_empty() {
                one.as_slice().to_vec()
            } else {
                list.clone()
            })),
            Base::Layout(s) => {
                use taffy::Dimension;
                let d: Dimension = match p {
                    P::Width => s.size.width,
                    P::Height => s.size.height,
                    P::MaxHeight => s.max_size.height.into(),
                    P::Top => s.inset.top.into(),
                    P::Bottom => s.inset.bottom.into(),
                    P::Left => s.inset.left.into(),
                    P::Right => s.inset.right.into(),
                    P::ColumnGap => s.gap.width.into(),
                    P::RowGap => s.gap.height.into(),
                    P::Margin
                        if s.margin.left == s.margin.top
                            && s.margin.left == s.margin.right
                            && s.margin.left == s.margin.bottom =>
                    {
                        s.margin.left.into()
                    }
                    P::Padding
                        if s.padding.left == s.padding.top
                            && s.padding.left == s.padding.right
                            && s.padding.left == s.padding.bottom =>
                    {
                        s.padding.left.into()
                    }
                    P::MarginTop => s.margin.top.into(),
                    P::MarginBottom => s.margin.bottom.into(),
                    P::MarginLeft => s.margin.left.into(),
                    P::MarginRight => s.margin.right.into(),
                    P::PaddingTop => s.padding.top.into(),
                    P::PaddingBottom => s.padding.bottom.into(),
                    P::PaddingLeft => s.padding.left.into(),
                    P::PaddingRight => s.padding.right.into(),
                    _ => return None,
                };
                if d.tag() == Dimension::length(0.).tag() {
                    Some(V::Length(MotionLength::px(d.value())))
                } else if d.tag() == Dimension::percent(0.).tag() {
                    Some(V::Length(MotionLength::fraction(d.value())))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
    /// Remove a transform channel's underlying value without interrupting active tracks.
    pub fn clear_motion_transform(&mut self, h: Handle, p: MotionProperty) -> Result<(), Error> {
        self.check(h)?;
        if !geom(p) {
            return Err(Error::Invalid);
        }
        if let Some(s) = self.motions.nodes.get_mut(&h) {
            if let Some(base) = s.base.get_mut(&p) {
                *base = Base::Absent;
            } else if s.geometry.remove(&p).is_some() {
                if s.geometry.is_empty() && s.active.is_empty() {
                    self.motions.nodes.remove(&h);
                }
                self.invalidate_style(h);
            }
        }
        Ok(())
    }
}
