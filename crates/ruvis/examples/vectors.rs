//! Click the circular marker to switch between a polyline and a smooth curve.
use ruvis::{
    desktop,
    ui::{
        resources::{PathBuilder, Stroke},
        taffy::prelude::*,
        *,
    },
};

fn scene() -> (Scene, Handle, Handle, [Vector; 2]) {
    let mut scene = Scene::new(480, 260, 1.).unwrap();
    let root = scene.root();
    let mut add = |v: Vector| {
        scene
            .append(
                root,
                Style {
                    position: Position::Absolute,
                    size: Size {
                        width: length(480.),
                        height: length(260.),
                    },
                    ..Default::default()
                },
                Visual::Vector(v),
            )
            .unwrap()
    };
    let mut grid = PathBuilder::new();
    for y in [40., 80., 120., 160., 200.] {
        grid.move_to(36., y);
        grid.line_to(444., y);
    }
    add(Vector::path(
        grid.finish().unwrap(),
        None,
        Some((Ink::Rgb(0xd8e3ed), Stroke::default())),
    )
    .unwrap());
    add(Vector::line([36., 24.], [36., 216.], 2., Ink::Rgb(0x42536a)).unwrap());
    let points = [
        [36., 180.],
        [132., 92.],
        [228., 148.],
        [324., 48.],
        [428., 90.],
    ];
    let mut path = PathBuilder::new();
    path.move_to(36., 180.);
    path.quad_to(90., 30., 228., 148.);
    path.cubic_to(300., 220., 316., -48., 428., 90.);
    let lines = [
        Vector::polyline(&points, 4., Ink::Accent).unwrap(),
        Vector::path(
            path.finish().unwrap(),
            None,
            Some((
                Ink::Accent,
                Stroke {
                    width: 4.,
                    ..Default::default()
                },
            )),
        )
        .unwrap(),
    ];
    let plot = add(lines[0].clone());
    let marker = add(Vector::ellipse(
        [416., 78., 24., 24.],
        Some(Ink::Rgb(0x087e71)),
        Some((
            Ink::Rgb(0xffffff),
            Stroke {
                width: 3.,
                ..Default::default()
            },
        )),
    )
    .unwrap());
    scene.control(marker, "Switch curve", Role::Button).unwrap();
    (scene, plot, marker, lines)
}
fn main() {
    let (mut s, plot, marker, lines) = scene();
    let gpu = std::env::args().any(|arg| arg == "--skia-gpu");
    if let Some(path) =
        std::env::args().find_map(|arg| arg.strip_prefix("--snapshot=").map(str::to_owned))
    {
        if gpu {
            #[cfg(all(
                feature = "skia-gpu",
                any(windows, target_os = "linux", target_os = "macos")
            ))]
            {
                let frame = s.render_skia_gpu().unwrap();
                println!("{:?}, {} batches", frame.gpu_renderer, frame.gpu_batches);
            }
            #[cfg(not(all(
                feature = "skia-gpu",
                any(windows, target_os = "linux", target_os = "macos")
            )))]
            panic!("Enable skia-gpu on a supported desktop platform");
        } else {
            s.render().unwrap();
        }
        s.save(std::path::Path::new(&path)).unwrap();
        return;
    }
    #[cfg(all(
        feature = "skia-gpu",
        any(windows, target_os = "linux", target_os = "macos")
    ))]
    s.prefer_skia_gpu(gpu);
    assert!(
        !gpu || cfg!(feature = "skia-gpu"),
        "Enable the skia-gpu feature"
    );
    let mut current = 0;
    let mut reported = false;
    desktop::run_interactive(
        "Click the green marker to change the curve",
        s,
        move |s, h| {
            if h == marker {
                current ^= 1;
                s.apply(vec![Change::Visual(
                    plot,
                    Visual::Vector(lines[current].clone()),
                )])
                .unwrap();
            }
        },
        move |_, stats, _| {
            if gpu {
                assert!(
                    stats.gpu_renderer.is_some(),
                    "GPU unavailable: {:?}",
                    stats.gpu_fallback
                );
            }
            if !reported {
                println!(
                    "Renderer: {}",
                    stats.gpu_renderer.as_deref().unwrap_or("software")
                );
                reported = true;
            }
        },
    )
    .unwrap()
}

#[test]
fn toggle_plot() {
    let (mut s, plot, marker, lines) = scene();
    s.render().unwrap();
    let initial = s.pixels().to_vec();
    for i in [1, 0] {
        s.dispatch(Input::Down(428, 90));
        assert_eq!(s.dispatch(Input::Up(428, 90)), Some(marker));
        s.apply(vec![Change::Visual(plot, Visual::Vector(lines[i].clone()))])
            .unwrap();
        assert_eq!(s.render().unwrap().layout_passes, 0);
        assert_eq!(s.pixels() == initial, i == 0);
    }
}
