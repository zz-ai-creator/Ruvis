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
fn frame(color: [u8; 4]) -> SurfaceBitmap {
    SurfaceBitmap::rgba8(16, 8, color.repeat(128)).unwrap()
}
#[test]
fn validation_and_sharing() {
    fn shared<T: Send + Sync>() {}
    shared::<SurfaceBitmap>();
    for (w, h) in [
        (0, 1),
        (2, 1),
        (1, 2),
        (u32::MAX, u32::MAX),
        (32_000_001, 1),
    ] {
        assert!(SurfaceBitmap::from_rgba8(w, h, &[0; 4]).is_err());
    }
    let image = std::thread::spawn(|| SurfaceBitmap::from_rgba8(1, 1, &[0; 4]).unwrap())
        .join()
        .unwrap();
    assert_eq!(image.clone().size(), [1, 1]);
}
fn composite(mut render: impl FnMut(&mut Scene)) {
    let mut s = Scene::new(32, 32, 1.).unwrap();
    let h = s
        .append(s.root(), rect(32., 32.), Visual::Panel(Ink::Rgb(255), 0.))
        .unwrap();
    s.set_surface(h, Some(Surface::new(|_| panic!()))).unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 0, 0, 128])))
        .unwrap();
    s.set_image_fit(h, ImageFit::Contain).unwrap();
    s.set_image_position(h, [0., 1.]).unwrap();
    render(&mut s);
    assert_eq!(s.surface_layout(h).unwrap().fitted, [0., 16., 32., 16.]);
    assert_eq!(s.pixels()[0], 255);
    assert_eq!(s.pixels()[24 * 32 + 16], 0x80007f);
    let count = s.measurements(h).unwrap();
    s.set_surface_bitmap(h, Some(frame([0, 255, 0, 255])))
        .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[24 * 32 + 16], 0xff00);
    assert_eq!(s.measurements(h).unwrap(), count);
    s.set_surface_intrinsic(h, Some([8., 8.])).unwrap();
    s.set_clip_radius_ratio(h, 0.5).unwrap();
    s.set_opacity(h, 0.5).unwrap();
    render(&mut s);
    let d = s.surface_diagnostics(h).unwrap();
    assert!(d.rounded && d.visible && d.translucent);
    assert_eq!(s.pixels()[0], 0xffffff);
    assert!(matches!(s.pixels()[8 * 32 + 16], 0x7fff7f | 0x80ff80));
    s.set_opacity(h, 1.).unwrap();
    s.apply(vec![Change::Visual(
        h,
        Visual::Panel(Ink::Rgb(0x123456), 0.),
    )])
    .unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 255, 255, 0])))
        .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[16 * 32 + 16], 0x123456);
    s.set_surface_bitmap(h, None).unwrap();
    s.set_surface_intrinsic(h, None).unwrap();
    render(&mut s);
    assert!(s.surface_layout(h).is_none());
    assert_eq!(s.pixels()[16 * 32 + 16], 0x123456);
}
#[test]
fn software() {
    composite(|s| {
        s.render().unwrap();
    })
}
#[cfg(all(windows, feature = "gles"))]
#[test]
#[ignore = "Requires ANGLE libraries beside the executable"]
fn angle() {
    composite(|s| {
        let stats = s.render_angle().unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    })
}
#[test]
fn stacking_and_switching() {
    let mut s = Scene::new(32, 32, 1.).unwrap();
    let h = s.append(s.root(), rect(40., 32.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 0, 0, 255])))
        .unwrap();
    s.set_image_fit(h, ImageFit::Cover).unwrap();
    let top = s
        .append(s.root(), rect(32., 32.), Visual::Panel(Ink::Rgb(0), 0.))
        .unwrap();
    s.render().unwrap();
    let d = s.surface_diagnostics(h).unwrap();
    assert!(d.clipped && d.occluded && d.overlap);
    assert_eq!(s.pixels()[16], 0);
    s.set_opacity(top, 0.5).unwrap();
    s.render().unwrap();
    let d = s.surface_diagnostics(h).unwrap();
    assert!(!d.occluded && d.overlap);
    s.set_surface(h, Some(Surface::new(|_| panic!()))).unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().intrinsic, [40., 32.]);
    s.set_surface(h, None).unwrap();
    assert!(s.surface_layout(h).is_none());
}

#[test]
fn translated_frame_tracks_content_and_clip() {
    let mut s = Scene::new(80, 40, 2.).unwrap();
    let h = s.append(s.root(), rect(32., 16.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(frame([255, 0, 0, 255])))
        .unwrap();
    s.set_transform(
        h,
        Affine {
            translate: [12., 2.],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    let d = s.surface_diagnostics(h).unwrap();
    assert!(d.visible && d.transformed && d.clipped);
    let l = s.surface_layout(h).unwrap();
    assert_eq!(l.fitted, [12., 2., 32., 16.]);
    assert_eq!(l.host_to_source([28., 10.]), Some([8., 4.]));
    assert_eq!(s.pixels()[20 * 80 + 56], 0xff0000);
    s.set_opacity(h, 0.).unwrap();
    s.render().unwrap();
    assert!(!s.surface_diagnostics(h).unwrap().visible);
}

#[test]
fn fit_modes_and_frame_remeasurement() {
    let mut s = Scene::new(80, 80, 1.25).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.set_surface_bitmap(h, Some(frame([0, 255, 0, 255])))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().content, [0., 0., 16., 8.]);
    s.set_surface_bitmap(
        h,
        Some(SurfaceBitmap::rgba8(8, 16, [255, 0, 0, 255].repeat(128)).unwrap()),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().content, [0., 0., 8., 16.]);
    s.apply(vec![Change::Layout(h, Box::new(rect(32., 32.)))])
        .unwrap();
    for (fit, expected) in [
        (ImageFit::Cover, [0., -16., 32., 64.]),
        (ImageFit::Contain, [8., 0., 16., 32.]),
        (ImageFit::Stretch, [0., 0., 32., 32.]),
        (ImageFit::Natural, [12., 8., 8., 16.]),
        (ImageFit::ScaleDown, [12., 8., 8., 16.]),
    ] {
        s.set_image_fit(h, fit).unwrap();
        s.render().unwrap();
        assert_eq!(s.surface_layout(h).unwrap().fitted, expected);
        assert_eq!(s.pixels()[20 * 80 + 20], 0xff0000);
        assert_eq!(
            s.pixels()[20 * 80 + 2],
            if expected[0] == 0. {
                0xff0000
            } else {
                0xffffff
            }
        );
    }
}

#[test]
fn rotated_and_mirrored_coordinates() {
    let mut s = Scene::new(80, 80, 2.).unwrap();
    let h = s.append(s.root(), rect(32., 32.), Visual::Empty).unwrap();
    s.set_surface_bitmap(h, Some(frame([0, 255, 0, 255])))
        .unwrap();
    s.set_image_fit(h, ImageFit::Stretch).unwrap();
    for (degrees, scale, host) in [(90., [1., 1.], [24., 8.]), (0., [-1., 1.], [24., 8.])] {
        s.set_transform(
            h,
            Affine {
                degrees,
                scale,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let layout = s.surface_layout(h).unwrap();
        let p = layout.source_to_host([4., 2.]).unwrap();
        assert!((p[0] - host[0]).abs() < 0.0001 && (p[1] - host[1]).abs() < 0.0001);
        let q = layout.host_to_source(host).unwrap();
        assert!((q[0] - 4.).abs() < 0.0001 && (q[1] - 2.).abs() < 0.0001);
    }
    s.set_transform(
        h,
        Affine {
            degrees: 45.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.surface_layout(h).unwrap().host_to_source([1., 1.]), None);
}
