//! Scene keys normally equal Taffy keys. After a large contraction we can
//! release Taffy's vacant slots without changing identities held by callers.
use super::{Box, Error, HashMap, Node, Vec};
use taffy::TaffyError;
use taffy::{
    AvailableSpace, Layout, LayoutInput, LayoutOutput, NodeId, Size, Style, TaffyResult, TaffyTree,
    TraversePartialTree,
};
#[cfg(test)]
mod tests;

struct Keys {
    local: HashMap<NodeId, NodeId>,
    scene: HashMap<NodeId, NodeId>,
}

pub(super) struct Tree {
    tree: TaffyTree<()>,
    keys: Option<Box<Keys>>,
    highest: u64,
    peak: usize,
    // One-shot scope for a single style edit. Any other tree mutation cancels it.
    pub(super) pending_root: Option<NodeId>,
}

impl Tree {
    pub(super) fn new(reserve: usize) -> Self {
        let mut tree = if reserve == 0 {
            TaffyTree::new()
        } else {
            TaffyTree::with_capacity(reserve)
        };
        tree.disable_rounding();
        Self {
            tree,
            keys: None,
            highest: 0,
            peak: 0,
            pending_root: None,
        }
    }

    #[inline]
    fn local(&self, scene: NodeId) -> TaffyResult<NodeId> {
        let Some(keys) = &self.keys else {
            return Ok(scene);
        };
        keys.local
            .get(&scene)
            .copied()
            .ok_or(TaffyError::InvalidInputNode(scene))
    }

    #[inline]
    fn scene(&self, local: NodeId) -> NodeId {
        self.keys.as_ref().map_or(local, |k| k.scene[&local])
    }

    pub(super) fn new_leaf(&mut self, style: Style) -> Result<NodeId, Error> {
        self.pending_root = None;
        let id = if let Some(keys) = &mut self.keys {
            // Include retired keys in the high-water mark. Taffy keys are
            // opaque u64 values, including their original generations.
            self.highest = self.highest.checked_add(1).ok_or(Error::Invalid)?;
            let id = NodeId::from(self.highest);
            let local = self.tree.new_leaf(style).unwrap();
            keys.local.insert(id, local);
            keys.scene.insert(local, id);
            id
        } else {
            let id = self.tree.new_leaf(style).unwrap();
            self.highest = self.highest.max(id.into());
            id
        };
        self.peak = self.peak.max(self.tree.total_node_count());
        Ok(id)
    }

    pub(super) fn remove(&mut self, id: NodeId) -> TaffyResult<()> {
        self.pending_root = None;
        let local = self.local(id)?;
        self.tree.remove(local)?;
        if let Some(keys) = &mut self.keys {
            keys.local.remove(&id);
            keys.scene.remove(&local);
        }
        Ok(())
    }

    pub(super) fn compact_if_sparse(
        &mut self,
        nodes: &HashMap<NodeId, Node>,
        reserve: usize,
    ) -> bool {
        // Avoid copying small or moderately fluctuating trees. Leave growth
        // room for subsequent resizing and honor the caller's initial reserve.
        if self.peak < 1024 || nodes.len().max(reserve) > self.peak / 3 {
            return false;
        }
        debug_assert_eq!(nodes.len(), self.tree.total_node_count());
        let capacity = reserve.max(nodes.len() + nodes.len() / 4);
        let mut next = Self::new(capacity);
        let mut keys = Box::new(Keys {
            local: HashMap::with_capacity(capacity),
            scene: HashMap::with_capacity(capacity),
        });
        for &id in nodes.keys() {
            let local = next.tree.new_leaf(self.style(id).unwrap().clone()).unwrap();
            keys.local.insert(id, local);
            keys.scene.insert(local, id);
        }
        // Copy each child list in layout order, including hidden subtrees.
        // The next normal Taffy pass recomputes all measurements and boxes.
        for &id in nodes.keys() {
            for child in self.child_ids(id) {
                next.tree
                    .add_child(keys.local[&id], keys.local[&child])
                    .unwrap();
            }
        }
        next.keys = Some(keys);
        next.highest = self.highest;
        next.peak = nodes.len();
        *self = next;
        true
    }

    pub(super) fn add_child(&mut self, parent: NodeId, child: NodeId) -> TaffyResult<()> {
        self.pending_root = None;
        self.tree.add_child(self.local(parent)?, self.local(child)?)
    }

    pub(super) fn remove_child(&mut self, parent: NodeId, child: NodeId) -> TaffyResult<()> {
        self.pending_root = None;
        self.tree
            .remove_child(self.local(parent)?, self.local(child)?)?;
        Ok(())
    }

    pub(super) fn set_children(&mut self, parent: NodeId, ids: &[NodeId]) -> TaffyResult<()> {
        self.pending_root = None;
        if self.keys.is_some() {
            let local: Vec<_> = ids
                .iter()
                .map(|&id| self.local(id))
                .collect::<TaffyResult<_>>()?;
            self.tree.set_children(self.local(parent)?, &local)
        } else {
            self.tree.set_children(parent, ids)
        }
    }

    pub(super) fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.tree
            .parent(self.local(id).ok()?)
            .map(|p| self.scene(p))
    }

    pub(super) fn children(&self, id: NodeId) -> TaffyResult<Vec<NodeId>> {
        let mut children = self.tree.children(self.local(id)?)?;
        if let Some(keys) = &self.keys {
            for child in &mut children {
                *child = keys.scene[child];
            }
        }
        Ok(children)
    }

    pub(super) fn child_at_index(&self, id: NodeId, index: usize) -> TaffyResult<NodeId> {
        self.tree
            .child_at_index(self.local(id)?, index)
            .map(|c| self.scene(c))
    }

    pub(super) fn style(&self, id: NodeId) -> TaffyResult<&Style> {
        self.tree.style(self.local(id)?)
    }

    pub(super) fn set_style(&mut self, id: NodeId, style: Style) -> TaffyResult<()> {
        self.pending_root = None;
        self.tree.set_style(self.local(id)?, style)
    }

    pub(super) fn layout(&self, id: NodeId) -> TaffyResult<&Layout> {
        self.tree.layout(self.local(id)?)
    }

    pub(super) fn dirty(&self, id: NodeId) -> TaffyResult<bool> {
        self.tree.dirty(self.local(id)?)
    }

    pub(super) fn mark_dirty(&mut self, id: NodeId) -> TaffyResult<()> {
        self.pending_root = None;
        self.tree.mark_dirty(self.local(id)?)
    }

    pub(super) fn compute_layout_with_measure(
        &mut self,
        id: NodeId,
        size: Size<AvailableSpace>,
        mut measure: impl FnMut(LayoutInput, NodeId, Option<&mut ()>, &Style) -> LayoutOutput,
    ) -> TaffyResult<()> {
        let keys = self.keys.as_deref();
        self.tree
            .compute_layout_with_measure(self.local(id)?, size, |input, key, ctx, style| {
                measure(input, keys.map_or(key, |k| k.scene[&key]), ctx, style)
            })
    }

    #[cfg(test)]
    pub(super) fn total_node_count(&self) -> usize {
        self.tree.total_node_count()
    }
}

pub(super) struct Children<'a> {
    children: Option<<TaffyTree<()> as TraversePartialTree>::ChildIter<'a>>,
    keys: Option<&'a Keys>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        let child = self.children.as_mut()?.next()?;
        Some(self.keys.map_or(child, |k| k.scene[&child]))
    }
}

impl TraversePartialTree for Tree {
    type ChildIter<'a> = Children<'a>;

    fn child_ids(&self, id: NodeId) -> Children<'_> {
        Children {
            children: self.local(id).ok().map(|id| self.tree.child_ids(id)),
            keys: self.keys.as_deref(),
        }
    }

    fn child_count(&self, id: NodeId) -> usize {
        self.local(id).map_or(0, |id| self.tree.child_count(id))
    }

    fn get_child_id(&self, id: NodeId, index: usize) -> NodeId {
        self.child_at_index(id, index)
            .expect("index below child_count")
    }
}
