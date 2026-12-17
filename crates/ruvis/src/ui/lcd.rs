//! File-backed glyph masks for horizontal RGB surfaces.
use super::*;
use cosmic_text::{
    CacheKey, PhysicalGlyph,
    fontdb::{ID, Source},
};
use ruvis_dwrite::{Face, Mask, Rasterizer};
use std::rc::Rc;

#[derive(Default)]
pub(super) struct Cache {
    rasterizer: Option<Rasterizer>,
    faces: HashMap<ID, Option<Face>>,
    masks: HashMap<CacheKey, Rc<Mask>>,
    bytes: usize,
    tables: HashMap<u8, [u8; 256]>,
}

// The display transfer function acts on coverage, before RGB565 storage.
// Blend in linear light against the complementary background, then express
// the result as an alpha usable on an sRGB render target.
fn table(channel: u8) -> [u8; 256] {
    let linear = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let srgb = |v: f32| {
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    };
    let fg = channel as f32 / 255.;
    let bg = 1. - fg;
    let (a, b) = (linear(fg), linear(bg));
    std::array::from_fn(|i| {
        let t = i as f32 / 255.;
        let alpha = t + t * (1. - t) * b;
        let v = if (fg - bg).abs() <= 1. / 255. {
            alpha
        } else {
            (srgb(a * alpha + b * (1. - alpha)) - bg) / (fg - bg)
        };
        (v * 255.).round() as u8
    })
}
pub(super) struct Glyph {
    pub key: CacheKey,
    pub x: i32,
    pub y: i32,
    pub mask: Rc<Mask>,
}
pub(super) struct Coverage {
    tables: [[u8; 256]; 3],
}
impl Coverage {
    pub fn rgb(&self, p: &[u8], size: f32) -> [u8; 3] {
        // Above the LCD size limit use one grayscale sample per pixel.
        if size > 48. {
            let avg = (usize::from(p[0]) + usize::from(p[1]) + usize::from(p[2])) / 3;
            return [self.tables[1][avg]; 3];
        }
        std::array::from_fn(|i| {
            let bits = if i == 1 { 6 } else { 5 };
            let a = self.tables[i][p[i] as usize];
            (a >> (8 - bits) << (8 - bits)) | (a >> bits)
        })
    }
}
impl Cache {
    pub fn len(&self) -> usize {
        self.masks.len()
    }
    pub fn coverage(&mut self, color: u32) -> Coverage {
        let [_, r, g, b] = color.to_be_bytes();
        Coverage {
            tables: [r, g, b].map(|c| *self.tables.entry(c).or_insert_with(|| table(c))),
        }
    }
    pub fn glyph(&mut self, system: &cosmic_text::FontSystem, g: PhysicalGlyph) -> Option<Glyph> {
        let key = g.cache_key;
        if !key.flags.is_empty() {
            return None;
        }
        let mask = if let Some(mask) = self.masks.get(&key) {
            Rc::clone(mask)
        } else {
            if self.rasterizer.is_none() {
                self.rasterizer = Rasterizer::new();
            }
            let r = self.rasterizer.as_ref()?;
            let face = self
                .faces
                .entry(key.font_id)
                .or_insert_with(|| {
                    let info = system.db().face(key.font_id)?;
                    let path = match &info.source {
                        Source::File(p) | Source::SharedFile(p, _) => p,
                        _ => return None,
                    };
                    r.face(path, info.index)
                })
                .as_ref()?;
            let mask = Rc::new(r.mask(
                face,
                key.glyph_id,
                f32::from_bits(key.font_size_bits),
                key.x_bin.as_float(),
            )?);
            if self.bytes + mask.pixels.len() > 8 * 1024 * 1024 || self.masks.len() >= 4096 {
                self.masks.clear();
                self.bytes = 0;
            }
            self.bytes += mask.pixels.len();
            self.masks.insert(key, Rc::clone(&mask));
            mask
        };
        Some(Glyph {
            key,
            x: g.x + mask.left,
            y: g.y + mask.top,
            mask,
        })
    }
}

// Retain only covered pixels. Repainting over a changed background does not
// require another shape pass, and the background never enters the glyph cache.
pub(super) struct Layer {
    pub width: Option<f32>,
    samples: Vec<(i32, i32, [u8; 3])>,
}
impl Layer {
    pub fn bytes(&self) -> usize {
        self.samples.capacity() * std::mem::size_of::<(i32, i32, [u8; 3])>()
    }
    pub fn build(
        n: &Node,
        fonts: &mut paint::Fonts,
        scale: f32,
        width: Option<f32>,
        color: u32,
    ) -> Option<Self> {
        let buffer = n.label_buffer(fonts, scale, width);
        let coverage = fonts.lcd.coverage(color);
        let system = fonts.system.as_ref()?;
        let mut samples = Vec::new();
        for run in paint::aligned_runs(&buffer, scale) {
            let origin = n.text_origin(run.line_i, scale, run.line_y);
            for glyph in run.glyphs {
                let g = fonts.lcd.glyph(system, glyph.physical(origin, 1.))?;
                let size = f32::from_bits(g.key.font_size_bits);
                for (index, p) in g.mask.pixels.chunks_exact(3).enumerate() {
                    if p == [0; 3] {
                        continue;
                    }
                    let x = g.x + (index % g.mask.width) as i32;
                    let y = g.y + (index / g.mask.width) as i32;
                    samples.push((x, y, coverage.rgb(p, size)));
                    if samples.len() > 1_048_576 {
                        return None;
                    }
                }
            }
        }
        Some(Self { width, samples })
    }
    pub fn paint(
        &self,
        pixels: &mut [u32],
        stride: usize,
        clip: Rect,
        color: u32,
        origin: [i32; 2],
    ) {
        let [l, t, r, b] = clip.edges();
        for &(dx, dy, rgb) in &self.samples {
            let x = origin[0] + dx;
            let y = origin[1] + dy;
            if !(l..r).contains(&x) || !(t..b).contains(&y) {
                continue;
            }
            let dst = &mut pixels[y as usize * stride + x as usize];
            let mut out = 0;
            for (a, shift) in rgb.into_iter().zip([16, 8, 0]) {
                let a = u32::from(a);
                out |= ((((color >> shift) & 255) * a + ((*dst >> shift) & 255) * (255 - a) + 127)
                    / 255)
                    << shift;
            }
            *dst = out;
        }
    }
}
