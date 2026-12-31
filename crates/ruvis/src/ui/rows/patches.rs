//! A sparse edit table over the immutable initial index.
use super::*;

/// A structural operation on a keyed viewport. Indices refer to the sequence
/// after previous operations. Move uses the final index after removing the key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowPatch {
    /// Insert a new key at a gap (including the end).
    Insert {
        /// Zero-based position.
        index: usize,
        /// Stable row key.
        key: u64,
        /// Logical row height from 1 through 1,000,000.
        height: f32,
    },
    /// Remove an existing key.
    Remove {
        /// Stable row key.
        key: u64,
    },
    /// Reorder an existing key without changing its identity.
    Move {
        /// Stable row key.
        key: u64,
        /// Zero-based position.
        index: usize,
    },
    /// Set the logical height of an existing row.
    Resize {
        /// Stable row key.
        key: u64,
        /// Logical row height from 1 through 1,000,000.
        height: f32,
    },
}

/// Per-list counts. Cache counters accumulate for the lifetime of the list.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct RowStats {
    /// Number of logical records.
    pub records: usize,
    /// Number of visible row roots.
    pub live: usize,
    /// Number of hidden row roots retained for same-key reuse.
    pub parked: usize,
    /// Estimated retained subtree payload at last layout.
    pub parked_bytes: usize,
    /// Rebindings avoided by reusing a parked subtree.
    pub hits: u64,
    /// Mounts required for newly visible keys.
    pub misses: u64,
    /// Retired parked rows.
    pub evictions: u64,
    /// Number of spans in the current edit table or checkpoint.
    pub spans: usize,
    /// Heap capacity for index payloads, excluding hash table metadata and allocator overhead.
    pub index_payload_bytes: usize,
    /// Successful batches outside the visible window that bypassed layout.
    pub skipped: u64,
    /// Full index rebuilds to limit fragmentation.
    pub compactions: u64,
}
#[derive(Clone, Copy)]
enum Part {
    // Offset into the immutable base and cached extent. Zero means the
    // range was split or rebased and needs recomputing at the next rebuild.
    Original(usize, f64),
    Single(u64, f64),
}
#[derive(Clone, Copy)]
struct Span {
    part: Part,
    len: usize,
    start: usize,
    top: f64,
}
#[derive(Clone, Default)]
struct Table {
    spans: Vec<Span>,
    count: usize,
    extent: f64,
}
pub(super) struct Index {
    original: RowIndex,
    table: Table,
}
/// Immutable checkpoint. The reverse directory points into non-overlapping base runs.
pub(super) struct Frozen {
    pub(super) index: Index,
    runs: Vec<(usize, usize)>,
    singles: HashMap<u64, usize>,
}
impl Frozen {
    pub(super) fn position(&self, k: u64) -> Option<usize> {
        if let Some(i) = self.singles.get(&k) {
            return Some(*i);
        }
        let id = self.index.original.position(k)?;
        let j = self
            .runs
            .partition_point(|&(a, _)| a <= id)
            .checked_sub(1)?;
        let (a, slot) = self.runs[j];
        let span = self.index.table.spans[slot];
        (id - a < span.len).then(|| span.start + (id - a))
    }
    fn freeze(original: RowIndex, mut table: Table) -> RowIndex {
        let original = if let RowIndex::Frozen(f) = original {
            let Index {
                original,
                table: prior,
            } = f.index;
            let mut flat = Vec::new();
            for s in table.spans {
                if let Part::Original(mut i, _) = s.part {
                    let end = i + s.len;
                    let j = prior.spans.partition_point(|v| v.start + v.len <= i);
                    for v in &prior.spans[j..] {
                        if i == end {
                            break;
                        }
                        let len = (v.start + v.len).min(end) - i;
                        let part = match v.part {
                            Part::Original(a, _) => Part::Original(a + (i - v.start), 0.),
                            single => single,
                        };
                        flat.push(Span { part, len, ..*v });
                        i += len;
                    }
                } else {
                    flat.push(s)
                }
            }
            table.spans = flat;
            table.rebuild(&original);
            original
        } else {
            original
        };
        let mut runs = Vec::new();
        let mut singles = HashMap::new();
        for (j, s) in table.spans.iter().enumerate() {
            match s.part {
                Part::Original(a, _) => runs.push((a, j)),
                Part::Single(k, _) => {
                    singles.insert(k, s.start);
                }
            }
        }
        runs.sort_unstable();
        RowIndex::Frozen(Box::new(Self {
            index: Index { original, table },
            runs,
            singles,
        }))
    }
}
impl Index {
    pub(super) fn len(&self) -> usize {
        self.table.count
    }
    pub(super) fn position(&self, k: u64) -> Option<usize> {
        self.table.position(&self.original, k)
    }
    pub(super) fn item(&self, i: usize) -> (u64, f64) {
        self.table.item(&self.original, i)
    }
}
impl Table {
    fn position(&self, base: &RowIndex, k: u64) -> Option<usize> {
        let id = base.position(k);
        self.spans.iter().find_map(|s| match s.part {
            Part::Original(a, _) => id
                .filter(|i| *i >= a && *i - a < s.len)
                .map(|i| s.start + (i - a)),
            Part::Single(key, _) => (key == k).then_some(s.start),
        })
    }
    fn item(&self, base: &RowIndex, i: usize) -> (u64, f64) {
        let s = &self.spans[self.spans.partition_point(|s| s.start + s.len <= i)];
        match s.part {
            Part::Original(a, _) => {
                let (key, bottom) = base.item(a + (i - s.start));
                (key, s.top + (bottom - base.start(a)))
            }
            Part::Single(key, h) => (key, s.top + h),
        }
    }
    // Split only at operation boundaries. Prefix fields are rebuilt after each splice.
    fn split(&mut self, i: usize) -> usize {
        let j = self.spans.partition_point(|s| s.start + s.len <= i);
        if j == self.spans.len() || self.spans[j].start == i {
            return j;
        }
        let s = self.spans[j];
        let Part::Original(a, _) = s.part else {
            unreachable!()
        };
        let left = i - s.start;
        self.spans[j].len = left;
        self.spans[j].part = Part::Original(a, 0.);
        self.spans.insert(
            j + 1,
            Span {
                part: Part::Original(a + left, 0.),
                len: s.len - left,
                start: i,
                top: 0.,
            },
        );
        j + 1
    }
    fn rebuild(&mut self, base: &RowIndex) {
        self.count = 0;
        self.extent = 0.;
        for s in &mut self.spans {
            s.start = self.count;
            s.top = self.extent;
            self.count += s.len;
            self.extent += match s.part {
                Part::Original(a, 0.) => {
                    let extent = base.start(a + s.len) - base.start(a);
                    s.part = Part::Original(a, extent);
                    extent
                }
                Part::Original(_, height) => height,
                Part::Single(_, h) => h,
            };
        }
    }
    fn insert(&mut self, base: &RowIndex, i: usize, part: Part) {
        let j = self.split(i);
        self.spans.insert(
            j,
            Span {
                part,
                len: 1,
                start: i,
                top: 0.,
            },
        );
        self.rebuild(base);
    }
    fn remove(&mut self, base: &RowIndex, i: usize) -> Part {
        let j = self.split(i);
        self.split(i + 1);
        let old = self.spans.remove(j).part;
        self.rebuild(base);
        old
    }
    fn apply(&mut self, base: &RowIndex, op: RowPatch) -> Result<bool, Error> {
        let valid = |height: f32| (1.0..=1e6).contains(&height);
        match op {
            RowPatch::Insert { index, key, height } => {
                if !valid(height) || index > self.count || self.position(base, key).is_some() {
                    return Err(Error::Invalid);
                }
                self.insert(base, index, Part::Single(key, height.into()));
            }
            RowPatch::Remove { key } => {
                let i = self.position(base, key).ok_or(Error::Invalid)?;
                self.remove(base, i);
            }
            RowPatch::Move { key, index } => {
                let i = self.position(base, key).ok_or(Error::Invalid)?;
                if index >= self.count {
                    return Err(Error::Invalid);
                }
                if i == index {
                    return Ok(false);
                }
                let part = self.remove(base, i);
                self.insert(base, index, part);
            }
            RowPatch::Resize { key, height } => {
                let i = self.position(base, key).ok_or(Error::Invalid)?;
                if !valid(height) {
                    return Err(Error::Invalid);
                }
                let top = if i == 0 { 0. } else { self.item(base, i - 1).1 };
                if self.item(base, i).1 - top == f64::from(height) {
                    return Ok(false);
                }
                self.remove(base, i);
                self.insert(base, i, Part::Single(key, height.into()));
            }
        }
        if self.extent > 1e15 {
            return Err(Error::Invalid);
        }
        Ok(true)
    }
}
impl RowIndex {
    fn payload_bytes(&self) -> usize {
        match self {
            Self::Frozen(f) => {
                size_of::<Frozen>()
                    + f.index.original.payload_bytes()
                    + f.index.table.spans.capacity() * size_of::<Span>()
                    + f.runs.capacity() * size_of::<(usize, usize)>()
                    + f.singles.capacity() * size_of::<(u64, usize)>()
            }
            Self::Dense { .. } => 0,
            Self::Indexed { data, positions } => {
                data.capacity() * size_of::<(u64, f64)>()
                    + positions.capacity() * size_of::<(u64, usize)>()
            }
            Self::Edited(x) => {
                size_of::<Index>()
                    + x.original.payload_bytes()
                    + x.table.spans.capacity() * size_of::<Span>()
            }
        }
    }
}
impl Scene {
    /// Inspect a keyed viewport without walking its subtrees.
    pub fn row_stats(&self, h: Handle) -> Option<RowStats> {
        let r = self.rows.get(&h)?;
        Some(RowStats {
            records: r.index.len(),
            index_payload_bytes: r.index.payload_bytes(),
            live: r.live.len(),
            parked: r.parked.len(),
            spans: match &r.index {
                RowIndex::Edited(e) => e.table.spans.len(),
                RowIndex::Frozen(f) => f.index.table.spans.len(),
                _ => 0,
            },
            ..r.stats
        })
    }
    /// Keep at most this many offscreen subtrees for the same keys. Default zero.
    /// The limit is 0..=16384 roots, enforced during the next layout.
    /// Registered controls, nested scrollers, captured pointers and native
    /// surfaces prevent retention. A parked subtree stays mounted with display
    /// none. Update application data
    /// through retained handles or disable caching for rows with external state.
    pub fn set_row_cache_limit(&mut self, h: Handle, limit: usize) -> Result<(), Error> {
        let r = self.rows.get_mut(&h).ok_or(Error::Invalid)?;
        if limit > 16384 {
            return Err(Error::Invalid);
        }
        r.pool = limit;
        if r.parked.len() > limit {
            self.invalidate_style(h)
        }
        Ok(())
    }
    /// Apply sequential structural edits atomically while retaining the visible anchor.
    /// For bulk permutations use update_keyed. Content-only changes can use keyed_row.
    pub fn patch_keyed(&mut self, h: Handle, ops: &[RowPatch]) -> Result<(), Error> {
        self.transact(h, |base, table| {
            let mut changed = false;
            for &op in ops {
                changed |= table.apply(base, op)?;
            }
            Ok(changed)
        })
    }
    /// Sort, filter or replace one half-open range in a private transaction.
    /// The closure sees only the requested rows. Invalid output leaves the scene unchanged.
    pub fn edit_keyed_range(
        &mut self,
        h: Handle,
        range: std::ops::Range<usize>,
        edit: impl FnOnce(&mut Vec<(u64, f32)>),
    ) -> Result<(), Error> {
        self.transact(h, |base, t| {
            if range.start > range.end || range.end > t.count {
                return Err(Error::Invalid);
            }
            let mut rows: Vec<_> = range
                .clone()
                .map(|i| {
                    let (key, end) = t.item(base, i);
                    let start = if i == 0 { 0. } else { t.item(base, i - 1).1 };
                    (key, (end - start) as f32)
                })
                .collect();
            edit(&mut rows);
            let a = t.split(range.start);
            let b = t.split(range.end);
            t.spans.drain(a..b);
            t.rebuild(base);
            let mut seen = std::collections::HashSet::with_capacity(rows.len());
            let mut parts: Vec<Span> = Vec::new();
            for (key, height) in rows {
                if !(1.0..=1e6).contains(&height)
                    || !seen.insert(key)
                    || t.position(base, key).is_some()
                {
                    return Err(Error::Invalid);
                }
                let part = if let Some(i) = base
                    .position(key)
                    .filter(|&i| base.start(i + 1) - base.start(i) == f64::from(height))
                {
                    if let Some(prev) = parts.last_mut()
                        && matches!(prev.part,Part::Original(j, _) if j+prev.len==i)
                    {
                        prev.len += 1;
                        continue;
                    }
                    Part::Original(i, 0.)
                } else {
                    Part::Single(key, height.into())
                };
                parts.push(Span {
                    part,
                    len: 1,
                    start: 0,
                    top: 0.,
                });
            }
            t.spans.splice(a..a, parts);
            t.rebuild(base);
            if t.extent > 1e15 {
                return Err(Error::Invalid);
            }
            Ok(true)
        })
    }
    fn transact(
        &mut self,
        h: Handle,
        apply: impl FnOnce(&RowIndex, &mut Table) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        let r = self.rows.get_mut(&h).ok_or(Error::Invalid)?;
        let scroll = self.scrolls.get_mut(&h).unwrap();
        let old = &r.index;
        let (base, mut table) = match old {
            RowIndex::Edited(x) => (&x.original, x.table.clone()),
            _ => (
                old,
                Table {
                    count: old.len(),
                    extent: old.start(old.len()),
                    spans: if old.len() == 0 {
                        vec![]
                    } else {
                        vec![Span {
                            part: Part::Original(0, old.start(old.len())),
                            len: old.len(),
                            start: 0,
                            top: 0.,
                        }]
                    },
                },
            ),
        };
        if !apply(base, &mut table)? {
            return Ok(());
        }
        let first = old.partition(|y| y <= scroll.offset);
        let last = (old.partition(|y| y < scroll.offset + scroll.view) + 1).min(old.len());
        let mut offset = scroll.offset;
        if first < old.len()
            && let Some(i) = table.position(base, old.item(first).0)
        {
            let top = if i == 0 {
                0.
            } else {
                table.item(base, i - 1).1
            };
            offset = top + (offset - old.start(first));
        }
        let extent = table.extent;
        offset = offset.clamp(0., (extent - scroll.view).max(0.));
        let skip = scroll.view > 0.
            && !self.dirty.pending()
            && !scroll.bars
            && offset == scroll.offset
            && r.parked.is_empty()
            && first < last
            && last <= table.count
            && old.start(last) >= offset + scroll.view
            && (first == 0 || table.item(base, first - 1).1 == old.start(first))
            && (first..last).all(|i| table.item(base, i) == old.item(i));
        if table.count == 0
            || table.count < base.len() / 2
            || (table.spans.len() > 512 && table.spans.len() >= table.count / 4)
        {
            let mut bottom = 0.;
            let items: Vec<_> = (0..table.count)
                .map(|i| {
                    let (k, y) = table.item(base, i);
                    let height = (y - bottom) as f32;
                    bottom = y;
                    (k, height)
                })
                .collect();
            r.index = prefix(&items)?.0;
            r.stats.compactions += 1;
        } else if table.spans.len() > 512 {
            let previous = std::mem::replace(
                &mut r.index,
                RowIndex::Dense {
                    base: 0,
                    count: 0,
                    height: 1.,
                    descending: false,
                },
            );
            let original = match previous {
                RowIndex::Edited(x) => x.original,
                other => other,
            };
            r.index = Frozen::freeze(original, table);
            r.stats.compactions += 1;
        } else if let RowIndex::Edited(x) = &mut r.index {
            x.table = table;
        } else {
            let original = std::mem::replace(
                &mut r.index,
                RowIndex::Dense {
                    base: 0,
                    count: 0,
                    height: 1.,
                    descending: false,
                },
            );
            r.index = RowIndex::Edited(Box::new(Index { original, table }));
        }
        scroll.offset = offset;
        scroll.extent = r.index.start(r.index.len());
        scroll.retain_row_target(r);
        if skip {
            r.stats.skipped += 1;
        } else {
            self.invalidate_style(h);
        }
        Ok(())
    }
}
