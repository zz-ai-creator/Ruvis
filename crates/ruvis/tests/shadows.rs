#![cfg(feature = "ui-core")]

use ruvis::ui::{taffy::prelude::*, *};

fn area(x: f32, y: f32, width: f32, height: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(y),
            ..auto()
        },
        size: Size {
            width: length(width),
            height: length(height),
        },
        ..Default::default()
    }
}

#[test]
fn shadow_survives_switching_sibling_to_separate_border_paint() {
    for scale in [1., 1.25, 1.5, 2.] {
        let width = (160. * scale) as u32;
        let mut scene = Scene::new(width, (120. * scale) as u32, scale).unwrap();
        let mut style = area(20., 8., 56., 20.);
        style.border = Rect::length(1.);
        let sibling = scene
            .append(scene.root(), style, Visual::Panel(Ink::Rgb(0xffffff), 3.))
            .unwrap();
        let gray = Ink::Rgb(0x999999);
        scene
            .set_decoration(
                sibling,
                Decoration {
                    border: Some(gray),
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        let layer = scene
            .anchored_overlay(sibling, 104., 40., 4., Visual::Empty, false, false)
            .unwrap();
        scene.set_overflow_visible(layer, true, true).unwrap();
        let child = scene
            .append(
                layer,
                area(0., 0., 104., 40.),
                Visual::Panel(Ink::Rgb(0xffffff), 4.),
            )
            .unwrap();
        scene.set_clip_children(child, true).unwrap();
        let shadows = [
            Shadow {
                blur: 2.,
                color: Ink::Rgba(0x0000001f),
                ..Default::default()
            },
            Shadow {
                y: 8.,
                blur: 16.,
                color: Ink::Rgba(0x00000024),
                ..Default::default()
            },
        ];
        scene.set_box_shadows(child, &shadows).unwrap();
        scene.render().unwrap();
        let start = width as usize * (72. * scale) as usize;
        let initial = scene.pixels()[start..].to_vec();
        assert!(initial.iter().any(|&p| p != 0xffffff));
        for bottom in [gray, Ink::Rgb(0x000000)] {
            scene
                .set_border_colors(sibling, Some([gray, gray, bottom, gray]))
                .unwrap();
            scene.render().unwrap();
            assert!(
                scene.pixels()[start..] == initial,
                "separate border at {scale}"
            );
        }
        scene.set_overflow_visible(layer, true, false).unwrap();
        scene.render().unwrap();
        assert!(scene.pixels()[start..].iter().all(|&p| p == 0xffffff));
        scene.set_overflow_visible(layer, true, true).unwrap();
        scene.render().unwrap();
        assert!(scene.pixels()[start..] == initial);
        scene.set_box_shadows(child, &[]).unwrap();
        scene.render().unwrap();
        assert!(scene.pixels()[start..].iter().all(|&p| p == 0xffffff));
        scene.set_box_shadows(child, &shadows).unwrap();
        scene.render().unwrap();
        assert!(scene.pixels()[start..] == initial);
    }
}
