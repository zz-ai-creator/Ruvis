use super::*;
use crate::ui::graphics::{FillRule, Path, PathBuilder};
use skia_safe as sk;
use std::collections::BTreeMap;

/// Polygon set operation for [Region::combine].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverlayRule {
    /// The first region alone.
    Subject,
    /// The second region alone.
    Clip,
    /// Points covered by both regions.
    Intersect,
    /// Points covered by either region.
    Union,
    /// The first region minus the second.
    Difference,
    /// The second region minus the first.
    InverseDifference,
    /// Points covered by exactly one region.
    Xor,
}

impl std::fmt::Display for OverlayRule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

/// Closed linear contours, including holes. Coordinates are in drawing units.
#[derive(Clone, Default)]
pub struct Region(Vec<Vec<[f32; 2]>>);
impl Region {
    /// Resolve crossings and normalize contour winding with even-odd fill.
    pub fn new(paths: Vec<Vec<[f32; 2]>>) -> Result<Self, Error> {
        if paths
            .iter()
            .any(|p| p.len() < 3 || p.iter().flatten().any(|x| !(-1e6..=1e6).contains(x)))
        {
            return Err(Error::Invalid);
        }
        let mut path = Self(paths).skia_path();
        path.set_fill_type(sk::PathFillType::EvenOdd);
        Self::resolved(path.simplify())
    }
    pub(super) fn skia_path(&self) -> sk::Path {
        let mut builder = sk::PathBuilder::new();
        for c in &self.0 {
            builder.move_to((c[0][0], c[0][1]));
            for &[x, y] in &c[1..] {
                builder.line_to((x, y));
            }
            builder.close();
        }
        builder.detach()
    }
    // Only call after simplify or a Boolean op. Winding conversion assumes
    // there are no crossings. Keep holes oppositely wound for nonzero fills.
    fn resolved(result: Option<sk::Path>) -> Result<Self, Error> {
        let path = result.ok_or(Error::Invalid)?;
        if !path.is_finite() || path.is_inverse_fill_type() {
            return Err(Error::Invalid);
        }
        if path.is_empty() {
            return Ok(Self::default());
        }
        let path = path.as_winding().ok_or(Error::Invalid)?;
        let mut contours = Vec::new();
        let mut points = Vec::new();
        for segment in path.iter() {
            use sk::PathVerb as V;
            match (segment.verb(), segment.points()) {
                (V::Move, [p]) if points.is_empty() => points.push([p.x, p.y]),
                (V::Line, [_, p]) => points.push([p.x, p.y]),
                (V::Close, _) => {
                    points.dedup();
                    if points.first() == points.last() {
                        points.pop();
                    }
                    if points.len() >= 3 {
                        contours.push(std::mem::take(&mut points));
                    } else {
                        points.clear();
                    }
                }
                // Linear inputs and bevel joins must never produce curves.
                _ => return Err(Error::Invalid),
            }
        }
        if !points.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(Self(contours))
    }
    /// Read the normalized contours.
    pub fn contours(&self) -> &[Vec<[f32; 2]>] {
        &self.0
    }
    /// Operate in vector space. An empty intersection succeeds. An
    /// unresolved path operation returns [Error::Invalid].
    pub fn combine(&self, other: &Self, op: OverlayRule) -> Result<Self, Error> {
        let op = match op {
            OverlayRule::Subject => return Ok(self.clone()),
            OverlayRule::Clip => return Ok(other.clone()),
            OverlayRule::Intersect => sk::PathOp::Intersect,
            OverlayRule::Union => sk::PathOp::Union,
            OverlayRule::Difference => sk::PathOp::Difference,
            OverlayRule::InverseDifference => sk::PathOp::ReverseDifference,
            OverlayRule::Xor => sk::PathOp::XOR,
        };
        Self::resolved(self.skia_path().op(&other.skia_path(), op))
    }
    /// Positive values expand and negative values erode. Corners are beveled.
    pub fn offset(&self, distance: f32) -> Result<Self, Error> {
        if !(-1e6..=1e6).contains(&distance) {
            return Err(Error::Invalid);
        }
        if self.0.is_empty() || distance == 0. {
            return Ok(self.clone());
        }
        // Stroke the resolved boundaries once, including all holes. A
        // nonzero fill keeps overlapping strips covered where edges meet.
        let path = self.skia_path();
        let mut paint = sk::Paint::default();
        paint
            .set_style(sk::PaintStyle::Stroke)
            .set_stroke_join(sk::PaintJoin::Bevel)
            .set_stroke_width(2. * distance.abs());
        let mut border = sk::PathBuilder::new();
        if !sk::path_utils::fill_path_with_paint(&path, &paint, &mut border, None, None) {
            return Err(Error::Invalid);
        }
        let op = if distance > 0. {
            sk::PathOp::Union
        } else {
            sk::PathOp::Difference
        };
        Self::resolved(path.op(&border.detach(), op))
    }
    /// Shared path for canvas, vector and clip operations.
    pub fn path(&self) -> Option<Path> {
        let mut b = PathBuilder::new();
        for c in &self.0 {
            b.move_to(c[0][0], c[0][1]);
            for [x, y] in &c[1..] {
                b.line_to(*x, *y)
            }
            b.close();
        }
        b.finish()
    }
}
/// One pen sample in logical units with normalized pressure and tilt in degrees.
#[derive(Clone, Copy)]
pub struct PenSample {
    /// Tip center.
    pub point: [f32; 2],
    /// Pressure between zero and one.
    pub pressure: f32,
    /// Horizontal and vertical tilt.
    pub tilt: [f32; 2],
}
/// Smooth centers and construct a variable-width ribbon with rounded joins.
pub fn pen_path(samples: &[PenSample], diameter: f32, smoothing: f32) -> Result<Path, Error> {
    if samples.is_empty()
        || !(0.0..1.).contains(&smoothing)
        || !(diameter > 0. && diameter <= 65536.)
    {
        return Err(Error::Invalid);
    }
    let mut b = PathBuilder::new();
    let mut prev: Option<(f32, f32, f32)> = None;
    for s in samples {
        if !s.point.iter().all(|x| x.abs() <= 1e6)
            || !s.tilt.iter().all(|x| x.abs() <= 90.)
            || !(0.0..=1.).contains(&s.pressure)
        {
            return Err(Error::Invalid);
        }
        let [mut x, mut y] = s.point;
        let r = diameter * 0.5 * s.pressure * (1. + s.tilt[0].hypot(s.tilt[1]) / 180.);
        if let Some((u, v, w)) = prev {
            x += (u - x) * smoothing;
            y += (v - y) * smoothing;
            let (dx, dy) = (x - u, y - v);
            let d = dx.hypot(dy);
            if d > 0. && (r > 0. || w > 0.) {
                let (a, c) = (-dy / d, dx / d);
                b.move_to(u + a * w, v + c * w);
                b.line_to(u - a * w, v - c * w);
                b.line_to(x - a * r, y - c * r);
                b.line_to(x + a * r, y + c * r);
                b.close();
            }
        }
        if r > 0. {
            b.push_circle(x, y, r)
        }
        prev = Some((x, y, r));
    }
    b.finish().ok_or(Error::Invalid)
}
/// A locally cached group of drawing leaves. Nested groups are snapshots.
#[derive(Default, Clone)]
pub struct Group {
    leaves: BTreeMap<u64, Graphic>,
}
impl Group {
    /// Add or replace one locally transformed leaf.
    pub fn insert(&mut self, id: u64, graphic: Graphic) {
        self.leaves.insert(id, graphic);
    }
    /// Remove one leaf by stable identity.
    pub fn remove(&mut self, id: u64) -> bool {
        self.leaves.remove(&id).is_some()
    }
    /// Return a snapshot with group-local clips intersected with each leaf.
    pub fn placed(&self, matrix: Matrix, clips: &[(Path, FillRule)]) -> Result<Self, Error> {
        if matrix.invert().is_none() || !matrix.is_finite() {
            return Err(Error::Invalid);
        }
        let mut result = self.clone();
        for g in result.leaves.values_mut() {
            let inv = g.transform.invert().ok_or(Error::Invalid)?;
            for (path, rule) in clips {
                g.clips
                    .push((path.clone().transform(inv).ok_or(Error::Invalid)?, *rule));
            }
            g.transform = matrix.pre_concat(g.transform);
        }
        Ok(result)
    }
    /// Merge a nested snapshot, rejecting duplicate identities before insertion.
    pub fn include(&mut self, child: Self) -> Result<(), Error> {
        if child.leaves.keys().any(|id| self.leaves.contains_key(id)) {
            return Err(Error::Invalid);
        }
        self.leaves.extend(child.leaves);
        Ok(())
    }
}
/// Drawing dedicated to one group. Reuse unchanged indexed leaves and their tile caches.
#[derive(Default)]
pub struct GroupDrawing {
    scene: Drawing,
    ids: Vec<u64>,
}
impl GroupDrawing {
    /// Validate changed graphics before changing the live drawing.
    pub fn sync(&mut self, group: &Group) -> Result<usize, Error> {
        let mut check = Drawing::new();
        let mut changes = 0;
        for (&id, g) in &group.leaves {
            if self.scene.get(id) != Some(g) {
                check.set(id, g.clone())?;
                changes += 1
            }
        }
        for &id in &self.ids {
            if !group.leaves.contains_key(&id) {
                self.scene.remove(id);
                changes += 1
            }
        }
        for (&id, g) in &group.leaves {
            if check.get(id).is_some() {
                self.scene.set(id, g.clone())?
            }
        }
        self.ids = group.leaves.keys().copied().collect();
        Ok(changes)
    }
    /// Access the native viewport, hit testing and export APIs.
    pub fn drawing(&mut self) -> &mut Drawing {
        &mut self.scene
    }
}

/// Convert Bézier contours with the same bounded chord error as retained vectors.
impl Region {
    /// Flatten in the supplied coordinate system. Open contours close automatically.
    pub fn from_path(path: &Path) -> Result<Self, Error> {
        let mut contours = Vec::new();
        let mut contour = Vec::new();
        for [x, y, u, v] in crate::ui::vector::flattened(path)? {
            if contour.is_empty() {
                contour.push([x, y]);
            }
            if [u, v] == contour[0] {
                if contour.len() >= 3 {
                    contours.push(std::mem::take(&mut contour));
                } else {
                    contour.clear();
                }
            } else {
                contour.push([u, v]);
            }
        }
        Self::new(contours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pathops_failure_and_empty_geometry_are_distinct() {
        assert!(matches!(Region::resolved(None), Err(Error::Invalid)));
        let empty = Region::resolved(Some(sk::Path::default())).unwrap();
        assert!(empty.contours().is_empty());
        assert!(empty.offset(1.).unwrap().path().is_none());
    }
}
