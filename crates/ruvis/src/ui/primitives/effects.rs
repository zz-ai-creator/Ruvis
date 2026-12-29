//! Isolated premultiplied layer filters.
use super::*;
/// Effects execute in order on premultiplied pixels. Spatial parameters use the coordinate system of the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Skia blur with a transparent exterior.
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
#[cfg(test)]
fn gaussian(p: &mut Pixmap, sigma: f32) {
    skia_cpu::apply_filter(p, &Effect::GaussianBlur(sigma), 1., 0);
}
pub(in crate::ui) fn axis_rect(path: &sk::Path) -> Option<[f32; 4]> {
    use skia_safe::PathVerb as V;
    let native = path.native();
    // is_rect tests fill equivalence. Fast paths also require a single
    // four-corner contour, with an optional explicit return to its start.
    let verbs = native.verbs();
    match verbs.strip_suffix(&[V::Close]).unwrap_or(verbs) {
        [V::Move, V::Line, V::Line, V::Line] => {}
        [V::Move, V::Line, V::Line, V::Line, V::Line]
            if native.points()[0] == native.points()[4] => {}
        _ => return None,
    }
    let (r, _, _) = native.is_rect()?;
    (!r.is_empty()).then_some([r.left, r.top, r.right, r.bottom])
}
#[test]
fn axis_rect_requires_one_nonempty_simple_contour() {
    let make = |points: &[(f32, f32)], close: bool| {
        let mut path = sk::PathBuilder::new();
        path.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            path.line_to(x, y);
        }
        if close {
            path.close();
        }
        path.finish().unwrap()
    };
    let corners = [(1.25, 2.), (1.25, 4.), (5., 4.), (5., 2.)];
    for close in [true, false] {
        for repeat in [true, false] {
            let mut points = corners.to_vec();
            if repeat {
                points.push(corners[0]);
            }
            assert_eq!(axis_rect(&make(&points, close)), Some([1.25, 2., 5., 4.]));
        }
    }
    let [a, b, c, d] = corners;
    for points in [&[a, c, b, d][..], &[a, b, b, a], &[a, b, c, d, (3., 2.)]] {
        assert_eq!(axis_rect(&make(points, true)), None);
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

#[cfg(test)]
fn shadow_only(
    dst: &mut Pixmap,
    src: &Pixmap,
    [x, y]: [f32; 2],
    r: f32,
    ink: Ink,
    scale: f32,
    accent: u32,
) {
    use skia_safe as gs;
    let f = skia_cpu::shadow_filter(
        [x * scale, y * scale],
        r * scale * 0.5,
        skia_cpu::color(ink, accent),
        None,
    )
    .unwrap();
    skia_cpu::on_pixmap(dst, |c| {
        let mut p = gs::Paint::default();
        p.set_image_filter(f).set_blend_mode(gs::BlendMode::Src);
        c.draw_image(skia_cpu::bitmap(src).unwrap(), (0., 0.), Some(&p));
    });
}
#[test]
fn fractional_shadow_preserves_coverage() {
    let mut original = Pixmap::new(3, 3).unwrap();
    original.data_mut()[16..20].fill(255);
    let mut mask = original.clone();
    for (x, y, i) in [(0.5, 0., 5), (-0.5, 0., 3), (0., 0.5, 7), (0., -0.5, 1)] {
        shadow_only(&mut mask, &original, [x, y], 0., Ink::Rgb(0), 1., 0);
        for (j, p) in mask.pixels().iter().enumerate() {
            assert_eq!(p.a(), if j == 4 || j == i { 128 } else { 0 });
        }
    }
}
