//! Opt-in control painting. Application state stays with the control owner.
use super::*;
use resvg::tiny_skia as sk;
use std::time::Duration;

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
    /// Use the system-style indicator on an empty or panel control.
    pub fn set_native_appearance(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled
            && (!self.semantics(h).is_some_and(|(_, r)| r.has_native_paint())
                || !matches!(self.nodes[&h.1].visual, Visual::Empty | Visual::Panel(..)))
        {
            return Err(Error::Invalid);
        }
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.native != enabled {
            node.clear_layer();
            node.native = enabled;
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
            || !matches!(self.semantics(h), Some((_, Role::ProgressBar)))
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
        if !n.native || p.value.is_some() {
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

fn color(rgb: u32) -> sk::Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    sk::Color::from_rgba8(r, g, b, 255)
}
fn panel(map: &mut Pixmap, rect: [f32; 4], radius: f32, rgb: u32) {
    let [x, y, w, h] = rect;
    if w <= 0. || h <= 0. {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5);
    let k = r * 0.5522848;
    let mut path = sk::PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    path.close();
    let mut paint = sk::Paint::default();
    paint.set_color(color(rgb));
    if let Some(path) = path.finish() {
        map.fill_path(
            &path,
            &paint,
            sk::FillRule::Winding,
            sk::Transform::identity(),
            None,
        );
    }
}
pub(super) fn draw(
    map: &mut Pixmap,
    role: &Role,
    state: ControlState,
    p: Option<&Progress>,
    scale: f32,
    dark: bool,
) {
    let (w, h) = (map.width() as f32, map.height() as f32);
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
        (0xffffff, 0x767676, 0x0075ff)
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
        // The fill ends on a straight edge. Both regions share the same rounded track.
        let radius = (bar * 0.5).min(w * 0.5);
        for row in 0..map.height() {
            for col in 0..map.width() {
                let px = col as f32 + 0.5;
                let py = row as f32 + 0.5;
                let dx = ((px - w * 0.5).abs() - (w * 0.5 - radius).max(0.)).max(0.);
                let dy = ((py - h * 0.5).abs() - (bar * 0.5 - radius)).max(0.);
                let distance = dx.hypot(dy) - radius;
                let coverage = (0.5 - distance).clamp(0., 1.);
                if coverage == 0. {
                    continue;
                }
                // Composite the track, the clipped value and finally the translucent
                // outline. The determinate track clip also applies to its outline.
                let determinate = p.is_some_and(|v| v.value.is_some());
                let clip = if determinate { coverage } else { 1. };
                let value = if determinate {
                    if px < len { clip } else { 0. }
                } else {
                    let r = radius.min(len * 0.5);
                    let u = ((px - x - len * 0.5).abs() - (len * 0.5 - r)).max(0.);
                    let v = ((py - h * 0.5).abs() - (bar * 0.5 - r)).max(0.);
                    (r + 0.5 - u.hypot(v)).clamp(0., 1.)
                };
                let stroke =
                    (coverage - (0.5 - distance - scale).clamp(0., 1.)) * clip * (128. / 255.);
                let a = (stroke + (1. - stroke) * (value + (1. - value) * coverage)) * 255.;
                let alpha = a.round() as u8;
                let mix = |shift: u32| {
                    let base = ((track >> shift) & 255) as f32 * coverage;
                    let filled = base * (1. - value) + ((accent >> shift) & 255) as f32 * value;
                    let src = (((border >> shift) & 255) as f32 * stroke).round();
                    let dst = (filled * (1. - stroke)).round();
                    ((src + dst) as u8).min(alpha)
                };
                let i = (row * map.width() + col) as usize;
                map.pixels_mut()[i] =
                    sk::PremultipliedColorU8::from_rgba(mix(16), mix(8), mix(0), alpha).unwrap();
            }
        }
        return;
    }
    let side = w.min(h);
    let unit = side / 13.;
    let (x, y) = ((w - side) * 0.5, (h - side) * 0.5);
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
    let border = if checked { accent } else { edge };
    let width = map.width();
    for (index, pixel) in map.pixels_mut().iter_mut().enumerate() {
        let dx = (index as u32 % width) as f32 + 0.5 - w * 0.5;
        let dy = (index as u32 / width) as f32 + 0.5 - h * 0.5;
        let corner = side * 0.5 - radius;
        let distance = (dx.abs() - corner)
            .max(0.)
            .hypot((dy.abs() - corner).max(0.))
            - radius;
        let outer = (0.5 - distance).clamp(0., 1.);
        if outer == 0. {
            continue;
        }
        let inside = if filled {
            0.
        } else {
            (0.5 - distance - stroke).clamp(0., 1.)
        };
        let dot = if radio && checked {
            (side * 0.3 + 0.5 - dx.hypot(dy)).clamp(0., 1.)
        } else {
            0.
        };
        let background = inside * (1. - dot);
        let channel = |shift: u32| {
            let bg = ((paper >> shift) & 255) as f32;
            let fg = ((border >> shift) & 255) as f32;
            ((bg * background + fg * (outer - background)) / outer).round() as u8
        };
        *pixel = sk::ColorU8::from_rgba(
            channel(16),
            channel(8),
            channel(0),
            (outer * 255.).round() as u8,
        )
        .premultiply();
    }
    if !filled {
        return;
    }
    let mark = if state.disabled {
        0xededed
    } else if dark {
        0x202020
    } else {
        0xffffff
    };
    if matches!(role, Role::CheckboxMixed) {
        panel(
            map,
            [x + 2.5 * unit, y + 5.5 * unit, 8. * unit, 2. * unit],
            unit,
            mark,
        );
    } else {
        let mut path = sk::PathBuilder::new();
        path.move_to(0.2, 0.5);
        path.line_to(0.4, 0.7);
        path.line_to(0.8, 0.2);
        let stroke = sk::Stroke {
            width: 0.16,
            ..Default::default()
        };
        let mut paint = sk::Paint::default();
        paint.set_color(color(mark));
        map.stroke_path(
            &path.finish().unwrap(),
            &paint,
            &stroke,
            sk::Transform::from_row(side, 0., 0., side, x, y),
            None,
        );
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
    pub(super) fn paint_indicator(&mut self, h: Handle, area: Rect) {
        let Some((ink, x, y, side)) = self.indicator_geometry(h) else {
            return;
        };
        let Some(clip) = self.nodes[&h.1]
            .draw
            .and_then(|d| d.clip.intersection(area))
        else {
            return;
        };
        let Some(mask) = chevron(side, 0xffffff, 255) else {
            return;
        };
        let [l, t, r, b] = clip.edges();
        let transformed = self.nodes[&h.1].transformed;
        let [l, t, r, b] = if transformed {
            [l, t, r, b]
        } else {
            [
                l.max(x),
                t.max(y),
                r.min(x + side as i32),
                b.min(y + side as i32),
            ]
        };
        for j in t..b {
            for i in l..r {
                let p = self.unmap_pixel(h, i, j);
                let (dx, dy) = (p.x.floor() as i32 - x, p.y.floor() as i32 - y);
                if dx >= 0 && dy >= 0 && dx < side as i32 && dy < side as i32 {
                    let a = mask.pixels()[(dy as u32 * side + dx as u32) as usize].alpha();
                    paint::blend(
                        &mut self.pixels[j as usize * self.width as usize + i as usize],
                        ink,
                        self.accent,
                        a as f32 / 255.,
                    );
                }
            }
        }
    }
}
pub(super) fn chevron(side: u32, rgb: u32, alpha: u8) -> Option<Pixmap> {
    if side > 4096 {
        return None;
    }
    // Resolve the small diagonal vector mark over a finer square sample grid.
    let samples = if side <= 128 { 4 } else { 1 };
    let extent = side * samples;
    let mut p = Pixmap::new(extent, extent)?;
    let mut path = sk::PathBuilder::new();
    path.move_to(2., 4.);
    path.line_to(6., 8.);
    path.line_to(10., 4.);
    let mut brush = sk::Paint::default();
    let [_, r, g, b] = rgb.to_be_bytes();
    brush.set_color_rgba8(r, g, b, alpha);
    let scale = extent as f32 / 12.;
    p.stroke_path(
        &path.finish()?,
        &brush,
        &sk::Stroke {
            width: 2.,
            ..Default::default()
        },
        sk::Transform::from_scale(scale, scale),
        None,
    );
    if samples == 1 {
        return Some(p);
    }
    let mut out = Pixmap::new(side, side)?;
    let count = samples * samples;
    for y in 0..side {
        for x in 0..side {
            let mut sum = 0;
            for j in y * samples..(y + 1) * samples {
                for i in x * samples..(x + 1) * samples {
                    sum += p.pixels()[(j * extent + i) as usize].alpha() as u32;
                }
            }
            out.pixels_mut()[(y * side + x) as usize] =
                sk::ColorU8::from_rgba(r, g, b, ((sum + count / 2) / count) as u8).premultiply();
        }
    }
    Some(out)
}
