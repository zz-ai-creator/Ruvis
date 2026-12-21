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
    if std::env::args().any(|v| v == "--prewarm") {
        let now = std::time::Instant::now();
        let task = AngleRenderer::prewarm(Some(luid));
        eprintln!(
            "warm={:?} us={}",
            task.join().unwrap().unwrap(),
            now.elapsed().as_micros()
        );
    }
    let lease = std::env::args().any(|v| v == "--prepare-device").then(|| {
        let start = std::time::Instant::now();
        let (prepared, counts) = AngleRenderer::prepare_device(Some(luid))
            .join()
            .unwrap()
            .unwrap();
        let lease = prepared.attach();
        eprintln!(
            "device={counts:?} prepare_us={}",
            start.elapsed().as_micros()
        );
        lease
    });
    let start = std::time::Instant::now();
    let mut gpu = AngleRenderer::new(Some(luid)).unwrap();
    eprintln!("init_us={}", start.elapsed().as_micros());
    drop(lease);
    if std::env::args().any(|v| v == "--startup") {
        let (mut scene, b) = native_fixture();
        step(&mut scene, b, 0);
        let now = std::time::Instant::now();
        let st = gpu.render(&mut scene, false).unwrap();
        let submit = now.elapsed().as_micros();
        gpu.finish().unwrap();
        assert_eq!(
            (
                st.gpu_upload_bytes,
                st.gpu_readback_bytes,
                st.gpu_effect_fallback_pixels
            ),
            (0, 0, 0)
        );
        assert!(st.gpu_effect_passes > 0);
        eprintln!(
            "submit_us={submit} first_us={} initial={:?}",
            now.elapsed().as_micros(),
            gpu.program_counts()
        );
        let transfer = std::time::Instant::now();
        gpu.request_readback().unwrap();
        while gpu.poll_readback().unwrap().is_none() {
            assert!(transfer.elapsed().as_secs() < 10);
            std::thread::yield_now();
        }
        eprintln!("transfer_us={}", transfer.elapsed().as_micros());
        // Start the independent 52-frame run with a cold intermediate cache.
        gpu.trim_effects().unwrap();
    }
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
        assert!(stats.gpu_scratch_bytes > 0);
        if i == 0 {
            eprintln!("scratch={}", stats.gpu_scratch_bytes);
        }
        assert_eq!(stats.gpu_effect_hits, usize::from(i != 0));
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
    let expected = cpu.pixels().to_vec();
    let frame = gpu.render(&mut scene, false).unwrap();
    assert_eq!((frame.gpu_batches, frame.gpu_effect_passes), (0, 0));
    gpu.trim_effects().unwrap();
    assert_eq!(gpu.effect_bytes(), 0);
    for i in 52..54 {
        if i == 53 {
            gpu.recreate(Some(luid)).unwrap();
        }
        step(&mut scene, b, i);
        step(&mut cpu, a, i);
        cpu.render().unwrap();
        let st = gpu.render(&mut scene, true).unwrap();
        assert_eq!(st.gpu_effect_hits, 0);
        assert_eq!(scene.pixels(), cpu.pixels());
        assert_ne!(scene.pixels(), expected);
    }
    let budget = scene.gpu_budget();
    scene
        .set_gpu_budget(GpuBudget {
            isolation_bytes: 1024,
            ..budget
        })
        .unwrap();
    assert!(gpu.render(&mut scene, false).is_err());
    assert_eq!(gpu.effect_bytes(), 0);
    scene.set_gpu_budget(budget).unwrap();
    gpu.render(&mut scene, true).unwrap();
    assert_eq!(scene.pixels(), cpu.pixels());
    let layer = scene.node_parent(b).unwrap();
    scene
        .set_layer_style(
            layer,
            Some(LayerStyle {
                filters: vec![Effect::GaussianBlur(36.)],
                ..Default::default()
            }),
        )
        .unwrap();
    let mut base: Vec<u32> = vec![];
    for fast in [false, true] {
        scene.set_multiscale_blur(fast);
        let mut samples = vec![];
        for i in 0..11 {
            step(&mut scene, b, i);
            let now = std::time::Instant::now();
            let st = gpu.render(&mut scene, i == 0).unwrap();
            gpu.finish().unwrap();
            assert_eq!(st.gpu_blur_levels > 0, fast);
            assert_eq!(st.gpu_effect_fallback_pixels, 0);
            if i > 0 {
                samples.push(now.elapsed().as_micros());
                continue;
            }
            if fast {
                let mut peak = 0;
                for (x, y) in base.iter().zip(scene.pixels()) {
                    for k in [0, 8, 16] {
                        peak = peak.max(((*x >> k) & 255u32).abs_diff((*y >> k) & 255u32));
                    }
                }
                eprintln!("approx_peak={peak}");
            } else {
                base = scene.pixels().to_vec();
            }
        }
        samples.sort();
        eprintln!(
            "pyramid={fast} median_us={}",
            (samples[4] + samples[5]) as f64 / 2.
        );
    }
    eprintln!("programs={:?}", gpu.program_counts());
    assert_eq!(total, 0);
}
#[cfg(all(target_arch = "wasm32", feature = "webgl2"))]
mod web {
    use super::*;
    thread_local! {static STATE:std::cell::RefCell<(Scene,Handle,WebGlRenderer)>=std::cell::RefCell::new({let (s,h)=fixture();(s,h,WebGlRenderer::new().unwrap())});}
    thread_local! {static FX:std::cell::RefCell<(Scene,Handle,WebGlRenderer)>=std::cell::RefCell::new({let (s,h)=native_fixture();(s,h,WebGlRenderer::new().unwrap())});}
    #[unsafe(no_mangle)]
    pub extern "C" fn rebuild() {
        FX.with_borrow_mut(|(_, _, g)| g.context_restored().unwrap());
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn native_frame(i: u32, gpu: bool, transparent: bool) -> usize {
        FX.with_borrow_mut(|(s, h, g)| {
            step(s, *h, i);
            if gpu {
                if i == 0 {
                    g.set_transparent(transparent);
                }
                let stats = g.render(s).unwrap();
                assert_eq!(stats.gpu_effect_hits, usize::from(i > 0));
                assert!(stats.gpu_effect_passes > 0 && stats.gpu_effect_fallback_pixels == 0);
                stats.gpu_upload_bytes
            } else {
                s.render().unwrap();
                s.pixels().as_ptr() as usize
            }
        })
    }
    // Independent CPU and WebGL instances. Keep this fixture outside timed frames.
    #[unsafe(no_mangle)]
    pub extern "C" fn mask_reference(index: usize, gpu: bool) -> usize {
        FX.with_borrow_mut(|(s, _, g)| {
            *s = Scene::new(192, 128, 1.).unwrap();
            let root = s.root();
            add(s, panel(0xffffff), root, [0., 0., 192., 128.]);
            if index >= 4 {
                let h = add(s, panel(0xff0000), root, [8., 8., 48., 48.]);
                s.set_outer_outline(h, Some((2., Ink::Rgb(0)))).unwrap();
                s.set_outline_pattern(
                    h,
                    if index == 4 {
                        OutlinePattern::Dotted
                    } else {
                        OutlinePattern::Dashed
                    },
                )
                .unwrap();
                s.set_gpu_effects(true);
                let st = g.render(s).unwrap();
                assert!(st.gpu_effect_passes > 0 && st.gpu_effect_fallback_pixels == 0);
                return st.gpu_upload_bytes;
            }
            let h = add(s, panel(0xff0000), root, [0., 0., 96., 96.]);
            let step = |end| PreciseFill {
                field: Field::Linear {
                    start: [0., 0.],
                    end,
                },
                stops: vec![(0., [1.; 4]), (0.5, [1.; 4]), (0.5, [0.; 4]), (1., [0.; 4])],
                repeat: false,
            };
            use MaskComposite::*;
            s.set_mask_stack(
                h,
                &[
                    (Add, step([1., 0.])),
                    ([Add, Subtract, Intersect, Exclude][index], step([0., 1.])),
                ],
            )
            .unwrap();
            let bg = add(s, Visual::Empty, root, [96., 0., 96., 96.]);
            let mut gradient = step([1., 0.]);
            gradient.stops[2].1 = [0., 0., 1., 1.];
            gradient.stops[3].1 = [0., 0., 1., 1.];
            s.set_precise_layers(
                bg,
                Some(PreciseLayers {
                    backgrounds: vec![gradient],
                    mask: None,
                }),
            )
            .unwrap();
            let line = add(s, panel(0xff0000), root, [0., 96., 192., 32.]);
            s.set_inset_shadow_layers(
                line,
                &[Shadow {
                    x: 4.,
                    spread: 2.,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
            s.set_layer_style(
                line,
                Some(LayerStyle {
                    filters: vec![
                        Effect::ComponentTransfer([-1., -1., -1., 1.], [1., 1., 1., 0.]),
                        Effect::ComponentTransfer([1., 0., 1., 1.], [0., 0., 0., 0.]),
                    ],
                    ..Default::default()
                }),
            )
            .unwrap();
            s.set_gpu_effects(true);
            if gpu {
                let st = g.render(s).unwrap();
                assert!(
                    st.gpu_effect_passes > 0
                        && st.gpu_effect_fallback_pixels == 0
                        && st.gpu_fallback.is_none()
                );
                st.gpu_upload_bytes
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
#[cfg(all(windows, feature = "gles"))]
fn window_bench(start: std::time::Instant, luid: u64) {
    use ruvis::desktop::{self, WindowSpec};
    let flag = |key: &str| std::env::args().any(|a| a == key);
    let verify = flag("--verify-frame");
    let sync = flag("--sync");
    let software = flag("--software");
    let multi = flag("--multi");
    let basic = flag("--basic");
    let missing = flag("--expect-missing-angle");
    let make = |index: usize| {
        let (mut scene, h) = native_fixture();
        step(&mut scene, h, 5);
        if basic {
            scene = Scene::new(192, 128, 1.).unwrap();
            let root = scene.root();
            add(&mut scene, panel(0x1144aa), root, [0., 0., 96., 128.]);
        }
        let hardware = !software && index != 1;
        scene.prefer_angle(hardware);
        scene.set_angle_adapter(Some(luid));
        scene.set_angle_prewarm(!sync);
        scene.set_angle_readback(verify && hardware);
        let mut spec = WindowSpec::new(format!("Ruvis first presentation {index}"), scene);
        let mut first = true;
        spec.presented = Box::new(move |scene, stats, wake| {
            if !std::mem::take(&mut first) {
                return;
            }
            let elapsed = start.elapsed().as_micros();
            assert_eq!(stats.gpu_renderer.is_some(), hardware && !missing);
            assert_eq!(
                stats.gpu_fallback.is_some(),
                missing,
                "{:?}",
                stats.gpu_fallback
            );
            if missing {
                assert!(stats.gpu_fallback.as_ref().unwrap().contains("Cannot load"));
            }
            if hardware && !missing {
                assert_eq!(stats.gpu_effect_passes > 0, !basic);
                assert_eq!(stats.gpu_readback_bytes > 0, verify);
                assert_eq!(stats.gpu_effect_fallback_pixels, 0);
            }
            if verify {
                let [w, h] = scene.physical_size();
                assert_eq!(scene.pixels().len(), (w * h) as usize);
                assert!(scene.pixels().windows(2).any(|w| w[0] != w[1]));
                let bytes: Vec<_> = scene
                    .pixels()
                    .iter()
                    .flat_map(|c| c.to_le_bytes())
                    .collect();
                std::fs::write(format!("first-{index}.rgba"), bytes).unwrap();
            }
            println!(
                "window={index} first_us={elapsed} size={:?} renderer={:?}",
                scene.physical_size(),
                stats.gpu_renderer
            );
            assert!(wake.close());
        });
        spec
    };
    if multi {
        desktop::run_windows((0..3).map(make).collect()).unwrap();
    } else {
        let spec = make(0);
        desktop::run(&spec.title, spec.scene, spec.presented).unwrap();
    }
}
#[cfg(all(windows, feature = "gles"))]
fn lifetime(luid: u64) {
    use ruvis::desktop::{self, CloseDecision, DesktopEvent, Wake, WindowSpec};
    use std::time::{Duration, Instant};
    fn child(luid: u64, retention: u64, delay: u32, index: usize, start: Instant) -> WindowSpec {
        let (mut s, h) = native_fixture();
        step(&mut s, h, 5);
        s.prefer_angle(true);
        let progressive = std::env::args().any(|arg| arg == "--progressive");
        s.set_progressive_start(progressive);
        s.set_angle_start_delay(delay);
        s.set_angle_retention(Duration::from_millis(retention));
        s.set_angle_adapter(Some(luid));
        let mut spec = WindowSpec::new("Ruvis lifecycle", s);
        let mut count = 0;
        let mut done = false;
        spec.presented = Box::new(move |_, st, wake| {
            if done {
                return;
            }
            assert!(st.gpu_fallback.is_none(), "{:?}", st.gpu_fallback);
            assert_eq!(st.gpu_readback_bytes, 0);
            if count < delay {
                assert!(st.provisional && st.gpu_renderer.is_none());
                println!("software {index} {}", start.elapsed().as_micros());
                count += 1;
                assert!(wake.request_redraw());
                return;
            }
            if progressive && st.provisional {
                assert!(st.gpu_renderer.is_none());
                println!("provisional {index} {}", start.elapsed().as_micros());
                return;
            }
            assert!(!st.provisional && st.gpu_effect_passes > 0);
            println!(
                "hardware {index} {} {} {} {}",
                start.elapsed().as_micros(),
                st.program_hits,
                st.program_links,
                st.gpu_renderer.as_ref().unwrap()
            );
            println!(
                "lifecycle {index} {} {} {} {} {} {}",
                st.gpu_open_time.as_micros(),
                st.gpu_display_reused,
                st.program_memory_hits,
                st.gpu_retries,
                st.swap_time.as_micros(),
                st.gpu_resident_bytes
            );
            done = true;
            assert!(wake.close());
        });
        spec
    }
    let arg = |n| std::env::args().nth(n).unwrap().parse::<u64>().unwrap();
    let (retention, gap, delay) = (arg(3), arg(4), arg(5) as u32);
    let mut main = WindowSpec::new("Ruvis controller", Scene::new(100, 80, 1.).unwrap());
    let parent = std::rc::Rc::new(std::cell::OnceCell::<Wake>::new());
    let handle = parent.clone();
    main.presented = Box::new(move |_, _, wake| {
        if handle.set(wake.clone()).is_ok() {
            let start = Instant::now();
            assert!(wake.open_window(true, false, move || child(luid, retention, delay, 1, start)));
        }
    });
    desktop::run_windows_with_events(vec![main], move |wake, event| {
        if event == DesktopEvent::Closed {
            match wake.window_index().unwrap() {
                1 => {
                    let controller = parent.get().unwrap().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(gap));
                        let start = Instant::now();
                        assert!(
                            controller
                                .open_window(true, false, move || child(luid, 0, delay, 2, start))
                        );
                    });
                }
                2 => assert!(parent.get().unwrap().close()),
                _ => {}
            }
        }
        CloseDecision::Allow
    })
    .unwrap();
}
#[allow(dead_code)]
fn main() {
    #[cfg(all(windows, feature = "gles"))]
    let start = std::time::Instant::now();
    #[cfg(all(windows, feature = "gles"))]
    if let Some(luid) = std::env::args().nth(1) {
        if std::env::args().nth(2).as_deref() == Some("--lifetime") {
            return lifetime(luid.parse().unwrap());
        }
        if std::env::args().any(|a| a == "--window") {
            return window_bench(start, luid.parse().unwrap());
        }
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
