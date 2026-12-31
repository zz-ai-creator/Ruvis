use super::*;

/// Preserve disjoint changes until fragmentation outweighs the saved drawing.
#[derive(Default)]
pub(super) struct Regions {
    surface: Option<Rect>,
    parts: Vec<Rect>,
    bounds: Option<Rect>,
    // Nonempty only when every invalidation in this frame was an
    // identified visual replacement. A general invalidation cancels it.
    pub(super) visuals: Vec<Handle>,
    pub(super) motion: Option<reuse::Slide>,
}
impl Regions {
    pub(super) fn empty(surface: Rect) -> Self {
        Self {
            surface: Some(surface),
            ..Default::default()
        }
    }
    pub(super) fn pending(&self) -> Option<Rect> {
        self.bounds
    }
    pub(super) fn invalidate_visual(&mut self, h: Handle, r: Rect) {
        let eligible = self.bounds.is_none() || !self.visuals.is_empty();
        let mut handles = std::mem::take(&mut self.visuals);
        self.invalidate(r);
        // Coalesce adjacent writes eagerly. The backend orders and deduplicates
        // the rest in one pass. Do not grow without bound between frame ticks.
        if eligible && handles.len() < 65536 {
            if handles.last() != Some(&h) {
                handles.push(h);
            }
            self.visuals = handles;
        }
    }
    pub(super) fn reset(&mut self, surface: Rect) {
        self.visuals.clear();
        self.motion = None;
        self.surface = Some(surface);
        self.bounds = Some(surface);
        self.parts.clear();
        self.parts.push(surface);
    }
    // Retired draws and shadows may belong to a larger previous surface.
    pub(super) fn invalidate(&mut self, r: Rect) {
        self.visuals.clear();
        self.motion = None;
        let Some(mut r) = self.surface.and_then(|s| s.intersection(r)) else {
            return;
        };
        self.bounds = Some(self.bounds.map_or(r, |b| b.bounding_box(r)));
        let mut i = 0;
        while i < self.parts.len() {
            let old = self.parts[i];
            if old.intersection(r).is_none() {
                i += 1;
                continue;
            }
            if old.intersection(r) == Some(r) {
                return;
            }
            r = r.bounding_box(self.parts.swap_remove(i));
            i = 0;
        }
        if self.parts.len() >= 16 {
            // Join the least expensive pair, then close any new intersections.
            let area = |rect: Rect| {
                let [l, t, x, y] = rect.edges();
                i64::from(x - l) * i64::from(y - t)
            };
            self.parts.push(r);
            let mut best = (i64::MAX, 0, 1);
            for (i, &a) in self.parts.iter().enumerate() {
                for (j, &b) in self.parts[..i].iter().enumerate() {
                    best = best.min((area(a.bounding_box(b)) - area(a) - area(b), i, j));
                }
            }
            let merged = self
                .parts
                .swap_remove(best.1)
                .bounding_box(self.parts.swap_remove(best.2));
            self.invalidate(merged);
            return;
        }
        self.parts.push(r);
    }
    // Joining damage regions can expose another backdrop. Expand to closure.
    pub(super) fn expand_effects(&mut self, mut layers: Vec<Rect>) {
        while let Some(i) = layers
            .iter()
            .position(|r| self.parts.iter().any(|d| d.intersection(*r).is_some()))
        {
            self.invalidate(layers.swap_remove(i));
        }
    }
    // A chain of overlapping shapes may expose earlier ones. Bound the
    // number of scans independent of scene size, retaining full coverage.
    pub(super) fn include_shapes(
        &mut self,
        shapes: impl Iterator<Item = (Rect, Rect, Option<i32>, Option<[f32; 4]>)> + Clone,
    ) {
        let Some(surface) = self.surface else { return };
        if self.parts.is_empty() || self.parts == [surface] {
            return;
        }
        for _ in 0..4 {
            let mut expanded = false;
            for (bounds, clip, radius, fractional) in shapes.clone() {
                let Some(shape) = surface
                    .intersection(clip)
                    .and_then(|r| r.intersection(bounds))
                else {
                    continue;
                };
                let [x0, y0, x1, y1] = bounds.edges();
                // Skia can discard an isolated AA fringe at a hard replay clip.
                // Include one adjacent interior pixel, never the entire flat face.
                if let Some([left, top, right, bottom]) = fractional {
                    let mut extra = None;
                    for part in &self.parts {
                        let Some(shared) = part.intersection(shape) else {
                            continue;
                        };
                        let [l, t, r, b] = shared.edges();
                        let fringe = |v: f32| v.fract() != 0.;
                        let next = Rect::new(
                            if fringe(right) && l == right.floor() as i32 {
                                l.saturating_sub(1)
                            } else {
                                l
                            },
                            if fringe(bottom) && t == bottom.floor() as i32 {
                                t.saturating_sub(1)
                            } else {
                                t
                            },
                            if fringe(left) && r == left.ceil() as i32 {
                                r.saturating_add(1)
                            } else {
                                r
                            },
                            if fringe(top) && b == top.ceil() as i32 {
                                b.saturating_add(1)
                            } else {
                                b
                            },
                        )
                        .and_then(|r| r.intersection(shape));
                        if next != Some(shared) {
                            extra = next;
                            break;
                        }
                    }
                    if let Some(r) = extra {
                        self.invalidate(r);
                        expanded = true;
                    }
                    continue;
                }
                if self.parts.iter().any(|part| {
                    let Some(shared) = part.intersection(shape) else {
                        return false;
                    };
                    let [l, t, r, b] = shared.edges();
                    // A vector may curve anywhere in the visible viewport.
                    // For a rounded panel we only need the corners.
                    shared != shape
                        && radius.is_none_or(|radius| {
                            (l < x0.saturating_add(radius) || r > x1.saturating_sub(radius))
                                && (t < y0.saturating_add(radius) || b > y1.saturating_sub(radius))
                        })
                }) {
                    self.invalidate(shape);
                    expanded = true;
                }
            }
            if !expanded {
                return;
            }
        }
        self.reset(surface);
    }
    pub(super) fn take(&mut self) -> Vec<Rect> {
        self.bounds = None;
        std::mem::take(&mut self.parts)
    }
}
