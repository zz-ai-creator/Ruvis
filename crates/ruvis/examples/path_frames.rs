//! Animated chart for comparing two drawing models on the same scene.
//! Native: path_frames canvas|drawing [adapter-luid]. Browser: tools/path_frames.
use ruvis::ui::{
    canvas::{Brush, CanvasSubmission, FillRule, PathBuilder},
    taffy::prelude::*,
    *,
};
const SIZE: [u32; 2] = [640, 360];
struct Chart {
    scene: Scene,
    host: Handle,
    canvas: Option<Canvas2D>,
    drawing: Drawing,
    marker: Vector,
}
fn bar(i: u32) -> ([f32; 4], [u8; 4]) {
    let h = 32. + ((i * 81) % 188) as f32;
    ([16. + i as f32 * 10., 300. - h, 7., h], [28, 105, 158, 255])
}
fn shape([x, y, w, h]: [f32; 4], rgba: [u8; 4]) -> Vector {
    let mut p = PathBuilder::new();
    p.move_to(x, y);
    p.line_to(x + w, y);
    p.line_to(x + w, y + h);
    p.line_to(x, y + h);
    p.close();
    Vector::path(
        p.finish().unwrap(),
        Some((Ink::Rgba(u32::from_be_bytes(rgba)), FillRule::Winding)),
        None,
    )
    .unwrap()
}
const MARK: [u8; 4] = [218, 62, 35, 255];
impl Chart {
    fn new(immediate: bool) -> Self {
        let [w, h] = SIZE;
        let mut scene = Scene::new(w, h, 1.).unwrap();
        let host = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(w as f32),
                        height: length(h as f32),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let mut drawing = Drawing::new();
        if !immediate {
            for i in 0..61 {
                let (r, c) = bar(i);
                drawing.set(i as u64, Graphic::new(shape(r, c))).unwrap()
            }
        }
        Self {
            scene,
            host,
            drawing,
            canvas: immediate.then(|| Canvas2D::recording(w, h).unwrap()),
            marker: shape([0., 0., 4., 288.], MARK),
        }
    }
    fn update(&mut self, frame: u32) {
        let x = 16. + (frame * 7 % 604) as f32;
        if let Some(c) = &mut self.canvas {
            c.reset();
            for i in 0..61 {
                let (r, color) = bar(i);
                c.state.fill = Brush::Solid(color);
                c.fill_rect(r)
            }
            c.state.fill = Brush::Solid(MARK);
            c.fill_rect([x, 36., 4., 288.]);
            assert_eq!(
                c.sync(&mut self.scene, self.host).unwrap(),
                CanvasSubmission::Paths(62)
            );
        } else {
            let mut g = Graphic::new(self.marker.clone());
            g.transform = Matrix::from_translate(x, 36.);
            g.z = 1;
            self.drawing.set(100, g).unwrap();
            let stats = self
                .drawing
                .sync_paths(&mut self.scene, self.host, SIZE, Camera::default())
                .unwrap();
            assert_eq!(stats.bitmap_tiles, 0);
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::time::Instant;
    let mut args = std::env::args().skip(1);
    let immediate = match args.next().as_deref() {
        Some("drawing") => false,
        Some("canvas") => true,
        _ => panic!("expected canvas or drawing"),
    };
    let mut chart = Chart::new(immediate);
    let adapter = args.next();
    #[cfg(feature = "gles")]
    let mut gpu = adapter
        .as_ref()
        .map(|s| AngleRenderer::new(Some(s.parse().unwrap())).unwrap());
    #[cfg(not(feature = "gles"))]
    assert!(adapter.is_none());
    let mut times = Vec::new();
    #[allow(unused_mut)]
    let mut totals = [0usize; 5];
    for i in 0..210 {
        let t = Instant::now();
        chart.update(i);
        #[cfg(feature = "gles")]
        if let Some(g) = gpu.as_mut() {
            let stats = g.render(&mut chart.scene, false).unwrap();
            assert!(stats.gpu_paths > 0 && stats.gpu_fallback.is_none());
            if i == 0 {
                println!(
                    "renderer={} cold_upload={}",
                    stats.gpu_renderer.unwrap(),
                    stats.gpu_upload_bytes
                )
            }
            if i >= 30 {
                totals[0] += stats.gpu_paths;
                totals[1] += stats.gpu_upload_bytes;
                totals[2] += stats.gpu_layer_bytes;
                totals[3] += stats.gpu_readback_bytes;
                totals[4] = totals[4].max(stats.gpu_atlas_bytes);
            }
        } else {
            chart.scene.render().unwrap();
        }
        #[cfg(not(feature = "gles"))]
        chart.scene.render().unwrap();
        if i >= 30 {
            times.push(t.elapsed().as_secs_f64() * 1000.)
        }
    }
    times.sort_by(f64::total_cmp);
    println!(
        "frames={} p50_ms={:.4} p95_ms={:.4} paths={} atlas_upload={} layer_upload={} readback={} atlas_capacity={}",
        times.len(),
        times[89],
        times[170],
        totals[0],
        totals[1],
        totals[2],
        totals[3],
        totals[4]
    );
    assert_eq!([totals[2], totals[3]], [0, 0]);
    #[cfg(feature = "gles")]
    if let Some(g) = gpu.as_mut() {
        let mut reference = Chart::new(!immediate);
        for i in [209, 210, 238, 302] {
            reference.update(i);
            reference.scene.render().unwrap();
            chart.update(i);
            let s = g.render(&mut chart.scene, true).unwrap();
            assert_eq!(s.gpu_readback_bytes, 640 * 360 * 4);
            let count = reference
                .scene
                .pixels()
                .iter()
                .zip(chart.scene.pixels())
                .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
                .count();
            println!("validation frame={i} rgb_diff={count}");
            assert_eq!(count, 0);
        }
    }
}
#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    #[cfg(feature = "webgl2")]
    thread_local! {static GPU:std::cell::RefCell<Option<WebGlRenderer>>=const{std::cell::RefCell::new(None)};}
    thread_local! {static STATE:std::cell::RefCell<Option<Chart>>=const{std::cell::RefCell::new(None)};}
    #[unsafe(no_mangle)]
    pub extern "C" fn start(canvas: bool) {
        STATE.set(Some(Chart::new(canvas)));
        #[cfg(feature = "webgl2")]
        GPU.set(Some(WebGlRenderer::new().unwrap()));
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn frame(i: u32) -> usize {
        STATE.with_borrow_mut(|s| {
            let chart = s.as_mut().unwrap();
            chart.update(i);
            #[cfg(feature = "webgl2")]
            {
                let stats = GPU
                    .with_borrow_mut(|gpu| gpu.as_mut().unwrap().render(&mut chart.scene).unwrap());
                assert_eq!(stats.gpu_layer_bytes, 0);
                stats.gpu_paths
            }
            #[cfg(not(feature = "webgl2"))]
            {
                chart.scene.render().unwrap();
                chart.scene.pixels().as_ptr() as usize
            }
        })
    }
}
