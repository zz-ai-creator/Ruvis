use super::*;
/// Layout runs, visual cursors and inline positions for custom renderers.
pub use ::parley;
use parley::{Cursor, Layout, StyleProperty as Prop};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
/// Formatting for inserted text or a selection.
#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    /// Logical em size.
    pub size: f32,
    /// CSS font weight.
    pub weight: u16,
    /// RGBA brush identifier returned in shaped runs.
    pub color: u32,
    /// OpenType feature settings, for example "'liga' 0".
    pub features: String,
    /// Variation settings, for example "'wdth' 80".
    pub axes: String,
}
impl Default for Format {
    fn default() -> Self {
        Self {
            size: 16.,
            weight: 400,
            color: 255,
            features: String::new(),
            axes: String::new(),
        }
    }
}
impl Format {
    fn valid(&self) -> bool {
        self.size > 0. && self.size <= 4096. && (1..=1000).contains(&self.weight)
    }
}
/// Zero-based paragraph and UTF-8 byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position(pub usize, pub usize);
#[derive(Clone)]
struct Span {
    start: usize,
    format: Format,
    object: Option<(u64, [f32; 2])>,
}
#[derive(Default)]
struct Paragraph {
    text: String,
    spans: Vec<Span>,
    cache: Option<(f32, Layout<u32>)>,
}
impl Paragraph {
    fn slice(&self, r: Range<usize>) -> Self {
        let mut p = Self::default();
        for (i, s) in self.spans.iter().enumerate() {
            let start = s.start.max(r.start);
            let end = self
                .spans
                .get(i + 1)
                .map_or(self.text.len(), |s| s.start)
                .min(r.end);
            if start < end {
                p.append(&self.text[start..end], s.format.clone(), s.object);
            }
        }
        p
    }
    fn append(&mut self, text: &str, format: Format, object: Option<(u64, [f32; 2])>) {
        if text.is_empty() {
            return;
        }
        if object.is_some()
            || !self
                .spans
                .last()
                .is_some_and(|s| s.format == format && s.object.is_none())
        {
            self.spans.push(Span {
                start: self.text.len(),
                format,
                object,
            });
        }
        self.text.push_str(text)
    }
    fn join(&mut self, other: Self) {
        for (i, s) in other.spans.iter().enumerate() {
            let end = other.spans.get(i + 1).map_or(other.text.len(), |s| s.start);
            self.append(&other.text[s.start..end], s.format.clone(), s.object)
        }
    }
}
/// Editable paragraph storage. Only paragraphs in the requested window retain layouts.
pub struct Document {
    rows: Vec<Paragraph>,
    fonts: parley::FontContext,
    context: parley::LayoutContext<u32>,
    window: Range<usize>,
}
impl Document {
    /// Split at hard line breaks without shaping any text.
    pub fn new(text: &str) -> Self {
        let rows = text
            .split('\n')
            .map(|s| {
                let mut p = Paragraph::default();
                p.append(s, Format::default(), None);
                p
            })
            .collect();
        Self {
            rows,
            fonts: parley::FontContext::new(),
            context: parley::LayoutContext::new(),
            window: 0..0,
        }
    }
    /// Register fonts before layout. Any cached shapes are discarded.
    pub fn fonts(&mut self) -> &mut parley::FontContext {
        self.evict();
        &mut self.fonts
    }
    fn evict(&mut self) {
        for i in self.window.clone() {
            self.rows[i].cache = None;
        }
        self.window = 0..0;
    }
    /// Number of hard paragraphs including an empty trailing one.
    pub fn paragraphs(&self) -> usize {
        self.rows.len()
    }
    /// Paragraph contents. Inline objects occupy one U+FFFC character.
    pub fn text(&self, row: usize) -> Option<&str> {
        Some(&self.rows.get(row)?.text)
    }
    fn check(&self, r: &Range<Position>) -> Result<(), Error> {
        if r.end < r.start {
            return Err(Error::Invalid);
        }
        for Position(i, b) in [r.start, r.end] {
            let t = self.text(i).ok_or(Error::Invalid)?;
            if b != t.len() && !t.grapheme_indices(true).any(|(x, _)| x == b) {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
    /// Replace a grapheme-aligned selection. Returns the next insertion point.
    pub fn replace(
        &mut self,
        r: Range<Position>,
        text: &str,
        style: Format,
    ) -> Result<Position, Error> {
        self.insert(r, text, style, None)
    }
    /// Insert an inline object owned by the caller.
    pub fn object(&mut self, at: Position, id: u64, size: [f32; 2]) -> Result<Position, Error> {
        if !size.iter().all(|&v| v > 0. && v <= 65536.) {
            return Err(Error::Invalid);
        }
        self.insert(at..at, "\u{fffc}", Format::default(), Some((id, size)))
    }
    fn insert(
        &mut self,
        r: Range<Position>,
        text: &str,
        style: Format,
        object: Option<(u64, [f32; 2])>,
    ) -> Result<Position, Error> {
        self.check(&r)?;
        if !style.valid() {
            return Err(Error::Invalid);
        }
        let Position(a, x) = r.start;
        let Position(b, y) = r.end;
        let mut row = self.rows[a].slice(0..x);
        let tail = self.rows[b].slice(y..self.rows[b].text.len());
        let mut block = Vec::new();
        for (i, t) in text.split('\n').enumerate() {
            if i > 0 {
                block.push(std::mem::take(&mut row));
            }
            row.append(t, style.clone(), object);
        }
        let next = Position(a + block.len(), row.text.len());
        row.join(tail);
        block.push(row);
        if block.len() != b - a + 1 {
            let shift = |i: usize| {
                if i <= a {
                    i
                } else if i <= b {
                    a
                } else {
                    i - (b - a + 1) + block.len()
                }
            };
            self.window = shift(self.window.start)..shift(self.window.end);
        }
        self.rows.splice(a..=b, block);
        Ok(next)
    }
    /// Apply formatting while preserving embedded object identities.
    pub fn format(&mut self, r: Range<Position>, style: Format) -> Result<(), Error> {
        self.check(&r)?;
        if !style.valid() {
            return Err(Error::Invalid);
        }
        for (offset, p) in self.rows[r.start.0..=r.end.0].iter_mut().enumerate() {
            let i = r.start.0 + offset;
            let x = if i == r.start.0 { r.start.1 } else { 0 };
            let y = if i == r.end.0 { r.end.1 } else { p.text.len() };
            if x == y {
                continue;
            }
            let mut a = p.slice(0..x);
            let mut mid = p.slice(x..y);
            for s in &mut mid.spans {
                s.format = style.clone()
            }
            a.join(mid);
            a.join(p.slice(y..p.text.len()));
            *p = a;
        }
        Ok(())
    }
    /// Retain up to this many neighbouring paragraphs on each side of the viewport.
    /// Returns rebuilt row indices, suitable for invalidating paragraph tiles.
    pub fn layout_window(
        &mut self,
        visible: Range<usize>,
        width: f32,
        overscan: usize,
    ) -> Result<Vec<usize>, Error> {
        if visible.start > visible.end || visible.end > self.rows.len() {
            return Err(Error::Invalid);
        }
        let keep = if visible.is_empty() {
            visible
        } else {
            visible.start.saturating_sub(overscan)
                ..visible.end.saturating_add(overscan).min(self.rows.len())
        };
        let mut changed = Vec::new();
        self.layout_changed(keep, width, |row| changed.push(row))?;
        Ok(changed)
    }
    /// Number of retained shapes and the UTF-8 source bytes they cover, excluding font resources.
    pub fn cached_text(&self) -> (usize, usize) {
        self.rows[self.window.clone()]
            .iter()
            .filter(|p| p.cache.is_some())
            .fold((0, 0), |(n, b), p| (n + 1, b + p.text.len()))
    }
    /// Shape visible paragraphs, returning the number rebuilt at this width.
    pub fn layout(&mut self, visible: Range<usize>, width: f32) -> Result<usize, Error> {
        self.layout_changed(visible, width, |_| {})
    }
    fn layout_changed(
        &mut self,
        visible: Range<usize>,
        width: f32,
        mut changed: impl FnMut(usize),
    ) -> Result<usize, Error> {
        if visible.start > visible.end
            || visible.end > self.rows.len()
            || !width.is_finite()
            || width <= 0.
        {
            return Err(Error::Invalid);
        }
        for i in self.window.clone() {
            if !visible.contains(&i) {
                self.rows[i].cache = None;
            }
        }
        self.window = visible.clone();
        let mut rebuilt = 0;
        let first = visible.start;
        for (index, p) in self.rows[visible].iter_mut().enumerate() {
            if p.cache.as_ref().is_some_and(|c| c.0 == width) {
                continue;
            }
            let mut b = self
                .context
                .ranged_builder(&mut self.fonts, &p.text, 1., false);
            b.push_default(Prop::FontSize(16.));
            b.push_default(Prop::OverflowWrap(parley::OverflowWrap::Anywhere));
            for (i, s) in p.spans.iter().enumerate() {
                let f = &s.format;
                let r = s.start..p.spans.get(i + 1).map_or(p.text.len(), |s| s.start);
                b.push(Prop::FontSize(f.size), r.clone());
                b.push(
                    Prop::FontWeight(parley::FontWeight::new(f.weight as f32)),
                    r.clone(),
                );
                b.push(Prop::Brush(f.color), r.clone());
                if !f.features.is_empty() {
                    b.push(
                        Prop::FontFeatures(parley::FontFeatures::Source(
                            f.features.as_str().into(),
                        )),
                        r.clone(),
                    )
                }
                if !f.axes.is_empty() {
                    b.push(
                        Prop::FontVariations(parley::FontVariations::Source(
                            f.axes.as_str().into(),
                        )),
                        r,
                    )
                }
                if let Some((id, [width, height])) = s.object {
                    b.push_inline_box(parley::InlineBox {
                        id,
                        index: s.start,
                        width,
                        height,
                        baseline: None,
                        vertical_align: parley::VerticalAlign::BASELINE,
                    })
                }
            }
            let mut l = b.build(&p.text);
            l.break_all_lines(Some(width));
            p.cache = Some((width, l));
            changed(first + index);
            rebuilt += 1;
        }
        Ok(rebuilt)
    }
    /// Inspect shaped glyphs, line geometry and inline object positions.
    pub fn shaped(&self, row: usize) -> Option<&Layout<u32>> {
        Some(&self.rows.get(row)?.cache.as_ref()?.1)
    }
    /// Move in visual order within a paragraph, preserving directional affinity.
    pub fn step(&self, row: usize, cursor: Cursor, right: bool) -> Option<Cursor> {
        let l = self.shaped(row)?;
        Some(if right {
            cursor.next_visual(l)
        } else {
            cursor.previous_visual(l)
        })
    }
}

/// One painted part in visual order, positioned relative to the paragraph.
pub enum Fragment {
    /// A monochrome vector outline and its foreground.
    Glyph(crate::ui::resources::Path, crate::ui::Ink),
    /// A caller-owned object and its allocated rectangle.
    Object(parley::PositionedInlineBox),
}
impl Document {
    /// Stream outlines and inline placements directly to a canvas or retained drawing.
    /// Color bitmap glyphs without outlines require a host glyph renderer.
    pub fn fragments(&self, row: usize, mut emit: impl FnMut(Fragment)) -> Result<(), Error> {
        let layout = self.shaped(row).ok_or(Error::Invalid)?;
        let mut ctx = swash::scale::ScaleContext::new();
        for line in layout.lines() {
            for item in line.items() {
                match item {
                    parley::PositionedLayoutItem::InlineBox(b) => emit(Fragment::Object(b)),
                    parley::PositionedLayoutItem::GlyphRun(g) => {
                        let r = g.run();
                        let f = r.font();
                        let face = swash::FontRef::from_index(f.data.data(), f.index as usize)
                            .ok_or(Error::Invalid)?;
                        let coords: Vec<_> =
                            r.normalized_coords().iter().map(|c| c.to_bits()).collect();
                        let mut scaler = ctx
                            .builder(face)
                            .size(r.font_size())
                            .normalized_coords(&coords)
                            .build();
                        for glyph in g.positioned_glyphs() {
                            if let Some(outline) = scaler
                                .scale_outline(u16::try_from(glyph.id).map_err(|_| Error::Invalid)?)
                            {
                                let mut b = crate::ui::resources::PathBuilder::new();
                                crate::ui::text::append_outline(
                                    &mut b,
                                    &outline,
                                    [glyph.x, glyph.y],
                                    -1.,
                                );
                                if let Some(path) = b.finish() {
                                    emit(Fragment::Glyph(
                                        path,
                                        crate::ui::Ink::Rgba(g.style().brush),
                                    ))
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
