#![cfg(feature = "ui-core")]
use ruvis::ui::{Image, Ink, Scene, Visual, canvas::Encoding, taffy::prelude::*};

#[test]
fn svg_text_and_bitmap_profile() {
    let mut scene = Scene::new(240, 48, 1.).unwrap();
    let icon = Image::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="red"/></svg>"#);
    assert_eq!(icon.is_ok(), cfg!(feature = "svg"));
    let icon = icon.unwrap_or_else(|_| Image::from_rgba8(1, 1, &[255, 0, 0, 255]).unwrap());
    for (x, w, v) in [
        (0., 24., Visual::Picture(icon)),
        (
            36.,
            190.,
            Visual::Text("Preview 123".into(), 16., 400, Ink::Rgb(0)),
        ),
    ] {
        let mut style = Style {
            position: Position::Absolute,
            ..Default::default()
        };
        style.inset.left = length(x);
        style.inset.top = length(0.);
        style.size = Size {
            width: length(w),
            height: length(24.),
        };
        scene.append(scene.root(), style, v).unwrap();
    }
    scene.render().unwrap();
    assert_eq!(scene.pixels()[12 * 240 + 12], 0xff0000);
    assert!(
        scene
            .pixels()
            .chunks_exact(240)
            .any(|row| row[36..].contains(&0))
    );
    let img = Image::from_rgba8(1, 1, &[1, 2, 3, 255]).unwrap();
    for (format, enabled) in [
        (Encoding::Png, cfg!(feature = "png")),
        (Encoding::WebP, cfg!(feature = "webp")),
        (
            Encoding::Jpeg {
                quality: 90,
                matte: [255; 3],
            },
            cfg!(feature = "jpeg"),
        ),
    ] {
        let encoded = img.encode_bitmap(format);
        if enabled {
            assert_eq!(
                Image::decode(&encoded.unwrap()).unwrap().intrinsic_size(),
                [1., 1.]
            );
        } else {
            assert!(matches!(encoded, Err(ruvis::ui::Error::Image)));
        }
    }
}

#[test]
fn advertised_features_match_build() {
    for (name, enabled) in [
        ("image-svg", cfg!(feature = "svg")),
        ("image-png", cfg!(feature = "png")),
        ("image-jpeg", cfg!(feature = "jpeg")),
        ("image-webp", cfg!(feature = "webp")),
        ("system-clipboard", cfg!(feature = "clipboard")),
        ("clipboard-files", cfg!(feature = "clipboard-files")),
        ("clipboard-image", cfg!(feature = "clipboard-image")),
        ("native-accessibility", cfg!(feature = "accessibility")),
        ("desktop", cfg!(feature = "window")),
    ] {
        assert_eq!(
            ruvis::ui::CAPABILITIES.contains(&(name, 1)),
            enabled,
            "{name}"
        );
    }
}

#[cfg(feature = "svg")]
#[test]
fn svg_root_mapping_uses_the_picture_viewport() {
    for (aspect, first, last) in [
        ("", 6, 18),
        ("preserveAspectRatio='xMinYMin meet'", 0, 12),
        ("preserveAspectRatio='xMaxYMax meet'", 12, 24),
        ("preserveAspectRatio='none'", 0, 24),
        ("preserveAspectRatio='xMidYMid slice'", 0, 24),
    ] {
        let xml = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20' viewBox='4 6 20 10' {aspect}><rect x='4' y='6' width='20' height='10' fill='red'/></svg>"
        );
        let image = Image::svg(xml.as_bytes()).unwrap();
        let mut scene = Scene::new(24, 24, 1.).unwrap();
        scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(24.),
                        height: length(24.),
                    },
                    ..Default::default()
                },
                Visual::Picture(image),
            )
            .unwrap();
        scene.render().unwrap();
        for (y, row) in scene.pixels().chunks_exact(24).enumerate() {
            assert_eq!(
                row.iter().filter(|&&p| p == 0xff0000).count(),
                if (first..last).contains(&y) { 24 } else { 0 },
                "{aspect} row {y}"
            );
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn contained_svg_snaps_edges_and_composites_adjacent_fills_independently() {
    let image = Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 3"><path fill="red" d="M0 0H2V3H0Z"/><path fill="blue" d="M2 0H8V3H2Z"/></svg>"#).unwrap();
    let mut scene = Scene::new(46, 46, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(46.),
                    height: length(46.),
                },
                ..Default::default()
            },
            Visual::Picture(image),
        )
        .unwrap();
    scene
        .set_image_fit(h, ruvis::ui::ImageFit::Contain)
        .unwrap();
    scene.render().unwrap();
    for (y, row) in scene.pixels().chunks_exact(46).enumerate() {
        assert_eq!(row[0] == 0xff0000, (14..32).contains(&y));
        if (14..32).contains(&y) {
            // Half coverage twice leaves a quarter of the white backdrop.
            assert!((62..=66).contains(&((row[11] >> 8) & 255)));
        }
    }
}
