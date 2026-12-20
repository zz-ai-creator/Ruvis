#![cfg(feature = "ui")]

use ruvis::ui::{Edit, Handle, Input, Scene, Visual, taffy::prelude::*};

fn field(value: &str, protected: bool) -> (Scene, Handle) {
    let mut scene = Scene::new(200, 40, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(200.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    scene.text_field(h, "Credential", value).unwrap();
    scene.set_password(h, protected).unwrap();
    scene.render().unwrap();
    scene.dispatch(Input::Focus(h));
    scene.render().unwrap();
    (scene, h)
}

#[test]
fn password_selection_and_composition_use_mask_geometry() {
    let (mut s, h) = field("x👩‍🚀é", true);
    let (mut mask, _) = field("•••", false);
    assert_eq!(s.pixels(), mask.pixels());
    assert_eq!(s.caret_area(), mask.caret_area());
    s.edit(Edit::Left(true));
    mask.edit(Edit::Left(true));
    s.render().unwrap();
    mask.render().unwrap();
    assert_eq!(s.pixels(), mask.pixels());
    assert_eq!(s.editor(h).unwrap().selected(), "é");
    assert!(s.editor(h).unwrap().clipboard_text().is_none());
    s.edit(Edit::Preedit("密码".into(), Some((3, 6))));
    mask.edit(Edit::Preedit("••".into(), Some((3, 6))));
    s.render().unwrap();
    mask.render().unwrap();
    assert_eq!(s.pixels(), mask.pixels());
    assert_eq!(s.editor(h).unwrap().display_text(), "••••");
    s.edit(Edit::Commit("密码".into()));
    s.render().unwrap();
    assert_eq!(s.editor(h).unwrap().text(), "x👩‍🚀密码");
    s.edit(Edit::Undo);
    s.render().unwrap();
    assert_eq!(s.editor(h).unwrap().selected(), "é");
    let [x, _, _] = s.caret_area().unwrap();
    s.place_caret_at(x, 20, false);
    assert_eq!(s.editor(h).unwrap().position(), "x👩‍🚀".len());
}

#[test]
fn password_toggle_invalidates_pixels_and_redacts_snapshot() {
    let (mut s, h) = field("secret", false);
    let plain = s.pixels().to_vec();
    s.set_accessible_value(h, Some("secret".into())).unwrap();
    s.set_password(h, true).unwrap();
    s.render().unwrap();
    assert!(s.editor(h).unwrap().is_password());
    assert_ne!(s.pixels(), plain);
    assert!(s.accessible_value(h).is_none());
    assert!(!format!("{:?}", s.snapshot().unwrap()).contains("secret"));
    s.set_password(h, false).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), plain);
    assert_eq!(s.accessible_value(h), Some("secret"));
    s.text_area(h, "Notes", "one\ntwo").unwrap();
    assert!(s.set_password(h, true).is_err());
}

#[cfg(windows)]
#[test]
fn opaque_editor_uses_label_lcd_coverage_for_masked_and_plain_text() {
    use ruvis::ui::{Change, Ink, TextStyle};

    for k in [1, 2] {
        let ink = Ink::Rgb(0x173c61);
        let bg = Visual::Panel(Ink::Rgb(0xf8f8f8), 0.);
        let style = Style {
            size: Size {
                width: length(180.),
                height: length(21.),
            },
            ..Default::default()
        };
        let font = TextStyle {
            families: vec!["Segoe UI".into()],
            line_height: Some(21.),
            ..Default::default()
        };
        let mut s = Scene::new(180 * k, 21 * k, k as f32).unwrap();
        let h = s.append(s.root(), style.clone(), bg.clone()).unwrap();
        s.text_field(h, "Credential", "Cluster").unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_color(h, ink).unwrap();
        s.set_editor_font(h, 14., 400).unwrap();
        s.set_text_style(h, font.clone()).unwrap();
        for protected in [true, false] {
            s.set_editor_subpixel(h, !protected).unwrap();
            s.set_password(h, protected).unwrap();
            s.render().unwrap();
            let text = s.editor(h).unwrap().display_text();
            let mut label = Scene::new(180 * k, 21 * k, k as f32).unwrap();
            label
                .apply(vec![Change::Visual(label.root(), bg.clone())])
                .unwrap();
            let t = label
                .append(
                    label.root(),
                    style.clone(),
                    Visual::Text(text, 14., 400, ink),
                )
                .unwrap();
            label.set_text_style(t, font.clone()).unwrap();
            label.render().unwrap();
            let delta = s
                .pixels()
                .iter()
                .zip(label.pixels())
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(delta, 0, "scale={k}, protected={protected}");
        }
    }
}

#[test]
fn clipboard_preview_guards_io_and_default_edits() {
    use ruvis::ui::{Clipboard, ClipboardCommand::*, ClipboardReply, Transfer};
    #[derive(Default)]
    struct Adapter {
        reads: usize,
        writes: Vec<String>,
        deny: bool,
    }
    impl Clipboard for Adapter {
        fn read(&mut self, format: &str) -> Result<Transfer, String> {
            assert_eq!(format, "text/plain");
            self.reads += 1;
            if self.deny {
                return Err("read denied".into());
            }
            Ok(Transfer::Text("粘贴".into()))
        }
        fn write(&mut self, data: Transfer) -> Result<(), String> {
            if self.deny {
                return Err("write denied".into());
            }
            let Transfer::Text(t) = data else { panic!() };
            self.writes.push(t);
            Ok(())
        }
    }
    let (mut s, h) = field("原文", false);
    s.edit(Edit::All);
    let mut cb = Adapter::default();
    s.on_clipboard_preview(move |target, cmd, data| {
        assert_eq!(target, h);
        assert_eq!(data, (cmd == Paste).then_some("粘贴"));
        ClipboardReply::Cancel
    });
    for cmd in [Copy, Cut, Paste] {
        assert_eq!(s.dispatch_clipboard(cmd, &mut cb), Ok(true));
    }
    assert!(cb.writes.is_empty());
    assert_eq!(cb.reads, 1);
    s.on_clipboard_preview(|_, _, _| ClipboardReply::Write("替换".into()));
    for cmd in [Copy, Cut, Paste] {
        assert_eq!(s.dispatch_clipboard(cmd, &mut cb), Ok(true));
    }
    assert_eq!(cb.writes, ["替换", "替换"]);
    assert_eq!(s.editor(h).unwrap().selected(), "原文");
    s.clear_clipboard_preview();
    cb.deny = true;
    let errors = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = errors.clone();
    s.on_clipboard_error(move |_, cmd, _| log.borrow_mut().push(cmd));
    for cmd in [Cut, Paste] {
        assert!(s.dispatch_clipboard(cmd, &mut cb).is_err());
    }
    assert_eq!(*errors.borrow(), [Cut, Paste]);
    assert_eq!(s.editor(h).unwrap().selected(), "原文");
    cb.deny = false;
    s.set_editor_read_only(h, true).unwrap();
    for cmd in [Cut, Paste] {
        assert_eq!(s.dispatch_clipboard(cmd, &mut cb), Ok(false));
    }
    assert_eq!(cb.reads, 3);
    assert!(s.dispatch_clipboard(Copy, &mut cb).unwrap());
    s.set_editor_read_only(h, false).unwrap();
    s.set_password(h, true).unwrap();
    s.on_clipboard_preview(|_, _, _| panic!());
    for cmd in [Cut, Copy] {
        assert_eq!(s.dispatch_clipboard(cmd, &mut cb), Ok(false));
    }
    s.clear_clipboard_preview();
    s.set_password(h, false).unwrap();
    s.edit(Edit::All);
    assert!(s.dispatch_clipboard(Cut, &mut cb).unwrap());
    assert_eq!(cb.writes, ["替换", "替换", "原文", "原文"]);
    assert_eq!(s.editor(h).unwrap().text(), "");
    assert!(s.dispatch_clipboard(Paste, &mut cb).unwrap());
    assert_eq!(s.editor(h).unwrap().text(), "粘贴");
}
