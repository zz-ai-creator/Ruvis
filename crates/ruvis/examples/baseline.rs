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
fn build() -> (Scene, Handle, Handle, Vec<Handle>) {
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
            let button = s
                .append(
                    list,
                    box_at(0., 32. * i as f32, 800., 32.),
                    Visual::Panel(Ink::Rgb(0xeeeeee), 0.),
                )
                .unwrap();
            s.control(button, format!("Row {:03}", i + 1), Role::Button)
                .unwrap();
            s.append(button, box_at(8., 6., 780., 20.), label(i, 0))
                .unwrap()
        })
        .collect();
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
fn main() {
    let start = Instant::now();
    let (mut s, field, list, rows) = build();
    let first = start.elapsed().as_secs_f64() * 1e6;
    println!("phase,count,p50_us,p95_us,max_us");
    println!("first,1,{first:.3},{first:.3},{first:.3}");
    sample("rebuild", 10, |_| build());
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
        s.apply(
            rows.iter()
                .enumerate()
                .map(|(j, &h)| Change::Visual(h, label(j, i + 1)))
                .collect(),
        )
        .unwrap();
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
