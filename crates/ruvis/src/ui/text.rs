//! SkParagraph layout and glyph placement for all UI targets.
pub(super) mod breaks;
mod paragraph;
use super::{Shaping, TextAlign, TextRun, TextStyle};
use skia_safe::{self as sk, textlayout as tl};
#[cfg(windows)]
use std::collections::HashMap;
use std::prelude::rust_2021::*;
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
    #[cfg_attr(not(feature = "text-input"), allow(dead_code))]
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
    leading: f32,
    pub line_i: usize,
    pub line_top: f32,
    pub line_height: f32,
    pub line_w: f32,
    pub glyphs: Vec<Glyph>,
    pub clusters: Vec<Cluster>,
}
impl Line {
    fn snap_height(&mut self, scale: f32) {
        if self.max_ascent > 0. {
            let snap = |v: f32| (v / scale).round();
            self.line_height =
                (snap(self.max_ascent) + snap(self.max_descent) + snap(self.leading)).max(1.)
                    * scale;
        }
    }
    // Single-line web fields lay out each bidi fragment in layout units.
    // A font fallback within the same direction is not a new
    // fragment. Keep glyph advances intact and give the fractional tail
    // to the last cluster so selections and caret stops stay contiguous.
    pub(super) fn align_directional_runs(&mut self, grid: f32) {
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
            let unit = grid / 64.;
            edge = ((last.x + last.w) / unit).ceil() * unit;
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
    // The device grid is independent of animated font density. Keep original
    // metrics available so the cached document layout is never modified.
    pub(super) fn snap_heights(&mut self, scale: f32) {
        let mut top = 0.;
        for line in &mut self.lines {
            line.line_top = top;
            line.snap_height(scale);
            top += line.line_height;
        }
    }
    pub fn layout_runs(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter()
    }
}
// A typeface may be reused by SkParagraph with synthetic slant or bold.
// Those attributes must survive the handoff to TextBlob and path drawing.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct FontKey {
    id: u32,
    scale: u32,
    skew: u32,
    bold: bool,
}
impl FontKey {
    fn from_font(font: &sk::Font) -> Self {
        Self {
            id: font.typeface().unique_id(),
            scale: font.scale_x().to_bits(),
            skew: font.skew_x().to_bits(),
            bold: font.is_embolden(),
        }
    }
}
pub(super) struct Face {
    pub(super) key: FontKey,
    pub(super) typeface: sk::Typeface,
    #[cfg(windows)]
    win_metrics: Option<[u16; 3]>,
    strikes: Vec<u8>,
}
impl Face {
    #[cfg(windows)]
    fn read_win_metrics(font: &sk::Typeface) -> Option<[u16; 3]> {
        let os2 = font.copy_table_data(u32::from_be_bytes(*b"OS/2"))?;
        let word = |i: usize| Some(u16::from_be_bytes(os2.get(i..i + 2)?.try_into().ok()?));
        if word(62)? & (1 << 7) != 0 {
            return None;
        }
        let (up, down) = (word(74)?, word(76)?);
        let em = u16::try_from(font.units_per_em()?).ok()?;
        (up != 0 && em != 0).then_some([up, down, em])
    }
    #[cfg(windows)]
    fn windows_extents(&self, size: f32) -> Option<(f32, f32)> {
        let [up, down, em] = self.win_metrics?;
        let unit = size / f32::from(em);
        Some((f32::from(up) * unit, f32::from(down) * unit))
    }

    // Read only strike metadata. The Skia font owns all glyph data.
    fn new(typeface: sk::Typeface, key: FontKey) -> Self {
        let mut strikes = Vec::new();
        if cfg!(windows) {
            for tag in [*b"EBLC", *b"bloc"] {
                let Some(t) = typeface.copy_table_data(u32::from_be_bytes(tag)) else {
                    continue;
                };
                let Some(n) = t.get(4..8) else { continue };
                let count = u32::from_be_bytes(n.try_into().unwrap()) as usize;
                strikes.extend(
                    t[8..]
                        .as_chunks::<48>()
                        .0
                        .iter()
                        .take(count)
                        .filter(|r| r[46] == 1)
                        .map(|r| r[45]),
                );
            }
        }
        Self {
            #[cfg(windows)]
            win_metrics: Self::read_win_metrics(&typeface),
            typeface,
            strikes,
            key,
        }
    }
    pub(super) fn font(&self, size: f32) -> sk::Font {
        let mut font = sk::Font::from_typeface(self.typeface.clone(), size);
        font.set_scale_x(f32::from_bits(self.key.scale))
            .set_skew_x(f32::from_bits(self.key.skew))
            .set_embolden(self.key.bold);
        font
    }
    pub fn monochrome(&self, size: f32) -> bool {
        self.strikes.iter().any(|&v| f32::from(v) == size.round())
    }
}

#[cfg(windows)]
type WeightCache = HashMap<String, HashMap<(i32, bool), sk::FontStyle>>;

/// One decoded face. Clones share Skia's immutable font and its backing data.
/// Aliases and fallback order are local to each registering context.
#[derive(Clone)]
pub struct Typeface(sk::Typeface);

impl Typeface {
    /// Consume the font buffer and decode face zero without a byte snapshot.
    pub fn from_bytes(bytes: impl AsRef<[u8]> + Send + 'static) -> Result<Self, super::Error> {
        if bytes.as_ref().is_empty() {
            return Err(super::Error::Invalid);
        }
        super::prepare_text_data()?;
        system_manager()
            .new_from_data(sk::Data::new_with_owner(bytes), 0)
            .map(Self)
            .ok_or(super::Error::Invalid)
    }
}

pub(super) struct FontContext {
    manager: sk::FontMgr,
    collection: tl::FontCollection,
    registered: Vec<(String, sk::Typeface)>,
    #[cfg(windows)]
    ui_language: Option<&'static str>,
    #[cfg(windows)]
    weights: std::cell::RefCell<WeightCache>,
}
#[cfg(windows)]
const UI_FONT: &str = "Segoe UI";
#[cfg(target_os = "macos")]
const UI_FONT: &str = "Helvetica Neue";
#[cfg(not(any(windows, target_os = "macos")))]
const UI_FONT: &str = "sans-serif";
const SANS_FONT: &str = if cfg!(windows) { "Arial" } else { "sans-serif" };

pub(super) fn system_manager() -> sk::FontMgr {
    // DirectWrite gives the same system font a new SkTypeface identity with
    // each fresh manager. Skia's process-wide strikes keep those faces alive
    // after a scene closes. Share discovery on this UI thread only, keeping
    // the paragraph collection and any asset fonts private to each context.
    #[cfg(windows)]
    {
        std::thread_local! {
            static SYSTEM: sk::FontMgr = sk::FontMgr::new();
        }
        SYSTEM
            .try_with(Clone::clone)
            .unwrap_or_else(|_| sk::FontMgr::new())
    }
    #[cfg(not(windows))]
    sk::FontMgr::new()
}

impl FontContext {
    #[cfg(feature = "authoring")]
    pub(super) fn new() -> Self {
        Self::with_manager(system_manager())
    }
    fn with_manager(manager: sk::FontMgr) -> Self {
        let mut collection = tl::FontCollection::new();
        collection.set_default_font_manager(manager.clone(), Some(UI_FONT));
        Self {
            manager,
            collection,
            registered: Vec::new(),
            #[cfg(windows)]
            ui_language: ruvis_surface_win::ui_language(),
            #[cfg(windows)]
            weights: Default::default(),
        }
    }
    pub(super) fn collection(&self) -> tl::FontCollection {
        self.collection.clone()
    }
    pub(super) fn register(&mut self, family: &str, face: &Typeface) -> Result<(), super::Error> {
        let family = family.trim();
        if family.is_empty() || family.contains('\0') {
            return Err(super::Error::Invalid);
        }
        if self
            .registered
            .iter()
            .any(|(name, f)| name == family && f.unique_id() == face.0.unique_id())
        {
            return Ok(());
        }
        self.registered.push((family.into(), face.0.clone()));
        self.rebuild_provider();
        Ok(())
    }
    fn rebuild_provider(&mut self) {
        let mut provider = tl::TypefaceFontProvider::new();
        for (alias, face) in &self.registered {
            provider.register_typeface(face.clone(), Some(alias.as_str()));
        }
        self.collection
            .set_asset_font_manager(sk::FontMgr::from(provider));
        self.collection.clear_caches();
        #[cfg(windows)]
        self.weights.get_mut().clear();
    }
    // Match intermediate system weights once. Registered families are
    // resolved by SkParagraph's asset provider, including variable axes.
    #[cfg(windows)]
    fn resolved_style(&self, names: &[String], style: sk::FontStyle) -> sk::FontStyle {
        let key = (
            *style.weight(),
            style.slant() == sk::font_style::Slant::Italic,
        );
        if matches!(key.0, 400 | 700) {
            return style;
        }
        let mut cache = self.weights.borrow_mut();
        for name in names {
            if self
                .registered
                .iter()
                .any(|(family, _)| family.eq_ignore_ascii_case(name))
            {
                break;
            }
            if let Some(cached) = cache.get(name).and_then(|map| map.get(&key)) {
                return *cached;
            }
            let Some(face) = self.manager.match_family_style(name, style) else {
                continue;
            };
            let resolved =
                sk::FontStyle::new(face.font_style().weight(), style.width(), style.slant());
            if cache.len() >= 128 {
                cache.clear();
            }
            cache.entry(name.clone()).or_default().insert(key, resolved);
            return resolved;
        }
        style
    }
    #[cfg(all(test, windows))]
    pub(super) fn family_by_name(&self, name: &str) -> Option<sk::Typeface> {
        self.manager
            .match_family_style(name, sk::FontStyle::normal())
    }
    pub(super) fn families(&self, requested: &[String]) -> Vec<String> {
        let mut names = Vec::with_capacity(requested.len() + self.registered.len() + 3);
        for name in requested {
            let name = name.trim().trim_matches(['\'', '"']);
            if name.is_empty() || name.contains('\0') {
                continue;
            }
            let family = match name.to_ascii_lowercase().as_str() {
                "system-ui" | "ui-sans-serif" => UI_FONT,
                "sans-serif" => SANS_FONT,
                "serif" | "ui-serif" if cfg!(windows) => "Times New Roman",
                "monospace" | "ui-monospace" if cfg!(windows) => "Consolas",
                "emoji" if cfg!(windows) => "Segoe UI Emoji",
                _ => name,
            };
            names.push(family.into());
        }
        for family in self
            .registered
            .iter()
            .filter(|_| cfg!(target_arch = "wasm32"))
            .map(|(name, _)| name.as_str())
            .chain([UI_FONT, SANS_FONT])
        {
            if !names.iter().any(|n| n == family) {
                names.push(family.into());
            }
        }
        names
    }
}

pub(super) struct FontSystem {
    pub context: FontContext,
    pub(super) optical_sizing: bool,
    pub faces: Vec<Face>,
    #[cfg(windows)]
    coverage: HashMap<char, Option<String>>,
}
impl FontSystem {
    pub fn new() -> Self {
        Self::from_seed(system_manager())
    }
    pub(super) fn from_seed(manager: sk::FontMgr) -> Self {
        #[cfg(test)]
        super::prepare_text_data().expect("test requires the configured Skia ICU data");
        Self {
            context: FontContext::with_manager(manager),
            optical_sizing: false,
            faces: Vec::new(),
            #[cfg(windows)]
            coverage: Default::default(),
        }
    }
    fn face(&mut self, font: &sk::Font) -> usize {
        let key = FontKey::from_font(font);
        if let Some(i) = self.faces.iter().position(|f| f.key == key) {
            return i;
        }
        let i = self.faces.len();
        self.faces.push(Face::new(font.typeface(), key));
        i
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
        for &ch in missing {
            self.coverage.entry(ch).or_insert_with(|| {
                self.context
                    .manager
                    .match_family_style_character(UI_FONT, sk::FontStyle::normal(), &[], ch as i32)
                    .or_else(|| {
                        self.context
                            .manager
                            .match_family_style(UI_FONT, sk::FontStyle::normal())
                    })
                    .filter(|tf| tf.unichar_to_glyph(ch as i32) != 0)
                    .map(|tf| tf.family_name())
            });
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
        .0
    }
    // None denotes one anonymous directional span, without allocating a
    // TextRun or overriding inherited ink and font properties.
    // The optional cut is a source byte offset, used only during truncation.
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
    ) -> (Buffer, Option<usize>) {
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
    ) -> (Buffer, Option<usize>) {
        let anonymous = runs.is_none();
        let runs = runs.unwrap_or_default();
        let spans = typography.map_or(&[][..], |t| t.spans.as_slice());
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
        let mut names = self.context.families(&style.families);
        names.extend_from_slice(extra);
        // With explicit line-height the primary font contributes a zero-width
        // strut even on lines shaped entirely with fallback faces. Preserve the
        // unrounded extents so the caller can select the device or logical grid.
        let strut = (0., 0.);
        #[cfg(windows)]
        let strut = if style.line_height.is_some() && !text.is_ascii() {
            let font = paragraph::Styles {
                context: &self.context,
                names: &names,
                shape: typography,
                optical: self.optical_sizing,
                scale,
            }
            .strut_font(size, weight);
            font.and_then(|font| {
                let id = self.face(&font);
                self.faces[id].windows_extents(size)
            })
            .unwrap_or(strut)
        } else {
            strut
        };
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
        let mut ellipsis_end = None;
        for (line_i, part) in text.split('\n').enumerate() {
            let policy = typography.and_then(|s| s.paragraph).unwrap_or_default();
            let (prepared, map) = breaks::prepare_spans(
                part,
                policy,
                base,
                &ends,
                typography.map_or(&[][..], |t| t.breaks.as_slice()),
            );
            // An empty paragraph has no visitor runs. Use the font's space to
            // resolve its strut, but never expose the synthetic character.
            let shaped = if part.is_empty() {
                " "
            } else {
                prepared.as_ref()
            };
            let paragraph = |fonts: &Self, width, ellipsis| {
                paragraph::Styles {
                    context: &fonts.context,
                    names: &names,
                    shape: typography,
                    optical: fonts.optical_sizing,
                    scale,
                }
                .paragraph(
                    shaped, size, weight, base, &ends, runs, &map, width, ellipsis,
                )
            };
            let (mut layout, rtl) = paragraph(
                self,
                width.filter(|_| style.wrap && !part.is_empty()),
                false,
            );
            let graphemes = paragraph::Graphemes::new(shaped);
            for line in paragraph::rows(&mut layout, shaped, rtl, &graphemes) {
                let advance = if part.is_empty() {
                    0.
                } else {
                    line.width + if style.wrap { 0. } else { line.hanging }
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
                if style.wrap && rtl {
                    x -= line.hanging;
                }
                let mut out = Line {
                    line_i,
                    line_top: top,
                    underlines: Vec::new(),
                    line_height: style
                        .line_height
                        .unwrap_or_else(|| (line.height / scale).round().max(1.) * scale),
                    line_w: advance,
                    max_ascent: strut.0,
                    max_descent: strut.1,
                    leading: 0.,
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
                    let width = if style.wrap && line.hanging > 0. {
                        let content_end = content_start + advance + delta;
                        (end.min(content_end) - start.max(content_start)).max(0.)
                    } else {
                        end - start
                    };
                    quantize(width) - width
                };
                let mut delta = 0.;
                let mut leading = 0_f32;
                // Backgrounds and solid decorations are per cluster. Keep
                // them below the underline without splitting its continuous
                // fractional coverage at every cluster boundary.
                let mut bands = Vec::<Underline>::new();
                let finish_edge = |rules: &mut [Underline], x: f32, extra: f32| {
                    if extra == 0. {
                        return;
                    }
                    for rule in rules.iter_mut().rev().take_while(|r| r.end == x) {
                        rule.end += extra;
                    }
                };
                for run in line.runs {
                    let font = &run.font;
                    let metrics = font.metrics().1;
                    let underline_size = metrics.underline_thickness().unwrap_or(font.size() / 16.);
                    let underline_offset =
                        -metrics.underline_position().unwrap_or(font.size() / 8.);
                    leading = leading.max(metrics.leading);
                    let font_id = self.face(font);
                    let extents = (-metrics.ascent, metrics.descent);
                    #[cfg(windows)]
                    let extents = self.faces[font_id]
                        .windows_extents(font.size())
                        .unwrap_or(extents);
                    out.max_ascent = out.max_ascent.max(extents.0);
                    out.max_descent = out.max_descent.max(extents.1);
                    // Monochrome runs use integer advances for caret stops
                    // and glyph origins, including Latin glyphs in CJK fonts.
                    let mono = self.faces[font_id].monochrome(font.size());
                    for glyphs in run.glyphs.chunk_by(|a, b| a.index == b.index) {
                        let Some(cluster) = layout.get_glyph_cluster_at(glyphs[0].index) else {
                            continue;
                        };
                        let range = breaks::source_byte(&map, cluster.text_range.start)
                            ..breaks::source_byte(&map, graphemes.ceil(cluster.text_range.end));
                        if range.is_empty() || part.get(range.clone()).is_none() {
                            continue;
                        }
                        let mut w = cluster.bounds.width();
                        if mono {
                            let snapped = w.round();
                            out.line_w += snapped - w;
                            w = snapped;
                        }
                        // Keep the source cluster, even when its glyph is suppressed.
                        let soft = part.get(range.clone()) == Some("\u{ad}");
                        let hyphen = if soft {
                            let prev = w;
                            w = 0.;
                            let mut glyph = None;
                            if range.end == breaks::source_byte(&map, line.end)
                                && range.end < part.len()
                            {
                                let mut id = font.unichar_to_glyph('\u{2010}' as i32);
                                if id == 0 {
                                    id = font.unichar_to_glyph('-' as i32);
                                }
                                if id != 0 {
                                    font.get_widths(&[id], std::slice::from_mut(&mut w));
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
                        let rtl = cluster.position == tl::TextDirection::RTL;
                        let segment = (index, rtl, if rtl { range.end } else { range.start });
                        if (anonymous || span.is_some()) && previous != Some(segment) {
                            let extra = adjustment(fragment, x, delta);
                            finish_edge(&mut out.underlines, x, extra);
                            finish_edge(&mut bands, x, extra);
                            delta += extra;
                            x += extra;
                            fragment = x;
                        }
                        if anonymous || span.is_some() {
                            previous =
                                Some((index, rtl, if rtl { range.start } else { range.end }));
                        }
                        if let (Some(span), Some(ext)) = (span, spans.get(index)) {
                            let mut band = |ink, offset, thickness| {
                                bands.push(Underline {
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
                                band(bg, metrics.ascent, metrics.descent - metrics.ascent);
                            }
                            if ext.overline {
                                band(span.ink, metrics.ascent, underline_size);
                            }
                            if ext.strike {
                                band(
                                    span.ink,
                                    metrics.strikeout_position().unwrap_or(-font.size() / 3.),
                                    metrics.strikeout_thickness().unwrap_or(underline_size),
                                );
                            }
                        }
                        if let Some(span) = span.filter(|r| r.underline) {
                            let ink = typography
                                .and_then(|v| v.underline_color)
                                .unwrap_or(span.ink);
                            if let Some(rule) = out.underlines.last_mut()
                                && rule.ink == ink
                                && rule.end == x
                                && rule.offset == underline.unwrap_or(underline_offset)
                                && rule.thickness == underline_size
                            {
                                rule.end = x + w;
                            } else {
                                out.underlines.push(Underline {
                                    solid: false,
                                    ink,
                                    x,
                                    end: x + w,
                                    offset: underline.unwrap_or(underline_offset),
                                    explicit: underline.is_some(),
                                    thickness: underline_size,
                                });
                            }
                        }
                        out.clusters.push(Cluster {
                            start: range.start,
                            end: range.end,
                            x,
                            w,
                            rtl: cluster.position == tl::TextDirection::RTL,
                        });
                        if let Some(glyph_id) = hyphen {
                            out.glyphs.push(Glyph {
                                ink: span.map(|r| r.ink),
                                font_id,
                                glyph_id,
                                size: font.size(),
                                x,
                                y: 0.,
                                start: range.start,
                                end: range.end,
                            });
                        }
                        if is_tab || soft {
                            x += w;
                            continue;
                        }
                        for g in glyphs {
                            #[cfg(windows)]
                            if g.id == 0 && extra.is_empty() {
                                _missing.extend(
                                    part[range.clone()].chars().filter(|ch| !ch.is_control()),
                                );
                            }
                            out.glyphs.push(Glyph {
                                ink: span.map(|r| r.ink),
                                font_id,
                                glyph_id: g.id,
                                size: font.size(),
                                x: x + (g.x - cluster.bounds.left),
                                y: g.y,
                                start: range.start,
                                end: range.end,
                            });
                        }
                        x += w;
                    }
                }
                if previous.is_some() {
                    let extra = adjustment(fragment, x, delta);
                    finish_edge(&mut out.underlines, x, extra);
                    finish_edge(&mut bands, x, extra);
                    out.line_w += delta + extra;
                }
                if !bands.is_empty() {
                    bands.append(&mut out.underlines);
                    out.underlines = bands;
                }
                out.leading = leading;
                if style.line_height.is_none() {
                    out.snap_height(scale);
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
            if style.ellipsis
                && let Some(limit) = width.filter(|v| v.is_finite() && *v > 0.)
                && lines.iter().any(|line| line.line_w > limit)
            {
                // SkParagraph excludes its synthetic ellipsis from the visible
                // range. Map hint bytes back before snapping to a source grapheme.
                let (short, _) = paragraph(self, Some(limit), true);
                if short.line_number() != 0 {
                    let end = short.get_actual_text_range(0, true).end;
                    ellipsis_end = Some(breaks::source_byte(&map, end.min(shaped.len())));
                }
            }
            base += part.len() + 1;
        }
        (Buffer { lines }, ellipsis_end)
    }
}

#[cfg(feature = "text-input")]
#[derive(Clone, Copy)]
pub(super) struct Color([u8; 4]);
#[cfg(feature = "text-input")]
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
impl FontSystem {
    pub(super) fn change_face(&mut self, family: &str, face: &Typeface, add: bool) -> bool {
        let list = &mut self.context.registered;
        let found = list
            .iter()
            .position(|(alias, tf)| alias == family && tf.unique_id() == face.0.unique_id());
        match (add, found) {
            (true, None) => list.push((family.into(), face.0.clone())),
            (false, Some(i)) => {
                list.remove(i);
            }
            _ => return false,
        }
        // Retire the collection and face IDs together, including fallback caches.
        let mut next = Self::new();
        next.context.registered = std::mem::take(list);
        next.context.rebuild_provider();
        *self = next;
        true
    }
    pub(super) fn register(&mut self, family: &str, face: &Typeface) -> Result<(), super::Error> {
        self.context.register(family, face)?;
        #[cfg(windows)]
        self.coverage.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_bands_do_not_split_a_continuous_underline() {
        use super::super::{Ink, RunStyle, UnderlineStyle};
        let mut fonts = FontSystem::new();
        let run = TextRun {
            text: "Central".into(),
            size: 17.,
            weight: 400,
            italic: false,
            underline: true,
            ink: Ink::Rgb(0x214161),
        };
        let mut shape = |style: &Shaping| {
            fonts.shape_runs(
                Some(style),
                &run.text,
                run.size,
                run.weight,
                &TextStyle::default(),
                None,
                std::slice::from_ref(&run),
                1.,
            )
        };
        let plain = shape(&Shaping::default());
        let marked = shape(&Shaping {
            spans: std::vec![RunStyle {
                background: Some(Ink::Rgb(0xededed)),
                strike: true,
                overline: true,
                ..Default::default()
            }],
            underline_style: UnderlineStyle::Double,
            ..Default::default()
        });
        let [base] = plain.lines[0].underlines.as_slice() else {
            core::panic!("expected one continuous underline")
        };
        let rules = &marked.lines[0].underlines;
        let split = rules.iter().take_while(|u| u.solid).count();
        assert!(split > 0);
        assert_eq!(rules.len() - split, 2);
        for rule in &rules[split..] {
            assert!(!rule.solid);
            assert_eq!((rule.x, rule.end), (base.x, base.end));
        }
        assert_eq!(marked.lines[0].line_w, plain.lines[0].line_w);
    }

    #[cfg(feature = "complex-scripts")]
    #[test]
    fn dictionary_word_boundaries_and_wrapping() {
        let mut fonts = FontSystem::new();
        for (text, expected) in [
            ("中文分词需要词典", &[0, 6, 12, 18][..]),
            ("日本語の文章こんにちは世界", &[0, 9, 12, 18, 33][..]),
        ] {
            let (layout, _) = paragraph::Styles {
                context: &fonts.context,
                names: &fonts.context.families(&[]),
                shape: None,
                optical: false,
                scale: 1.,
            }
            .paragraph(text, 16., 400, 0, &[], &[], &[], None, false);
            let mut starts = Vec::new();
            let mut utf16 = 0;
            for (i, ch) in text.char_indices() {
                if layout.get_word_boundary(utf16).start == utf16 as usize {
                    starts.push(i);
                }
                utf16 += ch.len_utf16() as u32;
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
            .register(
                "Inter Variable",
                &Typeface::from_bytes(std::fs::read(font).unwrap()).unwrap(),
            )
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
    fn combining_marks_keep_one_advance_and_one_editable_cluster() {
        use unicode_segmentation::UnicodeSegmentation;
        let mut fonts = FontSystem::new();
        for value in ["أَهْلًا", "اَلْعَرَبِيَّةُ", "A\u{301}\u{331}", "x🙂中"]
        {
            let b = fonts.shape(value, 16., 400, &TextStyle::default(), None);
            let line = &b.lines[0];
            let stops = value
                .grapheme_indices(true)
                .map(|(offset, _)| offset)
                .chain([value.len()])
                .collect::<Vec<_>>();
            assert!(
                line.clusters
                    .iter()
                    .all(|c| stops.contains(&c.start) && stops.contains(&c.end))
            );
            let advance = line.clusters.iter().map(|c| c.w).sum::<f32>();
            assert!(
                (line.line_w - advance).abs() < 0.01,
                "{value}: {advance} vs {}",
                line.line_w
            );
        }
    }
    #[test]
    fn empty_lines_keep_the_same_strut_and_no_caret_artifacts() {
        let mut fonts = FontSystem::new();
        let b = fonts.shape("\nA\n\nA", 16., 400, &TextStyle::default(), None);
        let line = &b.lines[1];
        for i in [0, 2] {
            let blank = &b.lines[i];
            assert_eq!(blank.max_ascent, line.max_ascent);
            assert_eq!(blank.max_descent, line.max_descent);
            assert_eq!(blank.line_height, line.line_height);
            assert!(blank.glyphs.is_empty() && blank.clusters.is_empty());
        }
    }
    #[test]
    fn preserved_separators_have_individual_spacing() {
        let mut fonts = FontSystem::new();
        for value in [" ", "  ", "  A ", "A  B", "A B "] {
            let style = TextStyle::default();
            let shape = Shaping {
                paragraph: Some(super::super::ParagraphStyle {
                    word_spacing: 4.,
                    ..Default::default()
                }),
                ..Default::default()
            };
            let plain = fonts.shape(value, 16., 400, &style, None);
            let b = fonts.shape_runs(Some(&shape), value, 16., 400, &style, None, &[], 1.);
            let diff = b.lines[0].line_w - plain.lines[0].line_w;
            assert!(
                (diff - 4. * value.matches(' ').count() as f32).abs() < 0.01,
                "{value:?}: {diff}"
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
            language: Some(super::super::Language::parse("zh-Hans").unwrap()),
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
    fn explicit_line_height_keeps_the_primary_strut_on_fallback_only_lines() {
        let mut fonts = FontSystem::new();
        let fallback = "Microsoft YaHei UI";
        if fonts.context.family_by_name(fallback).is_none() {
            return;
        }
        for scale in [1., 1.25, 1.5, 2.] {
            let size = 14. * scale;
            let mut style = TextStyle {
                families: std::vec![UI_FONT.into(), fallback.into()],
                line_height: Some(20. * scale),
                ..Default::default()
            };
            let full = fonts.shape("中文", size, 400, &style, None);
            let mixed = fonts.shape("中文…", size, 400, &style, None);
            let extents = |b: &Buffer| (b.lines[0].max_ascent, b.lines[0].max_descent);
            assert_eq!(extents(&full), extents(&mixed));
            style.line_height = None;
            let natural = fonts.shape("中文", size, 400, &style, None);
            style.families.remove(0);
            let direct = fonts.shape("中文", size, 400, &style, None);
            assert_eq!(extents(&natural), extents(&direct));
            assert_eq!(full.lines[0].line_w, natural.lines[0].line_w);
            assert_eq!(
                full.lines[0].glyphs[0].font_id,
                natural.lines[0].glyphs[0].font_id
            );
            assert!(extents(&full).0 > extents(&natural).0);
        }
    }

    #[cfg(windows)]
    #[test]
    fn system_stack_preserves_face_weight_and_explicit_priority() {
        let mut fonts = FontSystem::new();
        let ui = UI_FONT;
        assert!(fonts.context.family_by_name(ui).is_some());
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
            {
                let sans = SANS_FONT;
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

    #[cfg(feature = "text-input")]
    #[test]
    fn shared_typeface_reaches_scene_editor_canvas_and_drawing() {
        use crate::ui::{Canvas2D, Drawing, Ink, Scene, Style, Visual};
        let alias = "Ruvis Scoped Application Face";
        let sample = "WWii AV office 123456789";
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tools/settings/InterVariable.ttf"),
        )
        .unwrap();
        assert!(Typeface::from_bytes(vec![0; 32]).is_err());
        let face = Typeface::from_bytes(bytes).unwrap();
        let family = face.0.family_name();
        let style = TextStyle {
            families: vec![alias.into()],
            ..Default::default()
        };
        let mut canvas = Canvas2D::new(900, 80).unwrap();
        canvas.state.font.families.clone_from(&style.families);
        canvas.state.font.size = 24.;
        let mut drawing = Drawing::new();
        let mut scenes = [
            Scene::new(900, 80, 1.).unwrap(),
            Scene::new(900, 80, 1.).unwrap(),
        ];
        for scene in &mut scenes {
            assert!(scene.register_font(" ", &face).is_err());
            scene.register_font(alias, &face).unwrap();
            scene.register_font(alias, &face).unwrap();
            let registered = &scene.fonts.system.as_ref().unwrap().context.registered;
            assert_eq!(registered.len(), 1);
            assert_eq!(registered[0].1.unique_id(), face.0.unique_id());
        }
        canvas.register_font(alias, &face).unwrap();
        drawing.register_font(alias, &face).unwrap();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut control = FontSystem::new();
            for families in [vec![], vec!["Unrelated Family".to_owned()]] {
                let style = TextStyle {
                    families,
                    ..Default::default()
                };
                let width =
                    |f: &mut FontSystem| f.shape(sample, 24., 400, &style, None).lines[0].line_w;
                assert_eq!(
                    width(&mut control),
                    width(scenes[0].fonts.system.as_mut().unwrap())
                );
            }
        }
        let [mut label, mut field] = scenes;
        let h = label
            .append(
                label.root(),
                Style::default(),
                Visual::Text(sample.into(), 24., 400, Ink::Rgb(0)),
            )
            .unwrap();
        label.set_text_style(h, style.clone()).unwrap();
        label.register_font(alias, &face).unwrap();
        let h2 = field
            .append(
                field.root(),
                Style {
                    size: taffy::prelude::Size {
                        width: taffy::prelude::length(860.),
                        height: taffy::prelude::length(60.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        field.text_field(h2, "Editor", sample).unwrap();
        field.set_text_style(h2, style).unwrap();
        field.set_editor_font(h2, 24., 400).unwrap();
        let retained = face.clone();
        drop(face);
        let measured = label.text_metrics(h, None).unwrap().width;
        field.render().unwrap();
        for scene in [&label, &field] {
            let system = scene.fonts.system.as_ref().unwrap();
            assert!(
                system
                    .faces
                    .iter()
                    .any(|f| f.typeface.family_name() == family)
            );
        }
        let canvas_width = canvas.measure_text(sample).width;
        let drawing_width = drawing
            .measure_text(&canvas.state.font, sample)
            .unwrap()
            .width;
        // Canvas and Drawing use optical sizing. Compare with Scene only
        // after shaping with the same axis selection.
        let system = canvas.fonts.as_mut().unwrap();
        assert!(
            system
                .faces
                .iter()
                .any(|f| f.typeface.family_name().starts_with("Inter Variable"))
        );
        assert!((drawing_width - canvas_width).abs() < 0.01);
        system.optical_sizing = false;
        let line = system.shape(
            sample,
            24.,
            400,
            &TextStyle {
                families: vec![alias.into()],
                ..Default::default()
            },
            None,
        );
        assert!((measured - line.lines[0].line_w).abs() < 0.01);
        label.render().unwrap();
        assert!(label.unregister_font(alias, &retained).unwrap());
        assert!(!label.unregister_font(alias, &retained).unwrap());
        label.render().unwrap();
        let fallback = label.text_metrics(h, None).unwrap().width;
        assert!((fallback - measured).abs() > 0.01);
        label.register_font(alias, &retained).unwrap();
        label.render().unwrap();
        assert_eq!(measured, label.text_metrics(h, None).unwrap().width);
        assert!(field.unregister_font(alias, &retained).unwrap());
        field.render().unwrap();
        assert!(
            field
                .fonts
                .system
                .as_ref()
                .unwrap()
                .context
                .registered
                .is_empty()
        );
    }

    #[cfg(windows)]
    #[test]
    fn shared_system_discovery_keeps_registered_faces_private() {
        let alias = "Ruvis Private Test Face";
        let style = TextStyle {
            families: std::vec![alias.into()],
            ..Default::default()
        };
        let lookup = |fonts: &mut FontSystem| {
            let buffer = fonts.shape("A", 14., 400, &style, None);
            fonts.faces[buffer.lines[0].glyphs[0].font_id]
                .typeface
                .family_name()
        };
        let system = lookup(&mut FontSystem::new());
        let mut owner = FontSystem::new();
        let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/settings/InterVariable.ttf");
        owner
            .register(
                alias,
                &Typeface::from_bytes(std::fs::read(font).unwrap()).unwrap(),
            )
            .unwrap();
        let private = lookup(&mut owner);
        assert_ne!(private, system);
        assert_eq!(lookup(&mut FontSystem::new()), system);
        assert_eq!(lookup(&mut owner), private);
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
    fn default_ui_language_uses_the_same_fallback_as_an_explicit_tag() {
        let glyphs = |ui, tag: Option<&str>, text: &str| {
            let mut fonts = FontSystem::new();
            fonts.context.ui_language = ui;
            let shape = Shaping {
                language: tag.map(|t| super::super::Language::parse(t).unwrap()),
                ..Default::default()
            };
            let style = TextStyle {
                families: std::vec!["Arial".into(), "Segoe UI".into()],
                ..Default::default()
            };
            let buffer = fonts.shape_runs(Some(&shape), text, 14., 400, &style, None, &[], 1.);
            buffer.lines[0]
                .glyphs
                .iter()
                .map(|g| (fonts.faces[g.font_id].typeface.family_name(), g.glyph_id))
                .collect::<Vec<_>>()
        };
        let mixed = "Calendar 日文（言語） 한글 🐯";
        for tag in ["zh-CN", "zh-Hant", "ja", "ko"] {
            assert_eq!(
                glyphs(Some(tag), None, mixed),
                glyphs(None, Some(tag), mixed)
            );
        }
        assert_eq!(
            glyphs(Some("zh-CN"), None, "ABC 한글 🐯"),
            glyphs(None, None, "ABC 한글 🐯")
        );
    }

    #[cfg(windows)]
    #[test]
    fn mixed_scripts_resolve_fallback_faces() {
        let mut fonts = FontSystem::new();
        for name in ["Segoe UI", "Microsoft YaHei UI"] {
            if fonts.context.family_by_name(name).is_none() {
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
