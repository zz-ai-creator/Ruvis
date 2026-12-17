use super::*;

/// Preserve disjoint changes until fragmentation outweighs the saved drawing.
#[derive(Default)]
pub(super) struct Regions {
    parts: Vec<Rect>,
    bounds: Option<Rect>,
}
impl Regions {
    pub(super) fn pending(&self) -> Option<Rect> {
        self.bounds
    }
    // All inputs are clipped by the display list or the viewport on resize.
    pub(super) fn invalidate(&mut self, mut r: Rect) {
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
            self.parts.clear();
            r = self.bounds.unwrap();
        }
        self.parts.push(r);
    }
    pub(super) fn take(&mut self) -> Vec<Rect> {
        self.bounds = None;
        std::mem::take(&mut self.parts)
    }
}
