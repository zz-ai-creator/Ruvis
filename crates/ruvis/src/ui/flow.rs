//! Inline line boxes in the free intervals left by floating siblings.
use super::*;
use taffy::{Display, Float, Position};

#[derive(Clone, Copy, PartialEq)]
struct Exclusion {
    left: bool,
    edge: f32,
    top: f32,
    bottom: f32,
}
#[derive(PartialEq)]
pub(super) struct Flow {
    pub width: f32,
    exclusions: Vec<Exclusion>,
    pub text: String,
    runs: Vec<TextRun>,
    inline_style: Option<std::rc::Rc<Shaping>>,
    offsets: Vec<[f32; 2]>,
    starts: Vec<usize>,
    pub height: f32,
    pub advance: f32,
    pub first: f32,
    pub last: f32,
}

impl Node {
    pub(super) fn source_line_start(&self, index: usize) -> usize {
        self.inline_flow
            .as_deref()
            .or(self.flow.as_deref())
            .and_then(|f| f.starts.get(index))
            .copied()
            .unwrap_or_else(|| {
                if index == 0 {
                    return 0;
                }
                if let Visual::Text(text, ..) = &self.visual {
                    text.match_indices('\n')
                        .nth(index - 1)
                        .map_or(0, |(pos, _)| pos + 1)
                } else {
                    0
                }
            })
    }
    pub(super) fn text_origin(&self, line: usize, scale: f32, baseline: f32) -> (f32, f32) {
        let [x, y] = self
            .inline_flow
            .as_deref()
            .or(self.flow.as_deref())
            .and_then(|f| f.offsets.get(line))
            .copied()
            .unwrap_or_default();
        (x * scale, baseline + (y * scale).round())
    }
    // Wrapping uses the logical content box. The snapped raster extent may
    // be narrower than the advance even when the entire line fits.
    pub(super) fn label_width(&self, scale: f32) -> Option<f32> {
        let [left, _, right] = self.text_insets;
        (self.text_style != TextStyle::default())
            .then(|| ((self.layout_bounds[2] - left - right) * scale).max(1.))
    }
    pub(super) fn label_buffer(
        &self,
        fonts: &mut paint::Fonts,
        scale: f32,
        width: Option<f32>,
    ) -> std::rc::Rc<super::text::Buffer> {
        let Visual::Text(text, size, weight, _) = &self.visual else {
            unreachable!()
        };
        // Reuse shaped text across viewport translations, independently of
        // the small general FIFO. A slot rebind clears this cache.
        if let Some(slot) = &self.grid_box
            && width.is_none()
            && self.runs.is_empty()
            && self.flow.is_none()
            && self.inline_flow.is_none()
            && text.len() <= 256
        {
            let mut cached = slot.label.borrow_mut();
            if let Some((density, data)) = &*cached
                && *density == scale
            {
                return data.clone();
            }
            let data = fonts.styled_runs(
                &self.typography,
                text,
                *size * scale,
                *weight,
                &self.text_style,
                None,
                &[],
                scale,
            );
            *cached = Some((scale, data.clone()));
            return data;
        }
        let mut style = self.text_style.clone();
        style.line_height = style.line_height.map(|v| v * scale);
        if let Some(flow) = self.inline_flow.as_deref().or(self.flow.as_deref()) {
            style.wrap = false;
            style.align = TextAlign::Left;
            fonts.styled_runs(
                flow.inline_style
                    .as_ref()
                    .map_or(&self.typography, |_| &flow.inline_style),
                &flow.text,
                *size * scale,
                *weight,
                &style,
                None,
                &flow.runs,
                scale,
            )
        } else {
            fonts.styled_runs(
                &self.typography,
                text,
                *size * scale,
                *weight,
                &style,
                width,
                &self.runs,
                scale,
            )
        }
    }
}
// Slice by byte offsets in the source label. A float can reflow any
// suffix, including one beginning halfway through a styled span.
pub(super) fn fragments(runs: &[TextRun], source: &str, part: &str) -> Vec<TextRun> {
    let start = part.as_ptr() as usize - source.as_ptr() as usize;
    let end = start + part.len();
    let mut base = 0;
    let mut out = Vec::new();
    for r in runs {
        if base >= end {
            break;
        }
        let next = base + r.text.len();
        if next > start && next > base {
            out.push(TextRun {
                text: source[start.max(base)..end.min(next)].to_owned(),
                ..*r
            });
        }
        base = next;
    }
    out
}
pub(super) fn slice_styles(n: &Node, text: &str, part: &str) -> Option<std::rc::Rc<Shaping>> {
    let style = n.typography.as_ref()?;
    if style.spans.is_empty() && style.per_run.is_empty() && style.breaks.is_empty() {
        return Some(style.clone());
    }
    let offset = part.as_ptr() as usize - text.as_ptr() as usize;
    let mut pos = 0;
    let mut out = Shaping {
        paragraph: style.paragraph,
        direction: style.direction,
        language: style.language,
        typography: style.typography.clone(),
        tab: style.tab,
        underline: style.underline,
        underline_style: style.underline_style,
        underline_color: style.underline_color,
        ..Default::default()
    };
    for (i, r) in n.runs.iter().enumerate() {
        if pos >= offset + part.len() {
            break;
        }
        pos += r.text.len();
        if pos > offset && !r.text.is_empty() {
            if let Some(ext) = style.spans.get(i) {
                out.spans.push(ext.clone());
            }
            if let Some(t) = style.breaks.get(i) {
                out.breaks.push(t.clone());
            }
            if let Some(t) = style.per_run.get(i) {
                out.per_run.push(t.clone());
            }
        }
    }
    Some(std::rc::Rc::new(out))
}
impl Flow {
    pub(super) fn prefixed(n: &Node, fonts: &mut paint::Fonts, width: Option<f32>) -> Self {
        let mut f = Self {
            width: width.unwrap_or(1_000_000.),
            exclusions: vec![Exclusion {
                left: true,
                edge: n.prefix.as_ref().unwrap().1[0],
                top: 0.,
                bottom: n.prefix.as_ref().unwrap().1[1],
            }],
            inline_style: None,
            text: String::new(),
            runs: vec![],
            offsets: vec![],
            starts: vec![],
            height: 0.,
            advance: 0.,
            first: 0.,
            last: 0.,
        };
        f.shape(n, fonts);
        f
    }

    pub(super) fn inline(
        n: &Node,
        parts: Vec<(std::ops::Range<usize>, [f32; 2])>,
        width: f32,
        height: f32,
        first: f32,
        last: f32,
    ) -> Self {
        let Visual::Text(text, ..) = &n.visual else {
            unreachable!()
        };
        let mut f = Self {
            width,
            height,
            first,
            last,
            advance: width,
            text: String::new(),
            runs: vec![],
            offsets: vec![],
            starts: vec![],
            exclusions: vec![],
            inline_style: None,
        };
        let mut breaks = Vec::new();
        let mut per_run = Vec::new();
        let mut spans = Vec::new();
        for (range, offset) in parts {
            if !f.offsets.is_empty() {
                f.text.push('\n');
                if let Some(r) = n.runs.first() {
                    f.runs.push(TextRun {
                        text: "\n".into(),
                        ..*r
                    });
                    spans.push(RunStyle::default());
                    breaks.push(RunParagraph::default());
                    per_run.push(Typography::default());
                }
            }
            f.starts.push(range.start);
            let part = &text[range];
            f.text.push_str(part);
            f.runs.extend(fragments(&n.runs, text, part));
            if let Some(style) = slice_styles(n, text, part) {
                breaks.extend(style.breaks.iter().cloned());
                per_run.extend(style.per_run.iter().cloned());
                spans.extend(style.spans.iter().cloned());
            }
            f.offsets.push(offset);
        }
        if let Some(s) = &n.typography
            && (!s.spans.is_empty() || !s.per_run.is_empty() || !s.breaks.is_empty())
        {
            f.inline_style = Some(std::rc::Rc::new(Shaping {
                spans: if s.spans.is_empty() { vec![] } else { spans },
                breaks: if s.breaks.is_empty() { vec![] } else { breaks },
                per_run: if s.per_run.is_empty() {
                    vec![]
                } else {
                    per_run
                },
                ..(**s).clone()
            }));
        }
        f
    }

    fn interval(&self, y: f32, height: f32) -> (f32, f32, f32) {
        let mut left = 0f32;
        let mut right = self.width;
        let mut next = f32::INFINITY;
        for f in &self.exclusions {
            if f.bottom <= y || f.top >= y + height {
                continue;
            }
            if f.left {
                left = left.max(f.edge)
            } else {
                right = right.min(f.edge)
            }
            next = next.min(f.bottom);
        }
        (left, right, next)
    }
    fn shape(&mut self, node: &Node, fonts: &mut paint::Fonts) {
        let Visual::Text(text, size, weight, _) = &node.visual else {
            return;
        };
        let style = &node.text_style;
        let height = style.line_height.unwrap_or_else(|| {
            fonts
                .styled(" ", *size, *weight, style, None)
                .layout_runs()
                .next()
                .map_or(*size, |line| line.line_height)
        });
        let [pw, ph] = node.prefix.as_deref().map_or([0.; 2], |p| p.1);
        self.advance = pw;
        let mut y = 0.;
        let mut used = 0.;
        for paragraph in text.split('\n') {
            let mut rest = paragraph;
            'lines: loop {
                let prefix = if y < ph { pw } else { 0. };
                let (left, right, next) = self.interval(y, height);

                if right <= left && next.is_finite() {
                    y = next;
                    continue;
                }
                let width = (right - left).max(1.);
                let spans = fragments(&node.runs, text, rest);
                let mut shaping = slice_styles(node, text, rest);
                // The atomic prefix is a break opportunity before the first word.
                // Preserve explicit paragraph wrapping, including anywhere.
                if pw > 0. && shaping.as_ref().is_none_or(|s| s.paragraph.is_none()) {
                    std::rc::Rc::make_mut(shaping.get_or_insert_with(Default::default)).paragraph =
                        Some(ParagraphStyle {
                            overflow_wrap: OverflowWrap::Normal,
                            ..Default::default()
                        });
                }
                let buffer = fonts.styled_runs(
                    &shaping,
                    rest,
                    *size,
                    *weight,
                    style,
                    Some(width),
                    &spans,
                    1.,
                );
                // Reuse all consecutive runs in this slot. A change of available
                // width is the only reason to reshape the remaining paragraph.
                let mut runs = paint::aligned_runs(&buffer, 1.).peekable();
                let mut start = 0;
                while let Some(run) = runs.next() {
                    let end = runs
                        .peek()
                        .and_then(|r| r.clusters.iter().map(|g| g.start).min())
                        .filter(|&n| n > start)
                        .unwrap_or(rest.len());
                    let part = rest[start..end].trim_matches([' ', '\t']);
                    if prefix > 0. && style.wrap && !rest.is_empty() && run.line_w > right - left {
                        y = ph;
                        continue 'lines;
                    }
                    if self.offsets.is_empty() {
                        self.first = y + run.line_y;
                    } else {
                        self.text.push('\n');
                        if let Some(r) = node.runs.first() {
                            self.runs.push(TextRun {
                                text: String::from("\n"),
                                ..*r
                            });
                        }
                    }
                    self.starts
                        .push(part.as_ptr() as usize - text.as_ptr() as usize);
                    if let Some(style) = slice_styles(node, text, part)
                        && (!style.spans.is_empty()
                            || !style.per_run.is_empty()
                            || !style.breaks.is_empty())
                    {
                        let shape = self.inline_style.get_or_insert_with(|| {
                            std::rc::Rc::new(Shaping {
                                spans: Vec::new(),
                                per_run: Vec::new(),
                                breaks: Vec::new(),
                                ..(*style).clone()
                            })
                        });
                        let out = std::rc::Rc::make_mut(shape);
                        if !style.breaks.is_empty() {
                            out.breaks.resize(self.runs.len(), RunParagraph::default());
                            out.breaks.extend(style.breaks.iter().cloned());
                        }
                        if !style.per_run.is_empty() {
                            out.per_run.resize(self.runs.len(), Typography::default());
                            out.per_run.extend(style.per_run.iter().cloned());
                        }
                        let dest = &mut out.spans;
                        dest.resize(self.runs.len(), RunStyle::default());
                        dest.extend(style.spans.iter().cloned());
                    }
                    self.text.push_str(part);
                    self.runs.extend(fragments(&node.runs, text, part));
                    let x = match style.align {
                        TextAlign::Left => left,
                        TextAlign::Right => right - run.line_w,
                        TextAlign::Center => (left + right - run.line_w) * 0.5,
                    };
                    self.offsets.push([x, y - used]);
                    self.advance = self.advance.max(run.line_w + prefix);
                    self.last = y + run.line_y - run.line_top;
                    y += run.line_height;
                    used += run.line_height;
                    start = end;
                    let (new_left, new_right, _) = self.interval(y, height);
                    if prefix > 0. || end == rest.len() || (left, right) != (new_left, new_right) {
                        break;
                    }
                }
                if start == 0 {
                    break;
                }
                rest = rest[start..].trim_start_matches([' ', '\t']);
                if rest.is_empty() {
                    break;
                }
            }
        }
        self.height = y.max(ph);
    }
}
impl Scene {
    /// Place an atomic image before the first text run, floating at the top left.
    /// Size is in logical pixels. Passing None clears the prefix.
    pub fn set_inline_prefix(
        &mut self,
        h: Handle,
        image: Option<Image>,
        size: [f32; 2],
    ) -> Result<(), Error> {
        self.set_prefix(h, image.map(PrefixSource::Single), size)
    }

    /// Set 1x and 2x prefix images in a single logical box. At paint time
    /// scales above 1 use the second image. Bitmaps use bilinear filtering.
    /// Passing None clears either kind of prefix.
    pub fn set_inline_prefix_sources(
        &mut self,
        h: Handle,
        images: Option<[Image; 2]>,
        size: [f32; 2],
    ) -> Result<(), Error> {
        self.set_prefix(h, images.map(PrefixSource::Density), size)
    }

    fn set_prefix(
        &mut self,
        h: Handle,
        image: Option<PrefixSource>,
        size: [f32; 2],
    ) -> Result<(), Error> {
        self.check(h)?;
        let n = &self.nodes[&h.1];
        if image.is_some()
            && (!matches!(n.visual, Visual::Text(..))
                || n.has_editor()
                || size.iter().any(|v| !v.is_finite() || *v <= 0.))
        {
            return Err(Error::Invalid);
        }
        let next = image.map(|im| (im, size));
        if n.prefix.as_deref() == next.as_ref() {
            return Ok(());
        }
        self.invalidate_style(h);
        let n = self.nodes.get_mut(&h.1).unwrap();
        n.prefix = next.map(Box::new);
        n.intrinsic = crate::ui::Intrinsic::Empty;
        n.flow = None;
        if n.text_style.wrap || n.prefix.is_some() {
            self.wrapped.insert(h.1);
        } else {
            self.wrapped.remove(&h.1);
        }
        self.layout.mark_dirty(h.1).unwrap();
        self.dirty.invalidate();
        Ok(())
    }

    fn exclusions(&self, key: NodeId) -> Option<Flow> {
        let parent = self.layout.parent(key)?;
        let style = self.layout.style(key).ok()?;
        if self.layout.style(parent).ok()?.display != Display::Block
            || style.display != Display::Block
            || style.position == Position::Absolute
            || style.float != Float::None
        {
            return None;
        }
        let label = self.placed_layout(key);
        let inset = label.padding + label.border;
        let width = label.size.width - inset.left - inset.right;
        if width <= 0. {
            return None;
        }
        let x = label.location.x + inset.left;
        let y = label.location.y + inset.top;
        let mut exclusions = Vec::new();
        use taffy::TraversePartialTree;
        for child in self.layout.child_ids(parent).take_while(|id| *id != key) {
            let st = self.layout.style(child).ok()?;
            if st.float == Float::None
                || st.display == Display::None
                || st.position == Position::Absolute
            {
                continue;
            }
            let f = self.placed_layout(child);
            let bottom = f.location.y + f.size.height + f.margin.bottom - y;
            if bottom <= 0. {
                continue;
            }
            let left = st.float == Float::Left;
            let edge = if left {
                f.location.x + f.size.width + f.margin.right
            } else {
                f.location.x - f.margin.left
            } - x;
            exclusions.push(Exclusion {
                left,
                edge,
                top: f.location.y - f.margin.top - y,
                bottom,
            });
        }
        (!exclusions.is_empty()).then_some(Flow {
            width,
            exclusions,
            inline_style: None,
            text: String::new(),
            runs: Vec::new(),
            offsets: Vec::new(),
            starts: Vec::new(),
            height: 0.,
            advance: 0.,
            first: 0.,
            last: 0.,
        })
    }
    pub(super) fn sync_flow(&mut self) -> bool {
        let mut changed = false;
        for key in self.wrapped.clone() {
            let n = &self.nodes[&key];
            if n.prefix.is_some() {
                let l = self.placed_layout(key);
                let p = l.padding + l.border;
                let width = (l.size.width - p.left - p.right).max(0.);
                if n.flow.as_ref().is_none_or(|f| f.width != width) {
                    let flow = Flow::prefixed(n, &mut self.fonts, Some(width));
                    self.invalidate_style(Handle(self.id, key));
                    self.nodes.get_mut(&key).unwrap().flow = Some(Box::new(flow));
                    self.layout.mark_dirty(key).unwrap();
                    changed = true;
                }
                continue;
            }
            let mut next = if matches!(n.visual, Visual::Text(..)) && !n.has_editor() {
                self.exclusions(key)
            } else {
                None
            };
            if n.flow.as_ref().map(|f| (f.width, &f.exclusions))
                == next.as_ref().map(|f| (f.width, &f.exclusions))
            {
                continue;
            }
            if let Some(flow) = &mut next {
                flow.shape(n, &mut self.fonts);
            }
            self.invalidate_style(Handle(self.id, key));
            self.nodes.get_mut(&key).unwrap().flow = next.map(Box::new);
            self.layout.mark_dirty(key).unwrap();
            changed = true;
        }
        changed
    }
}
