#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

#[test]
fn rounded_replay_matches_fresh_pixels_after_movement_and_rim_changes() {
    for dpi in [1., 1.25, 2.] {
        for rotated in [false, true] {
            let style = |x| Style {
                position: Position::Absolute,
                inset: Rect {
                    left: length(x),
                    top: length(15.),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(28.),
                    height: length(if rotated { 19. } else { 28. }),
                },
                border: Rect::length(if rotated { 0. } else { 1. }),
                ..Default::default()
            };
            let build = |x| {
                let mut scene = Scene::new(280, 140, dpi).unwrap();
                let ink = Ink::Rgb(0x306c90);
                let node = scene
                    .append(
                        scene.root(),
                        style(x),
                        Visual::Panel(ink, if rotated { 4. } else { 14. }),
                    )
                    .unwrap();
                if rotated {
                    scene.set_panel_subpixel(node, true).unwrap();
                    scene
                        .set_transform(
                            node,
                            Affine {
                                degrees: 29.,
                                ..Default::default()
                            },
                        )
                        .unwrap();
                } else {
                    scene
                        .set_decoration(
                            node,
                            Decoration {
                                border: Some(ink),
                                ..Default::default()
                            },
                        )
                        .unwrap();
                }
                (scene, node)
            };
            let (mut live, node) = build(12.);
            live.render().unwrap();
            for (x, separate) in [(44.25, true), (21.5, false), (12., true)] {
                live.apply(vec![Change::Layout(node, Box::new(style(x)))])
                    .unwrap();
                let (mut full, fresh) = build(x);
                if !rotated {
                    live.set_separate_border_paint(node, separate).unwrap();
                    full.set_separate_border_paint(fresh, separate).unwrap();
                }
                let damage = live.render().unwrap().damage.unwrap();
                assert_ne!(damage.edges(), [0, 0, 280, 140]);
                full.render().unwrap();
                assert!(
                    live.pixels() == full.pixels(),
                    "dpi={dpi} x={x} rotated={rotated}"
                );
            }
        }
    }
}
