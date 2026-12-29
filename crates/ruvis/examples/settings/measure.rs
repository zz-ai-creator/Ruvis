use super::*;
use ruvis::ui::Input;
use std::{
    io::{self, Write},
    time::Instant,
};

fn summary(name: &str, values: &mut [Duration]) {
    values.sort_unstable();
    let us = |p: usize| values[(values.len() * p).div_ceil(100) - 1].as_secs_f64() * 1e6;
    println!(
        "{name} count={} median_us={:.2} p95_us={:.2} p99_us={:.2}",
        values.len(),
        us(50),
        us(95),
        us(99)
    );
}
pub(super) fn scroll() {
    let (mut s, model) = settings();
    model.activate(&mut s, model.pages[2].0);
    let (_, list, _) = model.history.unwrap();
    s.render().unwrap();
    let mut times = Vec::new();
    for i in 1..=320 {
        let start = Instant::now();
        s.scroll_to(list, 32. * i as f64).unwrap();
        let stats = s.render().unwrap();
        let elapsed = start.elapsed();
        assert!(stats.damage.is_some());
        if i > 20 {
            times.push(elapsed);
        }
    }
    println!(
        "history records={RECORDS} slots={}",
        s.virtual_rows(list).unwrap().1.len()
    );
    summary("scroll", &mut times);
}
pub(super) fn window(start: Instant, empty: bool) {
    let (scene, model) = if empty {
        (Scene::new(880, 566, 1.).unwrap(), None)
    } else {
        let (s, m) = settings();
        (s, Some(m))
    };
    let idle_ms = std::env::args().nth(2).map_or(3500, |s| {
        s.parse::<u64>().expect("idle duration in milliseconds")
    });
    let mut proxy = None;
    let mut idle_frames = 0;
    let mut frames = Vec::new();
    let mut latency = Vec::new();
    let mut warmup = 20;
    let mut complete = false;
    desktop::run_interactive(
        "Ruvis measurements",
        scene,
        |s, h| {
            if let Some(m) = &model {
                m.activate(s, h);
            }
        },
        |s, stats, w| {
            if proxy.is_none() {
                let startup = start.elapsed();
                proxy = Some(w.clone());
                let [_, _, width, height] = s.bounds(s.root()).unwrap().unwrap().edges();
                println!(
                    "ready startup_us={} width={width} height={height}",
                    startup.as_micros()
                );
                io::stdout().flush().unwrap();
                let sender = w.clone();
                let target = model.as_ref().map(|m| m.switches[0]);
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(idle_ms));
                    if let Some(h) = target {
                        sender.input(Input::Click(h));
                    } else {
                        sender.close();
                        return;
                    }
                    thread::sleep(Duration::from_secs(15));
                    sender.close();
                });
            } else if let Some(t) = stats.queued_latency {
                assert!(stats.damage.is_some());
                if warmup > 0 {
                    warmup -= 1;
                } else {
                    latency.push(t);
                    frames.push(stats.present_time.unwrap());
                }
                if frames.len() == 200 {
                    complete = true;
                    w.close();
                } else {
                    w.input(Input::Click(model.as_ref().unwrap().switches[0]));
                }
            } else if warmup == 20 {
                idle_frames += 1;
            }
        },
    )
    .unwrap();
    assert!(proxy.is_some());
    println!("idle extra_presents={idle_frames}");
    if !empty {
        assert!(complete, "Timed out waiting for the input sequence");
        summary("frame", &mut frames);
        summary("input", &mut latency);
    }
    let w = proxy.unwrap();
    assert!(!w.update(Vec::new), "Closed host accepted an update");
    println!("shutdown rejected=true");
}

#[cfg(all(windows, feature = "skia-gpu"))]
pub(super) fn application(start: Instant) {
    let mode = std::env::args().nth(2).unwrap();
    let gpu = mode != "software";
    let verify = std::env::args().nth(4);
    let adapter = Some(std::env::args().nth(3).unwrap().parse().unwrap());
    let early = (mode == "early").then(|| desktop::SkiaGpuStartup::begin(adapter, false));
    let (mut scene, model) = settings();
    let setup = start.elapsed();
    let list = model.history.unwrap().1;
    let page = model.pages[2].0;
    scene.set_render_timing(true);
    scene.prefer_skia_gpu(gpu);
    scene.set_skia_gpu_readback(gpu && verify.is_some());
    if !gpu && verify.is_some() {
        scene.set_direct_present(false);
    }
    scene.set_skia_gpu_adapter(adapter);
    scene.set_progressive_start(mode == "progressive");
    scene.set_immediate_present(mode == "immediate");
    let mut clicked = false;
    let mut ready = false;
    let mut sent = 0;
    let mut previous = 0.;
    let mut finished = false;
    let mut clicks = 0;
    let mut first = true;
    desktop::SkiaGpuStartup::run_interactive(
        early.unwrap_or_default(),
        "Ruvis Settings performance",
        scene,
        |s, h| {
            clicks += 1;
            model.activate(s, h);
        },
        |s, st, w| {
            let elapsed = start.elapsed().as_micros();
            assert!(st.gpu_fallback.is_none(), "{:?}", st.gpu_fallback);
            assert_eq!(
                st.gpu_readback_bytes > 0,
                gpu && !st.provisional && verify.is_some()
            );
            if first {
                println!(
                    "first {elapsed} {} {} {} {} {} {} {}",
                    setup.as_micros(),
                    u8::from(st.provisional),
                    st.font_wait.as_micros(),
                    st.layout_time.as_micros(),
                    st.paint_time.as_micros(),
                    st.swap_time.as_micros(),
                    s.pixel_bytes()
                );
                first = false;
            }
            if !clicked {
                clicked = true;
                assert!(w.input(Input::Click(page)));
            }
            if st.provisional {
                assert!(st.gpu_renderer.is_none());
                return;
            }
            if !ready {
                assert_eq!(gpu, st.gpu_renderer.is_some());
                println!(
                    "ready {elapsed} {} {} {:?}",
                    st.program_hits, st.program_links, st.gpu_renderer
                );
                if gpu {
                    assert!(
                        st.gpu_renderer
                            .as_deref()
                            .is_some_and(|name| name.contains("Vulkan"))
                            && st.gpu_fallback.is_none()
                    );
                }
                ready = true;
            }
            let Some((offset, max)) = s.scroll_range(list) else {
                return;
            };
            if max <= 0. || finished || s.bounds(list).unwrap().is_none() {
                return;
            }
            if sent > 0 {
                if offset == previous {
                    return;
                }
                assert!(offset > previous);
                previous = offset;
                println!(
                    "sample {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    st.queued_latency.unwrap().as_micros(),
                    st.present_time.unwrap().as_micros(),
                    st.layout_time.as_micros(),
                    st.paint_time.as_micros(),
                    st.swap_time.as_micros(),
                    st.layout_passes,
                    st.measurements,
                    st.gpu_atlas_bytes,
                    st.gpu_upload_bytes,
                    st.queue_time.unwrap().as_micros(),
                    st.vk_present_time.as_micros(),
                    st.device_ns.map_or(-1, i64::from),
                    st.rasterized,
                    st.gpu_resident_bytes
                );
            }
            if sent == 120 {
                finished = true;
                if let Some(path) = &verify {
                    assert!(s.pixels().windows(2).any(|w| w[0] != w[1]));
                    std::fs::write(
                        path,
                        s.pixels()
                            .iter()
                            .flat_map(|v| v.to_le_bytes())
                            .collect::<Vec<_>>(),
                    )
                    .unwrap();
                }
                println!("end {offset} {}", s.virtual_rows(list).unwrap().1.len());
                assert!(w.close());
            } else {
                let [l, t, r, b] = s.bounds(list).unwrap().unwrap().edges();
                assert!(w.wheel(
                    [(l + r) / 2, (t + b) / 2],
                    [0., 32. * f64::from(s.scale_factor())]
                ));
                sent += 1;
            }
        },
    )
    .unwrap();
    assert!(finished && clicks == 1 && ready);
}
