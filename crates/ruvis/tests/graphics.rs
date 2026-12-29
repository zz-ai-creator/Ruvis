#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::time::{Duration, Instant};
fn paint_node(s: &mut Scene, v: Visual) -> Handle {
    s.append(
        s.root(),
        Style {
            size: Size {
                width: length(80.),
                height: length(80.),
            },
            ..Default::default()
        },
        v,
    )
    .unwrap()
}
#[test]
fn decode_cache_worker_and_fit() {
    use ruvis::ui::canvas::Encoding;
    let image = Image::from_rgba8(8, 4, &[255, 0, 0, 255].repeat(32)).unwrap();
    let jpeg = image
        .encode_bitmap(Encoding::Jpeg {
            quality: 90,
            matte: [255; 3],
        })
        .unwrap();
    let (key, format) = if cfg!(feature = "webp") {
        ("webp", Encoding::WebP)
    } else {
        ("png", Encoding::Png)
    };
    let lossless = image.encode_bitmap(format).unwrap();
    let mut cache = ImageCache::new(128);
    let first = cache.load("jpeg", &jpeg).unwrap();
    assert!(first == cache.load("jpeg", &[]).unwrap());
    cache.load(key, &lossless).unwrap();
    assert_eq!(cache.bytes(), 128);
    assert!(cache.load("jpeg", &[]).is_err());
    let (tx, rx) = std::sync::mpsc::channel();
    Image::decode_async(lossless, move |i| tx.send(i).unwrap())
        .unwrap()
        .join()
        .unwrap();
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let h = paint_node(&mut s, Visual::Picture(rx.recv().unwrap().unwrap()));
    s.set_image_fit(h, ImageFit::Contain).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[0], 0xffffff);
    assert_eq!(s.pixels()[40 * 80 + 40], 0xff0000);
    s.set_image_fit(h, ImageFit::Cover).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[40], 0xff0000);
}
#[test]
fn vector_gradient_and_round_clip() {
    use resources::*;
    let mut pb = PathBuilder::new();
    pb.move_to(0., 0.);
    pb.line_to(80., 0.);
    pb.line_to(80., 80.);
    pb.cubic_to(60., 78., 20., 78., 0., 80.);
    pb.close();
    let path = pb.finish().unwrap();
    let stops = vec![
        GradientStop::new(0., Color::from_rgba8(255, 0, 0, 255)),
        GradientStop::new(0.5, Color::from_rgba8(0, 255, 0, 255)),
        GradientStop::new(1., Color::from_rgba8(0, 0, 255, 255)),
    ];
    let fill = Paint {
        shader: PathGradient::new(
            Point::from_xy(0., 0.),
            Point::from_xy(80., 0.),
            stops,
            SpreadMode::Pad,
            Default::default(),
        )
        .unwrap(),
        ..Default::default()
    };
    let mut surface = Canvas::new(80, 80).unwrap();
    surface.fill(&path, &fill, FillRule::Winding);
    surface.stroke(&path, &Paint::default(), &Stroke::default());
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let group = paint_node(&mut s, Visual::Empty);
    let h = s
        .append(
            group,
            Style {
                size: Size {
                    width: length(80.),
                    height: length(80.),
                },
                ..Default::default()
            },
            Visual::Picture(surface.finish()),
        )
        .unwrap();
    s.control(h, "Gradient", Role::Button).unwrap();
    s.set_clip_radius(group, 20.).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(0, 0), None);
    assert_eq!(s.pixels()[0], 0xffffff);
    assert_eq!(s.hit_test(40, 40), Some(h));
    assert!((s.pixels()[40 * 80 + 40] >> 8) & 255 > 240);
    s.set_transform(
        group,
        Affine {
            degrees: 15.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert!(s.pixels().iter().any(|p| *p != 0xffffff));
}
#[test]
fn eased_parallel_tracks_retarget_and_stop() {
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = paint_node(&mut s, Visual::Panel(Ink::Rgb(0), 0.));
    let start = Instant::now();
    let duration = Duration::from_secs(5);
    let old = s
        .transition_eased(h, Transition::Opacity(0.), duration, Easing::In)
        .unwrap();
    s.transition_eased(
        h,
        Transition::Transform(Affine {
            translate: [40., 0.],
            ..Default::default()
        }),
        duration,
        Easing::Out,
    )
    .unwrap();
    s.tick(start + duration / 2);
    s.render().unwrap();
    assert!((29..=31).contains(&s.bounds(h).unwrap().unwrap().edges()[0]));
    assert!((62..=66).contains(&(s.pixels()[50] & 255)));
    s.transition_eased(h, Transition::Opacity(1.), duration, Easing::Smooth)
        .unwrap();
    assert!(!s.stop(old));
    assert_eq!(s.tick(start + duration * 2), 2);
    s.render().unwrap();
    assert_eq!(s.pixels()[50], 0);
    assert_eq!(s.deadline(), None);
}
#[test]
fn transformed_labels_use_higher_density_and_rotated_edges_are_filtered() {
    let mut s = Scene::new(160, 160, 1.).unwrap();
    let h = paint_node(&mut s, Visual::Text("Text".into(), 14., 400, Ink::Rgb(0)));
    s.render().unwrap();
    let bytes = s.pixel_bytes();
    s.set_transform(
        h,
        Affine {
            scale: [2., 2.],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert!(s.pixel_bytes() > bytes);
    s.apply(vec![Change::Visual(h, Visual::Panel(Ink::Rgb(0), 0.))])
        .unwrap();
    s.set_transform(
        h,
        Affine {
            degrees: 25.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert!(s.pixels().iter().any(|p| *p > 0 && *p < 0xffffff));
}
