//! Native indicator shapes are small enough that one device pixel can
//! straddle both the outer and inner stroke. Resolve the opaque inks in
//! one Skia pass before rounding to premultiplied N32 on either backend.
use super::contour;
use skia_safe as sk;

std::thread_local! {
    static FACE: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float4 box, mark;
        uniform float radius, width, markRadius;
        uniform float3 edge, paper, accent;

        float sd(float2 p, float4 b, float r) {
            float2 d = max(b.xy - p, p - b.zw) + r;
            return length(max(d, float2(0))) + min(max(d.x,d.y), 0) - r;
        }
        half4 main(float2 q) {
            // The raster and GPU vary slightly in interpolated local
            // coordinates. Preserve 8 subpixel bits before evaluating AA.
            float2 p = floor(q * 256 + 0.5) / 256;
            float a = floor(255 * clamp(0.5 - sd(p, box, radius), 0, 1) + 0.5);
            float4 inner = box + float4(width, width, -width, -width);
            float inside = width == 0 ? 1 : clamp(0.5 - sd(p, inner, max(radius - width, 0)), 0, 1);
            if (any(greaterThanEqual(inner.xy, inner.zw))) inside = 0;
            float fill = all(lessThan(mark.xy, mark.zw)) ? clamp(0.5 - sd(p, mark, markRadius), 0, 1) : 0;
            float3 rgb = mix(edge, mix(paper, accent, fill), inside);
            return half4(floor(rgb * (a / 255) + 0.5), a) / 255;
        }
        "#, None).ok();
    static BEND: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float2 a, b, c;
        uniform float radius;
        uniform float4 color;
        half4 main(float2 p) {
            // Split at the angle bisector. Each arm then has one butt
            // cap and extends into a shared miter at the other end.
            float2 d = floor(p * 256 + 0.5) / 256 - b;
            float2 arm = dot(d, normalize(a - b)) > dot(d, normalize(c - b)) ? a - b : c - b;
            float2 distances = float2(abs(dot(d, float2(-arm.y, arm.x))), dot(d - arm, arm)) / length(arm);
            float dist = max(distances.x - radius, distances.y);
            float alpha = floor(color.a * clamp(0.5 - dist, 0, 1) + 0.5);
            return half4(floor(color.rgb * (alpha / 255) + 0.5), alpha) / 255;
        }
        "#, None).ok();
}

pub(in crate::ui) fn face(
    c: &sk::Canvas,
    bounds: sk::Rect,
    radius: f32,
    width: f32,
    mark: Option<(sk::Rect, f32)>,
    colors: [u32; 3],
) -> bool {
    if !c.local_to_device_as_3x3().is_translate() {
        return false;
    }
    let (mark, r) = mark.unwrap_or_default();
    let mut args = [0.; 20];
    args[..11].copy_from_slice(&[
        bounds.left,
        bounds.top,
        bounds.right,
        bounds.bottom,
        mark.left,
        mark.top,
        mark.right,
        mark.bottom,
        radius,
        width,
        r,
    ]);
    for (rgb, out) in colors.into_iter().zip(args[11..].as_chunks_mut::<3>().0) {
        let col = sk::Color::from(rgb);
        out.copy_from_slice(&[col.r(), col.g(), col.b()].map(f32::from));
    }
    let Some(shader) = contour::shader(&FACE, &args) else {
        return false;
    };
    c.draw_rect(
        bounds.with_outset((0.5, 0.5)),
        sk::Paint::default().set_shader(shader),
    );
    true
}

pub(in crate::ui) fn bend(
    c: &sk::Canvas,
    points: [(f32, f32); 3],
    width: f32,
    color: sk::Color,
) -> bool {
    if width <= 0. || !c.local_to_device_as_3x3().is_translate() {
        return false;
    }
    let [(ax, ay), (bx, by), (cx, cy)] = points;
    let Some(shader) = contour::shader(
        &BEND,
        &[
            ax,
            ay,
            bx,
            by,
            cx,
            cy,
            width * 0.5,
            color.r() as f32,
            color.g() as f32,
            color.b() as f32,
            color.a() as f32,
        ],
    ) else {
        return false;
    };
    let bounds = sk::Rect::new(
        ax.min(bx).min(cx),
        ay.min(by).min(cy),
        ax.max(bx).max(cx),
        ay.max(by).max(cy),
    );
    let pad = width + 0.5;
    c.draw_rect(
        bounds.with_outset((pad, pad)),
        sk::Paint::default().set_shader(shader),
    );
    true
}
