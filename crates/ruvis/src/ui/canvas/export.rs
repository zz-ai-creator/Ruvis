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
        #[cfg(not(any(feature = "png", feature = "webp", feature = "jpeg")))]
        return Err(Error::Image);
        #[cfg(any(feature = "png", feature = "webp", feature = "jpeg"))]
        {
            use skia_safe as sk;
            #[cfg(feature = "jpeg")]
            if let Self::Jpeg { quality, .. } = self
                && !(1..=100).contains(&quality)
            {
                return Err(Error::Invalid);
            }
            #[cfg(not(feature = "png"))]
            if matches!(self, Self::Png) {
                return Err(Error::Image);
            }
            #[cfg(not(feature = "jpeg"))]
            if matches!(self, Self::Jpeg { .. }) {
                return Err(Error::Image);
            }
            #[cfg(not(feature = "webp"))]
            if matches!(self, Self::WebP) {
                return Err(Error::Image);
            }
            // SkPixmap borrows mutable storage. Never write the matte into a live canvas.
            let mut copy = p.clone();
            #[cfg(feature = "jpeg")]
            if let Self::Jpeg {
                matte: [r, g, b], ..
            } = self
                && !skia_cpu::on_pixmap(&mut copy, |canvas| {
                    canvas.draw_color(sk::Color::from_rgb(r, g, b), sk::BlendMode::DstOver);
                })
            {
                return Err(Error::Surface);
            }
            let info = sk::ImageInfo::new(
                (p.width() as i32, p.height() as i32),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Premul,
                None,
            );
            let pix = sk::Pixmap::new(&info, copy.data_mut(), info.min_row_bytes())
                .ok_or(Error::Surface)?;
            self.encode_pixels(&pix)
        }
    }
    #[cfg(any(feature = "png", feature = "webp", feature = "jpeg"))]
    fn encode_pixels(self, pix: &skia_safe::Pixmap) -> Result<Vec<u8>, Error> {
        use skia_safe as sk;
        let mut out = Vec::new();
        let ok = match self {
            #[cfg(feature = "png")]
            Self::Png => sk::png_encoder::encode(pix, &mut out, &Default::default()),
            #[cfg(feature = "jpeg")]
            Self::Jpeg { quality, .. } => sk::jpeg_encoder::encode(
                pix,
                &mut out,
                &sk::jpeg_encoder::Options {
                    quality: quality.into(),
                    ..Default::default()
                },
            ),
            #[cfg(feature = "webp")]
            Self::WebP => sk::webp_encoder::encode(
                pix,
                &mut out,
                &sk::webp_encoder::Options {
                    compression: sk::webp_encoder::Compression::Lossless,
                    ..Default::default()
                },
            ),
            #[cfg(not(all(feature = "webp", feature = "png", feature = "jpeg")))]
            _ => false,
        };
        ok.then_some(out).ok_or(Error::Image)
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
        #[cfg(any(feature = "png", feature = "webp"))]
        if matches!(format, Encoding::Png | Encoding::WebP) {
            let image = skia_cpu::shared_bitmap(self).ok_or(Error::Surface)?;
            let pixels = image.peek_pixels().ok_or(Error::Surface)?;
            return format.encode_pixels(&pixels);
        }
        format.encode(p)
    }
}
