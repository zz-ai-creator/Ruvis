//! Resolve fractional flex shrink in layout units, before collecting boxes.
use super::{HashMap, NodeId, Scene, Visual};
use std::vec::Vec;
use taffy::{Display, FlexDirection, FlexWrap, Layout, Position, TraversePartialTree};

type Boxes = HashMap<NodeId, [f32; 2]>;
pub(super) type Rows = HashMap<NodeId, Option<Boxes>>;

fn grid(v: f32) -> bool {
    (v * 64.).fract() == 0.
}

fn inset(l: &Layout) -> f32 {
    l.padding.left + l.padding.right + l.border.left + l.border.right
}

impl Scene {
    fn inline_basis(&self, id: NodeId) -> Option<f32> {
        let n = self.nodes.get(&id)?;
        (matches!(n.visual, Visual::Text(..))
            && n.text_style.wrap
            && !n.has_editor()
            && n.prefix.is_none()
            && n.flow.is_none()
            && n.inline_flow.is_none())
        .then_some(n.text_basis)
    }

    pub(super) fn place_shrunk_item(&self, key: NodeId, l: &mut Layout) {
        let Some(parent) = self.layout.parent(key) else {
            return;
        };
        let Ok(style) = self.layout.style(parent) else {
            return;
        };
        if style.display != Display::Flex {
            return;
        }
        let row = match style.flex_direction {
            FlexDirection::Row | FlexDirection::RowReverse => parent,
            FlexDirection::Column if matches!(self.nodes[&key].visual, Visual::Text(..)) => {
                let Some(row) = self.layout.parent(parent) else {
                    return;
                };
                row
            }
            _ => return,
        };
        let mut rows = self.shrink_rows.borrow_mut();
        let boxes = rows.entry(row).or_insert_with(|| self.shrunk_boxes(row));
        if let Some(&[left, width]) = boxes.as_ref().and_then(|m| m.get(&key)) {
            l.location.x = left;
            l.size.width = width;
        }
    }

    fn shrunk_boxes(&self, row: NodeId) -> Option<Boxes> {
        let style = self.layout.style(row).ok()?;
        let parent = self.layout.layout(row).ok()?;
        if style.display != Display::Flex
            || !matches!(
                style.flex_direction,
                FlexDirection::Row | FlexDirection::RowReverse
            )
            || style.flex_wrap != FlexWrap::NoWrap
            || !grid(parent.size.width)
        {
            return None;
        }
        let reverse =
            style.direction.is_rtl() != (style.flex_direction == FlexDirection::RowReverse);
        let mut items = Vec::new();
        let mut ended = false;
        let mut total = 0.;
        let mut used = 0.;
        for id in self.layout.child_ids(row) {
            let st = self.layout.style(id).ok()?;
            if st.display == Display::None || st.position == Position::Absolute {
                continue;
            }
            let l = self.layout.layout(id).ok()?;
            let width = l.size.width;
            if grid(width) {
                // Leave interleaved fixed items and all their offsets to Taffy.
                ended |= !items.is_empty();
                continue;
            }
            if ended
                || st.flex_shrink != 1.
                || !st.flex_basis.is_auto()
                || !st.size.width.is_auto()
                || !st.inset.left.is_auto()
                || !st.inset.right.is_auto()
                || st.margin.left.is_auto()
                || st.margin.right.is_auto()
                || !grid(inset(l))
            {
                return None;
            }
            // Only infer an auto basis from measured inline content, or
            // from a column whose text children fill the content box.
            let content = width - inset(l);
            let mut children = Vec::new();
            let mut basis = 0f32;
            if matches!(self.nodes[&id].visual, Visual::Text(..)) {
                basis = self.inline_basis(id)?;
            } else if st.display == Display::Flex && st.flex_direction == FlexDirection::Column {
                for child in self.layout.child_ids(id) {
                    let cs = self.layout.style(child).ok()?;
                    if cs.display == Display::None || cs.position == Position::Absolute {
                        continue;
                    }
                    let cl = self.layout.layout(child).ok()?;
                    if !cs.size.width.is_auto()
                        || cl.size.width != content
                        || !grid(cl.location.x)
                        || inset(cl) != 0.
                    {
                        return None;
                    }
                    basis = basis.max(self.inline_basis(child)?);
                    children.push(child);
                }
            }
            if basis <= content || content <= 0. || !grid(basis) {
                return None;
            }
            total += basis;
            used += content;
            items.push((id, children, basis, content));
        }
        if items.len() < 2 || (used - (used * 64.).round() / 64.).abs() > used * f32::EPSILON * 4. {
            return None;
        }
        // Reject clamped items and unrelated subpixel sizing. Unfrozen
        // equal-shrink contents must have one common reduction ratio.
        if items
            .iter()
            .any(|&(_, _, b, c)| (c - b * used / total).abs() > total * f32::EPSILON * 2.)
        {
            return None;
        }
        let mut boxes = Boxes::new();
        // Blink apportions negative free space from the last item, debiting
        // the rounded share before distributing the rest. Direction only
        // affects which physical edge anchors the resulting logical widths.
        let mut remaining = (used * 64.).round() - total * 64.;
        let mut delta = 0.;
        for (id, children, basis, content) in items.into_iter().rev() {
            let share = (remaining as f64 * basis as f64 / total as f64).round() as f32;
            let adjusted = basis + share / 64.;
            let l = self.layout.layout(id).ok()?;
            let x = l.location.x
                + if reverse {
                    delta
                } else {
                    content - adjusted - delta
                };
            let left = (x * 64.).round() / 64.;
            if (left - x).abs() > parent.size.width * f32::EPSILON * 3. {
                return None;
            }
            boxes.insert(id, [left, adjusted + inset(l)]);
            for child in children {
                boxes.insert(
                    child,
                    [self.layout.layout(child).ok()?.location.x, adjusted],
                );
            }
            remaining -= share;
            total -= basis;
            delta += adjusted - content;
        }
        Some(boxes)
    }
}
