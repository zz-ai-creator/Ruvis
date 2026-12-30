//! Skia runtime shaders shared by raster recordings and the GPU. Keep
//! interpolation in premultiplied space and quantize just once at output.
use super::sk;
use super::{Draw, Node, OutlinePattern, Scene, Visual, color, paint};

std::thread_local! {
    static SWEEP: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform shader ramp;
        uniform float2 center;
        // Project onto the unit ramp with the same reduced-octant
        // arctangent as the ordered gradient pipeline.
        half4 main(float2 p) {
            float2 d=p-center;
            float2 a=abs(d);
            float hi=max(a.x,a.y);
            float t=hi==0. ? 0. : min(a.x,a.y)/hi;
            float v=t*t;
            float angle=t*((((.0208351*v-.085133)*v+.180141)*v-.3302995)*v+.999866);
            if (a.y>a.x) angle=1.570796327-angle;
            if (d.x<0.) angle=3.141592654-angle;
            if (d.y<0.) angle=-angle;
            return ramp.eval(float2(fract(angle/6.283185307),0.));
        }"#,None).ok();
    static RIM: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float4 box;
        uniform float4 fill;
        uniform float4 rim;
        uniform float radius;
        uniform float stroke;
        uniform float hint;
        uniform float textLayer;
        uniform float horizontal;
        half4 main(float2 p) {
            float2 lo = p-box.xy, hi = box.zw-p;
            float2 edge = min(lo,hi);
            float2 q = radius-edge;
            float depth = radius-min(max(q.x,q.y),0.)-length(max(q,0.))+.5;
            float nearEdge = horizontal>0. ? lo.x : lo.y;
            float farEdge = horizontal>0. ? hi.x : hi.y;
            float crossEdge = horizontal>0. ? edge.y : edge.x;
            // The filtered text surface has its own coverage. On the far
            // side the last sample centre can lie one texel inside the rim.
            float quad = 1.;
            if (textLayer>0. && crossEdge>=max(radius,stroke) && depth<1.) {
                quad=clamp(depth,0.,1.);
                if (farEdge<nearEdge && depth<.5) depth+=1.;
            }
            float border = clamp(depth,0.,1.) - clamp(depth-stroke,0.,1.);
            float face = clamp(depth-stroke*hint*.5,0.,1.)*(1.-border);
            return half4((fill*face + rim*border)*quad);
        }"#,None).ok();
    static DITHER: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform shader source;
        uniform float2 offset;
        uniform float fixedBlend;
        // A fixed-function blend accepts a truncated 14-bit mantissa,
        // with an absolute minimum step of 2^-18.
        float quantize(float x) {
            float spacing = exp2(max(-18.,floor(log2(max(x,.0625)))-14.));
            return floor(floor(x/spacing)*spacing*255.+.5);
        }
        // Reverse and interleave the low three coordinate bits.
        half4 main(float2 p) {
            float2 xy = floor(p);
            float2 bits = mod(xy,2.)*16. + mod(floor(xy*.5),2.)*4. + mod(floor(xy*.25),2.);
            float k = dot(bits, float2(1.,2.));
            float threshold = floor((k+.5)*(255./64.)+.5)/255.;
            float4 v = source.eval(p+offset);
            float a = floor(v.a*255.+.5);
            if (fixedBlend > 0.) {
                float3 t = clamp(v.rgb+(threshold-.5)/255.,0.,1.);
                return half4(min(float3(quantize(t.r),quantize(t.g),quantize(t.b)),float3(a)),a)/255.;
            }
            return half4(min(floor(v.rgb*255.+threshold),float3(a)),a)/255.;
        }"#,None).ok();
    static SAMPLE: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform shader image;
        uniform float4 mapping;
        uniform float4 crop;
        half4 main(float2 p) {
            // Clamp only at the fitted source, independently of damage
            // and ancestor clips. A sub-texel crop samples its centre.
            float2 centre = .5 * (crop.xy + crop.zw);
            float2 samplePoint = (p-mapping.xy)*mapping.zw;
            float2 q = clamp(samplePoint, min(crop.xy+.5,centre), max(crop.zw-.5,centre))-.5;
            float2 base = floor(q)+.5;
            // Hardware linear filtering permits device-specific precision.
            // Sample texel centres, then use the same subpixel grid on both.
            float2 f = floor(fract(q)*256.+.5)/256.;
            float4 a = image.eval(base);
            float4 b = image.eval(base+float2(1.,0.));
            float4 c = image.eval(base+float2(0.,1.));
            float4 d = image.eval(base+float2(1.));
            float4 v = mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
            return half4(floor(v*255.+.5)/255.);
        }"#,None).ok();
    static QUAD: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
        r#"
        uniform float4 edges;
        uniform float2 scale;
        uniform float4 basis;
        uniform float2 shift;
        half4 main(float2 q) {
            // Ganesh may interpolate local coordinates at reduced precision.
            // Start at the fragment center and invert in full precision for
            // both the source and each mask that covers the same edge.
            float2 device = floor(q) + 0.5;
            float2 p = shift + float2(dot(device, basis.xy), dot(device, basis.zw));
            float2 d = min(p-edges.xy,edges.zw-p)*scale;
            float2 a = clamp(d+.5,0.,1.);
            return half4(floor(a.x*a.y*255.+.5)/255.);
        }"#,None).ok();
}

/// A translating opaque rim has two nested contours, not a single
/// bitmap sample. Keep them in the same local coordinates as the text.
pub(super) fn translated_panel(
    s: &Scene,
    n: &Node,
    draws: &[Draw],
    rr: sk::RRect,
) -> Option<(sk::Shader, bool)> {
    let h = draws[0].node;
    let m = n.world;
    let Visual::Panel(face, _) = n.visual else {
        return None;
    };
    if !n.transformed
        || !m.is_translate()
        || ((m.tx.fract() != 0.) == (m.ty.fract() != 0.))
        || !s.motions.samples_rigid_transform(h)
        || s.effects.contains_key(&h)
        || n.native
        || n.border_colors.is_some()
        || n.border_pattern != OutlinePattern::Solid
        || n.image_background.is_some()
        || n.background_image.is_some()
        || n.gradient.is_some()
        || n.surface_base.is_some()
        || !n.shadows().is_empty()
        || !n.inset_shadows.is_empty()
        || !rr.is_simple()
        || paint::alpha(face) != 255
    {
        return None;
    }
    let rim = n.decoration.border.filter(|v| paint::alpha(*v) == 255)?;
    let w = paint::widths(s.layout.layout(h.1).ok()?.border, s.scale);
    if w[0] <= 0. || w != [w[0]; 4] {
        return None;
    }
    // A concurrent fade composites translated text as a group. Translation
    // alone must retain the original non-promoted sampling path.
    let hint = s.hinted_transform_active(h);
    let fading = s.motions.independent_translation(h) && s.motions.sampled_opacity(h).is_some();
    let promoted = (hint || fading)
        && draws[1..].iter().any(|d| {
            let child = &s.nodes[&d.node.1];
            child.opacity > 0.
                && matches!(&child.visual, Visual::Text(t, ..) if !t.trim().is_empty())
        });
    let f = sk::Color4f::from(color(face, s.accent));
    let b = sk::Color4f::from(color(rim, s.accent));
    let r = rr.rect();
    super::contour::shader(
        &RIM,
        &[
            r.left,
            r.top,
            r.right,
            r.bottom,
            f.r,
            f.g,
            f.b,
            f.a,
            b.r,
            b.g,
            b.b,
            b.a,
            rr.simple_radii().x,
            w[0],
            f32::from(hint || promoted),
            f32::from(promoted),
            f32::from(m.tx.fract() != 0.),
        ],
    )
    .map(|shader| (shader, promoted && fading))
}

pub(super) fn dither(source: sk::Shader) -> Option<sk::Shader> {
    ordered(source, [0.; 3])
}

pub(super) fn background(
    source: sk::Shader,
    g: super::BackgroundGradient,
    r: sk::Rect,
) -> Option<sk::Shader> {
    // Ganesh resolves pixel-centre ties toward the next gradient stop.
    let dx = (g.end[0] - g.start[0]) * r.width();
    let dy = (g.end[1] - g.start[1]) * r.height();
    ordered(source, [dx * 1e-5, dy * 1e-5, 1.])
}

fn ordered(source: sk::Shader, uniforms: [f32; 3]) -> Option<sk::Shader> {
    DITHER.with(|effect| {
        effect.as_ref()?.make_shader(
            sk::Data::new_copy(bytemuck::cast_slice(&uniforms)),
            &[source.into()],
            None,
        )
    })
}

pub(in crate::ui::skia_cpu) fn canvas(source: sk::Shader, delta: [f32; 2]) -> Option<sk::Shader> {
    ordered(source, [delta[0] * 1e-5, delta[1] * 1e-5, 1.])
}

pub(in crate::ui::skia_cpu) fn sweep(
    ramp: sk::Shader,
    center: [f32; 2],
    tr: &sk::Matrix,
) -> Option<sk::Shader> {
    SWEEP.with(|effect| {
        effect.as_ref()?.make_shader(
            sk::Data::new_copy(bytemuck::cast_slice(&center)),
            &[ramp.into()],
            Some(tr),
        )
    })
}

pub(super) fn bitmap(img: &sk::Image, mapping: [f32; 4], src: sk::Rect) -> Option<sk::Shader> {
    let image = img.to_shader(
        (sk::TileMode::Clamp, sk::TileMode::Clamp),
        sk::FilterMode::Nearest,
        None,
    )?;
    SAMPLE.with(|effect| {
        effect.as_ref()?.make_shader(
            sk::Data::new_copy(bytemuck::cast_slice(&[
                mapping,
                [src.left, src.top, src.right, src.bottom],
            ])),
            &[image.into()],
            None,
        )
    })
}

// Use the same analytic edge normals for a rotated box and its mask.
// Native path and MSAA quantization otherwise diverge along the diagonal.
pub(super) fn quad(c: &sk::Canvas, r: sk::Rect) -> Option<(sk::Rect, sk::Shader)> {
    let m = c.local_to_device_as_3x3();
    if m.rect_stays_rect() || m.has_perspective() {
        return None;
    }
    let inv = m.invert()?;
    let dx = inv.scale_x().hypot(inv.skew_x());
    let dy = inv.scale_y().hypot(inv.skew_y());
    let mask = super::contour::shader(
        &QUAD,
        &[
            r.left,
            r.top,
            r.right,
            r.bottom,
            1. / dx,
            1. / dy,
            inv.scale_x(),
            inv.skew_x(),
            inv.skew_y(),
            inv.scale_y(),
            inv.translate_x(),
            inv.translate_y(),
        ],
    )?
    .with_local_matrix(&inv);
    Some((r.with_outset((dx, dy)), mask))
}
