//! Shared image sampling and bounded raster storage.
use super::*;

#[cfg(feature = "svg")]
use std::{cell::RefCell, collections::VecDeque, sync::Weak};

#[cfg(feature = "svg")]
const BUDGET: usize = 8 * 1024 * 1024;
#[cfg(feature = "svg")]
struct Raster {
    source: Weak<Source>,
    transform: Transform,
    supersample: bool,
    pixels: Arc<Pixmap>,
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

#[cfg(feature = "svg")]
fn svg(
    image: &Image,
    size: [u32; 2],
    transform: Transform,
    supersample: bool,
) -> Option<Arc<Pixmap>> {
    let Source::Vector(vector) = image.0.as_ref() else {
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
    let ready = super::super::skia_cpu::on_pixmap(&mut layer, |c| {
        c.concat(&super::super::skia_cpu::matrix(transform));
        vector.playback(c);
    });
    if !ready {
        return None;
    }
    let bytes = layer.data().len();
    let pixels = Arc::new(layer);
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
#[cfg(all(test, feature = "svg"))]
pub(in crate::ui) fn draw_svg(image: &Image, transform: Transform, dst: &mut Pixmap) {
    if dst.data().len() > BUDGET {
        if let Source::Vector(vector) = image.0.as_ref() {
            super::super::skia_cpu::on_pixmap(dst, |c| {
                c.concat(&super::super::skia_cpu::matrix(transform));
                vector.playback(c);
            });
        }
    } else if let Some(layer) = svg(image, [dst.width(), dst.height()], transform, true) {
        dst.data_mut().copy_from_slice(layer.data());
    }
}
#[cfg(feature = "svg")]
pub(in crate::ui) fn intrinsic_svg(image: &Image) -> Option<Arc<Pixmap>> {
    let size = image.intrinsic_size().map(|n| n.ceil() as u32);
    if u64::from(size[0]) * u64::from(size[1]) > 32_000_000 {
        return None;
    }
    svg(image, size, Transform::identity(), false)
}
// Narrow the scan to rows that changed before inspecting individual texels.
pub(in crate::ui) fn delta(
    old: &[u8],
    new: &[u8],
    stride: usize,
    [x, y, right, bottom]: [usize; 4],
) -> Option<[usize; 4]> {
    let w = right - x;
    let mut l = w;
    let mut r = 0;
    let mut top = bottom;
    let mut end = 0;
    for row in y..bottom {
        let range = (row * stride + x) * 4..(row * stride + right) * 4;
        let (a, b) = (&old[range.clone()], &new[range]);
        if a == b {
            continue;
        }
        top = top.min(row);
        end = row + 1;
        let pairs = || a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
        if l > 0
            && let Some(ix) = pairs().take(l).position(|(a, b)| a != b)
        {
            l = ix
        }
        if r < w
            && let Some(ix) = pairs().rev().take(w - r).position(|(a, b)| a != b)
        {
            r = w - ix
        }
    }
    (r > l).then_some([x + l, top, x + r, end])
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
        assert!(Arc::ptr_eq(
            &a,
            &svg(&im.clone(), [8, 8], t, false).unwrap()
        ));
        for b in [
            svg(&make(), [8, 8], t, false),
            svg(&im, [9, 8], t, false),
            svg(&im, [8, 8], Transform::from_translate(1., 0.), false),
            svg(&im, [8, 8], t, true),
        ] {
            assert!(!Arc::ptr_eq(&a, &b.unwrap()));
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
