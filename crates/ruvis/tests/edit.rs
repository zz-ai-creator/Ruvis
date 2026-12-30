#![cfg(feature = "ui")]
use ruvis::ui::{Edit::*, Editor, Ink, Input, Scene, Visual, taffy::prelude::*};

#[test]
fn single_line_scroll_width_tracks_value_and_padding_but_not_hint_or_border() {
    use ruvis::ui::taffy::Direction;
    for z in [1., 1.25, 2.] {
        for direction in [Direction::Ltr, Direction::Rtl] {
            let mut s = Scene::new(480, 180, z).unwrap();
            let mut widths = vec![];
            for pad in [0., 3.] {
                let h = s
                    .append(
                        s.root(),
                        Style {
                            direction,
                            size: Size {
                                width: length(60.),
                                height: length(32.),
                            },
                            border: length(2.),
                            padding: length(pad),
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0xffffff), 0.),
                    )
                    .unwrap();
                let long = "Wide label for the single line input";
                s.text_field(h, "Field", long).unwrap();
                s.set_editor_layout_padding(h, true).unwrap();
                s.render().unwrap();
                let width = s.scroll_width(h).unwrap().unwrap();
                assert!(width > 120., "{width}");
                widths.push(width);
                s.set_editor_value(h, "").unwrap();
                s.set_editor_placeholder(h, Some(long.into()), Ink::Rgb(0x888888))
                    .unwrap();
                s.render().unwrap();
                assert_eq!(s.scroll_width(h).unwrap(), Some(56.));
            }
            assert!((widths[1] - widths[0] - 6.).abs() < 0.01);
        }
    }
}

#[test]
fn controlled_correction_is_one_history_group_and_preserves_the_caret() {
    for multi in [false, true] {
        let mut s = Scene::new(320, 90, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(180.),
                        height: length(48.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        if multi {
            s.text_area(h, "Name", "AB").unwrap();
        } else {
            s.text_field(h, "Name", "AB").unwrap();
        }
        s.set_editor_controlled(h, true).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(h));
        assert_eq!(s.focused(), Some(h));
        s.edit(Home(false));
        for (cmd, expected, accepted) in [
            (Type("c".into()), "cAB", "CAB"),
            (Type("d".into()), "CdAB", "CDAB"),
            (Undo, "AB", "AB"),
            (Redo, "CDAB", "CDAB"),
            (Paste("ß".into()), "CDßAB", "CDSSAB"),
            (Commit("x".into()), "CDSSxAB", "CDSSAB"),
            (Undo, "CDAB", "CDAB"),
        ] {
            s.edit(cmd);
            assert_eq!(s.editor(h).unwrap().text(), expected);
            assert_eq!(
                s.reconcile_editor(h, accepted).unwrap(),
                expected != accepted
            );
            assert_eq!(s.editor(h).unwrap().text(), accepted);
            assert_eq!(s.focused(), Some(h));
        }
        s.edit(All);
        for _ in 0..2 {
            s.edit(Paste("x".into()));
            assert!(s.reconcile_editor(h, "CDAB").unwrap());
            assert_eq!(s.editor(h).unwrap().selected(), "CDAB");
        }
        s.edit(Redo);
        assert_eq!(s.editor(h).unwrap().text(), "CDSSAB");
        s.reconcile_editor(h, "CDSSAB").unwrap();
        s.edit(Undo);
        s.reconcile_editor(h, "CDSSAB").unwrap();
        s.edit(Undo);
        assert_eq!(s.editor(h).unwrap().text(), "CDAB");
    }
}

#[test]
fn controlled_composition_and_external_reset_have_separate_histories() {
    let mut s = Scene::new(320, 90, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(180.),
                    height: length(48.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_area(h, "Message", "old").unwrap();
    s.set_editor_controlled(h, true).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    assert_eq!(s.focused(), Some(h));
    s.edit(All);
    s.edit(Preedit("ni".into(), None));
    assert!(!s.reconcile_editor(h, "old").unwrap());
    assert_eq!(s.editor(h).unwrap().display(), "ni");
    s.edit(Commit("你".into()));
    s.reconcile_editor(h, "你好\n").unwrap();
    s.edit(Type("x".into()));
    assert_eq!(s.editor(h).unwrap().text(), "你好\nx");
    s.reconcile_editor(h, "你好\n").unwrap();
    s.edit(Undo);
    assert_eq!(s.editor(h).unwrap().selected(), "old");
    s.reconcile_editor(h, "old").unwrap();
    s.reconcile_editor(h, "new").unwrap();
    s.edit(Redo);
    assert_eq!(s.editor(h).unwrap().text(), "new");
    assert!(s.reconcile_editor(s.root(), "").is_err());
}

#[test]
fn provisional_text_preserves_selection_and_undo() {
    for (draft, result) in [
        ("nihao", "\u{4f60}\u{597d}"),
        ("\u{306b}\u{307b}\u{3093}", "\u{65e5}\u{672c}"),
        ("\u{1112}\u{1161}\u{11ab}", "\u{d55c}"),
    ] {
        let mut e = Editor::new("before");
        e.apply(All);
        e.apply(Preedit(draft.into(), Some((0, draft.len()))));
        assert_eq!(e.display(), draft);
        assert_eq!(e.text(), "before");
        e.apply(Cancel);
        assert_eq!(e.selected(), "before");
        e.apply(Preedit(draft.into(), None));
        e.apply(Preedit(String::new(), None));
        e.apply(Commit(result.into()));
        assert_eq!(e.text(), result);
        e.apply(Undo);
        assert_eq!(e.selected(), "before");
        e.apply(Redo);
        assert_eq!(e.text(), result);
        e.apply(Undo);
        e.apply(Commit("new".into()));
        e.apply(Redo);
        assert_eq!(e.text(), "new");
    }
}
#[test]
fn movement_and_deletion_use_clusters() {
    let mut e = Editor::new("Ae\u{301}\u{1f469}\u{200d}\u{1f4bb}");
    e.apply(Left(true));
    assert_eq!(e.selected(), "\u{1f469}\u{200d}\u{1f4bb}");
    e.apply(Delete);
    e.apply(Backspace);
    assert_eq!(e.text(), "A");
    e.apply(Home(false));
    e.apply(Right(true));
    assert_eq!(e.selected(), "A");
    e.apply(Commit("B\nC\r\t".into()));
    assert_eq!(e.text(), "BC");
    e.apply(Home(false));
    e.apply(Delete);
    assert_eq!(e.text(), "C");
}
#[test]
fn preedit_offsets_are_absolute_directed_and_preserve_the_committed_selection() {
    let mut e = Editor::new("😀ab!");
    e.apply(Left(false));
    e.apply(Left(true));
    e.apply(Left(true));
    assert_eq!(e.selection_offsets(), [6, 4]);
    assert_eq!(e.preedit_offsets(), None);
    e.apply(Preedit("候😀x".into(), Some((7, 3))));
    assert_eq!(e.display_text(), "😀候😀x!");
    assert_eq!(e.preedit_offsets(), Some(([4, 12], Some([11, 7]))));
    e.apply(Preedit("你".into(), Some((3, 3))));
    assert_eq!(e.preedit_offsets(), Some(([4, 7], Some([7, 7]))));
    e.apply(Preedit("你".into(), Some((1, 3))));
    assert_eq!(e.preedit_offsets(), Some(([4, 7], None)));
    e.apply(Preedit("ni".into(), None));
    assert_eq!(e.preedit_offsets(), Some(([4, 6], None)));
    assert_eq!(e.selection_offsets(), [6, 4]);
    e.apply(Cancel);
    assert_eq!(e.preedit_offsets(), None);
    assert_eq!(e.text(), "😀ab!");
}

#[test]
fn preedit_offsets_show_previous_range_to_preview_and_hide_protected_text() {
    use std::{cell::RefCell, rc::Rc};
    let mut s = Scene::new(180, 64, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(160.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.text_field(h, "Field", "A").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    s.on_edit_preview(move |scene, target, _| {
        log.borrow_mut()
            .push(scene.editor(target).unwrap().preedit_offsets());
        false
    });
    s.edit(Preedit("abc".into(), None));
    s.edit(Preedit("你好".into(), Some((0, 3))));
    s.edit(Commit("你".into()));
    assert_eq!(
        &*seen.borrow(),
        &[None, Some(([1, 4], None)), Some(([1, 7], Some([1, 4])))]
    );
    assert_eq!(s.editor(h).unwrap().preedit_offsets(), None);
    s.set_password(h, true).unwrap();
    s.edit(Preedit("秘密".into(), Some((0, 6))));
    let e = s.editor(h).unwrap();
    assert!(e.composing());
    assert_eq!(e.preedit_offsets(), None);
}

#[test]
fn field_render_scroll_focus_and_disposal() {
    let mut s = Scene::new(320, 90, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(140.),
                    height: length(42.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xeeeeee), 4.),
        )
        .unwrap();
    s.text_field(h, "Name", "Studio").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    s.render().unwrap();
    let start = s.caret_area().unwrap();
    s.edit(Home(false));
    s.render().unwrap();
    assert!(s.caret_area().unwrap()[0] < start[0]);
    s.place_caret(139, true);
    assert_eq!(s.editor(h).unwrap().selected(), "Studio");
    s.edit(Preedit("\u{65e5}\u{672c}".into(), Some((0, 3))));
    let frame = s.render().unwrap();
    assert_eq!(frame.damage, s.bounds(h).unwrap());
    assert_eq!(frame.measurements, 0);
    assert_eq!(frame.rasterized, 1);
    s.dispatch(Input::Blur);
    s.render().unwrap();
    assert!(s.caret_area().is_none());
    assert_eq!(s.editor(h).unwrap().display(), "Studio");
    s.dispatch(Input::Focus(h));
    s.edit(All);
    s.edit(Commit("xyz".repeat(50)));
    s.render().unwrap();
    assert!(s.caret_area().unwrap()[0] < 140);
    s.edit(All);
    s.edit(Delete);
    s.render().unwrap();
    assert_eq!(s.caret_area().unwrap()[0], 10);
    s.edit(Preedit("\u{65e5}".into(), Some((1, usize::MAX))));
    s.render().unwrap();
    s.remove(h).unwrap();
    assert!(!s.edit(Commit("late".into())));
    assert!(s.editor(h).is_none());
}

#[test]
fn tab_entry_selects_single_line_text_without_changing_pointer_or_multiline_behavior() {
    let mut s = Scene::new(480, 60, 1.).unwrap();
    let [first, second, multi] = [0., 160., 320.].map(|x| {
        s.append(
            s.root(),
            Style {
                position: Position::Absolute,
                inset: Rect {
                    left: length(x),
                    top: length(0.),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(150.),
                    height: length(42.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap()
    });
    let value = "A\u{4e2d}e\u{301}";
    s.text_field(first, "First", value).unwrap();
    s.text_field(second, "Second", "Next").unwrap();
    s.text_area(multi, "Notes", "Multiple").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(first));
    assert_eq!(s.editor(first).unwrap().selected(), "");
    s.dispatch(Input::Tab(false));
    assert_eq!(s.editor(second).unwrap().selected(), "Next");
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(first));
    assert_eq!(s.editor(first).unwrap().selected(), value);
    s.render().unwrap();
    assert!(s.pixels().contains(&0x3367d1));
    s.edit(Commit("X".into()));
    assert_eq!(s.editor(first).unwrap().text(), "X");
    s.edit(Undo);
    assert_eq!(s.editor(first).unwrap().text(), value);
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(multi));
    assert_eq!(s.editor(multi).unwrap().selected(), "");
    s.render().unwrap();
    s.dispatch(Input::Down(11, 20));
    s.dispatch(Input::Up(11, 20));
    assert_eq!(s.focused(), Some(first));
    assert_eq!(s.editor(first).unwrap().selected(), "");
    s.dispatch(Input::Blur);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.editor(first).unwrap().selected(), value);
}

#[test]
fn hints_are_visual_only_and_read_only_preserves_selection_and_history() {
    let mut s = Scene::new(240, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(200.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0), 0.),
        )
        .unwrap();
    s.text_field(h, "Name", "").unwrap();
    s.set_editor_placeholder(h, Some("HHHH".into()), Ink::Rgb(0xff0000))
        .unwrap();
    s.set_editor_color(h, Ink::Rgb(0xffffff)).unwrap();
    s.set_invalid(h, true).unwrap();
    s.render().unwrap();
    let has_hint = |s: &Scene| s.pixels().iter().any(|p| *p > 0x800000 && *p & 0xffff == 0);
    assert!(has_hint(&s));
    assert_eq!(s.accessible_value(h), Some(""));
    s.dispatch(Input::Down(42, 20));
    s.dispatch(Input::Up(42, 20));
    assert_eq!(s.editor(h).unwrap().position(), 0);
    s.edit(All);
    assert_eq!(s.editor(h).unwrap().selected(), "");
    s.edit(Preedit("draft".into(), None));
    s.render().unwrap();
    assert!(!has_hint(&s));
    s.set_editor_read_only(h, true).unwrap();
    s.render().unwrap();
    assert!(has_hint(&s));
    assert!(!s.editor(h).unwrap().composing());
    let snap = s.snapshot().unwrap();
    let view = snap.views.iter().find(|v| v.draw.node == h).unwrap();
    assert_eq!(view.value.as_deref(), Some(""));
    assert_eq!(view.placeholder.as_deref(), Some("HHHH"));
    assert!(view.read_only && view.invalid);
    assert!(!s.control_state(h).unwrap().disabled);
    s.set_editor_read_only(h, false).unwrap();
    s.edit(Commit("A".into()));
    s.edit(Commit("B".into()));
    s.render().unwrap();
    assert!(!has_hint(&s));
    s.set_editor_read_only(h, true).unwrap();
    s.dispatch(Input::Blur);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(h));
    assert_eq!(s.editor(h).unwrap().selected(), "AB");
    for cmd in [
        Preedit("x".into(), None),
        Commit("x".into()),
        Backspace,
        Delete,
        Undo,
        Redo,
    ] {
        s.edit(cmd);
        let e = s.editor(h).unwrap();
        assert_eq!(e.text(), "AB");
        assert_eq!(e.selected(), "AB");
        assert!(!e.composing());
    }
    s.edit(Home(false));
    s.edit(Right(true));
    assert_eq!(s.editor(h).unwrap().selected(), "A");
    s.set_editor_read_only(h, false).unwrap();
    s.edit(Undo);
    assert_eq!(s.editor(h).unwrap().text(), "A");
    s.edit(Undo);
    s.set_invalid(h, false).unwrap();
    s.set_editor_placeholder(h, None, Ink::Accent).unwrap();
    s.render().unwrap();
    assert!(!s.is_invalid(h));
    assert_eq!(s.editor(h).unwrap().placeholder(), None);
    assert!(!has_hint(&s));
}

#[test]
fn selection_composites_over_the_current_surface_and_preserves_unselected_ink() {
    use ruvis::ui::{Change, TextStyle};
    for k in [1, 2] {
        let mut s = Scene::new(240 * k, 48 * k, k as f32).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(220.),
                        height: length(40.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        s.text_field(h, "Value", "HHHH").unwrap();
        s.set_editor_color(h, Ink::Rgb(0xff0000)).unwrap();
        s.set_editor_font(h, 20., 700).unwrap();
        s.set_text_style(
            h,
            TextStyle {
                line_height: Some(28.),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        s.set_focus_ring(h, false).unwrap();
        for (bg, expected) in [
            (0xffffff, 0x3367d1),
            (0x292929, 0x083ca6),
            (0, 0x00349e),
            (0x222222, 0x073ba5),
        ] {
            s.apply(vec![Change::Visual(
                s.root(),
                Visual::Panel(Ink::Rgb(bg), 0.),
            )])
            .unwrap();
            s.render().unwrap();
            assert_eq!(s.editor(h).unwrap().selected(), "HHHH");
            assert_eq!(s.pixels()[((7 * 240 * k + 11) * k) as usize], expected);
            assert!(!s.pixels().contains(&0xff0000));
            assert!(s.pixels().contains(&0xffffff));
        }
        s.edit(Home(false));
        s.edit(Right(true));
        s.render().unwrap();
        assert_eq!(s.editor(h).unwrap().selected(), "H");
        assert!(s.pixels().contains(&0xffffff));
        assert!(s.pixels().contains(&0xff0000));
        s.dispatch(Input::Blur);
        s.render().unwrap();
        assert!(!s.pixels().contains(&0x073ba5));
        assert!(s.pixels().contains(&0xff0000));
    }
}

#[test]
fn keyboard_history_groups_typing_until_navigation_or_replacement() {
    let mut e = Editor::new("");
    for op in [Type("A".into()), Type("B".into()), Right(false)] {
        e.apply(op);
    }
    e.apply(Undo);
    assert_eq!(e.text(), "");
    e.apply(Redo);
    assert_eq!(e.text(), "AB");
    e.apply(Left(false));
    e.apply(Type("é".into()));
    e.apply(Type("🙂".into()));
    assert_eq!(e.text(), "Aé🙂B");
    e.apply(Undo);
    assert_eq!(e.text(), "AB");
    e.apply(All);
    e.apply(Type("C".into()));
    e.apply(Type("D".into()));
    e.apply(Redo);
    assert_eq!(e.text(), "CD");
    e.apply(Undo);
    assert_eq!(e.selected(), "AB");
    e.apply(Undo);
    assert_eq!(e.text(), "");
    e.apply(Redo);
    e.apply(Redo);
    assert_eq!(e.text(), "CD");
    e.apply(Type("E".into()));
    e.apply(Undo);
    assert_eq!(e.text(), "CD");
}

#[test]
fn clipboard_and_composition_have_independent_history() {
    let mut e = Editor::new("");
    for op in [
        Type("a".into()),
        Paste("b".into()),
        Type("c".into()),
        Preedit("ni".into(), None),
        Commit("你".into()),
        Type("x".into()),
        Left(true),
        Cut,
        Type("y".into()),
    ] {
        e.apply(op);
    }
    assert_eq!(e.text(), "abc你y");
    for expected in ["abc你", "abc你x", "abc你", "abc", "ab", "a", ""] {
        e.apply(Undo);
        assert_eq!(e.text(), expected);
    }
    for expected in ["a", "ab", "abc", "abc你", "abc你x", "abc你", "abc你y"] {
        e.apply(Redo);
        assert_eq!(e.text(), expected);
    }
}

#[test]
fn typing_history_breaks_on_focus_change_and_deletion() {
    let mut s = Scene::new(160, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(140.),
                    height: length(32.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.text_field(h, "Name", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    s.edit(Type("A".into()));
    s.edit(Type("B".into()));
    s.dispatch(Input::Activate);
    s.edit(Undo);
    assert_eq!(s.editor(h).unwrap().text(), "");
    s.edit(Redo);
    assert_eq!(s.editor(h).unwrap().text(), "AB");
    s.edit(Type("C".into()));
    s.dispatch(Input::Blur);
    s.dispatch(Input::Focus(h));
    s.edit(Type("D".into()));
    s.edit(Undo);
    assert_eq!(s.editor(h).unwrap().text(), "ABC");
    s.edit(Backspace);
    s.edit(Backspace);
    s.edit(Type("E".into()));
    assert_eq!(s.editor(h).unwrap().text(), "AE");
    s.edit(Undo);
    assert_eq!(s.editor(h).unwrap().text(), "ABC");
    s.edit(Undo);
    assert_eq!(s.editor(h).unwrap().text(), "AB");
}

#[cfg(windows)]
#[test]
fn stretched_field_recomputes_baseline_at_unchanged_bounds() {
    use ruvis::ui::{Change, TextStyle};
    for z in [1, 2] {
        let mut s = Scene::new(128 * z, 30 * z, z as f32).unwrap();
        let style = |height| Style {
            size: Size {
                width: length(128.),
                height,
            },
            align_self: Some(AlignSelf::STRETCH),
            ..Default::default()
        };
        let h = s
            .append(
                s.root(),
                style(auto()),
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        s.text_field(h, "Field", "HHHH").unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_font(h, 14., 400).unwrap();
        s.set_editor_subpixel(h, true).unwrap();
        s.set_text_style(
            h,
            TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let bounds = s.layout_bounds(h).unwrap();
        assert_eq!(bounds, Some([0., 0., 128., 30.]));
        let line = |s: &Scene| {
            s.pixels()
                .chunks_exact(128 * z as usize)
                .position(|row| row.iter().any(|p| *p != 0xffffff))
                .unwrap()
        };
        assert_eq!(line(&s), 10 * z as usize);
        let before = s.pixels().to_vec();
        s.apply(vec![Change::Layout(h, Box::new(style(length(30.))))])
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(h).unwrap(), bounds);
        assert_eq!(line(&s), 11 * z as usize);
        s.apply(vec![Change::Layout(h, Box::new(style(auto())))])
            .unwrap();
        s.render().unwrap();
        assert!(s.pixels() == before);
    }
}

#[cfg(windows)]
#[test]
fn fractional_editor_origin_updates_cached_text_and_hint() {
    use ruvis::ui::{Change, TextStyle};
    for z in [1, 2] {
        for value in ["Field", ""] {
            let mut s = Scene::new(128 * z, 40 * z, z as f32).unwrap();
            let style = |x| Style {
                position: Position::Absolute,
                inset: Rect {
                    left: length(x),
                    top: length(0.),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(110.),
                    height: length(30.),
                },
                padding: Rect::length(4.),
                ..Default::default()
            };
            let h = s
                .append(s.root(), style(8.), Visual::Panel(Ink::Rgba(0), 0.))
                .unwrap();
            s.text_field(h, "Field", value).unwrap();
            s.set_editor_placeholder(h, Some("Hint".into()), Ink::Rgb(0x707070))
                .unwrap();
            s.set_editor_layout_padding(h, true).unwrap();
            s.set_editor_font(h, 14., 400).unwrap();
            s.set_editor_subpixel(h, true).unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    families: vec!["Segoe UI".into()],
                    line_height: Some(20.),
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            let original = s.pixels().to_vec();
            s.apply(vec![Change::Layout(h, Box::new(style(7.5)))])
                .unwrap();
            s.render().unwrap();
            assert!(s.pixels() != original);
            if z == 2 {
                for (a, b) in original.chunks_exact(256).zip(s.pixels().chunks_exact(256)) {
                    assert_eq!(&a[1..], &b[..255]);
                }
            }
            s.apply(vec![Change::Layout(h, Box::new(style(8.)))])
                .unwrap();
            s.render().unwrap();
            assert!(s.pixels() == original);
        }
    }
}

#[test]
fn word_and_paragraph_clicks() {
    let mut s = Scene::new(300, 120, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(240.),
                    height: length(100.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_area(h, "editor", "Alpha beta\nGamma").unwrap();
    s.render().unwrap();
    let t = std::time::Instant::now();
    for expected in ["", "Alpha", "Alpha beta\n"] {
        s.dispatch_at(Input::Down(19, 15), t);
        s.dispatch_at(Input::Up(19, 15), t);
        assert_eq!(s.editor(h).unwrap().selected(), expected);
    }
}

#[test]
fn holding_below_field_extends_selection() {
    let mut s = Scene::new(300, 120, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(240.),
                    height: length(90.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_area(h, "editor", &"words go here\n".repeat(40))
        .unwrap();
    s.set_editor_selection(h, 0, 0).unwrap();
    s.render().unwrap();
    let t = std::time::Instant::now();
    s.dispatch_at(Input::Down(17, 15), t);
    s.set_clock_time(Some(t));
    s.pointer_move(50, 96);
    s.place_caret_at(50, 96, true);
    s.render().unwrap();
    let n = s.editor(h).unwrap().selected().len();
    assert!(n > 0);
    assert_eq!(s.deadline(), Some(t + std::time::Duration::from_millis(16)));
    s.tick(t + std::time::Duration::from_millis(50));
    s.render().unwrap();
    assert!(s.editor(h).unwrap().selected().len() > n);
    s.dispatch(Input::Up(50, 96));
    let n = s.editor(h).unwrap().selected().len();
    s.tick(t + std::time::Duration::from_millis(100));
    assert_eq!(s.editor(h).unwrap().selected().len(), n);
}

#[cfg(feature = "large-editor")]
fn page(text: &str, window: bool, scale: f32) -> (Scene, ruvis::ui::Handle) {
    let mut s = Scene::new(440, 260, scale).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(210.),
                    height: length(110.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_area(h, "page", text).unwrap();
    s.set_editor_window(h, window).unwrap();
    s.dispatch(Input::Focus(h));
    (s, h)
}
#[test]
#[cfg(feature = "large-editor")]
fn viewport_matches_full_at_global_offsets() {
    let line = "中文👩‍💻e\u{301} abc\n";
    let text = line.repeat(101);
    for scale in [1., 1.25, 2.] {
        let (mut a, h) = page(&text, false, scale);
        let (mut b, k) = page(&text, true, scale);
        let compare = |a: &mut Scene, b: &mut Scene| {
            a.render().unwrap();
            b.render().unwrap();
            assert_eq!(a.editor(h).unwrap().text(), b.editor(k).unwrap().text());
            assert_eq!(
                a.editor(h).unwrap().selection_offsets(),
                b.editor(k).unwrap().selection_offsets()
            );
            assert_eq!(a.caret_area(), b.caret_area());
            assert!(
                a.pixels() == b.pixels(),
                "{} differing pixels",
                a.pixels()
                    .iter()
                    .zip(b.pixels())
                    .filter(|(x, y)| x != y)
                    .count()
            );
        };
        compare(&mut a, &mut b);
        for n in [0, 1, 30, 31, 29, 90, 0, 50] {
            let p = n * line.len();
            a.set_editor_selection(h, p + 6, p).unwrap();
            b.set_editor_selection(k, p + 6, p).unwrap();
            compare(&mut a, &mut b);
            let rows = b.editor_lines(k).unwrap();
            assert!(rows.len() < 30 && rows.iter().any(|r| r.contains(&p)));
        }
        for cmd in [
            Preedit("文字".into(), Some((3, 3))),
            Cancel,
            Commit("X\nY".into()),
            Type("abc".into()),
            Backspace,
            Undo,
            Redo,
            All,
            Type("one".into()),
            Undo,
        ] {
            a.edit(cmd.clone());
            b.edit(cmd);
            compare(&mut a, &mut b);
        }
        b.set_editor_window(k, false).unwrap();
        compare(&mut a, &mut b);
        assert_eq!(a.editor_lines(h), b.editor_lines(k));
    }
}

#[test]
#[cfg(feature = "large-editor")]
fn long_wrapped_paragraph_matches_full() {
    for line in [
        "abc def ghi abc ",
        "中文中文👩‍💻中文中文 ",
        "e\u{301}cole test ",
    ] {
        let text = line.repeat(500);
        let (mut a, h) = page(&text, false, 1.25);
        let (mut b, k) = page(&text, true, 1.25);
        for n in [500, 0, 200, 201, 205, 450, 400] {
            let pos = line.len() * n;
            for (s, key) in [(&mut a, h), (&mut b, k)] {
                s.set_editor_selection(key, pos, pos).unwrap();
                s.render().unwrap();
            }
            assert_eq!(a.caret_area(), b.caret_area(), "{n} {line}");
            assert!(a.pixels() == b.pixels(), "{n} {line}");
            assert!(b.editor_lines(k).unwrap().len() < 60);
        }
    }
}

#[test]
#[cfg(feature = "large-editor")]
fn caret_damage_inside_a_stable_row() {
    let (mut s, h) = page("one two\nthree four", true, 1.25);
    s.set_editor_selection(h, 1, 1).unwrap();
    s.render().unwrap();
    s.set_editor_selection(h, 3, 3).unwrap();
    let [_, t, _, b] = s.render().unwrap().damage.unwrap().edges();
    assert!(b - t < 110);
    let p = s.pixels().to_vec();
    s.set_editor_window(h, false).unwrap();
    s.render().unwrap();
    assert_eq!(p, s.pixels());
}

#[test]
#[ignore = "Release large editor latency and geometry"]
#[cfg(feature = "large-editor")]
fn window_stress() {
    for (name, text) in [
        ("100k", "0123456789\n".repeat(100_000)),
        ("1M", "0123456789\n".repeat(1_000_000)),
        ("single", "abc def ghi ".repeat(83_334)),
    ] {
        let t = std::time::Instant::now();
        let (mut s, h) = page(&text, true, 1.);
        s.render().unwrap();
        let cold = t.elapsed();
        let count = s.editor_lines(h).unwrap().len();
        assert!(count < 64);
        let pos = text.len() / 2;
        s.set_editor_selection(h, pos, pos).unwrap();
        s.render().unwrap();
        let mut samples = Vec::new();
        for i in 0..1000 {
            let now = std::time::Instant::now();
            s.edit(Type(if i % 5 == 4 { " " } else { "x" }.into()));
            s.render().unwrap();
            samples.push(now.elapsed().as_nanos());
            assert_eq!(s.editor(h).unwrap().position(), pos + i + 1);
        }
        samples.sort();
        println!(
            "{name} first {cold:?} rows {count} edit_frame_ns {} {} {}",
            samples[499], samples[899], samples[989]
        );
        s.edit(Undo);
        s.render().unwrap();
        assert_eq!(s.editor(h).unwrap().text(), text);
        s.edit(Redo);
        s.render().unwrap();
        assert_eq!(s.editor(h).unwrap().text().len(), text.len() + 1000);
    }
}

#[test]
fn explicit_value_distinguishes_echo_replacement_and_model_ack() {
    use std::{cell::Cell, rc::Rc};
    for multi in [false, true] {
        let mut s = Scene::new(200, 64, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(180.),
                        height: length(54.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        if multi {
            s.text_area(h, "Name", "Base").unwrap();
        } else {
            s.text_field(h, "Name", "Base").unwrap();
        }
        s.set_editor_controlled(h, true).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(h));
        let starts = Rc::new(Cell::new(0));
        let count = starts.clone();
        s.on_composition_start(move |_, _| {
            count.set(count.get() + 1);
            false
        });
        s.set_editor_selection(h, 1, 3).unwrap();
        s.edit(Preedit("n".into(), Some((0, 1))));
        assert!(!s.reconcile_editor(h, "Base").unwrap());
        assert!(!s.set_editor_value(h, "Bne").unwrap());
        assert_eq!(
            s.editor(h).unwrap().preedit_offsets(),
            Some(([1, 2], Some([1, 2])))
        );
        assert!(s.set_editor_value(h, "Base").unwrap());
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [4, 4]);
        assert!(!s.editor(h).unwrap().composing());
        s.edit(Preedit("ni".into(), None));
        assert_eq!(starts.get(), 2);
        assert_eq!(s.editor(h).unwrap().display_text(), "Baseni");
        assert!(s.set_editor_value(h, "Base").unwrap());
        s.edit(Commit("你".into()));
        assert_eq!(s.editor(h).unwrap().text(), "Base你");
        assert!(!s.set_editor_value(h, "Base你").unwrap());
        assert!(s.reconcile_editor(h, "Base").unwrap());
        s.edit(Preedit("n".into(), None));
        assert!(s.set_editor_value(h, "Q😀").unwrap());
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [5, 5]);
        s.edit(Preedit("ni".into(), None));
        assert_eq!(s.editor(h).unwrap().display_text(), "Q😀ni");
        s.edit(Commit("你".into()));
        assert_eq!(s.editor(h).unwrap().text(), "Q😀你");
        s.reconcile_editor(h, "Q😀你").unwrap();
        s.edit(Preedit("z".into(), None));
        assert!(s.set_editor_value(h, "Q😀你").unwrap());
        s.edit(Undo);
        assert_eq!(s.editor(h).unwrap().text(), "Q😀");
        s.reconcile_editor(h, "Q😀").unwrap();
        assert!(s.set_editor_value(h, "A\r\nB").unwrap());
        assert_eq!(
            s.editor(h).unwrap().text(),
            if multi { "A\nB" } else { "AB" }
        );
        if !multi {
            s.set_password(h, true).unwrap();
            assert!(s.set_editor_value(h, "AB").is_err());
            assert!(s.set_editor_value(h, "other").is_err());
            assert_eq!(s.editor(h).unwrap().text(), "AB");
        }
        assert!(s.set_editor_value(s.root(), "").is_err());
    }
}

#[test]
fn owner_blur_cancels_preedit_and_preserves_directed_selection() {
    let mut scene = Scene::new(320, 96, 1.).unwrap();
    let mut field = || {
        let h = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(140.),
                        height: length(40.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        scene.text_field(h, "Field", "A\u{1f600}BC").unwrap();
        h
    };
    let a = field();
    let b = field();
    scene.render().unwrap();
    scene.focus_preserving_modality(a).unwrap();
    scene.set_editor_selection(a, 5, 1).unwrap();
    assert!(scene.set_editor_selection(a, 2, 1).is_err());
    scene.edit(Preedit("xy".into(), Some((2, 0))));
    assert!(!scene.blur_if_focused(b).unwrap());
    assert_eq!(
        scene.editor(a).unwrap().preedit_offsets(),
        Some(([1, 3], Some([3, 1])))
    );
    assert!(scene.set_editor_selection(a, 0, 0).is_err());
    assert!(scene.blur_if_focused(a).unwrap());
    assert_eq!(scene.focused(), None);
    let e = scene.editor(a).unwrap();
    assert_eq!(e.preedit_offsets(), None);
    assert_eq!(e.selection_offsets(), [5, 1]);
    assert_eq!(e.text(), "A\u{1f600}BC");
    assert!(!scene.edit(Commit("late".into())));
    scene.remove(a).unwrap();
    assert!(scene.blur_if_focused(a).is_err());
    assert!(scene.focus_preserving_modality(a).is_err());
}
