#![windows_subsystem = "windows"]
#[path = "../layers.rs"]
mod layers;
use ruvis::{
    desktop::{WindowSpec, run_windows},
    ui::{Change, Handle, Ink, Role, Scene, Visual, taffy::prelude::*},
};

fn rect(x: f32, y: f32, w: f32, h: f32) -> Style {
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
fn text(s: impl Into<String>) -> Visual {
    Visual::Text(s.into(), 14., 400, Ink::Rgb(0x19283f))
}
use ruvis::ui::{Input, LayerStyle, LinearGradient, Shadow};
use std::time::{Duration, Instant};
fn cards(s: &mut Scene, page: Handle) -> Vec<Handle> {
    let mut result = Vec::new();
    for i in 0..16 {
        let x = 20. + (i % 4) as f32 * 274.;
        let y = 128. + (i / 4) as f32 * 166.;
        let card = s
            .append(
                page,
                rect(x, y, 258., 150.),
                Visual::Panel(Ink::Rgb(0xffffff), 14.),
            )
            .unwrap();
        s.set_gradient(
            card,
            Some(LinearGradient {
                start: [0., 0.],
                end: [1., 0.],
                from: Ink::Rgb([0x96cafa, 0xa3ead6, 0xcbb4fb][i % 3]),
                to: Ink::Rgb([0xe2f5ff, 0xe2fbf5, 0xffe3ef][i % 3]),
            }),
        )
        .unwrap();
        s.set_box_shadows(
            card,
            &[Shadow {
                x: 2.,
                y: 4.,
                blur: 12.,
                spread: 0.,
                color: Ink::Rgb(0x7b8eac),
            }],
        )
        .unwrap();

        let [a, b, c] = layers::Layers::default().row(i % 12);
        result.push(s.append(card, rect(12., 12., 234., 20.), text(a)).unwrap());
        for j in 0..24 {
            let h = 6. + 4. * ((j * 7 + i * 5) % 13) as f32;
            s.append(
                card,
                rect(12. + 9. * j as f32, 65. - h / 2., 6., h),
                Visual::Panel(Ink::Rgb(0x28589a), 3.),
            )
            .unwrap();
        }
        let glass = s
            .append(
                card,
                rect(12., 98., 234., 36.),
                Visual::Panel(Ink::Rgba(0xffffff73), 8.),
            )
            .unwrap();
        s.set_layer_style(
            glass,
            Some(LayerStyle {
                backdrop_blur: 6.,
                ..Default::default()
            }),
        )
        .unwrap();
        result.push(s.append(glass, rect(8., 8., 150., 20.), text(b)).unwrap());
        result.push(s.append(glass, rect(184., 8., 48., 20.), text(c)).unwrap());
    }
    result
}
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();

    let mut s = Scene::new(1120, 800, 1.).unwrap();
    #[cfg(feature = "hybrid")]
    s.set_skia_renderer(true);
    let frames = std::env::args()
        .nth(2)
        .and_then(|a| a.parse::<u32>().ok())
        .unwrap_or(0);
    if frames > 0 || std::env::var_os("LAB_OWNED").is_some() {
        s.set_direct_present(false);
    }
    if std::env::var_os("LAB_UNCACHED").is_some() {
        s.set_render_cache_budget(0);
    }
    s.set_render_timing(true);
    let page = s
        .append(
            s.root(),
            rect(0., 0., 1120., 800.),
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.append(
        page,
        rect(32., 18., 400., 32.),
        Visual::Text("Vaymuu   /   UI Lab".into(), 20., 600, Ink::Rgb(0x19283f)),
    )
    .unwrap();
    let count = s
        .append(page, rect(928., 22., 122., 24.), text("Updates   00000"))
        .unwrap();
    let signal = s
        .append(
            page,
            rect(1064., 20., 24., 24.),
            Visual::Panel(Ink::Rgb(0x1165cc), 5.),
        )
        .unwrap();
    let mut buttons = Vec::new();
    for (i, (label, pad)) in [
        ("Edit row", 21.),
        ("Batch edit", 16.),
        ("Scroll +1", 21.),
        ("Reset", 31.),
    ]
    .into_iter()
    .enumerate()
    {
        let h = s
            .append(
                page,
                rect(32. + 112. * i as f32, 76., 96., 32.),
                Visual::Panel(Ink::Rgb(0xced6df), 4.),
            )
            .unwrap();
        s.control(h, label, Role::Button).unwrap();
        s.append(
            h,
            rect(1., 1., 94., 30.),
            Visual::Panel(Ink::Rgb(0xffffff), 3.),
        )
        .unwrap();
        s.append(h, rect(pad, 6., 94. - pad, 22.), text(label))
            .unwrap();
        buttons.push(h);
    }
    let mut data = layers::Layers::default();
    let cells = cards(&mut s, page);
    let seq = std::rc::Rc::new(std::cell::Cell::new(0));
    let active = seq.clone();
    let mut window = WindowSpec::new("Vaymuu UI Lab  /  Ruvis", s);
    window.activate = Box::new(move |scene, button: Handle| {
        let Some(index) = buttons.iter().position(|h| *h == button) else {
            return;
        };
        data.change(index as u8);
        active.set(data.seq);
        let mut updates = Vec::with_capacity(38);
        for (cell, v) in cells.iter().zip((0..16).flat_map(|i| data.row(i % 12))) {
            updates.push(Change::Visual(*cell, text(v)));
        }
        updates.push(Change::Visual(
            count,
            text(format!("Updates   {:05}", data.seq)),
        ));
        let tint = if data.seq % 2 == 0 {
            0x1165cc
        } else {
            0x14b878
        };
        updates.push(Change::Visual(signal, Visual::Panel(Ink::Rgb(tint), 5.)));
        scene.apply(updates).unwrap();
        eprintln!("update {}", data.seq);
    });
    let mut last = None;
    let op = match mode.as_str() {
        "edit" => 0,
        "scroll" => 2,
        _ => 1,
    };
    let (ack, received) = std::sync::mpsc::channel::<u32>();
    let mut receiver = Some(received);
    window.presented = Box::new(move |scene, st, wake| {
        let k = seq.get();
        if last == Some(k) {
            return;
        }
        last = Some(k);
        #[cfg(feature = "hybrid")]
        let hits = [st.skia_draws[0], st.skia_draws[1], st.skia_shadows];
        #[cfg(not(feature = "hybrid"))]
        let hits = [0; 3];
        let [w, h] = scene.physical_size();
        #[cfg(feature = "retained")]
        eprintln!(
            "R {k} {} {} {} {} {}",
            st.skia_fallback,
            st.retained_draws,
            st.skia_blurs,
            st.regions.len(),
            scene.render_cache_bytes()
        );
        eprintln!(
            "F {k} {} {} {} {} {} {} {} {w} {h} {}",
            st.present_time.unwrap_or_default().as_nanos(),
            st.paint_time.as_nanos(),
            st.swap_time.as_nanos(),
            hits[0],
            hits[1],
            st.painted,
            st.rasterized,
            hits[2]
        );
        if k > 0 {
            let _ = ack.send(k);
        }
        if k == frames && frames > 0 {
            assert_eq!(scene.pixels().len(), (w * h) as usize);
            let raw: Vec<_> = scene
                .pixels()
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect();
            std::fs::write("last.bgrx", raw).unwrap();
            wake.close();
        } else if k == 0 && frames > 0 {
            let worker = wake.clone();
            let rx = receiver.take().unwrap();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(900));
                let start = Instant::now();
                for i in 1..=frames {
                    worker.input(Input::Down(100 + 140 * op, 115));
                    std::thread::sleep(Duration::from_millis(4));
                    worker.input(Input::Up(100 + 140 * op, 115));
                    if rx.recv_timeout(Duration::from_secs(2)) != Ok(i) {
                        worker.close();
                        return;
                    }
                    std::thread::sleep(
                        (start + Duration::from_secs_f64(i as f64 / 60.))
                            .saturating_duration_since(Instant::now()),
                    );
                }
                std::thread::sleep(Duration::from_secs(5));
                worker.close();
            });
        }
    });
    run_windows(vec![window]).unwrap();
}
