#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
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
fn panel() -> Visual {
    Visual::Panel(Ink::Rgb(0), 0.)
}
fn layout(s: &mut Scene, h: Handle, v: Style) {
    s.apply(vec![Change::Layout(h, Box::new(v))]).unwrap();
}
#[test]
fn viewport_background_follows_appearance_independently_of_box_paint() {
    assert!(CAPABILITIES.contains(&("viewport-background", 1)));
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(96, 64, scale).unwrap();
        s.set_appearance(Appearance::Dark);
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&p| p == 0xffffff));
        let white = Visual::Panel(Ink::Rgb(0xffffff), 0.);
        let h = s.append(s.root(), at(0., 0., 12., 12.), white).unwrap();
        s.render().unwrap();
        let bounds = s.bounds(h).unwrap();
        s.set_viewport_background(0xffffff, 0x123456);
        assert_eq!(s.render().unwrap().layout_passes, 0);
        assert_eq!(s.bounds(h).unwrap(), bounds);
        assert_eq!(s.pixels()[0], 0xffffff);
        assert_eq!(s.pixels()[95], 0x123456);
        s.set_viewport_background(0x336699, 0xff123456);
        assert!(s.render().unwrap().regions.is_empty());
        s.set_appearance(Appearance::Light);
        assert_eq!(s.render().unwrap().layout_passes, 0);
        assert_eq!(s.pixels()[95], 0x336699);
        s.set_appearance(Appearance::Dark);
        s.render().unwrap();
        assert_eq!(s.pixels()[95], 0x123456);
        let mut target = skia_safe::surfaces::raster_n32_premul((96, 64)).unwrap();
        s.render_skia_surface(&mut target).unwrap();
        assert_eq!(
            target.peek_pixels().unwrap().get_color((95, 0)),
            skia_safe::Color::from_rgb(0x12, 0x34, 0x56)
        );
        s.render().unwrap();
        layout(&mut s, h, at(20., 0., 12., 12.));
        s.render().unwrap();
        assert_eq!(s.pixels()[0], 0x123456);
        let incremental = s.pixels().to_vec();
        s.trim_window_caches();
        s.render().unwrap();
        assert_eq!(s.pixels(), incremental);
        s.set_opacity(h, 0.5).unwrap();
        s.render().unwrap();
        let half = s.pixels()[(22. * scale) as usize];
        assert_ne!(half, 0xffffff);
        assert_ne!(half, 0x123456);
        let mut output = vec![0; 96 * 64];
        s.render_into_xrgb(&mut output, false).unwrap();
        assert_eq!(output[(22. * scale) as usize], half);
        s.set_viewport_background(0, 0);
        s.render_into_xrgb(&mut output, true).unwrap();
        assert_eq!(output[95], 0);
        assert_ne!(output[(22. * scale) as usize], half);
        s.resize(112, 80, scale).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[112 * 80 - 1], 0);
    }
}

#[test]
fn background_clip_changes_fill_only_and_tracks_padding() {
    assert!(CAPABILITIES.contains(&("background-color-clip", 1)));
    for scale in [1., 2.] {
        let mut s = Scene::new(160, 120, scale).unwrap();
        let mut style = at(8., 8., 40., 40.);
        style.border = Rect {
            left: length(2.),
            right: length(2.),
            top: length(2.),
            bottom: length(2.),
        };
        style.padding = Rect {
            left: length(4.),
            right: length(4.),
            top: length(4.),
            bottom: length(4.),
        };
        let h = s
            .append(
                s.root(),
                style.clone(),
                Visual::Panel(Ink::Rgb(0x118844), 12.),
            )
            .unwrap();
        s.control(h, "Panel", Role::Button).unwrap();
        let pixel = |s: &Scene, x: usize, y: usize| s.pixels()[(y * 160 + x) * scale as usize];
        s.render().unwrap();
        let bounds = s.layout_bounds(h).unwrap();
        let full = s.pixels().to_vec();
        for (area, x) in [
            (BackgroundClip::PaddingBox, 10),
            (BackgroundClip::ContentBox, 14),
            (BackgroundClip::BorderBox, 8),
        ] {
            s.set_background_clip(h, area).unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(h).unwrap(), bounds);
            assert_eq!(
                s.hit_test((9. * scale) as i32, (28. * scale) as i32),
                Some(h)
            );
            assert_eq!(pixel(&s, x - 1, 28), 0xffffff);
            assert_eq!(pixel(&s, x, 28), 0x118844);
            assert_eq!(pixel(&s, x, x), 0xffffff);
        }
        assert_eq!(s.pixels(), full);
        s.set_background_clip(h, BackgroundClip::ContentBox)
            .unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0x118844)),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 9, 28), 0x118844);
        assert_eq!(pixel(&s, 11, 28), 0xffffff);
        style.padding.left = length(9.);
        layout(&mut s, h, style.clone());
        s.render().unwrap();
        assert_eq!(pixel(&s, 18, 28), 0xffffff);
        assert_eq!(pixel(&s, 19, 28), 0x118844);
        style.padding.right = length(27.);
        layout(&mut s, h, style);
        s.render().unwrap();
        assert_eq!(pixel(&s, 20, 28), 0xffffff);
        assert_eq!(pixel(&s, 46, 28), 0x118844);
    }
}

#[test]
fn content_clip_recomputes_on_parent_resize_and_preserves_children() {
    let mut s = Scene::new(160, 120, 1.).unwrap();
    let p = s
        .append(s.root(), at(0., 0., 80., 60.), Visual::Empty)
        .unwrap();
    let mut style = at(0., 0., 40., 40.);
    style.padding.left = percent(0.125);
    let h = s.append(p, style, panel()).unwrap();
    s.append(h, at(1., 1., 4., 4.), Visual::Panel(Ink::Rgb(0xbb0000), 0.))
        .unwrap();
    s.set_background_clip(h, BackgroundClip::ContentBox)
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[2 * 160 + 2], 0xbb0000);
    assert_eq!(s.pixels()[20 * 160 + 12], 0);
    layout(&mut s, p, at(0., 0., 120., 60.));
    s.render().unwrap();
    assert_eq!(s.pixels()[2 * 160 + 2], 0xbb0000);
    assert_eq!(s.pixels()[20 * 160 + 12], 0xffffff);
    assert_eq!(s.pixels()[20 * 160 + 15], 0);
}

#[test]
fn web_sizing_resolves_fixed_lengths_before_layout_on_the_logical_grid() {
    assert!(CAPABILITIES.contains(&("web-box-sizes", 1)));
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(240, 180, scale).unwrap();
        let mut style = at(5., 6., 17.51, 26.273);
        style.box_sizing = BoxSizing::ContentBox;
        style.padding = Rect::length(1.);
        style.border = Rect::length(1.);
        let native = scene.append(scene.root(), style.clone(), panel()).unwrap();
        let relative = LengthPercentageAuto::percent(0.5);
        style.min_size.width = length(19.999);
        style.min_size.height = auto();
        style.max_size.width = relative;
        style.max_size.height = length(23.508);
        resolve_web_box_sizes(&mut style);
        assert_eq!(style.size.width, length(17.5));
        assert_eq!(style.size.height, length(26.265625));
        assert_eq!(style.max_size.width, relative);
        assert_eq!(style.min_size.height, auto());
        let web = scene.append(scene.root(), style, panel()).unwrap();
        scene.render().unwrap();
        let original = scene.layout_boxes(native).unwrap().unwrap();
        assert!((original.content_rect[2] - 17.51).abs() < 1e-5);
        let resolved = scene.layout_boxes(web).unwrap().unwrap();
        assert_eq!(resolved.content_rect, [1., 1., 19.984375, 23.5]);
        assert_eq!(resolved.border_size, [23.984375, 27.5]);
    }
}

#[test]
fn zero_line_height_keeps_ink_separate_from_layout_and_hit_testing() {
    for scale in [1, 2] {
        let mut s = Scene::new(120 * scale, 60 * scale, scale as f32).unwrap();
        let mut st = at(12., 10., 80., 20.);
        st.size.height = auto();
        let h = s
            .append(
                s.root(),
                st.clone(),
                Visual::Text("Zg".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_overflow_visible(h, true, true).unwrap();
        let line = |height| TextStyle {
            line_height: Some(height),
            ..Default::default()
        };
        s.set_text_style(h, line(20.)).unwrap();
        s.render().unwrap();
        let ordinary = s.pixels().to_vec();
        assert!(ordinary.iter().any(|&v| v != 0xffffff));
        st.inset.top = length(20.);
        layout(&mut s, h, st);
        s.set_text_style(h, line(0.)).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_boxes(h).unwrap().unwrap().border_size, [80., 0.]);
        assert_eq!(s.text_metrics(h, None).unwrap().height, 0.);
        assert!(s.pixels() == ordinary);
        assert_ne!(s.hit_test(15 * scale as i32, 20 * scale as i32), Some(h));
        for invalid in [-1., f32::NAN, f32::INFINITY] {
            assert_eq!(s.set_text_style(h, line(invalid)), Err(Error::Invalid));
        }
        s.set_overflow_visible(h, true, false).unwrap();
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&v| v == 0xffffff));
        s.set_overflow_visible(h, true, true).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == ordinary);
        s.set_transform(
            h,
            Affine {
                translate: [0., 10.],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let shift = (120 * scale * 10 * scale) as usize;
        assert!(s.pixels()[shift..] == ordinary[..ordinary.len() - shift]);
        s.set_transform(h, Affine::default()).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == ordinary);
    }
}

#[test]
fn logical_grid() {
    assert!(CAPABILITIES.contains(&("native-style", 1)));
    for k in [1, 2] {
        let mut s = Scene::new(180 * k, 120 * k, k as f32).unwrap();
        let mut grid = at(10., 10., 120., 90.);
        grid.display = Display::Grid;
        grid.grid_template_columns = vec![repeat(2u16, vec![length(50.)])];
        grid.grid_template_rows = vec![repeat(2u16, vec![length(30.)])];
        grid.gap = Size {
            width: length(7.),
            height: length(13.),
        };
        grid.justify_items = JustifyItems::END;
        let g = s.append(s.root(), grid, Visual::Empty).unwrap();
        let mut items = vec![];
        for i in 0..4 {
            let mut st = Style {
                size: Size {
                    width: length(10.),
                    height: length(10.),
                },
                ..Default::default()
            };
            if i == 3 {
                st.justify_self = Some(JustifySelf::START);
                st.margin.left = length(-2.);
                st.position = Position::Relative;
                st.inset.top = length(-3.);
            }
            items.push(s.append(g, st, panel()).unwrap());
        }
        s.render().unwrap();
        for (i, expected) in [
            (0, [50, 10, 60, 20]),
            (1, [107, 10, 117, 20]),
            (3, [65, 50, 75, 60]),
        ] {
            assert_eq!(
                s.bounds(items[i]).unwrap().unwrap().edges(),
                expected.map(|v| v * k as i32)
            );
        }
    }
}
#[test]
fn hidden_capture_focus_and_restore() {
    let mut s = Scene::new(140, 80, 1.).unwrap();
    let parent = s
        .append(s.root(), at(0., 0., 50., 50.), Visual::Empty)
        .unwrap();
    let a = s.append(parent, at(0., 0., 40., 40.), panel()).unwrap();
    let b = s.append(s.root(), at(70., 0., 40., 40.), panel()).unwrap();
    for h in [a, b] {
        s.control(h, "Action", Role::Button).unwrap()
    }
    s.render().unwrap();
    s.pointer_move(10, 10);
    assert!(s.control_state(a).unwrap().hover);
    s.dispatch(Input::Down(10, 10));
    assert!(s.control_state(a).unwrap().pressed);
    assert!(!s.control_state(a).unwrap().focus_visible);
    layout(
        &mut s,
        parent,
        Style {
            display: Display::None,
            ..Default::default()
        },
    );
    s.render().unwrap();
    assert_eq!(s.captured(), None);
    assert_eq!(s.focused(), Some(b));
    assert_eq!(s.hit_test(10, 10), None);
    assert!(s.semantics(a).is_none());
    assert_eq!(s.bounds(a).unwrap(), None);
    assert_eq!(s.pixels()[1410], 0xffffff);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    layout(&mut s, parent, at(0., 0., 50., 50.));
    s.render().unwrap();
    assert!(s.semantics(a).is_some());
    assert_eq!(s.pixels()[1410], 0);
    s.dispatch(Input::Tab(false));
    assert!(s.control_state(a).unwrap().focus_visible);
    s.dispatch(Input::Down(10, 10));
    s.set_disabled(a, true).unwrap();
    assert_eq!(s.captured(), None);
    assert!(s.control_state(a).unwrap().disabled);
    assert_eq!(s.hit_test(10, 10), None);
    s.set_disabled(a, false).unwrap();
    for event in [Input::Cancel, Input::Blur] {
        s.dispatch(Input::Down(10, 10));
        s.dispatch(event);
        assert!(!s.control_state(a).unwrap().pressed);
        assert!(!s.control_state(a).unwrap().hover)
    }
    assert_eq!(s.focused(), None);
    s.set_appearance(Appearance::Dark);
    assert_eq!(s.appearance(), Appearance::Dark);
    s.remove(a).unwrap();
    assert_eq!(s.control_state(a), Err(Error::Stale));
}
#[test]
fn nested_scroll() {
    let mut s = Scene::new(150, 150, 1.).unwrap();
    let outer = s
        .append(s.root(), at(10., 10., 80., 80.), Visual::Empty)
        .unwrap();
    s.scroll_area(outer, 160.).unwrap();
    let mut view = at(10., 10., 100., 50.);
    view.overflow.y = taffy::Overflow::Scroll;
    let inner = s.append(outer, view.clone(), Visual::Empty).unwrap();
    let content = s.append(inner, at(0., 0., 100., 120.), panel()).unwrap();
    s.control(content, "Row", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(95, 25), None);
    assert_eq!(s.pixels()[25 * 150 + 95], 0xffffff);
    assert_eq!(s.hit_test(25, 75), None);
    assert_eq!(s.scroll_range(inner), None);
    s.set_scroll_y(inner, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((0., 70.)));
    assert!(s.wheel(25, 25, 90.));
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((70., 70.)));
    assert!(s.wheel(25, 25, 4.));
    s.render().unwrap();
    assert_eq!(s.scroll_range(outer).unwrap().0, 4.);
    s.scroll_to(inner, 0.).unwrap();
    s.render().unwrap();
    assert!(s.wheel(25, 25, -10.));
    assert!(!s.wheel(25, 25, -10.));
    s.scroll_to(inner, 70.).unwrap();
    view.size.height = length(70.);
    layout(&mut s, inner, view);
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((50., 50.)));
    s.remove(content).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((0., 0.)));
    s.set_scroll_y(inner, false).unwrap();
    assert_eq!(s.scroll_range(inner), None);
}
#[test]
fn asymmetric_arc_fringe_tracks_damage_without_expanding_hit_target() {
    let mut s = Scene::new(100, 80, 1.).unwrap();
    let h = s.append(s.root(), at(10., 10., 48., 48.), panel()).unwrap();
    s.control(h, "Panel", Role::Button).unwrap();
    s.set_decoration(
        h,
        Decoration {
            radii: [16., 12., 8., 4.],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    let fringe = 25 * 100 + 9;
    assert_ne!(s.pixels()[fringe], 0xffffff);
    assert_eq!(s.hit_test(9, 25), None);
    assert_eq!(s.pixels()[25 * 100 + 58], 0xffffff);
    layout(&mut s, h, at(30., 10., 48., 48.));
    s.render().unwrap();
    assert_eq!(s.pixels()[fringe], 0xffffff);
    assert_ne!(s.pixels()[fringe + 20], 0xffffff);
    s.remove(h).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[fringe + 20], 0xffffff);
}

#[test]
fn panel_damage() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let mut st = at(10., 10., 40., 40.);
    st.border = Rect::length(3.);
    let h = s
        .append(s.root(), st, Visual::Panel(Ink::Rgba(0xff000080), 0.))
        .unwrap();
    s.control(h, "Panel", Role::Button).unwrap();
    let child = s
        .append(
            h,
            Style {
                size: Size {
                    width: length(1.),
                    height: length(1.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut deco = Decoration {
        border: Some(Ink::Rgb(0)),
        radii: [12., 0., 8., 4.],
        shadow: Some(Shadow {
            x: 12.,
            color: Ink::Rgb(0xabcdef),
            ..Default::default()
        }),
    };
    s.set_decoration(h, deco.clone()).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(child).unwrap().unwrap().edges(), [13, 13, 14, 14]);
    assert_eq!(s.pixels()[1210], 0xffffff);
    assert_eq!(s.pixels()[1249], 0);
    assert_eq!(s.pixels()[30 * 120 + 20], 0xff7f7f);
    assert_eq!(s.pixels()[30 * 120 + 55], 0xabcdef);
    assert_eq!(s.hit_test(55, 30), None);
    deco.shadow.as_mut().unwrap().x = 45.;
    s.set_decoration(h, deco).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[30 * 120 + 51], 0xffffff);
    assert_eq!(s.pixels()[30 * 120 + 70], 0xabcdef);
    s.remove(h).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[30 * 120 + 70], 0xffffff);
}
#[test]
fn text_metrics_and_pixels() {
    let mut s = Scene::new(160, 180, 1.).unwrap();
    let mut st = at(0., 0., 60., 100.);
    st.size.height = auto();
    let h = s
        .append(
            s.root(),
            st.clone(),
            Visual::Text(
                "Á 中文 abcdefghijklmnop".into(),
                14.,
                400,
                Ink::Rgba(0x00000080),
            ),
        )
        .unwrap();
    let mut text = TextStyle {
        families: vec!["Missing Family".into(), "sans-serif".into()],
        wrap: true,
        line_height: Some(22.),
        ..Default::default()
    };
    s.set_text_style(h, text.clone()).unwrap();
    s.render().unwrap();
    assert!(s.bounds(h).unwrap().unwrap().edges()[3] >= 44);
    assert!(s.pixels().iter().all(|c| c & 255 >= 127));
    assert!(s.pixels()[160 * 22..].iter().any(|p| *p != 0xffffff));
    text.wrap = false;
    text.ellipsis = true;
    text.align = TextAlign::Right;
    s.set_text_style(h, text).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(h).unwrap().unwrap().edges()[3], 22);
    assert!(s.pixels().iter().any(|p| *p != 0xffffff));
    assert!(s.pixels()[160 * 22..].iter().all(|p| *p == 0xffffff));
    st.size.width = length(1.);
    layout(&mut s, h, st);
    s.render().unwrap();
    assert!(s.pixels().iter().all(|p| *p == 0xffffff));
}

#[test]
fn text_alignment_and_grapheme_ellipsis() {
    let mut s = Scene::new(160, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            at(0., 0., 160., 60.),
            Visual::Text("ABC".into(), 18., 400, Ink::Rgb(0)),
        )
        .unwrap();
    for (align, start, end) in [
        (TextAlign::Left, 0, 60),
        (TextAlign::Center, 45, 90),
        (TextAlign::Right, 95, 160),
    ] {
        s.set_text_style(
            h,
            TextStyle {
                align,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let left = s
            .pixels()
            .iter()
            .enumerate()
            .filter(|(_, c)| **c != 0xffffff)
            .map(|(i, _)| i % 160)
            .min()
            .unwrap();
        assert!((start..end).contains(&left));
    }
    s.set_text_style(
        h,
        TextStyle {
            ellipsis: true,
            ..Default::default()
        },
    )
    .unwrap();
    let draw = |s: &mut Scene, value: &str| {
        s.apply(vec![Change::Visual(
            h,
            Visual::Text(value.into(), 18., 400, Ink::Rgb(0)),
        )])
        .unwrap();
        s.render().unwrap();
        s.pixels().to_vec()
    };
    let mut found = false;
    for w in 20..65 {
        layout(&mut s, h, at(0., 0., w as f32, 60.));
        let truncated = draw(&mut s, "ÁWWWWWWWW");
        let expected = draw(&mut s, "Á…");
        if truncated == expected && expected != draw(&mut s, "…") {
            found = true;
            break;
        }
    }
    assert!(found);
}

#[test]
fn stacking_tracks_subtrees_damage_and_modal_priority() {
    assert!(CAPABILITIES.contains(&("stacking", 1)));
    for k in [1, 2] {
        let mut s = Scene::new(100 * k, 100 * k, k as f32).unwrap();
        let parent = s
            .append(s.root(), at(5., 5., 40., 40.), Visual::Empty)
            .unwrap();
        let a = s.append(parent, at(0., 0., 40., 40.), panel()).unwrap();
        let b = s
            .append(
                s.root(),
                at(15., 15., 40., 40.),
                Visual::Panel(Ink::Rgb(0xff0000), 0.),
            )
            .unwrap();
        for h in [a, b] {
            s.control(h, "Target", Role::Button).unwrap();
        }
        let check = |s: &Scene, h, color| {
            let x = 20 * k;
            assert_eq!(s.hit_test(x as i32, x as i32), Some(h));
            assert_eq!(s.pixels()[(x * 100 * k + x) as usize], color);
        };
        s.set_z_index(a, i32::MAX).unwrap();
        s.render().unwrap();
        check(&s, b, 0xff0000);
        let original = s.bounds(b).unwrap();
        s.set_z_index(parent, 1).unwrap();
        assert!(s.render().unwrap().damage.is_some());
        check(&s, a, 0);
        assert_eq!(original, s.bounds(b).unwrap());
        s.set_z_index(parent, 1).unwrap();
        assert!(s.render().unwrap().damage.is_none());
        s.set_z_index(b, 1).unwrap();
        s.render().unwrap();
        check(&s, b, 0xff0000);
        s.set_z_index(b, -1).unwrap();
        s.render().unwrap();
        check(&s, a, 0);
        let popup = s.popup(a, 20., 20., panel()).unwrap();
        s.set_z_index(popup, i32::MIN).unwrap();
        s.render().unwrap();
        assert_eq!(s.display_list().last().unwrap().node, popup);
        s.dismiss();
        s.remove(parent).unwrap();
        s.render().unwrap();
        check(&s, b, 0xff0000);
        assert_eq!(s.set_z_index(a, 0), Err(Error::Stale));
        assert_eq!(s.set_z_index(s.root(), 1), Err(Error::Invalid));
    }
}

#[test]
fn independent_axes_and_reserved_scrollbar_space() {
    use taffy::{Overflow, Point};
    let mut s = Scene::new(200, 200, 1.).unwrap();
    let mut v = at(0., 0., 100., 80.);
    v.display = Display::Block;
    v.overflow = Point {
        x: Overflow::Scroll,
        y: Overflow::Scroll,
    };
    v.scrollbar_width = 8.;
    let h = s.append(s.root(), v, panel()).unwrap();
    let child = s.append(h, at(0., 0., 150., 130.), panel()).unwrap();
    let observed = std::rc::Rc::new(std::cell::Cell::new([0., 0.]));
    let output = observed.clone();
    s.listen_scroll(h, move |event| output.set(event.offset))
        .unwrap();
    for (x, y) in [(true, false), (false, true), (true, true)] {
        s.set_scroll_axes(h, x, y, false).unwrap();
        s.render().unwrap();
        let clip = s
            .display_list()
            .iter()
            .find(|d| d.node == child)
            .unwrap()
            .clip;
        assert_eq!(clip.edges(), [0, 0, 92, 72]);
        assert_eq!(s.horizontal_range(h).unwrap().1, if x { 58. } else { 0. });
        assert_eq!(s.scroll_range(h).unwrap().1, if y { 58. } else { 0. });
        s.scroll_xy(h, 100., 100.).unwrap();
        s.render().unwrap();
        assert_eq!(
            observed.get(),
            [if x { 58. } else { 0. }, if y { 58. } else { 0. }]
        );
        let edges = s.bounds(child).unwrap().unwrap().edges();
        assert_eq!(
            &edges[..2],
            &[if x { -58 } else { 0 }, if y { -58 } else { 0 }]
        );
    }
    s.set_scroll_axes(h, false, false, false).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(h), None);
    assert_eq!(observed.get(), [0., 0.]);
    assert_eq!(s.bounds(child).unwrap().unwrap().edges(), [0, 0, 150, 130]);
}

#[test]
fn asymmetric_border_and_content_box() {
    for scale in [1, 2] {
        let mut s = Scene::new(120 * scale, 90 * scale, scale as f32).unwrap();
        let mut v = at(0., 0., 60., 40.);
        v.box_sizing = taffy::BoxSizing::ContentBox;
        v.contain = taffy::Contain::LAYOUT;
        v.border = Rect {
            left: length(0.),
            top: length(2.),
            right: length(4.),
            bottom: length(6.),
        };
        let h = s.append(s.root(), v, panel()).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0xff0000)),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        assert_eq!(
            s.bounds(h).unwrap().unwrap().edges(),
            [0, 0, 64 * scale as i32, 48 * scale as i32]
        );
        for (x, y, color) in [
            (0, 10, 0),
            (30, 1, 0xff0000),
            (30, 2, 0),
            (59, 10, 0),
            (60, 10, 0xff0000),
            (30, 41, 0),
            (30, 42, 0xff0000),
        ] {
            assert_eq!(
                s.pixels()[((y * 120 * scale + x) * scale) as usize] & 0xffffff,
                color
            );
        }
    }
}

#[test]
fn named_grid_placement_and_implicit_tracks() {
    use taffy::{GridTemplateArea, GridTemplateAreas};
    let mut s = Scene::new(200, 160, 1.).unwrap();
    let mut grid = at(0., 0., 160., 130.);
    grid.display = Display::Grid;
    grid.grid_auto_flow = GridAutoFlow::RowDense;
    grid.grid_template_columns = vec![length(40.), length(50.)];
    grid.grid_template_rows = vec![length(20.), length(30.)];
    grid.grid_auto_columns = vec![length(24.)];
    grid.grid_auto_rows = vec![length(12.)];
    grid.grid_template_column_names = vec![vec![], vec!["mid".into()], vec![]];
    grid.grid_template_row_names = vec![vec![], vec!["below".into()], vec![]];
    grid.grid_template_areas = Some(GridTemplateAreas {
        row_count: 2,
        column_count: 2,
        areas: vec![GridTemplateArea {
            name: "bar".into(),
            row_start: 1,
            row_end: 2,
            column_start: 1,
            column_end: 3,
        }],
    });
    let g = s.append(s.root(), grid, Visual::Empty).unwrap();
    let named = |name: &str| GridPlacement::NamedLine(name.into(), 0);
    let area = Line {
        start: named("bar"),
        end: named("bar"),
    };
    let a = s
        .append(
            g,
            Style {
                grid_column: area.clone(),
                grid_row: area,
                ..Default::default()
            },
            panel(),
        )
        .unwrap();
    let b = s
        .append(
            g,
            Style {
                grid_column: Line {
                    start: named("mid"),
                    end: auto(),
                },
                grid_row: Line {
                    start: named("below"),
                    end: auto(),
                },
                ..Default::default()
            },
            panel(),
        )
        .unwrap();
    let c = s
        .append(
            g,
            Style {
                grid_column: line(3),
                grid_row: line(3),
                ..Default::default()
            },
            panel(),
        )
        .unwrap();
    s.render().unwrap();
    for (h, edges) in [
        (a, [0, 0, 90, 20]),
        (b, [40, 20, 90, 50]),
        (c, [90, 50, 114, 62]),
    ] {
        assert_eq!(s.bounds(h).unwrap().unwrap().edges(), edges);
    }
}

#[test]
fn dense_grid_backfills_and_flex_uses_synthesized_baselines() {
    let mut s = Scene::new(200, 200, 1.).unwrap();
    let mut grid = at(0., 0., 120., 80.);
    grid.display = Display::Grid;
    grid.grid_template_columns = vec![length(40.); 3];
    grid.grid_auto_rows = vec![length(20.)];
    grid.grid_auto_flow = GridAutoFlow::RowDense;
    let g = s.append(s.root(), grid, Visual::Empty).unwrap();
    for _ in 0..2 {
        s.append(
            g,
            Style {
                grid_column: span(2),
                ..Default::default()
            },
            panel(),
        )
        .unwrap();
    }
    let last = s.append(g, Style::default(), panel()).unwrap();
    let mut flex = at(0., 100., 120., 80.);
    flex.align_items = AlignItems::BASELINE;
    let f = s.append(s.root(), flex, Visual::Empty).unwrap();
    let mut append = |h| {
        s.append(
            f,
            Style {
                size: Size {
                    width: length(30.),
                    height: length(h),
                },
                ..Default::default()
            },
            panel(),
        )
        .unwrap()
    };
    let a = append(20.);
    let b = append(40.);
    s.render().unwrap();
    assert_eq!(s.bounds(last).unwrap().unwrap().edges(), [80, 0, 120, 20]);
    assert_eq!(s.bounds(a).unwrap().unwrap().edges(), [0, 120, 30, 140]);
    assert_eq!(s.bounds(b).unwrap().unwrap().edges(), [30, 100, 60, 140]);
}

#[test]
fn matching_opaque_border_preserves_round_silhouette() {
    for scale in [1, 2] {
        let mut scene = Scene::new(48 * scale, 24 * scale, scale as f32).unwrap();
        let ink = Ink::Rgb(0x287bc4);
        for x in [0., 24.] {
            let mut style = at(x, 0., 16., 16.);
            style.border = Rect::length(1.);
            let h = scene
                .append(scene.root(), style, Visual::Panel(ink, 8.))
                .unwrap();
            if x > 0. {
                scene
                    .set_decoration(
                        h,
                        Decoration {
                            border: Some(ink),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }
        }
        scene.render().unwrap();
        for row in scene.pixels().chunks_exact(48 * scale as usize) {
            let (left, right) = row.split_at(24 * scale as usize);
            assert_eq!(left, right);
        }
    }
}

#[test]
fn separate_border_paint_keeps_centerline_coverage_and_resets() {
    let ink = Ink::Rgb(0x0f6cbd);
    for scale in [1, 2] {
        let side = 16 * scale;
        let mut scene = Scene::new(side, side, scale as f32).unwrap();
        let mut style = at(0., 0., 16., 16.);
        style.border = Rect::length(1.);
        let h = scene
            .append(scene.root(), style, Visual::Panel(ink, 8.))
            .unwrap();
        scene
            .set_decoration(
                h,
                Decoration {
                    border: Some(ink),
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        let old = scene.pixels().to_vec();
        scene.set_separate_border_paint(h, true).unwrap();
        scene.render().unwrap();
        // Chrome 159 reference, red channel on white at the top of the disk.
        let (x, expected) = if scale == 1 {
            (4, &[201u32, 103, 38, 17][..])
        } else {
            (10, &[242, 168, 108, 63, 32, 17][..])
        };
        for (i, &red) in expected.iter().enumerate() {
            assert!(((scene.pixels()[x + i] >> 16) & 255).abs_diff(red) <= 1);
        }
        scene.set_separate_border_paint(h, false).unwrap();
        scene.render().unwrap();
        assert_eq!(scene.pixels(), old);
        scene.remove(h).unwrap();
        assert!(scene.set_separate_border_paint(h, true).is_err());
    }
}

#[test]
fn hidden_subtree_accepts_registered_appearance_without_exposing_semantics() {
    let mut s = Scene::new(96, 64, 1.).unwrap();
    let parent = s
        .append(
            s.root(),
            Style {
                display: Display::None,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    for role in [
        Role::Checkbox(true),
        Role::CheckboxMixed,
        Role::Radio(false),
        Role::ProgressBar,
    ] {
        let h = s
            .append(parent, at(0., 0., 16., 16.), Visual::Empty)
            .unwrap();
        assert!(s.set_native_appearance(h, true).is_err());
        s.control(h, "Field", role.clone()).unwrap();
        s.set_native_appearance(h, true).unwrap();
        assert_eq!(
            s.set_progress(h, Some(1.), 2.).is_ok(),
            role == Role::ProgressBar
        );
        s.render().unwrap();
        assert_eq!(s.semantics(h), None);
        assert_eq!(s.hit_test(8, 8), None);
        layout(&mut s, parent, at(0., 0., 48., 32.));
        s.render().unwrap();
        assert_eq!(s.semantics(h), Some(("Field", &role)));
        assert!(s.bounds(h).unwrap().is_some());
        s.remove(h).unwrap();
        assert!(s.set_native_appearance(h, true).is_err());
        layout(
            &mut s,
            parent,
            Style {
                display: Display::None,
                ..Default::default()
            },
        );
    }
}

#[test]
fn translucent_rim_masks_the_combined_fill_once() {
    for height in [20, 26, 32] {
        let mut scene = Scene::new(96, 40, 1.).unwrap();
        for (x, fill, rim) in [(0., 128, 128), (48., 192, 0)] {
            let mut style = at(x, 0., 40., height as f32);
            style.border = Rect::length(1.);
            let h = scene
                .append(
                    scene.root(),
                    style,
                    Visual::Panel(Ink::Rgba(fill), height as f32 / 2.),
                )
                .unwrap();
            scene
                .set_decoration(
                    h,
                    Decoration {
                        border: Some(Ink::Rgba(rim)),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        scene.render().unwrap();
        // Two half-alpha black paints combine to alpha 192 along the rim.
        let row = &scene.pixels()[..96];
        assert_eq!(row[..40], row[48..88]);
        assert_ne!(row[20], scene.pixels()[10 * 96 + 20]);
    }
}

#[test]
fn translucent_border_integrates_the_inner_padding_arc() {
    // Chrome reference, blue channel one pixel below the top border.
    for (height, expected) in [
        (20, [217u8, 203, 188, 171]),
        (26, [219, 213, 204, 184]),
        (32, [221, 214, 209, 199]),
    ] {
        let mut scene = Scene::new(96, 40, 1.).unwrap();
        let mut style = at(0., 0., 40., height as f32);
        style.border = Rect::length(1.);
        let h = scene
            .append(
                scene.root(),
                style,
                Visual::Panel(Ink::Rgba(0x0f6cbd80), height as f32 / 2.),
            )
            .unwrap();
        scene
            .set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgba(0x61616180)),
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        for (i, blue) in expected.into_iter().enumerate() {
            let x = height / 2 - 1 - i;
            for y in [1, height - 2] {
                for col in [x, 39 - x] {
                    assert!((scene.pixels()[96 * y + col] as u8).abs_diff(blue) <= 2);
                }
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn text_coverage_tracks_nested_group_opacity() {
    for scale in [1, 2] {
        let mut scene = Scene::new(160 * scale, 64 * scale, scale as f32).unwrap();
        let group = scene
            .append(
                scene.root(),
                at(0., 0., 150., 48.),
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        let label = scene
            .append(
                group,
                at(0., 0., 130., 36.),
                Visual::Text("Example".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        let stripes = |scene: &mut Scene| {
            scene.render().unwrap();
            assert!(scene.pixels().iter().any(|p| p & 255 < 240));
            scene
                .pixels()
                .iter()
                .filter(|&&p| p & 255 != (p >> 16) & 255)
                .count()
        };
        let original = stripes(&mut scene);
        assert!(original > 0);
        scene.set_opacity(group, 0.7).unwrap();
        assert_eq!(stripes(&mut scene), 0);
        scene.set_opacity(label, 0.8).unwrap();
        scene.set_opacity(group, 1.).unwrap();
        assert_eq!(stripes(&mut scene), 0);
        scene.set_opacity(label, 1.).unwrap();
        assert_eq!(stripes(&mut scene), original);
    }
}

#[test]
fn tab_order_survives_raising_focused_subtree() {
    let mut s = Scene::new(80, 40, 1.).unwrap();
    let group = s.append(s.root(), at(0., 0., 40., 40.), panel()).unwrap();
    let a = s.append(group, at(0., 0., 40., 40.), panel()).unwrap();
    let b = s.append(s.root(), at(0., 0., 40., 40.), panel()).unwrap();
    let c = s.append(s.root(), at(40., 0., 40., 40.), panel()).unwrap();
    for h in [a, b, c] {
        s.control(h, "Entry", Role::Button).unwrap();
    }
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(a));
    s.set_z_index(group, 1).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(10, 10), Some(a));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    s.set_z_index(group, 0).unwrap();
    s.set_z_index(b, 1).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(10, 10), Some(b));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(c));
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(b));
}

#[test]
fn automatic_outline_offset_uses_the_resolved_border_radius() {
    for scale in [1, 2] {
        let render = |pad: f32, radius: f32, offset: f32| {
            let mut scene = Scene::new(64 * scale, 64 * scale, scale as f32).unwrap();
            let size = 32. + 2. * pad;
            let h = scene
                .append(
                    scene.root(),
                    at(16. - pad, 16. - pad, size, size),
                    Visual::Panel(Ink::Rgb(0xffffff), radius),
                )
                .unwrap();
            scene.set_outline_offset(h, offset).unwrap();
            scene
                .set_automatic_outline(h, Some(Ink::Rgb(0x101010)))
                .unwrap();
            scene.render().unwrap();
            scene.pixels().to_vec()
        };
        for (base, offset, resolved) in [
            (0., 5., 3.),
            (4., -2., 3.),
            (4., 2., 6.),
            (160., 0., 16.),
            (160., 2., 18.),
        ] {
            let a = render(0., base, offset);
            let b = render(offset, resolved, 0.);
            assert!(a == b, "{scale}x at radius {base}, offset {offset}");
        }
    }
}

#[test]
fn automatic_outline_respects_resolved_style_outside_keyboard_focus() {
    for scale in [1, 2] {
        let mut s = Scene::new(96 * scale, 68 * scale, scale as f32).unwrap();
        s.append(
            s.root(),
            at(0., 0., 96., 68.),
            Visual::Panel(Ink::Rgb(0x1f1f1f), 0.),
        )
        .unwrap();
        let mut style = at(16., 12., 64., 44.);
        style.border = Rect::length(1.);
        let h = s
            .append(s.root(), style, Visual::Panel(Ink::Rgb(0x292929), 4.))
            .unwrap();
        s.control(h, "Target", Role::Button).unwrap();
        s.set_focus_ring(h, false).unwrap();
        s.render().unwrap();
        let initial = s.pixels().to_vec();
        let bounds = s.bounds(h).unwrap();
        let sample = |s: &Scene, x: u32| s.pixels()[((32 * scale * 96 + x) * scale) as usize];
        let ink = Ink::Rgb(0x5082dc);
        for offset in [0, 2, -2] {
            s.set_outline_offset(h, offset as f32).unwrap();
            s.set_automatic_outline(h, Some(ink)).unwrap();
            s.render().unwrap();
            let x = (16 - offset) as u32;
            assert_eq!(sample(&s, x - 1), 0xffffff);
            assert_eq!(sample(&s, x), 0x5082dc);
            assert_eq!(sample(&s, x + 1), 0x5082dc);
            assert_eq!(sample(&s, x + 2), 0x292929);
            assert_eq!(s.focused(), None);
            assert_eq!(s.bounds(h).unwrap(), bounds);
            assert_eq!(s.hit_test(15 * scale as i32, 32 * scale as i32), None);
            s.set_outer_outline(h, Some((2., ink))).unwrap();
            s.render().unwrap();
            assert_eq!(sample(&s, x - 1), 0x5082dc);
            s.set_automatic_outline(h, None).unwrap();
            s.render().unwrap();
            assert_eq!(s.pixels(), initial);
        }
    }
}

#[test]
fn automatic_web_outline_tracks_the_border_and_retires_focus_ink() {
    for scale in [1, 2] {
        for border in [0, 1] {
            let mut s = Scene::new(96 * scale, 68 * scale, scale as f32).unwrap();
            s.append(s.root(), at(0., 0., 96., 68.), panel()).unwrap();
            let mut style = at(16., 12., 64., 44.);
            let edge = length(border as f32);
            style.border = Rect {
                top: edge,
                bottom: edge,
                left: edge,
                right: edge,
            };
            let h = s
                .append(s.root(), style, Visual::Panel(Ink::Rgb(0x292929), 4.))
                .unwrap();
            s.control(h, "Focus", Role::Button).unwrap();
            s.set_web_focus_ring(h, true).unwrap();
            s.set_focus_ring(h, true).unwrap();
            s.render().unwrap();
            let before = s.pixels().to_vec();
            s.dispatch(Input::Tab(false));
            s.render().unwrap();
            let focused = s.pixels().to_vec();
            let sample = |y: u32| focused[(y * 96 * scale + 48 * scale) as usize];
            let y = (10 + border) * scale;
            for i in 0..scale {
                assert_eq!(sample(y + i), 0xffffff);
                assert_eq!(sample(y + i + scale), 0x101010);
                assert_eq!(sample(y + i + 2 * scale), 0x101010);
            }
            assert_eq!(sample(y + 3 * scale), 0x292929);
            if border == 1 {
                // The same 4 CSS px radius has different physical coverage
                // on the first row of the dark arc at each scale.
                let (x, expected) = if scale == 1 { (2, 171) } else { (6, 165) };
                let p = focused[(12 * scale * 96 * scale + 16 * scale + x) as usize];
                assert!((p & 255).abs_diff(expected) <= 1, "{p:x}");
                let white = focused[(11 * scale * 96 * scale + 15 * scale + x) as usize];
                let expected = if scale == 1 { 90 } else { 96 };
                assert!((white & 255).abs_diff(expected) <= 1, "{white:x}");
            }
            assert_eq!(s.hit_test((48 * scale) as i32, y as i32), None);
            s.set_focus_ring(h, false).unwrap();
            s.render().unwrap();
            assert_eq!(s.pixels(), before);
            s.set_focus_ring(h, true).unwrap();
            s.render().unwrap();
            assert_eq!(s.pixels(), focused);
        }
    }
}

#[test]
fn positioned_auto_paints_above_flow_but_below_later_positioned_content() {
    for scale in [1, 2] {
        let mut s = Scene::new(80 * scale, 60 * scale, scale as f32).unwrap();
        let front = s
            .append(s.root(), at(0., 0., 60., 40.), Visual::Empty)
            .unwrap();
        let button = s.append(front, at(0., 0., 60., 40.), panel()).unwrap();
        let flow = s
            .append(
                s.root(),
                at(0., 0., 80., 60.),
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        let later = s
            .append(
                flow,
                at(30., 0., 40., 40.),
                Visual::Panel(Ink::Rgb(0xff0000), 0.),
            )
            .unwrap();
        for h in [front, flow, button, later] {
            s.set_positioned_z_index(h, None).unwrap();
            s.set_overflow_visible(h, true, true).unwrap();
        }
        for h in [button, flow, later] {
            s.control(h, "Entry", Role::Button).unwrap();
            s.set_focus_ring(h, false).unwrap();
        }
        for h in [front, later] {
            s.set_positioned_paint(h, true).unwrap();
        }
        let check = |s: &mut Scene, above: bool, top| {
            s.render().unwrap();
            for (x, color, hit) in [
                (
                    15,
                    if above { 0 } else { 0xffffff },
                    if above { button } else { flow },
                ),
                (45, if top == later { 0xff0000 } else { 0 }, top),
            ] {
                assert_eq!(
                    s.pixels()[(15 * scale * 80 * scale + x * scale) as usize],
                    color
                );
                assert_eq!(
                    s.hit_test((x * scale) as i32, (15 * scale) as i32),
                    Some(hit)
                );
            }
        };
        check(&mut s, true, later);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(button));
        s.set_positioned_paint(front, false).unwrap();
        check(&mut s, false, later);
        s.set_positioned_paint(front, true).unwrap();
        s.set_positioned_z_index(flow, Some(0)).unwrap();
        check(&mut s, false, later);
        s.set_positioned_z_index(flow, None).unwrap();
        s.set_positioned_paint(later, false).unwrap();
        check(&mut s, true, button);
        s.set_positioned_paint(later, true).unwrap();
        check(&mut s, true, later);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(flow));
    }
}

#[test]
fn positioned_decoration_crosses_auto_ancestors_without_reordering_input() {
    for scale in [1, 2] {
        let mut s = Scene::new(80 * scale, 80 * scale, scale as f32).unwrap();
        let group = s
            .append(s.root(), at(0., 0., 60., 30.), Visual::Empty)
            .unwrap();
        let first = s.append(group, at(0., 0., 60., 30.), panel()).unwrap();
        let stripe = s
            .append(
                first,
                at(0., 28., 60., 6.),
                Visual::Panel(Ink::Rgb(0x00ff00), 0.),
            )
            .unwrap();
        let next = s
            .append(
                s.root(),
                at(0., 30., 60., 30.),
                Visual::Panel(Ink::Rgb(0xff0000), 0.),
            )
            .unwrap();
        for h in [first, next] {
            s.control(h, "Entry", Role::Button).unwrap();
            s.set_focus_ring(h, false).unwrap();
        }
        for h in [first, group] {
            s.set_overflow_visible(h, true, true).unwrap();
            s.set_positioned_z_index(h, None).unwrap();
        }
        s.set_positioned_paint(stripe, true).unwrap();
        s.set_pointer_events(stripe, false).unwrap();
        s.set_positioned_z_index(stripe, Some(1)).unwrap();
        let check = |s: &mut Scene, above| {
            s.render().unwrap();
            let (x, y) = (20 * scale, 31 * scale);
            assert_eq!(
                s.pixels()[(y * 80 * scale + x) as usize],
                if above { 0x00ff00 } else { 0xff0000 }
            );
            assert_eq!(s.hit_test(x as i32, y as i32), Some(next));
        };
        check(&mut s, true);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(first));
        s.set_positioned_z_index(group, Some(0)).unwrap();
        check(&mut s, false);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(next));
        s.set_positioned_z_index(group, None).unwrap();
        check(&mut s, true);
        s.set_z_index(first, 0).unwrap();
        check(&mut s, false);
        s.set_positioned_z_index(first, None).unwrap();
        check(&mut s, true);
        s.set_opacity(first, 0.8).unwrap();
        check(&mut s, false);
        s.set_opacity(first, 1.).unwrap();
        check(&mut s, true);
        s.set_clip_children(group, true).unwrap();
        check(&mut s, false);
        s.set_clip_children(group, false).unwrap();
        check(&mut s, true);
        s.set_transform(
            first,
            Affine {
                translate: [1., 0.],
                ..Default::default()
            },
        )
        .unwrap();
        check(&mut s, false);
        s.set_transform(first, Affine::default()).unwrap();
        check(&mut s, true);
        s.set_pointer_events(stripe, true).unwrap();
        check(&mut s, false);
        s.set_pointer_events(stripe, false).unwrap();
        check(&mut s, true);
        s.set_positioned_paint(stripe, false).unwrap();
        check(&mut s, false);
        s.set_positioned_paint(stripe, true).unwrap();
        check(&mut s, true);
        s.remove(stripe).unwrap();
        check(&mut s, false);
    }
}

#[test]
fn positioned_decorations_merge_with_atomic_siblings_in_source_order() {
    assert!(CAPABILITIES.contains(&("positioned-stacking", 1)));
    let mut s = Scene::new(60, 60, 1.).unwrap();
    let rect = || at(0., 0., 40., 40.);
    let early = s.append(s.root(), rect(), panel()).unwrap();
    let contents = s.append(early, rect(), panel()).unwrap();
    let host = s.append(s.root(), rect(), Visual::Empty).unwrap();
    let leaf = s.append(host, rect(), panel()).unwrap();
    let late = s.append(s.root(), rect(), panel()).unwrap();
    for h in [early, leaf, late] {
        s.set_positioned_z_index(h, Some(2)).unwrap();
    }
    s.set_pointer_events(leaf, false).unwrap();
    s.set_positioned_paint(leaf, true).unwrap();
    s.set_overflow_visible(host, true, true).unwrap();
    s.set_positioned_z_index(host, None).unwrap();
    let check = |s: &mut Scene, order: &[Handle]| {
        s.render().unwrap();
        let ids: Vec<_> = s
            .display_list()
            .iter()
            .map(|d| d.node)
            .filter(|h| *h != s.root())
            .collect();
        assert_eq!(ids, order);
    };
    check(&mut s, &[host, early, contents, leaf, late]);
    s.reorder_children(s.root(), &[late, host, early]).unwrap();
    check(&mut s, &[host, late, leaf, early, contents]);
    s.set_positioned_z_index(leaf, Some(3)).unwrap();
    check(&mut s, &[host, late, early, contents, leaf]);
    s.set_positioned_z_index(leaf, Some(-1)).unwrap();
    check(&mut s, &[host, leaf, late, early, contents]);
    s.set_positioned_z_index(leaf, Some(3)).unwrap();
    s.reparent(leaf, early).unwrap();
    check(&mut s, &[host, late, early, contents, leaf]);
    s.remove(leaf).unwrap();
    check(&mut s, &[host, late, early, contents]);
}
