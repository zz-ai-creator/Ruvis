//! A million rows, frozen headers, drag selection and resizable tracks.
#[path = "grid/locales.rs"]
mod locales;

use ruvis::{
    desktop,
    ui::{taffy::prelude::*, *},
};
use std::{cell::Cell, rc::Rc, time::Instant};

fn main() {
    let arg = |key: &str| std::env::args().any(|v| v == key);
    let bench = arg("--bench");
    let gpu = arg("--skia-gpu");
    let (w, h) = if bench { (1920, 1080) } else { (960, 640) };
    if let Err(error) = prepare_text_data() {
        eprintln!(
            "Cannot start Grid ({error:?}). Place the matching icudtl.dat beside the executable."
        );
        std::process::exit(1);
    }
    let requested = std::env::args().find_map(|v| v.strip_prefix("--lang=").map(str::to_owned));
    let [title, records, column, row] =
        locales::labels(requested.as_deref()).unwrap_or_else(|err| {
            eprintln!("Cannot load Grid language pack: {err}");
            std::process::exit(1);
        });
    let mut s = Scene::new(w, h, 1.).unwrap();
    s.set_render_timing(bench);
    #[cfg(all(
        feature = "skia-gpu",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    if gpu {
        s.prefer_skia_gpu(true);
        if let Some(id) =
            std::env::args().find_map(|v| v.strip_prefix("--luid=").map(str::to_owned))
        {
            s.set_skia_gpu_adapter(Some(id.parse().unwrap()));
        }
    }
    let viewport = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut grid = VirtualGrid::new(1_000_000, 100, 32., 120.).unwrap();
    grid.frozen = [1, 1];
    grid.scrollbars = !bench;
    grid.headers = [1, 1];
    let revision = Rc::new(Cell::new(0usize));
    let data = revision.clone();
    s.virtual_grid(viewport, &records, grid, move |[r, c]| {
        if r == 0 {
            column.replace("{n}", &c.to_string())
        } else if c == 0 {
            row.replace("{n}", &r.to_string())
        } else {
            let n = data.get();
            let value = if n > 0 && (n >= 216 || (r == 136 && c == 10)) {
                n
            } else {
                0
            };
            format!("{}", r * 100 + c + value)
        }
    })
    .unwrap();
    if let Some(path) =
        std::env::args().find_map(|v| v.strip_prefix("--snapshot=").map(str::to_owned))
    {
        s.render().unwrap();
        s.scroll_xy(viewport, 175., 6_400_011.).unwrap();
        s.select_grid(
            viewport,
            Some(GridRange {
                start: [200003, 4],
                end: [200007, 7],
            }),
        )
        .unwrap();
        if gpu {
            #[cfg(all(
                feature = "skia-gpu",
                any(windows, target_os = "linux", target_os = "macos")
            ))]
            {
                let frame = s.render_skia_gpu().unwrap();
                println!("{:?}", frame.gpu_renderer);
            }
            #[cfg(not(all(
                feature = "skia-gpu",
                any(windows, target_os = "linux", target_os = "macos")
            )))]
            panic!("Enable desktop Skia GPU");
        } else {
            s.render().unwrap();
        }
        s.save(path).unwrap();
        return;
    }
    if !bench {
        desktop::run(&title, s, move |_, _, _| {}).unwrap();
        return;
    }
    let end = 336;
    let index = Rc::new(Cell::new(0usize));
    let frame = index.clone();
    let completed = index.clone();
    let mut last = Instant::now();
    let mut timings = Vec::with_capacity(end);
    desktop::run_with_frame_at_scale(
        "Grid throughput",
        s,
        1.,
        |_, _| {},
        move |s| {
            let i = frame.get();
            if (1..=135).contains(&i) {
                assert!(
                    s.scroll_xy(viewport, (i * 8) as f64, (i * 32) as f64)
                        .unwrap()
                );
            } else if (136..end).contains(&i) {
                revision.set(i);
                let single = i < 216;
                let region = if single {
                    GridRange {
                        start: [136, 10],
                        end: [137, 11],
                    }
                } else {
                    GridRange {
                        start: [1, 1],
                        end: [1_000_000, 100],
                    }
                };
                let n = s.update_grid(viewport, &[region]).unwrap();
                assert_eq!(n, if single { 1 } else { 495 });
            }
        },
        move |s, stats, wake| {
            let now = Instant::now();
            let i = index.get();
            if i >= end {
                return;
            }
            assert_eq!(s.physical_size(), [w, h]);
            #[cfg(feature = "skia-gpu")]
            let renderer = {
                assert_eq!(gpu, stats.gpu_renderer.is_some(), "Unexpected renderer");
                assert!(stats.gpu_fallback.is_none());
                stats.gpu_renderer.as_deref().unwrap_or("software")
            };
            #[cfg(not(feature = "skia-gpu"))]
            let renderer = {
                assert!(!gpu, "Unexpected renderer");
                "software"
            };
            if i == 0 {
                println!(
                    "renderer={} viewport={w}x{h} mounted={}",
                    renderer,
                    s.grid_cells(viewport).unwrap().count()
                );
            }
            let duration = |v: std::time::Duration| v.as_secs_f64() * 1000.;
            timings.push((
                duration(now - last),
                duration(stats.present_time.unwrap()),
                duration(stats.layout_time),
                duration(stats.paint_time),
                stats.rasterized,
            ));
            last = now;
            index.set(i + 1);
            if i + 1 < end {
                assert!(wake.request_redraw());
            } else {
                assert!(wake.close());
                println!("phase,frame,interval_ms,present_ms,layout_ms,paint_ms,rasterized");
                for (i, (dt, total, layout, paint, raster)) in timings.iter().enumerate() {
                    let phase = match i {
                        16..=135 => "scroll",
                        156..=215 => "single",
                        236..=335 => "batch",
                        _ => continue,
                    };
                    println!("{phase},{i},{dt:.6},{total:.6},{layout:.6},{paint:.6},{raster}");
                }
            }
        },
    )
    .unwrap();
    assert_eq!(completed.get(), end);
}
