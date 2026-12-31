use ruvis::ui::{taffy::prelude::*, *};
thread_local! {
    static CONFIG: std::cell::Cell<(usize,bool)> = const { std::cell::Cell::new((12,false)) };
}
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn editor_setup(rows: usize, window: bool) {
    CONFIG.set((rows, window));
    STATE.set(Some(fixture()));
}
fn fixture() -> (Scene, Handle) {
    let (rows, window) = CONFIG.get();
    let mut s = Scene::new(640, 320, 1.).unwrap();
    #[cfg(target_arch = "wasm32")]
    s.register_font(
        "Inter Variable",
        &ruvis::ui::Typeface::from_bytes(
            include_bytes!("../../../tools/settings/InterVariable.ttf").to_vec(),
        )
        .unwrap(),
    )
    .unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(640.),
                    height: length(320.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_area(
        h,
        "Notes",
        &"Alpha beta gamma delta 0123456789\n".repeat(rows),
    )
    .unwrap();
    s.set_editor_window(h, window).unwrap();
    s.set_resize(h, ResizeMode::None).unwrap();
    s.set_text_style(
        h,
        TextStyle {
            families: vec!["Inter Variable".into()],
            line_height: Some(22.),
            ..Default::default()
        },
    )
    .unwrap();
    s.dispatch(Input::Focus(h));
    (s, h)
}
fn step(s: &mut Scene, h: Handle, i: usize) {
    let start = if CONFIG.get().0 == 12 {
        0
    } else {
        s.editor(h).unwrap().text().len() / 2
    };
    let a = start + i % 30;
    s.set_editor_selection(h, if i >= 120 { start } else { a }, a)
        .unwrap();
}
#[cfg(all(windows, feature = "skia-gpu"))]
fn main() {
    use std::time::Instant;
    if let Ok(v) = std::env::var("RUVIS_MATRIX_ROWS") {
        CONFIG.set((
            v.parse().unwrap(),
            std::env::var("RUVIS_MATRIX_WINDOW").as_deref() == Ok("1"),
        ));
    }
    let (mut s, h) = fixture();
    let mut gpu = std::env::args()
        .nth(1)
        .map(|v| SkiaGpuRenderer::new(Some(v.parse().unwrap())).unwrap());
    let mut samples = vec![];
    let mut upload = 0;
    let mut read = 0;
    for i in 0..110 {
        let t = Instant::now();
        step(&mut s, h, i);
        let stats = if let Some(g) = &mut gpu {
            g.render(&mut s, false).unwrap()
        } else {
            s.render().unwrap()
        };
        if i >= 10 {
            samples.push(t.elapsed().as_nanos());
            upload += stats.gpu_upload_bytes;
            read += stats.gpu_readback_bytes;
        }
        if i == 0 {
            println!(
                "{:?} first_upload={}",
                stats.gpu_renderer, stats.gpu_upload_bytes
            );
        }
        assert!(stats.gpu_fallback.is_none());
    }
    samples.sort();
    println!(
        "frame_ns p50={} p90={} uploads={} read={}",
        samples[49], samples[89], upload, read
    );
    if let Some(mut g) = gpu {
        let (mut cpu, ch) = fixture();
        for i in [1, 15, 28, 135] {
            step(&mut s, h, i);
            step(&mut cpu, ch, i);
            cpu.render().unwrap();
            g.render(&mut s, true).unwrap();
            let diff = cpu
                .pixels()
                .iter()
                .zip(s.pixels())
                .filter(|(a, b)| a != b)
                .count();
            println!(
                "diff={diff} anchors={:?}/{:?}",
                s.caret_area(),
                cpu.caret_area()
            );
            if diff != 0 {
                println!(
                    "{:?}",
                    cpu.pixels()
                        .iter()
                        .zip(s.pixels())
                        .enumerate()
                        .filter(|(_, (a, b))| a != b)
                        .map(|(i, (a, b))| (i % 640, i / 640, a, b))
                        .take(4)
                        .collect::<Vec<_>>()
                );
            }
            assert_eq!(diff, 0);
        }
    }
}
#[cfg(not(all(windows, feature = "skia-gpu")))]
fn main() {
    let (mut s, h) = fixture();
    step(&mut s, h, 1);
    s.render().unwrap();
}
#[cfg(target_arch = "wasm32")]
thread_local! {
    static STATE: std::cell::RefCell<Option<(Scene, Handle)>> = const { std::cell::RefCell::new(None) };
}
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn editor_frame(i: usize) -> usize {
    STATE.with_borrow_mut(|state| {
        let (s, h) = state.get_or_insert_with(fixture);
        step(s, *h, i);
        s.render().unwrap();
        s.pixels().as_ptr() as usize
    })
}
