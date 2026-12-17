use super::*;
use taffy::{
    Position,
    style_helpers::{length, percent},
};
/// Keyboard movement within a vertical viewport.
#[derive(Debug, Clone, Copy)]
pub enum ScrollKey {
    /// Signed number of rows.
    Line(i32),
    /// Signed number of viewport heights.
    Page(i32),
    /// First row.
    Start,
    /// Last row.
    End,
}
struct List {
    count: usize,
    height: f64,
    first: usize,
    slots: Vec<Handle>,
    row: Box<dyn Fn(usize) -> Visual>,
}
pub(super) struct Scroll {
    auto: bool,
    extent: f64,
    offset: f64,
    view: f64,
    list: Option<List>,
}
impl Scroll {
    pub(super) fn translation(&self) -> f32 {
        (self.offset - self.list.as_ref().map_or(0., |l| l.first as f64 * l.height)) as f32
    }
}
impl Scene {
    /// Move a focused viewport by logical lines, pages or directly to its ends.
    pub fn scroll_key(&mut self, h: Handle, key: ScrollKey) -> bool {
        let Some(s) = self.scrolls.get(&h) else {
            return false;
        };
        let line = s.list.as_ref().map_or(36., |l| l.height);
        let y = match key {
            ScrollKey::Line(d) => s.offset + line * f64::from(d),
            ScrollKey::Page(d) => s.offset + s.view * f64::from(d),
            ScrollKey::Start => 0.,
            ScrollKey::End => s.extent,
        };
        self.scroll_to(h, y).unwrap_or(false)
    }

    /// Clip and scroll children vertically within a fixed viewport. Units are logical pixels.
    pub fn scroll_area(&mut self, h: Handle, extent: f64) -> Result<(), Error> {
        self.check(h)?;
        if !extent.is_finite()
            || extent < 0.
            || extent > 1e15
            || self.scrolls.get(&h).is_some_and(|s| s.list.is_some())
        {
            return Err(Error::Invalid);
        }
        self.scrolls.insert(
            h,
            Scroll {
                auto: false,
                extent,
                offset: 0.,
                view: 0.,
                list: None,
            },
        );
        self.dirty = true;
        Ok(())
    }
    /// Derive vertical extent from layout. Manual and virtual viewports are exclusive.
    pub fn set_scroll_y(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if let Some(s) = self.scrolls.get(&h) {
            if !s.auto {
                return Err(Error::Invalid);
            }
            if !enabled {
                self.scrolls.remove(&h);
                self.dirty = true
            }
        } else if enabled {
            self.scroll_area(h, 0.)?;
            self.scrolls.get_mut(&h).unwrap().auto = true;
        }
        Ok(())
    }
    /// Populate an empty viewport with fixed-height visual rows. The scene owns the recycled children.
    pub fn virtual_list(
        &mut self,
        h: Handle,
        count: usize,
        height: f64,
        row: impl Fn(usize) -> Visual + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        if !self.layout.children(h.1).unwrap().is_empty()
            || !height.is_finite()
            || height < 1.
            || height > 1e6
        {
            return Err(Error::Invalid);
        }
        self.scroll_area(h, count as f64 * height)?;
        self.scrolls.get_mut(&h).unwrap().list = Some(List {
            count,
            height,
            first: 0,
            slots: Vec::new(),
            row: Box::new(row),
        });
        Ok(())
    }
    /// Replace the row provider while retaining the existing pool and scroll offset.
    pub fn update_rows(
        &mut self,
        h: Handle,
        row: impl Fn(usize) -> Visual + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        let list = self
            .scrolls
            .get_mut(&h)
            .and_then(|s| s.list.as_mut())
            .ok_or(Error::Invalid)?;
        let changes = list
            .slots
            .iter()
            .enumerate()
            .map(|(i, slot)| Change::Visual(*slot, row(list.first + i)))
            .collect();
        self.apply(changes)?;
        self.scrolls.get_mut(&h).unwrap().list.as_mut().unwrap().row = Box::new(row);
        Ok(())
    }
    /// Current vertical position and maximum offset.
    pub fn scroll_range(&self, h: Handle) -> Option<(f64, f64)> {
        self.scrolls
            .get(&h)
            .map(|s| (s.offset, (s.extent - s.view).max(0.)))
    }
    /// First logical row and current pool of reusable handles.
    pub fn virtual_rows(&self, h: Handle) -> Option<(usize, &[Handle])> {
        let l = self.scrolls.get(&h)?.list.as_ref()?;
        Some((l.first, &l.slots))
    }
    /// Move a viewport to a clamped logical position.
    pub fn scroll_to(&mut self, h: Handle, offset: f64) -> Result<bool, Error> {
        self.check(h)?;
        if !offset.is_finite() {
            return Err(Error::Invalid);
        }
        let s = self.scrolls.get_mut(&h).ok_or(Error::Invalid)?;
        let y = offset.clamp(0., (s.extent - s.view).max(0.));
        if s.offset == y {
            return Ok(false);
        }
        s.offset = y;
        self.record(Event::Scroll(h, y));
        self.dirty = true;
        Ok(true)
    }
    /// Route a wheel delta to the innermost viewport, bubbling at the edges.
    pub fn wheel(&mut self, x: i32, y: i32, delta: f64) -> bool {
        let mut target = self
            .list
            .iter()
            .rev()
            .find(|d| {
                let [l, t, r, b] = d.clip.edges();
                self.in_scope(d.node)
                    && self.scrolls.contains_key(&d.node)
                    && self.contains_pixel(d.node, x, y)
                    && (l..r).contains(&x)
                    && (t..b).contains(&y)
            })
            .map(|d| d.node);
        while let Some(h) = target {
            if let Some((offset, _)) = self.scroll_range(h) {
                if self.scroll_to(h, offset + delta).unwrap_or(false) {
                    return true;
                }
            }
            target = self.layout.parent(h.1).map(|id| Handle(self.id, id));
        }
        false
    }
    pub(super) fn sync_scrolls(&mut self) -> Result<bool, Error> {
        let mut changed = false;
        for h in self.scrolls.keys().copied().collect::<Vec<_>>() {
            let view = self.layout.layout(h.1).unwrap().size.height as f64;
            let s = self.scrolls.get_mut(&h).unwrap();
            if s.auto {
                let l = self.layout.layout(h.1).unwrap();
                s.extent = view + f64::from(l.scroll_height());
            }
            s.view = view;
            s.offset = s.offset.min((s.extent - view).max(0.));
            let offset = s.offset;
            let Some(mut list) = s.list.take() else {
                continue;
            };
            let first = (offset / list.height).floor() as usize;
            let n = if view <= 0. {
                0
            } else {
                ((view / list.height).ceil() as usize + 1).min(list.count.saturating_sub(first))
            };
            let result = (|| {
                if n > 16384 {
                    return Err(Error::Surface);
                }
                while list.slots.len() > n {
                    self.remove(list.slots.pop().unwrap())?;
                    changed = true;
                }
                for i in 0..n {
                    if i == list.slots.len() {
                        let mut style = Style {
                            position: Position::Absolute,
                            size: Size {
                                width: percent(1.),
                                height: length(list.height as f32),
                            },
                            ..Default::default()
                        };
                        style.inset.top = length((i as f64 * list.height) as f32);
                        style.inset.left = length(0.);
                        list.slots
                            .push(self.append(h, style, (list.row)(first + i))?);
                        changed = true;
                    } else if first != list.first {
                        self.apply(vec![Change::Visual(list.slots[i], (list.row)(first + i))])?;
                        changed = true;
                    }
                }
                list.first = first;
                Ok(())
            })();
            self.scrolls.get_mut(&h).unwrap().list = Some(list);
            result?;
        }
        Ok(changed)
    }
}
