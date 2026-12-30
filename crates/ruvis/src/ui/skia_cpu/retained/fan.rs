//! Antialiased joins for four opaque, equally wide integer strips.
//! A Skia path clip gives all samples on a diagonal the same A8 value.
//! Instead evaluate the side fan's distance varying and quantize its
//! premultiplied source before covering the horizontal strip.
use super::contour::shader;
use skia_safe as sk;

// Triangle setup uses a normalized 28-bit reciprocal. Interpolate 1/x
// quadratically at the three Chebyshev nodes of each 8-bit interval.
// With q the monic cubic through the nodes, 1-xP(x) = q(x)/q(0).
fn reciprocal(det: f32) -> f64 {
    let scale = 2_f64.powi(det.abs().log2().floor() as i32);
    let x = f64::from(det.abs()) / scale;
    let center = ((x * 256.).floor() + 0.5) / 256.;
    let cubic = |z: f64| z * (z * z - 0.75 / (512. * 512.));
    let factor = 1. + cubic(x - center) / cubic(center);
    let grid = scale * 268_435_456.;
    (grid * factor / f64::from(det)).round_ties_even() / grid
}

// On a vertical strip the two sloping edges are owned by the fan whose
// directed edges have positive dy (top-left raster rule). In the upper
// triangle the first vertex is on the edge; the two equal gradient
// magnitudes cancel exactly on it. In the lower triangle the first
// vertex is the centroid and carries the nonzero distance attribute.
fn fan(b: &sk::Rect, w: f32) -> [f32; 7] {
    let h = b.height();
    let a = [b.right - w, b.bottom - w];
    // Centroid of a trapezoid with parallel sides h-2w and h.
    let x = a[0] + w * (3. * h - 2. * w) / (6. * (h - w));
    let y = b.bottom - h * 0.5;
    let cross = (x - a[0]) * w - (y - a[1]) * w;
    let depth = (cross.powi(2) / (2. * w * w)).sqrt();
    // Snap the position after computing its distance to the edge.
    let [x, y] = [x, y].map(|v| (v * 256.).round_ties_even() / 256.);
    let u = [b.right - x, b.bottom - y];
    let v = [a[0] - x, a[1] - y];
    let inv = reciprocal(u[0] * v[1] - u[1] * v[0]);
    let [s, t, p, q] = [v[1], -v[0], -u[1], u[0]].map(|d| (f64::from(d) * inv) as f32);
    [x, y, depth, s, t, p, q]
}

std::thread_local! {
    static JOIN: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float2 origin;
        uniform float depth;
        uniform float4 planes;
        uniform float4 box;
        uniform float3 top;
        uniform float3 right;
        uniform float3 bottom;
        uniform float3 left;

        // Float pairs keep the setup planes single-rounded and provide a
        // fused multiply-add on SkSL targets without an fma intrinsic.
        float2 product(float a, float b) {
            float u = a * 4097., v = b * 4097.;
            float ah = u - (u - a), bh = v - (v - b);
            float al = a - ah, bl = b - bh;
            float hi = a * b;
            return float2(hi, (((ah * bh - hi) + al * bh) + ah * bl) + al * bl);
        }
        float add(float2 a, float2 b) {
            float hi = a.x + b.x;
            float t = hi - a.x;
            return hi + (((a.x - (hi - t)) + (b.x - t)) + (a.y + b.y));
        }
        float interpolate(float2 d, float2 g) {
            return add(product(d.x, g.x), product(d.y, g.y));
        }
        float edge(float2 p) {
            float2 d = p - origin;
            float s = interpolate(d, planes.xy);
            float t = interpolate(d, planes.zw);
            float first = add(float2(depth, 0.), product(-s, depth));
            return add(float2(first, 0.), product(-t, depth));
        }
        float4 unorm(float4 v) {
            // Fourteen fractional mantissa bits down to 1/16, then
            // fixed spacing. Alpha and RGB round independently.
            float4 grid = float4(262144.);
            grid = mix(grid, float4(131072.), step(float4(0.125), v));
            grid = mix(grid, float4(65536.), step(float4(0.25), v));
            grid = mix(grid, float4(32768.), step(float4(0.5), v));
            return floor(floor(v * grid) * (255. / grid) + 0.5);
        }
        half4 main(float2 p) {
            float4 d = float4(p - box.xy, box.zw - p);
            float3 h = d.y < d.w ? top : bottom;
            float3 v = d.x < d.z ? left : right;
            float diff = min(d.y, d.w) - min(d.x, d.z);
            // For integral square miters, an AA footprint cuts the
            // diagonal only when the fragment center lies on it.
            if (diff != 0 || h == v) return half4(diff > 0 ? v : h, 1);
            float cov = 0.5;
            if (d.z < d.x && d.w < d.y) {
                float z = edge(p);
                float2 gradient = float2(edge(p + float2(1, 0)), edge(p + float2(0, 1))) - z;
                cov += z / length(gradient);
            }
            float4 src = unorm(float4(v, 1) * cov);
            return half4((src.rgb + floor(h * (255 - src.a) + 0.5)) / 255., 1);
        }
        "#,
        None,
    ).ok();
}

pub(super) fn draw(c: &sk::Canvas, b: sk::Rect, w: f32, colors: [sk::Color; 4]) -> bool {
    let mut uniforms = [0.; 23];
    uniforms[..7].copy_from_slice(&fan(&b, w));
    uniforms[7..11].copy_from_slice(&[b.left, b.top, b.right, b.bottom]);
    for (color, dst) in colors.iter().zip(uniforms[11..].as_chunks_mut::<3>().0) {
        dst.copy_from_slice(&[color.r(), color.g(), color.b()].map(|x| f32::from(x) / 255.));
    }
    let Some(shader) = shader(&JOIN, &uniforms) else {
        return false;
    };
    let mut brush = sk::Paint::default();
    let inner = b.with_inset((w, w));
    c.draw_rect(
        sk::Rect::new(inner.left, b.top, inner.right, inner.top),
        brush.set_color(colors[0]),
    );
    c.draw_rect(
        sk::Rect::new(inner.left, inner.bottom, inner.right, b.bottom),
        brush.set_color(colors[2]),
    );
    brush.set_color(sk::Color::WHITE).set_shader(shader);
    c.draw_rect(sk::Rect::new(b.left, b.top, inner.left, b.bottom), &brush);
    c.draw_rect(sk::Rect::new(inner.right, b.top, b.right, b.bottom), &brush);
    true
}
