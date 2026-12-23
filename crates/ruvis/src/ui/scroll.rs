use super::*;
use taffy::{
    Position, TraversePartialTree,
    style_helpers::{length, percent},
};
/// Keyboard movement within a vertical viewport.
#[derive(Debug, Clone, Copy)]
pub enum ScrollKey {
    /// Signed number of rows.
    Line(i32),
    /// Signed number of viewport heights.
    Page(i32),
    /// First row.
    Start,
    /// Last row.
    End,
}
/// Wheel propagation at a nested viewport boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollChain {
    /// Pass only axes which could not move, preserving the default wheel behavior.
    Edge,
    /// Pass the unconsumed fraction of a wheel event to ancestors.
    Remainder,
    /// Never propagate beyond this viewport.
    Contain,
}
impl Scene {
    /// Choose how unused wheel movement crosses this viewport boundary.
    pub fn set_scroll_chain(&mut self, h: Handle, chain: ScrollChain) -> Result<(), Error> {
        self.set_scroll_chain_axes(h, [chain; 2])
    }
    /// Horizontal then vertical wheel chaining.
    pub fn set_scroll_chain_axes(
        &mut self,
        h: Handle,
        chain: [ScrollChain; 2],
    ) -> Result<(), Error> {
        self.scrolls.get_mut(&h).ok_or(Error::Invalid)?.chain = chain;
        Ok(())
    }
    /// Collect edge deltas independently of propagation, without drawing a platform effect.
    pub fn set_scroll_feedback(&mut self, h: Handle, axes: [bool; 2]) -> Result<(), Error> {
        let s = self.scrolls.get_mut(&h).ok_or(Error::Invalid)?;
        s.feedback = axes;
        for (v, on) in s.boundary.iter_mut().zip(axes) {
            if !on {
                *v = 0.
            }
        }
        Ok(())
    }
    /// Consume accumulated horizontal and vertical edge deltas in logical pixels.
    pub fn take_scroll_boundary(&mut self, h: Handle) -> Result<[f64; 2], Error> {
        Ok(std::mem::take(
            &mut self.scrolls.get_mut(&h).ok_or(Error::Invalid)?.boundary,
        ))
    }
}
/// Vertical alignment for direct virtual list navigation in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListAlign {
    /// Align the row top to the viewport top.
    Start,
    /// Align the row and viewport centers.
    Center,
    /// Align the row bottom to the viewport bottom.
    End,
    /// Move the shortest distance to show the row, or to fill the view for tall rows.
    #[default]
    Nearest,
}
impl ListAlign {
    fn offset(self, (top, bottom): (f64, f64), view: f64, current: f64) -> f64 {
        let end = bottom - view;
        match self {
            Self::Start => top,
            Self::Center => top + (end - top) * 0.5,
            Self::End => end,
            Self::Nearest => current.clamp(top.min(end), top.max(end)),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowTarget {
    Index(usize),
    Key(u64),
}
fn row_style(i: usize, height: f64) -> Style {
    let mut style = Style {
        position: Position::Absolute,
        size: Size {
            width: percent(1.),
            height: length(height as f32),
        },
        ..Default::default()
    };
    style.inset.top = length((i as f64 * height) as f32);
    style.inset.left = length(0.);
    style
}

fn simple_label(n: &Node) -> bool {
    matches!(n.visual, Visual::Text(..))
        && !n.native
        && !n.has_editor()
        && n.text_style == TextStyle::default()
        && n.typography.is_none()
        && n.runs.is_empty()
        && n.text_insets == [0.; 3]
        && n.selected_text.is_none()
        && n.text_shadows.is_none()
        && n.flow.is_none()
        && n.inline_flow.is_none()
        && n.surface_base.is_none()
}

struct List {
    count: usize,
    height: f64,
    first: usize,
    slots: Vec<Handle>,
    row: Box<dyn Fn(usize) -> Visual>,
}
pub(super) struct Scroll {
    chain: [ScrollChain; 2],
    feedback: [bool; 2],
    boundary: [f64; 2],
    pub(super) motion: Option<ClockId>,
    auto: bool,
    x: f64,
    max_x: f64,
    horizontal: bool,
    vertical: bool,
    pub(super) bars: bool,
    pub(super) extent: f64,
    pub(super) offset: f64,
    pub(super) view: f64,
    list: Option<List>,
    pending_row: Option<(RowTarget, ListAlign)>,
}
impl Scroll {
    pub(super) fn retain_row_target(&mut self, rows: &rows::Rows) {
        self.pending_row = self.pending_row.filter(|(target, _)| match *target {
            RowTarget::Key(k) => rows.position(k).is_some(),
            RowTarget::Index(i) => rows.bounds(i).is_some(),
        });
    }

    pub(super) fn translation(&self) -> f32 {
        (self.offset - self.list.as_ref().map_or(0., |l| l.first as f64 * l.height)) as f32
    }
}
impl Scene {
    /// Configure horizontal overflow and optional draggable overlay indicators.
    pub fn scroll_axes(&mut self, h: Handle, horizontal: bool, bars: bool) -> Result<(), Error> {
        if let Some(s) = self.scrolls.get_mut(&h).filter(|s| !s.auto) {
            s.horizontal = horizontal;
            s.bars = bars;
            self.invalidate_style(h);
            return Ok(());
        }
        self.set_scroll_axes(h, horizontal, true, bars)
    }
    /// Derive scroll ranges independently from layout. Disabling both axes
    /// removes automatic scrolling. Manual and virtual ranges remain exclusive.
    pub fn set_scroll_axes(
        &mut self,
        h: Handle,
        horizontal: bool,
        vertical: bool,
        bars: bool,
    ) -> Result<(), Error> {
        if self.paint_only_updates {
            // Style refreshes also submit unchanged axes. Check before
            // set_scroll_y, which would temporarily enable a vertical axis
            // even for an existing horizontal-only viewport.
            self.check(h)?;
            let unchanged = match self.scrolls.get(&h) {
                Some(s) => {
                    s.auto && (s.horizontal, s.vertical, s.bars) == (horizontal, vertical, bars)
                }
                None => !horizontal && !vertical,
            };
            if unchanged {
                return Ok(());
            }
        }
        self.set_scroll_y(h, horizontal || vertical)?;
        if let Some(s) = self.scrolls.get_mut(&h) {
            s.horizontal = horizontal;
            s.vertical = vertical;
            s.bars = bars;
            if !horizontal {
                s.x = 0.;
                s.max_x = 0.;
            }
            if !vertical {
                s.offset = 0.;
                s.extent = s.view;
            }
        }
        self.invalidate_style(h);
        Ok(())
    }
    /// Current and maximum horizontal position.
    pub fn horizontal_range(&self, h: Handle) -> Option<(f64, f64)> {
        self.scrolls.get(&h).map(|s| (s.x, s.max_x))
    }
    /// Scroll to a logical point on both axes.
    pub fn scroll_xy(&mut self, h: Handle, x: f64, y: f64) -> Result<bool, Error> {
        if !x.is_finite() {
            return Err(Error::Invalid);
        }
        let changed = self.scroll_to(h, y)?;
        let s = self.scrolls.get_mut(&h).unwrap();
        let x = x.clamp(0., s.max_x);
        if x == s.x {
            return Ok(changed);
        }
        s.x = x;
        self.invalidate_control(Some(h));
        self.dirty = true;
        Ok(true)
    }
    /// Reveal an existing descendant after layout.
    pub fn reveal(&mut self, h: Handle, child: Handle) -> Result<bool, Error> {
        self.check(child)?;
        self.check(h)?;
        let s = self.scrolls.get(&h).ok_or(Error::Invalid)?;
        let mut node = child.1;
        let (mut x, mut y) = (0., 0.);
        let size = self.layout.layout(node).unwrap().size;
        while node != h.1 {
            let l = self.placed_layout(node);
            x += l.location.x;
            y += l.location.y;
            node = self.layout.parent(node).ok_or(Error::Invalid)?;
        }
        let view = self.layout.layout(node).unwrap().size;
        let target = |p: f32, len: f32, v: f32, current: f64| {
            current.max((p + len - v) as f64).min(p as f64)
        };
        self.scroll_xy(
            h,
            target(x, size.width, view.width, s.x),
            target(y, size.height, view.height, s.offset),
        )
    }
    /// Local thumb bounds in physical pixels for each scroll axis.
    pub fn scrollbars(&self, h: Handle) -> [Option<Rect>; 2] {
        let Some(s) = self.scrolls.get(&h).filter(|s| s.bars) else {
            return [None, None];
        };
        let Some(local) = self.nodes[&h.1].local else {
            return [None, None];
        };
        let [l, t, r, b] = local.edges();
        let (w, h) = (r - l, b - t);
        let thick = (6. * self.scale).ceil() as i32;
        let thumb = |len: i32, max: f64, offset: f64| {
            let size = ((len as f64 * len as f64 / (len as f64 + max * self.scale as f64)).round()
                as i32)
                .max(thick)
                .min(len);
            let start = ((len - size) as f64 * offset / max).round() as i32;
            (start, start + size)
        };
        let mut bars = [None, None];
        if s.max_x > 0. {
            let (a, b) = thumb(w, s.max_x, s.x);
            bars[0] = Rect::new(a, (h - thick).max(0), b, h)
        }
        if s.extent > s.view {
            let (a, b) = thumb(h, s.extent - s.view, s.offset);
            bars[1] = Rect::new((w - thick).max(0), a, w, b)
        }
        bars
    }
    pub(super) fn paint_bars(&mut self, h: Handle, area: Rect) {
        let [l, t, _, _] = self.nodes[&h.1].local.unwrap().edges();
        for bar in self.scrollbars(h).into_iter().flatten() {
            let [x, y, r, b] = bar.edges();
            let Some(rect) = composition::mapped(
                self.nodes[&h.1].world,
                Rect::new(l + x, t + y, l + r, t + b).unwrap(),
            )
            .and_then(|v| v.intersection(area)) else {
                continue;
            };
            let [a, c, d, e] = rect.edges();
            for j in c..e {
                for i in a..d {
                    if self.local_point(h, i, j).is_some_and(|[u, v]| {
                        (x..r).contains(&(u as i32)) && (y..b).contains(&(v as i32))
                    }) {
                        self.pixels[j as usize * self.width as usize + i as usize] = self.accent;
                    }
                }
            }
        }
    }
    /// Move a focused viewport by logical lines, pages or directly to its ends.
    pub fn scroll_key(&mut self, h: Handle, key: ScrollKey) -> bool {
        let Some(s) = self.scrolls.get(&h) else {
            return false;
        };
        let line = s.list.as_ref().map_or(36., |l| l.height);
        let y = match key {
            ScrollKey::Line(d) => s.offset + line * f64::from(d),
            ScrollKey::Page(d) => s.offset + s.view * f64::from(d),
            ScrollKey::Start => 0.,
            ScrollKey::End => s.extent,
        };
        self.scroll_to(h, y).unwrap_or(false)
    }

    /// Clip and scroll children vertically within a fixed viewport. Units are logical pixels.
    pub fn scroll_area(&mut self, h: Handle, extent: f64) -> Result<(), Error> {
        self.check(h)?;
        if self.grids.contains_key(&h)
            || self.rows.contains_key(&h)
            || !extent.is_finite()
            || extent < 0.
            || extent > 1e15
            || self.scrolls.get(&h).is_some_and(|s| s.list.is_some())
        {
            return Err(Error::Invalid);
        }
        self.wake_branch(h.1);
        self.scrolls.insert(
            h,
            Scroll {
                auto: false,
                x: 0.,
                max_x: 0.,
                chain: [ScrollChain::Edge; 2],
                feedback: [false; 2],
                boundary: [0.; 2],
                motion: None,
                horizontal: false,
                vertical: true,
                bars: false,
                extent,
                offset: 0.,
                view: 0.,
                list: None,
                pending_row: None,
            },
        );
        self.dirty = true;
        Ok(())
    }
    /// Derive vertical extent from layout. Manual and virtual viewports are exclusive.
    pub fn set_scroll_y(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if let Some(s) = self.scrolls.get(&h) {
            if !s.auto {
                return Err(Error::Invalid);
            }
            if enabled && !s.vertical {
                self.scrolls.get_mut(&h).unwrap().vertical = true;
                self.invalidate_style(h);
            } else if !enabled {
                self.scrolls.remove(&h);
                self.invalidate_style(h);
            }
        } else if enabled {
            self.scroll_area(h, 0.)?;
            self.scrolls.get_mut(&h).unwrap().auto = true;
        }
        Ok(())
    }
    /// Populate an empty viewport with fixed-height visual rows. The scene owns the recycled children.
    pub fn virtual_list(
        &mut self,
        h: Handle,
        count: usize,
        height: f64,
        row: impl Fn(usize) -> Visual + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        if !self.layout.children(h.1).unwrap().is_empty()
            || !height.is_finite()
            || height < 1.
            || height > 1e6
        {
            return Err(Error::Invalid);
        }
        self.scroll_area(h, count as f64 * height)?;
        self.scrolls.get_mut(&h).unwrap().list = Some(List {
            count,
            height,
            first: 0,
            slots: Vec::new(),
            row: Box::new(row),
        });
        Ok(())
    }
    /// Replace the row provider while retaining the existing pool and scroll offset.
    pub fn update_rows(
        &mut self,
        h: Handle,
        row: impl Fn(usize) -> Visual + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        let list = self
            .scrolls
            .get_mut(&h)
            .and_then(|s| s.list.as_mut())
            .ok_or(Error::Invalid)?;
        let changes = list
            .slots
            .iter()
            .enumerate()
            .map(|(i, slot)| Change::Visual(*slot, row(list.first + i)))
            .collect();
        self.apply(changes)?;
        self.scrolls.get_mut(&h).unwrap().list.as_mut().unwrap().row = Box::new(row);
        Ok(())
    }
    /// Current vertical position and maximum offset.
    pub fn scroll_range(&self, h: Handle) -> Option<(f64, f64)> {
        self.scrolls
            .get(&h)
            .map(|s| (s.offset, (s.extent - s.view).max(0.)))
    }
    /// First logical row and current pool of reusable handles.
    pub fn virtual_rows(&self, h: Handle) -> Option<(usize, &[Handle])> {
        let l = self.scrolls.get(&h)?.list.as_ref()?;
        Some((l.first, &l.slots))
    }
    /// Position a zero-based row in a fixed-height or keyed virtual list.
    /// Uses the last measured viewport. Before a positive height is available,
    /// queues the request until layout. Returns true for a move or new request.
    /// Read mounted handles after rendering. Invalid targets leave scrolling unchanged.
    pub fn scroll_to_index(
        &mut self,
        h: Handle,
        index: usize,
        align: ListAlign,
    ) -> Result<bool, Error> {
        self.seek_row(h, RowTarget::Index(index), align)
    }

    /// Position a keyed row without mounting intermediate rows. Uses the most recent
    /// successful keyed update. A queued key follows reorders and expires on removal.
    /// See [`Self::scroll_to_index`] for return values and timing.
    pub fn scroll_to_key(&mut self, h: Handle, key: u64, align: ListAlign) -> Result<bool, Error> {
        self.seek_row(h, RowTarget::Key(key), align)
    }

    fn row_bounds(&self, h: Handle, target: RowTarget) -> Option<(f64, f64)> {
        if let Some(rows) = self.rows.get(&h) {
            return rows.bounds(match target {
                RowTarget::Index(i) => i,
                RowTarget::Key(k) => rows.position(k)?,
            });
        }
        let RowTarget::Index(i) = target else {
            return None;
        };
        let list = self.scrolls.get(&h)?.list.as_ref()?;
        (i < list.count).then(|| (i as f64 * list.height, (i + 1) as f64 * list.height))
    }

    fn seek_row(&mut self, h: Handle, target: RowTarget, align: ListAlign) -> Result<bool, Error> {
        self.check(h)?;
        let bounds = self.row_bounds(h, target).ok_or(Error::Invalid)?;
        self.stop_scroll(h);
        let s = self.scrolls.get_mut(&h).ok_or(Error::Invalid)?;
        if s.view <= 0. {
            let request = (target, align);
            self.dirty = true;
            return Ok(s.pending_row.replace(request) != Some(request));
        }
        let offset = align.offset(bounds, s.view, s.offset);
        self.scroll_to(h, offset)
    }

    /// Move a viewport to a clamped logical position.
    pub fn scroll_to(&mut self, h: Handle, offset: f64) -> Result<bool, Error> {
        self.check(h)?;
        if !offset.is_finite() {
            return Err(Error::Invalid);
        }
        let s = self.scrolls.get_mut(&h).ok_or(Error::Invalid)?;
        s.pending_row = None;
        let y = offset.clamp(0., (s.extent - s.view).max(0.));
        if s.offset == y {
            return Ok(false);
        }
        let old = self.scrollbars(h)[1];
        let s = self.scrolls.get_mut(&h).unwrap();
        let distance = y - s.offset;
        let eligible = s.bars
            && s.list.is_none()
            && s.max_x == 0.
            && !self.dirty
            && self.damage.pending().is_none();
        s.offset = y;
        if s.bars {
            self.invalidate_control(Some(h));
        }
        if eligible {
            self.damage.motion = self.plan_slide(h, distance, old);
        }
        self.record(Event::Scroll(h, y));
        self.dirty = true;
        Ok(true)
    }
    /// Route a wheel delta to the innermost viewport, bubbling at the edges.
    pub fn wheel(&mut self, x: i32, y: i32, delta: f64) -> bool {
        self.wheel_xy(x, y, 0., delta)
    }
    /// Scroll by fractional physical pixels, applying the current scale exactly once.
    pub fn wheel_pixels(&mut self, x: i32, y: i32, dx: f64, dy: f64) -> bool {
        let scale = f64::from(self.scale);
        self.wheel_xy(x, y, dx / scale, dy / scale)
    }
    /// Route horizontal and vertical movement independently up the ancestor chain.
    pub fn wheel_xy(&mut self, x: i32, y: i32, mut dx: f64, mut dy: f64) -> bool {
        self.input.reset_hover();
        let mut moved = false;
        let mut target = self
            .list
            .iter()
            .rev()
            .find(|d| {
                let [l, t, r, b] = d.clip.edges();
                self.input_scope(d.node)
                    && self
                        .nodes
                        .get(&d.node.1)
                        .is_some_and(|n| !n.pointer_excluded)
                    && self.scrolls.contains_key(&d.node)
                    && self.contains_pixel(d.node, x, y)
                    && (l..r).contains(&x)
                    && (t..b).contains(&y)
            })
            .map(|d| d.node);
        while let Some(h) = target {
            if let Some((offset, _)) = self.scroll_range(h) {
                self.stop_scroll(h);
                let left = self.scrolls[&h].x;
                moved |= self.scroll_xy(h, left + dx, offset + dy).unwrap_or(false);
                let max_y = self.scroll_range(h).unwrap().1;
                let range = self.scrolls.get_mut(&h).unwrap();
                let mut residual = |axis: usize, d: f64, from: f64, to: f64, max: f64| {
                    let excess = if from == to {
                        d
                    } else if to == 0. || to == max {
                        d - (to - from)
                    } else {
                        0.
                    };
                    if range.feedback[axis] {
                        range.boundary[axis] += excess;
                    }
                    match range.chain[axis] {
                        ScrollChain::Contain => 0.,
                        ScrollChain::Edge if from != to => 0.,
                        _ => excess,
                    }
                };
                dx = residual(0, dx, left, range.x, range.max_x);
                dy = residual(1, dy, offset, range.offset, max_y);
                if dx == 0. && dy == 0. {
                    break;
                }
            }
            target = self.layout.parent(h.1).map(|id| Handle(self.id, id));
        }
        moved
    }
    pub(super) fn sync_scrolls(&mut self) -> Result<bool, Error> {
        let mut changed = false;
        for h in self.scrolls.keys().copied().collect::<Vec<_>>() {
            if !self.scrolls.contains_key(&h) {
                continue;
            }
            let view = self.layout.layout(h.1).unwrap().size.height as f64;
            let s = self.scrolls.get_mut(&h).unwrap();
            if let Some(grid) = self.grids.get(&h) {
                let width = self.layout.layout(h.1).unwrap().size.width as f64;
                let axes = &grid.config.axes;
                s.bars = grid.config.scrollbars;
                let pinned = grid.config.frozen;
                s.extent = if axes[0].offset(pinned[0]) >= view || pinned[0] == axes[0].count() {
                    view
                } else {
                    axes[0].offset(usize::MAX)
                };
                s.view = view;
                s.max_x = if axes[1].offset(pinned[1]) >= width || pinned[1] == axes[1].count() {
                    0.
                } else {
                    (axes[1].offset(usize::MAX) - width).max(0.)
                };
                s.x = s.x.min(s.max_x);
                s.offset = s.offset.min((s.extent - view).max(0.));
                let offsets = [s.offset, s.x];
                changed |= self.sync_grid(h, [view, width], offsets)?;
                continue;
            }
            let old = (s.extent, s.max_x, s.view);
            if s.auto {
                let l = self.layout.layout(h.1).unwrap();
                s.extent = if s.vertical {
                    view + f64::from(l.scroll_height())
                } else {
                    view
                };
            }
            s.max_x = if s.horizontal {
                f64::from(self.layout.layout(h.1).unwrap().scroll_width()).max(0.)
            } else {
                0.
            };
            s.x = s.x.min(s.max_x);
            s.view = view;
            if s.bars
                && old != (s.extent, s.max_x, view)
                && let Some(d) = self.nodes[&h.1].draw
            {
                self.damage.invalidate(d.clip)
            }
            s.offset = s.offset.min((s.extent - view).max(0.));
            let s = if view > 0.
                && let Some((target, align)) = s.pending_row.take()
            {
                let current = s.offset;
                if let Some(bounds) = self.row_bounds(h, target) {
                    self.scroll_to(h, align.offset(bounds, view, current))?;
                }
                self.scrolls.get_mut(&h).unwrap()
            } else {
                s
            };
            if self.rows.contains_key(&h) {
                changed |= self.sync_keyed(h)?;
                continue;
            }
            let offset = s.offset;
            let Some(mut list) = s.list.take() else {
                continue;
            };
            // Division can round across a fractional row boundary. Compare the
            // candidate with the same products used to position the rows.
            let mut first = (offset / list.height).floor() as usize;
            if first as f64 * list.height > offset {
                first -= 1;
            } else if first < list.count && (first + 1) as f64 * list.height <= offset {
                first += 1;
            }
            let n = if view <= 0. {
                0
            } else {
                ((view / list.height).ceil() as usize + 1).min(list.count.saturating_sub(first))
            };
            let result = (|| {
                if n > 16384 {
                    return Err(Error::Surface);
                }
                while list.slots.len() > n {
                    self.remove(list.slots.pop().unwrap())?;
                    changed = true;
                }
                // Retain only rasters belonging to the new logical range.
                // Slot handles, input state and callback order never rotate.
                let mut changes = Vec::new();
                let mut fixed = true;
                for i in 0..n {
                    if i == list.slots.len() {
                        let style = row_style(i, list.height);
                        list.slots
                            .push(self.append(h, style, (list.row)(first + i))?);
                        changed = true;
                    } else if first != list.first {
                        let slot = list.slots[i];
                        let next = (list.row)(first + i);
                        fixed &= simple_label(&self.nodes[&slot.1])
                            && matches!(next, Visual::Text(..))
                            && self.layout.style(slot.1).unwrap() == &row_style(i, list.height)
                            && self.layout.child_count(slot.1) == 0;
                        changes.push(Change::Visual(slot, next));
                        changed = true;
                    }
                }
                if !changes.is_empty() {
                    struct Raster {
                        slot: Handle,
                        pixels: Option<Pixmap>,
                        #[cfg(windows)]
                        lcd: Option<lcd::Layer>,
                    }
                    let mut carry = Vec::new();
                    if fixed && first.abs_diff(list.first) < n {
                        for (j, change) in changes.iter().enumerate() {
                            let Change::Visual(slot, next) = change else {
                                unreachable!()
                            };
                            let Some(old) = (first + j)
                                .checked_sub(list.first)
                                .and_then(|k| list.slots.get(k))
                            else {
                                continue;
                            };
                            let src = self.nodes.get_mut(&old.1).unwrap();
                            if src.visual != *next || !simple_label(src) {
                                continue;
                            }
                            #[cfg(not(windows))]
                            if src.layer.is_none() {
                                continue;
                            }
                            #[cfg(windows)]
                            if src.layer.is_none() && src.lcd_layer.is_none() {
                                continue;
                            }
                            carry.push(Raster {
                                slot: *slot,
                                pixels: if src.layer_density == 1 {
                                    src.layer.take()
                                } else {
                                    None
                                },
                                #[cfg(windows)]
                                lcd: src.lcd_layer.take(),
                            });
                        }
                    }
                    self.apply_changes(changes, fixed)?;
                    for raster in carry {
                        let node = self.nodes.get_mut(&raster.slot.1).unwrap();
                        // Both paint paths revalidate extent and subpixel phase.
                        if let Some(p) = raster.pixels {
                            node.layer_density = 1;
                            node.layer = Some(p);
                        }
                        #[cfg(windows)]
                        if raster.lcd.is_some() {
                            node.lcd_layer = raster.lcd;
                        }
                    }
                }
                list.first = first;
                Ok(())
            })();
            self.scrolls.get_mut(&h).unwrap().list = Some(list);
            result?;
        }
        Ok(changed)
    }
}
