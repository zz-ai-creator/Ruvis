//! Small, convex SVG fills. The software path scan and Ganesh's convex
//! shader disagree most at subpixel arcs. Keep Skia's parsed path and
//! convert its conics to quadratics at the final device scale. A shared
//! RuntimeEffect evaluates their signed distance on both surfaces.
use super::super::skia_cpu::contour;
use skia_safe::{self as sk, PathVerb, Point};
use std::vec::Vec;

pub(super) struct Fill {
    geometry: Geometry,
    color: sk::Color,
}

enum Geometry {
    Rect(sk::Rect),
    ControlBounds(sk::Rect),
    Curves(Vec<(Edge, Option<f32>)>),
}

// Allow only a single flat fill, with no transform, stroke, style, paint
// server, clipping or other compositing. All other documents use the
// unmodified SVG picture. A single-child group without attributes
// cannot introduce presentation or alter the rectangle's geometry.
pub(super) fn simple(root: roxmltree::Node<'_, '_>) -> bool {
    root.attributes()
        .all(|a| a.namespace().is_none() && matches!(a.name(), "viewBox" | "width" | "height"))
        && root.first_element_child().is_some_and(|mut path| {
            while path.has_tag_name("g") {
                if path.attributes().len() != 0 || path.next_sibling_element().is_some() {
                    return false;
                }
                let Some(child) = path.first_element_child() else {
                    return false;
                };
                path = child;
            }
            let attributes: &[&str] = match path.tag_name().name() {
                "path" => &["d", "fill"],
                "rect" => &["x", "y", "width", "height", "fill"],
                "polygon" => &["points", "fill"],
                _ => return false,
            };
            path.next_sibling_element().is_none()
                && path.first_element_child().is_none()
                && path
                    .attributes()
                    .all(|a| a.namespace().is_none() && attributes.contains(&a.name()))
        })
}

const LIMIT: usize = 16;
type Edge = [Point; 3];

impl Fill {
    pub(super) fn from_svg(root: &sk::svg::Svg, [w, h]: [f32; 2], em: f32) -> Option<Self> {
        use sk::svg::TypedNode as Node;
        if *root.view_box()? != sk::Rect::from_wh(w, h) {
            return None;
        }
        let ink =
            |f: Option<&sk::svg::Paint>| f.map_or(Some(sk::Color::BLACK), |paint| paint.color());
        let mut node = root.children_typed().pop()?;
        let grouped = matches!(node, Node::G(_));
        while let Node::G(group) = &node {
            node = group.children_typed().pop()?;
        }
        let (path, color) = match node {
            Node::Path(p) => (p.path().clone(), ink(p.fill())?),
            Node::Polygon(p) => (
                sk::Path::polygon(p.points(), true, None, None),
                ink(p.fill())?,
            ),
            Node::Rect(r) => {
                let rect = sk::Rect::from_xywh(
                    super::length(r.x(), w, em),
                    super::length(r.y(), h, em),
                    super::length(r.width(), w, em),
                    super::length(r.height(), h, em),
                );
                if rect.is_empty() {
                    return None;
                }
                (sk::Path::rect(rect, None), ink(r.fill())?)
            }
            _ => return None,
        };
        if color.a() != 255 || path.count_verbs() > LIMIT + 2 || !path.is_finite() {
            return None;
        }
        let b = path.bounds();
        use sk::Contains;
        let viewport = sk::Rect::from_wh(w, h);
        if !viewport.contains(*b) {
            // Clipping control points before scan conversion can subdivide
            // a conic even when the curve itself never reaches the clip.
            if grouped
                || path.conic_weights().is_empty()
                || !viewport.contains(path.compute_tight_bounds())
            {
                return None;
            }
            return Some(Self {
                geometry: Geometry::ControlBounds(*b),
                color,
            });
        }
        if !path.is_convex() {
            return None;
        }
        let geometry = if let Some((rect, _, _)) = path.is_rect() {
            Geometry::Rect(rect)
        } else if !grouped && !path.conic_weights().is_empty() {
            Geometry::Curves(outline(&path)?)
        } else {
            return None;
        };
        Some(Self { geometry, color })
    }

    pub(super) fn draw(
        &self,
        canvas: &sk::Canvas,
        [w, h]: [f32; 2],
        original: &sk::Picture,
    ) -> Option<()> {
        let m = canvas.local_to_device_as_3x3();
        let sx = m.scale_x();
        let sy = m.scale_y();
        // Bound the per-pixel fan evaluation and the clip mask footprint.
        if !m.is_scale_translate() || sx <= 0. || sy <= 0. || w * sx > 256. || h * sy > 256. {
            return None;
        }
        let viewport = sk::Rect::from_wh(w, h);
        let (shader, parts) = match &self.geometry {
            Geometry::ControlBounds(b) => {
                if m.translate_x().fract() != 0. || m.translate_y().fract() != 0. {
                    return None;
                }
                // Resolve the control extent once in device pixels. Passing
                // it through local units can round the shader up a second time.
                let dx = (-b.left * sx).max(0.).ceil();
                let dy = (-b.top * sy).max(0.).ceil();
                let tw = dx + (b.right.max(w) * sx).ceil();
                let th = dy + (b.bottom.max(h) * sy).ceil();
                if tw > 256. || th > 256. {
                    return None;
                }
                let tile = sk::Rect::from_wh(tw, th);
                let mut recorder = sk::PictureRecorder::new();
                let layer = recorder.begin_recording(tile, false);
                layer.translate((dx, dy));
                layer.scale((sx, sy));
                original.playback(layer);
                let picture = recorder.finish_recording_as_picture(None)?;
                let shader = picture.to_shader(None, sk::FilterMode::Nearest, None, &tile);
                let restore = canvas.save();
                canvas.clip_rect(viewport, None, false);
                canvas.reset_matrix();
                canvas.translate((m.translate_x() - dx, m.translate_y() - dy));
                canvas.draw_rect(tile, sk::Paint::default().set_shader(shader));
                canvas.restore_to_count(restore);
                return Some(());
            }
            Geometry::Rect(r) => {
                // A web SVG fill uses the closest device edge at a corner.
                // Keep thin shapes on the DOM path when opposite ramps overlap.
                if r.width() * sx < 1. || r.height() * sy < 1. {
                    return None;
                }
                (contour::scaled(sk::RRect::new_rect(*r), canvas)?, None)
            }
            Geometry::Curves(path) => shader(&segments(path, sx, sy)?, sx, sy)?,
        };
        if let Some(mask) = parts {
            // Preserve the DOM operation outside conic sectors. Evaluate
            // both sides of the partition using the same shader, avoiding
            // mismatched edge rounding under partial damage.
            let save = canvas.save();
            canvas.clip_rect(viewport, None, false);
            canvas.clip_shader(mask, sk::ClipOp::Difference);
            // Rasterize the picture at the full viewport extent. Passing a
            // narrower damage clip into Skia's path scan can retessellate
            // a polynomial segment that crosses a tile boundary.
            let source = original.to_shader(None, sk::FilterMode::Nearest, None, &viewport);
            canvas.draw_rect(viewport, sk::Paint::default().set_shader(source));
            canvas.restore_to_count(save);
        }
        contour::shade(canvas, viewport, self.color, shader);
        Some(())
    }
}

fn outline(path: &sk::Path) -> Option<Vec<(Edge, Option<f32>)>> {
    let mut edges = Vec::with_capacity(LIMIT);
    let mut first = None;
    let mut last = None;
    // Sharp corners have join coverage outside the two adjoining curves.
    // Use the original picture unless every tangent is continuous.
    let smooth = |a: Point, b: Point| a.dot(b) > 0. && a.cross(b).abs() <= 1e-5 * a.dot(b);
    for (i, rec) in path.iter().enumerate() {
        let pts = rec.points();
        if pts.len() >= 2 && !(rec.verb() == PathVerb::Close && pts[0] == pts[1]) {
            let start = pts[1] - pts[0];
            if last.is_some_and(|prev| !smooth(prev, start)) {
                return None;
            }
            first.get_or_insert(start);
            last = Some(pts[pts.len() - 1] - pts[pts.len() - 2]);
        }
        match (rec.verb(), pts) {
            (PathVerb::Move, _) if i == 0 => (),
            (PathVerb::Close, &[a, c]) if a == c => (),
            (PathVerb::Line | PathVerb::Close, &[a, c])
            | (PathVerb::Quad, &[a, _, c])
            | (PathVerb::Cubic, &[a, _, _, c]) => edges.push(([a, a, c], None)),
            (PathVerb::Conic, &[a, b, c]) => edges.push(([a, b, c], Some(rec.conic_weight()))),
            _ => return None,
        }
    }
    (edges.len() >= 3 && edges[0].0[0] == edges.last()?.0[2] && smooth(last?, first?))
        .then_some(edges)
}

fn segments(path: &[(Edge, Option<f32>)], sx: f32, sy: f32) -> Option<Vec<Edge>> {
    let mut edges = Vec::with_capacity(LIMIT);
    for &(points, weight) in path {
        let [a, b, c] = points.map(|p| Point::new(p.x * sx, p.y * sy));
        if let Some(w) = weight {
            // Each subdivision quarters the device-space bound on
            // dropping the conic weight (SkConic::computeQuadPOW2).
            let mut error = (a - b * 2. + c).length() * (1. - w).abs() / (4. * (1. + w));
            let mut pow = 0;
            while error > 0.25 {
                pow += 1;
                if (1 << pow) + edges.len() > LIMIT {
                    return None;
                }
                error *= 0.25;
            }
            let mut pts = [Point::default(); 2 * LIMIT + 1];
            let count = sk::Path::convert_conic_to_quads(a, b, c, w, &mut pts, pow)?;
            for j in 0..count {
                edges.push([pts[2 * j], pts[2 * j + 1], pts[2 * j + 2]]);
            }
        } else {
            edges.push([a, b, c]);
        }
        if edges.len() > LIMIT {
            return None;
        }
    }
    Some(edges)
}

std::thread_local! {
    static FILL: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float2 scale, center;
        uniform float partition;
        uniform float4 wedge[16], gradient[16];
        half4 main(float2 xy) {
            float2 ray = xy * scale - center;
            for (int i=0; i<16; ++i) {
                float4 e = wedge[i];
                if (all(equal(e, float4(0)))) break;
                if (e.x*ray.y < e.y*ray.x || ray.x*e.w < ray.y*e.z) continue;
                if (partition > 0) return half4(1);
                float2 d = ray - e.xy;
                float2 du = gradient[i].xy, dv = gradient[i].zw;
                float u = dot(d, du);
                float v = dot(d, dv);
                // Inside the fan triangle the chord separates the interior
                // from the curved strip. Use signed distances to the two
                // endpoint tangents (v=0 and v=2u-1) on this side.
                if (v >= u) {
                    float da = v / length(dv);
                    float dc = (1 - 2*u + v) / length(dv - 2*du);
                    return half4(clamp(0.5 + min(da, dc), 0, 1));
                }
                float slope = length(2*u*du - dv);
                float alpha = clamp(0.5 + (v - u*u) / slope, 0, 1);
                return half4(alpha);
            }
            return half4(0);
        }
        "#, None).ok();
}

// Use a fan with one sector per edge. In that sector the boundary is
// v=u² in the associated quadratic coordinates. Reject invalid chains
// after conversion rather than relying only on the original path flag.
fn shader(edges: &[Edge], sx: f32, sy: f32) -> Option<(sk::Shader, Option<sk::Shader>)> {
    let center = edges.iter().fold(Point::default(), |p, q| p + q[0]) / edges.len() as f32;
    let mut args = [0.; 5 + LIMIT * 8];
    args[..4].copy_from_slice(&[sx, sy, center.x, center.y]);
    let (wedge, gradient) = args[5..].split_at_mut(LIMIT * 4);
    let rot = |p: Point| Point::new(-p.y, p.x);
    let mut n = 0;
    for &[mut a, b, mut c] in edges {
        if a == b {
            continue;
        }
        if (a - center).cross(c - center) < 0. {
            core::mem::swap(&mut a, &mut c);
        }
        let ac = c - a;
        if ac.cross(center - a) <= 0. {
            return None;
        }
        let ab = b - a;
        let det = ab.cross(ac);
        // The original path is convex. Subdivision can move a control
        // point by a few ulps off the tangent shared with a straight edge.
        let roundoff = 8. * f32::EPSILON * a.length().max(b.length()).max(c.length());
        let outside = |t: Point, p: Point| t.cross(p) < -roundoff * p.length();
        if det <= 0.
            || edges
                .iter()
                .any(|&[q, _, _]| outside(ab, q - a) || outside(c - b, q - c))
        {
            return None;
        }
        let dv = rot(ab) / det;
        let du = dv - rot(ac) * (0.5 / det);
        let u = a - center;
        let v = c - center;
        wedge[n * 4..][..4].copy_from_slice(&[u.x, u.y, v.x, v.y]);
        gradient[n * 4..][..4].copy_from_slice(&[du.x, du.y, dv.x, dv.y]);
        n += 1;
    }
    if n == 0 || !args.iter().all(|x| x.is_finite()) {
        return None;
    }
    let ink = contour::shader(&FILL, &args)?;
    let mask = if n == edges.len() {
        None
    } else {
        args[4] = 1.;
        Some(contour::shader(&FILL, &args)?)
    };
    Some((ink, mask))
}
