use super::clock::Instant;
use super::*;
use std::{collections::VecDeque, time::Duration};

/// Thresholds for successive presses on the same target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoubleClickSettings {
    /// Maximum time between presses.
    pub interval: Duration,
    /// Inclusive distances from the initial press, in physical pixels.
    pub radius: [u32; 2],
}
impl DoubleClickSettings {
    /// Query Windows desktop settings, otherwise use the portable defaults.
    pub fn system() -> Self {
        #[cfg(all(windows, feature = "window"))]
        {
            let (ms, size) = ruvis_surface_win::double_click_metrics();
            Self {
                interval: Duration::from_millis(ms.into()),
                radius: size.map(|n| n / 2),
            }
        }
        #[cfg(not(all(windows, feature = "window")))]
        Self {
            interval: Duration::from_millis(450),
            radius: [4; 2],
        }
    }
}

/// Coalesced logical offsets after layout, ordered horizontally then vertically.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollChange {
    /// Subscribed scroll container.
    pub target: Handle,
    /// Last delivered position, or position at registration.
    pub previous: [f64; 2],
    /// Final clamped position.
    pub offset: [f64; 2],
}

struct EndObserver {
    id: ListenerId,
    last: [f64; 2],
    pending: Option<(Instant, ScrollChange)>,
    callback: Observer,
}
type Frame = Box<dyn FnOnce(&mut Scene, Instant)>;
type Observer = Box<dyn FnMut(ScrollChange)>;
#[derive(Default)]
pub(super) struct Callbacks {
    frames: VecDeque<(ListenerId, Frame)>,
    observers: Vec<(ListenerId, [f64; 2], Observer)>,
    ends: Vec<EndObserver>,
    running: bool,
}
impl Callbacks {
    pub(super) fn remove(&mut self, h: Handle) {
        self.ends.retain(|v| v.id.owner != h);
        self.frames.retain(|v| v.0.owner != h);
        self.observers.retain(|v| v.0.owner != h);
    }
    pub(super) fn unsubscribe(&mut self, id: ListenerId) -> bool {
        if let Some(i) = self.ends.iter().position(|v| v.id == id) {
            self.ends.remove(i);
            return true;
        }
        if let Some(i) = self.observers.iter().position(|v| v.0 == id) {
            drop(self.observers.remove(i));
            return true;
        }
        false
    }
}

/// One pending animation frame, unique within its owning scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct FrameId(ListenerId);

impl Scene {
    /// Queue one callback before layout. Requests made inside it run next frame.
    /// The owner need not be visible. Removing it cancels its pending requests.
    pub fn request_frame(
        &mut self,
        owner: Handle,
        callback: impl FnOnce(&mut Scene, Instant) + 'static,
    ) -> Result<FrameId, Error> {
        let id = self.next_listener(owner)?;
        self.callbacks.frames.push_back((id, Box::new(callback)));
        Ok(FrameId(id))
    }
    /// Cancel a callback that has not begun, including one in the current batch.
    pub fn cancel_frame(&mut self, id: FrameId) -> bool {
        if let Some(i) = self.callbacks.frames.iter().position(|v| v.0 == id.0) {
            self.callbacks.frames.remove(i);
            return true;
        }
        false
    }
    /// Whether a host should schedule another visible render.
    pub fn frame_pending(&self) -> bool {
        !self.callbacks.frames.is_empty()
    }
    pub(super) fn run_frames(&mut self) {
        if self.callbacks.running {
            return;
        }
        let Some(last) = self.callbacks.frames.back().map(|v| v.0.serial) else {
            return;
        };
        let now = self.clock_now();
        self.callbacks.running = true;
        while self
            .callbacks
            .frames
            .front()
            .is_some_and(|v| v.0.serial <= last)
        {
            let (_, callback) = self.callbacks.frames.pop_front().unwrap();
            callback(self, now);
        }
        self.callbacks.running = false;
    }
    /// Observe effective scrolling once per render after layout. Use unlisten to detach.
    /// A listener may be installed before the first scroll range exists.
    pub fn listen_scroll(
        &mut self,
        h: Handle,
        callback: impl FnMut(ScrollChange) + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        let offset = self.observed_offset(h);
        self.callbacks
            .observers
            .push((id, offset, Box::new(callback)));
        Ok(id)
    }
    /// Observe a settled scroll after 120 ms without a rendered offset change.
    /// The change spans the entire burst. Drive deadline and tick in embedded hosts.
    pub fn listen_scroll_end(
        &mut self,
        h: Handle,
        callback: impl FnMut(ScrollChange) + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        self.callbacks.ends.push(EndObserver {
            id,
            last: self.observed_offset(h),
            pending: None,
            callback: Box::new(callback),
        });
        Ok(id)
    }
    pub(super) fn scroll_end_deadline(&self) -> Option<Instant> {
        self.callbacks
            .ends
            .iter()
            .filter_map(|v| v.pending.map(|p| p.0))
            .min()
    }
    pub(super) fn tick_scroll_end(&mut self, now: Instant) -> usize {
        let mut count = 0;
        for i in 0..self.callbacks.ends.len() {
            let e = &self.callbacks.ends[i];
            if let Some((at, change)) = e.pending
                && at <= now
                && self.observed_offset(e.id.owner) == e.last
            {
                let e = &mut self.callbacks.ends[i];
                e.pending = None;
                (e.callback)(change);
                count += 1;
            }
        }
        count
    }
    fn observed_offset(&self, h: Handle) -> [f64; 2] {
        [
            self.horizontal_range(h).map_or(0., |v| v.0),
            self.scroll_range(h).map_or(0., |v| v.0),
        ]
    }
    pub(super) fn notify_scroll(&mut self) {
        for i in 0..self.callbacks.ends.len() {
            let target = self.callbacks.ends[i].id.owner;
            let offset = self.observed_offset(target);
            if offset != self.callbacks.ends[i].last {
                let now = self.clock_now();
                let e = &mut self.callbacks.ends[i];
                let previous = e.pending.map_or(e.last, |p| p.1.previous);
                e.last = offset;
                e.pending = Some((
                    now.checked_add(Duration::from_millis(120)).unwrap_or(now),
                    ScrollChange {
                        target,
                        previous,
                        offset,
                    },
                ));
            }
        }
        for i in 0..self.callbacks.observers.len() {
            let target = self.callbacks.observers[i].0.owner;
            let offset = self.observed_offset(target);
            let (_, last, cb) = &mut self.callbacks.observers[i];
            if *last != offset {
                let previous = core::mem::replace(last, offset);
                cb(ScrollChange {
                    target,
                    previous,
                    offset,
                });
            }
        }
    }
}
