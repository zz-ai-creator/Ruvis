//! Export three real frames and an offline, standalone geometry inspector.
use ruvis::ui::{Ink, Input, Role, Scene, Visual, taffy::prelude::*};
use std::{fs, path::Path};

fn block(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        flex_direction: FlexDirection::Column,
        padding: Rect {
            left: length(8.),
            top: length(8.),
            right: length(8.),
            bottom: length(8.),
        },
        gap: Size {
            width: length(8.),
            height: length(8.),
        },
        ..Default::default()
    }
}

fn main() {
    let mut s = Scene::new(800, 500, 1.25).unwrap();
    s.set_render_timing(true);
    s.trace(64);
    let page = s
        .append(
            s.root(),
            block(640., 400.),
            Visual::Panel(Ink::Rgb(0xf2f4f8), 0.),
        )
        .unwrap();
    s.append(
        page,
        block(624., 64.),
        Visual::Panel(Ink::Rgb(0x202d42), 6.),
    )
    .unwrap();
    let row = s
        .append(
            page,
            Style {
                flex_direction: FlexDirection::Row,
                ..block(624., 312.)
            },
            Visual::Empty,
        )
        .unwrap();
    let nav = s
        .append(
            row,
            block(166., 296.),
            Visual::Panel(Ink::Rgb(0xffffff), 8.),
        )
        .unwrap();
    for _ in 0..4 {
        let h = s
            .append(nav, block(150., 46.), Visual::Panel(Ink::Accent, 4.))
            .unwrap();
        s.control(h, "Section", Role::Button).unwrap();
    }
    let body = s
        .append(
            row,
            block(434., 296.),
            Visual::Panel(Ink::Rgb(0xffffff), 8.),
        )
        .unwrap();
    let button = s
        .append(body, block(180., 52.), Visual::Panel(Ink::Accent, 6.))
        .unwrap();
    s.control(button, "Continue", Role::Button).unwrap();
    for _ in 0..3 {
        s.append(
            body,
            block(418., 60.),
            Visual::Panel(Ink::Rgb(0xe4e7ef), 4.),
        )
        .unwrap();
    }
    let mut frames = Vec::new();
    for step in 0..3 {
        if step != 0 {
            let [x, y, _, _] = s.bounds(button).unwrap().unwrap().edges();
            assert_eq!(s.inspect_pick(x + 16, y + 16), Some(button));
            s.dispatch(if step == 1 {
                Input::Down(x + 16, y + 16)
            } else {
                Input::Up(x + 16, y + 16)
            });
            s.set_opacity(button, if step == 1 { 0.65 } else { 1. })
                .unwrap();
        }
        let f = s.render().unwrap();
        frames.push(s.inspect(&f, None).unwrap());
    }
    let data = serde_json::to_string(&frames).unwrap();
    let dir = Path::new("target/inspector");
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("frames.json"), &data).unwrap();
    fs::write(
        dir.join("index.html"),
        include_str!("inspector.html").replace("/*FRAMES*/[]", &data.replace('<', "\\u003c")),
    )
    .unwrap();
    println!("Open target/inspector/index.html");
}
