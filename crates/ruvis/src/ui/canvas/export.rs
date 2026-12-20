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
        #[cfg(not(feature = "image-codecs"))]
        return match self {
            Self::Png => p.encode_png().map_err(|_| Error::Image),
            _ => Err(Error::Image),
        };
        #[cfg(feature = "image-codecs")]
        self.encode_full(p)
    }
    #[cfg(feature = "image-codecs")]
    fn encode_full(self, p: &Pixmap) -> Result<Vec<u8>, Error> {
        use image::{ExtendedColorType, ImageEncoder};
        let (w, h) = (p.width(), p.height());
        let mut out = Vec::new();
        match self {
            Self::Png => return p.encode_png().map_err(|_| Error::Image),
            Self::WebP => {
                let bytes: Vec<_> = p
                    .pixels()
                    .iter()
                    .flat_map(|v| {
                        let c = v.demultiply();
                        [c.red(), c.green(), c.blue(), c.alpha()]
                    })
                    .collect();
                image::codecs::webp::WebPEncoder::new_lossless(&mut out).write_image(
                    &bytes,
                    w,
                    h,
                    ExtendedColorType::Rgba8,
                )
            }
            Self::Jpeg { quality, matte } => {
                if !(1..=100).contains(&quality) {
                    return Err(Error::Invalid);
                }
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
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).write_image(
                    &bytes,
                    w,
                    h,
                    ExtendedColorType::Rgb8,
                )
            }
        }
        .map_err(|_| Error::Image)?;
        Ok(out)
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
        let Source::Bitmap(p) = self.0.as_ref() else {
            return Err(Error::Invalid);
        };
        format.encode(p)
    }
}
