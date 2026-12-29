//! One acknowledged update per real window presentation.
use super::*;
use std::cell::Cell;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

pub fn run() {
    let args: Vec<_> = std::env::args().skip(2).collect();
    let adapter = match args.as_slice() {
        [mode] if mode == "software" => None,
        [mode, luid, name] if mode == "skia_gpu" && !name.is_empty() => {
            Some((luid.parse::<u64>().unwrap(), name))
        }
        _ => panic!("expected software or skia_gpu <decimal LUID> <renderer substring>"),
    };
    let start = Instant::now();
    let (mut scene, field, list, rows) = create("base");
    scene.prefer_skia_gpu(adapter.is_some());
    scene.set_skia_gpu_adapter(adapter.map(|x| x.0));
    scene.set_skia_gpu_readback(false);
    let pending = Arc::new(AtomicUsize::new(0));
    let received = pending.clone();
    let applied = std::rc::Rc::new(Cell::new(0));
    let ready = applied.clone();
    let mut step = 0;
    let mut sent = start;
    let mut previous = None;
    let mut samples = Vec::with_capacity(369);
    let mut renderer = None;
    let mut extra = 0;
    ruvis::desktop::run_with_frame_at_scale(
        "Ruvis desktop baseline",
        scene,
        1.,
        |_, _| {},
        move |s| {
            let i = received.swap(0, Ordering::Acquire);
            match i {
                0 => return,
                1..=166 => assert!(s.wheel(400, 300, if i <= 83 { 32. } else { -32. })),
                168..=267 => {
                    s.edit(Edit::Commit("a".into()));
                }
                268..=367 => update(s, &rows, i - 267),
                368 => {
                    s.edit(Edit::Commit("x".into()));
                }
                _ => unreachable!(),
            }
            ready.set(i);
        },
        |s, stats, wake| {
            let now = Instant::now();
            assert_eq!(s.physical_size(), [800, 600]);
            assert_eq!(s.logical_size(), [800., 600.]);
            assert_eq!(stats.gpu_fallback, None);
            let actual = stats.gpu_renderer.as_deref().unwrap_or("software");
            if let Some((_, name)) = adapter {
                assert!(
                    actual.contains("Vulkan")
                        && actual.contains(name)
                        && !["WARP", "Basic Render", "SwiftShader"]
                            .iter()
                            .any(|x| actual.contains(x)),
                    "unexpected renderer: {actual}"
                );
            } else {
                assert_eq!(actual, "software");
            }
            assert_eq!(renderer.get_or_insert_with(|| actual.to_owned()), actual);
            if step > 368 {
                return;
            }
            if (step == 167 && stats.queued_latency.is_none())
                || (step != 167 && applied.get() != step)
            {
                extra += 1;
                return;
            }
            let phase = match step {
                0 => "first",
                1..=166 => {
                    let expected = if step <= 83 {
                        (step * 32).min(2632)
                    } else {
                        2632usize.saturating_sub((step - 83) * 32)
                    };
                    assert_eq!(s.scroll_range(list).unwrap(), (expected as f64, 2632.));
                    "scroll"
                }
                167 => "focus",
                168..=267 => {
                    assert_eq!(s.accessible_value(field).unwrap().len(), step - 167);
                    "edit"
                }
                268..=367 => "batch100",
                _ => {
                    assert_eq!(s.accessible_value(field).unwrap().len(), 101);
                    "recovery"
                }
            };
            samples.push((
                phase,
                now - sent,
                stats.present_time.unwrap(),
                previous.replace(now).map(|t| now - t),
                stats.queued_latency,
            ));
            step += 1;
            if step == 369 {
                assert!(wake.close());
                return;
            }
            if step == 368 {
                let t = Instant::now();
                std::thread::sleep(Duration::from_millis(100));
                eprintln!("blocked_us={}", t.elapsed().as_micros());
            }
            sent = Instant::now();
            if step == 167 {
                assert!(wake.input(Input::Focus(field)));
            } else {
                let next = step;
                let signal = pending.clone();
                assert!(wake.update(move || {
                    signal.store(next, Ordering::Release);
                    Vec::new()
                }));
            }
        },
    )
    .unwrap();
    assert_eq!(samples.len(), 369);
    eprintln!(
        "renderer={} adapter={adapter:?} extra={extra} size=800x600 scale=1",
        renderer.unwrap()
    );
    println!("step,phase,callback_us,present_us,interval_us,queued_us");
    for (i, (phase, total, present, interval, queued)) in samples.into_iter().enumerate() {
        println!(
            "{i},{phase},{:.3},{:.3},{},{}",
            total.as_secs_f64() * 1e6,
            present.as_secs_f64() * 1e6,
            interval
                .map(|v| format!("{:.3}", v.as_secs_f64() * 1e6))
                .unwrap_or_default(),
            queued
                .map(|v| format!("{:.3}", v.as_secs_f64() * 1e6))
                .unwrap_or_default()
        );
    }
}
