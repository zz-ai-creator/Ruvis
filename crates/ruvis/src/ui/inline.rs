//! Temporary box projection. The ownership tree is restored before input and paint.
use super::*;
#[path = "fixed_table.rs"]
mod fixed_table;
use std::collections::HashSet;
use taffy::{BoxSizing, Dimension, Display, Position};
/// Suppress descendant contributions to the intrinsic size of selected axes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SizeContainment {
    /// Use normal intrinsic measurements.
    #[default]
    None,
    /// Ignore intrinsic width in horizontal writing.
    Inline,
    /// Ignore both intrinsic dimensions.
    Both,
}
/// Parent font strut and wrapping behavior in logical pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineStyle {
    /// Logical font size.
    pub size: f32,
    /// CSS weight.
    pub weight: u16,
    /// Font stack, line height, wrapping and alignment.
    pub text: TextStyle,
}
impl Default for InlineStyle {
    fn default() -> Self {
        Self {
            size: 16.,
            weight: 400,
            text: TextStyle {
                wrap: true,
                ..Default::default()
            },
        }
    }
}
/// One horizontal line in parent content coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineLine {
    /// Top edge.
    pub top: f32,
    /// Total height including the parent strut.
    pub height: f32,
    /// Baseline from the top of the parent content.
    pub baseline: f32,
    /// Used horizontal advance.
    pub width: f32,
}
/// Vertical alignment of an atomic box within its parent line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum InlineAlignment {
    /// Use the inner line, flex or text baseline, falling back to the bottom margin edge.
    #[default]
    Baseline,
    /// Align the margin-box center half a parent x-height above the baseline.
    Middle,
    /// Supply the baseline distance from the border top in logical pixels.
    Offset(f32),
}
#[derive(Default)]
pub(super) struct Formatting {
    tables: HashMap<NodeId, usize>,
    fragments: HashSet<NodeId>,
    text_boxes: HashSet<NodeId>,
    pub(super) contents: HashSet<NodeId>,
    sizes: HashMap<NodeId, SizeContainment>,
    pub(super) lines: HashMap<NodeId, (InlineStyle, Vec<InlineLine>)>,
    bidi: HashMap<NodeId, InlineBidi>,
    directions: HashMap<NodeId, InlineDirection>,
    alignments: HashMap<NodeId, InlineAlignment>,
}
impl Formatting {
    pub(super) fn has_tables(&self) -> bool {
        !self.tables.is_empty()
    }
    pub fn remove(&mut self, k: NodeId) {
        self.tables.remove(&k);
        self.fragments.remove(&k);
        self.text_boxes.remove(&k);
        self.contents.remove(&k);
        self.sizes.remove(&k);
        self.lines.remove(&k);
        self.bidi.remove(&k);
        self.directions.remove(&k);
        self.alignments.remove(&k);
    }
}
#[derive(Default)]
pub(super) struct Projection {
    tree: Vec<(NodeId, Vec<NodeId>)>,
    isolated: Vec<(NodeId, Vec<NodeId>, SizeContainment, usize)>,
    styles: HashMap<NodeId, Style>,
    inline: Vec<NodeId>,
    table_tracks: Vec<fixed_table::Tracks>,
    intrinsic: Vec<(NodeId, NodeId)>,
    fit_rows: Vec<NodeId>,
    measuring_min: Vec<(NodeId, f32, f32)>,
    prepared: bool,
    stale: HashSet<NodeId>,
}
impl Scene {
    fn formatting_changed(&mut self, h: Handle) {
        self.invalidate_style(h);
        self.layout.mark_dirty(h.1).unwrap();
    }
    /// Omit the wrapper box without remounting descendants. The scene root cannot be flattened.
    pub fn set_display_contents(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled
            && (h.1 == self.root
                || self.top_layers.contains(&h)
                || self.nodes[&h.1].has_editor()
                || self.owns_grid_children(h)
                || self.rows.contains_key(&h))
        {
            return Err(Error::Invalid);
        }
        if if enabled {
            self.formatting.contents.insert(h.1)
        } else {
            self.formatting.contents.remove(&h.1)
        } {
            self.formatting_changed(h)
        }
        Ok(())
    }
    /// Set size containment on a box without changing its declared dimensions.
    pub fn set_size_containment(&mut self, h: Handle, mode: SizeContainment) -> Result<(), Error> {
        self.check(h)?;
        if self.formatting.sizes.get(&h.1).copied().unwrap_or_default() != mode {
            if mode == SizeContainment::None {
                self.formatting.sizes.remove(&h.1);
            } else {
                self.formatting.sizes.insert(h.1, mode);
            }
            self.formatting_changed(h)
        }
        Ok(())
    }
    /// Enable horizontal inline formatting or restore the declared layout algorithm.
    pub fn set_inline_context(
        &mut self,
        h: Handle,
        value: Option<InlineStyle>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if value.as_ref().is_some_and(|v| {
            !v.size.is_finite()
                || v.size <= 0.
                || v.size > 512.
                || !(1..=1000).contains(&v.weight)
                || v.text
                    .line_height
                    .is_some_and(|x| !x.is_finite() || x <= 0.)
        }) {
            return Err(Error::Invalid);
        }
        if self.formatting.lines.get(&h.1).map(|p| &p.0) != value.as_ref() {
            if let Some(v) = value {
                self.formatting.lines.insert(h.1, (v, Vec::new()));
            } else {
                self.formatting.lines.remove(&h.1);
            }
            self.formatting_changed(h)
        }
        Ok(())
    }
    /// Use the font box of a non-replaced inline text child. Leading affects
    /// the line, not the painted box. Atomic children keep their own sizes.
    pub fn set_inline_text_box(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let changed = if enabled {
            self.formatting.text_boxes.insert(h.1)
        } else {
            self.formatting.text_boxes.remove(&h.1)
        };
        if changed {
            self.formatting_changed(h);
        }
        Ok(())
    }
    /// Override an atomic child's baseline from its border top. None restores automatic alignment.
    pub fn set_inline_baseline(&mut self, h: Handle, value: Option<f32>) -> Result<(), Error> {
        self.set_inline_alignment(h, value.map(InlineAlignment::Offset).unwrap_or_default())
    }
    /// Set the alignment of an atomic inline item. Replaces a previous baseline override.
    pub fn set_inline_alignment(&mut self, h: Handle, value: InlineAlignment) -> Result<(), Error> {
        self.check(h)?;
        if matches!(value, InlineAlignment::Offset(v) if !v.is_finite()) {
            return Err(Error::Invalid);
        }
        if self
            .formatting
            .alignments
            .get(&h.1)
            .copied()
            .unwrap_or_default()
            != value
        {
            if value == InlineAlignment::Baseline {
                self.formatting.alignments.remove(&h.1);
            } else {
                self.formatting.alignments.insert(h.1, value);
            }
            self.formatting_changed(h)
        }
        Ok(())
    }
    /// Lines from the last layout.
    pub fn inline_lines(&self, h: Handle) -> Result<&[InlineLine], Error> {
        self.check(h)?;
        Ok(self.formatting.lines.get(&h.1).map_or(&[], |p| &p.1))
    }
    /// Measure a parent line strut without creating a text node.
    pub fn font_strut(&mut self, style: &InlineStyle) -> Result<TextMetrics, Error> {
        if !style.size.is_finite()
            || style.size <= 0.
            || style.size > 512.
            || !(1..=1000).contains(&style.weight)
            || style
                .text
                .line_height
                .is_some_and(|x| !x.is_finite() || x <= 0.)
        {
            return Err(Error::Invalid);
        }
        let b = self
            .fonts
            .styled(" ", style.size, style.weight, &style.text, None);
        let line = paint::aligned_runs(&b, 1.).next().ok_or(Error::Invalid)?;
        Ok(TextMetrics {
            width: 0.,
            baseline: line.line_y,
            height: line.line_height,
        })
    }
    pub(super) fn transparent_box(&self, k: NodeId) -> bool {
        self.formatting.contents.contains(&k)
            && self.layout.style(k).unwrap().display != Display::None
    }
    fn depth_of_box(&self, mut k: NodeId) -> usize {
        let mut d = 0;
        while let Some(p) = self.layout.parent(k) {
            k = p;
            d += 1;
        }
        d
    }
    /// Promote a mounted box into the viewport stack. Demotion restores normal flow.
    /// Ownership, focus and dismissal remain under application control.
    pub fn set_top_layer(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled
            && (h.1 == self.root
                || self.transparent_box(h.1)
                || self.popup.iter().chain(&self.hint).any(|p| p.root == h))
        {
            return Err(Error::Invalid);
        }
        if enabled != self.top_layers.contains(&h) {
            if enabled {
                self.top_layers.push(h)
            } else {
                self.top_layers.retain(|&v| v != h)
            }
            self.wake_branch(h.1);
            self.dirty.invalidate();
            self.invalidate_layers();
        }
        Ok(())
    }
    /// Persistent top layers from back to front, below transient modal layers.
    pub fn top_layers(&self) -> &[Handle] {
        &self.top_layers
    }
    pub(super) fn project_boxes(&mut self) -> Projection {
        let mut p = Projection {
            stale: std::mem::take(&mut self.formatting.fragments),
            ..Default::default()
        };
        for i in 0..self.top_layers.len() {
            let k = self.top_layers[i].1;
            if let Some(parent) = self.layout.parent(k)
                && parent != self.root
            {
                p.tree.push((parent, self.layout.children(parent).unwrap()));
                p.tree
                    .push((self.root, self.layout.children(self.root).unwrap()));
                self.layout.remove_child(parent, k).unwrap();
                self.layout.add_child(self.root, k).unwrap();
            }
            let mut s = self.layout.style(k).unwrap().clone();
            s.position = taffy::Position::Absolute;
            self.projected_style(k, &mut p, s);
        }
        for (k, (_, lines)) in &mut self.formatting.lines {
            if self.layout.style(*k).unwrap().display == Display::None
                || self.formatting.contents.contains(k)
            {
                lines.clear();
            }
        }
        let mut wrappers: Vec<_> = self
            .formatting
            .contents
            .iter()
            .copied()
            .filter(|&k| self.transparent_box(k))
            .collect();
        wrappers.sort_by_key(|&k| std::cmp::Reverse(self.depth_of_box(k)));
        for k in wrappers {
            let Some(parent) = self.layout.parent(k) else {
                continue;
            };
            let old = self.layout.children(parent).unwrap();
            let kids = self.layout.children(k).unwrap();
            let mut flat = old.clone();
            let at = old.iter().position(|&c| c == k).unwrap();
            flat.splice(at..=at, kids.iter().copied());
            self.layout.set_children(k, &[]).unwrap();
            self.layout.set_children(parent, &flat).unwrap();
            p.tree.push((k, kids));
            p.tree.push((parent, old));
        }
        self.project_tables(&mut p);
        self.intrinsic_columns(&mut p);
        p.inline = self
            .formatting
            .lines
            .keys()
            .copied()
            .filter(|&k| {
                !self.transparent_box(k) && self.layout.style(k).unwrap().display != Display::None
            })
            .collect();
        p.inline.sort_by_key(|&k| self.depth_of_box(k));
        for (&k, &mode) in &self.formatting.sizes {
            if self.transparent_box(k) {
                continue;
            }
            let kids = self.layout.children(k).unwrap();
            if !kids.is_empty() {
                p.isolated.push((k, kids, mode, self.depth_of_box(k)));
            }
        }
        p.isolated.sort_by_key(|&(_, _, _, d)| std::cmp::Reverse(d));
        self.detach_level(&p);
        p
    }
    // Isolate siblings in one solve. Outer constraints must be known first.
    fn detach_level(&mut self, p: &Projection) {
        if let Some(&(_, _, _, depth)) = p.isolated.last() {
            for &(node, _, _, d) in p.isolated.iter().rev() {
                if d != depth {
                    break;
                }
                self.layout.set_children(node, &[]).unwrap();
            }
        }
    }
    fn projected_style(&mut self, k: NodeId, p: &mut Projection, s: Style) {
        p.styles
            .entry(k)
            .or_insert_with(|| self.layout.style(k).unwrap().clone());
        self.layout.set_style(k, s).unwrap();
    }
    // A zero flex basis distributes an established width. It must not erase
    // content contributions when measuring an auto-width non-stretched item.
    fn intrinsic_columns(&mut self, p: &mut Projection) {
        use taffy::{AlignItems, FlexDirection};
        let column = |s: &Style| {
            matches!(
                s.flex_direction,
                FlexDirection::Column | FlexDirection::ColumnReverse
            )
        };
        for &item in self.nodes.keys() {
            let s = self.layout.style(item).unwrap();
            if s.size.width == Dimension::fit_content()
                && !matches!(s.position, Position::Absolute | Position::Fixed)
                && !self.formatting.sizes.contains_key(&item)
                && self.layout.parent(item).is_some_and(|parent| {
                    let inline = self.formatting.lines.contains_key(&parent);
                    (s.display == Display::Flex
                        && !column(s)
                        && (inline || self.layout.style(parent).unwrap().display == Display::Block))
                        || (inline && s.display == Display::Block)
                })
            {
                p.fit_rows.push(item);
            }
            if s.flex_basis != Dimension::length(0.)
                || s.flex_grow <= 0.
                || s.position == Position::Absolute
                || s.display == Display::None
            {
                continue;
            }
            let Some(mut node) = self.layout.parent(item) else {
                continue;
            };
            if self.layout.style(node).unwrap().display != Display::Flex
                || column(self.layout.style(node).unwrap())
            {
                continue;
            }
            while let Some(parent) = self.layout.parent(node) {
                let child = self.layout.style(node).unwrap();
                let outer = self.layout.style(parent).unwrap();
                if child.position == Position::Absolute {
                    // Auto-width absolute boxes shrink to fit unless both edges constrain them.
                    if matches!(child.display, Display::Flex | Display::Block)
                        && child.size.width == Dimension::auto()
                        && (child.inset.left.is_auto() || child.inset.right.is_auto())
                        && !self.formatting.sizes.contains_key(&node)
                    {
                        p.intrinsic.push((item, node));
                    }
                    break;
                }
                if !matches!(child.display, Display::Flex | Display::Block)
                    || child.size.width != Dimension::auto()
                    || !(outer.display == Display::Block
                        || (outer.display == Display::Flex && column(outer)))
                    || self.formatting.sizes.contains_key(&node)
                {
                    break;
                }
                if outer.display == Display::Flex
                    && !matches!(
                        child.align_self.unwrap_or(outer.align_items),
                        AlignItems::NORMAL | AlignItems::STRETCH
                    )
                {
                    p.intrinsic.push((item, node));
                    break;
                }
                node = parent;
            }
        }
        // Resolve enclosing widths before measuring nested lines.
        p.fit_rows
            .sort_by_key(|&k| std::cmp::Reverse(self.depth_of_box(k)));
        for &(item, _) in &p.intrinsic {
            let mut s = self.layout.style(item).unwrap().clone();
            s.flex_basis = Dimension::auto();
            self.layout.set_style(item, s).unwrap();
        }
    }
    fn distribute_columns(&mut self, p: &mut Projection) {
        let mut seen = HashSet::new();
        for (item, node) in std::mem::take(&mut p.intrinsic) {
            let mut s = self.layout.style(item).unwrap().clone();
            s.flex_basis = Dimension::length(0.);
            self.layout.set_style(item, s).unwrap();
            if !seen.insert(node) {
                continue;
            }
            let l = self.layout.layout(node).unwrap();
            let mut s = self.layout.style(node).unwrap().clone();
            let parent = self.layout.parent(node).unwrap();
            let container = self.layout.layout(parent).unwrap();
            let available = if s.position == Position::Absolute {
                use taffy::util::ResolveOrZero;
                // Absolute insets resolve against the padding box, excluding the gutter.
                let basis = (container.size.width
                    - container.border.left
                    - container.border.right
                    - container.scrollbar_size.width)
                    .max(0.);
                let resolve = |edge: taffy::LengthPercentageAuto| {
                    edge.resolve_or_zero(Some(basis), |_, _| 0.)
                };
                basis - resolve(s.inset.left) - resolve(s.inset.right)
            } else {
                container.content_box_size().width
            } - l.margin.left
                - l.margin.right;
            let width = l.size.width.min(available);
            let inset = if s.box_sizing == BoxSizing::BorderBox {
                0.
            } else {
                l.size.width - l.content_box_size().width
            };
            s.size.width = Dimension::length((width - inset).max(0.));
            self.projected_style(node, p, s);
        }
    }
    // A single flex line can return its full flex basis even under a
    // definite fit-content constraint. Ask the layout engine for the lower
    // bound only when that line actually exceeds its containing block.
    fn fit_rows(&mut self, p: &mut Projection) -> bool {
        if !p.measuring_min.is_empty() {
            for (item, available, upper) in std::mem::take(&mut p.measuring_min) {
                let mut style = self.layout.style(item).unwrap().clone();
                let layout = self.layout.layout(item).unwrap();
                let min = if style.box_sizing == BoxSizing::ContentBox {
                    layout.content_box_width()
                } else {
                    layout.size.width
                };
                let width = available.max(min).min(upper);
                style.size.width = Dimension::length(width);
                self.layout.set_style(item, style).unwrap();
            }
            return true;
        }
        let mut measuring_depth = None;
        while let Some(&item) = p.fit_rows.last() {
            let depth = self.depth_of_box(item);
            if measuring_depth.is_some_and(|d| d != depth) {
                break;
            }
            p.fit_rows.pop();
            let parent = self.layout.parent(item).unwrap();
            let container = self.layout.layout(parent).unwrap();
            let l = self.layout.layout(item).unwrap();
            let available = container.content_box_width() - l.margin.left - l.margin.right;
            if available >= l.size.width {
                continue;
            }
            let mut style = self.layout.style(item).unwrap().clone();
            let inset = if style.box_sizing == BoxSizing::ContentBox {
                l.size.width - l.content_box_width()
            } else {
                0.
            };
            measuring_depth = Some(depth);
            p.measuring_min
                .push((item, available - inset, l.size.width - inset));
            style.size.width = Dimension::min_content();
            self.projected_style(item, p, style);
        }
        !p.measuring_min.is_empty()
    }
    pub(super) fn next_projection(&mut self, p: &mut Projection) -> bool {
        if let Some(&(_, _, _, depth)) = p.isolated.last() {
            while p.isolated.last().is_some_and(|(_, _, _, d)| *d == depth) {
                let (k, kids, mode, _) = p.isolated.pop().unwrap();
                let l = self.layout.layout(k).unwrap();
                let mut s = self.layout.style(k).unwrap().clone();
                let size = if s.box_sizing == BoxSizing::BorderBox {
                    l.size
                } else {
                    l.content_box_size()
                };
                s.size.width = Dimension::length(size.width);
                if mode == SizeContainment::Both {
                    s.size.height = Dimension::length(size.height);
                }
                self.layout.set_children(k, &kids).unwrap();
                self.projected_style(k, p, s);
            }
            self.detach_level(p);
            return true;
        }
        if !p.intrinsic.is_empty() {
            self.distribute_columns(p);
            return true;
        }
        if !p.table_tracks.is_empty() && self.resolve_table_tracks(p) {
            return true;
        }
        if (p.prepared || p.inline.is_empty()) && self.fit_rows(p) {
            return true;
        }
        if p.inline.is_empty() {
            return false;
        }
        if !p.prepared {
            p.prepared = true;
            for k in p.inline.clone() {
                let mut s = self.layout.style(k).unwrap().clone();
                s.display = Display::Flex;
                s.flex_direction = taffy::FlexDirection::Row;
                s.flex_wrap = taffy::FlexWrap::NoWrap;
                s.align_items = taffy::AlignItems::START;
                self.projected_style(k, p, s);
                for c in self.layout.children(k).unwrap() {
                    let mut cs = self.layout.style(c).unwrap().clone();
                    cs.flex_shrink = 0.;
                    cs.flex_grow = 0.;
                    cs.align_self = Some(taffy::AlignSelf::START);
                    self.projected_style(c, p, cs);
                }
            }
        } else if let Some(&first) = p.inline.last() {
            let depth = self.depth_of_box(first);
            while p
                .inline
                .last()
                .is_some_and(|&id| self.depth_of_box(id) == depth)
            {
                let k = p.inline.pop().unwrap();
                self.format_lines(k, p);
            }
        }
        true
    }
    pub(super) fn restore_boxes(&mut self, p: Projection) {
        for k in p.stale {
            let n = self.nodes.get_mut(&k).unwrap();
            n.inline_flow = None;
            n.clear_layer();
            if let Some(d) = n.draw {
                self.damage.invalidate(d.clip);
            }
        }
        for (k, s) in p.styles {
            self.layout.set_style(k, s).unwrap();
        }
        for (k, kids) in p.tree.into_iter().rev() {
            self.layout.set_children(k, &kids).unwrap();
        }
    }
}

/// Base direction of inline fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineDirection {
    /// Resolve from text.
    Auto,
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
}
/// Directional scope of a child in a directed inline context.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InlineBidi {
    /// Isolate from neighbouring text.
    Isolate(InlineDirection),
    /// Force an explicit direction.
    Override(InlineDirection),
    /// Apply a directional override inside an isolate.
    IsolateOverride(InlineDirection),
}
impl Scene {
    /// Set the child's scope. Auto is only valid for isolation.
    pub fn set_inline_bidi(&mut self, h: Handle, mode: Option<InlineBidi>) -> Result<(), Error> {
        self.check(h)?;
        use InlineBidi::*;
        if matches!(
            mode,
            Some(Override(InlineDirection::Auto) | IsolateOverride(InlineDirection::Auto))
        ) {
            return Err(Error::Invalid);
        }
        if self.formatting.bidi.get(&h.1).copied() != mode {
            if let Some(m) = mode {
                self.formatting.bidi.insert(h.1, m);
            } else {
                self.formatting.bidi.remove(&h.1);
            }
            self.formatting_changed(h);
        }
        Ok(())
    }
    /// Reorder visual fragments without moving nodes.
    pub fn set_inline_direction(
        &mut self,
        h: Handle,
        value: Option<InlineDirection>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if self.formatting.directions.get(&h.1).copied() != value {
            if let Some(d) = value {
                self.formatting.directions.insert(h.1, d);
            } else {
                self.formatting.directions.remove(&h.1);
            }
            self.formatting_changed(h)
        }
        Ok(())
    }
    fn reorder_inline(&self, items: &mut [Item], dir: InlineDirection) {
        use unicode_bidi::{BidiInfo, Level};
        let mut text = String::new();
        let mut starts = Vec::with_capacity(items.len());
        for i in items.iter() {
            if let (Some(r), Visual::Text(s, ..)) = (&i.text, &self.nodes[&i.key].visual)
                && r.start > 0
                && s.as_bytes()[r.start - 1] == b'\n'
            {
                text.push('\n');
            }
            use InlineBidi::*;
            use InlineDirection::*;
            let (prefix, suffix) = match self.formatting.bidi.get(&i.key) {
                Some(Isolate(Auto)) => ("\u{2068}", "\u{2069}"),
                Some(Isolate(Rtl)) => ("\u{2067}", "\u{2069}"),
                Some(Isolate(Ltr)) => ("\u{2066}", "\u{2069}"),
                Some(Override(Rtl)) => ("\u{202e}", "\u{202c}"),
                Some(Override(Ltr)) => ("\u{202d}", "\u{202c}"),
                Some(IsolateOverride(Rtl)) => ("\u{2067}\u{202e}", "\u{202c}\u{2069}"),
                Some(IsolateOverride(Ltr)) => ("\u{2066}\u{202d}", "\u{202c}\u{2069}"),
                _ => ("", ""),
            };
            let outer = text.len();
            text.push_str(prefix);
            starts.push(
                if prefix.starts_with(['\u{2066}', '\u{2067}', '\u{2068}']) {
                    outer
                } else {
                    text.len()
                },
            );
            if let (Some(r), Visual::Text(s, ..)) = (&i.text, &self.nodes[&i.key].visual)
                && !r.is_empty()
            {
                text.push_str(&s[r.clone()]);
            } else {
                text.push('\u{fffc}');
            }
            text.push_str(suffix);
        }
        let info = BidiInfo::new(
            &text,
            match dir {
                InlineDirection::Auto => None,
                InlineDirection::Ltr => Some(Level::ltr()),
                InlineDirection::Rtl => Some(Level::rtl()),
            },
        );
        let mut base = 0;
        for line in items.chunk_by_mut(|a, b| a.line == b.line) {
            let levels: Vec<_> = starts[base..base + line.len()]
                .iter()
                .map(|&i| info.levels[i])
                .collect();
            let mut x = 0.;
            for index in BidiInfo::reorder_visual(&levels) {
                let i = &mut line[index];
                i.x = x + i.left;
                x += i.advance;
            }
            base += line.len();
        }
    }
}
struct Item {
    advance: f32,
    left: f32,
    key: NodeId,
    x: f32,
    ascent: f32,
    width: f32,
    height: f32,
    text: Option<std::ops::Range<usize>>,
    // Signed leading above and below the font box, and inline start inset.
    leading: [f32; 2],
    inset: f32,
    line: usize,
}
impl Scene {
    // A flex container exports its first baseline to the surrounding line.
    // Accumulate local offsets, including alignment within each nested flex box.
    fn atomic_baseline(&mut self, mut key: NodeId) -> f32 {
        let mut top = 0.;
        let mut outer = true;
        loop {
            let l = *self.layout.layout(key).unwrap();
            // `top` already includes each descendant's location. Add only
            // the local border and padding to reach its content baseline.
            let content_top = top + l.border.top + l.padding.top;
            if let Some((_, lines)) = self.formatting.lines.get(&key) {
                let line = if outer { lines.last() } else { lines.first() };
                if let Some(line) = line {
                    return content_top + line.baseline;
                }
            }
            let node = &self.nodes[&key];
            if matches!(&node.visual, Visual::Text(t, ..) if !t.is_empty())
                && !node.has_editor()
                && let Ok(metrics) =
                    self.text_metrics(Handle(self.id, key), Some(l.content_box_width()))
            {
                return content_top + metrics.baseline;
            }
            let style = self.layout.style(key).unwrap();
            if style.display != Display::Flex {
                return top + l.size.height + if outer { l.margin.bottom } else { 0. };
            }
            let mut first = None;
            for c in self.layout.children(key).unwrap() {
                let child = self.layout.style(c).unwrap();
                if child.display == Display::None || child.position == Position::Absolute {
                    continue;
                }
                first.get_or_insert(c);
                if matches!(
                    style.flex_direction,
                    taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse
                ) && style.flex_wrap == taffy::FlexWrap::NoWrap
                    && child.align_self.unwrap_or(style.align_items) == taffy::AlignItems::BASELINE
                {
                    first = Some(c);
                    break;
                }
            }
            let Some(item) = first else {
                return top + l.size.height + if outer { l.margin.bottom } else { 0. };
            };
            top += self.layout.layout(item).unwrap().location.y;
            key = item;
            outer = false;
        }
    }

    fn format_lines(&mut self, k: NodeId, p: &mut Projection) {
        let spec = self.formatting.lines[&k].0.clone();
        let strut = self.font_strut(&spec).unwrap();
        let mut x_height = None;
        let parent = *self.layout.layout(k).unwrap();
        let limit = parent.content_box_width().max(0.);
        let mut items = Vec::new();
        let mut lines = Vec::new();
        let mut pen = 0f32;
        let mut up = strut.baseline;
        let mut down = strut.height - up;
        let mut y = 0.;
        let finish = |lines: &mut Vec<InlineLine>,
                      pen: &mut f32,
                      up: &mut f32,
                      down: &mut f32,
                      y: &mut f32| {
            lines.push(InlineLine {
                top: *y,
                width: *pen,
                height: *up + *down,
                baseline: *y + *up,
            });
            *y += *up + *down;
            *pen = 0.;
            *up = strut.baseline;
            *down = strut.height - strut.baseline;
        };
        for c in self.layout.children(k).unwrap() {
            let cs = self.layout.style(c).unwrap();
            if cs.display == Display::None || cs.position == Position::Absolute {
                continue;
            }
            let l = *self.layout.layout(c).unwrap();
            let n = &self.nodes[&c];
            let margin = l.margin;
            let font_box = self.formatting.text_boxes.contains(&c);
            let edges = l.padding + l.border;
            if let Visual::Text(text, size, weight, _) = &n.visual
                && cs.size.width.is_auto()
                && cs.size.height.is_auto()
                && !n.has_editor()
                && !self.formatting.alignments.contains_key(&c)
                && (font_box || edges.horizontal_axis_sum() == 0.)
            {
                let rtl = cs.direction == taffy::Direction::Rtl;
                let (start_edge, end_edge) = if rtl {
                    (edges.right + margin.right, edges.left + margin.left)
                } else {
                    (edges.left + margin.left, edges.right + margin.right)
                };
                let mut style = n.text_style.clone();
                style.wrap = spec.text.wrap;
                style.align = TextAlign::Left;
                let mut start = 0;
                for (para, paragraph) in text.split('\n').enumerate() {
                    if para > 0 {
                        finish(&mut lines, &mut pen, &mut up, &mut down, &mut y);
                    }
                    let mut rest = paragraph;
                    loop {
                        let start_space = if font_box && start == 0 {
                            start_edge
                        } else {
                            0.
                        };
                        let available = (limit - pen - start_space).max(0.);
                        let runs = flow::fragments(&n.runs, text, rest);
                        let mut shape = flow::slice_styles(n, text, rest);
                        // A new formatting context uses normal word boundaries unless
                        // the host explicitly enables emergency breaking.
                        if shape.as_ref().is_none_or(|t| t.paragraph.is_none()) {
                            let mut t = shape.as_deref().cloned().unwrap_or_default();
                            t.paragraph = Some(ParagraphStyle::default());
                            shape = Some(std::rc::Rc::new(t));
                        }
                        let buffer = self.fonts.styled_runs(
                            &shape,
                            rest,
                            *size,
                            *weight,
                            &style,
                            Some(available.max(0.01)),
                            &runs,
                            1.,
                        );
                        let mut shaped = paint::aligned_runs(&buffer, 1.).peekable();
                        let mut consumed = 0;
                        let partial = pen > 0.;
                        while let Some(line) = shaped.next() {
                            let end = shaped
                                .peek()
                                .and_then(|r| r.clusters.iter().map(|g| g.start).min())
                                .filter(|&v| v > consumed)
                                .unwrap_or(rest.len());
                            // Hanging spaces are outside the wrapped line advance. At
                            // the end of a leaf they still separate adjacent inline boxes.
                            let advance = if end == rest.len() && rest.ends_with([' ', '\t']) {
                                line.clusters
                                    .iter()
                                    .map(|g| g.x + g.w)
                                    .fold(line.line_w, f32::max)
                            } else {
                                line.line_w
                            };
                            let ascent = line.line_y - line.line_top;
                            let height = line.line_height;
                            let first = font_box && start + consumed == 0;
                            let last = font_box && start + end == text.len();
                            let advance = if font_box {
                                paint::Fonts::intrinsic_width(advance)
                                    + if first { start_edge } else { 0. }
                                    + if last { end_edge } else { 0. }
                            } else {
                                advance
                            };
                            let fit = if font_box { advance } else { line.line_w };
                            if spec.text.wrap && pen > 0. && pen + fit > limit {
                                finish(&mut lines, &mut pen, &mut up, &mut down, &mut y);
                                break;
                            }
                            let (left, right) = if rtl { (last, first) } else { (first, last) };
                            let left_margin = if left { margin.left } else { 0. };
                            let right_margin = if right { margin.right } else { 0. };
                            let leading = if font_box {
                                [
                                    ascent - line.max_ascent.round(),
                                    height - ascent - line.max_descent.round(),
                                ]
                            } else {
                                [0.; 2]
                            };
                            items.push(Item {
                                key: c,
                                x: pen + left_margin,
                                advance,
                                left: left_margin,
                                ascent,
                                width: advance - left_margin - right_margin,
                                height,
                                leading,
                                inset: if left { edges.left } else { 0. },
                                text: Some(start + consumed..start + end),
                                line: lines.len(),
                            });
                            pen += advance;
                            up = up.max(ascent);
                            down = down.max(height - ascent);
                            consumed = end;
                            if end == rest.len() {
                                break;
                            }
                            finish(&mut lines, &mut pen, &mut up, &mut down, &mut y);
                            if partial {
                                break;
                            }
                        }
                        start += consumed;
                        if consumed == rest.len() || consumed == 0 && !partial {
                            break;
                        }
                        rest = &rest[consumed..];
                    }
                    start += 1;
                }
                continue;
            }
            let width = l.size.width;
            let height = l.size.height;
            let advance = margin.left + width + margin.right;
            if spec.text.wrap && pen > 0. && pen + advance > limit {
                finish(&mut lines, &mut pen, &mut up, &mut down, &mut y);
            }
            let ascent = match self
                .formatting
                .alignments
                .get(&c)
                .copied()
                .unwrap_or_default()
            {
                InlineAlignment::Offset(v) => v,
                InlineAlignment::Middle => {
                    let ex = *x_height.get_or_insert_with(|| {
                        let run = self
                            .fonts
                            .styled("x", spec.size, spec.weight, &spec.text, None);
                        run.lines
                            .first()
                            .and_then(|l| l.glyphs.first())
                            .and_then(|g| self.fonts.system.as_ref()?.faces.get(g.font_id))
                            .map(|face| face.font(spec.size).metrics().1.x_height)
                            .filter(|v| *v > 0.)
                            .unwrap_or(spec.size * 0.5)
                    });
                    (height + margin.bottom - margin.top + ex) * 0.5
                }
                InlineAlignment::Baseline => self.atomic_baseline(c),
            };
            items.push(Item {
                key: c,
                x: pen + margin.left,
                advance,
                left: margin.left,
                ascent,
                width,
                height,
                text: None,
                leading: [0.; 2],
                inset: 0.,
                line: lines.len(),
            });
            up = up.max(ascent + margin.top);
            down = down.max(height - ascent + margin.bottom);
            pen += advance;
        }
        if items.last().is_some_and(|i| i.line == lines.len()) {
            finish(&mut lines, &mut pen, &mut up, &mut down, &mut y);
        }
        if let Some(&d) = self.formatting.directions.get(&k) {
            self.reorder_inline(&mut items, d);
        }
        for item in &mut items {
            let free = limit - lines[item.line].width;
            item.x += match spec.text.align {
                TextAlign::Left => 0.,
                TextAlign::Right => free,
                TextAlign::Center => free * 0.5,
            };
        }
        for group in items.chunk_by(|a, b| a.key == b.key) {
            let c = group[0].key;
            let top = |i: &Item| lines[i.line].baseline - i.ascent;
            let left = group.iter().map(|i| i.x).fold(f32::INFINITY, f32::min);
            let right = group.iter().map(|i| i.x + i.width).fold(left, f32::max);
            let layout = self.layout.layout(c).unwrap();
            let edges = if group[0].text.is_some() && self.formatting.text_boxes.contains(&c) {
                layout.padding + layout.border
            } else {
                taffy::Rect::default()
            };
            let first = top(&group[0]) + group[0].leading[0];
            let last = group.last().unwrap();
            let bottom = top(last) + last.height - last.leading[1];
            let mut s = self.layout.style(c).unwrap().clone();
            s.position = Position::Absolute;
            let defaults: Style = Default::default();
            s.margin = defaults.margin;
            s.inset = taffy::Rect {
                left: taffy::LengthPercentageAuto::length(parent.padding.left + left),
                top: taffy::LengthPercentageAuto::length(parent.padding.top + first - edges.top),
                ..defaults.inset
            };
            s.inset.right = taffy::LengthPercentageAuto::auto();
            s.inset.bottom = taffy::LengthPercentageAuto::auto();
            s.box_sizing = BoxSizing::BorderBox;
            s.size = Size {
                width: Dimension::length(right - left),
                height: Dimension::length(bottom - first + edges.vertical_axis_sum()),
            };
            if group[0].text.is_some() {
                let n = self.nodes.get_mut(&c).unwrap();
                let mut used = 0.;
                let mut parts = Vec::new();
                for i in group {
                    parts.push((
                        i.text.clone().unwrap(),
                        [i.x + i.inset - left - edges.left, top(i) - first - used],
                    ));
                    used += i.height;
                }
                let next = flow::Flow::inline(
                    n,
                    parts,
                    right - left - edges.horizontal_axis_sum(),
                    bottom - first,
                    group[0].ascent - group[0].leading[0],
                    top(last) - first + last.ascent,
                );
                if n.inline_flow.as_deref() != Some(&next) {
                    n.inline_flow = Some(Box::new(next));
                    n.clear_layer();
                    if let Some(draw) = n.draw {
                        self.damage.invalidate(draw.clip);
                    }
                }
                p.stale.remove(&c);
                self.formatting.fragments.insert(c);
            }
            self.projected_style(c, p, s);
        }
        let mut s = self.layout.style(k).unwrap().clone();
        if s.size.height.is_auto() {
            let extra = if s.box_sizing == BoxSizing::BorderBox {
                parent.size.height - parent.content_box_height()
            } else {
                0.
            };
            s.size.height = Dimension::length(y + extra);
        }
        if s.size.width.is_auto() {
            s.size.width = Dimension::length(if s.box_sizing == BoxSizing::BorderBox {
                parent.size.width
            } else {
                limit
            });
        }
        self.projected_style(k, p, s);
        self.formatting.lines.get_mut(&k).unwrap().1 = lines;
    }
}
