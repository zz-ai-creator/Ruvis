#![cfg(feature = "ui")]
use ruvis::ui::{
    canvas::{FillRule, PathBuilder},
    taffy::prelude::*,
    *,
};

#[test]
fn mixed_repaint_matches_fresh_view() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new((128. * scale) as u32, (128. * scale) as u32, scale).unwrap();
        let h = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(128.),
                        height: length(128.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let mut drawing = Drawing::new();
        let rect = |w: f32, h: f32| {
            let mut p = PathBuilder::new();
            p.move_to(0., 0.);
            p.line_to(w, 0.);
            p.line_to(w, h);
            p.line_to(0., h);
            p.close();
            Graphic::new(
                Vector::path(
                    p.finish().unwrap(),
                    Some((Ink::Rgb(0x184564), FillRule::Winding)),
                    None,
                )
                .unwrap(),
            )
        };
        let mut shadow = rect(86., 68.);
        shadow.effects.push(Effect::Blur(3.));
        shadow.transform = Matrix::from_translate(20., 20.);
        drawing.set(1, shadow).unwrap();
        let mut marker = rect(8., 88.);

        for step in 0..4 {
            marker.transform = Matrix::from_translate(32. + step as f32, 16.);
            drawing.set(2, marker.clone()).unwrap();
            if step == 2 {
                let mut changed = rect(56., 44.);
                changed.effects.push(Effect::Blur(1.));
                drawing.set(1, changed).unwrap();
            }
            if step == 3 {
                assert!(drawing.remove(1));
            }
            let view = drawing
                .sync_paths(&mut scene, h, [128, 128], Camera::default())
                .unwrap();
            if step == 1 {
                assert!(view.reused_layers > 0 && view.cached_layer_bytes > 0);
            }
            scene.render().unwrap();
            let pixels = scene.pixels().to_vec();
            let mut fresh = Drawing::new();
            for id in [1, 2] {
                if let Some(item) = drawing.get(id) {
                    fresh.set(id, item.clone()).unwrap();
                }
            }
            let mut other =
                Scene::new((128. * scale) as u32, (128. * scale) as u32, scale).unwrap();
            let node = other
                .append(
                    other.root(),
                    Style {
                        size: Size {
                            width: length(128.),
                            height: length(128.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            fresh
                .sync_paths(&mut other, node, [128, 128], Camera::default())
                .unwrap();
            other.render().unwrap();
            assert!(pixels == other.pixels(), "step {step} scale {scale}");
        }
    }
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Vulkan and RUVIS_TEST_LUID"]
fn alternating_programs_use_exact_gpu_residency() {
    let id = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    let mut gpu = SkiaGpuRenderer::new(Some(id)).unwrap();
    let mut scene = Scene::new(64, 64, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(64.),
                    height: length(64.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut canvas = Canvas2D::accelerated(64, 64).unwrap();
    let mut frames = Vec::new();
    for i in 0..4 {
        canvas.reset();
        canvas.state.alpha = 0.75;
        canvas.fill_rect([12., 12., 32., 32.]);
        canvas.fill_rect([(i % 2) as f32 * 25., 18., 32., 40.]);
        assert_eq!(
            canvas.sync(&mut scene, h).unwrap(),
            canvas::CanvasSubmission::Paths(2)
        );
        let stats = gpu.render(&mut scene, true).unwrap();
        assert!(stats.gpu_fallback.is_none());
        if i == 0 {
            println!("{:?}", stats.gpu_renderer);
        }
        assert!(stats.gpu_renderer.is_some() && stats.gpu_batches > 0);
        assert_eq!(
            (
                stats.gpu_paths,
                stats.gpu_canvas_upload_bytes,
                stats.gpu_atlas_bytes
            ),
            (1, 0, 0)
        );
        frames.push(scene.pixels().to_vec());
    }
    assert!(frames[0] != frames[1] && frames[0] == frames[2] && frames[1] == frames[3]);
}
