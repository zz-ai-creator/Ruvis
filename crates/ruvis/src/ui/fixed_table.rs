//! Shared fixed tracks for grouped rows, with collapsed solid row separators.
use super::*;
use taffy::{
    AlignContent, FlexDirection, TraversePartialTree,
    style_helpers::{auto, length, percent},
};

pub(super) struct Tracks {
    columns: usize,
    rows: Vec<(NodeId, Vec<NodeId>)>,
}

impl Scene {
    /// Project table → row groups → rows → cells without reparenting or changing roles.
    /// Supply the logical column count (zero for an empty table), or None to reset.
    /// Cell heights are minimum content heights. Only row bottom rules participate
    /// in collapsing. Absolute first-row cell widths reserve their column's
    /// outer width. Remaining tracks share the spare space. No spanning cells.
    pub fn set_fixed_table(&mut self, h: Handle, columns: Option<usize>) -> Result<(), Error> {
        self.check(h)?;
        if self.formatting.tables.get(&h.1).copied() != columns {
            if let Some(n) = columns {
                self.formatting.tables.insert(h.1, n);
            } else {
                self.formatting.tables.remove(&h.1);
            }
            self.formatting_changed(h);
        }
        Ok(())
    }

    pub(in crate::ui) fn in_fixed_table(&self, id: NodeId) -> bool {
        if !self.formatting.tables.is_empty() {
            let mut cursor = Some(id);
            while let Some(key) = cursor {
                if self.formatting.tables.contains_key(&key) {
                    return true;
                }
                cursor = self.layout.parent(key);
            }
        }
        false
    }

    // Positive positioned children of non-isolating cells participate in the
    // row's paint order. Move complete paint subtrees, leaving navigation alone.
    pub(in crate::ui) fn stack_table_row(&mut self, row: NodeId, start: usize) {
        if self.formatting.tables.is_empty()
            || start == self.list.len()
            || !self
                .layout
                .parent(row)
                .and_then(|g| self.layout.parent(g))
                .is_some_and(|t| self.formatting.tables.contains_key(&t))
        {
            return;
        }
        let mut chunks = Vec::new();
        let mut i = start;
        while i < self.list.len() {
            let h = self.list[i].node;
            let node = &self.nodes[&h.1];
            if node.positioned_paint
                && node.z_index > 0
                && let Some(cell) = self.layout.parent(h.1)
                && self.layout.parent(cell) == Some(row)
            {
                let c = &self.nodes[&cell];
                let owner = Handle(self.id, cell);
                if c.z_index == 0
                    && c.opacity == 1.
                    && !c.transformed
                    && !c.clip_children
                    && c.radial_mask.is_none()
                    && !self.polygons.contains_key(&owner)
                    && !self.effects.contains_key(&owner)
                    && !self.has_compositing_hint(owner)
                {
                    chunks.push((node.z_index, i..node.end));
                }
            }
            i += 1;
        }
        if chunks.is_empty() {
            return;
        }
        self.stack_chunks(row, start, chunks, None);
    }

    // A positioned descendant's outer outline paints above later row fills.
    // Never carry it outside an active clip, opacity group or stacking context.
    pub(in crate::ui) fn table_outline_end(
        &self,
        id: NodeId,
        limit: usize,
        commands: &[Draw],
        index: usize,
    ) -> usize {
        let node = &self.nodes[&id];
        if !self.formatting.tables.is_empty()
            && node.positioned_paint
            && node.outer_outline.is_some()
        {
            let mut parent = self.layout.parent(id);
            while let Some(k) = parent {
                let ancestor = &self.nodes[&k];
                if self.formatting.tables.contains_key(&k) {
                    let end = ancestor.end.min(limit).max(node.end);
                    // Paint the cell outline above ordinary backgrounds but below
                    // the cell's positive stacking contexts, including lifted children.
                    if node.ordered_children != 0
                        && node.opacity == 1.
                        && !node.clip_children
                        && let Some(row) = self.layout.parent(id)
                        && self.layout.parent(row).and_then(|g| self.layout.parent(g)) == Some(k)
                        && let Some(offset) = commands[index + 1..end.min(commands.len())]
                            .iter()
                            .position(|d| {
                                let child = &self.nodes[&d.node.1];
                                child.z_index > 0
                                    && child.positioned_paint
                                    && self.layout.parent(d.node.1) == Some(id)
                            })
                    {
                        return index + 1 + offset;
                    }
                    return end;
                }
                if ancestor.transformed
                    || ancestor.z_index != 0
                    || ancestor.clip_children
                    || ancestor.opacity < 1.
                {
                    break;
                }
                parent = self.layout.parent(k);
            }
        }
        node.end
    }

    // Positioned cells clip their row fill inside transparent separators.
    // Opaque rules cover cell backgrounds. Keep layout and hit regions intact.
    pub(in crate::ui) fn table_background_clip(
        &self,
        cell: NodeId,
        clip: Rect,
        strips: &mut Vec<Rect>,
    ) -> Option<Rect> {
        if self.formatting.tables.is_empty()
            || !matches!(self.nodes[&cell].visual, Visual::Panel(..))
        {
            return Some(clip);
        }

        let Some(parent) = self.layout.parent(cell) else {
            return Some(clip);
        };
        let Some(grand) = self.layout.parent(parent) else {
            return Some(clip);
        };
        let is_row = self.formatting.tables.contains_key(&grand);
        let row = if is_row {
            cell
        } else if self
            .layout
            .parent(grand)
            .is_some_and(|table| self.formatting.tables.contains_key(&table))
        {
            parent
        } else {
            return Some(clip);
        };
        let n = &self.nodes[&row];
        let ink = n
            .border_colors
            .map(|colors| colors[2])
            .or(n.decoration.border);
        if n.transformed
            || !matches!(n.visual, Visual::Panel(..))
            || !ink.is_some_and(|c| {
                if is_row {
                    paint::alpha(c) == 0
                } else {
                    paint::alpha(c) == 255
                }
            })
        {
            return Some(clip);
        }
        let Some(bounds) = n.local else {
            return Some(clip);
        };
        let thickness = self.layout.layout(row).unwrap().border.bottom * self.scale;
        let [l, t, r, b] = clip.edges();
        let edge = bounds.edges()[3].saturating_sub(thickness.round() as i32);
        if is_row && b > edge {
            // Static cells retain the row fill under a transparent separator.
            for id in self.layout.children(row).unwrap() {
                let child = &self.nodes[&id];
                if !child.positioned_paint
                    && let Some(rect) = child.local
                {
                    let [x, _, right, _] = rect.edges();
                    if let Some(part) = Rect::new(
                        l.max(x),
                        t.max(edge),
                        r.min(right),
                        b.min(bounds.edges()[3]),
                    ) {
                        strips.push(part);
                    }
                }
            }
        }
        Rect::new(l, t, r, b.min(edge))
    }

    fn table_children(&self, id: NodeId) -> Vec<NodeId> {
        let mut children = self.layout.children(id).unwrap();
        children.retain(|&k| {
            let s = self.layout.style(k).unwrap();
            s.display != Display::None && s.position != Position::Absolute
        });
        children
    }

    // Taffy includes padding in the absolute containing block. The half
    // rules added for normal flow are outside the authored padding box.
    // Project length insets from its edges without introducing a painted
    // cell border. Percentage bases and auto insets stay with Taffy.
    fn project_cell_insets(&mut self, cell: NodeId, p: &mut Projection, above: f32, below: f32) {
        if above == 0. && below == 0. {
            return;
        }
        for i in 0..self.layout.child_count(cell) {
            let child = self.layout.child_at_index(cell, i).unwrap();
            let style = self.layout.style(child).unwrap();
            if style.position != Position::Absolute || style.display == Display::None {
                continue;
            }
            let mut inset = style.inset;
            for (edge, half) in [(&mut inset.top, above), (&mut inset.bottom, below)] {
                let d = Dimension::from(*edge);
                if half > 0. && d.tag() == Dimension::length(0.).tag() {
                    *edge = length(d.value() + half);
                }
            }
            if inset != style.inset {
                let mut projected = style.clone();
                projected.inset = inset;
                self.projected_style(child, p, projected);
            }
        }
    }

    pub(super) fn project_tables(&mut self, p: &mut Projection) {
        for (table, count) in self.formatting.tables.clone() {
            let mut root = self.layout.style(table).unwrap().clone();
            if root.display == Display::None {
                continue;
            }
            root.display = Display::Flex;
            root.flex_direction = FlexDirection::Column;
            root.align_items = taffy::AlignItems::STRETCH;
            let mut tracks = Tracks {
                columns: count,
                rows: Vec::new(),
            };
            let mut above = 0.;
            for group in self.table_children(table) {
                let mut gs = self.layout.style(group).unwrap().clone();
                stack(&mut gs);
                self.projected_style(group, p, gs);
                for row in self.table_children(group) {
                    let mut rs = self.layout.style(row).unwrap().clone();
                    stack(&mut rs);
                    rs.flex_direction = FlexDirection::Row;
                    let rule = Dimension::from(rs.border.bottom).value();
                    let below = rule * 0.5;
                    self.projected_style(row, p, rs);
                    let cells = self.table_children(row);
                    tracks.columns = tracks.columns.max(cells.len());
                    for &cell in &cells {
                        let mut cs = self.layout.style(cell).unwrap().clone();
                        // The cell stretches as a row item, but its children participate
                        // in block flow. Their flex basis must not size the row.
                        cs.display = Display::Block;
                        cs.align_content = AlignContent::CENTER;
                        cs.align_self = Some(taffy::AlignSelf::STRETCH);
                        cs.flex_grow = 0.;
                        cs.flex_shrink = 0.;
                        cs.flex_basis = auto();
                        cs.min_size.width = length(0.);
                        cs.size.width = percent(1. / tracks.columns as f32);
                        // The row paints the whole rule. Each adjoining cell box
                        // accounts for only the half on its side of the centerline.
                        cs.margin.bottom = length(-rule);
                        cs.padding.top = length(Dimension::from(cs.padding.top).value() + above);
                        cs.padding.bottom =
                            length(Dimension::from(cs.padding.bottom).value() + below);
                        let height = [cs.size.height, cs.min_size.height.into()]
                            .into_iter()
                            .filter(|d| d.tag() == Dimension::length(0.).tag())
                            .map(|d| d.value())
                            .fold(0., f32::max);
                        cs.min_size.height = length(height + above + below);
                        cs.size.height = auto();
                        cs.box_sizing = BoxSizing::BorderBox;
                        if cs.position.is_positioned() {
                            self.project_cell_insets(cell, p, above, below);
                        }
                        self.projected_style(cell, p, cs);
                    }
                    tracks.rows.push((row, cells));
                    above = below;
                }
            }
            if tracks.rows.iter().any(|(_, cells)| !cells.is_empty()) {
                p.table_tracks.push(tracks);
            }
            root.padding.bottom = length(Dimension::from(root.padding.bottom).value() + above);
            self.projected_style(table, p, root);
        }
    }

    pub(super) fn resolve_table_tracks(&mut self, p: &mut Projection) -> bool {
        for tracks in std::mem::take(&mut p.table_tracks) {
            let (first, cells) = &tracks.rows[0];
            let width = self.layout.layout(*first).unwrap().content_box_size().width;
            // Read the authored styles, not the equal-width measurement pass.
            // Only materialize columns with mounted cells, even for sparse tables.
            let mut widths = Vec::new();
            let mut fixed = 0.;
            let mut auto_count = tracks.columns;
            for &id in cells {
                let style = &p.styles[&id];
                let dim = style.size.width;
                if dim.tag() != Dimension::length(0.).tag() {
                    widths.push(None);
                    continue;
                }
                let layout = self.layout.layout(id).unwrap();
                let inset = layout.padding.left
                    + layout.padding.right
                    + layout.border.left
                    + layout.border.right;
                let outer = match style.box_sizing {
                    BoxSizing::ContentBox => dim.value() + inset,
                    BoxSizing::BorderBox => dim.value().max(inset),
                };
                fixed += outer;
                auto_count -= 1;
                widths.push(Some(outer));
            }
            // Keep rounding residue on the last automatic track, even when
            // explicit tracks follow it. Fully specified rows grow proportionally.
            let grid = |v: f32| (v * 64.).floor() / 64.;
            let max_cells = tracks.rows.iter().map(|(_, c)| c.len()).max().unwrap();
            widths.resize(max_cells, None);
            if auto_count > 0 {
                let remaining = (width - fixed).max(0.);
                let share = grid(remaining / auto_count as f32);
                let mut left = remaining;
                for col in widths.iter_mut().filter(|c| c.is_none()) {
                    auto_count -= 1;
                    *col = Some(if auto_count == 0 { left } else { share });
                    left -= share;
                }
            } else if width > fixed {
                let mut left = width;
                for (i, col) in widths.iter_mut().enumerate() {
                    let value = if i + 1 == tracks.columns {
                        left
                    } else if fixed == 0. {
                        grid(width / tracks.columns as f32)
                    } else {
                        grid(width * (col.unwrap() / fixed))
                    };
                    *col = Some(value);
                    left -= value;
                }
            }
            for (_, cells) in tracks.rows {
                for (cell, width) in cells.into_iter().zip(&widths) {
                    let mut cs = self.layout.style(cell).unwrap().clone();
                    cs.size.width = length(width.unwrap());
                    self.projected_style(cell, p, cs);
                }
            }
        }
        true
    }
}

fn stack(s: &mut Style) {
    s.display = Display::Flex;
    s.flex_direction = FlexDirection::Column;
    s.flex_shrink = 0.;
    s.flex_grow = 0.;
    s.align_items = taffy::AlignItems::STRETCH;
    s.align_self = Some(taffy::AlignSelf::STRETCH);
}
