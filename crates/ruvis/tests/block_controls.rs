#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

#[test]
#[cfg(target_os = "windows")]
fn nested_auto_width_blocks_wrap_then_place_flex_row() {
    for scale in [1, 2] {
        let mut s = Scene::new(240 * scale, 160 * scale, scale as f32).unwrap();
        let block = Style {
            display: Display::Block,
            ..Default::default()
        };
        let parent = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(180.),
                        height: auto(),
                    },
                    align_self: Some(AlignSelf::START),
                    ..block.clone()
                },
                Visual::Empty,
            )
            .unwrap();
        let nested = s.append(parent, block.clone(), Visual::Empty).unwrap();
        let label = s
            .append(
                nested,
                block,
                Visual::Text(
                    "Alpha beta gamma delta epsilon zeta eta theta".into(),
                    16.,
                    400,
                    Ink::Rgb(0),
                ),
            )
            .unwrap();
        s.set_text_style(
            label,
            TextStyle {
                families: vec!["Segoe UI".into()],
                wrap: true,
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        let row = s
            .append(
                nested,
                Style {
                    display: Display::Flex,
                    gap: Size {
                        width: length(8.),
                        height: zero(),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let [first, last] = [0, 1].map(|_| {
            s.append(
                row,
                Style {
                    flex_grow: 1.,
                    size: Size {
                        width: auto(),
                        height: length(24.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0x115599), 0.),
            )
            .unwrap()
        });
        s.render().unwrap();

        for (h, rect) in [
            (parent, [0., 0., 180., 64.]),
            (nested, [0., 0., 180., 64.]),
            (label, [0., 0., 180., 40.]),
            (row, [0., 40., 180., 24.]),
            (first, [0., 40., 86., 24.]),
            (last, [94., 40., 86., 24.]),
        ] {
            assert_eq!(s.layout_bounds(h).unwrap(), Some(rect));
        }
    }
}

#[test]
fn disabled_button_skips_tab_and_cancels_pending_space() {
    let mut s = Scene::new(240, 80, 1.).unwrap();
    let [a, b, c] = ["A", "B", "C"].map(|label| {
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(60.),
                        height: length(32.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0), 0.),
            )
            .unwrap();
        s.control(h, label, Role::Button).unwrap();
        h
    });
    s.set_disabled(b, true).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(a));
    let key = |name: &str, pressed| KeyInput {
        key: name.into(),
        pressed,
        ..Default::default()
    };
    for (name, pressed, activate) in [
        ("Enter", true, true),
        ("Enter", false, false),
        ("Space", true, false),
        ("Space", false, true),
    ] {
        assert_eq!(s.button_key(&key(name, pressed)), Some(activate));
    }
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(c));
    assert_eq!(s.button_key(&key("Space", true)), Some(false));
    s.set_disabled(c, true).unwrap();
    assert_ne!(s.button_key(&key("Space", false)), Some(true));
    s.dispatch(Input::Down(90, 12));
    assert_eq!(s.dispatch(Input::Up(90, 12)), None);
    assert_ne!(s.focused(), Some(b));
}

#[cfg(windows)]
#[test]
fn fractional_label_move_repaints_without_changing_hit_bounds() {
    let mut scene = Scene::new(128, 48, 1.).unwrap();
    let style = |x: f32| Style {
        position: Position::Absolute,
        inset: ruvis::ui::taffy::Rect {
            left: length(x),
            ..auto()
        },
        size: Size {
            width: length(60.),
            height: length(24.),
        },
        ..Default::default()
    };
    let label = scene
        .append(
            scene.root(),
            style(10.),
            Visual::Text("Origin".into(), 14., 400, Ink::Rgb(0x314b63)),
        )
        .unwrap();
    scene
        .set_text_style(
            label,
            TextStyle {
                families: vec!["Segoe UI".into()],
                ..Default::default()
            },
        )
        .unwrap();
    scene.render().unwrap();
    let before = scene.pixels().to_vec();
    let bounds = scene.bounds(label).unwrap();
    for x in [10.25, 10.375, 10.] {
        scene
            .apply(vec![Change::Layout(label, Box::new(style(x)))])
            .unwrap();
        scene.render().unwrap();
        assert_eq!(scene.bounds(label).unwrap(), bounds);
        assert_eq!(
            scene.pixels() == before,
            x == 10.,
            "{x} {:?}",
            scene.layout_bounds(label)
        );
        scene.pointer_move(70, 10);
        assert_ne!(scene.hovered_node(), Some(label));
    }
}
