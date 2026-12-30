//! Order in-flow and positioned content and project non-interactive decorations.
use super::*;
use std::collections::HashSet;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Order {
    pending: Vec<usize>,
    pub(super) raised: Vec<(Handle, NodeId)>,
}

impl Scene {
    fn passes_decoration(&self, id: NodeId) -> bool {
        let n = &self.nodes[&id];
        let h = Handle(self.id, id);
        n.stacking_auto
            && id != self.root
            && n.visible_axes == [true; 2]
            && !n.clip_children
            && n.clip_radius == 0.
            && n.clip_ratio.is_none()
            && n.opacity == 1.
            && self.motions.sampled_opacity(h).is_none()
            && n.radial_mask.is_none()
            && n.affine == Affine::default()
            && n.matrix.is_none()
            && n.translate_fraction == 0.
            && self.motions.geometry(h).is_none()
            && !self.polygons.contains_key(&h)
            && !self.effects.contains_key(&h)
            && !self.has_compositing_hint(h)
            && !self.scrolls.contains_key(&h)
            && !self.top_layers.contains(&h)
            && !self.popup.iter().chain(&self.hint).any(|p| p.root == h)
    }

    // CSS paints in-flow content before positioned descendants at level
    // auto. A later positioned descendant of a plain box must still follow
    // an earlier positioned sibling. Never sort the layout or tab sequence.
    pub(super) fn stack_flow(&mut self, key: NodeId, start: usize) {
        let mut cursor = start;
        let mut chunks = Vec::new();
        let mut inverted = false;
        while cursor < self.list.len() {
            let id = self.list[cursor].node.1;
            let node = &self.nodes[&id];
            let end = node.end;
            debug_assert!(end > cursor && end <= self.list.len());
            if node.z_index > 0 {
                break;
            }
            if !node.stacking_auto {
                // Non-participating subtrees keep their explicit local order.
                if !chunks.is_empty() {
                    return;
                }
            } else if node.positioned_paint
                || self
                    .motions
                    .sampled_opacity(self.list[cursor].node)
                    .is_some()
            {
                // A filling opacity track keeps its stacking context even at
                // alpha one. Move the group, not its positioned descendants.
                chunks.push((0, cursor..end));
            } else {
                inverted |= !chunks.is_empty();
                if cursor + 1 < end && self.passes_decoration(id) && !self.in_fixed_table(id) {
                    cursor += 1;
                    continue;
                }
            }
            cursor = end;
        }
        if !inverted || self.in_fixed_table(key) {
            return;
        }
        // A raised decoration may still be waiting for an outer context.
        // Its index moves with its subtree, but the owner must not change.
        let first = self.stacking.pending.partition_point(|&i| i < start);
        let pending: HashSet<_> = self.stacking.pending[first..]
            .iter()
            .map(|&i| self.list[i].node)
            .collect();
        for (_, range) in &chunks {
            self.stacking
                .raised
                .push((self.list[range.start].node, key));
        }
        self.stack_chunks(key, start, chunks, None);
        if !pending.is_empty() {
            self.stacking.pending.truncate(first);
            self.stacking
                .pending
                .extend((start..self.list.len()).filter(|&i| pending.contains(&self.list[i].node)));
        }
    }

    pub(super) fn stack_decorations(&mut self, key: NodeId, start: usize, nav: usize) {
        use taffy::TraversePartialTree;
        let n = &self.nodes[&key];
        if n.z_index > 0
            && n.positioned_paint
            && n.pointer_excluded
            && n.draw.is_some()
            && self.layout.child_count(key) == 0
            && !n.has_editor()
            && n.runs.is_empty()
            && n.prefix.is_none()
            && (matches!(n.visual, Visual::Empty | Visual::Panel(..))
                || matches!(&n.visual, Visual::Text(t, ..) if t.is_empty()))
            && !self.top_layers.contains(&Handle(self.id, key))
            && let Some(parent) = self.layout.parent(key)
            && self.passes_decoration(parent)
            && !self.in_fixed_table(parent)
        {
            self.stacking.pending.push(start - 1);
        }
        // Children are collected depth first. A sibling's pending indices
        // belong to an outer scope and precede this scope's range.
        if self.stacking.pending.last().is_none_or(|&i| i < start) || self.passes_decoration(key) {
            return;
        }
        let mut chunks = Vec::new();
        while let Some(&i) = self.stacking.pending.last() {
            if i < start {
                break;
            }
            self.stacking.pending.pop();
            let h = self.list[i].node;
            self.stacking.raised.push((h, key));
            chunks.push((self.nodes[&h.1].z_index, i..i + 1));
        }
        if !chunks.is_empty() {
            self.stack_chunks(key, start, chunks, Some(nav));
        }
    }

    // A context change can alter occlusion outside the former parent's
    // damage bounds even when the decoration's own geometry is unchanged.
    pub(super) fn finish_stacking(&mut self, previous: Vec<(Handle, NodeId)>) {
        debug_assert!(self.stacking.pending.is_empty());
        if previous != self.stacking.raised {
            for (h, _) in previous.iter().chain(&self.stacking.raised) {
                if let Some(n) = self.nodes.get(&h.1) {
                    for clip in [n.draw.map(|d| d.clip), n.shadow_clip]
                        .into_iter()
                        .flatten()
                    {
                        self.damage.invalidate(clip);
                    }
                }
            }
        }
    }

    pub(super) fn stack_chunks(
        &mut self,
        owner: NodeId,
        start: usize,
        mut chunks: Vec<(i32, Range<usize>)>,
        navigation: Option<usize>,
    ) {
        // Keep direct positive siblings atomic and interleave them by level.
        for (offset, d) in self.list[start..].iter().enumerate() {
            let n = &self.nodes[&d.node.1];
            if n.z_index > 0 && self.layout.parent(d.node.1) == Some(owner) {
                chunks.push((n.z_index, start + offset..n.end));
            }
        }
        chunks.sort_by_key(|(_, r)| r.start);
        let mut paint = Vec::with_capacity(self.list.len() - start);
        let mut cursor = start;
        for (_, r) in &chunks {
            paint.extend_from_slice(&self.list[cursor..r.start]);
            cursor = r.end;
        }
        paint.extend_from_slice(&self.list[cursor..]);
        let mut removed = 0;
        let offsets: Vec<_> = chunks
            .iter()
            .map(|(_, r)| {
                removed += r.len();
                removed
            })
            .collect();
        for d in &paint {
            let n = self.nodes.get_mut(&d.node.1).unwrap();
            let count = chunks.partition_point(|(_, r)| r.end <= n.end);
            if count > 0 {
                n.end -= offsets[count - 1];
            }
        }
        // Local z sorting can move a direct positive sibling past a later
        // automatic ancestor. The restored navigation sequence still carries
        // source order, including both leaves and positive siblings.
        if let Some(first) = navigation.filter(|_| chunks.len() > 1) {
            let mut rank: HashMap<_, _> = chunks
                .iter()
                .map(|(_, r)| (self.list[r.start].node, usize::MAX))
                .collect();
            for (i, h) in self.navigation[first..].iter().enumerate() {
                if let Some(slot) = rank.get_mut(h) {
                    *slot = i;
                }
            }
            chunks.sort_by_key(|(z, r)| (*z, rank[&self.list[r.start].node]));
        } else {
            chunks.sort_by_key(|(z, _)| *z);
        }
        for (_, r) in chunks {
            let base = start + paint.len();
            for d in &self.list[r.clone()] {
                let n = self.nodes.get_mut(&d.node.1).unwrap();
                n.end = base + (n.end - r.start);
                paint.push(*d);
            }
        }
        self.list[start..].copy_from_slice(&paint);
    }
}
