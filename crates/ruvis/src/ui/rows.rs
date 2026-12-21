use super::*;
use taffy::{
    Position,
    style_helpers::{length, percent},
};
type Mount = Box<dyn FnMut(&mut Scene, Handle, u64) -> Result<(), Error>>;
mod patches;
pub use patches::{RowPatch, RowStats};
enum RowIndex {
    Edited(Box<patches::Index>),
    // Integral uniform extents sum exactly while within the f64 integer range.
    Dense {
        base: u64,
        count: usize,
        height: f64,
        descending: bool,
    },
    Indexed {
        data: Vec<(u64, f64)>,
        positions: HashMap<u64, usize>,
    },
}
impl RowIndex {
    fn len(&self) -> usize {
        match self {
            Self::Edited(x) => x.len(),
            Self::Dense { count, .. } => *count,
            Self::Indexed { data, .. } => data.len(),
        }
    }
    fn item(&self, i: usize) -> (u64, f64) {
        match self {
            Self::Edited(x) => x.item(i),
            Self::Dense {
                base,
                height,
                descending,
                ..
            } => (
                if *descending {
                    base - i as u64
                } else {
                    base + i as u64
                },
                (i + 1) as f64 * height,
            ),
            Self::Indexed { data, .. } => data[i],
        }
    }
    fn start(&self, i: usize) -> f64 {
        if i == 0 { 0. } else { self.item(i - 1).1 }
    }
    fn position(&self, key: u64) -> Option<usize> {
        match self {
            Self::Edited(x) => x.position(key),
            Self::Dense {
                base,
                count,
                descending,
                ..
            } => {
                let n = if *descending {
                    base.checked_sub(key)
                } else {
                    key.checked_sub(*base)
                }?;
                usize::try_from(n).ok().filter(|i| i < count)
            }
            Self::Indexed { positions, .. } => positions.get(&key).copied(),
        }
    }
    fn partition(&self, pred: impl Fn(f64) -> bool) -> usize {
        let (mut lo, mut hi) = (0, self.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if pred(self.item(mid).1) {
                lo = mid + 1
            } else {
                hi = mid
            }
        }
        lo
    }
}
pub(super) struct Rows {
    index: RowIndex,
    live: HashMap<u64, Handle>,
    mount: Mount,
    pool: usize,
    parked: std::collections::VecDeque<(u64, Handle)>,
    stats: RowStats,
}
impl Rows {
    pub(super) fn position(&self, key: u64) -> Option<usize> {
        self.index.position(key)
    }
    pub(super) fn bounds(&self, i: usize) -> Option<(f64, f64)> {
        (i < self.index.len()).then(|| (self.index.start(i), self.index.item(i).1))
    }
}
impl Scene {
    /// Own the children of an empty viewport. The callback populates a new row root.
    pub fn keyed_list(
        &mut self,
        h: Handle,
        items: &[(u64, f32)],
        mount: impl FnMut(&mut Scene, Handle, u64) -> Result<(), Error> + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        if !self.layout.children(h.1).unwrap().is_empty() || self.scrolls.contains_key(&h) {
            return Err(Error::Invalid);
        }
        let (next_index, total) = prefix(items)?;
        self.scroll_area(h, total)?;
        self.rows.insert(
            h,
            Rows {
                index: next_index,
                live: Default::default(),
                mount: Box::new(mount),
                pool: 0,
                parked: Default::default(),
                stats: Default::default(),
            },
        );
        Ok(())
    }
    /// Replace keys and heights while preserving visible identities and the top anchor.
    pub fn update_keyed(&mut self, h: Handle, items: &[(u64, f32)]) -> Result<(), Error> {
        self.check(h)?;
        let old = &self.rows.get(&h).ok_or(Error::Invalid)?.index;
        let mut sum = 0.;
        if old.len() == items.len()
            && items.iter().enumerate().all(|(i, &(key, height))| {
                sum += f64::from(height);
                (1.0..=1e6).contains(&height) && old.item(i) == (key, sum)
            })
        {
            return Ok(());
        }
        let (next_index, total) = prefix(items)?;
        let rows = self.rows.get_mut(&h).ok_or(Error::Invalid)?;
        let scroll = self.scrolls.get_mut(&h).unwrap();
        let index = rows.index.partition(|r| r <= scroll.offset);
        if index < rows.index.len()
            && let Some(next) = next_index.position(rows.index.item(index).0)
        {
            scroll.offset += next_index.start(next) - rows.index.start(index);
        }
        rows.index = next_index;
        scroll.extent = total;
        scroll.retain_row_target(rows);
        self.invalidate_style(h);
        Ok(())
    }
    /// Look up a currently mounted row.
    pub fn keyed_row(&self, h: Handle, key: u64) -> Option<Handle> {
        self.rows.get(&h)?.live.get(&key).copied()
    }
    /// A hidden same-key subtree, if retained. Use this to update offscreen
    /// model content. Visibility and row geometry remain managed by the list.
    pub fn parked_row(&self, h: Handle, key: u64) -> Option<Handle> {
        self.rows
            .get(&h)?
            .parked
            .iter()
            .find(|p| p.0 == key)
            .map(|p| p.1)
    }
    fn passive_row(&self, h: Handle) -> bool {
        !self.input.controls.contains_key(&h)
            && !self.surfaces.contains_key(&h)
            && !self.scrolls.contains_key(&h)
            && !self.raw_owner(h)
            && self.pressed_node() != Some(h)
            && self
                .layout
                .children(h.1)
                .unwrap()
                .into_iter()
                .all(|id| self.passive_row(Handle(self.id, id)))
    }
    pub(super) fn sync_keyed(&mut self, h: Handle) -> Result<bool, Error> {
        let scroll = &self.scrolls[&h];
        let top = scroll.offset;
        let end = top + scroll.view;
        let mut rows = self.rows.remove(&h).unwrap();
        let result = (|| {
            let first = rows.index.partition(|r| r <= top);
            let last = (rows.index.partition(|r| r < end) + 1).min(rows.index.len());
            if last.saturating_sub(first) > 16384 {
                return Err(Error::Surface);
            }
            let visible = first..last;
            let mut changed = false;
            for key in rows
                .live
                .keys()
                .copied()
                .filter(|k| {
                    !rows
                        .index
                        .position(*k)
                        .is_some_and(|i| visible.contains(&i))
                })
                .collect::<Vec<_>>()
            {
                let root = rows.live.remove(&key).unwrap();
                if rows.pool != 0 && rows.index.position(key).is_some() && self.passive_row(root) {
                    let mut hidden = self.properties(root)?.1.clone();
                    hidden.display = taffy::Display::None;
                    self.apply(vec![Change::Layout(root, Box::new(hidden))])?;
                    rows.parked.push_back((key, root));
                } else {
                    self.remove(root)?;
                }
                changed = true;
            }
            // Recover hits before trimming, including a complete direction reversal.
            let retained = rows.parked.len();
            for _ in 0..retained {
                let (key, root) = rows.parked.pop_front().unwrap();
                match rows.index.position(key) {
                    Some(i) if visible.contains(&i) => {
                        rows.live.insert(key, root);
                        rows.stats.hits += 1;
                        changed = true;
                    }
                    Some(_) if rows.pool > 0 => rows.parked.push_back((key, root)),
                    _ => {
                        self.remove(root)?;
                        rows.stats.evictions += 1;
                        changed = true;
                    }
                }
            }
            while rows.parked.len() > rows.pool {
                self.remove(rows.parked.pop_front().unwrap().1)?;
                rows.stats.evictions += 1;
                changed = true;
            }

            let mut children = Vec::with_capacity(visible.len() + rows.parked.len());
            let mut layouts = Vec::new();
            for i in visible {
                let (key, bottom) = rows.index.item(i);
                let y = rows.index.start(i);
                let mut style = Style {
                    position: Position::Absolute,
                    size: Size {
                        width: percent(1.),
                        height: length((bottom - y) as f32),
                    },
                    ..Default::default()
                };
                style.inset.top = length((y - top) as f32);
                style.inset.left = length(0.);
                let row = if let Some(&row) = rows.live.get(&key) {
                    if self.properties(row)?.1 != &style {
                        layouts.push(Change::Layout(row, Box::new(style)));
                        changed = true
                    }
                    row
                } else {
                    // A mount callback may inspect previously positioned siblings.
                    if !layouts.is_empty() {
                        self.apply(std::mem::take(&mut layouts))?;
                    }
                    let row = self.append(h, style, Visual::Empty)?;
                    if let Err(e) = (rows.mount)(self, row, key) {
                        self.remove(row)?;
                        return Err(e);
                    }
                    rows.stats.misses += 1;
                    rows.live.insert(key, row);
                    changed = true;
                    row
                };
                children.push(row.1);
            }
            if !layouts.is_empty() {
                self.apply(layouts)?;
            }
            children.extend(rows.parked.iter().map(|p| p.1.1));
            if self.layout.children(h.1).unwrap() != children {
                self.layout.set_children(h.1, &children).unwrap();
                changed = true;
            }
            Ok(changed)
        })();
        self.rows.insert(h, rows);
        result
    }
}
fn prefix(items: &[(u64, f32)]) -> Result<(RowIndex, f64), Error> {
    if let Some(&(base, height)) = items.first() {
        let descending = items.last().unwrap().0 < base;
        let count = items.len();
        let total = count as f64 * f64::from(height);
        if (1.0..=1e6).contains(&height)
            && height.fract() == 0.
            && total <= (1u64 << 53) as f64
            && items.iter().enumerate().all(|(i, &(key, h))| {
                h == height
                    && Some(key)
                        == if descending {
                            base.checked_sub(i as u64)
                        } else {
                            base.checked_add(i as u64)
                        }
            })
        {
            return Ok((
                RowIndex::Dense {
                    base,
                    count,
                    height: height.into(),
                    descending,
                },
                total,
            ));
        }
    }
    let mut positions = HashMap::with_capacity(items.len());
    let mut total = 0.;
    let mut data = Vec::with_capacity(items.len());
    for &(key, height) in items {
        if positions.insert(key, data.len()).is_some() || !(1.0..=1e6).contains(&height) {
            return Err(Error::Invalid);
        }
        total += f64::from(height);
        data.push((key, total));
    }
    Ok((RowIndex::Indexed { data, positions }, total))
}
