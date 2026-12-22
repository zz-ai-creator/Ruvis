use super::*;
use std::time::Duration;

/// Scalar keyframes shared by all properties driven by a timeline.
#[derive(Clone, Debug)]
pub struct Track(Vec<(f32, f32, Curve)>);
/// Interpolation from this key to the next.
#[derive(Clone, Copy, Debug)]
pub enum Curve {
    /// An existing transition curve.
    Ease(Easing),
    /// Damped oscillator with decay and angular frequency per segment.
    Spring {
        /// Damping coefficient.
        decay: f32,
        /// Angular frequency.
        frequency: f32,
    },
}
impl Track {
    /// Require strictly increasing normalized offsets from zero to one.
    pub fn new(keys: Vec<(f32, f32, Curve)>) -> Result<Self, Error> {
        if keys.first().map(|v| v.0) != Some(0.)
            || keys.last().map(|v| v.0) != Some(1.)
            || keys.windows(2).any(|w| w[0].0 >= w[1].0)
            || keys.iter().any(|&(t, v, c)| {
                !t.is_finite()
                    || !v.is_finite()
                    || match c {
                        Curve::Ease(e) => !e.valid(),
                        Curve::Spring { decay, frequency } => {
                            !(0.01..=100.).contains(&decay) || !(0.01..=100.).contains(&frequency)
                        }
                    }
            })
        {
            return Err(Error::Invalid);
        }
        Ok(Self(keys))
    }
    /// Sample a position. Spring values may overshoot.
    pub fn sample(&self, t: f32) -> f32 {
        let i = self.0.partition_point(|k| k.0 <= t);
        if i == 0 {
            return self.0[0].1;
        }
        let (a, v, c) = self.0[i - 1];
        let Some(&(b, w, _)) = self.0.get(i) else {
            return v;
        };
        let x = (t - a) / (b - a);
        let k = match c {
            Curve::Ease(e) => e.sample(x),
            Curve::Spring { decay, frequency } => {
                let f = |x: f32| {
                    1. - (-decay * x).exp()
                        * ((frequency * x).cos() + decay / frequency * (frequency * x).sin())
                };
                f(x) / f(1.)
            }
        };
        v + (w - v) * k
    }
}

impl Scene {
    /// Animate a logical scroll destination. A positive snap interval selects the nearest stop.
    pub fn smooth_scroll(
        &mut self,
        h: Handle,
        to: [f64; 2],
        snap: [f64; 2],
        duration: Duration,
    ) -> Result<ClockId, Error> {
        if !to.iter().all(|v| v.is_finite()) || snap.iter().any(|v| !v.is_finite() || *v < 0.) {
            return Err(Error::Invalid);
        }
        let (x, mx) = self.horizontal_range(h).ok_or(Error::Invalid)?;
        let (y, my) = self.scroll_range(h).ok_or(Error::Invalid)?;
        let [tx, ty] = [0, 1].map(|i| {
            let max = [mx, my][i];
            if snap[i] == 0. || to[i] >= max {
                to[i].clamp(0., max)
            } else {
                ((to[i] / snap[i]).round() * snap[i]).clamp(0., max)
            }
        });
        let id = self.timeline(h, duration, move |s, h, t| {
            let f = 1. - (1. - f64::from(t)).powi(3);
            let _ = s.scroll_xy(h, x + (tx - x) * f, y + (ty - y) * f);
        })?;
        if let Some(old) = self.scrolls.get_mut(&h).unwrap().motion.replace(id) {
            self.stop(old);
        }
        Ok(id)
    }
    /// Begin a cubic coast with initial logical velocity in pixels per second.
    pub fn fling(
        &mut self,
        h: Handle,
        velocity: [f64; 2],
        snap: [f64; 2],
        duration: Duration,
    ) -> Result<ClockId, Error> {
        let dt = duration.as_secs_f64() / 3.;
        let x = self.horizontal_range(h).ok_or(Error::Invalid)?.0;
        let y = self.scroll_range(h).ok_or(Error::Invalid)?.0;
        self.smooth_scroll(
            h,
            [x + dt * velocity[0], y + dt * velocity[1]],
            snap,
            duration,
        )
    }
    /// Interrupt an active coast without changing its sampled position.
    pub fn stop_scroll(&mut self, h: Handle) -> bool {
        self.scrolls
            .get_mut(&h)
            .and_then(|s| s.motion.take())
            .is_some_and(|id| self.stop(id))
    }
}

/// A winning contact gesture. Deltas are incremental physical pixels and radians.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum TouchAction {
    /// Drag after passing the motion threshold.
    Pan([f64; 2]),

    /// Combined two-contact gesture.
    Transform {
        /// Current midpoint.
        center: [f64; 2],
        /// Midpoint displacement.
        pan: [f64; 2],
        /// Ratio of contact distances.
        scale: f64,
        /// Signed change of direction.
        radians: f64,
    },

    /// Long press at the original position.
    Hold([f64; 2]),

    /// Last contact lifted.
    End,

    /// Capture was lost.
    Cancel,
}
/// One arena per gesture region. Feed captured contacts in timestamp order.
pub struct TouchArena {
    points: Vec<(u64, [f64; 2])>,
    start: Duration,
    origin: [f64; 2],
    slop: f64,
    delay: Duration,
    claimed: bool,
    held: bool,
}
impl TouchArena {
    /// Movement threshold in physical pixels and long-press delay.
    pub fn new(slop: f64, delay: Duration) -> Result<Self, Error> {
        if !slop.is_finite() || slop < 0. || delay.is_zero() {
            return Err(Error::Invalid);
        }
        Ok(Self {
            points: Vec::new(),
            start: Duration::ZERO,
            origin: [0.; 2],
            slop,
            delay,
            claimed: false,
            held: false,
        })
    }
    /// A claimed sequence must not also activate a click.
    pub fn claimed(&self) -> bool {
        self.claimed
    }
    /// Long-press deadline for the host clock.
    pub fn deadline(&self) -> Option<Duration> {
        if self.points.len() == 1 && !self.claimed {
            self.start.checked_add(self.delay)
        } else {
            None
        }
    }
    /// Poll even when no contact moves.
    pub fn tick(&mut self, now: Duration) -> Option<TouchAction> {
        if now < self.deadline()? {
            return None;
        }
        self.claimed = true;
        self.held = true;
        Some(TouchAction::Hold(self.origin))
    }
    /// Two contacts preempt a pan. A hold owns its sequence until release.
    pub fn feed(&mut self, c: Contact, now: Duration) -> Option<TouchAction> {
        let p = c.position;
        if !p.iter().all(|v| v.is_finite()) {
            return None;
        }
        let index = self.points.iter().position(|v| v.0 == c.id);
        if c.phase == PointerPhase::Start {
            if index.is_some() || self.points.len() == 2 || self.held {
                return None;
            }
            if self.points.is_empty() {
                self.origin = p;
                self.start = now;
            } else {
                self.claimed = true;
            }
            self.points.push((c.id, p));
            return None;
        }
        let i = index?;
        if c.phase == PointerPhase::Cancel || c.phase == PointerPhase::End {
            self.points.remove(i);
            if c.phase == PointerPhase::Cancel {
                self.points.clear()
            }
            if self.points.is_empty() {
                self.held = false;
                return core::mem::take(&mut self.claimed).then_some(
                    if c.phase == PointerPhase::End {
                        TouchAction::End
                    } else {
                        TouchAction::Cancel
                    },
                );
            }
            return None;
        }
        let old = core::mem::replace(&mut self.points[i].1, p);
        if self.held {
            return None;
        }
        let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
        if self.points.len() == 1 {
            let d = sub(p, self.origin);
            if !self.claimed && d[0].hypot(d[1]) <= self.slop {
                return None;
            }
            return Some(TouchAction::Pan(
                if core::mem::replace(&mut self.claimed, true) {
                    sub(p, old)
                } else {
                    d
                },
            ));
        }
        let q = self.points[1 - i].1;
        let [x, y] = sub(old, q);
        let [u, v] = sub(p, q);
        let len = x.hypot(y);
        Some(TouchAction::Transform {
            center: [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5],
            pan: sub(p, old).map(|v| v * 0.5),
            scale: if len == 0. { 1. } else { u.hypot(v) / len },
            radians: (x * v - y * u).atan2(x * u + y * v),
        })
    }
}

#[cfg(feature = "text-input")]
impl Scene {
    /// Device-space grapheme advance boxes indexed by UTF-8 start, after painting.
    /// Passwords, provisional text and hidden nodes are excluded.
    pub fn accessible_text_boxes(&self, h: Handle) -> Option<Vec<(usize, Rect)>> {
        let e = self.editor(h)?;
        if e.is_password()
            || e.composing()
            || self.hidden(h)
            || self.accessibility_hidden(h)
            || !self.in_scope(h)
        {
            return None;
        }
        let n = &self.nodes[&h.1];
        let [l, t, _, _] = n.local?.edges();
        let clip = n.draw?.clip;
        let mut result = Vec::new();
        for &(offset, [x, y, w]) in &e.cells {
            let x = x + e.origin[0] + l as f32;
            let y = y + e.origin[1] + t as f32;
            if let Some(r) = Rect::new(
                x.floor() as i32,
                y.floor() as i32,
                (x + w.max(1.)).ceil() as i32,
                (y + e.painted_line_height).ceil() as i32,
            )
            .and_then(|r| composition::mapped(n.world, r))
            .and_then(|r| r.intersection(clip))
            {
                result.push((offset, r))
            }
        }
        result.sort_by_key(|r| r.0);
        Some(result)
    }
    /// Move to the closest caret stop on the adjacent visual line.
    pub fn move_visual_line(&mut self, h: Handle, down: bool, extend: bool) -> Result<bool, Error> {
        let e = self.editor(h).ok_or(Error::Invalid)?;
        if e.is_password()
            || e.composing()
            || self.hidden(h)
            || self.accessibility_hidden(h)
            || !self.in_scope(h)
        {
            return Err(Error::Invalid);
        }
        let [anchor, caret] = e.selection_offsets();
        let Some(&(_, x, y)) = e.stops.iter().find(|p| p.0 == caret) else {
            return Ok(false);
        };
        let Some(&(next, _, _)) = e
            .stops
            .iter()
            .filter(|p| if down { p.2 > y } else { p.2 < y })
            .min_by(|a, b| {
                (a.2 - y)
                    .abs()
                    .total_cmp(&(b.2 - y).abs())
                    .then_with(|| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            })
        else {
            return Ok(false);
        };
        self.set_editor_selection(h, if extend { anchor } else { next }, next)?;
        Ok(true)
    }
}
