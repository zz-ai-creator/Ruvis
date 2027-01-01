//! Device-space antialiasing shared by raster and Ganesh. Ordinary Skia
//! path AA integrates a scanline tessellation on CPU, while Ganesh uses a
//! distance ramp for circular fills and a quad derivative for conic clips.
//! Keep both operations in Skia, including when recording a picture.
use skia_safe as sk;
use std::thread::LocalKey;

pub(in crate::ui) fn shader(
    effect: &'static LocalKey<Option<sk::RuntimeEffect>>,
    uniforms: &[f32],
) -> Option<sk::Shader> {
    effect.with(|effect| {
        effect.as_ref()?.make_shader(
            sk::Data::new_copy(bytemuck::cast_slice(uniforms)),
            &[],
            None,
        )
    })
}

std::thread_local! {
    static RECT_CLIP: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float4 box;
        half4 main(float2 p) {
            float2 covered = max(float2(0), min(p + 0.5, box.zw) - max(p - 0.5, box.xy));
            return half4(covered.x * covered.y);
        }
        "#, None).ok();
    static TRIANGLE_CLIP: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float2 vertices[3];
        uniform float scale;
        float edge(float2 a, float2 b, float2 p) {
            float2 dir = b - a;
            float2 normal = normalize(float2(-dir.y, dir.x));
            return clamp(0.5 + scale * dot(normal, p - a), 0, 1);
        }
        half4 main(float2 p) {
            float2 a = vertices[0], b = vertices[1], c = vertices[2];
            return half4(edge(a, b, p) * edge(b, c, p) * edge(c, a, p));
        }
        "#, None).ok();
    static MITER: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform shader rim;
        uniform float4 box;
        uniform float3 top;
        uniform float3 right;
        uniform float3 bottom;
        uniform float3 left;
        uniform float scale;
        uniform float stripWidth;

        half4 main(float2 p) {
            float4 margin = float4(p - box.xy, box.zw - p);
            float2 d = min(margin.xy, margin.zw);
            float3 h = margin.y < margin.w ? top : bottom;
            float3 v = margin.x < margin.z ? left : right;
            float cover = rim.eval(p).a;
            if (stripWidth > 0) {
                // A square hole clips all four straight strips. Keep its
                // coverage distinct from the AA of each strip's own edge.
                float2 strip = clamp(stripWidth + 0.5 - d, 0, 1);
                cover *= 1 - (1 - strip.x) * (1 - strip.y);
                // Each rectangle has one AA ramp at its nearest boundary,
                // including where a strip end meets a fractional outer edge.
                strip = min(strip, float2(max(0, min(d.x, d.y) + 0.5)));
                // Horizontal strips run under vertical ones. Only the
                // latter need a diagonal cut, and only if the colors differ.
                float miter = h == v ? 1 : clamp(0.5 + (d.y - d.x) * inversesqrt(2.), 0, 1);
                float vertical = cover * min(strip.x, miter);
                float horizontal = cover * strip.y * (1 - vertical);
                return half4(float4(h * horizontal + v * vertical, horizontal + vertical));
            }
            // Independently colored sides are drawn through the outer
            // rectangle and the rounded border clip. A miter contributes
            // another AA edge. A shared join uses a hard side scissor.
            // Do not attenuate the inner edge or the curved contour.
            float edge = min(d.x, d.y);
            if (edge < 0.5 && cover > 0) {
                float outer = clamp(edge + 0.5, 0, 1);
                bool horizontal = d.y < d.x;
                float3 side = horizontal ? h : v;
                float3 a = horizontal ? left : top;
                float3 b = horizontal ? right : bottom;
                if ((side == a || side == b) && edge < 0) return half4(0);
                cover *= outer;
                if (side != a || side != b) cover *= outer;
            }
            if (h == v) return half4(float4(h, 1) * cover);
            // Blink's soft miter extends by a tenth of a CSS pixel at
            // a dissimilar join when the other end is a continuous side.
            float3 otherH = margin.y < margin.w ? bottom : top;
            float3 otherV = margin.x < margin.z ? right : left;
            float2 extend = float2(h == otherV ? 0.1 : 0, v == otherH ? 0.1 : 0) * scale;
            float2 a = cover * clamp(0.5 + (d - d.yx + extend) * inversesqrt(2.), 0, 1);
            // Composite each soft side over the backing, horizontal
            // before vertical. Coverage for equal colors is never split.
            a.x *= 1 - a.y;
            return half4(float4(h * a.x + v * a.y, a.x + a.y));
        }
        "#, None).ok();
    static CONTOUR: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float4 box;
        uniform float4 radii;
        uniform float scale;
        uniform float implicitClip;
        uniform float width;
        uniform float2 rasterScale;
        uniform float4 strokeInk;

        bool arc(float2 edge, float r, bool right, bool bottom) {
            if (implicitClip != 2) return max(edge.x, edge.y) < r;
            // The inset clip has a solid central octagon. At tangencies
            // the left/top edges of the adjacent primitive own the sample.
            if (right ? edge.x > r : edge.x >= r) return false;
            if (bottom ? edge.y > r : edge.y >= r) return false;
            float sum = edge.x + edge.y;
            return right ? sum <= r + 0.5 : sum < r + 0.5;
        }

        half4 main(float2 p) {
            float4 margin = float4(p - box.xy, box.zw - p);
            float2 nearEdge = min(margin.xy, margin.zw);
            float d = -min(nearEdge.x, nearEdge.y);
            // A normalized corner can extend past the midline. Test the
            // four actual corner squares, never the four box quadrants.
            float2 v = float2(0);
            float r = 0;
            if (arc(margin.xy, radii.x, false, false)) {
                r = radii.x;
                v = margin.xy - r;
            } else if (arc(margin.zy, radii.y, true, false)) {
                r = radii.y;
                v = float2(r - margin.z, margin.y - r);
            } else if (arc(margin.zw, radii.z, true, true)) {
                r = radii.z;
                v = r - margin.zw;
            } else if (arc(margin.xw, radii.w, false, true)) {
                r = radii.w;
                v = float2(margin.x - r, r - margin.w);
            }
            if (r > 0) {
                d = length(v) - r;
                if (implicitClip > 0) {
                    // fwidth of dot(v,v) over the same two-by-two device quad.
                    float2 delta = abs(2 * v + 1 - 2 * mod(floor(p), float2(2)));
                    float slope = delta.x + delta.y;
                    if (slope > 0) d = (dot(v,v) - r * r) / slope;
                }
            }
            // A leading half-pixel belongs to this quad, a trailing one
            // belongs to the next. Do not expand the geometric hit target.
            if (implicitClip > 0 && (any(lessThan(margin.xy, float2(-0.5))) ||
                                    any(lessThanEqual(margin.zw, float2(-0.5))))) {
                return half4(0);
            }
            if (rasterScale.x > 0) {
                if (r > 0 && dot(v,v) > 0) {
                    d /= length(normalize(v) / rasterScale);
                } else {
                    d = -min(nearEdge.x * rasterScale.x, nearEdge.y * rasterScale.y);
                }
            }
            float mask = clamp(0.5 - d * scale, 0, 1);
            // A clipped disk can be rasterized as an implicit conic or as
            // a distance-AA fill. Inside the primitive, the midpoint of
            // their coverages minimizes the worst absolute coverage error
            // without depending on the damage scissor or paint history.
            // Only the conic clip owns samples outside the primitive.
            if (implicitClip == 3 && r > 0 && min(nearEdge.x, nearEdge.y) >= 0) {
                float fill = clamp(0.5 + r - length(v), 0, 1);
                mask = (mask + fill) * 0.5;
            }
            if (width > 0) mask -= clamp(0.5 - (d + width) * scale, 0, 1);
            // Resolve opaque stroke coverage to premultiplied N32 before
            // blending, matching the order used by mixed-radius chords.
            if (strokeInk.a > 0) return half4(floor(strokeInk * mask + 0.5) / 255.);
            return half4(mask);
        }
        "#, None).ok();
}

enum Coverage {
    Distance,
    Conic,
    Inset,
    Disk,
}

fn mask(shape: sk::RRect, scale: f32, implicit: Coverage, width: f32) -> Option<sk::Shader> {
    mask_at(shape, scale, implicit, width, [0.; 2], [0.; 4])
}

pub(in crate::ui) fn scaled(shape: sk::RRect, c: &sk::Canvas) -> Option<sk::Shader> {
    let m = c.local_to_device_as_3x3();
    mask_at(
        shape,
        1.,
        Coverage::Distance,
        0.,
        [m.scale_x(), m.scale_y()],
        [0.; 4],
    )
}

fn mask_at(
    shape: sk::RRect,
    scale: f32,
    implicit: Coverage,
    width: f32,
    raster: [f32; 2],
    ink: [f32; 4],
) -> Option<sk::Shader> {
    if shape.is_empty() || shape.radii_ref().iter().any(|r| r.x != r.y) {
        return None;
    }
    let b = shape.rect();
    let mut radii = shape.radii_ref().map(|r| r.x);
    if matches!(implicit, Coverage::Inset) {
        // A device-space arc needs a 1.5 pixel footprint. Round shorter
        // radii to the nearer of a square corner and the minimum arc, but
        // never grow a corner into its neighbour.
        let adjusted = radii.map(|r| if r < 0.75 { 0. } else { r.max(1.5) });
        let [tl, tr, br, bl] = adjusted;
        if (tl + tr).max(bl + br) <= b.width() && (tl + bl).max(tr + br) <= b.height() {
            radii = adjusted;
        }
    }
    let [tl, tr, br, bl] = radii;
    shader(
        &CONTOUR,
        &[
            b.left,
            b.top,
            b.right,
            b.bottom,
            tl,
            tr,
            br,
            bl,
            scale,
            implicit as u8 as f32,
            width,
            raster[0],
            raster[1],
            ink[0],
            ink[1],
            ink[2],
            ink[3],
        ],
    )
}

pub(super) fn disk(shape: sk::RRect, full: bool) -> Option<sk::Shader> {
    if !full {
        return conic(shape);
    }
    mask(shape, 1., Coverage::Disk, 0.)
}

pub(super) fn conic(shape: sk::RRect) -> Option<sk::Shader> {
    mask(shape, 1., Coverage::Conic, 0.)
}

pub(super) fn inset_clip(shape: sk::RRect, direct: bool) -> Option<sk::Shader> {
    // A fractional scissor also contributes edge coverage. Keep its
    // continuous conic instead of snapping the fringe to a device quad.
    let b = shape.rect();
    if !direct
        || [b.left, b.top, b.right, b.bottom]
            .iter()
            .any(|v| v.fract() != 0.)
    {
        return conic(shape);
    }
    mask(shape, 1., Coverage::Inset, 0.)
}

pub(super) fn distance(shape: sk::RRect) -> Option<sk::Shader> {
    mask(shape, 1., Coverage::Distance, 0.)
}

pub(super) fn sides(
    c: &sk::Canvas,
    shape: sk::RRect,
    width: f32,
    colors: [sk::Color; 4],
    scale: f32,
) -> bool {
    if shape.is_rect()
        || !c.local_to_device_as_3x3().is_translate()
        || 2. * width >= shape.width().min(shape.height())
    {
        return false;
    }
    let square = shape
        .radii_ref()
        .iter()
        .all(|r| r.x <= width && r.y <= width);
    let Some(alpha) = mask(
        shape,
        1.,
        Coverage::Distance,
        if square { 0. } else { width },
    ) else {
        return false;
    };
    let b = shape.rect();
    let mut uniforms = [0.; 18];
    uniforms[..4].copy_from_slice(&[b.left, b.top, b.right, b.bottom]);
    for (color, dst) in colors.iter().zip(uniforms[4..].as_chunks_mut::<3>().0) {
        dst.copy_from_slice(&[color.r(), color.g(), color.b()].map(|x| f32::from(x) / 255.));
    }
    uniforms[16] = scale;
    uniforms[17] = if square { width } else { 0. };
    let Some(shader) = MITER.with(|effect| {
        effect.as_ref()?.make_shader(
            sk::Data::new_copy(bytemuck::cast_slice(&uniforms)),
            &[alpha.into()],
            None,
        )
    }) else {
        return false;
    };
    c.draw_rect(
        b.with_outset((0.5, 0.5)),
        sk::Paint::default().set_shader(shader),
    );
    true
}

// Keep an inset independent of the underlying stroke's coverage. Skia can
// otherwise fold an axis-aligned path clip into that stroke's own scissor.
pub(super) fn clip_inset(c: &sk::Canvas, bounds: [f32; 4]) -> bool {
    if !c.local_to_device_as_3x3().is_translate() {
        return false;
    }
    if bounds.iter().all(|v| v.fract() == 0.) {
        let [x, y, r, b] = bounds;
        c.clip_rect(sk::Rect::new(x, y, r, b), None, false);
        return true;
    }
    if let Some(alpha) = shader(&RECT_CLIP, &bounds) {
        c.clip_shader(alpha, None);
        return true;
    }
    false
}

pub(super) fn clip(c: &sk::Canvas, shape: sk::RRect) -> bool {
    if !shape.is_rect()
        && c.local_to_device_as_3x3().is_translate()
        && let Some(alpha) = distance(shape)
    {
        c.clip_shader(alpha, None);
        return true;
    }
    false
}

/// A triangle used as an AA clip is the intersection of three independent
/// half-planes. Its percentage lengths refer to layout before snapping.
pub(super) fn clip_triangle(
    c: &sk::Canvas,
    points: &[[f32; 2]],
    origin: sk::Point,
    extent: [f32; 2],
) -> bool {
    let m = c.local_to_device_as_3x3();
    if points.len() != 3 || !m.is_similarity() || extent.iter().any(|v| *v <= 0.) {
        return false;
    }
    let Some(scale) = m.map_radius(1.).filter(|v| *v > 0.) else {
        return false;
    };
    let mut data = [0.; 7];
    for ([x, y], dst) in points.iter().zip(data.as_chunks_mut::<2>().0) {
        dst[0] = origin.x + x * extent[0];
        dst[1] = origin.y + y * extent[1];
    }
    data[6] = scale;
    let Some(mask) = shader(&TRIANGLE_CLIP, &data) else {
        return false;
    };
    c.clip_shader(mask, None);
    true
}

pub(in crate::ui) fn shade(c: &sk::Canvas, bounds: sk::Rect, color: sk::Color, alpha: sk::Shader) {
    shade_source(c, bounds, sk::shaders::color(color), alpha);
}

fn shade_source(c: &sk::Canvas, bounds: sk::Rect, source: sk::Shader, alpha: sk::Shader) {
    let mut p = sk::Paint::default();
    p.set_shader(sk::shaders::blend(sk::BlendMode::DstIn, source, alpha));
    c.draw_rect(bounds, &p);
}

pub(super) fn fill(c: &sk::Canvas, shape: sk::RRect, color: sk::Color) -> bool {
    fill_source(c, shape, || sk::shaders::color(color))
}

pub(super) fn fill_source(
    c: &sk::Canvas,
    shape: sk::RRect,
    source: impl FnOnce() -> sk::Shader,
) -> bool {
    let m = c.local_to_device_as_3x3();
    if !m.is_similarity() {
        return false;
    }
    let Some(scale) = m.map_radius(1.).filter(|s| *s > 0.) else {
        return false;
    };
    let Some(alpha) = mask(shape, scale, Coverage::Distance, 0.) else {
        return false;
    };
    // The transformed support quad is itself rasterized without AA.
    // Include the full device pixel so it never trims the distance ramp.
    let pad = 1. / scale;
    shade_source(c, shape.rect().with_outset((pad, pad)), source(), alpha);
    true
}

pub(super) fn stroke(c: &sk::Canvas, shape: sk::RRect, color: sk::Color, width: f32) -> bool {
    if width <= 0. || shape.is_rect() || !c.local_to_device_as_3x3().is_translate() {
        return false;
    }
    let bounds = shape.rect().with_outset((0.5, 0.5));
    if color.a() == 255 && width > 1. {
        let ink = [color.r(), color.g(), color.b(), color.a()].map(f32::from);
        let Some(shader) = mask_at(shape, 1., Coverage::Distance, width, [0.; 2], ink) else {
            return false;
        };
        let mut paint = sk::Paint::default();
        paint.set_shader(shader);
        c.draw_rect(bounds, &paint);
        return true;
    }
    let Some(alpha) = mask(shape, 1., Coverage::Distance, width) else {
        return false;
    };
    shade(c, bounds, color, alpha);
    true
}

/// Skia's inverse clip and its forward scan conversion can round opposing
/// arcs differently. For a reflection-symmetric box with whole-pixel axes
/// use one quadrant of the forward fill for all four corners. The outer
/// silhouette is applied once to the already composited paints.
pub(super) fn translucent(
    c: &sk::Canvas,
    outer: sk::RRect,
    inner: sk::RRect,
    fill: sk::Color,
    rim: sk::Color,
) -> bool {
    if !(outer.is_simple() || outer.is_oval()) || !(inner.is_simple() || inner.is_oval()) {
        return false;
    }
    let bounds = outer.rect();
    let center = bounds.center();
    if center != inner.rect().center()
        || [bounds.left, bounds.top, center.x, center.y]
            .iter()
            .any(|x| x.fract() != 0.)
    {
        return false;
    }
    let Some(alpha) = distance(outer) else {
        return false;
    };
    // Mirrored tiles repeat about the shader's local origin. The picture
    // subset crops the source but does not move that origin to the rim.
    let quarter = sk::Rect::from_wh(center.x - bounds.left, center.y - bounds.top);
    let origin = sk::Matrix::translate((bounds.left, bounds.top));
    let mut recorder = sk::PictureRecorder::new();
    let canvas = recorder.begin_recording(quarter, false);
    let mut paint = sk::Paint::default();
    paint.set_anti_alias(true).set_color(rim);
    canvas.clear(fill);
    canvas.draw_paint(&paint);
    canvas.draw_rrect(
        inner.with_offset((-bounds.left, -bounds.top)),
        paint.set_color(fill).set_blend_mode(sk::BlendMode::Src),
    );
    let Some(pic) = recorder.finish_recording_as_picture(None) else {
        return false;
    };
    let pattern = pic.to_shader(
        (sk::TileMode::Mirror, sk::TileMode::Mirror),
        sk::FilterMode::Nearest,
        Some(&origin),
        Some(&quarter),
    );
    paint
        .set_color(sk::Color::WHITE)
        .set_blend_mode(sk::BlendMode::SrcOver)
        .set_shader(sk::shaders::blend(sk::BlendMode::DstIn, pattern, alpha));
    c.draw_rect(outer.rect(), &paint);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_shader_compiles() {
        let shape = sk::RRect::new_rect_xy(sk::Rect::from_wh(8., 12.), 3., 3.);
        assert!(distance(shape).is_some());
        assert!(conic(shape).is_some());
    }
}
