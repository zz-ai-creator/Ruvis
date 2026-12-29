//! Parley layout and glyph placement shared by software and GLES.
pub(super) mod design;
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
#[derive(Clone)]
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
/// Device-space phase used for horizontal glyph strikes.
pub(super) fn strike_x(x: f32) -> f32 {
    (x * 4. + 0.5).floor() * 0.25
}
// Convert the fractional quarter phase without a potentially large
// device offset. A sixth of a pixel is not exactly representable in f32.
pub(super) fn fill_phase(quarter: u8) -> f32 {
    (quarter as f32 * 1.5).round() / 6.
}
impl Glyph {
    pub fn physical(&self, origin: (f32, f32)) -> PhysicalGlyph {
        let x = (strike_x(origin.0 + self.x) * 4.) as i32;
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
#[derive(Clone)]
pub(super) struct Cluster {
    pub start: usize,
    pub end: usize,
    pub x: f32,
    pub w: f32,
    pub rtl: bool,
}
#[derive(Clone)]
pub(super) struct Underline {
    pub solid: bool,
    pub ink: super::Ink,
    pub x: f32,
    pub end: f32,
    offset: f32,
    explicit: bool,
    thickness: f32,
}
impl Underline {
    pub fn bounds(&self, origin: (f32, f32)) -> [i32; 4] {
        // Snap the baseline before resolving the underline inset.
        let top = (origin.1.round()
            + if self.explicit {
                self.offset.round()
            } else {
                (-self.offset).floor().max(1.)
            }) as i32;
        [
            (origin.0 + self.x).round() as i32,
            top,
            (origin.0 + self.end).round() as i32,
            top.saturating_add(self.thickness.round().max(1.) as i32),
        ]
    }
}
#[derive(Clone)]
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
impl Line {
    // Single-line web fields lay out each bidi fragment in 1/64 device
    // pixels. A font fallback within the same direction is not a new
    // fragment. Keep glyph advances intact and give the fractional tail
    // to the last cluster so selections and caret stops stay contiguous.
    pub(super) fn align_directional_runs(&mut self) {
        if !self
            .clusters
            .windows(2)
            .any(|pair| pair[0].rtl != pair[1].rtl)
        {
            return;
        }
        let mut edge = 0.;
        let mut glyphs = self.glyphs.iter_mut().peekable();
        for run in self.clusters.chunk_by_mut(|a, b| a.rtl == b.rtl) {
            let shift = edge - run[0].x;
            for cluster in &mut *run {
                cluster.x += shift;
                while let Some(glyph) = glyphs.next_if(|g| g.start == cluster.start) {
                    glyph.x += shift;
                }
            }
            let last = run.last_mut().unwrap();
            edge = ((last.x + last.w) * 64.).ceil() / 64.;
            last.w = edge - last.x;
        }
        self.line_w = edge;
    }
}
#[derive(Clone)]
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
    #[cfg(windows)]
    win_metrics: Option<[u16; 3]>,
}
impl Face {
    // Windows line metrics use OS/2 win extents unless the font opts into
    // typographic metrics. Preserve the shaper's values for variable faces.
    #[cfg(windows)]
    fn read_win_metrics(font: swash::FontRef<'_>) -> Option<[u16; 3]> {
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
        Some([up, down, em])
    }
    #[cfg(windows)]
    fn windows_extents(&self, size: f32) -> Option<(f32, f32)> {
        let [up, down, em] = self.win_metrics?;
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
    pub(super) optical_sizing: bool,
    layout: LayoutContext<()>,
    pub faces: Vec<Face>,
    #[cfg(windows)]
    coverage: HashMap<char, Option<String>>,
    #[cfg(windows)]
    weights: HashMap<(parley::fontique::FamilyId, u16, bool), u16>,
}
impl FontSystem {
    pub fn new() -> Self {
        let mut fonts = Self::default();
        fonts.configure_generics();
        fonts
    }

    #[cfg(feature = "window")]
    pub(super) fn from_seed(context: FontContext) -> Self {
        Self {
            context,
            fallback: String::new(),
            optical_sizing: false,
            layout: Default::default(),
            faces: Vec::new(),
            #[cfg(windows)]
            coverage: Default::default(),
            #[cfg(windows)]
            weights: Default::default(),
        }
    }
    fn configure_generics(&mut self) {
        use parley::GenericFamily as G;
        let collection = &mut self.context.collection;
        #[cfg(windows)]
        {
            let families = ruvis_dwrite::system_families();
            for (generic, names) in [
                (G::SystemUi, families.ui.as_slice()),
                (G::SansSerif, families.sans.as_slice()),
            ] {
                let mut ids: Vec<_> = names
                    .iter()
                    .filter_map(|name| collection.family_by_name(name).map(|f| f.id()))
                    .collect();
                if !ids.is_empty() {
                    for id in collection.generic_families(generic) {
                        if !ids.contains(&id) {
                            ids.push(id);
                        }
                    }
                    collection.set_generic_families(generic, ids.into_iter());
                }
            }
        }
        if collection.generic_families(G::UiSansSerif).next().is_none() {
            let ids: Vec<_> = collection.generic_families(G::SystemUi).collect();
            collection.set_generic_families(G::UiSansSerif, ids.into_iter());
        }
    }

    #[cfg(windows)]
    fn resolve_weight(&mut self, style: &TextStyle, weight: u16, italic: bool) -> u16 {
        for name in &style.families {
            let collection = &mut self.context.collection;
            let family = if let Some(generic) = parley::GenericFamily::parse(name.trim()) {
                let id = collection.generic_families(generic).next();
                id.and_then(|id| collection.family(id))
            } else {
                collection.family_by_name(name)
            };
            let Some(family) = family else {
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
                        .and_then(|r| r.matching_weight(family.name(), weight, italic))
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
    fn face(
        &mut self,
        data: &FontData,
        coords: impl Iterator<Item = i16> + Clone,
    ) -> Option<usize> {
        if let Some(i) = self.faces.iter().position(|f| {
            f.data.index == data.index
                && f.data.data.id() == data.data.id()
                && f.coords.iter().copied().eq(coords.clone())
        }) {
            return Some(i);
        }
        let font = swash::FontRef::from_index(data.data.data(), data.index as usize)?;
        let i = self.faces.len();
        #[cfg(windows)]
        let path = self.path(font, data);
        let coords: Vec<_> = coords.collect();
        self.faces.push(Face {
            key: font.key,
            offset: font.offset,
            data: data.clone(),
            #[cfg(windows)]
            win_metrics: if coords.iter().all(|&v| v == 0) {
                Face::read_win_metrics(font)
            } else {
                None
            },
            coords,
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
        self.shape_runs(None, text, size, weight, style, width, &[], 1.)
    }
    // Only search installed faces when the platform script fallback actually
    // produced .notdef. Resolve a batch in one pass, including negative hits.
    #[cfg(windows)]
    fn rescue_stack(&mut self, missing: &std::collections::BTreeSet<char>) -> Vec<String> {
        if self.coverage.len() + missing.len() > 4096 {
            self.coverage.clear();
        }
        let mut pending: Vec<_> = missing
            .iter()
            .copied()
            .filter(|ch| !self.coverage.contains_key(ch))
            .collect();
        if !pending.is_empty() {
            let fonts = &mut self.context.collection;
            let mut names: Vec<_> = fonts.family_names().map(String::from).collect();
            names.sort_unstable();
            for name in names {
                let Some(family) = fonts.family_by_name(&name) else {
                    continue;
                };
                let Some(face) = family.fonts().first() else {
                    continue;
                };
                let Some(data) = face.load(None) else {
                    continue;
                };
                let Some(map) = face.charmap_index().charmap(data.as_ref()) else {
                    continue;
                };
                pending.retain(|&ch| {
                    if map.map(ch).is_some_and(|id| id != 0) {
                        self.coverage.insert(ch, Some(name.clone()));
                        false
                    } else {
                        true
                    }
                });
                if pending.is_empty() {
                    break;
                }
            }
            self.coverage
                .extend(pending.into_iter().map(|ch| (ch, None)));
        }
        let mut names = Vec::new();
        for ch in missing {
            if let Some(Some(name)) = self.coverage.get(ch)
                && !names.contains(name)
            {
                names.push(name.clone());
            }
        }
        names
    }
    #[allow(clippy::too_many_arguments)]
    pub fn shape_runs(
        &mut self,
        typography: Option<&super::Shaping>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[super::TextRun],
        scale: f32,
    ) -> Buffer {
        self.shape_content(
            typography,
            text,
            size,
            weight,
            style,
            width,
            Some(runs),
            scale,
        )
    }
    // None denotes one anonymous directional span, without allocating a
    // TextRun or overriding inherited ink and font properties.
    #[allow(clippy::too_many_arguments)]
    pub fn shape_content(
        &mut self,
        typography: Option<&super::Shaping>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: Option<&[super::TextRun]>,
        scale: f32,
    ) -> Buffer {
        let mut missing = std::collections::BTreeSet::new();
        let first = self.shape_stack(
            typography,
            text,
            size,
            weight,
            style,
            width,
            runs,
            scale,
            &[],
            &mut missing,
        );
        #[cfg(windows)]
        if !missing.is_empty() {
            let extra = self.rescue_stack(&missing);
            if !extra.is_empty() {
                return self.shape_stack(
                    typography,
                    text,
                    size,
                    weight,
                    style,
                    width,
                    runs,
                    scale,
                    &extra,
                    &mut missing,
                );
            }
        }
        first
    }
    #[allow(clippy::too_many_arguments)]
    fn shape_stack(
        &mut self,
        typography: Option<&super::Shaping>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: Option<&[super::TextRun]>,
        scale: f32,
        extra: &[String],
        _missing: &mut std::collections::BTreeSet<char>,
    ) -> Buffer {
        let anonymous = runs.is_none();
        let runs = runs.unwrap_or_default();
        #[cfg(windows)]
        let weight = self.resolve_weight(style, weight, false);
        let spans = typography.map_or(&[][..], |t| t.spans.as_slice());
        let families: Vec<_> = spans.iter().map(|s| s.families.join(", ")).collect();
        #[cfg(windows)]
        let span_weights: Vec<_> = runs
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if let Some(s) = spans.get(i).filter(|s| !s.families.is_empty()) {
                    self.resolve_weight(
                        &TextStyle {
                            families: s.families.clone(),
                            ..style.clone()
                        },
                        r.weight,
                        r.italic,
                    )
                } else {
                    self.resolve_weight(style, r.weight, r.italic)
                }
            })
            .collect();
        let tab = typography
            .and_then(|v| v.tab)
            .filter(|_| text.contains('\t'))
            .map(|v| match v {
                super::TabSize::Length(px) => px * scale,
                super::TabSize::Spaces(count) => {
                    let mut plain = style.clone();
                    plain.wrap = false;
                    self.shape_runs(typography, " ", size, weight, &plain, None, &[], scale)
                        .lines[0]
                        .line_w
                        * count
                }
            });
        let underline = typography.and_then(|v| v.underline).map(|v| v * scale);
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
        stack.push_str(", system-ui, sans-serif, emoji");
        for name in extra {
            stack.push_str(", ");
            stack.push_str(name);
        }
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
            use parley::setting::{FontFeature, FontVariation, Tag};
            let mut axes = Vec::new();
            if let Some(t) = typography {
                b.set_base_direction(match t.direction {
                    Some(taffy::Direction::Ltr) => parley::BaseDirection::Ltr,
                    Some(taffy::Direction::Rtl) => parley::BaseDirection::Rtl,
                    None => parley::BaseDirection::Auto,
                });
                b.push_default(StyleProperty::Locale(t.language));
                let p = t.paragraph.unwrap_or_default();
                b.push_default(StyleProperty::WordSpacing(p.word_spacing * scale));
                b.push_default(StyleProperty::WordBreak(p.word_break));

                b.push_default(StyleProperty::LineBreak(p.line_break));
                b.push_default(StyleProperty::LetterSpacing(t.letter_spacing * scale));
                if !t.features.is_empty() {
                    let features = t
                        .features
                        .iter()
                        .map(|(tag, v)| FontFeature::new(Tag::new(tag), *v))
                        .collect::<Vec<_>>();
                    b.push_default(StyleProperty::FontFeatures(parley::FontFeatures::List(
                        features.into(),
                    )));
                }
                axes.extend(
                    t.variations
                        .iter()
                        .map(|(tag, v)| FontVariation::new(Tag::new(tag), *v)),
                );
            }
            if self.optical_sizing && !axes.iter().any(|v| v.tag == Tag::new(b"opsz")) {
                axes.push(FontVariation::new(Tag::new(b"opsz"), size));
            }
            if !axes.is_empty() {
                b.push_default(StyleProperty::FontVariations(parley::FontVariations::List(
                    axes.into(),
                )));
            }
            b.push_default(StyleProperty::FontWeight(parley::FontWeight::new(
                weight as f32,
            )));
            b.push_default(StyleProperty::LineHeight(height));
            b.push_default(StyleProperty::OverflowWrap(
                typography
                    .and_then(|t| t.paragraph)
                    .map_or(parley::OverflowWrap::Anywhere, |p| p.overflow_wrap),
            ));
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
                if let Some(stack) = families.get(i).filter(|v| !v.is_empty()) {
                    b.push(
                        StyleProperty::FontFamily(parley::FontFamily::from(stack.as_str())),
                        start..end,
                    );
                }
                if let Some(v) = typography.and_then(|s| s.breaks.get(i)) {
                    if let Some(tag) = &v.language {
                        b.push(
                            StyleProperty::Locale(parley::style::Language::parse(tag).ok()),
                            start..end,
                        );
                    }
                    if let Some(p) = v.paragraph {
                        b.push(
                            StyleProperty::WordSpacing(p.word_spacing * scale),
                            start..end,
                        );
                        b.push(StyleProperty::WordBreak(p.word_break), start..end);
                        b.push(StyleProperty::LineBreak(p.line_break), start..end);
                        b.push(StyleProperty::OverflowWrap(p.overflow_wrap), start..end);
                    }
                }
                if let Some(t) = typography.and_then(|s| s.per_run.get(i)) {
                    b.push(
                        StyleProperty::LetterSpacing(t.letter_spacing * scale),
                        start..end,
                    );
                    let features = t
                        .features
                        .iter()
                        .map(|(tag, v)| FontFeature::new(Tag::new(tag), *v))
                        .collect::<Vec<_>>();
                    b.push(
                        StyleProperty::FontFeatures(parley::FontFeatures::List(features.into())),
                        start..end,
                    );
                    let mut vars = t
                        .variations
                        .iter()
                        .map(|(tag, v)| FontVariation::new(Tag::new(tag), *v))
                        .collect::<Vec<_>>();
                    if self.optical_sizing && !vars.iter().any(|v| v.tag == Tag::new(b"opsz")) {
                        vars.push(FontVariation::new(Tag::new(b"opsz"), span.size));
                    }
                    b.push(
                        StyleProperty::FontVariations(parley::FontVariations::List(vars.into())),
                        start..end,
                    );
                }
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
                let content_start = x;
                // In an RTL paragraph the hanging whitespace is visually first.
                // Its advance is excluded from alignment but still visited below.
                if style.wrap
                    && layout.is_rtl()
                    && line.break_reason() == parley::layout::BreakReason::Regular
                {
                    x -= m.hanging_advance;
                }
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
                let mut discretionary = false;
                let start_x = x;
                let mut previous = None;
                let mut fragment = x;
                // A soft break can leave whitespace in the cluster stream,
                // outside the aligned line. Only round the visible part of
                // each span, including when whitespace has a style of its own.
                let adjustment = |start: f32, end: f32, delta: f32| {
                    let width = if style.wrap && m.hanging_advance > 0. {
                        let content_end = content_start + advance + delta;
                        (end.min(content_end) - start.max(content_start)).max(0.)
                    } else {
                        end - start
                    };
                    quantize(width) - width
                };
                let mut delta = 0.;
                let mut leading = 0_f32;
                for run in line.runs() {
                    let metrics = run.font_metrics();
                    leading = leading.max(metrics.leading);
                    let coords = run.normalized_coords().iter().map(|c| c.to_bits());
                    let Some(font_id) = self.face(run.font(), coords) else {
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
                        // Keep the source cluster, even when its glyph is suppressed.
                        let soft = part.get(range.clone()) == Some("\u{ad}");
                        let hyphen = if soft {
                            let prev = w;
                            w = 0.;
                            let mut glyph = None;
                            if range.end == line.text_range().end && range.end < part.len() {
                                let face = &self.faces[font_id];
                                let font = face.font();
                                let map = font.charmap();
                                let mut id = map.map('\u{2010}');
                                if id == 0 {
                                    id = map.map('-');
                                }
                                if id != 0 {
                                    w = font
                                        .glyph_metrics(&face.coords)
                                        .scale(run.font_size())
                                        .advance_width(id);
                                    if mono {
                                        w = w.round();
                                    }
                                    glyph = Some(id);
                                }
                            }
                            out.line_w += w - prev;
                            discretionary = true;
                            glyph
                        } else {
                            None
                        };
                        let is_tab =
                            tab.is_some() && part.as_bytes().get(range.start) == Some(&b'\t');
                        if is_tab {
                            let step = tab.unwrap_or_default();
                            let advance = if step > 0. {
                                let mut gap = step - (x - start_x).rem_euclid(step);
                                if gap < size / 2. {
                                    gap += step;
                                }
                                gap
                            } else {
                                0.
                            };
                            out.line_w += advance - w;
                            w = advance;
                        }
                        let index = ends.partition_point(|&end| end <= base + range.start);
                        let span = runs.get(index);
                        // Visual neighbours can both be LTR yet belong to
                        // different embeddings, e.g. digits in RTL text.
                        let rtl = cluster.is_rtl();
                        let segment = (index, rtl, if rtl { range.end } else { range.start });
                        if (anonymous || span.is_some()) && previous != Some(segment) {
                            let extra = adjustment(fragment, x, delta);
                            if let Some(rule) = out.underlines.last_mut()
                                && rule.end == x
                            {
                                rule.end += extra;
                            }
                            delta += extra;
                            x += extra;
                            gx += extra;
                            fragment = x;
                        }
                        if anonymous || span.is_some() {
                            previous =
                                Some((index, rtl, if rtl { range.start } else { range.end }));
                        }
                        if let (Some(span), Some(ext)) = (span, spans.get(index)) {
                            let mut band = |ink, offset, thickness| {
                                out.underlines.push(Underline {
                                    solid: true,
                                    ink,
                                    x,
                                    end: x + w,
                                    offset,
                                    explicit: true,
                                    thickness,
                                })
                            };
                            if let Some(bg) = ext.background {
                                band(bg, -metrics.ascent, metrics.ascent + metrics.descent);
                            }
                            if ext.overline {
                                band(span.ink, -metrics.ascent, metrics.underline_size);
                            }
                            if ext.strike {
                                band(
                                    span.ink,
                                    -metrics.strikethrough_offset,
                                    metrics.strikethrough_size,
                                );
                            }
                        }
                        if let Some(span) = span.filter(|r| r.underline) {
                            let ink = typography
                                .and_then(|v| v.underline_color)
                                .unwrap_or(span.ink);
                            if let Some(rule) = out.underlines.last_mut()
                                && !rule.solid
                                && rule.ink == ink
                                && rule.end == x
                                && rule.offset == underline.unwrap_or(metrics.underline_offset)
                                && rule.thickness == metrics.underline_size
                            {
                                rule.end = x + w;
                            } else {
                                out.underlines.push(Underline {
                                    solid: false,
                                    ink,
                                    x,
                                    end: x + w,
                                    offset: underline.unwrap_or(metrics.underline_offset),
                                    explicit: underline.is_some(),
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
                        if let Some(glyph_id) = hyphen {
                            out.glyphs.push(Glyph {
                                ink: span.map(|r| r.ink),
                                font_id,
                                glyph_id,
                                size: run.font_size(),
                                x,
                                y: 0.,
                                start: range.start,
                                end: range.end,
                            });
                        }
                        if is_tab || soft {
                            x += w;
                            gx = x;
                            continue;
                        }
                        for g in cluster.glyphs() {
                            #[cfg(windows)]
                            if g.id == 0 && extra.is_empty() {
                                _missing.extend(
                                    part[range.clone()].chars().filter(|ch| !ch.is_control()),
                                );
                            }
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
                    let extra = adjustment(fragment, x, delta);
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
                // Each inline fragment rounds independently. Align against their
                // final sum, not the once-rounded advance of the unsplit line.
                let fragments =
                    previous.is_some() && width.is_some() && style.align != TextAlign::Left;
                if (discretionary || tab.is_some() || fragments) && out.line_w != advance {
                    let diff = aligned - quantize(out.line_w);
                    let shift = match style.align {
                        TextAlign::Left => 0.,
                        TextAlign::Right => diff,
                        TextAlign::Center => {
                            ((spare + diff) * 0.5 / unit).floor() * unit - content_start
                        }
                    };
                    for c in &mut out.clusters {
                        c.x += shift;
                    }
                    for g in &mut out.glyphs {
                        g.x += shift;
                    }
                    for u in &mut out.underlines {
                        u.x += shift;
                        u.end += shift;
                    }
                }
                // Expand after coalescing runs and resolving alignment, so both
                // strokes share the same horizontal extent and skip ink separately.
                if typography.is_some_and(|v| v.underline_style == super::UnderlineStyle::Double) {
                    for i in 0..out.underlines.len() {
                        if !out.underlines[i].solid {
                            let mut line = out.underlines[i].clone();
                            line.offset = line.bounds((0., 0.))[1] as f32
                                + 2. * line.thickness.round().max(1.);
                            line.explicit = true;
                            out.underlines.push(line);
                        }
                    }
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
    #[cfg(feature = "text-input")]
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
    ctx: Option<ScaleContext>,
    pub(super) unhinted: bool,
    pub(super) stroke: Option<swash::zeno::Stroke<'static>>,
    pub image_cache: HashMap<CacheKey, Option<Image>>,
}

// Assemble only the ink bounds. Keep the strike cache independent of paint
// color so repeated labels and different brushes can reuse the same masks.
impl GlyphCache {
    pub(super) fn solid_run(
        &mut self,
        system: &FontSystem,
        line: &Line,
        origin: [f32; 2],
        rgba: [u8; 4],
    ) -> Option<(super::Pixmap, [f32; 2])> {
        if self.image_cache.len() >= 256 {
            // Keep hot strikes across a capacity rollover, bounded even for long lines.
            let hot: std::collections::HashSet<_> = line
                .glyphs
                .iter()
                .take(128)
                .map(|g| g.physical((origin[0], 0.)).cache_key)
                .collect();
            self.image_cache.retain(|key, _| hot.contains(key));
        }
        let mut glyphs = Vec::new();
        let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for g in &line.glyphs {
            let x = origin[0] + g.x;
            let y = origin[1] - g.y;
            if ![x, y].iter().all(|n| n.abs() < 32768.) || self.image_cache.len() >= 512 {
                return None;
            }
            let mut pos = g.physical((origin[0], 0.));
            pos.y = (y + 0.5).floor() as i32;
            let mask = self.get_image(system, pos.cache_key)?;
            if mask.content != Content::Mask {
                return None;
            }
            let p = mask.placement;
            if p.width == 0 || p.height == 0 {
                continue;
            }
            pos.x += p.left;
            pos.y -= p.top;
            l = l.min(pos.x);
            t = t.min(pos.y);
            r = r.max(pos.x + p.width as i32);
            b = b.max(pos.y + p.height as i32);
            glyphs.push(pos);
        }
        if glyphs.is_empty() || i64::from(r - l) * i64::from(b - t) > 262144 {
            return None;
        }
        let mut pixels = super::Pixmap::new((r - l) as u32, (b - t) as u32)?;
        let [red, green, blue, alpha] = rgba;
        let color = tiny_skia::ColorU8::from_rgba(red, green, blue, alpha).premultiply();
        let transfer = mask_transfer([red, green, blue]);
        for pos in glyphs {
            let mask = self.image_cache.get(&pos.cache_key)?.as_ref()?;
            for (row, src) in mask
                .data
                .chunks_exact(mask.placement.width as usize)
                .enumerate()
            {
                let i = ((pos.y - t) as usize + row) * (r - l) as usize + (pos.x - l) as usize;
                for (dst, &a) in pixels.pixels_mut()[i..].iter_mut().zip(src) {
                    if a != 0 {
                        *dst = super::paint::source_over_a8(*dst, color, transfer[a as usize]);
                    }
                }
            }
        }
        Some((pixels, [l as f32, t as f32]))
    }
}

// Skia uses three bits per component for the mask transfer functions.
fn canonical(channel: u8) -> u8 {
    let level = channel >> 5;
    (level << 5) | (level << 2) | (level >> 1)
}

pub(super) fn coverage_table(channel: u8) -> &'static [u8; 256] {
    use std::sync::OnceLock;
    static TABLES: [OnceLock<[u8; 256]>; 8] = [const { OnceLock::new() }; 8];
    TABLES[(channel >> 5) as usize].get_or_init(|| table(canonical(channel)))
}

// A8 strikes use luminance of the canonical paint, then select a gray table.
// Keep cached glyphs linear so the same strike works with any paint color.
pub(super) fn mask_transfer(rgb: [u8; 3]) -> &'static [u8; 256] {
    let [r, g, b] = rgb.map(|v| u32::from(canonical(v)));
    coverage_table(((54 * r + 183 * g + 19 * b) >> 8) as u8)
}

// The display transfer function acts on coverage, before compositing.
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
/// Append a font-space contour, flipping Y only for top-down destinations.
pub(super) fn append_outline(
    path: &mut tiny_skia::PathBuilder,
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

// Symmetric antialiasing on a six-by-five grid. Each RGB subpixel
// integrates one pixel of coverage, shifted horizontally by a third.
fn fill_strike(path: tiny_skia::Path, phase: u8) -> Option<Image> {
    use tiny_skia as sk;
    // The quarter-pixel origin is rounded on the sample grid before
    // translating the outline, independently of its edge coordinates.
    let origin = fill_phase(phase);
    let path = path.transform(sk::Transform::from_translate(origin, 0.))?;
    let rect = path.bounds().round_out()?;
    let left = rect.left().checked_sub(1)?;
    let width = rect.width().checked_add(2)?;
    let height = rect.height();
    if width.checked_mul(height)? > 262144 {
        return None;
    }
    let mut samples = sk::Mask::new(width * 6, height * 5)?;
    let transform = sk::Transform::from_row(
        6.,
        0.,
        0.,
        5.,
        -(left as f32) * 6.,
        -(rect.top() as f32) * 5.,
    );
    if super::coverage::scan_strike(&path, &mut samples, transform).is_none() {
        samples.fill_path(&path, sk::FillRule::Winding, false, transform);
    }
    let data = super::coverage::symmetric_a8(&samples);
    Some(Image {
        source: Source::Outline,
        content: Content::Mask,
        placement: swash::zeno::Placement {
            left,
            top: rect.top().checked_neg()?,
            width,
            height,
        },
        data,
    })
}

// Horizontal subpixel reconstruction for path-based glyph strikes.
// Four samples per device pixel, three adjacent pixels per filter window.
// Coefficients from Skia SkScalerContext.cpp (see LICENSE-Skia).
fn filtered_strike(
    path: tiny_skia::Path,
    phase: u8,
    stroke: swash::zeno::Stroke<'static>,
) -> Option<Image> {
    use swash::zeno::Join;
    use tiny_skia as sk;

    let style = sk::Stroke {
        width: stroke.width,
        miter_limit: stroke.miter_limit,
        line_join: match stroke.join {
            Join::Round => sk::LineJoin::Round,
            Join::Bevel => sk::LineJoin::Bevel,
            Join::Miter => sk::LineJoin::Miter,
        },
        ..Default::default()
    };
    let outline = path
        .stroke(&style, 1.)?
        .transform(sk::Transform::from_translate(phase as f32 / 4., 0.))?;
    let strike = super::coverage::Strike::new(&outline, [0, 0, 0, 255], true)?;
    let (data, [left, top], width, height) = strike.linear_mask();
    let placement = swash::zeno::Placement {
        left,
        top: top.checked_neg()?,
        width,
        height,
    };
    Some(Image {
        source: Source::Outline,
        content: Content::Mask,
        placement,
        data,
    })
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
                    .get_or_insert_with(ScaleContext::default)
                    .builder(face.font())
                    .size(f32::from_bits(key.font_size_bits))
                    .hint(!self.unhinted)
                    .normalized_coords(&face.coords)
                    .build();
                if self.unhinted
                    && !scaler.has_color_outlines()
                    && !scaler.has_color_bitmaps()
                    && let Some(path) = design::instance(
                        face.data.data.data(),
                        face.data.index,
                        key.glyph_id,
                        &face.coords,
                        f32::from_bits(key.font_size_bits),
                        self.stroke.is_none(),
                    )
                    .or_else(|| {
                        let outline = scaler.scale_outline(key.glyph_id)?;
                        let mut builder = tiny_skia::PathBuilder::new();
                        append_outline(&mut builder, &outline, [0., 0.], -1.);
                        builder.finish()
                    })
                    && let Some(mask) = (match self.stroke {
                        Some(stroke) => filtered_strike(path, key.phase, stroke),
                        None => fill_strike(path, key.phase),
                    })
                {
                    return Some(mask);
                }
                let mut render = Render::new(&[
                    Source::ColorOutline(0),
                    Source::ColorBitmap(StrikeWith::BestFit),
                    Source::Outline,
                ]);
                if let Some(stroke) = self.stroke {
                    render.style(stroke);
                }
                render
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
        y_clip: Option<std::ops::Range<i32>>,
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
        let rows = if let Some(clip) = y_clip {
            let row = |y: i32| y.saturating_add(p.top).clamp(0, p.height as i32) as usize;
            row(clip.start)..row(clip.end)
        } else {
            0..p.height as usize
        };
        if rows.is_empty() {
            return;
        }
        let start = rows.start * stride;
        for (offset, px) in img.data[start * channels..rows.end * stride * channels]
            .chunks_exact(channels)
            .enumerate()
        {
            let i = offset + start;
            let c = if channels == 1 {
                Color::rgba(color.r(), color.g(), color.b(), px[0])
            } else {
                Color::rgba(px[0], px[1], px[2], px[3])
            };
            if c.a() != 0 {
                let a = ((u16::from(c.a()) * u16::from(color.a()) + 127) / 255) as u8;
                if a == 0 {
                    continue;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "complex-scripts")]
    #[test]
    fn dictionary_word_boundaries_and_wrapping() {
        let mut fonts = FontSystem::new();
        for (text, expected) in [
            ("中文分词需要词典", &[0, 6, 12, 18][..]),
            ("日本語の文章こんにちは世界", &[0, 9, 12, 18, 33][..]),
        ] {
            let mut layout = fonts
                .layout
                .ranged_builder(&mut fonts.context, text, 1., false)
                .build(text);
            layout.break_all_lines(None);
            let mut starts = Vec::new();
            for line in layout.lines() {
                for run in line.runs() {
                    for cluster in run.clusters() {
                        if cluster.is_word_boundary() {
                            starts.push(cluster.text_range().start);
                        }
                    }
                }
            }
            assert_eq!(starts, expected, "{text}");
            let style = TextStyle {
                wrap: true,
                ..Default::default()
            };
            let paragraph = fonts.shape(text, 16., 400, &style, Some(64.));
            assert!(paragraph.lines.len() > 1);
            assert!(paragraph.lines.iter().all(|line| !line.glyphs.is_empty()));
        }
    }

    #[test]
    fn explicit_font_features_and_variable_axes() {
        let mut fonts = FontSystem::new();
        let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/settings/InterVariable.ttf");
        fonts
            .register("Inter Variable", std::fs::read(font).unwrap())
            .unwrap();
        let style = TextStyle {
            families: std::vec!["Inter Variable".into()],
            ..Default::default()
        };
        let mut measure = |features, variations| {
            let t = super::super::Typography {
                features,
                variations,
                ..Default::default()
            };
            let b = fonts.shape_runs(
                Some(&super::super::Shaping {
                    typography: t,
                    ..Default::default()
                }),
                "AVAV",
                32.,
                400,
                &style,
                None,
                &[],
                1.,
            );
            (b.lines[0].line_w, b.lines[0].glyphs[0].font_id)
        };
        let base = measure(std::vec![(*b"kern", 1)], Vec::new());
        let no_kern = measure(std::vec![(*b"kern", 0)], Vec::new());
        assert_ne!(base.0, no_kern.0);
        let bold = measure(Vec::new(), std::vec![(*b"wght", 850.)]);
        assert_ne!(base.1, bold.1);
        assert_ne!(base.0, bold.0);
        let run = super::super::TextRun {
            text: "AV".into(),
            size: 32.,
            weight: 400,
            italic: false,
            underline: false,
            ink: super::super::Ink::Rgb(0),
        };
        let mixed = fonts.shape_runs(
            Some(&super::super::Shaping {
                per_run: std::vec![
                    Default::default(),
                    super::super::Typography {
                        variations: std::vec![(*b"wght", 850.)],
                        ..Default::default()
                    }
                ],
                ..Default::default()
            }),
            "AVAV",
            32.,
            400,
            &style,
            None,
            &[run.clone(), run],
            1.,
        );
        assert_ne!(
            mixed.lines[0].glyphs[0].font_id,
            mixed.lines[0].glyphs[2].font_id
        );
        let normal = fonts.shape("HHHH", 16., 400, &style, None);
        let tracking = super::super::Typography {
            letter_spacing: 1.5,
            ..Default::default()
        };
        let spaced = fonts.shape_runs(
            Some(&super::super::Shaping {
                typography: tracking,
                ..Default::default()
            }),
            "HHHH",
            16.,
            400,
            &style,
            None,
            &[],
            1.,
        );
        for i in 0..4 {
            assert_eq!(
                spaced.lines[0].glyphs[i].x,
                normal.lines[0].glyphs[i].x + i as f32 * 1.5
            );
        }
    }

    #[test]
    fn strike_phase_transitions_match_device_grid() {
        let transitions: Vec<_> = (1..=32)
            .filter(|&i| strike_x(i as f32 / 32.) != strike_x((i - 1) as f32 / 32.))
            .collect();
        assert_eq!(transitions, [4, 12, 20, 28]);
        assert_eq!(strike_x(-0.125), 0.);
        assert_eq!(strike_x(-0.375), -0.25);
    }

    #[test]
    fn strike_transfer_uses_canonical_paint_luminance() {
        let black = mask_transfer([0; 3]);
        let white = mask_transfer([255; 3]);
        assert_eq!(
            [black[1], black[128], white[1], white[128]],
            [1, 119, 13, 188]
        );
        assert_eq!(mask_transfer([167, 84, 50]), coverage_table(93));
        for v in (0..=224).step_by(32) {
            let curve = coverage_table(v);
            assert_eq!((curve[0], curve[255]), (0, 255));
            assert!(curve.is_sorted());
        }
    }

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
                    None,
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
    fn soft_hyphen_only_at_taken_break() {
        let mut fonts = FontSystem::new();
        let text = "hello\u{ad}world";
        let style = TextStyle {
            wrap: true,
            ..Default::default()
        };
        let full = fonts.shape_runs(None, text, 16., 400, &style, None, &[], 1.);
        assert!(!full.lines[0].glyphs.iter().any(|g| g.start == 5));
        let w = full.lines[0].line_w * 0.7;
        let split = fonts.shape_runs(None, text, 16., 400, &style, Some(w), &[], 1.);
        assert!(
            split.lines[0]
                .glyphs
                .iter()
                .any(|g| g.start == 5 && g.end == 7)
        );
    }
    #[test]
    fn cjk_closing_marks_stay_with_preceding_cluster() {
        let mut fonts = FontSystem::new();
        let text = "\u{4e2d}\u{6587}\u{ff0c}\u{6392}\u{7248}\u{3002}";
        let style = TextStyle {
            wrap: true,
            ..Default::default()
        };
        let shape = super::super::Shaping {
            paragraph: Some(Default::default()),
            language: Some(parley::style::Language::parse("zh-Hans").unwrap()),
            ..Default::default()
        };
        let full = fonts.shape_runs(Some(&shape), text, 16., 400, &style, None, &[], 1.);
        let width = full.lines[0].line_w * 0.4;
        let b = fonts.shape_runs(Some(&shape), text, 16., 400, &style, Some(width), &[], 1.);
        assert!(b.lines.len() > 1);
        for line in &b.lines {
            let start = line.clusters.iter().map(|c| c.start).min().unwrap();
            assert!(!text[start..].starts_with(['\u{ff0c}', '\u{3002}']));
        }
    }
    #[test]
    fn soft_wrap_hangs_spaces_at_the_visual_end() {
        use taffy::Direction::{Ltr, Rtl};
        let mut fonts = FontSystem::new();
        for scale in [1., 1.25, 2.] {
            for direction in [Rtl, Ltr] {
                let shape = super::super::Shaping {
                    direction: Some(direction),
                    ..Default::default()
                };
                for align in [TextAlign::Right, TextAlign::Center, TextAlign::Left] {
                    let style = TextStyle {
                        align,
                        wrap: true,
                        ..Default::default()
                    };
                    for phrase in ["Find the shared project", "Make a copy for the"] {
                        let mut layout = |text: &str, width| {
                            fonts.shape_runs(
                                Some(&shape),
                                text,
                                14. * scale,
                                400,
                                &style,
                                width,
                                &[],
                                scale,
                            )
                        };
                        let width = layout(phrase, None).lines[0].line_w + scale;
                        let soft = layout(&format!("{phrase} folder"), Some(width));
                        let hard = layout(&format!("{phrase}\nfolder"), Some(width));
                        assert_eq!(soft.lines.len(), 2);
                        assert_eq!(hard.lines.len(), 2);
                        for (i, (a, b)) in soft.lines.iter().zip(&hard.lines).enumerate() {
                            let x = |l: &Line| {
                                l.clusters
                                    .iter()
                                    .find(|c| {
                                        c.start
                                            == if i == 0 || l.line_i == 1 {
                                                0
                                            } else {
                                                phrase.len() + 1
                                            }
                                    })
                                    .unwrap()
                                    .x
                            };
                            assert!(
                                (x(a) - x(b)).abs() < 0.02 * scale,
                                "{phrase} {direction:?} scale={scale} line={i} soft={} hard={}",
                                x(a),
                                x(b)
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn styled_soft_break_excludes_the_hanging_space_from_rounding() {
        use taffy::Direction::{Ltr, Rtl};
        let mut fonts = FontSystem::new();
        for scale in [1., 1.25, 2.] {
            for direction in [Ltr, Rtl] {
                let shape = super::super::Shaping {
                    direction: Some(direction),
                    ..Default::default()
                };
                for align in [TextAlign::Right, TextAlign::Left, TextAlign::Center] {
                    let style = TextStyle {
                        align,
                        wrap: true,
                        ..Default::default()
                    };
                    let mut layout = |parts: &[&str], width| {
                        let runs: Vec<_> = parts
                            .iter()
                            .map(|t| super::super::TextRun {
                                text: t.to_string(),
                                size: 14. * scale,
                                weight: 400,
                                italic: false,
                                underline: false,
                                ink: super::super::Ink::Rgb(0),
                            })
                            .collect();
                        fonts.shape_runs(
                            Some(&shape),
                            &parts.concat(),
                            14. * scale,
                            400,
                            &style,
                            width,
                            &runs,
                            scale,
                        )
                    };
                    let width = Some(layout(&["Open the file"], None).lines[0].line_w + scale);
                    let hard = layout(&["Open the file\nfolder"], width);
                    for soft in [
                        layout(&["Open the file folder"], width),
                        layout(&["Open the file", " ", "folder"], width),
                    ] {
                        assert_eq!(soft.lines.len(), 2);
                        let a = &soft.lines[0];
                        let b = &hard.lines[0];
                        assert!((a.line_w - b.line_w).abs() < 0.001);
                        for g in &b.glyphs {
                            let same = a.glyphs.iter().find(|v| v.start == g.start).unwrap();
                            assert!(
                                (g.x - same.x).abs() < 0.001,
                                "{direction:?} {align:?} {scale} {}",
                                g.start
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn visual_neighbours_from_different_embeddings_start_separate_fragments() {
        let mut fonts = FontSystem::new();
        let shape = super::super::Shaping {
            direction: Some(taffy::Direction::Ltr),
            ..Default::default()
        };
        for scale in [1., 2.] {
            let mut layout = |text: &str| {
                let span = super::super::TextRun {
                    text: text.into(),
                    size: 14. * scale,
                    weight: 400,
                    italic: false,
                    underline: false,
                    ink: super::super::Ink::Rgb(0),
                };
                fonts.shape_runs(
                    Some(&shape),
                    text,
                    14. * scale,
                    400,
                    &TextStyle::default(),
                    None,
                    &[span],
                    scale,
                )
            };
            let label = "PDF (גרסה 3)";
            let line = layout(label);
            let digit = line.lines[0]
                .clusters
                .iter()
                .find(|c| c.start == label.find('3').unwrap())
                .unwrap();
            assert!(!digit.rtl);
            assert_eq!(digit.x, layout("PDF (").lines[0].line_w);
        }
    }

    #[test]
    fn right_alignment_uses_final_fragment_widths() {
        let mut fonts = FontSystem::new();
        let shape = super::super::Shaping {
            direction: Some(taffy::Direction::Rtl),
            ..Default::default()
        };
        let runs = ["Sync", " Ready", "."].map(|text| super::super::TextRun {
            text: text.into(),
            size: 14.,
            weight: if text == "Sync" { 600 } else { 400 },
            ink: super::super::Ink::Rgb(0),
            italic: false,
            underline: false,
        });
        let style = TextStyle {
            align: TextAlign::Right,
            ..Default::default()
        };
        for scale in [1., 2.] {
            let layout = fonts.shape_runs(
                Some(&shape),
                "Sync Ready.",
                14.,
                400,
                &style,
                Some(200.),
                &runs,
                scale,
            );
            let line = &layout.lines[0];
            let start = line
                .clusters
                .iter()
                .map(|c| c.x)
                .fold(f32::INFINITY, f32::min);
            assert_eq!(
                start + (line.line_w * 64. / scale).ceil() * scale / 64.,
                200.
            );
        }
    }

    #[test]
    fn paragraph_direction_resolves_neutral_marks_without_rewriting_runs() {
        use taffy::Direction::{Ltr, Rtl};
        let mut fonts = FontSystem::new();
        for (text, dir, left) in [
            ("Ready.", Some(Rtl), true),
            ("Ready.", None, false),
            ("אבג.", Some(Ltr), false),
            ("אבג.", None, true),
        ] {
            let shape = super::super::Shaping {
                direction: dir,
                ..Default::default()
            };
            let mark = text.len() - 1;
            let runs = [&text[..mark], "."].map(|part| super::super::TextRun {
                text: part.into(),
                size: 16.,
                weight: if part == "." { 400 } else { 600 },
                ink: super::super::Ink::Rgb(0),
                italic: false,
                underline: false,
            });
            for spans in [&[][..], &runs[..]] {
                let layout = fonts.shape_runs(
                    Some(&shape),
                    text,
                    16.,
                    400,
                    &TextStyle::default(),
                    None,
                    spans,
                    1.,
                );
                let clusters = &layout.lines[0].clusters;
                let dot = clusters.iter().find(|c| c.start == mark).unwrap();
                assert_eq!(dot.rtl, left, "{text} {dir:?}");
                assert_eq!(dot.x == 0., left, "{text} {dir:?}");
            }
        }
        let shape = super::super::Shaping {
            direction: Some(Rtl),
            ..Default::default()
        };
        let style = TextStyle {
            wrap: true,
            ..Default::default()
        };
        let layout = fonts.shape_runs(
            Some(&shape),
            "Ready.\nAgain.\nOne two three.",
            16.,
            400,
            &style,
            Some(65.),
            &[],
            1.,
        );
        assert!(layout.lines.len() > 3);
        for line in [
            &layout.lines[0],
            &layout.lines[1],
            layout.lines.last().unwrap(),
        ] {
            assert!(line.clusters.iter().any(|c| c.rtl && c.x == 0.));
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
    fn system_stack_preserves_face_weight_and_explicit_priority() {
        let mut fonts = FontSystem::new();
        let prefs = ruvis_dwrite::system_families();
        let ui = prefs
            .ui
            .iter()
            .find(|name| fonts.context.collection.family_by_name(name).is_some())
            .expect("installed system UI family");
        for weight in [400, 600] {
            let mut measure = |names: &[&str]| {
                let style = TextStyle {
                    families: names.iter().map(|name| String::from(*name)).collect(),
                    ..Default::default()
                };
                let text = fonts.shape("Save changes", 14., weight, &style, None);
                let line = &text.lines[0];
                let id = line.glyphs[0].font_id;
                (id, line.line_w)
            };
            let expected = measure(&[ui]);
            assert_eq!(measure(&["system-ui"]), expected);
            assert_eq!(
                measure(&["ui-sans-serif", "system-ui", "sans-serif"]),
                expected
            );
            assert_eq!(measure(&["Arial", "system-ui"]), measure(&["Arial"]));
            if let Some(sans) = &prefs.sans {
                assert_eq!(measure(&["sans-serif"]), measure(&[sans]));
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
            let inline = fonts.shape_runs(None, "medium", 14., 400, &style, None, &[span], 1.);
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
    fn fallback_coverage_is_cached_by_scalar() {
        let mut fonts = FontSystem::new();
        let missing = ['A', '\u{10ffff}'].into_iter().collect();
        let names = fonts.rescue_stack(&missing);
        assert!(!names.is_empty());
        assert_eq!(fonts.rescue_stack(&missing), names);
        assert!(fonts.coverage[&'A'].is_some());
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
