use super::*;
use crate::ui::text::breaks::{Boundary, skia_byte, source_byte, with_boundaries};
/// Which side of a wrapped line or a bidirectional boundary owns a caret.
pub use skia_safe::textlayout::Affinity;
use skia_safe::{self as sk, textlayout as tl};
use std::ops::Range;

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
impl Default for Paragraph {
    fn default() -> Self {
        Self {
            text: String::new(),
            spans: Vec::new(),
            cache: None,
            style: super::super::ParagraphStyle {
                overflow_wrap: crate::ui::OverflowWrap::Anywhere,
                ..Default::default()
            },
        }
    }
}
struct Paragraph {
    text: String,
    spans: Vec<Span>,
    style: super::super::ParagraphStyle,
    cache: Option<(f32, Layout)>,
}
impl Paragraph {
    fn slice(&self, r: Range<usize>) -> Self {
        let mut p = Self {
            style: self.style,
            ..Default::default()
        };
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
struct Revision {
    start: usize,
    count: usize,
    rows: Vec<Paragraph>,
}
/// Editable paragraph storage. Only paragraphs in the requested window retain layouts.
pub struct Document {
    blocks: std::cell::OnceCell<Vec<usize>>,
    rows: Vec<Paragraph>,
    fonts: DocumentFonts,
    window: Range<usize>,
    history: usize,
    undo: Vec<Revision>,
    redo: Vec<Revision>,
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
            blocks: Default::default(),
            rows,
            fonts: DocumentFonts(crate::ui::text::FontContext::new()),
            window: 0..0,
            history: 0,
            undo: vec![],
            redo: vec![],
        }
    }
    // One Fenwick entry per block. Include a virtual LF after the last paragraph
    // so the final insertion point is addressable, but never expose that LF.
    fn index(&self) -> &[usize] {
        self.blocks.get_or_init(|| {
            let mut tree: Vec<usize> = self
                .rows
                .chunks(64)
                .map(|c| c.iter().map(|p| p.text.len() + 1).sum())
                .collect();
            for i in 0..tree.len() {
                let parent = i | (i + 1);
                if parent < tree.len() {
                    tree[parent] += tree[i];
                }
            }
            tree
        })
    }
    /// Locate a UTF-8 scalar boundary in the LF-joined document. Edits additionally require grapheme boundaries.
    pub fn position_at_byte(&self, mut byte: usize) -> Option<Position> {
        let tree = self.index();
        let mut n = 0;
        let mut bit = tree.len().next_power_of_two();
        while bit != 0 {
            if n + bit <= tree.len() && tree[n + bit - 1] <= byte {
                n += bit;
                byte -= tree[n - 1];
            }
            bit >>= 1;
        }
        for (i, row) in self.rows.get(n * 64..)?.iter().enumerate() {
            if byte <= row.text.len() {
                return row
                    .text
                    .is_char_boundary(byte)
                    .then_some(Position(n * 64 + i, byte));
            }
            byte -= row.text.len() + 1;
        }
        None
    }
    /// Byte offset in the LF-joined document, without materializing the joined string.
    pub fn byte_offset(&self, Position(i, byte): Position) -> Option<usize> {
        if !self.text(i)?.is_char_boundary(byte) {
            return None;
        }
        let mut n = i / 64;
        let mut offset = byte
            + self.rows[n * 64..i]
                .iter()
                .map(|p| p.text.len() + 1)
                .sum::<usize>();
        let tree = self.index();
        while n > 0 {
            offset += tree[n - 1];
            n &= n - 1;
        }
        Some(offset)
    }
    /// Bound undo by edit count. Disabled by default. History never retains shaped layouts.
    pub fn set_history_limit(&mut self, count: usize) {
        self.history = count;
        for stack in [&mut self.undo, &mut self.redo] {
            stack.drain(..stack.len().saturating_sub(count));
        }
    }
    fn exchange(&mut self, r: Revision) -> Revision {
        let Revision { start, count, rows } = r;
        let end = start + count;
        let new = rows.len();
        if count != new {
            self.blocks.take();
        } else if let Some(blocks) = self.blocks.get_mut() {
            for (i, row) in rows.iter().enumerate() {
                let index = start + i;
                let mut b = index / 64 + 1;
                while b <= blocks.len() {
                    blocks[b - 1] = blocks[b - 1] - self.rows[index].text.len() + row.text.len();
                    b += b & b.wrapping_neg();
                }
            }
        }
        let shift = |i: usize| {
            if i <= start {
                i
            } else if i < end {
                start
            } else {
                i - count + new
            }
        };
        self.window = shift(self.window.start)..shift(self.window.end);
        let mut old = Vec::new();
        for mut row in self.rows.splice(start..end, rows) {
            if self.history > 0 {
                row.cache = None;
                old.push(row);
            }
        }
        Revision {
            start,
            count: new,
            rows: old,
        }
    }
    fn change(&mut self, start: usize, count: usize, rows: Vec<Paragraph>) {
        let inverse = self.exchange(Revision { start, count, rows });
        self.redo.clear();
        if self.history != 0 {
            if self.undo.len() == self.history {
                self.undo.remove(0);
            }
            self.undo.push(inverse);
        }
    }
    /// Restore an edit, including spans, paragraph style and object identities.
    pub fn undo(&mut self) -> bool {
        let Some(r) = self.undo.pop() else {
            return false;
        };
        let inverse = self.exchange(r);
        self.redo.push(inverse);
        true
    }
    /// Replay a previously undone change.
    pub fn redo(&mut self) -> bool {
        let Some(r) = self.redo.pop() else {
            return false;
        };
        let inverse = self.exchange(r);
        self.undo.push(inverse);
        true
    }
    /// Inspect the resolved style of a hard paragraph.
    pub fn paragraph_style(&self, row: usize) -> Option<super::super::ParagraphStyle> {
        self.rows.get(row).map(|p| p.style)
    }
    /// Format a paragraph range as one undoable operation.
    pub fn style_paragraphs(
        &mut self,
        rows: Range<usize>,
        style: super::super::ParagraphStyle,
    ) -> Result<(), Error> {
        if !style.word_spacing.is_finite() {
            return Err(Error::Invalid);
        }
        let source = self.rows.get(rows.clone()).ok_or(Error::Invalid)?;
        if source.iter().all(|r| r.style == style) {
            return Ok(());
        }
        let block = source
            .iter()
            .map(|r| Paragraph {
                text: r.text.clone(),
                spans: r.spans.clone(),
                style,
                cache: None,
            })
            .collect();
        self.change(rows.start, rows.len(), block);
        Ok(())
    }
    /// Register fonts before layout. Any cached shapes are discarded.
    pub fn fonts(&mut self) -> &mut DocumentFonts {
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
            if !super::super::selection::boundary(t, b) {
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
        // An edit within one plain, uniformly styled run can keep the allocation.
        let original = &mut self.rows[a];
        if self.history == 0
            && a == b
            && object.is_none()
            && !text.contains('\n')
            && original.spans.len() == 1
            && original.spans[0].object.is_none()
            && original.spans[0].format == style
        {
            original.text.replace_range(x..y, text);
            if original.text.is_empty() {
                original.spans.clear();
            }
            original.cache = None;
            if let Some(tree) = self.blocks.get_mut() {
                let mut i = a / 64 + 1;
                while i <= tree.len() {
                    tree[i - 1] = tree[i - 1] - (y - x) + text.len();
                    i += i & i.wrapping_neg();
                }
            }
            return Ok(Position(a, x + text.len()));
        }
        let mut row = self.rows[a].slice(0..x);
        let tail = self.rows[b].slice(y..self.rows[b].text.len());
        let mut block = Vec::new();
        for (i, t) in text.split('\n').enumerate() {
            if i > 0 {
                block.push(std::mem::take(&mut row));
                row.style = self.rows[a].style;
            }
            row.append(t, style.clone(), object);
        }
        let next = Position(a + block.len(), row.text.len());
        row.join(tail);
        block.push(row);
        self.change(a, b - a + 1, block);
        Ok(next)
    }
    /// Apply formatting while preserving embedded object identities.
    pub fn format(&mut self, r: Range<Position>, style: Format) -> Result<(), Error> {
        self.check(&r)?;
        if !style.valid() {
            return Err(Error::Invalid);
        }
        if r.start == r.end {
            return Ok(());
        }
        let mut block = Vec::new();
        for (offset, p) in self.rows[r.start.0..=r.end.0].iter().enumerate() {
            let i = r.start.0 + offset;
            let x = if i == r.start.0 { r.start.1 } else { 0 };
            let y = if i == r.end.0 { r.end.1 } else { p.text.len() };

            let mut a = p.slice(0..x);
            let mut mid = p.slice(x..y);
            for s in &mut mid.spans {
                s.format = style.clone()
            }
            a.join(mid);
            a.join(p.slice(y..p.text.len()));
            block.push(a);
        }
        self.change(r.start.0, block.len(), block);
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
            p.cache = Some((width, Layout::shape(p, width, &self.fonts)?));
            changed(first + index);
            rebuilt += 1;
        }
        Ok(rebuilt)
    }
    /// Inspect shaped glyphs, line geometry and inline object positions.
    pub fn shaped(&self, row: usize) -> Option<&Layout> {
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

/// Font registrations scoped to a document.
pub struct DocumentFonts(crate::ui::text::FontContext);

impl DocumentFonts {
    /// Register a family for this document before laying out the next viewport.
    pub fn register(&mut self, family: &str, face: &crate::ui::Typeface) -> Result<(), Error> {
        self.0.register(family, face)
    }
}

/// A style range in the paragraph's original UTF-8 source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextBrush {
    /// Source byte range, including any embedded object.
    pub range: Range<usize>,
    /// RGBA brush identifier.
    pub brush: u32,
}

/// An embedded object in paragraph-local logical coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionedInlineBox {
    /// Host object identifier.
    pub id: u64,
    /// UTF-8 byte offset of the object replacement character.
    pub index: usize,
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Allocated width.
    pub width: f32,
    /// Allocated height.
    pub height: f32,
}

/// Glyph placement captured from the same Skia paragraph that supplies hit testing.
pub struct PositionedGlyph {
    /// Font-specific glyph identifier.
    pub id: u16,
    /// UTF-8 start of the shaping cluster.
    pub index: usize,
    /// Baseline origin relative to the paragraph.
    pub origin: [f32; 2],
}

/// One visual glyph run with the resolved fallback and variation instance.
pub struct GlyphRun {
    /// Zero-based visual line.
    pub line: usize,
    /// Font used by Skia for this run.
    pub font: sk::Font,
    /// Positioned glyphs in paint order.
    pub glyphs: Vec<PositionedGlyph>,
}

/// Cached layout of one visible paragraph. Document-facing offsets are UTF-8 bytes.
pub struct Layout {
    paragraph: tl::Paragraph,
    styles: Vec<TextBrush>,
    objects: Vec<PositionedInlineBox>,
    runs: Vec<GlyphRun>,
    // Grapheme boundaries in UTF-8 bytes and SkParagraph UTF-16 code units.
    boundaries: Vec<Boundary>,
    visual: std::cell::OnceCell<VisualOrder>,
}

struct VisualOrder {
    clusters: Vec<VisualCluster>,
    // Map a logical grapheme to its location without scanning the paragraph per step.
    positions: Vec<usize>,
}

struct VisualCluster {
    logical: usize,
    line: usize,
    left: f32,
    rtl: bool,
}

impl VisualCluster {
    fn edge(&self, layout: &Layout, right: bool) -> Cursor {
        let end = self.rtl != right;
        Cursor {
            index: layout.boundaries[self.logical + usize::from(end)].byte,
            affinity: if end {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            },
        }
    }
}

fn settings(input: &str) -> impl Iterator<Item = (&str, &str)> {
    input.split(',').filter_map(|entry| {
        let entry = entry.trim();
        let (tag, value) = match entry.as_bytes().first()? {
            b'\'' | b'"' => {
                let quote = entry.as_bytes()[0] as char;
                entry[1..].split_once(quote)?
            }
            _ => entry.split_once(char::is_whitespace).unwrap_or((entry, "")),
        };
        (tag.len() == 4 && tag.bytes().all(|b| (32..=126).contains(&b)))
            .then_some((tag, value.trim()))
    })
}

impl Format {
    fn skia(&self, families: &[String], style: crate::ui::ParagraphStyle) -> tl::TextStyle {
        use sk::font_arguments::{VariationPosition, variation_position::Coordinate};
        use sk::font_style::{Slant, Weight, Width};
        let mut text = tl::TextStyle::new();
        text.set_font_families(families)
            .set_font_size(self.size)
            .set_font_style(sk::FontStyle::new(
                Weight::from(i32::from(self.weight)),
                Width::NORMAL,
                Slant::Upright,
            ))
            .set_subpixel(true)
            .set_word_spacing(style.word_spacing)
            .set_locale(match style.line_break {
                crate::ui::LineBreak::Loose => "und-u-lb-loose",
                crate::ui::LineBreak::Strict => "und-u-lb-strict",
                _ => "und-u-lb-normal",
            })
            .set_color(sk::Color::from(self.color.rotate_right(8)));
        for (tag, arg) in settings(&self.features) {
            let value = match arg {
                "" | "on" => 1,
                "off" => 0,
                n => match n.parse::<i32>() {
                    Ok(v) if v >= 0 => v,
                    _ => continue,
                },
            };
            text.add_font_feature(tag, value);
        }
        let axes: Vec<_> = settings(&self.axes)
            .filter_map(|(tag, arg)| {
                let value = arg.parse::<f32>().ok()?;
                let axis = u32::from_be_bytes(tag.as_bytes().try_into().ok()?).into();
                value.is_finite().then_some(Coordinate { axis, value })
            })
            .collect();
        if !axes.is_empty() {
            let args = sk::FontArguments::new()
                .set_variation_design_position(VariationPosition { coordinates: &axes });
            text.set_font_arguments(&args);
        }
        text
    }
}

// SkParagraph handles the runs. Only the paragraph base direction is
// needed here, before inserting any discretionary break hints.
fn base_direction(text: &str) -> tl::TextDirection {
    if unicode_bidi::get_base_direction(text) == unicode_bidi::Direction::Rtl {
        tl::TextDirection::RTL
    } else {
        tl::TextDirection::LTR
    }
}

impl Layout {
    fn shape(row: &Paragraph, width: f32, fonts: &DocumentFonts) -> Result<Self, Error> {
        crate::ui::prepare_text_data()?;
        let families = fonts.0.families(&[]);
        let mut style = tl::ParagraphStyle::new();
        style
            .turn_hinting_off()
            .set_apply_rounding_hack(false)
            .set_text_align(tl::TextAlign::Start)
            .set_text_direction(base_direction(&row.text))
            .set_text_style(&Format::default().skia(&families, row.style));
        let (text, boundaries) = with_boundaries(&row.text, row.style);
        // Inserting a combining mark with a new style can leave a span boundary
        // inside a grapheme. Preserve that scalar offset during shaping.
        let byte_at = |offset| skia_byte(&boundaries, offset);
        let mut builder = tl::ParagraphBuilder::new(&style, fonts.0.collection());
        let mut styles = Vec::with_capacity(row.spans.len());
        for (i, span) in row.spans.iter().enumerate() {
            let end = row.spans.get(i + 1).map_or(row.text.len(), |s| s.start);
            let range = span.start..end;
            builder.push_style(&span.format.skia(&families, row.style));
            if let Some((_, [w, h])) = span.object {
                // SkParagraph inserts U+FFFC itself. Adding it twice would shift every later index.
                builder.add_placeholder(&tl::PlaceholderStyle::new(
                    w,
                    h,
                    tl::PlaceholderAlignment::Baseline,
                    tl::TextBaseline::Alphabetic,
                    h,
                ));
            } else {
                builder.add_text(&text[byte_at(range.start)..byte_at(range.end)]);
            }
            builder.pop();
            styles.push(TextBrush {
                range,
                brush: span.format.color,
            });
        }
        let mut paragraph = crate::ui::text::breaks::layout(
            &mut builder,
            width,
            row.style.overflow_wrap == crate::ui::OverflowWrap::Normal,
        );
        let mut objects = Vec::new();
        for span in &row.spans {
            if let Some((id, [width, height])) = span.object {
                let bounds = paragraph
                    .get_glyph_cluster_at(byte_at(span.start))
                    .ok_or(Error::Invalid)?
                    .bounds;
                objects.push(PositionedInlineBox {
                    id,
                    index: span.start,
                    x: bounds.left,
                    y: bounds.top,
                    width,
                    height,
                });
            }
        }
        let mut runs = Vec::new();
        // Own the visitor data before handing anything to user code. Skia lends it
        // only for this callback, and Fragment callbacks may unwind.
        paragraph.visit(|line, info| {
            if let Some(info) = info {
                let origin = info.origin();
                let glyphs = info
                    .glyphs()
                    .iter()
                    .zip(info.positions())
                    .zip(info.utf8_starts())
                    .map(|((&id, p), &index)| PositionedGlyph {
                        id,
                        index: source_byte(&boundaries, index as usize),
                        origin: [origin.x + p.x, origin.y + p.y],
                    })
                    .collect();
                runs.push(GlyphRun {
                    line,
                    font: info.font().clone(),
                    glyphs,
                });
            }
        });
        Ok(Self {
            paragraph,
            styles,
            objects,
            runs,
            boundaries,
            visual: Default::default(),
        })
    }

    /// The Skia paragraph, for native painting or querying additional metrics.
    /// Skia's range and coordinate APIs use their native offset units.
    pub fn paragraph(&self) -> &tl::Paragraph {
        &self.paragraph
    }
    /// Visual lines in paragraph coordinates.
    pub fn lines(&self) -> impl Iterator<Item = tl::LineMetrics<'_>> {
        self.paragraph.get_line_metrics().into_iter()
    }
    /// Width of the longest laid-out line.
    pub fn width(&self) -> f32 {
        self.paragraph.longest_line()
    }
    /// Total height of all lines.
    pub fn height(&self) -> f32 {
        self.paragraph.height()
    }
    /// Source style ranges and brushes.
    pub fn styles(&self) -> &[TextBrush] {
        &self.styles
    }
    /// Glyphs including fallback-font runs and their positions.
    pub fn glyph_runs(&self) -> &[GlyphRun] {
        &self.runs
    }
    /// Positions of embedded objects in source order.
    pub fn inline_boxes(&self) -> impl Iterator<Item = &PositionedInlineBox> {
        self.objects.iter()
    }
    /// Visual selection rectangles for a grapheme-aligned UTF-8 byte range.
    pub fn selection(&self, range: Range<usize>) -> Option<Vec<tl::TextBox>> {
        if range.start > range.end {
            return None;
        }
        let units = |byte| {
            self.boundaries
                .binary_search_by_key(&byte, |b| b.byte)
                .ok()
                .map(|i| self.boundaries[i].units)
        };
        Some(self.paragraph.get_rects_for_range(
            units(range.start)?..units(range.end)?,
            tl::RectHeightStyle::Tight,
            tl::RectWidthStyle::Tight,
        ))
    }

    fn visual(&self) -> &VisualOrder {
        self.visual.get_or_init(|| {
            let mut clusters = Vec::new();
            let mut positions = vec![usize::MAX; self.boundaries.len() - 1];
            for (logical, pair) in self.boundaries.windows(2).enumerate() {
                let byte = pair[0].skia_byte;
                if let Some(cluster) = self.paragraph.get_glyph_cluster_at(byte) {
                    clusters.push(VisualCluster {
                        logical,
                        line: self.paragraph.get_line_number_at(byte).unwrap_or_default(),
                        left: cluster.bounds.left,
                        rtl: cluster.position == tl::TextDirection::RTL,
                    });
                }
            }
            clusters.sort_by(|a, b| {
                a.line
                    .cmp(&b.line)
                    .then_with(|| a.left.total_cmp(&b.left))
                    .then_with(|| a.rtl.cmp(&b.rtl))
                    .then_with(|| {
                        if a.rtl {
                            b.logical.cmp(&a.logical)
                        } else {
                            a.logical.cmp(&b.logical)
                        }
                    })
            });
            for (i, cluster) in clusters.iter().enumerate() {
                positions[cluster.logical] = i;
            }
            VisualOrder {
                clusters,
                positions,
            }
        })
    }
}

/// A visual caret with a UTF-8 byte position and directional affinity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    index: usize,
    affinity: Affinity,
}

impl Cursor {
    /// Snap a byte index to the start of its grapheme, clamping at paragraph end.
    pub fn from_byte_index(layout: &Layout, byte: usize, affinity: Affinity) -> Self {
        let i = layout.boundaries.partition_point(|b| b.byte <= byte) - 1;
        Self::at(layout, i, affinity)
    }

    fn at(layout: &Layout, i: usize, affinity: Affinity) -> Self {
        let affinity = if i + 1 == layout.boundaries.len() {
            Affinity::Upstream
        } else if i == 0 {
            Affinity::Downstream
        } else {
            affinity
        };
        Self {
            index: layout.boundaries[i].byte,
            affinity,
        }
    }

    /// Hit test a point in paragraph-local logical coordinates.
    pub fn from_point(layout: &Layout, x: f32, y: f32) -> Self {
        let hit = layout.paragraph.get_glyph_position_at_coordinate((x, y));
        let offset = hit.position.max(0) as usize;
        let i = layout.boundaries.partition_point(|b| b.units <= offset) - 1;
        // A hit on an inserted line-break hint belongs to the boundary ahead of it.
        let b = layout.boundaries[i];
        let hinted = layout.boundaries.get(i + 1).is_some_and(|next| {
            next.units == offset + 1 && next.skia_byte - next.byte > b.skia_byte - b.byte
        });
        Self::at(layout, i + usize::from(hinted), hit.affinity)
    }

    /// Paragraph-local UTF-8 byte offset.
    pub fn index(self) -> usize {
        self.index
    }

    /// Which visual side of a boundary owns this cursor.
    pub fn affinity(self) -> Affinity {
        self.affinity
    }

    /// Step one grapheme to the right in visual order.
    pub fn next_visual(self, layout: &Layout) -> Self {
        self.moved(layout, true)
    }

    /// Step one grapheme to the left in visual order.
    pub fn previous_visual(self, layout: &Layout) -> Self {
        self.moved(layout, false)
    }

    fn moved(self, layout: &Layout, right: bool) -> Self {
        let Ok(i) = layout
            .boundaries
            .binary_search_by_key(&self.index, |b| b.byte)
        else {
            return self;
        };
        let logical = i.saturating_sub(usize::from(self.affinity == Affinity::Upstream));
        let visual = layout.visual();
        let Some(&at) = visual.positions.get(logical) else {
            return self;
        };
        let Some(cluster) = visual.clusters.get(at) else {
            return self;
        };
        let edge = cluster.edge(layout, right);
        if edge.index != self.index {
            return edge;
        }
        let next = at.wrapping_add_signed(if right { 1 } else { -1 });
        let Some(adjacent) = visual.clusters.get(next) else {
            return self;
        };
        // A soft break has two caret sites at the same logical offset.
        adjacent.edge(
            layout,
            if adjacent.line == cluster.line {
                right
            } else {
                !right
            },
        )
    }
}

/// One painted part in visual order, positioned relative to the paragraph.
pub enum Fragment {
    /// A monochrome vector outline and its foreground.
    Glyph(crate::ui::resources::Path, crate::ui::Ink),
    /// A caller-owned object and its allocated rectangle.
    Object(PositionedInlineBox),
}
impl Document {
    /// Stream outlines and inline placements directly to a canvas or retained drawing.
    /// Color bitmap glyphs without outlines require a host glyph renderer.
    pub fn fragments(&self, row: usize, mut emit: impl FnMut(Fragment)) -> Result<(), Error> {
        let layout = self.shaped(row).ok_or(Error::Invalid)?;
        let mut boxes: Vec<_> = layout
            .inline_boxes()
            .copied()
            .map(|b| {
                (
                    layout
                        .paragraph
                        .get_line_number_at(skia_byte(&layout.boundaries, b.index))
                        .unwrap_or_default(),
                    b,
                )
            })
            .collect();
        boxes.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.x.total_cmp(&b.1.x)));
        let mut boxes = boxes.into_iter().peekable();
        for run in &layout.runs {
            for glyph in &run.glyphs {
                let [x, y] = glyph.origin;
                while boxes
                    .peek()
                    .is_some_and(|(line, b)| *line < run.line || (*line == run.line && b.x <= x))
                {
                    if let Some((_, b)) = boxes.next() {
                        emit(Fragment::Object(b));
                    }
                }
                if let Some(path) = crate::ui::skia_cpu::glyph_path(&run.font, glyph.id, x, y) {
                    let style = layout
                        .styles
                        .partition_point(|s| s.range.end <= glyph.index);
                    let brush = layout.styles.get(style).ok_or(Error::Invalid)?.brush;
                    emit(Fragment::Glyph(path, crate::ui::Ink::Rgba(brush)));
                }
            }
        }
        for (_, b) in boxes {
            emit(Fragment::Object(b));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_matches_first_paragraph_without_resolving_all_runs() {
        for text in [
            "",
            "123…",
            "123 אב",
            "١٢٣ العربية",
            "x אב",
            "\u{2067}אב\u{2069}abc",
            "\u{2066}abc\u{2069}אב",
            "\u{2068}אב\u{2069}",
            "123\u{2029}אב",
        ] {
            let rtl = unicode_bidi::BidiInfo::new(text, None)
                .paragraphs
                .first()
                .is_some_and(|p| p.level.is_rtl());
            assert_eq!(
                base_direction(text) == tl::TextDirection::RTL,
                rtl,
                "{text:?}"
            );
        }
    }
}
