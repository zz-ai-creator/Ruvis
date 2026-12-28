//! Preserve elliptical arcs until the image transform is known.
use super::{coverage, paint, vector};
use kurbo::Point;
use resvg::usvg;
use std::{boxed::Box, vec::Vec};
use tiny_skia as sk;

pub(super) fn retain(xml: &usvg::roxmltree::Document<'_>) -> Option<Box<str>> {
    let mut path = None;
    for n in xml
        .descendants()
        .filter(|n| n.is_element() && *n != xml.root_element())
    {
        match n.tag_name().name() {
            "g" => (),
            "path" if path.is_none() => path = n.attribute("d"),
            _ => return None,
        }
    }
    let d = path?;
    if d.len() > 16384 {
        return None;
    }
    // Compound linear contours share one winding mask. Keep single rectangles
    // on the rectangle path and leave non-arc curves to the general renderer.
    let compound = d.matches(['m', 'M']).nth(1).is_some()
        && !d.contains(['c', 'C', 's', 'S', 'q', 'Q', 't', 'T']);
    (d.contains(['a', 'A']) || compound).then(|| d.into())
}

fn single(g: &usvg::Group) -> Option<&usvg::Path> {
    if g.should_isolate() {
        return None;
    }
    match g.children() {
        [usvg::Node::Group(child)] => single(child),
        [usvg::Node::Path(p)]
            if p.is_visible()
                && p.stroke().is_none()
                && p.rendering_mode() == usvg::ShapeRendering::GeometricPrecision =>
        {
            Some(p)
        }
        _ => None,
    }
}

type P = [f32; 2];
fn quad(out: &mut Vec<P>, a: P, b: P, c: P) -> Option<()> {
    if ![a, b, c].iter().flatten().all(|v| v.abs() < 32768.) {
        return None;
    }
    coverage::analytic_quad(a, b, c, |p| out.push(p));
    Some(())
}

// Split SVG sweeps into rational quadratics of at most 120 degrees. Subdivide in angle until the
// device-space error of dropping its weight is below a quarter pixel.
fn arc(
    curves: &mut Vec<[P; 3]>,
    out: &mut Vec<P>,
    svg: kurbo::SvgArc,
    map: impl Fn(Point) -> P,
) -> Option<()> {
    let Some(a) = kurbo::Arc::from_svg_arc(&svg) else {
        out.push(map(svg.to));
        return Some(());
    };
    let (s, c) = a.x_rotation.sin_cos();
    let eval = |t: f64, w: f64| {
        let x = a.radii.x * t.cos() / w;
        let y = a.radii.y * t.sin() / w;
        map(a.center + kurbo::Vec2::new(c * x - s * y, s * x + c * y))
    };
    let mut n = (a.sweep_angle.abs() / (core::f64::consts::TAU / 3.))
        .ceil()
        .max(1.) as usize;
    // Bound the deviation of the initial conics before subdivision.
    // Halving the span quarters the chord-error bound.
    let initial = a.sweep_angle / n as f64;
    let weight = (initial * 0.5).cos();
    let mut bound = 0f32;
    for i in 0..n {
        let t = a.start_angle + initial * i as f64;
        let left = eval(t, 1.);
        let mid = eval(t + initial * 0.5, weight);
        let right = eval(t + initial, 1.);
        let err = |k: usize| left[k] - 2. * mid[k] + right[k];
        bound = bound.max(err(0).hypot(err(1)) * ((1. - weight) / (4. * (1. + weight))) as f32);
    }
    while bound > 0.25 {
        if n >= 128 {
            return None;
        }
        n *= 2;
        bound *= 0.25;
    }
    let step = a.sweep_angle / n as f64;
    let w = (step * 0.5).cos();
    let mut p = map(svg.from);
    for i in 0..n {
        let mid = eval(a.start_angle + step * (i as f64 + 0.5), w);
        let end = if i + 1 == n {
            map(svg.to)
        } else {
            eval(a.start_angle + step * (i + 1) as f64, 1.)
        };
        quad(out, p, mid, end)?;
        curves.push([p, mid, end]);
        p = end;
    }
    Some(())
}

fn contours(curves: &mut Vec<[P; 3]>, d: &str, t: sk::Transform) -> Option<Vec<Vec<P>>> {
    use svgtypes::PathSegment::*;
    let map = |p: Point| {
        let mut q = sk::Point::from_xy(p.x as f32, p.y as f32);
        t.map_point(&mut q);
        [q.x, q.y]
    };
    let mut paths = Vec::new();
    let mut line = Vec::new();
    let mut p = Point::ZERO;
    let mut start = p;
    let mut total = 0;
    let mut analytic = true;
    for (i, seg) in svgtypes::PathParser::from(d).enumerate() {
        if i >= 512 {
            return None;
        }
        let seg = seg.ok()?;
        let at = |x, y| {
            if seg.is_abs() {
                Point::new(x, y)
            } else {
                p + kurbo::Vec2::new(x, y)
            }
        };
        if let MoveTo { x, y, .. } = seg {
            if !line.is_empty() {
                paths.push(core::mem::take(&mut line))
            }
            start = at(x, y);
            p = start;
            line.push(map(p));
            continue;
        }
        if line.is_empty() {
            line.push(map(p))
        }
        let before = line.len();
        p = match seg {
            ClosePath { .. } => {
                if p != start {
                    curves.push([map(p), map(p), map(start)]);
                }
                paths.push(core::mem::take(&mut line));
                p = start;
                continue;
            }
            EllipticalArc {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
                ..
            } => {
                let to = at(x, y);
                arc(
                    curves,
                    &mut line,
                    kurbo::SvgArc {
                        from: p,
                        to,
                        radii: kurbo::Vec2::new(rx.abs(), ry.abs()),
                        x_rotation: x_axis_rotation.to_radians(),
                        large_arc,
                        sweep,
                    },
                    map,
                )?;
                to
            }
            CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
                ..
            } => {
                let to = at(x, y);
                // Degree reduction through the midpoint. Elevating the result
                // back to a cubic bounds the error by its control-point deltas.
                let [a, b, c, e] = [p, at(x1, y1), at(x2, y2), to].map(map);
                let control = [0, 1].map(|k| (3. * (b[k] + c[k]) - a[k] - e[k]) * 0.25);
                let delta = [0, 1].map(|k| (a[k] + 2. * control[k]) / 3. - b[k]);
                if delta[0].hypot(delta[1]) <= 0.25 {
                    curves.push([a, control, e]);
                } else {
                    analytic = false;
                }
                let mut edges = Vec::new();
                vector::flatten(
                    &mut edges,
                    [p, at(x1, y1), at(x2, y2), to].map(|q| {
                        let [x, y] = map(q);
                        sk::Point::from_xy(x, y)
                    }),
                    0,
                )
                .ok()?;
                line.extend(edges.into_iter().map(|[_, _, x, y]| [x, y]));
                to
            }
            Quadratic { x1, y1, x, y, .. } => {
                let to = at(x, y);
                curves.push([map(p), map(at(x1, y1)), map(to)]);
                quad(&mut line, map(p), map(at(x1, y1)), map(to))?;
                to
            }
            _ => {
                let to = match seg {
                    LineTo { x, y, .. } => at(x, y),
                    HorizontalLineTo { x, .. } => Point::new(at(x, 0.).x, p.y),
                    VerticalLineTo { y, .. } => Point::new(p.x, at(0., y).y),
                    _ => return None,
                };
                // Repeating the initial point marks a straight edge.
                curves.push([map(p), map(p), map(to)]);
                line.push(map(to));
                to
            }
        };
        total += line.len() - before;
        if total > 2048 {
            return None;
        }
    }
    if !line.is_empty() {
        paths.push(line)
    }
    if !analytic || curves.first().map(|q| q[0]) != curves.last().map(|q| q[2]) {
        curves.clear()
    }
    Some(paths)
}

// On a closed convex chain the implicit quadratic u^2-v gives a signed
// distance in pixels after normalization by its device-space gradient.
fn convex(arcs: &[[P; 3]], dst: &mut sk::Pixmap, src: sk::PremultipliedColorU8) -> Option<()> {
    if !(3..=64).contains(&arcs.len()) || dst.data().len() * arcs.len() > 4 * 1024 * 1024 {
        return None;
    }
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1]];
    let cross = |a: P, b: P| a[0] * b[1] - a[1] * b[0];
    let center = [0, 1].map(|k| arcs.iter().map(|q| q[0][k]).sum::<f32>() / arcs.len() as f32);
    let mut edges = Vec::new();
    for (i, &[a, b, c]) in arcs.iter().enumerate() {
        let next = arcs[(i + 1) % arcs.len()];
        if c != next[0] {
            return None;
        }
        let ab = sub(b, a);
        let ac = sub(c, a);
        if a == b {
            let length = ac[0].hypot(ac[1]);
            let sign = cross(ac, sub(center, a)).signum();
            if !length.is_normal() || arcs.iter().any(|q| cross(ac, sub(q[0], a)) * sign < 0.) {
                return None;
            }
            let normal = [-ac[1] * sign / length, ac[0] * sign / length];
            edges.push((a, sub(a, center), sub(c, center), sign, [0.; 2], normal));
            continue;
        }
        let det = cross(ab, ac);
        if !det.is_normal() {
            return None;
        }
        let sign = det.signum();
        for q in arcs {
            if cross(ab, sub(q[0], a)) * sign < 0. || cross(sub(c, b), sub(q[0], c)) * sign < 0. {
                return None;
            }
        }
        let v = [-ab[1] / det, ab[0] / det];
        let u = [v[0] + 0.5 * ac[1] / det, v[1] - 0.5 * ac[0] / det];
        edges.push((a, sub(a, center), sub(c, center), sign, u, v));
    }
    let w = dst.width() as usize;
    for (i, pixel) in dst.pixels_mut().iter_mut().enumerate() {
        let p = [(i % w) as f32 + 0.5, (i / w) as f32 + 0.5];
        let ray = sub(p, center);
        for &(a, l, r, sign, du, dv) in &edges {
            if cross(l, ray) * sign < 0. || cross(ray, r) * sign < 0. {
                continue;
            }
            let d = sub(p, a);
            let dot = |k: P| d[0] * k[0] + d[1] * k[1];
            let u = dot(du);
            let g = [0, 1].map(|k| 2. * u * du[k] - dv[k]);
            let coverage = (0.5 + (dot(dv) - u * u) / g[0].hypot(g[1])).clamp(0., 1.);
            *pixel = paint::source_over_a8(*pixel, src, (coverage * 255.).round() as u8);
            break;
        }
    }
    Some(())
}

// A single concave contour, like a compound fill, needs a winding
// scan. Rectangles and convex contours retain their existing rasterizers.
fn concave_polygon(path: &sk::Path, device: sk::Transform) -> Option<Vec<P>> {
    use sk::PathSegment::*;
    if !(5..=512).contains(&path.len()) {
        return None;
    }
    for (i, segment) in path.segments().enumerate() {
        match segment {
            MoveTo(_) if i == 0 => (),
            LineTo(_) if i + 1 < path.len() => (),
            Close if i + 1 == path.len() => (),
            _ => return None,
        }
    }
    let points = path.points();
    let mut turns = [false; 2];
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        let c = points[(i + 2) % points.len()];
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross != 0. {
            turns[usize::from(cross > 0.)] = true;
        }
    }
    if turns != [true, true] {
        return None;
    }
    points
        .iter()
        .map(|&p| {
            let mut p = p;
            device.map_point(&mut p);
            (p.x.abs() < 32768. && p.y.abs() < 32768.).then_some([p.x, p.y])
        })
        .collect()
}

pub(super) fn render(
    tree: &usvg::Tree,
    d: Option<&str>,
    t: sk::Transform,
    dst: &mut sk::Pixmap,
) -> Option<()> {
    if dst.width() > 4096 || dst.height() > 4096 {
        return None;
    }
    let polygon = d
        .is_none()
        .then(|| {
            let p = single(tree.root())?;
            concave_polygon(p.data(), t.pre_concat(p.abs_transform()))
        })
        .flatten();
    if d.is_none() && polygon.is_none() {
        let mut group = tree.root();
        while let [usvg::Node::Group(child)] = group.children() {
            if group.should_isolate() {
                return None;
            }
            group = child;
        }
        if group.should_isolate() || group.children().len() > 64 {
            return None;
        }
        // Validate the entire batch before painting so fallback starts clean.
        let mut rects = Vec::new();
        for node in group.children() {
            let usvg::Node::Path(p) = node else {
                return None;
            };
            if !p.is_visible()
                || p.stroke().is_some()
                || p.rendering_mode() != usvg::ShapeRendering::GeometricPrecision
            {
                return None;
            }
            let fill = p.fill()?;
            let usvg::Paint::Color(c) = fill.paint() else {
                return None;
            };
            let src = sk::ColorU8::from_rgba(c.red, c.green, c.blue, fill.opacity().to_u8())
                .premultiply();
            let device = t.pre_concat(p.abs_transform());

            if p.data().len() > 6 {
                return None;
            }
            let path = p.data().clone().transform(device)?;
            let [l, top, r, b] = super::primitives::effects::axis_rect(&path)?;
            if r - l < 1. || b - top < 1. {
                return None;
            }

            rects.push(([l, top, r, b], src));
        }
        for ([l, top, r, b], src) in rects {
            // Evaluate the nearest side of the transformed rectangle at each
            // pixel center. The two sides at a corner share a single mask.
            let w = dst.width() as usize;
            for y in top.floor() as usize..(b.ceil() as usize).min(dst.height() as usize) {
                let dy = (y as f32 + 1. - top).min(b - y as f32);
                for x in l.floor() as usize..(r.ceil() as usize).min(w) {
                    let dx = (x as f32 + 1. - l).min(r - x as f32);
                    let alpha = (dx.min(dy).clamp(0., 1.) * 255.).round() as u8;
                    let pixel = &mut dst.pixels_mut()[y * w + x];
                    *pixel = paint::source_over_a8(*pixel, src, alpha);
                }
            }
        }
        return Some(());
    }
    let p = single(tree.root())?;
    let fill = p.fill()?;
    let usvg::Paint::Color(c) = fill.paint() else {
        return None;
    };
    let src = sk::ColorU8::from_rgba(c.red, c.green, c.blue, fill.opacity().to_u8()).premultiply();
    let device = t.pre_concat(p.abs_transform());
    let mut curves = Vec::new();
    let paths = if let Some(polygon) = polygon {
        std::vec![polygon]
    } else {
        contours(&mut curves, d?, device)?
    };
    // convex checks closure on unsnapped curve endpoints. Scan conversion
    // quantizes the flattened endpoints and cannot determine closure.
    if paths.len() == 1 && convex(&curves, dst, src).is_some() {
        return Some(());
    }
    let refs: Vec<_> = paths.iter().map(Vec::as_slice).collect();
    let rule = match fill.rule() {
        usvg::FillRule::NonZero => sk::FillRule::Winding,
        usvg::FillRule::EvenOdd => sk::FillRule::EvenOdd,
    };
    let w = dst.width() as usize;
    coverage::polygon_rows([w, dst.height() as usize], &refs, rule, |y, row| {
        for (pixel, &a) in dst.pixels_mut()[y * w..].iter_mut().zip(row) {
            *pixel = paint::source_over_a8(*pixel, src, a);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw(body: &str) -> Option<sk::Pixmap> {
        let src = std::format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">{body}</svg>"#
        );
        let image = crate::ui::Image::svg(src.as_bytes()).unwrap();
        let crate::ui::Source::Vector(tree, _, d) = image.0.as_ref() else {
            panic!()
        };
        let mut dst = sk::Pixmap::new(6, 6)?;
        render(
            tree,
            d.as_deref(),
            sk::Transform::from_scale(0.6, 0.6),
            &mut dst,
        )?;
        Some(dst)
    }
    #[test]
    fn concave_linear_contours_use_one_scan_mask_in_either_direction() {
        let forward = draw(r#"<path d="M1 2H9L6 5L9 8H1Z"/>"#).unwrap();
        let reverse = draw(r#"<path d="M1 2V8H9L6 5L9 2Z"/>"#).unwrap();
        assert_eq!(forward.data(), reverse.data());
        // At scale 0.6 the horizontal edges land at 1.2 and 4.8.
        // Both are rounded to quarter-pixel subrows by the scan converter.
        for y in [1, 4] {
            assert_eq!(forward.pixel(2, y).unwrap().alpha(), 192);
        }
        assert_eq!(forward.pixel(2, 2).unwrap().alpha(), 255);
        assert_eq!(forward.pixel(5, 2).unwrap().alpha(), 0);
        assert!(draw(r#"<path d="M1 2H9L6 5L9 8H1"/>"#).is_none());
        assert!(draw(r#"<path d="M1 2H9L6 5L9 8H1Z" stroke="black"/>"#).is_none());
        assert!(draw(r#"<path d="M1 2H9L6 8Z"/>"#).is_none());
    }

    #[test]
    fn fractional_arc_closure_uses_the_curve_endpoints() {
        let xml = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><path d="M10 2a8 8 0 1 0 0 16 8 8 0 0 0 0-16"/></svg>"#;
        let image = super::super::Image::svg(xml).unwrap();
        let super::super::Source::Vector(tree, _, d) = image.0.as_ref() else {
            panic!()
        };
        let mut pm = sk::Pixmap::new(18, 18).unwrap();
        render(
            tree,
            d.as_deref(),
            sk::Transform::from_scale(0.9, 0.9),
            &mut pm,
        )
        .unwrap();
        for y in 0..18 {
            for x in 0..18 {
                assert_eq!(pm.pixel(x, y), pm.pixel(17 - x, 17 - y));
            }
        }
        let area = pm.pixels().iter().map(|p| p.alpha() as u32).sum::<u32>() as f32 / 255.;
        assert!((area - 163.5).abs() < 0.1);
    }
    #[test]
    fn compound_edges_keep_fractional_x_and_share_a_winding_mask() {
        let xml = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M6 2H14V10H6ZM2 12H18V18H2Z"/></svg>"#;
        let image = crate::ui::Image::svg(xml).unwrap();
        let crate::ui::Source::Vector(tree, _, d) = image.0.as_ref() else {
            panic!()
        };
        let mut dst = sk::Pixmap::new(16, 16).unwrap();
        render(
            tree,
            d.as_deref(),
            sk::Transform::from_scale(0.8, 0.8),
            &mut dst,
        )
        .unwrap();
        for (x, y, expected) in [
            (4, 2, 52),
            (1, 10, 102),
            (4, 1, 26),
            (1, 9, 51),
            (5, 1, 128),
            (5, 8, 0),
        ] {
            let a = dst.pixel(x, y).unwrap().alpha();
            assert!(a.abs_diff(expected) <= 1, "{x},{y}: {a}");
        }
        let hole = draw(r#"<path fill-rule="evenodd" d="M0 0H10V10H0ZM2 2H8V8H2Z"/>"#).unwrap();
        assert_eq!(hole.pixel(3, 3).unwrap().alpha(), 0);
        let solid = draw(r#"<path d="M0 0H10V10H0ZM2 2H8V8H2Z"/>"#).unwrap();
        assert_eq!(solid.pixel(3, 3).unwrap().alpha(), 255);
    }

    #[test]
    fn straight_sides_and_rounded_ends_share_one_convex_mask() {
        let xml = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><path d="M2 4c0-1.1.9-2 2-2h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/></svg>"#;
        let image = crate::ui::Image::svg(xml).unwrap();
        let crate::ui::Source::Vector(tree, _, d) = image.0.as_ref() else {
            panic!()
        };
        let mut dst = sk::Pixmap::new(12, 12).unwrap();
        render(tree, d.as_deref(), sk::Transform::identity(), &mut dst).unwrap();
        for (x, y, a) in [
            (5, 1, 0),
            (5, 2, 255),
            (1, 5, 0),
            (2, 5, 255),
            (5, 5, 255),
            (9, 2, 128),
            (2, 9, 128),
            (9, 9, 128),
        ] {
            assert!(
                dst.pixel(x, y).unwrap().alpha().abs_diff(a) <= 1,
                "{x},{y} {:?}",
                dst.pixel(x, y)
            );
        }
    }

    #[test]
    fn fractional_rectangle_has_one_coverage_mask() {
        let p = draw(r#"<path d="M3 3H7V7H3Z"/>"#).unwrap();
        assert_eq!(p.pixel(1, 1).unwrap().alpha(), 51);
        assert_eq!(p.pixel(1, 2).unwrap().alpha(), 51);
        assert_eq!(p.pixel(2, 2).unwrap().alpha(), 255);
        assert_eq!(p.pixel(4, 4).unwrap().alpha(), 51);
    }
    #[test]
    fn adjacent_rectangles_composite_in_source_order() {
        let p = draw(r#"<path fill="red" d="M0 0H4V10H0Z"/><path fill="blue" d="M4 0H10V10H4Z"/>"#)
            .unwrap();
        let edge = p.pixel(2, 2).unwrap();
        assert_eq!(edge.blue(), 153);
        assert_eq!(edge.red(), 41);
        assert_eq!(edge.alpha(), 194);
    }
    #[test]
    fn winding_reversal_keeps_disk() {
        let a = draw(r#"<path d="M10 5A5 5 0 1 1 0 5a5 5 0 0 1 10 0"/>"#).unwrap();
        let b = draw(r#"<path d="M10 5A5 5 0 1 0 0 5a5 5 0 0 0 10 0"/>"#).unwrap();
        assert_eq!(a.data(), b.data());
        assert_eq!(a.pixel(3, 3).unwrap().alpha(), 255);
        assert_eq!(a.pixel(0, 0).unwrap().alpha(), 37);
        assert_eq!(a.pixel(1, 0).unwrap().alpha(), 185);
    }
    #[test]
    fn wide_svg_arc_starts_with_two_conics_before_device_subdivision() {
        let mut curves = Vec::new();
        arc(
            &mut curves,
            &mut Vec::new(),
            kurbo::SvgArc {
                from: Point::new(4.5, 6.5),
                to: Point::new(10.45, 9.),
                radii: kurbo::Vec2::new(3.5, 3.5),
                x_rotation: 0.,
                large_arc: true,
                sweep: true,
            },
            |p| [1.5 * p.x as f32, 1.5 * p.y as f32],
        )
        .unwrap();
        assert_eq!(curves.len(), 4);
    }
    #[test]
    fn device_error_controls_quadratic_count() {
        let d = "M10 5 A5 5 0 0 1 0 5 A5 5 0 0 1 10 5Z";
        for (scale, expected) in [(0.6, 4), (2., 8), (5., 16)] {
            let mut arcs = Vec::new();
            contours(&mut arcs, d, sk::Transform::from_scale(scale, scale)).unwrap();
            assert_eq!(arcs.len(), expected);
        }
    }
    #[test]
    fn mixed_contour_cannot_lose_straight_edges() {
        let mut arcs = Vec::new();
        contours(
            &mut arcs,
            "M1 0 A1 1 0 0 1 -1 0 L0 -2 Z",
            sk::Transform::identity(),
        )
        .unwrap();
        assert_eq!(
            &arcs[arcs.len() - 2..],
            &[
                [[-1., 0.], [-1., 0.], [0., -2.]],
                [[0., -2.], [0., -2.], [1., 0.]]
            ]
        );
    }
    #[test]
    fn evenodd_and_group_transform() {
        let p=draw(r#"<g transform="translate(5 5)"><path fill-rule="evenodd" d="M5 0A5 5 0 1 1 -5 0a5 5 0 0 1 10 0 M3 0a3 3 0 1 1 -6 0a3 3 0 0 1 6 0"/></g>"#).unwrap();
        assert_eq!(p.pixel(3, 3).unwrap().alpha(), 0);
        assert!(p.pixel(3, 0).unwrap().alpha() > 200);
    }
    #[test]
    fn preserve_complex_renderer() {
        for body in [
            r#"<path stroke="red" d="M5 0a5 5 0 1 1 -5 5Z"/>"#,
            r#"<g opacity=".5"><path d="M5 0a5 5 0 1 1 -5 5Z"/></g>"#,
            r#"<path d="M5 0a5 5 0 1 1 -5 5Z"/><rect width="2" height="2"/>"#,
        ] {
            assert!(draw(body).is_none())
        }
    }
}
