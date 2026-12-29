//! Native renderer smoke test. Run with --verify for readback and recovery checks.
#[cfg(not(windows))]
fn main() {
    println!("This interactive probe requires Windows. See platform_probe for other desktops.")
}
#[cfg(windows)]
fn main() {
    use ruvis::{
        desktop,
        ui::{taffy::prelude::*, *},
    };
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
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
                height: length(h),
            },
            ..Default::default()
        }
    }
    let verify = std::env::args().any(|a| a == "--verify");
    let fallback = std::env::args().any(|a| a == "--expect-software");
    let mut scene = Scene::new(480, 260, 1.).unwrap();
    scene.prefer_skia_gpu(true);
    if let Some(v) = std::env::args().find_map(|arg| arg.strip_prefix("--luid=").map(str::to_owned))
    {
        scene.set_skia_gpu_adapter(Some(v.parse().expect("Expected a decimal DXGI LUID")));
    }
    scene.set_skia_gpu_readback(verify);
    let mut style = at(30., 24., 420., 210.);
    style.border = Rect {
        left: length(2.),
        right: length(2.),
        top: length(2.),
        bottom: length(2.),
    };
    let card = scene
        .append(scene.root(), style, Visual::Panel(Ink::Rgb(0x15203a), 0.))
        .unwrap();
    scene
        .set_gradient(
            card,
            Some(LinearGradient {
                from: Ink::Rgb(0x16213e),
                to: Ink::Rgb(0x3d5191),
                start: [0., 0.],
                end: [1., 1.],
            }),
        )
        .unwrap();
    scene
        .set_decoration(
            card,
            Decoration {
                radii: [18.; 4],
                border: Some(Ink::Rgb(0x536fc7)),
                shadow: Some(Shadow {
                    x: 1.,
                    y: 5.,
                    blur: 12.,
                    spread: 1.,
                    color: Ink::Rgba(0x00000050),
                }),
            },
        )
        .unwrap();
    scene.set_opacity(card, 0.95).unwrap();
    let row = scene
        .append(
            card,
            at(20., 24., 372., 150.),
            Visual::Panel(Ink::Rgba(0xffffff20), 0.),
        )
        .unwrap();
    scene.set_clip_radius(row, 12.).unwrap();
    scene.set_opacity(row, 0.82).unwrap();
    let image=Image::svg(br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><circle cx="20" cy="20" r="17" fill="#52e2bc"/></svg>"##).unwrap();
    scene
        .append(row, at(14., 18., 40., 40.), Visual::Picture(image))
        .unwrap();
    scene
        .append(
            row,
            at(66., 20., 280., 36.),
            Visual::Text("Ruvis renderer".into(), 23., 600, Ink::Rgb(0xffffff)),
        )
        .unwrap();
    let field = scene
        .append(
            row,
            at(18., 78., 324., 42.),
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    scene
        .text_field(field, "Label", "Text and image atlas")
        .unwrap();
    let reference = Rc::new(RefCell::new(Vec::new()));
    let expected = reference.clone();
    let stage = Rc::new(Cell::new(0));
    let step = stage.clone();
    desktop::run_with_frame(
        "Ruvis Skia GPU",
        scene,
        |_, _| {},
        move |s| {
            if !verify {
                return;
            }
            match step.get() {
                0 => {
                    s.render().unwrap();
                    *reference.borrow_mut() = s.pixels().to_vec();
                }
                1 => s
                    .set_transform(
                        card,
                        Affine {
                            degrees: 5.,
                            ..Default::default()
                        },
                    )
                    .unwrap(),
                2 => s.set_transform(card, Affine::default()).unwrap(),
                _ => {}
            }
        },
        move |s, stats, wake| {
            let i = stage.get();
            println!(
                "Frame {i}, renderer {:?}, fallback {:?}, batches {}, uploads {}, atlas bytes {}, partial {}",
                stats.gpu_renderer, stats.gpu_fallback, stats.gpu_batches, stats.gpu_uploads, stats.gpu_atlas_bytes, stats.gpu_partial
            );
            if fallback {
                assert!(stats.gpu_renderer.is_none() && stats.gpu_fallback.is_some());
                wake.close();
                return;
            }
            if !verify {
                return;
            }
            {
                // Ganesh also handles the transformed card without software fallback.
                assert!(stats.gpu_fallback.is_none() && !stats.skia_fallback);
                assert!(
                    stats
                        .gpu_renderer
                        .as_ref()
                        .is_some_and(|s| s.contains("Vulkan"))
                );
                if i == 0 {
                    let reference = expected.borrow();
                    assert_eq!(reference.len(), s.pixels().len());
                    let mut peak = 0;
                    let mut sum = 0u64;
                    for (&a, &b) in reference.iter().zip(s.pixels()) {
                        for shift in [0, 8, 16] {
                            let diff = ((a >> shift) & 255u32).abs_diff((b >> shift) & 255u32);
                            peak = peak.max(diff);
                            sum += u64::from(diff);
                        }
                    }
                    let mean = sum as f64 / (reference.len() * 3) as f64;
                    println!("Readback RGB mean error {mean:.3}, peak {peak}");
                    assert!(mean < 1. && peak <= 12);
                    assert!(stats.gpu_batches > 0 && stats.gpu_readback_bytes > 0);
                    assert_eq!(stats.gpu_atlas_bytes, 0);
                }
            }
            if i >= 2 {
                wake.close();
            } else {
                stage.set(i + 1);
                wake.update(Vec::new);
            }
        },
    )
    .unwrap()
}
