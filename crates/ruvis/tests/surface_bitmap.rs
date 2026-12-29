#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn rect(w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}
fn frame(color: [u8; 4]) -> SurfaceBitmap {
    SurfaceBitmap::rgba8(16, 8, color.repeat(128)).unwrap()
}
#[test]
fn validation_and_sharing() {
    fn shared<T: Send + Sync>() {}
    shared::<SurfaceBitmap>();
    for (w, h) in [
        (0, 1),
        (2, 1),
        (1, 2),
        (u32::MAX, u32::MAX),
        (32_000_001, 1),
    ] {
        assert!(SurfaceBitmap::from_rgba8(w, h, &[0; 4]).is_err());
    }
    let image = std::thread::spawn(|| SurfaceBitmap::from_rgba8(1, 1, &[0; 4]).unwrap())
        .join()
        .unwrap();
    assert_eq!(image.clone().size(), [1, 1]);
}
fn composite(mut render: impl FnMut(&mut Scene)) {
    let mut s = Scene::new(32, 32, 1.).unwrap();
    let h = s
        .append(s.root(), rect(32., 32.), Visual::Panel(Ink::Rgb(255), 0.))
        .unwrap();
    s.set_surface(h, Some(Surface::new(|_| panic!()))).unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 0, 0, 128])))
        .unwrap();
    s.set_image_fit(h, ImageFit::Contain).unwrap();
    s.set_image_position(h, [0., 1.]).unwrap();
    render(&mut s);
    assert_eq!(s.surface_layout(h).unwrap().fitted, [0., 16., 32., 16.]);
    assert_eq!(s.pixels()[0], 255);
    assert_eq!(s.pixels()[24 * 32 + 16], 0x80007f);
    let count = s.measurements(h).unwrap();
    s.set_surface_bitmap(h, Some(frame([0, 255, 0, 255])))
        .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[24 * 32 + 16], 0xff00);
    assert_eq!(s.measurements(h).unwrap(), count);
    s.set_surface_intrinsic(h, Some([8., 8.])).unwrap();
    s.set_clip_radius_ratio(h, 0.5).unwrap();
    s.set_opacity(h, 0.5).unwrap();
    render(&mut s);
    let d = s.surface_diagnostics(h).unwrap();
    assert!(d.rounded && d.visible && d.translucent);
    assert_eq!(s.pixels()[0], 0xffffff);
    assert!(matches!(s.pixels()[8 * 32 + 16], 0x7fff7f | 0x80ff80));
    s.set_opacity(h, 1.).unwrap();
    s.apply(vec![Change::Visual(
        h,
        Visual::Panel(Ink::Rgb(0x123456), 0.),
    )])
    .unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 255, 255, 0])))
        .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[16 * 32 + 16], 0x123456);
    s.set_surface_bitmap(h, None).unwrap();
    s.set_surface_intrinsic(h, None).unwrap();
    render(&mut s);
    assert!(s.surface_layout(h).is_none());
    assert_eq!(s.pixels()[16 * 32 + 16], 0x123456);
}
#[test]
fn software() {
    composite(|s| {
        s.render().unwrap();
    })
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn skia_gpu() {
    composite(|s| {
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    })
}
#[test]
fn stacking_and_switching() {
    let mut s = Scene::new(32, 32, 1.).unwrap();
    let h = s.append(s.root(), rect(40., 32.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 0, 0, 255])))
        .unwrap();
    s.set_image_fit(h, ImageFit::Cover).unwrap();
    let top = s
        .append(s.root(), rect(32., 32.), Visual::Panel(Ink::Rgb(0), 0.))
        .unwrap();
    s.render().unwrap();
    let d = s.surface_diagnostics(h).unwrap();
    assert!(d.clipped && d.occluded && d.overlap);
    assert_eq!(s.pixels()[16], 0);
    s.set_opacity(top, 0.5).unwrap();
    s.render().unwrap();
    let d = s.surface_diagnostics(h).unwrap();
    assert!(!d.occluded && d.overlap);
    s.set_surface(h, Some(Surface::new(|_| panic!()))).unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().intrinsic, [40., 32.]);
    s.set_surface(h, None).unwrap();
    assert!(s.surface_layout(h).is_none());
}

#[test]
fn translated_frame_tracks_content_and_clip() {
    let mut s = Scene::new(80, 40, 2.).unwrap();
    let h = s.append(s.root(), rect(32., 16.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 0, 0, 255])))
        .unwrap();
    s.set_transform(
        h,
        Affine {
            translate: [12., 2.],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    let d = s.surface_diagnostics(h).unwrap();
    assert!(d.visible && d.transformed && d.clipped);
    let l = s.surface_layout(h).unwrap();
    assert_eq!(l.fitted, [12., 2., 32., 16.]);
    assert_eq!(l.host_to_source([28., 10.]), Some([8., 4.]));
    assert_eq!(s.pixels()[20 * 80 + 56], 0xff0000);
    s.set_opacity(h, 0.).unwrap();
    s.render().unwrap();
    assert!(!s.surface_diagnostics(h).unwrap().visible);
}

#[test]
fn fit_modes_and_frame_remeasurement() {
    let mut s = Scene::new(80, 80, 1.25).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.set_surface_bitmap(h, Some(frame([0, 255, 0, 255])))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().content, [0., 0., 16., 8.]);
    s.set_surface_bitmap(
        h,
        Some(SurfaceBitmap::rgba8(8, 16, [255, 0, 0, 255].repeat(128)).unwrap()),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().content, [0., 0., 8., 16.]);
    s.apply(vec![Change::Layout(h, Box::new(rect(32., 32.)))])
        .unwrap();
    for (fit, expected) in [
        (ImageFit::Cover, [0., -16., 32., 64.]),
        (ImageFit::Contain, [8., 0., 16., 32.]),
        (ImageFit::Stretch, [0., 0., 32., 32.]),
        (ImageFit::Natural, [12., 8., 8., 16.]),
        (ImageFit::ScaleDown, [12., 8., 8., 16.]),
    ] {
        s.set_image_fit(h, fit).unwrap();
        s.render().unwrap();
        assert_eq!(s.surface_layout(h).unwrap().fitted, expected);
        assert_eq!(s.pixels()[20 * 80 + 20], 0xff0000);
        assert_eq!(
            s.pixels()[20 * 80 + 2],
            if expected[0] == 0. {
                0xff0000
            } else {
                0xffffff
            }
        );
    }
}

#[test]
fn rotated_and_mirrored_coordinates() {
    let mut s = Scene::new(80, 80, 2.).unwrap();
    let h = s.append(s.root(), rect(32., 32.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(frame([0, 255, 0, 255])))
        .unwrap();
    s.set_image_fit(h, ImageFit::Stretch).unwrap();
    for (degrees, scale, host) in [(90., [1., 1.], [24., 8.]), (0., [-1., 1.], [24., 8.])] {
        s.set_transform(
            h,
            Affine {
                degrees,
                scale,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let layout = s.surface_layout(h).unwrap();
        let p = layout.source_to_host([4., 2.]).unwrap();
        assert!((p[0] - host[0]).abs() < 0.0001 && (p[1] - host[1]).abs() < 0.0001);
        let q = layout.host_to_source(host).unwrap();
        assert!((q[0] - 4.).abs() < 0.0001 && (q[1] - 2.).abs() < 0.0001);
    }
    s.set_transform(
        h,
        Affine {
            degrees: 45.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().host_to_source([1., 1.]), None);
}

fn source() -> Vec<u8> {
    let mut bytes = Vec::new();
    for y in 0..32 {
        for x in 0..64 {
            bytes.extend(match (x < 24, y < 12) {
                (true, true) => [255, 0, 0, 255],
                (true, false) => [0, 255, 0, 255],
                (false, true) => [255, 0, 0, 128],
                _ => [255, 255, 0, 0],
            });
        }
    }
    bytes
}

fn bitmap_fixture(scale: f32, fit: ImageFit, translated: bool) -> (Scene, Handle, Handle) {
    let mut s = Scene::new((scale * 100.) as u32, (scale * 80.) as u32, scale).unwrap();
    s.append(s.root(), rect(100., 80.), Visual::Panel(Ink::Rgb(255), 0.))
        .unwrap();
    let parent = s.append(s.root(), rect(76., 72.), Visual::Empty).unwrap();
    let h = s.append(parent, rect(80., 64.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(SurfaceBitmap::rgba8(64, 32, source()).unwrap()))
        .unwrap();
    s.set_image_fit(h, fit).unwrap();
    s.set_image_position(h, [0.25, 0.75]).unwrap();
    if translated {
        s.set_transform(
            h,
            Affine {
                translate: [8., 4.],
                ..Default::default()
            },
        )
        .unwrap();
    }
    s.append(
        s.root(),
        rect(8., 8.),
        Visual::Panel(Ink::Rgb(0xff00ff), 0.),
    )
    .unwrap();
    (s, h, parent)
}

fn check_masked_color_matrix(render: impl FnOnce(&mut Scene)) {
    let (mut s, _, parent) = bitmap_fixture(1., ImageFit::Stretch, false);
    s.set_gpu_effects(true);
    let swap = [
        0., 1., 0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., 1., 0.,
    ];
    s.set_layer_style(
        parent,
        Some(LayerStyle {
            filters: vec![Effect::ColorMatrix(swap)],
            ..Default::default()
        }),
    )
    .unwrap();
    let full = [1.; 4];
    let clear = [0.; 4];
    s.set_precise_layers(
        parent,
        Some(PreciseLayers {
            backgrounds: vec![],
            mask: Some(PreciseFill {
                field: Field::Linear {
                    start: [0.; 2],
                    end: [1., 0.],
                },
                repeat: false,
                stops: vec![(0., full), (0.25, full), (0.25, clear), (1., clear)],
            }),
        }),
    )
    .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[1018], 0x00ff00);
    assert_eq!(s.pixels()[1019], 0x0000ff);
    assert_eq!(s.pixels()[4018], 0xff0000);
}

#[test]
fn masked_color_matrix() {
    check_masked_color_matrix(|s| {
        s.render().unwrap();
    });
}

#[cfg(all(
    feature = "skia-gpu",
    any(windows, target_os = "macos", target_os = "linux")
))]
mod vulkan {
    use super::*;

    fn adapter() -> Option<u64> {
        std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|id| id.parse().unwrap())
    }

    fn draw(renderer: &mut SkiaGpuRenderer, scene: &mut Scene) -> Stats {
        let stats = renderer.render(scene, true).unwrap();
        assert!(stats.gpu_renderer.is_some() && stats.gpu_fallback.is_none());
        assert!(!stats.skia_fallback);
        stats
    }

    #[test]
    #[ignore = "Requires a Vulkan 1.1 hardware driver"]
    fn bitmap_delivery_across_trim_and_context_recreation() {
        let device = adapter();
        let mut renderer = SkiaGpuRenderer::new(device).unwrap();
        let mut scene = Scene::new(16, 8, 1.).unwrap();
        let node = scene
            .append(scene.root(), rect(16., 8.), Visual::Empty)
            .unwrap();
        let deliver = |scene: &mut Scene, color| {
            scene.set_surface_bitmap(node, Some(frame(color))).unwrap();
        };
        deliver(&mut scene, [255, 0, 0, 128]);
        let check = |renderer: &mut SkiaGpuRenderer, scene: &mut Scene, color| {
            draw(renderer, scene);
            assert!(
                scene.pixels().iter().all(|&value| value == color),
                "{:x}",
                scene.pixels()[0]
            );
        };
        check(&mut renderer, &mut scene, 0xff7f7f);
        let background = |scene: &mut Scene, rgb| {
            scene
                .apply(vec![Change::Visual(
                    scene.root(),
                    Visual::Panel(Ink::Rgb(rgb), 0.),
                )])
                .unwrap();
        };
        background(&mut scene, 0);
        check(&mut renderer, &mut scene, 0x800000);
        renderer.trim_effects().unwrap();
        background(&mut scene, 0x0000ff);
        check(&mut renderer, &mut scene, 0x80007f);
        deliver(&mut scene, [0, 255, 0, 128]);
        check(&mut renderer, &mut scene, 0x00807f);
        renderer.recreate(device).unwrap();
        check(&mut renderer, &mut scene, 0x00807f);
        deliver(&mut scene, [255, 0, 255, 0]);
        check(&mut renderer, &mut scene, 0x0000ff);
        scene.set_surface_bitmap(node, None).unwrap();
        check(&mut renderer, &mut scene, 0x0000ff);
    }

    #[test]
    #[ignore = "Requires a Vulkan 1.1 hardware driver"]
    fn masked_color_matrix() {
        let mut renderer = SkiaGpuRenderer::new(adapter()).unwrap();
        check_masked_color_matrix(|scene| {
            let stats = draw(&mut renderer, scene);
            assert!(stats.gpu_effect_passes >= 3);
            assert_eq!(stats.gpu_effect_fallback_pixels, 0);
        });
    }

    #[test]
    #[ignore = "Requires a Vulkan 1.1 hardware driver"]
    fn bitmap_fit_matches_cpu() {
        let mut renderer = SkiaGpuRenderer::new(adapter()).unwrap();
        for scale in [1., 1.25, 2.] {
            for fit in [
                ImageFit::Stretch,
                ImageFit::Contain,
                ImageFit::Cover,
                ImageFit::Natural,
                ImageFit::ScaleDown,
            ] {
                for moved in [false, true] {
                    let (mut cpu, _, _) = bitmap_fixture(scale, fit, moved);
                    cpu.render().unwrap();
                    let (mut gpu, _, _) = bitmap_fixture(scale, fit, moved);
                    draw(&mut renderer, &mut gpu);
                    let width = (scale * 100.) as usize;
                    let pixel = |x: f32, y: f32| {
                        gpu.pixels()[(y * scale) as usize * width + (x * scale) as usize]
                    };
                    assert_eq!(pixel(1., 1.), 0xff00ff);
                    assert_eq!(pixel(90., 20.), 255);
                    assert_eq!(gpu.pixels().len(), cpu.pixels().len());
                    let diff = cpu
                        .pixels()
                        .iter()
                        .zip(gpu.pixels())
                        .filter(|(a, b)| a != b)
                        .count();
                    let peak = cpu
                        .pixels()
                        .iter()
                        .zip(gpu.pixels())
                        .flat_map(|(&a, &b)| {
                            [0, 8, 16]
                                .map(|shift| ((a >> shift) & 255).abs_diff((b >> shift) & 255))
                        })
                        .max()
                        .unwrap_or_default();
                    println!(
                        "scale={scale} fit={fit:?} translated={moved} diff={diff} peak={peak}"
                    );
                    if diff > 0 {
                        let width = (100. * scale) as usize;
                        for (i, (a, b)) in cpu
                            .pixels()
                            .iter()
                            .zip(gpu.pixels())
                            .enumerate()
                            .filter(|(_, (a, b))| a != b)
                            .take(5)
                        {
                            println!("at {},{} cpu={a:06x} gpu={b:06x}", i % width, i / width);
                        }
                    }
                    if scale != 1.25 || fit == ImageFit::Natural || fit == ImageFit::ScaleDown {
                        assert_eq!(diff, 0);
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "Requires a Vulkan 1.1 hardware driver"]
    fn rotated_group() {
        let mut renderer = SkiaGpuRenderer::new(adapter()).unwrap();
        for scale in [1., 1.25, 2.] {
            let (mut scene, h, parent) = bitmap_fixture(scale, ImageFit::Stretch, false);
            scene
                .set_transform(
                    h,
                    Affine {
                        degrees: 23.,
                        ..Default::default()
                    },
                )
                .unwrap();
            scene.set_clip_radius(h, 12.).unwrap();
            scene.set_clip_radius(parent, 10.).unwrap();
            scene.set_opacity(parent, 0.75).unwrap();
            scene
                .append(
                    scene.root(),
                    rect(20., 32.),
                    Visual::Panel(Ink::Rgb(0xff00ff), 0.),
                )
                .unwrap();
            draw(&mut renderer, &mut scene);
            let pixel = |x: f32, y: f32| {
                scene.pixels()
                    [(y * scale) as usize * (100. * scale) as usize + (x * scale) as usize]
            };
            assert_eq!(pixel(16., 18.), 0xff00ff);
            assert_eq!(pixel(75., 1.), 0xff);
            assert_eq!(pixel(90., 40.), 0xff);
            assert!(matches!(pixel(24., 34.), 0x00bf40 | 0x00c03f));
        }
    }

    #[test]
    #[ignore = "Requires a Vulkan 1.1 hardware driver"]
    fn fractional_portrait() {
        let mut s = Scene::new(1100, 900, 1.25).unwrap();
        let h = s
            .append(s.root(), rect(666.4, 608.), Visual::Empty)
            .unwrap();
        s.set_image_fit(h, ImageFit::Contain).unwrap();
        let bytes: Vec<u8> = (0..540 * 960)
            .flat_map(|i| [(i % 540) as u8, (i / 540) as u8, (i % 29 * 7) as u8, 255])
            .collect();
        s.set_surface_bitmap(h, Some(SurfaceBitmap::rgba8(540, 960, bytes).unwrap()))
            .unwrap();
        let mut renderer = SkiaGpuRenderer::new(adapter()).unwrap();
        draw(&mut renderer, &mut s);
        assert_eq!(s.pixels()[120], 0xffffff);
        assert_ne!(s.pixels()[416], 0xffffff);
    }

    #[test]
    #[ignore = "Requires a Vulkan 1.1 hardware driver"]
    fn filtered_bitmap_survives_context_recreation() {
        let device = adapter();
        let mut renderer = SkiaGpuRenderer::new(device).unwrap();
        let (mut scene, _, parent) = bitmap_fixture(1., ImageFit::Stretch, false);
        scene.set_gpu_effects(true);
        scene
            .set_layer_style(
                parent,
                Some(LayerStyle {
                    filters: vec![
                        Effect::GaussianBlur(2.),
                        Effect::ComponentTransfer([0.5, 1., 1., 1.], [0.; 4]),
                    ],
                    ..Default::default()
                }),
            )
            .unwrap();
        let render = |renderer: &mut SkiaGpuRenderer, scene: &mut Scene| {
            let stats = draw(renderer, scene);
            assert!(stats.gpu_effect_passes >= 3);
            assert_eq!(stats.gpu_effect_fallback_pixels, 0);
        };
        render(&mut renderer, &mut scene);
        let expected = scene.pixels().to_vec();
        renderer.recreate(device).unwrap();
        render(&mut renderer, &mut scene);
        assert_eq!(expected, scene.pixels());
    }
}
