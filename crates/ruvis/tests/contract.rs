#![cfg(feature = "ui-core")]
use ruvis::ui::{
    CAPABILITIES, CONTRACT_VERSION, Change, Error, Event, Ink, Input, Role, Scene, Visual,
    taffy::prelude::*,
};
fn tile(color: u32) -> Visual {
    Visual::Panel(Ink::Rgb(color), 0.)
}
#[test]
fn scene_capacity_is_a_bounded_hint_including_the_root() {
    assert!(CAPABILITIES.contains(&("scene", 1)));
    assert!(CAPABILITIES.contains(&("scene-capacity", 1)));
    for count in [32_769, usize::MAX] {
        assert!(matches!(
            Scene::with_capacity(8, 4, 2., count),
            Err(Error::Invalid)
        ));
    }
    assert!(matches!(
        Scene::with_capacity(0, 4, 2., 16),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        Scene::with_capacity(8000, 8000, 1., 16),
        Err(Error::Surface)
    ));
    fn frame(mut scene: Scene) -> Vec<u32> {
        let root = scene.root();
        assert_eq!(scene.child_order(root).unwrap().count(), 0);
        for i in 0..4 {
            scene
                .append(
                    root,
                    Style {
                        size: Size::length(1.),
                        ..Default::default()
                    },
                    tile(0x123456 + i),
                )
                .unwrap();
        }
        scene.render().unwrap();
        scene.pixels().to_vec()
    }
    let original = frame(Scene::new(8, 4, 2.).unwrap());
    assert_eq!(original[0], 0x123456);
    for count in [0, 1, 5, 64] {
        assert_eq!(
            frame(Scene::with_capacity(8, 4, 2., count).unwrap()),
            original
        );
    }
}
#[test]
fn versioned_scene_and_pixel_snapshot() {
    assert_eq!(CONTRACT_VERSION, 1);
    assert!(CAPABILITIES.contains(&("motion-tracks", 1)));
    assert!(CAPABILITIES.contains(&("motion-translate3d-zero", 1)));
    assert!(CAPABILITIES.contains(&("motion-finish", 1)));
    assert_eq!(
        CAPABILITIES.contains(&("frame-hook", 1)),
        cfg!(feature = "window")
    );
    assert_eq!(
        CAPABILITIES.contains(&("frame-pixels", 1)),
        cfg!(feature = "window")
    );
    assert_eq!(
        CAPABILITIES.contains(&("desktop", 1)),
        cfg!(feature = "window")
    );
    let mut s = Scene::new(8, 4, 2.).unwrap();
    let a = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(2.),
                    height: length(2.),
                },
                ..Default::default()
            },
            tile(0x123456),
        )
        .unwrap();
    s.control(a, "Run", Role::Button).unwrap();
    assert!(s.snapshot().is_none());
    s.render().unwrap();
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.version, 1);
    assert_eq!(snap.size, [8, 4]);
    assert_eq!(snap.views.len(), 2);
    let first = &snap.views[1];
    assert_eq!(first.draw.bounds.edges(), [0, 0, 4, 4]);
    assert_eq!(first.control, Some(("Run".into(), Role::Button)));
    let pixels = [
        0x123456, 0x123456, 0x123456, 0x123456, 0xffffff, 0xffffff, 0xffffff, 0xffffff,
    ]
    .repeat(4);
    assert_eq!(s.pixels(), pixels);
    s.apply(vec![Change::Visual(a, tile(0))]).unwrap();
    assert!(s.snapshot().is_none());
    assert_eq!(s.render().unwrap().damage, Some(first.draw.clip));
    assert_eq!(s.snapshot().unwrap(), snap);
    assert_ne!(s.pixels(), pixels);
    assert_eq!(s.records().count(), 0);
}
#[test]
fn ordered_input_activation_and_writes() {
    let mut s = Scene::new(100, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size::length(40.),
                ..Default::default()
            },
            tile(1),
        )
        .unwrap();
    s.control(h, "Run", Role::Button).unwrap();
    s.render().unwrap();
    s.trace(16);
    s.dispatch(Input::Down(3, 4));
    assert_eq!(s.dispatch(Input::Up(3, 4)), Some(h));
    s.apply(vec![Change::Visual(h, tile(2)), Change::Accent(42)])
        .unwrap();
    let damage = s.render().unwrap().damage.unwrap();
    let expected = [
        Event::Input(Input::Down(3, 4)),
        Event::Focus(Some(h)),
        Event::Input(Input::Up(3, 4)),
        Event::Activate(h),
        Event::Visual(h),
        Event::Accent(42),
        Event::Frame(damage),
    ];
    let records = s.drain_records().collect::<Vec<_>>();
    assert_eq!(records.len(), expected.len());
    for (i, (r, event)) in records.iter().zip(expected).enumerate() {
        assert_eq!((r.sequence, r.event), (i as u64 + 1, event));
    }
    #[cfg(feature = "text-input")]
    {
        use ruvis::ui::Edit;
        s.trace(2);
        s.text_field(h, "Title", "sample").unwrap();
        s.edit(Edit::Preedit("draft".into(), None));
        assert_eq!(s.records().last().unwrap().event, Event::SetText(h));
        s.edit(Edit::Commit("!".into()));
        let log = s.drain_records().collect::<Vec<_>>();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].sequence, 2);
        assert_eq!(log[1].event, Event::Edited(h));
        s.render().unwrap();
        assert_eq!(
            s.snapshot().unwrap().views[1].value.as_deref(),
            Some("sample!")
        );
    }
}
#[test]
fn delayed_batch_after_slot_reuse_is_atomic() {
    let mut s = Scene::new(16, 16, 1.).unwrap();
    let old = s.append(s.root(), Style::default(), tile(1)).unwrap();
    let delayed = move || vec![Change::Accent(0), Change::Visual(old, tile(9))];
    s.remove(old).unwrap();
    let new = s.append(s.root(), Style::default(), tile(2)).unwrap();
    assert_ne!(old, new);
    s.render().unwrap();
    let before = s.snapshot().unwrap();
    s.trace(8);
    assert_eq!(s.apply(delayed()), Err(Error::Stale));
    assert_eq!(s.snapshot().unwrap(), before);
    assert_eq!(s.records().count(), 0);
    assert!(matches!(
        s.properties(new).unwrap().0,
        Visual::Panel(Ink::Rgb(2), _)
    ));
}

#[test]
fn editor_capabilities_follow_build_features() {
    for (name, enabled) in [
        ("editor", cfg!(feature = "text-input")),
        ("editor-window", cfg!(feature = "large-editor")),
        ("edit-preview", cfg!(feature = "text-input")),
        ("text-selection", true),
    ] {
        assert_eq!(CAPABILITIES.contains(&(name, 1)), enabled, "{name}");
    }
    let mut scene = Scene::new(160, 80, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style::default(),
            Visual::Text("Label".into(), 14., 400, Ink::Accent),
        )
        .unwrap();
    scene.set_selectable(h, true).unwrap();
    #[cfg(feature = "text-input")]
    {
        let a = scene
            .append(scene.root(), Style::default(), Visual::Empty)
            .unwrap();
        scene.text_area(a, "Notes", "a\nb").unwrap();
        #[cfg(feature = "large-editor")]
        scene.set_editor_window(a, true).unwrap();
        assert_eq!(scene.editor(a).unwrap().text(), "a\nb");
    }
    scene.render().unwrap();
}

#[test]
fn selectable_label_copies_without_an_editor() {
    use ruvis::ui::{Clipboard, ClipboardCommand, MemoryClipboard, Transfer};
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style::default(),
            Visual::Text("Label".into(), 14., 400, Ink::Accent),
        )
        .unwrap();
    s.set_selectable(h, true).unwrap();
    s.render().unwrap();
    s.select_text((h, 1), (h, 4)).unwrap();
    let mut clipboard = MemoryClipboard::default();
    assert!(
        s.dispatch_clipboard(ClipboardCommand::Copy, &mut clipboard)
            .unwrap()
    );
    assert!(matches!(clipboard.read("text/plain"),Ok(Transfer::Text(text)) if text=="abe"));
    for cmd in [ClipboardCommand::Cut, ClipboardCommand::Paste] {
        assert!(!s.dispatch_clipboard(cmd, &mut clipboard).unwrap());
    }
    assert_eq!(s.selected_text(""), "abe");
}

#[test]
fn disabled_button_preserves_raw_leaf_without_default_activation() {
    use ruvis::ui::{Contact, PointerDevice, PointerPhase, RawInput, RawReply};
    use std::{cell::Cell, rc::Rc};
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(200, 120, scale).unwrap();
        let box_style = |w, h| Style {
            size: Size {
                width: length(w),
                height: length(h),
            },
            ..Default::default()
        };
        let b = s
            .append(s.root(), box_style(96., 32.), tile(0xffffff))
            .unwrap();
        s.control(b, "Save", Role::Button).unwrap();
        let leaf = s
            .append(
                b,
                box_style(48., 20.),
                Visual::Text("Save".into(), 14., 400, Ink::Accent),
            )
            .unwrap();
        let raw = Rc::new(Cell::new(None));
        let received = raw.clone();
        s.on_raw_input(move |_, event| {
            if let RawInput::Pointer { hit, .. } = event {
                received.set(*hit)
            }
            RawReply::default()
        });
        let activated = Rc::new(Cell::new(0));
        let count = activated.clone();
        s.on_activation_preview(move |_, target, _, _| {
            assert_eq!(target, b);
            count.set(count.get() + 1);
            false
        });
        for (disabled, midway) in [(true, false), (false, true), (false, false)] {
            for (x, expected) in [(8, leaf), ((80. * scale) as i32, b)] {
                s.set_disabled(b, disabled).unwrap();
                s.render().unwrap();
                assert_eq!(s.hit_test(x, 8), (!disabled).then_some(b));
                s.trace(16);
                activated.set(0);
                for (phase, input) in [
                    (PointerPhase::Start, Input::Down(x, 8)),
                    (PointerPhase::End, Input::Up(x, 8)),
                ] {
                    raw.set(None);
                    assert!(!s.preview_pointer(
                        Contact {
                            id: 1,
                            phase,
                            device: PointerDevice::Mouse,
                            position: [x as f64, 8.],
                            pressure: None,
                            tilt: None
                        },
                        0,
                        Default::default()
                    ));
                    assert_eq!(raw.get(), Some(expected));
                    let result = s.dispatch(input);
                    if phase == PointerPhase::Start {
                        if midway {
                            s.set_disabled(b, true).unwrap();
                        }
                    } else {
                        assert_eq!(result, (!disabled && !midway).then_some(b));
                    }
                }
                let clicks = usize::from(!disabled && !midway);
                assert_eq!(activated.get(), clicks);
                assert_eq!(
                    s.drain_records()
                        .filter(|r| matches!(r.event, Event::Activate(_)))
                        .count(),
                    clicks
                );
            }
        }
    }
}
