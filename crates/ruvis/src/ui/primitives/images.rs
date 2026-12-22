//! Shared image sampling and bounded raster storage.
use super::*;
use crate::ui::canvas::Repeat;
#[cfg(feature = "svg")]
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::Weak};
type Rgba = [u8; 4];
type P = [f32; 2];

#[cfg(feature = "svg")]
const BUDGET: usize = 8 * 1024 * 1024;
#[cfg(feature = "svg")]
struct Raster {
    source: Weak<Source>,
    transform: Transform,
    supersample: bool,
    pixels: Rc<Pixmap>,
}
#[cfg(feature = "svg")]
#[derive(Default)]
struct Cache {
    bytes: usize,
    entries: VecDeque<Raster>,
}
#[cfg(feature = "svg")]
std::thread_local! {
    static SVG:RefCell<Cache>=RefCell::new(Cache::default());
}

pub(in crate::ui) enum Pixels<'a> {
    Bitmap(&'a Pixmap),
    #[cfg(feature = "svg")]
    Svg(Rc<Pixmap>),
}
impl std::ops::Deref for Pixels<'_> {
    type Target = Pixmap;
    fn deref(&self) -> &Pixmap {
        match self {
            Self::Bitmap(p) => p,
            #[cfg(feature = "svg")]
            Self::Svg(p) => p,
        }
    }
}
#[cfg(feature = "svg")]
fn svg(
    image: &Image,
    size: [u32; 2],
    transform: Transform,
    supersample: bool,
) -> Option<Rc<Pixmap>> {
    let Source::Vector(tree, _, path) = image.0.as_ref() else {
        return None;
    };
    let [w, h] = size;
    let source = Arc::downgrade(&image.0);
    if let Some(found) = SVG.with_borrow_mut(|cache| {
        let i = cache.entries.iter().position(|e| {
            e.source.ptr_eq(&source)
                && e.transform == transform
                && e.supersample == supersample
                && [e.pixels.width(), e.pixels.height()] == size
        })?;
        let e = cache.entries.remove(i)?;
        let pixels = e.pixels.clone();
        cache.entries.push_back(e);
        Some(pixels)
    }) {
        return Some(found);
    }
    let mut layer = Pixmap::new(w, h)?;
    if supersample {
        if path
            .as_deref()
            .and_then(|d| crate::ui::svg_fill::render(tree, d, transform, &mut layer))
            .is_none()
        {
            raster_vector(tree, transform, &mut layer)
        }
    } else {
        resvg::render(tree, transform, &mut layer.as_mut());
    }
    let bytes = layer.data().len();
    let pixels = Rc::new(layer);
    if bytes <= BUDGET {
        SVG.with_borrow_mut(|cache| {
            let Cache {
                entries,
                bytes: used,
            } = cache;
            entries.retain(|e| {
                if e.source.strong_count() > 0 {
                    true
                } else {
                    *used -= e.pixels.data().len();
                    false
                }
            });
            while entries.len() >= 128 || *used + bytes > BUDGET {
                *used -= entries.pop_front().unwrap().pixels.data().len()
            }
            *used += bytes;
            entries.push_back(Raster {
                source,
                transform,
                supersample,
                pixels: pixels.clone(),
            });
        });
    }
    Some(pixels)
}
#[cfg(feature = "svg")]
pub(in crate::ui) fn draw_svg(image: &Image, transform: Transform, dst: &mut Pixmap) {
    if dst.data().len() > BUDGET {
        if let Source::Vector(t, _, _) = image.0.as_ref() {
            raster_vector(t, transform, dst)
        }
    } else if let Some(layer) = svg(image, [dst.width(), dst.height()], transform, true) {
        dst.data_mut().copy_from_slice(layer.data());
    }
}
pub(in crate::ui) fn raster(image: &Image) -> Option<Pixels<'_>> {
    match image.0.as_ref() {
        Source::Bitmap(p) => Some(Pixels::Bitmap(p)),
        #[cfg(feature = "svg")]
        Source::Vector(..) => {
            let size = image.intrinsic_size().map(|n| n.ceil() as u32);
            if u64::from(size[0]) * u64::from(size[1]) > 32_000_000 {
                return None;
            }
            svg(image, size, Transform::identity(), false).map(Pixels::Svg)
        }
    }
}
pub(in crate::ui) fn premix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    core::array::from_fn(|i| (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8)
}
pub(in crate::ui) fn sample(p: &Pixmap, [x, y]: P, repeat: Option<Repeat>, smooth: bool) -> Rgba {
    let w = p.width() as i64;
    let h = p.height() as i64;
    let at = |mut x: i64, mut y: i64| {
        if let Some(r) = repeat {
            if matches!(r, Repeat::X | Repeat::Both) {
                x = x.rem_euclid(w)
            }
            if matches!(r, Repeat::Y | Repeat::Both) {
                y = y.rem_euclid(h)
            }
            if !(0..w).contains(&x) || !(0..h).contains(&y) {
                return [0; 4];
            }
        }
        let i = 4 * (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
        p.data()[i..i + 4].try_into().unwrap()
    };
    if !smooth {
        return at(x.floor() as i64, y.floor() as i64);
    }
    let (x, y) = (x - 0.5, y - 0.5);
    let (a, b) = (x.floor() as i64, y.floor() as i64);
    // At a texel center all other bilinear weights are exactly zero.
    if x == x.floor() && y == y.floor() {
        return at(a, b);
    }
    let row = |j| premix(at(a, j), at(a.saturating_add(1), j), x - x.floor());
    premix(row(b), row(b.saturating_add(1)), y - y.floor())
}
// Clamp to the fitted source subset before filtering. The full content
// layer is independent of ancestor clips and damage rectangles.
pub(in crate::ui) fn enlarge_bitmap(src: sk::PixmapRef<'_>, mut t: Transform, dst: &mut Pixmap) {
    let axis = |count: u32, extent: u32, origin: f32, scale: f32| {
        let start = (-origin / scale).floor() as u32;
        let end = (((extent as f32 - origin) / scale).ceil() as u32).min(count);
        (start, end.saturating_sub(start))
    };
    let (x, w) = axis(src.width(), dst.width(), t.tx, t.sx);
    let (y, h) = axis(src.height(), dst.height(), t.ty, t.sy);
    let cropped;
    let image = if w == src.width() && h == src.height() {
        src
    } else {
        let Some(rect) = sk::IntRect::from_xywh(x as i32, y as i32, w, h) else {
            return;
        };
        let Some(subset) = src.clone_rect(rect) else {
            return;
        };
        cropped = subset;
        t.tx += x as f32 * t.sx;
        t.ty += y as f32 * t.sy;
        cropped.as_ref()
    };
    dst.draw_pixmap(
        0,
        0,
        image,
        &sk::PixmapPaint {
            quality: sk::FilterQuality::Bilinear,
            ..Default::default()
        },
        t,
        None,
    );
}

// Resolve coverage for each orthogonal fill before source-over. Resolving
// the whole scene after supersampling changes shared subpixel edges.
#[cfg(feature = "svg")]
fn orthogonal_fills(group: &resvg::usvg::Group) -> bool {
    use resvg::usvg::Node;
    use tiny_skia::PathSegment::*;
    group.children().iter().all(|node| match node {
        Node::Group(g) => orthogonal_fills(g),
        Node::Path(p) if p.stroke().is_none() => {
            let t = p.abs_transform();
            if t.kx != 0. || t.ky != 0. {
                return false;
            }
            let mut start = tiny_skia::Point::default();
            let mut prev = start;
            for segment in p.data().segments() {
                match segment {
                    MoveTo(pt) if prev.x == start.x || prev.y == start.y => {
                        start = pt;
                        prev = pt;
                    }
                    LineTo(pt) if prev.x == pt.x || prev.y == pt.y => prev = pt,
                    Close if prev.x == start.x || prev.y == start.y => prev = start,
                    _ => return false,
                }
            }
            prev.x == start.x || prev.y == start.y
        }
        _ => false,
    })
}

// Integrate small vector layers over a finer grid. The scratch surface
// is bounded to 4 MiB and discarded before caching the resolved layer.
#[cfg(feature = "svg")]
pub(in crate::ui) fn raster_vector(
    tree: &resvg::usvg::Tree,
    transform: Transform,
    layer: &mut Pixmap,
) {
    const GRID: u32 = 4;
    let (w, h) = (layer.width(), layer.height());
    if u64::from(w) * u64::from(h) * u64::from(GRID * GRID) > 1024 * 1024
        || orthogonal_fills(tree.root())
    {
        resvg::render(tree, transform, &mut layer.as_mut());
        return;
    }
    let mut samples = Pixmap::new(w * GRID, h * GRID).unwrap();
    resvg::render(
        tree,
        transform.post_scale(GRID as f32, GRID as f32),
        &mut samples.as_mut(),
    );
    let stride = samples.width() as usize * 4;
    let grid = GRID as usize;
    for (row, band) in layer
        .data_mut()
        .chunks_exact_mut(w as usize * 4)
        .zip(samples.data().chunks_exact(stride * grid))
    {
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut sum = [0u32; 4];
            for line in band.chunks_exact(stride) {
                for sample in line[x * grid * 4..(x + 1) * grid * 4].as_chunks::<4>().0 {
                    for i in 0..4 {
                        sum[i] += u32::from(sample[i]);
                    }
                }
            }
            pixel.copy_from_slice(&sum.map(|v| ((v + GRID * GRID / 2) / (GRID * GRID)) as u8));
        }
    }
}

// Narrow the scan to rows that changed before inspecting individual texels.
pub(in crate::ui) fn delta(old: &[u8], new: &[u8], w: usize) -> Option<[usize; 4]> {
    let stride = 4 * w;
    let mut l = w;
    let mut r = 0;
    let mut top = new.len() / stride;
    let mut bottom = 0;
    for (y, (a, b)) in old
        .chunks_exact(stride)
        .zip(new.chunks_exact(stride))
        .enumerate()
    {
        if a == b {
            continue;
        }
        top = top.min(y);
        bottom = y + 1;
        let pairs = || a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
        if l > 0
            && let Some(x) = pairs().take(l).position(|(a, b)| a != b)
        {
            l = x
        }
        if r < w
            && let Some(x) = pairs().rev().take(w - r).position(|(a, b)| a != b)
        {
            r = w - x
        }
    }
    (r > l).then_some([l, top, r, bottom])
}

#[cfg(all(test, feature = "svg"))]
mod tests {
    use super::*;
    #[test]
    fn raster_identity_includes_transform_size_and_quality() {
        let make = || {
            Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="4" height="4"/></svg>"#).unwrap()
        };
        let im = make();
        let t = Transform::identity();
        let a = svg(&im, [8, 8], t, false).unwrap();
        assert!(Rc::ptr_eq(&a, &svg(&im.clone(), [8, 8], t, false).unwrap()));
        for b in [
            svg(&make(), [8, 8], t, false),
            svg(&im, [9, 8], t, false),
            svg(&im, [8, 8], Transform::from_translate(1., 0.), false),
            svg(&im, [8, 8], t, true),
        ] {
            assert!(!Rc::ptr_eq(&a, &b.unwrap()));
        }
        for i in 1..140 {
            svg(&im, [i, 8], t, false).unwrap();
        }
        SVG.with_borrow(|c| assert!(c.entries.len() <= 128 && c.bytes <= BUDGET));
        drop(im);
        svg(&make(), [8, 8], t, false).unwrap();
        SVG.with_borrow(|c| assert_eq!(c.entries.len(), 1));
    }
}
