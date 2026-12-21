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
    /// Rebindings avoided by reusing a parked subtree.
    pub hits: u64,
    /// Mounts required for newly visible keys.
    pub misses: u64,
    /// Retired parked rows.
    pub evictions: u64,
    /// Number of edited spans (zero on an unmodified index).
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
    Original(usize),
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
            Part::Original(a) => id
                .filter(|i| *i >= a && *i - a < s.len)
                .map(|i| s.start + (i - a)),
            Part::Single(key, _) => (key == k).then_some(s.start),
        })
    }
    fn item(&self, base: &RowIndex, i: usize) -> (u64, f64) {
        let s = &self.spans[self.spans.partition_point(|s| s.start + s.len <= i)];
        match s.part {
            Part::Original(a) => {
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
        let Part::Original(a) = s.part else {
            unreachable!()
        };
        let left = i - s.start;
        self.spans[j].len = left;
        self.spans.insert(
            j + 1,
            Span {
                part: Part::Original(a + left),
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
                Part::Original(a) => base.start(a + s.len) - base.start(a),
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
        let r = self.rows.get_mut(&h).ok_or(Error::Invalid)?;
        if ops.is_empty() {
            return Ok(());
        }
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
                            part: Part::Original(0),
                            len: old.len(),
                            start: 0,
                            top: 0.,
                        }]
                    },
                },
            ),
        };
        let mut changed = false;
        for &op in ops {
            changed |= table.apply(base, op)?;
        }
        if !changed {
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
            && !self.dirty
            && !scroll.bars
            && offset == scroll.offset
            && r.parked.is_empty()
            && first < last
            && last <= table.count
            && old.start(last) >= offset + scroll.view
            && (first == 0 || table.item(base, first - 1).1 == old.start(first))
            && (first..last).all(|i| table.item(base, i) == old.item(i));
        if table.spans.len() > 512 || table.count < base.len() / 2 || table.count == 0 {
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
