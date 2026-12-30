#![cfg(feature = "animation")]
use ruvis::ui::{Canvas2D, Image, media::Animation};
use std::time::Duration;
// Two 4x4 solid frames (red then blue, 100 and 200 ms) and a red still.
const GIF: &[u8] = &[
    71, 73, 70, 56, 57, 97, 4, 0, 4, 0, 129, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 33, 255,
    11, 78, 69, 84, 83, 67, 65, 80, 69, 50, 46, 48, 3, 1, 0, 0, 0, 33, 249, 4, 0, 10, 0, 0, 0, 44,
    0, 0, 0, 0, 4, 0, 4, 0, 0, 8, 9, 0, 1, 8, 28, 72, 176, 32, 128, 128, 0, 33, 249, 4, 1, 20, 0,
    1, 0, 44, 0, 0, 0, 0, 4, 0, 4, 0, 129, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 9, 0, 1, 8, 28,
    72, 176, 32, 128, 128, 0, 59,
];
const WEBP: &[u8] = &[
    82, 73, 70, 70, 132, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 88, 10, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0,
    3, 0, 0, 65, 78, 73, 77, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 65, 78, 77, 70, 40, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 3, 0, 0, 3, 0, 0, 100, 0, 0, 2, 86, 80, 56, 76, 15, 0, 0, 0, 47, 3, 192, 0, 0, 7, 16,
    253, 143, 254, 7, 34, 162, 255, 1, 0, 65, 78, 77, 70, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
    3, 0, 0, 200, 0, 0, 0, 86, 80, 56, 76, 15, 0, 0, 0, 47, 3, 192, 0, 0, 7, 16, 209, 255, 254, 7,
    34, 162, 255, 1, 0,
];
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4, 8, 6, 0,
    0, 0, 169, 241, 158, 126, 0, 0, 0, 8, 97, 99, 84, 76, 0, 0, 0, 2, 0, 0, 0, 0, 243, 141, 147,
    112, 0, 0, 0, 26, 102, 99, 84, 76, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 0, 10, 0, 0, 87, 114, 3, 225, 0, 0, 0, 21, 73, 68, 65, 84, 120, 156, 99, 252, 207, 192,
    240, 159, 1, 9, 48, 33, 115, 136, 19, 0, 0, 131, 209, 2, 6, 4, 188, 36, 71, 0, 0, 0, 26, 102,
    99, 84, 76, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 5, 0, 0, 199,
    93, 174, 8, 0, 0, 0, 25, 102, 100, 65, 84, 0, 0, 0, 2, 120, 156, 99, 100, 96, 248, 255, 159, 1,
    9, 48, 33, 115, 136, 19, 0, 0, 129, 211, 2, 6, 74, 143, 240, 96, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130,
];
const AVIF: &[u8] = &[
    0, 0, 0, 32, 102, 116, 121, 112, 97, 118, 105, 102, 0, 0, 0, 0, 97, 118, 105, 102, 109, 105,
    102, 49, 109, 105, 97, 102, 77, 65, 49, 66, 0, 0, 0, 235, 109, 101, 116, 97, 0, 0, 0, 0, 0, 0,
    0, 33, 104, 100, 108, 114, 0, 0, 0, 0, 0, 0, 0, 0, 112, 105, 99, 116, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 14, 112, 105, 116, 109, 0, 0, 0, 0, 0, 1, 0, 0, 0, 30, 105, 108, 111,
    99, 0, 0, 0, 0, 68, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 1, 19, 0, 0, 0, 40, 0, 0, 0, 40, 105, 105,
    110, 102, 0, 0, 0, 0, 0, 1, 0, 0, 0, 26, 105, 110, 102, 101, 2, 0, 0, 0, 0, 1, 0, 0, 97, 118,
    48, 49, 67, 111, 108, 111, 114, 0, 0, 0, 0, 106, 105, 112, 114, 112, 0, 0, 0, 75, 105, 112, 99,
    111, 0, 0, 0, 20, 105, 115, 112, 101, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 16, 112,
    105, 120, 105, 0, 0, 0, 0, 3, 8, 8, 8, 0, 0, 0, 12, 97, 118, 49, 67, 129, 0, 12, 0, 0, 0, 0,
    19, 99, 111, 108, 114, 110, 99, 108, 120, 0, 1, 0, 13, 0, 6, 128, 0, 0, 0, 23, 105, 112, 109,
    97, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 4, 1, 2, 131, 4, 0, 0, 0, 48, 109, 100, 97, 116, 18, 0, 10,
    8, 24, 4, 125, 162, 2, 26, 13, 8, 50, 26, 20, 199, 135, 134, 101, 2, 8, 32, 158, 64, 0, 0, 144,
    75, 178, 185, 172, 100, 64, 98, 22, 54, 188, 21, 34, 111,
];

const SKIA_ANIMATIONS: &[&[u8]] = &[GIF, WEBP];

#[test]
fn optional_decoders_match_the_selected_formats() {
    for (data, enabled) in [
        (PNG, cfg!(feature = "apng")),
        (AVIF, cfg!(feature = "avif")),
    ] {
        match Animation::decode(data, 128) {
            Ok(_) => assert!(enabled),
            Err(ruvis::ui::Error::Image) => assert!(!enabled),
            Err(_) => panic!("unexpected decoder error"),
        }
    }
}

#[test]
fn playback_and_budget() {
    let apng = cfg!(feature = "apng").then_some(PNG);
    for data in apng.into_iter().chain(SKIA_ANIMATIONS.iter().copied()) {
        let a = Animation::decode(data, 1 << 20).unwrap();
        assert_eq!(a.count(), 2);
        assert_eq!(
            [0, 99, 100, 299, 300].map(|t| a.sample(Duration::from_millis(t)).0),
            [0, 0, 1, 1, 0]
        );
        assert!(Animation::decode(data, 127).is_err());
        for (ms, pixel) in [
            (0, [255, 0, 0, 255]),
            (100, [0, 0, 255, 255]),
            (300, [255, 0, 0, 255]),
        ] {
            assert_eq!(
                pixels(a.sample(Duration::from_millis(ms)).1),
                pixel.repeat(16)
            );
        }
    }
}

fn pixels(image: &Image) -> Vec<u8> {
    let mut canvas = Canvas2D::new(4, 4).unwrap();
    canvas.draw_image_at(image, [0., 0.]).unwrap();
    canvas.get_image_data([0, 0], [4, 4]).unwrap()
}

#[cfg(feature = "apng")]
#[test]
fn apng_budget_only_counts_retained_rgba() {
    let animation = Animation::decode(PNG, 128).unwrap();
    assert_eq!(animation.count(), 2);
    assert_eq!(
        pixels(animation.sample(Duration::from_millis(100)).1),
        [0, 0, 255, 255].repeat(16)
    );
    for cap in [0, 63, 64, 127] {
        assert!(matches!(
            Animation::decode(PNG, cap),
            Err(ruvis::ui::Error::Surface)
        ));
    }
    let still = Canvas2D::new(4, 4).unwrap().png().unwrap();
    assert!(Image::png(&still).is_ok());
    assert!(matches!(
        Animation::decode(&still, 128),
        Err(ruvis::ui::Error::Image)
    ));
}

#[test]
fn skia_animation_first_frame_and_exact_budget() {
    for &data in SKIA_ANIMATIONS {
        let animation = {
            let encoded = data.to_vec();
            Animation::decode(&encoded, 128).unwrap()
        };
        assert_eq!(animation.count(), 2);
        let still = Image::decode(data).unwrap();
        assert_eq!(pixels(&still), pixels(animation.sample(Duration::ZERO).1));
        assert!(Animation::decode(&data[..24], 1 << 20).is_err());
    }
}

#[test]
fn zero_duration_gif_frame_lasts_one_millisecond() {
    let mut bytes = GIF.to_vec();
    let control = bytes.windows(3).position(|s| s == [33, 249, 4]).unwrap();
    bytes[control + 4] = 0;
    let a = Animation::decode(&bytes, 128).unwrap();
    assert_eq!(a.sample(Duration::from_micros(999)).0, 0);
    assert_eq!(a.sample(Duration::from_millis(1)).0, 1);
    assert_eq!(a.sample(Duration::from_millis(201)).0, 0);
}

#[test]
fn gif_frame_limit_is_independent_of_decoded_byte_budget() {
    let mut controls = GIF
        .windows(3)
        .enumerate()
        .filter(|(_, tag)| *tag == [33, 249, 4]);
    let first = controls.next().unwrap().0;
    let second = controls.next().unwrap().0;
    let mut data = GIF[..first].to_vec();
    for _ in 0..4097 {
        data.extend_from_slice(&GIF[first..second]);
    }
    data.push(0x3b);
    assert!(matches!(
        Animation::decode(&data, 1 << 20),
        Err(ruvis::ui::Error::Surface)
    ));
}

#[test]
fn partial_webp_honors_frame_offset_and_disposal() {
    // Extend the canvas and shift the second 4x4 frame two pixels right.
    let mut data = WEBP.to_vec();
    data[20] |= 0x10; // alpha
    data[24] = 5; // canvas width minus one
    let mut chunks = data
        .windows(4)
        .enumerate()
        .filter(|(_, tag)| *tag == b"ANMF");
    let first = chunks.next().unwrap().0 + 8;
    let second = chunks.next().unwrap().0 + 8;
    data[second] = 1; // x / 2
    for (flags, left) in [(2, [255, 0, 0, 255]), (3, [0, 0, 0, 0])] {
        data[first + 15] = flags;
        let a = Animation::decode(&data, 6 * 4 * 4 * 2).unwrap();
        assert_eq!(a.count(), 2);
        let mut c = Canvas2D::new(6, 4).unwrap();
        c.draw_image_at(a.sample(Duration::from_millis(100)).1, [0., 0.])
            .unwrap();
        let row = c.get_image_data([0, 0], [6, 1]).unwrap();
        assert_eq!(row[..8], left.repeat(2));
        assert_eq!(row[8..], [0, 0, 255, 255].repeat(4));
        c.reset();
        c.draw_image_at(a.sample(Duration::ZERO).1, [0., 0.])
            .unwrap();
        assert_eq!(
            c.get_image_data([0, 0], [4, 1]).unwrap(),
            [255, 0, 0, 255].repeat(4)
        );
    }
}

#[cfg(feature = "avif")]
#[test]
fn avif_still() {
    let a = Animation::decode(AVIF, 1024).unwrap();
    assert_eq!(a.count(), 1);
    assert_eq!(a.sample(Duration::MAX).1.intrinsic_size(), [4., 4.]);
    assert!(Animation::decode(AVIF, 63).is_err());
    assert!(Animation::decode(&AVIF[..32], 1024).is_err());
}

#[cfg(feature = "avif")]
#[test]
fn avif_checks_spatial_extents_before_decoding_pixels() {
    let mut oversized = AVIF.to_vec();
    let size = oversized.windows(4).position(|s| s == b"ispe").unwrap() + 8;
    oversized[size..size + 4].copy_from_slice(&8000u32.to_be_bytes());
    oversized[size + 4..size + 8].copy_from_slice(&4001u32.to_be_bytes());
    assert!(matches!(
        Animation::decode(&oversized, usize::MAX),
        Err(ruvis::ui::Error::Surface)
    ));
}
