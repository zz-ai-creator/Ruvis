//! Add the clipped tips missing from Skia's bevel fallback for a miter join.
use skia_safe as sk;

type Unit = [f64; 2];

fn tangent(a: sk::Point, b: sk::Point) -> Option<Unit> {
    let x = f64::from(b.x) - f64::from(a.x);
    let y = f64::from(b.y) - f64::from(a.y);
    let length = x.hypot(y);
    if length > 0. {
        Some([x / length, y / length])
    } else {
        None
    }
}

fn wedge(
    dst: &mut sk::PathBuilder,
    at: sk::Point,
    [ux, uy]: Unit,
    [vx, vy]: Unit,
    radius: f64,
    limit: f64,
) {
    // For a turn through 2a, the outer normals project cos(a) onto
    // the outward bisector. The ideal miter reaches radius / cos(a).
    // Half-vector lengths avoid cancellation near a full reversal.
    let cos = 0.5 * (ux + vx).hypot(uy + vy);
    if limit * cos >= 1. || limit <= cos {
        return;
    }
    let sin = 0.5 * (ux - vx).hypot(uy - vy);
    if sin == 0. {
        return;
    }
    // Advance along the two exterior tangent rays until they meet the
    // perpendicular clip plane at radius * limit. For a U-turn this
    // extends both sides in the incoming direction.
    let advance = radius * (limit - cos) / sin;
    let turn = ux * vy - uy * vx;
    let side = if turn < 0. { -radius } else { radius };
    let point =
        |x: f64, y: f64| sk::Point::new((f64::from(at.x) + x) as f32, (f64::from(at.y) + y) as f32);
    let mut points = [
        point(side * uy, -side * ux),
        point(side * uy + advance * ux, -side * ux + advance * uy),
        point(side * vy - advance * vx, -side * vx - advance * vy),
        point(side * vy, -side * vx),
    ];
    // All patches have the same winding so overlapping opposite turns
    // cannot cancel. Include the pivot to overlap the original bevel.
    if turn < 0. {
        points.reverse();
    }
    dst.move_to(at);
    for point in points {
        dst.line_to(point);
    }
    dst.close();
}

/// The input already includes dash breaks. Each move starts a fresh
/// contour, so cap geometry and its placement remain entirely Skia's.
pub(in crate::ui) fn clip(
    input: &sk::Path,
    outline: sk::Path,
    width: f32,
    miter_limit: f32,
) -> Option<sk::Path> {
    if !input.is_finite()
        || !outline.is_finite()
        || !width.is_finite()
        || width <= 0.
        || !miter_limit.is_finite()
    {
        return None;
    }
    let radius = f64::from(width) * 0.5;
    let limit = f64::from(miter_limit);
    let mut patches = sk::PathBuilder::new();
    let mut first = None;
    let mut previous = None;
    for segment in input.iter() {
        if segment.verb() == sk::PathVerb::Move {
            first = None;
            previous = None;
            continue;
        }
        // SkPathIter includes both endpoints of the closing line. For
        // Béziers the first distinct control gives the endpoint tangent,
        // also when the first derivative vanishes at a repeated control.
        let points = segment.points();
        let start = *points.first()?;
        let end = *points.last()?;
        if let Some(incoming) = points[1..].iter().find_map(|&p| tangent(start, p)) {
            let outgoing = points.iter().rev().skip(1).find_map(|&p| tangent(p, end))?;
            if let Some(prev) = previous {
                wedge(&mut patches, start, prev, incoming, radius, limit);
            } else {
                first = Some(incoming);
            }
            previous = Some(outgoing);
        }
        if segment.verb() == sk::PathVerb::Close {
            if let (Some(prev), Some(next)) = (previous, first) {
                wedge(&mut patches, end, prev, next, radius, limit);
            }
            previous = None;
            first = None;
        }
    }
    if patches.is_empty() {
        return Some(outline);
    }
    if !patches.is_finite() {
        return None;
    }
    // PathOps may return an even-odd path. The shared stroke outline is
    // consumed as nonzero by both drawing and hit testing.
    outline
        .op(&patches.detach(), sk::PathOp::Union)?
        .as_winding()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(path: &sk::Path, limit: f32) -> sk::Path {
        let mut paint = sk::Paint::default();
        paint
            .set_style(sk::PaintStyle::Stroke)
            .set_stroke_join(sk::PaintJoin::Miter)
            .set_stroke_miter(limit)
            .set_stroke_width(4.);
        let mut builder = sk::PathBuilder::new();
        assert!(sk::path_utils::fill_path_with_paint(
            path,
            &paint,
            &mut builder,
            None,
            None
        ));
        builder.detach()
    }

    #[test]
    fn clips_both_turn_directions_only_above_limit() {
        for x in [-10., 10.] {
            let path = sk::PathBuilder::new()
                .move_to((x, 20.))
                .line_to((0., 0.))
                .line_to((-x, 20.))
                .detach();
            let bevel = stroke(&path, 1.5);
            assert!(!bevel.contains((0., -2.5)));
            let result = clip(&path, bevel, 4., 1.5).unwrap();
            assert!(result.contains((0., -2.5)));
            assert!(!result.contains((0., -3.1)));
            let miter = stroke(&path, 4.);
            assert_eq!(clip(&path, miter.clone(), 4., 4.).unwrap(), miter);
        }
    }

    #[test]
    fn exact_reversal_has_a_finite_cut_perpendicular_to_the_tangent() {
        let path = sk::PathBuilder::new()
            .move_to((0., 0.))
            .line_to((10., 0.))
            .line_to((0., 0.))
            .detach();
        let result = clip(&path, stroke(&path, 1.5), 4., 1.5).unwrap();
        assert!(result.contains((12.9, 1.)));
        assert!(!result.contains((13.1, 1.)));
    }

    #[test]
    fn closing_join_preserves_the_hole_and_ignores_zero_length_edges() {
        for explicit in [false, true] {
            let mut path = sk::PathBuilder::new();
            path.move_to((0., 0.))
                .line_to((0., 0.))
                .line_to((10., 20.))
                .line_to((-10., 20.));
            if explicit {
                path.line_to((0., 0.));
            }
            let path = path.close().detach();
            let result = clip(&path, stroke(&path, 1.5), 4., 1.5).unwrap();
            assert!(result.contains((0., -2.5)));
            assert!(!result.contains((0., -3.1)));
            assert!(!result.contains((0., 10.)));
        }
    }

    #[test]
    fn curve_joins_use_tangents_and_do_not_bridge_dash_breaks() {
        let mut path = sk::PathBuilder::new();
        path.move_to((-24., 8.))
            .cubic_to((-8., 16.), (0., 0.), (0., 0.))
            .conic_to((5., 10.), (24., 8.), 0.8)
            .move_to((40., 20.))
            .line_to((50., 0.))
            .move_to((50., 0.))
            .quad_to((55., 10.), (74., 8.));
        let path = path.detach();
        let result = clip(&path, stroke(&path, 1.5), 4., 1.5).unwrap();
        assert!(result.contains((0., -2.5)));
        assert!(!result.contains((0., -3.1)));
        assert!(!result.contains((50., -2.5)));
    }
}
