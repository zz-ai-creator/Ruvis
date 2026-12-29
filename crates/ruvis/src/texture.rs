//! Versioned, allocation-free consumer for registered texture slots.
//!
//! One consumer belongs to one source generation on its rendering thread.
//! Call [Consumer::close] before discarding it, including on device loss.
//! Producer registration and scheduling belong to the caller.

/// Consumer contract version.
pub const VERSION: u32 = 1;
/// Maximum outstanding leases for a source.
pub const SLOT_COUNT: usize = 3;

/// Identity of one handoff. A frame identifier alone grants no access to a resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Registration epoch.
    pub generation: u64,
    /// Registered slot index, starting at zero.
    pub slot: u8,
    /// Producer order across all slots.
    pub sequence: u64,
}
/// Result of a nonblocking attempt at consumer ownership.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acquire {
    /// The consumer now owns the slot.
    Ready,
    /// Producer handoff is incomplete.
    Pending,
    /// Abandoned or invalid resource.
    Failed,
}
/// Rendering thread operations for one generation. Methods must not panic.
pub trait SyncBackend {
    /// Try to acquire consumer ownership without waiting.
    fn try_acquire(&mut self, f: Frame) -> Acquire;
    /// Copy to private storage and submit the ordered commands before returning success.
    fn copy_and_flush(&mut self, f: Frame) -> bool;
    /// Return ownership to the producer even after a failed copy.
    fn release(&mut self, f: Frame) -> bool;
}
/// Terminal outcome. Reuse still requires a successful producer acquire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Private copy submitted and shared slot released. Does not imply display.
    Copied,
    /// Released without copying.
    Superseded,
    /// Never reuse this slot in this generation.
    Retired,
}
/// Rejected handoff. The caller retains responsibility for cleanup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// The consumer was closed.
    Closed,
    /// Generation mismatch.
    Stale,
    /// Slot outside the protocol range.
    InvalidSlot,
    /// Another lease is still active on this slot.
    Busy,
    /// The slot is unsafe to reuse.
    Retired,
    /// Duplicate or out-of-order submission.
    Sequence,
}
/// Accounting for accepted work in this generation.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// All successful handoffs.
    pub accepted: u64,
    /// Completed private copies.
    pub copied: u64,
    /// Successfully recycled without copying.
    pub superseded: u64,
    /// Permanently invalidated leases.
    pub retired: u64,
    /// Leases retired after exhausting the attempt limit.
    pub timed_out: u64,
}
#[derive(Default)]
struct Slot {
    last: Option<u64>,
    retired: bool,
    lease: Option<Lease>,
}
struct Lease {
    frame: Frame,
    copy: bool,
    attempts: u32,
}
/// Bounded consumer. Never poll in a tight loop. Schedule another frame on pending.
#[must_use]
pub struct Consumer {
    generation: u64,
    max_attempts: u32,
    closed: bool,
    latest: Option<u64>,
    slots: [Slot; SLOT_COUNT],
    stats: Stats,
}
impl Consumer {
    /// Start an empty generation. The limit includes the first attempt and is at least one.
    pub fn new(generation: u64, max_attempts: u32) -> Self {
        Self {
            generation,
            max_attempts: max_attempts.max(1),
            closed: false,
            latest: None,
            slots: Default::default(),
            stats: Stats::default(),
        }
    }
    /// Snapshot of lease counters.
    pub fn stats(&self) -> Stats {
        self.stats
    }
    /// Accept a registered lease. Use false for recycling displaced frames, which
    /// may arrive after the newer copy request. A newer request demotes older work.
    pub fn accept(&mut self, frame: Frame, copy: bool) -> Result<(), Reject> {
        if self.closed {
            return Err(Reject::Closed);
        }
        if frame.generation != self.generation {
            return Err(Reject::Stale);
        }
        let index = usize::from(frame.slot);
        let slot = self.slots.get(index).ok_or(Reject::InvalidSlot)?;
        if slot.retired {
            return Err(Reject::Retired);
        }
        if slot.lease.is_some() {
            return Err(Reject::Busy);
        }
        if slot.last.is_some_and(|s| s >= frame.sequence)
            || self.slots.iter().any(|s| s.last == Some(frame.sequence))
            || (copy && self.latest.is_some_and(|s| s >= frame.sequence))
        {
            return Err(Reject::Sequence);
        }
        // A newer hidden frame also invalidates an earlier pending copy.
        // Late recycling of older frames must not demote newer work.
        if self.latest.is_none_or(|s| frame.sequence > s) {
            self.latest = Some(frame.sequence);
            for l in self.slots.iter_mut().filter_map(|s| s.lease.as_mut()) {
                l.copy = false;
            }
        }
        self.slots[index].last = Some(frame.sequence);
        self.slots[index].lease = Some(Lease {
            frame,
            copy,
            attempts: 0,
        });
        self.stats.accepted += 1;
        Ok(())
    }
    /// Demote all pending work when the source becomes hidden.
    pub fn supersede_all(&mut self) {
        for l in self.slots.iter_mut().filter_map(|s| s.lease.as_mut()) {
            l.copy = false;
        }
    }
    /// Convert a pending frame to recycling only, preserving its retry budget.
    pub fn supersede(&mut self, frame: Frame) -> bool {
        if let Some(l) = self
            .slots
            .get_mut(usize::from(frame.slot))
            .and_then(|s| s.lease.as_mut())
            && l.frame == frame
        {
            l.copy = false;
            true
        } else {
            false
        }
    }
    /// Attempt each busy slot once. Return true if a later poll is required.
    /// Finish callbacks must not panic.
    pub fn poll(
        &mut self,
        backend: &mut impl SyncBackend,
        mut finish: impl FnMut(Frame, Outcome),
    ) -> bool {
        let mut pending = false;
        for slot in &mut self.slots {
            let Some(lease) = slot.lease.as_mut() else {
                continue;
            };
            let f = lease.frame;
            lease.attempts += 1;
            let outcome = match backend.try_acquire(f) {
                Acquire::Pending if lease.attempts < self.max_attempts => {
                    pending = true;
                    continue;
                }
                Acquire::Pending => {
                    self.stats.timed_out += 1;
                    Outcome::Retired
                }
                Acquire::Failed => Outcome::Retired,
                Acquire::Ready => {
                    let ok = !lease.copy || backend.copy_and_flush(f);
                    if !backend.release(f) || !ok {
                        Outcome::Retired
                    } else if lease.copy {
                        Outcome::Copied
                    } else {
                        Outcome::Superseded
                    }
                }
            };
            slot.lease = None;
            match outcome {
                Outcome::Retired => {
                    slot.retired = true;
                    self.stats.retired += 1;
                }
                Outcome::Copied => self.stats.copied += 1,
                Outcome::Superseded => self.stats.superseded += 1,
            }
            finish(f, outcome);
        }
        pending
    }
    /// Stop accepting and retire outstanding leases without touching invalid resources.
    /// For graceful reuse, supersede and drain before closing. Idempotent.
    pub fn close(&mut self, mut finish: impl FnMut(Frame, Outcome)) {
        self.closed = true;
        for slot in &mut self.slots {
            if let Some(l) = slot.lease.take() {
                slot.retired = true;
                self.stats.retired += 1;
                finish(l.frame, Outcome::Retired);
            }
        }
    }
}
