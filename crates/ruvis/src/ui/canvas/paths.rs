use super::*;
use core::f32::consts::{FRAC_PI_2, TAU};
fn rect_path([x, y, w, h]: Box4) -> Option<Path> {
    Some(PathBuilder::from_rect(sk::Rect::from_xywh(
        x.min(x + w),
        y.min(y + h),
        w.abs(),
        h.abs(),
    )?))
}
impl Canvas2D {
    /// Discard the current path.
    pub fn begin_path(&mut self) {
        self.circle = None;
        self.path.clear();
        self.current = None;
        self.start = None
    }
    /// Snapshot the current path in backing coordinates.
    pub fn current_path(&self) -> Option<Path> {
        self.path.clone().finish()
    }
    /// Start a subpath.
    pub fn move_to(&mut self, x: f32, y: f32) {
        let p = map(self.state.transform, [x, y]);
        self.circle = None;
        self.path.move_to(p[0], p[1]);
        self.current = Some(p);
        self.start = Some(p)
    }
    /// Connect to a point.
    pub fn line_to(&mut self, x: f32, y: f32) {
        if self.current.is_none() {
            return self.move_to(x, y);
        }
        let p = map(self.state.transform, [x, y]);
        self.circle = None;
        self.path.line_to(p[0], p[1]);
        self.current = Some(p)
    }
    /// Quadratic segment with a control point and endpoint.
    pub fn quadratic_curve_to(&mut self, c: P, end: P) {
        if self.current.is_none() {
            self.move_to(c[0], c[1])
        }
        let [a, b] = map(self.state.transform, c);
        let p = map(self.state.transform, end);
        self.circle = None;
        self.path.quad_to(a, b, p[0], p[1]);
        self.current = Some(p)
    }
    /// Cubic segment with two controls and an endpoint.
    pub fn bezier_curve_to(&mut self, a: P, b: P, end: P) {
        if self.current.is_none() {
            self.move_to(a[0], a[1])
        }
        let m = self.state.transform;
        let [x, y] = map(m, a);
        let [u, v] = map(m, b);
        let p = map(m, end);
        self.circle = None;
        self.path.cubic_to(x, y, u, v, p[0], p[1]);
        self.current = Some(p)
    }
    /// Close back to the subpath start.
    pub fn close_path(&mut self) {
        self.path.close();
        self.current = self.start
    }
    /// Append a signed rectangle.
    pub fn rect(&mut self, [x, y, w, h]: Box4) {
        self.move_to(x, y);
        self.line_to(x + w, y);
        self.line_to(x + w, y + h);
        self.line_to(x, y + h);
        self.close_path()
    }
    /// Append a circular arc between angles in radians.
    pub fn arc(&mut self, center: P, r: f32, start: f32, end: f32, ccw: bool) -> Result<(), Error> {
        self.ellipse(center, [r, r], 0., start, end, ccw)
    }
    /// Append a rotated ellipse arc, using at most a quarter turn per cubic.
    pub fn ellipse(
        &mut self,
        [cx, cy]: P,
        [rx, ry]: P,
        rotation: f32,
        start: f32,
        end: f32,
        ccw: bool,
    ) -> Result<(), Error> {
        let delta = end - start;
        if rx < 0.
            || ry < 0.
            || ![rx, ry, cx, cy, rotation, delta]
                .iter()
                .all(|n| n.is_finite())
        {
            return Err(Error::Invalid);
        }
        let sign = if ccw { -1. } else { 1. };
        let d = sign
            * if sign * delta >= TAU {
                TAU
            } else {
                (sign * delta).rem_euclid(TAU)
            };
        let (s, c) = rotation.sin_cos();
        let pt = |a: f32, k: f32| {
            let (v, u) = a.sin_cos();
            let x = rx * (u - k * v);
            let y = ry * (v + k * u);
            [cx + c * x - s * y, cy + s * x + c * y]
        };
        let empty = self.current.is_none();
        let [x, y] = pt(start, 0.);
        self.line_to(x, y);
        let n = (d.abs() / FRAC_PI_2).ceil().max(1.) as usize;
        let step = d / n as f32;
        let k = 4. / 3. * (step / 4.).tan();
        for i in 0..n {
            let a = start + i as f32 * step;
            let b = a + step;
            self.bezier_curve_to(pt(a, k), pt(b, -k), pt(b, 0.))
        }
        if empty && rx == ry && d.abs() == TAU {
            self.circle = primitives::Boundary::circle(self.state.transform, [cx, cy], rx);
        }
        Ok(())
    }
    /// Tangent arc joining two segments.
    pub fn arc_to(&mut self, [x, y]: P, end: P, r: f32) -> Result<(), Error> {
        if !r.is_finite() || r < 0. {
            return Err(Error::Invalid);
        }
        let Some(p) = self
            .current
            .zip(self.state.transform.invert())
            .map(|(p, m)| map(m, p))
        else {
            self.move_to(x, y);
            return Ok(());
        };
        let unit = |p: P| {
            let (a, b) = (p[0] - x, p[1] - y);
            let n = a.hypot(b);
            [a / n, b / n]
        };
        let [a, b] = unit(p);
        let [c, d] = unit(end);
        let cross = a * d - b * c;
        if !cross.is_finite() || cross == 0. || r == 0. {
            self.line_to(x, y);
            return Ok(());
        }
        let length = r * (1. + a * c + b * d) / cross.abs();
        let sign = cross.signum();
        let center = [x + a * length - b * r * sign, y + b * length + a * r * sign];
        self.arc(
            center,
            r,
            (-a * sign).atan2(b * sign),
            (c * sign).atan2(-d * sign),
            cross > 0.,
        )
    }
    /// Rounded rectangle with circular radii clockwise from top left.
    pub fn round_rect(
        &mut self,
        [mut x, mut y, mut w, mut h]: Box4,
        mut r: [f32; 4],
    ) -> Result<(), Error> {
        if r.iter().any(|v| !v.is_finite() || *v < 0.) {
            return Err(Error::Invalid);
        }
        if w < 0. {
            x += w;
            w = -w;
            r.swap(0, 1);
            r.swap(2, 3)
        }
        if h < 0. {
            y += h;
            h = -h;
            r.swap(0, 3);
            r.swap(1, 2)
        }
        let [a, b, c, d] = r;
        let f = 1_f32
            .min(w / (a + b))
            .min(w / (c + d))
            .min(h / (a + d))
            .min(h / (b + c));
        let [a, b, c, d] = r.map(|v| v * f);
        self.move_to(x + a, y);
        for (i, (p, r)) in [
            ([x + w - b, y + b], b),
            ([x + w - c, y + h - c], c),
            ([x + d, y + h - d], d),
            ([x + a, y + a], a),
        ]
        .into_iter()
        .enumerate()
        {
            let end = i as f32 * FRAC_PI_2;
            self.arc(p, r, end - FRAC_PI_2, end, false)?
        }
        self.close_path();
        Ok(())
    }
    fn outline(&self, path: Path) -> Option<Path> {
        let m = self.state.transform;
        let p = path.transform(m.invert()?)?;
        let scale = m.sx.hypot(m.ky).max(m.sy.hypot(m.kx)).clamp(1., 1024.);
        primitives::stroke_path(p, &self.state.line, scale)?.transform(m)
    }
    pub(super) fn paint_path(&mut self, p: Option<Path>, rule: FillRule, stroke: bool) {
        self.paint_boundary(p, rule, stroke, None)
    }
    pub(in crate::ui) fn paint_boundary(
        &mut self,
        p: Option<Path>,
        rule: FillRule,
        stroke: bool,
        boundary: Option<primitives::Boundary>,
    ) {
        let Some(p) = p.and_then(|p| if stroke { self.outline(p) } else { Some(p) }) else {
            return;
        };
        let boundary = if !stroke
            && self.state.clip.is_none()
            && self.state.filters.is_empty()
            && self.state.shadow.is_none()
            && self.state.alpha == 1.
            && self.state.composite == BlendMode::SourceOver
            && matches!(self.state.fill, Brush::Solid(_))
        {
            boundary.or_else(|| primitives::Boundary::path(&p))
        } else {
            None
        };
        if self.record_advanced(&p, rule, stroke, boundary) {
            return;
        }
        let brush = if stroke {
            &self.state.stroke
        } else {
            &self.state.fill
        };
        #[cfg(all(windows, feature = "skia-renderer"))]
        if self.skia_renderer && self.recording.is_none() {
            if let Brush::Solid(color) = *brush
                && self.state.clip.is_none()
                && self.state.composite == BlendMode::SourceOver
                && self.state.filters.is_empty()
                && self.state.shadow.is_none()
                && self.state.alpha == 1.
                && skia_cpu::solid_path(&mut self.pixels, &p, rule, color)
            {
                self.resources.invalidate();
                self.resources.update(|s| s.skia_paths += 1);
                return;
            }
            self.resources.update(|s| s.legacy_paths += 1);
        }
        if let Brush::Solid(color) = *brush
            && self.state.composite == BlendMode::SourceOver
            && self.state.clip.is_none()
            && self.state.filters.is_empty()
            && self.state.shadow.is_none()
            && self.state.alpha.is_finite()
            && let Some(bounds) = primitives::effects::axis_rect(&p)
            && (self.state.alpha != 1. || color[3] != 255 || bounds.iter().any(|x| x.fract() != 0.))
        {
            if self.state.alpha == 1. && self.record_path(&p, rule, color, None) {
                return;
            }
            self.materialize();
            primitives::analytic::solid_rect(&mut self.pixels, bounds, color, self.state.alpha);
            return;
        }
        if let Brush::Solid([r, g, b, a]) = *brush
            && self.state.composite == BlendMode::SourceOver
            && self.state.filters.is_empty()
            && self.state.shadow.is_none()
            && self.state.alpha == 1.
        {
            let raster = primitives::analytic::Raster::select(&p, boundary);
            if self.state.clip.is_none() && self.record_path(&p, rule, [r, g, b, a], raster) {
                return;
            }
            self.materialize();
            if self.state.clip.is_none()
                && raster
                    .is_some_and(|raster| raster.draw(&mut self.pixels, &p, rule, [r, g, b, a]))
            {
                return;
            }
            let mut paint = sk::Paint::default();
            paint.set_color_rgba8(r, g, b, a);
            self.pixels.fill_path(
                &p,
                &paint,
                rule,
                Matrix::identity(),
                self.state.clip.as_deref(),
            );
            return;
        }
        let pad = self.padding();
        if let Brush::Gradient(g) = brush
            && pad == 0
            && g.dither
            && g.stops.iter().all(|s| s.1[3] == 255)
            && let Some(bounds) = primitives::effects::axis_rect(&p)
            && bounds.iter().any(|x| x.fract() != 0.)
            && let Some(mut layer) = self.resources.empty_layer(self.size())
        {
            if g.paint_rect(&mut layer, bounds, self.state.transform)
                .is_some()
            {
                self.composite(layer, None)
            }
            return;
        }
        if let Brush::Solid(color) = *brush
            && let Some(bounds) = primitives::effects::axis_rect(&p)
            && bounds.iter().any(|x| x.fract() != 0.)
        {
            if self.state.composite == BlendMode::Multiply
                && self.state.clip.is_none()
                && self.state.filters.is_empty()
                && self.state.shadow.is_none()
                && self.state.alpha.is_finite()
            {
                self.materialize();
                primitives::analytic::blend_rect(
                    &mut self.pixels,
                    bounds,
                    color,
                    self.state.alpha,
                    self.state.composite,
                );
                return;
            }
            if let Some(mut layer) = self.resources.empty_layer(self.size().map(|d| d + 2 * pad)) {
                primitives::analytic::solid_rect(
                    &mut layer,
                    bounds.map(|x| x + pad as f32),
                    color,
                    1.,
                );
                self.composite(layer, (color[3] == 255).then_some(bounds));
            }
            return;
        }
        let mask = self.resources.coverage(self.size(), Some(&p), rule, pad);
        let m = Matrix::from_translate(pad as f32, pad as f32).pre_concat(self.state.transform);
        let layer = self
            .resources
            .layer(&mask)
            .and_then(|buf| brush.layer(buf, &mask, m, self.state.smoothing, pad));
        self.resources.recycle_mask(mask);
        if let Some(layer) = layer {
            let rect = if matches!(brush, Brush::Solid([_, _, _, 255])) {
                primitives::effects::axis_rect(&p)
            } else {
                None
            };
            self.composite(layer, rect)
        }
    }
    /// Paint the current path.
    pub fn fill(&mut self, rule: FillRule) {
        self.paint_boundary(self.current_path(), rule, false, self.circle)
    }
    /// Stroke the current path using the current pen.
    pub fn stroke(&mut self) {
        self.paint_path(self.current_path(), FillRule::Winding, true)
    }
    /// Paint a reusable user-space path.
    pub fn fill_path(&mut self, p: &Path, rule: FillRule) {
        self.paint_path(p.clone().transform(self.state.transform), rule, false)
    }
    /// Stroke a reusable user-space path.
    pub fn stroke_path(&mut self, p: &Path) {
        self.paint_path(
            p.clone().transform(self.state.transform),
            FillRule::Winding,
            true,
        )
    }
    /// Fill a rectangle without changing the path.
    pub fn fill_rect(&mut self, r: Box4) {
        if let Some(p) = rect_path(r) {
            self.fill_path(&p, FillRule::Winding)
        }
    }
    /// Stroke a rectangle without changing the path.
    pub fn stroke_rect(&mut self, r: Box4) {
        if let Some(p) = rect_path(r) {
            self.stroke_path(&p)
        }
    }
    /// Clear to transparent within the transformed rectangle and active clip.
    pub fn clear_rect(&mut self, r: Box4) {
        let Some(p) = rect_path(r).and_then(|p| p.transform(self.state.transform)) else {
            return;
        };
        // Clearing uses pixel-center membership, including a sample on
        // the leading edge and excluding one on the trailing edge.
        let p = if let Some(edges) = primitives::effects::axis_rect(&p) {
            let [l, t, r, b] = edges.map(|v| (v - 0.5).ceil());
            let Some(rect) = sk::Rect::from_ltrb(l, t, r, b) else {
                return;
            };
            PathBuilder::from_rect(rect)
        } else {
            p
        };
        let bounds = p.bounds();
        if self.state.transform.is_identity()
            && self.state.clip.is_none()
            && bounds.left() <= 0.
            && bounds.top() <= 0.
            && bounds.right() >= self.size()[0] as f32
            && bounds.bottom() >= self.size()[1] as f32
        {
            self.clear_storage();
            return;
        }
        if self.record_clear(&p) {
            return;
        }
        self.materialize();
        self.pixels.fill_path(
            &p,
            &sk::Paint {
                blend_mode: BlendMode::Clear,
                ..Default::default()
            },
            FillRule::Winding,
            Matrix::identity(),
            self.state.clip.as_deref(),
        )
    }
    fn intersect(&mut self, p: Option<Path>, rule: FillRule) {
        let p = p.map(|path| primitives::analytic::snap_clip(&path).unwrap_or(path));
        if self.recording.as_ref().is_some_and(|r| r.advanced) && self.state.clip_paths.len() < 9 {
            self.state.clip_paths.push((p.clone(), rule))
        }
        let mut mask = self.resources.coverage(self.size(), p.as_ref(), rule, 0);
        if let Some(old) = &self.state.clip {
            for (a, b) in mask.data_mut().iter_mut().zip(old.data()) {
                *a = ((*a as u16 * *b as u16 + 127) / 255) as u8
            }
        }
        self.state.clip = Some(Arc::new(mask))
    }
    /// Intersect the active clip with the current path.
    pub fn clip(&mut self, rule: FillRule) {
        self.intersect(self.current_path(), rule)
    }
    /// Intersect with a reusable user-space path.
    pub fn clip_path(&mut self, p: &Path, rule: FillRule) {
        self.intersect(p.clone().transform(self.state.transform), rule)
    }
    /// Test a backing point against the current path using the vector hit tester.
    pub fn is_point_in_path(&self, p: P, rule: FillRule) -> bool {
        self.current_path()
            .is_some_and(|path| contains(path, rule, p))
    }
    /// Test the actual dashed stroke in backing coordinates.
    pub fn is_point_in_stroke(&self, p: P) -> bool {
        self.current_path()
            .and_then(|p| self.outline(p))
            .is_some_and(|path| contains(path, FillRule::Winding, p))
    }
}
fn contains(path: Path, rule: FillRule, p: P) -> bool {
    Vector::path(path, Some((Ink::Rgb(0), rule)), None).is_ok_and(|v| v.contains(p))
}
