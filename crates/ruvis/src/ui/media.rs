//! Worker-side GIF and animated WebP decoding with `animation`.
//! Add `apng` or `avif` for those formats. The `media` preset enables all of them.
use super::{Error, Image};
#[cfg(feature = "apng")]
use image::{AnimationDecoder, ImageDecoder, codecs::png::PngDecoder};
use skia_safe as sk;
#[cfg(feature = "apng")]
use std::io::Cursor;
use std::{prelude::rust_2021::*, time::Duration};

const MAX_FRAMES: usize = 4096;
const MAX_PIXELS: u64 = 32_000_000;

fn frame_bytes(width: u32, height: u32, cap: usize) -> Result<usize, Error> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS.min((cap / 4) as u64) {
        return Err(Error::Surface);
    }
    Ok(pixels as usize * 4)
}

/// Decoded display frames with cumulative end times.
pub struct Animation {
    frames: Vec<(Duration, Image)>,
}
impl Animation {
    /// Decode GIF or animated WebP, plus APNG and still AVIF when enabled.
    /// A disabled format returns [`Error::Image`].
    /// The budget counts retained RGBA bytes across all full display frames.
    /// At most 4,096 frames and 512 MiB of decoded pixels are retained.
    /// Each frame is limited to 32 million pixels. Decoder scratch is separate.
    pub fn decode(data: &[u8], budget: usize) -> Result<Self, Error> {
        let cap = budget.min(512 << 20);
        if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
            return Self::skia(data, sk::codec::gif_decoder::decoder(), cap);
        }
        if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            let len = u32::from_le_bytes(data[4..8].try_into().unwrap());
            if len as usize > data.len() - 8 {
                return Err(Error::Image);
            }
            return Self::skia(data, sk::codec::webp_decoder::decoder(), cap);
        }
        #[cfg(feature = "apng")]
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Self::apng(data, cap);
        }
        #[cfg(feature = "avif")]
        if data.starts_with(&[0, 0]) && data.get(4..12) == Some(b"ftypavif") {
            let info = avif_rust::parse_rich_info(data)
                .map_err(|_| Error::Image)?
                .info;
            let w = info.width.ok_or(Error::Image)?;
            let h = info.height.ok_or(Error::Image)?;
            frame_bytes(w, h, cap)?;
            let f = avif_rust::image_from_bytes(data).map_err(|_| Error::Image)?;
            if f.rgba.len() > cap {
                return Err(Error::Surface);
            }
            let image = Image::from_rgba8(f.width as u32, f.height as u32, &f.rgba)?;
            return Ok(Self {
                frames: std::vec![(Duration::MAX, image)],
            });
        }
        Err(Error::Image)
    }

    fn skia(data: &[u8], decoder: sk::codec::codecs::Decoder, cap: usize) -> Result<Self, Error> {
        // The codec must be able to rewind for dependent frames.
        let mut stream = std::io::Cursor::new(data);
        let mut codec = sk::Codec::from_stream(
            &mut stream,
            &[decoder],
            sk::codec::SelectionPolicy::PreferAnimation,
        )
        .map_err(|_| Error::Image)?;
        let count = codec.get_frame_count();
        if count == 0 {
            return Err(Error::Image);
        }
        let size = codec.dimensions();
        if count > MAX_FRAMES || size.width <= 0 || size.height <= 0 {
            return Err(Error::Surface);
        }
        frame_bytes(size.width as u32, size.height as u32, cap / count)?;
        let mut frames: Vec<(Duration, Image)> = Vec::with_capacity(count);
        let mut end = Duration::ZERO;
        for index in 0..count {
            let (ms, required) = match codec.get_frame_info(index) {
                Some(meta) if meta.fully_received => (meta.duration, meta.required_frame),
                None if count == 1 => (0, sk::codec::NO_FRAME),
                _ => return Err(Error::Image),
            };
            // Copy the required displayed frame. Skia applies disposal and blend
            // while our previously returned images stay immutable.
            let prior = if required == sk::codec::NO_FRAME {
                None
            } else {
                let n = usize::try_from(required).map_err(|_| Error::Image)?;
                Some((n, &frames.get(n).ok_or(Error::Image)?.1))
            };
            let image = Image::decode_frame(&mut codec, index, prior)?;
            end += Duration::from_millis(ms.max(1) as u64);
            frames.push((end, image));
        }
        Ok(Self { frames })
    }

    #[cfg(feature = "apng")]
    fn apng(data: &[u8], cap: usize) -> Result<Self, Error> {
        let bad = |_: image::ImageError| Error::Image;
        // Bound the PNG reader independently of the retained output pixels.
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(64 << 20);
        let mut decoder =
            PngDecoder::with_limits(Cursor::new(data), limits.clone()).map_err(bad)?;
        if !decoder.is_apng().map_err(bad)? {
            return Err(Error::Image);
        }
        let (w, h) = decoder.dimensions();
        let bytes = frame_bytes(w, h, cap)?;
        // image reserves the previous and current canvas, the raw subframe and
        // its RGBA conversion. None belongs to the retained display frames.
        limits.max_alloc = Some(4 * bytes as u64);
        decoder.set_limits(limits).map_err(bad)?;
        let mut frames = Vec::new();
        let mut remaining = cap;
        let mut end = Duration::ZERO;
        for frame in decoder.apng().map_err(bad)?.into_frames() {
            let frame = frame.map_err(bad)?;
            let (n, d) = frame.delay().numer_denom_ms();
            end += Duration::from_nanos((u64::from(n) * 1_000_000 / u64::from(d)).max(1_000_000));
            let b = frame.buffer();
            remaining = remaining.checked_sub(bytes).ok_or(Error::Surface)?;
            if frames.len() >= MAX_FRAMES {
                return Err(Error::Surface);
            }
            frames.push((end, Image::from_rgba8(w, h, b)?))
        }
        if frames.is_empty() {
            return Err(Error::Image);
        }
        Ok(Self { frames })
    }

    /// Number of full display frames.
    pub fn count(&self) -> usize {
        self.frames.len()
    }
    /// Loop with a caller-owned monotonic playback clock. Returns index and image.
    pub fn sample(&self, time: Duration) -> (usize, &Image) {
        let t = time.as_nanos() % self.frames.last().unwrap().0.as_nanos();
        let i = self.frames.partition_point(|f| f.0.as_nanos() <= t);
        (i, &self.frames[i].1)
    }
}
