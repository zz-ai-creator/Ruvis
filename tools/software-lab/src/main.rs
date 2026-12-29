#![windows_subsystem = "windows"]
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
struct Card {
    label: Handle,
    bars: Vec<Handle>,
}
fn cards(s: &mut Scene, page: Handle) -> Vec<Card> {
    let mut result = Vec::new();
    for i in 0..9 {
        let x = 24. + (i % 3) as f32 * 268.;
        let y = 126. + (i / 3) as f32 * 152.;
        let card = s
            .append(
                page,
                rect(x, y, 254., 138.),
                Visual::Panel(Ink::Rgb(0x173463), 16.),
            )
            .unwrap();
        s.set_gradient(
            card,
            Some(LinearGradient {
                start: [0., 0.],
                end: [1., 1.],
                from: Ink::Rgb([0x163858, 0x3c2e69, 0x144847][i % 3]),
                to: Ink::Rgb(0x10192f),
            }),
        )
        .unwrap();
        s.set_box_shadows(
            card,
            &[Shadow {
                x: 0.,
                y: 4.,
                blur: 9.,
                spread: 0.,
                color: Ink::Rgba(0x09132752),
            }],
        )
        .unwrap();
        let label = s
            .append(
                card,
                rect(16., 11., 225., 26.),
                Visual::Text(
                    format!("声道  {:02}    •    LIVE", i + 1),
                    16.,
                    600,
                    Ink::Rgb(0xffffff),
                ),
            )
            .unwrap();
        let mut bars = Vec::new();
        for j in 0..18 {
            let h = 12. + ((j * 17 + i * 7) % 52) as f32;
            bars.push(
                s.append(
                    card,
                    rect(16. + 12.5 * j as f32, 112. - h, 8., h),
                    Visual::Panel(Ink::Rgba(0x63ecddd9), 4.),
                )
                .unwrap(),
            );
        }
        let bubble = s
            .append(
                card,
                rect(159., 74., 80., 48.),
                Visual::Panel(Ink::Rgba(0xffffff34), 12.),
            )
            .unwrap();
        if i % 3 == 1 {
            s.set_layer_style(
                bubble,
                Some(LayerStyle {
                    backdrop_blur: 4.,
                    ..Default::default()
                }),
            )
            .unwrap();
        }
        s.append(
            bubble,
            rect(9., 13., 66., 24.),
            Visual::Text("混音  FX".into(), 13., 500, Ink::Rgb(0xffffff)),
        )
        .unwrap();
        result.push(Card { label, bars });
    }
    result
}
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let complex = mode == "cards";
    let mut s = Scene::new(840, 640, 1.).unwrap();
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
            rect(0., 0., 840., 640.),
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
        .append(page, rect(660., 22., 122., 24.), text("Updates   00000"))
        .unwrap();
    let signal = s
        .append(
            page,
            rect(784., 20., 24., 24.),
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
    let mut cells = Vec::new();
    let cards = if complex { cards(&mut s, page) } else { vec![] };
    if !complex {
        for i in 0..=12 {
            let color = if i == 0 {
                0xe1edfc
            } else if i % 2 == 0 {
                0xf4f7fb
            } else {
                0xffffff
            };
            let row = s
                .append(
                    page,
                    rect(0., 120. + 36. * i as f32, 840., 36.),
                    Visual::Panel(Ink::Rgb(color), 0.),
                )
                .unwrap();
            let values = if i == 0 {
                ["LAYER   /   240", "POSITION", "OPACITY"].map(String::from)
            } else {
                data.row(i - 1)
            };
            for ((x, w), value) in [(32., 352.), (384., 272.), (656., 140.)]
                .into_iter()
                .zip(values)
            {
                let cell = s.append(row, rect(x, 8., w, 22.), text(value)).unwrap();
                if i > 0 {
                    cells.push(cell);
                }
            }
        }
        s.append(
            page,
            rect(32., 604., 360., 24.),
            text("12 visible layers    /    36 values"),
        )
        .unwrap();
        s.append(
            page,
            rect(680., 604., 150., 24.),
            text("Ruvis    ·    Software"),
        )
        .unwrap();
    }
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
        for (cell, v) in cells.iter().zip((0..12).flat_map(|i| data.row(i))) {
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
        for (i, c) in cards.iter().enumerate() {
            updates.push(Change::Visual(
                c.label,
                Visual::Text(
                    format!(
                        "声道  {:02}    •    {:02} dB",
                        i + 1,
                        (data.seq + i as u32) % 80
                    ),
                    16.,
                    600,
                    Ink::Rgb(0xffffff),
                ),
            ));
            for (j, &bar) in c.bars.iter().enumerate() {
                let val = (data.seq as usize * 5 + j * 17 + i * 7) % 52;
                let h = 12. + val as f32;
                updates.push(Change::Layout(
                    bar,
                    Box::new(rect(16. + 12.5 * j as f32, 112. - h, 8., h)),
                ));
                updates.push(Change::Visual(
                    bar,
                    Visual::Panel(
                        Ink::Rgba(if val > 40 { 0xffb661e8 } else { 0x63ecddd9 }),
                        4.,
                    ),
                ));
            }
        }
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
