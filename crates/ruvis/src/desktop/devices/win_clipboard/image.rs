//! Windows advertises PNG and packed DIBs separately. Keep the Transfer bytes straight
//! through both codecs, including translucent pixels that the renderer would premultiply.
use super::{Transfer, formats, win};
use skia_safe as sk;
use std::prelude::rust_2021::*;

const MAX_BYTES: usize = 256 << 20;
const BMP_HEADER: usize = 14;
const V5_HEADER: usize = 124;
const BITFIELDS: u32 = 3;

fn check_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 32_000_000 {
        return Err("invalid clipboard image dimensions".into());
    }
    Ok(())
}

fn rgba_info(width: u32, height: u32) -> Result<sk::ImageInfo, String> {
    check_dimensions(width, height)?;
    Ok(sk::ImageInfo::new(
        (width as i32, height as i32),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Unpremul,
        None,
    ))
}

fn encode(
    width: u32,
    height: u32,
    rgba: std::sync::Arc<[u8]>,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let info = rgba_info(width, height)?;
    let image =
        sk::images::raster_from_data(&info, sk::Data::new_with_owner(rgba), info.min_row_bytes())
            .ok_or("invalid clipboard pixels")?;
    let pixels = image.peek_pixels().ok_or("unavailable clipboard pixels")?;
    let mut png = Vec::new();
    if !sk::png_encoder::encode(&pixels, &mut png, &Default::default()) || png.len() > MAX_BYTES {
        return Err("clipboard PNG encoding failed".into());
    }
    Ok((png, encode_dib(&pixels)?))
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn rgb_masks(dib: &mut [u8]) {
    put(dib, 40, 0xff0000);
    put(dib, 44, 0xff00);
    put(dib, 48, 0xff);
}

fn encode_dib(pixels: &sk::Pixmap) -> Result<Vec<u8>, String> {
    let (width, height) = (pixels.width() as u32, pixels.height() as u32);
    let row = sk::ImageInfo::new(
        (pixels.width(), 1),
        sk::ColorType::BGRA8888,
        sk::AlphaType::Unpremul,
        None,
    );
    let stride = row.min_row_bytes();
    let len = height as usize * stride;
    // Positive height (bottom-up) is required by some Windows paste targets.
    let mut dib = std::vec![0; V5_HEADER + len];
    put(&mut dib, 0, V5_HEADER as u32);
    put(&mut dib, 4, width);
    put(&mut dib, 8, height);
    dib[12] = 1;
    dib[14] = 32;
    put(&mut dib, 16, BITFIELDS);
    put(&mut dib, 20, len as u32);
    rgb_masks(&mut dib);
    put(&mut dib, 52, 0xff000000);
    put(&mut dib, 56, 0x73524742); // LCS_sRGB
    put(&mut dib, 108, 4); // LCS_GM_IMAGES
    // Let Skia convert straight RGBA to straight BGRA directly into reversed rows.
    for (y, dst) in dib[V5_HEADER..].rchunks_exact_mut(stride).enumerate() {
        if !pixels.read_pixels(&row, dst, stride, (0, y as i32)) {
            return Err("clipboard DIB encoding failed".into());
        }
    }
    Ok(dib)
}

pub(super) fn write(width: u32, height: u32, rgba: std::sync::Arc<[u8]>) -> Result<(), String> {
    // Transfer::validate has already checked the exact byte count.
    let (png, dib) = encode(width, height, rgba)?;
    let id = win::register_format("PNG").ok_or("clipboard PNG format unavailable")?;
    let _guard = win::Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
    // Windows synthesizes legacy CF_DIB and CF_BITMAP from CF_DIBV5.
    win::raw::set(id.get(), &png)
        .and_then(|()| win::raw::set_without_clear(formats::CF_DIBV5, &dib))
        .map_err(|e| e.to_string())
}

pub(super) fn read() -> Result<Transfer, String> {
    let png = win::register_format("PNG").map(|id| id.get());
    let (is_png, bytes) = {
        let guard = win::Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
        let id = png
            .into_iter()
            .chain([formats::CF_DIBV5, formats::CF_DIB])
            .find(|&id| win::is_format_avail(id))
            .ok_or("no clipboard image")?;
        let is_png = Some(id) == png;
        let prefix = if is_png { 0 } else { BMP_HEADER };
        (is_png, super::read_bytes(&guard, id, MAX_BYTES, prefix)?)
    };
    // Honor the first advertised format, including failure to decode it.
    if is_png {
        decode_png(bytes)
    } else {
        decode_dib(bytes)
    }
}

fn decode_png(bytes: Vec<u8>) -> Result<Transfer, String> {
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR") {
        return Err("invalid clipboard PNG header".into());
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    check_dimensions(width, height)?;
    decode(bytes, sk::codec::png_decoder::decoder())
}

fn decode(bytes: Vec<u8>, decoder: sk::codec::codecs::Decoder) -> Result<Transfer, String> {
    let data = sk::Data::new_with_owner(bytes);
    let mut codec =
        sk::Codec::from_data_with_decoders(data, &[decoder]).ok_or("invalid clipboard image")?;
    let size = codec.dimensions();
    let (w, h) = (size.width as u32, size.height as u32);
    let info = rgba_info(w, h)?;
    let row = info.min_row_bytes();
    let mut pixels = std::vec![0; info.compute_byte_size(row)];
    if codec.get_pixels_with_options(&info, &mut pixels, row, None) != sk::codec::Result::Success {
        return Err("clipboard image decoding failed".into());
    }
    Ok(Transfer::Image(w, h, pixels.into()))
}

// A packed DIB omits BITMAPFILEHEADER. Recover the pixel offset from its header,
// optional external channel masks, and color table before passing it to Skia.
fn decode_dib(mut bytes: Vec<u8>) -> Result<Transfer, String> {
    let len = bytes.len();
    let (file, dib) = bytes
        .split_at_mut_checked(BMP_HEADER)
        .ok_or("missing BMP header")?;
    let header = u32::from_le_bytes(*dib.first_chunk().ok_or("missing DIB")?) as usize;
    if !matches!(header, 12 | 40 | 52 | 56 | 108 | 124) || dib.len() < header {
        return Err("invalid DIB header".into());
    }
    let (width, height, depth, compression, used, masks, entry) = if header == 12 {
        let width = u16::from_le_bytes([dib[4], dib[5]]) as u32;
        let height = u16::from_le_bytes([dib[6], dib[7]]) as u32;
        let depth = u16::from_le_bytes([dib[10], dib[11]]);
        (width, height, depth, 0, 0, 0, 3)
    } else {
        let width = u32::from_le_bytes(dib[4..8].try_into().unwrap());
        let height = i32::from_le_bytes(dib[8..12].try_into().unwrap()).unsigned_abs();
        let depth = u16::from_le_bytes([dib[14], dib[15]]);
        let compression = u32::from_le_bytes(dib[16..20].try_into().unwrap());
        let used = u32::from_le_bytes(dib[32..36].try_into().unwrap()) as usize;
        // Browsers can set BI_RGB while also supplying an explicit alpha mask.
        if header >= 56 && depth == 32 && compression == 0 && dib[52..56] == [0, 0, 0, 255] {
            put(dib, 16, BITFIELDS);
            if dib[40..52] == [0; 12] {
                rgb_masks(dib);
            }
        }
        let masks = match (header, compression) {
            (40, BITFIELDS) => 12,
            (40, 6) => 16,
            _ => 0,
        };
        (width, height, depth, compression, used, masks, 4)
    };
    check_dimensions(width, height)?;
    let colors = if used == 0 && depth <= 8 {
        1usize << depth
    } else {
        used
    };
    let offset = colors
        .checked_mul(entry)
        .and_then(|n| n.checked_add(header + masks))
        .filter(|&n| n < dib.len())
        .ok_or("invalid DIB pixel offset")?;
    if matches!(compression, 0 | BITFIELDS | 6) {
        let stride = (u64::from(width) * u64::from(depth)).div_ceil(32) * 4;
        if stride * u64::from(height) > (dib.len() - offset) as u64 {
            return Err("truncated clipboard bitmap".into());
        }
    }
    file[..2].copy_from_slice(b"BM");
    put(file, 2, len as u32);
    put(file, 10, (BMP_HEADER + offset) as u32);
    decode(bytes, sk::codec::bmp_decoder::decoder())
}

#[cfg(test)]
mod tests {
    use super::super::checked_size;
    use super::*;

    fn packed(dib: &[u8]) -> Vec<u8> {
        let mut bytes = std::vec![0; BMP_HEADER];
        bytes.extend_from_slice(dib);
        bytes
    }

    #[test]
    fn png_and_dib_preserve_straight_alpha_and_orientation() {
        let rgba = [3, 5, 7, 255, 9, 11, 13, 128, 15, 17, 19, 31, 21, 23, 25, 0];
        let expected = Transfer::Image(2, 2, rgba.into());
        let (png, mut dib) = encode(2, 2, rgba.into()).unwrap();
        assert_eq!(decode_png(png).unwrap(), expected);

        assert_eq!(&dib[V5_HEADER..V5_HEADER + 4], [19, 17, 15, 31]);
        assert_eq!(decode_dib(packed(&dib)).unwrap(), expected);
        put(&mut dib, 16, 0);
        dib[40..52].fill(0);
        assert_eq!(decode_dib(packed(&dib)).unwrap(), expected);
    }

    #[test]
    fn odd_width_dib_keeps_all_alpha_values_and_hidden_rgb() {
        let mut rgba = Vec::new();
        let mut expected = Vec::new();
        for a in 0..=255u8 {
            for r in [0, 37, 255] {
                rgba.extend_from_slice(&[r, 17, 255 - a, a]);
            }
        }
        for a in (0..=255u8).rev() {
            for r in [0, 37, 255] {
                expected.extend_from_slice(&[255 - a, 17, r, a]);
            }
        }
        let (_, dib) = encode(3, 256, rgba.into()).unwrap();
        assert_eq!(&dib[V5_HEADER..], expected);
    }

    #[test]
    fn info_header_top_down_rows_include_padding() {
        let mut dib = std::vec![0; 40];
        put(&mut dib, 0, 40);
        put(&mut dib, 4, 1);
        put(&mut dib, 8, (-2i32) as u32);
        dib[12] = 1;
        dib[14] = 24;
        dib.extend_from_slice(&[3, 2, 1, 0, 6, 5, 4, 0]);
        assert_eq!(
            decode_dib(packed(&dib)).unwrap(),
            Transfer::Image(1, 2, [1, 2, 3, 255, 4, 5, 6, 255].into())
        );
    }

    #[test]
    fn image_bounds_apply_to_encoded_bytes_and_declared_pixels() {
        assert_eq!(checked_size(MAX_BYTES, MAX_BYTES).unwrap(), MAX_BYTES);
        assert!(checked_size(MAX_BYTES + 1, MAX_BYTES).is_err());
        assert!(rgba_info(8000, 4000).is_ok());
        let (mut png, _) = encode(1, 1, [1, 2, 3, 4].into()).unwrap();
        png[16..20].copy_from_slice(&8000u32.to_be_bytes());
        png[20..24].copy_from_slice(&4001u32.to_be_bytes());
        assert_eq!(
            decode_png(png).unwrap_err(),
            "invalid clipboard image dimensions"
        );
        let (_, mut dib) = encode(1, 1, [0; 4].into()).unwrap();
        put(&mut dib, 4, 8000);
        put(&mut dib, 8, (-4001i32) as u32);
        assert_eq!(
            decode_dib(packed(&dib)).unwrap_err(),
            "invalid clipboard image dimensions"
        );
    }

    #[test]
    fn invalid_clipboard_data_is_rejected_before_use() {
        assert!(rgba_info(0, 1).is_err());
        assert!(rgba_info(u32::MAX, u32::MAX).is_err());
        assert!(rgba_info(8000, 4001).is_err());
        let (_, mut dib) = encode(1, 1, [0; 4].into()).unwrap();
        for end in [0, 3, 40, 123, V5_HEADER, V5_HEADER + 3] {
            assert!(decode_dib(packed(&dib[..end])).is_err());
        }
        put(&mut dib, 32, u32::MAX);
        assert!(decode_dib(packed(&dib)).is_err());
        assert!(decode_png(dib).is_err());
    }
}
