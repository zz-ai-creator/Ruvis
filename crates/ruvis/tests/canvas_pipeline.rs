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
#[cfg(all(windows, feature = "gles"))]
#[test]
#[ignore = "requires native ANGLE and RUVIS_TEST_LUID"]
fn accelerated() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    draw(&mut c);
    c.sync(&mut s, h).unwrap();
    s.render().unwrap();
    let expected = s.pixels().to_vec();
    let mut renderer = AngleRenderer::new(Some(
        std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap(),
    ))
    .unwrap();
    let st = renderer.render(&mut s, false).unwrap();
    println!(
        "{:?} {} paths {} uploaded",
        st.gpu_renderer, st.gpu_paths, st.gpu_upload_bytes
    );
    assert_eq!(st.gpu_layer_bytes, 0);
    assert_eq!(st.gpu_paths, 5);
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
