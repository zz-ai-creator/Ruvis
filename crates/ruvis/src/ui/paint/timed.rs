use super::*;
use std::collections::HashSet;

fn vector_viewport(visual: &Visual) -> bool {
    match visual {
        Visual::Vector(_) => true,
        #[cfg(feature = "svg")]
        Visual::Picture(image) => matches!(image.0.as_ref(), Source::Vector(..)),
        _ => false,
    }
}

#[cfg(test)]
mod tests;

impl Scene {
    // A filled opacity or translation effect retains its backing after the last
    // tick. Work in layer-local coordinates so a fractional translation does
    // not change which foreground chunks can use that backing.
    pub(super) fn timed_text(&self, gray: &mut HashSet<Handle>, proven_surfaces: &HashSet<Handle>) {
        let timelines: HashSet<_> = self.motions.compositing_timelines().collect();
        if timelines.is_empty() {
            return;
        }
        // A depth layer already has a per-chunk backing decision, including
        // the currently visible rows. Its opacity track does not replace it.
        let depth: HashSet<_> = self.motions.static_depth_layers().collect();
        let independent = |h: Handle| {
            proven_surfaces.contains(&h)
                || depth.contains(&h)
                || self.has_compositing_hint(h)
                || self.effects.contains_key(&h)
                || self.motions.translates_depth_layer(h)
                || self.nodes[&h.1].radial_mask.is_some()
                || self.polygons.contains_key(&h)
        };
        for (index, draw) in self.list.iter().enumerate() {
            let h = draw.node;
            if !timelines.contains(&h) || independent(h) {
                continue;
            }
            let owner = &self.nodes[&h.1];
            if !(owner.world.is_translate() || owner.world.is_identity()) || owner.end <= index + 1
            {
                continue;
            }
            let bounds = owner.local.unwrap_or(draw.bounds);
            let shadow = |n: &Node, r: Rect| {
                n.shadows().iter().any(|sh| {
                    alpha(sh.color) != 0
                        && sh
                            .bounds(r, self.scale)
                            .is_some_and(|outer| outer.intersection(bounds) != Some(outer))
                })
            };
            let mut extends = shadow(owner, bounds);
            let surface = match owner.visual {
                Visual::Panel(ink, r) if alpha(ink) == 255 && owner.gradient.is_none() => Some(r),
                _ => None,
            };
            let mut covered = surface.is_some();
            let mut labels = Vec::new();
            let mut split = false;
            let mut foreground: Option<Rect> = None;
            let mut skip = index + 1;
            for (i, d) in self.list.iter().enumerate().take(owner.end).skip(index + 1) {
                if i < skip {
                    continue;
                }
                let node = &self.nodes[&d.node.1];
                if node.world != owner.world
                    || node.opacity == 0.
                    || independent(d.node)
                    || timelines.contains(&d.node)
                {
                    skip = node.end;
                    continue;
                }
                let r = node.local.unwrap_or(d.bounds);
                extends |= shadow(node, r);
                if !covered
                    && labels.is_empty()
                    && r == bounds
                    && node.opacity == 1.
                    && matches!(node.visual, Visual::Panel(ink, 0.) if alpha(ink) == 255)
                    && node.decoration.radii == [0.; 4]
                    && node.gradient.is_none()
                {
                    covered = true;
                }
                // A vector viewport separates the following foreground into a
                // new paint chunk, even when it has no paths. Its own bounds
                // do not paint text. Empty or invisible boxes do not split it.
                if labels.is_empty() && vector_viewport(&node.visual) {
                    split = true;
                    continue;
                }
                if split && self.layout.parent(d.node.1) == Some(h.1) {
                    foreground = Some(foreground.map_or(r, |f| f.bounding_box(r)));
                }
                if matches!(node.visual, Visual::Text(..)) && !node.has_editor() {
                    labels.push(d.node);
                }
            }
            if extends
                || !covered
                || surface.zip(foreground).is_some_and(|(radius, span)| {
                    !self.timed_backing_contains(h, bounds, radius, span)
                })
            {
                gray.extend(labels);
            }
        }
    }

    // For a foreground split off the original paint chunk, the rounded fill
    // proves only the inscribed opaque rectangle of its padding box.
    fn timed_backing_contains(&self, h: Handle, bounds: Rect, radius: f32, span: Rect) -> bool {
        let Ok(layout) = self.layout.layout(h.1) else {
            return false;
        };
        let b = layout.border;
        let [l, t, r, d] = bounds.edges().map(|v| v as f32 / self.scale);
        let [x, y, right, bottom] = span.edges().map(|v| v as f32 / self.scale);
        let corners = self.nodes[&h.1].decoration.radii;
        let radii = if corners == [0.; 4] {
            [radius; 4]
        } else {
            corners
        };
        let [tl, tr, br, bl] = normalize_corners([l, t, r, d], radii);
        let inset = |curve: f32, border: f32| {
            border + ((curve - 2. * border).max(0.) * (1. - std::f32::consts::FRAC_1_SQRT_2)).ceil()
        };
        x >= l + inset(tl.max(bl), b.left)
            && y >= t + inset(tl.max(tr), b.top)
            && right <= r - inset(tr.max(br), b.right)
            && bottom <= d - inset(bl.max(br), b.bottom)
    }
}
