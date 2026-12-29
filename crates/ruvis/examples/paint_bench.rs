//! Repeatable frame preparation and submission benchmarks. Optional decimal adapter LUID.
#[cfg(not(target_arch = "wasm32"))]
use ruvis::ui::{
    canvas::{FillRule, PathBuilder},
    taffy::prelude::*,
    *,
};

#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::io::Write;
    use std::time::Instant;
    let mut capture = std::env::var_os("RUVIS_BENCH_CAPTURE")
        .map(|path| std::io::BufWriter::new(std::fs::File::create(path).unwrap()));
    let adapter = std::env::args().nth(1);
    #[cfg(feature = "skia-gpu")]
    let mut gpu = adapter.map(|a| SkiaGpuRenderer::new(Some(a.parse().unwrap())).unwrap());
    #[cfg(not(feature = "skia-gpu"))]
    assert!(adapter.is_none(), "enable skia-gpu for a hardware run");
    for name in ["scene", "drawing", "canvas", "program"] {
        let mut scene = Scene::new(128, 128, 1.).unwrap();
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
        let images=["red","navy"].map(|color|Image::svg(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><circle cx="64" cy="64" r="46" fill="{color}"/></svg>"#).as_bytes()).unwrap());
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
        let mut canvas = if name == "program" {
            Canvas2D::accelerated(128, 128)
        } else {
            Canvas2D::new(128, 128)
        }
        .unwrap();
        let mut times = Vec::with_capacity(180);
        #[allow(unused_mut)]
        let mut totals = [0usize; 4];
        #[allow(unused_mut)]
        let mut renderer = String::from("software");
        for frame in 0..210 {
            let start = Instant::now();
            match name {
                "scene" => scene
                    .apply(vec![Change::Visual(
                        h,
                        Visual::Picture(images[frame % 2].clone()),
                    )])
                    .unwrap(),
                "drawing" => {
                    marker.transform = Matrix::from_translate((frame % 112) as f32, 16.);
                    drawing.set(2, marker.clone()).unwrap();
                    drawing
                        .sync_paths(&mut scene, h, [128, 128], Camera::default())
                        .unwrap();
                }
                "canvas" => {
                    canvas.reset();
                    canvas.draw_image_at(&images[frame % 2], [0., 0.]).unwrap();
                    canvas.sync(&mut scene, h).unwrap();
                }
                _ => {
                    canvas.reset();
                    canvas.state.alpha = 0.75;
                    canvas.fill_rect([12., 12., 94., 94.]);
                    canvas.fill_rect([(frame % 2) as f32 * 25., 18., 32., 40.]);
                    assert_eq!(
                        canvas.sync(&mut scene, h).unwrap(),
                        canvas::CanvasSubmission::Paths(2)
                    );
                }
            }
            #[cfg(feature = "skia-gpu")]
            if let Some(driver) = gpu.as_mut() {
                let stats = driver.render(&mut scene, capture.is_some()).unwrap();
                assert!(stats.gpu_fallback.is_none());
                if capture.is_none() {
                    assert_eq!(stats.gpu_readback_bytes, 0);
                }
                if frame == 0 {
                    renderer = stats.gpu_renderer.unwrap();
                }
                if frame >= 30 {
                    totals[0] += stats.gpu_upload_bytes;
                    totals[1] += stats.gpu_uploads;
                    totals[2] = totals[2].max(stats.gpu_atlas_bytes);
                    totals[3] += stats.gpu_paths;
                }
            } else {
                scene.render().unwrap();
            }
            #[cfg(not(feature = "skia-gpu"))]
            scene.render().unwrap();
            if frame >= 30 {
                if let Some(out) = capture.as_mut() {
                    for pixel in scene.pixels() {
                        out.write_all(&pixel.to_le_bytes()).unwrap();
                    }
                }
                times.push(start.elapsed().as_nanos());
            }
        }
        if let Some(out) = capture.as_mut() {
            out.flush().unwrap();
            continue;
        }
        times.sort_unstable();
        #[cfg(feature = "skia-gpu")]
        if let Some(driver) = gpu.as_mut() {
            driver.render(&mut scene, true).unwrap();
        }
        let checksum = scene
            .pixels()
            .iter()
            .fold(0u64, |s, &p| s.wrapping_mul(31).wrapping_add(p as u64));
        println!(
            "case={name} frames={} p50_ns={} p95_ns={} upload={} uploads={} atlas={} paths={} checksum={checksum} renderer={renderer}",
            times.len(),
            times[89],
            times[170],
            totals[0],
            totals[1],
            totals[2],
            totals[3]
        );
    }
}
