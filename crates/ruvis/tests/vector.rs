#![cfg(feature = "ui")]
use ruvis::ui::{
    resources::{FillRule, PathBuilder, Stroke},
    taffy::prelude::*,
    *,
};

fn view(s: &mut Scene, shape: Vector) -> Handle {
    s.append(
        s.root(),
        Style {
            position: Position::Absolute,
            size: Size {
                width: length(80.),
                height: length(64.),
            },
            ..Default::default()
        },
        Visual::Vector(shape),
    )
    .unwrap()
}
fn ring(rule: FillRule) -> Vector {
    let mut p = PathBuilder::new();
    for i in [4., 20.] {
        p.move_to(i, i);
        p.line_to(80. - i, i);
        p.line_to(80. - i, 64. - i);
        p.line_to(i, 64. - i);
        p.close();
    }
    Vector::path(p.finish().unwrap(), Some((Ink::Rgb(0xff0000), rule)), None).unwrap()
}
fn curve() -> Vector {
    let mut p = PathBuilder::new();
    p.move_to(4., 32.);
    p.quad_to(20., 0., 36., 32.);
    p.cubic_to(48., 60., 62., 60., 76., 32.);
    Vector::path(
        p.finish().unwrap(),
        None,
        Some((
            Ink::Rgb(0x00aa33),
            Stroke {
                width: 6.,
                ..Default::default()
            },
        )),
    )
    .unwrap()
}
#[test]
fn winding_follows_the_curve_between_flattened_vertices() {
    let mut p = PathBuilder::new();
    p.move_to(0., 0.);
    p.quad_to(1., 0.03, 2., 0.);
    let path = p.finish().unwrap();
    for rule in [FillRule::Winding, FillRule::EvenOdd] {
        let fill = |ink| Vector::path(path.clone(), Some((ink, rule)), None).unwrap();
        let visible = fill(Ink::Accent);
        assert!(visible.contains([1., 0.01]));
        assert!(!visible.contains([1., 0.02]));
        assert!(!visible.contains([f32::NAN, 0.01]));
        assert!(!fill(Ink::Rgba(0)).contains([1., 0.01]));
    }
}

#[test]
fn retained_paths() {
    assert!(Vector::line([0., 0.], [2., 4.], 0., Ink::Accent).is_err());
    assert!(Vector::polyline(&[[0., 0.]], 1., Ink::Accent).is_err());
    assert!(Vector::ellipse([0., 0., 5., 5.], None, None).is_err());
    assert!(ring(FillRule::Winding).contains([40., 32.]));
    assert!(!ring(FillRule::EvenOdd).contains([40., 32.]));
    assert!(curve().contains([20., 16.]));
    for scale in [1., 1.25, 2.] {
        let w = (128. * scale) as usize;
        let mut s = Scene::new(w as u32, w as u32, scale).unwrap();
        let h = view(&mut s, ring(FillRule::EvenOdd));
        s.control(h, "Ring", Role::Button).unwrap();
        let pos = |x: f32| (x * scale) as i32;
        let pixel = |x, y| pos(y) as usize * w + pos(x) as usize;
        s.render().unwrap();
        assert_eq!(s.hit_test(pos(40.), pos(32.)), None);
        assert_eq!(s.hit_test(pos(8.), pos(8.)), Some(h));
        assert_eq!(s.pixels()[pixel(8., 8.)], 0xff0000);
        assert!(s.render().unwrap().damage.is_none());
        let line = Vector::line([0., 32.], [110., 32.], 6., Ink::Accent).unwrap();
        s.apply(vec![
            Change::Visual(h, Visual::Vector(line)),
            Change::Accent(0x112233),
        ])
        .unwrap();
        let frame = s.render().unwrap();
        assert_eq!(frame.layout_passes, 0);
        assert_eq!(s.pixels()[pixel(8., 8.)], 0xffffff);
        assert_eq!(s.pixels()[pixel(40., 32.)], 0x112233);
        assert_eq!(s.pixels()[pixel(85., 32.)], 0xffffff);
        s.apply(vec![Change::Accent(0x778899)]).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[pixel(40., 32.)], 0x778899);
        s.set_transform(
            h,
            Affine {
                degrees: 90.,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        assert_eq!(s.hit_test(pos(40.), pos(10.)), Some(h));
        assert_eq!(s.hit_test(pos(10.), pos(32.)), None);
        assert_eq!(s.pixels()[pixel(40., 10.)], 0x778899);
        s.remove(h).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[pixel(40., 10.)], 0xffffff);
    }
}

#[test]
fn parent_clips_and_activates_only_on_ink() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let parent = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(42.),
                    height: length(60.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let v = Vector::ellipse([0., 0., 60., 60.], Some(Ink::Rgb(0)), None).unwrap();
    let h = s
        .append(
            parent,
            Style {
                position: Position::Absolute,
                size: Size {
                    width: length(60.),
                    height: length(60.),
                },
                ..Default::default()
            },
            Visual::Vector(v),
        )
        .unwrap();
    s.control(h, "Circle", Role::Button).unwrap();
    s.set_opacity(parent, 0.5).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(1, 1), None);
    assert_eq!(s.hit_test(46, 30), None);
    assert_eq!(s.pixels()[30 * 120 + 46], 0xffffff);
    assert_eq!(s.pixels()[30 * 120 + 30], 0x7f7f7f);
    s.dispatch(Input::Down(30, 30));
    assert_eq!(s.dispatch(Input::Up(30, 30)), Some(h));
    s.dispatch(Input::Down(30, 30));
    assert_eq!(s.dispatch(Input::Up(1, 1)), None);
}
#[cfg(all(
    feature = "skia-gpu",
    any(windows, target_os = "linux", target_os = "macos")
))]
#[test]
#[ignore = "Requires a hardware Skia GPU adapter"]
fn vector_hardware() {
    for k in [1, 2] {
        let w = 96 * k;
        let mut s = Scene::new(w, w, k as f32).unwrap();
        if let Ok(id) = std::env::var("RUVIS_TEST_LUID") {
            s.set_skia_gpu_adapter(Some(id.parse().unwrap()));
        }
        let shared = ring(FillRule::EvenOdd);
        let a = view(&mut s, shared.clone());
        let b = view(&mut s, shared);
        s.set_opacity(a, 0.5).unwrap();
        s.set_opacity(b, 0.5).unwrap();
        s.render().unwrap();
        let reference = s.pixels().to_vec();
        let stats = s.render_skia_gpu().unwrap();
        assert_eq!(
            (stats.gpu_uploads, stats.gpu_atlas_bytes, stats.gpu_paths),
            (0, 0, 2)
        );
        assert_eq!(stats.rasterized, 0);
        assert_eq!(s.pixels(), reference);
        s.remove(a).unwrap();
        s.remove(b).unwrap();
        let mut shapes = vec![
            ring(FillRule::EvenOdd),
            curve(),
            Vector::ellipse(
                [8., 8., 64., 48.],
                Some(Ink::Rgb(0x003366)),
                Some((
                    Ink::Rgb(0xeebb00),
                    Stroke {
                        width: 4.,
                        ..Default::default()
                    },
                )),
            )
            .unwrap(),
            Vector::polyline(
                &[[0., 32.], [40., 32.], [100., 32.]],
                6.,
                Ink::Rgb(0x003366),
            )
            .unwrap(),
        ];
        // More than one atlas row, with disjoint contours.
        let mut p = PathBuilder::new();
        for x in 0..10 {
            for y in 0..8 {
                let (l, t) = ((x * 8) as f32, (y * 8) as f32);
                p.move_to(l, t);
                p.line_to(l + 4., t);
                p.line_to(l + 4., t + 4.);
                p.line_to(l, t + 4.);
                p.close();
            }
        }
        shapes.push(
            Vector::path(
                p.finish().unwrap(),
                Some((Ink::Rgb(0x664433), FillRule::Winding)),
                None,
            )
            .unwrap(),
        );
        let h = view(&mut s, shapes[0].clone());
        for (i, v) in shapes.drain(..).enumerate() {
            s.apply(vec![Change::Visual(h, Visual::Vector(v))]).unwrap();
            if i == 4 {
                s.set_transform(h, Affine::default()).unwrap();
            }
            if i == 3 {
                s.set_transform(
                    h,
                    Affine {
                        degrees: 90.,
                        ..Default::default()
                    },
                )
                .unwrap();
            }
            s.render().unwrap();
            let reference = s.pixels().to_vec();
            let stats = s.render_skia_gpu().unwrap();
            assert!(
                stats.gpu_renderer.is_some()
                    && stats.gpu_fallback.is_none()
                    && stats.gpu_batches > 0
            );
            assert_eq!(stats.rasterized, 0);
            assert_eq!(
                (stats.gpu_uploads, stats.gpu_atlas_bytes, stats.gpu_paths),
                (0, 0, 1)
            );
            let mut diff = 0;
            for (j, (&a, &b)) in reference.iter().zip(s.pixels()).enumerate() {
                if a != b {
                    diff += 1;
                }
                let (x, y) = (j % w as usize, j / w as usize);
                if i == 0
                    || i >= 3
                    || (x > 0
                        && y > 0
                        && x + 1 < w as usize
                        && y + 1 < w as usize
                        && [-1, 0, 1].iter().all(|d| {
                            [-1, 0, 1]
                                .iter()
                                .all(|e| reference[(j as i32 + d * w as i32 + e) as usize] == a)
                        }))
                {
                    assert_eq!(a, b, "shape {i} at {x},{y}");
                }
            }
            println!(
                "{:?} {k}x shape={i} rgb_diff={diff} uploads={} batches={}",
                stats.gpu_renderer, stats.gpu_uploads, stats.gpu_batches
            );
            assert!(reference.iter().any(|&c| c != 0xffffff));
        }
    }
}
