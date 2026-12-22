//! Independent input, label and button reference for tools/primitive_parity.py.
use ruvis::ui::{taffy::prelude::*, *};
fn area(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}
fn main() {
    let out = std::path::PathBuf::from(std::env::args_os().nth(1).unwrap());
    for k in [1., 1.25, 2.] {
        let mut s = Scene::new((320. * k) as u32, (160. * k) as u32, k).unwrap();
        let root = s
            .append(
                s.root(),
                area(0., 0., 320., 160.),
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        let font = TextStyle {
            families: vec!["Segoe UI".into()],
            line_height: Some(20.),
            ..Default::default()
        };
        let ink = Ink::Rgb(0x242424);
        let t = s
            .append(
                root,
                area(16., 12., 200., 20.),
                Visual::Text("Sample text".into(), 14., 400, ink),
            )
            .unwrap();
        s.set_text_style(t, font.clone()).unwrap();
        let b = s
            .append(
                root,
                area(16., 44., 120., 32.),
                Visual::Panel(Ink::Rgb(0x0f6cbd), 4.),
            )
            .unwrap();
        s.control(b, "Apply", Role::Button).unwrap();
        s.set_native_appearance(b, false).unwrap();
        let label = s
            .append(
                b,
                area(0., 6., 120., 20.),
                Visual::Text("Apply".into(), 14., 600, Ink::Rgb(0xffffff)),
            )
            .unwrap();
        s.set_text_style(
            label,
            TextStyle {
                align: TextAlign::Center,
                ..font.clone()
            },
        )
        .unwrap();
        let mut style = area(16., 92., 240., 32.);
        style.border = Rect::length(1.);
        style.padding.left = length(10.);
        style.padding.right = length(10.);
        let h = s
            .append(root, style, Visual::Panel(Ink::Rgb(0xffffff), 4.))
            .unwrap();
        s.text_field(h, "Name", "").unwrap();
        s.set_native_appearance(h, false).unwrap();
        s.set_decoration(
            h,
            Decoration {
                radii: [4.; 4],
                border: Some(Ink::Rgb(0x616161)),
                ..Default::default()
            },
        )
        .unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_font(h, 14., 400).unwrap();
        s.set_editor_subpixel(h, true).unwrap();
        s.set_editor_color(h, ink).unwrap();
        s.set_editor_placeholder(h, Some("Name".into()), Ink::Rgb(0x707070))
            .unwrap();
        s.set_text_style(h, font).unwrap();
        let frame = |s: &mut Scene, state: &str| {
            s.render().unwrap();
            s.save(out.join(format!("native-{k}-{state}.png"))).unwrap();
        };
        frame(&mut s, "rest");
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(b));
        assert_eq!(s.dispatch(Input::Activate), Some(b));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(h));
        s.edit(Edit::Commit("Alice".into()));
        assert_eq!(s.editor(h).unwrap().text(), "Alice");
        s.dispatch(Input::Blur);
        frame(&mut s, "filled");
    }
}
