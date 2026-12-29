//! File-backed glyph masks for horizontal RGB surfaces.
use super::text::{CacheKey, FontSystem, PhysicalGlyph};
use super::*;
use ruvis_dwrite::{Face, Mask, Rasterizer};
use std::rc::Rc;

type StrikeSample = (i16, i16, [u8; 3]);
#[derive(Default)]
pub(super) struct Cache {
    rasterizer: Option<Rasterizer>,
    faces: HashMap<usize, Option<Face>>,
    masks: HashMap<CacheKey, Rc<Mask>>,
    bytes: usize,
    strikes: HashMap<(CacheKey, u32), Vec<StrikeSample>>,
    strike_bytes: usize,
    recycled: std::collections::VecDeque<(Visual, f32, Layer, usize)>,
    pub(super) retained: usize,
    pub(super) budget: Option<usize>,
}

pub(super) struct Glyph {
    pub key: CacheKey,
    pub x: i32,
    pub y: i32,
    pub mask: Rc<Mask>,
}
pub(super) struct Coverage {
    tables: [&'static [u8; 256]; 3],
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
    pub(super) fn trim(&mut self, limit: usize) {
        if self.strike_bytes > limit {
            self.strikes = Default::default();
            self.retained -= self.strike_bytes;
            self.strike_bytes = 0;
        }
        while self.retained > limit || self.recycled.len() > 128 {
            self.retained -= self.recycled.pop_front().unwrap().3;
        }
    }
    pub(super) fn retire(&mut self, visual: &Visual, scale: f32, layer: Layer) {
        let Visual::Text(text, _, _, Ink::Rgb(_)) = visual else {
            return;
        };
        let bytes = layer.bytes() + text.len() + std::mem::size_of::<(Visual, f32, Layer, usize)>();
        let limit = self.budget.unwrap_or(512 * 1024);
        if text.len() > 256 || bytes > limit {
            return;
        }
        self.recycled
            .push_back((visual.clone(), scale, layer, bytes));
        self.retained += bytes;
        self.trim(limit);
    }
    pub(super) fn reuse(
        &mut self,
        n: &Node,
        scale: f32,
        width: Option<f32>,
        gray: bool,
        offset: [f32; 2],
    ) -> Option<Layer> {
        if !n.plain_label() {
            return None;
        }
        let i = self.recycled.iter().rposition(|(v, s, l, _)| {
            *s == scale
                && l.width == width
                && l.grayscale == gray
                && l.offset == offset
                && *v == n.visual
        })?;
        let (_, _, layer, bytes) = self.recycled.swap_remove_front(i)?;
        self.retained -= bytes;
        Some(layer)
    }

    pub(super) fn extra_entries(&self) -> usize {
        self.strikes.len() + self.recycled.len()
    }
    pub fn len(&self) -> usize {
        self.masks.len()
    }
    pub fn coverage(&self, color: u32) -> Coverage {
        let [_, r, g, b] = color.to_be_bytes();
        Coverage {
            tables: [r, g, b].map(super::text::coverage_table),
        }
    }
    pub fn glyph(&mut self, system: &FontSystem, g: PhysicalGlyph) -> Option<Glyph> {
        let key = g.cache_key;
        if !system.faces[key.font_id].static_face() {
            return None;
        }
        let mask = if let Some(mask) = self.masks.get(&key) {
            Rc::clone(mask)
        } else {
            let mask = {
                if self.rasterizer.is_none() {
                    self.rasterizer = Rasterizer::new();
                }
                let r = self.rasterizer.as_ref()?;
                let face = self
                    .faces
                    .entry(key.font_id)
                    .or_insert_with(|| {
                        let face = &system.faces[key.font_id];
                        r.face(face.path.as_deref()?, face.data.index)
                    })
                    .as_ref()?;
                let size = f32::from_bits(key.font_size_bits);
                let mono = system.faces[key.font_id].monochrome(size);
                Rc::new(r.mask_with_mode(
                    face,
                    key.glyph_id,
                    size,
                    key.phase as f32 * 0.25,
                    mono,
                )?)
            };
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
    pub offset: [f32; 2],
    pub(super) opacity: u8,
    pub(super) grayscale: bool,
    samples: Vec<(i32, i32, [u8; 3])>,
    colors: Vec<(usize, u32)>,
    rules: Vec<([i32; 4], [u8; 4])>,
}
// Measure the ink crossing the underline in font space. RGB filtering can
// extend into a neighboring pixel, especially for slanted descenders.
fn ink_span(
    system: &FontSystem,
    cache: &mut swash::scale::ScaleContext,
    key: CacheKey,
    top: f32,
    bottom: f32,
) -> Option<(f32, f32)> {
    use swash::zeno::{Command, PathData, Point};
    let face = system.faces.get(key.font_id)?;
    let mut scaler = cache
        .builder(face.font())
        .size(f32::from_bits(key.font_size_bits))
        .normalized_coords(&face.coords)
        .build();
    let outline = scaler.scale_outline(key.glyph_id)?;
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut segment = |a: Point, b: Point| {
        let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
        if a.y > top || b.y < bottom {
            return;
        }
        if a.y == b.y {
            lo = lo.min(a.x.min(b.x));
            hi = hi.max(a.x.max(b.x));
            return;
        }
        for y in [bottom.max(a.y), top.min(b.y)] {
            let x = a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y));
            lo = lo.min(x);
            hi = hi.max(x);
        }
    };
    let mut start = Point::new(0., 0.);
    let mut prev = start;
    for op in outline.path().commands() {
        let anchor = prev;
        let mut line = |p| {
            segment(prev, p);
            prev = p;
        };
        match op {
            Command::MoveTo(p) => {
                start = p;
                prev = p;
            }
            Command::LineTo(p) => line(p),
            Command::Close => line(start),
            Command::QuadTo(a, b) => {
                for i in 1..=16 {
                    let t = i as f32 / 16.;
                    let u = 1. - t;
                    line(anchor * (u * u) + a * (2. * t * u) + b * (t * t));
                }
            }
            Command::CurveTo(a, b, c) => {
                for i in 1..=24 {
                    let t = i as f32 / 24.;
                    let u = 1. - t;
                    line(
                        anchor * (u * u * u)
                            + a * (3. * t * u * u)
                            + b * (3. * t * t * u)
                            + c * (t * t * t),
                    );
                }
            }
        }
    }
    (lo < hi).then_some((lo, hi))
}

/// Emit rule rectangles with fractional edge coverage. Leave one stroke
/// width of clearance on either side of intersecting glyphs.
pub(super) fn underline(
    rule: &text::Underline,
    line: &text::Line,
    origin: (f32, f32),
    cache: &mut Cache,
    system: &FontSystem,
) -> Vec<([i32; 4], f32)> {
    if rule.solid {
        return vec![(rule.bounds(origin), 1.)];
    }
    let [_, t, _, b] = rule.bounds(origin);
    let (start, end) = (origin.0 + rule.x, origin.0 + rule.end);
    let mut gaps = Vec::new();
    let mut outlines = None;
    for glyph in &line.glyphs {
        let Some(g) = cache.glyph(system, glyph.physical(origin)) else {
            continue;
        };
        let mut left = i32::MAX;
        let mut right = i32::MIN;
        let width = g.mask.width;
        for y in (t - g.y).max(0)..(b - g.y).min(g.mask.height as i32) {
            let row = &g.mask.pixels[y as usize * width * 3..(y as usize + 1) * width * 3];
            for (i, sample) in row.as_chunks::<3>().0.iter().enumerate() {
                if sample.iter().any(|&v| v != 0) {
                    left = left.min(g.x + i as i32);
                    right = right.max(g.x + i as i32 + 1);
                }
            }
        }
        if left < right {
            // Include the adjacent raster rows when testing the unhinted path.
            let base = origin.1 + glyph.y;
            let scaler = outlines.get_or_insert_with(swash::scale::ScaleContext::new);
            if let Some((l, r)) = ink_span(
                system,
                scaler,
                g.key,
                base - t as f32 + 0.5,
                base - b as f32 - 0.5,
            ) {
                // Each horizontal RGB sample spans one third of a pixel.
                const HALF_SAMPLE: f32 = 0.5 / 3.;
                left = (origin.0 + glyph.x + l - HALF_SAMPLE).floor() as i32;
                right = (origin.0 + glyph.x + r + HALF_SAMPLE).ceil() as i32;
            }
            gaps.push((left - (b - t), right + (b - t)));
        }
    }
    gaps.sort_unstable();
    let mut spans = Vec::new();
    let mut cursor = start;
    for (l, r) in gaps
        .into_iter()
        .chain([(end.ceil() as i32, end.ceil() as i32)])
    {
        let right = end.min(l as f32);
        if cursor < right {
            let first = cursor.ceil().min(right);
            if cursor < first {
                spans.push((
                    [cursor.floor() as i32, t, first.ceil() as i32, b],
                    first - cursor,
                ));
            }
            if first < right.floor() {
                spans.push(([first as i32, t, right.floor() as i32, b], 1.));
            }
            if first < right && right.fract() != 0. {
                spans.push((
                    [right.floor() as i32, t, right.ceil() as i32, b],
                    right - right.floor(),
                ));
            }
        }
        cursor = cursor.max(r as f32);
        if cursor >= end {
            break;
        }
    }
    spans
}

// Preserve geometric coverage until each premultiplied channel is packed.
// A half-step between adjacent codes belongs to the lower code.
pub(super) fn rule_color(ink: Ink, accent: u32, coverage: f32) -> [u8; 4] {
    let [_, r, g, b] = paint::solid(ink, accent).to_be_bytes();
    let alpha = f32::from(paint::alpha(ink)) * coverage / 255.;
    [r, g, b, 255].map(|v| (f32::from(v) * alpha - 0.5).ceil() as u8)
}

impl Layer {
    pub fn bytes(&self) -> usize {
        self.samples.capacity() * std::mem::size_of::<(i32, i32, [u8; 3])>()
            + self.rules.capacity() * std::mem::size_of::<([i32; 4], [u8; 4])>()
            + self.colors.capacity() * std::mem::size_of::<(usize, u32)>()
    }
    pub fn build(
        n: &Node,
        fonts: &mut paint::Fonts,
        scale: f32,
        width: Option<f32>,
        grayscale: bool,
        offset: [f32; 2],
        accent: u32,
    ) -> Option<Self> {
        if n.runs.iter().any(|r| paint::alpha(r.ink) != 255) {
            return None;
        }
        let Visual::Text(_, _, _, ink) = &n.visual else {
            return None;
        };
        let color = paint::solid(*ink, accent);
        let buffer = n.label_buffer(fonts, scale, width);
        let mut layer = Self::shape(
            None,
            fonts,
            &buffer,
            grayscale,
            scale,
            accent,
            |row, y| {
                let (x, y) = n.text_origin(row, scale, y);
                (x + offset[0], (y + offset[1]).round())
            },
            |_, glyph| glyph.ink.map_or(color, |i| paint::solid(i, accent)),
        )?;
        // Prefix pixels are premultiplied decoration runs, independent of the
        // foreground transfer curve. Large images use the pixmap fallback.
        if let Some((image, size)) = n.prefix.as_deref() {
            let [w, h] = size.map(|v| (v * scale).ceil() as u32);
            if u64::from(w) * u64::from(h) > 4096 {
                return None;
            }
            let mut pix = Pixmap::new(w, h)?;
            paint::draw_prefix(&mut pix, image, *size, scale, 0., 0.);
            for (y, row) in pix.pixels().chunks_exact(w as usize).enumerate() {
                let mut start = 0;
                for span in row.chunk_by(|a, b| a == b) {
                    let end = start + span.len() as i32;
                    let c = span[0];
                    if c.alpha() != 0 {
                        layer.rules.push((
                            [start, y as i32, end, y as i32 + 1],
                            [c.red(), c.green(), c.blue(), c.alpha()],
                        ));
                    }
                    start = end;
                }
            }
        }
        // Apply opacity after the transfer curve.
        layer.opacity = paint::alpha(*ink);
        layer.width = width;
        layer.offset = offset;
        Some(layer)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn shape(
        clip: Option<Rect>,
        fonts: &mut paint::Fonts,
        buffer: &text::Buffer,
        grayscale: bool,
        scale: f32,
        accent: u32,
        origin: impl Fn(usize, f32) -> (f32, f32),
        foreground: impl Fn(usize, &text::Glyph) -> u32,
    ) -> Option<Self> {
        let mut previous = 0;
        let mut coverage = fonts.lcd.coverage(previous);
        let system = fonts.system.as_ref()?;
        let mut samples = Vec::new();
        let mut rules = Vec::new();
        // Record each change of foreground once, keeping ordinary labels at
        // their original per-pixel footprint.
        let mut colors = Vec::new();
        let mut switch = |index, ink| {
            if colors.last().is_none_or(|&(_, c)| c != ink) {
                colors.push((index, ink));
            }
        };
        for run in paint::aligned_runs(buffer, scale) {
            let origin = origin(run.line_i, run.baseline);
            for rule in &run.underlines {
                for (bounds, a) in underline(rule, &run, origin, &mut fonts.lcd, system) {
                    rules.push((bounds, rule_color(rule.ink, accent, a)));
                }
            }
            for glyph in &run.glyphs {
                let color = foreground(run.line_i, glyph);
                switch(samples.len(), color);
                if previous != color {
                    coverage = fonts.lcd.coverage(color);
                    previous = color;
                }
                let g = fonts.lcd.glyph(system, glyph.physical(origin))?;
                // Discard invisible strikes before charging the sample budget.
                if let Some(clip) = clip {
                    let [l, t, r, b] = clip.edges();
                    if g.x >= r
                        || g.y >= b
                        || g.x.saturating_add_unsigned(g.mask.width as u32) <= l
                        || g.y.saturating_add_unsigned(g.mask.height as u32) <= t
                    {
                        continue;
                    }
                }
                let size = f32::from_bits(g.key.font_size_bits);
                // Reuse color-corrected glyphs at their exact subpixel phase.
                // Shaping, kerning and cluster advances remain font-defined.
                let key = (g.key, color);
                let cacheable =
                    clip.is_none() && !grayscale && g.mask.width <= 64 && g.mask.height <= 64;
                if cacheable && let Some(hit) = fonts.lcd.strikes.get(&key) {
                    if samples.len() + hit.len() > 1_048_576 {
                        return None;
                    }
                    samples.extend(
                        hit.iter()
                            .map(|&(x, y, rgb)| (g.x + i32::from(x), g.y + i32::from(y), rgb)),
                    );
                    continue;
                }
                let start = samples.len();
                for (index, p) in g.mask.pixels.as_chunks::<3>().0.iter().enumerate() {
                    if *p == [0; 3] {
                        continue;
                    }
                    let x = g.x + (index % g.mask.width) as i32;
                    let y = g.y + (index / g.mask.width) as i32;
                    if clip.is_some_and(|c| {
                        let [l, t, r, b] = c.edges();
                        x < l || x >= r || y < t || y >= b
                    }) {
                        continue;
                    }
                    // Transparent text uses one A8 sample. Average the raw
                    // stripe mask before luminance transfer and opacity.
                    let rgb = if grayscale {
                        let [_, r, g, b] = color.to_be_bytes();
                        let mean = (usize::from(p[0]) + usize::from(p[1]) + usize::from(p[2])) / 3;
                        [text::mask_transfer([r, g, b])[mean]; 3]
                    } else {
                        coverage.rgb(p, size)
                    };
                    samples.push((x, y, rgb));
                    if samples.len() > 1_048_576 {
                        return None;
                    }
                }
                if cacheable && samples.len() > start {
                    let bytes =
                        (samples.len() - start) * std::mem::size_of::<(i16, i16, [u8; 3])>() + 64;
                    let cache = &mut fonts.lcd;
                    let limit = cache.budget.unwrap_or(512 * 1024);
                    if cache.strike_bytes + bytes <= limit.min(128 * 1024)
                        && cache.retained + bytes <= limit
                    {
                        cache.strikes.insert(
                            key,
                            samples[start..]
                                .iter()
                                .map(|&(x, y, rgb)| ((x - g.x) as i16, (y - g.y) as i16, rgb))
                                .collect(),
                        );
                        cache.strike_bytes += bytes;
                        cache.retained += bytes;
                    }
                }
            }
        }
        Some(Self {
            width: None,
            grayscale,
            opacity: 255,
            samples,
            colors,
            rules,
            offset: [0.; 2],
        })
    }
    #[cfg(feature = "text-input")]
    pub(super) fn touches_corner(&self, clip: Rect, width: u32, height: u32, radius: f32) -> bool {
        let [l, t, r, b] = clip.edges();
        let extent = radius.ceil() as i32;
        let x_end = width as i32 - extent;
        let y_end = height as i32 - extent;
        self.samples.iter().any(|&(x, y, _)| {
            (x < extent || x >= x_end)
                && (y < extent || y >= y_end)
                && (l..r).contains(&x)
                && (t..b).contains(&y)
        }) || self.rules.iter().any(|&([x, y, right, bottom], _)| {
            (x.max(l) < extent || right.min(r) > x_end)
                && (y.max(t) < extent || bottom.min(b) > y_end)
        })
    }
    pub(super) fn intersects(&self, clip: Rect, origin: [i32; 2]) -> bool {
        let [x, y] = origin;
        if self.rules.iter().any(|&([l, t, r, b], _)| {
            Rect::new(x + l, y + t, x + r, y + b)
                .and_then(|a| a.intersection(clip))
                .is_some()
        }) {
            return true;
        }
        let mut hit = false;
        self.visit(clip, origin, |_, _, _, _| hit = true);
        hit
    }
    pub fn paint(&self, pixels: &mut [u32], stride: usize, clip: Rect, origin: [i32; 2]) -> bool {
        // The inherited clip can extend beyond the label. Report actual
        // writes, including glyph overhangs and decoration rules.
        let mut touched = false;
        let [left, top, right, bottom] = clip.edges();
        for &([l, t, r, b], [red, green, blue, a]) in &self.rules {
            for y in top.max(origin[1] + t)..bottom.min(origin[1] + b) {
                for x in left.max(origin[0] + l)..right.min(origin[0] + r) {
                    touched = true;
                    let dst = &mut pixels[y as usize * stride + x as usize];
                    let mut out = 0;
                    for (src, shift) in [(red, 16), (green, 8), (blue, 0)] {
                        let back = (((*dst >> shift) & 255) * u32::from(255 - a) + 127) / 255;
                        out |= (u32::from(src) + back) << shift;
                    }
                    *dst = out;
                }
            }
        }
        self.visit(clip, origin, |x, y, color, rgb| {
            touched = true;
            let dst = &mut pixels[y * stride + x];
            *dst = mix(*dst, color, rgb, self.opacity);
        });
        touched
    }
    /// Selection and composition marks are already in the destination.
    /// Opaque foreground pixels (caret and resize grip) stay above the glyphs.
    #[cfg(feature = "text-input")]
    pub fn paint_over_field(
        &self,
        pixels: &mut [u32],
        stride: usize,
        clip: Rect,
        origin: [i32; 2],
        overlay: &Pixmap,
    ) {
        self.visit(clip, origin, |x, y, color, rgb| {
            let i = (y as i32 - origin[1]) as usize * overlay.width() as usize
                + (x as i32 - origin[0]) as usize;
            if overlay.pixels()[i].alpha() != 255 {
                let dst = &mut pixels[y * stride + x];
                *dst = mix(*dst, color, rgb, self.opacity);
            }
        });
    }
    #[cfg(feature = "text-input")]
    pub fn paint_field(&self, layer: &mut Pixmap, clip: Rect, background: u32) {
        let stride = layer.width() as usize;
        let pixels = layer.data_mut();
        self.visit(clip, [0, 0], |x, y, color, rgb| {
            let index = (y * stride + x) * 4;
            let px = &mut pixels[index..index + 4];
            // Resolve selection and preedit marks over the known opaque panel
            // only at glyph samples, leaving all other layer pixels untouched.
            let a = 255 - u32::from(px[3]);
            let over =
                |c: u8, shift: u32| u32::from(c) + (((background >> shift) & 255) * a + 127) / 255;
            let dst = (over(px[0], 16) << 16) | (over(px[1], 8) << 8) | over(px[2], 0);
            let [_, r, g, b] = mix(dst, color, rgb, self.opacity).to_be_bytes();
            px.copy_from_slice(&[r, g, b, 255]);
        });
    }
    fn visit(
        &self,
        clip: Rect,
        origin: [i32; 2],
        mut write: impl FnMut(usize, usize, u32, [u8; 3]),
    ) {
        let [l, t, r, b] = clip.edges();
        for (i, &(start, color)) in self.colors.iter().enumerate() {
            let end = self
                .colors
                .get(i + 1)
                .map_or(self.samples.len(), |&(end, _)| end);
            for &(dx, dy, rgb) in &self.samples[start..end] {
                let x = origin[0] + dx;
                let y = origin[1] + dy;
                if !(l..r).contains(&x) || !(t..b).contains(&y) {
                    continue;
                }
                write(x as usize, y as usize, color, rgb);
            }
        }
    }
}

fn mix(dst: u32, color: u32, rgb: [u8; 3], opacity: u8) -> u32 {
    let opacity = u32::from(opacity);
    let mut out = 0;
    for (a, shift) in rgb.into_iter().zip([16, 8, 0]) {
        // Apply subpixel coverage to premultiplied color and alpha separately.
        let mask = u32::from(a);
        let a = (mask * opacity + 127) / 255;
        let premul = (((color >> shift) & 255) * opacity + 127) / 255;
        let src = (premul * mask + 127) / 255;
        let back = (((dst >> shift) & 255) * (255 - a) + 127) / 255;
        out |= (src + back) << shift;
    }
    out
}

impl Node {
    pub(super) fn lcd_offset(&self, scale: f32) -> [f32; 2] {
        // Resolve the inline start on the same 1/64 logical grid as intrinsic widths.
        let start = self.layout_bounds[0] + self.text_insets[0];
        // The layer already follows its snapped box. Only the logical fraction
        // within that box belongs to the glyph phase, independent of device DPI.
        let box_start = (self.layout_bounds[0] + 0.5).floor();
        let x = ((start * 64.).floor() / 64. - box_start) * scale
            - (self.text_insets[0] * scale).round();
        // Retain the vertical device-pixel phase until the combined baseline
        // is snapped. A cached layer must follow both axes when moved.
        let top = (self.layout_bounds[1] + 0.5).floor() * scale;
        let inset = self.text_insets[1] * scale;
        // A pixel-snapped overlay can have a different raster origin than
        // the window grid. Keep the glyph at its logical device coordinate.
        let mut offset = [x, top - top.round() + inset - inset.round()];
        if !self.transformed
            && let Some(local) = self.local
        {
            let [left, y, _, _] = local.edges();
            offset[0] +=
                (box_start * scale).round() + Self::shift_pixels(self.paint_shift) - left as f32;
            offset[1] += top.round() - y as f32;
        }
        offset
    }
}

#[cfg(test)]
#[test]
fn layer_reports_only_writes_inside_damage() {
    let mut layer = Layer {
        width: None,
        offset: [0.; 2],
        grayscale: false,
        opacity: 255,
        samples: vec![(-1, 0, [255; 3])],
        colors: vec![(0, 0)],
        rules: vec![],
    };
    let mut pixels = [0xffffff; 8];
    let clip = Rect::new(0, 0, 2, 2).unwrap();
    assert!(!layer.paint(&mut pixels, 4, clip, [3, 0]));
    assert_eq!(pixels, [0xffffff; 8]);
    assert!(layer.paint(&mut pixels, 4, clip, [2, 0]));
    assert_ne!(pixels[1], 0xffffff);
    layer.rules.push(([0, 0, 1, 1], [0, 0, 0, 255]));
    assert!(layer.paint(&mut pixels, 4, clip, [0, 1]));
    assert_eq!(pixels[4], 0);
}
