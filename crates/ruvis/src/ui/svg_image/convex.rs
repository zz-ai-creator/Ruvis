//! Small, convex SVG fills. The software path scan and Ganesh's convex
//! shader disagree most at subpixel arcs. Keep Skia's parsed path and
//! convert its conics to quadratics at the final device scale. A shared
//! RuntimeEffect evaluates their signed distance on both surfaces.
use super::super::skia_cpu::contour;
use skia_safe::{self as sk, PathVerb, Point};
use std::vec::Vec;

pub(super) struct Fill {
    path: Vec<(Edge, Option<f32>)>,
    color: sk::Color,
}

// Allow only a single flat fill, with no transform, stroke, style, paint
// server, clipping or other compositing. All other documents use the
// unmodified SVG picture, including groups and inherited presentation.
pub(super) fn simple(root: roxmltree::Node<'_, '_>) -> bool {
    root.attributes()
        .all(|a| a.namespace().is_none() && matches!(a.name(), "viewBox" | "width" | "height"))
        && root.first_element_child().is_some_and(|path| {
            path.has_tag_name("path")
                && path.next_sibling_element().is_none()
                && path.first_element_child().is_none()
                && path
                    .attributes()
                    .all(|a| a.namespace().is_none() && matches!(a.name(), "fill" | "d"))
        })
}

const LIMIT: usize = 16;
type Edge = [Point; 3];

impl Fill {
    pub(super) fn from_svg(root: &sk::svg::Svg, [w, h]: [f32; 2]) -> Option<Self> {
        if *root.view_box()? != sk::Rect::from_wh(w, h) {
            return None;
        }
        let sk::svg::TypedNode::Path(p) = root.children_typed().pop()? else {
            return None;
        };
        let color = p.fill().map_or(Some(sk::Color::BLACK), |f| f.color())?;
        let path = p.path();
        let b = path.bounds();
        if color.a() != 255
            || path.conic_weights().is_empty()
            || path.count_verbs() > LIMIT + 2
            || !path.is_finite()
            || !path.is_convex()
            || b.left < 0.
            || b.top < 0.
            || b.right > w
            || b.bottom > h
        {
            return None;
        }
        Some(Self {
            path: outline(path)?,
            color,
        })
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
        let edges = segments(&self.path, sx, sy)?;
        let (shader, parts) = shader(&edges, sx, sy)?;
        let viewport = sk::Rect::from_wh(w, h);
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
