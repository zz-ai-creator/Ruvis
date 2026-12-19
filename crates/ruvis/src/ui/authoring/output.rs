use super::*;
/// ICC profiles including built-in sRGB and Display P3.
pub use moxcms::ColorProfile;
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
        let mut s = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\"><image width=\"{w}\" height=\"{h}\" xlink:href=\"data:image/png;base64,"
        );
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        for c in self.png()?.chunks(3) {
            let bits =
                u32::from_be_bytes([0, c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)]);
            for i in 0..4 {
                s.push(if i > c.len() {
                    '='
                } else {
                    alphabet[((bits >> (18 - i * 6)) & 63) as usize] as char
                });
            }
        }
        s.push_str("\"/></svg>");
        Ok(s)
    }
    /// Encode a one-page PDF. Transparent pixels are composited onto white paper.
    pub fn pdf(&self, dpi: f32) -> Result<Vec<u8>, Error> {
        let [w, h] = self.size();
        let [a, b] = page([w, h], dpi)?;
        let content = format!("q {a} 0 0 {b} 0 0 cm /Im Do Q\n");
        let mut pdf = b"%PDF-1.4\n%\xFF\xFF\xFF\xFF\n".to_vec();
        let mut offsets = Vec::new();
        for body in [
            " /Type /Catalog /Pages 2 0 R".to_string(),
            " /Type /Pages /Count 1 /Kids [3 0 R]".to_string(),
            format!(
                " /Type /Page /Parent 2 0 R /MediaBox [0 0 {a} {b}] /Resources << /XObject << /Im 5 0 R >> >> /Contents 4 0 R"
            ),
            format!(" /Length {} >>\nstream\n{content}endstream", content.len()),
            format!(
                " /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n",
                self.pixels().len() / 4 * 3
            ),
        ] {
            offsets.push(pdf.len());
            let id = offsets.len();
            pdf.extend(format!("{id} 0 obj\n<<{body}").bytes());
            if id <= 3 {
                pdf.extend(b" >>")
            }
            if id == 5 {
                for c in self.pixels().as_chunks::<4>().0 {
                    pdf.extend(c[..3].iter().map(|v| v.saturating_add(255 - c[3])))
                }
                pdf.extend(b"\nendstream")
            }
            pdf.extend(b"\nendobj\n");
        }
        let xref = pdf.len();
        pdf.extend(b"xref\n0 6\n0000000000 65535 f \n");
        for o in offsets {
            pdf.extend(format!("{o:010} 00000 n \n").bytes())
        }
        pdf.extend(
            format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes(),
        );
        Ok(pdf)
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
        let mut s = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\"><path fill=\"#{:06x}\" fill-rule=\"evenodd\" d=\"",
            rgb & 0xffffff
        );
        for c in self.contours() {
            s.push('M');
            for [x, y] in c {
                s.push_str(&format!("{x} {y} "));
            }
            s.push('Z');
        }
        s.push_str("\"/></svg>");
        Ok(s)
    }
}
