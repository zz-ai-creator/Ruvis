//! Isolated premultiplied layer filters.
use super::*;
/// Effects execute in order on premultiplied pixels. Spatial parameters use the coordinate system of the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Three box passes per axis with a transparent exterior.
    Blur(f32),
    /// Offset, blur radius and ink applied behind the previous result.
    Shadow([f32; 2], f32, Ink),
    /// Row-major 4 by 5 matrix on straight normalized RGBA with a bias column.
    ColorMatrix([f32; 20]),
}
fn pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, vertical: bool) {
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
                dst[start + i * step + k] = ((sum[k] + count / 2) / count) as u8;
            }
        }
    }
}
fn blur(layer: &mut Pixmap, r: usize) {
    if r == 0 {
        return;
    }
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let mut tmp = std::vec![0;layer.data().len()];
    for _ in 0..3 {
        pass(layer.data(), &mut tmp, w, h, r, false);
        pass(&tmp, layer.data_mut(), w, h, r, true);
    }
}
fn rgba(ink: Ink, accent: u32) -> [u8; 4] {
    let c = paint::solid(ink, accent);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, paint::alpha(ink)]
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
    apply(p, fx, scale, accent)
}
pub(in crate::ui) fn apply(layer: &mut Pixmap, fx: &Effect, scale: f32, accent: u32) {
    match *fx {
        Effect::Blur(r) => blur(layer, (r * scale) as usize),
        Effect::ColorMatrix(ref m) => matrix(layer, m),
        Effect::Shadow([x, y], r, ink) => {
            let original = layer.clone();
            let color = rgba(ink, accent);
            let w = layer.width() as i32;
            let h = layer.height() as i32;
            let dx = (x * scale).round() as i32;
            let dy = (y * scale).round() as i32;
            layer.data_mut().fill(0);
            for (i, pixel) in layer
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let x = i as i32 % w - dx;
                let y = i as i32 / w - dy;
                if (0..w).contains(&x) && (0..h).contains(&y) {
                    let a = (original.data()[4 * (y * w + x) as usize + 3] as u32
                        * color[3] as u32
                        + 127)
                        / 255;
                    for k in 0..3 {
                        pixel[k] = ((a * color[k] as u32 + 127) / 255) as u8
                    }
                    pixel[3] = a as u8
                }
            }
            blur(layer, (r * scale) as usize);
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
