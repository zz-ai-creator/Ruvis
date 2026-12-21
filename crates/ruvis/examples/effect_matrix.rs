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
pub fn fixture() -> (Scene, Handle) {
    let mut s = Scene::new(192, 128, 1.).unwrap();
    let root = s.root();
    add(&mut s, panel(0x1144aa), root, [0., 0., 96., 128.]);
    let h = add(&mut s, Visual::Empty, root, [32., 32., 128., 64.]);
    s.set_precise_layers(
        h,
        Some(PreciseLayers {
            backgrounds: vec![PreciseFill {
                field: Field::Conic {
                    center: [0.5; 2],
                    turns: 0.,
                },
                stops: vec![(0., [1., 0., 0., 0.5]), (1., [0., 1., 0., 1.])],
                repeat: false,
            }],
            mask: None,
        }),
    )
    .unwrap();
    s.set_inset_shadow_layers(
        h,
        &[Shadow {
            x: 2.,
            y: -1.,
            spread: 2.,
            blur: 4.,
            color: Ink::Rgb(0),
        }],
    )
    .unwrap();
    s.set_outer_outline(h, Some((2., Ink::Rgb(0)))).unwrap();
    s.set_outline_pattern(h, OutlinePattern::Dashed).unwrap();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            backdrop_blur: 2.,
            filters: vec![
                Effect::GaussianBlur(0.6),
                Effect::Shadow([4., 2.], 3., Ink::Rgb(0)),
            ],
            ..Default::default()
        }),
    )
    .unwrap();
    let child = add(&mut s, panel(0x555555), h, [8., 8., 20., 20.]);
    (s, child)
}
pub fn step(s: &mut Scene, h: Handle, i: u32) {
    s.set_opacity(h, (i % 10) as f32 / 10.).unwrap()
}
#[cfg(any(
    all(windows, feature = "gles"),
    all(target_arch = "wasm32", feature = "webgl2")
))]
fn native_fixture() -> (Scene, Handle) {
    let (mut s, h) = fixture();
    let layer = s.node_parent(h).unwrap();
    s.set_outer_outline(layer, None).unwrap();
    s.set_gpu_effects(true);
    (s, h)
}
#[cfg(all(windows, feature = "gles"))]
fn bench(luid: u64) {
    let mut gpu = AngleRenderer::new(Some(luid)).unwrap();
    let (mut cpu, a) = native_fixture();
    let (mut scene, b) = native_fixture();
    let mut total = 0;
    for i in 0..52 {
        step(&mut cpu, a, i);
        step(&mut scene, b, i);
        let now = std::time::Instant::now();
        cpu.render().unwrap();
        let sw = now.elapsed().as_nanos();
        let now = std::time::Instant::now();
        let stats = gpu.render(&mut scene, i < 12).unwrap();
        let ns = now.elapsed().as_nanos();
        gpu.finish().unwrap();
        let completed = now.elapsed().as_nanos();
        assert_eq!(stats.gpu_upload_bytes, 0);
        if i == 0 {
            println!("{:?}", stats.gpu_renderer);
        }
        assert!(
            stats.gpu_effect_passes > 0
                && stats.gpu_effect_fallback_pixels == 0
                && stats.gpu_fallback.is_none()
        );
        let mut diff = 0;
        let mut peak = 0;
        if i < 12 {
            for (&x, &y) in cpu.pixels().iter().zip(scene.pixels()) {
                if x != y {
                    diff += 1;
                    for (a, b) in x.to_be_bytes().into_iter().zip(y.to_be_bytes()) {
                        peak = peak.max(a.abs_diff(b));
                    }
                }
            }
            total += diff;
        } else {
            assert_eq!(stats.gpu_readback_bytes, 0);
        }
        println!(
            "{i} {sw} {ns} {} {} {} {diff} {peak} {completed}",
            stats.gpu_upload_bytes, stats.gpu_readback_bytes, stats.gpu_effect_passes
        );
    }
    assert_eq!(total, 0);
}
#[cfg(all(target_arch = "wasm32", feature = "webgl2"))]
mod web {
    use super::*;
    thread_local! {static STATE:std::cell::RefCell<(Scene,Handle,WebGlRenderer)>=std::cell::RefCell::new({let (s,h)=fixture();(s,h,WebGlRenderer::new().unwrap())});}
    #[unsafe(no_mangle)]
    pub extern "C" fn native_frame(i: u32, gpu: bool, transparent: bool) -> usize {
        thread_local! {static FX:std::cell::RefCell<(Scene,Handle,WebGlRenderer)>=std::cell::RefCell::new({let (s,h)=native_fixture();(s,h,WebGlRenderer::new().unwrap())});}
        FX.with_borrow_mut(|(s, h, g)| {
            step(s, *h, i);
            if gpu {
                if i == 0 {
                    g.set_transparent(transparent);
                }
                let stats = g.render(s).unwrap();
                assert!(stats.gpu_effect_passes > 0 && stats.gpu_effect_fallback_pixels == 0);
                stats.gpu_upload_bytes
            } else {
                s.render().unwrap();
                s.pixels().as_ptr() as usize
            }
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn blur_reference() -> *const u32 {
        fn reference() -> Scene {
            let mut s = Scene::new(400, 160, 1.).unwrap();
            let root = s.root();
            for i in 0..3 {
                let h = add(
                    &mut s,
                    panel(0xffffff),
                    root,
                    [104. * i as f32, 0., 96., 96.],
                );
                add(&mut s, panel(0), h, [0., 0., 48., 96.]);
                let g = add(&mut s, Visual::Empty, h, [0., 0., 96., 96.]);
                if i == 0 {
                    s.set_layer_style(
                        h,
                        Some(LayerStyle {
                            filters: vec![Effect::GaussianBlur(4.)],
                            ..Default::default()
                        }),
                    )
                    .unwrap();
                }
                if i == 1 {
                    s.set_layer_style(
                        g,
                        Some(LayerStyle {
                            backdrop_blur: 4.,
                            ..Default::default()
                        }),
                    )
                    .unwrap();
                }
            }
            s.render().unwrap();
            s
        }
        thread_local! {static REFERENCE:Scene=reference();}
        REFERENCE.with(|s| s.pixels().as_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn effect_frame(i: u32, gpu: bool) -> usize {
        STATE.with_borrow_mut(|(s, h, g)| {
            step(s, *h, i);
            if gpu {
                g.render(s).unwrap().gpu_upload_bytes
            } else {
                s.render().unwrap();
                s.pixels().as_ptr() as usize
            }
        })
    }
}
#[allow(dead_code)]
fn main() {
    #[cfg(all(windows, feature = "gles"))]
    if let Some(luid) = std::env::args().nth(1) {
        return bench(luid.parse().unwrap());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (mut s, h) = fixture();
        #[cfg(all(windows, feature = "gles"))]
        let (mut gpu, (mut other, k)) = (AngleRenderer::new(None).unwrap(), fixture());
        for i in 0..12 {
            step(&mut s, h, i);
            let start = std::time::Instant::now();
            s.render().unwrap();
            println!("{i} cpu_us={}", start.elapsed().as_micros());
            #[cfg(all(windows, feature = "gles"))]
            {
                step(&mut other, k, i);
                let cpu = s.pixels();
                let start = std::time::Instant::now();
                let stats = gpu.render(&mut other, true).unwrap();
                println!(
                    "angle_readback_us={} uploaded={}",
                    start.elapsed().as_micros(),
                    stats.gpu_upload_bytes
                );
                assert_eq!(
                    other
                        .pixels()
                        .iter()
                        .zip(cpu)
                        .filter(|(a, b)| a != b)
                        .count(),
                    0
                );
            }
        }
    }
}
