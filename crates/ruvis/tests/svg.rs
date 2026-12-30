#![cfg(feature = "svg")]

use ruvis::ui::{Image, Scene, Visual, taffy::prelude::*};

fn size(attrs: &str, body: &str) -> [f32; 2] {
    let xml = format!("<svg xmlns='http://www.w3.org/2000/svg' {attrs}>{body}</svg>");
    Image::svg(xml.as_bytes()).unwrap().intrinsic_size()
}

#[test]
fn view_box_distinguishes_missing_dimensions_from_percentages() {
    let view = "viewBox='-8 7 80 40'";
    for (attrs, expected) in [
        ("", [80., 40.]),
        ("width='32'", [32., 16.]),
        ("height='40%'", [32., 16.]),
        ("width='32' height='100%'", [32., 40.]),
        ("width='75%' height='25%'", [60., 10.]),
        ("width='1in' height='36pt'", [96., 48.]),
    ] {
        assert_eq!(size(&format!("{view} {attrs}"), ""), expected, "{attrs}");
    }
}

#[test]
fn intrinsic_size_keeps_the_origin_and_transforms_content() {
    assert_eq!(size("", ""), [100., 100.]);
    assert_eq!(size("width='25%' height='75%'", ""), [25., 75.]);
    assert_eq!(
        size(
            "",
            "<g transform='translate(6 9)'><rect x='7' width='144' height='25'/></g>"
        ),
        [157., 34.]
    );
    assert_eq!(
        size(
            "",
            "<path d='M5 7H25V30H5Z' stroke='red' stroke-width='6'/>"
        ),
        [25., 30.]
    );
}

#[test]
fn vector_replay_is_shared_and_external_sources_are_unavailable() {
    fn shared<T: Send + Sync>() {}
    shared::<Image>();
    let xml = br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="4">
        <rect width="8" height="4" fill="red"/>
        <image width="8" height="4" xlink:href="file:///missing-ruvis-image.png"/>
        <rect x="4" width="4" height="4" fill="blue"/>
    </svg>"#;
    let image = std::thread::spawn(move || Image::svg(xml).unwrap())
        .join()
        .unwrap();
    for scale in [1, 2] {
        let mut scene = Scene::new(8 * scale, 4 * scale, scale as f32).unwrap();
        scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(8.),
                        height: length(4.),
                    },
                    ..Default::default()
                },
                Visual::Picture(image.clone()),
            )
            .unwrap();
        scene.render().unwrap();
        for row in scene.pixels().chunks_exact(8 * scale as usize) {
            assert!(row[..4 * scale as usize].iter().all(|p| *p == 0xff0000));
            assert!(row[4 * scale as usize..].iter().all(|p| *p == 0x0000ff));
        }
    }
}

#[test]
fn hex_alpha_belongs_to_the_paint_and_combines_with_opacity() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="6" height="1">
        <g fill="#0a7cD3ff">
            <rect width="1" height="1"/>
            <rect x="1" width="1" height="1" fill="#ff000000"/>
        </g>
        <g fill="#ff000080" fill-opacity=".5">
            <rect x="2" width="1" height="1"/>
            <rect x="3" width="1" height="1" fill="#00ff00"/>
        </g>
        <path d="M4 .5H5" stroke="#0000ff80" stroke-opacity=".5"/>
        <rect x="5" width="1" height="1" style="fill:#ffff0080;fill-opacity:.5"/>
    </svg>"##;
    let image = Image::svg(svg).unwrap();
    let mut canvas = ruvis::ui::canvas::Canvas2D::new(6, 1).unwrap();
    canvas.draw_image_at(&image, [0., 0.]).unwrap();
    assert_eq!(
        canvas.get_image_data([0, 0], [6, 1]).unwrap(),
        [
            [10, 124, 211, 255],
            [0; 4],
            [255, 0, 0, 64],
            [0, 255, 0, 128],
            [0, 0, 255, 64],
            [255, 255, 0, 64],
        ]
        .concat()
    );
}

#[test]
fn eight_hex_digits_in_references_still_identify_the_original_nodes() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1" height="1">
        <defs>
            <linearGradient id="00ff0080"><stop stop-color="#ff000080"/></linearGradient>
            <rect id="ff000080" width="1" height="1" fill="url(#00ff0080)"/>
        </defs>
        <use xlink:href="#ff000080"/>
    </svg>"##;
    let image = Image::svg(svg).unwrap();
    let mut canvas = ruvis::ui::canvas::Canvas2D::new(1, 1).unwrap();
    canvas.draw_image_at(&image, [0., 0.]).unwrap();
    assert_eq!(
        canvas.get_image_data([0, 0], [1, 1]).unwrap(),
        [255, 0, 0, 128]
    );
}

#[test]
fn inline_png_requires_the_codec_and_preserves_transparency() {
    // One red pixel with alpha 128.
    let data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DQAAAEgQGALFXOsAAAAABJRU5ErkJggg==";
    let uri = format!("data:image/png;base64,{data}");
    let expected = if cfg!(feature = "png") {
        [255, 0, 0, 128]
    } else {
        [0; 4]
    };
    assert_eq!(image_pixel(&uri), expected);
    assert_eq!(
        image_pixel(&format!("data:image/jpeg;base64,{data}")),
        [0; 4]
    );
    assert_eq!(image_pixel("data:image/png;base64,"), [0; 4]);
}

fn image_pixel(uri: &str) -> Vec<u8> {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1" height="1"><image width="1" height="1" xlink:href="{uri}"/></svg>"#
    );
    let image = Image::svg(svg.as_bytes()).unwrap();
    let mut canvas = ruvis::ui::canvas::Canvas2D::new(1, 1).unwrap();
    canvas.draw_image_at(&image, [0., 0.]).unwrap();
    canvas.get_image_data([0, 0], [1, 1]).unwrap()
}

#[cfg(all(feature = "png", not(target_arch = "wasm32")))]
#[test]
fn even_an_existing_png_is_not_an_svg_resource() {
    use ruvis::ui::canvas::Encoding;
    use std::io::Write;
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("svg-local-{}.png", std::process::id()));
    let data = Image::from_rgba8(1, 1, &[255, 0, 0, 255])
        .unwrap()
        .encode_bitmap(Encoding::Png)
        .unwrap();
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(&data)
        .unwrap();
    let location = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace('&', "&amp;");
    let url = format!("file:///{}", location.trim_start_matches('/'));
    let actual = [image_pixel(&location), image_pixel(&url)];
    std::fs::remove_file(path).unwrap();
    assert_eq!(actual, [vec![0; 4], vec![0; 4]]);
}

#[test]
fn invalid_documents_are_rejected_before_drawing() {
    for text in [
        "<rect width='1' height='1'/>",
        "<svg xmlns='urn:invalid'/>",
        "<svg width='4' width='6'/>",
        "<svg width='0' height='10'/>",
        "<svg><path></svg>",
        "<svg><g id='loop'><use href='#loop'/></g></svg>",
    ] {
        assert!(Image::svg(text.as_bytes()).is_err(), "{text}");
    }
    assert!(Image::svg(b"<svg>\xff</svg>").is_err());
}

#[test]
fn ambiguous_local_references_are_not_accepted() {
    let source = br##"<svg width="32" height="24"><g id="a"/><path id="a" d="M0 0H8"/><use href="#a"/></svg>"##;
    assert!(Image::svg(source).is_err());
}
