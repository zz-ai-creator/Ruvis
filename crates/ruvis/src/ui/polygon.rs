use super::*;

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
    !poly.is_empty() && edges(poly).all(|(a, b)| cross(sub(b, a), sub(p, a)) >= 0.)
}

/// Resolve a rectangular clip against the layout box, before integer scissoring.
/// The caller has already validated convexity, winding and distinct points.
pub(super) fn inset_edges(node: &Node, poly: &[Pt], scale: f32) -> Option<[f32; 4]> {
    if node.transformed
        || poly.len() != 4
        || !edges(poly).all(|(a, b)| a[0] == b[0] || a[1] == b[1])
    {
        return None;
    }
    let [l, t, r, b] = node.panel_edges(scale);
    let [x, y] = poly[0];
    let [u, v] = poly[2];
    Some([
        l + x.min(u) * (r - l),
        t + y.min(v) * (b - t),
        l + x.max(u) * (r - l),
        t + y.max(v) * (b - t),
    ])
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
        self.replace_polygon_clip(h, points);
        Ok(())
    }

    /// Clip all painting and pointer hits for this subtree. This keeps its
    /// layout, keyboard focus and accessibility semantics. Replace the clip
    /// with [Self::set_clip_polygon] or pass `None` there to clear it.
    pub fn set_empty_clip(&mut self, h: Handle) -> Result<(), Error> {
        self.check(h)?;
        // The public polygon API only accepts nondegenerate shapes.
        self.replace_polygon_clip(h, Some(Vec::new()));
        Ok(())
    }

    fn replace_polygon_clip(&mut self, h: Handle, points: Option<Vec<Pt>>) {
        if self.polygons.get(&h) == points.as_ref() {
            return;
        }
        let had = self.has_field_viewport(h);
        let old = self.effect_extent(h);
        if let Some(poly) = points {
            self.polygons.insert(h, poly);
        } else {
            self.polygons.remove(&h);
        }
        self.invalidate_effect(h, old, had);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taffy::prelude::*;

    #[test]
    fn empty_clip_is_distinct_from_clear_and_invalid_polygons() {
        assert!(CAPABILITIES.contains(&("empty-clip", 1)));
        assert!(!contains(&[], [0.5, 0.5]));
        let mut s = Scene::new(100, 80, 1.).unwrap();
        let style = Style {
            size: Size::length(16.),
            ..Default::default()
        };
        let h = s
            .append(s.root(), style, Visual::Panel(Ink::Rgb(0), 0.))
            .unwrap();
        s.render().unwrap();
        let original = s.pixels().to_vec();
        assert_eq!(original[0], 0);
        s.set_empty_clip(h).unwrap();
        for invalid in [
            Vec::new(),
            vec![[0., 0.], [1., 0.], [1., 0.]],
            vec![[0., 0.], [0.5, 0.5], [1., 1.]],
        ] {
            assert!(matches!(
                s.set_clip_polygon(h, Some(invalid)),
                Err(Error::Invalid)
            ));
            assert!(s.polygons[&h].is_empty());
        }
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&v| v == 0xffffff));
        s.set_clip_polygon(h, None).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels(), original);
        s.set_empty_clip(h).unwrap();
        s.remove(h).unwrap();
        assert!(!s.polygons.contains_key(&h));
        assert!(matches!(s.set_empty_clip(h), Err(Error::Stale)));
    }

    #[test]
    fn empty_clip_preserves_layout_keyboard_and_semantics_and_repaints_locally() {
        let mut s = Scene::new(160, 96, 1.).unwrap();
        s.set_gpu_effects(true);
        let style = |w| Style {
            size: Size {
                width: length(w),
                height: length(24.),
            },
            ..Default::default()
        };
        let parent = s
            .append(s.root(), style(48.), Visual::Panel(Ink::Rgb(0xff0000), 0.))
            .unwrap();
        let child = s
            .append(parent, style(24.), Visual::Panel(Ink::Rgb(0), 0.))
            .unwrap();
        s.control(parent, "Group", Role::Button).unwrap();
        s.control(child, "Action", Role::Button).unwrap();
        // Keep both frames on the compositing path. The child's full clip
        // must never reopen an empty ancestor clip.
        let rect = vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        s.set_clip_polygon(child, Some(rect)).unwrap();
        s.render().unwrap();
        let full = s.pixels().to_vec();
        let bounds = s.layout_bounds(child).unwrap().unwrap();
        assert_eq!(bounds, [0., 0., 24., 24.]);
        assert_eq!(s.hit_test(12, 12), Some(child));
        assert_eq!(s.hit_test(36, 12), Some(parent));
        assert_eq!(full[12 * 160 + 12], 0);
        assert_eq!(full[12 * 160 + 36], 0xff0000);

        s.set_empty_clip(parent).unwrap();
        let damage = s.render().unwrap().damage.unwrap();
        assert!(
            damage.edges()[2] < 160 && damage.edges()[3] < 96,
            "{damage:?}"
        );
        assert!(s.pixels().iter().all(|&v| v == 0xffffff));
        assert_eq!(s.hit_test(12, 12), None);
        assert_eq!(s.hit_test(36, 12), None);
        assert_eq!(s.layout_bounds(child).unwrap(), Some(bounds));
        assert!(!s.accessibility_hidden(child));
        assert_eq!(s.semantics(child), Some(("Action", &Role::Button)));
        s.set_empty_clip(parent).unwrap();
        assert!(s.render().unwrap().damage.is_none());

        let half = vec![[0., 0.], [0.5, 0.], [0.5, 1.], [0., 1.]];
        s.set_clip_polygon(parent, Some(half)).unwrap();
        s.render().unwrap();
        assert_eq!(s.hit_test(12, 12), Some(child));
        assert_eq!(s.hit_test(36, 12), None);
        assert_eq!(s.pixels()[12 * 160 + 12], 0);
        assert_eq!(s.pixels()[12 * 160 + 36], 0xffffff);

        s.set_empty_clip(parent).unwrap();
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&v| v == 0xffffff));
        s.set_clip_polygon(parent, None).unwrap();
        let damage = s.render().unwrap().damage.unwrap();
        assert!(
            damage.edges()[2] < 160 && damage.edges()[3] < 96,
            "{damage:?}"
        );
        assert_eq!(s.pixels(), full);

        s.set_empty_clip(parent).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(child));
        assert_eq!(s.dispatch(Input::Activate), Some(child));
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&v| v == 0xffffff));
        s.set_clip_polygon(parent, None).unwrap();
        s.render().unwrap();
        assert_eq!(s.focused(), Some(child));
    }
}
