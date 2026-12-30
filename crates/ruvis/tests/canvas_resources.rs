#![cfg(feature = "ui")]
use ruvis::ui::{canvas::*, taffy::prelude::*, *};

fn host() -> (Scene, Handle) {
    let mut scene = Scene::new(96, 64, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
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
    (scene, h)
}
fn image() -> Image {
    let mut c = Canvas2D::new(256, 256).unwrap();
    c.state.fill = Brush::Solid([119, 44, 26, 255]);
    c.fill_rect([0., 0., 256., 256.]);
    c.finish()
}
#[test]
fn repeated_source_preserves_placements() {
    let (mut s, h) = host();
    let src = image();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    for i in 0..8 {
        c.draw_image(
            &src.clone(),
            Some([0., 0., 8., 8.]),
            [i as f32 * 12., 4., 8., 8.],
        )
        .unwrap();
    }
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(8));
    s.render().unwrap();
    for i in 0..8 {
        assert_eq!(s.pixels()[5 * 96 + i * 12 + 2] & 0xffffff, 0x772c1a);
    }
}

#[test]
fn patterns_and_crops_share_storage_but_not_state() {
    let (mut s, h) = host();
    let src = image();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    c.draw_image_at(&src, [0., 0.]).unwrap();
    c.state.fill = Brush::Pattern(src.clone(), Repeat::Both, Matrix::identity());
    c.fill_rect([0., 0., 12., 12.]);
    c.draw_image_at(&image(), [20., 0.]).unwrap();
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(3));
    assert_eq!(c.stats().shared_image_bytes, 256 * 256 * 4);
    assert!(c.stats().program_bytes >= 2 * 256 * 256 * 4);
    assert_eq!(c.stats().fallback, None);
}

#[test]
fn failed_program_reuses_pixels_until_mutation() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    for _ in 0..8 {
        c.draw_image_at(&image(), [0., 0.]).unwrap();
    }
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Bitmap);
    assert_eq!(c.stats().fallback, Some(CanvasFallback::ProgramLimit));
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Bitmap);
    let (mut other, k) = host();
    c.sync(&mut other, k).unwrap();
    other.render().unwrap();
    assert_eq!(other.pixels()[5] & 0xffffff, 0x772c1a);
    assert_eq!(c.stats().snapshots, 1);
    assert_eq!(c.stats().full_replays, 1);
    c.state.fill = Brush::Solid([255, 0, 0, 255]);
    c.fill_rect([0., 0., 8., 8.]);
    c.sync(&mut s, h).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[5] & 0xffffff, 0xff0000);
    assert_eq!(c.stats().snapshots, 2);
    assert_eq!(other.pixels()[5] & 0xffffff, 0x772c1a);
    c.put_image_data([0, 0], [1, 1], &[1, 2, 3, 255]).unwrap();
    assert_eq!(c.stats().fallback, Some(CanvasFallback::PixelAccess));
    assert_eq!(c.get_image_data([0, 0], [1, 1]).unwrap(), [1, 2, 3, 255]);
    c.reset();
    assert_eq!(c.stats().fallback, None);
    assert_eq!(c.get_image_data([0, 0], [1, 1]).unwrap(), [0; 4]);
}

#[test]
fn regional_reads_match_software_across_edges_and_mutations() {
    for alpha in [1., 0.5] {
        let mut c = Canvas2D::accelerated(128, 96).unwrap();
        let mut cpu = Canvas2D::new(128, 96).unwrap();
        for (rect, color) in [
            ([-4., -8., 160., 124.], [7, 191, 109, 201]),
            ([3., 2., 18., 27.], [123, 1, 99, 255]),
        ] {
            for canvas in [&mut c, &mut cpu] {
                canvas.state.alpha = alpha;
                canvas.state.fill = Brush::Solid(color);
                canvas.fill_rect(rect);
            }
            for at in [
                [1, 2],
                [-2, -3],
                [5, 6],
                [125, 93],
                [i32::MIN, 0],
                [i32::MAX, 0],
            ] {
                let expected = cpu.get_image_data(at, [7, 8]).unwrap();
                for _ in 0..2 {
                    assert_eq!(c.get_image_data(at, [7, 8]).unwrap(), expected);
                }
            }
        }
        assert_eq!(c.stats().local_replays, 8);
        assert_eq!(c.stats().cache_hits, 8);
        assert_eq!(c.stats().full_replays, 0);
        assert_eq!(
            c.get_image_data([0, 0], c.size()).unwrap(),
            cpu.get_image_data([0, 0], cpu.size()).unwrap()
        );
        assert_eq!(c.stats().full_replays, 1);
        c.clear_rect([0., 0., 128., 96.]);
        assert_eq!(c.get_image_data([4, 4], [1, 1]).unwrap(), [0; 4]);
    }
}
#[test]
fn nonlocal_replay_and_clip_scratch_do_not_leak() {
    let mut c = Canvas2D::accelerated(80, 64).unwrap();
    let mut cpu = Canvas2D::new(80, 64).unwrap();
    for canvas in [&mut c, &mut cpu] {
        canvas.rect([2., 2., 41., 42.]);
        canvas.clip(FillRule::Winding);
        canvas.state.shadow = Some(([4., 0.], 2., Ink::Rgb(0x003388)));
        canvas.state.filters = vec![Effect::GaussianBlur(1.)];
        canvas.fill_rect([20., 8., 39., 20.]);
        canvas.fill_rect([4., 12., 9., 11.]);
    }
    // Immediate Skia drawing does not rent CPU replay buffers.
    assert_eq!(
        (cpu.stats().buffer_bytes, cpu.stats().buffer_reuses),
        (0, 0)
    );
    for at in [[16, 13], [44, 9], [2, 5]] {
        assert_eq!(
            c.get_image_data(at, [7, 8]).unwrap(),
            cpu.get_image_data(at, [7, 8]).unwrap()
        );
    }
    assert_eq!(c.stats().local_replays, 0);
    assert_eq!(c.stats().full_replays, 1);
    c.release_buffers();
    assert_eq!(
        c.get_image_data([0, 0], c.size()).unwrap(),
        cpu.get_image_data([0, 0], cpu.size()).unwrap()
    );
    assert_eq!(c.stats().full_replays, 2);
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU and RUVIS_TEST_LUID"]
fn repeated_source_gpu() {
    let (mut s, h) = host();
    let mut c = Canvas2D::accelerated(96, 64).unwrap();
    let mut source = Canvas2D::new(256, 256).unwrap();
    for i in 0..8u8 {
        source.state.fill = Brush::Solid([i * 30, 200 - i * 10, 83, 255]);
        source.fill_rect([i as f32 * 8., 0., 8., 8.]);
    }
    let src = source.finish();
    for i in 0..8 {
        c.draw_image(
            &src,
            Some([i as f32 * 8., 0., 8., 8.]),
            [i as f32 * 12., 4., 8., 8.],
        )
        .unwrap();
    }
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(8));
    s.render().unwrap();
    let expected = s.pixels().to_vec();
    let mut renderer = SkiaGpuRenderer::new(Some(
        std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap(),
    ))
    .unwrap();
    let stats = renderer.render(&mut s, true).unwrap();
    println!(
        "{:?} {} bytes",
        stats.gpu_renderer, stats.gpu_canvas_upload_bytes
    );
    assert!(stats.gpu_renderer.is_some() && stats.gpu_fallback.is_none());
    assert_eq!(
        (stats.gpu_canvas_upload_bytes, stats.gpu_atlas_bytes),
        (0, 0)
    );
    assert_eq!(stats.gpu_paths, 1);
    assert_eq!(stats.gpu_layer_bytes, 0);
    assert!(s.pixels() == expected);
    c.sync(&mut s, h).unwrap();
    assert_eq!(
        renderer
            .render(&mut s, false)
            .unwrap()
            .gpu_canvas_upload_bytes,
        0
    );
}

#[test]
fn incremental_bitmaps_match_full_scene_replacement() {
    for (w, h, fit) in [
        (96, 64, ImageFit::Stretch),
        (63, 41, ImageFit::Stretch),
        (141, 93, ImageFit::Stretch),
        (36, 49, ImageFit::Contain),
        (73, 52, ImageFit::Cover),
    ] {
        let (mut scene, node) = host();
        let (mut oracle, leaf) = host();
        scene.set_image_fit(node, fit).unwrap();
        oracle.set_image_fit(leaf, fit).unwrap();
        let mut c = Canvas2D::new(w, h).unwrap();
        for frame in 0..12 {
            c.state.fill = Brush::Solid([20 * frame, 33, 111, 255]);
            match frame {
                0 => c.fill_rect([0., 0., w as f32, h as f32]),
                1 => c.fill_rects([[0., 0., 3., 3.], [w as f32, h as f32, -4., -4.]]),
                2 => {
                    c.fill_rects((0..18).map(|i| [(i * 5 % w) as f32, (i * 3 % h) as f32, 2., 3.]))
                }
                3 => c.clear_rect([12., 14., -6., -4.]),
                4 => c
                    .put_image_data([2, 2], [1, 1], &[14, 22, 45, 255])
                    .unwrap(),
                5 => c.fill_rect([1.5, 3.5, 11., 9.]),
                6 => c.clear_rect([-20., -20., 18., 18.]),
                7 => c.reset(),
                _ => c.fill_rect([f32::from(frame) * 2., 17., 1., 1.]),
            }
            c.sync(&mut scene, node).unwrap();
            scene.render().unwrap();
            let bytes = c.get_image_data([0, 0], [w, h]).unwrap();
            oracle
                .apply(vec![Change::Visual(
                    leaf,
                    Visual::Picture(Image::from_rgba8(w, h, &bytes).unwrap()),
                )])
                .unwrap();
            oracle.render().unwrap();
            assert!(
                scene.pixels() == oracle.pixels(),
                "{w}x{h} {fit:?} frame {frame}"
            );
            c.sync(&mut scene, node).unwrap();
            assert!(scene.render().unwrap().damage.is_none());
        }
    }
}

#[test]
fn scene_identity_and_retained_snapshots_survive_sparse_writes() {
    let (mut a, ha) = host();
    let (mut b, hb) = host();
    let mut c = Canvas2D::new(96, 64).unwrap();
    c.fill_rect([0., 0., 96., 64.]);
    let first = c.snapshot();
    c.sync(&mut a, ha).unwrap();
    c.sync(&mut b, hb).unwrap();
    a.render().unwrap();
    b.render().unwrap();
    let original = b.pixels().to_vec();
    c.clear_rect([1., 1., 2., 2.]);
    c.sync(&mut a, ha).unwrap();
    a.render().unwrap();
    b.render().unwrap();
    assert_ne!(a.pixels()[97], original[97]);
    assert!(b.pixels() == original);
    c.clear_rect([8., 8., 2., 2.]);
    c.sync(&mut b, hb).unwrap();
    b.render().unwrap();
    assert_eq!(a.pixels()[97], b.pixels()[97]);
    assert_ne!(a.pixels()[776], b.pixels()[776]);
    a.apply(vec![Change::Visual(ha, Visual::Picture(first))])
        .unwrap();
    a.render().unwrap();
    assert!(a.pixels() == original);
    c.sync(&mut a, ha).unwrap();
    a.render().unwrap();
    assert!(a.pixels() == b.pixels());
}

#[test]
fn alternating_canvases_and_reflected_clear_keep_independent_contents() {
    let (mut scene, node) = host();
    let mut a = Canvas2D::new(96, 64).unwrap();
    let mut b = Canvas2D::new(96, 64).unwrap();
    a.state.fill = Brush::Solid([255, 0, 0, 255]);
    b.state.fill = Brush::Solid([0, 255, 0, 255]);
    a.fill_rect([0., 0., 96., 64.]);
    b.fill_rect([0., 0., 96., 64.]);
    for c in [&a, &b] {
        c.sync(&mut scene, node).unwrap();
        scene.render().unwrap();
    }
    a.translate(32., 16.);
    a.scale(-2., -1.);
    a.clear_rect([2., 3., 4., 5.]);
    a.sync(&mut scene, node).unwrap();
    scene.render().unwrap();
    for (i, pixel) in scene.pixels().iter().enumerate() {
        let cleared = (20..28).contains(&(i % 96)) && (8..13).contains(&(i / 96));
        assert_eq!(pixel & 0xffffff, if cleared { 0xffffff } else { 0xff0000 });
    }
    b.sync(&mut scene, node).unwrap();
    scene.render().unwrap();
    assert!(scene.pixels().iter().all(|v| v & 0xffffff == 0x00ff00));
}
