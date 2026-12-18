#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn rect(w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}
fn geometry(z: f32) -> (Scene, Handle, Handle) {
    let mut scene = Scene::new((320. * z) as u32, (200. * z) as u32, z).unwrap();
    let parent = scene
        .append(scene.root(), rect(160., 116.), Visual::Empty)
        .unwrap();
    let node = scene
        .append(
            parent,
            Style {
                padding: Rect::length(6.),
                border: Rect::length(2.),
                ..rect(216., 116.)
            },
            Visual::Empty,
        )
        .unwrap();
    scene
        .set_surface(
            node,
            Some(Surface::new(|_| panic!("Offscreen scenes must not mount"))),
        )
        .unwrap();
    scene
        .set_surface_intrinsic(node, Some([100., 100.]))
        .unwrap();
    (scene, parent, node)
}
#[test]
fn fit_clip_scale_and_inverse() {
    fn threaded<T: Send + Sync>() {}
    threaded::<SurfaceTarget>();
    for scale in [1., 1.25, 2.] {
        let (mut s, _, h) = geometry(scale);
        for (fit, expected) in [
            (ImageFit::Stretch, [8., 8., 200., 100.]),
            (ImageFit::Contain, [58., 8., 100., 100.]),
            (ImageFit::Cover, [8., -42., 200., 200.]),
            (ImageFit::Natural, [58., 8., 100., 100.]),
            (ImageFit::ScaleDown, [58., 8., 100., 100.]),
        ] {
            s.set_image_fit(h, fit).unwrap();
            s.render().unwrap();
            let l = s.surface_layout(h).unwrap();
            assert_eq!(l.content, [8., 8., 200., 100.]);
            assert_eq!(l.fitted, expected);
            assert!(l.visible);
            assert_eq!(l.scale, scale);
            assert_eq!(l.host_to_source([108., 58.]), Some([50., 50.]));
            assert_eq!(l.source_to_host([50., 50.]), Some([108., 58.]));
            assert_eq!(l.host_to_source([160., 58.]), None);
            assert_eq!(l.host_to_source([0., 58.]), None);
            if fit == ImageFit::Cover {
                assert_eq!(l.clip, [8., 8., 152., 100.]);
                assert_eq!(l.source_to_host([0., 0.]), None);
                assert_eq!(
                    l.local_clip(),
                    [
                        0,
                        (8. * scale).round() as i32 - (-42. * scale).round() as i32,
                        (152. * scale) as i32,
                        (100. * scale) as i32
                    ]
                );
            }
        }
        s.set_image_position(h, [1., 0.]).unwrap();
        s.render().unwrap();
        assert_eq!(s.surface_layout(h).unwrap().fitted, [108., 8., 100., 100.]);
    }
}
#[test]
fn intrinsic_auto_axis_visibility_and_disposal() {
    let (mut s, parent, h) = geometry(1.);
    s.set_surface_intrinsic(h, Some([80., 40.])).unwrap();
    assert!(s.set_surface_intrinsic(h, Some([f32::NAN, 1.])).is_err());
    for (width, height, w, hgt) in [
        (auto(), auto(), 80., 40.),
        (length(100.), auto(), 100., 50.),
        (auto(), length(60.), 120., 60.),
    ] {
        s.apply(vec![Change::Layout(
            h,
            Box::new(Style {
                size: Size { width, height },
                position: Position::Absolute,
                ..Default::default()
            }),
        )])
        .unwrap();
        s.render().unwrap();
        assert_eq!(s.surface_layout(h).unwrap().content, [0., 0., w, hgt]);
    }
    s.apply(vec![Change::Layout(
        parent,
        Box::new(Style {
            display: Display::None,
            ..Default::default()
        }),
    )])
    .unwrap();
    s.render().unwrap();
    assert!(!s.surface_layout(h).unwrap().visible);
    s.apply(vec![Change::Layout(parent, Box::new(rect(160., 116.)))])
        .unwrap();
    s.resize(640, 400, 2.).unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().pixels(), [0, 0, 240, 120]);
    s.remove(parent).unwrap();
    assert_eq!(s.surface_layout(h), None);
    assert!(s.set_surface(h, None).is_err());
}

#[test]
fn scroll_moves_the_destination_and_clips_source_coordinates() {
    let (mut scene, parent, h) = geometry(2.);
    scene.scroll_area(parent, 420.).unwrap();
    scene.render().unwrap();
    scene.scroll_to(parent, 40.).unwrap();
    scene.render().unwrap();
    let l = scene.surface_layout(h).unwrap();
    assert_eq!(l.content, [8., -32., 200., 100.]);
    assert_eq!(l.clip, [8., 0., 152., 68.]);
    assert_eq!(l.local_clip(), [0, 64, 304, 136]);
    assert_eq!(l.host_to_source([8., 0.]), Some([0., 32.]));
    assert_eq!(l.source_to_host([0., 31.]), None);
    scene.scroll_to(parent, 200.).unwrap();
    scene.render().unwrap();
    assert!(!scene.surface_layout(h).unwrap().visible);
    scene.scroll_to(parent, 0.).unwrap();
    scene.render().unwrap();
    assert!(scene.surface_layout(h).unwrap().visible);
    scene.set_surface(h, None).unwrap();
    scene.set_surface_intrinsic(h, None).unwrap();
    assert_eq!(scene.surface_layout(h), None);
}
