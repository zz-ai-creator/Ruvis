//! Isolated premultiplied layer filters.
use super::*;
/// Effects execute in order on premultiplied pixels. Spatial parameters use the coordinate system of the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Three box passes per axis with a transparent exterior.
    Blur(f32),
    /// Offset, Gaussian blur width (twice sigma) and ink behind the previous result.
    Shadow([f32; 2], f32, Ink),
    /// Row-major 4 by 5 matrix on straight normalized RGBA with a bias column.
    ColorMatrix([f32; 20]),
    /// Linear transfer functions (slopes, normalized intercepts) on straight
    /// RGBA channels. Lookup entries truncate to bytes before premultiplication.
    ComponentTransfer([f32; 4], [f32; 4]),
    /// Gaussian standard deviation in local units.
    GaussianBlur(f32),
}
fn pass<const CLAMP: bool>(
    src: &[u8],
    dst: &mut [u8],
    w: usize,
    h: usize,
    r: usize,
    vertical: bool,
) {
    let (lines, len, step, stride) = if vertical {
        (w, h, w * 4, 4)
    } else {
        (h, w, 4, w * 4)
    };
    let count = (2 * r + 1) as u32;
    for line in 0..lines {
        let start = line * stride;
        let mut sum = [0u32; 4];
        for i in 0..r.min(len) {
            for k in 0..4 {
                sum[k] += src[start + i * step + k] as u32;
            }
        }
        for i in 0..len {
            for k in 0..4 {
                if i + r < len {
                    sum[k] += src[start + (i + r) * step + k] as u32
                }
                if i > r {
                    sum[k] -= src[start + (i - r - 1) * step + k] as u32
                }
                let mut value = sum[k];
                if CLAMP {
                    value += r.saturating_sub(i) as u32 * src[start + k] as u32
                        + (i + r + 1).saturating_sub(len) as u32
                            * src[start + (len - 1) * step + k] as u32;
                }
                dst[start + i * step + k] = ((value + count / 2) / count) as u8;
            }
        }
    }
}
fn blur(layer: &mut Pixmap, r: usize) {
    box_passes::<false>(layer, r)
}
fn box_passes<const CLAMP: bool>(layer: &mut Pixmap, r: usize) {
    if r == 0 {
        return;
    }
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let mut tmp = std::vec![0;layer.data().len()];
    for _ in 0..3 {
        pass::<CLAMP>(layer.data(), &mut tmp, w, h, r, false);
        pass::<CLAMP>(&tmp, layer.data_mut(), w, h, r, true);
    }
}
fn rgba(ink: Ink, accent: u32) -> [u8; 4] {
    let c = paint::solid(ink, accent);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, paint::alpha(ink)]
}
fn transfer(p: &mut Pixmap, slope: [f32; 4], bias: [f32; 4]) {
    let lut: [[u8; 256]; 4] = core::array::from_fn(|i| {
        core::array::from_fn(|v| (v as f32 * slope[i] + 255. * bias[i]) as u8)
    });
    for pixel in p.pixels_mut() {
        let c = pixel.demultiply();
        *pixel = sk::ColorU8::from_rgba(
            lut[0][c.red() as usize],
            lut[1][c.green() as usize],
            lut[2][c.blue() as usize],
            lut[3][c.alpha() as usize],
        )
        .premultiply();
    }
}
const MAX_2D_TAPS: usize = 28;

pub(in crate::ui) fn gaussian_kernel(sigma: f32) -> std::rc::Rc<[f32]> {
    tables::get(tables::Key::PairedGaussian(sigma.to_bits()), || {
        let mut weights = tables::gaussian(sigma).to_vec();
        let sum = weights.iter().sum::<f32>();
        for v in &mut weights {
            *v /= sum
        }
        // Ganesh packs up to 28 coefficients in seven vec4 uniforms.
        // Small kernels use one 2D convolution without bilinear tap pairing.
        if weights.len().pow(2) <= MAX_2D_TAPS {
            return weights;
        }
        // Pair adjacent taps as a linearly sampled texture would. An odd
        // radius splits the central weight between the two mirrored samples.
        let center = weights.len() / 2;
        let start = if center % 2 == 1 { 0 } else { 1 };
        for k in (start..center).step_by(2) {
            let left = weights[center + k] * if k == 0 { 0.5 } else { 1. };
            let right = weights[center + k + 1];
            let total = left + right;
            if total == 0. {
                continue;
            }
            let phase = tables::phase(right / total);
            let a = total * (1. - phase) * if k == 0 { 2. } else { 1. };
            let b = total * phase;
            weights[center + k] = a;
            weights[center - k] = a;
            weights[center + k + 1] = b;
            weights[center - k - 1] = b;
        }
        weights
    })
}
fn gaussian(p: &mut Pixmap, sigma: f32) {
    gaussian_edges::<false>(p, sigma)
}
// The captured backdrop is opaque up to the sampling boundary. Unlike
// isolated foreground ink it does not fade into transparent pixels there.
pub(in crate::ui) fn backdrop(p: &mut Pixmap, sigma: f32) {
    gaussian_edges::<true>(p, sigma)
}
fn gaussian_edges<const CLAMP: bool>(p: &mut Pixmap, sigma: f32) {
    let sample = |pos: usize, radius: usize, len: usize| {
        if CLAMP {
            pos.saturating_sub(radius).min(len - 1)
        } else {
            pos.wrapping_sub(radius)
        }
    };
    if sigma <= 0. {
        return;
    }
    if sigma > 16. {
        // Three boxes of radius r have combined variance r*(r+1).
        box_passes::<CLAMP>(p, ((sigma * sigma + 0.25).sqrt() - 0.5).round() as usize);
        return;
    }
    let kernel = gaussian_kernel(sigma);
    let (w, h) = (p.width() as usize, p.height() as usize);
    if kernel.len().pow(2) <= MAX_2D_TAPS {
        let radius = kernel.len() / 2;
        let src = p.data().to_vec();
        for (i, pixel) in p.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut sum = [0.; 4];
            for (dy, &wy) in kernel.iter().enumerate() {
                let y = sample(i / w + dy, radius, h);
                if y >= h {
                    continue;
                }
                for (dx, &wx) in kernel.iter().enumerate() {
                    let x = sample(i % w + dx, radius, w);
                    if x >= w {
                        continue;
                    }
                    let j = (y * w + x) * 4;
                    for c in 0..4 {
                        sum[c] += src[j + c] as f32 * (wx * wy);
                    }
                }
            }
            *pixel = sum.map(|v| super::truncate_unorm8(v / 255.));
        }
        return;
    }
    let mut tmp = std::vec![0;p.data().len()];
    for vertical in [false, true] {
        let (src, dst) = if vertical {
            (&tmp[..], p.data_mut())
        } else {
            (p.data(), &mut tmp[..])
        };
        let (len, step) = if vertical { (h, w) } else { (w, 1) };
        for (i, pixel) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let pos = (i / step) % len;
            let mut sums = [0.; 4];
            for (k, &weight) in kernel.iter().enumerate() {
                let at = sample(pos + k, kernel.len() / 2, len);
                if at < len {
                    let j = (i - pos * step + at * step) * 4;
                    for c in 0..4 {
                        sums[c] += src[j + c] as f32 * weight
                    }
                }
            }
            *pixel = sums.map(|x| super::mesh_unorm8(x / 255.));
        }
    }
}
fn matrix(layer: &mut Pixmap, m: &[f32; 20]) {
    for pixel in layer.data_mut().as_chunks_mut::<4>().0 {
        if pixel[3] == 0 {
            continue;
        }
        let a = pixel[3] as f32;
        let input = [
            pixel[0] as f32 / a,
            pixel[1] as f32 / a,
            pixel[2] as f32 / a,
            a / 255.,
            1.,
        ];
        let component = |row: usize| {
            m[5 * row..5 * row + 5]
                .iter()
                .zip(input)
                .map(|(x, y)| x * y)
                .sum::<f32>()
                .clamp(0., 1.)
        };
        pixel[3] = (component(3) * 255.).round() as u8;
        for i in 0..3 {
            pixel[i] = (component(i) * pixel[3] as f32).round() as u8
        }
    }
}
pub(in crate::ui) fn apply_group(p: &mut Pixmap, fx: &Effect, scale: f32, accent: u32) {
    apply(p, fx, scale, accent, None)
}
pub(in crate::ui) fn apply(
    layer: &mut Pixmap,
    fx: &Effect,
    scale: f32,
    accent: u32,
    opaque_rect: Option<[f32; 4]>,
) {
    match *fx {
        Effect::ComponentTransfer(s, b) => transfer(layer, s, b),
        Effect::GaussianBlur(s) => gaussian(layer, s * scale),
        Effect::Blur(r) => blur(layer, (r * scale) as usize),
        Effect::ColorMatrix(ref m) => matrix(layer, m),
        Effect::Shadow([x, y], r, ink) => {
            let sigma = r * scale * 0.5;
            if let Some(bounds) = opaque_rect
                && sigma > 0.
            {
                rect_shadow(layer, bounds, [x * scale, y * scale], sigma, ink, accent);
                return;
            }
            let original = layer.clone();
            shadow_only(layer, &original, [x, y], r, ink, scale, accent);
            layer.draw_pixmap(
                0,
                0,
                original.as_ref(),
                &Default::default(),
                Matrix::identity(),
                None,
            )
        }
    }
}

// Quantized integral of the normal distribution across +/- three sigma.
// See Skia's BlurUtils integral texture. Integrate the density from zero
// by Simpson quadrature so this stays portable without a platform erf.
pub(in crate::ui) fn integral(sigma: f32) -> std::rc::Rc<[f32]> {
    let n = (2 * (6. * sigma).ceil() as usize)
        .next_power_of_two()
        .max(32);
    tables::get(tables::Key::IntegratedAlpha(n), || {
        let mut table = std::vec![0.;n];
        let density = |x: f64| (-0.5 * x * x).exp() / (2. * std::f64::consts::PI).sqrt();
        let mut prev = 0.;
        let mut area = 0.5;
        for j in n / 2..n - 1 {
            let x = 6. * (j as f64 + 0.5) / n as f64 - 3.;
            area += (x - prev) * (density(prev) + 4. * density((x + prev) / 2.) + density(x)) / 6.;
            table[j] = (area * 255.).round() as f32 / 255.;
            table[n - 1 - j] = 1. - table[j];
            prev = x;
        }
        table[n - 1] = 1.;
        table
    })
}
pub(in crate::ui) fn axis_rect(path: &sk::Path) -> Option<[f32; 4]> {
    let mut points = Vec::with_capacity(5);
    if path.len() > 6 {
        return None;
    }
    let mut segments = path.segments();
    while let Some(segment) = segments.next() {
        match segment {
            sk::PathSegment::MoveTo(p) if points.is_empty() => points.push(p),
            sk::PathSegment::LineTo(p) if points.len() < 5 => points.push(p),
            sk::PathSegment::Close if segments.next().is_none() => break,
            _ => return None,
        }
    }
    if (points.len() == 5 && points.pop() != points.first().copied()) || points.len() != 4 {
        return None;
    }
    let b = path.bounds();
    let mut seen = 0;
    for i in 0..4 {
        let p = points[i];
        let q = points[(i + 1) % 4];
        if p.x != q.x && p.y != q.y {
            return None;
        }
        seen |= 1 << ((p.x == b.left()) as u8 + 2 * (p.y == b.top()) as u8);
    }
    (seen == 15).then_some([b.left(), b.top(), b.right(), b.bottom()])
}
pub(in crate::ui) fn rect_shadow(
    layer: &mut Pixmap,
    bounds: [f32; 4],
    offset: [f32; 2],
    sigma: f32,
    ink: Ink,
    accent: u32,
) {
    let t = integral(sigma);
    let cdf = |d: f32| {
        let p = ((0.5 + d / (6. * sigma)) * t.len() as f32 - 0.5).clamp(0., (t.len() - 1) as f32);
        let i = p as usize;
        let phase = tables::phase(p.fract());
        t[i] + (t[(i + 1).min(t.len() - 1)] - t[i]) * phase
    };
    let axis = |i: usize, len: u32| {
        (0..len)
            .map(|k| {
                let p = k as f32 + 0.5 - offset[i];
                (cdf(p - bounds[i]) + cdf(bounds[i + 2] - p) - 1.).max(0.)
            })
            .collect::<Vec<_>>()
    };
    let xs = axis(0, layer.width());
    let ys = axis(1, layer.height());
    let color = rgba(ink, accent);
    for (i, p) in layer.pixels_mut().iter_mut().enumerate() {
        if p.alpha() == 255 {
            continue;
        }
        let alpha = xs[i % xs.len()] * ys[i / xs.len()] * color[3] as f32 / 255.;
        let ch = |n: usize| truncate_unorm8(color[n] as f32 / 255. * alpha);
        let shadow =
            sk::PremultipliedColorU8::from_rgba(ch(0), ch(1), ch(2), truncate_unorm8(alpha))
                .unwrap();
        *p = paint::source_over_a8(shadow, *p, 255);
    }
}

#[test]
fn small_gaussian_quantizes_once() {
    let mut image = Pixmap::new(9, 9).unwrap();
    for y in 2..7 {
        for x in 2..7 {
            let i = (y * 9 + x) * 4;
            image.data_mut()[i..i + 4].copy_from_slice(&[76, 161, 19, 255]);
        }
    }
    gaussian(&mut image, 0.5);
    assert_eq!(&image.data()[80..84], &[61, 128, 15, 203]);
}

pub(in crate::ui) fn shadow_only(
    layer: &mut Pixmap,
    original: &Pixmap,
    [x, y]: [f32; 2],
    r: f32,
    ink: Ink,
    scale: f32,
    accent: u32,
) {
    let sigma = r * scale * 0.5;
    let color = rgba(ink, accent);
    let w = layer.width() as i32;
    let h = layer.height() as i32;
    let dx = (x * scale).clamp(-(w as f32), w as f32);
    let dy = (y * scale).clamp(-(h as f32), h as f32);
    let (tx, ty) = (dx - dx.floor(), dy - dy.floor());
    let (dx, dy) = (dx.floor() as i32, dy.floor() as i32);
    let sample = |x: i32, y: i32| {
        if (0..w).contains(&x) && (0..h).contains(&y) {
            original.data()[4 * (y * w + x) as usize + 3] as f32
        } else {
            0.
        }
    };
    for (i, pixel) in layer
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let x = i as i32 % w - dx;
        let y = i as i32 / w - dy;
        let mut alpha = sample(x, y);
        if tx != 0. || ty != 0. {
            let row = |j| sample(x, j) * (1. - tx) + sample(x - 1, j) * tx;
            alpha = row(y) * (1. - ty) + row(y - 1) * ty;
        }
        let a = (alpha * color[3] as f32 / 255.).round() as u32;
        for k in 0..3 {
            pixel[k] = ((a * color[k] as u32 + 127) / 255) as u8;
        }
        pixel[3] = a as u8;
    }
    gaussian(layer, sigma);
}

#[test]
fn fractional_shadow_preserves_coverage() {
    let mut original = Pixmap::new(3, 3).unwrap();
    original.data_mut()[16..20].fill(255);
    let mut mask = original.clone();
    for (x, y, i) in [(0.5, 0., 5), (-0.5, 0., 3), (0., 0.5, 7), (0., -0.5, 1)] {
        shadow_only(&mut mask, &original, [x, y], 0., Ink::Rgb(0), 1., 0);
        for (j, p) in mask.pixels().iter().enumerate() {
            assert_eq!(p.alpha(), if j == 4 || j == i { 128 } else { 0 });
        }
    }
}
