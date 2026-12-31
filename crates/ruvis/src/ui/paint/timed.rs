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
    // A horizontal run on a transparent depth layer can extend beyond the
    // ancestor clip. Its opaque backing is chosen before viewport culling.
    // Touching rectangles extend the backing. Across a gap a new rectangle
    // replaces it only if larger, or subsequent text loses LCD for the layer.
    pub(super) fn horizontal_depth_text(
        &self,
        owner: Handle,
        gray: &mut HashSet<Handle>,
        unmasked: impl Fn(Handle, &Node) -> bool,
    ) {
        use taffy::TraversePartialTree;
        let panel = &self.nodes[&owner.1];
        if self.layout.child_count(owner.1) < 2
            || !matches!(panel.visual, Visual::Empty)
            || panel.opacity != 1.
            || panel.visible_axes != [true; 2]
            || !(panel.world.is_identity() || panel.world.is_translate())
            || self.has_compositing_hint(owner)
        {
            return;
        }
        let simple = |id| {
            let h = Handle(self.id, id);
            let n = &self.nodes[&id];
            n.opacity == 1.
                && n.visibility != Some(false)
                && n.z_index == 0
                && n.gradient.is_none()
                && n.background_image.is_none()
                && n.decoration.border.is_none()
                && n.decoration.radii == [0.; 4]
                && !n.clip_children
                && !n.compositor_opacity
                && !self.has_compositing_hint(h)
                && n.matrix.is_none()
                && n.shadows().is_empty()
                && n.inset_shadows.is_empty()
                && n.affine == Affine::default()
                && unmasked(h, n)
                && !self.scrolls.contains_key(&h)
        };
        let mut band: Option<(f32, f32, f32, f32)> = None;
        let mut labels = Vec::new();
        let mut supported = true;
        for mut id in self.layout.child_ids(owner.1) {
            let (mut x, mut y) = (0., 0.);
            let (w, h) = loop {
                let n = &self.nodes[&id];
                if !simple(id) {
                    return;
                }
                let l = self.placed_layout(id);
                if l.size.width <= 0. || l.size.height <= 0. {
                    return;
                }
                x += l.location.x;
                y += l.location.y;
                match n.visual {
                    Visual::Empty if self.layout.child_count(id) == 1 => {
                        id = self.layout.get_child_id(id, 0);
                    }
                    Visual::Panel(ink, 0.) if alpha(ink) == 255 => {
                        break (l.size.width, l.size.height);
                    }
                    _ => return,
                }
            };
            let mut range = (x, x + w, y, h);
            if let Some((left, right, top, height)) = band {
                if top != y || height != h || (x < right && x + w > left) {
                    return;
                }
                if x == right || x + w == left {
                    range = (left.min(x), right.max(x + w), y, h);
                } else if w <= right - left {
                    supported = false;
                }
            }
            band = Some(range);
            for child in self.layout.child_ids(id) {
                let n = &self.nodes[&child];
                if !simple(child) || !matches!(n.visual, Visual::Text(..)) || n.has_editor() {
                    return;
                }
                if n.draw.is_some() {
                    labels.push(Handle(self.id, child));
                }
            }
        }
        if !supported {
            gray.extend(labels);
        }
    }

    // A positioned opacity descendant splits the paint on a transparent
    // animation surface. Only a fill inside the positioned foreground can
    // provide its backing, never a background behind the animation.
    fn backed_foreground(&self, owner: Handle, label: Handle) -> bool {
        let Some(draw) = self.nodes[&label.1].draw else {
            return false;
        };
        let mut key = self.layout.parent(label.1);
        let mut backed = false;
        let mut positioned = false;
        while let Some(id) = key {
            if id == owner.1 {
                return positioned;
            }
            let n = &self.nodes[&id];
            if n.opacity != 1. || !n.world.is_identity() {
                return false;
            }
            backed |= self.opaque_text_backing(n, draw.bounds).is_some();
            positioned |= n.positioned_paint && backed;
            key = self.layout.parent(id);
        }
        false
    }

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
            let scrolling_surface = owner.opacity == 1.
                && owner.visible_axes == [false; 2]
                && matches!(owner.visual, Visual::Panel(ink, _) if alpha(ink) == 255)
                && owner.gradient.is_none()
                && (self.scroll_range(h).is_some_and(|(_, max)| max > 0.)
                    || self.horizontal_range(h).is_some_and(|(_, max)| max > 0.));
            let mut extends = shadow(owner, bounds) && !scrolling_surface;
            let surface = match owner.visual {
                Visual::Panel(ink, r) if alpha(ink) == 255 && owner.gradient.is_none() => Some(r),
                _ => None,
            };
            let mut covered = surface.is_some();
            let mut labels = Vec::new();
            let mut split = false;
            let mut opacity_split = false;
            let mut foreground: Option<Rect> = None;
            let mut skip = index + 1;
            for (i, d) in self.list.iter().enumerate().take(owner.end).skip(index + 1) {
                if i < skip {
                    continue;
                }
                let node = &self.nodes[&d.node.1];
                // A fully transparent positioned box still partitions the
                // display list even though its own contents can be skipped.
                opacity_split |= node.positioned_paint
                    && node.opacity < 1.
                    && node.world == owner.world
                    && !independent(d.node)
                    && !timelines.contains(&d.node);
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
            if opacity_split
                && !extends
                && !covered
                && surface.is_none()
                && owner.world.is_identity()
                && self.motions.sampled_opacity(h) == Some(1.)
            {
                // When compositing takes precedence over LCD, the foreground
                // stays together. A single unbacked run then disqualifies it.
                if self.prefers_lcd() {
                    labels.retain(|&label| !self.backed_foreground(h, label));
                } else if labels.iter().all(|&label| self.backed_foreground(h, label)) {
                    continue;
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
