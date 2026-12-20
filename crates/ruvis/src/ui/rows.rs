use super::*;
use taffy::{
    Position,
    style_helpers::{length, percent},
};
type Mount = Box<dyn FnMut(&mut Scene, Handle, u64) -> Result<(), Error>>;
struct RowIndex {
    data: Vec<(u64, f64)>,
    positions: HashMap<u64, usize>,
}
pub(super) struct Rows {
    index: RowIndex,
    live: HashMap<u64, Handle>,
    mount: Mount,
}
impl Rows {
    pub(super) fn position(&self, key: u64) -> Option<usize> {
        self.index.positions.get(&key).copied()
    }
    pub(super) fn bounds(&self, i: usize) -> Option<(f64, f64)> {
        let data = &self.index.data;
        let bottom = data.get(i)?.1;
        Some((start(data, i), bottom))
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
            },
        );
        Ok(())
    }
    /// Replace keys and heights while preserving visible identities and the top anchor.
    pub fn update_keyed(&mut self, h: Handle, items: &[(u64, f32)]) -> Result<(), Error> {
        self.check(h)?;
        let (next_index, total) = prefix(items)?;
        let rows = self.rows.get_mut(&h).ok_or(Error::Invalid)?;
        let scroll = self.scrolls.get_mut(&h).unwrap();
        let index = rows.index.data.partition_point(|r| r.1 <= scroll.offset);
        if let Some(&(key, _)) = rows.index.data.get(index)
            && let Some(next) = next_index.positions.get(&key).copied()
        {
            scroll.offset += start(&next_index.data, next) - start(&rows.index.data, index);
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
    pub(super) fn sync_keyed(&mut self, h: Handle) -> Result<bool, Error> {
        let scroll = &self.scrolls[&h];
        let top = scroll.offset;
        let end = top + scroll.view;
        let mut rows = self.rows.remove(&h).unwrap();
        let result = (|| {
            let first = rows.index.data.partition_point(|r| r.1 <= top);
            let last =
                (rows.index.data.partition_point(|r| r.1 < end) + 1).min(rows.index.data.len());
            if last.saturating_sub(first) > 16384 {
                return Err(Error::Surface);
            }
            let visible = &rows.index.data[first..last];
            let keys: std::collections::HashSet<_> = visible.iter().map(|r| r.0).collect();
            let mut changed = false;
            for key in rows
                .live
                .keys()
                .copied()
                .filter(|k| !keys.contains(k))
                .collect::<Vec<_>>()
            {
                self.remove(rows.live.remove(&key).unwrap())?;
                changed = true;
            }
            let mut children = Vec::new();
            for (i, &(key, bottom)) in visible.iter().enumerate() {
                let y = start(&rows.index.data, first + i);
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
                        self.apply(vec![Change::Layout(row, Box::new(style))])?;
                        changed = true
                    }
                    row
                } else {
                    let row = self.append(h, style, Visual::Empty)?;
                    if let Err(e) = (rows.mount)(self, row, key) {
                        self.remove(row)?;
                        return Err(e);
                    }
                    rows.live.insert(key, row);
                    changed = true;
                    row
                };
                children.push(row.1);
            }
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
fn start(data: &[(u64, f64)], i: usize) -> f64 {
    if i == 0 { 0. } else { data[i - 1].1 }
}
fn prefix(items: &[(u64, f32)]) -> Result<(RowIndex, f64), Error> {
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
    Ok((RowIndex { data, positions }, total))
}
