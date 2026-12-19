/// A nonempty, half-open rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    /// Returns None for empty or inverted bounds.
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Option<Self> {
        if left < right && top < bottom {
            Some(Self {
                left,
                top,
                right,
                bottom,
            })
        } else {
            None
        }
    }
    /// Returns the left, top, right and bottom edges, in that order.
    pub const fn edges(self) -> [i32; 4] {
        [self.left, self.top, self.right, self.bottom]
    }
    /// Returns the shared pixels. Touching edges have no shared pixels.
    pub fn intersection(self, other: Self) -> Option<Self> {
        Self::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        )
    }
    /// Smallest rectangle enclosing both inputs.
    pub fn bounding_box(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Accumulates one clipped redraw rectangle per frame.
///
/// # Moving an element
///
/// Invalidate its old and new bounds. A single bounding box may include unchanged pixels between distant updates.
///
/// ```rust
/// use ruvis::{Damage, Rect};
///
/// let mut damage = Damage::new(100, 80);
/// damage.invalidate(Rect::new(-5, 8, 15, 28).unwrap());
/// damage.invalidate(Rect::new(10, 8, 30, 28).unwrap());
/// assert_eq!(damage.take(), Rect::new(0, 8, 30, 28));
/// assert_eq!(damage.take(), None);
/// ```
///
/// Coordinates are physical pixels from the top left. Right and bottom edges are exclusive. After resizing, create a new tracker and invalidate the whole surface.
#[derive(Clone, Debug)]
pub struct Damage {
    surface: Option<Rect>,
    pending: Option<Rect>,
}
impl Damage {
    /// Inspect pending damage without consuming it.
    pub fn pending(&self) -> Option<Rect> {
        self.pending
    }
    /// Starts clean. Nonpositive dimensions produce an empty surface.
    pub const fn new(width: i32, height: i32) -> Self {
        Self {
            surface: Rect::new(0, 0, width, height),
            pending: None,
        }
    }
    /// Includes the visible part of a changed region in the next redraw.
    pub fn invalidate(&mut self, rect: Rect) {
        if let Some(r) = self.surface.and_then(|s| s.intersection(rect)) {
            self.pending = Some(self.pending.map_or(r, |old| old.bounding_box(r)));
        }
    }
    /// Marks every visible pixel for repaint.
    pub fn invalidate_all(&mut self) {
        self.pending = self.surface;
    }
    /// Returns the pending repaint bounds and starts a clean frame.
    pub fn take(&mut self) -> Option<Rect> {
        self.pending.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_and_touching() {
        assert!(Rect::new(0, 0, 0, 1).is_none());
        assert!(Rect::new(0, 2, 2, 1).is_none());
        let a = Rect::new(-3, 0, 0, 2).unwrap();
        assert_eq!(a.intersection(Rect::new(0, 0, 1, 2).unwrap()), None);
    }
    #[test]
    fn offscreen_and_extremes() {
        let mut d = Damage::new(40, 30);
        d.invalidate(Rect::new(40, 0, 41, 1).unwrap());
        assert_eq!(d.take(), None);
        d.invalidate(Rect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX).unwrap());
        assert_eq!(d.take().unwrap().edges(), [0, 0, 40, 30]);
    }
    #[test]
    fn empty_surface() {
        let mut d = Damage::new(0, 20);
        d.invalidate_all();
        assert_eq!(d.take(), None);
    }
    #[test]
    fn disjoint() {
        let mut d = Damage::new(40, 30);
        d.invalidate(Rect::new(1, 4, 3, 6).unwrap());
        d.invalidate(Rect::new(30, 20, 60, 60).unwrap());
        assert_eq!(d.take(), Rect::new(1, 4, 40, 30));
        assert!(d.take().is_none());
    }
}
