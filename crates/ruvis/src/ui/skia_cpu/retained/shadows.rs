//! Shadow shapes are local to the panel. Both recording paths apply the
//! inherited overflow scissor before entering this module.
use super::*;

std::thread_local! {
    // Quantize the premultiplied shadow before blending it over the
    // destination. Each shadow contributes a separately resolved layer.
    static SHADOW_OVER: Option<sk::Blender> = sk::RuntimeEffect::make_for_blender(
        "half4 main(half4 s, half4 d) { half4 p = floor(s * 255.0 + 0.5) / 255.0; return p + d*(1.0 - p.a); }",
        None,
    ).ok().and_then(|effect| effect.make_blender(sk::Data::new_empty(), None));
}

pub(super) fn outer(
    c: &sk::Canvas,
    shape: sk::RRect,
    layers: &[Shadow],
    scale: f32,
    accent: u32,
    opaque: bool,
) -> Option<()> {
    if layers.is_empty() {
        return Some(());
    }
    // A translucent face exposes the inner edge of the shadow. Use the
    // complement of the rounded face's coverage. An opaque fill already
    // covers that edge and must not be antialiased against the hole twice.
    if !opaque {
        if !shape.is_rect()
            && c.local_to_device_as_3x3().is_identity()
            && let Some(mask) = contour::distance(shape)
        {
            c.clip_shader(mask, sk::ClipOp::Difference);
        } else {
            c.clip_rrect(shape, sk::ClipOp::Difference, true);
        }
    }
    for sh in layers.iter().rev() {
        let spread = sh.spread * scale;
        let bounds = shape
            .rect()
            .with_offset((sh.x * scale, sh.y * scale))
            .with_outset((spread, spread));
        if bounds.is_empty() {
            continue;
        }
        let corners = shape.radii_ref().map(|v| {
            if v.x > 0. && v.y > 0. {
                sk::Vector::new((v.x + spread).max(0.), (v.y + spread).max(0.))
            } else {
                v
            }
        });
        let rr = sk::RRect::new_rect_radii(bounds, &corners);
        let ink = color(sh.color, accent);
        // An unblurred shadow has the same edge as a filled, expanded
        // silhouette. Use the panel coverage ramp for its curved perimeter.
        if sh.blur == 0. && !rr.is_rect() && contour::fill(c, rr, ink) {
            continue;
        }
        let mut p = sk::Paint::default();
        if sh.blur > 0. {
            let sigma = sh.blur * scale * 0.5;
            if rr.is_rect()
                && c.local_to_device_as_3x3().is_translate()
                && let Some(profile) = rect_profile(bounds, sigma, ink)
            {
                p.set_shader(profile);
                c.draw_rect(bounds.with_outset((3. * sigma, 3. * sigma)), &p);
                continue;
            }
            if rr.is_oval()
                && bounds.width() == bounds.height()
                && c.local_to_device_as_3x3().is_translate()
                && let Some(profile) = disk_profile(bounds, sigma, ink)
            {
                p.set_shader(profile);
                c.draw_rect(bounds.with_outset((3. * sigma, 3. * sigma)), &p);
                continue;
            }
            if !rr.is_rect()
                && c.local_to_device_as_3x3().is_translate()
                && (0. < sigma && sigma <= 4.)
            {
                SHADOW_OVER.with(|b| {
                    p.set_blender(b.clone());
                });
                // Small asymmetric masks use the discrete blur. Larger
                // silhouettes and uniform corners use sampled coverage.
                if rr.is_complex() && bounds.width().max(bounds.height()) <= 64. {
                    p.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, sigma, None)?);
                    p.set_color(ink);
                } else {
                    p.set_image_filter(compact_shadow(sigma, ink)?);
                }
                p.set_anti_alias(true);
                c.draw_rrect(rr, &p);
                continue;
            }
            p.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, sigma, None)?);
            // Keep the ink (including alpha) in the shader. The solid-mask
            // blitter truncates low backdrop channels at each blurred layer.
            p.set_shader(sk::shaders::color(ink));
        } else {
            p.set_color(ink);
        }
        p.set_anti_alias(true);
        c.draw_rrect(rr, &p);
    }
    Some(())
}

// The raster mask filter uses a discrete Bessel kernel for small radii
// and a box approximation for larger ones. For compact shadows use the
// sampled Gaussian on coverage, then tint once (including translucent ink).
// Limit the two one-dimensional Skia filters to 25 taps apiece. Wide
// shadows retain the bounded-cost mask filter.
fn compact_shadow(sigma: f32, ink: sk::Color) -> Option<sk::ImageFilter> {
    let n = (3. * sigma).ceil() as i32;
    let mut weights = [0.; 25];
    let kernel = &mut weights[..(2 * n + 1) as usize];
    for (slot, x) in kernel.iter_mut().zip(-n..=n) {
        *slot = (-0.5 * (x as f32 / sigma).powi(2)).exp();
    }
    let sum: f32 = kernel.iter().sum();
    for v in &mut *kernel {
        *v /= sum;
    }
    let pass = |size: (i32, i32), origin: (i32, i32), input: Option<sk::ImageFilter>| {
        sk::image_filters::matrix_convolution(
            size,
            kernel,
            1.,
            0.,
            origin,
            sk::TileMode::Decal,
            true,
            input,
            None,
        )
    };
    let x = pass((2 * n + 1, 1), (n, 0), None)?;
    let xy = pass((1, 2 * n + 1), (0, n), Some(x))?;
    let tint = sk::color_filters::blend(ink, sk::BlendMode::SrcIn)?;
    sk::image_filters::color_filter(tint, xy, None)
}

pub(super) fn inset(
    c: &sk::Canvas,
    padding: sk::RRect,
    layers: &[Shadow],
    scale: f32,
    accent: u32,
    direct: bool,
) -> Option<()> {
    // The rounded padding conic has a fractional fringe at its leading
    // edges. Keep that fringe even when the border itself is transparent.
    if !padding.is_rect()
        && c.local_to_device_as_3x3().is_identity()
        && let Some(mask) = contour::inset_clip(padding, direct)
    {
        c.clip_shader(mask, None);
    } else {
        c.clip_rrect(padding, None, true);
    }
    for sh in layers.iter().rev() {
        let mut p = sk::Paint::default();
        p.set_anti_alias(true).set_color(color(sh.color, accent));
        let mut hole = padding;
        hole.inset((sh.spread * scale, sh.spread * scale));
        hole.offset((sh.x * scale, sh.y * scale));
        // A sharp rounded inset shares the inner silhouette of a solid
        // fill. Apply its complement within this shadow's own clip.
        if sh.blur == 0.
            && !hole.is_rect()
            && c.local_to_device_as_3x3().is_identity()
            && let Some(alpha) = contour::distance(hole)
        {
            let mark = c.save();
            c.clip_shader(alpha, sk::ClipOp::Difference);
            c.draw_paint(&p);
            c.restore_to_count(mark);
            continue;
        }
        let mut path = sk::PathBuilder::new();
        // An inverse path has no finite mask bounds. Some Skia raster
        // backends blur the hole itself instead of its complement. Clip
        // the result at the padding edge, with the outer edge safely
        // beyond the mask filter's sampling radius.
        let pad = (sh.blur * scale * 1.5).ceil() + 2.;
        path.add_rect(padding.rect().with_outset((pad, pad)), None, None);
        if !hole.is_empty() {
            path.add_rrect(hole, None, None);
        }
        path.set_fill_type(sk::PathFillType::EvenOdd);
        if sh.blur > 0. {
            p.set_mask_filter(sk::MaskFilter::blur(
                sk::BlurStyle::Normal,
                sh.blur * scale * 0.5,
                None,
            )?);
        }
        c.draw_path(&path.detach(), &p);
    }
    Some(())
}

// For disjoint edge ramps use the same 32-texel Gaussian integral as
// Skia's GPU rectangle blur (two or more samples per device pixel).
// Narrow casters and wider kernels keep the mask filter.
fn rect_profile(bounds: sk::Rect, sigma: f32, ink: sk::Color) -> Option<sk::Shader> {
    let span = 6. * sigma;
    if !(span > 0. && span <= 16. && span <= bounds.width().min(bounds.height())) {
        return None;
    }
    std::thread_local! {
        static PROFILE: Option<sk::Shader> = {
            // round(255 * Phi(3 - 6 * (i + 0.5) / 32)), clamped endpoints.
            let colors = [255,254,254,253,251,249,245,241,235,227,216,204,190,173,156,137,
                          118,99,82,65,51,39,28,20,14,10,6,4,2,1,1,0]
                .map(|a| sk::Color::WHITE.with_a(a));
            #[allow(deprecated)]
            sk::gradient_shader::linear(((0.,0.),(31.,0.)), &colors[..], None, sk::TileMode::Clamp, None, None)
        };
        static BOX_BLUR: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_shader(
            r#"
            uniform shader integral;
            uniform float4 box;
            uniform float span;
            half4 main(float2 p) {
                float2 d = max(box.xy - p, p - box.zw);
                // Linear texture interpolation uses eight fractional bits.
                float2 t = floor((15.5 + 32.0 * (d / span)) * 256.0 + 0.5) / 256.0;
                return half4(integral.eval(float2(t.x, 0)).a * integral.eval(float2(t.y, 0)).a);
            }
            "#, None).ok();
    }
    let uniforms = [bounds.left, bounds.top, bounds.right, bounds.bottom, span];
    let profile = PROFILE.with(Clone::clone)?;
    let mask = BOX_BLUR.with(|effect| {
        effect.as_ref()?.make_shader(
            sk::Data::new_copy(bytemuck::cast_slice(&uniforms)),
            &[profile.into()],
            None,
        )
    })?;
    Some(sk::shaders::blend(
        sk::BlendMode::DstIn,
        sk::shaders::color(ink),
        mask,
    ))
}

// Skia Ganesh's MakeCircleBlur looks up a radial Gaussian profile at the
// texel center (distance + 1/2). CPU MaskFilter instead convolves a
// quantized 2D coverage mask. Describe the same profile to both backends
// as a radial gradient. Skia interpolates and composites it directly.
fn disk_profile(bounds: sk::Rect, sigma: f32, ink: sk::Color) -> Option<sk::Shader> {
    let radius = bounds.width() * 0.5;
    let end = radius + 3. * sigma - 0.5;
    let start = (radius - 3. * sigma - 0.5).max(0.);
    if !end.is_finite() || end <= start || sigma <= 0. {
        return None;
    }
    // Integrate in polar coordinates. The mass of a Gaussian annulus
    // [a,b] is exp(-a²/2) - exp(-b²/2) in sigma units. Its visible arc is
    // the angle subtended by the intersection with the casting disk.
    const STEPS: usize = 32;
    let mut stops = [0.; STEPS + 1];
    let mut colors = [ink; STEPS + 1];
    let mut prev = 1.;
    let rings: [(_, _); STEPS] = std::array::from_fn(|i| {
        let b = 3. * (i + 1) as f32 / STEPS as f32;
        let next = (-0.5 * b * b).exp();
        let mass = prev - next;
        prev = next;
        ((b - 1.5 / STEPS as f32) * sigma, mass)
    });
    for i in 0..=STEPS {
        let r = start + (end - start) * (i as f32 / STEPS as f32);
        stops[i] = r / end;
        let d = r + 0.5;
        let mut sum = 0.;
        for &(rho, mass) in &rings {
            // The flat-edge limit follows Ganesh's half-plane criterion.
            let cos = if sigma <= 0.1 * radius {
                (d - radius) / rho
            } else {
                (d * d + rho * rho - radius * radius) / (2. * d * rho)
            };
            if cos <= -1. {
                sum += mass * std::f32::consts::PI;
            } else if cos < 1. {
                sum += mass * cos.acos();
            }
        }
        let coverage = sum / (std::f32::consts::PI * (1. - prev));
        colors[i] = ink.with_a((coverage * f32::from(ink.a())).round() as u8);
    }
    #[allow(deprecated)]
    sk::gradient_shader::radial(
        bounds.center(),
        end,
        &colors[..],
        Some(&stops[..]),
        sk::TileMode::Clamp,
        None,
        None,
    )
}
