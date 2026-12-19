//! Deterministic high-density workloads shared by native and browser hosts.
use ruvis::ui::{canvas::Brush, taffy::prelude::*, *};
struct Run {
    scene: Scene,
    host: Handle,
    size: [u32; 2],
    case: u32,
    drawing: Drawing,
    canvas: Option<Canvas2D>,
    bar: Vector,
    rows: Vec<Handle>,
    samples: Vec<f32>,
}
fn box_style(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}
impl Run {
    fn new(case: u32, w: u32) -> Self {
        let h = w * 9 / 16;
        let mut scene = Scene::new(w, h, 1.).unwrap();
        let host = scene
            .append(scene.root(), box_style(w as f32, h as f32), Visual::Empty)
            .unwrap();
        let mut drawing = Drawing::new();
        let bar = Vector::line([0., 8.], [20., 8.], 12., Ink::Rgb(0x285394)).unwrap();
        let mut canvas = None;
        let mut rows = Vec::new();
        let mut samples = Vec::new();
        match case {
            0 => {
                let mut grid = VirtualGrid::new(1_000_000, 100, 32., 120.).unwrap();
                grid.frozen = [1, 1];
                grid.headers = [1, 1];
                grid.scrollbars = false;
                scene
                    .virtual_grid(host, "Records", grid, |[r, c]| format!("{}", 100 * r + c))
                    .unwrap();
            }
            1 => {
                samples = (0..100_000)
                    .map(|i| 200. + 100. * (i as f32 / 500.).sin())
                    .collect();
            }
            2 => {
                for i in 0..10_000 {
                    let mut g = Graphic::new(bar.clone());
                    g.transform =
                        Matrix::from_translate((i % 100) as f32 * 48., (i / 100) as f32 * 32.);
                    if i % 300 == 0 {
                        g.effects.push(Effect::Blur(2.));
                    }
                    drawing.set(i, g).unwrap();
                }
            }
            3 => {
                canvas = Some(Canvas2D::accelerated(w, h).unwrap());
            }
            4 => {
                for i in 0..512 {
                    let mut style = box_style(96., 36.);
                    style.position = Position::Absolute;
                    style.inset.left = length((i % 16) as f32 * 112.);
                    style.inset.top = length((i / 16) as f32 * 48.);
                    let node = scene
                        .append(host, style, Visual::Panel(Ink::Rgb(0x245178), 5.))
                        .unwrap();
                    scene
                        .set_box_shadows(
                            node,
                            &[Shadow {
                                x: 1.,
                                y: 2.,
                                blur: 4.,
                                spread: 0.,
                                color: Ink::Rgba(0x00000044),
                            }],
                        )
                        .unwrap();
                    rows.push(node);
                }
            }
            5 => {
                canvas = Some(Canvas2D::new(w, h).unwrap());
            }
            _ => unreachable!(),
        }
        Self {
            scene,
            host,
            size: [w, h],
            case,
            drawing,
            bar,
            canvas,
            rows,
            samples,
        }
    }
    fn update(&mut self, i: u32) {
        let [w, h] = self.size;
        match self.case {
            0 => {
                self.scene
                    .scroll_xy(self.host, (i % 32 * 8) as f64, (i * 32) as f64)
                    .unwrap();
            }
            1 => {
                self.samples.rotate_left(25);
                let stride = self.samples.len().div_ceil(w as usize);
                let points: Vec<_> = self
                    .samples
                    .chunks(stride)
                    .enumerate()
                    .map(|(x, b)| [x as f32, b.iter().copied().fold(f32::MIN, f32::max)])
                    .collect();
                for (id, chunk) in points.chunks(128).enumerate() {
                    let first = id * 128;
                    let start = first.saturating_sub(1);
                    let v = Vector::polyline(
                        &points[start..first + chunk.len()],
                        2.,
                        Ink::Rgb(0x1969ae),
                    )
                    .unwrap();
                    self.drawing.set(id as u64, Graphic::new(v)).unwrap();
                }
                self.drawing
                    .sync_paths(&mut self.scene, self.host, self.size, Camera::default())
                    .unwrap();
            }
            2 => {
                let mut camera = Camera::default();
                camera.pan([-(((i / 8) % 32) as f32) * 2., 0.]).unwrap();
                camera
                    .zoom_at([20., 20.], 1. + ((i / 16) % 3) as f32 * 0.125)
                    .unwrap();
                let mut g = Graphic::new(self.bar.clone());
                g.transform = Matrix::from_translate((i % 96) as f32, 32.);
                g.z = 1;
                self.drawing.set(10_000, g).unwrap();
                let _ = self.drawing.hit([i as f32 + 4., 40.]);
                self.drawing
                    .sync_paths(&mut self.scene, self.host, self.size, camera)
                    .unwrap();
            }
            3 | 5 => {
                let c = self.canvas.as_mut().unwrap();
                if i % 32 == 0 {
                    c.reset();
                    c.state.alpha = 0.75;
                    c.state.fill = Brush::Solid([21, 98, 186, 255]);
                }
                c.fill_rect([
                    (i * 31 % (w - 128)) as f32,
                    (i * 23 % (h - 64)) as f32,
                    128.,
                    64.,
                ]);
                c.sync(&mut self.scene, self.host).unwrap();
            }
            4 => {
                self.scene
                    .apply(
                        (0..16)
                            .map(|j| {
                                Change::Visual(
                                    self.rows[(i as usize * 16 + j) % 512],
                                    Visual::Panel(Ink::Rgb(0x287795 + i % 256), 5.),
                                )
                            })
                            .collect(),
                    )
                    .unwrap();
            }
            _ => unreachable!(),
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let mut args = std::env::args().skip(1);
    let w = args.next().unwrap().parse().unwrap();
    let count = args.next().unwrap().parse::<usize>().unwrap();
    assert!(count >= 2);
    let adapter = args.next();
    #[cfg(feature = "gles")]
    let mut gpu = adapter.map(|id| AngleRenderer::new(Some(id.parse().unwrap())).unwrap());
    #[cfg(not(feature = "gles"))]
    assert!(adapter.is_none());
    let only = std::env::var("RUVIS_STRESS_CASE")
        .ok()
        .map(|v| v.parse::<u32>().unwrap());
    for case in 0..6 {
        if only.is_some_and(|v| v != case) {
            continue;
        }
        let mut state = Run::new(case, w);
        let mut times = Vec::new();
        #[allow(unused_mut)]
        let mut totals = [0usize; 3];
        #[allow(unused_mut)]
        let mut renderer = String::from("software");
        for i in 0..count + 4 {
            let t = std::time::Instant::now();
            state.update(i as u32);
            #[cfg(feature = "gles")]
            if let Some(g) = gpu.as_mut() {
                let st = g.render(&mut state.scene, false).unwrap();
                assert!(st.gpu_fallback.is_none() && st.gpu_readback_bytes == 0);
                if i == 0 {
                    renderer = st.gpu_renderer.unwrap();
                }
                if i >= 4 {
                    totals[0] += st.gpu_upload_bytes;
                    totals[1] += st.gpu_layer_bytes;
                    totals[2] = totals[2].max(st.gpu_atlas_bytes);
                }
            } else {
                state.scene.render().unwrap();
            }
            #[cfg(not(feature = "gles"))]
            state.scene.render().unwrap();
            if i >= 4 {
                times.push(t.elapsed().as_micros());
            }
        }
        #[cfg(feature = "gles")]
        if let Some(g) = gpu.as_mut() {
            g.render(&mut state.scene, true).unwrap();
        }
        if let Some(path) = std::env::var_os("RUVIS_STRESS_OUTPUT") {
            let bytes: Vec<u8> = state
                .scene
                .pixels()
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect();
            std::fs::write(
                std::path::Path::new(&path).join(format!("{case}.bgra")),
                bytes,
            )
            .unwrap();
        }
        let hash = state
            .scene
            .pixels()
            .iter()
            .fold(0u64, |s, &p| s.wrapping_mul(31).wrapping_add(p as u64));
        times.sort_unstable();
        println!(
            "case={case} width={w} frames={count} p50_us={} p95_us={} upload={} layer={} atlas={} hash={hash} renderer={renderer}",
            times[(count - 1) / 2],
            times[(count * 95).div_ceil(100) - 1],
            totals[0],
            totals[1],
            totals[2]
        );
    }
}
#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    thread_local! {static STATE:std::cell::RefCell<Option<Run>>=const{std::cell::RefCell::new(None)};}
    #[cfg(feature = "webgl2")]
    thread_local! {static GPU:std::cell::RefCell<Option<WebGlRenderer>>=const{std::cell::RefCell::new(None)};}
    #[unsafe(no_mangle)]
    pub extern "C" fn start(case: u32, w: u32) {
        STATE.set(Some(Run::new(case, w)));
        #[cfg(feature = "webgl2")]
        GPU.set(Some(WebGlRenderer::new().unwrap()));
    }
    #[cfg(feature = "webgl2")]
    #[unsafe(no_mangle)]
    pub extern "C" fn restored() {
        STATE.with_borrow_mut(|state| {
            GPU.with_borrow_mut(|gpu| {
                let renderer = gpu.as_mut().unwrap();
                renderer.context_restored().unwrap();
                renderer.render(&mut state.as_mut().unwrap().scene).unwrap();
            })
        });
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn frame(i: u32) -> usize {
        STATE.with_borrow_mut(|s| {
            let state = s.as_mut().unwrap();
            state.update(i);
            #[cfg(feature = "webgl2")]
            {
                GPU.with_borrow_mut(|g| {
                    g.as_mut()
                        .unwrap()
                        .render(&mut state.scene)
                        .unwrap()
                        .gpu_upload_bytes
                })
            }
            #[cfg(not(feature = "webgl2"))]
            {
                state.scene.render().unwrap();
                state.scene.pixels().as_ptr() as usize
            }
        })
    }
}
