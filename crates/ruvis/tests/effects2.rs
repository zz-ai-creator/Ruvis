#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn add(s: &mut Scene, visual: Visual, h: Handle, [x, y, w, b]: [f32; 4]) -> Handle {
    s.append(
        h,
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(b),
            },
            ..Default::default()
        },
        visual,
    )
    .unwrap()
}

fn panel(c: u32) -> Visual {
    Visual::Panel(Ink::Rgb(c), 0.)
}
#[test]
fn persistent() {
    let mut s = Scene::new(160, 120, 1.).unwrap();
    let root = s.root();
    let p = add(&mut s, panel(0), root, [80., 0., 24., 24.]);
    let h = add(&mut s, panel(123), p, [4., 4., 16., 16.]);
    let j = add(&mut s, panel(234), p, [4., 4., 16., 16.]);
    s.render().unwrap();
    s.control(h, "test", Role::Button).unwrap();
    for _ in 0..3 {
        for k in [h, j] {
            s.set_top_layer(k, true).unwrap();
        }
        s.render().unwrap();
        assert_eq!(s.top_layers(), &[h, j]);
        assert_eq!(s.node_parent(h), Some(p));
        assert_eq!(s.pixels()[10 * 160 + 10], 234);
        s.set_top_layer(j, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[1610], 123);
        assert_eq!(s.hit_test(10, 10), Some(h));
        assert_eq!(
            s.intersection_geometry(h, None, [0.; 4])
                .unwrap()
                .unwrap()
                .target_rect[0],
            4.
        );
        s.set_top_layer(h, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[1690], 234);
    }
    s.set_top_layer(h, true).unwrap();
    s.remove(p).unwrap();
    assert!(s.top_layers().is_empty());
}
#[test]
fn blurred_outer_shadows_preserve_dark_backdrop_precision() {
    let near = Shadow {
        blur: 8.,
        color: Ink::Rgba(0x0000003d),
        ..Default::default()
    };
    let far = Shadow {
        y: 32.,
        blur: 64.,
        color: Ink::Rgba(0x00000047),
        ..Default::default()
    };
    for (scale, x, y) in [(1, 40, 293), (2, 81, 586)] {
        let width = 680 * scale;
        let mut s = Scene::new(width, 520 * scale, scale as f32).unwrap();
        let root = s.root();
        add(&mut s, panel(0x141414), root, [0., 0., 680., 520.]);
        let h = add(
            &mut s,
            Visual::Panel(Ink::Rgb(0x292929), 8.),
            root,
            [40., 225., 600., 70.],
        );
        // Chrome 159, just outside both lower corners. Truncating each
        // masked layer independently loses two levels on the combined draw.
        for (layers, gray) in [
            (&[near][..], 19),
            (&[far][..], 18),
            (&[near, far][..], 17),
            (&[][..], 20),
        ] {
            s.set_box_shadows(h, layers).unwrap();
            s.render().unwrap();
            for col in [x, width - x - 1] {
                assert_eq!(s.pixels()[(y * width + col) as usize], gray * 0x010101);
            }
        }
    }
}

#[test]
fn shadows() {
    let mut s = Scene::new(100, 80, 1.).unwrap();
    let root = s.root();
    let h = add(&mut s, panel(0xffffff), root, [10., 10., 60., 48.]);
    let mut sh = Shadow {
        x: 4.,
        color: Ink::Rgb(0),
        ..Default::default()
    };
    s.set_inset_shadow_layers(h, &[sh]).unwrap();
    s.render().unwrap();
    assert_eq!(&s.pixels()[3010..3015], &[0, 0, 0, 0, 0xffffff]);
    sh.blur = 4.;
    sh.spread = -1.;
    s.set_inset_shadow_layers(h, &[sh]).unwrap();
    s.render().unwrap();
    assert!((1..255).contains(&(s.pixels()[3013] & 255)));
    s.set_inset_shadow_layers(h, &[]).unwrap();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            filters: vec![
                Effect::Shadow([8., 0.], 0., Ink::Rgb(0)),
                Effect::Shadow([0., 6.], 0., Ink::Rgb(123)),
            ],
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[3074], 0);
    assert_eq!(s.pixels()[6074], 123);
}
#[test]
fn outline_patterns() {
    let mut s = Scene::new(128, 96, 1.).unwrap();
    let root = s.root();
    let h = add(&mut s, panel(0xffffff), root, [16., 16., 96., 48.]);
    s.set_outer_outline(h, Some((4., Ink::Rgb(0)))).unwrap();
    let mut counts = vec![];
    for k in [
        OutlinePattern::Dotted,
        OutlinePattern::Dashed,
        OutlinePattern::Solid,
    ] {
        s.set_outline_pattern(h, k).unwrap();
        s.render().unwrap();
        counts.push(s.pixels().iter().filter(|&&p| p != 0xffffff).count());
    }
    assert!(
        counts[0] > 0 && counts[0] != counts[1] && counts[1] < counts[2],
        "{counts:?}"
    );
}
#[test]
fn exact_alpha() {
    let mut s = Scene::new(96, 96, 1.).unwrap();
    let root = s.root();
    add(&mut s, panel(255), root, [0., 0., 96., 96.]);
    let h = add(&mut s, Visual::Empty, root, [0., 0., 96., 96.]);
    for (alpha, count) in [(0.5, 4608), (128. / 255., 0)] {
        let c = [1., 0., 0., alpha];
        s.set_precise_layers(
            h,
            Some(PreciseLayers {
                backgrounds: vec![PreciseFill {
                    field: Field::Linear {
                        start: [0., 0.],
                        end: [1., 0.],
                    },
                    stops: vec![(0., c), (1., c)],
                    repeat: false,
                }],
                mask: None,
            }),
        )
        .unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels().iter().filter(|&&p| p == 0x7f007f).count(), count);
        assert_eq!(
            s.pixels().iter().filter(|&&p| p == 0x80007f).count(),
            9216 - count
        );
    }
}
#[test]
fn blur_step() {
    let mut s = Scene::new(96, 96, 1.).unwrap();
    let root = s.root();
    let h = add(&mut s, panel(0xffffff), root, [0., 0., 96., 96.]);
    add(&mut s, panel(0), h, [0., 0., 48., 96.]);
    s.set_layer_style(
        h,
        Some(LayerStyle {
            filters: vec![Effect::GaussianBlur(4.)],
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!([s.pixels()[4655] & 255, s.pixels()[4656] & 255], [115, 140]);
}

#[test]
fn physical_conic_angle_and_mask() {
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let root = s.root();
    let h = add(&mut s, Visual::Empty, root, [0., 0., 160., 80.]);
    let fill = PreciseFill {
        field: Field::Conic {
            center: [0.5, 0.5],
            turns: 0.,
        },
        stops: vec![(0., [0., 0., 0., 1.]), (1., [1., 0., 0., 1.])],
        repeat: false,
    };
    let mut layers = PreciseLayers {
        backgrounds: vec![fill],
        mask: None,
    };
    s.set_precise_layers(h, Some(layers.clone())).unwrap();
    s.render().unwrap();
    let corner = s.pixels()[12799] >> 16;
    assert!((18..=19).contains(&corner));
    layers.mask = Some(PreciseFill {
        field: Field::Radial {
            center: [0.5; 2],
            radii: [0.5; 2],
        },
        stops: vec![(0., [1.; 4]), (1., [0.; 4])],
        repeat: false,
    });
    s.set_precise_layers(h, Some(layers.clone())).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[12799], 0xffffff);
    assert_ne!(s.pixels()[6480], 0xffffff);
    layers.backgrounds[0].stops[0].1[2] = f32::NAN;
    assert!(s.set_precise_layers(h, Some(layers)).is_err());
    s.set_precise_layers(h, None).unwrap();
    s.render().unwrap();
    assert!(s.pixels().iter().all(|p| *p == 0xffffff));
}
#[test]
fn backdrop_halo() {
    let mut s = Scene::new(96, 96, 1.).unwrap();
    let root = s.root();
    add(&mut s, panel(0), root, [0., 0., 48., 96.]);
    let h = add(&mut s, Visual::Empty, root, [48., 8., 40., 72.]);
    s.set_layer_style(
        h,
        Some(LayerStyle {
            backdrop_blur: 4.,
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[4655], 0);
    assert_eq!(s.pixels()[4656] & 255, 140);
    for y in 8..80 {
        assert_eq!(s.pixels()[y * 96 + 48] & 255, 140);
    }
    s.set_layer_style(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[4656], 0xffffff);
}

#[test]
fn repeat_stops_and_restore() {
    let mut s = Scene::new(80, 20, 1.).unwrap();
    let root = s.root();
    let h = add(&mut s, Visual::Empty, root, [0., 0., 80., 20.]);
    let red = [1., 0., 0., 1.];
    let blue = [0., 0., 1., 1.];
    let gradient = PreciseFill {
        field: Field::Linear {
            start: [0., 0.],
            end: [1., 0.],
        },
        repeat: true,
        stops: vec![(0., red), (0.25, red), (0.25, blue), (0.5, blue)],
    };
    s.set_precise_layers(
        h,
        Some(PreciseLayers {
            backgrounds: vec![gradient],
            mask: None,
        }),
    )
    .unwrap();
    s.render().unwrap();
    for (i, &pixel) in s.pixels().iter().enumerate() {
        assert_eq!(pixel, if i % 40 < 20 { 0xff0000 } else { 255 });
    }
}
#[test]
fn rounded_inset_priority_and_clear() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(200, 200, scale).unwrap();
        let root = s.root();
        let h = add(
            &mut s,
            Visual::Panel(Ink::Rgb(0xffffff), 12.),
            root,
            [0., 0., 80., 80.],
        );
        s.render().unwrap();
        let base = s.pixels().to_vec();
        s.set_inset_shadow_layers(
            h,
            &[
                Shadow {
                    spread: 3.,
                    color: Ink::Rgb(255),
                    ..Default::default()
                },
                Shadow {
                    spread: 8.,
                    color: Ink::Rgb(0),
                    ..Default::default()
                },
            ],
        )
        .unwrap();
        s.render().unwrap();
        let row = (40. * scale) as usize * 200;
        assert_eq!(s.pixels()[0], base[0]);
        assert_eq!(s.pixels()[row + 1], 255);
        assert_eq!(s.pixels()[row + (5. * scale) as usize], 0);
        s.set_inset_shadow_layers(h, &[]).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels(), base);
    }
}

#[test]
fn independent_damage() {
    let mut s = Scene::new(400, 160, 1.).unwrap();
    s.set_gpu_effects(true);
    let root = s.root();
    let mut children = Vec::new();
    for x in [20., 300.] {
        let group = add(&mut s, Visual::Empty, root, [x, 20., 64., 64.]);
        s.set_layer_style(
            group,
            Some(LayerStyle {
                filters: vec![Effect::GaussianBlur(2.)],
                ..Default::default()
            }),
        )
        .unwrap();
        children.push(add(&mut s, panel(0), group, [8., 8., 32., 32.]));
    }
    s.render().unwrap();
    s.set_opacity(children[0], 0.5).unwrap();
    let stats = s.render().unwrap();
    assert_eq!(stats.damage.unwrap().edges(), [14, 14, 90, 90]);
    let group = s.node_parent(children[0]).unwrap();
    s.set_layer_style(group, None).unwrap();
    assert_eq!(
        s.render().unwrap().damage.unwrap().edges(),
        [14, 14, 90, 90]
    );
    let partial = s.pixels().to_vec();
    s.set_gpu_effects(false);
    s.render().unwrap();
    assert_eq!(s.pixels(), partial);
}

fn alpha_step(vertical: bool) -> PreciseFill {
    PreciseFill {
        field: Field::Linear {
            start: [0., 0.],
            end: if vertical { [0., 1.] } else { [1., 0.] },
        },
        stops: vec![(0., [1.; 4]), (0.5, [1.; 4]), (0.5, [0.; 4]), (1., [0.; 4])],
        repeat: false,
    }
}
fn operators(mut render: impl FnMut(&mut Scene)) {
    use MaskComposite::*;
    let mut s = Scene::new(64, 64, 1.).unwrap();
    let root = s.root();
    add(&mut s, panel(0x00ff00), root, [0., 0., 64., 64.]);
    let h = add(&mut s, panel(0xff0000), root, [8., 8., 48., 48.]);
    s.set_gpu_effects(true);
    for (op, bits) in [(Add, 7), (Intersect, 1), (Subtract, 2), (Exclude, 6)] {
        s.set_mask_stack(h, &[(Subtract, alpha_step(false)), (op, alpha_step(true))])
            .unwrap();
        let mut bad = alpha_step(true);
        bad.stops[0].0 = f32::NAN;
        assert!(s.set_mask_stack(h, &[(Add, bad)]).is_err());
        render(&mut s);
        for y in 8..56 {
            for x in 8..56 {
                let bit = usize::from(x >= 32) + 2 * usize::from(y >= 32);
                assert_eq!(
                    s.pixels()[y * 64 + x],
                    if bits & (1 << bit) != 0 {
                        0xff0000
                    } else {
                        0x00ff00
                    },
                    "{op:?} {x} {y}"
                );
            }
        }
    }
    s.set_mask_stack(h, &[]).unwrap();
    s.set_clip_radius(h, 12.).unwrap();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            blend: ruvis::ui::BlendMode::Screen,
            ..Default::default()
        }),
    )
    .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[8 * 64 + 8], 0x00ff00);
    assert_eq!(s.pixels()[32 * 64 + 32], 0xffff00);
    s.set_clip_radius(h, 0.).unwrap();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            filters: vec![Effect::Shadow([1.5, 0.], 0., Ink::Rgb(0))],
            ..Default::default()
        }),
    )
    .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[32 * 64 + 56], 0);
    assert_eq!(s.pixels()[32 * 64 + 57], 0x007f00);
    s.set_layer_style(h, None).unwrap();
    s.set_outer_outline(h, Some((2., Ink::Rgb(0)))).unwrap();
    for pattern in [OutlinePattern::Dotted, OutlinePattern::Dashed] {
        s.set_outline_pattern(h, pattern).unwrap();
        render(&mut s);
        let row = &s.pixels()[6 * 64 + 10..6 * 64 + 52];
        assert!(row.contains(&0x00ff00));
        assert!(row.iter().any(|&c| c < 0x008000));
    }
}
#[test]
fn mask_stack() {
    operators(|s| {
        s.render().unwrap();
    })
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU"]
fn mask_stack_skia_gpu() {
    let mut gpu = SkiaGpuRenderer::new(
        std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|v| v.parse().unwrap()),
    )
    .unwrap();
    operators(|s| {
        let st = gpu.render(s, true).unwrap();
        assert!(st.gpu_fallback.is_none());
        assert_eq!(st.gpu_effect_fallback_pixels, 0);
        assert!(st.gpu_effect_passes > 0);
    })
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU"]
fn transformed_mask_replay_skia_gpu() {
    let mut s = Scene::new(64, 64, 1.).unwrap();
    let root = s.root();
    let h = add(&mut s, panel(0xff0000), root, [8., 8., 48., 48.]);
    s.set_mask_stack(h, &[(MaskComposite::Add, alpha_step(false))])
        .unwrap();
    s.set_transform(
        h,
        Affine {
            degrees: 30.,
            ..Default::default()
        },
    )
    .unwrap();
    s.set_gpu_effects(true);
    s.render().unwrap();
    let expected = s.pixels().to_vec();
    let mut gpu = SkiaGpuRenderer::new(
        std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|v| v.parse().unwrap()),
    )
    .unwrap();
    let st = gpu.render(&mut s, true).unwrap();
    assert!(st.gpu_effect_passes > 0 && st.gpu_fallback.is_none());
    assert_eq!(st.gpu_effect_fallback_pixels, 0);
    assert_eq!(s.pixels(), expected);
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU"]
fn offscreen_lease_and_cached_translucent_inset() {
    let adapter = std::env::var("RUVIS_TEST_LUID")
        .ok()
        .map(|v| v.parse().unwrap());
    let start = std::time::Instant::now();
    let first = SkiaGpuRenderer::new(adapter).unwrap();
    let cold = start.elapsed();
    let lease = first.display_lease();
    drop(first);
    let start = std::time::Instant::now();
    let mut gpu = SkiaGpuRenderer::new(adapter).unwrap();
    eprintln!("first={cold:?} leased={:?}", start.elapsed());
    drop(lease);
    for (w, h) in [(95., 61.), (13., 9.), (2., 3.)] {
        let render = |gpu: &mut SkiaGpuRenderer, ink| {
            let mut s = Scene::new(120, 80, 1.).unwrap();
            s.set_gpu_effects(true);
            let root = s.root();
            let node = add(&mut s, Visual::Panel(ink, 0.), root, [3., 4., w, h]);
            s.set_inset_shadow_layers(
                node,
                &[Shadow {
                    x: 1.,
                    y: -1.,
                    blur: 3.,
                    color: Ink::Rgba(0x98552288),
                    ..Default::default()
                }],
            )
            .unwrap();
            let st = gpu.render(&mut s, true).unwrap();
            assert!(st.gpu_display_reused && st.gpu_fallback.is_none());
            assert_eq!(st.gpu_effect_fallback_pixels, 0);
            assert!(st.gpu_renderer.is_some() && st.gpu_batches > 0);
            assert_eq!(st.gpu_readback_bytes, s.pixels().len() * 4);
            (s.pixels().to_vec(), st.gpu_effect_hits)
        };
        gpu.trim_effects().unwrap();
        let (_, hits) = render(&mut gpu, Ink::Rgb(0x559966));
        assert_eq!(hits, 0);
        let (cached, hits) = render(&mut gpu, Ink::Rgba(0x2589bb99));
        // Only Ganesh can retain intermediates. No Ruvis texture cache.
        assert_eq!(hits, 0);
        gpu.trim_effects().unwrap();
        let (fresh, hits) = render(&mut gpu, Ink::Rgba(0x2589bb99));
        assert_eq!(hits, 0);
        assert!(cached == fresh);
    }
}

fn relative_ticks(mut render: impl FnMut(&mut Scene)) {
    for vertical in [false, true] {
        let mut s = Scene::new(80, 80, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: percent(1.),
                        height: percent(1.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let clear = [0.; 4];
        let red = [1., 0., 0., 1.];
        let fill = RelativeFill {
            field: if vertical {
                Field::Linear {
                    start: [0., 1.],
                    end: [0., 0.],
                }
            } else {
                Field::Linear {
                    start: [0., 0.],
                    end: [1., 0.],
                }
            },
            stops: vec![
                ([0., 0.], clear),
                ([-1., 0.25], clear),
                ([-1., 0.25], red),
                ([0., 0.25], red),
            ],
            repeat: true,
        };
        s.set_relative_background(h, Some(fill.clone())).unwrap();
        let mut invalid = fill.clone();
        invalid.stops[0].0[0] = f32::NAN;
        assert_eq!(
            s.set_relative_background(h, Some(invalid)),
            Err(Error::Invalid)
        );
        for (size, scale) in [(80, 1.), (120, 1.), (120, 2.), (100, 1.25)] {
            if size != 80 {
                s.resize(size, size, scale).unwrap();
            }
            render(&mut s);
            for (i, &pixel) in s.pixels().iter().enumerate() {
                let n = size as usize;
                let t = if vertical { n - 1 - i / n } else { i % n };
                let remaining = n / 4 - t % (n / 4);
                assert_eq!(
                    pixel,
                    if remaining as f32 - 0.5 < scale {
                        0xff0000
                    } else {
                        0xffffff
                    },
                    "{size} {scale} {vertical} at {t}"
                );
            }
        }
        // The fifth and fifteenth boundaries fall exactly on pixel centers.
        let mut fractional = fill.clone();
        for (offset, _) in &mut fractional.stops[1..] {
            offset[1] = 0.05;
        }
        s.set_relative_background(h, Some(fractional)).unwrap();
        for n in [222_u32, 182] {
            s.resize(n, n, 1.).unwrap();
            render(&mut s);
            for (i, &pixel) in s.pixels().iter().enumerate() {
                let n = n as usize;
                let t = if vertical { n - 1 - i / n } else { i % n };
                // Exact rational comparison for a one-pixel stripe in [end-1,end).
                let phase = (20 * t + 10) % n;
                assert_eq!(
                    pixel,
                    if phase >= n - 20 { 0xff0000 } else { 0xffffff },
                    "{n} vertical={vertical} at {t}"
                );
            }
        }
        s.set_relative_background(h, None).unwrap();
        render(&mut s);
        assert!(s.pixels().iter().all(|&v| v == 0xffffff));
    }
}
fn stepped_field(vertical: bool, reverse: bool, fraction: f32) -> RelativeFill {
    let mut a = [0.; 2];
    let mut b = [0.; 2];
    if reverse {
        a[usize::from(vertical)] = 1.;
    } else {
        b[usize::from(vertical)] = 1.;
    }
    let red = [1., 0., 0., 1.];
    RelativeFill {
        field: Field::Linear { start: a, end: b },
        stops: vec![
            ([0., 0.], [0.; 4]),
            ([-1., fraction], [0.; 4]),
            ([-1., fraction], red),
            ([0., fraction], red),
        ],
        repeat: true,
    }
}

#[test]
fn hard_stops_follow_continuous_endpoints_in_both_directions() {
    for quarters in [4, 5, 6, 8] {
        for vertical in [false, true] {
            for reverse in [false, true] {
                let mut s = Scene::new(128, 128, quarters as f32 / 4.).unwrap();
                let root = s.root();
                let h = add(&mut s, Visual::Empty, root, [5., 5., 34., 34.]);
                s.set_relative_background(h, Some(stepped_field(vertical, reverse, 0.3)))
                    .unwrap();
                s.render().unwrap();
                // Units of 1/40 physical pixel give exact 30% intervals at
                // all four scales, including ties on the first or last edge.
                let w = 34 * quarters * 10;
                for p in 0..128 {
                    let coordinate = 40 * p + 20 - 5 * quarters * 10;
                    let t = if reverse { w - coordinate } else { coordinate };
                    let red = (1..=3).any(|n| {
                        let end = n * 3 * w / 10;
                        (end - 10 * quarters..end).contains(&t)
                    });
                    let i = if vertical { 128 * p + 16 } else { 128 * 16 + p };
                    assert_eq!(
                        s.pixels()[i as usize],
                        if red { 0xff0000 } else { 0xffffff },
                        "{quarters} {vertical} {reverse} {p}"
                    );
                }
            }
        }
    }
}

#[test]
fn adjacent_representable_stop_and_same_bounds_repaint() {
    let render = |x, fraction| {
        let mut s = Scene::new(64, 24, 1.).unwrap();
        let root = s.root();
        let h = add(&mut s, Visual::Empty, root, [x, 3., 35., 12.]);
        s.set_relative_background(h, Some(stepped_field(false, false, fraction)))
            .unwrap();
        s.render().unwrap();
        (s, h)
    };
    let (mut s, h) = render(5., 0.3);
    let before = s.pixels().to_vec();
    let first = 64 * 6 + 5;
    assert_eq!(&before[first + 9..=first + 10], &[0xff0000, 0xffffff]);
    let (next, _) = render(5., f32::from_bits(0.3_f32.to_bits() + 1));
    assert_eq!(
        &next.pixels()[first + 9..=first + 10],
        &[0xffffff, 0xff0000]
    );

    let bounds = s.bounds(h).unwrap();
    let mut style = s.properties(h).unwrap().1.clone();
    style.inset.left = length(5.25);
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(h).unwrap(), bounds);
    assert_ne!(s.pixels(), before.as_slice());
    assert_eq!(s.pixels(), render(5.25, 0.3).0.pixels());
}

#[test]
fn relative_field_limits_and_empty_boxes() {
    let mut s = Scene::new(96, 64, 1.25).unwrap();
    let root = s.root();
    let zero = add(&mut s, Visual::Empty, root, [4., 2., 0., 24.]);
    let flat = add(&mut s, Visual::Empty, root, [4., 28., 60., 0.]);
    for h in [zero, flat] {
        s.set_relative_background(h, Some(stepped_field(false, false, 0.2)))
            .unwrap();
    }
    s.render().unwrap();
    assert!(s.pixels().iter().all(|&p| p == 0xffffff));
    let h = add(&mut s, Visual::Empty, root, [4., 2., 60., 24.]);
    for end in [[1., 1.], [0., 0.], [f32::MAX, 0.]] {
        let mut invalid = stepped_field(false, false, 0.2);
        invalid.field = Field::Linear {
            start: [0.; 2],
            end,
        };
        assert_eq!(
            s.set_relative_background(h, Some(invalid)),
            Err(Error::Invalid)
        );
    }
    for fraction in [f32::MIN_POSITIVE, 0.0001, f32::MAX] {
        s.set_relative_background(h, Some(stepped_field(false, false, fraction)))
            .unwrap();
        s.render().unwrap();
        let pixels = s.pixels().to_vec();
        assert_eq!(pixels[0], 0xffffff);
        s.render().unwrap();
        assert_eq!(s.pixels(), pixels.as_slice());
    }
}

#[test]
fn relative_ticks_follow_layout_and_scale() {
    relative_ticks(|s| {
        s.render().unwrap();
    })
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU"]
fn relative_ticks_skia_gpu() {
    let mut gpu = SkiaGpuRenderer::new(
        std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|v| v.parse().unwrap()),
    )
    .unwrap();
    relative_ticks(|s| {
        s.set_gpu_effects(true);
        let st = gpu.render(s, true).unwrap();
        assert!(st.gpu_fallback.is_none());
        assert_eq!(st.gpu_effect_fallback_pixels, 0);
        if s.pixels().contains(&0xff0000) {
            assert!(st.gpu_effect_passes > 0);
        }
    })
}

#[test]
fn opposite_side_color_does_not_change_rounded_end() {
    for scale in [1., 2.] {
        let mut s = Scene::new(112, 100, scale).unwrap();
        let ink = Ink::Rgb(0x306080);
        let mut style = Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(4.),
                top: length(4.),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(40.),
                height: length(32.),
            },
            border: Rect {
                top: length(1.),
                right: length(1.),
                bottom: length(1.),
                left: length(0.),
            },
            ..Default::default()
        };
        let h = s
            .append(s.root(), style.clone(), Visual::Panel(ink, 0.))
            .unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(ink),
                radii: [0., 16., 16., 0.],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_separate_border_paint(h, true).unwrap();
        s.set_outer_outline(h, Some((2., Ink::Rgb(0)))).unwrap();
        s.render().unwrap();
        let before = s.pixels().to_vec();
        style.border.left = length(1.);
        s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
        s.set_border_colors(h, Some([ink, ink, ink, Ink::Rgb(0xffffff)]))
            .unwrap();
        s.render().unwrap();
        assert_ne!(before, s.pixels());
        for (a, b) in before.chunks(112).zip(s.pixels().chunks(112)) {
            let x = (24. * scale) as usize;
            assert_eq!(&a[x..], &b[x..]);
        }

        // Equivalent uniform declarations must use the same stroke rasterizer.
        s.set_border_colors(h, None).unwrap();
        s.render().unwrap();
        let uniform = s.pixels().to_vec();
        s.set_border_colors(h, Some([ink; 4])).unwrap();
        s.render().unwrap();
        assert!(uniform == s.pixels());
    }
}

#[test]
fn rounded_relative() {
    for scale in [1, 2] {
        let mut s = Scene::new(80 * scale, 20 * scale, scale as f32).unwrap();
        let root = s.root();
        add(&mut s, panel(0xffffff), root, [0., 0., 80., 20.]);
        let h = add(
            &mut s,
            Visual::Panel(Ink::Rgba(0), 4.),
            root,
            [0., 0., 80., 20.],
        );
        let color = [1., 0., 0., 1.];
        s.set_relative_background(
            h,
            Some(RelativeFill {
                field: Field::Linear {
                    start: [0., 0.],
                    end: [1., 0.],
                },
                stops: vec![([0., 0.], color), ([0., 1.], color)],
                repeat: false,
            }),
        )
        .unwrap();
        s.render().unwrap();

        let row = &s.pixels()[..80 * scale as usize];
        assert_eq!(row[0] & 0xffffff, 0xffffff);
        assert_eq!(row[row.len() - 1] & 0xffffff, 0xffffff);
        assert_eq!(row[row.len() / 2] & 0xffffff, 0xff0000);
        assert!(
            row[..4 * scale as usize]
                .iter()
                .any(|v| (1..255).contains(&(v & 255)))
        );
        assert_eq!(
            s.bounds(h).unwrap().unwrap().edges(),
            [0, 0, 80 * scale as i32, 20 * scale as i32]
        );
        add(&mut s, panel(0x123456), h, [0., 0., 2., 2.]);
        s.render().unwrap();
        assert_eq!(s.pixels()[0] & 0xffffff, 0x123456);
    }
}

#[test]
fn sequential_shadow_filters_follow_child_alpha_and_clear_damage() {
    for scale in [1, 2] {
        let w = 192 * scale;
        let mut s = Scene::new(w, w, scale as f32).unwrap();
        let root = s.root();
        s.apply(vec![Change::Visual(root, panel(0xffffff))])
            .unwrap();
        let outer = add(&mut s, Visual::Empty, root, [56., 56., 80., 80.]);
        let inner = add(&mut s, Visual::Empty, outer, [0., 0., 80., 80.]);
        s.set_overflow_visible(outer, true, true).unwrap();
        s.set_overflow_visible(inner, true, true).unwrap();
        let face = add(&mut s, panel(0xffffff), inner, [12., 16., 56., 40.]);
        add(&mut s, panel(0xffffff), inner, [36., 56., 8., 8.]);
        let layer = |filters| {
            Some(LayerStyle {
                filters,
                ..Default::default()
            })
        };
        let a = Effect::Shadow([0., 0.], 4., Ink::Rgba(0x0000001f));
        let b = Effect::Shadow([0., 8.], 32., Ink::Rgba(0x00000024));
        s.set_layer_style(outer, layer(vec![a.clone(), b.clone()]))
            .unwrap();
        s.render().unwrap();
        let chain = s.pixels().to_vec();
        let at = |x: u32, y: u32| ((y * w + x) * scale) as usize;
        assert_eq!(chain[at(96, 96)] & 0xffffff, 0xffffff);
        assert!(chain[at(96, 137)] & 255 < 255);
        assert!(chain[at(96, 121)] & 255 < chain[at(84, 121)] & 255);
        s.set_layer_style(outer, layer(vec![b.clone()])).unwrap();
        s.set_layer_style(inner, layer(vec![a.clone()])).unwrap();
        s.render().unwrap();
        assert!(chain == s.pixels());
        s.set_layer_style(inner, None).unwrap();
        s.set_layer_style(outer, layer(vec![b, a])).unwrap();
        s.render().unwrap();
        assert!(chain != s.pixels());
        let previous = s.pixels()[at(67, 92)] & 255;
        assert!(previous < 255);
        s.remove(face).unwrap();
        s.render().unwrap();
        assert!(s.pixels()[at(67, 92)] & 255 > previous);
        s.set_layer_style(outer, None).unwrap();
        s.render().unwrap();
        assert!(s.pixels().iter().all(|p| p & 0xffffff == 0xffffff));
    }
}

#[test]
fn rounded_filter_leaf_matches_a_fresh_layer_through_partial_damage() {
    for scale in [1., 1.25, 2.] {
        let w = (192. * scale) as u32;
        let h = (144. * scale) as u32;
        let bounds = [108., 58., 70., 25.];
        for effect in [
            Effect::GaussianBlur(1.25),
            Effect::Shadow([0.5, 1.25], 3., Ink::Rgba(0x28314d99)),
            Effect::Shadow([-4., 2.], 3., Ink::Rgba(0x28314d99)),
        ] {
            let build = |ink| {
                let mut scene = Scene::new(w, h, scale).unwrap();
                scene.set_gpu_effects(true);
                let root = scene.root();
                add(&mut scene, panel(0xf3efdb), root, [0., 0., 192., 144.]);
                let face = add(&mut scene, Visual::Panel(Ink::Rgb(ink), 9.5), root, bounds);
                scene
                    .set_layer_style(
                        face,
                        Some(LayerStyle {
                            filters: vec![effect.clone()],
                            ..Default::default()
                        }),
                    )
                    .unwrap();
                (scene, face)
            };
            let (mut scene, face) = build(0x245e92);
            scene.render().unwrap();
            let ink = 0x842c52;
            scene
                .apply(vec![Change::Visual(
                    face,
                    Visual::Panel(Ink::Rgb(ink), 9.5),
                )])
                .unwrap();
            let stats = scene.render().unwrap();
            assert_ne!(stats.damage.unwrap().edges(), [0, 0, w as i32, h as i32]);
            let (mut fresh, _) = build(ink);
            fresh.render().unwrap();
            assert!(scene.pixels() == fresh.pixels(), "{effect:?} at {scale}");
        }
    }
}
