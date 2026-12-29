use super::*;
/// Editable ICC profiles including built-in sRGB and Display P3.
/// Keep channel-specific tone curves for interchange. A serialized Skia
/// color space cannot stand in for the original ICC profile.
pub use moxcms::ColorProfile;
use skia_safe as sk;
/// Convert straight RGB triplets with floating-point ICC transforms.
pub fn convert_rgb(
    from: &ColorProfile,
    to: &ColorProfile,
    rgb: &mut [[f32; 3]],
) -> Result<(), Error> {
    use moxcms::Layout;
    if !rgb.iter().flatten().all(|x| x.is_finite()) {
        return Err(Error::Invalid);
    }
    let t = from
        .create_transform_f32(Layout::Rgb, to, Layout::Rgb, Default::default())
        .map_err(|_| Error::Image)?;
    let input = rgb.to_vec();
    t.transform(input.as_flattened(), rgb.as_flattened_mut())
        .map_err(|_| Error::Image)
}
/// Straight RGBA in a shared linear working space. RGB may exceed one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linear(pub [f32; 4]);
impl Linear {
    /// Porter-Duff source-over with no transfer function or byte quantization.
    pub fn over(self, back: Self) -> Self {
        let a = self.0[3].clamp(0., 1.);
        let b = back.0[3].clamp(0., 1.) * (1. - a);
        let alpha = a + b;
        if alpha == 0. {
            return Self([0.; 4]);
        }
        let mut out = [alpha; 4];
        for (i, x) in out[..3].iter_mut().enumerate() {
            *x = (self.0[i] * a + back.0[i] * b) / alpha
        }
        Self(out)
    }
}

use std::{collections::VecDeque, format};
/// One request in the downsampled source level. Bounds are x, y, width, height.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Tile(pub u32, pub [u32; 4]);
/// A bounded, least-recently-used cache for one immutable image source.
pub struct Pyramid {
    size: [u32; 2],
    edge: u32,
    budget: usize,
    used: usize,
    items: VecDeque<(Tile, Image)>,
}
impl Pyramid {
    /// Choose a tile side and a retained RGBA byte limit.
    pub fn new(size: [u32; 2], edge: u32, budget: usize) -> Result<Self, Error> {
        if size.contains(&0)
            || !(1..=4096).contains(&edge)
            || budget < 4 * edge as usize * edge as usize
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            size,
            edge,
            budget,
            used: 0,
            items: VecDeque::new(),
        })
    }
    /// Resident pixel bytes excluding references retained by callers.
    pub fn bytes(&self) -> usize {
        self.used
    }
    /// Query a full-resolution source rectangle at device pixels per source pixel.
    /// The loader returns only the requested tile. Adjacent views reuse cached tiles.
    pub fn visible(
        &mut self,
        [x, y, w, h]: [u32; 4],
        scale: f32,
        mut load: impl FnMut(Tile) -> Result<Image, Error>,
    ) -> Result<Vec<(Tile, Image)>, Error> {
        if !(scale > 0. && scale.is_finite()) {
            return Err(Error::Invalid);
        }
        let [sw, sh] = self.size;
        if w == 0 || h == 0 || x >= sw || y >= sh {
            return Ok(Vec::new());
        }
        let level = (-scale.log2()).floor().clamp(0., 31.) as u32;
        let div = 1u32 << level;
        let e = self.edge;
        let cols = x / div / e..x.saturating_add(w).min(sw).div_ceil(div).div_ceil(e);
        let rows = y / div / e..y.saturating_add(h).min(sh).div_ceil(div).div_ceil(e);
        if cols.len().saturating_mul(rows.len()) > 65536 {
            return Err(Error::Surface);
        }
        let mut result = Vec::new();
        for j in rows {
            for i in cols.clone() {
                let (l, t) = (i * e, j * e);
                let (a, b) = (e.min(sw.div_ceil(div) - l), e.min(sh.div_ceil(div) - t));
                let key = Tile(level, [l, t, a, b]);
                let image = if let Some(k) = self.items.iter().position(|s| s.0 == key) {
                    self.items.remove(k).unwrap().1
                } else {
                    let image = load(key)?;
                    if image.intrinsic_size() != [a as f32, b as f32] {
                        return Err(Error::Image);
                    }
                    let cost = a as usize * b as usize * 4;
                    while self.used > self.budget - cost {
                        let (Tile(_, [_, _, w, h]), _) = self.items.pop_front().unwrap();
                        self.used -= w as usize * h as usize * 4;
                    }
                    self.used += cost;
                    image
                };
                self.items.push_back((key, image.clone()));
                result.push((key, image));
            }
        }
        Ok(result)
    }
}
/// Print target supplied by the application. Page dimensions are PostScript points.
pub trait PrintTarget {
    /// Accept a self-contained, single-page PDF.
    fn submit(&mut self, page: [f32; 2], pdf: &[u8]) -> Result<(), Error>;
}
/// Physical output and print adapters for a high-resolution Drawing export.
impl crate::ui::drawing::Export {
    /// Embed a transparent PNG in a standalone SVG with exact pixel dimensions.
    pub fn svg(&self) -> Result<String, Error> {
        let [w, h] = self.size();
        let image = self.snapshot(false)?;
        let canvas = sk::svg::Canvas::new(sk::Rect::from_wh(w as f32, h as f32), None);
        canvas.draw_image(&image, (0., 0.), None);
        String::from_utf8(canvas.end().as_bytes().to_vec()).map_err(|_| Error::Image)
    }
    /// Encode a one-page PDF. Transparent pixels are composited onto white paper.
    /// Accepts 1 to 9,600 DPI. The page dimensions can include fractional points.
    pub fn pdf(&self, dpi: f32) -> Result<Vec<u8>, Error> {
        let [w, h] = page(self.size(), dpi)?;
        let image = self.snapshot(true)?;
        let mut pdf = Vec::new();
        let metadata = sk::pdf::Metadata {
            // Skia rounds the page on this grid. At its default 72 DPI,
            // a small high-density export could become a zero-point page.
            raster_dpi: Some(dpi),
            encoding_quality: Some(101), // lossless
            ..Default::default()
        };
        let document = sk::pdf::new_document(&mut pdf, Some(&metadata));
        let mut sheet = document.begin_page((w, h), None);
        sheet.canvas().draw_image_rect(
            &image,
            None,
            sk::Rect::from_wh(w, h),
            &sk::Paint::default(),
        );
        sheet.end_page().close();
        Ok(pdf)
    }
    fn snapshot(&self, paper: bool) -> Result<sk::Image, Error> {
        let [w, h] = self.size();
        let mut info = sk::ImageInfo::new(
            (w as i32, h as i32),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let stride = info.min_row_bytes();
        let mut pixels = self.pixels().to_vec();
        if paper {
            // Composite once on the private copy and omit the PDF alpha mask.
            let mut surface = sk::surfaces::wrap_pixels(&info, &mut pixels, stride, None)
                .ok_or(Error::Surface)?;
            surface
                .canvas()
                .draw_color(sk::Color::WHITE, sk::BlendMode::DstOver);
            info = info.with_alpha_type(sk::AlphaType::Opaque);
        }
        sk::images::raster_from_data(&info, sk::Data::new_with_owner(pixels), stride)
            .ok_or(Error::Image)
    }
    /// Submit at the specified physical density without opening a system dialog.
    pub fn print(&self, dpi: f32, target: &mut dyn PrintTarget) -> Result<(), Error> {
        target.submit(page(self.size(), dpi)?, &self.pdf(dpi)?)
    }
}
fn page(size: [u32; 2], dpi: f32) -> Result<[f32; 2], Error> {
    if !(1.0..=9600.).contains(&dpi) {
        return Err(Error::Invalid);
    }
    Ok(size.map(|n| n as f32 * 72. / dpi))
}
impl Region {
    /// Encode filled contours as editable vector paths with even-odd holes.
    pub fn svg(&self, size: [u32; 2], rgb: u32) -> Result<String, Error> {
        let [w, h] = size;
        if size.contains(&0) {
            return Err(Error::Invalid);
        }
        let path = self.skia_path().to_svg();
        Ok(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\"><path fill=\"#{:06x}\" fill-rule=\"evenodd\" d=\"{path}\"/></svg>",
            rgb & 0xffffff
        ))
    }
}
