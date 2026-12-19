//! Planar subdivision for overlapping antialias fringes. Based on the
//! bisector events and zero-winding connectors in Skia GrAATriangulator.
use super::{P, det, planes, quarter, sub};
use std::{vec, vec::Vec};
type Edge = [usize; 2];
#[derive(Clone, Copy)]
struct Vertex {
    p: P,
    alpha: u8,
    partner: Option<(P, u8)>,
    synthetic: bool,
}
#[derive(Default)]
pub(super) struct Mesh {
    vertices: Vec<Vertex>,
    rings: [Vec<Edge>; 2],
    links: Vec<Edge>,
    skeleton: Vec<Edge>,
    interior: Vec<Edge>,
}
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn delta(a: P, b: P) -> [f64; 2] {
    std::array::from_fn(|i| f64::from(a[i]) - f64::from(b[i]))
}
fn intersection(a: P, b: P, c: P, d: P) -> Option<(P, f64, f64)> {
    let u = delta(b, a);
    let v = delta(d, c);
    let w = delta(c, a);
    let den = cross(u, v);
    if den == 0. {
        return None;
    }
    let s = cross(w, v) / den;
    let t = cross(w, u) / den;
    if !(0.0..=1.).contains(&s) || !(0.0..=1.).contains(&t) {
        return None;
    }
    let p = if s == 0. {
        a
    } else if s == 1. {
        b
    } else if t == 0. {
        c
    } else if t == 1. {
        d
    } else {
        std::array::from_fn(|i| (f64::from(a[i]) + s * u[i]) as f32)
    };
    Some((p, s, t))
}
fn blend(a: u8, b: u8, s: f64) -> u8 {
    ((1. - s) * f64::from(a) + s * f64::from(b)) as u8
}
fn bisector(a: P, b: P, c: P, d: P, inner: bool) -> Option<(P, u8)> {
    let normal = |a, b| {
        let [x, y] = delta(b, a);
        let r = x.hypot(y);
        [y / r, -x / r]
    };
    let m = normal(a, b);
    let n = normal(c, d);
    let dot = m[0] * n[0] + m[1] * n[1];
    if dot.abs() > 0.999 {
        return None;
    }
    let shift = if inner { 1. } else { -1. };
    let k = cross(m, n);
    let u = shift + m[0] * f64::from(a[0]) + m[1] * f64::from(a[1]);
    let v = shift + n[0] * f64::from(d[0]) + n[1] * f64::from(d[1]);
    let p = [
        ((u * n[1] - v * m[1]) / k) as f32,
        ((v * m[0] - u * n[0]) / k) as f32,
    ];
    Some((quarter(p), if inner { 0 } else { 255 }))
}
impl Mesh {
    fn id(&mut self, p: P, alpha: u8) -> usize {
        if let Some(i) = self
            .vertices
            .iter()
            .position(|v| v.p == p && v.alpha == alpha)
        {
            self.vertices[i].alpha = self.vertices[i].alpha.max(alpha);
            return i;
        }
        self.vertices.push(Vertex {
            p,
            alpha,
            partner: None,
            synthetic: true,
        });
        self.vertices.len() - 1
    }
    pub(super) fn contour(&mut self, pairs: &[[P; 2]], side: f32) {
        let mut ids = vec![];
        for &pair in pairs {
            let mut corners = [0; 2];
            for i in 0..2 {
                let n = self.vertices.len();
                let id = self.id(pair[i], (i * 255) as u8);
                let v = &mut self.vertices[id];
                v.synthetic = id < n;
                if !v.synthetic || side < 0. {
                    v.partner = Some((pair[1 - i], ((1 - i) * 255) as u8));
                }
                corners[i] = id;
            }
            ids.push(corners);
            self.links.push(corners);
        }
        if side < 0. {
            ids.reverse();
        }
        for (a, b) in ids.iter().zip(ids.iter().cycle().skip(1)) {
            for i in 0..2 {
                if a[i] != b[i] {
                    self.rings[i].push([a[i], b[i]]);
                }
            }
        }
    }
    fn p(&self, i: usize) -> P {
        self.vertices[i].p
    }
    fn split(&mut self, edges: &[Edge], layer: usize) -> Option<Vec<Edge>> {
        let mut cuts: Vec<_> = edges.iter().map(|&[a, b]| vec![(0., a), (1., b)]).collect();
        for (i, &[a, b]) in edges.iter().enumerate() {
            for (j, &[c, d]) in edges[..i].iter().enumerate() {
                if [a, b].iter().any(|&x| x == c || x == d) {
                    continue;
                }
                let Some((p, s, t)) = intersection(self.p(a), self.p(b), self.p(c), self.p(d))
                else {
                    continue;
                };
                let value = |a: usize, b: usize, s| {
                    blend(self.vertices[a].alpha, self.vertices[b].alpha, s)
                };
                let n = self.vertices.len();
                let alpha = value(a, b, s).max(value(c, d, t));
                let v = self.id(p, alpha);
                if self.vertices.len() > 2048 {
                    return None;
                }
                if v == n {
                    self.vertices[v].partner = bisector(self.p(a), p, p, self.p(d), layer == 1);
                }
                cuts[i].push((s, v));
                cuts[j].push((t, v));
            }
        }
        let mut result = vec![];
        for mut list in cuts {
            list.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            for e in list.windows(2) {
                if e[0].1 != e[1].1 {
                    result.push([e[0].1, e[1].1]);
                }
            }
        }
        Some(result)
    }
    // Splitting changes the line equation at floating point precision.
    // Re-test the shortened edges before accepting another crossing.
    fn connectors(&mut self, mut e: Vec<Edge>, horizontal: bool) -> Option<Vec<Edge>> {
        for _ in 0..256 {
            let key = |i| {
                let [x, y] = self.p(i);
                if horizontal { (x, -y) } else { (y, x) }
            };
            for edge in &mut e {
                if key(edge[1]) < key(edge[0]) {
                    edge.swap(0, 1);
                }
            }
            e.sort_unstable_by(|a, b| key(a[0]).partial_cmp(&key(b[0])).unwrap());
            let mut hit = None;
            'sweep: for (i, &[a, b]) in e.iter().enumerate() {
                for (j, &[c, d]) in e[..i].iter().enumerate().rev() {
                    if key(d) < key(a) || [a, b].iter().any(|&x| x == c || x == d) {
                        continue;
                    }
                    let Some((p, s, t)) = intersection(self.p(a), self.p(b), self.p(c), self.p(d))
                    else {
                        continue;
                    };
                    let value = |a: usize, b: usize, s| {
                        blend(self.vertices[a].alpha, self.vertices[b].alpha, s)
                    };
                    let inner =
                        |a, b| self.interior.contains(&[a, b]) || self.interior.contains(&[b, a]);
                    let alpha = if inner(a, b) || inner(c, d) {
                        255
                    } else {
                        value(a, b, s).max(value(c, d, t))
                    };
                    hit = Some((i, j, p, alpha));
                    break 'sweep;
                }
            }
            let Some((i, j, p, alpha)) = hit else {
                return Some(e);
            };
            let v = if let Some(j) = self.vertices.iter().position(|v| v.p == p) {
                self.vertices[j].alpha = self.vertices[j].alpha.max(alpha);
                j
            } else {
                self.id(p, alpha)
            };
            for k in [i, j] {
                let [a, b] = e[k];
                if v != a && v != b {
                    if self.interior.contains(&[a, b]) || self.interior.contains(&[b, a]) {
                        self.interior.extend([[a, v], [v, b]]);
                    }
                    e[k] = [a, v];
                    e.push([v, b]);
                }
            }
        }
        None
    }
    // Follow the next clockwise half-edge at each junction. Positive
    // signed area selects bounded faces and excludes the outside loop.
    fn faces(&self, edges: &[Edge]) -> Option<Vec<Vec<usize>>> {
        let mut adj = vec![Vec::new(); self.vertices.len()];
        for &[a, b] in edges {
            if a != b && !adj[a].contains(&b) {
                adj[a].push(b);
                adj[b].push(a);
            }
        }
        let mut seen = vec![];
        for (i, row) in adj.iter_mut().enumerate() {
            row.sort_unstable_by(|&a, &b| {
                let angle = |j| {
                    let [x, y] = delta(self.p(j), self.p(i));
                    y.atan2(x)
                };
                angle(a).total_cmp(&angle(b))
            });
            seen.push(vec![false; row.len()]);
        }
        let mut faces = vec![];
        for (i, row) in adj.iter().enumerate() {
            for j in 0..row.len() {
                if seen[i][j] {
                    continue;
                }
                let (mut a, mut k) = (i, j);
                let mut f = vec![];
                while !seen[a][k] {
                    seen[a][k] = true;
                    f.push(a);
                    let b = adj[a][k];
                    let r = &adj[b];
                    k = (r.iter().position(|&v| v == a)? + r.len() - 1) % r.len();
                    a = b;
                }
                let area = f
                    .iter()
                    .zip(f.iter().cycle().skip(1))
                    .map(|(&a, &b)| cross(self.p(a).map(f64::from), self.p(b).map(f64::from)))
                    .sum::<f64>();
                if area > 0. {
                    faces.push(f);
                }
            }
        }
        Some(faces)
    }
    fn connect(&mut self, a: usize, dest: usize) {
        if self.vertices[a].synthetic {
            self.skeleton.push([a, dest]);
        } else {
            let mut targets = vec![];
            for link in &mut self.links {
                for i in 0..2 {
                    if link[i] == a {
                        targets.push(link[1 - i]);
                        link[i] = dest;
                    }
                }
            }
            self.links.retain(|e| {
                e.contains(&dest)
                    || !targets.iter().any(|v| {
                        e.contains(v)
                            && self.vertices[*v].synthetic
                            && e.iter().any(|&i| {
                                self.vertices[i].alpha > 0 && self.vertices[i].alpha < 255
                            })
                    })
            });
        }
    }
    // Intersect partner segments in coverage order. A collapsed original
    // vertex redirects its partner. A synthetic one adds a skeleton edge.
    fn collapse(&mut self, mut face: Vec<usize>, inner: bool) {
        while face.len() >= 3 {
            let n = face.len();
            let mut events = vec![];
            for i in 0..n {
                let a = self.vertices[face[i]];
                let b = self.vertices[face[(i + 1) % n]];
                if let (Some((c, x)), Some((d, y))) = (a.partner, b.partner)
                    && let Some((p, s, t)) = intersection(a.p, c, b.p, d)
                {
                    let alpha = blend(a.alpha, x, s).max(blend(b.alpha, y, t));
                    events.push((if inner { 255 - alpha } else { alpha }, i, p, alpha));
                }
            }
            let Some((_, i, p, alpha)) = events.into_iter().min_by_key(|e| e.0) else {
                break;
            };
            face.rotate_left(i);
            let dest = self.id(p, alpha);
            self.connect(face[0], dest);
            self.connect(face[1], dest);
            if n == 3 {
                self.connect(face[2], dest);
                return;
            }
            let (a, b, c, d) = (
                self.p(face[n - 1]),
                self.p(face[0]),
                self.p(face[1]),
                self.p(face[2]),
            );
            self.vertices[dest].partner = bisector(a, b, c, d, inner);
            face.remove(0);
            face[0] = dest;
        }
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            if inner {
                self.interior.push([a, b]);
            } else {
                self.skeleton.push([a, b]);
            }
        }
    }
    pub(super) fn build(mut self, horizontal: bool) -> Option<Vec<[f32; 4]>> {
        let mut edges = vec![];
        let mut changed = false;
        for layer in [1, 0] {
            let ring = std::mem::take(&mut self.rings[layer]);
            let mut parts = self.split(&ring, layer)?;
            for f in self.faces(&parts)? {
                let pairs: Vec<_> = f
                    .iter()
                    .zip(f.iter().cycle().skip(1))
                    .map(|(&a, &b)| [a, b])
                    .collect();
                let overlap = if layer == 1 {
                    pairs.iter().all(|&[a, b]| parts.contains(&[b, a]))
                } else {
                    pairs.iter().all(|e| parts.contains(e))
                        && parts.len() > f.len()
                        && f.iter()
                            .any(|a| parts.iter().filter(|e| e.contains(a)).count() > 2)
                };
                if overlap {
                    changed = true;
                    parts.retain(|&[a, b]| !pairs.contains(&[b, a]) && !pairs.contains(&[a, b]));
                    self.collapse(f, layer == 1);
                }
            }
            edges.extend(parts);
        }
        if !changed {
            return Some(vec![]);
        }
        // Outer partners connect first and consume the matching inner partner.
        let outer: Vec<_> = self
            .links
            .iter()
            .filter(|e| self.vertices[e[0]].alpha == 0)
            .map(|e| e[1])
            .collect();
        self.links.retain(|e| {
            self.vertices[e[0]].alpha == 0
                || !outer.contains(&e[1])
                || self.vertices[e[1]].alpha != 255
        });
        edges.extend_from_slice(&self.skeleton);
        edges.extend_from_slice(&self.interior);
        edges.extend(
            std::mem::take(&mut self.links)
                .into_iter()
                .filter(|e| e[0] != e[1]),
        );
        for e in &mut edges {
            for i in e {
                let p = self.p(*i);
                if let Some(j) = self.vertices[..*i].iter().position(|v| v.p == p) {
                    self.vertices[j].alpha = self.vertices[j].alpha.max(self.vertices[*i].alpha);
                    *i = j;
                }
            }
        }
        edges.retain(|e| e[0] != e[1]);
        let split = self.connectors(edges, horizontal)?;
        // A zero-area, all-zero header distinguishes triangles from
        // boundary strips. Each triangle stores AB, C and two coverages,
        // the third coverage, then two interpolation planes.
        let mut out = vec![[0.; 4]; 4];
        for f in self.faces(&split)? {
            if f.len() > 256 {
                return None;
            }
            self.emit(f, horizontal, &mut out)?;
        }
        (out.len() > 4).then_some(out)
    }
    fn emit(&self, mut f: Vec<usize>, horizontal: bool, out: &mut Vec<[f32; 4]>) -> Option<()> {
        let key = |i| {
            let [x, y] = self.p(i);
            if horizontal { (x, -y) } else { (y, x) }
        };
        let start = (0..f.len()).min_by(|&i, &j| key(f[i]).partial_cmp(&key(f[j])).unwrap())?;
        f.rotate_left(start);

        let (mut left, mut right) = (1, f.len() - 1);
        if f.len() == 4 {
            for i in 0..4 {
                let [a, b, c] = [f[i], f[(i + 1) % 4], f[(i + 2) % 4]].map(|v| self.p(v));
                if det(sub(b, a), sub(c, a)) < 0. {
                    f.rotate_left((i + 1) % 4);
                    return self.ears(f, out);
                }
            }
        }
        // Split a concave face at an interior sweep extremum.
        for i in 1..f.len() {
            let (a, b, c) = (f[i - 1], f[i], f[(i + 1) % f.len()]);
            let low = key(a) > key(b) && key(c) > key(b);
            let high = key(a) < key(b) && key(c) < key(b);
            if (low || high) && det(sub(self.p(b), self.p(a)), sub(self.p(c), self.p(b))) < 0. {
                let j = if low {
                    (0..f.len())
                        .filter(|&j| key(f[j]) < key(b))
                        .max_by(|&j, &k| key(f[j]).partial_cmp(&key(f[k])).unwrap())?
                } else {
                    (0..f.len())
                        .filter(|&j| key(f[j]) > key(b))
                        .min_by(|&j, &k| key(f[j]).partial_cmp(&key(f[k])).unwrap())?
                };
                let (l, r) = (i.min(j), i.max(j));
                if r > l + 1 && r - l + 1 < f.len() {
                    self.emit(f[l..=r].to_vec(), horizontal, out)?;
                    f.drain(l + 1..r);
                    return self.emit(f, horizontal, out);
                }
            }
        }
        let mut chain = vec![f[0]];
        let mut forward = true;
        while left <= right {
            let next = if left == right {
                forward
            } else {
                key(f[left]) < key(f[right])
            };
            let v = if next {
                left += 1;
                f[left - 1]
            } else {
                right -= 1;
                f[right + 1]
            };
            if next != forward && chain.len() > 1 {
                let last = *chain.last()?;
                chain.push(v);
                if !forward {
                    chain.reverse();
                }
                self.ears(chain, out)?;
                chain = vec![last];
            }
            forward = next;
            chain.push(v);
        }
        if !forward {
            chain.reverse();
        }
        self.ears(chain, out)
    }
    fn ears(&self, mut f: Vec<usize>, out: &mut Vec<[f32; 4]>) -> Option<()> {
        while f.len() >= 3 {
            let n = f.len();
            let mut ear = None;
            for i in 0..n {
                let [a, b, c] = [f[i], f[(i + 1) % n], f[(i + 2) % n]].map(|v| self.p(v));
                let side = |a, b, c| det(sub(b, a), sub(c, a));
                if side(a, b, c) < 0. && n > 3 {
                    continue;
                }
                if f.iter().any(|&j| {
                    let p = self.p(j);
                    p != a
                        && p != b
                        && p != c
                        && side(a, b, p) >= 0.
                        && side(b, c, p) >= 0.
                        && side(c, a, p) >= 0.
                }) {
                    continue;
                }
                ear = Some(i);
                break;
            }
            let i = ear?;
            let mut tri = [f[i], f[(i + 1) % n], f[(i + 2) % n]].map(|v| self.vertices[v]);
            let first = (0..3).min_by(|&i, &j| {
                let p = |k: usize| (tri[k].p[1], tri[k].p[0]);
                p(i).partial_cmp(&p(j)).unwrap()
            })?;
            tri.rotate_left(first);
            let [a, b, c] = tri.map(|v| v.p.map(|x| (x * 256.).round_ties_even() / 256.));
            let [x, y, z] = tri.map(|v| f32::from(v.alpha) / 255.);
            out.extend([
                [a[0], a[1], b[0], b[1]],
                [c[0], c[1], x, y],
                [z, 0., 0., 0.],
                planes(a, b, c),
            ]);
            f.remove((i + 1) % n);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossings_keep_fractional_coordinates_and_maximum_coverage() {
        let mut m = Mesh::default();
        let a = m.id([0., 0.], 0);
        let b = m.id([4., 4.], 255);
        let c = m.id([0., 2.], 255);
        let d = m.id([2., 1.], 0);
        let parts = m.connectors(vec![[a, b], [c, d]], true).unwrap();
        assert_eq!(parts.len(), 4);
        let hit = m.vertices[4];
        assert_eq!(hit.p, [4. / 3.; 2]);
        assert_eq!(hit.alpha, 85);
        assert!(parts.iter().all(|e| e.contains(&4)));
    }
}
