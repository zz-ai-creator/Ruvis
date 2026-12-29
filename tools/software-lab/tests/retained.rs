#![cfg(all(feature = "retained", windows))]
use ruvis::ui::{taffy::prelude::*, *};
fn style(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}
fn render_pair(scale: f32) {
    let scenes = [true, false].map(|cache| {
        let mut s = Scene::new((400. * scale) as u32, (260. * scale) as u32, scale).unwrap();
        s.set_skia_renderer(true);
        s.set_render_timing(true);
        if !cache {
            s.set_render_cache_budget(0);
        }
        let root = s.root();
        let card = s
            .append(
                root,
                style(10., 10., 370., 220.),
                Visual::Panel(Ink::Rgb(0xFFFFFF), 13.),
            )
            .unwrap();
        s.set_gradient(
            card,
            Some(LinearGradient {
                start: [0., 0.],
                end: [1., 0.],
                from: Ink::Rgb(0xff9966),
                to: Ink::Rgb(0x8877ee),
            }),
        )
        .unwrap();
        s.set_box_shadows(
            card,
            &[Shadow {
                x: 2.,
                y: 4.,
                blur: 8.,
                spread: 0.,
                color: Ink::Rgb(0x222222),
            }],
        )
        .unwrap();
        let back = s
            .append(
                card,
                style(75., 50., 80., 100.),
                Visual::Panel(Ink::Rgb(0x4480aa), 8.),
            )
            .unwrap();
        let glass = s
            .append(
                card,
                style(50., 60., 210., 56.),
                Visual::Panel(Ink::Rgba(0xffffff50), 8.),
            )
            .unwrap();
        s.set_layer_style(
            glass,
            Some(LayerStyle {
                backdrop_blur: 5.,
                ..Default::default()
            }),
        )
        .unwrap();
        let label = s
            .append(
                glass,
                style(8., 8., 140., 35.),
                Visual::Text("Start".into(), 16., 500, Ink::Rgb(0x123456)),
            )
            .unwrap();
        let photo = s
            .append(card, style(291., 161., 50., 44.), Visual::Empty)
            .unwrap();
        let st = s.render().unwrap();
        assert!(!st.skia_fallback);
        assert_eq!(st.skia_blurs, 1);
        assert_eq!(st.skia_shadows, 1);
        (s, back, label, photo)
    });
    let [mut a, mut b] = scenes;
    for k in 0..18 {
        for (s, back, label, photo) in [&mut a, &mut b] {
            let mut updates = vec![Change::Visual(
                *label,
                Visual::Text(format!("相邻 frame {k}"), 16., 500, Ink::Rgb(0x123456)),
            )];
            match k {
                4 => updates.push(Change::Visual(*back, Visual::Panel(Ink::Rgb(0x996644), 8.))),
                5 => updates.push(Change::Layout(
                    *back,
                    Box::new(style(270., 110., 80., 100.)),
                )),
                6 => updates.push(Change::Layout(*label, Box::new(style(14., 10., 122., 31.)))),
                7 => updates.push(Change::Layout(*back, Box::new(style(0., 0., 120., 99.)))),
                8 | 9 => s
                    .set_surface_bitmap(
                        *photo,
                        Some(SurfaceBitmap::rgba8(5, 4, [k, 80, 201, 173].repeat(20)).unwrap()),
                    )
                    .unwrap(),
                10 => s.set_surface_bitmap(*photo, None).unwrap(),
                11 => s.resize(511, 339, 1.25).unwrap(),
                13 => s.resize(400, 260, 1.).unwrap(),
                15 => updates.push(Change::Accent(0xff2200)),
                _ => {}
            }
            s.apply(updates).unwrap();
            let st = s.render().unwrap();
            assert!(!st.skia_fallback);
            if k < 4 && s.render_cache_bytes() != 0 {
                assert!(st.retained_draws >= 3);
                assert_eq!(st.skia_blurs, 0);
                assert_eq!(st.skia_shadows, 0);
                assert_eq!(st.skia_draws[0], 0);
            }
            assert!(s.pixels().iter().all(|v| v >> 24 == 0));
        }
        assert_eq!(b.0.render_cache_bytes(), 0);
        assert!(a.0.render_cache_bytes() > 0);
        let diff =
            a.0.pixels()
                .iter()
                .zip(b.0.pixels())
                .filter(|(a, b)| a != b)
                .count();
        assert_eq!(diff, 0, "scale {scale} update {k}");
    }
}
#[test]
fn cached_matches_full() {
    for scale in [1., 1.25, 2.] {
        render_pair(scale);
    }
}
#[test]
fn filtered_group_stays_in_skia_and_can_rejoin() {
    let mut s = Scene::new(128, 96, 1.).unwrap();
    s.set_skia_renderer(true);
    let h = s
        .append(
            s.root(),
            style(0., 0., 100., 60.),
            Visual::Panel(Ink::Rgb(0x3294ac), 0.),
        )
        .unwrap();
    let _ = s.render().unwrap();
    let expected = s.pixels().to_vec();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            filters: vec![Effect::GaussianBlur(2.)],
            ..Default::default()
        }),
    )
    .unwrap();
    assert!(!s.render().unwrap().skia_fallback);
    assert_ne!(s.pixels(), expected);
    s.set_layer_style(h, None).unwrap();
    assert!(!s.render().unwrap().skia_fallback);
    assert!(s.pixels() == expected);
}
#[test]
fn blur_reads_nearby_source_and_only_writes_inside() {
    let mut s = Scene::new(96, 96, 1.).unwrap();
    s.set_skia_renderer(true);
    let root = s.root();
    let source = s
        .append(
            root,
            style(0., 0., 48., 96.),
            Visual::Panel(Ink::Rgb(0), 0.),
        )
        .unwrap();
    let glass = s
        .append(
            root,
            style(48., 8., 40., 72.),
            Visual::Panel(Ink::Rgba(0), 0.),
        )
        .unwrap();
    s.set_layer_style(
        glass,
        Some(LayerStyle {
            backdrop_blur: 4.,
            ..Default::default()
        }),
    )
    .unwrap();
    assert_eq!(s.render().unwrap().skia_blurs, 1);
    assert_eq!(s.pixels()[4655], 0);
    let edge = s.pixels()[4656] & 255;
    assert!((105..170).contains(&edge), "blur edge {edge}");
    s.apply(vec![Change::Visual(
        source,
        Visual::Panel(Ink::Rgb(0xffffff), 0.),
    )])
    .unwrap();
    assert_eq!(s.render().unwrap().skia_blurs, 1);
    assert_eq!(s.pixels()[4656], 0xffffff);
}

#[test]
fn list_without_effects_retains_no_backing_image() {
    let mut scene = Scene::new(500, 400, 1.).unwrap();
    scene.set_skia_renderer(true);
    let path = Vector::line([4., 12.], [74., 12.], 8., Ink::Accent).unwrap();
    let v = scene
        .append(scene.root(), style(0., 0., 80., 80.), Visual::Vector(path))
        .unwrap();
    scene.apply(vec![Change::Accent(0x442233)]).unwrap();
    assert!(!scene.render().unwrap().skia_fallback);
    assert_eq!(scene.pixels()[6010], 0x442233);
    assert!(scene.render_cache_bytes() < 500 * 400);
    scene
        .apply(vec![Change::Layout(v, Box::new(style(120., 0., 80., 80.)))])
        .unwrap();
    let st = scene.render().unwrap();
    assert!(!st.skia_fallback);
    assert_eq!(scene.pixels()[6010], 0xffffff);
    assert_eq!(scene.pixels()[6130], 0x442233);
    let expected = scene.pixels().to_vec();
    scene.set_render_cache_budget(32);
    scene.render().unwrap();
    assert_eq!(scene.render_cache_bytes(), 0);
    assert!(expected == scene.pixels());
}

#[test]
fn pressure_discards_retained_images_and_records() {
    let mut s = Scene::new(128, 96, 1.).unwrap();
    s.set_skia_renderer(true);
    let h = s
        .append(
            s.root(),
            style(5., 4., 80., 60.),
            Visual::Panel(Ink::Rgb(0x442233), 4.),
        )
        .unwrap();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            backdrop_blur: 3.,
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    let saved = s.pixels().to_vec();
    assert!(s.render_cache_bytes() > 0);
    s.trim_window_caches();
    assert_eq!(s.render_cache_bytes(), 0);
    s.render().unwrap();
    assert!(s.pixels() == saved);
}

#[test]
fn window_buffer_reuse_restore_and_readback() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(128, 96, scale).unwrap();
        s.set_skia_renderer(true);
        s.set_direct_present(true);
        let h = s
            .append(
                s.root(),
                style(5., 4., 30., 20.),
                Visual::Panel(Ink::Rgb(0x442233), 4.),
            )
            .unwrap();
        let mut target = vec![123; 128 * 96];
        assert!(s.render_into_xrgb(&mut target[1..], false).is_err());
        assert!(
            !s.render_into_xrgb(&mut target, false)
                .unwrap()
                .skia_fallback
        );
        assert!(s.pixels().is_empty());
        s.apply(vec![Change::Layout(h, Box::new(style(21., 8., 30., 20.)))])
            .unwrap();
        s.render_into_xrgb(&mut target, true).unwrap();
        let expected = target.clone();
        target.fill(123);
        s.render_into_xrgb(&mut target, false).unwrap();
        assert!(target == expected);
        s.render().unwrap();
        assert!(s.pixels() == target);
        s.trim_window_caches();
        s.resize(159, 131, 1.25).unwrap();
        target.resize(159 * 131, 42);
        s.render_into_xrgb(&mut target, false).unwrap();
        assert!(s.pixels().is_empty());
        s.set_direct_present(false);
        s.render().unwrap();
        assert!(s.pixels() == target);
    }
}

#[test]
fn tiled_underlay_tracks_old_and_new_ink_and_discards_on_pressure() {
    for scale in [1., 1.25, 2.] {
        let [mut s, mut reference] = [false, true].map(|uncached| {
            let mut s = Scene::new(413, 247, scale).unwrap();
            s.set_skia_renderer(true);
            if uncached {
                s.set_render_cache_budget(0);
            }
            let root = s.root();
            let card = s
                .append(
                    root,
                    style(0., 0., 410., 240.),
                    Visual::Panel(Ink::Rgb(0x101828), 6.),
                )
                .unwrap();
            s.set_gradient(
                card,
                Some(LinearGradient {
                    start: [0., 0.],
                    end: [1., 0.],
                    from: Ink::Rgb(0x23487c),
                    to: Ink::Rgb(0xef67ad),
                }),
            )
            .unwrap();
            let h = s
                .append(
                    root,
                    style(8., 7., 16., 14.),
                    Visual::Panel(Ink::Rgba(0x1165ccaa), 4.),
                )
                .unwrap();
            (s, h)
        });
        for i in 0..28 {
            let wh = if i % 2 == 0 { [413, 247] } else { [421, 255] };
            for (a, h) in [&mut s, &mut reference] {
                if i >= 18 {
                    a.resize(wh[0], wh[1], scale).unwrap();
                }
                if i == 7 {
                    a.trim_window_caches();
                }
                a.apply(vec![Change::Layout(
                    *h,
                    Box::new(style(
                        (i * 31 % 399) as f32,
                        (i * 27 % 243) as f32,
                        16.,
                        14.,
                    )),
                )])
                .unwrap();
                let stats = a.render().unwrap();
                assert!(!stats.skia_fallback);
            }
            assert!(
                s.0.pixels() == reference.0.pixels(),
                "step {i} scale {scale}"
            );
            if i == 0 {
                assert!(s.0.render_cache_bytes() < 413 * 247);
            }
        }
    }
}

#[test]
fn shared_sources_and_frame_ownership() {
    let image = Image::from_rgba8(64, 64, &[64, 128, 192, 255].repeat(4096)).unwrap();
    let mut left = Scene::new(128, 96, 1.).unwrap();
    left.set_skia_renderer(true);
    let mut right = Scene::new(128, 96, 1.).unwrap();
    right.set_skia_renderer(true);
    let images = ImageCache::new(4096);
    for s in [&mut left, &mut right] {
        s.append(
            s.root(),
            style(0., 0., 64., 64.),
            Visual::Picture(image.clone()),
        )
        .unwrap();
        s.set_direct_present(true);
        let mut pixels = vec![0; 128 * 96];
        let stats = s.render_into_xrgb(&mut pixels, false).unwrap();
        let usage = s.resource_usage(&images, &stats);
        assert_eq!(usage.framebuffer, 0);
        assert_eq!(usage.mounted, 2);
        assert_eq!(usage.recordings + usage.underlay, usage.software);
        assert_eq!(pixels[8 * 128 + 8], 0x4080c0);
    }
    let total = images.shared_sources(&[&left, &right]);
    assert_eq!((total.bitmaps, total.bitmap_bytes), (1, 64 * 64 * 4));
    for _ in 0..16 {
        left.trim_window_caches();
        let mut pixels = vec![0; 128 * 96];
        assert_eq!(left.render_cache_bytes(), 0);
        left.render_into_xrgb(&mut pixels, false).unwrap();
        assert_eq!(pixels[8 * 128 + 8], 0x4080c0);
    }
}

#[test]
fn same_geometry_reaches_scene_drawing_and_canvas() {
    let v = Vector::line([4., 16.], [60., 16.], 8., Ink::Rgb(0x123456)).unwrap();
    let mut d = Drawing::new_skia();
    d.set(1, Graphic::new(v.clone())).unwrap();
    let e = d.export([0., 0., 64., 32.], 1., 0).unwrap();
    assert_eq!(&e.pixels()[(16 * 64 + 32) * 4..][..4], &[18, 52, 86, 255]);
    let mut s = Scene::new(64, 32, 1.).unwrap();
    s.set_skia_renderer(true);
    s.append(s.root(), style(0., 0., 64., 32.), Visual::Vector(v))
        .unwrap();
    assert!(!s.render().unwrap().skia_fallback);
    let mut c = Canvas2D::new_skia(64, 32).unwrap();
    c.state.fill = canvas::Brush::Solid([18, 52, 86, 255]);
    c.fill_rect([4., 12., 56., 8.]);
    assert_eq!(c.stats().skia_paths, 1);
    assert_eq!(s.pixels()[16 * 64 + 32], 0x123456);
    assert_eq!(
        c.get_image_data([32, 16], [1, 1]).unwrap(),
        [18, 52, 86, 255]
    );
    c.state.alpha = 0.5;
    c.fill_rect([0., 0., 6., 6.]);
    assert_eq!(c.stats().legacy_paths, 0);
    assert_eq!(c.stats().skia_paths, 2);
    assert_eq!(c.get_image_data([2, 2], [1, 1]).unwrap()[3], 128);
}

#[test]
fn image_codec_coverage() {
    use canvas::Encoding::*;
    let mut c = Canvas2D::new(37, 29).unwrap();
    c.state.fill = canvas::Brush::Solid([18, 52, 86, 255]);
    c.fill_rect([0., 0., 37., 29.]);
    for encoding in [
        Png,
        WebP,
        Jpeg {
            quality: 93,
            matte: [0, 0, 0],
        },
    ] {
        let buf = c.encode(encoding).unwrap();
        let image = Image::decode(&buf).unwrap();
        assert_eq!(image.intrinsic_size(), [37., 29.]);
        let mut scene = Scene::new(37, 29, 1.).unwrap();
        scene.set_skia_renderer(true);
        scene
            .append(
                scene.root(),
                style(0., 0., 37., 29.),
                Visual::Picture(image),
            )
            .unwrap();
        assert!(!scene.render().unwrap().skia_fallback);
        let sk = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&buf));
        let mut pixels = vec![0u8; 37 * 29 * 4];
        let info = skia_safe::ImageInfo::new(
            (37, 29),
            skia_safe::ColorType::BGRA8888,
            skia_safe::AlphaType::Premul,
            None,
        );
        let decoded = sk.is_some_and(|im| {
            im.read_pixels(
                &info,
                &mut pixels,
                37 * 4,
                (0, 0),
                skia_safe::image::CachingHint::Disallow,
            )
        });
        let peak = decoded.then(|| {
            pixels
                .chunks_exact(4)
                .zip(scene.pixels())
                .map(|(src, dst)| {
                    src[..3]
                        .iter()
                        .zip(dst.to_le_bytes())
                        .map(|(a, b)| a.abs_diff(b))
                        .max()
                        .unwrap()
                })
                .max()
                .unwrap()
        });
        eprintln!("{encoding:?} Skia decoded={decoded} peak={peak:?}");
    }
}

#[test]
fn dense_plain_updates_remain_local() {
    // This many commands cross the old cap on reverse backdrop scans.
    // Check plain and filtered variants, and the same edit on a small grid.
    for (count, glass) in [(65, false), (65, true), (4, false)] {
        let mut scene = Scene::new(1040, 1040, 1.).unwrap();
        scene.set_render_timing(true);
        let label = |text: &str| Visual::Text(text.into(), 11., 600, Ink::Rgb(0xf2f0ec));
        for y in 0..count {
            for x in 0..count {
                scene
                    .append(
                        scene.root(),
                        style(16. * x as f32, 16. * y as f32, 16., 16.),
                        Visual::Panel(Ink::Rgb(0x123456), 2.),
                    )
                    .unwrap();
            }
        }
        if glass {
            let panel = scene
                .append(
                    scene.root(),
                    style(12., 10., 48., 64.),
                    Visual::Panel(Ink::Rgba(0), 0.),
                )
                .unwrap();
            scene
                .set_layer_style(
                    panel,
                    Some(LayerStyle {
                        backdrop_blur: 2.,
                        ..Default::default()
                    }),
                )
                .unwrap();
        }
        let h = scene
            .append(scene.root(), style(30., 32., 16., 16.), label("A"))
            .unwrap();
        scene.render().unwrap();
        let before = scene.pixels().to_vec();
        scene.apply(vec![Change::Visual(h, label("B"))]).unwrap();
        let stats = scene.render().unwrap();
        let partial = scene.pixels().to_vec();
        assert!(partial != before);
        let mut full = vec![0u32; 1040 * 1040];
        scene.render_into_xrgb(&mut full, false).unwrap();
        eprintln!(
            "side={count} glass={glass} painted={} damage={:?}",
            stats.painted, stats.regions
        );
        assert!(partial == full, "side={count}, glass={glass}");
        assert_eq!(stats.skia_blurs, 0);
        assert_eq!(stats.layout_passes, 0);
        assert!(stats.painted <= 3, "replayed {} commands", stats.painted);
        assert_ne!(stats.damage.unwrap().edges(), [0, 0, 1040, 1040]);
    }
}

#[test]
fn fixed_leaf_skips_layout_until_intrinsic_content_matters() {
    for scale in [1., 1.25, 2.] {
        let text = |value: &str| Visual::Text(value.into(), 16., 400, Ink::Rgb(0x182430));
        let mut pair = [true, false].map(|fast| {
            let mut scene = Scene::new((300. * scale) as u32, (50. * scale) as u32, scale).unwrap();
            scene.set_skia_renderer(true);
            scene.set_render_timing(true);
            scene.set_paint_only_updates(fast);
            let row = scene
                .append(scene.root(), style(0., 0., 280., 32.), Visual::Empty)
                .unwrap();
            let h = scene
                .append(
                    row,
                    Style {
                        size: Size {
                            width: length(160.),
                            height: auto(),
                        },
                        ..Default::default()
                    },
                    text("A0"),
                )
                .unwrap();
            scene
                .append(
                    row,
                    Style {
                        size: Size {
                            width: length(56.),
                            height: length(20.),
                        },
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0xff8822), 4.),
                )
                .unwrap();
            scene.render().unwrap();
            (scene, h)
        });
        for value in [
            "B0",
            "other",
            "a much longer label that will not fit inside this row",
            "B0",
        ] {
            for (i, (scene, h)) in pair.iter_mut().enumerate() {
                scene.apply(vec![Change::Visual(*h, text(value))]).unwrap();
                let stats = scene.render().unwrap();
                if value == "other" {
                    assert_eq!(stats.layout_passes == 0, i == 0);
                }
                if value.len() > 20 {
                    assert!(stats.layout_passes > 0);
                }
            }
            assert!(pair[0].0.pixels() == pair[1].0.pixels(), "label {value}");
            assert_eq!(
                pair[0].0.clip_bounds(pair[0].1),
                pair[1].0.clip_bounds(pair[1].1)
            );
            assert_eq!(
                pair[0].0.hit_test(14, 12) == Some(pair[0].1),
                pair[1].0.hit_test(14, 12) == Some(pair[1].1)
            );
        }
        for (scene, h) in &mut pair {
            scene.resize(232, 94, scale).unwrap();
            scene.render().unwrap();
            scene.remove(*h).unwrap();
            assert!(
                scene
                    .apply(vec![Change::Visual(*h, text("stale"))])
                    .is_err()
            );
            scene.render().unwrap();
        }
        assert!(pair[0].0.pixels() == pair[1].0.pixels());
    }
}

#[test]
fn recover_borrowed_target_during_resize_and_scene_recreation() {
    let cache = ImageCache::new(0);
    for instance in 0..3 {
        let mut scene = Scene::new(320, 208, 1.).unwrap();
        scene.set_skia_renderer(true);
        scene.set_direct_present(true);
        let panel = scene
            .append(
                scene.root(),
                style(0., 0., 220., 140.),
                Visual::Panel(Ink::Rgb(0xffffff), 9.),
            )
            .unwrap();
        let glass = scene
            .append(
                panel,
                style(22., 18., 112., 76.),
                Visual::Panel(Ink::Rgba(0xfffffff0), 8.),
            )
            .unwrap();
        scene
            .set_layer_style(
                glass,
                Some(LayerStyle {
                    backdrop_blur: 4.,
                    ..Default::default()
                }),
            )
            .unwrap();
        let moving = scene
            .append(
                glass,
                style(8., 8., 32., 32.),
                Visual::Panel(Ink::Rgb(0x257543), 4.),
            )
            .unwrap();
        for i in 0..18 {
            let (w, h) = (320 + i * 2 + instance, 208 + i);
            let scale = [1., 1.25, 2.][i as usize % 3];
            scene.resize(w, h, scale).unwrap();
            let mut buffer = vec![0xdeadbeef; (w * h) as usize];
            scene.set_render_cache_budget(1 << 20);
            scene.render_into_xrgb(&mut buffer, false).unwrap();
            scene
                .apply(vec![Change::Layout(
                    moving,
                    Box::new(style(12. + i as f32, 6., 32., 32.)),
                )])
                .unwrap();
            let stats = scene.render_into_xrgb(&mut buffer, true).unwrap();
            assert!(!stats.skia_fallback);
            let u = scene.resource_usage(&cache, &stats);
            assert_eq!(u.framebuffer, 0);
            assert_eq!(u.recordings + u.underlay, u.software);
            assert!(u.software <= 1 << 20);
            scene.trim_window_caches();
            assert_eq!(scene.render_cache_bytes(), 0);
            scene.set_render_cache_budget(0);
            let mut full = vec![0; buffer.len()];
            scene.render_into_xrgb(&mut full, false).unwrap();
            assert!(buffer == full, "resize {instance} {i}");
        }
    }
}

#[test]
fn skia_is_default_and_direct_mode_is_reversible() {
    let mut reference = Scene::new(128, 96, 1.).unwrap();
    let mut candidate = Scene::new(128, 96, 1.).unwrap();
    let [a, b] = [&mut reference, &mut candidate].map(|scene| {
        scene
            .append(
                scene.root(),
                style(2., 1., 93., 56.),
                Visual::Panel(Ink::Rgb(0x2369db), 11.),
            )
            .unwrap()
    });
    candidate.set_skia_renderer(true);
    assert!(candidate.render().unwrap().skia_draws[0] > 0);
    assert!(reference.render().unwrap().skia_draws[0] > 0);
    let original = reference.pixels().to_vec();
    let filter = || {
        Some(LayerStyle {
            filters: vec![Effect::GaussianBlur(1.5)],
            ..Default::default()
        })
    };
    reference.set_layer_style(a, filter()).unwrap();
    candidate.set_layer_style(b, filter()).unwrap();
    assert!(!reference.render().unwrap().skia_fallback);
    let fallback = candidate.render().unwrap();
    assert!(!fallback.skia_fallback);
    assert!(fallback.skia_draws[0] > 0);
    assert!(candidate.pixels() == reference.pixels());
    candidate.set_layer_style(b, None).unwrap();
    candidate.set_direct_present(true);
    let mut dst = vec![0; 128 * 96];
    assert!(
        candidate
            .render_into_xrgb(&mut dst, false)
            .unwrap()
            .skia_draws[0]
            > 0
    );
    candidate.set_skia_renderer(false);
    assert!(candidate.render().unwrap().skia_draws[0] > 0);
    assert!(candidate.pixels() == original);

    let mut plain = Canvas2D::new(128, 96).unwrap();
    let mut enabled = Canvas2D::new_skia(128, 96).unwrap();
    for context in [&mut plain, &mut enabled] {
        context.fill_rect([1.25, 2.75, 35., 47.]);
    }
    assert_eq!(plain.stats().skia_paths, 1);
    assert_eq!(enabled.stats().skia_paths, 1);
}

#[test]
fn nested_svg_and_group_opacity_replay_to_all_target_types() {
    let mut scene = Scene::new(80, 40, 1.).unwrap();
    let group = scene
        .append(scene.root(), style(0., 0., 80., 40.), Visual::Empty)
        .unwrap();
    let picture = Image::decode(br##"<svg width="80" height="40" xmlns="http://www.w3.org/2000/svg"><path fill="#ff0000" d="M0 0H40V40H0Z"/></svg>"##).unwrap();
    scene
        .append(group, style(0., 0., 80., 40.), Visual::Picture(picture))
        .unwrap();
    scene
        .append(
            group,
            style(20., 0., 40., 40.),
            Visual::Panel(Ink::Rgb(0xff0000), 0.),
        )
        .unwrap();
    let mut out = vec![0u32; 80 * 40];
    let mut wrong = skia_safe::surfaces::raster_n32_premul((81, 40)).unwrap();
    let mut target = skia_safe::surfaces::raster_n32_premul((80, 40)).unwrap();
    for opacity in [0.5, 1., 0.25, 0., 0.5] {
        scene.set_opacity(group, opacity).unwrap();
        assert!(scene.render_skia_surface(&mut wrong).is_err());
        assert!(!scene.render().unwrap().skia_fallback);
        let reference = scene.pixels().to_vec();
        let row = &reference[20 * 80..21 * 80];
        // An isolated group filled with opaque red must be identical to a
        // single premultiplied red layer, even where its children overlap.
        // Set alpha on the source, avoiding restore-time alpha quantization.
        let mut reference_bgra = vec![0u8; 80 * 40 * 4];
        {
            use skia_safe as sk;
            let info = sk::ImageInfo::new(
                (80, 40),
                sk::ColorType::BGRA8888,
                sk::AlphaType::Opaque,
                None,
            );
            let mut surface =
                sk::surfaces::wrap_pixels(&info, &mut reference_bgra, 80 * 4, None).unwrap();
            let canvas = surface.canvas();
            canvas.clear(sk::Color::WHITE);
            canvas.save_layer(&sk::canvas::SaveLayerRec::default());
            let alpha = (opacity * 255.).round() as u8;
            canvas.clear(sk::Color::from_argb(alpha, 255, 0, 0));
            canvas.restore();
        }
        for x in [10, 30, 50] {
            assert_eq!(
                row[x] & 255,
                u32::from(reference_bgra[4 * (80 * 20 + x)]),
                "x={x} color={:x}",
                row[x]
            );
            assert_eq!((row[x] >> 16) & 255, 255);
            let inv = 255 - (opacity * 255.).round() as u32;
            assert_eq!(row[x] & 0xffffff, 0xff0000 | inv << 8 | inv);
        }
        assert_eq!(row[70] & 0xffffff, 0xffffff);
        let st = scene.render_skia_surface(&mut target).unwrap();
        assert!(!st.skia_fallback);
        let mut rgba = vec![0u8; 80 * 40 * 4];
        let info = skia_safe::ImageInfo::new(
            (80, 40),
            skia_safe::ColorType::BGRA8888,
            skia_safe::AlphaType::Premul,
            None,
        );
        assert!(target.read_pixels(&info, &mut rgba, 80 * 4, (0, 0)));
        for (bgra, p) in rgba.chunks_exact(4).zip(&reference) {
            assert_eq!(
                u32::from_le_bytes(bgra.try_into().unwrap()) & 0xffffff,
                *p & 0xffffff
            );
        }
        scene.render_into_xrgb(&mut out, false).unwrap();
        assert_eq!(reference, out);
    }
}

// Independent SkCanvas reference. A CSS border may change the drawing operation
// even when it contributes no ink. Report each operation before comparing Chrome.
#[test]
fn rounded_background_matches_direct_skia() {
    use skia_safe as sk;
    for side in [40_i32, 80] {
        let info = sk::ImageInfo::new(
            (side, side),
            sk::ColorType::BGRA8888,
            sk::AlphaType::Opaque,
            None,
        );
        let mut samples = Vec::new();
        for op in ["rrect", "clip", "path", "oval"] {
            let mut pixels = vec![0; side as usize * side as usize * 4];
            {
                let mut surface =
                    sk::surfaces::wrap_pixels(&info, &mut pixels, info.min_row_bytes(), None)
                        .unwrap();
                let c = surface.canvas();
                c.clear(sk::Color::WHITE);
                let mut paint = sk::Paint::default();
                paint.set_anti_alias(true).set_color(sk::Color::BLACK);
                let edge = side as f32;
                let rect = sk::Rect::from_wh(edge, edge);
                let rr = sk::RRect::new_rect_xy(rect, edge / 2., edge / 2.);
                match op {
                    "clip" => {
                        c.clip_rrect(rr, None, true);
                        c.draw_rect(rect, &paint);
                    }
                    "oval" => {
                        c.draw_oval(rect, &paint);
                    }
                    "path" => {
                        c.draw_path(&sk::Path::oval(rect, None), &paint);
                    }
                    _ => {
                        c.draw_rrect(rr, &paint);
                    }
                }
            }
            let i = if side == 40 { 13 } else { 31 };
            eprintln!("direct Skia {side} {op} gray={}", pixels[i * 4]);
            samples.push(pixels);
        }
        for border in [0., 1., 2.] {
            let mut s = Scene::new(side as u32, side as u32, side as f32 / 40.).unwrap();
            let mut css = style(0., 0., 40., 40.);
            css.border = taffy::Rect {
                left: length(border),
                right: length(border),
                top: length(border),
                bottom: length(border),
            };
            let h = s
                .append(s.root(), css, Visual::Panel(Ink::Rgb(0), 20.))
                .unwrap();
            s.set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgba(0)),
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            let reference = &samples[usize::from(border > 0.)];
            let changed = s
                .pixels()
                .iter()
                .zip(reference.chunks_exact(4))
                .filter(|(a, b)| {
                    **a & 0xffffff != u32::from_le_bytes((*b).try_into().unwrap()) & 0xffffff
                })
                .count();
            eprintln!("Ruvis vs direct Skia {side} border={border} changed={changed}");
            assert_eq!(changed, 0);
        }
    }
}
