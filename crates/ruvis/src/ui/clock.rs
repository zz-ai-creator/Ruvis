use super::*;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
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
    Once,
    Repeat,
    Animation,
}
#[derive(Default)]
pub(super) struct Clocks {
    time: Option<Instant>,
    next: u64,
    jobs: BTreeMap<ClockId, Job>,
}
impl Clocks {
    pub(super) fn retire(&mut self, h: Handle) {
        self.jobs.retain(|_, j| j.owner != h);
    }
}
impl Scene {
    /// Override the start time for newly scheduled timers and animations.
    pub fn set_clock_time(&mut self, time: Option<Instant>) {
        self.clocks.time = time;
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
        let start = self.clocks.time.unwrap_or_else(Instant::now);
        let end = start.checked_add(duration).ok_or(Error::Invalid)?;
        let due = if matches!(mode, Mode::Animation) {
            start
        } else {
            end
        };
        self.clocks.next += 1;
        let id = ClockId(self.id, self.clocks.next);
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
    /// Stop a timer or animation, including from inside its own callback.
    pub fn stop(&mut self, id: ClockId) -> bool {
        self.clocks.jobs.remove(&id).is_some()
    }
    /// First deadline or None when the host may sleep indefinitely.
    pub fn deadline(&self) -> Option<Instant> {
        self.clocks
            .jobs
            .values()
            .filter(|j| j.run.is_some())
            .map(|j| j.due)
            .min()
    }
    /// Dispatch due callbacks once each. Return the number invoked.
    pub fn tick(&mut self, now: Instant) -> usize {
        let mut due: Vec<_> = self
            .clocks
            .jobs
            .iter()
            .filter(|(_, j)| j.due <= now && j.run.is_some())
            .map(|(&id, j)| (j.due, id))
            .collect();
        due.sort_unstable();
        let mut count = 0;
        for (_, id) in due {
            let Some(j) = self.clocks.jobs.get_mut(&id) else {
                continue;
            };
            let owner = j.owner;
            let mut run = j.run.take().unwrap();
            let end = j.start + j.duration;
            let progress = if now >= end {
                1.
            } else {
                now.saturating_duration_since(j.start).as_secs_f32() / j.duration.as_secs_f32()
            };
            let next = match j.mode {
                Mode::Once => None,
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
