#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
const SVG:&[u8]=br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="20" height="20" fill="#ff0000"/><rect x="20" width="20" height="20" fill="#0000ff"/></svg>"##;
fn picture(s: &mut Scene, w: Dimension, h: Dimension) -> Handle {
    s.append(
        s.root(),
        Style {
            position: Position::Absolute,
            size: Size {
                width: w,
                height: h,
            },
            ..Default::default()
        },
        Visual::Picture(Image::decode(SVG).unwrap()),
    )
    .unwrap()
}
#[test]
fn intrinsic_and_single_axis() {
    for (w, h, expected) in [
        (auto(), auto(), [40., 20.]),
        (length(60.), auto(), [60., 30.]),
        (auto(), length(30.), [60., 30.]),
        (length(10.), length(40.), [10., 40.]),
    ] {
        let mut s = Scene::new(200, 200, 2.).unwrap();
        let id = picture(&mut s, w, h);
        s.render().unwrap();
        assert_eq!(s.layout_bounds(id).unwrap().unwrap()[2..], expected);
    }
}
#[test]
fn shared_image_resources() {
    use std::sync::{Arc, Mutex};
    fn transferable<T: Send + Sync>() {}
    transferable::<Image>();
    transferable::<ImageCache>();
    let cache = Arc::new(Mutex::new(ImageCache::new(256)));
    let shared = cache.clone();
    let img = std::thread::spawn(move || shared.lock().unwrap().load("v1", SVG).unwrap())
        .join()
        .unwrap();
    assert_eq!(img.intrinsic_size(), [40., 20.]);
    assert!(cache.lock().unwrap().load("v1", &[]).unwrap() == img);
    drop(img);
    assert!(cache.lock().unwrap().load("v1", &[]).is_err());
    assert!(Image::decode(b"<html/>").is_err());
    let png = resvg::tiny_skia::Pixmap::new(4, 8)
        .unwrap()
        .encode_png()
        .unwrap();
    assert_eq!(Image::decode(&png).unwrap().intrinsic_size(), [4., 8.]);
}
#[test]
fn fit_position_and_ratio() {
    for scale in [1, 2] {
        let mut s = Scene::new(80 * scale, 80 * scale, scale as f32).unwrap();
        let pixel = |s: &Scene, x: u32, y: u32| s.pixels()[((80 * y * scale + x) * scale) as usize];
        let h = picture(&mut s, length(80.), length(80.));
        s.set_image_fit(h, ImageFit::Natural).unwrap();
        s.set_image_position(h, [1., 1.]).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 45, 65), 0xff0000);
        assert_eq!(pixel(&s, 30, 65), 0xffffff);
        s.set_image_fit(h, ImageFit::ScaleDown).unwrap();
        s.set_image_position(h, [0., 0.]).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 35, 15), 0xff);
        assert_eq!(pixel(&s, 45, 15), 0xffffff);
        s.set_image_fit(h, ImageFit::Cover).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 60, 40), 0xff0000);
        s.set_image_position(h, [1., 0.]).unwrap();
        s.set_clip_radius_ratio(h, 0.5).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 15, 40), 0xff);
        assert_eq!(pixel(&s, 0, 0), 0xffffff);
        s.set_opacity(h, 0.5).unwrap();
        s.render().unwrap();
        assert!(matches!(pixel(&s, 15, 40), 0x7f7fff | 0x8080ff));
        assert!(s.set_image_position(h, [f32::NAN, 0.]).is_err());
    }
}
fn decorated() -> Scene {
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let h = picture(&mut s, length(80.), length(80.));
    s.apply(vec![Change::Layout(
        h,
        Style {
            size: Size {
                width: length(80.),
                height: length(80.),
            },
            border: Rect::length(3.),
            padding: Rect::length(5.),
            ..Default::default()
        }
        .into(),
    )])
    .unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0x00ff00)),
            ..Default::default()
        },
    )
    .unwrap();
    s.set_image_background(h, Some(Ink::Rgb(0x333333))).unwrap();
    s.set_image_fit(h, ImageFit::Contain).unwrap();
    s.set_clip_radius_ratio(h, 0.5).unwrap();
    s.set_image_alt(h, Some("Diagram".into())).unwrap();
    assert_eq!(s.semantics(h), Some(("Diagram", &Role::Image)));
    s.set_image_alt(h, None).unwrap();
    assert!(s.semantics(h).is_none());
    s
}
fn check(s: &Scene) {
    assert_eq!(s.pixels()[0], 0xffffff);
    assert_eq!(s.pixels()[80 + 40], 0x00ff00);
    assert_eq!(s.pixels()[80 * 13 + 40], 0x333333);
    assert_eq!(s.pixels()[80 * 40 + 15], 0xff0000);
    assert_eq!(s.pixels()[80 * 40 + 65], 0xff);
}
#[test]
fn picture_box() {
    let mut s = decorated();
    s.render().unwrap();
    check(&s);
}
#[cfg(all(windows, feature = "gles"))]
#[test]
#[ignore = "Requires ANGLE libraries beside the executable"]
fn picture_angle() {
    let mut s = decorated();
    let stats = s.render_angle().unwrap();
    assert!(
        stats
            .gpu_renderer
            .as_deref()
            .unwrap()
            .contains("Direct3D11")
    );
    assert!(stats.gpu_fallback.is_none());
    eprintln!("renderer={:?}", stats.gpu_renderer);
    check(&s);
    let mut s = Scene::new(160, 160, 2.).unwrap();
    let h = picture(&mut s, length(80.), length(80.));
    s.set_image_fit(h, ImageFit::Cover).unwrap();
    s.set_image_position(h, [1., 0.]).unwrap();
    s.set_opacity(h, 0.5).unwrap();
    s.set_clip_radius_ratio(h, 0.5).unwrap();
    let stats = s.render_angle().unwrap();
    assert!(stats.gpu_fallback.is_none() && stats.gpu_renderer.is_some());
    assert_eq!(s.pixels()[0], 0xffffff);
    assert!(matches!(s.pixels()[80 * 160 + 40], 0x7f7fff | 0x8080ff));
}

#[test]
fn image_alt_is_noninteractive_and_removable() {
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let h = picture(&mut s, length(60.), length(60.));
    s.set_image_alt(h, Some("Symbol".into())).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(12, 12), None);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), None);
    s.set_image_alt(h, Some(" ".into())).unwrap();
    assert!(s.semantics(h).is_none());
}
#[test]
fn scale_down_shrinks_and_circle_tracks_resize() {
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let h = picture(&mut s, length(20.), length(20.));
    s.set_image_fit(h, ImageFit::ScaleDown).unwrap();
    s.set_clip_radius_ratio(h, 0.5).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[3 * 80 + 10], 0xffffff);
    assert_eq!(s.pixels()[10 * 80 + 4], 0xff0000);
    s.apply(vec![Change::Layout(
        h,
        Box::new(Style {
            size: Size {
                width: length(60.),
                height: length(60.),
            },
            ..Default::default()
        }),
    )])
    .unwrap();
    s.set_image_fit(h, ImageFit::Stretch).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[5 * 80 + 5], 0xffffff);
    assert_eq!(s.pixels()[30 * 80 + 5], 0xff0000);
    s.set_clip_radius(h, 0.).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[5 * 80 + 5], 0xff0000);
}

#[test]
fn positioned_picture_uses_parent_dimensions() {
    let mut scene = Scene::new(448, 160, 1.).unwrap();
    let avatar = scene
        .append(
            scene.root(),
            Style {
                position: Position::Relative,
                size: Size {
                    width: length(48.),
                    height: length(48.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let photo = scene
        .append(
            avatar,
            Style {
                position: Position::Absolute,
                size: Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                ..Default::default()
            },
            Visual::Picture(Image::decode(SVG).unwrap()),
        )
        .unwrap();
    scene.render().unwrap();
    assert_eq!(
        scene.layout_bounds(photo).unwrap().unwrap()[2..],
        [48., 48.]
    );
}

#[test]
fn contained_bitmap_snaps_both_edges_before_scaling() {
    use resources::{FillRule, Paint, PathBuilder};
    let mut canvas = Canvas::new(64, 24).unwrap();
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 0, 0, 255);
    let mut path = PathBuilder::new();
    path.move_to(0., 0.);
    path.line_to(64., 0.);
    path.line_to(64., 24.);
    path.line_to(0., 24.);
    path.close();
    canvas.fill(&path.finish().unwrap(), &paint, FillRule::Winding);
    let image = canvas.finish();
    for scale in [1, 2] {
        for (width, start, end) in [(39, 17, 31), (40, 17, 32), (46, 15, 33), (51, 14, 34)] {
            let mut scene = Scene::new(width * scale, 48 * scale, scale as f32).unwrap();
            let h = scene
                .append(
                    scene.root(),
                    Style {
                        size: Size {
                            width: length(width as f32),
                            height: length(48.),
                        },
                        ..Default::default()
                    },
                    Visual::Picture(image.clone()),
                )
                .unwrap();
            scene.set_image_fit(h, ImageFit::Contain).unwrap();
            scene.render().unwrap();
            for y in 0..48 * scale {
                let inside = (start * scale..end * scale).contains(&y);
                assert_eq!(
                    scene.pixels()[((y * width + 4) * scale) as usize],
                    if inside { 0xff0000 } else { 0xffffff }
                );
            }
        }
    }
}
