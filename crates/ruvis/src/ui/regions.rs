use super::*;

/// Preserve disjoint changes until fragmentation outweighs the saved drawing.
#[derive(Default)]
pub(super) struct Regions {
    surface: Option<Rect>,
    parts: Vec<Rect>,
    bounds: Option<Rect>,
    pub(super) motion: Option<reuse::Slide>,
}
impl Regions {
    pub(super) fn pending(&self) -> Option<Rect> {
        self.bounds
    }
    pub(super) fn reset(&mut self, surface: Rect) {
        self.motion = None;
        self.surface = Some(surface);
        self.bounds = Some(surface);
        self.parts.clear();
        self.parts.push(surface);
    }
    // Retired draws and shadows may belong to a larger previous surface.
    pub(super) fn invalidate(&mut self, r: Rect) {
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
    pub(super) fn take(&mut self) -> Vec<Rect> {
        self.bounds = None;
        std::mem::take(&mut self.parts)
    }
}
