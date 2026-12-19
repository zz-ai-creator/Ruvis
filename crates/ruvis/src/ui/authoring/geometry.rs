use super::*;
/// Polygon set operations.
pub use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::{
    core::fill_rule::FillRule as Rule,
    float::single::SingleFloatOverlay,
    mesh::float::{outline::offset::OutlineOffset, style::OutlineStyle},
};
use resvg::tiny_skia::{FillRule, Path, PathBuilder};
use std::collections::BTreeMap;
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
        let empty: Vec<Vec<[f32; 2]>> = Vec::new();
        Ok(Self(
            paths
                .overlay(&empty, OverlayRule::Union, Rule::EvenOdd)
                .into_iter()
                .flatten()
                .collect(),
        ))
    }
    /// Read the normalized contours.
    pub fn contours(&self) -> &[Vec<[f32; 2]>] {
        &self.0
    }
    /// Operate in vector space before rasterization.
    pub fn combine(&self, other: &Self, op: OverlayRule) -> Self {
        Self(
            self.0
                .overlay(&other.0, op, Rule::EvenOdd)
                .into_iter()
                .flatten()
                .collect(),
        )
    }
    /// Positive values expand and negative values erode.
    pub fn offset(&self, distance: f32) -> Result<Self, Error> {
        if !(-1e6..=1e6).contains(&distance) {
            return Err(Error::Invalid);
        }
        if self.0.is_empty() || distance == 0. {
            return Ok(self.clone());
        }
        Ok(Self(
            self.0
                .outline(&OutlineStyle::new(distance))
                .into_iter()
                .flatten()
                .collect(),
        ))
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
