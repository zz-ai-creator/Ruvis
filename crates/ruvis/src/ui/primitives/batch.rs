//! Bounded immutable Canvas operations. Skia consumes the original paths and
//! shared image handles directly on both CPU and GPU.
use super::super::*;
use canvas::{Brush, CanvasFallback, CanvasStats, State};
#[derive(Clone)]
pub(in crate::ui) struct Op {
    pub(in crate::ui) boundary: Option<primitives::Boundary>,
    pub(in crate::ui) shape: Vector,
    pub(in crate::ui) state: State,
    pub(in crate::ui) image: Option<Image>,
    pub(in crate::ui) glyphs: Option<skia_cpu::CanvasGlyphs>,
}
pub(in crate::ui) fn replay(ops: &[Op], dst: &mut Pixmap) -> CanvasStats {
    if ops.is_empty() {
        return CanvasStats::default();
    }
    // The destination becomes the backing store immediately below.
    let mut c = Canvas2D::new(1, 1).unwrap();
    core::mem::swap(&mut c.pixels, dst);
    for op in ops {
        c.state = op.state.clone();
        let s = &op.shape.shapes()[0];
        if let Some(run) = &op.glyphs {
            skia_cpu::on_pixmap(&mut c.pixels, |target| run.draw(target));
        } else if let Some(image) = &op.image {
            let _ = c.image_layer(&s.path, image, c.state.transform);
        } else {
            c.paint_boundary(Some(s.path.clone()), s.rule, false, op.boundary)
        }
    }
    core::mem::swap(&mut c.pixels, dst);
    c.stats()
}
pub(in crate::ui) struct Program {
    pub size: [u32; 2],
    pub count: usize,
    pub saved_image_bytes: usize,
    pub logical_bytes: usize,
    pub(in crate::ui) ops: Vec<Op>,
}

// Keep the public recording budget stable in units of 16 bytes. Never build
// a second geometry stream, sample table, or buffer of packed source pixels.
#[derive(Default)]
struct Budget {
    images: std::collections::HashSet<usize>,
    saved: usize,
    units: usize,
}
impl Budget {
    fn geometry(&mut self, v: &Vector) -> Result<(), CanvasFallback> {
        let s = v
            .shapes()
            .first()
            .ok_or(CanvasFallback::UnsupportedOperation)?;
        if s.edges.len() > 1024 {
            return Err(CanvasFallback::UnsupportedOperation);
        }
        self.units += if primitives::effects::axis_rect(&s.path)
            .is_some_and(|a| a.iter().any(|n| n.fract() != 0.))
        {
            10
        } else {
            2 + s.edges.len()
        };
        Ok(())
    }

    fn charge(&mut self, op: &Op) -> Result<(), CanvasFallback> {
        use CanvasFallback::UnsupportedOperation as Unsupported;
        let state = &op.state;
        if state.clip_paths.len() > 8 || state.filters.len() > 8 || !state.alpha.is_finite() {
            return Err(Unsupported);
        }
        self.units += 10;
        if let Some(run) = &op.glyphs {
            self.units += run.count();
        }
        let mut transform = state.transform;
        let bitmap = match (&op.image, &state.fill) {
            (Some(image), _) => Some(image),
            (None, Brush::Solid(_)) => None,
            (None, Brush::Gradient(g)) => {
                if g.stops.len() > 128 {
                    return Err(Unsupported);
                }
                self.units += 2 * g.stops.len();
                None
            }
            (None, Brush::Pattern(img, _, matrix)) => {
                transform = transform.pre_concat(*matrix);
                Some(img)
            }
        };
        if !transform.invert().is_some_and(|m| m.is_finite()) {
            return Err(Unsupported);
        }
        if let Some(img) = bitmap {
            let bytes = img
                .0
                .bitmap()
                .ok_or(CanvasFallback::UnsupportedImage)?
                .data()
                .len();
            if bytes > 1024 * 1024 {
                return Err(CanvasFallback::ImageLimit);
            }
            // All handles stay alive until the program has been built.
            if self.images.insert(Arc::as_ptr(&img.0) as usize) {
                self.units += bytes.div_ceil(16);
            } else {
                self.saved += bytes;
            }
        }
        if let Some(boundary) = op.boundary {
            use primitives::Boundary::*;
            self.units += match boundary {
                Triangle(_) => 17,
                Circle(..) => 19,
                Box(..) => 7,
                Quadratic(..) => 8,
            };
        } else {
            self.geometry(&op.shape)?;
        }
        for (path, rule) in &state.clip_paths {
            let path = path.clone().ok_or(Unsupported)?;
            self.geometry(
                &Vector::path(path, Some((Ink::Rgb(0), *rule)), None).map_err(|_| Unsupported)?,
            )?;
        }
        let mut spatial = false;
        for fx in state
            .filters
            .iter()
            .chain(state.shadow.map(|(p, r, c)| Effect::Shadow(p, r, c)).iter())
        {
            if spatial {
                return Err(Unsupported);
            }
            match fx {
                Effect::ComponentTransfer(s, b)
                    if s.iter().chain(b).all(|x| x.is_finite()) && b[3] <= 0. =>
                {
                    self.units += 5
                }
                Effect::ColorMatrix(m) if m.iter().all(|v| v.is_finite()) => self.units += 5,
                Effect::GaussianBlur(s) if *s > 0. && *s <= 4. => {
                    self.units += 2 * (3. * s).ceil() as usize + 1;
                    spatial = true;
                }
                Effect::Blur(r) if (0.0..=4.).contains(r) => spatial = true,
                Effect::Shadow([x, y], r, _)
                    if (0.0..=256.).contains(r) && x.is_finite() && y.is_finite() =>
                {
                    if *r > 0. {
                        let sigma = 0.5 * r;
                        if (state.filters.is_empty()
                            || matches!(state.filters.as_slice(), [Effect::Shadow(..)]))
                            && state.alpha == 1.
                            && op.image.is_none()
                            && matches!(state.fill, Brush::Solid([_, _, _, 255]))
                            && primitives::effects::axis_rect(&op.shape.shapes()[0].path).is_some()
                        {
                            self.units += (2 * (6. * sigma).ceil() as usize)
                                .next_power_of_two()
                                .max(32);
                        } else if *r <= 4. {
                            self.units += 2 * (3. * sigma).ceil() as usize + 1;
                        } else {
                            return Err(Unsupported);
                        }
                    }
                    spatial = true;
                }
                _ => return Err(Unsupported),
            }
        }
        if spatial && op.shape.shapes()[0].edges.len() > 32 {
            return Err(Unsupported);
        }
        if self.units > 131072 {
            return Err(CanvasFallback::ProgramLimit);
        }
        Ok(())
    }
}
impl Program {
    /// Count bitmap sources and positioned glyph runs separately. Outlines remain paths.
    pub(in crate::ui) fn sources(&self) -> [usize; 2] {
        let mut counts = [0; 2];
        for op in &self.ops {
            counts[1] += usize::from(op.glyphs.is_some());
            counts[0] +=
                usize::from(op.image.is_some() || matches!(op.state.fill, Brush::Pattern(..)));
        }
        counts
    }
    // Immutable operation shapes survive append-only recording. Geometry is in
    // backing coordinates. Non-local effects and destination blends repaint fully.
    pub(in crate::ui) fn appended_damage(
        &self,
        previous: &Self,
        node: &Node,
        scale: f32,
    ) -> Option<Rect> {
        if self.size != previous.size
            || self.count <= previous.count
            || !self
                .ops
                .iter()
                .zip(&previous.ops)
                .all(|(a, b)| a.shape == b.shape)
        {
            return None;
        }
        let mut area: Option<Rect> = None;
        for op in &self.ops[previous.count..] {
            if op.state.composite != BlendMode::SourceOver
                || !op.state.filters.is_empty()
                || op.state.shadow.is_some()
            {
                return None;
            }
            for shape in op.shape.shapes() {
                let r =
                    shape.screen_bounds(node, scale, Matrix::from_scale(1. / scale, 1. / scale))?;
                let [l, t, r, b] = r.edges();
                let rect = Rect::new(
                    l.saturating_sub(1),
                    t.saturating_sub(1),
                    r.saturating_add(1),
                    b.saturating_add(1),
                )?;
                area = Some(area.map_or(rect, |v| v.bounding_box(rect)));
            }
        }
        area
    }

    pub(in crate::ui) fn build(ops: &[Op], size: [u32; 2]) -> Result<Self, CanvasFallback> {
        let mut budget = Budget::default();
        for op in ops {
            budget.charge(op)?;
        }
        let bytes = budget.units * 16;
        Ok(Self {
            saved_image_bytes: budget.saved,
            logical_bytes: if bytes > 4096 {
                bytes.next_multiple_of(4096)
            } else {
                bytes
            },
            size,
            count: ops.len(),
            ops: ops.to_vec(),
        })
    }
}
