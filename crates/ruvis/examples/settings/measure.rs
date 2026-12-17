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
