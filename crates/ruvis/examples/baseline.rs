//! Headless software rendering baseline. Run with --release --features ui.
use ruvis::ui::{taffy::prelude::*, *};
use std::time::{Duration, Instant};

fn box_at(x: f32, y: f32, w: f32, h: f32) -> Style {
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
            height: length(h),
        },
        ..Default::default()
    }
}

fn label(row: usize, revision: usize) -> Visual {
    Visual::Text(
        format!(
            "{} {:03}",
            if revision & 1 == 0 { "Row" } else { "Item" },
            row + 1
        ),
        14.,
        400,
        Ink::Rgb(0x202020),
    )
}
fn create(case: &str) -> (Scene, Handle, Handle, Vec<Handle>) {
    let mut s = Scene::new(800, 600, 1.).unwrap();
    let field = s
        .append(
            s.root(),
            box_at(0., 0., 800., 32.),
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_field(field, "Search", "").unwrap();
    let list = s
        .append(s.root(), box_at(0., 32., 800., 568.), Visual::Empty)
        .unwrap();
    s.scroll_area(list, 3200.).unwrap();
    let rows = (0..100)
        .map(|i| {
            let mut row = box_at(0., 32. * i as f32, 800., 32.);
            let border = matches!(case, "border" | "rounded" | "clip" | "text" | "reference");
            if border {
                row.border = Rect::length(1.);
            }
            let button = s
                .append(list, row, Visual::Panel(Ink::Rgb(0xeeeeee), 0.))
                .unwrap();
            if border {
                let ink = Ink::Rgb(0xbdbdbd);
                s.set_decoration(
                    button,
                    Decoration {
                        radii: if case == "border" { [0.; 4] } else { [4.; 4] },
                        border: Some(ink),
                        shadow: None,
                    },
                )
                .unwrap();
                if case == "reference" {
                    s.set_border_colors(button, Some([ink; 4])).unwrap();
                }
                if case == "clip" {
                    s.set_clip_radius(button, 4.).unwrap();
                }
            }
            s.control(button, format!("Row {:03}", i + 1), Role::Button)
                .unwrap();
            let visual = if matches!(case, "base" | "text" | "reference") {
                label(i, 0)
            } else {
                Visual::Empty
            };
            s.append(button, box_at(8., 6., 780., 20.), visual).unwrap()
        })
        .collect();
    (s, field, list, rows)
}

fn build(case: &str) -> (Scene, Handle, Handle, Vec<Handle>) {
    let (mut s, field, list, rows) = create(case);
    s.render().unwrap();
    (s, field, list, rows)
}
fn sample<T>(name: &str, n: usize, mut op: impl FnMut(usize) -> T) {
    let mut times = Vec::with_capacity(n);
    for i in 0..n {
        let t = Instant::now();
        let result = op(i);
        times.push(t.elapsed().as_secs_f64() * 1e6);
        std::hint::black_box(result);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{name},{n},{:.3},{:.3},{:.3}",
        times[(n - 1) / 2],
        times[(95 * n).div_ceil(100) - 1],
        times[n - 1]
    );
}
fn update(scene: &mut Scene, rows: &[Handle], revision: usize) {
    scene
        .apply(
            rows.iter()
                .enumerate()
                .map(|(j, &h)| Change::Visual(h, label(j, revision)))
                .collect(),
        )
        .unwrap();
}

fn panels(verify: bool) {
    if !verify {
        println!("phase,count,p50_us,p95_us,max_us");
    }
    for case in if verify {
        &["text"][..]
    } else {
        &["fill", "border", "rounded", "clip", "text"][..]
    } {
        let (mut scene, _, _, rows) = build(case);
        let mut reference = verify.then(|| build("reference"));
        let mut frame = |i: usize| {
            let change = |s: &mut Scene, labels: &[Handle]| {
                if i < 166 {
                    let delta = match i {
                        0..=81 => 32.,
                        82 => 8.,
                        83 => -8.,
                        _ => -32.,
                    };
                    assert!(s.wheel(400, 300, delta));
                } else {
                    update(s, labels, i - 165);
                }
            };
            change(&mut scene, &rows);
            scene.render().unwrap();
            if let Some((full, _, _, other)) = &mut reference {
                change(full, other);
                // Repaint the complete viewport via the independent per-edge path.
                full.apply(vec![
                    Change::Visual(full.root(), Visual::Panel(Ink::Rgb(0), 0.)),
                    Change::Visual(full.root(), Visual::Empty),
                ])
                .unwrap();
                assert_eq!(
                    full.render().unwrap().damage.unwrap().edges(),
                    [0, 0, 800, 600]
                );
                assert!(
                    full.pixels() == scene.pixels(),
                    "pixel mismatch at frame {i}"
                );
            }
        };
        if verify {
            for i in 0..266 {
                frame(i);
            }
            println!("266 full redraws matched");
        } else {
            sample(case, 166, &mut frame);
            if *case == "text" {
                sample("rounded_batch100", 100, |i| frame(166 + i));
            }
        }
    }
}

#[cfg(all(feature = "skia-gpu", windows))]
#[path = "baseline/desktop.rs"]
mod desktop;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--window") => {
            #[cfg(all(feature = "skia-gpu", windows))]
            return desktop::run();
            #[cfg(not(all(feature = "skia-gpu", windows)))]
            panic!("--window requires Windows and --features skia-gpu");
        }
        Some("--panels") => return panels(false),
        Some("--verify") => return panels(true),
        _ => {}
    }
    let start = Instant::now();
    let (mut s, field, list, rows) = build("base");
    let first = start.elapsed().as_secs_f64() * 1e6;
    println!("phase,count,p50_us,p95_us,max_us");
    println!("first,1,{first:.3},{first:.3},{first:.3}");
    sample("rebuild", 10, |_| build("base"));
    sample("idle1000", 300, |_| {
        for _ in 0..1000 {
            std::hint::black_box(s.render().unwrap());
        }
    });
    let (_, end) = s.scroll_range(list).unwrap();
    assert_eq!(end, 2632.);
    let steps = (end / 32.).ceil() as usize;
    sample("scroll", steps * 2, |i| {
        assert!(s.wheel(400, 300, if i < steps { 32. } else { -32. }));
        if i + 1 == steps {
            assert_eq!(s.scroll_range(list).unwrap().0, end);
        }
        s.render().unwrap()
    });
    assert_eq!(s.scroll_range(list).unwrap().0, 0.);
    s.dispatch(Input::Focus(field));
    s.render().unwrap();
    sample("edit", 100, |_| {
        s.edit(Edit::Commit("a".into()));
        s.render().unwrap()
    });
    assert_eq!(s.accessible_value(field).unwrap().len(), 100);
    sample("batch100", 100, |i| {
        update(&mut s, &rows, i + 1);
        s.render().unwrap()
    });
    let before = Instant::now();
    std::thread::sleep(Duration::from_millis(100));
    let blocked = before.elapsed().as_secs_f64() * 1e6;
    println!("blocked,1,{blocked:.3},{blocked:.3},{blocked:.3}");
    sample("recovery", 1, |_| {
        s.edit(Edit::Commit("x".into()));
        s.render().unwrap()
    });
    assert_eq!(s.accessible_value(field).unwrap().len(), 101);
}
