//! Opt-in control painting. Application state stays with the control owner.
use super::*;
use std::time::Duration;

/// Native indicator pixels independent of a control's accessible role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeIndicator {
    /// A mixed mark takes precedence over the checked mark.
    Checkbox {
        /// Show a check mark when not mixed.
        checked: bool,
        /// Display the indeterminate mark.
        mixed: bool,
    },
    /// A circular option indicator.
    Radio {
        /// Draw the selected dot.
        checked: bool,
    },
}

impl NativeIndicator {
    pub(super) fn paint_role(self) -> Role {
        match self {
            Self::Checkbox { mixed: true, .. } => Role::CheckboxMixed,
            Self::Checkbox { checked, .. } => Role::Checkbox(checked),
            Self::Radio { checked } => Role::Radio(checked),
        }
    }
}

pub(super) struct Progress {
    pub value: Option<f64>,
    pub max: f64,
    clock: Option<ClockId>,
    phase: u32,
}

impl Role {
    pub(super) fn has_native_paint(&self) -> bool {
        matches!(
            self,
            Self::Checkbox(_) | Self::CheckboxMixed | Self::Radio(_) | Self::ProgressBar
        )
    }
}
impl Scene {
    /// Use the system button's centerline radius and layered disabled paint when the host
    /// is using user-agent colors. Turn it off for author-specified paint.
    pub fn set_button_theme(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.themed_button != enabled {
            n.themed_button = enabled;
            n.clear_layer();
            self.invalidate_control(Some(h));
        }
        Ok(())
    }

    /// Set an explicit indicator on a registered empty or panel control, even
    /// while hidden. This changes only painting. The caller owns the check state.
    /// Passing None disables native painting without changing semantics.
    pub fn set_native_indicator(
        &mut self,
        h: Handle,
        indicator: Option<NativeIndicator>,
    ) -> Result<(), Error> {
        self.configure_native(h, indicator.is_some(), indicator)
    }

    /// Use the registered role for native painting, replacing any explicit indicator.
    pub fn set_native_appearance(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.configure_native(h, enabled, None)
    }

    fn configure_native(
        &mut self,
        h: Handle,
        enabled: bool,
        indicator: Option<NativeIndicator>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if enabled
            && (!self
                .input
                .controls
                .get(&h)
                .is_some_and(|(_, r)| indicator.is_some() || r.has_native_paint())
                || !matches!(self.nodes[&h.1].visual, Visual::Empty | Visual::Panel(..)))
        {
            return Err(Error::Invalid);
        }
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.native != enabled || node.native_indicator != indicator {
            node.native_indicator = indicator;
            node.clear_layer();
            node.native = enabled;
            self.dirty.invalidate();
            if enabled {
                self.input.native_controls.insert(h);
            } else {
                self.input.native_controls.remove(&h);
            }
            self.invalidate_control(Some(h));
            self.sync_native_hover();
            self.sync_progress_clock(h)?;
        }
        Ok(())
    }
    /// Set a progress range. Missing values request an indeterminate indicator.
    pub fn set_progress(&mut self, h: Handle, value: Option<f64>, max: f64) -> Result<(), Error> {
        self.check(h)?;
        if !max.is_finite()
            || max <= 0.
            || value.is_some_and(|v| !v.is_finite())
            || !matches!(self.input.controls.get(&h), Some((_, Role::ProgressBar)))
        {
            return Err(Error::Invalid);
        }
        let value = value.map(|v| v.clamp(0., max));
        if self.progress(h) == Some((value, max)) {
            return Ok(());
        }
        let node = self.nodes.get_mut(&h.1).unwrap();
        let p = node.progress.get_or_insert_with(|| {
            Box::new(Progress {
                value,
                max,
                clock: None,
                phase: 0,
            })
        });
        p.max = max;
        p.value = value;
        self.record(Event::Semantics(h));
        self.invalidate_control(Some(h));
        self.sync_progress_clock(h)
    }
    /// Numeric progress and maximum, with no numeric value in indeterminate mode.
    pub fn progress(&self, h: Handle) -> Option<(Option<f64>, f64)> {
        self.check(h).ok()?;
        self.nodes[&h.1].progress.as_ref().map(|p| (p.value, p.max))
    }
    pub(super) fn sync_progress_clock(&mut self, h: Handle) -> Result<(), Error> {
        let n = &self.nodes[&h.1];
        let Some(p) = n.progress.as_ref() else {
            return Ok(());
        };
        if !n.native || n.native_indicator.is_some() || p.value.is_some() {
            if let Some(id) = p.clock {
                self.stop(id);
                self.nodes
                    .get_mut(&h.1)
                    .unwrap()
                    .progress
                    .as_mut()
                    .unwrap()
                    .clock = None;
            }
        } else if p.clock.is_none() {
            let id = self.timer(h, Duration::from_millis(16), true, |s, h| {
                if let Some(p) = s.nodes.get_mut(&h.1).and_then(|n| n.progress.as_mut()) {
                    p.phase = (p.phase + 1) % 120;
                    s.invalidate_control(Some(h));
                }
            })?;
            self.nodes
                .get_mut(&h.1)
                .unwrap()
                .progress
                .as_mut()
                .unwrap()
                .clock = Some(id);
        }
        Ok(())
    }
}

pub(super) fn draw_skia(
    c: &skia_safe::Canvas,
    (bounds, edges): (skia_safe::Rect, [f32; 4]),
    role: &Role,
    state: ControlState,
    p: Option<&Progress>,
    scale: f32,
    dark: bool,
) {
    use super::skia_cpu::indicator;
    use skia_safe as gs;
    let (w, h) = (bounds.width(), bounds.height());
    let paint = |rgb: u32| {
        let mut p = gs::Paint::default();
        p.set_anti_alias(true)
            .set_color(gs::Color::from(0xff000000 | rgb));
        p
    };
    const NORMAL_EDGE: u32 = 0x767676;
    let (paper, edge, accent) = if state.disabled {
        if dark {
            (0x363636, 0x626262, 0x626262)
        } else {
            (0xf8f8f8, 0xd1d1d1, 0xd1d1d1)
        }
    } else if dark {
        (0x3b3b3b, 0x858585, 0x99c8ff)
    } else if state.pressed {
        (0xffffff, 0x303030, 0x3793ff)
    } else if state.hover {
        (0xffffff, 0x4f4f4f, 0x005cc8)
    } else {
        (0xffffff, NORMAL_EDGE, 0x0075ff)
    };
    if *role == Role::ProgressBar {
        let bar = h * 0.5;
        let track = if dark { 0x484848 } else { 0xefefef };
        let border = if dark { 0x858585 } else { 0x767676 };
        let (x, len) = match p {
            Some(Progress {
                value: Some(value),
                max,
                ..
            }) => (
                0.,
                (((w / scale) as f64 * (value / max)).floor() as f32 * scale).min(w),
            ),
            Some(p) => ((1. - (p.phase as f32 / 60. - 1.).abs()) * w * 0.8, w * 0.2),
            None => (0., 0.),
        };

        let radius = bar.min(w) * 0.5;
        let outer = gs::Rect::from_xywh(0., (h - bar) * 0.5, w, bar);
        let stroke = scale.min(radius);
        let loaded = gs::Rect::from_xywh(x, 0., len, h);
        if indicator::face(
            c,
            outer,
            radius,
            stroke,
            Some((loaded, 0.)),
            [border, track, accent],
        ) {
            return;
        }
        c.draw_round_rect(outer, radius, radius, &paint(border));
        let inner = outer.with_inset((stroke, stroke));
        if !inner.is_empty() {
            let saved = c.save();
            c.clip_rrect(
                gs::RRect::new_rect_xy(inner, radius - stroke, radius - stroke),
                None,
                true,
            );
            c.draw_rect(inner, &paint(track));
            c.draw_rect(loaded, &paint(accent));
            c.restore_to_count(saved);
        }
        return;
    }
    let origin = [bounds.left, bounds.top];
    let [l, t, r, b] = edges;
    let side = (r - l).min(b - t);
    if side <= 0. {
        return;
    }
    let unit = side / 13.;
    let (x, y) = (
        l - origin[0] + (r - l - side) * 0.5,
        t - origin[1] + (b - t - side) * 0.5,
    );
    let radio = matches!(role, Role::Radio(_));
    let checked = matches!(
        role,
        Role::Radio(true) | Role::Checkbox(true) | Role::CheckboxMixed
    );
    let filled = checked && !radio;
    let stroke = scale.min(side * 0.5);
    let radius = if radio {
        side * 0.5
    } else {
        (2. * scale + if filled { 0. } else { stroke * 0.5 }).min(side * 0.5)
    };
    let border: u32 = if checked { accent } else { edge };

    let bounds = gs::Rect::from_xywh(x, y, side, side);
    if !filled {
        let dot =
            (radio && checked).then(|| (bounds.with_inset((side * 0.2, side * 0.2)), side * 0.3));
        if indicator::face(c, bounds, radius, stroke, dot, [border, paper, accent]) {
            return;
        }
        c.draw_round_rect(bounds, radius, radius, &paint(border));
        c.draw_round_rect(
            bounds.with_inset((stroke, stroke)),
            (radius - stroke).max(0.),
            (radius - stroke).max(0.),
            &paint(paper),
        );
        if radio && checked {
            c.draw_circle((x + side * 0.5, y + side * 0.5), side * 0.3, &paint(accent));
        }
        return;
    }
    let mark = if state.disabled {
        0xededed
    } else if dark {
        0x202020
    } else {
        0xffffff
    };
    let bar = (*role == Role::CheckboxMixed).then(|| {
        (
            gs::Rect::from_xywh(x + 2.5 * unit, y + 5.5 * unit, 8. * unit, 2. * unit),
            unit,
        )
    });
    if !indicator::face(c, bounds, radius, 0., bar, [border, border, mark]) {
        c.draw_round_rect(bounds, radius, radius, &paint(border));
        if let Some((rect, radius)) = bar {
            c.draw_round_rect(rect, radius, radius, &paint(mark));
        }
    }
    if bar.is_none() {
        let points = [
            (x + side * 0.2, y + side * 0.5),
            (x + side * 0.4, y + side * 0.7),
            (x + side * 0.8, y + side * 0.2),
        ];
        let mut p = paint(mark);
        let width = side * 0.16;
        if !indicator::bend(c, points, width, p.color()) {
            let mut path = gs::PathBuilder::new();
            path.move_to(points[0])
                .line_to(points[1])
                .line_to(points[2]);
            p.set_style(gs::PaintStyle::Stroke).set_stroke_width(width);
            c.draw_path(&path.detach(), &p);
        }
    }
}
impl Scene {
    /// Draw a trailing disclosure chevron inside the border. Pass None to remove it.
    pub fn set_select_indicator(&mut self, h: Handle, ink: Option<Ink>) -> Result<(), Error> {
        self.check(h)?;
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.indicator != ink {
            node.indicator = ink;
            self.invalidate_control(Some(h));
        }
        Ok(())
    }

    pub(super) fn indicator_geometry(&self, h: Handle) -> Option<(Ink, i32, i32, u32)> {
        let n = self.nodes.get(&h.1)?;
        let ink = n.indicator?;
        let [l, t, r, b] = n.local?.edges();
        let border = self.layout.layout(h.1).ok()?.border;
        let side = (12. * self.scale)
            .round()
            .max(1.)
            .min((r - l).min(b - t) as f32) as u32;
        let right = r - ((border.right + 2.) * self.scale).round() as i32;
        Some((
            ink,
            right - side as i32,
            t + (b - t - side as i32) / 2,
            side,
        ))
    }
}
