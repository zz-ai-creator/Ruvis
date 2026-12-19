//! Drag a disc to move it, drag empty space to pan, use +/- to zoom and 0 to reset.
use ruvis::{
    desktop,
    ui::{
        resources::{FillRule, PathBuilder, Stroke},
        taffy::prelude::*,
        *,
    },
};
use std::{cell::RefCell, rc::Rc};
const W: u32 = 768;
const H: u32 = 448;
fn graphic_world() -> Drawing {
    let mut d = Drawing::new();
    let mut path = PathBuilder::new();
    for x in -12..=36 {
        path.move_to((x * 32) as f32, -256.);
        path.line_to((x * 32) as f32, 704.);
    }
    for y in -8..=22 {
        path.move_to(-384., (y * 32) as f32);
        path.line_to(1152., (y * 32) as f32);
    }
    let grid = Vector::path(
        path.finish().unwrap(),
        None,
        Some((Ink::Rgba(0x899bc337), Stroke::default())),
    )
    .unwrap();
    d.set(0, Graphic::new(grid)).unwrap();
    for (i, [x, y, r]) in [[222., 248., 108.], [404., 177., 127.], [564., 264., 88.]]
        .into_iter()
        .enumerate()
    {
        let ink = [0x1db5a6, 0x4161c9, 0xf39c51][i];
        let disc = Vector::ellipse([-r, -r, 2. * r, 2. * r], Some(Ink::Rgb(ink)), None).unwrap();
        let mut g = Graphic::new(disc);
        g.transform = Matrix::from_translate(x, y);
        g.clips.push((
            PathBuilder::from_circle(0., 0., r).unwrap(),
            FillRule::Winding,
        ));
        for k in 0..14 {
            let radius = r * (0.15 + k as f32 * 0.09);
            let b = [-r * 0.62 - radius, -radius, 2. * radius, 2. * radius];
            let ring = Vector::ellipse(
                b,
                None,
                Some((
                    Ink::Rgba(0xffffff99),
                    Stroke {
                        width: 1.6,
                        ..Default::default()
                    },
                )),
            )
            .unwrap();
            g.parts.push(ring)
        }
        g.opacity = 0.93;
        if i == 1 {
            g.blend = BlendMode::Multiply
        }
        d.set(i as u64 + 1, g).unwrap();
    }
    d
}
fn main() {
    let mut drawing = graphic_world();
    if let Some(path) =
        std::env::args().find_map(|v| v.strip_prefix("--export=").map(str::to_owned))
    {
        let frame = drawing.export([0., 0., W as f32, H as f32], 2., 0).unwrap();
        std::fs::write(path, frame.png().unwrap()).unwrap();
        return;
    }
    let smoke = std::env::args().any(|a| a == "--smoke");
    let mut scene = Scene::new(W, H, 1.).unwrap();
    let root = scene.root();
    scene
        .apply(vec![Change::Visual(
            root,
            Visual::Panel(Ink::Rgb(0xf4f6fb), 0.),
        )])
        .unwrap();
    let viewport = scene
        .append(
            root,
            Style {
                size: Size {
                    width: length(W as f32),
                    height: length(H as f32),
                },
                flex_shrink: 0.,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    scene.set_cursor(viewport, Some(Cursor::Grab)).unwrap();
    let input = Rc::new(RefCell::new(Vec::new()));
    let events = input.clone();
    scene
        .on_contact(viewport, move |sample| events.borrow_mut().push(sample))
        .unwrap();
    let keys = Rc::new(RefCell::new(Vec::new()));
    let keyboard = keys.clone();
    scene
        .on_key(root, move |_, k| {
            if k.pressed && matches!(k.key.as_str(), "+" | "=" | "-" | "0") {
                keyboard.borrow_mut().push(k.key.clone());
                true
            } else {
                false
            }
        })
        .unwrap();
    let mut camera = Camera::default();
    let mut drag = None;
    desktop::run_with_frame(
        "Drawing · Drag to move · +/- zoom · 0 reset",
        scene,
        |_, _| {},
        move |s| {
            let scale = s.physical_size()[0] as f32 / s.logical_size()[0];
            for event in input.take() {
                let p = event.position.map(|x| x as f32 / scale);
                match event.phase {
                    PointerPhase::Start if drag.is_none() => {
                        drag = Some((
                            event.id,
                            p,
                            drawing.hit(camera.unproject(p)).filter(|&i| i > 0),
                        ))
                    }
                    PointerPhase::Move => {
                        if let Some((id, previous, hit)) = &mut drag
                            && *id == event.id
                        {
                            let delta = [p[0] - previous[0], p[1] - previous[1]];
                            if let Some(k) = *hit {
                                let mut g = drawing.get(k).unwrap().clone();
                                g.transform = g.transform.post_translate(
                                    delta[0] / camera.zoom(),
                                    delta[1] / camera.zoom(),
                                );
                                drawing.set(k, g).unwrap();
                            } else {
                                camera.pan(delta).unwrap()
                            }
                            *previous = p;
                        }
                    }
                    PointerPhase::End | PointerPhase::Cancel
                        if drag.is_some_and(|v| v.0 == event.id) =>
                    {
                        drag = None
                    }
                    _ => {}
                }
            }
            for key in keys.take() {
                if key == "0" {
                    camera = Camera::default()
                } else {
                    let factor = if key == "-" { 0.8 } else { 1.25 };
                    camera
                        .zoom_at(
                            [W as f32 / 2., H as f32 / 2.],
                            (camera.zoom() * factor).clamp(0.25, 8.),
                        )
                        .unwrap();
                }
            }
            drawing.sync(s, viewport, [W, H], camera).unwrap();
        },
        move |_, _, wake| {
            if smoke {
                wake.close();
            }
        },
    )
    .unwrap();
}
