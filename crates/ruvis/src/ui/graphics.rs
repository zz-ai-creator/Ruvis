//! Public path vocabulary and owned memory for Skia surfaces.
//! Path data stays in SkPath from construction through replay.
use skia_safe as sk;
use std::vec::Vec;
pub(super) mod clipped;

macro_rules! options {
    ($kind:ident, $doc:literal, $($name:ident),+) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        pub enum $kind { $(#[doc = stringify!($name)] $name),+ }
    };
}
options!(
    BlendMode,
    "Porter-Duff and artistic blending operations.",
    Clear,
    Source,
    Destination,
    SourceOver,
    DestinationOver,
    SourceIn,
    DestinationIn,
    SourceOut,
    DestinationOut,
    SourceAtop,
    DestinationAtop,
    Xor,
    Plus,
    Modulate,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Multiply,
    Hue,
    Saturation,
    Color,
    Luminosity
);
options!(
    LineCap,
    "Endpoint shape for open contours.",
    Butt,
    Round,
    Square
);
options!(
    LineJoin,
    "Shape at a stroke corner.",
    Miter,
    MiterClip,
    Bevel,
    Round
);
options!(FillRule, "Contour interior test.", Winding, EvenOdd);
options!(
    SpreadMode,
    "Sampling outside gradient endpoints.",
    Pad,
    Reflect,
    Repeat
);

/// Straight RGBA in the unit interval.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color(pub(super) sk::Color4f);
impl Color {
    /// Opaque black.
    pub const BLACK: Self = Self(sk::Color4f::new(0., 0., 0., 1.));
    /// Opaque white.
    pub const WHITE: Self = Self(sk::Color4f::new(1., 1., 1., 1.));
    /// Unassociated sRGB samples.
    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(sk::Color4f::from(sk::Color::from_argb(a, r, g, b)))
    }
    /// Validate normalized unassociated channels.
    pub fn from_rgba(r: f32, g: f32, b: f32, a: f32) -> Option<Self> {
        [r, g, b, a]
            .iter()
            .all(|v| (0.0..=1.).contains(v))
            .then(|| Self(sk::Color4f::new(r, g, b, a)))
    }
    /// Red component.
    pub fn red(self) -> f32 {
        self.0.r
    }
    /// Green component.
    pub fn green(self) -> f32 {
        self.0.g
    }
    /// Blue component.
    pub fn blue(self) -> f32 {
        self.0.b
    }
    /// Opacity.
    pub fn alpha(self) -> f32 {
        self.0.a
    }
}

/// Local path coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    /// Horizontal coordinate.
    pub x: f32,
    /// Vertical coordinate.
    pub y: f32,
}
impl Point {
    /// Construct a coordinate pair.
    pub const fn from_xy(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}
impl From<sk::Point> for Point {
    fn from(p: sk::Point) -> Self {
        Self { x: p.x, y: p.y }
    }
}

/// Affine transform in column-vector order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Horizontal scale.
    pub sx: f32,
    /// Vertical skew.
    pub ky: f32,
    /// Horizontal skew.
    pub kx: f32,
    /// Vertical scale.
    pub sy: f32,
    /// Horizontal translation.
    pub tx: f32,
    /// Vertical translation.
    pub ty: f32,
}
impl Default for Transform {
    fn default() -> Self {
        Self::identity()
    }
}
/// Canvas order [a, b, c, d, e, f] maps (x,y) to (ax+cy+e,bx+dy+f).
impl From<[f32; 6]> for Transform {
    fn from([a, b, c, d, e, f]: [f32; 6]) -> Self {
        Self::from_row(a, b, c, d, e, f)
    }
}
impl From<Transform> for [f32; 6] {
    fn from(m: Transform) -> Self {
        [m.sx, m.ky, m.kx, m.sy, m.tx, m.ty]
    }
}
impl From<sk::Matrix> for Transform {
    fn from(m: sk::Matrix) -> Self {
        Self::from_row(
            m.scale_x(),
            m.skew_y(),
            m.skew_x(),
            m.scale_y(),
            m.translate_x(),
            m.translate_y(),
        )
    }
}
impl Transform {
    /// Six affine coefficients in canvas order.
    pub const fn from_row(sx: f32, ky: f32, kx: f32, sy: f32, tx: f32, ty: f32) -> Self {
        Self {
            sx,
            ky,
            kx,
            sy,
            tx,
            ty,
        }
    }
    /// Unit matrix.
    pub const fn identity() -> Self {
        Self::from_scale(1., 1.)
    }
    /// Nonuniform scale.
    pub const fn from_scale(x: f32, y: f32) -> Self {
        Self::from_row(x, 0., 0., y, 0., 0.)
    }
    /// Translation.
    pub const fn from_translate(x: f32, y: f32) -> Self {
        Self::from_row(1., 0., 0., 1., x, y)
    }
    /// Clockwise rotation in degrees in a y-down coordinate system.
    pub fn from_rotate(angle: f32) -> Self {
        sk::Matrix::rotate_deg(angle).into()
    }
    /// True when all six coefficients are finite.
    pub fn is_finite(self) -> bool {
        [self.sx, self.sy, self.kx, self.ky, self.tx, self.ty]
            .into_iter()
            .all(f32::is_finite)
    }
    /// No translation, scale or rotation.
    pub fn is_identity(self) -> bool {
        self == Self::identity()
    }
    /// A nonzero translation without scale or rotation.
    pub fn is_translate(self) -> bool {
        self.sx == 1.
            && self.sy == 1.
            && self.kx == 0.
            && self.ky == 0.
            && (self.tx != 0. || self.ty != 0.)
    }
    fn native(self) -> sk::Matrix {
        super::skia_cpu::matrix(self)
    }
    /// Inverse when nonsingular.
    pub fn invert(self) -> Option<Self> {
        self.native().invert().map(Into::into)
    }
    /// Apply rhs before this transform.
    pub fn pre_concat(self, rhs: Self) -> Self {
        sk::Matrix::concat(&self.native(), &rhs.native()).into()
    }
    /// Translate in local space.
    pub fn pre_translate(self, x: f32, y: f32) -> Self {
        self.pre_concat(Self::from_translate(x, y))
    }
    /// Translate in destination space.
    pub fn post_translate(self, x: f32, y: f32) -> Self {
        Self::from_translate(x, y).pre_concat(self)
    }
    /// Scale in local space.
    pub fn pre_scale(self, x: f32, y: f32) -> Self {
        self.pre_concat(Self::from_scale(x, y))
    }
    /// Scale in destination space.
    pub fn post_scale(self, x: f32, y: f32) -> Self {
        Self::from_scale(x, y).pre_concat(self)
    }
    /// Axis-aligned physical or logical edges. Keep zero extents for edge contact.
    pub(super) fn map_bounds(self, [l, t, r, b]: [f32; 4]) -> [f32; 4] {
        let (rect, _) = self.native().map_rect(sk::Rect::new(l, t, r, b));
        [rect.left, rect.top, rect.right, rect.bottom]
    }
    /// Transform a point in place.
    pub fn map_point(self, p: &mut Point) {
        *p = self.native().map_point((p.x, p.y)).into()
    }
    /// Transform a slice in place.
    pub fn map_points(self, points: &mut [Point]) {
        let m = self.native();
        for p in points {
            *p = m.map_point((p.x, p.y)).into()
        }
    }
}

/// Finite, ordered path bounds. Zero extents are valid for lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect(sk::Rect);
impl Rect {
    /// Construct from edges.
    pub fn from_ltrb(l: f32, t: f32, r: f32, b: f32) -> Option<Self> {
        let rect = sk::Rect::new(l, t, r, b);
        (rect.is_finite()
            && l <= r
            && t <= b
            && rect.width().is_finite()
            && rect.height().is_finite())
        .then_some(Self(rect))
    }
    /// Construct from the top left corner and extents.
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Option<Self> {
        Self::from_ltrb(x, y, x + w, y + h)
    }
    /// Left edge.
    pub fn left(self) -> f32 {
        self.0.left
    }
    /// Top edge.
    pub fn top(self) -> f32 {
        self.0.top
    }
    /// Right edge.
    pub fn right(self) -> f32 {
        self.0.right
    }
    /// Bottom edge.
    pub fn bottom(self) -> f32 {
        self.0.bottom
    }
    /// Horizontal extent.
    pub fn width(self) -> f32 {
        self.0.width()
    }
    /// Vertical extent.
    pub fn height(self) -> f32 {
        self.0.height()
    }
    /// Bounds after mapping.
    pub fn transform(self, m: Transform) -> Option<Self> {
        let (r, _) = m.native().map_rect(self.0);
        Self::from_ltrb(r.left, r.top, r.right, r.bottom)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum PathSegment {
    MoveTo(Point),
    LineTo(Point),
    QuadTo(Point, Point),
    CubicTo(Point, Point, Point),
    Close,
}
/// Immutable Skia geometry, shared across recordings and queries.
#[derive(Debug)]
pub struct Path(std::sync::Mutex<sk::Path>);
impl Clone for Path {
    fn clone(&self) -> Self {
        Self::new(self.native())
    }
}
impl PartialEq for Path {
    fn eq(&self, other: &Self) -> bool {
        if core::ptr::eq(self, other) {
            return true;
        }
        self.native() == other.native()
    }
}
impl Path {
    // SkPath lazily computes derived properties. rust-skia marks its handle
    // Send but not Sync. Guard only native access, never a client callback.
    fn new(path: sk::Path) -> Self {
        Self(std::sync::Mutex::new(path))
    }
    fn handle(&self) -> std::sync::MutexGuard<'_, sk::Path> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    // Skia clones share the immutable verb/coordinate storage. Never lend
    // the lock to iterators, which can query bounds on the same path.
    pub(super) fn native(&self) -> sk::Path {
        self.handle().clone()
    }
    fn checked(path: sk::Path) -> Option<Self> {
        if !path.is_finite() || path.count_verbs() < 2 {
            return None;
        }
        let r = path.bounds();
        Rect::from_ltrb(r.left, r.top, r.right, r.bottom)?;
        Some(Self::new(path))
    }
    /// Number of path verbs.
    pub fn len(&self) -> usize {
        self.handle().count_verbs()
    }
    /// Whether there is no geometry.
    pub fn is_empty(&self) -> bool {
        self.handle().is_empty()
    }
    /// Bounds including control points.
    pub fn bounds(&self) -> Rect {
        Rect(*self.handle().bounds())
    }
    /// Bounds of the actual curves.
    pub fn compute_tight_bounds(&self) -> Option<Rect> {
        let r = self.handle().compute_tight_bounds();
        Rect::from_ltrb(r.left, r.top, r.right, r.bottom)
    }
    /// Map the path, rejecting overflow.
    pub fn transform(self, m: Transform) -> Option<Self> {
        if !m.is_finite() {
            return None;
        }
        let p = self.handle().with_transform(&m.native());
        Self::checked(p)
    }
    pub(super) fn segments(path: &sk::Path) -> impl Iterator<Item = PathSegment> + '_ {
        use PathSegment::*;
        use sk::PathVerb as V;
        path.iter().map(|s| match (s.verb(), s.points()) {
            (V::Move, [p]) => MoveTo((*p).into()),
            (V::Line, [_, p]) => LineTo((*p).into()),
            (V::Quad, [_, p, q]) => QuadTo((*p).into(), (*q).into()),
            (V::Cubic, [_, p, q, r]) => CubicTo((*p).into(), (*q).into(), (*r).into()),
            (V::Close, _) => Close,
            _ => unreachable!("conics are converted at the path boundary"),
        })
    }
}

/// Construct immutable paths with SkPathBuilder.
#[derive(Clone, Default, Debug)]
pub struct PathBuilder(sk::PathBuilder);
impl PathBuilder {
    /// Empty geometry.
    pub fn new() -> Self {
        Self(sk::PathBuilder::new())
    }
    /// Number of retained Skia verbs, including the initial move and close.
    /// Query this before appending a command to enforce a path budget.
    pub fn len(&self) -> usize {
        self.0.verbs().len()
    }
    /// A single move already supplies a current point, even though it cannot be filled.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Closed rectangle.
    pub fn from_rect(rect: Rect) -> Path {
        let mut b = Self::new();
        b.0.add_rect(rect.0, None, None);
        Path::new(b.0.detach())
    }
    /// Closed circle of positive radius.
    pub fn from_circle(x: f32, y: f32, r: f32) -> Option<Path> {
        Self::from_oval(Rect::from_xywh(x - r, y - r, 2. * r, 2. * r)?)
    }
    /// Closed ellipse.
    pub fn from_oval(rect: Rect) -> Option<Path> {
        if rect.width() <= 0. || rect.height() <= 0. {
            return None;
        }
        let oval = sk::PathBuilder::new()
            .add_oval(rect.0, None, Some(1))
            .detach();
        super::skia_cpu::quadratic_path(&oval, None)
    }
    /// Start a contour.
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x, y));
    }
    /// Append a line.
    pub fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x, y));
    }
    /// Append a quadratic segment.
    pub fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.0.quad_to((x, y), (a, b));
    }
    /// Append a cubic segment.
    pub fn cubic_to(&mut self, x: f32, y: f32, a: f32, b: f32, u: f32, v: f32) {
        self.0.cubic_to((x, y), (a, b), (u, v));
    }
    /// Close this contour.
    pub fn close(&mut self) {
        self.0.close();
    }
    /// Append another path.
    pub fn push_path(&mut self, path: &Path) {
        self.0.add_path(&path.native(), None);
    }
    pub(super) fn extend_path(&mut self, path: &Path) {
        self.0
            .add_path(&path.native(), sk::path::AddPathMode::Extend);
    }
    /// Append a circular contour.
    pub fn push_circle(&mut self, x: f32, y: f32, r: f32) {
        if let Some(p) = Self::from_circle(x, y, r) {
            self.push_path(&p)
        }
    }
    /// Reuse the builder.
    pub fn clear(&mut self) {
        self.0.reset();
    }
    /// Reject invalid or move-only paths.
    pub fn finish(mut self) -> Option<Path> {
        let p = self.0.detach();
        Path::checked(p)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct IntSize(u32, u32);
impl IntSize {
    pub(super) fn from_wh(w: u32, h: u32) -> Option<Self> {
        (w > 0 && h > 0 && w <= i32::MAX as u32 && h <= i32::MAX as u32).then_some(Self(w, h))
    }
    fn bytes(self) -> Option<usize> {
        (self.0 as usize)
            .checked_mul(self.1 as usize)?
            .checked_mul(4)
    }
}

/// Storage owned by Ruvis, borrowed by Skia for a paint pass.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pixmap {
    size: IntSize,
    data: Vec<u8>,
}
impl Pixmap {
    pub(super) fn new(w: u32, h: u32) -> Option<Self> {
        let size = IntSize::from_wh(w, h)?;
        let mut data = Vec::new();
        let n = size.bytes()?;
        data.try_reserve_exact(n).ok()?;
        data.resize(n, 0);
        Some(Self { size, data })
    }
    pub(super) fn from_vec(data: Vec<u8>, size: IntSize) -> Option<Self> {
        (data.len() == size.bytes()?).then_some(Self { size, data })
    }
    pub(super) fn width(&self) -> u32 {
        self.size.0
    }
    pub(super) fn height(&self) -> u32 {
        self.size.1
    }
    pub(super) fn data(&self) -> &[u8] {
        &self.data
    }
    pub(super) fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }
    #[cfg(test)]
    pub(super) fn pixels(&self) -> Vec<sk::Color> {
        self.data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, a]| sk::Color::from_argb(a, r, g, b))
            .collect()
    }
    #[cfg(test)]
    pub(super) fn pixel(&self, x: u32, y: u32) -> Option<sk::Color> {
        if x >= self.width() || y >= self.height() {
            return None;
        }
        let &[r, g, b, a] = &self.data.as_chunks::<4>().0[(y * self.width() + x) as usize];
        Some(sk::Color::from_argb(a, r, g, b))
    }
    #[cfg(test)]
    pub(super) fn fill(&mut self, color: Color) {
        assert!(super::skia_cpu::on_pixmap(self, |canvas| {
            canvas.clear(color.0);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skia_bounds_match_transformed_corners_including_edge_contact() {
        for m in [
            Transform::identity(),
            Transform::from_scale(-1.25, 0.),
            Transform::from_translate(0.25, -1.75),
            Transform::from_rotate(90.),
            Transform::from_rotate(-31.75),
            Transform::from_row(-1.25, 0.4, -0.6, 2., 3.25, -4.),
        ] {
            for [l, t, r, b] in [
                [-17., 1., 250., 138.],
                [0.125, -9.25, 0.125, 0.5],
                [10., 7., 18., 7.],
                [1.5, 0., 1.5, 0.],
            ] {
                for scale in [1., 1.25, 1.5, 2.] {
                    let [l, t, r, b] = [l, t, r, b].map(|v| v * scale);
                    let points = [(l, t), (r, t), (r, b), (l, b)].map(|(x, y)| {
                        let mut p = Point::from_xy(x, y);
                        m.map_point(&mut p);
                        p
                    });
                    let first = points[0];
                    let expected = points
                        .iter()
                        .fold([first.x, first.y, first.x, first.y], |[x, y, u, v], p| {
                            [x.min(p.x), y.min(p.y), u.max(p.x), v.max(p.y)]
                        });
                    assert_eq!(m.map_bounds([l, t, r, b]), expected, "{m:?}");
                }
            }
        }
    }

    #[test]
    fn reusable_paths_and_compositing_predicates() {
        fn shared<T: Send + Sync>() {}
        shared::<Path>();
        shared::<super::super::Vector>();
        assert!(!Transform::identity().is_translate());
        assert!(Transform::from_translate(0.125, 0.).is_translate());
        let p = PathBuilder::from_circle(0., 0., 70.).unwrap();
        let read = || {
            assert_eq!(p.len(), 34);
            assert_eq!(p.bounds(), Rect::from_xywh(-70., -70., 140., 140.).unwrap());
            assert_eq!(p.clone(), p);
            let native = p.native();
            assert_eq!(Path::segments(&native).count(), p.len());
        };
        std::thread::scope(|scope| {
            scope.spawn(read);
            read();
        });
    }
    #[test]
    fn rejects_infinite_span_between_finite_endpoints() {
        let mut path = PathBuilder::new();
        path.move_to(-f32::MAX, 1.);
        path.line_to(f32::MAX, 1.);
        assert!(path.finish().is_none());
        let p = PathBuilder::from_rect(Rect::from_xywh(-1., -1., 2., 2.).unwrap());
        assert!(p.transform(Transform::from_scale(f32::MAX, 1.)).is_none());
    }
}
