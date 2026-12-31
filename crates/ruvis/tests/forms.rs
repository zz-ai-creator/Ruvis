#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

fn add(s: &mut Scene, name: &str, role: Role, w: f32, h: f32) -> Handle {
    let n = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(w),
                    height: length(h),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.control(n, name, role).unwrap();
    n
}
fn key(s: &mut Scene, key: &str, pressed: bool) -> Option<bool> {
    s.button_key(&KeyInput {
        key: key.into(),
        pressed,
        ..Default::default()
    })
}
#[test]
fn navigation_actions_and_landmarks() {
    let mut s = Scene::new(320, 64, 1.).unwrap();
    let title = add(&mut s, "Page", Role::Heading(1), 50., 32.);
    assert!(s.control(title, "Title", Role::Heading(0)).is_err());
    assert!(s.control(title, "Title", Role::Heading(7)).is_err());
    add(&mut s, "Settings", Role::Form, 50., 32.);
    let link = add(&mut s, "Details", Role::Link, 50., 32.);
    let choice = add(&mut s, "Archive", Role::Checkbox(false), 13., 13.);
    let radio = add(&mut s, "Primary", Role::Radio(false), 13., 13.);
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(link));
    for k in ["Space", " "] {
        for edge in [true, false] {
            assert_eq!(key(&mut s, k, edge), Some(false));
        }
    }
    assert_eq!(key(&mut s, "Enter", true), Some(true));
    assert_eq!(s.dispatch(Input::Activate), Some(link));
    assert_eq!(key(&mut s, "Enter", false), Some(false));
    for h in [choice, radio] {
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(h));
        assert_eq!(key(&mut s, "Enter", true), Some(false));
        assert_eq!(key(&mut s, "Space", true), Some(false));
        assert_eq!(key(&mut s, "Space", false), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(h));
        s.set_disabled(h, true).unwrap();
        assert_ne!(s.dispatch(Input::Click(h)), Some(h));
        s.set_disabled(h, false).unwrap();
        s.dispatch(Input::Focus(h));
    }
}

fn controls(z: u32) -> (Scene, Handle, Handle, Handle) {
    let mut s = Scene::new(256 * z, 32 * z, z as f32).unwrap();
    let a = add(&mut s, "Accept", Role::Checkbox(false), 13., 13.);
    let b = add(&mut s, "Size", Role::Radio(true), 13., 13.);
    let c = add(&mut s, "Load", Role::ProgressBar, 144., 16.);
    let d = add(&mut s, "Pick", Role::Select(false), 64., 32.);
    for h in [a, b, c] {
        s.set_native_appearance(h, true).unwrap();
    }
    s.set_progress(c, Some(40.), 100.).unwrap();
    s.set_select_indicator(d, Some(Ink::Rgb(0))).unwrap();
    (s, a, c, d)
}

#[test]
fn native_vectors_keep_fractional_device_edges() {
    for scale in [1.25, 1.75] {
        let mut s = Scene::new(128, 96, scale).unwrap();
        add(&mut s, "Spacer", Role::Heading(1), 10., 12.);
        let h = add(&mut s, "Choice", Role::Checkbox(true), 12., 12.);
        s.set_native_appearance(h, true).unwrap();
        s.render().unwrap();
        // The right edge falls halfway through a pixel at both scales.
        let x = (22. * scale).floor() as usize;
        let y = (6. * scale) as usize;
        let red = (s.pixels()[y * 128 + x] >> 16) & 255;
        assert!((127..=128).contains(&red));
    }
}

#[test]
fn native_keyboard_outline_repaints_outside_the_control() {
    for (scale, size) in [(1.25, 17.), (1.75, 21.)] {
        let mut s = Scene::new(128, 96, scale).unwrap();
        add(&mut s, "Spacer", Role::Heading(1), 12., 12.);
        let h = add(&mut s, "Option", Role::Checkbox(true), size, size);
        s.set_native_appearance(h, true).unwrap();
        s.render().unwrap();
        let before = s.pixels().to_vec();
        s.dispatch(Input::Focus(h));
        s.render().unwrap();
        let left = (12. * scale) as usize;
        assert!(
            before
                .iter()
                .zip(s.pixels())
                .enumerate()
                .any(|(i, (a, b))| i % 128 < left && a != b)
        );
        s.set_focus_ring(h, false).unwrap();
        s.render().unwrap();
        assert_eq!(before, s.pixels());
    }
}

#[test]
fn indicator_state_and_damage() {
    for z in [1, 2] {
        let (mut s, a, c, d) = controls(z);
        s.render().unwrap();
        let pixel =
            |s: &Scene, x: usize, y: usize| s.pixels()[(y * 256 * z as usize + x) * z as usize];
        assert_eq!(pixel(&s, 6, 6), 0xffffff);
        assert_eq!(pixel(&s, 19, 6), 0x0075ff);
        assert_eq!(pixel(&s, 50, 8), 0x0075ff);
        assert_eq!(pixel(&s, 84, 8), 0xefefef);
        assert!(
            s.pixels()
                .chunks(256 * z as usize)
                .any(|row| row[170 * z as usize..].iter().any(|&p| p != 0xffffff))
        );
        s.set_select_indicator(d, None).unwrap();
        s.control(a, "Accept", Role::Checkbox(true)).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 3, 3), 0x0075ff);
        assert!(
            s.pixels()
                .chunks(256 * z as usize)
                .all(|row| row[170 * z as usize..].iter().all(|&p| p == 0xffffff))
        );
        s.pointer_move(4, 4);
        s.render().unwrap();
        assert_ne!(pixel(&s, 3, 3), 0x0075ff);
        s.pointer_leave();
        s.render().unwrap();
        assert_eq!(pixel(&s, 3, 3), 0x0075ff);
        s.set_disabled(a, true).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 3, 3), 0xd1d1d1);
        s.set_native_appearance(a, false).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 3, 3), 0xffffff);
        assert!(s.set_progress(c, Some(f64::NAN), 3.).is_err());
        s.set_progress(c, Some(11.), 10.).unwrap();
        assert_eq!(s.progress(c), Some((Some(10.), 10.)));
        s.set_progress(c, None, 10.).unwrap();
        s.render().unwrap();
        let before = s.pixels().to_vec();
        s.tick(s.deadline().unwrap());
        s.render().unwrap();
        assert_ne!(before, s.pixels());
        s.control(c, "Status", Role::Label).unwrap();
        assert!(s.deadline().is_none());
        assert_eq!(s.progress(c), None);
    }
}

#[cfg(all(feature = "skia-gpu", windows))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn controls_skia_gpu() {
    for z in [1, 2] {
        let (mut s, _, _, _) = controls(z);
        s.render().unwrap();
        let before = s.pixels().to_vec();
        let result = s.render_skia_gpu().unwrap();
        assert!(result.gpu_renderer.is_some());
        assert_eq!(
            s.pixels()
                .iter()
                .zip(&before)
                .filter(|(a, b)| a != b)
                .count(),
            0
        );
    }
}

#[test]
fn button_theme_preserves_backdrop_and_updates_retained_shape() {
    for scale in [1., 1.25, 1.5, 2.] {
        let w = (96. * scale) as u32;
        let h = (32. * scale) as u32;
        let mut s = Scene::with_page_grid(w, h, scale).unwrap();
        s.apply(vec![Change::Visual(
            s.root(),
            Visual::Panel(Ink::Rgb(0x292929), 0.),
        )])
        .unwrap();
        let handle = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(96.),
                        height: length(32.),
                    },
                    border: Rect::length(1.),
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xefefef), 0.),
            )
            .unwrap();
        s.control(handle, "Example", Role::Button).unwrap();
        s.set_decoration(
            handle,
            Decoration {
                border: Some(Ink::Rgb(0x767676)),
                radii: [2.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        let mut frame = |themed, disabled| {
            s.set_button_theme(handle, themed).unwrap();
            s.set_disabled(handle, disabled).unwrap();
            s.render().unwrap();
            s.pixels().to_vec()
        };
        let authored = frame(false, false);
        let normal = frame(true, false);
        let disabled = frame(true, true);
        let middle = (w * h / 2 + w / 2) as usize;
        assert_ne!(authored, normal);
        assert_eq!(normal[middle], 0xefefef);
        assert!((disabled[middle] & 255).abs_diff(119) <= 1);
        if scale == 1. {
            assert!((normal[0] & 255).abs_diff(54) <= 1);
            assert!((disabled[(w / 2) as usize] & 255).abs_diff(93) <= 1);
        }
        assert_eq!(normal, frame(true, false));
        assert_eq!(authored, frame(false, false));
        assert_eq!(authored, frame(false, true));
    }
}

#[test]
fn unrelated_opacity_preserves_themed_button_face_and_rim() {
    for scale in [1., 1.25, 1.5, 2.] {
        let w = (96. * scale) as usize;
        let h = (32. * scale) as u32;
        let samples = |opacity| {
            let mut s = Scene::with_page_grid(w as u32 + 16, h, scale).unwrap();
            s.apply(vec![Change::Visual(
                s.root(),
                Visual::Panel(Ink::Rgb(0x292929), 0.),
            )])
            .unwrap();
            let button = s
                .append(
                    s.root(),
                    Style {
                        position: Position::Absolute,
                        size: Size {
                            width: length(96.),
                            height: length(32.),
                        },
                        border: Rect::length(1.),
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0xefefef), 0.),
                )
                .unwrap();
            s.control(button, "button", Role::Button).unwrap();
            s.set_decoration(
                button,
                Decoration {
                    border: Some(Ink::Rgb(0x767676)),
                    radii: [2.; 4],
                    ..Default::default()
                },
            )
            .unwrap();
            let peer = s
                .append(
                    s.root(),
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            left: length(96.),
                            top: length(0.),
                            right: auto(),
                            bottom: auto(),
                        },
                        size: Size {
                            width: length(8.),
                            height: length(8.),
                        },
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0xff0000), 0.),
                )
                .unwrap();
            s.set_opacity(peer, opacity).unwrap();
            let mut frames = Vec::new();
            for (themed, disabled) in [
                (true, false),
                (true, true),
                (false, true),
                (false, false),
                (true, false),
            ] {
                s.set_button_theme(button, themed).unwrap();
                s.set_disabled(button, disabled).unwrap();
                s.render().unwrap();
                frames.push(
                    s.pixels()
                        .chunks_exact(w + 16)
                        .flat_map(|row| &row[..w])
                        .copied()
                        .collect::<Vec<_>>(),
                );
            }
            frames
        };
        let flat = samples(1.);
        let layered = samples(0.5);
        for (i, (a, b)) in flat.iter().zip(&layered).enumerate() {
            let changed = a.iter().zip(b).filter(|(x, y)| x != y).count();
            assert_eq!(changed, 0, "scale {scale} frame {i}");
        }
        assert!(flat[0] != flat[1] && flat[0] != flat[2]);
        assert!(layered[0] == layered[4] && layered[2] == layered[3]);
    }
}

#[test]
fn disabled_button_solid_rim_keeps_its_border_color() {
    for scale in [1, 2] {
        let width = 80 * scale;
        let mut s = Scene::new(width, 32 * scale, scale as f32).unwrap();
        s.apply(vec![Change::Visual(
            s.root(),
            Visual::Panel(Ink::Rgb(0), 0.),
        )])
        .unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(80.),
                        height: length(32.),
                    },
                    border: Rect::length(1.),
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xeeeeee), 2.),
            )
            .unwrap();
        s.control(h, "Continue", Role::Button).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0xd0d0d0)),
                ..Default::default()
            },
        )
        .unwrap();
        s.set_disabled(h, true).unwrap();
        s.render().unwrap();
        for y in 0..scale {
            assert_eq!(s.pixels()[(16 * scale * width + y) as usize], 0xd0d0d0);
            assert_eq!(s.pixels()[(y * width + width / 2) as usize], 0xd0d0d0);
        }
    }
}

#[test]
fn indicator_pixels_are_independent_of_role_and_visibility() {
    use NativeIndicator::{Checkbox, Radio};
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(64, 64, scale).unwrap();
        let h = add(&mut s, "Choice", Role::Switch(false), 16., 16.);
        s.render().unwrap();
        let empty = s.pixels().to_vec();
        for (role, indicator) in [
            (
                Role::Checkbox(false),
                Checkbox {
                    checked: false,
                    mixed: false,
                },
            ),
            (
                Role::Checkbox(true),
                Checkbox {
                    checked: true,
                    mixed: false,
                },
            ),
            (
                Role::CheckboxMixed,
                Checkbox {
                    checked: true,
                    mixed: true,
                },
            ),
            (Role::Radio(false), Radio { checked: false }),
            (Role::Radio(true), Radio { checked: true }),
        ] {
            s.control(h, "Choice", role).unwrap();
            s.set_native_appearance(h, true).unwrap();
            s.render().unwrap();
            let expected = s.pixels().to_vec();
            assert_ne!(expected, empty);
            s.set_visibility(h, Some(false)).unwrap();
            s.control(h, "Choice", Role::Switch(false)).unwrap();
            s.set_native_indicator(h, Some(indicator)).unwrap();
            assert_eq!(s.semantics(h), None);
            s.render().unwrap();
            assert_eq!(s.pixels(), empty);
            s.set_visibility(h, None).unwrap();
            for checked in [false, true] {
                s.control(h, "Choice", Role::Switch(checked)).unwrap();
                s.render().unwrap();
                assert_eq!(s.pixels(), expected);
                assert_eq!(s.semantics(h), Some(("Choice", &Role::Switch(checked))));
            }
            assert!(s.set_native_appearance(h, true).is_err());
            s.set_native_indicator(h, None).unwrap();
            s.render().unwrap();
            assert_eq!(s.pixels(), empty);
            assert_eq!(s.semantics(h), Some(("Choice", &Role::Switch(true))));
        }
        s.remove(h).unwrap();
        assert!(s.set_native_indicator(h, None).is_err());
    }
}
