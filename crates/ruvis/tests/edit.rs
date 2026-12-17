#![cfg(feature = "ui")]
use ruvis::ui::{Edit::*, Editor, Ink, Input, Scene, Visual, taffy::prelude::*};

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
