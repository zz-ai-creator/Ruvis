use super::*;
use core::f32::consts::TAU;
use skia_safe as native;
fn normalized([x, y, w, h]: Box4) -> Option<sk::Rect> {
    sk::Rect::from_xywh(x.min(x + w), y.min(y + h), w.abs(), h.abs())
}
fn rect_path(r: Box4) -> Option<Path> {
    normalized(r).map(PathBuilder::from_rect)
}

// Only exact, nondegenerate backing-pixel edges. Leave subpixel coverage,
// extreme coordinates and non-axis-aligned geometry to the path renderer.
fn aligned(r: Box4, m: Matrix) -> Option<native::Rect> {
    let rect = normalized(r)?;
    let rect = if m.is_identity() {
        rect
    } else {
        rect.transform(m)?
    };
    let edges = [rect.left(), rect.top(), rect.right(), rect.bottom()];
    (rect.width() > 0.
        && rect.height() > 0.
        && edges.iter().all(|v| v.abs() <= 32768. && v.fract() == 0.))
    .then(|| native::Rect::new(edges[0], edges[1], edges[2], edges[3]))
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
    // Skia generates rational conics. Convert in backing coordinates before
    // the contour enters any public path, stroke, or edge-budget iterator.
    fn append_curve(
        &mut self,
        path: native::Path,
        transform: Matrix,
        closed: bool,
    ) -> Result<(), Error> {
        let device = path
            .try_make_transform(&skia_cpu::matrix(transform))
            .ok_or(Error::Invalid)?;
        let first = device.points().first().ok_or(Error::Invalid)?;
        let last = device.points().last().ok_or(Error::Invalid)?;
        let curve = skia_cpu::quadratic_path(&device, None).ok_or(Error::Invalid)?;
        if closed || self.current.is_none() {
            self.path.push_path(&curve);
            self.start = Some([first.x, first.y]);
        } else {
            self.path.extend_path(&curve);
        }
        self.current = if closed {
            self.start
        } else {
            Some([last.x, last.y])
        };
        self.circle = None;
        Ok(())
    }
    /// Append a rotated ellipse arc in the current user space.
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
        let (v, u) = start.sin_cos();
        let local = Matrix::from_row(c * rx, s * rx, -s * ry, c * ry, cx, cy)
            .pre_concat(Matrix::from_row(u, v, -v, u, 0., 0.));
        if d == 0. || (rx == 0. && ry == 0.) {
            let [x, y] = map(local, [1., 0.]);
            self.line_to(x, y);
            return Ok(());
        }
        let empty = self.current.is_none();
        // Keep the initial angle in the transform. A single Skia arc
        // reduces a 360 degree sweep to zero and add_oval closes the path.
        let unit = native::Rect::new(-1., -1., 1., 1.);
        let mut arc = native::PathBuilder::new();
        if d.abs() > core::f32::consts::PI {
            let half = sign * 180.;
            arc.arc_to(unit, 0., half, true)
                .arc_to(unit, half, d.to_degrees() - half, false);
        } else {
            arc.arc_to(unit, 0., d.to_degrees(), true);
        }
        // A sub-resolution sweep can reduce to one move. Keep the line
        // from the preceding subpath even when Skia emits no curve.
        if arc.count_points() == 1 {
            let [x, y] = map(local, [1., 0.]);
            self.line_to(x, y);
            return Ok(());
        }
        self.append_curve(arc.detach(), self.state.transform.pre_concat(local), false)?;
        if empty && rx == ry && d.abs() == TAU {
            self.circle = primitives::Boundary::circle(self.state.transform, [cx, cy], rx);
        }
        Ok(())
    }
    /// Tangent arc joining two segments.
    pub fn arc_to(&mut self, [x, y]: P, end: P, r: f32) -> Result<(), Error> {
        if r < 0. || ![x, y, end[0], end[1], r].into_iter().all(f32::is_finite) {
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
        if r == 0. || p == [x, y] || end == [x, y] {
            self.line_to(x, y);
            return Ok(());
        }
        let mut arc = native::PathBuilder::new();
        arc.move_to((p[0], p[1]))
            .arc_to_tangent((x, y), (end[0], end[1]), r);
        self.append_curve(arc.detach(), self.state.transform, false)
    }
    /// Rounded rectangle with circular radii clockwise from top left.
    pub fn round_rect(
        &mut self,
        [mut x, mut y, mut w, mut h]: Box4,
        mut r: [f32; 4],
    ) -> Result<(), Error> {
        if r.iter().any(|v| !v.is_finite() || *v < 0.)
            || ![x, y, x + w, y + h, w, h].into_iter().all(f32::is_finite)
        {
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
        if w == 0. || h == 0. {
            self.rect([x, y, w, h]);
            return Ok(());
        }
        let rounded = native::RRect::new_rect_radii(
            native::Rect::from_xywh(x, y, w, h),
            &r.map(|v| native::Vector::new(v, v)),
        );
        let mut path = native::PathBuilder::new();
        path.add_rrect(rounded, native::PathDirection::CW, Some(0));
        self.append_curve(path.detach(), self.state.transform, true)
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
            && self.state.clip_paths.is_empty()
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
        if let Brush::Solid(rgb) = *brush
            && self.state.clip_paths.is_empty()
            && self.state.alpha == 1.
            && self.state.composite == BlendMode::SourceOver
            && self.state.shadow.is_none()
            && self.state.filters.is_empty()
            && self.record_path(&p, rule, rgb, boundary)
        {
            return;
        }
        self.materialize();
        let brush = if stroke {
            &self.state.stroke
        } else {
            &self.state.fill
        };
        if skia_cpu::canvas_path(
            &mut self.pixels,
            &self.state,
            &p,
            rule,
            (brush, self.state.transform),
            false,
            boundary,
        ) {
            self.resources.update(|s| s.skia_paths += 1);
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
        self.fill_rects(core::iter::once(r))
    }
    /// Fill signed [x, y, width, height] rectangles in order with the current
    /// user-space transform. Does not modify the current path or publish a frame.
    pub fn fill_rects(&mut self, rectangles: impl IntoIterator<Item = Box4>) {
        let state = &self.state;
        let m = state.transform;
        let direct = self.recording.is_none()
            && state.clip_paths.is_empty()
            && state.filters.is_empty()
            && state.shadow.is_none()
            && state.alpha == 1.
            && state.composite == BlendMode::SourceOver
            && m.kx == 0.
            && m.ky == 0.
            && m.is_finite();
        let mut it = rectangles.into_iter().peekable();
        if direct && let Brush::Solid([r, g, b, 255]) = state.fill {
            let mut paint = native::Paint::default();
            paint.set_color(native::Color::from_argb(255, r, g, b));
            while let Some(raw) = it.next() {
                if let Some(first) = aligned(raw, m) {
                    let size = self.size();
                    self.resources.changed(first, size);
                    let mut count = 1;
                    if skia_cpu::on_pixmap(&mut self.pixels, |canvas| {
                        canvas.draw_rect(first, &paint);
                        while let Some(rect) = it.peek().and_then(|&v| aligned(v, m)) {
                            it.next();
                            self.resources.changed(rect, size);
                            canvas.draw_rect(rect, &paint);
                            count += 1;
                        }
                    }) {
                        self.resources.update(|stats| stats.skia_paths += count);
                        continue;
                    }
                }
                self.fill_rect_path(raw);
            }
        } else {
            for raw in it {
                self.fill_rect_path(raw);
            }
        }
    }
    fn fill_rect_path(&mut self, r: Box4) {
        self.paint_path(
            rect_path(r).and_then(|p| p.transform(self.state.transform)),
            FillRule::Winding,
            false,
        )
    }
    /// Stroke a rectangle without changing the path.
    pub fn stroke_rect(&mut self, r: Box4) {
        self.paint_path(
            rect_path(r).and_then(|p| p.transform(self.state.transform)),
            FillRule::Winding,
            true,
        )
    }
    /// Clear to transparent within the transformed rectangle and active clip.
    pub fn clear_rect(&mut self, r: Box4) {
        let m = self.state.transform;
        if self.recording.is_none()
            && self.state.clip_paths.is_empty()
            && m.kx == 0.
            && m.ky == 0.
            && m.is_finite()
            && let Some(rect) = aligned(r, m)
        {
            // Clear ignores alpha, filters, shadows and compositing state.
            let size = self.size();
            self.resources.changed(rect, size);
            let mut paint = native::Paint::default();
            paint.set_blend_mode(native::BlendMode::Clear);
            if skia_cpu::on_pixmap(&mut self.pixels, |canvas| {
                canvas.draw_rect(rect, &paint);
            }) {
                return;
            }
        }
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
            && self.state.clip_paths.is_empty()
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
        skia_cpu::canvas_path(
            &mut self.pixels,
            &self.state,
            &p,
            FillRule::Winding,
            (&Brush::Solid([0; 4]), Matrix::identity()),
            true,
            None,
        );
    }
    fn intersect(&mut self, p: Option<Path>, rule: FillRule) {
        self.state.clip_paths.push((p, rule));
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
            .is_some_and(|path| vector::path_contains(&path, rule, p))
    }
    /// Test the actual dashed stroke in backing coordinates.
    pub fn is_point_in_stroke(&self, p: P) -> bool {
        self.current_path()
            .and_then(|p| self.outline(p))
            .is_some_and(|path| vector::path_contains(&path, FillRule::Winding, p))
    }
}

#[cfg(test)]
mod rect_tests {
    use super::*;

    #[test]
    fn recording_keeps_vector_paths_and_replay_order() {
        let mut run = Canvas2D::recording(24, 24).unwrap();
        let mut separate = Canvas2D::recording(24, 24).unwrap();
        let rects = [[0., 0., 10., 10.], [4.5, 2., 5., 6.], [14., 9., -5., -4.]];
        run.fill_rects(rects);
        for r in rects {
            separate.fill_rect_path(r);
        }
        assert_eq!(run.stats(), separate.stats());
        assert_eq!(run.stats().fallback, None);
        assert_eq!(
            run.get_image_data([0, 0], [24, 24]).unwrap(),
            separate.get_image_data([0, 0], [24, 24]).unwrap()
        );
    }

    #[test]
    fn solid_runs_match_paths_across_state_and_mixed_edges() {
        let rects = [
            [1., 2., 8., 4.],
            [12., 8., -9., -4.],
            [-2., 1., 5., 5.],
            [0.25, 2., 3.5, 4.],
            [2., 2., 0., 1.],
            [2., 3., 5., 7.],
            [f32::NAN, 0., 1., 1.],
            [1., 1., 3., 3.],
        ];
        for matrix in [
            [1., 0., 0., 1., 0., 0.],
            [-1., 0., 0., 2., 17., 1.],
            [1.25, 0., 0., 1.5, 0.5, -1.],
            [1., 0.25, -0.5, 1., 5., 0.],
            [0., 0., 0., 1., 0., 0.],
        ] {
            for mode in 0..6 {
                let mut actual = Canvas2D::new(24, 24).unwrap();
                let mut reference = Canvas2D::new(24, 24).unwrap();
                for c in [&mut actual, &mut reference] {
                    c.rect([0., 0., 9., 11.]);
                    c.transform(matrix.into());
                    c.state.fill = Brush::Solid([39, 86, 218, 255]);
                    match mode {
                        1 => c.state.alpha = 0.5,
                        2 => c.clip(FillRule::Winding),
                        3 => c.state.fill = Brush::Solid([211, 31, 18, 119]),
                        4 => c.state.composite = BlendMode::DestinationOut,
                        5 => c.state.filters.push(filters::invert(0.5)),
                        _ => {}
                    }
                }
                let old = actual.snapshot();
                actual.fill_rects(rects);
                for r in rects {
                    reference.fill_rect_path(r);
                }
                assert_eq!(
                    actual.premultiplied_pixels(),
                    reference.premultiplied_pixels(),
                    "{matrix:?} mode {mode}"
                );
                assert_eq!(actual.stats().skia_paths, reference.stats().skia_paths);
                assert_eq!(
                    actual.is_point_in_path([2., 2.], FillRule::Winding),
                    reference.is_point_in_path([2., 2.], FillRule::Winding)
                );
                let mut previous = Canvas2D::new(24, 24).unwrap();
                previous.draw_image_at(&old, [0., 0.]).unwrap();
                assert!(previous.premultiplied_pixels().iter().all(|v| *v == 0));
                assert_eq!(
                    actual.get_image_data([0, 0], [24, 24]).unwrap(),
                    reference.get_image_data([0, 0], [24, 24]).unwrap()
                );
            }
        }
    }
}
