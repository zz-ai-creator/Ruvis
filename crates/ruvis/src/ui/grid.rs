//! Two-dimensional virtualization. All public addresses are [row, column].
use super::*;
use std::collections::BTreeMap;
use taffy::{Position, TraversePartialTree, style_helpers::length};

/// A half-open rectangle of zero-based grid addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridRange {
    /// First included row and column.
    pub start: [usize; 2],
    /// First excluded row and column.
    pub end: [usize; 2],
}
impl GridRange {
    /// True when the address lies in this rectangle.
    pub fn contains(self, p: [usize; 2]) -> bool {
        (0..2).all(|i| self.start[i] <= p[i] && p[i] < self.end[i])
    }
    fn intersects(self, b: Self) -> bool {
        (0..2).all(|i| self.start[i] < b.end[i] && b.start[i] < self.end[i])
    }
    fn valid(self, n: [usize; 2]) -> bool {
        (0..2).all(|i| self.start[i] < self.end[i] && self.end[i] <= n[i])
    }
    fn single(p: [usize; 2]) -> Self {
        Self {
            start: p,
            end: p.map(|v| v + 1),
        }
    }
    fn union(self, b: Self) -> Self {
        Self {
            start: std::array::from_fn(|i| self.start[i].min(b.start[i])),
            end: std::array::from_fn(|i| self.end[i].max(b.end[i])),
        }
    }
}
/// Absolute cell coordinates and selection for accessibility.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridCell {
    /// Logical rectangle including merged cells.
    pub range: GridRange,
    /// Whether the cell intersects the current selection.
    pub selected: bool,
}
/// Sparse prefix index. Fixed-size axes allocate no per-item storage.
#[derive(Clone)]
pub struct GridAxis {
    count: usize,
    base: f64,
    sums: HashMap<usize, f64>,
    sizes: HashMap<usize, f64>,
}
impl GridAxis {
    /// At most one billion tracks with sizes in 1..=1,000,000 logical pixels.
    pub fn new(count: usize, size: f64) -> Result<Self, Error> {
        if count > 1_000_000_000 || !(1.0..=1e6).contains(&size) {
            return Err(Error::Invalid);
        }
        Ok(Self {
            count,
            base: size,
            sums: HashMap::new(),
            sizes: HashMap::new(),
        })
    }
    /// Number of tracks.
    pub fn count(&self) -> usize {
        self.count
    }
    /// Current track size.
    pub fn size(&self, index: usize) -> Option<f64> {
        (index < self.count).then(|| *self.sizes.get(&index).unwrap_or(&self.base))
    }
    /// Resize one track in logarithmic time.
    pub fn resize(&mut self, index: usize, size: f64) -> Result<(), Error> {
        let old = self.size(index).ok_or(Error::Invalid)?;
        if !(1.0..=1e6).contains(&size) {
            return Err(Error::Invalid);
        }
        if old == size {
            return Ok(());
        }
        if size == self.base {
            self.sizes.remove(&index);
        } else {
            self.sizes.insert(index, size);
        }
        let mut i = index + 1;
        while i <= self.count {
            let next = self.sums.get(&i).copied().unwrap_or_default() + (size - old);
            if next == 0. {
                self.sums.remove(&i);
            } else {
                self.sums.insert(i, next);
            }
            i += i & i.wrapping_neg();
        }
        Ok(())
    }
    /// Leading edge, clamped to the end of the axis.
    pub fn offset(&self, index: usize) -> f64 {
        let mut i = index.min(self.count);
        let mut result = self.base * i as f64;
        while i > 0 && !self.sums.is_empty() {
            result += self.sums.get(&i).copied().unwrap_or_default();
            i &= i - 1;
        }
        result
    }
    /// Track at a logical offset. Shared edges belong to the next track.
    pub fn index(&self, value: f64) -> Option<usize> {
        if !value.is_finite() || value < 0. || value >= self.offset(self.count) {
            return None;
        }
        if self.sizes.is_empty() {
            let index = ((value / self.base).floor() as usize).min(self.count - 1);
            return Some(if self.offset(index) > value {
                index.saturating_sub(1)
            } else if self.offset(index + 1) <= value {
                index + 1
            } else {
                index
            });
        }
        let mut index = 0;
        let mut sum = 0.;
        let mut bit = self.count.next_power_of_two();
        while bit > 0 {
            let next = index + bit;
            if next <= self.count {
                let v = sum
                    + bit as f64 * self.base
                    + self.sums.get(&next).copied().unwrap_or_default();
                if v <= value {
                    sum = v;
                    index = next;
                }
            }
            bit >>= 1;
        }
        // The binary lift and the prefix sum may add fractional deltas in
        // different orders. Resolve exact boundaries with the public prefix.
        if self.offset(index) > value {
            index = index.saturating_sub(1);
        } else if index < self.count && self.offset(index + 1) <= value {
            index += 1;
        }
        (index < self.count).then_some(index)
    }
    fn visible(&self, n: usize, scroll: f64, view: f64) -> Result<Vec<usize>, Error> {
        let mut list = Vec::new();
        for (mut i, end, limit) in [
            (0, n, view),
            (
                self.index(self.offset(n) + scroll).unwrap_or(self.count),
                self.count,
                view + scroll,
            ),
        ] {
            if i >= n && self.offset(n) >= view {
                break;
            }
            while i < end && self.offset(i) < limit {
                if list.len() >= LIMIT {
                    return Err(Error::Surface);
                }
                list.push(i);
                i += 1;
            }
        }
        Ok(list)
    }
}
const LIMIT: usize = 16384;
type CachedLabel = (f32, std::rc::Rc<super::text::Buffer>);
pub(super) struct GridBox {
    pub rect: [f32; 4],
    pub owner: Handle,
    pub label: std::cell::RefCell<Option<CachedLabel>>,
}

/// Grid paint settings. Each cell shares its trailing separator with its neighbor.
#[derive(Clone, Copy)]
pub struct GridStyle {
    /// Normal background.
    pub background: Ink,
    /// Header background.
    pub header: Ink,
    /// Selection background.
    pub selection: Ink,
    /// Foreground for cell text.
    pub text: Ink,
    /// Separator color.
    pub line: Ink,
    /// Logical font size.
    pub font_size: f32,
    /// Logical separator width.
    pub gap: f32,
}
impl Default for GridStyle {
    fn default() -> Self {
        Self {
            background: Ink::Rgb(0xffffff),
            header: Ink::Rgb(0xeef2f7),
            selection: Ink::Rgb(0xcfe6ff),
            text: Ink::Rgb(0x182638),
            line: Ink::Rgb(0xd3dce5),
            font_size: 14.,
            gap: 1.,
        }
    }
}
/// Logical grid configuration. Freeze and header counts are independent.
#[derive(Clone)]
pub struct VirtualGrid {
    /// Row index followed by column index.
    pub axes: [GridAxis; 2],
    /// Leading rows and columns pinned to the viewport.
    pub frozen: [usize; 2],
    /// Leading rows with column headers and columns with row headers.
    pub headers: [usize; 2],
    /// Disjoint merged rectangles.
    pub merges: Vec<GridRange>,
    /// Cell appearance.
    pub style: GridStyle,
    /// Allow dragging trailing cell edges.
    pub resizable: bool,
    /// Draw draggable overlay scrollbars.
    pub scrollbars: bool,
}
impl VirtualGrid {
    /// Construct a fixed-size grid. Both axes accept sparse overrides.
    pub fn new(rows: usize, columns: usize, height: f64, width: f64) -> Result<Self, Error> {
        Ok(Self {
            axes: [GridAxis::new(rows, height)?, GridAxis::new(columns, width)?],
            frozen: [0; 2],
            headers: [0; 2],
            merges: Vec::new(),
            style: GridStyle::default(),
            resizable: true,
            scrollbars: false,
        })
    }
    fn counts(&self) -> [usize; 2] {
        self.axes.each_ref().map(GridAxis::count)
    }
    fn validate(&self) -> Result<(), Error> {
        let n = self.counts();
        if (0..2).any(|i| self.frozen[i] > n[i] || self.headers[i] > n[i])
            || !(1.0..=512.).contains(&self.style.font_size)
            || !(0.0..=16.).contains(&self.style.gap)
            || self.merges.iter().any(|r| !r.valid(n))
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    fn span(&self, i: usize, r: GridRange, scroll: f64) -> [f64; 2] {
        let axis = &self.axes[i];
        let freeze = self.frozen[i];
        let edge = axis.offset(freeze);
        let coordinate = |k| {
            if k <= freeze {
                axis.offset(k)
            } else {
                (axis.offset(k) - scroll).max(edge)
            }
        };
        let a = if r.start[i] >= freeze {
            axis.offset(r.start[i]) - scroll
        } else {
            axis.offset(r.start[i])
        };
        [a, coordinate(r.end[i])]
    }
}
type Address = [usize; 2];
struct Slot {
    panel: Handle,
    label: Handle,
    address: Address,
}
struct Row {
    handle: Handle,
    cells: BTreeMap<usize, Slot>,
}
type CellMount = Box<dyn Fn(&mut Scene, Handle, GridRange) -> Result<(), Error>>;
pub(super) struct Grid {
    mount: Option<CellMount>,
    pub(super) config: VirtualGrid,
    merges: HashMap<usize, BTreeMap<usize, GridRange>>,
    provider: Box<dyn Fn(Address) -> String>,
    rows: BTreeMap<usize, Row>,
    selection: Option<GridRange>,
    keyboard: Option<(GridRange, GridRange)>,
    scroll: [f64; 2],
    synced_view: Option<[f64; 2]>,
}
#[derive(Clone, Copy)]
pub(super) enum Drag {
    Select(Handle, GridRange, Option<GridRange>),
    Size(Handle, usize, usize, f64, f64),
}
impl Drag {
    pub(super) fn owner(self) -> Handle {
        match self {
            Self::Select(h, ..) | Self::Size(h, ..) => h,
        }
    }
}
#[derive(Clone, Copy)]
struct BoxInfo {
    range: GridRange,
    rect: [f32; 4],
    text: [f32; 2],
}
type Window = BTreeMap<usize, BTreeMap<usize, BoxInfo>>;
impl Grid {
    // Sweep row events once to reject overlaps. Store canonical row
    // intervals, so a million-row merge never expands to a million entries.
    fn index_merges(c: &VirtualGrid) -> Result<HashMap<usize, BTreeMap<usize, GridRange>>, Error> {
        let mut events = Vec::new();
        let mut index = HashMap::<usize, BTreeMap<usize, GridRange>>::new();
        let base = c.axes[0].count.next_power_of_two();
        for (id, &r) in c.merges.iter().enumerate() {
            events.push((r.start[0], true, id));
            events.push((r.end[0], false, id));
            let (mut a, mut b) = (base + r.start[0], base + r.end[0]);
            while a < b {
                if a & 1 != 0 {
                    index.entry(a).or_default().insert(r.start[1], r);
                    a += 1;
                }
                if b & 1 != 0 {
                    b -= 1;
                    index.entry(b).or_default().insert(r.start[1], r);
                }
                a /= 2;
                b /= 2;
            }
        }
        events.sort_unstable();
        let mut active = BTreeMap::new();
        for (_, enter, id) in events {
            let r = c.merges[id];
            let (a, b) = (r.start[1], r.end[1]);
            if enter {
                if active
                    .range(..b)
                    .next_back()
                    .is_some_and(|(_, end)| *end > a)
                {
                    return Err(Error::Invalid);
                }
                active.insert(a, b);
            } else {
                active.remove(&a);
            }
        }
        Ok(index)
    }
    fn area(&self, p: Address) -> GridRange {
        if !self.merges.is_empty() {
            let mut i = self.config.axes[0].count.next_power_of_two() + p[0];
            while i != 0 {
                if let Some((_, r)) = self
                    .merges
                    .get(&i)
                    .and_then(|m| m.range(..=p[1]).next_back())
                    && p[1] < r.end[1]
                {
                    return *r;
                }
                i /= 2;
            }
        }
        GridRange::single(p)
    }
    fn window(&self, view: [f64; 2]) -> Result<Window, Error> {
        let c = &self.config;
        let [rows, cols] = [0, 1].map(|i| c.axes[i].visible(c.frozen[i], self.scroll[i], view[i]));
        let (rows, cols) = (rows?, cols?);
        if rows.len().saturating_mul(cols.len()) > LIMIT {
            return Err(Error::Surface);
        }
        let mut window = Window::new();
        let frozen = [0, 1].map(|i| c.axes[i].offset(c.frozen[i]));
        let axis = |i: usize, range: GridRange| {
            let [a, b] = c.span(i, range, self.scroll[i]);
            let start = a.max(if range.start[i] < c.frozen[i] {
                0.
            } else {
                frozen[i]
            });
            let end = (b - f64::from(c.style.gap)).min(view[i]);
            [
                start as f32,
                (end - start).max(0.) as f32,
                (a - start) as f32,
            ]
        };
        let info = |range, [x, w, dx]: [f32; 3], [y, h, dy]: [f32; 3]| BoxInfo {
            range,
            rect: [x, y, w, h],
            text: [dx, dy],
        };
        if self.merges.is_empty() {
            // Every column shares its horizontal geometry across visible rows.
            let columns: Vec<_> = cols
                .iter()
                .map(|&col| (col, axis(1, GridRange::single([0, col]))))
                .collect();
            if !columns.is_empty() {
                for &row in &rows {
                    let y = axis(0, GridRange::single([row, 0]));
                    let cells = columns
                        .iter()
                        .map(|&(col, x)| (col, info(GridRange::single([row, col]), x, y)))
                        .collect();
                    window.insert(row, cells);
                }
            }
        } else {
            for &row in &rows {
                for &col in &cols {
                    let range = self.area([row, col]);
                    let [r, k] = range.start;
                    window
                        .entry(r)
                        .or_default()
                        .entry(k)
                        .or_insert_with(|| info(range, axis(1, range), axis(0, range)));
                }
            }
        }
        Ok(window)
    }
    fn selected(&self, r: GridRange) -> bool {
        self.selection.is_some_and(|v| v.intersects(r))
    }
    fn paint(&self, r: GridRange) -> (Role, Ink) {
        let c = &self.config;
        let data = GridCell {
            range: r,
            selected: self.selected(r),
        };
        let header = r.start[0] < c.headers[0] || r.start[1] < c.headers[1];
        let color = if data.selected {
            c.style.selection
        } else if header {
            c.style.header
        } else {
            c.style.background
        };
        let role = if r.start[0] < c.headers[0] {
            Role::ColumnHeader(data)
        } else if r.start[1] < c.headers[1] {
            Role::RowHeader(data)
        } else {
            Role::Cell(data)
        };
        (role, color)
    }
    fn set_cell(&self, s: &mut Scene, slot: &Slot, r: GridRange, fetch: bool) -> Result<(), Error> {
        let (role, ink) = self.paint(r);
        let cell = slot.panel;
        if fetch {
            let value = (self.provider)(slot.address);
            let style = self.config.style;
            if let Some(mount) = &self.mount {
                for id in s.layout.children(slot.label.1).unwrap() {
                    s.remove(Handle(s.id, id))?;
                }
                mount(s, slot.label, r)?;
            } else {
                s.grid_visual(
                    slot.label,
                    Visual::Text(value.clone(), style.font_size, 400, style.text),
                );
            }
            s.control(cell, value, role)?;
        } else if let Some((name, previous)) = s.input.controls.get(&cell)
            && previous != &role
        {
            s.control(cell, name.clone(), role)?;
        }
        s.grid_visual(cell, Visual::Panel(ink, 0.));
        Ok(())
    }
    fn sync(&mut self, s: &mut Scene, h: Handle, view: [f64; 2]) -> Result<bool, Error> {
        let window = self.window(view)?;
        let mut changed = false;
        let mut free = vacant(&mut self.rows, &window);
        let font = self.config.style.font_size;
        for (index, cells) in window {
            let mut row = if let Some(row) = self.rows.remove(&index) {
                row
            } else {
                changed = true;
                match free.pop() {
                    Some(row) => row,
                    None => Row {
                        handle: s.grid_node(h)?,
                        cells: BTreeMap::new(),
                    },
                }
            };
            let top = cells
                .values()
                .map(|b| b.rect[1])
                .fold(f32::INFINITY, f32::min);
            let bottom = cells
                .values()
                .map(|b| b.rect[1] + b.rect[3])
                .fold(top, f32::max);
            s.set_grid_box(row.handle, [0., top, view[1] as f32, bottom - top]);
            if !matches!(s.input.controls.get(&row.handle),Some((_,Role::Row(i))) if *i==index) {
                s.control(row.handle, "", Role::Row(index))?;
            }
            let mut unused = vacant(&mut row.cells, &cells);
            let mut reorder = false;
            for (col, info) in cells {
                let cell = match row.cells.entry(col) {
                    std::collections::btree_map::Entry::Occupied(slot) => slot.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        reorder = true;
                        entry.insert(match unused.pop() {
                            Some(slot) => slot,
                            None => {
                                let panel = s.grid_node(row.handle)?;
                                Slot {
                                    panel,
                                    label: s.grid_node(panel)?,
                                    address: [usize::MAX; 2],
                                }
                            }
                        })
                    }
                };
                let [x, y, w, height] = info.rect;
                s.set_grid_box(cell.panel, [x, y - top, w, height]);
                let [dx, dy] = info.text;
                let a = &self.config.axes[0];
                let row_height = (a.offset(info.range.end[0]) - a.offset(index)) as f32;
                let tx = dx + 5.;
                let ty = dy + ((row_height - font * 1.25) * 0.5).max(0.);
                if self.mount.is_some() {
                    let cols = &self.config.axes[1];
                    let full_w = (cols.offset(info.range.end[1]) - cols.offset(col)) as f32;
                    let gap = self.config.style.gap;
                    let size = Size {
                        width: taffy::style_helpers::length((full_w - gap).max(0.)),
                        height: taffy::style_helpers::length((row_height - gap).max(0.)),
                    };
                    let style = s.layout.style(cell.label.1).unwrap();
                    if style.size != size {
                        let mut next = style.clone();
                        next.size = size;
                        s.layout.set_style(cell.label.1, next).unwrap();
                        changed = true;
                    }
                    s.set_grid_box(
                        cell.label,
                        [dx, dy, (full_w - gap).max(0.), (row_height - gap).max(0.)],
                    );
                } else {
                    s.set_grid_box(cell.label, [tx, ty, (w - tx).clamp(0., 4096.), font * 1.5]);
                }
                // Track motion changes geometry only. Selection and provider
                // updates refresh their own ranges without rebinding a slot.
                if cell.address != info.range.start {
                    cell.address = info.range.start;
                    self.set_cell(s, cell, info.range, true)?;
                }
            }
            for slot in unused {
                s.remove(slot.panel)?;
                changed = true;
            }
            if reorder {
                let ids: Vec<_> = row.cells.values().map(|v| v.panel.1).collect();
                s.layout.set_children(row.handle.1, &ids).unwrap();
                changed = true;
            }
            self.rows.insert(index, row);
        }
        for row in free {
            s.remove(row.handle)?;
            changed = true;
        }
        if changed {
            let ids: Vec<_> = self.rows.values().map(|v| v.handle.1).collect();
            s.layout.set_children(h.1, &ids).unwrap();
        }
        Ok(changed)
    }
}
fn vacant<T, U>(live: &mut BTreeMap<usize, T>, wanted: &BTreeMap<usize, U>) -> Vec<T> {
    let keys: Vec<_> = live
        .keys()
        .filter(|k| !wanted.contains_key(k))
        .copied()
        .collect();
    keys.into_iter().map(|k| live.remove(&k).unwrap()).collect()
}
impl Scene {
    pub(super) fn owns_grid_children(&self, h: Handle) -> bool {
        self.grids.contains_key(&h)
            || self
                .nodes
                .get(&h.1)
                .and_then(|n| n.grid_box.as_ref())
                .is_some_and(|b| self.grids.contains_key(&b.owner))
    }
    fn grid_node(&mut self, h: Handle) -> Result<Handle, Error> {
        use taffy::Style;
        let owner = self.nodes[&h.1].grid_box.as_ref().map_or(h, |b| b.owner);
        let slot = self.append(
            h,
            Style {
                position: Position::Absolute,
                size: Size {
                    width: length(1.),
                    height: length(1.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )?;
        self.nodes.get_mut(&slot.1).unwrap().grid_box = Some(Box::new(GridBox {
            rect: [0.; 4],
            owner,
            label: Default::default(),
        }));
        Ok(slot)
    }
    fn set_grid_box(&mut self, h: Handle, rect: [f32; 4]) {
        self.nodes
            .get_mut(&h.1)
            .unwrap()
            .grid_box
            .as_mut()
            .unwrap()
            .rect = rect;
    }
    fn grid_visual(&mut self, h: Handle, v: Visual) {
        if self.nodes[&h.1].visual != v {
            self.nodes.get_mut(&h.1).unwrap().visual = v;
            self.invalidate_paint(h);
        }
    }
    /// Own an empty, explicitly sized viewport. The provider returns text for a logical address.
    pub fn virtual_grid(
        &mut self,
        h: Handle,
        name: &str,
        config: VirtualGrid,
        provider: impl Fn([usize; 2]) -> String + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        config.validate()?;
        let merges = Grid::index_merges(&config)?;
        if self.layout.child_count(h.1) != 0 || self.scrolls.contains_key(&h) || h == self.root() {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].grid_box.is_some() {
            return Err(Error::Invalid);
        }
        self.control(h, name, Role::Grid(config.counts()))?;
        self.scroll_area(h, config.axes[0].offset(usize::MAX))?;
        self.grid_visual(h, Visual::Panel(config.style.line, 0.));
        self.grids.insert(
            h,
            Grid {
                mount: None,
                config,
                merges,
                provider: Box::new(provider),
                rows: BTreeMap::new(),
                selection: None,
                keyboard: None,
                scroll: [0.; 2],
                synced_view: None,
            },
        );
        Ok(())
    }
    /// Virtualize arbitrary child trees. Mount children beneath the supplied content
    /// node. Retained addresses preserve handles until recycled or explicitly refreshed.
    pub fn virtual_cells(
        &mut self,
        h: Handle,
        name: &str,
        config: VirtualGrid,
        label: impl Fn([usize; 2]) -> String + 'static,
        mount: impl Fn(&mut Scene, Handle, GridRange) -> Result<(), Error> + 'static,
    ) -> Result<(), Error> {
        self.virtual_grid(h, name, config, label)?;
        self.grids.get_mut(&h).unwrap().mount = Some(Box::new(mount));
        Ok(())
    }
    /// Resolve an offscreen address on demand and mount it on the next layout pass.
    pub fn request_accessible_cell(
        &mut self,
        h: Handle,
        address: [usize; 2],
    ) -> Result<(Role, String), Error> {
        let item = self
            .accessible_grid_cell(h, address)
            .ok_or(Error::Invalid)?;
        self.reveal_grid_cell(h, address)?;
        Ok(item)
    }
    pub(super) fn sync_grid(
        &mut self,
        h: Handle,
        view: [f64; 2],
        scroll: [f64; 2],
    ) -> Result<bool, Error> {
        let current = &self.grids[&h];
        if current.synced_view == Some(view) && current.scroll == scroll {
            return Ok(false);
        }
        let mut g = self.grids.remove(&h).unwrap();
        g.scroll = scroll;
        let result = g.sync(self, h, view);
        g.synced_view = result.as_ref().ok().map(|_| view);
        self.grids.insert(h, g);
        result
    }
    /// Current tracks, appearance, frozen counts and merged regions.
    pub fn grid(&self, h: Handle) -> Option<&VirtualGrid> {
        self.grids.get(&h).map(|g| &g.config)
    }
    /// Change both frozen prefixes without changing the scroll offset.
    pub fn freeze_grid(&mut self, h: Handle, frozen: [usize; 2]) -> Result<(), Error> {
        let g = self.grids.get_mut(&h).ok_or(Error::Invalid)?;
        if (0..2).any(|i| frozen[i] > g.config.axes[i].count) {
            return Err(Error::Invalid);
        }
        if g.config.frozen == frozen {
            return Ok(());
        }
        g.synced_view = None;
        g.config.frozen = frozen;
        self.invalidate_style(h);
        Ok(())
    }
    /// Resize a logical row (axis 0) or column (axis 1).
    pub fn resize_grid_track(
        &mut self,
        h: Handle,
        axis: usize,
        index: usize,
        size: f64,
    ) -> Result<(), Error> {
        let g = self.grids.get_mut(&h).ok_or(Error::Invalid)?;
        if g.config.axes.get(axis).and_then(|a| a.size(index)) == Some(size) {
            return Ok(());
        }
        g.synced_view = None;
        g.config
            .axes
            .get_mut(axis)
            .ok_or(Error::Invalid)?
            .resize(index, size)?;
        self.invalidate_style(h);
        Ok(())
    }
    /// Mounted handle for a logical cell, resolving a merged member to its anchor.
    /// A handle is for inspection only. Scrolling can reuse it for another address.
    pub fn grid_cell(&self, h: Handle, p: [usize; 2]) -> Option<Handle> {
        let g = self.grids.get(&h)?;
        if (0..2).any(|i| p[i] >= g.config.axes[i].count) {
            return None;
        }
        let [r, c] = g.area(p).start;
        Some(g.rows.get(&r)?.cells.get(&c)?.panel)
    }
    /// Mounted cells, including only one slot per visible merged region.
    pub fn grid_cells(&self, h: Handle) -> Option<impl Iterator<Item = ([usize; 2], Handle)> + '_> {
        Some(
            self.grids
                .get(&h)?
                .rows
                .values()
                .flat_map(|r| r.cells.values().map(|c| (c.address, c.panel))),
        )
    }
    // Index only mounted row spans. Merged cells may cover multiple tracks.
    // Sorting the source once allows linear interval union per distinct span.
    fn grid_updates<'a>(g: &'a Grid, ranges: &[GridRange]) -> Vec<(&'a Slot, GridRange)> {
        let mut hits = Vec::new();
        if ranges.is_empty() {
            return hits;
        }
        let mut sorted = Vec::new();
        if ranges.len() > 8 {
            sorted.extend_from_slice(ranges);
            sorted.sort_unstable_by_key(|r| r.start[1]);
        }
        for row in g.rows.values() {
            let mut bands: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
            for slot in row.cells.values() {
                let a = g.area(slot.address);
                let hit = if sorted.is_empty() {
                    ranges.iter().any(|r| r.intersects(a))
                } else {
                    let spans = bands.entry((a.start[0], a.end[0])).or_insert_with(|| {
                        let mut spans: Vec<(usize, usize)> = Vec::new();
                        for r in &sorted {
                            if r.start[0] >= a.end[0] || r.end[0] <= a.start[0] {
                                continue;
                            }
                            if let Some(prev) = spans.last_mut()
                                && prev.1 >= r.start[1]
                            {
                                prev.1 = prev.1.max(r.end[1]);
                            } else {
                                spans.push((r.start[1], r.end[1]));
                            }
                        }
                        spans
                    });
                    let i = spans.partition_point(|&(_, end)| end <= a.start[1]);
                    spans.get(i).is_some_and(|&(start, _)| start < a.end[1])
                };
                if hit {
                    hits.push((slot, a));
                }
            }
        }
        hits
    }
    /// Refresh visible cells intersecting any supplied region once, after the host changes data.
    pub fn update_grid(&mut self, h: Handle, ranges: &[GridRange]) -> Result<usize, Error> {
        let g = self.grids.get(&h).ok_or(Error::Invalid)?;
        if ranges.iter().any(|r| !r.valid(g.config.counts())) {
            return Err(Error::Invalid);
        }
        if g.mount.is_some() {
            let g = self.grids.remove(&h).unwrap();
            let result = (|| {
                let hits = Self::grid_updates(&g, ranges);
                let count = hits.len();
                for (slot, area) in hits {
                    g.set_cell(self, slot, area, true)?;
                }
                Ok(count)
            })();
            self.grids.insert(h, g);
            return result;
        }
        let hits = Self::grid_updates(g, ranges);
        let mut values = Vec::with_capacity(hits.len());
        for (slot, area) in hits {
            values.push((
                slot.label,
                slot.panel,
                (g.provider)(slot.address),
                g.paint(area).0,
            ));
        }
        let style = g.config.style;
        let count = values.len();
        for (label, panel, value, role) in values {
            self.grid_visual(
                label,
                Visual::Text(value.clone(), style.font_size, 400, style.text),
            );
            self.control(panel, value, role)?;
        }
        Ok(count)
    }
    /// Current rectangular selection, in logical addresses.
    pub fn grid_selection(&self, h: Handle) -> Option<GridRange> {
        self.grids.get(&h)?.selection
    }
    /// Select a logical rectangle or clear selection. Only changed visible cells repaint.
    pub fn select_grid(&mut self, h: Handle, range: Option<GridRange>) -> Result<(), Error> {
        let g = self.grids.get(&h).ok_or(Error::Invalid)?;
        if range.is_some_and(|v| !v.valid(g.config.counts())) {
            return Err(Error::Invalid);
        }
        if g.selection == range {
            self.grids.get_mut(&h).unwrap().keyboard = None;
            return Ok(());
        }
        let mut g = self.grids.remove(&h).unwrap();
        let old = g.selection;
        g.selection = range;
        g.keyboard = None;
        let result = (|| {
            for slot in g.rows.values().flat_map(|r| r.cells.values()) {
                let r = g.area(slot.address);
                if old.is_some_and(|a| a.intersects(r)) != g.selected(r) {
                    g.set_cell(self, slot, r, false)?;
                }
            }
            Ok(())
        })();
        self.grids.insert(h, g);
        result
    }
    fn grid_point(&self, h: Handle, x: i32, y: i32) -> Option<[f64; 2]> {
        let [a, b] = self.local_point(h, x, y)?;
        Some([(b / self.scale) as f64, (a / self.scale) as f64])
    }
    /// Physical viewport hit mapped to the logical anchor of a cell.
    pub fn grid_hit(&self, h: Handle, x: i32, y: i32) -> Option<[usize; 2]> {
        let g = self.grids.get(&h)?;
        if !self.input_scope(h) || self.hidden(h) {
            return None;
        }
        let v = self.grid_point(h, x, y)?;
        let mut p = [0; 2];
        for i in 0..2 {
            let a = &g.config.axes[i];
            p[i] = a.index(
                v[i] + if v[i] < a.offset(g.config.frozen[i]) {
                    0.
                } else {
                    g.scroll[i]
                },
            )?;
        }
        Some(g.area(p).start)
    }
    /// Query one logical cell without scrolling or mounting nodes. Merged addresses
    /// use the anchor. A hidden or out-of-scope grid does not call the provider.
    pub fn accessible_grid_cell(&self, h: Handle, address: [usize; 2]) -> Option<(Role, String)> {
        let g = self.grids.get(&h)?;
        if self.accessibility_hidden(h)
            || self.hidden(h)
            || !self.in_scope(h)
            || (0..2).any(|i| address[i] >= g.config.axes[i].count)
        {
            return None;
        }
        let range = g.area(address);
        Some((g.paint(range).0, (g.provider)(range.start)))
    }
    /// Reveal an address using the smallest scroll required on each unfrozen axis.
    pub fn reveal_grid_cell(&mut self, h: Handle, p: [usize; 2]) -> Result<bool, Error> {
        let g = self.grids.get(&h).ok_or(Error::Invalid)?;
        if (0..2).any(|i| p[i] >= g.config.axes[i].count) {
            return Err(Error::Invalid);
        }
        let r = g.area(p);
        let [_, _, w, height] = self.nodes[&h.1].layout_bounds;
        let mut offset = [
            self.scroll_range(h).unwrap().0,
            self.horizontal_range(h).unwrap().0,
        ];
        for i in 0..2 {
            let a = &g.config.axes[i];
            let start = a.offset(r.start[i]);
            let end = a.offset(r.end[i]);
            let frozen = a.offset(g.config.frozen[i]);
            let view = [height, w][i] as f64;
            if start >= frozen && view > frozen {
                offset[i] = offset[i].max(end - view).min(start - frozen);
            }
        }
        self.scroll_xy(h, offset[1], offset[0])
    }
    pub(super) fn grid_key(&mut self, h: Handle, key: &KeyInput) -> bool {
        let Some(g) = self.grids.get(&h) else {
            return false;
        };
        if !key.pressed || key.meta || key.ctrl || key.alt {
            return false;
        }
        let (axis, forward) = match key.key.as_str() {
            "ArrowRight" => (1, true),
            "ArrowDown" => (0, true),
            "ArrowLeft" => (1, false),
            "ArrowUp" => (0, false),
            _ => return false,
        };
        let count = g.config.counts();
        if count.contains(&0) {
            return false;
        }
        let mut p = [0; 2];
        let prior = g.keyboard.or_else(|| g.selection.map(|r| (r, r)));
        if let Some((_, r)) = prior {
            p = r.start;
            p[axis] = if forward {
                r.end[axis].min(count[axis] - 1)
            } else {
                r.start[axis].saturating_sub(1)
            };
        }
        let next = g.area(p);
        let anchor = if key.shift {
            prior.map_or(next, |v| v.0)
        } else {
            next
        };
        let _ = self.select_grid(h, Some(anchor.union(next)));
        self.grids.get_mut(&h).unwrap().keyboard = Some((anchor, next));
        let _ = self.reveal_grid_cell(h, p);
        true
    }
    pub(super) fn grid_down(&mut self, h: Handle, x: i32, y: i32) -> bool {
        let Some(p) = self.grid_hit(h, x, y) else {
            return false;
        };
        let point = self.grid_point(h, x, y).unwrap();
        let g = &self.grids[&h];
        let area = g.area(p);
        let mut drag = Drag::Select(h, area, g.selection);
        if g.config.resizable {
            for i in [1, 0] {
                let end = g.config.span(i, area, g.scroll[i])[1];
                let start = g.config.span(i, area, g.scroll[i])[0];
                let index = if (end - point[i]).abs() <= 3. {
                    Some(area.end[i] - 1)
                } else if (point[i] - start).abs() <= 3. {
                    area.start[i].checked_sub(1)
                } else {
                    None
                };
                if let Some(index) = index {
                    drag = Drag::Size(h, i, index, point[i], g.config.axes[i].size(index).unwrap());
                    break;
                }
            }
        }
        if matches!(drag, Drag::Select(..)) {
            let _ = self.select_grid(h, Some(area));
        }
        self.grid_drag = Some(drag);
        self.focus_control(Some(h));
        true
    }
    pub(super) fn grid_select_owner(&self) -> Option<Handle> {
        if let Some(Drag::Select(h, ..)) = self.grid_drag {
            Some(h)
        } else {
            None
        }
    }
    pub(super) fn grid_motion(&mut self, x: i32, y: i32) {
        match self.grid_drag {
            Some(Drag::Select(h, anchor, _)) => {
                if let Some(p) = self.grid_hit(h, x, y) {
                    let area = self.grids[&h].area(p);
                    let _ = self.select_grid(h, Some(anchor.union(area)));
                }
            }
            Some(Drag::Size(h, i, index, origin, size)) => {
                let p = self.unmap_pixel(h, x, y);
                if let Some(rect) = self.nodes[&h.1].local {
                    let [l, t, _, _] = rect.edges();
                    let value = [p.y - t as f32, p.x - l as f32][i] / self.scale;
                    let _ = self.resize_grid_track(
                        h,
                        i,
                        index,
                        (size + value as f64 - origin).clamp(1., 1e6),
                    );
                }
            }
            None => {}
        }
    }
    pub(super) fn cancel_grid(&mut self) {
        match self.grid_drag.take() {
            Some(Drag::Select(h, _, original)) => {
                let _ = self.select_grid(h, original);
            }
            Some(Drag::Size(h, i, k, _, size)) => {
                let _ = self.resize_grid_track(h, i, k, size);
            }
            None => {}
        }
    }
}
