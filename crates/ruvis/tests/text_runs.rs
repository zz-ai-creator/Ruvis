#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

#[cfg(windows)]
#[test]
fn mixed_script_coverage_survives_replay_without_leaking_lcd_to_alpha_layers() {
    let place = |left, width| Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(left),
            top: length(4.),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(width),
            height: length(28.),
        },
        ..Default::default()
    };
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(400, 88, scale).unwrap();
        let root = scene.root();
        let group = scene.append(root, place(0., 160.), Visual::Empty).unwrap();
        let label = scene.append(group, place(4., 148.), Visual::Empty).unwrap();
        scene
            .set_text_style(
                label,
                TextStyle {
                    families: vec!["Segoe UI".into(), "Microsoft YaHei UI".into()],
                    ..Default::default()
                },
            )
            .unwrap();
        let sibling = scene.append(root, place(170., 16.), Visual::Empty).unwrap();
        for (bg, fg) in [(0xffffff, 0), (0x202020, 0xffffff)] {
            scene
                .apply(vec![Change::Visual(root, Visual::Panel(Ink::Rgb(bg), 0.))])
                .unwrap();
            for size in [13., 14.] {
                scene
                    .apply(vec![Change::Visual(
                        label,
                        Visual::Text("Aa 中文 18".into(), size, 400, Ink::Rgb(fg)),
                    )])
                    .unwrap();
                scene.render().unwrap();
                let full = scene.pixels().to_vec();
                let lcd = |pixels: &[u32]| pixels.iter().any(|&p| p & 255 != (p >> 16) & 255);
                assert!(lcd(&full));
                // Force full composition without changing the text's backing.
                scene.set_opacity(sibling, 0.5).unwrap();
                scene.trim_window_caches();
                scene.render().unwrap();
                assert!(full == scene.pixels());
                // This layer has no local backing. Its text must be grayscale.
                scene.set_opacity(group, 0.5).unwrap();
                scene.render().unwrap();
                assert!(scene.pixels().iter().any(|&p| p != bg));
                assert!(!lcd(scene.pixels()));
                let gray = scene.pixels().to_vec();
                scene.trim_window_caches();
                scene.render().unwrap();
                assert!(gray == scene.pixels());
                scene.set_opacity(group, 1.).unwrap();
                scene.set_opacity(sibling, 1.).unwrap();
                scene.render().unwrap();
                assert!(full == scene.pixels());
            }
        }
    }
}

fn fixture(scale: u32) -> (Scene, Handle, Vec<TextRun>) {
    let mut scene = Scene::new(240 * scale, 180 * scale, scale as f32).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(86.),
                    height: auto(),
                },
                align_self: Some(AlignSelf::START),
                ..Default::default()
            },
            Visual::Text(String::new(), 16., 400, Ink::Rgb(0)),
        )
        .unwrap();
    scene
        .set_text_style(
            h,
            TextStyle {
                wrap: true,
                line_height: Some(30.),
                families: vec!["Segoe UI".into()],
                ..Default::default()
            },
        )
        .unwrap();
    let red = TextRun {
        text: "Hello ".into(),
        size: 16.,
        weight: 400,
        italic: false,
        underline: false,
        ink: Ink::Rgb(0xff0000),
    };
    let blue = TextRun {
        text: "world\nÉcho".into(),
        size: 22.,
        weight: 700,
        italic: true,
        underline: true,
        ink: Ink::Rgb(0x0000ff),
    };
    let runs = vec![red, blue];
    scene.set_text_runs(h, runs.clone()).unwrap();
    (scene, h, runs)
}

#[test]
fn wrapped_label_uses_content_width_for_flex_cross_size() {
    for scale in [1, 2] {
        let (mut s, seed, mut runs) = fixture(scale);
        runs.truncate(1);
        runs[0].text = "Hello world".into();
        s.set_text_runs(seed, runs.clone()).unwrap();
        let full = s.text_metrics(seed, None).unwrap().width;
        let mut cases = Vec::new();
        for (row, (pad, border, extra, fixed, expected)) in [
            (2., 0., 1., false, 60.),
            (0., 2., 1., false, 60.),
            (1., 1., 5., false, 30.),
            (2., 0., 1., true, 48.),
        ]
        .into_iter()
        .enumerate()
        {
            let edges = |v| Rect {
                left: length(v),
                right: length(v),
                top: length(0.),
                bottom: length(0.),
            };
            let p = s
                .append(
                    s.root(),
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            top: length(row as f32 * 20.),
                            left: length(0.),
                            right: auto(),
                            bottom: auto(),
                        },
                        size: Size {
                            width: length(220.),
                            height: length(80.),
                        },
                        align_items: AlignItems::CENTER,
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            let h = s
                .append(
                    p,
                    Style {
                        size: Size {
                            width: length(full + extra),
                            height: if fixed { length(48.) } else { auto() },
                        },
                        padding: edges(pad),
                        border: edges(border),
                        ..Default::default()
                    },
                    Visual::Text(String::new(), 16., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    wrap: true,
                    line_height: Some(30.),
                    families: vec!["Segoe UI".into()],
                    ..Default::default()
                },
            )
            .unwrap();
            s.set_text_runs(h, runs.clone()).unwrap();
            cases.push((h, expected));
        }
        s.render().unwrap();
        for (h, expected) in cases {
            assert_eq!(s.layout_bounds(h).unwrap().unwrap()[3], expected);
        }
    }
}

#[test]
fn inline_runs_wrap_restyle_and_reset() {
    for scale in [1, 2] {
        let (mut scene, h, mut runs) = fixture(scale);
        let wide = scene.text_metrics(h, None).unwrap();
        let narrow = scene.text_metrics(h, Some(86.)).unwrap();
        assert_eq!(wide.height, 60.);
        assert!(narrow.height > wide.height);
        scene.render().unwrap();
        assert_eq!(scene.layout_bounds(h).unwrap().unwrap()[3], narrow.height);
        assert!(
            matches!(scene.properties(h).unwrap().0, Visual::Text(s,..) if s=="Hello world\nÉcho")
        );
        for color in [0xff0000, 0x0000ff] {
            assert!(scene.pixels().contains(&color));
        }
        let before = scene.pixels().to_vec();
        runs[1].underline = false;
        scene.set_text_runs(h, runs.clone()).unwrap();
        scene.render().unwrap();
        assert_ne!(before, scene.pixels());
        assert_eq!(scene.text_metrics(h, None).unwrap().width, wide.width);
        runs[1].weight = 0;
        assert!(matches!(scene.set_text_runs(h, runs), Err(Error::Invalid)));
        scene.set_text_runs(h, Vec::new()).unwrap();
        scene.render().unwrap();
        assert!(!scene.pixels().contains(&0xff0000));
        assert!(!scene.pixels().contains(&0x0000ff));
    }
}

#[cfg(all(feature = "skia-gpu", windows))]
#[test]
#[ignore = "requires Windows Vulkan"]
fn inline_runs_skia_gpu() {
    for scale in [1, 2] {
        let (mut scene, _, _) = fixture(scale);
        scene.render().unwrap();
        let expected = scene.pixels().to_vec();
        scene.render_skia_gpu().unwrap();
        assert_eq!(
            expected
                .iter()
                .zip(scene.pixels())
                .filter(|(a, b)| a != b)
                .count(),
            0
        );
    }
}
#[test]
fn inline_runs_follow_float_exclusions() {
    let mut s = Scene::new(200, 160, 1.).unwrap();
    let block = Style {
        display: Display::Block,
        ..Default::default()
    };
    let parent = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(200.),
                    height: length(160.),
                },
                ..block.clone()
            },
            Visual::Empty,
        )
        .unwrap();
    s.append(
        parent,
        Style {
            float: taffy::Float::Left,
            size: Size {
                width: length(80.),
                height: length(30.),
            },
            ..block.clone()
        },
        Visual::Empty,
    )
    .unwrap();
    let h = s
        .append(
            parent,
            block,
            Visual::Text(String::new(), 16., 400, Ink::Rgb(0)),
        )
        .unwrap();
    s.set_text_style(
        h,
        TextStyle {
            wrap: true,
            line_height: Some(20.),
            ..Default::default()
        },
    )
    .unwrap();
    let run = TextRun {
        text: "Hello world across several lines ".into(),
        size: 16.,
        weight: 400,
        italic: false,
        underline: true,
        ink: Ink::Rgb(0xff0000),
    };
    let tail = TextRun {
        text: "and the blue suffix".into(),
        ink: Ink::Rgb(0x0000ff),
        ..run
    };
    s.set_text_runs(h, vec![run, tail]).unwrap();
    s.render().unwrap();
    assert!(s.pixels()[..8000].contains(&0xff0000));
    assert!(s.pixels()[8000..].contains(&0x0000ff));
    assert!(
        s.pixels()[..8000]
            .chunks_exact(200)
            .all(|row| row[..80].iter().all(|&c| c == 0xffffff))
    );
}

#[test]
fn fragment_widths_use_logical_grid_before_accumulation() {
    for scale in [1, 2] {
        let (mut s, h, runs) = fixture(scale);
        let mut spans = runs;
        spans[1].text = "Beta".into();
        spans[0].text = "Alpha ".into();
        let mut sum = 0.;
        for span in &spans {
            s.set_text_runs(h, vec![span.clone()]).unwrap();
            // Whitespace at the end of a wrapping paragraph hangs outside
            // its advance. Measure without collapsing that space.
            s.set_text_style(h, TextStyle::default()).unwrap();
            let width = s.text_metrics(h, None).unwrap().width;
            assert_eq!(width * 64., (width * 64.).ceil());
            sum += width;
        }
        s.set_text_runs(h, spans).unwrap();
        assert_eq!(s.text_metrics(h, None).unwrap().width, sum);
    }
}

#[test]
#[cfg(windows)]
fn visible_text_ink_respects_ancestor_clip() {
    let mut s = Scene::new(180, 80, 1.).unwrap();
    let block = Style {
        display: Display::Block,
        ..Default::default()
    };
    let parent = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(160.),
                    height: length(20.),
                },
                ..block.clone()
            },
            Visual::Empty,
        )
        .unwrap();
    let h = s
        .append(
            parent,
            block,
            Visual::Text("gyp".into(), 32., 700, Ink::Rgb(0)),
        )
        .unwrap();
    s.set_text_style(
        h,
        TextStyle {
            line_height: Some(20.),
            families: vec!["Segoe UI".into()],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_overflow_visible(h, false, true).unwrap();
    s.render().unwrap();
    let original = s.layout_bounds(h).unwrap();
    assert!(s.pixels()[180 * 20..].iter().all(|&p| p == 0xffffff));
    s.set_overflow_visible(parent, false, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap(), original);
    assert!(s.pixels()[180 * 20..].contains(&0));
    s.set_overflow_visible(h, false, false).unwrap();
    s.render().unwrap();
    assert!(s.pixels()[180 * 20..].iter().all(|&p| p == 0xffffff));
}

#[test]
#[cfg(windows)]
fn underline_preserves_descenders_and_fractional_edges() {
    for scale in [1, 2] {
        let (mut s, h, mut runs) = fixture(scale);
        runs.truncate(1);
        runs[0].text = "Open".into();
        runs[0].ink = Ink::Rgb(0);
        s.set_text_runs(h, runs.clone()).unwrap();
        s.render().unwrap();
        let plain = s.pixels().to_vec();
        runs[0].underline = true;
        s.set_text_runs(h, runs).unwrap();
        s.render().unwrap();
        let stride = 240 * scale as usize;
        let width = s.text_metrics(h, None).unwrap().width * scale as f32;
        assert!(width.fract() > 0.);
        let edge = width.floor() as usize;
        let mut found = false;
        for (a, b) in plain
            .chunks_exact(stride)
            .zip(s.pixels().chunks_exact(stride))
        {
            if a[edge] == b[edge] {
                continue;
            }
            let gray = 255 - (width.fract() * 255. - 0.5).ceil() as u32;
            assert_eq!(b[edge], gray * 0x010101);
            assert!(a[..edge].iter().any(|&v| v != 0xffffff));
            assert!(
                a[..edge]
                    .iter()
                    .zip(&b[..edge])
                    .any(|(&x, &y)| x == 0xffffff && y == 0)
            );
            assert!(
                a[..edge]
                    .iter()
                    .zip(&b[..edge])
                    .any(|(&x, &y)| x == 0xffffff && y == 0xffffff)
            );
            found = true;
        }
        assert!(found);
    }
}

#[test]
fn double_underline_has_its_own_color_and_restores() {
    for scale in [1, 2] {
        let (mut s, h, mut runs) = fixture(scale);
        runs.truncate(1);
        runs[0].text = "Title".into();
        runs[0].underline = true;
        runs[0].ink = Ink::Rgb(0x115ea3);
        s.set_text_runs(h, runs).unwrap();
        s.render().unwrap();
        let initial = s.pixels().to_vec();
        let width = s.text_metrics(h, None).unwrap().width;
        let colored_rows = |s: &Scene| {
            s.pixels()
                .chunks_exact(240 * scale as usize)
                .enumerate()
                .filter_map(|(y, row)| row.contains(&0xff0000).then_some(y))
                .collect::<Vec<_>>()
        };
        s.set_underline_style(h, UnderlineStyle::Solid, Some(Ink::Rgb(0xff0000)))
            .unwrap();
        s.render().unwrap();
        let mut rows = colored_rows(&s);
        assert!(!rows.is_empty());
        let single = rows.len();
        rows.extend_from_within(..);
        for y in &mut rows[single..] {
            *y += 2 * single;
        }
        s.set_underline_style(h, UnderlineStyle::Double, Some(Ink::Rgb(0xff0000)))
            .unwrap();
        s.render().unwrap();
        assert_eq!(colored_rows(&s), rows);
        assert_eq!(s.text_metrics(h, None).unwrap().width, width);
        s.set_underline_style(h, UnderlineStyle::Solid, None)
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels(), initial);
    }
}
