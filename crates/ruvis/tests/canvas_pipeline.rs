#![cfg(feature = "ui")]
use ruvis::ui::{canvas::*, taffy::prelude::*, *};
fn host() -> (Scene, Handle) {
    let mut s = Scene::new(96, 64, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(96.),
                    height: length(64.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    (s, h)
}
fn pattern() -> Image {
    let mut c = Canvas2D::new(2, 2).unwrap();
    c.put_image_data(
        [0, 0],
        [2, 2],
        &[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    )
    .unwrap();
    c.finish()
}
fn draw(c: &mut Canvas2D) {
    let mut g = Gradient::linear([0., 0.], [64., 0.]);
    g.add_stop(0., [255, 0, 0, 255]).unwrap();
    g.add_stop(1., [0, 0, 255, 255]).unwrap();
    c.state.fill = Brush::Gradient(g);
    c.fill_rect([0., 0., 64., 16.]);
    c.state.fill = Brush::Pattern(pattern(), Repeat::Both, Matrix::identity());
    c.fill_rect([0., 16., 24., 16.]);
    c.state.smoothing = false;
    c.draw_image(&pattern(), None, [32., 16., 32., 16.])
        .unwrap();
    c.save();
    c.rect([0., 32., 16., 16.]);
    c.clip(FillRule::Winding);
    c.state.fill = Brush::Solid([255, 0, 0, 255]);
    c.fill_rect([0., 0., 96., 64.]);
    c.restore();
    c.state.fill = Brush::Solid([0, 255, 0, 255]);
    c.state.filters = vec![filters::invert(1.)];
    c.state.shadow = Some(([12., 0.], 0., Ink::Rgb(0x123456)));
    c.fill_rect([32., 32., 8., 8.]);
}
#[test]
fn software_replay_and_fallback() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    let mut reference = Canvas2D::new(96, 64).unwrap();
    draw(&mut c);
    draw(&mut reference);
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(5));
    assert!(
        c.get_image_data([0, 0], c.size()).unwrap()
            == reference.get_image_data([0, 0], reference.size()).unwrap()
    );
    c.state.filters = vec![Effect::Blur(9.)];
    c.fill_rect([1., 1., 3., 3.]);
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Bitmap);
}
#[test]
fn encoders() {
    let mut c = Canvas2D::new(16, 16).unwrap();
    c.state.fill = Brush::Solid([255, 0, 0, 128]);
    c.fill_rect([0., 0., 16., 16.]);
    for format in [
        Encoding::Png,
        #[cfg(feature = "webp")]
        Encoding::WebP,
        Encoding::Jpeg {
            quality: 100,
            matte: [255; 3],
        },
    ] {
        let bytes = c.encode(format).unwrap();
        let decoded = Image::decode(&bytes).unwrap();
        assert_eq!(decoded.intrinsic_size(), [16., 16.]);
        let mut other = Canvas2D::new(16, 16).unwrap();
        other.draw_image_at(&decoded, [0., 0.]).unwrap();
        let rgba = other.get_image_data([0, 0], [1, 1]).unwrap();
        if matches!(format, Encoding::Jpeg { .. }) {
            assert_eq!(rgba[3], 255);
            assert!(rgba[1].abs_diff(127) <= 2)
        } else {
            assert_eq!(rgba, [255, 0, 0, 128])
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn independent_worker_frames() {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let (go, wait) = mpsc::channel();
    let (entered, ready) = mpsc::channel();
    let worker = FrameWorker::new([96, 64], move || tx.send(()).unwrap()).unwrap();
    worker.submit(1, move |_| {
        entered.send(()).unwrap();
        wait.recv().unwrap();
        Ok(())
    });
    ready.recv().unwrap();
    assert_eq!(worker.submit(2, |_| Ok(())), None);
    assert_eq!(
        worker.submit(3, |c| {
            draw(c);
            Ok(())
        }),
        Some(2)
    );
    go.send(()).unwrap();
    for _ in 0..2 {
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap()
    }
    let frame = worker.take().unwrap();
    assert_eq!(frame.sequence, 3);
    assert_eq!(frame.image.unwrap().intrinsic_size(), [96., 64.]);
    worker.join().unwrap();
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires native Skia GPU and RUVIS_TEST_LUID"]
fn accelerated() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    draw(&mut c);
    c.sync(&mut s, h).unwrap();
    s.render().unwrap();
    let expected = s.pixels().to_vec();
    let mut renderer = SkiaGpuRenderer::new(Some(
        std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap(),
    ))
    .unwrap();
    let st = renderer.render(&mut s, false).unwrap();
    println!(
        "{:?} {} paths {} uploaded",
        st.gpu_renderer, st.gpu_paths, st.gpu_upload_bytes
    );
    assert_eq!(st.gpu_layer_bytes, 0);
    // One Skia display record owns the entire Canvas program.
    assert!(st.gpu_renderer.is_some() && st.gpu_fallback.is_none());
    assert_eq!((st.gpu_paths, st.gpu_canvas_upload_bytes), (1, 0));
    assert_eq!(renderer.request_readback().unwrap(), 96 * 64 * 4);
    assert!(renderer.request_readback().is_err());
    s.resize(192, 128, 2.).unwrap();
    renderer.render(&mut s, false).unwrap();
    let t = std::time::Instant::now();
    let out = loop {
        if let Some(output) = renderer.poll_readback().unwrap() {
            break output;
        }
        assert!(t.elapsed().as_secs() < 15);
        std::thread::yield_now()
    };
    assert_eq!(out.size, [96, 64]);
    assert_eq!(out.rgba.len(), 96 * 64 * 4);
    let mut differences = 0;
    for (i, (p, &rgb)) in out
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(&expected)
        .enumerate()
    {
        if p[..3] != rgb.to_be_bytes()[1..] {
            if differences < 4 {
                println!("{} {} {:?} {:06x}", i % 96, i / 96, p, rgb)
            }
            differences += 1
        }
    }
    assert_eq!(differences, 0);
}

#[test]
fn moving_path_invalidates_both_extents() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    for x in [10., 20.] {
        c.reset();
        c.fill_rect([0., 48., 96., 8.]);
        c.fill_rect([x, 8., 6., 6.]);
        c.sync(&mut s, h).unwrap();
        let damage = s.render().unwrap().damage.unwrap();
        if x == 20. {
            assert_eq!(damage.edges(), [10, 8, 26, 14]);
            let (mut other, leaf) = host();
            c.sync(&mut other, leaf).unwrap();
            other.render().unwrap();
            assert_eq!(other.pixels(), s.pixels());
        }
        c.sync(&mut s, h).unwrap();
        assert!(s.render().unwrap().damage.is_none());
    }
}

#[test]
fn repeated_batch_reuses_program_until_mutation() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    draw(&mut c);
    c.sync(&mut s, h).unwrap();
    s.render().unwrap();
    c.sync(&mut s, h).unwrap();
    assert!(s.render().unwrap().damage.is_none());
    c.clear_rect([0., 0., 16., 8.]);
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(6));
    assert!(s.render().unwrap().damage.is_some());
    assert_eq!(s.pixels()[0] & 0xffffff, 0xffffff);
    s.resize(192, 128, 2.).unwrap();
    s.render().unwrap();
    c.reset();
    c.state.alpha = 0.5;
    for _ in 0..65 {
        c.fill_rect([0., 0., 1., 1.])
    }
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Bitmap);
}

#[test]
fn css_tables_and_matrix_opacity_keep_distinct_precision() {
    let mut c = Canvas2D::new(4, 4).unwrap();
    for (effect, expected) in [
        (filters::css::contrast(0.5), [63, 64, 127, 255]),
        (filters::css::brightness(0.5), [0, 0, 64, 255]),
        (filters::css::invert(1.), [255, 254, 127, 255]),
    ] {
        c.reset();
        c.state.fill = Brush::Solid([0, 1, 128, 255]);
        c.state.filters = vec![effect];
        c.fill_rect([0., 0., 4., 4.]);
        assert_eq!(c.get_image_data([0, 0], [1, 1]).unwrap(), expected);
    }
    for (effect, alpha) in [
        (filters::css::opacity(0.5), 127),
        (filters::opacity(0.5), 128),
    ] {
        c.reset();
        c.state.filters = vec![effect];
        c.fill_rect([0., 0., 4., 4.]);
        assert_eq!(c.get_image_data([1, 1], [1, 1]).unwrap()[3], alpha);
    }
}

#[test]
fn ordered_gradient_follows_device_coordinates_and_ignores_filter_padding() {
    let mut g = Gradient::linear([0., 0.], [16., 0.]);
    g.add_stop(0., [0, 0, 0, 255]).unwrap();
    g.add_stop(1., [255, 255, 255, 255]).unwrap();
    g.set_dither(true);
    let mut c = Canvas2D::new(24, 16).unwrap();
    c.state.fill = Brush::Gradient(g);
    c.translate(4., 0.);
    c.fill_rect([0., 0., 16., 16.]);
    let first = c.get_image_data([4, 0], [16, 8]).unwrap();
    assert_eq!(first, c.get_image_data([4, 8], [16, 8]).unwrap());
    assert!(
        first
            .as_chunks::<64>()
            .0
            .iter()
            .any(|row| row != &first[..64])
    );
    c.state.shadow = Some(([3., 1.], 2., Ink::Rgba(0)));
    c.fill_rect([0., 0., 16., 16.]);
    assert_eq!(first, c.get_image_data([4, 0], [16, 8]).unwrap());
}

#[test]
fn circle_path_lifetime_and_gaussian_symmetry() {
    let mut c = Canvas2D::new(32, 32).unwrap();
    c.arc([16., 16.], 9., 0., std::f32::consts::TAU, false)
        .unwrap();
    c.fill(FillRule::Winding);
    assert_eq!(c.get_image_data([16, 16], [1, 1]).unwrap()[3], 255);
    c.clear_rect([0., 0., 32., 32.]);
    c.rect([13., 13., 6., 6.]);
    c.fill(FillRule::EvenOdd);
    assert_eq!(c.get_image_data([16, 16], [1, 1]).unwrap()[3], 0);
    c.reset();
    c.state.filters = vec![Effect::GaussianBlur(1.5)];
    c.fill_rect([12., 4., 8., 24.]);
    for x in 0..16 {
        assert_eq!(
            c.get_image_data([x, 16], [1, 1]).unwrap(),
            c.get_image_data([31 - x, 16], [1, 1]).unwrap()
        );
    }
}

#[test]
fn quadratic_fill_replays_with_either_winding_and_rejects_zero_area() {
    for (first, last) in [(4., 28.), (28., 4.)] {
        for control_y in [2., 26.] {
            let mut expected = None;
            for mut c in [
                Canvas2D::new(32, 32).unwrap(),
                Canvas2D::accelerated(32, 32).unwrap(),
            ] {
                c.move_to(first, 26.);
                c.quadratic_curve_to([16., control_y], [last, 26.]);
                c.fill(FillRule::Winding);
                let data = c.get_image_data([0, 0], [32, 32]).unwrap();
                if control_y == 26. {
                    assert!(data.iter().all(|&v| v == 0));
                } else {
                    assert_eq!(data[(20 * 32 + 16) * 4 + 3], 255);
                    assert_eq!(data[(8 * 32 + 16) * 4 + 3], 0);
                }
                assert_eq!(expected.get_or_insert_with(|| data.clone()), &data);
            }
        }
    }
}

#[test]
fn text_strikes_follow_backing_coordinates_without_quantizing_metrics() {
    let mut c = Canvas2D::new(48, 40).unwrap();
    c.state.font.size = 18.;
    let metrics = c.measure_text("R");
    assert!(metrics.width > 0.);
    for stroke in [false, true] {
        let mut render = |x: f32, y: f32, tx: f32| {
            c.reset_transform();
            c.clear_rect([0., 0., 48., 40.]);
            c.translate(tx, 0.);
            assert_eq!(c.measure_text("R").ink, metrics.ink);
            if stroke {
                c.stroke_text("R", [x, y]);
            } else {
                c.fill_text("R", [x, y]);
            }
            c.get_image_data([0, 0], c.size()).unwrap()
        };
        let a = render(6., 24., 0.);
        assert_eq!(a, render(6.09375, 24.46875, 0.));
        let b = render(6.125, 24., 0.);
        assert!(a != b);
        assert_eq!(b, render(6.0625, 24., 0.0625));
        assert!(a != render(6., 24.5, 0.));
    }
}

#[test]
fn cached_text_replays_and_keeps_strokes_separate() {
    let mut outputs = Vec::new();
    for mut c in [
        Canvas2D::new(96, 64).unwrap(),
        Canvas2D::accelerated(96, 64).unwrap(),
    ] {
        c.state.font.size = 18.;
        let metrics = c.measure_text("Run");
        c.save();
        c.state.text_masks = true;
        c.fill_text("Run", [4., 20.]);
        c.state.fill = Brush::Solid([235, 12, 11, 255]);
        c.fill_text("Run", [50., 20.]);
        c.stroke_text("Run", [4., 48.]);
        c.state.line.width = 3.;
        c.stroke_text("Run", [50., 48.]);
        assert_eq!(metrics.width, c.measure_text("Run").width);
        c.restore();
        assert!(!c.state.text_masks);
        if !outputs.is_empty() {
            let (mut scene, h) = host();
            assert_eq!(c.sync(&mut scene, h).unwrap(), CanvasSubmission::Paths(4));
        }
        let data = c.get_image_data([0, 0], c.size()).unwrap();
        let alpha = |x, y| {
            c.get_image_data([x, y], [44, 28])
                .unwrap()
                .chunks_exact(4)
                .map(|p| u32::from(p[3]))
                .sum::<u32>()
        };
        assert!(alpha(4, 26) > 0 && alpha(50, 26) > alpha(4, 26));
        assert!(data.chunks_exact(4).any(|p| p[0] > 200 && p[1] < 30));
        outputs.push(data);
    }
    assert!(outputs[0] == outputs[1]);
}

#[test]
fn text_geometry_is_reusable_without_raster_state() {
    let mut c = Canvas2D::new(96, 64).unwrap();
    c.state.font.size = 18.;
    let p = c.text_path("Hi", [4., 22.]).unwrap();
    c.state.text_masks = true;
    c.scale(2., 2.);
    assert_eq!(p, c.text_path("Hi", [4., 22.]).unwrap());
    assert!(
        c.get_image_data([0, 0], c.size())
            .unwrap()
            .iter()
            .all(|&x| x == 0)
    );
    let v = Vector::path(p, Some((Ink::Rgb(0xff0000), FillRule::Winding)), None).unwrap();
    let mut drawing = Drawing::new();
    drawing.set(1, Graphic::new(v)).unwrap();
    assert!(
        drawing
            .export([0., 0., 96., 64.], 1., 0)
            .unwrap()
            .pixels()
            .iter()
            .any(|&x| x != 0)
    );
}

#[test]
fn translated_vector_text_replays_over_prior_paint() {
    let render = |mut c: Canvas2D| {
        c.state.fill = Brush::Solid([25, 36, 51, 255]);
        c.fill_rect([0., 0., 96., 64.]);
        c.translate(-3.25, 0.5);
        c.state.font.size = 24.;
        c.state.fill = Brush::Solid([240, 160, 32, 255]);
        c.fill_text("Ag", [0., 28.]);
        c.state.stroke = Brush::Solid([23, 147, 205, 255]);
        c.stroke_text("Ag", [0., 55.]);
        let data = c.get_image_data([0, 0], c.size()).unwrap();
        assert!(data.as_chunks::<4>().0.iter().any(|p| p[0] > 25));
        data
    };
    assert_eq!(
        render(Canvas2D::new(96, 64).unwrap()),
        render(Canvas2D::accelerated(96, 64).unwrap())
    );
}

#[test]
fn translucent_integer_rects_match_general_coverage() {
    let mut fast = Canvas2D::new(47, 31).unwrap();
    let mut reference = Canvas2D::new(47, 31).unwrap();
    for (area, alpha) in [
        ([-4., 5., 18., 32.], 0.75),
        ([8., 11., 22., 12.], 0.3),
        ([49., 23., -38., -21.], 0.63),
        ([48., 8., 9., 2.], 0.8),
    ] {
        for c in [&mut fast, &mut reference] {
            c.state.fill = Brush::Solid([41, 227, 133, 189]);
            c.state.alpha = alpha;
        }
        fast.fill_rect(area);
        reference.begin_path();
        reference.rect(area);
        reference.rect([80., 80., 2., 2.]);
        reference.fill(FillRule::Winding);
        assert_eq!(
            fast.get_image_data([0, 0], fast.size()).unwrap(),
            reference.get_image_data([0, 0], reference.size()).unwrap()
        );
    }
}

#[test]
fn stroke_text_integer_translation_preserves_edge_coverage() {
    let render = |offset: i32| {
        let mut c = Canvas2D::new(640, 96).unwrap();
        c.state.font.size = 22.;
        c.stroke_text("Qo", [5.25 + offset as f32, 34.]);
        c.get_image_data([offset, 0], [72, 56]).unwrap()
    };
    let origin = render(0);
    assert!(origin.iter().any(|&v| v != 0));
    assert_eq!(origin, render(511));
}

#[test]
fn overlapping_strokes_preserve_per_glyph_coverage() {
    let render = |masks| {
        let mut c = Canvas2D::new(160, 64).unwrap();
        c.state.font.size = 24.;
        c.state.line.width = 4.;
        c.state.text_masks = masks;
        c.stroke_text("AVAVA", [8., 38.]);
        c.get_image_data([0, 0], c.size()).unwrap()
    };
    let vector = render(false);
    assert!(vector.iter().any(|&v| v != 0));
    let masks = render(true);
    let different = vector.iter().zip(masks).filter(|(a, b)| **a != *b).count();
    assert_eq!(different, 0);
}

#[test]
fn fill_phase_is_independent_of_integer_translation() {
    let render = |base: i32, phase: f32| {
        let mut c = Canvas2D::new(1152, 48).unwrap();
        c.state.font.size = 18.;
        c.fill_text("Svo", [base as f32 + phase + 5., 28.]);
        c.get_image_data([base, 0], [80, 48]).unwrap()
    };
    for phase in [0., 0.25, 0.5, 0.75] {
        assert_eq!(render(0, phase), render(1024, phase));
    }
}
