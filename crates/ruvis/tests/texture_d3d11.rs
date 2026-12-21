#![cfg(all(windows, feature = "texture-d3d11"))]
use ruvis::{
    texture::{Frame, Outcome},
    ui::{taffy::prelude::*, *},
};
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
fn fixture(
    scale: f32,
    fit: ImageFit,
    texture: bool,
    device: u64,
    translated: bool,
) -> (Scene, Handle, Handle) {
    let mut s = Scene::new((scale * 100.) as u32, (scale * 80.) as u32, scale).unwrap();
    s.set_angle_adapter(Some(device));
    s.append(s.root(), rect(100., 80.), Visual::Panel(Ink::Rgb(255), 0.))
        .unwrap();
    let parent = s.append(s.root(), rect(76., 72.), Visual::Empty).unwrap();
    let h = s.append(parent, rect(80., 64.), Visual::Empty).unwrap();
    if texture {
        s.set_surface_texture(
            h,
            Some(TextureSurface::new(move |ctx| {
                assert_eq!(ctx.device(), device);
                let mut p = D3d11Producer::new(device, [64, 32]).unwrap();
                assert!(
                    ctx.register(0, p.shared_handle().unwrap(), [32, 32])
                        .is_err()
                );
                ctx.register(0, p.shared_handle().unwrap(), [64, 32])
                    .unwrap();
                assert!(p.write(&[0; 4]).is_err());
                p.write(&source()).unwrap();
                assert!(p.write(&source()).is_err());
                let id = Frame {
                    slot: 0,
                    generation: ctx.generation(),
                    sequence: 1,
                };
                ctx.accept(id, true).unwrap();
                let mut copied = false;
                assert!(!ctx.poll(|f, o| {
                    assert_eq!((f, o), (id, Outcome::Copied));
                    copied = true;
                }));
                assert!(copied);
                p.write(&[0, 0, 0, 255].repeat(2048)).unwrap();
                p.reclaim().unwrap();
            })),
        )
        .unwrap();
        assert!(s.render().is_err());
    } else {
        s.set_surface_bitmap(h, Some(SurfaceBitmap::rgba8(64, 32, source()).unwrap()))
            .unwrap();
    }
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
#[test]
#[ignore = "Requires ANGLE and RUVIS_TEST_LUID"]
fn hardware() {
    let device = std::env::var("RUVIS_TEST_LUID")
        .unwrap()
        .parse::<u64>()
        .unwrap();
    for scale in [1., 1.25, 2.] {
        for fit in [
            ImageFit::Stretch,
            ImageFit::Contain,
            ImageFit::Cover,
            ImageFit::Natural,
            ImageFit::ScaleDown,
        ] {
            for moved in [false, true] {
                let (mut baseline, _, _) = fixture(scale, fit, false, device, moved);
                baseline.render().unwrap();
                let (mut gpu, _, _) = fixture(scale, fit, true, device, moved);
                let stats = gpu.render_angle().unwrap();
                assert!(stats.gpu_fallback.is_none());
                let width = (scale * 100.) as usize;
                let pixel = |x: f32, y: f32| {
                    gpu.pixels()[(y * scale) as usize * width + (x * scale) as usize]
                };
                assert_eq!(pixel(1., 1.), 0xff00ff);
                assert_eq!(pixel(90., 20.), 255);
                let mut diff = 0;
                let mut peak = 0;
                for (&a, &b) in baseline.pixels().iter().zip(gpu.pixels()) {
                    if a != b {
                        diff += 1;
                        for shift in [0, 8, 16] {
                            peak = peak.max(((a >> shift) & 255).abs_diff((b >> shift) & 255));
                        }
                    }
                }
                println!(
                    "{} scale={scale} fit={fit:?} translated={moved} diff={diff} peak={peak}",
                    stats.gpu_renderer.unwrap()
                );
                assert_eq!(gpu.pixels().len(), baseline.pixels().len());
                if diff > 0 {
                    for (idx, (a, b)) in baseline
                        .pixels()
                        .iter()
                        .zip(gpu.pixels())
                        .enumerate()
                        .filter(|(_, (a, b))| a != b)
                        .take(5)
                    {
                        println!("at {},{} cpu={a:06x} gpu={b:06x}", idx % width, idx / width);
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
#[ignore = "Requires two hardware adapters and ANGLE"]
fn generation_and_stall() {
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    let device = std::env::var("RUVIS_TEST_LUID")
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let other = std::env::var("RUVIS_OTHER_LUID")
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let mut s = Scene::new(80, 80, 1.).unwrap();
    s.set_angle_adapter(Some(device));
    let h = s.append(s.root(), rect(64., 32.), Visual::Empty).unwrap();
    let prev = Arc::new(AtomicU64::new(0));
    let saved = prev.clone();
    s.set_surface_texture(
        h,
        Some(TextureSurface::new(move |ctx| {
            let generation = ctx.generation();
            let old = saved.swap(generation, Ordering::SeqCst);
            assert!(generation > old);
            let wrong = D3d11Producer::new(other, [64, 32]).unwrap();
            assert_eq!(
                ctx.register(0, wrong.shared_handle().unwrap(), [64, 32])
                    .unwrap_err(),
                "Shared texture adapter mismatch"
            );
            let cold = D3d11Producer::new(device, [64, 32]).unwrap();
            ctx.register(0, cold.shared_handle().unwrap(), [64, 32])
                .unwrap();
            let frame = Frame {
                generation,
                slot: 0,
                sequence: 1,
            };
            assert_eq!(
                ctx.accept(
                    Frame {
                        generation: old,
                        ..frame
                    },
                    true
                ),
                Err(ruvis::texture::Reject::Stale)
            );
            ctx.accept(frame, true).unwrap();
            for _ in 0..3 {
                assert!(ctx.poll(|_, _| panic!()));
            }
            let mut retired = false;
            assert!(!ctx.poll(|id, o| {
                assert_eq!((id, o), (frame, Outcome::Retired));
                retired = true;
            }));
            assert!(retired);
            assert_eq!(
                ctx.accept(
                    Frame {
                        sequence: 2,
                        ..frame
                    },
                    true
                ),
                Err(ruvis::texture::Reject::Retired)
            );
            println!(
                "generation={generation} rejected wrong adapter, stale generation and expired slot"
            );
        })),
    )
    .unwrap();
    for _ in 0..2 {
        s.render_angle().unwrap();
    }
    assert_ne!(prev.load(Ordering::SeqCst), 0);
    s.set_surface_texture(h, None).unwrap();
    s.render().unwrap();
}

#[test]
#[ignore = "Requires ANGLE and RUVIS_TEST_LUID"]
fn rotated_group() {
    let device = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    for scale in [1., 1.25, 2.] {
        let make = |texture| {
            let (mut s, h, parent) = fixture(scale, ImageFit::Stretch, texture, device, false);
            s.set_transform(
                h,
                Affine {
                    degrees: 23.,
                    ..Default::default()
                },
            )
            .unwrap();
            s.set_clip_radius(h, 12.).unwrap();
            s.set_clip_radius(parent, 10.).unwrap();
            s.set_opacity(parent, 0.75).unwrap();
            s.append(
                s.root(),
                rect(20., 32.),
                Visual::Panel(Ink::Rgb(0xff00ff), 0.),
            )
            .unwrap();
            s
        };
        let mut cpu = make(false);
        cpu.render().unwrap();
        let mut gpu = make(true);
        let stats = gpu.render_angle().unwrap();
        assert!(stats.gpu_fallback.is_none());
        let mut diff = 0;
        let mut peak = 0;
        for (&a, &b) in cpu.pixels().iter().zip(gpu.pixels()) {
            if a != b {
                diff += 1;
                for k in [0, 8, 16] {
                    peak = peak.max(((a >> k) & 255).abs_diff((b >> k) & 255));
                }
            }
        }
        println!(
            "rotated scale={scale} pixels={} diff={diff} peak={peak}",
            cpu.pixels().len()
        );
        let pixel = |x: f32, y: f32| {
            gpu.pixels()[(y * scale) as usize * (100. * scale) as usize + (x * scale) as usize]
        };
        assert_eq!(pixel(16., 18.), 0xff00ff);
        assert_eq!(pixel(75., 1.), 0xff);
        assert_eq!(pixel(90., 40.), 0xff);
        assert!(matches!(pixel(24., 34.), 0x00bf40 | 0x00c03f));
    }
}

#[test]
#[ignore = "Requires ANGLE and RUVIS_TEST_LUID"]
fn fractional_portrait() {
    let device = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    let make = |texture| {
        let mut s = Scene::new(1100, 900, 1.25).unwrap();
        s.set_angle_adapter(Some(device));
        let h = s
            .append(s.root(), rect(666.4, 608.), Visual::Empty)
            .unwrap();
        s.set_image_fit(h, ImageFit::Contain).unwrap();
        let bytes: Vec<u8> = (0..540 * 960)
            .flat_map(|i| [(i % 540) as u8, (i / 540) as u8, (i % 29 * 7) as u8, 255])
            .collect();
        if texture {
            s.set_surface_texture(
                h,
                Some(TextureSurface::new(move |ctx| {
                    let mut p = D3d11Producer::new(device, [540, 960]).unwrap();
                    ctx.register(0, p.shared_handle().unwrap(), [540, 960])
                        .unwrap();
                    p.write(&bytes).unwrap();
                    ctx.accept(
                        Frame {
                            generation: ctx.generation(),
                            slot: 0,
                            sequence: 1,
                        },
                        true,
                    )
                    .unwrap();
                    assert!(!ctx.poll(|_, o| assert_eq!(o, Outcome::Copied)));
                })),
            )
            .unwrap();
        } else {
            s.set_surface_bitmap(h, Some(SurfaceBitmap::rgba8(540, 960, bytes).unwrap()))
                .unwrap();
        }
        s
    };
    let mut a = make(false);
    a.render().unwrap();
    let mut b = make(true);
    b.render_angle().unwrap();
    let mut diff = 0;
    let mut peak = 0;
    for (&a, &b) in a.pixels().iter().zip(b.pixels()) {
        if a != b {
            diff += 1;
            for k in [0, 8, 16] {
                peak = peak.max(((a >> k) & 255).abs_diff((b >> k) & 255));
            }
        }
    }
    println!("portrait diff={diff} peak={peak}");
    assert_eq!(b.pixels()[120], 0xffffff);
    assert_ne!(b.pixels()[416], 0xffffff);
}

#[test]
#[ignore = "Requires ANGLE and a physical D3D11 adapter"]
fn filtered_private_texture() {
    let device = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    let render = |texture| {
        let (mut s, _, parent) = fixture(1., ImageFit::Stretch, texture, device, false);
        s.set_gpu_effects(true);
        s.set_layer_style(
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
        let stats = s.render_angle().unwrap();
        assert!(stats.gpu_effect_passes >= 3 && stats.gpu_fallback.is_none());
        assert_eq!(stats.gpu_effect_fallback_pixels, 0);
        s.pixels().to_vec()
    };
    let expected = render(false);
    let actual = render(true);
    assert_eq!(
        expected.iter().zip(&actual).filter(|(a, b)| a != b).count(),
        0
    );
}

#[test]
#[ignore = "Requires ANGLE and a physical D3D11 adapter"]
fn masked_color_matrix() {
    let device = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    let (mut s, _, parent) = fixture(1., ImageFit::Stretch, false, device, false);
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
    let stats = s.render_angle().unwrap();
    assert!(stats.gpu_effect_passes >= 3 && stats.gpu_fallback.is_none());
    assert_eq!(stats.gpu_effect_fallback_pixels, 0);
    assert_eq!(s.pixels()[1018], 0x00ff00);
    assert_eq!(s.pixels()[1019], 0x0000ff);
    assert_eq!(s.pixels()[4018], 0xff0000);
}
