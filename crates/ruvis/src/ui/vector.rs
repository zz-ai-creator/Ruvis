//! Immutable geometry shared by the software renderer, input and GPU.
use super::primitives::Geometry;
use super::*;
use resvg::tiny_skia::{self as sk, FillRule, Path, PathBuilder, PathSegment, Point};

/// A line, polyline, ellipse or general path in node-local logical coordinates.
///
/// Give the node an explicit layout size. Coordinates start at the top left,
/// without automatic stretching. Geometry outside the node is clipped.
/// Clone to share geometry and replace with [Change::Visual] to edit.
///
/// ```
/// use ruvis::ui::{Ink, Vector, Visual};
/// let line = Vector::line([2., 8.], [62., 8.], 4., Ink::Accent).unwrap();
/// assert!(line.contains([32., 8.]));
/// assert!(!line.contains([32., 12.]));
/// let visual = Visual::Vector(line);
/// ```
#[derive(Clone)]
pub struct Vector(pub(super) Arc<Geometry>);

impl PartialEq for Vector {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

pub(super) struct Shape {
    pub circle: Option<([f32; 2], f32)>,
    pub raster: Option<primitives::analytic::Raster>,
    #[allow(dead_code)]
    pub id: u64,
    pub(super) path: Path,
    pub(super) horizontal: Vec<[f32; 4]>,
    pub ink: Ink,
    pub rule: FillRule,
    pub edges: Vec<[f32; 4]>,
}
impl Vector {
    /// A straight segment with butt ends. Width is in logical pixels.
    pub fn line(from: [f32; 2], to: [f32; 2], width: f32, ink: Ink) -> Result<Self, Error> {
        Self::polyline(&[from, to], width, ink)
    }
    /// Connected straight segments with miter joins.
    pub fn polyline(points: &[[f32; 2]], width: f32, ink: Ink) -> Result<Self, Error> {
        if !(2..=4096).contains(&points.len()) {
            return Err(Error::Invalid);
        }
        let mut p = PathBuilder::new();
        p.move_to(points[0][0], points[0][1]);
        for &[x, y] in &points[1..] {
            p.line_to(x, y)
        }
        Self::path(
            p.finish().ok_or(Error::Invalid)?,
            None,
            Some((
                ink,
                sk::Stroke {
                    width,
                    ..Default::default()
                },
            )),
        )
    }
    /// Ellipse inscribed in a rectangle given as [left, top, width, height].
    pub fn ellipse(
        bounds: [f32; 4],
        fill: Option<Ink>,
        stroke: Option<(Ink, sk::Stroke)>,
    ) -> Result<Self, Error> {
        let [x, y, w, h] = bounds;
        let oval = sk::Rect::from_xywh(x, y, w, h).ok_or(Error::Invalid)?;
        let mut vector = Self::path(
            PathBuilder::from_oval(oval).ok_or(Error::Invalid)?,
            fill.map(|i| (i, FillRule::Winding)),
            stroke,
        )?;
        if fill.is_some()
            && w == h
            && let Geometry::Path(shapes) = Arc::get_mut(&mut vector.0).unwrap()
        {
            shapes[0].circle = Some(([x + w * 0.5, y + h * 0.5], w * 0.5));
        }
        Ok(vector)
    }
    /// Fill first, then stroke. Open contours close for filling only.
    /// Supports solid and dashed strokes with configurable joins and caps.
    /// Missing paint, nonpositive widths, more than 4096 input verbs or more
    /// than 4096 nonhorizontal edges per paint return [Error::Invalid].
    pub fn path(
        path: Path,
        fill: Option<(Ink, FillRule)>,
        stroke: Option<(Ink, sk::Stroke)>,
    ) -> Result<Self, Error> {
        if path.len() > 4096
            || path
                .points()
                .iter()
                .any(|p| !(p.x.abs() <= 1e6 && p.y.abs() <= 1e6))
        {
            return Err(Error::Invalid);
        }
        let mut shapes = Vec::new();
        if let Some((ink, rule)) = fill {
            shapes.push(Shape::new(path.clone(), ink, rule)?);
        }
        if let Some((ink, style)) = stroke {
            if !(style.width > 0. && style.width <= 1e6 && style.miter_limit.is_finite()) {
                return Err(Error::Invalid);
            }
            let outline = primitives::stroke_path(path, &style, 4.).ok_or(Error::Invalid)?;
            shapes.push(Shape::new(outline, ink, FillRule::Winding)?);
        }
        if shapes.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(Self(Arc::new(Geometry::Path(shapes))))
    }
    pub(super) fn shapes(&self) -> &[Shape] {
        match self.0.as_ref() {
            Geometry::Path(shapes) => shapes,
            Geometry::Mixed(_) | Geometry::Packet(_) | Geometry::Canvas(_) => &[],
        }
    }
    pub(super) fn paint(&self, layer: &mut Pixmap, scale: f32, accent: u32) {
        if let Geometry::Mixed(parts) = self.0.as_ref() {
            use primitives::Segment;
            for part in parts {
                match part {
                    Segment::Paths(v, alpha, [x, y, w, h], local, scissor) => {
                        // Keep the same raster origin as full-tile software isolation.
                        let mut isolated = Pixmap::new(*w as u32, *h as u32).unwrap();
                        if let Geometry::Packet(packet) = v.0.as_ref() {
                            for (part, _) in &packet.0 {
                                part.paint_at(&mut isolated, *local, accent);
                            }
                        }
                        if let Some(area) = scissor {
                            let [l, t, r, b] = area.edges();
                            for (i, px) in isolated
                                .data_mut()
                                .as_chunks_mut::<4>()
                                .0
                                .iter_mut()
                                .enumerate()
                            {
                                let col = *x + (i as i32 % w);
                                let row = *y + (i as i32 / w);
                                if col < l || col >= r || row < t || row >= b {
                                    px.fill(0);
                                }
                            }
                        }
                        layer.draw_pixmap(
                            *x,
                            *y,
                            isolated.as_ref(),
                            &sk::PixmapPaint {
                                opacity: *alpha,
                                ..Default::default()
                            },
                            Matrix::identity(),
                            None,
                        );
                    }
                    Segment::Layer(r, x, y, alpha) => layer.draw_pixmap(
                        *x,
                        *y,
                        r.pixels.as_ref(),
                        &sk::PixmapPaint {
                            opacity: *alpha,
                            ..Default::default()
                        },
                        Matrix::identity(),
                        None,
                    ),
                }
            }
            return;
        }
        if let Geometry::Canvas(program) = self.0.as_ref() {
            program.paint(layer);
            return;
        }
        self.paint_at(layer, Matrix::from_scale(scale, scale), accent)
    }
    /// Test the painted shape at a local logical point, before scene clipping.
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        self.shapes().iter().any(|s| {
            if paint::alpha(s.ink) == 0 {
                return false;
            }
            let mut winding = 0i32;
            for &[l, t, r, b] in &s.edges {
                if (t > y) != (b > y) && x < l + (y - t) * (r - l) / (b - t) {
                    winding += if b > t { 1 } else { -1 }
                }
            }
            match s.rule {
                FillRule::Winding => winding != 0,
                FillRule::EvenOdd => winding % 2 != 0,
            }
        })
    }
}

impl Shape {
    pub(super) fn screen_bounds(&self, n: &Node, scale: f32, placement: Matrix) -> Option<Rect> {
        let [l, t, _, _] = n.local?.edges();
        let b = self.path.bounds().transform(placement)?;
        let x = l as f32 + n.shift_phase();
        let y = t as f32;
        // Analytic coverage extends half a device pixel past the contour.
        // Include it before rounding damage and submission bounds outwards.
        let fringe = if self
            .device_boundary(placement.post_scale(scale, scale))
            .is_some()
        {
            0.5
        } else if self
            .path
            .clone()
            .transform(placement.post_scale(scale, scale))
            .and_then(|path| super::primitives::strips::strips(&path, self.rule))
            .is_some()
        {
            super::primitives::strips::FRINGE
        } else {
            0.
        };
        let bounds = Rect::new(
            (x + b.left() * scale - fringe).floor() as i32,
            (y + b.top() * scale - fringe).floor() as i32,
            (x + b.right() * scale + fringe).ceil() as i32,
            (y + b.bottom() * scale + fringe).ceil() as i32,
        )?;
        composition::mapped(n.world, bounds)
    }

    fn new(path: Path, ink: Ink, rule: FillRule) -> Result<Self, Error> {
        let mut edges = flattened(&path)?;
        // Horizontal spans are needed for boundary distances but never cross a winding ray.
        let horizontal = edges.iter().copied().filter(|e| e[1] == e[3]).collect();
        edges.retain(|e| e[1] != e[3]);
        if edges.len() > 4096 {
            return Err(Error::Invalid);
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            circle: None,
            raster: None,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            path,
            ink,
            rule,
            edges,
            horizontal,
        })
    }
}
fn edge(out: &mut Vec<[f32; 4]>, a: Point, b: Point) -> Result<(), Error> {
    if a != b {
        if out.len() >= 8192 {
            return Err(Error::Invalid);
        }
        out.push([a.x, a.y, b.x, b.y]);
    }
    Ok(())
}
// Bound the chord error by the distance of each control to the linear
// parameterization. This also handles loops with coincident endpoints.
pub(super) fn flatten(
    out: &mut Vec<[f32; 4]>,
    [a, b, c, d]: [Point; 4],
    depth: u8,
) -> Result<(), Error> {
    let flat = |u: Point, v: Point, p: Point| {
        (2. * u.x + v.x - 3. * p.x)
            .abs()
            .max((2. * u.y + v.y - 3. * p.y).abs())
            <= 3. / 32.
    };
    if flat(a, d, b) && flat(d, a, c) {
        return edge(out, a, d);
    }
    if depth == 16 {
        return Err(Error::Invalid);
    }
    let mid = |p: Point, q: Point| Point::from_xy((p.x + q.x) * 0.5, (p.y + q.y) * 0.5);
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (l, r) = (mid(ab, bc), mid(bc, cd));
    let m = mid(l, r);
    flatten(out, [a, ab, l, m], depth + 1)?;
    flatten(out, [m, r, cd, d], depth + 1)
}

pub(super) fn flattened(path: &Path) -> Result<Vec<[f32; 4]>, Error> {
    let mut edges = Vec::new();
    let mut start = Point::from_xy(0., 0.);
    let mut prev = start;
    for segment in path.segments() {
        use PathSegment::*;
        match segment {
            MoveTo(p) => {
                edge(&mut edges, prev, start)?;
                start = p;
                prev = p;
            }
            Close => {
                edge(&mut edges, prev, start)?;
                prev = start;
            }
            LineTo(p) => {
                edge(&mut edges, prev, p)?;
                prev = p;
            }
            QuadTo(q, p) => {
                let control =
                    |a: Point| Point::from_xy((a.x + 2. * q.x) / 3., (a.y + 2. * q.y) / 3.);
                flatten(&mut edges, [prev, control(prev), control(p), p], 0)?;
                prev = p;
            }
            CubicTo(a, b, p) => {
                flatten(&mut edges, [prev, a, b, p], 0)?;
                prev = p;
            }
        }
    }
    edge(&mut edges, prev, start)?;

    Ok(edges)
}
