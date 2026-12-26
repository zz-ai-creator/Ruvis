use super::*;
use taffy::TraversePartialTree;

type Pt = [f32; 2];
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Pt, b: Pt) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn edges(poly: &[Pt]) -> impl Iterator<Item = (Pt, Pt)> + '_ {
    poly.iter()
        .copied()
        .zip(poly.iter().copied().cycle().skip(1))
}
pub(super) fn contains(poly: &[Pt], p: Pt) -> bool {
    edges(poly).all(|(a, b)| cross(sub(b, a), sub(p, a)) >= 0.)
}

impl Scene {
    /// Clip the element and its descendants to a convex polygon in local border-box
    /// fractions. Both windings are accepted. Use 3 to 32 distinct vertices without
    /// repeating the first. None clears the clip. Invalid input preserves the old clip.
    pub fn set_clip_polygon(
        &mut self,
        h: Handle,
        mut points: Option<Vec<[f32; 2]>>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if let Some(poly) = points.as_mut() {
            if !(3..=32).contains(&poly.len())
                || poly
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite() || v.abs() > 4096.)
            {
                return Err(Error::Invalid);
            }
            if poly.iter().enumerate().any(|(i, p)| poly[..i].contains(p)) {
                return Err(Error::Invalid);
            }
            let area = edges(poly).map(|(a, b)| cross(a, b)).sum::<f32>();
            if area == 0. {
                return Err(Error::Invalid);
            }
            if area < 0. {
                poly.reverse();
            }
            if !poly.iter().all(|&p| contains(poly, p)) {
                return Err(Error::Invalid);
            }
        }
        if self.polygons.get(&h) == points.as_ref() {
            return Ok(());
        }
        let had = self.has_field_viewport(h);
        let old = self.effect_extent(h);
        if let Some(poly) = points {
            self.polygons.insert(h, poly);
        } else {
            self.polygons.remove(&h);
        }
        self.invalidate_effect(h, old, had);
        Ok(())
    }
}

// Clip a unit device pixel against the local half planes. Only boundary
// pixels need intersection vertices. Each edge can add at most one vertex.
pub(super) fn coverage(poly: &[Pt], p: Pt, size: Pt, m: tiny_skia::Transform) -> f32 {
    let mut a = [[0.; 2]; 36];
    a[..4].copy_from_slice(&[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]);
    let mut n = 4;
    let mut partial = false;
    for (u, v) in edges(poly) {
        let e = sub(v, u);
        let c = cross(e, sub(p, u));
        let dx = cross(e, [m.sx / size[0], m.ky / size[1]]);
        let dy = cross(e, [m.kx / size[0], m.sy / size[1]]);
        let radius = (dx.abs() + dy.abs()) * 0.5;
        if c >= radius {
            continue;
        }
        if c <= -radius {
            return 0.;
        }
        partial = true;
        let eval = |q: Pt| c + dx * q[0] + dy * q[1];
        let mut b = [[0.; 2]; 36];
        let mut count = 0;
        for (s, t) in edges(&a[..n]) {
            let (ds, dt) = (eval(s), eval(t));
            if ds >= 0. {
                b[count] = s;
                count += 1;
            }
            if (ds > 0. && dt < 0.) || (ds < 0. && dt > 0.) {
                let f = ds / (ds - dt);
                b[count] = [s[0] + f * (t[0] - s[0]), s[1] + f * (t[1] - s[1])];
                count += 1;
            }
        }
        if count < 3 {
            return 0.;
        }
        a = b;
        n = count;
    }
    if !partial {
        return 1.;
    }
    (edges(&a[..n]).map(|(s, t)| cross(s, t)).sum::<f32>() * 0.5).clamp(0., 1.)
}

impl Scene {
    // A transparent border separates the rectangular fill and its rounded
    // clip. Restrict this path to rigid rotations and simple leaf panels.
    pub(super) fn rotated_mask_size(&self, h: Handle) -> Option<Pt> {
        let n = &self.nodes[&h.1];
        let m = n.world;
        if !n.transformed
            || m.kx.abs() < 1e-4
            || m.sx.abs() < 1e-4
            || (m.sx.hypot(m.ky) - 1.).abs() > 1e-5
            || (m.sx - m.sy).abs() > 1e-5
            || (m.ky + m.kx).abs() > 1e-5
            || !matches!(n.visual, Visual::Panel(ink, _) if paint::alpha(ink) == 255)
            || n.native
            || n.local.is_none()
            || n.has_editor()
            || n.gradient.is_some()
            || n.background_image.is_some()
            || !n.inset_shadows.is_empty()
            || n.border_pattern != OutlinePattern::Solid
            || n.decoration.radii.iter().filter(|v| **v > 0.).count() != 1
            || n.decoration
                .border
                .is_some_and(|ink| paint::alpha(ink) != 0)
            || n.border_colors
                .is_some_and(|inks| inks.iter().any(|ink| paint::alpha(*ink) != 0))
            || self.polygons.get(&h)?.len() != 3
            || self.layout.child_count(h.1) != 0
        {
            return None;
        }
        let widths = paint::widths(self.layout.layout(h.1).ok()?.border, self.scale);
        let [_, _, w, h] = n.layout_bounds;
        (widths[0] > 0. && widths == [widths[0]; 4] && w > 0. && h > 0.)
            .then_some([w * self.scale, h * self.scale])
    }
}

// Multiply the three independently antialiased half planes in device space.
pub(super) fn triangle(poly: &[Pt], [x, y]: Pt, [w, h]: Pt, m: tiny_skia::Transform) -> f32 {
    edges(poly)
        .map(|(a, b)| {
            let [u, v] = sub(b, a);
            let e = [u * w, v * h];
            let dist = cross(e, [x - a[0] * w, y - a[1] * h]);
            let derivative = cross(e, [m.sx, m.ky]).hypot(cross(e, [m.kx, m.sy]));
            (0.5 + dist / derivative).clamp(0., 1.)
        })
        .product()
}

#[cfg(test)]
mod rotated_tests {
    use super::*;
    use taffy::prelude::{Rect, Size, Style, length};

    #[test]
    fn triangle_vertex_multiplies_independent_edge_coverage() {
        let p = [[0., 0.], [1., 0.], [0., 1.]];
        let at = |x, y| triangle(&p, [x, y], [10., 9.], tiny_skia::Transform::identity());
        assert_eq!(at(0., 0.), 0.25);
        assert_eq!(at(0., 3.), 0.5);
        assert_eq!(at(1., 1.), 1.);
        assert_eq!(at(-1., 1.), 0.);
    }

    #[test]
    fn rounded_clip_requires_transparent_uniform_rim_and_rigid_rotation() {
        let mut s = Scene::new(96, 96, 1.).unwrap();
        let mut style = Style {
            size: Size {
                width: length(21.),
                height: length(19.),
            },
            border: Rect {
                left: length(1.),
                right: length(1.),
                top: length(1.),
                bottom: length(1.),
            },
            ..Default::default()
        };
        let h = s
            .append(
                s.root(),
                style.clone(),
                Visual::Panel(Ink::Rgb(0x765432), 0.),
            )
            .unwrap();
        let mut dec = Decoration {
            radii: [0., 3., 0., 0.],
            border: Some(Ink::Rgba(0)),
            ..Default::default()
        };
        s.set_decoration(h, dec.clone()).unwrap();
        let tri = vec![[0., 0.], [1., 0.], [1., 1.]];
        s.set_clip_polygon(h, Some(tri.clone())).unwrap();
        let check = |s: &mut Scene, want| {
            s.render().unwrap();
            assert_eq!(s.rotated_mask_size(h).is_some(), want);
        };
        check(&mut s, false);
        let rotate = Affine {
            degrees: 31.,
            ..Default::default()
        };
        s.set_transform(h, rotate).unwrap();
        check(&mut s, true);
        s.set_transform(
            h,
            Affine {
                scale: [1., 1.25],
                ..rotate
            },
        )
        .unwrap();
        check(&mut s, false);
        s.set_transform(h, rotate).unwrap();
        s.set_clip_polygon(h, Some(vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]))
            .unwrap();
        check(&mut s, false);
        s.set_clip_polygon(h, Some(tri)).unwrap();
        dec.radii = [3.; 4];
        s.set_decoration(h, dec.clone()).unwrap();
        check(&mut s, false);
        dec.radii = [0., 0., 4., 0.];
        dec.border = Some(Ink::Rgb(0xffffff));
        s.set_decoration(h, dec.clone()).unwrap();
        check(&mut s, false);
        dec.border = Some(Ink::Rgba(0));
        s.set_decoration(h, dec.clone()).unwrap();
        check(&mut s, true);
        style.border.left = length(0.);
        s.apply(vec![Change::Layout(h, Box::new(style.clone()))])
            .unwrap();
        check(&mut s, false);
        style.border = Rect {
            left: length(0.),
            right: length(0.),
            top: length(0.),
            bottom: length(0.),
        };
        s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
        check(&mut s, false);
    }
}
