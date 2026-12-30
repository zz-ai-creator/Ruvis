//! Distance AA for a triangular contour, including degree-elevated motion
//! paths. Raster path AA integrates the pixel square, while the device
//! coverage ramp extends half a pixel along the edge normal. Evaluate the
//! same ramp on Skia's two backends, with a bevel between adjacent normals.
use super::{contour, sk};

std::thread_local! {
    static TRIANGLE: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float2 vertices[3];
        float cross2(float2 a, float2 b) { return a.x*b.y - a.y*b.x; }
        float2 normal(float2 d) { return normalize(float2(-d.y, d.x)); }
        float2 snap(float2 p) { return floor(p*256.0 + 0.5) / 256.0; }
        float edge(float2 p, float2 a, float2 b, float2 prev, float2 center) {
            float2 n = normal(b-a);
            float2 before = normal(a-prev);
            float2 x = p-snap(a), y = p-snap(b);
            float2 u = p-snap(a-n), v = p-snap(b-n);
            float2 w = p-snap(a-before);
            if (cross2(x,w) >= 0 && cross2(u,x) >= 0) {
                float2 mid = p-snap(a-normalize(n+before));
                return dot(x, normal(cross2(mid,x) >= 0 ? w-mid : mid-u));
            }
            float d = dot(x, normal(x-y));
            if (d >= 0) {
                if (cross2(y,center) >= 0 && cross2(center,x) >= 0) return d;
            } else if (cross2(u,y) >= 0) {
                if (cross2(x,u) >= 0) return d;
            } else if (cross2(v,y) >= 0 && cross2(u,v) >= 0) {
                return dot(y, normal(u-v));
            }
            return -1.0;
        }
        half4 main(float2 p) {
            float2 a=vertices[0], b=vertices[1], c=vertices[2];
            float2 center = p-snap((a+b+c)/3.0);
            float d = max(edge(p,a,b,c,center),
                       max(edge(p,b,c,a,center), edge(p,c,a,b,center)));
            return half4(clamp(0.5+d,0.0,1.0));
        }
        "#,
        None,
    ).ok();
}

pub(super) fn draw(c: &sk::Canvas, points: [[f32; 2]; 3], color: sk::Color) -> bool {
    let Some(mask) = contour::shader(&TRIANGLE, points.as_flattened()) else {
        return false;
    };
    let [[x, y], [u, v], [s, t]] = points;
    let bounds = sk::Rect::new(
        x.min(u).min(s).floor() - 1.,
        y.min(v).min(t).floor() - 1.,
        x.max(u).max(s).ceil() + 1.,
        y.max(v).max(t).ceil() + 1.,
    );
    contour::shade(c, bounds, color, mask);
    true
}
