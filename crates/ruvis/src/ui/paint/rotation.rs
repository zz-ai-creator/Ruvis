use super::*;
use std::collections::HashSet;

// Once an unbounded rotation separates later positioned paint from the
// root, an opaque page is no longer proof of an opaque text backdrop.
#[derive(Default)]
struct Overlap {
    bounds: Option<Rect>,
    backing: Option<Rect>,
    layer_backing: Option<Rect>,
    first: usize,
    text: Vec<Handle>,
    uncovered: bool,
}

fn area(rect: Rect) -> i64 {
    let [l, t, r, b] = rect.edges();
    i64::from(r.abs_diff(l)).saturating_mul(i64::from(b.abs_diff(t)))
}

fn cover(old: Option<Rect>, solid: Rect) -> Rect {
    let Some(prev) = old else { return solid };
    let union = prev.bounding_box(solid);
    if area(union) == area(prev).saturating_add(area(solid)) && prev.intersection(solid).is_none() {
        union
    } else if area(prev) < area(solid) {
        solid
    } else {
        prev
    }
}

impl Overlap {
    fn finish(&mut self, prefer_lcd: bool, gray: &mut HashSet<Handle>) {
        if self.uncovered {
            let keep = if prefer_lcd { self.first } else { 0 };
            gray.extend(self.text.drain(keep..));
        }
        self.text.clear();
        self.first = 0;
        self.uncovered = false;
        self.backing = None;
        self.layer_backing = None;
        self.bounds = None;
    }

    fn push(&mut self, bounds: Rect, solid: Option<Rect>, labels: &[(Handle, Rect)]) {
        let first = self.bounds.is_none();
        self.bounds = Some(self.bounds.map_or(bounds, |b| b.bounding_box(bounds)));
        // The first positioned box starts a new paint chunk at the layer
        // boundary. Disjoint fills thereafter replace the largest known
        // opaque rectangle only if strictly larger.
        if let Some(solid) = solid {
            self.backing = Some(cover(self.backing, solid));
            self.layer_backing = Some(cover(self.layer_backing, solid));
        }
        for &(h, r) in labels {
            self.text.push(h);
            self.uncovered |= !self.backing.is_some_and(|b| b.intersection(r) == Some(r));
        }
        if first {
            if !self.uncovered {
                self.first = self.text.len();
            }
            self.backing = None;
        }
    }
}

impl Scene {
    fn unbounded_rotation(&self, h: Handle) -> bool {
        let mut current = self.layout.parent(h.1);
        while let Some(key) = current {
            if key == self.root().1 {
                break;
            }
            let parent = &self.nodes[&key];
            if parent.visible_axes != [true; 2]
                || parent.clip_children
                || parent.transformed
                || parent.opacity != 1.
                || self.has_compositing_hint(Handle(self.id, key))
                || self.top_layers.contains(&Handle(self.id, key))
            {
                return false;
            }
            current = self.layout.parent(key);
        }
        !self.top_layers.contains(&h)
    }

    pub(super) fn rotation_overlap_text(&self, gray: &mut HashSet<Handle>) {
        let mut rotations = self
            .motions
            .rotating_layers()
            .filter(|h| self.unbounded_rotation(*h))
            .peekable();
        if rotations.peek().is_none() {
            return;
        }
        let layers: HashSet<_> = rotations.collect();
        let independent: HashSet<_> = self.motions.static_depth_layers().collect();
        let mut stream = Overlap::default();
        let prefer = self.prefers_lcd();
        let mut labels = Vec::new();
        let mut started = false;
        let mut skip = 0;
        for (i, d) in self.list.iter().enumerate() {
            if i < skip {
                continue;
            }
            let h = d.node;
            let n = &self.nodes[&h.1];
            if self.top_layers.contains(&h) {
                break;
            }
            if layers.contains(&h) {
                stream.finish(prefer, gray);
                started = true;
                skip = n.end;
                continue;
            }
            if !started {
                continue;
            }
            if independent.contains(&h)
                || n.transformed
                || n.opacity != 1.
                || self.has_compositing_hint(h)
                || self.effects.contains_key(&h)
            {
                stream.finish(prefer, gray);
                skip = n.end;
                continue;
            }
            // Positive stacking levels also participate for non-positioned
            // flex and grid children. Their paint comes after normal flow.
            if n.z_index < 0 || (!n.positioned_paint && n.z_index == 0) || n.gradient.is_some() {
                continue;
            }
            let Visual::Panel(ink, radius) = n.visual else {
                continue;
            };
            if alpha(ink) != 255 || n.decoration.radii != [n.decoration.radii[0]; 4] {
                continue;
            }
            let Some(children) = self.list.get(i + 1..n.end) else {
                continue;
            };
            labels.clear();
            let mut split = n.z_index > 0 && n.visible_axes == [false; 2];
            let mut separate = false;
            let mut extent = d.bounds;
            let mut cursor = i + 1;
            while let Some(child) = children.get(cursor - i - 1) {
                let el = &self.nodes[&child.node.1];
                if labels.is_empty() && el.end > cursor + 1 && el.visible_axes == [false; 2] {
                    split = true;
                }
                if layers.contains(&child.node) && el.end > cursor + 1 {
                    separate = true;
                }
                if el.positioned_paint
                    && !el.transformed
                    && let Some(visible) = child.bounds.intersection(child.clip)
                {
                    extent = extent.bounding_box(visible);
                }
                cursor = el.end.max(cursor + 1);
                if let Visual::Text(text, ..) = &el.visual
                    && !text.trim().is_empty()
                    && !el.has_editor()
                    && el.world == n.world
                    && self.layout.parent(child.node.1) == Some(h.1)
                {
                    labels.push((child.node, child.bounds));
                }
            }
            if labels.is_empty() {
                continue;
            }
            // Physical area includes the device scale on both axes in addition
            // to the compositor’s DPR-squared allowance in logical pixels.
            if (prefer && separate)
                || stream.bounds.is_some_and(|r| {
                    r.intersection(extent).is_some()
                        || (area(r.bounding_box(extent)) - area(r) - area(extent)) as f32
                            > 10_000. * self.scale.powi(4)
                })
            {
                stream.finish(prefer, gray);
            }
            let [l, t, r, b] = d.bounds.edges();
            let radius = if n.decoration.radii[0] > 0. {
                n.decoration.radii[0]
            } else {
                radius
            };
            let inset = ((radius * (1. - std::f32::consts::FRAC_1_SQRT_2)).ceil() * self.scale)
                .ceil() as i32;
            let solid = Rect::new(
                l.saturating_add(inset),
                t.saturating_add(inset),
                r.saturating_sub(inset),
                b.saturating_sub(inset),
            );
            // After a clip the label has to fit the merged layer backing,
            // not just its own local fill. A single fill or touching opaque
            // rectangles can still prove the complete text area.
            if split
                && !solid.is_some_and(|fill| {
                    let merged = cover(stream.layer_backing, fill);
                    labels
                        .iter()
                        .all(|(_, r)| merged.intersection(*r) == Some(*r))
                })
            {
                if prefer {
                    stream.finish(prefer, gray);
                    extent = labels
                        .iter()
                        .skip(1)
                        .fold(labels[0].1, |b, x| b.bounding_box(x.1));
                }
                stream.push(extent, None, &labels);
                continue;
            }
            stream.push(extent, solid, &labels);
        }
        stream.finish(prefer, gray);
    }
}
