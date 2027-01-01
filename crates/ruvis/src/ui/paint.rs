#[cfg(feature = "text-input")]
use super::text::Color;
use super::text::{Buffer, FontSystem, Line};
use super::*;
use std::{collections::VecDeque, rc::Rc};
#[cfg(windows)]
mod rotation;
#[cfg(windows)]
mod scrolling;
#[cfg(windows)]
mod timed;
pub(super) fn solid(ink: Ink, accent: u32) -> u32 {
    (match ink {
        Ink::Rgb(c) => c,
        Ink::Rgba(c) => c >> 8,
        Ink::Accent => accent,
    }) & 0xffffff
}
pub(super) fn alpha(ink: Ink) -> u8 {
    if let Ink::Rgba(v) = ink { v as u8 } else { 255 }
}
pub(super) fn mix_ink(a: Ink, b: Ink, t: f32, accent: u32) -> Ink {
    let t = t.clamp(0., 1.);
    let x = alpha(a) as f32 * (1. - t);
    let y = alpha(b) as f32 * t;
    let total = x + y;
    if total == 0. {
        return Ink::Rgba(0);
    }
    let (a, b) = (solid(a, accent), solid(b, accent));
    let c = |shift: u32| {
        ((((a >> shift) & 255) as f32 * x + ((b >> shift) & 255) as f32 * y) / total).round() as u32
    };
    Ink::Rgba(c(16) << 24 | c(8) << 16 | c(0) << 8 | total.round() as u32)
}
pub(super) struct GroupMask {
    pub edges: [f32; 4],
    pub radii: [f32; 4],
}
pub(super) fn widths(b: taffy::Rect<f32>, scale: f32) -> [f32; 4] {
    [b.left, b.top, b.right, b.bottom].map(|w| w * scale)
}

/// The display list, hit testing and LCD backing proof share one physical shape.
pub(super) fn rounded_box([l, t, r, b]: [f32; 4], radii: [f32; 4]) -> skia_safe::RRect {
    skia_safe::RRect::new_rect_radii(
        skia_safe::Rect::new(l, t, r, b),
        &radii.map(|v| skia_safe::Vector::new(v, v)),
    )
}

/// Scale all corners together when adjacent radii overlap.
pub(super) fn normalize_corners([l, t, r, b]: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    let [tl, tr, br, bl] = c;
    let mut f = 1.0_f32;
    for (span, sum) in [
        (r - l, (tl + tr).max(bl + br)),
        (b - t, (tl + bl).max(tr + br)),
    ] {
        if sum > span && sum > 0. {
            f = f.min(span / sum);
        }
    }
    // A rounded product can exceed the available span by one ulp.
    // Keep valid sub-tangent radii on their original raster path.
    if c == [tl; 4] && f < 1. {
        let limit = (r - l).min(b - t).max(0.) * 0.5;
        return [(tl * f.max(0.)).min(limit); 4];
    }
    c.map(|v| v * f.max(0.))
}

// Signed distance is only an independent test oracle for tangent points.
#[cfg(test)]
fn distance_edges(edges: [f32; 4], radii: [f32; 4], x: f32, y: f32) -> f32 {
    let [l, t, r, b] = edges;
    let rr = rounded_box(edges, radii);
    let mut dist = (l - x).max(x - r).max(t - y).max(y - b);
    for (corner, (u, v)) in rr.radii_ref().iter().zip([
        (x - l, y - t),
        (r - x, y - t),
        (r - x, b - y),
        (x - l, b - y),
    ]) {
        let rad = corner.x;
        if u < rad && v < rad {
            dist = dist.max(((rad - u).powi(2) + (rad - v).powi(2)).sqrt() - rad);
        }
    }
    assert_eq!(rr.contains_point((x, y)), dist <= 0.);
    dist
}
#[test]
fn normalized_uniform_corners_only_clamp_overshoot() {
    for size in [24_f32, 48., 96.] {
        let result = normalize_corners([0., 0., size, size], [10000.; 4]);
        assert_eq!(result, [size * 0.5; 4]);
    }
    for size in [28_f32, 56., 112.] {
        let below = 10000. * (size / 20000.);
        assert!(below < size * 0.5);
        assert_eq!(
            normalize_corners([0., 0., size, size], [10000.; 4]),
            [below; 4]
        );
    }
    for (width, height) in [(24_f32, 80.), (65., 24.)] {
        let edges = [0., 0., width, height];
        assert_eq!(normalize_corners(edges, [10000.; 4]), [12.; 4]);
        assert_eq!(normalize_corners(edges, [4.; 4]), [4.; 4]);
    }
}

pub(super) struct AlignedLine<'a> {
    line: &'a Line,
    pub line_y: f32,
    pub baseline: f32,
}
impl std::ops::Deref for AlignedLine<'_> {
    type Target = Line;
    fn deref(&self) -> &Line {
        self.line
    }
}
pub(super) fn aligned_runs(buffer: &Buffer, scale: f32) -> impl Iterator<Item = AlignedLine<'_>> {
    buffer.layout_runs().map(move |line| {
        let ascent = (line.max_ascent / scale).round();
        let descent = (line.max_descent / scale).round();
        let leading = (line.line_height / scale - ascent - descent) * 0.5;
        let baseline = line.line_top + (ascent + leading.floor()) * scale;
        AlignedLine {
            line,
            line_y: baseline.round(),
            baseline,
        }
    })
}
/// Logical metrics for the first baseline and the entire shaped label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    /// First baseline measured from the top.
    pub baseline: f32,
    /// Widest shaped line.
    pub width: f32,
    /// Combined line heights.
    pub height: f32,
}
impl Scene {
    pub(super) fn paint_region(&self, commands: &[Draw], index: usize) -> Rect {
        let cmd = commands[index];
        let n = &self.nodes[&cmd.node.1];
        let mut region = n.shadow_clip.map_or(cmd.clip, |r| r.bounding_box(cmd.clip));
        if (n.opacity < 1.
            || n.radial_mask.is_some()
            || self.effects.contains_key(&cmd.node)
            || self.has_fields(cmd.node))
            && n.visible_axes != [false; 2]
            && n.clip_radius == 0.
        {
            for child in &commands[index + 1..n.end.min(commands.len())] {
                region = region.bounding_box(child.clip);
                if let Some(shadow) = self.nodes[&child.node.1].shadow_clip {
                    region = region.bounding_box(shadow);
                }
            }
        }
        if let Some(style) = self.effects.get(&cmd.node) {
            let mut pad = 3. * style.backdrop_blur;
            for f in &style.filters {
                pad += match *f {
                    Effect::Blur(v) | Effect::GaussianBlur(v) => v * 3.,
                    Effect::Shadow([x, y], r, _) => x.abs().max(y.abs()) + r * 1.5,
                    _ => 0.,
                }
            }
            // Never shrink the CSS invalidation envelope. A chain of fractional
            // filters can round out at each stage rather than just at its end.
            let pad = ((pad * self.scale).ceil() as i32).max(skia_cpu::effect_margin(
                &style.filters,
                style.backdrop_blur,
                self.scale,
            ));
            let [l, t, r, b] = region.edges();
            if pad > 0
                && let Some(expanded) = Rect::new(
                    l.saturating_sub(pad),
                    t.saturating_sub(pad),
                    r.saturating_add(pad),
                    b.saturating_add(pad),
                )
                && let Some(clip) = n.effect_clip.and_then(|c| c.intersection(expanded))
            {
                return clip;
            }
        }
        region
    }
    /// Inspect shaped text with the same fallback and wrapping as label layout.
    pub fn text_metrics(&mut self, h: Handle, width: Option<f32>) -> Result<TextMetrics, Error> {
        self.check(h)?;
        if width.is_some_and(|w| !w.is_finite() || w <= 0.) {
            return Err(Error::Invalid);
        }
        let n = &self.nodes[&h.1];
        let Visual::Text(t, size, weight, _) = &n.visual else {
            return Err(Error::Invalid);
        };
        if n.prefix.is_some() {
            let f = flow::Flow::prefixed(n, &mut self.fonts, width);
            return Ok(TextMetrics {
                baseline: f.first,
                width: f.advance,
                height: f.height,
            });
        }
        if let Some(f) = &n.flow
            && width.is_none_or(|w| w == f.width)
        {
            return Ok(TextMetrics {
                baseline: f.first,
                width: f.advance,
                height: f.height,
            });
        }
        let b = self.fonts.styled_runs(
            &n.typography,
            t,
            *size,
            *weight,
            &n.text_style,
            width,
            &n.runs,
            1.,
        );
        let mut m = TextMetrics {
            baseline: 0.,
            width: 0.,
            height: 0.,
        };
        for run in aligned_runs(&b, 1.) {
            if m.height == 0. {
                m.baseline = run.line_y
            }
            m.width = m.width.max(run.line_w);
            m.height += run.line_height;
        }
        Ok(m)
    }
}
// Retain numerical results independently of the much larger glyph buffers.
// Keys include all inputs to shaping. A digest collision is always a miss.
#[derive(Clone, Copy)]
pub(super) struct LeafMetrics {
    pub size: Size<f32>,
    pub first: Option<f32>,
    pub last: Option<f32>,
}
struct MetricEntry {
    text: Box<str>,
    size: f32,
    weight: u16,
    typography: Option<Rc<Shaping>>,
    style: TextStyle,
    width: Option<f32>,
    result: LeafMetrics,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum BidiGrid {
    Continuous,
    Logical,
    Editor,
}
struct Shaped {
    bidi_grid: BidiGrid,
    scale: f32,
    text: String,
    size: f32,
    weight: u16,
    buffer: Rc<Buffer>,
    typography: Option<Rc<Shaping>>,
    style: TextStyle,
    width: Option<f32>,
}
#[derive(Default)]
pub(super) struct MeasureWork {
    pub hits: usize,
    pub misses: usize,
    pub bypasses: usize,
    pub evictions: usize,
    pub shapes: usize,
}
#[derive(Default)]
pub(super) struct Fonts {
    pub(super) page_grid: bool,
    pub(super) sk_runs: skia_cpu::GlyphRuns,
    pub(super) measure_work: Option<MeasureWork>,
    #[cfg(feature = "window")]
    pending: Option<Rc<skia_safe::FontMgr>>,
    #[cfg(feature = "window")]
    pub(super) wait: std::time::Duration,
    shapes: VecDeque<Shaped>,
    metrics: std::collections::HashMap<u64, MetricEntry>,
    metric_order: VecDeque<u64>,
    pub(super) system: Option<FontSystem>,
}
#[cfg(feature = "text-input")]
pub(super) struct EditorMetrics {
    pub width: f32,
    pub line: f32,
    physical_size: f32,
    // Ascent + descent and line gap in layout pixels, independent of CSS leading.
    caret: Option<(f32, f32)>,
}

impl Fonts {
    pub(super) fn layout_grid(&self, scale: f32) -> f32 {
        if self.page_grid { scale } else { 1. }
    }

    #[cfg(feature = "text-input")]
    pub(super) fn editor_measure(&mut self, n: &Node, dpr: f32) -> Option<EditorMetrics> {
        let e = n.editor.as_ref()?;
        let (size, weight) = e.font();
        let columns = e.columns.unwrap_or(1);
        let output = dpr;
        let dpr = if self.page_grid && e.web_rows.is_some() {
            1.
        } else {
            dpr
        };
        // Resolve exactly the face used by the editor, including family fallback.
        let sample = self.styled_runs(
            &n.typography,
            "x",
            size,
            weight,
            &n.text_style,
            None,
            &[],
            1.,
        );
        let glyph = sample.layout_runs().next()?.glyphs.first()?;
        let face = self.system.as_ref()?.faces.get(glyph.font_id)?;
        let font = &face.typeface;
        let head = font.copy_table_data(u32::from_be_bytes(*b"head"))?;
        let word = |i: usize| Some(i16::from_be_bytes(head.get(i..i + 2)?.try_into().ok()?));
        let units = u16::try_from(font.units_per_em()?).ok()?;
        if units == 0 {
            return None;
        }
        // Round the advance and final column in device pixels, then return CSS units.
        let scale = size * dpr / f32::from(units);
        // Blink rounds ascent, descent and line gap separately at the target DPI.
        let caret = font
            .copy_table_data(u32::from_be_bytes(*b"hhea"))
            .filter(|t| t.len() >= 10)
            .map(|hhea| {
                let metric = |i: usize| {
                    (f32::from(i16::from_be_bytes([hhea[i], hhea[i + 1]])) * scale).round()
                };
                (metric(4) - metric(6), metric(8))
            });
        let line = n
            .text_style
            .line_height
            .unwrap_or_else(|| caret.map_or(size, |(height, gap)| ((height + gap) / dpr).max(1.)));
        // A monochrome strike supplies integer advances at its actual ppem.
        // The bounding box and line metrics still use the requested size.
        let bitmap = e.web_rows.is_some() && face.monochrome(size * dpr);
        let measure_size = if bitmap {
            (size * dpr).round()
        } else {
            size * dpr
        };
        let physical_size = if dpr == output {
            measure_size
        } else if face.monochrome(size * output) {
            (size * output).round()
        } else {
            size * output
        };
        let mut widths = [0.];
        skia_cpu::outline_font(face, measure_size).get_widths(&[glyph.glyph_id], &mut widths);
        let advance = if bitmap { widths[0].round() } else { widths[0] };
        if e.multi {
            let gutter = if e.web_rows.is_some_and(|v| v.1) {
                (15. * dpr).round()
            } else {
                0.
            };
            return Some(EditorMetrics {
                width: ((f32::from(columns) * advance.max(advance.round())).ceil() + gutter) / dpr,
                line,
                physical_size,
                caret,
            });
        }
        // A single wide glyph supplies the final column, using the font bbox.
        let widest = (f32::from(word(40)?) - f32::from(word(36)?)) * scale;
        let prefix = (f32::from(columns - 1) * advance.max(advance.round())).ceil();
        Some(EditorMetrics {
            width: (prefix + widest.round()) / dpr,
            line,
            physical_size,
            caret,
        })
    }

    #[cfg(test)]
    pub(super) fn shape(&mut self, text: &str, size: f32, weight: u16) -> Rc<Buffer> {
        self.styled(text, size, weight, &TextStyle::default(), None)
    }
    pub(super) fn styled(
        &mut self,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Rc<Buffer> {
        self.styled_runs(&None, text, size, weight, style, width, &[], 1.)
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn styled_runs(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[TextRun],
        scale: f32,
    ) -> Rc<Buffer> {
        // With no styled spans, a directional label still has inline
        // fragments. Do not use its rounded buffer for editing the same text.
        use unicode_bidi::BidiClass::{AL, R, RLE, RLI, RLO};
        // An explicit RTL base can split an all-ASCII label too: neutral
        // punctuation at either edge may belong to the paragraph direction.
        let grid = if runs.is_empty()
            && (typography
                .as_ref()
                .is_some_and(|t| t.direction == Some(taffy::Direction::Rtl))
                || (!text.is_ascii()
                    && text
                        .chars()
                        .any(|c| matches!(unicode_bidi::bidi_class(c), R | AL | RLE | RLI | RLO))))
        {
            BidiGrid::Logical
        } else {
            BidiGrid::Continuous
        };
        self.cached_runs(
            typography, text, size, weight, style, width, runs, scale, grid,
        )
    }
    #[cfg(feature = "text-input")]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn field_runs(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        field: &Editor,
        scale: f32,
    ) -> Rc<Buffer> {
        self.cached_runs(
            typography,
            text,
            size,
            weight,
            style,
            width,
            &[],
            scale,
            if field.web_rows.is_some() && !field.multi {
                BidiGrid::Editor
            } else {
                BidiGrid::Continuous
            },
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn cached_runs(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[TextRun],
        scale: f32,
        bidi_grid: BidiGrid,
    ) -> Rc<Buffer> {
        if runs.is_empty()
            && let Some(hit) = self.shapes.iter().rev().find(|s| {
                s.size == size
                    && s.bidi_grid == bidi_grid
                    && s.scale == scale
                    && s.weight == weight
                    && s.text == text
                    && s.typography == *typography
                    && s.style == *style
                    && s.width == width
            })
        {
            return Rc::clone(&hit.buffer);
        }
        #[cfg(feature = "window")]
        if let Some(job) = self.pending.take() {
            let start = std::time::Instant::now();
            self.system = Some(FontSystem::from_seed(Rc::unwrap_or_clone(job)));
            self.wait += start.elapsed();
        }
        let system = self.system.get_or_insert_with(FontSystem::new);
        let scaled;
        let runs = if scale != 1. && !runs.is_empty() {
            scaled = runs
                .iter()
                .cloned()
                .map(|mut r| {
                    r.size *= scale;
                    r
                })
                .collect::<Vec<_>>();
            scaled.as_slice()
        } else {
            runs
        };
        let mut build = |value: &str, style: &TextStyle| {
            let (buffer, end) = system.shape_content(
                typography.as_deref(),
                value,
                size,
                weight,
                style,
                width,
                (bidi_grid != BidiGrid::Logical).then_some(runs),
                scale,
            );
            if let Some(w) = &mut self.measure_work {
                w.shapes += 1 + usize::from(end.is_some());
            }
            (buffer, end)
        };
        let line = if style.ellipsis {
            text.lines().next().unwrap_or("")
        } else {
            text
        };
        let (mut buffer, end) = build(line, style);
        if let Some(limit) = width.filter(|_| style.ellipsis)
            && buffer.layout_runs().any(|r| r.line_w > limit)
        {
            let plain = TextStyle {
                ellipsis: false,
                ..style.clone()
            };
            buffer = Self::ellipsize(line, limit, end, |s| build(s, &plain).0);
        }
        if bidi_grid == BidiGrid::Editor {
            let grid = self.layout_grid(scale);
            for line in &mut buffer.lines {
                line.align_directional_runs(grid);
            }
        }
        let buffer = Rc::new(buffer);
        if runs.is_empty() && text.len() <= 256 {
            if self.shapes.len() == 32 {
                self.shapes.pop_front();
            }
            self.shapes.push_back(Shaped {
                bidi_grid,
                scale,
                text: text.to_owned(),
                size,
                weight,
                buffer: Rc::clone(&buffer),
                typography: typography.clone(),
                style: style.clone(),
                width,
            });
        }
        buffer
    }
    fn ellipsize(
        line: &str,
        limit: f32,
        end: Option<usize>,
        mut build: impl FnMut(&str) -> Buffer,
    ) -> Buffer {
        use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};
        let fits = |b: &Buffer| b.layout_runs().all(|r| r.line_w <= limit);
        let candidate = |i: usize| format!("{}…", &line[..i]);
        // Re-shape the visible text, including the marker, so its byte indices,
        // bidi placement and fragment widths agree with a literal ellipsis.
        if let Some(end) = end.filter(|&i| i < line.len() && line.is_char_boundary(i)) {
            let mut cursor = GraphemeCursor::new(end, line.len(), true);
            if cursor.is_boundary(line, 0) == Ok(true)
                && let Ok(Some(next)) = cursor.next_boundary(line, 0)
            {
                let visible = build(&candidate(end));
                if fits(&visible) && (next == line.len() || !fits(&build(&candidate(next)))) {
                    return visible;
                }
            }
        }
        // The native cut can differ after tab expansion, embedded bitmap
        // snapping, or a change in contextual shaping at the truncation edge.
        let ends: Vec<_> = line.grapheme_indices(true).map(|(i, _)| i).collect();
        let count = ends.partition_point(|&i| fits(&build(&candidate(i))));
        if count == 0 {
            build("")
        } else {
            build(&candidate(ends[count - 1]))
        }
    }
    // A max-content box must enclose the shaped advance. Use the next
    // 1/64 logical pixel, leaving glyph positions and metrics untouched.
    pub(super) fn intrinsic_width(advance: f32) -> f32 {
        (advance * 64.).ceil() / 64.
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn leaf_metrics(
        &mut self,
        typography: &Option<Rc<Shaping>>,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
        runs: &[TextRun],
    ) -> LeafMetrics {
        use std::hash::{Hash, Hasher};
        const CAPACITY: usize = 1024;
        // Neither the advance nor the vertical metrics of unwrapped,
        // untruncated text depend on horizontal alignment space.
        let width = width.filter(|_| style.wrap || style.ellipsis);
        let cacheable = runs.is_empty()
            && text.len() <= 128
            && style.families.len() <= 16
            && style
                .families
                .iter()
                .map(|s| s.len() + std::mem::size_of::<String>())
                .sum::<usize>()
                <= 512;
        let key = if cacheable {
            let mut h = std::hash::DefaultHasher::new();
            (
                text,
                size.to_bits(),
                weight,
                width.map(f32::to_bits),
                &style.families,
                style.line_height.map(f32::to_bits),
                style.align as u8,
                style.wrap,
                style.ellipsis,
            )
                .hash(&mut h);
            if let Some(t) = typography {
                t.language.as_ref().map(|v| v.as_str()).hash(&mut h);
                t.paragraph.is_some().hash(&mut h);
                let p = t.paragraph.unwrap_or_default();
                (
                    p.word_spacing.to_bits(),
                    p.word_break as u8,
                    p.overflow_wrap as u8,
                    p.line_break as u8,
                )
                    .hash(&mut h);
                t.underline.map(f32::to_bits).hash(&mut h);
                t.tab
                    .map(|v| match v {
                        TabSize::Spaces(x) => (0, x.to_bits()),
                        TabSize::Length(x) => (1, x.to_bits()),
                    })
                    .hash(&mut h);
                t.letter_spacing.to_bits().hash(&mut h);
                t.features.hash(&mut h);
                for (tag, value) in &t.variations {
                    (tag, value.to_bits()).hash(&mut h);
                }
            }
            let key = h.finish();
            if let Some(hit) = self.metrics.get(&key)
                && hit.text.as_ref() == text
                && hit.size == size
                && hit.weight == weight
                && hit.width == width
                && hit.typography == *typography
                && hit.style == *style
            {
                if let Some(w) = &mut self.measure_work {
                    w.hits += 1;
                }
                return hit.result;
            }
            Some(key)
        } else {
            None
        };
        if let Some(w) = &mut self.measure_work {
            if cacheable {
                w.misses += 1;
            } else {
                w.bypasses += 1;
            }
        }
        let buffer = self.styled_runs(typography, text, size, weight, style, width, runs, 1.);
        let mut m = Size::<f32>::ZERO;
        for line in buffer.layout_runs() {
            m.width = m.width.max(line.line_w);
            m.height += line.line_height;
        }
        m.width = Self::intrinsic_width(m.width);
        m.height = m.height.ceil();
        let mut first = None;
        let mut last = None;
        for run in aligned_runs(&buffer, 1.) {
            first.get_or_insert(run.line_y);
            last = Some(run.line_y);
        }
        let result = LeafMetrics {
            size: m,
            first,
            last,
        };
        if let Some(key) = key {
            if self.metrics.len() == CAPACITY {
                if let Some(w) = &mut self.measure_work {
                    w.evictions += 1;
                }
                self.metrics.remove(&self.metric_order.pop_front().unwrap());
            }
            if self
                .metrics
                .insert(
                    key,
                    MetricEntry {
                        text: text.into(),
                        size,
                        weight,
                        typography: typography.clone(),
                        style: style.clone(),
                        width,
                        result,
                    },
                )
                .is_none()
            {
                self.metric_order.push_back(key);
            }
        }
        result
    }
    pub(super) fn measure(&mut self, v: &Visual) -> Size<f32> {
        match v {
            Visual::Text(text, size, w, _) => {
                self.leaf_metrics(&None, text, *size, *w, &TextStyle::default(), None, &[])
                    .size
            }
            Visual::Picture(image) => {
                let [width, height] = image.intrinsic_size();
                Size { width, height }
            }
            _ => Size::ZERO,
        }
    }
}
impl Scene {
    /// Register an application face in this scene. Repeating an association is a no-op.
    pub fn register_font(
        &mut self,
        family: &str,
        face: &super::Typeface,
    ) -> Result<(), super::Error> {
        self.change_font(family, face, true).map(|_| ())
    }

    /// Remove this exact association, retaining other aliases and other scenes.
    pub fn unregister_font(
        &mut self,
        family: &str,
        face: &super::Typeface,
    ) -> Result<bool, super::Error> {
        self.change_font(family, face, false)
    }

    fn change_font(
        &mut self,
        family: &str,
        face: &super::Typeface,
        add: bool,
    ) -> Result<bool, super::Error> {
        let family = family.trim();
        if family.is_empty() || family.contains('\0') {
            return Err(super::Error::Invalid);
        }
        if !add && self.fonts.system.is_none() {
            return Ok(false);
        }
        if !self
            .fonts
            .system
            .get_or_insert_with(FontSystem::new)
            .change_face(family, face, add)
        {
            return Ok(false);
        }
        #[cfg(feature = "window")]
        {
            self.fonts.pending = None;
        }
        self.retained = Default::default();
        self.clear_text_entries();
        // Inline runs, editor metrics and wrapped ancestors can all depend on the changed face.
        for (&id, node) in &mut self.nodes {
            node.clear_layer();
            node.clipped_branch = false;
            node.intrinsic = super::Intrinsic::Empty;
            node.flow = None;
            #[cfg(feature = "text-input")]
            if let Some(editor) = &mut node.editor {
                editor.stops.clear();
            }
            self.layout.mark_dirty(id).unwrap();
        }
        self.dirty.invalidate();
        self.invalidate_layers();
        Ok(true)
    }

    /// Start discovery while the native host is opening. Empty windows stay lazy.
    #[cfg(feature = "window")]
    pub(crate) fn warm_fonts(&mut self) {
        if self.fonts.system.is_none()
            && self.fonts.pending.is_none()
            && self
                .nodes
                .values()
                .any(|n| matches!(&n.visual, Visual::Text(s,..) if !s.is_empty()) || n.has_editor())
        {
            // SkFontMgr stays on its owning UI thread. Overlapping window
            // warmups share a seed, never mutable paragraph or glyph caches.
            std::thread_local! {
                static ACTIVE:std::cell::RefCell<std::rc::Weak<skia_safe::FontMgr>>=const {std::cell::RefCell::new(std::rc::Weak::new())};
            }
            self.fonts.pending = Some(ACTIVE.with(|slot| {
                if let Some(existing) = slot.borrow().upgrade() {
                    return existing;
                }
                let pool = Rc::new(super::text::system_manager());
                *slot.borrow_mut() = Rc::downgrade(&pool);
                pool
            }));
        }
    }
    /// Byte limit for reusable Skia label runs. Zero disables recycling.
    pub fn set_label_reuse_budget(&mut self, bytes: usize) {
        self.fonts.sk_runs.set_budget(bytes);
    }
    /// Estimated run and key payload, excluding global Skia caches.
    pub fn recycled_label_bytes(&self) -> usize {
        self.fonts.sk_runs.bytes()
    }
    /// Discard derived scene rasters, text metrics and glyph caches on memory pressure.
    /// Registered fonts, live images and GPU device resources are unaffected.
    pub fn trim_window_caches(&mut self) {
        // Only derived data owned by this scene. Other windows may still
        // need shared image sources, font registrations and device objects.

        {
            self.retained = Default::default();
            self.invalidate_layers();
        }
        for n in self.nodes.values_mut() {
            n.clear_layer();
        }
        self.gradients = Default::default();
        self.clear_text_entries();
    }
    pub(super) fn text_entries(&self) -> usize {
        let (layouts, glyphs) = self.text_cache_entries();
        layouts + glyphs + self.fonts.metrics.len()
    }
    pub(super) fn trim_text_entries(&mut self, limit: usize) {
        if self.text_entries() > limit {
            self.clear_text_entries()
        }
    }
    fn clear_text_entries(&mut self) {
        #[cfg(feature = "large-editor")]
        for n in self.nodes.values_mut() {
            if let Some(rows) = n.editor.as_mut().and_then(|e| e.window.as_mut()) {
                rows.wraps = WrapIndex::default();
            }
        }
        self.fonts.sk_runs.clear();
        if let Some(fonts) = self.fonts.system.as_mut() {
            fonts.context.collection().paragraph_cache_mut().reset();
        }
        self.fonts.shapes = Default::default();
        self.fonts.metrics = Default::default();
        self.fonts.metric_order = Default::default();
    }
    /// Cached short layouts and glyph placements, excluding process-wide cache entries.
    pub fn text_cache_entries(&self) -> (usize, usize) {
        let count = self.fonts.sk_runs.glyphs();
        (self.fonts.shapes.len(), count)
    }
    #[cfg(windows)]
    fn opaque_insets(&self, node: &Node, radius: f32, edges: [f32; 4]) -> [f32; 4] {
        let radii = if node.decoration.radii == [0.; 4] {
            [radius; 4]
        } else {
            node.decoration.radii
        };
        let [a, b, c, d] = normalize_corners(edges, radii.map(|v| v * self.scale));
        [a.max(d), a.max(b), b.max(c), c.max(d)].map(|r| r * (1. - std::f32::consts::FRAC_1_SQRT_2))
    }

    // Compare inscribed backgrounds after rounding each corner inset
    // inward in logical units, before rasterization.
    #[cfg(windows)]
    fn opaque_area(&self, node: &Node, radius: f32, rect: Rect) -> u64 {
        if node.background_clip != BackgroundClip::BorderBox {
            return 0;
        }
        let [l, t, r, b] = rect.edges();
        let [left, top, right, bottom] = self
            .opaque_insets(node, radius, rect.edges().map(|v| v as f32))
            .map(|v| ((v / self.scale).ceil() * self.scale).ceil() as u32);
        u64::from(r.abs_diff(l).saturating_sub(left).saturating_sub(right))
            * u64::from(b.abs_diff(t).saturating_sub(top).saturating_sub(bottom))
    }
    #[cfg(all(windows, feature = "text-input"))]
    fn foreground_area(rect: Rect) -> f64 {
        let [l, t, r, b] = rect.edges();
        f64::from(r.abs_diff(l)) * f64::from(b.abs_diff(t))
    }

    // The focus outline paints after the composited caret. Later positioned
    // backgrounds can join that foreground. A rounded overflow clip splits
    // child ink from its fill, so it can only use the retained opaque backing.
    #[cfg(all(windows, feature = "text-input"))]
    fn clipped_caret_labels(&mut self, start: usize, end: usize, mut bounds: Rect, budget: f64) {
        let mut backing: Option<(Rect, u64)> = None;
        let prefer_lcd = self.prefers_lcd();
        let mut uncovered = false;
        let first = self.overlay_labels.len();
        let mut skip = start;
        for (i, d) in self.list[..end].iter().enumerate().skip(start) {
            if i < skip {
                continue;
            }
            let n = &self.nodes[&d.node.1];
            if n.transformed
                || n.opacity != 1.
                || n.z_index != 0
                || self.compositing_hints.contains(&d.node)
                || self.has_fields(d.node)
                || self.popup.iter().any(|p| p.root == d.node)
            {
                skip = n.end;
                continue;
            }
            let Visual::Panel(c, radius) = n.visual else {
                continue;
            };
            if !n.positioned_paint
                || n.gradient.is_some()
                || d.bounds.intersection(d.clip) != Some(d.bounds)
            {
                continue;
            }
            let rect = d.bounds;
            let merged = bounds.bounding_box(rect);
            let area = Self::foreground_area;
            if area(merged) - area(bounds) - area(rect) > budget {
                skip = n.end;
                continue;
            }
            bounds = merged;
            let size = if alpha(c) == 255 {
                self.opaque_area(n, radius, rect)
            } else {
                0
            };
            let covered = size > backing.map_or(0, |(_, largest)| largest);
            if (!prefer_lcd || !covered)
                && backing.is_none_or(|(prev, _)| prev.intersection(rect).is_none())
                && n.clip_children
                && (radius > 0. || n.decoration.radii.iter().any(|&r| r > 0.))
                && let Some(children) = self.list.get(i + 1..n.end)
            {
                // Empty flow wrappers have no paint of their own. Skip the
                // entire subtree at a new clip, backing or layer boundary.
                let mut next = i + 1;
                for (index, child) in children.iter().enumerate() {
                    if index + i + 1 < next {
                        continue;
                    }
                    let label = &self.nodes[&child.node.1];
                    if label.has_editor()
                        || label.transformed
                        || label.opacity != 1.
                        || label.z_index != 0
                        || label.clip_children
                        || label.positioned_paint
                        || self.compositing_hints.contains(&child.node)
                        || self.has_fields(child.node)
                        || !matches!(label.visual, Visual::Empty | Visual::Text(..))
                    {
                        next = label.end;
                        continue;
                    }
                    if matches!(&label.visual, Visual::Text(t, ..) if !t.is_empty())
                        && child.bounds.intersection(child.clip) == Some(child.bounds)
                    {
                        self.overlay_labels.push(child.node);
                        uncovered |= !covered;
                    }
                }
            }
            if covered {
                backing = Some((rect, size));
            }
            // A positioned panel's own contents share its paint sequence.
            if alpha(c) == 255 {
                skip = n.end;
            }
        }
        // When compositing takes priority all the clipped runs remain in
        // one layer. One uncovered glyph run rules out LCD for the layer.
        if !uncovered {
            self.overlay_labels.truncate(first);
        }
    }

    #[cfg(windows)]
    fn prefers_lcd(&self) -> bool {
        // WidgetBase::ComputeLCDTextPreference prioritizes compositing at high DPI.
        self.scale < 1.5
    }

    #[cfg(windows)]
    fn overlap_text(&self, next: &mut std::collections::HashSet<Handle>) {
        if self.compositing_hints.is_empty() {
            return;
        }
        // A promoted transform separates subsequent positioned paint from normal flow.
        let mut promoted = None;
        let mut lower = None;
        let mut skip = 0;
        for (i, d) in self.list.iter().enumerate() {
            if i < skip {
                continue;
            }
            let n = &self.nodes[&d.node.1];
            if self.compositing_hints.contains(&d.node) {
                if n.visible_axes == [true; 2]
                    && let Some(p) = self.layout.parent(d.node.1)
                    && self.nodes[&p].positioned_paint
                    && !self.nodes[&p].transformed
                    && self.nodes[&p].visible_axes == [true; 2]
                    && !self.nodes[&p].clip_children
                {
                    promoted = Some(p);
                }
                lower = None;
                skip = n.end;
                continue;
            }
            // An intervening stacking context cannot be skipped when combining chunks.
            if lower.is_some()
                && (n.transformed
                    || n.opacity != 1.
                    || n.z_index < 0
                    || (n.positioned_paint && n.z_index == 0))
            {
                lower = None;
            }
            if promoted.is_none()
                || !matches!(n.visual, Visual::Panel(..))
                || n.transformed
                || n.opacity != 1.
            {
                continue;
            }
            let Some(t) = self.list.get(i + 1).filter(|t| {
                n.end == i + 2
                    && !self.nodes[&t.node.1].transformed
                    && matches!(self.nodes[&t.node.1].visual, Visual::Text(..))
            }) else {
                continue;
            };
            if n.positioned_paint && n.z_index == 0 {
                lower = Some((n.layout_bounds, t.node));
            }
            if n.z_index > 0
                && let Some((a, h)) = lower.take()
            {
                // Stay within one branch next to the higher stacking layer.
                let Some(root) = self.layout.parent(d.node.1) else {
                    continue;
                };
                let branch = |mut k| loop {
                    let parent = self.layout.parent(k)?;
                    if parent == root {
                        break Some(k);
                    }
                    let ancestor = &self.nodes[&parent];
                    if ancestor.clip_children
                        || ancestor.z_index != 0
                        || ancestor.opacity != 1.
                        || ancestor.visible_axes != [true; 2]
                        || ancestor.transformed
                    {
                        break None;
                    }
                    k = parent;
                };
                let Some(anchor) = promoted.and_then(branch) else {
                    continue;
                };
                if self.nodes[&anchor].end > i
                    || self.layout.parent(h.1).and_then(branch) != Some(anchor)
                {
                    continue;
                }
                let pad = n
                    .outer_outline
                    .map_or(0., |(w, _)| (w + n.outline_offset).max(0.));
                let [x, y, w, height] = n.layout_bounds;
                let b = [x - pad, y - pad, w + 2. * pad, height + 2. * pad];
                let span = |j: usize| (a[j] + a[j + 2]).max(b[j] + b[j + 2]) - a[j].min(b[j]);
                // Logical area includes outline ink. Below 1.5x lower text keeps LCD.
                let waste = span(0) * span(1) - a[2] * a[3] - b[2] * b[3];
                if waste > 0. && waste <= 10000. * self.scale * self.scale {
                    if !self.prefers_lcd() {
                        next.insert(h);
                    }
                    next.insert(t.node);
                }
            }
        }
    }

    #[cfg(windows)]
    fn shadow_extends_layer(&self, panel: &Node) -> bool {
        panel.local.is_some_and(|bounds| {
            panel.shadows().iter().any(|sh| {
                alpha(sh.color) != 0
                    && sh
                        .bounds(bounds, self.scale)
                        .is_some_and(|outer| outer.intersection(bounds) != Some(outer))
            })
        })
    }

    // A depth transform creates a foreground even with an identity matrix.
    // The transform is not inherited. A child opacity group can use the
    // parent's rectangular backing only while painting on the same surface.
    #[cfg(windows)]
    fn depth_text(
        &self,
        owner: Handle,
        backing: Option<Rect>,
        next: &mut std::collections::HashSet<Handle>,
        supported: &mut std::collections::HashSet<Handle>,
    ) {
        let Some(panel) = self.nodes.get(&owner.1) else {
            return;
        };
        let unmasked = |h: Handle, n: &Node| {
            !self.effects.contains_key(&h)
                && !self.polygons.contains_key(&h)
                && !self.relative_masks.contains_key(&h)
                && !self.mask_stacks.contains_key(&h)
                && !self.precise.contains_key(&h)
                && !self.relative.contains_key(&h)
                && n.radial_mask.is_none()
                && n.clip_radius == 0.
                && n.clip_ratio.is_none()
        };
        // Descendants with visible overflow can still paint after the
        // transformed owner's own border box leaves the viewport.
        if backing.is_none() && panel.visible_axes == [true; 2] && unmasked(owner, panel) {
            self.horizontal_depth_text(owner, next, unmasked);
        }
        let Some(draw) = panel.draw else { return };
        if !panel.world.is_identity() || self.has_compositing_hint(owner) || !unmasked(owner, panel)
        {
            return;
        }
        let Some(first) = self.list.iter().position(|d| d.node == owner) else {
            return;
        };
        let Some(draws) = self.list.get(first + 1..panel.end) else {
            return;
        };
        let mut groups = Vec::<(Handle, Rect, u64, Vec<Handle>)>::new();
        let mut valid = true;
        let shadow_extent = self.shadow_extends_layer(panel);
        let mut whole = matches!(panel.visual, Visual::Panel(ink,0.) if alpha(ink)==255)
            && panel.decoration.radii == [0.; 4]
            && !shadow_extent
            && panel.gradient.is_none();
        let clip = draw.clip;
        let scroll_clip = self.scrolls.contains_key(&owner)
            || self
                .layout
                .style(owner.1)
                .is_ok_and(|s| s.overflow.y == taffy::Overflow::Scroll);
        if backing.is_none() && whole && panel.opacity == 1. {
            // An independent child group owns its own proof. Don't walk
            // its labels a second time as foreground of the outer surface.
            for d in draws {
                let n = &self.nodes[&d.node.1];
                if n.compositor_opacity
                    && self.layout.parent(d.node.1) == Some(owner.1)
                    && matches!(n.visual, Visual::Empty)
                    && n.visible_axes == [false; 2]
                    && draw.bounds.intersection(d.clip) == Some(d.clip)
                    && !self.motions.static_depth_layers().any(|h| h == d.node)
                {
                    self.depth_text(d.node, Some(draw.bounds), next, supported);
                }
            }
            // A rectangular opaque surface backs normal text in its clip,
            // including positioned children that have no fill of their own.
            return;
        }
        if panel.visible_axes != [false; 2] && !shadow_extent {
            return;
        }
        // A transparent scroll clip without its own isolation can reuse
        // its opaque parent. An isolated opacity group must start afresh.
        whole |= scroll_clip
            && panel.opacity == 1.
            && backing.is_some_and(|r| r.intersection(clip) == Some(clip));
        let mut extent: Option<Rect> = None;
        let mut wrappers = std::collections::HashSet::new();
        for d in draws {
            let h = d.node;
            let item = &self.nodes[&h.1];
            if item.opacity != 1.
                || !item.world.is_identity()
                || !unmasked(h, item)
                || self.has_compositing_hint(h)
                || item.has_editor()
            {
                valid = false;
            }
            if let Visual::Text(text, ..) = &item.visual {
                if text.trim().is_empty() || d.bounds.intersection(clip).is_none() {
                    continue;
                }
                next.insert(h);
                if let Some((row, solid, _, labels)) = groups.last_mut()
                    && self.layout.parent(h.1) == Some(row.1)
                    && (whole || solid.intersection(d.bounds) == Some(d.bounds))
                {
                    labels.push(h);
                } else {
                    valid = false;
                }
                continue;
            }
            let in_stack = self
                .layout
                .parent(h.1)
                .is_some_and(|p| p == owner.1 || wrappers.contains(&p));
            // Unpainted in-flow boxes join the first foreground chunk.
            // They cannot supply a backing or split off a leading row.
            if in_stack
                && matches!(item.visual, Visual::Empty)
                && !item.positioned_paint
                && !item.clip_children
                && !item.compositor_opacity
                && item.gradient.is_none()
                && item.decoration.border.is_none()
                && item.background_image.is_none()
                && item.shadows().is_empty()
                && item.inset_shadows.is_empty()
                && !self.scrolls.contains_key(&h)
            {
                wrappers.insert(h.1);
                continue;
            }
            if let Visual::Panel(ink, radius) = item.visual
                && in_stack
                && item.positioned_paint
                && item.gradient.is_none()
                && item.decoration.radii == [item.decoration.radii[0]; 4]
                && alpha(ink) == 255
            {
                // Equal explicit corners describe the same opaque interior
                // as a uniform Panel radius. Use the same precedence as paint.
                let radius = if item.decoration.radii[0] == 0. {
                    radius
                } else {
                    item.decoration.radii[0]
                };
                let [l, t, r, b] = d.bounds.edges();
                let shorter = r.abs_diff(l).min(b.abs_diff(t));
                let radius = radius.max(0.).min(shorter as f32 * 0.5 / self.scale);
                let inset = ((radius * (1. - std::f32::consts::FRAC_1_SQRT_2)).ceil() * self.scale)
                    .ceil() as i32;
                if (inset as u32).saturating_mul(2) >= shorter {
                    valid = false;
                    continue;
                }
                let Some(solid) = Rect::new(l + inset, t + inset, r - inset, b - inset) else {
                    valid = false;
                    continue;
                };
                // A linear stack must be disjoint in paint order. Treat
                // interleaved or overlapping backing boxes conservatively.
                if extent.is_some_and(|e| e.intersection(d.bounds).is_some()) {
                    valid = false;
                }
                extent = Some(extent.map_or(d.bounds, |e| e.bounding_box(d.bounds)));
                groups.push((
                    h,
                    solid,
                    u64::from(r.abs_diff(l) - 2 * inset as u32)
                        * u64::from(b.abs_diff(t) - 2 * inset as u32),
                    Vec::new(),
                ));
            } else {
                valid = false;
            }
        }
        if !valid {
            return;
        }
        groups.retain(|(_, _, _, labels)| !labels.is_empty());
        let Some((_, first, _, _)) = groups.first() else {
            return;
        };
        let area = |rect: Rect| {
            let [a, b, c, d] = rect.edges();
            u64::from(c.abs_diff(a)) * u64::from(d.abs_diff(b))
        };
        let merged = groups.iter().skip(1).try_fold(*first, |a, (_, b, ..)| {
            let union = a.bounding_box(*b);
            (area(union) == area(a) + area(*b)).then_some(union)
        });
        whole |= groups.len() > 1 && merged.is_some();
        // A scroll clip owns the opening chunk even at zero scroll range.
        // For a plain clip the first positioned backing paints before the
        // subsequent composited foreground. Later disjoint opaque rectangles
        // replace the retained one only if strictly larger.
        let start = usize::from(!scroll_clip && wrappers.is_empty());
        let all = whole || groups[start..].windows(2).all(|p| p[0].2 < p[1].2);
        for (_, _, _, labels) in groups.into_iter().take(if all {
            usize::MAX
        } else if self.prefers_lcd() {
            start
        } else {
            0
        }) {
            for h in labels {
                next.remove(&h);
                supported.insert(h);
            }
        }
    }

    // Reserve a logical pixel of raster overhang at curved corners of the
    // inscribed opaque rectangle. Callers check layer isolation separately.
    #[cfg(windows)]
    fn opaque_text_backing(&self, parent: &Node, text: Rect) -> Option<Rect> {
        if parent.background_clip != BackgroundClip::BorderBox {
            return None;
        }
        let Visual::Panel(ink, radius) = parent.visual else {
            return None;
        };
        if alpha(ink) != 255 || parent.gradient.is_some() {
            return None;
        }
        let bounds = parent.draw?.bounds;
        let edges = bounds.edges().map(|v| v as f32);
        let [a, b, c, d] = self
            .opaque_insets(parent, radius, edges)
            .map(|v| if v > 0. { v + self.scale } else { 0. });
        let [l, t, r, bottom] = text.edges().map(|v| v as f32);
        (l >= edges[0] + a && t >= edges[1] + b && r <= edges[2] - c && bottom <= edges[3] - d)
            .then_some(bounds)
    }

    // A separately animated transform can move across later positioned
    // siblings. A clipped ancestor bounds that motion. Ordinary in-flow
    // text in the originating group remains on its original backing.
    #[cfg(windows)]
    pub(super) fn refresh_positioned_text(&mut self) {
        use std::collections::HashSet;
        let mut sources = HashMap::new();
        for h in self.motions.active_transforms() {
            let Some(n) = self.nodes.get(&h.1) else {
                continue;
            };
            if n.draw.is_none() {
                continue;
            }
            let mut id = Some(h.1);
            while let Some(k) = id {
                let node = &self.nodes[&k];
                if k != h.1 && node.visible_axes == [false; 2] {
                    break;
                }
                if node.positioned_paint {
                    sources
                        .entry(k)
                        .and_modify(|end: &mut usize| *end = (*end).min(n.end))
                        .or_insert(n.end);
                }
                id = self.layout.parent(k);
            }
        }
        let mut promoted = HashSet::new();
        // A separately composited negative layer splits the ordinary foreground
        // from the viewport background. An anchored surface intersecting that
        // foreground cannot borrow its opaque backing across the layer break.
        // Use the actual overlapping sibling, not the whole viewport.
        if !self.popup.is_empty() {
            for &layer in &self.compositing_hints {
                let Some(node) = self.nodes.get(&layer.1) else {
                    continue;
                };
                if node.z_index >= 0 || self.top_layers.contains(&layer) {
                    continue;
                }
                let Some(bounds) = node.draw.and_then(|d| d.bounds.intersection(d.clip)) else {
                    continue;
                };
                let Some(parent) = self.layout.parent(layer.1) else {
                    continue;
                };
                for sibling in self.layout.children(parent).unwrap() {
                    let peer = &self.nodes[&sibling];
                    if peer.z_index < 0 || self.top_layers.contains(&Handle(self.id, sibling)) {
                        continue;
                    }
                    let Some(area) = peer
                        .draw
                        .and_then(|d| d.bounds.intersection(d.clip))
                        .filter(|r| r.intersection(bounds).is_some())
                    else {
                        continue;
                    };
                    for popup in self.popup.iter().filter(|p| {
                        !p.modal && self.popup_contains(Handle(self.id, sibling), p.owner)
                    }) {
                        for d in &self.list {
                            let n = &self.nodes[&d.node.1];
                            if n.shadows().iter().any(|sh| alpha(sh.color) != 0)
                                && n.shadow_clip
                                    .is_some_and(|clip| clip.intersection(area).is_some())
                                && self.popup_contains(popup.root, d.node)
                            {
                                promoted.insert(d.node);
                            }
                        }
                    }
                }
            }
        }
        // Even an invisible native control contributes focus ink to the
        // composited layer bounds. Keep hit testing and layout unchanged.
        if let Some(h) = self.focused()
            && self.native_focus(h)
            && self.nodes[&h.1].opacity == 0.
            && let Some(clip) = self.nodes[&h.1].shadow_clip
            && !self.nodes[&h.1].transformed
            && let Some(outline) = self.outer_outline(h, clip)
            && let [l, t, r, b] = outline.edges
            && let Some(ink) = Rect::new(
                l.floor() as i32,
                t.floor() as i32,
                r.ceil() as i32,
                b.ceil() as i32,
            )
            .and_then(|rect| rect.intersection(clip))
        {
            let mut ancestor = self.layout.parent(h.1);
            while let Some(id) = ancestor {
                let layer = &self.nodes[&id];
                let owner = Handle(self.id, id);
                if (self.compositing_hints.contains(&owner)
                    || self.motions.sampled_opacity(owner).is_some())
                    && let Some(draw) = layer.draw
                {
                    let overflow = draw.bounds.bounding_box(ink);
                    if overflow != draw.bounds {
                        for d in self.list.iter().skip(layer.end) {
                            if self.nodes[&d.node.1].positioned_paint
                                && d.clip.intersection(overflow).is_some()
                                && d.clip.intersection(draw.bounds).is_none()
                            {
                                promoted.insert(d.node);
                            }
                        }
                    }
                    break;
                }
                ancestor = self.layout.parent(id);
            }
        }
        // An in-flow editor paints its caret before positioned descendants.
        // A later overlapping outline joins these chunks on a transparent layer,
        // including positioned descendants of earlier static siblings.
        #[cfg(feature = "text-input")]
        if let Some((end, bounds)) = self.overlay_start
            && let Some(editor) = self.focused()
        {
            let mut key = Some(editor.1);
            while let Some(id) = key {
                let ancestor = &self.nodes[&id];
                if ancestor.end == end
                    && ancestor.outer_outline.is_some()
                    && let Some(prefix) = self.list.get(..end)
                {
                    for cmd in prefix.iter().rev() {
                        if cmd.node.1 == id {
                            break;
                        }
                        let child = &self.nodes[&cmd.node.1];
                        if child.positioned_paint
                            && child.z_index >= 0
                            && cmd.bounds.intersection(bounds).is_some()
                            && self.popup_contains(Handle(self.id, id), cmd.node)
                        {
                            promoted.insert(cmd.node);
                        }
                    }
                    break;
                }
                if ancestor.positioned_paint {
                    break;
                }
                key = self.layout.parent(id);
            }
        }
        // An anchored surface overlapping a composited caret foreground
        // is painted onto a transparent layer even without will-change.
        #[cfg(feature = "text-input")]
        if let Some((start, bounds)) = self.overlay_start
            && !self.popup.is_empty()
        {
            for d in self.list.iter().skip(start) {
                let n = &self.nodes[&d.node.1];
                if !n.shadows().is_empty()
                    && n.shadow_clip
                        .is_some_and(|r| r.intersection(bounds).is_some())
                    && self
                        .popup
                        .iter()
                        .any(|p| !p.modal && self.popup_contains(p.root, d.node))
                {
                    promoted.insert(d.node);
                }
            }
        }
        #[cfg(feature = "text-input")]
        let caret_labels = self.overlay_labels.as_slice();
        #[cfg(not(feature = "text-input"))]
        let caret_labels: &[Handle] = &[];
        let mut supported = std::collections::HashSet::new();
        let mut next = HashSet::new();
        self.scrolling_text(&mut next);
        if self.layer_text.is_empty()
            && next.is_empty()
            && self.motions.static_depth_layers().next().is_none()
            && self.motions.rotating_layers().next().is_none()
            && self.motions.compositing_timelines().next().is_none()
            && caret_labels.is_empty()
            && sources.is_empty()
            && self.foreground_text.is_empty()
            && self.compositing_hints.is_empty()
            && promoted.is_empty()
        {
            return;
        }
        let mut backed = HashSet::new();
        // A positioned surface may be composited by its own slide or by a
        // persistent depth transform, without an explicit will-change hint.
        // Only try a row proof in place of the usual whole-layer proof
        // when an exterior shadow extends beyond the surface's own fill.
        let moving = self
            .motions
            .compositing_timelines()
            .filter(|&h| self.motions.independent_translation(h))
            .chain(self.motions.static_depth_layers())
            .filter(|h| {
                self.nodes
                    .get(&h.1)
                    .is_some_and(|n| self.shadow_extends_layer(n))
            });
        let anchored: HashSet<_> = self
            .compositing_hints
            .iter()
            .copied()
            .chain(moving)
            .filter(|&h| {
                self.popup
                    .iter()
                    .any(|p| !p.modal && self.popup_contains(p.root, h))
            })
            .map(|h| h.1)
            .collect();
        let mut proven_surfaces = HashSet::new();
        if !self.compositing_hints.is_empty() || !promoted.is_empty() || !anchored.is_empty() {
            // At LCD-preferred scales a vector viewport splits the paint
            // stream. Later opaque positioned backings can rasterize text
            // independently. An overlapping foreground joins its backing.
            // A positioned overlay can own a translated surface. A bare
            // compositing hint on an in-flow box is not such a surface.
            let split = self.prefers_lcd();
            let collect = split || !anchored.is_empty();
            #[derive(Default)]
            struct Backing {
                labels: Vec<Handle>,
                leading: bool,
                vector: Option<Rect>,
                overlap: bool,
                complex: bool,
                glyph_run: Option<Handle>,
                prefix: Option<Rect>,
                suffix: bool,
                ink: Option<Rect>,
                unproven: bool,
            }
            struct PositionedRow {
                area: u64,
                subsequence: bool,
                leading: bool,
                trailing: bool,
            }
            // A shared fractional translation rounds both draw bounds outward.
            // Touching boxes then overlap by one pixel in the damage grid but
            // remain disjoint on the layer. Never compare different grids.
            let proof_bounds = |surface: &Node, item: &Node| {
                let draw = item.draw?;
                if surface.opacity < 1. && surface.world.is_translate() {
                    if item.world != surface.world {
                        return None;
                    }
                    item.local
                } else {
                    Some(draw.bounds)
                }
            };
            // Preserve a leading opaque text backing when the rest of a
            // promoted surface splits into transparent sibling foreground.
            let mut first_ink = HashMap::new();
            let mut trailing_rows = HashSet::new();
            let mut mixed_streams = HashSet::new();
            let mut streams: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
            let mut backings: HashMap<NodeId, Backing> = HashMap::new();
            for cmd in &self.list {
                let n = &self.nodes[&cmd.node.1];
                let text = matches!(n.visual, Visual::Text(..)) || n.has_editor();
                // Empty labels can still own a positioned border or an
                // inline box. Keep them in the legacy stream, but only
                // actual text participates in subsequence opacity proofs.
                let empty = matches!(&n.visual, Visual::Text(t, ..) if t.is_empty())
                    && !n.has_editor()
                    && n.prefix.is_none()
                    && n.flow.is_none()
                    && n.inline_flow.is_none()
                    && n.runs.iter().all(|run| run.text.is_empty())
                    && !self.formatting.lines.contains_key(&cmd.node.1);
                let vector = Self::vector_viewport(&n.visual);
                if !text && !(collect && (vector || n.positioned_paint)) {
                    continue;
                }
                let mut key = Some(cmd.node.1);
                let mut backing = None;
                let mut solid = None;
                let mut positioned_row = None;
                let mut positioned_backing = false;
                let mut isolated = false;
                while let Some(id) = key {
                    let part = &self.nodes[&id];
                    let handle = Handle(self.id, id);
                    isolated |= part.radial_mask.is_some()
                        || self.effects.contains_key(&handle)
                        || self.polygons.contains_key(&handle)
                        || part.world.sx != 1.
                        || part.world.sy != 1.
                        || part.world.kx != 0.
                        || part.world.ky != 0.;
                    // Descendant opacity breaks the backing proof. The surface's
                    // own animated alpha is applied after its children are painted.
                    let content_isolated = isolated;
                    isolated |= part.opacity != 1.;
                    if self.compositing_hints.contains(&handle)
                        || promoted.contains(&handle)
                        || anchored.contains(&id)
                    {
                        // A scrolling hint can supply its own opaque text backing.
                        // A configured but empty scroll range cannot split the layer.
                        let owner = Handle(self.id, id);
                        let panel = &self.nodes[&id];
                        // A positioned paint chunk may retain a local opaque text backing.
                        if split
                            && text
                            && !isolated
                            && positioned_backing
                            // An outer shadow extending the layer beyond its opaque backing
                            // requires grayscale text on the translucent surface.
                            // Determine layer opacity before viewport clipping.
                            // shadow_clip only describes visible damage.
                            && !self.shadow_extends_layer(panel)
                            && !promoted.contains(&owner)
                        {
                            break;
                        }
                        // A single opaque descendant spanning the clipped layer supplies
                        // a backing even when its own container is transparent.
                        if text
                            && !isolated
                            && !promoted.contains(&owner)
                            // The root always fills the viewport. A matching descendant
                            // rectangle alone does not establish an isolated clip there.
                            && (id != self.root || panel.clip_children)
                            && panel.visible_axes == [false; 2]
                            && solid.is_some()
                            && solid == panel.draw.map(|d| d.bounds)
                        {
                            break;
                        }
                        if id != cmd.node.1
                            && (self.scroll_range(owner).is_some_and(|(_, max)| max > 0.)
                                || self
                                    .horizontal_range(owner)
                                    .is_some_and(|(_, max)| max > 0.))
                            && matches!(panel.visual, Visual::Panel(ink, _) if alpha(ink) == 255)
                            && panel.opacity == 1.
                            && panel.gradient.is_none()
                            && panel.radial_mask.is_none()
                            && !self.effects.contains_key(&owner)
                        {
                            break;
                        }
                        if text {
                            // A transform isolates its own foreground. Earlier text on
                            // the same opaque backing stays in the base layer.
                            if backing
                                .and_then(|bg| sources.get(&bg))
                                .is_some_and(|&end| n.end < end)
                            {
                                backed.insert(cmd.node);
                            } else {
                                next.insert(cmd.node);
                            }
                        }
                        if split && promoted.contains(&owner) && ((text && !empty) || vector) {
                            let plain = text && !isolated && !n.has_editor();
                            let first = first_ink.entry(id).or_insert_with(|| {
                                let row = backing?;
                                (plain
                                    && positioned_row == Some(row)
                                    && solid.is_some()
                                    && solid == self.nodes[&row].draw.map(|d| d.bounds))
                                .then_some((row, cmd.node))
                            });
                            if let Some((row, _)) = *first
                                && plain
                                && backing.is_none()
                                && let Some(other) = positioned_row
                                && self.layout.parent(row) == self.layout.parent(other)
                                && let (Some(a), Some(b)) =
                                    (self.nodes[&row].draw, self.nodes[&other].draw)
                                && a.bounds.intersection(b.bounds).is_none()
                            {
                                trailing_rows.insert(id);
                            }
                        }
                        if (split || anchored.contains(&id))
                            && backing.is_none()
                            && ((text && !empty) || vector)
                        {
                            mixed_streams.insert(id);
                        }
                        if (split || anchored.contains(&id))
                            && let Some(bg) = backing
                        {
                            let chunk = backings.entry(bg).or_insert_with(|| {
                                streams.entry(id).or_default().push(bg);
                                Backing::default()
                            });
                            if text {
                                if !empty {
                                    chunk.complex |=
                                        isolated || n.has_editor() || chunk.glyph_run.is_some();
                                    if anchored.contains(&id) {
                                        // Several disjoint labels may share a single backing.
                                        // Reject an off-edge run, interleaved viewports,
                                        // or a second opaque source inside the row.
                                        let rect = self.nodes[&bg].draw.map(|d| d.bounds);
                                        let bounds = proof_bounds(panel, n);
                                        chunk.unproven |= content_isolated
                                            || bounds.is_none()
                                            || n.has_editor()
                                            || chunk.suffix
                                            || rect.is_none()
                                            || solid != rect;
                                        if let Some(bounds) = bounds {
                                            chunk.unproven |= chunk.ink.is_some_and(|ink| {
                                                ink.intersection(bounds).is_some()
                                            });
                                            chunk.ink = Some(
                                                chunk
                                                    .ink
                                                    .map_or(bounds, |r| r.bounding_box(bounds)),
                                            );
                                        }
                                    }
                                    chunk.glyph_run = Some(cmd.node);
                                }
                                chunk.labels.push(cmd.node);
                            }
                            if vector {
                                if chunk.glyph_run.is_none() {
                                    chunk.unproven |= chunk.prefix.replace(cmd.bounds).is_some();
                                } else {
                                    chunk.unproven |= chunk.suffix;
                                    chunk.suffix = true;
                                }
                                chunk.leading |= chunk.labels.is_empty();
                                chunk.vector = Some(cmd.bounds);
                            } else if n.positioned_paint
                                && bg != cmd.node.1
                                && !chunk.labels.is_empty()
                            {
                                let backing_rect = chunk
                                    .vector
                                    .or_else(|| self.nodes[&bg].draw.map(|d| d.bounds));
                                chunk.overlap |= backing_rect
                                    .is_some_and(|r| r.intersection(cmd.bounds).is_some());
                            }
                        }
                        break;
                    }
                    let parent = &self.nodes[&id];
                    if parent.positioned_paint {
                        positioned_row.get_or_insert(id);
                    }
                    positioned_backing |=
                        solid.is_some() && parent.positioned_paint && backing.is_none();
                    if text {
                        solid = self.opaque_text_backing(parent, cmd.bounds).or(solid);
                    }

                    if (collect || !sources.is_empty())
                        && backing.is_none()
                        && parent.positioned_paint
                        && matches!(parent.visual,Visual::Panel(ink,_) if alpha(ink)==255)
                        && parent.opacity == 1.
                        && parent.gradient.is_none()
                    {
                        backing = Some(id);
                    }
                    key = self.layout.parent(id);
                }
            }
            for (&owner, stream) in &streams {
                if let [row] = stream.as_slice()
                    && trailing_rows.contains(&owner)
                    && let Some(Some((bg, label))) = first_ink.get(&owner)
                    && bg == row
                    && !backings[row].complex
                    && backings[row].vector.is_none()
                    && next.remove(label)
                    && !sources.is_empty()
                {
                    backed.insert(*label);
                }
                let mut vector_rows = stream
                    .iter()
                    .map(|k| &backings[k])
                    .filter(|row| row.vector.is_some());
                let vector_row = vector_rows.next();
                // The prefix separates the glyphs from their backing. The suffix
                // starts a new chunk which can independently retain LCD below
                // the high-density threshold. Neither split changes paint order.
                let split_around_text =
                    split && vector_row.is_some_and(|row| row.prefix.is_some() && row.suffix);
                let panel = &self.nodes[&owner];
                let translated = anchored.contains(&owner)
                    && !promoted.contains(&Handle(self.id, owner))
                    // Group alpha is applied after the individual backings.
                    // A single trailing vector can terminate a text chunk
                    // without separating earlier ink from its own backing.
                    && (panel.opacity == 1.
                        || (vector_row.is_none_or(|row| row.suffix && !row.leading)
                            && panel.opacity > 0.
                            && panel.compositor_opacity
                            && panel.transformed
                            && panel.world.is_translate()
                            && self.motions.sampled_opacity(Handle(self.id, owner)).is_some()))
                    && vector_row.is_none_or(|row| row.prefix.is_none() || split_around_text)
                    && vector_rows.next().is_none()
                    && stream.iter().all(|k| {
                        let chunk = &backings[k];
                        !chunk.unproven
                            && chunk.ink.is_some_and(|ink| {
                                chunk.vector.is_none_or(|v| v.intersection(ink).is_none())
                                    && chunk.prefix.is_none_or(|v| v.intersection(ink).is_none())
                            })
                    });
                let split_vector = vector_row.filter(|_| split);
                if split_vector.is_none() && !translated {
                    continue;
                }
                // A promoted surface with a sequence of sibling backings
                // can retain opaque text chunks independently of the root.
                // Keep display-list order, including reversed flex order.
                let sibling_chunks = || -> Option<Vec<PositionedRow>> {
                    use taffy::TraversePartialTree;
                    if owner == self.root
                        || stream.len() < 2
                        || mixed_streams.contains(&owner)
                        || (!translated
                            && !self.compositing_hints.contains(&Handle(self.id, owner)))
                    {
                        return None;
                    }
                    let mut parent = None;
                    let mut rows = Vec::with_capacity(stream.len());
                    let mut previous: Option<Rect> = None;
                    let mut pending = Vec::new();
                    for key in stream {
                        let chunk = &backings[key];
                        let row = &self.nodes[key];
                        let rect = proof_bounds(panel, row)?;
                        // A positioned backing and its vector viewport form
                        // two paint layers inside a positioned wrapper. Plain
                        // text siblings must still share a direct parent.
                        let (container, boundary) = if translated && chunk.vector.is_some() {
                            self.vector_backing_parent(*key, owner)?
                        } else {
                            (self.layout.parent(*key)?, false)
                        };
                        if *parent.get_or_insert(container) != container
                            || (chunk.complex && !translated)
                            || row.radial_mask.is_some()
                            || previous.is_some_and(|r| r.intersection(rect).is_some())
                        {
                            return None;
                        }
                        previous = Some(previous.map_or(rect, |r| r.bounding_box(rect)));
                        let label = proof_bounds(panel, &self.nodes[&chunk.glyph_run?.1])?;
                        if rect.intersection(label) != Some(label) {
                            return None;
                        }
                        // Subsequence boundaries depend on paint-layer
                        // descendants, even when they have no visible ink.
                        // A display:none subtree contributes no boxes.
                        let mut layers = 0;
                        let separate_ends =
                            translated && split_around_text && chunk.vector.is_some();
                        let mut vectors = 0;
                        pending.extend(self.layout.child_ids(*key));
                        while let Some(child) = pending.pop() {
                            if self.layout.style(child).ok()?.display == taffy::Display::None {
                                continue;
                            }
                            let item = self.nodes.get(&child)?;
                            let viewport = Self::vector_viewport(&item.visual);
                            if viewport && (!separate_ends || item.visible) {
                                vectors += 1;
                                if vectors > 1 + usize::from(separate_ends) {
                                    return None;
                                }
                            }
                            if viewport || item.positioned_paint {
                                layers += 1;
                            }
                            pending.extend(self.layout.child_ids(child));
                        }
                        let [l, t, r, b] = rect.edges();
                        let area = if vector_row.is_none() {
                            if vectors != 0 || layers >= 2 {
                                return None;
                            }
                            let Visual::Panel(_, radius) = row.visual else {
                                return None;
                            };
                            self.opaque_area(row, radius, rect)
                        } else {
                            u64::from(r.abs_diff(l)) * u64::from(b.abs_diff(t))
                        };
                        rows.push(PositionedRow {
                            area,
                            subsequence: boundary || layers >= 2,
                            leading: chunk.prefix.is_some(),
                            trailing: chunk.suffix,
                        });
                    }
                    Some(rows)
                };
                if let Some(rows) = sibling_chunks() {
                    // One unbacked glyph run disables LCD for its entire
                    // chunk. Disjoint fills replace the known opaque rect
                    // only when strictly larger, with ties keeping the first.
                    let mut covered = Vec::new();
                    let mut resolve = |start: usize, end: usize| {
                        let mut largest = 0;
                        for row in &rows[start..end] {
                            if row.leading || row.area <= largest {
                                return;
                            }
                            largest = row.area;
                        }
                        covered.extend_from_slice(&stream[start..end]);
                    };
                    let mut start = 0;
                    let mut after_vector = false;
                    for (i, row) in rows.iter().enumerate() {
                        let cut = row.subsequence || after_vector;
                        after_vector = row.trailing;
                        if cut || row.leading {
                            resolve(start, i);
                            start = i;
                        }
                        if cut || row.trailing {
                            resolve(start, i + 1);
                            start = i + 1;
                        }
                    }
                    resolve(start, stream.len());
                    // At high density the compositor keeps one surface,
                    // so every text chunk must prove opaque coverage. At
                    // low density individually backed chunks can split.
                    if translated
                        && (covered.len() == stream.len()
                            || split_vector.is_some_and(|row| row.suffix))
                    {
                        proven_surfaces.insert(Handle(self.id, owner));
                        for key in &covered {
                            for label in &backings[key].labels {
                                if panel.opacity < 1. && translated {
                                    supported.insert(*label);
                                }
                                if next.remove(label) && !sources.is_empty() {
                                    backed.insert(*label);
                                }
                            }
                        }
                        continue;
                    }
                    if split_vector.is_some() && !stream.iter().any(|k| backings[k].complex) {
                        for key in covered {
                            if let Some(label) = backings[&key].glyph_run
                                && next.remove(&label)
                                && !sources.is_empty()
                            {
                                backed.insert(label);
                            }
                        }
                        continue;
                    }
                }
                let Some(vector_row) = split_vector else {
                    continue;
                };
                // A vector before the first glyph separates it from its opaque
                // backing. Retain an already opaque leading run independently.
                // Adjacent, disjoint trailing viewports split the transparent
                // foreground into independent runs. Each run can retain its
                // positioned opaque backing on both sides of the split.
                let trailing = |k: &NodeId| {
                    let chunk = &backings[k];
                    chunk
                        .vector
                        .filter(|_| !chunk.leading && !chunk.labels.is_empty())
                };
                // The positioned pass resolves separate foreground chunks.
                // A completed timeline must not flatten that decision again.
                if anchored.contains(&owner)
                    && panel.opacity == 1.
                    && !mixed_streams.contains(&owner)
                    && stream.iter().all(|k| {
                        let row = &backings[k];
                        !row.unproven
                            && !row.complex
                            && row.ink.is_some_and(|ink| {
                                row.vector.is_none_or(|v| v.intersection(ink).is_none())
                                    && row.prefix.is_none_or(|v| v.intersection(ink).is_none())
                            })
                    })
                {
                    proven_surfaces.insert(Handle(self.id, owner));
                }
                let mut independent = false;
                let mut opaque = vector_row.leading;
                let mut split_seen = false;
                let mut prior_text = false;
                let mut foreground = None;
                for (index, key) in stream.iter().enumerate() {
                    if let Some(current) = trailing(key)
                        && let Some(next) = stream.get(index + 1).and_then(trailing)
                        && current.intersection(next).is_none()
                    {
                        opaque = true;
                        independent = true;
                    }
                    let chunk = &backings[key];
                    split_seen |= chunk.vector.is_some();
                    let rect = self.nodes[key].draw.map(|d| d.bounds);
                    let area = rect.map_or(0, |r| {
                        let [x, y, right, bottom] = r.edges();
                        u64::from(right.abs_diff(x)) * u64::from(bottom.abs_diff(y))
                    });
                    // A split foreground retains its largest opaque rectangle.
                    // Equal areas keep the earlier backing. Only glyph boxes
                    // covered by the new winner can use subpixel coverage.
                    let replaces = chunk.leading && foreground.is_some_and(|old| area > old);
                    if chunk.leading {
                        opaque = false;
                    } else if chunk.overlap && split_seen {
                        opaque = true;
                        foreground = Some(0);
                    }
                    if opaque || replaces {
                        for label in &chunk.labels {
                            let covered = opaque
                                || self.nodes[&label.1].draw.is_some_and(|d| {
                                    rect.and_then(|r| r.intersection(d.bounds)) == Some(d.bounds)
                                });
                            if covered && next.remove(label) && !sources.is_empty() {
                                backed.insert(*label);
                            }
                        }
                    }
                    if independent && chunk.vector.is_none() && !chunk.labels.is_empty() {
                        // The first uninterrupted text backing after a split
                        // starts a new largest-opaque-rectangle comparison.
                        foreground.get_or_insert(area);
                    }
                    foreground = foreground.map(|old| area.max(old));
                    if chunk.vector.is_some() {
                        foreground = None;
                        // A trailing viewport ends a backed text run. A leading
                        // viewport leaves transparent foreground until an
                        // overlapping paint separates it from earlier text.
                        opaque = !chunk.leading || (chunk.overlap && prior_text) || independent;
                        if chunk.leading {
                            independent = false;
                        }
                    }
                    prior_text |= !chunk.labels.is_empty();
                }
            }
        }
        if !sources.is_empty() {
            let mut active = HashMap::new();
            for cmd in &self.list {
                let key = cmd.node.1;
                if sources.contains_key(&key)
                    && let Some(parent) = self.layout.parent(key)
                {
                    active.entry(parent).or_insert(key);
                }
                if active.is_empty()
                    || backed.contains(&cmd.node)
                    || !matches!(self.nodes[&key].visual, Visual::Text(..))
                {
                    continue;
                }
                let mut k = key;
                while let Some(parent) = self.layout.parent(k) {
                    let n = &self.nodes[&k];
                    if matches!(n.visual,Visual::Panel(ink,0.) if alpha(ink)==255)
                        && n.opacity == 1.
                        && n.gradient.is_none()
                        && n.decoration.radii == [0.; 4]
                        && n.draw
                            .is_some_and(|d| d.bounds.intersection(cmd.bounds) == Some(cmd.bounds))
                    {
                        break;
                    }
                    if n.positioned_paint && active.get(&parent).is_some_and(|first| *first != k) {
                        next.insert(cmd.node);
                        break;
                    }
                    k = parent;
                }
            }
        }
        for h in self.motions.static_depth_layers() {
            if !proven_surfaces.contains(&h) {
                self.depth_text(h, None, &mut next, &mut supported);
            }
        }
        self.timed_text(&mut next, &proven_surfaces);
        self.rotation_overlap_text(&mut next);
        self.overlap_text(&mut next);
        next.extend(caret_labels.iter().copied());
        supported.retain(|h| !next.contains(h));
        for h in self.layer_text.symmetric_difference(&supported) {
            if let Some(d) = self.nodes.get(&h.1).and_then(|n| n.draw) {
                self.damage.invalidate(d.clip);
            }
        }
        self.layer_text = supported;
        for h in self.foreground_text.symmetric_difference(&next) {
            if let Some(n) = self.nodes.get_mut(&h.1) {
                n.gray_foreground = next.contains(h);
                if n.has_editor() {
                    n.clear_layer();
                }
                if let Some(draw) = n.draw {
                    self.damage.invalidate(draw.clip);
                }
            }
        }
        self.foreground_text = next;
    }

    #[cfg(windows)]
    fn vector_viewport(visual: &Visual) -> bool {
        match visual {
            Visual::Vector(_) => true,
            #[cfg(feature = "svg")]
            Visual::Picture(image) => matches!(image.0.as_ref(), Source::Vector(..)),
            _ => false,
        }
    }
    #[cfg(all(windows, feature = "text-input"))]
    fn caret_line(
        fonts: &mut Fonts,
        scale: f32,
        n: &Node,
        cmd: &Draw,
        clip: Rect,
    ) -> Option<(Rect, Rect)> {
        let e = n.editor.as_ref()?;
        if e.multi || e.is_password() || e.composing() {
            return None;
        }
        let text = if e.text().is_empty() {
            e.placeholder.as_ref().map_or("", |v| v.0.as_str())
        } else {
            e.text()
        };
        let (size, weight) = e.font();
        let [l, t, r, b] = cmd.bounds.edges();
        let [pl, pt, pr, pb] = e.padding(scale);
        if text.is_empty() {
            return None;
        }
        let buf = fonts.field_runs(
            &n.typography,
            text,
            size * scale,
            weight,
            &n.text_style,
            None,
            e,
            scale,
        );
        if let Some(run) = buf.layout_runs().next() {
            let w = run.line_w;
            let h = n
                .text_style
                .line_height
                .map_or(run.line_height, |h| h * scale);
            let x = l as f32
                + pl
                + e.offset(
                    n.text_style.align,
                    (r - l) as f32 - pl - pr,
                    w,
                    fonts.layout_grid(scale),
                )
                - e.scroll;
            let y = t as f32 + pt + ((b - t) as f32 - pt - pb - h) * 0.5;

            let line = Rect::new(
                (l as f32 + pl).floor() as i32,
                y.floor() as i32,
                (r as f32 - pr).ceil() as i32,
                (y + h).ceil() as i32,
            )?
            .intersection(clip)?;
            let ink = Rect::new(
                x.floor() as i32,
                y.floor() as i32,
                (x + w).ceil() as i32,
                (y + h).ceil() as i32,
            )?
            .intersection(clip)?;
            return Some((ink, line));
        }
        None
    }
    #[cfg(windows)]
    #[cfg(feature = "text-input")]
    pub(super) fn refresh_caret_overlay(&mut self, layout_changed: bool) {
        // A blinking caret is composited independently. An outline painted
        // over its subtree starts a transparent foreground paint group,
        // even when the outline ink itself has zero alpha.
        let start = self.focused().and_then(|h| {
            let e = self.editor(h)?;
            // Read-only fields still have a composited caret when their
            // selection is collapsed. Painting the caret ink is independent.
            if !e.selected().is_empty() {
                return None;
            }
            let clip = self.nodes[&h.1].draw?.clip;
            let mut id = Some(h.1);
            while let Some(k) = id {
                let n = &self.nodes[&k];
                if let Some((width, _)) = n.outer_outline
                    && let Some(draw) = n.draw
                    && draw.bounds.intersection(clip).is_some()
                {
                    let margin = ((width + n.outline_offset) * self.scale).ceil() as i32;
                    let [x, y, r, b] = draw.bounds.edges();
                    let bounds = Rect::new(
                        x.saturating_sub(margin),
                        y.saturating_sub(margin),
                        r.saturating_add(margin),
                        b.saturating_add(margin),
                    )?;
                    // A lost anchor or hint can shorten the list after collect.
                    // Treat a stale range as no foreground, including cache cleanup.
                    return (n.end <= self.list.len()).then_some((n.end, bounds));
                }
                id = self.layout.parent(k);
            }
            None
        });
        if self.overlay_start == start
            && (start.is_none() || (!layout_changed && self.damage.pending().is_none()))
        {
            return;
        }
        self.overlay_start = start;
        self.overlay_editors.clear();
        self.overlay_labels.clear();
        // Track the largest continuous opaque backing independently from
        // paint bounds. A smaller disjoint fill cannot extend that backing.
        struct Group {
            bounds: Rect,
            with_labels: Option<Rect>,
            opaque: f64,
            lcd: Option<bool>,
        }
        let mut prior = Vec::new();
        let mut continuations = Vec::new();
        let mut groups = Vec::new();
        if let Some((_, bounds)) = start {
            groups.push(Group {
                bounds,
                with_labels: None,
                opaque: 0.,
                lcd: None,
            });
        }
        let area = Self::foreground_area;
        // PendingLayer::CanMerge uses logical area and a DPR-squared
        // tolerance. The rectangles here are already in physical pixels.
        let budget = 10000. * f64::from(self.scale).powi(4);
        let prefer_lcd = self.prefers_lcd();
        // At high density the merged editors share one pending foreground.
        // An uncovered later run also disqualifies the earlier glyphs.
        let mut retain_lcd = !prefer_lcd;
        let fits = |a: Rect, b: Rect| area(a.bounding_box(b)) - area(a) - area(b) <= budget;
        for (i, cmd) in self.list.iter().enumerate() {
            let n = &self.nodes[&cmd.node.1];
            let Some(e) = &n.editor else { continue };
            if start.is_some_and(|(s, _)| i >= s)
                && let Some(clip) = cmd.bounds.intersection(cmd.clip)
            {
                let parent = self
                    .layout
                    .parent(cmd.node.1)
                    .and_then(|k| self.nodes.get(&k));
                let backing = parent.filter(|p| {
                    matches!(p.visual, Visual::Panel(_, _))
                        && !p.transformed
                        && p.draw
                            .is_some_and(|d| d.bounds.intersection(clip) == Some(clip))
                });
                let guest = backing
                    .and_then(|p| p.draw)
                    .and_then(|d| d.bounds.intersection(d.clip))
                    .unwrap_or(clip);
                let opaque = backing.is_some_and(|p| {
                    let Visual::Panel(c, radius) = p.visual else {
                        return false;
                    };
                    if alpha(c) != 255 || p.opacity != 1. || p.gradient.is_some() {
                        return false;
                    }
                    // A scrolling multiline text chunk can touch every edge
                    // of its viewport, including transparent rounded corners.
                    if !e.multi {
                        // A translucent border on a rounded box clips the backing
                        // separately. It cannot establish an opaque text layer.
                        if radius > 0. || p.decoration.radii.iter().any(|&r| r > 0.) {
                            let border = self.layout.layout(p.draw.unwrap().node.1).unwrap().border;
                            let colors = p
                                .border_colors
                                .unwrap_or([p.decoration.border.unwrap_or(Ink::Rgba(0)); 4]);
                            return [border.top, border.right, border.bottom, border.left]
                                .into_iter()
                                .zip(colors)
                                .all(|(w, c)| w == 0. || alpha(c) == 255);
                        }
                        return true;
                    }
                    let bounds = p.draw.unwrap().bounds;
                    let radii = if p.decoration.radii == [0.; 4] {
                        [radius; 4]
                    } else {
                        p.decoration.radii
                    };
                    let radii = normalize_corners(
                        bounds.edges().map(|v| v as f32),
                        radii.map(|v| v * self.scale),
                    );
                    let [l, t, r, b] = clip.edges().map(|v| v as f32);
                    rounded_box(bounds.edges().map(|v| v as f32), radii)
                        .contains(skia_safe::Rect::new(l, t, r, b))
                });
                for g in groups.iter_mut().rev() {
                    let old = (g.bounds, g.lcd);
                    if !fits(g.bounds, guest) {
                        // If the panel stays below the caret, later pieces can
                        // still join its transparent foreground independently.
                        let Some(owner) = backing.and_then(|p| p.draw).map(|d| d.node) else {
                            continue;
                        };
                        if g.lcd != Some(false)
                            || !opaque
                            || e.multi
                            || !self.can_defer_editor_lcd(cmd.node)
                            || clip != cmd.bounds
                            || self.compositing_hints.contains(&cmd.node)
                            || self.compositing_hints.contains(&owner)
                            || self.has_fields(owner)
                        {
                            continue;
                        }
                        let Some((ink, line)) =
                            Self::caret_line(&mut self.fonts, self.scale, n, cmd, clip)
                        else {
                            continue;
                        };
                        // The preceding vector viewport is painted separately from
                        // both the panel and the field. Keep sibling order.
                        if let Some(first) = self.list[..i].iter().rposition(|d| d.node == owner) {
                            for prev in &self.list[first + 1..i] {
                                let v = &self.nodes[&prev.node.1];
                                if Self::vector_viewport(&v.visual)
                                    && !v.transformed
                                    && v.opacity == 1.
                                    && !self.compositing_hints.contains(&prev.node)
                                    && !self.has_fields(prev.node)
                                    && self.layout.parent(prev.node.1) == Some(owner.1)
                                    && let Some(rect) = prev.bounds.intersection(prev.clip)
                                    && fits(g.bounds, rect)
                                {
                                    g.bounds = g.bounds.bounding_box(rect);
                                }
                            }
                        }
                        // A placeholder has a separate text fragment before the empty
                        // editable line. A value paints as part of the line itself.
                        let fragment = if e.text().is_empty() { ink } else { line };
                        if !fits(g.bounds, fragment) {
                            continue;
                        }
                        prior.push(old);
                        self.overlay_editors.push(i);
                        retain_lcd = false;
                        g.bounds = g.bounds.bounding_box(fragment);
                        if fits(g.bounds, line) {
                            g.bounds = g.bounds.bounding_box(line);
                        } else {
                            // The line overlaps its placeholder but is too sparse to join it.
                            // Later panels and clipped labels see the new foreground.
                            continuations.push((i + 1, line));
                            groups.push(Group {
                                bounds: line,
                                with_labels: None,
                                opaque: 0.,
                                lcd: None,
                            });
                        }
                        break;
                    }
                    g.bounds = g.bounds.bounding_box(guest);
                    let covered = opaque && area(guest) > g.opaque;
                    if covered {
                        g.opaque = area(guest);
                    }
                    if retain_lcd {
                        retain_lcd = covered
                            && !e.multi
                            && !e.is_password()
                            && !e.composing()
                            && (!e.text().is_empty()
                                || e.placeholder.as_ref().is_some_and(|v| !v.0.is_empty()))
                            && clip == cmd.bounds
                            && self.can_defer_editor_lcd(cmd.node)
                            && std::iter::successors(Some(cmd.node.1), |id| {
                                self.layout.parent(*id)
                            })
                            .all(|id| !self.compositing_hints.contains(&Handle(self.id, id)));
                    }
                    let gray = if prefer_lcd && g.lcd == Some(true) && !covered {
                        // The editable line paints independently of its panel.
                        // Even a short value contributes the entire line box.
                        if !e.multi
                            && !e.is_password()
                            && !e.composing()
                            && e.text().is_empty()
                            && e.placeholder.as_ref().is_none_or(|v| v.0.is_empty())
                        {
                            continue;
                        }
                        // The placeholder paints as an independent text fragment.
                        // It seeds the unbacked foreground with its ink bounds,
                        // while a filled editor contributes its full editable line.
                        let bounds = Self::caret_line(&mut self.fonts, self.scale, n, cmd, clip)
                            .map_or(
                                clip,
                                |(ink, line)| {
                                    if e.text().is_empty() { ink } else { line }
                                },
                            );
                        groups.push(Group {
                            bounds,
                            with_labels: None,
                            opaque: 0.,
                            lcd: Some(false),
                        });
                        true
                    } else {
                        !*g.lcd.get_or_insert(prefer_lcd && covered)
                    };
                    if gray {
                        prior.push(old);
                        self.overlay_editors.push(i);
                    }
                    break;
                }
            }
        }
        if retain_lcd {
            self.overlay_editors.clear();
        }
        // Only inspect direct labels of a single visible editor. Collect
        // owners first so a second editor invalidates both sides of the row.
        if !retain_lcd && !prior.is_empty() {
            let mut owners = HashMap::new();
            for (&i, old) in self.overlay_editors.iter().zip(prior) {
                let field = self.list[i].node;
                let Some(parent) = self.layout.parent(field.1) else {
                    continue;
                };
                let panel = &self.nodes[&parent];
                let owner = Handle(self.id, parent);
                if matches!(panel.visual, Visual::Panel(..))
                    && !panel.transformed
                    && panel.opacity == 1.
                    && !panel.clip_children
                    && panel.gradient.is_none()
                    && !self.compositing_hints.contains(&owner)
                    && !self.has_fields(owner)
                    && self.nodes[&field.1]
                        .editor
                        .as_ref()
                        .is_some_and(|e| !e.multi)
                {
                    owners.insert(parent, (i, old));
                }
            }
            for (idx, child) in self.list.iter().enumerate() {
                if self.nodes[&child.node.1].has_editor()
                    && let Some(parent) = self.layout.parent(child.node.1)
                    && owners.get(&parent).is_some_and(|&(i, _)| i != idx)
                {
                    owners.remove(&parent);
                }
            }
            for (idx, child) in self.list.iter().enumerate() {
                let label = &self.nodes[&child.node.1];
                if matches!(&label.visual, Visual::Text(t,..) if !t.is_empty())
                    && let Some(parent) = self.layout.parent(child.node.1)
                    && let Some(&(i,(bounds,lcd))) = owners.get(&parent)
                    && !label.transformed && !label.positioned_paint && label.opacity==1.
                    && label.z_index==0 && !label.clip_children && !label.has_editor()
                    && !self.compositing_hints.contains(&child.node) && !self.has_fields(child.node)
                    && child.bounds.intersection(child.clip)==Some(child.bounds)
                    // Earlier fragments must fit before the field joins.
                    && (idx>i || (lcd!=Some(true) && fits(bounds,child.bounds)))
                {
                    self.overlay_labels.push(child.node);
                }
            }
        }
        // Invalidate against the final group decision, including recovery
        // when an uncovered sibling is removed or gains an opaque backing.
        for (i, cmd) in self.list.iter().enumerate() {
            if let Some(e) = &self.nodes[&cmd.node.1].editor
                && e.deferred_lcd
                && e.grayscale_layer != self.overlay_editors.binary_search(&i).is_ok()
                && let Some(area) = cmd.clip.intersection(cmd.bounds)
            {
                self.damage.invalidate(area);
            }
        }

        let Some((end, bounds)) = start else { return };
        let mut last = (end, bounds);
        for (idx, rect) in continuations {
            self.clipped_caret_labels(last.0, idx, last.1, budget);
            last = (idx, rect);
        }
        self.clipped_caret_labels(last.0, self.list.len(), last.1, budget);
        // A positioned text run after the last editor may share the foreground
        // even if it has no backing of its own.
        let Some(focus) = self.focused() else { return };
        let Some(tail) = self.list.get(end..) else {
            return;
        };
        let after_editor = tail
            .iter()
            .rposition(|d| self.nodes[&d.node.1].has_editor())
            .map_or(0, |i| i + 1);
        for cmd in tail.iter().skip(after_editor) {
            let n = &self.nodes[&cmd.node.1];
            let Visual::Text(text, size, weight, _) = &n.visual else {
                continue;
            };
            if text.is_empty()
                || self.compositing_hints.contains(&cmd.node)
                || n.prefix.is_some()
                || n.inline_flow.is_some()
                || n.transformed
                || n.opacity != 1.
                || n.z_index != 0
                || self.layout.style(cmd.node.1).unwrap().position
                    != taffy::prelude::Position::Absolute
            {
                continue;
            }
            // Require a shared paint ancestry. A separate positioned backing
            // or intermediate clip needs its own layer accounting.
            let Some(parent) = self.layout.parent(cmd.node.1) else {
                continue;
            };
            if !self.popup_contains(Handle(self.id, parent), focus)
                || cmd.bounds.intersection(cmd.clip) != Some(cmd.bounds)
                || self.nodes[&parent].transformed
                || self.nodes[&parent].clip_children
            {
                continue;
            }
            let [x, y, w, h] = n.layout_bounds;
            let buf = self.fonts.styled_runs(
                &n.typography,
                text,
                *size,
                *weight,
                &n.text_style,
                Some(w),
                &n.runs,
                1.,
            );
            let mut lines = aligned_runs(&buf, 1.);
            let Some(line) = lines.next() else { continue };
            if lines.next().is_some()
                || line.line_w.round() != w.round()
                || line.line_height.round() != h.round()
            {
                continue;
            }
            // Glyph metrics can extend on both sides of the CSS line box.
            let top = y + line.line_y - line.max_ascent.round();
            let bottom = y + line.line_y + line.max_descent.round();
            let Some(label) = Rect::new(
                (x * self.scale).floor() as i32,
                (top * self.scale).floor() as i32,
                ((x + w) * self.scale).ceil() as i32,
                (bottom * self.scale).ceil() as i32,
            ) else {
                continue;
            };
            for g in groups.iter_mut().rev() {
                if g.bounds.intersection(label).is_some() {
                    break;
                }
                // Earlier labels extend the pending layer in paint order, but
                // never enlarge its opaque backing or another group's bounds.
                let prior = g.with_labels.unwrap_or(g.bounds);
                let merged = prior.bounding_box(label);
                if area(merged) - area(prior) - area(label) <= budget {
                    if !prefer_lcd || g.lcd == Some(false) {
                        g.with_labels = Some(merged);
                        self.overlay_labels.push(cmd.node);
                    }
                    break;
                }
            }
        }
    }
    // A translated surface can contain additional layout boxes between
    // consecutive backings. Cross only a coextensive, unpainted box whose
    // sole displayed child is the backing. Never cross a layer or clip.
    #[cfg(windows)]
    fn vector_backing_parent(&self, mut child: NodeId, owner: NodeId) -> Option<(NodeId, bool)> {
        use taffy::TraversePartialTree;
        let bounds = self.nodes.get(&child)?.layout_bounds;
        let mut boundary = false;
        loop {
            let parent = self.layout.parent(child)?;
            let n = self.nodes.get(&parent)?;
            let handle = Handle(self.id, parent);
            if parent == owner
                || !matches!(n.visual, Visual::Empty)
                || n.native
                || n.has_editor()
                || n.layout_bounds != bounds
                || n.clip_ratio.is_some()
                || n.outer_outline.is_some()
                || !n.shadows().is_empty()
                || n.z_index != 0
                || n.opacity != 1.
                || (n.transformed
                    && (!n.world.is_translate() || n.world != self.nodes[&owner].world))
                || n.visible_axes != [true; 2]
                || n.clip_children
                || n.radial_mask.is_some()
                || self.polygons.contains_key(&handle)
                || self.effects.contains_key(&handle)
                || self.compositing_hints.contains(&handle)
                || self.layout.child_ids(parent).any(|id| {
                    id != child
                        && !self
                            .layout
                            .style(id)
                            .is_ok_and(|s| s.display == taffy::Display::None)
                })
            {
                return Some((parent, boundary));
            }
            boundary |= n.positioned_paint;
            child = parent;
        }
    }

    #[cfg(all(windows, feature = "text-input"))]
    pub(super) fn can_defer_editor_lcd(&self, h: Handle) -> bool {
        let n = &self.nodes[&h.1];
        if !n
            .editor
            .as_ref()
            .is_some_and(|e| e.subpixel && e.layout_padding)
            || !(matches!(n.visual, Visual::Empty)
                || matches!(n.visual,Visual::Panel(bg,_) if alpha(bg)==0))
        {
            return false;
        }
        let mut id = Some(h.1);
        while let Some(k) = id {
            let a = &self.nodes[&k];
            if a.transformed
                || a.shift_phase() != 0.
                || a.gradient.is_some()
                || a.opacity != 1.
                || a.radial_mask.is_some()
                || a.clip_radius != 0.
            {
                return false;
            }
            id = self.layout.parent(k);
        }
        true
    }
}

#[cfg(feature = "text-input")]
const EDITOR_CHUNK_BYTES: usize = 4096;

// Only restart shaping after a measured wrap at a context-independent
// boundary. Leave contextual scripts and bidi paragraphs together.
#[cfg(feature = "large-editor")]
type WrapKey = (Option<Rc<Shaping>>, TextStyle, f32, u16, f32, f32);
#[cfg(feature = "large-editor")]
#[derive(Default)]
pub(super) struct WrapIndex {
    key: Option<WrapKey>,
    safe: Option<bool>,
    // Ordered global byte offsets of restartable visual lines and their ranks.
    points: Vec<(usize, usize)>,
    scanned: usize,
}
#[cfg(feature = "large-editor")]
impl WrapIndex {
    fn independent(s: &str) -> bool {
        s.chars().all(|c| c.is_ascii() || matches!(c,'\u{3400}'..='\u{9fff}'|'\u{3000}'..='\u{303f}'|'\u{1f300}'..='\u{1faff}'|'\u{200d}'|'\u{fe0f}'|'\u{300}'..='\u{36f}'))
    }
    pub(super) fn invalidate(&mut self, at: usize, insert: &str) {
        if self.safe != Some(true) || !Self::independent(insert) {
            *self = Self::default();
            return;
        }
        let n = self.points.partition_point(|p| p.0 < at);
        // Reflow the preceding line as a changed word can now fit there.
        self.points.truncate(n.saturating_sub(1));
        self.scanned = self.points.last().map_or(0, |p| p.0);
    }
    fn slice(
        &mut self,
        s: &str,
        caret: usize,
        pad: usize,
        mut shape: impl FnMut(&str) -> Rc<Buffer>,
    ) -> (usize, std::ops::Range<usize>) {
        if !*self.safe.get_or_insert_with(|| Self::independent(s)) {
            return (0, 0..s.len());
        }
        let mut chunk = EDITOR_CHUNK_BYTES;
        loop {
            let before = self.points.partition_point(|p| p.0 <= caret);
            let row = before.checked_sub(1).map_or(0, |i| self.points[i].1);
            let lower = self
                .points
                .partition_point(|p| p.1 <= row.saturating_sub(pad));
            let (start, first) = lower.checked_sub(1).map_or((0, 0), |i| self.points[i]);
            if let Some(end) = self.points.get(before + pad) {
                return (first, start..end.0);
            }
            if self.scanned == s.len() {
                return (first, start..s.len());
            }
            let (base, rank) = self.points.last().copied().unwrap_or_default();
            let mut end = s.floor_char_boundary((base + chunk).min(s.len()));
            if end < s.len() && !selection::boundary(s, end) {
                end = unicode_segmentation::GraphemeCursor::new(end, s.len(), true)
                    .prev_boundary(s, 0)
                    .ok()
                    .flatten()
                    .unwrap_or(base);
            }
            if end <= base {
                chunk = chunk.saturating_mul(2);
                continue;
            }
            let buf = shape(&s[base..end]);
            let old = self.points.len();
            // Exclude the unfinished last line and its lookahead.
            for (i, r) in buf
                .lines
                .iter()
                .enumerate()
                .take(buf.lines.len().saturating_sub(2))
                .skip(1)
            {
                let Some(c) = r.clusters.first() else {
                    continue;
                };
                let at = base + c.start;
                if at > base
                    && selection::boundary(s, at)
                    && (s.as_bytes()[at - 1] == b' '
                        || (s.as_bytes()[at - 1] >= 128 && s.as_bytes()[at] >= 128))
                {
                    self.points.push((at, rank + i));
                }
            }
            if end == s.len() {
                self.scanned = end
            } else if old == self.points.len() {
                chunk = chunk.saturating_mul(2)
            } else {
                self.scanned = self.points.last().unwrap().0;
                chunk = EDITOR_CHUNK_BYTES
            }
        }
    }
}
/// Physical glyph (or solid rectangle), local clip and straight RGBA.
#[cfg(feature = "text-input")]
pub(super) type FieldSink<'a> = dyn FnMut(Option<super::text::PhysicalGlyph>, [f32; 4], Color) + 'a;
impl Fonts {
    #[cfg(feature = "text-input")]
    pub(super) fn field(
        &mut self,
        node: &mut Node,
        scale: f32,
        focused: bool,
        accent: u32,
        _border: taffy::Rect<f32>,
        sink: &mut FieldSink<'_>,
    ) {
        use unicode_segmentation::UnicodeSegmentation;
        let [l, t, r, b] = node.local.unwrap().edges();
        let [width, height] = [(r - l) as u32, (b - t) as u32];
        let web = if node.editor.as_ref().is_some_and(|e| e.web_rows.is_some()) {
            self.editor_measure(node, scale)
        } else {
            None
        };
        let e = node.editor.as_mut().unwrap();
        let style = &node.text_style;

        let [pl, pt, pr, pb] = e.padding(scale);
        let right = width as f32 - pr;
        let bottom = height as f32 - pb;
        let avail = (right - pl).max(1.);
        let (size, weight) = e.font();
        let physical_size = web.as_ref().map_or(size * scale, |m| m.physical_size);
        let web_line = web.as_ref().map(|m| m.line);
        let grid = self.layout_grid(scale);
        let mut line = style.line_height.or(web_line).unwrap_or_else(|| {
            self.styled_runs(&node.typography, " ", size, weight, style, None, &[], 1.)
                .layout_runs()
                .next()
                .map_or(size, |run| run.line_height)
        }) * scale;
        // A single-line page input uses its normal font line when the
        // specified line cannot contain the em or the declared height is
        // larger. An auto height stretched to the same box is different.
        let page_input = self.page_grid && !e.multi && web_line.is_some();
        if page_input
            && let Some((height, gap)) = web.as_ref().and_then(|m| m.caret)
            && let Some(css_line) = style.line_height
            && (css_line <= size
                || e.declared_height.is_some_and(|h| {
                    h.tag() != taffy::Dimension::length(0.).tag() || css_line < h.value()
                }))
        {
            line = (height + gap) * grid;
        }
        #[cfg(feature = "large-editor")]
        let overscan = {
            // With no advance all lines can overlap the visible viewport.
            const LIMIT: usize = 1 << 20;
            if line == 0. {
                LIMIT
            } else {
                (((bottom - pt) / line).ceil() as usize)
                    .saturating_add(3)
                    .min(LIMIT)
            }
        };
        let field_style = TextStyle {
            align: style.align,
            wrap: e.multi,
            families: style.families.clone(),
            line_height: Some(line),
            ellipsis: false,
        };
        #[cfg(feature = "large-editor")]
        let (source, mut view) = e.view(overscan);
        #[cfg(not(feature = "large-editor"))]
        let (source, view) = e.view();
        #[cfg(feature = "large-editor")]
        if view.len() > EDITOR_CHUNK_BYTES && !e.composing() {
            let caret = e.position();
            if let Some(rows) = &mut e.window
                && rows.single()
            {
                let key = (
                    node.typography.clone(),
                    field_style.clone(),
                    size,
                    weight,
                    scale,
                    avail,
                );
                let wraps = &mut rows.wraps;
                if wraps.key.as_ref() != Some(&key) {
                    *wraps = WrapIndex {
                        key: Some(key),
                        ..Default::default()
                    };
                }
                (rows.first, view) = wraps.slice(&source, caret, overscan, |t| {
                    self.cached_runs(
                        &node.typography,
                        t,
                        physical_size,
                        weight,
                        &field_style,
                        Some(avail),
                        &[],
                        scale,
                        BidiGrid::Continuous,
                    )
                });
            }
        }
        let base_offset = view.start;
        let text = if e.composing() || e.is_password() {
            source.as_str()
        } else {
            &source[view.clone()]
        };
        let empty = source.is_empty();
        // Rebase the baseline and the scroll translation separately. Rounding
        // after dropping a fractional row origin changes the strike position.
        #[cfg(feature = "large-editor")]
        let phase = e.window.as_ref().map_or(0., |rows| {
            (rows.first as f64 * f64::from(line)).fract() as f32
        });
        #[cfg(not(feature = "large-editor"))]
        let phase = 0.0_f32;
        e.painted_line_height = line;
        let mut shape = |t: &str| {
            self.field_runs(
                &node.typography,
                t,
                physical_size,
                weight,
                &field_style,
                e.multi.then_some(avail),
                e,
                scale,
            )
        };
        #[cfg(feature = "large-editor")]
        let buf = if e.window.is_some() && text.contains('\n') {
            // Hard paragraphs have independent shaping context. Share the
            // bounded short-run cache, rebuilding only placement for hits.
            let mut lines = Vec::new();
            let mut top = 0.;
            for (row, part) in text.split('\n').enumerate() {
                let shaped = shape(part);
                for mut r in shaped.lines.iter().cloned() {
                    r.line_i = row;
                    r.line_top = top;
                    top += r.line_height;
                    lines.push(r);
                }
            }
            Rc::new(Buffer { lines })
        } else {
            shape(text)
        };
        #[cfg(not(feature = "large-editor"))]
        let buf = shape(text);
        let (cursor, selection, pre) = e.geometry();
        let starts: Vec<_> = std::iter::once(base_offset)
            .chain(text.match_indices('\n').map(|(i, _)| base_offset + i + 1))
            .collect();
        #[cfg(feature = "large-editor")]
        if e.window.is_some() && view.start != e.painted.start {
            if let Some((_, _, y)) = e.stops.iter().find(|v| v.0 == view.start) {
                e.scroll = (e.scroll - y).max(0.);
            } else if let Some(row) = buf.layout_runs().find(|r| {
                starts[r.line_i] + r.clusters.first().map_or(0, |c| c.start) == e.painted.start
            }) {
                e.scroll += row.line_top;
            } else if view.start < e.painted.start {
                e.scroll = f32::MAX;
            } else {
                e.scroll = 0.;
            }
        }
        e.painted = view;
        e.stops.clear();
        e.cells.clear();
        e.row_offsets.clear();
        let expose = !e.is_password() && !e.composing();
        let selected = |start: usize, end: usize| {
            focused && !selection.is_empty() && selection.start < end && start < selection.end
        };
        let mut highlights: Vec<(f32, f32, f32)> = Vec::new();
        let mut marks = Vec::new();
        for run in buf.layout_runs() {
            let base = starts[run.line_i];
            if expose {
                e.row_offsets
                    .push(base + run.clusters.iter().map(|c| c.start).min().unwrap_or(0));
            }
            let y = run.line_top;
            if run.clusters.is_empty() {
                e.stops.push((
                    base,
                    if e.multi {
                        e.offset(style.align, avail, 0., grid)
                    } else {
                        0.
                    },
                    y,
                ));
            }
            for g in &run.clusters {
                let start = base + g.start;
                let end = base + g.end;
                let cluster = &text[start - base_offset..end - base_offset];
                let count = cluster.graphemes(true).count().max(1);
                for (i, k) in cluster
                    .grapheme_indices(true)
                    .map(|(k, _)| k)
                    .chain([cluster.len()])
                    .enumerate()
                {
                    let f = i as f32 / count as f32;
                    let x = g.x + g.w * if g.rtl { 1. - f } else { f };
                    if expose && i < count {
                        let w = g.w / count as f32;
                        e.cells
                            .push((start + k, [if g.rtl { x - w } else { x }, y, w]));
                    }
                    e.stops.push((start + k, x, y));
                }
                if selected(start, end) && g.w > 0. {
                    // Coalesce adjacent visual runs so translucent highlights
                    // never accumulate at shared glyph boundaries.
                    if let Some((l, t, r)) = highlights.last_mut()
                        && *t == y
                        && g.x <= *r + 0.001
                        && g.x + g.w >= *l - 0.001
                    {
                        *l = l.min(g.x);
                        *r = r.max(g.x + g.w);
                    } else {
                        highlights.push((g.x, y, g.x + g.w));
                    }
                }
                if pre.start < end && start < pre.end {
                    marks.push((
                        g.x,
                        y + line - 2.,
                        g.w,
                        scale.max(1.),
                        Color::rgb(74, 53, 185),
                    ))
                }
            }
        }
        #[cfg(feature = "accessibility")]
        {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(1);
            e.extra_rows
                .resize_with(e.row_offsets.len().saturating_sub(1), || {
                    (3u64 << 62) | NEXT.fetch_add(1, Ordering::Relaxed) as u64
                });
        }
        e.stops
            .sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.total_cmp(&b.1)));
        // Multiple font runs can contribute glyphs to the same grapheme.
        let mut boundaries: std::collections::HashSet<_> = text
            .grapheme_indices(true)
            .map(|(i, _)| i + base_offset)
            .chain([text.len() + base_offset])
            .collect();
        // At soft wraps prefer the downstream line for the insertion point.
        if e.multi {
            e.stops.reverse();
        }
        e.stops.retain(|v| boundaries.remove(&v.0));
        if e.multi {
            e.stops.reverse();
        }
        let pos = cursor.unwrap_or(pre.end);
        let (_, cx, cy) = e
            .stops
            .iter()
            .min_by_key(|v| v.0.abs_diff(pos))
            .copied()
            .unwrap_or_default();
        let viewport = (bottom - pt).max(line);
        let (left, top) = if e.multi {
            let max = e.stops.last().map_or(0., |v| v.2 + line - viewport).max(0.);
            e.scroll = e.scroll.min(max).min(cy).max(cy + line - viewport).max(0.);
            (pl, pt - e.scroll)
        } else {
            let width = buf.layout_runs().next().map_or(0., |r| r.line_w);
            // Capture the shaped value (including masking and preedit) before
            // positioning the caret or substituting a placeholder.
            e.line_width = width / scale;
            let max = (width - avail).max(0.);
            e.scroll = e.scroll.min(max).min(cx).max(cx - avail).max(0.);
            let pan = if let Some([viewport, advance, pan]) = e.revealed_tail
                && viewport == avail
                && advance == width
                && e.selection_offsets() == [0, e.text().len()]
            {
                pan
            } else if focused
                && let Some(pan) =
                    e.typed_tail_scroll(pl / grid, avail / grid, width / grid, scale / grid)
                && !node
                    .typography
                    .as_ref()
                    .is_some_and(|t| t.direction == Some(taffy::Direction::Rtl))
                && buf
                    .layout_runs()
                    .next()
                    .is_some_and(|row| row.clusters.iter().all(|g| !g.rtl))
            {
                let physical = pan * grid;
                e.revealed_tail = Some([avail, width, physical]);
                physical
            } else {
                e.revealed_tail = None;
                e.scroll
            };
            (
                pl + e.offset(style.align, avail, width, grid) - pan,
                (pt + (bottom - pt - line) * 0.5).round(),
            )
        };
        // Shape hints separately after computing real caret stops, scroll and
        // selection. A hint never becomes editable text or an IME anchor.
        let (buf, paint_left, ink) = if empty
            && !e.composing()
            && let Some((hint, color)) = &e.placeholder
        {
            let hint = self.field_runs(
                &node.typography,
                hint,
                physical_size,
                weight,
                &field_style,
                e.multi.then_some(avail),
                e,
                scale,
            );
            let x = if e.multi {
                left
            } else {
                pl + e.line_offset(
                    style.align,
                    avail,
                    hint.layout_runs().next().map_or(0., |r| r.line_w),
                    grid,
                    node.typography
                        .as_ref()
                        .is_some_and(|t| t.direction == Some(taffy::Direction::Rtl)),
                )
            };
            (hint, x, Some(*color))
        } else {
            (buf, left, e.ink)
        };
        // Normal line-height and stretched fields center the line box first.
        // Split odd leading toward the line bottom before snapping the baseline.
        let baseline_shift = if web_line.is_some() {
            buf.lines
                .first()
                .zip(aligned_runs(&buf, scale).next())
                .map_or(0., |(metrics, run)| {
                    // Glyph advances may come from a bitmap strike, but the
                    // CSS baseline uses the requested em on the layout grid.
                    let ratio = size * scale / physical_size / grid;
                    let ascent = (metrics.max_ascent * ratio).round();
                    let descent = (metrics.max_descent * ratio).round();
                    let leading = ((line / grid - ascent - descent) * 0.5).floor();
                    let y = if e.multi {
                        top
                    } else {
                        (pt + bottom - line) * 0.5
                    };
                    // The padding already contains the residual between the
                    // CSS origin and the snapped scissor. Snap the baseline
                    // on the page grid before converting back to local pixels.
                    let origin = if e.layout_padding && !node.transformed {
                        (t as f32).rem_euclid(grid)
                    } else {
                        0.
                    };
                    let baseline = (((y + origin) / grid + ascent + leading) * 64.).round() / 64.;
                    (baseline.round() * grid - origin).round() - top - run.line_y
                })
        } else if e.multi {
            0.
        } else {
            buf.lines
                .first()
                .zip(aligned_runs(&buf, scale).next())
                .map_or(0., |(metrics, run)| {
                    let ascent = (metrics.max_ascent / scale).round();
                    let descent = (metrics.max_descent / scale).round();
                    let baseline = if (e.stretched && style.line_height.is_some())
                        || (e.layout_padding && style.line_height.is_none())
                    {
                        let height = line / scale;
                        (((pt + bottom) / scale - height) * 0.5 + 0.5).floor()
                            + ((height - ascent - descent) * 0.5).floor()
                            + ascent
                    } else {
                        (((pt + bottom) / scale + ascent - descent) * 0.5).round()
                    };
                    (baseline * scale).round() - top - run.line_y
                })
        };
        let mut buf = buf;
        if phase != 0. {
            for row in &mut Rc::make_mut(&mut buf).lines {
                row.line_top += phase;
            }
        }
        e.origin = [left, top];
        let caret_x = (left + cx).min((right - scale.max(1.)).max(pl));
        // Empty inputs center the insertion bar itself. A text run instead
        // centers its normal line then places the bar inside the line gap.
        // Snap in layout space before applying the output scale.
        // The IME anchor uses the same font box during preedit and after
        // commit. Only the displayed text and its cursor position change.
        let caret_metrics = web
            .and_then(|m| m.caret)
            .filter(|&(height, _)| height > 0. && !e.multi);
        let (caret_y, caret_height) = if let Some((height, gap)) = caret_metrics {
            let gap = if empty { 0. } else { gap };
            let center = (pt + bottom) * 0.5 / grid;
            let start = (center - (height + gap) * 0.5).round() + (gap * 0.5).floor();
            (start * grid, height * grid)
        } else {
            (top + cy, line)
        };
        e.caret = [
            caret_x.round() as i32,
            caret_y.round() as i32,
            caret_height.ceil() as i32,
        ];
        let rect = |sink: &mut FieldSink, x: f32, y: f32, w: f32, h: f32, c: Color| {
            let x0 = (left + x).max(pl);
            let y0 = (top + y).max(pt);
            let x1 = (left + x + w).min(right);
            let y1 = (top + y + h).min(bottom);
            if x0 < x1 && y0 < y1 {
                sink(None, [x0, y0, x1, y1].map(f32::round), c);
            }
        };
        let color = |ink| {
            let c = solid(ink, accent);
            Color::rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, alpha(ink))
        };
        // One translucent highlight above the actual panel or ancestor surface.
        for (x, y, end) in highlights {
            rect(
                sink,
                x,
                y,
                end - x,
                line,
                e.colors
                    .highlight
                    .map(color)
                    .unwrap_or(Color::rgba(0, 65, 198, 204)),
            );
        }
        for (x, y, w, h, c) in marks {
            rect(sink, x, y, w, h, c)
        }
        // Include the fractional origin in the glyph cache key. Applying
        // it after rasterization loses the subpixel phase of aligned text.
        #[cfg(windows)]
        let horizontal_clip = if e.multi && e.web_rows.is_some() {
            // A textarea clips horizontal glyph overhang at the padding box.
            // Retain the content origin, wrap width and vertical scroll clip.
            [_border.left * scale, width as f32 - _border.right * scale]
        } else {
            [pl - e.phase[0] * scale, right - e.phase[1] * scale]
        };
        let foreground = |row: usize, start: usize, end: usize, _: Option<Ink>| {
            if !selection.is_empty() && selected(starts[row] + start, starts[row] + end) {
                e.colors
                    .selected
                    .map(color)
                    .unwrap_or(Color::rgb(255, 255, 255))
            } else {
                ink.map(color).unwrap_or(Color::rgb(32, 33, 57))
            }
        };
        {
            #[cfg(not(windows))]
            let horizontal_clip = [pl, right];
            let mut bounds = [horizontal_clip[0], pt, horizontal_clip[1], bottom].map(f32::round);
            if page_input && !node.transformed {
                // The insets include the residual from viewport snapping.
                // Snap content edges on the page before localizing. Keep the
                // fractional origin for shaping and the empty caret.
                let snap = |origin: f32, offset: f32| {
                    ((origin + offset) / grid + 0.5).floor() * grid - origin
                };
                bounds[0] = snap(l as f32, pl);
                bounds[2] = snap(l as f32, right);
                let origin = t as f32;
                let start = snap(origin, (pt + bottom - line) * 0.5);
                // The placeholder has its own normal line on the same baseline.
                let (start, extent) = if empty && let Some((height, gap)) = caret_metrics {
                    let leading = ((line / grid - height) * 0.5).floor();
                    (start + leading * grid, (height + gap) * grid)
                } else {
                    (start, line)
                };
                bounds[1] = bounds[1].max(start);
                bounds[3] = bounds[3].min(start + extent);
            }
            for run in aligned_runs(&buf, scale) {
                // SkParagraph subtracts the absolute advance of the wrapped
                // line from paragraph-wide f32 coordinates. Rebase only
                // visible long-document strikes. Keep the original wrapping,
                // bidi order, caret geometry and selection byte ranges.
                let mut local = None;
                if e.multi
                    && source.len() > EDITOR_CHUNK_BYTES
                    && !e.composing()
                    && run.line_y + top >= pt - line
                    && run.line_y + top <= bottom + line
                    && let Some(first) = run.clusters.first()
                    && let Some(last) = run.clusters.last()
                    && run.clusters.iter().all(|c| !c.rtl)
                    && let Some(span) = text.get(
                        starts[run.line_i] - base_offset + first.start
                            ..starts[run.line_i] - base_offset + last.end,
                    )
                {
                    let segment = self.field_runs(
                        &node.typography,
                        span,
                        physical_size,
                        weight,
                        &field_style,
                        Some(avail),
                        e,
                        scale,
                    );
                    if let [row] = segment.lines.as_slice()
                        && row.glyphs.len() == run.glyphs.len()
                        && row.glyphs.iter().zip(&run.glyphs).all(|(a, b)| {
                            a.start + first.start == b.start
                                && a.end + first.start == b.end
                                && a.font_id == b.font_id
                                && a.glyph_id == b.glyph_id
                        })
                    {
                        local = Some(segment);
                    }
                }
                for (i, glyph) in run.glyphs.iter().enumerate() {
                    let positioned = local.as_ref().map_or(glyph, |s| &s.lines[0].glyphs[i]);
                    let mut g = positioned.physical((paint_left, run.line_y));
                    g.y += (top + baseline_shift - phase).round() as i32;
                    sink(
                        Some(g),
                        bounds,
                        foreground(run.line_i, glyph.start, glyph.end, glyph.ink),
                    );
                }
            }
        }
        if focused
            && !e.is_read_only()
            && cursor.is_some()
            && (selection.is_empty() || !pre.is_empty())
        {
            let ink = e
                .colors
                .caret
                .or(e.ink)
                .map(color)
                .unwrap_or(Color::rgb(74, 53, 185));
            if caret_metrics.is_some() {
                let x = caret_x.round();
                let x0 = x.max(pl);
                let y0 = caret_y.max(pt);
                let x1 = (x + scale.max(1.)).min(right);
                let y1 = (caret_y + caret_height).min(bottom);
                if x0 < x1 && y0 < y1 {
                    sink(None, [x0, y0, x1, y1], ink);
                }
            } else {
                rect(sink, caret_x - left, cy, scale.max(1.), line, ink);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn page_grid_snaps_multiline_baseline_before_localizing() {
        use super::{Ink, Scene, TextStyle, Visual};
        use taffy::prelude::*;
        let first = |y: f32| {
            let mut scene = Scene::with_page_grid(360, 180, 1.5).unwrap();
            let field = scene
                .append(
                    scene.root(),
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            top: length(y),
                            ..Rect::auto()
                        },
                        size: Size {
                            width: length(222.),
                            height: length(60.),
                        },
                        padding: Rect::length(6.),
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            scene.text_area(field, "label", "Area").unwrap();
            scene
                .set_editor_metrics(field, Some(20), 2, false, false)
                .unwrap();
            scene.set_editor_layout_padding(field, true).unwrap();
            scene.set_editor_font(field, 15., 400).unwrap();
            scene.set_editor_subpixel(field, true).unwrap();
            scene
                .set_text_style(
                    field,
                    TextStyle {
                        families: vec!["Arial".into()],
                        line_height: Some(24.),
                        ..Default::default()
                    },
                )
                .unwrap();
            scene.render().unwrap();
            scene
                .pixels()
                .as_chunks::<360>()
                .0
                .iter()
                .position(|row| row.iter().any(|&v| v != 0xffffff))
                .unwrap()
        };
        // The baseline is 23 CSS pixels from the textarea's top. At 150%
        // these two positions are 34.5 and 36 on the same device grid.
        assert_eq!(first(1.) - first(0.), 1);
        assert_eq!(first(2.) - first(0.), 3);
    }

    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn page_input_clips_glyphs_at_the_snapped_content_edge() {
        use super::{Ink, Scene, Visual};
        use taffy::prelude::*;
        for hint in [false, true] {
            for scale in [1.5, 2.] {
                let mut scene = Scene::with_page_grid(160, 64, scale).unwrap();
                let field = scene
                    .append(
                        scene.root(),
                        Style {
                            size: Size {
                                width: length(65.3125),
                                height: length(24.),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0xffffff), 0.),
                    )
                    .unwrap();
                let text = "████████████";
                scene
                    .text_field(field, "field", if hint { "" } else { text })
                    .unwrap();
                scene.set_editor_layout_padding(field, true).unwrap();
                scene
                    .set_editor_metrics(field, Some(20), 1, false, false)
                    .unwrap();
                scene.set_editor_color(field, Ink::Rgb(0)).unwrap();
                if hint {
                    scene
                        .set_editor_placeholder(field, Some(text.into()), Ink::Rgb(0))
                        .unwrap();
                }
                scene.render().unwrap();
                let row = &scene.pixels()[(12. * scale) as usize * 160..];
                // 65 CSS pixels leave a half-covered pixel at 1.5x, and
                // end exactly before pixel 130 at 2x.
                let end = (65. * scale) as usize;
                assert!(row[end - 1] & 255 < 16);
                if scale == 1.5 {
                    assert!((100..=150).contains(&(row[end] & 255)));
                } else {
                    assert_eq!(row[end] & 255, 255);
                }
                assert_eq!(row[end + 1] & 255, 255);
            }
        }
    }

    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn page_input_clips_text_and_placeholder_on_their_own_lines() {
        use super::{Ink, Scene, TextStyle, Visual};
        use taffy::prelude::*;
        let draw = |scale: f32, size: f32, y: f32, line, hint| {
            let mut s = Scene::with_page_grid(160, 64, scale).unwrap();
            let field = s
                .append(
                    s.root(),
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            top: length(y),
                            ..Rect::auto()
                        },
                        size: Size {
                            width: length(76.),
                            height: length(28.),
                        },
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            let text = "Lápg";
            let ink = Ink::Rgb(0x707070);
            s.text_field(field, "field", if hint { "" } else { text })
                .unwrap();
            s.set_editor_font(field, size, 400).unwrap();
            s.set_editor_color(field, ink).unwrap();
            s.set_editor_layout_padding(field, true).unwrap();
            s.set_editor_metrics(field, Some(20), 1, false, false)
                .unwrap();
            if hint {
                s.set_editor_placeholder(field, Some(text.into()), ink)
                    .unwrap();
            }
            s.set_text_style(
                field,
                TextStyle {
                    families: vec!["Segoe UI".into()],
                    line_height: line,
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            s.pixels().to_vec()
        };
        for hint in [false, true] {
            let page = draw(1.25, 16., 2., None, hint);
            assert_eq!(page, draw(1.25, 16., 2., Some(20.), hint));
            // The natural line ends at (2 + 4 + 21) * 1.25 = 33.75.
            let row = |y: usize| {
                page[y * 160..y * 160 + 90]
                    .iter()
                    .map(|px| px & 255)
                    .min()
                    .unwrap()
            };
            assert!(row(32) < row(33) && row(33) < 255);
            assert_eq!(row(34), 255);
        }
        // The line top is -0.5 on the page. Its rounded origin is zero.
        let hint = draw(1., 12., 1., Some(31.), true);
        assert!(hint[22 * 160..22 * 160 + 76].iter().any(|&p| p != 0xffffff));
    }

    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn single_line_web_caret_uses_font_extents_instead_of_css_line_height() {
        use super::{Ink, Scene, TextStyle, Visual};
        use crate::ui::{EditorColors, Input};
        use taffy::prelude::*;
        for (family, size, value, y, height) in [
            ("Segoe UI", 12., "", 16, 16),
            ("Segoe UI", 14., "", 15, 19),
            ("Segoe UI", 16., "", 14, 21),
            ("Arial", 16., "", 16, 17),
            ("Arial", 16., "ABC", 15, 17),
        ] {
            for line in [12., 20., 32.] {
                for scale in [1., 1.25, 2.] {
                    let width = (128. * scale) as u32;
                    let mut scene =
                        Scene::with_page_grid(width, (48. * scale) as u32, scale).unwrap();
                    let field = scene
                        .append(
                            scene.root(),
                            Style {
                                size: Size {
                                    width: length(128.),
                                    height: length(48.),
                                },
                                ..Default::default()
                            },
                            Visual::Panel(Ink::Rgb(0xffffff), 0.),
                        )
                        .unwrap();
                    scene.text_field(field, "Field", value).unwrap();
                    scene.set_focus_ring(field, false).unwrap();
                    // Isolate fractional coverage from the glyph underneath.
                    scene.set_editor_color(field, Ink::Rgb(0xffffff)).unwrap();
                    scene
                        .set_editor_metrics(field, Some(20), 1, false, false)
                        .unwrap();
                    scene.set_editor_layout_padding(field, true).unwrap();
                    scene.set_editor_font(field, size, 400).unwrap();
                    scene
                        .set_editor_colors(
                            field,
                            EditorColors {
                                caret: Some(Ink::Rgb(0xff0000)),
                                ..Default::default()
                            },
                        )
                        .unwrap();
                    scene
                        .set_text_style(
                            field,
                            TextStyle {
                                families: vec![family.into()],
                                line_height: Some(line),
                                ..Default::default()
                            },
                        )
                        .unwrap();
                    scene.render().unwrap();
                    scene.dispatch(Input::Focus(field));
                    scene.place_caret(0, false);
                    scene.render().unwrap();
                    assert_eq!(
                        scene.caret_area(),
                        Some([
                            0,
                            (y as f32 * scale).round() as i32,
                            (height as f32 * scale).ceil() as i32
                        ])
                    );
                    for (i, row) in scene.pixels().chunks_exact(width as usize).enumerate() {
                        let dy = (i as f32 + 1. - y as f32 * scale)
                            .min((y + height) as f32 * scale - i as f32);
                        for (x, pixel) in row[..scale.ceil() as usize].iter().enumerate() {
                            let alpha = dy.min(scale - x as f32).clamp(0., 1.);
                            let green = (pixel >> 8) & 255;
                            assert!(green.abs_diff(((1. - alpha) * 255.).round() as u32) <= 1);
                        }
                    }
                }
            }
        }
    }

    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn page_grid_preserves_field_metrics_and_pan_at_output_scale() {
        use super::{Ink, Scene, TextStyle, Visual};
        use crate::ui::{Edit, Input};
        use taffy::prelude::*;
        let sample = |mut scene: Scene, scale: usize| {
            let field = scene
                .append(
                    scene.root(),
                    Style {
                        size: Size {
                            width: length(306.),
                            height: length(20.),
                        },
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            scene.text_field(field, "input", "HHHH").unwrap();
            scene
                .set_editor_metrics(field, Some(20), 1, false, false)
                .unwrap();
            scene.set_editor_layout_padding(field, true).unwrap();
            scene.set_editor_font(field, 14., 400).unwrap();
            scene.set_editor_subpixel(field, true).unwrap();
            scene
                .set_text_style(
                    field,
                    TextStyle {
                        families: vec!["Segoe UI".into()],
                        line_height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap();
            scene.render().unwrap();
            let row = scene
                .pixels()
                .chunks_exact(320 * scale)
                .position(|row| row.iter().any(|&v| v != 0xffffff))
                .unwrap();
            scene.dispatch(Input::Focus(field));
            scene.edit(Edit::All);
            scene.edit(Edit::Type("w".repeat(39)));
            scene.render().unwrap();
            let start = scene.editor(field).unwrap().origin[0];
            scene.edit(Edit::All);
            scene.render().unwrap();
            let selected = scene.editor(field).unwrap().origin[0];
            scene.edit(Edit::Home(false));
            scene.render().unwrap();
            assert_eq!(scene.editor(field).unwrap().origin[0], 0.);
            (row, start, selected)
        };
        let page = sample(Scene::with_page_grid(640, 40, 2.).unwrap(), 2);
        let device = sample(Scene::with_device_grid(640, 40, 2.).unwrap(), 2);
        assert_eq!(device, sample(Scene::new(640, 40, 2.).unwrap(), 2));
        assert_eq!(page.0 + 1, device.0, "{page:?} {device:?}");
        assert_eq!((page.1, page.2), (-176., -176.));
        assert_eq!((device.1, device.2), (-177., -177.));
        let unscaled = sample(Scene::with_page_grid(320, 20, 1.).unwrap(), 1);
        assert_eq!((unscaled.1, unscaled.2), (-88., -88.));
    }

    #[test]
    fn paragraph_ellipsis_uses_the_native_cut_for_a_long_label() {
        use super::{Fonts, TextStyle};
        let mut fonts = Fonts {
            measure_work: Some(Default::default()),
            ..Default::default()
        };
        let style = TextStyle {
            ellipsis: true,
            ..Default::default()
        };
        let label = "W".repeat(256);
        let result = fonts.styled(&label, 16., 400, &style, Some(180.));
        let count = result.lines[0].clusters.len();
        assert!((2..256).contains(&count));
        // Full text, finite-width paragraph, the literal cut and its next neighbour.
        assert_eq!(fonts.measure_work.as_ref().unwrap().shapes, 4);
    }

    #[test]
    fn paragraph_ellipsis_keeps_complete_graphemes_and_shaped_width() {
        use super::{Fonts, Rc, Shaping, TextAlign, TextStyle};
        use std::prelude::rust_2021::*;
        use unicode_segmentation::UnicodeSegmentation;
        let mut fonts = Fonts::default();
        for (line, dir) in [
            ("A\u{301}BCD\u{301}EF", taffy::Direction::Ltr),
            ("office file", taffy::Direction::Ltr),
            ("A👨‍👩‍👧‍👦Z  ", taffy::Direction::Ltr),
            ("قراءة ملف PDF", taffy::Direction::Rtl),
            ("פרק (12) שלום", taffy::Direction::Rtl),
        ] {
            let ty = Some(Rc::new(Shaping {
                direction: Some(dir),
                ..Default::default()
            }));
            let input = format!("{line}\r\nignored");
            let plain = TextStyle {
                align: TextAlign::Right,
                ..Default::default()
            };
            let ellipsis = TextStyle {
                ellipsis: true,
                ..plain.clone()
            };
            for width in [0., 3., 25.25, 43., 75.5, 1000.] {
                let mut shape = |s: &str, style: &TextStyle| {
                    fonts.styled_runs(&ty, s, 17., 400, style, Some(width), &[], 1.25)
                };
                let actual = shape(&input, &ellipsis);
                let mut expected = shape(line, &plain);
                if expected.lines[0].line_w > width {
                    expected = shape("", &plain);
                    for (cut, _) in line.grapheme_indices(true) {
                        let candidate = shape(&format!("{}…", &line[..cut]), &plain);
                        if candidate.lines[0].line_w <= width {
                            expected = candidate;
                        }
                    }
                }
                assert_eq!(actual.lines.len(), 1);
                let actual = &actual.lines[0];
                let expected = &expected.lines[0];
                assert_eq!(actual.line_w, expected.line_w, "{line:?} {width}");
                assert_eq!(actual.line_height, expected.line_height);
                let cells = |r: &super::Line| {
                    r.clusters
                        .iter()
                        .map(|c| (c.start, c.end, c.x, c.w, c.rtl))
                        .collect::<Vec<_>>()
                };
                assert_eq!(cells(actual), cells(expected), "{line:?} {width}");
                let glyphs = |r: &super::Line| {
                    r.glyphs
                        .iter()
                        .map(|g| (g.start, g.end, g.font_id, g.glyph_id, g.x, g.y))
                        .collect::<Vec<_>>()
                };
                assert_eq!(glyphs(actual), glyphs(expected), "{line:?} {width}");
            }
        }
    }

    #[cfg(feature = "text-input")]
    #[test]
    fn bidi_field_cache_distinguishes_single_line_web_metrics() {
        use super::{Editor, Fonts, Rc, Shaping, TextStyle};
        let mut fonts = Fonts::default();
        let typography = Some(Rc::new(Shaping {
            direction: Some(taffy::Direction::Rtl),
            ..Default::default()
        }));
        let style = TextStyle::default();
        let text = "ABC!";
        let mut field = Editor::new(text);
        let mut shape =
            |e: &Editor| fonts.field_runs(&typography, text, 28., 400, &style, None, e, 2.);
        let native = shape(&field);
        field.web_rows = Some((1, false, false));
        let web = shape(&field);
        assert!(!Rc::ptr_eq(&native, &web));
        assert!(Rc::ptr_eq(&web, &shape(&field)));
        field.web_rows = None;
        assert!(Rc::ptr_eq(&native, &shape(&field)));
        let mut multi = Editor::multiline(text);
        multi.web_rows = Some((2, false, false));
        assert!(Rc::ptr_eq(&native, &shape(&multi)));
        let label = fonts.styled_runs(&typography, text, 28., 400, &style, None, &[], 2.);
        // In RTL the exclamation mark forms its own visual fragment. Only
        // the static label rounds on the logical grid, even for ASCII.
        assert!(!Rc::ptr_eq(&native, &label));
        assert!(!Rc::ptr_eq(&web, &label));
        assert!(Rc::ptr_eq(
            &native,
            &fonts.field_runs(&typography, text, 28., 400, &style, None, &field, 2.)
        ));
        let ltr = Some(Rc::new(Shaping {
            direction: Some(taffy::Direction::Ltr),
            ..Default::default()
        }));
        let continuous = fonts.field_runs(&ltr, text, 28., 400, &style, None, &field, 2.);
        assert!(Rc::ptr_eq(
            &continuous,
            &fonts.styled_runs(&ltr, text, 28., 400, &style, None, &[], 2.)
        ));

        let mixed = "ABC (אב 2)";
        let label = fonts.styled_runs(&typography, mixed, 28., 400, &style, None, &[], 2.);
        let mut field_shape =
            |e: &Editor| fonts.field_runs(&typography, mixed, 28., 400, &style, None, e, 2.);
        let native = field_shape(&Editor::new(mixed));
        assert!(!Rc::ptr_eq(&native, &label));
        assert!(Rc::ptr_eq(&native, &field_shape(&Editor::multiline(mixed))));
        let mut web = Editor::new(mixed);
        web.web_rows = Some((1, false, false));
        let device = field_shape(&web);
        assert!(!Rc::ptr_eq(&device, &native));
        assert!(!Rc::ptr_eq(&device, &label));
        let mut page = Fonts {
            page_grid: true,
            ..Default::default()
        };
        let visual = page.field_runs(&typography, mixed, 28., 400, &style, None, &web, 2.);
        for (shaped, grid) in [(&device, 1.), (&visual, 2.)] {
            let line = &shaped.lines[0];
            let mut edge = 0.;
            for run in line.clusters.chunk_by(|a, b| a.rtl == b.rtl) {
                assert!((run[0].x - edge).abs() < 0.001);
                let last = run.last().unwrap();
                edge = last.x + last.w;
                assert_eq!((edge * 64. / grid).fract(), 0.);
            }
            assert_eq!(edge, line.line_w);
        }
        assert!(Rc::ptr_eq(
            &label,
            &fonts.styled_runs(&typography, mixed, 28., 400, &style, None, &[], 2.)
        ));
    }

    #[test]
    fn anonymous_bidi_label_uses_the_same_fragment_grid_as_a_single_span() {
        use super::{Fonts, Ink, Rc, Shaping, TextAlign, TextRun, TextStyle};
        let mut fonts = Fonts::default();
        for direction in [taffy::Direction::Ltr, taffy::Direction::Rtl] {
            let shape = Some(Rc::new(Shaping {
                direction: Some(direction),
                ..Default::default()
            }));
            let neutral_edges = [
                "Final status.",
                "(Item 42)",
                "!Ready",
                "One? Two!",
                "File 7",
            ];
            for text in [
                "פריטי ארכיון (2025)",
                "PDF (גרסה 3)",
                "ملفات المشروع (PDF 12)",
            ]
            .into_iter()
            .chain(
                neutral_edges
                    .into_iter()
                    .filter(|_| direction == taffy::Direction::Rtl),
            ) {
                let run = TextRun {
                    text: text.into(),
                    size: 12.,
                    weight: 600,
                    ink: Ink::Rgb(0),
                    italic: false,
                    underline: false,
                };
                for scale in [1., 1.25, 2.] {
                    for align in [TextAlign::Left, TextAlign::Right, TextAlign::Center] {
                        let style = TextStyle {
                            wrap: true,
                            align,
                            families: vec!["Segoe UI".into()],
                            ..Default::default()
                        };
                        for width in [None, Some(140. * scale), Some(67. * scale)] {
                            let mut layout = |runs: &[TextRun]| {
                                fonts.styled_runs(
                                    &shape,
                                    text,
                                    12. * scale,
                                    600,
                                    &style,
                                    width,
                                    runs,
                                    scale,
                                )
                            };
                            let plain = layout(&[]);
                            let rich = layout(std::slice::from_ref(&run));
                            assert_eq!(plain.lines.len(), rich.lines.len());
                            for (a, b) in plain.lines.iter().zip(&rich.lines) {
                                assert_eq!(
                                    a.line_w, b.line_w,
                                    "{text} {direction:?} {scale} {width:?}"
                                );
                                assert!(
                                    a.glyphs
                                        .iter()
                                        .map(|g| g.x)
                                        .eq(b.glyphs.iter().map(|g| g.x))
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cached_first_and_last_baselines_match_fresh_shaping() {
        use super::*;
        let mut fonts = Fonts::default();
        for (text, family) in [
            ("Left middle right", "Arial"),
            ("אב גד הו זח טי", "Segoe UI"),
        ] {
            for width in [140., 40., 73., 40., 140.] {
                for (wrap, ellipsis) in [(true, false), (false, true), (false, false)] {
                    let style = TextStyle {
                        wrap,
                        ellipsis,
                        families: vec![family.into()],
                        line_height: Some(21.),
                        ..Default::default()
                    };
                    let sample = |f: &mut Fonts| {
                        f.leaf_metrics(&None, text, 15., 600, &style, Some(width), &[])
                    };
                    let a = sample(&mut fonts);
                    let b = sample(&mut Fonts::default());
                    assert_eq!((a.first, a.last, a.size), (b.first, b.last, b.size));
                    if wrap && width == 40. {
                        assert!(a.last > a.first);
                    }
                }
            }
        }
    }

    #[test]
    fn overlapping_corners_share_the_tightest_side_scale() {
        let corners = [32., 8., 4., 16.];
        for (w, h) in [(20., 80.), (80., 24.)] {
            assert_eq!(
                super::normalize_corners([0., 0., w, h], corners),
                [16., 4., 2., 8.]
            );
        }
        let edges = [0., 0., 24., 32.];
        let right = [0., 10000., 10000., 0.];
        let expected = (4.5_f32.powi(2) + 15.5_f32.powi(2)).sqrt() - 16.;
        assert_eq!(super::distance_edges(edges, right, 12.5, 0.5), expected);
        assert_eq!(
            super::distance_edges(edges, [10000., 0., 0., 10000.], 11.5, 0.5),
            expected
        );
    }

    use super::*;
    #[cfg(all(windows, feature = "text-input"))]
    #[test]
    fn caret_stale_end_after_anchor_and_hint_loss_clears_cached_labels() {
        use taffy::prelude::*;
        let at = |x: f32, y: f32, w: f32, h: f32| Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(h),
            },
            ..Default::default()
        };
        for hint in [false, true] {
            let mut s = Scene::new(640, 400, 2.).unwrap();
            let panel = || Visual::Panel(Ink::Rgb(0xffffff), 0.);
            let owner = s
                .append(s.root(), at(245., 130., 40., 20.), panel())
                .unwrap();
            let field = s
                .append(s.root(), at(10., 10., 220., 32.), panel())
                .unwrap();
            let editor = s
                .append(field, at(4., 2., 150., 24.), Visual::Empty)
                .unwrap();
            s.text_field(editor, "Entry", "abc").unwrap();
            let mut style = at(10., 80., 0., 0.);
            style.size = Size::auto();
            let label = s
                .append(
                    s.root(),
                    style,
                    Visual::Text("Output".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_positioned_paint(label, true).unwrap();
            s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
                .unwrap();
            s.focus_preserving_modality(editor).unwrap();
            s.set_editor_selection(editor, 3, 3).unwrap();
            s.render().unwrap();
            assert!(s.foreground_text.contains(&label));
            let floating = if hint {
                s.anchored_hint(
                    owner,
                    panel(),
                    HintOptions {
                        width: Some(40.),
                        height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap()
            } else {
                s.anchored_overlay_with(
                    owner,
                    panel(),
                    OverlayOptions {
                        width: Some(40.),
                        height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap()
            };
            s.render().unwrap();
            let previous_len = s.list.len();
            s.apply(vec![Change::Layout(
                owner,
                Box::new(Style {
                    display: Display::None,
                    ..Default::default()
                }),
            )])
            .unwrap();
            s.resolve_layout(&mut Stats::default()).unwrap();
            assert!(!s.nodes.contains_key(&floating.1));
            assert!(previous_len > s.list.len());
            // Force the stale boundary independently of popup stacking order.
            let valid = s.nodes[&field.1].end;
            s.nodes.get_mut(&field.1).unwrap().end = previous_len;
            s.refresh_caret_overlay(true);
            s.refresh_positioned_text();
            assert!(s.overlay_start.is_none());
            assert!(s.overlay_labels.is_empty());
            assert!(!s.foreground_text.contains(&label));
            s.nodes.get_mut(&field.1).unwrap().end = valid;
            s.refresh_caret_overlay(true);
            s.refresh_positioned_text();
            assert!(s.foreground_text.contains(&label));
        }
    }

    #[test]
    fn rounded_single_side_stays_in_its_strip() {
        use taffy::prelude::*;
        for side in 0..4 {
            for width in [2., 2.5] {
                let mut scene = Scene::new(24, 24, 1.).unwrap();
                let mut edges = [0.; 4];
                edges[side] = width;
                let [left, top, right, bottom] = edges.map(length);
                let node = scene
                    .append(
                        scene.root(),
                        Style {
                            size: Size {
                                width: length(24.),
                                height: length(24.),
                            },
                            border: Rect {
                                left,
                                top,
                                right,
                                bottom,
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgba(0), 8.),
                    )
                    .unwrap();
                scene
                    .set_border_colors(node, Some([Ink::Rgb(0); 4]))
                    .unwrap();
                scene.render().unwrap();
                let sample = |u: usize, v: usize| {
                    let (x, y) = [(v, u), (u, v), (23 - v, u), (u, 23 - v)][side];
                    scene.pixels()[24 * y + x] & 255
                };
                assert_eq!(sample(0, 0), 255);
                assert_eq!(sample(1, 3), 255);
                assert_eq!(sample(12, 1), 0);
                if width == 2. {
                    assert_eq!(sample(12, 2), 255);
                } else {
                    assert!((126..=129).contains(&sample(12, 2)));
                }
            }
        }
    }

    #[test]
    fn transparent_border_clips_disk_background_without_changing_its_radius() {
        compare_disk_background(|scene| {
            scene.render().unwrap();
        });
    }

    #[cfg(all(windows, feature = "vulkan"))]
    #[test]
    #[ignore = "Requires Windows Skia GPU and RUVIS_TEST_LUID"]
    fn rounded_background_on_skia_gpu() {
        let luid = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
        let mut renderer = super::super::gpu::SkiaGpuRenderer::new(Some(luid)).unwrap();
        compare_disk_background(|scene| {
            let stats = renderer.render(scene, true).unwrap();
            assert!(stats.gpu_renderer.is_some() && !stats.skia_fallback);
            eprintln!("Skia Skia GPU {:?}", stats.gpu_renderer);
        });
    }

    fn compare_disk_background(mut submit: impl FnMut(&mut Scene)) {
        use taffy::prelude::*;
        for scale in [1., 2.] {
            let side = (40. * scale) as u32;
            let mut scene = Scene::new(side, side, scale).unwrap();
            for width in [0., 1., 2.] {
                let h = scene
                    .append(
                        scene.root(),
                        Style {
                            size: Size {
                                width: length(40.),
                                height: length(40.),
                            },
                            border: Rect {
                                left: length(width),
                                right: length(width),
                                top: length(width),
                                bottom: length(width),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0), 20.),
                    )
                    .unwrap();
                scene
                    .set_decoration(
                        h,
                        Decoration {
                            border: Some(Ink::Rgba(0)),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                submit(&mut scene);
                // Chrome 159 on Windows, black on white, first row at the silhouette.
                let (x, ref_gray) = match (side, width == 0.) {
                    (40, true) => (13, 255),
                    (40, false) => (13, 236),
                    (_, true) => (31, 231),
                    (_, false) => (31, 213),
                };
                eprintln!(
                    "side={side} border={width} x={x} gray={} reference={ref_gray}",
                    scene.pixels()[x] & 255
                );
                assert!(
                    (scene.pixels()[x] & 255).abs_diff(ref_gray) <= 3,
                    "side={side} border={width} got {} expected {ref_gray}",
                    scene.pixels()[x] & 255
                );
                scene.remove(h).unwrap();
            }
        }
    }

    #[test]
    #[cfg(feature = "svg")]
    fn vector_area_resolve_preserves_translucent_diagonal_coverage() {
        let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><path d="M0 0 L8 8 H0 Z" fill="red" opacity="0.5"/></svg>"#;
        let mut p = Pixmap::new(8, 8).unwrap();
        primitives::images::draw_svg(
            &Image::svg(svg).unwrap(),
            crate::ui::graphics::Transform::identity(),
            &mut p,
        );
        let diagonal = p.pixel(4, 4).unwrap();
        assert_eq!(diagonal.r(), diagonal.a());
        assert!(diagonal.a() > 0 && diagonal.a() < p.pixel(0, 7).unwrap().a());
        assert_eq!(p.pixel(7, 0).unwrap().a(), 0);
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn fractional_layout_does_not_wrap_again_at_paint_time() {
        use taffy::prelude::*;
        for scale in [1., 2.] {
            let mut scene = Scene::new(320, 120, scale).unwrap();
            let h = scene
                .append(
                    scene.root(),
                    Style {
                        position: Position::Absolute,
                        ..Default::default()
                    },
                    Visual::Text("After".into(), 14., 600, Ink::Rgb(0)),
                )
                .unwrap();
            let style = TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(20.),
                wrap: true,
                ..Default::default()
            };
            scene.set_text_style(h, style.clone()).unwrap();
            scene.render().unwrap();
            let wrapped = scene.pixels().to_vec();
            let logical = scene.layout_bounds(h).unwrap().unwrap()[2];
            let measured = scene.text_metrics(h, None).unwrap().width;
            assert!(logical >= measured);
            let n = &scene.nodes[&h.1];
            assert_eq!(n.label_width(scale), Some(logical * scale));
            assert_eq!(
                n.label_buffer(&mut scene.fonts, scale, n.label_width(scale))
                    .layout_runs()
                    .count(),
                1
            );
            scene
                .set_text_style(
                    h,
                    TextStyle {
                        wrap: false,
                        ..style
                    },
                )
                .unwrap();
            scene.render().unwrap();
            assert_eq!(wrapped, scene.pixels());
        }
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn system_face_for_shaped_label() {
        let mut fonts = Fonts::default();
        for (size, height) in [(14., 20.), (32., 44.)] {
            let style = TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(height),
                ..Default::default()
            };
            let b = fonts.styled("H", size, 400, &style, Some(100.));
            let run = aligned_runs(&b, 1.).next().unwrap();
            let glyph = &run.glyphs[0];
            let system = fonts.system.as_mut().unwrap();
            if system.context.family_by_name("Segoe UI").is_some() {
                let face = &system.faces[glyph.font_id];
                let font = &face.typeface;
                assert_eq!(font.post_script_name().unwrap(), "SegoeUI");
                assert_eq!(*font.font_style().weight(), 400);
                let key = glyph.physical((0., run.line_y)).cache_key;
                let (image, _) = super::skia_cpu::atlas_glyph(&mut fonts, key, 0x123456ff, 512)
                    .unwrap()
                    .unwrap();
                assert!(image.pixels().iter().any(|pixel| pixel.a() > 0));
                assert!(super::skia_cpu::atlas_glyph(&mut fonts, key, 0x123456ff, 1).is_err());
            }
        }
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn normal_line_height_uses_logical_font_metrics() {
        let mut fonts = Fonts::default();
        let mut style = TextStyle {
            families: vec!["Microsoft YaHei".into()],
            ..Default::default()
        };
        let _ = fonts.styled("Hg", 16., 400, &style, None);
        if fonts
            .system
            .as_mut()
            .unwrap()
            .context
            .family_by_name("Microsoft YaHei")
            .is_none()
        {
            return;
        }
        for scale in [1., 1.5, 2.] {
            for (size, height) in [(16., 21.), (24., 31.), (32., 42.)] {
                let buf =
                    fonts.styled_runs(&None, "Hg", size * scale, 700, &style, None, &[], scale);
                assert_eq!(
                    buf.layout_runs().next().unwrap().line_height,
                    height * scale
                );
            }
        }
        style.line_height = Some(18.5);
        let buf = fonts.styled("Hg", 24., 700, &style, None);
        assert_eq!(buf.layout_runs().next().unwrap().line_height, 18.5);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn browser_line_boxes_at_multiple_scales() {
        let mut fonts = Fonts::default();
        for (family, size, text, expected) in [
            ("Segoe UI", 14., "Action", [13., 14., 15., 15., 16.]),
            (
                "Segoe UI",
                14.,
                "Action\u{4e2d}\u{6587}",
                [13., 14., 15., 15., 16.],
            ),
            ("Arial", 14., "Action", [13., 13., 15., 15., 16.]),
            (
                "Microsoft YaHei",
                14.,
                "\u{4e2d}\u{6587}",
                [13., 14., 15., 15., 16.],
            ),
            ("Segoe UI", 16., "ABC", [14., 15., 16., 16., 17.]),
        ] {
            fonts.shape("A", size, 400);
            if fonts
                .system
                .as_mut()
                .unwrap()
                .context
                .family_by_name(family)
                .is_none()
            {
                continue;
            }
            for (height, baseline) in [16., 17., 20., 20.5, 22.4].into_iter().zip(expected) {
                for scale in [1., 1.25, 2.] {
                    let style = TextStyle {
                        families: vec![family.into()],
                        line_height: Some(height * scale),
                        ..Default::default()
                    };
                    let buf = fonts.styled(text, size * scale, 400, &style, None);
                    let run = aligned_runs(&buf, scale).next().unwrap();
                    assert_eq!(
                        run.line_y,
                        (baseline * scale).round(),
                        "{family} {text} {size}/{height} {scale}"
                    );
                }
            }
        }
    }

    #[test]
    fn baseline_and_system_fallback() {
        let mut fonts = Fonts::default();
        for size in [16., 32.] {
            let buf = fonts.shape("Hg\u{4e2d}\u{6587}", size, 400);
            let line = aligned_runs(&buf, 1.).next().unwrap();
            assert!(line.line_y > 0. && line.line_y < line.line_height);
            assert!(line.glyphs.len() >= 4);
            let has_cjk = fonts
                .system
                .as_mut()
                .unwrap()
                .context
                .family_by_name("Microsoft YaHei")
                .is_some();
            if has_cjk {
                assert!(line.glyphs.iter().all(|g| g.glyph_id != 0));
            }
        }
    }
}

#[cfg(all(feature = "window", test))]
#[test]
fn overlapping_discovery_keeps_independent_layouts() {
    let make = || {
        let mut s = Scene::new(120, 48, 1.).unwrap();
        s.warm_fonts();
        assert!(s.fonts.pending.is_none());
        s.append(
            s.root(),
            Default::default(),
            Visual::Text("Hello".into(), 18., 400, Ink::Rgb(0)),
        )
        .unwrap();
        s.warm_fonts();
        s
    };
    let mut a = make();
    let mut b = make();
    assert!(Rc::ptr_eq(
        a.fonts.pending.as_ref().unwrap(),
        b.fonts.pending.as_ref().unwrap()
    ));
    a.render().unwrap();
    b.render().unwrap();
    assert_eq!(a.pixels(), b.pixels());
    assert!(a.pixels().iter().any(|&x| x != 0xffffff));
    a.resize(180, 60, 1.).unwrap();
    a.set_render_timing(true);
    assert!(a.render().unwrap().layout_passes > 0);
    assert_eq!(
        a.bounds(a.root()).unwrap().unwrap().edges(),
        [0, 0, 180, 60]
    );
}
