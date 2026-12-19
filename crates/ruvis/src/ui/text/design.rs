//! TrueType design-space outlines for grayscale strikes.
use read_fonts::{
    FontRef, TableProvider,
    tables::{
        glyf::{Glyph, PointFlags, PointMarker, outline::outline_to_path},
        gvar::DeltaBuffers,
    },
    types::{F2Dot14, Fixed, GlyphId, Point},
};
use resvg::tiny_skia as sk;
use std::{vec, vec::Vec};
struct Pen(sk::PathBuilder);
impl read_fonts::model::glyph::outline::PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y)
    }
    fn quad_to(&mut self, x: f32, y: f32, u: f32, v: f32) {
        self.0.quad_to(x, -y, u, -v)
    }
    fn curve_to(&mut self, x: f32, y: f32, u: f32, v: f32, a: f32, b: f32) {
        self.0.cubic_to(x, -y, u, -v, a, -b)
    }
    fn close(&mut self) {
        self.0.close()
    }
}
pub(in crate::ui) fn instance(
    bytes: &[u8],
    index: u32,
    id: u16,
    coords: &[i16],
    size: f32,
    grid_fit: bool,
) -> Option<sk::Path> {
    let font = FontRef::from_index(bytes, index).ok()?;
    let units = font.head().ok()?.units_per_em();
    if !(16..=16384).contains(&units) {
        return None;
    }
    let coords: Vec<_> = if coords.iter().any(|&v| v != 0) {
        coords.iter().copied().map(F2Dot14::from_bits).collect()
    } else {
        Vec::new()
    };
    let scalars = optical_scalars(&font, &coords, size).unwrap_or_default();
    let mut strike = Strike {
        scalars,
        font,
        coords,
        scale: size / f32::from(units),
        grid_fit,
        pen: Pen(sk::PathBuilder::new()),
        remaining: 65536,
    };
    strike.append(GlyphId::new(id as u32), Point::default(), 0)?;
    strike.pen.0.finish()
}

struct Strike<'a> {
    font: FontRef<'a>,
    coords: Vec<F2Dot14>,
    scalars: Vec<Fixed>,
    scale: f32,
    grid_fit: bool,
    pen: Pen,
    remaining: usize,
}
impl Strike<'_> {
    fn append(&mut self, gid: GlyphId, origin: Point<f32>, depth: usize) -> Option<()> {
        use read_fonts::tables::glyf::{Anchor, CompositeGlyphFlags};
        // Reject cycles and bound the total expanded point/component count.
        if depth > 16 {
            return None;
        }
        self.remaining = self.remaining.checked_sub(1)?;
        let glyph = self
            .font
            .loca(None)
            .ok()?
            .get(gid, &self.font.glyf().ok()?)?
            .into_glyph()?;
        let var = if self.coords.is_empty() {
            None
        } else {
            self.font.gvar().ok()?.glyph_variation_data(gid).ok()?
        };
        let mut dense = false;
        if let Some(var) = &var {
            let mut active = var.active_tuples_at(&self.coords);
            if let Some((tuple, _)) = active.next() {
                if active.next().is_some() {
                    return None;
                }
                dense = tuple.has_deltas_for_all_points();
            }
        }
        let g = match glyph {
            Glyph::Simple(g) => g,
            Glyph::Composite(g) => {
                // Point anchors, non-identity transforms and independent metrics
                // require additional placement rules. Fall back for the entire glyph.
                if !g
                    .components()
                    .any(|part| part.flags.contains(CompositeGlyphFlags::USE_MY_METRICS))
                {
                    return None;
                }
                let n = g.components().count();
                if n > self.remaining {
                    return None;
                }
                let mut offsets = vec![Point::<f32>::default(); n + 4];
                if let Some(var) = var {
                    var.composite_deltas_with_scalars(&self.coords, &self.scalars, &mut offsets)?;
                }
                if offsets[n].x != 0. {
                    return None;
                }
                for (part, delta) in g.components().zip(offsets) {
                    let Anchor::Offset { x, y } = part.anchor else {
                        return None;
                    };
                    if part.transform != Default::default() {
                        return None;
                    }
                    let offset = Point::new(f32::from(x), f32::from(y)) + delta.map(f32::round);
                    let offset = component_offset(
                        offset,
                        self.scale,
                        self.grid_fit,
                        part.flags.contains(CompositeGlyphFlags::ROUND_XY_TO_GRID),
                    );
                    self.append(part.glyph, origin + offset, depth + 1)?;
                }
                return Some(());
            }
        };
        self.remaining = self.remaining.checked_sub(g.num_points())?;
        let n = g.num_points();
        // Include four phantom points for gvar interpolation.
        let mut points = vec![Point::<f32>::default(); n + 4];
        let mut flags = vec![PointFlags::default(); n + 4];
        g.read_points_fast(&mut points[..n], &mut flags[..n]).ok()?;
        let contours: Vec<_> = g.end_pts_of_contours().iter().map(|v| v.get()).collect();
        let mut deltas = vec![Point::<f32>::default(); n + 4];
        if let Some(var) = var {
            var.simple_deltas_with_scalars(
                &self.coords,
                &self.scalars,
                &points,
                &mut flags,
                &contours,
                &mut DeltaBuffers {
                    deltas: &mut deltas,
                    iup: &mut vec![Point::default(); n + 4],
                },
            )?;
        }
        if deltas[n].x != 0. {
            return None;
        }
        for i in 0..n {
            let explicit = dense || flags[i].has_marker(PointMarker::HAS_DELTA);
            let delta = deltas[i].map(|v| design_delta(v, explicit));
            points[i] =
                (points[i] + delta).map(|v| device_coord(v, self.scale, self.grid_fit)) + origin;
        }

        outline_to_path(
            &points[..n],
            &flags[..n],
            &contours,
            Default::default(),
            &mut self.pen,
        )
        .then_some(())?;
        Some(())
    }
}

// Convert component offsets separately from contour points. A symmetric
// grid-fitted strike preserves 1/16 pixel horizontally and whole rows
// vertically. Half steps round toward positive infinity, including negatives.
fn component_offset(offset: Point<f32>, scale: f32, grid_fit: bool, round: bool) -> Point<f32> {
    let px = offset.map(|v| device_coord(v, scale, grid_fit));
    if !grid_fit || !round {
        return px;
    }
    Point::new((px.x * 16. + 0.5).floor() / 16., (px.y + 0.5).floor())
}

#[test]
fn component_translation_respects_flags_and_signed_ties() {
    let scale = 1. / 64.;
    let offset = Point::new(-2., 32.);
    assert_eq!(
        component_offset(offset, scale, true, true),
        Point::new(0., 1.)
    );
    assert_eq!(
        component_offset(Point::new(2., -32.), scale, true, true),
        Point::new(1. / 16., 0.)
    );
    assert_eq!(
        component_offset(offset, scale, false, true),
        Point::new(-2. / 64., 0.5)
    );
    assert_eq!(
        component_offset(offset, scale, true, false),
        Point::new(-2. / 64., 0.5)
    );
}

// Fill masks use 26.6 coordinates before constructing implicit midpoints.
// Geometric stroking needs the original scaled outline until stroke expansion.
fn device_coord(value: f32, scale: f32, grid_fit: bool) -> f32 {
    let px = value * scale;
    if grid_fit {
        (px * 64. + 0.5).floor() / 64.
    } else {
        px
    }
}

// Round explicit gvar displacements in design units but truncate interpolated ones.
fn design_delta(delta: f32, explicit: bool) -> f32 {
    if explicit {
        delta.round()
    } else {
        delta.trunc()
    }
}

#[test]
fn interpolated_displacements_truncate_in_both_directions() {
    for sign in [-1., 1.] {
        assert_eq!(design_delta(sign * 2.75, true), sign * 3.);
        assert_eq!(design_delta(sign * 2.75, false), sign * 2.);
    }
}

#[test]
fn only_fill_snaps_design_points_before_outline_construction() {
    let scale = 18. / 2048.;
    assert_eq!(device_coord(173., scale, true), 97. / 64.);
    assert_eq!(device_coord(173., scale, false), 173. * scale);
    assert_eq!(device_coord(-173., scale, true), -97. / 64.);
}
// Shaping stores normalized 2.14 coordinates. For a single optical-size
// axis recover the original 16.16 value before interpolating gvar deltas.
// Leave other tuples to the font reader, including intermediate ranges.
fn optical_scalars(font: &FontRef<'_>, coords: &[F2Dot14], size: f32) -> Option<Vec<Fixed>> {
    let mut active = coords
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != F2Dot14::ZERO);
    let (i, &value) = active.next()?;
    if active.next().is_some() {
        return None;
    }
    let axis = font.fvar().ok()?.axes().ok()?.get(i)?;
    if axis.axis_tag() != read_fonts::types::Tag::new(b"opsz") {
        return None;
    }
    let mut precise = axis.normalize(Fixed::from_f64(f64::from(size)));
    if let Ok(avar) = font.avar() {
        if avar.version().major != 1 {
            return None;
        }
        precise = avar.axis_segment_maps().get(i)?.ok()?.apply(precise);
    }
    if precise.to_f2dot14() != value || precise == value.to_fixed() {
        return None;
    }
    let gvar = font.gvar().ok()?;
    let shared = gvar.shared_tuples().ok()?.tuples();
    let mut scalars = vec![read_fonts::tables::variations::NOT_COMPUTED; shared.len()];
    for (j, scalar) in scalars.iter_mut().enumerate() {
        let peak = shared.get(j).ok()?;
        if peak.len() != coords.len()
            || (0..peak.len()).any(|k| k != i && peak.get(k) != Some(F2Dot14::ZERO))
        {
            continue;
        }
        let limit = peak.get(i)?.to_fixed();
        if limit != Fixed::ZERO
            && (limit > Fixed::ZERO) == (precise > Fixed::ZERO)
            && precise.abs() <= limit.abs()
        {
            *scalar = precise / limit;
        }
    }
    Some(scalars)
}

#[test]
fn negative_half_steps_round_towards_positive_coordinates() {
    assert_eq!(device_coord(-1., 1. / 128., true), 0.);
    assert_eq!(device_coord(-3., 1. / 128., true), -1. / 64.);
    assert_eq!(device_coord(1., 1. / 128., true), 1. / 64.);
}
