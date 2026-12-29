//! Use the released Windows WebP-enabled Skia archive as a separate probe.
//! SVG and Vulkan features select that archive; neither is invoked.
use ruvis::ui::{
    Canvas2D, Image,
    canvas::{Brush, Encoding},
};
use std::{hint::black_box, time::Instant};

#[cfg(feature = "webp-probe")]
fn decode(bytes: &[u8], w: usize, h: usize) -> Vec<u8> {
    use skia_safe::{AlphaType, ColorType, ImageInfo, codec};
    let mut data = bytes;
    let mut codec = codec::webp_decoder::decode_stream(&mut data).unwrap();
    let info = ImageInfo::new(
        (w as i32, h as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );
    let mut pixels = vec![0; w * h * 4];
    assert_eq!(
        codec.get_pixels_with_options(&info, &mut pixels, w * 4, None),
        codec::Result::Success
    );
    pixels
}
// Two full VP8L frames and one dependent subrect, no external test asset or encoder process.
#[cfg(feature = "webp-probe")]
fn animation() {
    use skia_safe::{AlphaType, ColorType, ImageInfo, codec};
    fn chunk(dst: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
        dst.extend(tag);
        dst.extend((data.len() as u32).to_le_bytes());
        dst.extend(data);
        if data.len() % 2 == 1 {
            dst.push(0);
        }
    }
    let colors = [[255, 0, 0, 255], [0, 255, 0, 128], [0, 0, 255, 128]];
    let mut payload = b"WEBP".to_vec();
    chunk(&mut payload, b"VP8X", &[0x12, 0, 0, 0, 15, 0, 0, 15, 0, 0]);
    chunk(&mut payload, b"ANIM", &[0; 6]);
    for (i, rgba) in colors.iter().enumerate() {
        let size = if i == 2 { 8 } else { 16 };
        let mut c = Canvas2D::new(size, size).unwrap();
        c.state.fill = Brush::Solid(*rgba);
        c.fill_rect([0., 0., 16., 16.]);
        let stream = c.encode(Encoding::WebP).unwrap();
        assert_eq!(&stream[12..16], b"VP8L");
        let mut frame = vec![
            0,
            0,
            0,
            0,
            0,
            0,
            15,
            0,
            0,
            15,
            0,
            0,
            60 + i as u8 * 40,
            0,
            0,
            2,
        ];
        if i == 2 {
            frame[0] = 2;
            frame[3] = 2;
            frame[6] = 7;
            frame[9] = 7;
            frame[15] = 0; // source over the previous frame
        }
        frame.extend_from_slice(&stream[12..]);
        chunk(&mut payload, b"ANMF", &frame);
    }
    let mut data = Vec::new();
    chunk(&mut data, b"RIFF", &payload);
    let mut bytes = data.as_slice();
    let mut codec = codec::webp_decoder::decode_stream(&mut bytes).unwrap();
    assert_eq!(codec.get_frame_count(), 3);
    let info = ImageInfo::new((16, 16), ColorType::RGBA8888, AlphaType::Premul, None);
    for (i, expected) in [[255, 0, 0, 255], [0, 128, 0, 128], [0, 128, 0, 128]]
        .iter()
        .enumerate()
    {
        let meta = codec.get_frame_info(i).unwrap();
        assert_eq!(meta.duration, 60 + i as i32 * 40);
        let mut rgba = vec![0; 1024];
        let opt = codec::Options {
            frame_index: i,
            ..Default::default()
        };
        assert_eq!(
            codec.get_pixels_with_options(&info, &mut rgba, 64, Some(&opt)),
            codec::Result::Success
        );
        let mut peak = 0;
        if i == 2 {
            assert_eq!(meta.required_frame, 1);
        }
        for (j, p) in rgba.chunks_exact(4).enumerate() {
            let over = i == 2 && (4..12).contains(&(j % 16)) && (4..12).contains(&(j / 16));
            let reference = if over { &[0u8, 64, 128, 192] } else { expected };
            let error = p
                .iter()
                .zip(reference)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap();
            assert!(
                error <= u8::from(over),
                "frame {i} pixel {j}, received {p:?}"
            );
            peak = peak.max(error);
        }
        println!(
            "animated frame={i} duration_ms={} prior={} pixels=256 peak={peak}",
            meta.duration, meta.required_frame
        );
    }
}
fn main() {
    #[cfg(feature = "webp-probe")]
    animation();
    for (w, h, alpha) in [(37usize, 29usize, false), (37, 29, true), (640, 360, true)] {
        let mut c = Canvas2D::new(w as u32, h as u32).unwrap();
        let mut expected = Vec::<u8>::with_capacity(w * h * 4);
        for y in 0..h {
            let a = if alpha {
                [0u8, 65, 128, 190, 255][y % 5]
            } else {
                255
            };
            let color = if alpha {
                [255, 0, 255, a]
            } else {
                [18, 52, 86, 255]
            };
            c.state.fill = Brush::Solid(color);
            c.fill_rect([0., y as f32, w as f32, 1.]);
            expected.extend_from_slice(&if alpha { [a, 0, a, a] } else { color }.repeat(w));
        }
        let buf = c.encode(Encoding::WebP).unwrap();
        assert_eq!(
            Image::decode(&buf).unwrap().intrinsic_size(),
            [w as f32, h as f32]
        );
        let generic = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&buf)).is_some();
        println!(
            "size={w}x{h} alpha={alpha} WebP={} generic={generic}",
            buf.len()
        );
        #[cfg(feature = "webp-probe")]
        {
            let pixels = decode(&buf, w, h);
            let diff = pixels.iter().zip(&expected).filter(|(x, y)| x != y).count();
            println!("explicit_changed_channels={diff}");
            assert_eq!(diff, 0);
            assert!(skia_safe::codec::webp_decoder::decode_stream(&mut &buf[..10]).is_err());
        }
        let n = if w > 100 { 48 } else { 1000 };
        for pass in 0..2 {
            for skia in if pass == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                if skia && !cfg!(feature = "webp-probe") {
                    continue;
                }
                let start = Instant::now();
                for _ in 0..n {
                    if skia {
                        #[cfg(feature = "webp-probe")]
                        black_box(decode(&buf, w, h));
                    } else {
                        black_box(Image::decode(&buf).unwrap());
                    }
                }
                println!(
                    "skia={skia} pass={pass} us_per_decode={:.3}",
                    start.elapsed().as_secs_f64() * 1e6 / n as f64
                );
            }
        }
    }
}
