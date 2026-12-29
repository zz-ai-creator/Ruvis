use super::*;
#[cfg(target_arch = "wasm32")]
pub(super) use std::time::Duration as Instant;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use std::time::Instant;
use std::{collections::BTreeMap, time::Duration};
#[cfg(target_arch = "wasm32")]
pub(super) fn now() -> Instant {
    Instant::ZERO
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn now() -> Instant {
    Instant::now()
}
pub(super) fn since(now: Instant, start: Instant) -> Duration {
    #[cfg(target_arch = "wasm32")]
    return now.saturating_sub(start);
    #[cfg(not(target_arch = "wasm32"))]
    return now.saturating_duration_since(start);
}
/// Scene-scoped identity of a scheduled callback.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct ClockId(u64, u64);
type Tick = Box<dyn FnMut(&mut Scene, Handle, f32)>;
struct Job {
    owner: Handle,
    start: Instant,
    due: Instant,
    duration: Duration,
    mode: Mode,
    run: Option<Tick>,
}
#[derive(Clone, Copy)]
enum Mode {
    Timeline {
        position: Duration,
        reverse: bool,
        paused: bool,
    },
    Once,
    Repeat,
    Animation,
    Loop(Option<Instant>),
}
#[derive(Default)]
pub(super) struct Clocks {
    pub(super) time: Option<Instant>,
    next: u64,
    jobs: BTreeMap<ClockId, Job>,
}
impl Clocks {
    pub(super) fn allocate(&mut self, id: u64) -> ClockId {
        self.next += 1;
        ClockId(id, self.next)
    }
    pub(super) fn retire(&mut self, h: Handle) {
        self.jobs.retain(|_, j| j.owner != h);
    }
}
impl Scene {
    /// On WebAssembly, supply monotonic time since the host started as a Duration.
    /// Override the start time for newly scheduled timers and animations.
    pub fn set_clock_time(&mut self, time: Option<Instant>) {
        self.clocks.time = time;
    }
    /// Read the explicit clock override without sampling the live clock.
    /// Returns None in live mode. Save this value before pinning a batch
    /// of animations to one instant and restore it after the batch.
    pub fn clock_time(&self) -> Option<Instant> {
        self.clocks.time
    }
    pub(super) fn clock_now(&self) -> Instant {
        self.clocks.time.unwrap_or_else(now)
    }
    fn schedule(
        &mut self,
        owner: Handle,
        duration: Duration,
        mode: Mode,
        run: Tick,
    ) -> Result<ClockId, Error> {
        self.check(owner)?;
        if duration.is_zero() {
            return Err(Error::Invalid);
        }
        let start = self.clocks.time.unwrap_or_else(now);
        let end = start.checked_add(duration).ok_or(Error::Invalid)?;
        let due = if matches!(
            mode,
            Mode::Animation | Mode::Timeline { .. } | Mode::Loop(_)
        ) {
            start
        } else {
            end
        };
        let id = self.clocks.allocate(self.id);
        self.clocks.jobs.insert(
            id,
            Job {
                owner,
                start,
                due,
                duration,
                mode,
                run: Some(run),
            },
        );
        Ok(id)
    }
    /// Schedule a UI-thread callback. Repeating timers skip missed intervals.
    pub fn timer(
        &mut self,
        owner: Handle,
        delay: Duration,
        repeat: bool,
        mut f: impl FnMut(&mut Scene, Handle) + 'static,
    ) -> Result<ClockId, Error> {
        self.schedule(
            owner,
            delay,
            if repeat { Mode::Repeat } else { Mode::Once },
            Box::new(move |s, h, _| f(s, h)),
        )
    }
    /// Animate using elapsed time and normalized progress. The final sample is 1.
    pub fn animate(
        &mut self,
        owner: Handle,
        duration: Duration,
        f: impl FnMut(&mut Scene, Handle, f32) + 'static,
    ) -> Result<ClockId, Error> {
        self.schedule(owner, duration, Mode::Animation, Box::new(f))
    }
    /// Set horizontal translation in fractions of the current border-box width.
    pub fn set_translate_x_fraction(&mut self, h: Handle, value: f32) -> Result<(), Error> {
        self.check(h)?;
        if !value.is_finite() {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].translate_fraction != value {
            self.invalidate_overflow(h);
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().translate_fraction = value;
        }
        Ok(())
    }
    /// Cycle between two horizontal offsets relative to the node's own width.
    pub fn loop_translate_x(
        &mut self,
        h: Handle,
        from: f32,
        to: f32,
        duration: Duration,
        ease: Easing,
    ) -> Result<ClockId, Error> {
        if !from.is_finite() || !to.is_finite() || !ease.valid() {
            return Err(Error::Invalid);
        }
        let id = self.schedule(
            h,
            duration,
            Mode::Loop(None),
            Box::new(move |s, h, t| {
                let u = ease.sample(t);
                let _ = s.set_translate_x_fraction(h, from * (1. - u) + to * u);
            }),
        )?;
        if let Some(old) = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .tracks
            .get_or_insert_with(Default::default)[5]
            .replace(id)
        {
            self.stop(old);
        }
        self.set_translate_x_fraction(h, from)?;
        Ok(id)
    }
    /// Repeat opacity keyframes at 0%, 50% and 100%, easing each interval.
    pub fn loop_opacity(
        &mut self,
        h: Handle,
        values: [f32; 3],
        duration: Duration,
        ease: Easing,
    ) -> Result<ClockId, Error> {
        if !values.iter().all(|v| (0. ..=1.).contains(v)) || !ease.valid() {
            return Err(Error::Invalid);
        }
        let id = self.schedule(
            h,
            duration,
            Mode::Loop(None),
            Box::new(move |s, h, t| {
                let i = usize::from(t >= 0.5);
                let u = ease.sample(2. * t - i as f32);
                let _ = s.set_opacity(h, (values[i] * (1. - u) + values[i + 1] * u).clamp(0., 1.));
            }),
        )?;
        if let Some(old) = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .tracks
            .get_or_insert_with(Default::default)[0]
            .replace(id)
        {
            self.stop(old);
        }
        self.set_opacity(h, values[0])?;
        Ok(id)
    }
    /// Start a seek-free timeline. One callback can update multiple properties atomically.
    pub fn timeline(
        &mut self,
        h: Handle,
        duration: Duration,
        run: impl FnMut(&mut Scene, Handle, f32) + 'static,
    ) -> Result<ClockId, Error> {
        self.schedule(
            h,
            duration,
            Mode::Timeline {
                position: Duration::ZERO,
                reverse: false,
                paused: false,
            },
            Box::new(run),
        )
    }
    /// Pause or resume at the last delivered sample. Paused tracks have no deadline.
    pub fn pause_timeline(&mut self, id: ClockId, paused: bool) -> Result<(), Error> {
        let now = self.clock_now();
        let j = self.clocks.jobs.get_mut(&id).ok_or(Error::Invalid)?;
        let Mode::Timeline { paused: state, .. } = &mut j.mode else {
            return Err(Error::Invalid);
        };
        if *state != paused {
            *state = paused;
            j.start = now;
            j.due = now;
        }
        Ok(())
    }
    /// Reverse a live timeline from its most recent sample.
    pub fn reverse_timeline(&mut self, id: ClockId) -> Result<(), Error> {
        let now = self.clock_now();
        let j = self.clocks.jobs.get_mut(&id).ok_or(Error::Invalid)?;
        let Mode::Timeline { reverse, .. } = &mut j.mode else {
            return Err(Error::Invalid);
        };
        *reverse = !*reverse;
        j.start = now;
        j.due = now;
        Ok(())
    }
    /// Stop a timer or animation, including from inside its own callback.
    pub fn stop(&mut self, id: ClockId) -> bool {
        self.clocks.jobs.remove(&id).is_some() || self.cancel_motion(id, MotionCancel::Freeze)
    }
    /// First deadline or None when the host may sleep indefinitely.
    pub fn deadline(&self) -> Option<Instant> {
        self.clocks
            .jobs
            .values()
            .filter(|j| j.run.is_some() && !matches!(j.mode, Mode::Timeline { paused: true, .. }))
            .map(|j| j.due)
            .chain(self.motions.deadline())
            .chain(self.edge_deadline())
            .chain(self.gesture_deadline())
            .chain(self.scroll_end_deadline())
            .min()
    }
    #[cfg(feature = "window")]
    pub(crate) fn timer_deadline(&self) -> Option<Instant> {
        self.clocks
            .jobs
            .values()
            .filter(|j| j.run.is_some() && matches!(j.mode, Mode::Once | Mode::Repeat))
            .map(|j| j.due)
            .min()
    }
    /// Dispatch due callbacks and sample motion groups. Return the combined count.
    pub fn tick(&mut self, now: Instant) -> usize {
        self.tick_jobs(now, true)
    }
    #[cfg(feature = "window")]
    pub(crate) fn tick_timers(&mut self, now: Instant) {
        self.tick_jobs(now, false);
    }
    fn tick_jobs(&mut self, now: Instant, visual: bool) -> usize {
        let mut due: Vec<_> = self
            .clocks
            .jobs
            .iter()
            .filter(|(_, j)| {
                (visual || matches!(j.mode, Mode::Once | Mode::Repeat))
                    && (j.due <= now
                        || (matches!(j.mode, Mode::Loop(last) if last != Some(now))
                            && self.clocks.time.is_some()
                            && now >= j.start))
                    && !matches!(j.mode, Mode::Timeline { paused: true, .. })
                    && j.run.is_some()
            })
            .map(|(&id, j)| (j.due, id))
            .collect();
        due.sort_unstable();
        if self.clocks.time.is_some() {
            self.clocks.time = Some(now)
        }
        let mut count = if visual {
            self.tick_scroll_end(now)
                + self.tick_motion(now)
                + usize::from(self.tick_edge(now))
                + self.tick_gestures(now)
        } else {
            0
        };
        for (_, id) in due {
            let Some(j) = self.clocks.jobs.get_mut(&id) else {
                continue;
            };
            if matches!(j.mode, Mode::Timeline { paused: true, .. }) {
                continue;
            }
            let owner = j.owner;
            let mut run = j.run.take().unwrap();
            let end = j.start.checked_add(j.duration).unwrap_or(now);
            let progress = if let Mode::Timeline {
                position, reverse, ..
            } = &mut j.mode
            {
                let dt = since(now, j.start);
                *position = if *reverse {
                    position.saturating_sub(dt)
                } else {
                    position.saturating_add(dt).min(j.duration)
                };
                j.start = now;
                position.as_secs_f32() / j.duration.as_secs_f32()
            } else if matches!(j.mode, Mode::Loop(_)) {
                j.mode = Mode::Loop(Some(now));
                let period = j.duration.as_nanos();
                ((since(now, j.start).as_nanos() % period) as f64 / period as f64) as f32
            } else if now >= end {
                1.
            } else {
                since(now, j.start).as_secs_f32() / j.duration.as_secs_f32()
            };
            let next = match j.mode {
                Mode::Timeline {
                    position, reverse, ..
                } => {
                    let remaining = if reverse {
                        position
                    } else {
                        j.duration - position
                    };
                    if remaining.is_zero() {
                        None
                    } else {
                        now.checked_add(Duration::from_millis(16).min(remaining))
                    }
                }
                Mode::Once => None,
                Mode::Loop(_) => now.checked_add(Duration::from_millis(16).min(j.duration)),
                Mode::Repeat => now.checked_add(j.duration),
                Mode::Animation if now < end => {
                    Some(now + Duration::from_millis(16).min(end - now))
                }
                Mode::Animation => None,
            };
            if let Some(t) = next {
                j.due = t;
            } else {
                self.stop(id);
            }
            run(self, owner, progress);
            count += 1;
            if let Some(j) = self.clocks.jobs.get_mut(&id) {
                j.run = Some(run);
            }
        }
        count
    }
}
