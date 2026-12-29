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
