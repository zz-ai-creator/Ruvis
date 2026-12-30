use super::*;
use std::collections::HashSet;

impl Scene {
    // When composited scrolling is preferred, a real scroll range separates
    // the moving contents from the page. An empty range or overflow:hidden
    // alone does not. Opaque fills on the scrollport move with its backing.
    pub(super) fn scrolling_text(&self, gray: &mut HashSet<Handle>) {
        if self.prefers_lcd() || self.scrolls.is_empty() {
            return;
        }
        let active = |h| {
            self.scroll_range(h).is_some_and(|(_, max)| max > 0.)
                || self.horizontal_range(h).is_some_and(|(_, max)| max > 0.)
        };
        let moving: HashSet<_> = self
            .scrolls
            .keys()
            .copied()
            .filter(|&h| active(h))
            .collect();
        if moving.is_empty() {
            return;
        }
        let independent: HashSet<_> = self.motions.static_depth_layers().collect();
        let isolated = |h| {
            independent.contains(&h)
                || self.has_compositing_hint(h)
                || self.effects.contains_key(&h)
        };
        for (index, draw) in self.list.iter().enumerate() {
            let h = draw.node;
            if !moving.contains(&h) || isolated(h) {
                continue;
            }
            let port = &self.nodes[&h.1];
            if matches!(port.visual, Visual::Panel(ink, _) if alpha(ink) == 255)
                && port.gradient.is_none()
                && port.opacity == 1.
            {
                continue;
            }
            // Only one uninterrupted opaque rectangle can back the text of
            // this scrolling chunk. Disjoint button faces leave gaps between
            // them even if every individual glyph falls on an opaque pixel.
            let mut solids = Vec::new();
            let mut labels = Vec::new();
            let mut span: Option<Rect> = None;
            let mut skip = index + 1;
            for (i, d) in self.list.iter().enumerate().take(port.end).skip(index + 1) {
                if i < skip {
                    continue;
                }
                let n = &self.nodes[&d.node.1];
                if moving.contains(&d.node) || isolated(d.node) {
                    skip = n.end;
                    continue;
                }
                let Some(r) = d.clip.intersection(draw.clip) else {
                    continue;
                };
                if matches!(&n.visual, Visual::Text(text, ..) if !text.is_empty())
                    && !n.has_editor()
                {
                    span = Some(span.map_or(r, |s| s.bounding_box(r)));
                    labels.push(d.node);
                } else if labels.is_empty()
                    && let Visual::Panel(ink, radius) = n.visual
                    && alpha(ink) == 255
                    && n.opacity == 1.
                    && n.gradient.is_none()
                    && !n.transformed
                    && !self.has_fields(d.node)
                {
                    let [l, t, r0, b] = d.bounds.edges();
                    let radii = if n.decoration.radii == [0.; 4] {
                        [radius; 4]
                    } else {
                        n.decoration.radii
                    };
                    let inset = (radii.into_iter().fold(0., f32::max)
                        * self.scale
                        * (1. - std::f32::consts::FRAC_1_SQRT_2))
                        .ceil() as i32;
                    if let Some(solid) = Rect::new(l + inset, t + inset, r0 - inset, b - inset)
                        .and_then(|inner| inner.intersection(r))
                    {
                        solids.push(solid);
                    }
                }
            }
            if let Some(span) = span
                && !solids
                    .iter()
                    .any(|solid| solid.intersection(span) == Some(span))
            {
                gray.extend(labels);
            }
        }
    }
}
