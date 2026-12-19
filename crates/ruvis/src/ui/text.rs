//! Parley layout and glyph placement shared by software and GLES.
use super::{TextAlign, TextStyle};
use parley::{FontContext, FontData, LayoutContext, StyleProperty};
use std::{collections::HashMap, prelude::rust_2021::*};
use swash::scale::{
    Render, ScaleContext, Source, StrikeWith,
    image::{Content, Image},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CacheKey {
    pub font_id: usize,
    pub glyph_id: u16,
    pub font_size_bits: u32,
    pub phase: u8,
}
pub(super) struct PhysicalGlyph {
    pub cache_key: CacheKey,
    pub x: i32,
    pub y: i32,
}
pub(super) struct Glyph {
    pub ink: Option<super::Ink>,
    pub start: usize,
    pub end: usize,
    pub font_id: usize,
    pub glyph_id: u16,
    size: f32,
    pub(super) x: f32,
    pub(super) y: f32,
}
impl Glyph {
    pub fn physical(&self, origin: (f32, f32)) -> PhysicalGlyph {
        let x = ((origin.0 + self.x) * 4. + 0.5).floor() as i32;
        PhysicalGlyph {
            x: x.div_euclid(4),
            y: (origin.1 + self.y).round() as i32,
            cache_key: CacheKey {
                font_id: self.font_id,
                glyph_id: self.glyph_id,
                font_size_bits: self.size.to_bits(),
                phase: x.rem_euclid(4) as u8,
            },
        }
    }
}
pub(super) struct Cluster {
    pub start: usize,
    pub end: usize,
    pub x: f32,
    pub w: f32,
    pub rtl: bool,
}
pub(super) struct Underline {
    pub ink: super::Ink,
    pub x: f32,
    pub end: f32,
    offset: f32,
    thickness: f32,
}
impl Underline {
    pub fn bounds(&self, origin: (f32, f32)) -> [i32; 4] {
        // Snap the baseline before resolving the underline inset.
        let top = origin.1.round() as i32 + (-self.offset).floor().max(1.) as i32;
        [
            (origin.0 + self.x).round() as i32,
            top,
            (origin.0 + self.end).round() as i32,
            top + self.thickness.round().max(1.) as i32,
        ]
    }
}
pub(super) struct Line {
    pub underlines: Vec<Underline>,
    pub max_ascent: f32,
    pub max_descent: f32,
    pub line_i: usize,
    pub line_top: f32,
    pub line_height: f32,
    pub line_w: f32,
    pub glyphs: Vec<Glyph>,
    pub clusters: Vec<Cluster>,
}
pub(super) struct Buffer {
    pub lines: Vec<Line>,
}
impl Buffer {
    pub fn layout_runs(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter()
    }
}
pub(super) struct Face {
    pub data: FontData,
    pub(super) coords: Vec<i16>,
    key: swash::CacheKey,
    offset: u32,
    #[cfg(windows)]
    pub path: Option<std::sync::Arc<std::path::Path>>,
}
impl Face {
    // Windows line metrics use OS/2 win extents unless the font opts into
    // typographic metrics. Preserve the shaper's values for variable faces.
    #[cfg(windows)]
    fn windows_extents(&self, size: f32) -> Option<(f32, f32)> {
        if !self.static_face() {
            return None;
        }
        let font = self.font();
        let os2 = font.table(u32::from_be_bytes(*b"OS/2"))?;
        let word = |i: usize| Some(u16::from_be_bytes(os2.get(i..i + 2)?.try_into().ok()?));
        if word(62)? & (1 << 7) != 0 {
            return None;
        }
        let (up, down) = (word(74)?, word(76)?);
        let em = font.metrics(&[]).units_per_em;
        if up == 0 || em == 0 {
            return None;
        }
        let unit = size / f32::from(em);
        Some((f32::from(up) * unit, f32::from(down) * unit))
    }

    pub fn monochrome(&self, size: f32) -> bool {
        cfg!(windows)
            && self
                .font()
                .alpha_strikes()
                .any(|strike| strike.bit_depth() == 1 && strike.ppem() == size.round() as u16)
    }
    pub fn font(&self) -> swash::FontRef<'_> {
        swash::FontRef {
            data: self.data.data.data(),
            offset: self.offset,
            key: self.key,
        }
    }
    #[cfg(windows)]
    pub fn static_face(&self) -> bool {
        self.coords.iter().all(|v| *v == 0)
    }
}
#[derive(Default)]
pub(super) struct FontSystem {
    pub context: FontContext,
    fallback: String,
    layout: LayoutContext<()>,
    pub faces: Vec<Face>,
    #[cfg(windows)]
    weights: HashMap<(parley::fontique::FamilyId, u16, bool), u16>,
}
impl FontSystem {
    pub fn new() -> Self {
        Self::default()
    }
    #[cfg(windows)]
    fn resolve_weight(&mut self, style: &TextStyle, weight: u16, italic: bool) -> u16 {
        for name in &style.families {
            let Some(family) = self.context.collection.family_by_name(name) else {
                continue;
            };
            return *self
                .weights
                .entry((family.id(), weight, italic))
                .or_insert_with(|| {
                    let fonts = family.fonts();
                    if fonts
                        .iter()
                        .any(|f| f.has_weight_axis() || f.weight().value() == f32::from(weight))
                    {
                        return weight;
                    }
                    ruvis_dwrite::Rasterizer::new()
                        .and_then(|r| r.matching_weight(name, weight, italic))
                        .filter(|w| fonts.iter().any(|f| f.weight().value() == f32::from(*w)))
                        .unwrap_or(weight)
                });
        }
        weight
    }
    #[cfg(windows)]
    fn path(
        &mut self,
        font: swash::FontRef<'_>,
        data: &FontData,
    ) -> Option<std::sync::Arc<std::path::Path>> {
        use parley::fontique::SourceKind;
        use swash::StringId;
        // Reuse a file-backed face only when Fontique selected this exact blob.
        for id in [StringId::Family, StringId::TypographicFamily] {
            let Some(name) = font.localized_strings().find_by_id(id, None) else {
                continue;
            };
            let Some(family) = self.context.collection.family_by_name(&name.to_string()) else {
                continue;
            };
            for f in family.fonts() {
                if f.index() == data.index
                    && let SourceKind::Path(path) = &f.source().kind
                    && f.load(Some(&mut self.context.source_cache))
                        .is_some_and(|blob| blob.id() == data.data.id())
                {
                    return Some(path.clone());
                }
            }
        }
        None
    }
    fn face(&mut self, data: &FontData, coords: &[i16]) -> Option<usize> {
        if let Some(i) = self.faces.iter().position(|f| {
            f.data.index == data.index && f.data.data.id() == data.data.id() && f.coords == coords
        }) {
            return Some(i);
        }
        let font = swash::FontRef::from_index(data.data.data(), data.index as usize)?;
        let i = self.faces.len();
        #[cfg(windows)]
        let path = self.path(font, data);
        self.faces.push(Face {
            key: font.key,
            offset: font.offset,
            data: data.clone(),
            coords: coords.to_vec(),
            #[cfg(windows)]
            path,
        });
        Some(i)
    }
    pub fn shape(
        &mut self,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Buffer {
        self.shape_runs(text, size, weight, style, width, &[], 1.)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn shape_runs(
        &mut self,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[super::TextRun],
        scale: f32,
    ) -> Buffer {
        #[cfg(windows)]
        let weight = self.resolve_weight(style, weight, false);
        #[cfg(windows)]
        let span_weights: Vec<_> = runs
            .iter()
            .map(|r| self.resolve_weight(style, r.weight, r.italic))
            .collect();
        let mut stack = style.families.join(", ");
        if !self.fallback.is_empty() {
            if !stack.is_empty() {
                stack.push_str(", ");
            }
            stack.push_str(&self.fallback);
        }
        if stack.is_empty() {
            #[cfg(windows)]
            stack.push_str(ruvis_dwrite::default_family());
            #[cfg(not(windows))]
            stack.push_str("sans-serif");
        }
        #[cfg(windows)]
        stack.push_str(
            ", Microsoft YaHei UI, Yu Gothic UI, Malgun Gothic, Segoe UI Emoji, Segoe UI Symbol",
        );
        let height = style
            .line_height
            .map_or(parley::LineHeight::NORMAL, parley::LineHeight::Absolute);
        let ends: Vec<_> = runs
            .iter()
            .scan(0, |end, r| {
                *end += r.text.len();
                Some(*end)
            })
            .collect();
        let mut base = 0;
        let mut top = 0.;
        let mut lines = Vec::new();
        for (line_i, part) in text.split('\n').enumerate() {
            let mut b = self
                .layout
                .ranged_builder(&mut self.context, part, 1., false);
            b.push_default(parley::FontFamily::from(stack.as_str()));
            b.push_default(StyleProperty::FontSize(size));
            b.push_default(StyleProperty::FontWeight(parley::FontWeight::new(
                weight as f32,
            )));
            b.push_default(StyleProperty::LineHeight(height));
            b.push_default(StyleProperty::OverflowWrap(parley::OverflowWrap::Anywhere));
            let first = ends.partition_point(|&end| end <= base);
            for (i, span) in runs.iter().enumerate().skip(first) {
                let start = if i == 0 {
                    0
                } else {
                    ends[i - 1].saturating_sub(base)
                };
                if start >= part.len() {
                    break;
                }
                let end = (ends[i] - base).min(part.len());
                if end <= start || !part.is_char_boundary(start) || !part.is_char_boundary(end) {
                    continue;
                }
                #[cfg(windows)]
                let span_weight = span_weights[i];
                #[cfg(not(windows))]
                let span_weight = span.weight;
                b.push(StyleProperty::FontSize(span.size), start..end);
                b.push(
                    StyleProperty::FontWeight(parley::FontWeight::new(span_weight as f32)),
                    start..end,
                );
                if span.italic {
                    b.push(
                        StyleProperty::FontStyle(parley::FontStyle::Italic),
                        start..end,
                    );
                }
            }
            let mut layout = b.build(part);
            layout.break_all_lines(width.filter(|_| style.wrap));
            for line in layout.lines() {
                let m = line.metrics();
                let advance = if style.wrap {
                    m.advance - m.hanging_advance
                } else {
                    m.advance
                };
                // Align the line on the intrinsic layout grid before positioning
                // individual glyphs. Preserve fractional advances within the line.
                let unit = scale / 64.;
                let quantize = |v: f32| (v / unit).ceil() * unit;
                let aligned = quantize(advance);
                let spare = width.map_or(0., |w| w - aligned);
                let mut x = match style.align {
                    TextAlign::Left => 0.,
                    TextAlign::Center => (spare * 0.5 / unit).floor() * unit,
                    TextAlign::Right => spare,
                };
                let mut out = Line {
                    line_i,
                    line_top: top,
                    underlines: Vec::new(),
                    line_height: style
                        .line_height
                        .unwrap_or_else(|| (m.line_height / scale).round().max(1.) * scale),
                    line_w: advance,
                    max_ascent: 0.,
                    max_descent: 0.,
                    glyphs: Vec::new(),
                    clusters: Vec::new(),
                };
                // Inline fragment widths use the same logical grid as other
                // intrinsic widths. Keep glyph advances unrounded inside each
                // fragment and restart the grid on each physical line.
                let mut previous = None;
                let mut fragment = x;
                let mut delta = 0.;
                let mut leading = 0_f32;
                for run in line.runs() {
                    let metrics = run.font_metrics();
                    leading = leading.max(metrics.leading);
                    let coords: Vec<_> = run
                        .normalized_coords()
                        .iter()
                        .map(|c| c.to_bits())
                        .collect();
                    let Some(font_id) = self.face(run.font(), &coords) else {
                        continue;
                    };
                    let extents = (metrics.ascent, metrics.descent);
                    #[cfg(windows)]
                    let extents = self.faces[font_id]
                        .windows_extents(run.font_size())
                        .unwrap_or(extents);
                    out.max_ascent = out.max_ascent.max(extents.0);
                    out.max_descent = out.max_descent.max(extents.1);
                    // Monochrome runs use integer advances for caret stops
                    // and glyph origins, including Latin glyphs in CJK fonts.
                    let mono = self.faces[font_id].monochrome(run.font_size());
                    let mut gx = x;
                    for cluster in run.visual_clusters() {
                        let range = cluster.text_range();
                        let mut w = cluster.advance();
                        if mono {
                            let snapped = cluster.glyphs().map(|g| g.advance.round()).sum::<f32>();
                            out.line_w += snapped - w;
                            w = snapped;
                        }
                        let index = ends.partition_point(|&end| end <= base + range.start);
                        let span = runs.get(index);
                        if span.is_some() && previous != Some(index) {
                            let width = x - fragment;
                            let extra = quantize(width) - width;
                            if let Some(rule) = out.underlines.last_mut()
                                && rule.end == x
                            {
                                rule.end += extra;
                            }
                            delta += extra;
                            x += extra;
                            gx += extra;
                            fragment = x;
                            previous = Some(index);
                        }
                        if let Some(span) = span.filter(|r| r.underline) {
                            if let Some(rule) = out.underlines.last_mut()
                                && rule.ink == span.ink
                                && rule.end == x
                                && rule.offset == metrics.underline_offset
                                && rule.thickness == metrics.underline_size
                            {
                                rule.end = x + w;
                            } else {
                                out.underlines.push(Underline {
                                    ink: span.ink,
                                    x,
                                    end: x + w,
                                    offset: metrics.underline_offset,
                                    thickness: metrics.underline_size,
                                });
                            }
                        }
                        out.clusters.push(Cluster {
                            start: range.start,
                            end: range.end,
                            x,
                            w,
                            rtl: cluster.is_rtl(),
                        });
                        for g in cluster.glyphs() {
                            out.glyphs.push(Glyph {
                                ink: span.map(|r| r.ink),
                                font_id,
                                glyph_id: g.id as u16,
                                size: run.font_size(),
                                x: gx + g.x,
                                y: g.y,
                                start: range.start,
                                end: range.end,
                            });
                            gx += if mono { g.advance.round() } else { g.advance };
                        }
                        x += w;
                    }
                }
                if previous.is_some() {
                    let extra = quantize(x - fragment) - (x - fragment);
                    if let Some(rule) = out.underlines.last_mut()
                        && rule.end == x
                    {
                        rule.end += extra;
                    }
                    out.line_w += delta + extra;
                }
                if style.line_height.is_none() && out.max_ascent > 0. {
                    // Use the same logical pixel grid as aligned_runs. Rounding the
                    // total instead shifts some baselines by a pixel per line.
                    let snap = |v: f32| (v / scale).round();
                    out.line_height =
                        (snap(out.max_ascent) + snap(out.max_descent) + snap(leading)).max(1.)
                            * scale;
                }
                top += out.line_height;
                lines.push(out);
            }
            base += part.len() + 1;
        }
        Buffer { lines }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Color([u8; 4]);
impl Color {
    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }
    pub fn r(self) -> u8 {
        self.0[0]
    }
    pub fn g(self) -> u8 {
        self.0[1]
    }
    pub fn b(self) -> u8 {
        self.0[2]
    }
    pub fn a(self) -> u8 {
        self.0[3]
    }
}
#[derive(Default)]
pub(super) struct GlyphCache {
    ctx: ScaleContext,
    pub image_cache: HashMap<CacheKey, Option<Image>>,
}
impl GlyphCache {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get_image(&mut self, system: &FontSystem, key: CacheKey) -> Option<&Image> {
        self.image_cache
            .entry(key)
            .or_insert_with(|| {
                let face = system.faces.get(key.font_id)?;
                let mut scaler = self
                    .ctx
                    .builder(face.font())
                    .size(f32::from_bits(key.font_size_bits))
                    .hint(true)
                    .normalized_coords(&face.coords)
                    .build();
                Render::new(&[
                    Source::ColorOutline(0),
                    Source::ColorBitmap(StrikeWith::BestFit),
                    Source::Outline,
                ])
                .format(swash::zeno::Format::Alpha)
                .offset(swash::zeno::Vector::new(key.phase as f32 * 0.25, 0.))
                .render(&mut scaler, key.glyph_id)
            })
            .as_ref()
    }
    pub fn with_pixels(
        &mut self,
        system: &FontSystem,
        key: CacheKey,
        color: Color,
        mut paint: impl FnMut(i32, i32, Color),
    ) {
        let Some(img) = self.get_image(system, key) else {
            return;
        };
        let p = img.placement;
        let stride = p.width as usize;
        if stride == 0 {
            return;
        }
        let channels = if img.content == Content::Mask { 1 } else { 4 };
        for (i, px) in img.data.chunks_exact(channels).enumerate() {
            let c = if channels == 1 {
                Color::rgba(color.r(), color.g(), color.b(), px[0])
            } else {
                Color::rgba(px[0], px[1], px[2], px[3])
            };
            if c.a() != 0 {
                let a = ((u16::from(c.a()) * u16::from(color.a()) + 127) / 255) as u8;
                paint(
                    p.left + (i % stride) as i32,
                    (i / stride) as i32 - p.top,
                    Color::rgba(c.r(), c.g(), c.b(), a),
                );
            }
        }
    }
}

impl FontSystem {
    pub(super) fn register(&mut self, family: &str, bytes: Vec<u8>) -> Result<(), super::Error> {
        if family.trim().is_empty()
            || self
                .context
                .collection
                .register_fonts(
                    parley::fontique::Blob::new(std::sync::Arc::new(bytes)),
                    None,
                )
                .is_empty()
        {
            return Err(super::Error::Invalid);
        }
        if !self.fallback.is_empty() {
            self.fallback.push_str(", ");
        }
        self.fallback.push_str(family);
        Ok(())
    }
}

/// Append a font-space contour, flipping Y only for top-down destinations.
pub(super) fn append_outline(
    path: &mut resvg::tiny_skia::PathBuilder,
    outline: &swash::scale::outline::Outline,
    [u, v]: [f32; 2],
    vertical_scale: f32,
) {
    use swash::zeno::{Command, PathData};
    for command in outline.path().commands() {
        match command {
            Command::MoveTo(p) => path.move_to(u + p.x, v + vertical_scale * p.y),
            Command::LineTo(p) => path.line_to(u + p.x, v + vertical_scale * p.y),
            Command::QuadTo(a, b) => path.quad_to(
                u + a.x,
                v + vertical_scale * a.y,
                u + b.x,
                v + vertical_scale * b.y,
            ),
            Command::CurveTo(a, b, c) => path.cubic_to(
                u + a.x,
                v + vertical_scale * a.y,
                u + b.x,
                v + vertical_scale * b.y,
                u + c.x,
                v + vertical_scale * c.y,
            ),
            Command::Close => path.close(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_uses_logical_line_width_before_glyph_phase_selection() {
        let mut fonts = FontSystem::new();
        for scale in [1., 1.25, 2.] {
            for align in [TextAlign::Center, TextAlign::Right] {
                let style = TextStyle {
                    align,
                    ..Default::default()
                };
                let buffer = fonts.shape_runs(
                    "Alpha",
                    14. * scale,
                    400,
                    &style,
                    Some(240. * scale),
                    &[],
                    scale,
                );
                let line = &buffer.lines[0];
                let width = (line.line_w * 64. / scale).ceil();
                let free = 240. * 64. - width;
                let expected = match align {
                    TextAlign::Center => (free / 2.).floor(),
                    _ => free,
                };
                assert_eq!(line.clusters[0].x, expected * scale / 64.);
            }
        }
    }

    #[test]
    fn hard_breaks_keep_empty_lines_and_valid_cluster_offsets() {
        let mut fonts = FontSystem::new();
        let text = "e\u{301}\n\n\u{645}\u{631}\u{62d}\u{628}\u{627}\n";
        let buffer = fonts.shape(text, 16., 400, &TextStyle::default(), None);
        assert_eq!(buffer.lines.len(), 4);
        for (i, (line, part)) in buffer.lines.iter().zip(text.split('\n')).enumerate() {
            assert_eq!(line.line_i, i);
            assert_eq!(line.line_w == 0., part.is_empty());
            for c in &line.clusters {
                assert!(part.get(c.start..c.end).is_some());
                assert_eq!(c.rtl, i == 2);
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn missing_weight_follows_the_system_family_for_plain_and_inline_text() {
        let mut fonts = FontSystem::new();
        for (family, expected) in [("Segoe UI", 600), ("Arial", 400)] {
            let style = TextStyle {
                families: std::vec![family.into()],
                ..Default::default()
            };
            let span = super::super::TextRun {
                text: "medium".into(),
                weight: 500,
                size: 14.,
                ink: super::super::Ink::Rgb(0),
                italic: false,
                underline: false,
            };
            let exact = fonts.shape("medium", 14., expected, &style, None);
            let plain = fonts.shape("medium", 14., 500, &style, None);
            let inline = fonts.shape_runs("medium", 14., 400, &style, None, &[span], 1.);
            let ids = |b: &Buffer| {
                b.lines[0]
                    .glyphs
                    .iter()
                    .map(|g| g.font_id)
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(&plain).len(), 6);
            assert_eq!(ids(&plain), ids(&exact));
            assert_eq!(ids(&inline), ids(&exact));
            if family == "Segoe UI" {
                let regular = fonts.shape("medium", 14., 400, &style, None);
                assert_ne!(ids(&plain), ids(&regular));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn mixed_scripts_resolve_fallback_faces() {
        let mut fonts = FontSystem::new();
        for name in ["Segoe UI", "Microsoft YaHei UI"] {
            if fonts.context.collection.family_by_name(name).is_none() {
                return;
            }
        }
        let style = TextStyle {
            families: std::vec!["Segoe UI".into()],
            ..Default::default()
        };
        let buffer = fonts.shape("Settings \u{8bbe}\u{7f6e}", 14., 400, &style, None);
        let glyphs = &buffer.lines[0].glyphs;
        assert!(glyphs.iter().all(|g| g.glyph_id != 0));
        assert!(glyphs.iter().any(|g| g.font_id != glyphs[0].font_id));
    }
}

#[cfg(target_arch = "wasm32")]
impl super::Scene {
    /// Register browser-supplied font bytes before the first layout.
    pub fn register_web_font(&mut self, family: &str, bytes: Vec<u8>) -> Result<(), super::Error> {
        self.fonts
            .system
            .get_or_insert_with(FontSystem::new)
            .register(family, bytes)
    }
}
