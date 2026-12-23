//! Fixed equal tracks for grouped rows, with collapsed solid row separators.
use super::*;
use taffy::{
    AlignContent, FlexDirection,
    style_helpers::{auto, length, percent},
};

impl Scene {
    /// Project table → row groups → rows → cells without reparenting or changing roles.
    /// Supply the logical column count (zero for an empty table), or None to reset.
    /// Cell heights are minimum content heights. Only row bottom rules participate
    /// in collapsing. Spanning cells and explicit column widths are not supported.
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

    // Opaque collapsed rules own their entire strip, including the half inside
    // the cell. Restrict only background paint, leaving focus, hits and layout intact.
    pub(in crate::ui) fn table_background_clip(&self, cell: NodeId, clip: Rect) -> Option<Rect> {
        if self.formatting.tables.is_empty()
            || !matches!(self.nodes[&cell].visual, Visual::Panel(..))
        {
            return Some(clip);
        }
        let Some(row) = self.layout.parent(cell) else {
            return Some(clip);
        };
        if !self
            .layout
            .parent(row)
            .and_then(|g| self.layout.parent(g))
            .is_some_and(|table| self.formatting.tables.contains_key(&table))
        {
            return Some(clip);
        }
        let n = &self.nodes[&row];
        let ink = n
            .border_colors
            .map(|colors| colors[2])
            .or(n.decoration.border);
        if n.transformed
            || !matches!(n.visual, Visual::Panel(..))
            || !ink.is_some_and(|c| paint::alpha(c) == 255)
        {
            return Some(clip);
        }
        let Some(bounds) = n.local else {
            return Some(clip);
        };
        let thickness = self.layout.layout(row).unwrap().border.bottom * self.scale;
        let [l, t, r, b] = clip.edges();
        let edge = bounds.edges()[3].saturating_sub(thickness.round() as i32);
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

    pub(super) fn project_tables(&mut self, p: &mut Projection) {
        for (table, count) in self.formatting.tables.clone() {
            let mut root = self.layout.style(table).unwrap().clone();
            if root.display == Display::None {
                continue;
            }
            root.display = Display::Flex;
            root.flex_direction = FlexDirection::Column;
            root.align_items = taffy::AlignItems::STRETCH;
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
                    let columns = count.max(cells.len());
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
                        cs.size.width = percent(1. / columns as f32);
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
                        self.projected_style(cell, p, cs);
                    }
                    if !cells.is_empty() {
                        p.table_tracks.push((row, columns, cells));
                    }
                    above = below;
                }
            }
            root.padding.bottom = length(Dimension::from(root.padding.bottom).value() + above);
            self.projected_style(table, p, root);
        }
    }

    pub(super) fn resolve_table_tracks(&mut self, p: &mut Projection) -> bool {
        let mut changed = false;
        for (row, count, cells) in std::mem::take(&mut p.table_tracks) {
            let width = self.layout.layout(row).unwrap().content_box_size().width;
            let track = (width * 64. / count as f32).floor() / 64.;
            for (i, cell) in cells.into_iter().enumerate() {
                let mut cs = self.layout.style(cell).unwrap().clone();
                cs.size.width = length(if i + 1 == count {
                    width - track * i as f32
                } else {
                    track
                });
                self.projected_style(cell, p, cs);
                changed = true;
            }
        }
        changed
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
