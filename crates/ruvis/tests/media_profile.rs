#![cfg(feature = "ui-svg")]
use ruvis::ui::{Image, Ink, Scene, Visual, canvas::Encoding, taffy::prelude::*};

#[test]
fn svg_text_and_bitmap_profile() {
    let mut scene = Scene::new(240, 48, 1.).unwrap();
    let icon = Image::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="red"/></svg>"#).unwrap();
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
    let bytes = img.encode_bitmap(Encoding::Png).unwrap();
    assert_eq!(Image::decode(&bytes).unwrap().intrinsic_size(), [1., 1.]);
    for format in [
        Encoding::WebP,
        Encoding::Jpeg {
            quality: 90,
            matte: [255; 3],
        },
    ] {
        let encoded = img.encode_bitmap(format);
        if cfg!(feature = "image-codecs") {
            assert_eq!(
                Image::decode(&encoded.unwrap()).unwrap().intrinsic_size(),
                [1., 1.]
            );
        } else {
            assert!(matches!(encoded, Err(ruvis::ui::Error::Image)));
        }
    }
}
