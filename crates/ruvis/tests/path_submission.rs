#![cfg(feature = "ui")]
use ruvis::ui::{
    canvas::{Brush, CanvasSubmission, FillRule, PathBuilder},
    taffy::prelude::*,
    *,
};
fn scene(scale: f32) -> (Scene, Handle) {
    let mut s = Scene::new((256. * scale) as u32, (128. * scale) as u32, scale).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(256.),
                    height: length(128.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    (s, h)
}
fn square() -> Vector {
    let mut b = PathBuilder::new();
    b.move_to(0., 0.);
    b.line_to(32., 0.);
    b.line_to(32., 24.);
    b.line_to(0., 24.);
    b.close();
    Vector::path(
        b.finish().unwrap(),
        Some((Ink::Rgb(0xff0000), FillRule::Winding)),
        None,
    )
    .unwrap()
}
fn mark(c: &mut Canvas2D) {
    c.state.fill = Brush::Solid([255, 0, 0, 255]);
    c.fill_rect([8., 8., 48., 32.]);
    c.begin_path();
    c.arc([64., 64.], 14., 0., std::f32::consts::TAU, false)
        .unwrap();
    c.set_line_dash(&[3., 4.], 0.).unwrap();
    c.stroke();
}
#[test]
fn recording_read_barrier_and_recovery() {
    let (mut s, h) = scene(1.);
    let mut c = Canvas2D::recording(256, 128).unwrap();
    let mut sw = Canvas2D::new(256, 128).unwrap();
    for canvas in [&mut c, &mut sw] {
        mark(canvas)
    }
    assert_eq!(
        c.get_image_data([0, 0], c.size()).unwrap(),
        sw.get_image_data([0, 0], sw.size()).unwrap()
    );
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(2));
    s.render().unwrap();
    let pixels = s.pixels().to_vec();
    sw.sync(&mut s, h).unwrap();
    s.render().unwrap();
    assert!(pixels == s.pixels());
    for canvas in [&mut c, &mut sw] {
        canvas.save();
        canvas.clip(FillRule::Winding);
        canvas.fill_rect([0., 0., 128., 128.]);
        canvas.restore();
        canvas
            .put_image_data([0, 0], [1, 1], &[8, 9, 10, 255])
            .unwrap();
        canvas.state.filters = vec![Effect::Blur(1.)];
        canvas.fill_rect([5., 6., 20., 22.]);
    }
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Bitmap);
    assert!(
        c.get_image_data([0, 0], c.size()).unwrap()
            == sw.get_image_data([0, 0], sw.size()).unwrap()
    );
    c.clear_rect([0., 0., 256., 128.]);
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(0));
    c.reset();
    mark(&mut c);
    assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Paths(2));
}
#[test]
fn mixed_tiles_and_backend_changes_preserve_output() {
    for scale in [1., 1.25, 2.] {
        let (mut s, h) = scene(scale);
        let mut d = Drawing::new();
        for (i, x) in [8., 164.].into_iter().enumerate() {
            let mut g = Graphic::new(square());
            g.transform = Matrix::from_translate(x, 12.);
            if i == 1 {
                g.effects.push(Effect::Blur(1.))
            }
            d.set(i as u64, g).unwrap();
        }
        let f = d
            .sync_paths(&mut s, h, [256, 128], Camera::default())
            .unwrap();
        assert_eq!((f.vector_tiles, f.bitmap_tiles), (1, 1));
        s.render().unwrap();
        let pixels = s.pixels().to_vec();
        assert_eq!(
            d.sync_paths(&mut s, h, [256, 128], Camera::default())
                .unwrap()
                .frame
                .tiles,
            0
        );
        d.sync(&mut s, h, [256, 128], Camera::default()).unwrap();
        s.render().unwrap();
        assert!(pixels == s.pixels());
        d.sync_paths(&mut s, h, [256, 128], Camera::default())
            .unwrap();
        s.render().unwrap();
        assert!(pixels == s.pixels());
        d.remove(0);
        assert_eq!(
            d.sync_paths(&mut s, h, [256, 128], Camera::default())
                .unwrap()
                .frame
                .tiles,
            1
        );
        s.render().unwrap();
        assert_ne!(pixels, s.pixels());
    }
}
#[cfg(all(feature = "gles", windows))]
#[test]
#[ignore = "requires ANGLE and RUVIS_TEST_LUID"]
fn path_backend() {
    let mut renderer = AngleRenderer::new(Some(
        std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap(),
    ))
    .unwrap();
    for scale in [1., 1.25, 2.] {
        let (mut s, h) = scene(scale);
        let mut d = Drawing::new();
        let shape = square();
        for (i, x) in [8., 112., 172.].into_iter().enumerate() {
            let mut g = Graphic::new(shape.clone());
            g.transform = Matrix::from_translate(x, 12.);
            d.set(0, g).unwrap();
            d.sync_paths(&mut s, h, [256, 128], Camera::default())
                .unwrap();
            let st = renderer.render(&mut s, false).unwrap();
            assert!(st.gpu_paths > 0);
            assert_eq!((st.gpu_readback_bytes, st.gpu_layer_bytes), (0, 0));
            if i > 0 {
                assert_eq!(st.gpu_upload_bytes, 0)
            }
            renderer.render(&mut s, true).unwrap();
            let rgb = s.pixels().to_vec();
            s.render().unwrap();
            assert!(
                rgb.iter()
                    .zip(s.pixels())
                    .all(|(a, b)| (a ^ b) & 0xffffff == 0)
            );
        }
        let mut g = Graphic::new(shape.clone());
        g.opacity = 0.5;
        d.set(0, g).unwrap();
        d.sync_paths(&mut s, h, [256, 128], Camera::default())
            .unwrap();
        let stats = renderer.render(&mut s, false).unwrap();
        assert_eq!(stats.gpu_paths, 0);
        assert!(stats.gpu_layer_bytes > 0);
    }
}

#[cfg(all(feature = "gles", windows))]
#[test]
#[ignore = "requires ANGLE and RUVIS_TEST_LUID"]
fn canvas_direct_and_bitmap() {
    let mut renderer = AngleRenderer::new(Some(
        std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap(),
    ))
    .unwrap();
    for scale in [1., 1.25, 2.] {
        let (mut s, h) = scene(scale);
        let mut c = Canvas2D::recording((256. * scale) as u32, (128. * scale) as u32).unwrap();
        c.scale(scale, scale);
        c.state.fill = Brush::Solid([255, 0, 0, 255]);
        c.fill_rect([12., 12., 32., 24.]);
        c.sync(&mut s, h).unwrap();
        let stats = renderer.render(&mut s, true).unwrap();
        assert_eq!(stats.gpu_paths, 1);
        assert_eq!(stats.gpu_layer_bytes, 0);
        let rgb = s.pixels().to_vec();
        s.render().unwrap();
        assert!(
            rgb.iter()
                .zip(s.pixels())
                .all(|(a, b)| (a ^ b) & 0xffffff == 0)
        );
        c.begin_path();
        c.arc([80., 60.], 24., 0., std::f32::consts::TAU, false)
            .unwrap();
        c.fill(FillRule::Winding);
        c.sync(&mut s, h).unwrap();
        let st = renderer.render(&mut s, true).unwrap();
        assert_eq!(st.gpu_paths, 2);
        let rgb = s.pixels().to_vec();
        s.render().unwrap();
        let diff = rgb
            .iter()
            .zip(s.pixels())
            .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
            .count();
        let peak = [16, 8, 0].map(|n: u32| {
            rgb.iter()
                .zip(s.pixels())
                .map(|(a, b)| ((a >> n) as u8).abs_diff((b >> n) as u8))
                .max()
                .unwrap()
        });
        println!("curve {scale}x differing={diff} max={peak:?}");
        let w = (256. * scale) as usize;
        for (i, (a, b)) in rgb.iter().zip(s.pixels()).enumerate() {
            let r = ((i % w) as f32 + 0.5 - 80. * scale).hypot((i / w) as f32 + 0.5 - 60. * scale);
            if (r - 24. * scale).abs() > 1. {
                assert_eq!(a & 0xffffff, b & 0xffffff)
            }
        }
        c.state.filters = vec![Effect::Blur(1.)];
        c.fill_rect([0., 0., 20., 20.]);
        assert_eq!(c.sync(&mut s, h).unwrap(), CanvasSubmission::Bitmap);
        let stats = renderer.render(&mut s, false).unwrap();
        assert!(stats.gpu_layer_bytes > 0);
        assert_eq!(stats.gpu_paths, 0);
    }
}

#[test]
fn viewport_lifecycle() {
    let mut scene = Scene::new(256, 128, 1.).unwrap();
    let style = Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(12.),
            top: length(4.),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(96.),
            height: length(64.),
        },
        ..Default::default()
    };
    let host = scene
        .append(scene.root(), style.clone(), Visual::Empty)
        .unwrap();
    let mut d = Drawing::new();
    d.set(77, Graphic::new(square())).unwrap();
    let mut camera = Camera::default();
    camera.zoom_at([0., 0.], 2.).unwrap();
    camera.pan([8., 4.]).unwrap();
    assert_eq!(
        d.sync_viewport(&mut scene, host, camera)
            .unwrap()
            .unwrap()
            .vector_tiles,
        1
    );
    scene.render().unwrap();
    assert_eq!(d.viewport_point(&scene, [24., 12.]), Some([2., 2.]));
    assert_eq!(
        d.hit(d.viewport_point(&scene, [24., 12.]).unwrap()),
        Some(77)
    );
    assert_eq!(d.viewport_point(&scene, [11., 12.]), None);
    let mut layout = style.clone();
    layout.display = Display::None;
    scene
        .apply(vec![Change::Layout(host, Box::new(layout))])
        .unwrap();
    assert!(d.sync_viewport(&mut scene, host, camera).unwrap().is_none());
    let mut layout = style;
    layout.size.width = length(164.);
    scene
        .apply(vec![Change::Layout(host, Box::new(layout))])
        .unwrap();
    scene.resize(512, 256, 2.).unwrap();
    assert_eq!(
        d.sync_viewport(&mut scene, host, camera)
            .unwrap()
            .unwrap()
            .vector_tiles,
        2
    );
    scene.render().unwrap();
    assert_eq!(d.viewport_point(&scene, [24., 12.]), Some([2., 2.]));
    d.detach(&mut scene).unwrap();
    assert!(scene.child_order(host).unwrap().next().is_none());
    assert!(d.viewport_point(&scene, [24., 12.]).is_none());
    let frame = SurfaceBitmap::from_rgba8(1, 1, &[255; 4]).unwrap();
    scene.set_surface_bitmap(host, Some(frame)).unwrap();
    assert!(d.sync_viewport(&mut scene, host, camera).is_err());
    scene.set_surface_bitmap(host, None).unwrap();
    assert!(d.sync_viewport(&mut scene, host, camera).unwrap().is_some());
}

#[test]
fn native_viewport_is_independent_of_adjacent_canvas_and_surface() {
    let mut s = Scene::new(192, 64, 1.).unwrap();
    let mut leaf = |x| {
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
                    width: length(64.),
                    height: length(64.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap()
    };
    let (host, canvas, external) = (leaf(0.), leaf(64.), leaf(128.));
    let mut c = Canvas2D::recording(64, 64).unwrap();
    c.state.fill = Brush::Solid([0, 255, 0, 255]);
    c.fill_rect([0., 0., 64., 64.]);
    assert_eq!(c.sync(&mut s, canvas).unwrap(), CanvasSubmission::Paths(1));
    s.set_surface_bitmap(
        external,
        Some(SurfaceBitmap::from_rgba8(1, 1, &[0, 0, 255, 255]).unwrap()),
    )
    .unwrap();
    let mut d = Drawing::new();
    d.set(5, Graphic::new(square())).unwrap();
    for _ in 0..2 {
        let frame = d
            .sync_viewport(&mut s, host, Camera::default())
            .unwrap()
            .unwrap();
        assert_eq!((frame.vector_tiles, frame.bitmap_tiles), (1, 0));
        s.render().unwrap();
        assert!(s.surface_layout(host).is_none());
        assert!(s.surface_layout(external).is_some());
        assert_eq!(d.hit(d.viewport_point(&s, [8., 8.]).unwrap()), Some(5));
        assert!(d.viewport_point(&s, [72., 8.]).is_none());
        let samples = |s: &Scene| [8, 72, 136].map(|x| s.pixels()[8 * 192 + x] & 0xffffff);
        assert_eq!(samples(&s), [0xff0000, 0x00ff00, 0x0000ff]);
        d.detach(&mut s).unwrap();
        s.render().unwrap();
        assert_eq!(samples(&s), [0xffffff, 0x00ff00, 0x0000ff]);
    }
}
