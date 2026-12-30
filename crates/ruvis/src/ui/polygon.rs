use super::*;

type Pt = [f32; 2];
#[derive(PartialEq)]
pub(super) enum ClipPath {
    Polygon(Vec<Pt>),
    Inset([MotionLength; 4]),
}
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
pub(super) fn inset_edges(node: &Node, clip: &ClipPath, scale: f32) -> Option<[f32; 4]> {
    let poly = match clip {
        ClipPath::Inset([top, right, bottom, left]) => {
            let [x, y, r, b] = node.panel_edges(scale);
            let offset = |v: &MotionLength, size: f32| v.fraction.mul_add(size, v.px * scale);
            let x0 = x + offset(left, r - x);
            let y0 = y + offset(top, b - y);
            let x1 = r - offset(right, r - x);
            let y1 = b - offset(bottom, b - y);
            return Some(if x0 < x1 && y0 < y1 {
                [x0, y0, x1, y1]
            } else {
                [0.; 4]
            });
        }
        ClipPath::Polygon(poly) => poly,
    };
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
        self.replace_polygon_clip(h, points.map(ClipPath::Polygon));
        Ok(())
    }

    /// Clip this subtree to top, right, bottom and left offsets from the local
    /// border box. Resolve percentages at layout size before applying transforms.
    /// Negative values expand the clip. Crossing edges give an empty clip.
    /// None clears the current clip, including a polygon.
    pub fn set_clip_inset(
        &mut self,
        h: Handle,
        sides: Option<[MotionLength; 4]>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if sides.is_some_and(|s| {
            s.iter()
                .any(|v| !v.px.is_finite() || !v.fraction.is_finite() || v.fraction.abs() > 4096.)
        }) {
            return Err(Error::Invalid);
        }
        self.replace_polygon_clip(h, sides.map(ClipPath::Inset));
        Ok(())
    }

    /// Clip all painting and pointer hits for this subtree. This keeps its
    /// layout, keyboard focus and accessibility semantics. Replace the clip
    /// with [Self::set_clip_polygon] or pass `None` there to clear it.
    pub fn set_empty_clip(&mut self, h: Handle) -> Result<(), Error> {
        self.check(h)?;
        // The public polygon API only accepts nondegenerate shapes.
        self.replace_polygon_clip(h, Some(ClipPath::Polygon(Vec::new())));
        Ok(())
    }

    fn replace_polygon_clip(&mut self, h: Handle, points: Option<ClipPath>) {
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
    fn inset_resolves_each_axis_on_resize_before_transform_and_hit_test() {
        assert!(CAPABILITIES.contains(&("clip-inset", 1)));
        let mut s = Scene::new(160, 96, 1.).unwrap();
        let style = Style {
            position: Position::Absolute,
            size: Size {
                width: percent(0.5),
                height: percent(0.5),
            },
            ..Default::default()
        };
        let h = s
            .append(s.root(), style, Visual::Panel(Ink::Rgb(0), 0.))
            .unwrap();
        s.control(h, "target", Role::Button).unwrap();
        let sides = [
            MotionLength {
                fraction: 1.,
                px: -8.,
            },
            MotionLength::px(8.),
            MotionLength::px(4.),
            MotionLength {
                fraction: 0.25,
                px: 4.,
            },
        ];
        s.set_clip_inset(h, Some(sides)).unwrap();
        for (w, hgt, scale, tx) in [
            (160, 96, 1., 0.),
            (200, 120, 1.25, 0.),
            (288, 192, 1.5, 8.),
            (320, 192, 2., 4.),
        ] {
            s.resize(w, hgt, scale).unwrap();
            s.set_transform(
                h,
                Affine {
                    translate: [tx, 0.],
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            let sx = (tx * scale) as i32;
            let end = hgt as i32 / 2;
            let left = sx + w as i32 / 8 + (4. * scale) as i32;
            let right = sx + w as i32 / 2 - (8. * scale) as i32;
            let top = end - (8. * scale) as i32;
            let bottom = end - (4. * scale) as i32;
            for y in top - 1..=bottom {
                for x in left - 1..=right {
                    let visible = (left..right).contains(&x) && (top..bottom).contains(&y);
                    assert_eq!(
                        s.hit_test(x, y) == Some(h),
                        visible,
                        "hit {x},{y} at {scale}"
                    );
                    assert_eq!(
                        s.pixels()[y as usize * w as usize + x as usize],
                        if visible { 0 } else { 0xffffff },
                        "pixel {x},{y} at {scale}"
                    );
                }
            }
        }
        s.set_clip_inset(h, Some([MotionLength::fraction(0.5); 4]))
            .unwrap();
        assert!(matches!(
            s.set_clip_inset(h, Some([MotionLength::px(f32::NAN); 4])),
            Err(Error::Invalid)
        ));
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&px| px == 0xffffff));
        assert_ne!(s.hit_test(40, 40), Some(h));
        s.set_clip_inset(h, Some([MotionLength::px(-1.); 4]))
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.hit_test(40, 40), Some(h));
        assert_eq!(s.pixels()[40 * 320 + 40], 0);
        s.set_empty_clip(h).unwrap();
        s.render().unwrap();
        assert_ne!(s.hit_test(40, 40), Some(h));
        s.set_clip_inset(h, None).unwrap();
        s.render().unwrap();
        assert_eq!(s.hit_test(40, 40), Some(h));
    }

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
            assert!(matches!(&s.polygons[&h], ClipPath::Polygon(p) if p.is_empty()));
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
