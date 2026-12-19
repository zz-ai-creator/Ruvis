//! Optional animated image and still AVIF decoding for worker threads.
use super::{Error, Image};
use image::{
    AnimationDecoder, ImageDecoder,
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
};
use std::{io::Cursor, prelude::rust_2021::*, time::Duration};
/// Decoded display frames with cumulative end times.
pub struct Animation {
    frames: Vec<(Duration, Image)>,
}
impl Animation {
    /// Decode GIF, APNG, WebP or still AVIF. Budget counts retained RGBA bytes.
    pub fn decode(data: &[u8], budget: usize) -> Result<Self, Error> {
        let cap = budget.min(512 << 20);
        let fits =
            |w: u32, h: u32| w > 0 && h > 0 && u64::from(w) * u64::from(h) <= (cap / 4) as u64;
        let mut out = Self { frames: Vec::new() };
        let reader = Cursor::new(data);
        let bad = |_: image::ImageError| Error::Image;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(cap as u64);
        let frames = match image::guess_format(data).map_err(bad)? {
            image::ImageFormat::Gif => {
                let mut d = GifDecoder::new(reader).map_err(bad)?;
                d.set_limits(limits).map_err(bad)?;
                d.into_frames()
            }
            image::ImageFormat::Png => {
                let mut d = PngDecoder::new(reader).map_err(bad)?;
                d.set_limits(limits).map_err(bad)?;
                d.apng().map_err(bad)?.into_frames()
            }
            image::ImageFormat::WebP => {
                let mut d = WebPDecoder::new(reader).map_err(bad)?;
                d.set_limits(limits).map_err(bad)?;
                d.into_frames()
            }
            image::ImageFormat::Avif => {
                let info = avif_rust::parse_rich_info(data)
                    .map_err(|_| Error::Image)?
                    .info;
                if !fits(
                    info.width.ok_or(Error::Image)?,
                    info.height.ok_or(Error::Image)?,
                ) {
                    return Err(Error::Surface);
                }
                let f = avif_rust::image_from_bytes(data).map_err(|_| Error::Image)?;
                if f.rgba.len() > cap {
                    return Err(Error::Surface);
                }
                out.frames.push((
                    Duration::MAX,
                    Image::from_rgba8(f.width as u32, f.height as u32, &f.rgba)?,
                ));
                return Ok(out);
            }
            _ => return Err(Error::Image),
        };
        let mut remaining = cap;
        let mut end = Duration::ZERO;
        for frame in frames {
            let frame = frame.map_err(bad)?;
            let (n, d) = frame.delay().numer_denom_ms();
            end += Duration::from_nanos((u64::from(n) * 1_000_000 / u64::from(d)).max(1_000_000));
            let b = frame.buffer();
            remaining = remaining.checked_sub(b.len()).ok_or(Error::Surface)?;
            if out.frames.len() >= 4096 {
                return Err(Error::Surface);
            }
            out.frames
                .push((end, Image::from_rgba8(b.width(), b.height(), b)?))
        }
        if out.frames.is_empty() {
            return Err(Error::Image);
        }
        Ok(out)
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
