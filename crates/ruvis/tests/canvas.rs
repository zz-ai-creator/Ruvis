#![cfg(feature = "ui")]
use ruvis::ui::{BlendMode, Effect, Image, Ink, Matrix, canvas::*};
fn pixel(c: &Canvas2D, x: i32, y: i32) -> Vec<u8> {
    c.get_image_data([x, y], [1, 1]).unwrap()
}
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
#[test]
fn path_survives_restore_clip_does_not() {
    let mut c = Canvas2D::new(12, 8).unwrap();
    c.save();
    c.translate(4., 0.);
    c.rect([0., 0., 4., 8.]);
    c.clip(FillRule::Winding);
    c.fill_rect([-4., 0., 12., 8.]);
    assert_eq!(pixel(&c, 2, 2), [0; 4]);
    c.restore();
    c.restore();
    c.state.fill = Brush::Solid(RED);
    c.fill(FillRule::Winding);
    assert_eq!(pixel(&c, 5, 2), RED);
    c.clear_rect([4., 1., 3., 3.]);
    assert_eq!(pixel(&c, 5, 2), [0; 4]);
    c.fill_rect([0., 0., 2., 2.]);
    assert_eq!(pixel(&c, 1, 1), RED);
}
#[test]
fn raw_pixels_bypass_state_and_clip() {
    let mut c = Canvas2D::new(3, 2).unwrap();
    c.clip(FillRule::Winding);
    c.state.alpha = 0.;
    c.scale(4., 3.);
    c.put_image_data([-1, 0], [2, 1], &[0, 0, 0, 0, 255, 0, 0, 128])
        .unwrap();
    assert_eq!(
        c.get_image_data([-1, 0], [2, 1]).unwrap(),
        [0, 0, 0, 0, 255, 0, 0, 128]
    );
    assert!(c.put_image_data([0, 0], [2, 1], &RED).is_err());
    c.fill_rect([0., 0., 2., 2.]);
    assert_eq!(pixel(&c, 0, 0), [255, 0, 0, 128]);
}

#[test]
fn signed_rect_evenodd_curves_and_dashes() {
    let mut c = Canvas2D::new(50, 50).unwrap();
    c.rect([0., 0., 40., 40.]);
    c.rect([10., 10., 20., 20.]);
    assert!(c.is_point_in_path([18., 18.], FillRule::Winding));
    assert!(!c.is_point_in_path([18., 18.], FillRule::EvenOdd));
    c.fill(FillRule::EvenOdd);
    assert_eq!(pixel(&c, 18, 18), [0; 4]);
    c.begin_path();
    c.move_to(0., 5.);
    c.line_to(40., 5.);
    c.state.line.width = 2.;
    c.set_line_dash(&[4.], 0.).unwrap();
    assert!(c.is_point_in_stroke([2., 5.]));
    assert!(!c.is_point_in_stroke([6., 5.]));
    c.clear_rect([50., 50., -50., -50.]);
    c.stroke();
    assert_eq!(pixel(&c, 6, 5), [0; 4]);
    assert_eq!(pixel(&c, 2, 5)[3], 255);
    assert!(c.set_line_dash(&[-1.], 0.).is_err());
    c.reset();
    c.round_rect([0., 0., 40., 40.], [25.; 4]).unwrap();
    c.fill(FillRule::Winding);
    assert_eq!(pixel(&c, 0, 0), [0; 4]);
    assert_eq!(pixel(&c, 20, 20)[3], 255);
    c.begin_path();
    c.move_to(0., 0.);
    c.arc_to([20., 0.], [20., 20.], 5.).unwrap();
    c.quadratic_curve_to([20., 30.], [0., 30.]);
    c.close_path();
    assert!(c.is_point_in_path([10., 10.], FillRule::Winding));
    assert!(c.arc([0., 0.], -1., 0., 1., false).is_err());
}
#[test]
fn arcs_keep_contours_transforms_and_hit_limits() {
    use core::f32::consts::{FRAC_PI_2, TAU};
    let mut c = Canvas2D::new(80, 80).unwrap();
    c.translate(40., 40.);
    c.scale(2., 1.);
    for ccw in [false, true] {
        let start = 0.3;
        let end = start + if ccw { -2. * TAU } else { 2. * TAU };
        c.ellipse([0., 0.], [18., 5.], FRAC_PI_2, start, end, ccw)
            .unwrap();
        if !ccw {
            assert!(c.is_point_in_path([40., 55.], FillRule::Winding));
            assert!(!c.is_point_in_path([53., 40.], FillRule::Winding));
            c.close_path();
        }
    }
    assert!(!c.is_point_in_path([40., 40.], FillRule::Winding));
    c.begin_path();
    c.move_to(-10., -10.);
    c.arc_to([10., -10.], [10., 10.], 5.).unwrap();
    c.line_to(10., 10.);
    c.close_path();
    c.reset_transform();
    assert!(c.is_point_in_path([50., 34.], FillRule::Winding));
    assert!(!c.is_point_in_path([59., 30.1], FillRule::Winding));
    let before = c.current_path();
    assert!(c.arc_to([10., 0.], [0., 2.], -1.).is_err());
    assert_eq!(c.current_path(), before);
    for _ in 0..4100 {
        c.line_to(20., 30.);
    }
    assert!(!c.is_point_in_path([50., 34.], FillRule::Winding));
}

#[test]
fn degenerate_arcs_and_reflected_rounded_rectangles() {
    let mut c = Canvas2D::new(60, 60).unwrap();
    c.arc_to([1., 1.], [2., 2.], 12.).unwrap();
    c.arc_to([10., 1.], [30., 1.], 12.).unwrap();
    c.arc_to([20., 1.], [20., 30.], 0.).unwrap();
    assert!(c.is_point_in_stroke([17., 1.]));
    assert!(!c.is_point_in_path([17., 1.], FillRule::Winding));
    c.begin_path();
    c.round_rect([42., 42., -40., -40.], [20., 0., 0., 0.])
        .unwrap();
    assert!(c.is_point_in_path([3., 3.], FillRule::Winding));
    assert!(!c.is_point_in_path([41., 41.], FillRule::Winding));
    c.fill(FillRule::Winding);
    assert_eq!(pixel(&c, 3, 3)[3], 255);
    assert_eq!(pixel(&c, 41, 41), [0; 4]);
}

#[test]
fn short_sweeps_and_zero_radii_keep_the_connection() {
    for sweep in [0., 1e-9, -1e-9] {
        let mut c = Canvas2D::new(40, 40).unwrap();
        c.move_to(1., 10.);
        c.arc([20., 10.], 10., 0., sweep, sweep < 0.).unwrap();
        assert!(c.is_point_in_stroke([26., 10.]));
        c.arc([30., 30.], 0., 0., 1., false).unwrap();
        assert!(c.is_point_in_stroke([30., 20.]));
    }
}

#[test]
fn curve_hits_respect_subdivision_and_coordinate_budgets() {
    let mut c = Canvas2D::new(24, 24).unwrap();
    c.rect([0., 0., 12., 12.]);
    assert!(c.is_point_in_path([5., 5.], FillRule::Winding));
    for _ in 0..80 {
        c.move_to(16., 0.);
        c.bezier_curve_to([50., 1024.], [34., -1024.], [18., 0.]);
    }
    assert!(c.current_path().unwrap().len() < 4096);
    assert!(!c.is_point_in_path([5., 5.], FillRule::Winding));
    c.begin_path();
    c.rect([0., 0., 12., 12.]);
    c.move_to(1_000_001., 10.);
    c.line_to(10., 10.);
    assert!(!c.is_point_in_path([5., 5.], FillRule::Winding));
}

#[test]
fn transform_order_and_reusable_geometry() {
    let mut c = Canvas2D::new(32, 32).unwrap();
    c.translate(20., 2.);
    c.rotate(core::f32::consts::FRAC_PI_2);
    c.scale(2., 1.);
    let p = PathBuilder::from_circle(3., 4., 2.).unwrap();
    c.fill_path(&p, FillRule::Winding);
    assert_eq!(pixel(&c, 16, 8)[3], 255);
    assert_eq!(pixel(&c, 3, 4), [0; 4]);
    c.reset_transform();
    c.clip_path(&p, FillRule::Winding);
    c.fill_rect([0., 0., 32., 32.]);
    assert_eq!(pixel(&c, 3, 4)[3], 255);
    assert_eq!(pixel(&c, 0, 0), [0; 4]);
}
#[test]
fn paint_coordinates_and_stops() {
    let mut c = Canvas2D::new(12, 12).unwrap();
    for mut g in [
        Gradient::linear([0.5, 0.5], [10.5, 0.5]),
        Gradient::radial([0.5, 0.5], 0., [0.5, 0.5], 10.).unwrap(),
    ] {
        g.add_stop(1., BLUE).unwrap();
        g.add_stop(0., RED).unwrap();
        assert!(g.add_stop(-0.1, RED).is_err());
        c.state.fill = Brush::Gradient(g);
        c.fill_rect([0., 0., 12., 12.]);
        assert_eq!(pixel(&c, 0, 0), RED);
        assert_eq!(pixel(&c, 5, 0), [128, 0, 128, 255]);
        assert_eq!(pixel(&c, 10, 0), BLUE)
    }
    let mut g = Gradient::conic([5.5, 5.5], 0.);
    g.add_stop(0., RED).unwrap();
    g.add_stop(1., BLUE).unwrap();
    c.state.fill = Brush::Gradient(g);
    c.fill_rect([0., 0., 12., 12.]);
    assert_eq!(pixel(&c, 10, 5), RED);
    assert_eq!(pixel(&c, 0, 5), [128, 0, 128, 255]);
}
#[test]
fn snapshot_pattern_crop_and_svg() {
    let mut c = Canvas2D::new(2, 1).unwrap();
    c.put_image_data([0, 0], [2, 1], &[RED, BLUE].concat())
        .unwrap();
    let image = c.snapshot();
    c.reset();
    let mut c = Canvas2D::new(12, 10).unwrap();
    c.state.fill = Brush::Pattern(image.clone(), Repeat::X, Matrix::from_translate(1., 0.));
    c.fill_rect([0., 0., 12., 10.]);
    assert_eq!(pixel(&c, 3, 0), RED);
    assert_eq!(pixel(&c, 0, 0), BLUE);
    assert_eq!(pixel(&c, 3, 1), [0; 4]);
    c.state.smoothing = false;
    c.draw_image(&image, Some([1., 0., 1., 1.]), [0., 1., 5., 4.])
        .unwrap();
    assert_eq!(pixel(&c, 0, 1), BLUE);
    c.draw_image(&image, Some([-1., 0., 2., 1.]), [0., 5., 6., 4.])
        .unwrap();
    assert_eq!(pixel(&c, 1, 6), [0; 4]);
    assert_eq!(pixel(&c, 4, 6), RED);
    let svg=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="red"/></svg>"#).unwrap();
    c.draw_image_at(&svg, [8., 2.]).unwrap();
    assert_eq!(pixel(&c, 8, 2), RED);
}
#[test]
fn copy_replaces_transparent_source_inside_clip_only() {
    let mut c = Canvas2D::new(10, 2).unwrap();
    c.state.fill = Brush::Solid(RED);
    c.fill_rect([0., 0., 10., 2.]);
    c.rect([0., 0., 8., 2.]);
    c.clip(FillRule::Winding);
    c.state.composite = BlendMode::Source;
    c.state.fill = Brush::Solid(BLUE);
    c.fill_rect([0., 0., 3., 2.]);
    assert_eq!(pixel(&c, 1, 0), BLUE);
    assert_eq!(pixel(&c, 5, 0), [0; 4]);
    assert_eq!(pixel(&c, 9, 0), RED);
}
#[test]
fn compositing_modes() {
    use BlendMode::*;
    for (mode, expected) in [
        (SourceOver, RED),
        (SourceIn, RED),
        (SourceOut, [0; 4]),
        (SourceAtop, RED),
        (DestinationOver, BLUE),
        (DestinationIn, BLUE),
        (DestinationOut, [0; 4]),
        (DestinationAtop, BLUE),
        (Xor, [0; 4]),
        (Plus, [255, 0, 255, 255]),
        (Multiply, [0, 0, 0, 255]),
        (Screen, [255, 0, 255, 255]),
        (Difference, [255, 0, 255, 255]),
        (Exclusion, [255, 0, 255, 255]),
        (Darken, [0, 0, 0, 255]),
        (Lighten, [255, 0, 255, 255]),
        (Overlay, BLUE),
        (HardLight, RED),
        (SoftLight, BLUE),
        (ColorDodge, BLUE),
        (ColorBurn, BLUE),
        (Hue, RED),
        (Saturation, RED),
        (Color, RED),
        (Luminosity, RED),
    ] {
        let mut c = Canvas2D::new(1, 1).unwrap();
        let dest = if matches!(mode, Hue | Saturation | Color | Luminosity) {
            RED
        } else {
            BLUE
        };
        c.put_image_data([0, 0], [1, 1], &dest).unwrap();
        c.state.composite = mode;
        c.state.fill = Brush::Solid(RED);
        c.fill_rect([0., 0., 1., 1.]);
        assert_eq!(pixel(&c, 0, 0), expected, "{mode:?}");
    }
}
#[test]
fn filter_then_shadow_and_offscreen_source() {
    let mut c = Canvas2D::new(16, 16).unwrap();
    c.state.shadow = Some(([6., 0.], 0., Ink::Rgb(255)));
    c.state.fill = Brush::Solid(RED);
    c.state.filters = vec![filters::invert(1.), filters::opacity(0.5)];
    c.fill_rect([-5., 0., 4., 4.]);
    assert_eq!(pixel(&c, 2, 1), [0, 0, 255, 128]);
    c.fill_rect([1., 6., 4., 4.]);
    assert_eq!(pixel(&c, 2, 7), [0, 255, 255, 128]);
    assert_eq!(pixel(&c, 8, 7), [0, 0, 255, 128]);
    c.reset();
    c.state.filters = vec![Effect::Blur(1.)];
    c.fill_rect([5., 5., 5., 5.]);
    assert!(pixel(&c, 4, 5)[3] > 0);
    assert_eq!(pixel(&c, 1, 1), [0; 4]);
}
#[test]
fn text_metrics_and_outline_share_anchor() {
    let mut c = Canvas2D::new(128, 48).unwrap();
    c.state.font.size = 24.;
    c.state.font.align = ruvis::ui::TextAlign::Center;
    let m = c.measure_text("Hello");
    assert!(m.width > 0. && m.ascent > 0.);
    let [x, y, w, h] = m.ink.unwrap();
    assert!(x < 0. && x + w > 0. && y < 0. && h > 0.);
    c.fill_text("Hello", [64., 30.]);
    let pixels = c.get_image_data([0, 0], c.size()).unwrap();
    assert!(pixels.iter().any(|&p| p > 0));
    for (i, p) in pixels.chunks_exact(4).enumerate() {
        if p[3] != 0 {
            let u = (i % 128) as f32 - 64.;
            let v = (i / 128) as f32 - 30.;
            assert!(u >= x.floor() && u < (x + w).ceil() && v >= y.floor() && v < (y + h).ceil())
        }
    }
    c.clear_rect([0., 0., 128., 48.]);
    c.stroke_text("Hello", [64., 30.]);
    assert_ne!(pixels, c.get_image_data([0, 0], c.size()).unwrap());
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU and an explicitly selected adapter"]
fn canvas_skia_gpu() {
    use ruvis::ui::{Scene, Visual, taffy::prelude::*};
    for scale in [1., 1.25, 2.] {
        let n = (128. * scale) as u32;
        let mut c = Canvas2D::new(n, n).unwrap();
        c.scale(scale, scale);
        c.state.fill = Brush::Solid([255; 4]);
        c.fill_rect([0., 0., 128., 128.]);
        let mut g = Gradient::linear([0., 0.], [128., 128.]);
        g.add_stop(0., RED).unwrap();
        g.add_stop(1., BLUE).unwrap();
        c.state.fill = Brush::Gradient(g);
        c.state.shadow = Some(([3., 4.], 2., Ink::Rgb(0)));
        c.round_rect([8., 8., 112., 75.], [10.; 4]).unwrap();
        c.fill(FillRule::Winding);
        c.state.shadow = None;
        c.state.font.size = 18.;
        c.fill_text("Canvas", [8., 110.]);
        let mut s = Scene::new(n, n, scale).unwrap();
        s.append(
            s.root(),
            Style {
                size: Size {
                    width: length(128.),
                    height: length(128.),
                },
                ..Default::default()
            },
            Visual::Picture(c.finish()),
        )
        .unwrap();
        s.render().unwrap();
        let sw = s.pixels().to_vec();
        assert_ne!(sw[0], sw[(n * n / 2 + n / 2) as usize]);
        s.set_skia_gpu_adapter(Some(
            std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap(),
        ));
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none() && stats.gpu_batches > 0);
        let count = sw
            .iter()
            .zip(s.pixels())
            .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
            .count();
        let peak = [16, 8, 0].map(|k: u32| {
            sw.iter()
                .zip(s.pixels())
                .map(|(a, b)| ((a >> k) as u8).abs_diff((b >> k) as u8))
                .max()
                .unwrap()
        });
        println!(
            "{} {scale}x {count} differing pixels, max RGB {peak:?}",
            stats.gpu_renderer.unwrap()
        );
        assert_eq!(count, 0);
    }
}

#[test]
fn retained_and_immediate_share_path_transform_clip_and_effects() {
    use ruvis::ui::{Drawing, Graphic, Vector};
    let mut path = PathBuilder::new();
    path.move_to(4., 4.);
    path.line_to(29., 4.);
    path.line_to(29., 24.);
    path.line_to(4., 24.);
    path.close();
    let p = path.finish().unwrap();
    let mut clip = PathBuilder::new();
    clip.move_to(12., 0.);
    clip.line_to(40., 0.);
    clip.line_to(40., 40.);
    clip.line_to(12., 40.);
    clip.close();
    let clip = clip.finish().unwrap();
    let rule = FillRule::Winding;
    let mut object =
        Graphic::new(Vector::path(p.clone(), Some((Ink::Rgb(0xff0000), rule)), None).unwrap());
    object.transform = Matrix::from_translate(6., 5.);
    object.clips.push((clip.clone(), rule));
    object.effects = vec![
        Effect::Blur(1.),
        Effect::Shadow([3., 2.], 1., Ink::Rgb(0xff)),
    ];
    let mut c = Canvas2D::new(48, 48).unwrap();
    c.state.transform = object.transform;
    c.clip_path(&clip, rule);
    c.state.fill = Brush::Solid(RED);
    c.state.filters = object.effects.clone();
    c.fill_path(&p, rule);
    let mut d = Drawing::new();
    d.set(1, object).unwrap();
    let export = d.export([0., 0., 48., 48.], 1., 0).unwrap();
    let data = c.get_image_data([0, 0], [48, 48]).unwrap();
    let premul: Vec<u8> = data
        .chunks_exact(4)
        .flat_map(|p| {
            let ch = |i: usize| ((p[i] as u16 * p[3] as u16 + 127) / 255) as u8;
            [ch(0), ch(1), ch(2), p[3]]
        })
        .collect();
    assert!(premul.iter().any(|v| *v != 0));
    assert_eq!(
        premul
            .iter()
            .zip(export.pixels())
            .filter(|(a, b)| a != b)
            .count(),
        0
    );
}

#[test]
fn color_filter_identities_and_layer_order() {
    let mut c = Canvas2D::new(2, 2).unwrap();
    c.state.fill = Brush::Solid([32, 70, 120, 255]);
    c.state.filters = vec![
        filters::brightness(1.),
        filters::contrast(1.),
        filters::invert(0.),
        filters::opacity(1.),
        filters::saturate(1.),
        filters::grayscale(0.),
        filters::sepia(0.),
        filters::hue_rotate(0.),
    ];
    c.fill_rect([0., 0., 2., 2.]);
    assert_eq!(pixel(&c, 0, 0), [32, 70, 120, 255]);
    c.state.filters = vec![filters::brightness(0.), filters::invert(1.)];
    c.fill_rect([0., 0., 2., 2.]);
    assert_eq!(pixel(&c, 0, 0), [255; 4]);
    c.state.filters.reverse();
    c.fill_rect([0., 0., 2., 2.]);
    assert_eq!(pixel(&c, 0, 0), [0, 0, 0, 255]);
}

#[test]
fn retained_and_immediate_circle_coverage() {
    use ruvis::ui::{Drawing, Graphic, Vector};
    let mut d = Drawing::new();
    let circle = Vector::ellipse([4., 4., 20., 20.], Some(Ink::Rgb(0)), None).unwrap();
    d.set(1, Graphic::new(circle)).unwrap();
    let export = d.export([0., 0., 32., 32.], 1., 0).unwrap();
    let mut c = Canvas2D::new(32, 32).unwrap();
    c.arc([14., 14.], 10., 0., std::f32::consts::TAU, false)
        .unwrap();
    c.fill(FillRule::EvenOdd);
    let pixels = c.get_image_data([0, 0], [32, 32]).unwrap();
    assert_eq!(
        pixels
            .chunks_exact(4)
            .zip(export.pixels().chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count(),
        0
    );
}

#[test]
fn translucent_geometry_rounds_paint_before_coverage() {
    for mut c in [
        Canvas2D::new(4, 4).unwrap(),
        Canvas2D::accelerated(4, 4).unwrap(),
    ] {
        c.state.fill = Brush::Solid([218, 47, 103, 137]);
        c.state.alpha = 0.625;
        c.fill_rect([0.5, 0., 3., 3.]);
        let row = &c.premultiplied_pixels()[..16];
        assert_eq!(&row[4..8], &[73, 16, 35, 86]);
        assert_eq!(&row[0..4], &[36, 8, 17, 43]);
        c.clear_rect([0.5, 0., 1., 1.]);
        assert_eq!(
            &c.premultiplied_pixels()[0..8],
            &[0, 0, 0, 0, 73, 16, 35, 86]
        );
    }
}

#[test]
fn builder_reports_pending_moves_and_the_final_verb_budget() {
    let mut path = ruvis::ui::canvas::PathBuilder::new();
    assert!(path.is_empty());
    assert_eq!(path.len(), 0);
    path.move_to(2., 3.);
    assert!(!path.is_empty());
    assert_eq!(path.len(), 1);
    path.move_to(3., 4.);
    assert_eq!(path.len(), 1);
    path.line_to(5., 7.);
    path.quad_to(6., 8., 7., 9.);
    path.close();
    assert_eq!(path.len(), 4);
    assert_eq!(path.clone().finish().unwrap().len(), path.len());
    path.clear();
    assert!(path.is_empty());
    assert_eq!(path.len(), 0);
}

#[test]
fn affine_order_and_backing_dimensions() {
    let values = [1., 2., 3., 4., 5., 6.];
    let m = Matrix::from(values);
    assert_eq!(<[f32; 6]>::from(m), values);
    let mut scene = ruvis::ui::Scene::new(121, 93, 1.25).unwrap();
    assert_eq!(scene.scale_factor(), 1.25);
    scene.resize(123, 90, 1.5).unwrap();
    assert_eq!(scene.scale_factor(), 1.5);
    assert_eq!(
        Canvas2D::covering_size([2.25, 3.5], scene.scale_factor()),
        Some([4, 6])
    );
    for scale in [0., -1., f32::INFINITY, f32::NAN] {
        assert_eq!(Canvas2D::covering_size([2., 4.], scale), None);
    }
    let mut c = Canvas2D::new(16, 16).unwrap();
    c.translate(4., 1.);
    c.scale(2., 3.);
    assert_eq!(
        <[f32; 6]>::from(c.state.transform),
        [2., 0., 0., 3., 4., 1.]
    );
    c.fill_rects([[1., 1., 2., 2.], [4., 4., -1., -1.]]);
    assert_eq!(pixel(&c, 6, 4), [0, 0, 0, 255]);
    assert_eq!(pixel(&c, 5, 4), [0; 4]);
}
