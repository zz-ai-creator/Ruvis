use super::*;
/// Output encoding for offscreen images.
#[derive(Clone, Copy, Debug)]
pub enum Encoding {
    /// Lossless straight RGBA.
    Png,
    /// Lossless WebP with transparency.
    WebP,
    /// Opaque JPEG with quality in 1..=100 and an RGB background.
    Jpeg {
        /// Compression quality.
        quality: u8,
        /// Color behind translucent pixels.
        matte: [u8; 3],
    },
}
impl Encoding {
    pub(in crate::ui) fn encode(self, p: &Pixmap) -> Result<Vec<u8>, Error> {
        #[cfg(not(any(feature = "png", feature = "webp", feature = "jpeg")))]
        let _ = p;
        match self {
            #[cfg(feature = "png")]
            Self::Png => p.encode_png().map_err(|_| Error::Image),
            #[cfg(not(feature = "png"))]
            Self::Png => Err(Error::Image),
            #[cfg(not(feature = "webp"))]
            Self::WebP => Err(Error::Image),
            #[cfg(not(feature = "jpeg"))]
            Self::Jpeg { .. } => Err(Error::Image),
            #[cfg(feature = "webp")]
            Self::WebP => {
                use image::{ExtendedColorType, ImageEncoder};
                let mut out = Vec::new();
                let (w, h) = (p.width(), p.height());
                let bytes: Vec<_> = p
                    .pixels()
                    .iter()
                    .flat_map(|v| {
                        let c = v.demultiply();
                        [c.red(), c.green(), c.blue(), c.alpha()]
                    })
                    .collect();
                image::codecs::webp::WebPEncoder::new_lossless(&mut out)
                    .write_image(&bytes, w, h, ExtendedColorType::Rgba8)
                    .map_err(|_| Error::Image)?;
                Ok(out)
            }
            #[cfg(feature = "jpeg")]
            Self::Jpeg { quality, matte } => {
                if !(1..=100).contains(&quality) {
                    return Err(Error::Invalid);
                }
                use image::{ExtendedColorType, ImageEncoder};
                let mut out = Vec::new();
                let (w, h) = (p.width(), p.height());
                let bytes: Vec<_> = p
                    .data()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|v| {
                        core::array::from_fn::<_, 3, _>(|i| {
                            v[i].saturating_add(
                                ((matte[i] as u16 * (255 - v[3]) as u16 + 127) / 255) as u8,
                            )
                        })
                    })
                    .collect();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
                    .write_image(&bytes, w, h, ExtendedColorType::Rgb8)
                    .map_err(|_| Error::Image)?;
                Ok(out)
            }
        }
    }
}
impl Canvas2D {
    /// Encode a software snapshot without changing the path, stack or recording.
    pub fn encode(&self, format: Encoding) -> Result<Vec<u8>, Error> {
        format.encode(self.read_pixels())
    }
    /// Encode a transparent PNG.
    pub fn png(&self) -> Result<Vec<u8>, Error> {
        self.encode(Encoding::Png)
    }
}
impl Image {
    /// Encode an existing bitmap snapshot. Rasterize SVG into a canvas first.
    pub fn encode_bitmap(&self, format: Encoding) -> Result<Vec<u8>, Error> {
        let Some(p) = self.0.bitmap() else {
            return Err(Error::Invalid);
        };
        format.encode(p)
    }
}
