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
