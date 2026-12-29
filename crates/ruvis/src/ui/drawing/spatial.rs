use super::*;
/// World-space extent stored as two inclusive corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Box2(pub [f32; 4]);
impl Box2 {
    pub fn region([x, y, w, h]: [f32; 4]) -> Result<Self, Error> {
        let b = Self([x, y, x + w, y + h]);
        if w <= 0. || h <= 0. || !b.valid() {
            return Err(Error::Invalid);
        }
        Ok(b)
    }
    fn valid(self) -> bool {
        let [l, t, r, b] = self.0;
        l < r && t < b && self.0.iter().all(|x| x.is_finite())
    }
    fn corners(self) -> [P; 4] {
        let [x, y, r, b] = self.0;
        [[x, y], [r, y], [r, b], [x, b]]
    }
    pub fn mapped(self, m: Matrix) -> Self {
        let mut out = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for p in self.corners() {
            let [x, y] = map(m, p);
            out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)]
        }
        Self(out)
    }
    fn union(self, other: Self) -> Self {
        let [l, t, r, b] = self.0;
        let [x, y, u, v] = other.0;
        Self([l.min(x), t.min(y), r.max(u), b.max(v)])
    }
    pub fn expand(self, d: f32) -> Self {
        let [x, y, r, b] = self.0;
        Self([x - d, y - d, r + d, b + d])
    }
    pub(super) fn intersects(self, other: Self) -> bool {
        let [l, t, r, b] = self.0;
        let [x, y, u, v] = other.0;
        l <= u && x <= r && t <= v && y <= b
    }
    fn contains(self, [x, y]: P) -> bool {
        let [l, t, r, b] = self.0;
        x >= l && x <= r && y >= t && y <= b
    }
    fn level(self) -> i32 {
        let [x, y, r, b] = self.0;
        (r - x).max(b - y).max(32.).log2().ceil() as i32
    }
    fn cells(self, level: i32) -> [i64; 4] {
        let size = 2f64.powi(level);
        self.0.map(|x| (x as f64 / size).floor() as i64)
    }
}
type Columns = BTreeMap<i64, BTreeMap<i64, BTreeSet<u64>>>;
/// A loose power-of-two grid. A single large path occupies at most four bins.
#[derive(Default)]
pub(super) struct Index(BTreeMap<i32, Columns>);
impl Index {
    pub fn insert(&mut self, id: u64, b: Box2) {
        let level = b.level();
        let [l, t, r, d] = b.cells(level);
        let map = self.0.entry(level).or_default();
        for x in l..=r {
            let col = map.entry(x).or_default();
            for y in t..=d {
                col.entry(y).or_default().insert(id);
            }
        }
    }
    pub fn remove(&mut self, id: u64, b: Box2) {
        let level = b.level();
        let [l, t, r, d] = b.cells(level);
        let map = self.0.get_mut(&level).unwrap();
        for x in l..=r {
            let col = map.get_mut(&x).unwrap();
            for y in t..=d {
                let bin = col.get_mut(&y).unwrap();
                bin.remove(&id);
                if bin.is_empty() {
                    col.remove(&y);
                }
            }
            if col.is_empty() {
                map.remove(&x);
            }
        }
        if map.is_empty() {
            self.0.remove(&level);
        }
    }
}
fn segments(v: &Vector) -> impl Iterator<Item = (P, P)> + '_ {
    v.shapes()
        .iter()
        .filter(|s| paint::alpha(s.ink) != 0)
        .flat_map(|s| s.edges.iter().chain(&s.horizontal))
        .map(|&[x, y, r, b]| ([x, y], [r, b]))
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: P, b: P) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn at(a: P, d: P, t: f32) -> P {
    [a[0] + d[0] * t, a[1] + d[1] * t]
}
fn crossing(a: P, d: P, b: P, c: P) -> Option<f32> {
    let e = sub(c, b);
    let denom = cross(d, e);
    if denom == 0. {
        return None;
    }
    let q = sub(b, a);
    let u = cross(q, d) / denom;
    let t = cross(q, e) / denom;
    ((0.0..=1.).contains(&u) && (0.0..=1.).contains(&t)).then_some(t)
}
impl Vector {
    /// Shortest distance to the painted fill or stroke. Holes have positive distance.
    /// Skia tests the fill. Exterior distances use the bounded, flattened outline.
    pub fn distance(&self, p: P) -> f32 {
        if !finite(p) {
            return f32::INFINITY;
        }
        if self.contains(p) {
            return 0.;
        }
        segments(self)
            .map(|(a, b)| {
                let d = sub(b, a);
                let q = sub(p, a);
                let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0., 1.);
                let [x, y] = sub(p, at(a, d, t));
                x.hypot(y)
            })
            .fold(f32::INFINITY, f32::min)
    }
}
impl Graphic {
    pub(super) fn extent(&self, parts: &[Vector]) -> Result<Box2, Error> {
        let mut bounds = parts
            .iter()
            .flat_map(|p| p.shapes())
            .map(|s| {
                let r = s.path.bounds();
                Box2([r.left(), r.top(), r.right(), r.bottom()]).mapped(self.transform)
            })
            .reduce(Box2::union)
            .ok_or(Error::Invalid)?;
        for f in &self.effects {
            let coverage = skia_cpu::logical_coverage(f, bounds.0);
            bounds = match *f {
                Effect::GaussianBlur(r) | Effect::Blur(r) => bounds.expand(3. * r),
                Effect::Shadow([x, y], r, _) => {
                    bounds.union(bounds.expand(3. * r).mapped(Matrix::from_translate(x, y)))
                }
                _ => bounds,
            };
            if let Some(extent) = coverage {
                bounds = bounds.union(Box2(extent));
            }
        }
        if !bounds.valid() || bounds.0.iter().any(|x| x.abs() > 1e9) {
            return Err(Error::Invalid);
        }
        Ok(bounds)
    }
}
impl Item {
    fn accepts(&self, p: P) -> bool {
        self.g.opacity > 0.
            && self.clips.iter().all(|v| v.contains(p))
            && self.g.parts.iter().any(|v| v.contains(p))
    }
    // Split a candidate edge at every mask boundary. A visible interval is
    // witnessed by an endpoint or midpoint, including nested clip holes.
    fn intersects(&self, b: Box2) -> bool {
        if self.g.opacity == 0. {
            return false;
        }
        let inv = self.g.transform.invert().unwrap();
        let corners = b.corners().map(|p| map(inv, p));
        if corners.iter().any(|&p| self.accepts(p)) {
            return true;
        }
        let edges = (0..4).map(|i| (corners[i], corners[(i + 1) % 4]));
        let masks = || self.clips.iter().flat_map(segments);
        let test = |a: P, z: P, part: bool| {
            let d = sub(z, a);
            let mut cuts = std::vec![0., 1.];
            cuts.extend(
                edges
                    .clone()
                    .chain(masks())
                    .filter_map(|(p, q)| crossing(a, d, p, q)),
            );
            if !part {
                cuts.extend(
                    self.g
                        .parts
                        .iter()
                        .flat_map(segments)
                        .filter_map(|(p, q)| crossing(a, d, p, q)),
                )
            }
            cuts.sort_by(f32::total_cmp);
            cuts.windows(2).any(|w| {
                let p = at(a, d, (w[0] + w[1]) * 0.5);
                b.contains(map(self.g.transform, p))
                    && (part || self.g.parts.iter().any(|v| v.contains(p)))
                    && self.clips.iter().all(|v| v.distance(p) <= 1e-5)
            })
        };
        self.g
            .parts
            .iter()
            .flat_map(segments)
            .any(|(a, z)| test(a, z, true))
            || masks().any(|(a, z)| test(a, z, false))
    }
}
impl Drawing {
    pub(super) fn candidates(&self, b: Box2) -> Vec<u64> {
        let mut ids = BTreeSet::new();
        for (&level, map) in &self.index.0 {
            let [l, t, r, d] = b.cells(level);
            for (_, col) in map.range(l..=r) {
                for (_, set) in col.range(t..=d) {
                    for &id in set {
                        let item = &self.items[&id];
                        if item.bounds.intersects(b) {
                            ids.insert((item.g.z, id));
                        }
                    }
                }
            }
        }
        ids.into_iter().map(|(_, id)| id).collect()
    }
    /// Return objects whose conservative world bounds overlap the region, including
    /// filter support. Use intersecting for fine selection without effect fringes.
    pub fn query_bounds(&self, region: [f32; 4]) -> Result<Vec<u64>, Error> {
        Ok(self.candidates(Box2::region(region)?))
    }
    /// Topmost painted geometry at a world point. Filters do not create input targets.
    pub fn hit(&self, [x, y]: P) -> Option<u64> {
        if !finite([x, y]) {
            return None;
        }
        self.candidates(Box2([x, y, x, y]))
            .into_iter()
            .rev()
            .find(|id| {
                let item = &self.items[id];
                item.g.local_point([x, y]).is_some_and(|q| item.accepts(q))
            })
    }
    /// Select intersecting geometry, in back-to-front order. The rectangle uses
    /// world coordinates [left, top, width, height].
    pub fn intersecting(&self, region: [f32; 4]) -> Result<Vec<u64>, Error> {
        let b = Box2::region(region)?;
        Ok(self
            .candidates(b)
            .into_iter()
            .filter(|id| self.items[id].intersects(b))
            .collect())
    }
}
