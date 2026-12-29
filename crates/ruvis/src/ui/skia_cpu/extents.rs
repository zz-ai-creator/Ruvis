//! Bounds for the exact Skia operations used by the retained and tiled paths.
//! Measure each spatial operation once: traversing a chain of merged shadows
//! recursively would revisit the same input exponentially often.
use super::*;

fn spatial(fx: &Effect, scale: f32) -> Option<sk::ImageFilter> {
    match *fx {
        Effect::Blur(0.)
        | Effect::GaussianBlur(0.)
        | Effect::ColorMatrix(_)
        | Effect::ComponentTransfer(..) => None,
        _ => filter(fx, scale, 0xffffff, None),
    }
}

// The operation already incorporates the device scale. No crop or perspective
// is applied inside these filters, so support is translation invariant.
fn support(filter: &sk::ImageFilter, direction: sk::image_filter::MapDirection) -> i32 {
    let src = sk::IRect::from_wh(1, 1);
    let b = filter.filter_bounds(src, &sk::Matrix::default(), direction, None);
    b.left
        .saturating_neg()
        .max(b.top.saturating_neg())
        .max(b.right.saturating_sub(1))
        .max(b.bottom.saturating_sub(1))
        .max(0)
}

/// Symmetric margin for both invalidated output and source pixels needed by a tile.
pub(in crate::ui) fn effect_margin(filters: &[Effect], backdrop: f32, scale: f32) -> i32 {
    use sk::image_filter::MapDirection::{Forward, Reverse};
    let mut pad = 0_i32;
    if backdrop > 0.
        && let Some(f) = gaussian_filter(backdrop * scale, sk::TileMode::Clamp, None)
    {
        // Backdrops read their surroundings, then paint inside the original clip.
        pad = support(&f, Reverse);
    }
    for op in filters {
        if let Some(f) = spatial(op, scale) {
            pad = pad.saturating_add(support(&f, Forward).max(support(&f, Reverse)));
        }
    }
    pad
}

/// Floating-point bounds for the spatial index before the viewport is known.
pub(in crate::ui) fn logical_coverage(fx: &Effect, [l, t, r, b]: [f32; 4]) -> Option<[f32; 4]> {
    let f = spatial(fx, 1.)?;
    if !f.can_compute_fast_bounds() {
        return None;
    }
    let bounds = f.compute_fast_bounds(sk::Rect::new(l, t, r, b));
    Some([bounds.left, bounds.top, bounds.right, bounds.bottom])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layer_bounds_cover_source_and_target_across_scale() {
        use sk::image_filter::MapDirection::{Forward, Reverse};
        for scale in [0.75, 1., 1.25, 2.] {
            let ops = [
                Effect::Shadow([4.5, -3.25], 2., Ink::Rgb(0)),
                Effect::GaussianBlur(1.25),
                Effect::Blur(0.85),
            ];
            let pad = effect_margin(&ops, 0., scale);
            assert!(pad > 0 && pad < 128);
            let chain = ops
                .iter()
                .fold(None, |c, f| filter(f, scale, 0xffffff, c))
                .unwrap();
            let src = sk::IRect::new(-13, 9, 48, 31);
            for dir in [Forward, Reverse] {
                let r = chain.filter_bounds(src, &sk::Matrix::default(), dir, None);
                assert!(r.left >= src.left - pad && r.right <= src.right + pad);
                assert!(r.top >= src.top - pad && r.bottom <= src.bottom + pad);
            }
            assert!(effect_margin(&[], 2., scale) > 0);
        }
        assert_eq!(effect_margin(&[Effect::Blur(0.)], 0., 1.), 0);
    }
}
