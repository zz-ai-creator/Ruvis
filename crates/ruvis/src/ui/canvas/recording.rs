use super::super::primitives::Packet;
use super::*;

/// Representation delivered to the scene, before renderer selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasSubmission {
    /// Ordered path operations. A software scene can replay them too.
    Paths(usize),
    /// A software image is required for this frame.
    Bitmap,
}
#[derive(Default)]
pub(super) struct Recording {
    pub(super) packet: Packet,
    pub(super) raster: bool,
    pub(super) advanced: bool,
    pub(super) compiled: std::sync::OnceLock<Result<Vector, CanvasFallback>>,
    pub(super) ops: Vec<super::program::Op>,
    // Reuse immutable edges across frame resets. Bound both packet and cache.
    cache: Vec<Vector>,
    edges: usize,
}
impl Canvas2D {
    /// Start transparent and record compatible commands until an operation
    /// needs destination pixels. A reset or complete clear resumes recording.
    pub fn recording(width: u32, height: u32) -> Result<Self, Error> {
        let mut c = Self::new(width, height)?;
        c.recording = Some(Recording::default());
        Ok(c)
    }
    /// Resolve an isolated retained tile without mounting an intermediate scene.
    pub(in crate::ui) fn tile_visual(mut self, scale: f32) -> Visual {
        if let Some(r) = &mut self.recording
            && !r.raster
        {
            if r.ops.is_empty() {
                for (_, m) in &mut r.packet.0 {
                    *m = m.post_scale(1. / scale, 1. / scale);
                }
                return core::mem::take(&mut r.packet).visual();
            }
            if let Ok(program) = primitives::batch::Program::build(
                &r.ops,
                [self.pixels.width(), self.pixels.height()],
            ) {
                return Visual::Vector(Vector(Arc::new(primitives::Geometry::Canvas(program))));
            }
        }
        Visual::Picture(self.finish())
    }
    fn sync_bitmap(&self, scene: &mut Scene, node: Handle) -> bool {
        // Only one-to-one backing stores admit exact texel damage. A scaled
        // image can involve a wider filter footprint and needs normal invalidation.
        let n = scene.nodes.get_mut(&node.1).unwrap();
        let new = &self.pixels;
        if !scene.dirty
            && !n.native
            && !n.has_editor()
            && !n.transformed
            && n.surface_base.is_none()
            && n.image_box.as_deref().copied().unwrap_or_default() == [[0.; 4]; 2]
            && let Some(draw) = n.draw
            && let Some(local) = n.local
            && let Visual::Picture(a) = &mut n.visual
            && let Some(old) = a.0.bitmap()
            && old.width() == new.width()
            && old.height() == new.height()
            && n.fit
                .mapping(
                    new.width() as f32,
                    new.height() as f32,
                    a.intrinsic_size(),
                    scene.scale,
                    n.image_position,
                )
                .is_identity()
        {
            let [x, y, r, b] = local.edges();
            if r - x == new.width() as i32 && b - y == new.height() as i32 {
                if self
                    .resources
                    .snapshot
                    .get()
                    .is_some_and(|im| Arc::ptr_eq(&im.0, &a.0))
                {
                    return true;
                }
                let width = new.width() as usize;
                let delta = primitives::images::delta(old.data(), new.data(), width);
                if let Some([l, t, right, bottom]) = delta {
                    if let Some(rect) = Rect::new(
                        x + l as i32,
                        y + t as i32,
                        x + right as i32,
                        y + bottom as i32,
                    )
                    .and_then(|v| v.intersection(draw.clip))
                    {
                        scene.damage.invalidate(rect);
                    }
                    // Only an exclusively owned scene image can be updated in place.
                    // A retained snapshot or another scene must keep its old pixels.
                    if self.resources.snapshot.get().is_none() {
                        scene.retained.release_bitmap(a);
                    }
                    if self.resources.snapshot.get().is_none()
                        && let Some(Source::Bitmap(dst)) = Arc::get_mut(&mut a.0)
                    {
                        for row in t..bottom {
                            let bytes = (row * width + l) * 4..(row * width + right) * 4;
                            dst.data_mut()[bytes.clone()].copy_from_slice(&new.data()[bytes]);
                        }
                        self.resources.update(|s| s.buffer_reuses += 1);
                    } else {
                        *a = self.snapshot();
                    }
                    n.clear_layer();
                    scene.record(Event::Visual(node));
                }
                return true;
            }
        }
        false
    }
    /// Update an explicitly sized scene leaf. Use backing size / scene scale
    /// for its logical dimensions. No renderer calls or GPU readbacks are made.
    pub fn sync(&self, scene: &mut Scene, node: Handle) -> Result<CanvasSubmission, Error> {
        scene.check(node)?;
        let (visual, kind) = if let Some(r) = &self.recording
            && !r.raster
        {
            if !r.ops.is_empty() {
                let program = r.compiled.get_or_init(|| {
                    super::program::Program::build(&r.ops, self.size())
                        .map(|p| Vector(Arc::new(primitives::Geometry::Canvas(p))))
                });
                let (visual, kind) = if let Ok(program) = program {
                    let kind = CanvasSubmission::Paths(r.ops.len());
                    if let Visual::Vector(current) = &scene.nodes[&node.1].visual
                        && Arc::ptr_eq(&current.0, &program.0)
                    {
                        return Ok(kind);
                    }
                    let n = &scene.nodes[&node.1];
                    if !scene.dirty
                        && !n.native
                        && !n.transformed
                        && n.surface_base.is_none()
                        && let Some(draw) = n.draw
                        && let Visual::Vector(previous) = &n.visual
                        && let (
                            primitives::Geometry::Canvas(old),
                            primitives::Geometry::Canvas(next),
                        ) = (previous.0.as_ref(), program.0.as_ref())
                        && let Some(area) = next.appended_damage(old, n, scene.scale)
                    {
                        if let Some(r) = area.intersection(draw.clip) {
                            scene.damage.invalidate(r);
                        }
                        let first = old.count;
                        let n = scene.nodes.get_mut(&node.1).unwrap();
                        if !n.has_editor()
                            && let Some(layer) = n.layer.as_mut()
                            && [layer.width(), layer.height()] == next.size
                            && n.layer_density == 1
                        {
                            super::program::replay(&r.ops[first..], layer);
                        } else {
                            n.clear_layer();
                        }
                        n.visual = Visual::Vector(program.clone());
                        scene.record(Event::Visual(node));
                        return Ok(kind);
                    }
                    (Visual::Vector(program.clone()), kind)
                } else {
                    let snapshot = self.snapshot();
                    if let Visual::Picture(current) = &scene.nodes[&node.1].visual
                        && Arc::ptr_eq(&snapshot.0, &current.0)
                    {
                        return Ok(CanvasSubmission::Bitmap);
                    }
                    (Visual::Picture(snapshot), CanvasSubmission::Bitmap)
                };
                scene.apply(std::vec![Change::Visual(node, visual)])?;
                return Ok(kind);
            }
            let k = 1. / scene.scale;
            let parts = r
                .packet
                .0
                .iter()
                .map(|(v, m)| (v.clone(), m.post_scale(k, k)))
                .collect();
            (
                Packet(parts).visual(),
                CanvasSubmission::Paths(r.packet.0.len()),
            )
        } else {
            if self.sync_bitmap(scene, node) {
                return Ok(CanvasSubmission::Bitmap);
            }
            (Visual::Picture(self.snapshot()), CanvasSubmission::Bitmap)
        };
        let n = &scene.nodes[&node.1];
        if let (Visual::Picture(a), Visual::Picture(b)) = (&n.visual, &visual)
            && Arc::ptr_eq(&a.0, &b.0)
        {
            return Ok(kind);
        }
        if !scene.dirty
            && n.surface_base.is_none()
            && !n.native
            && let Some(draw) = n.draw
            && let (Visual::Vector(a), Visual::Vector(b)) = (&n.visual, &visual)
            && let (primitives::Geometry::Packet(old), primitives::Geometry::Packet(new)) =
                (a.0.as_ref(), b.0.as_ref())
        {
            let mut changed = false;
            for i in 0..old.0.len().max(new.0.len()) {
                let pair = [old.0.get(i), new.0.get(i)];
                if pair[0] == pair[1] {
                    continue;
                }
                changed = true;
                for (v, m) in pair.into_iter().flatten() {
                    for shape in v.shapes() {
                        let bounds = shape.screen_bounds(n, scene.scale, *m).unwrap_or(draw.clip);
                        if let Some(r) = bounds.intersection(draw.clip) {
                            scene.damage.invalidate(r)
                        }
                    }
                }
            }
            if changed {
                let n = scene.nodes.get_mut(&node.1).unwrap();
                n.clear_layer();
                n.visual = visual;
                scene.record(Event::Visual(node));
            }
            return Ok(kind);
        }
        scene.apply(std::vec![Change::Visual(node, visual)])?;
        Ok(kind)
    }
    pub(super) fn read_pixels(&self) -> &Pixmap {
        if self.recording.as_ref().is_some_and(|r| !r.raster) {
            let Some(p) = self.cached_snapshot().0.bitmap() else {
                unreachable!()
            };
            p
        } else {
            &self.pixels
        }
    }
    pub(in crate::ui) fn materialize(&mut self) {
        let snapshot = self.resources.snapshot.take();
        self.resources.region.get_mut().take();
        if let Some(r) = &mut self.recording
            && !r.raster
        {
            self.resources.update(|s| {
                s.fallback
                    .get_or_insert(CanvasFallback::UnsupportedOperation);
            });
            if let Some(image) = snapshot {
                let Some(p) = image.0.bitmap() else {
                    unreachable!()
                };
                self.pixels.data_mut().copy_from_slice(p.data());
                self.resources.update(|s| s.cache_hits += 1);
            } else {
                self.resources.update(|s| s.full_replays += 1);
                r.packet.paint(&mut self.pixels, self.state.accent);
                self.resources
                    .charge_scratch(super::program::replay(&r.ops, &mut self.pixels));
            }
            r.compiled.take();
            r.ops.clear();
            r.packet.0.clear();
            r.raster = true;
        }
    }
    pub(super) fn clear_storage(&mut self) {
        self.resources.invalidate();
        self.resources.update(|s| s.fallback = None);
        if let Some(r) = &mut self.recording {
            r.packet.0.clear();
            r.edges = 0;
            r.compiled.take();
            r.ops.clear();
            if !r.raster {
                return;
            }
            r.raster = false;
        }
        self.pixels.data_mut().fill(0)
    }
    pub(super) fn record_path(
        &mut self,
        path: &Path,
        rule: FillRule,
        color: Rgba,
        boundary: Option<primitives::Boundary>,
    ) -> bool {
        let circle = match boundary {
            Some(primitives::Boundary::Circle(center, radius)) => Some((center, radius)),
            _ => None,
        };
        let Some(r) = &mut self.recording else {
            return false;
        };
        if r.packet.0.len() >= 4096 {
            self.resources.fallback(CanvasFallback::RecordingLimit);
            return false;
        }
        if r.raster || !r.ops.is_empty() {
            return false;
        }
        let ink = Ink::Rgba(u32::from_be_bytes(color));
        let index = r.packet.0.len();
        let v = if let Some(v) = r.cache.get(index)
            && {
                let s = &v.shapes()[0];
                s.ink == ink && s.rule == rule && s.path == *path && s.circle == circle
            } {
            v.clone()
        } else {
            let Ok(mut v) = Vector::path(path.clone(), Some((ink, rule)), None) else {
                return false;
            };
            if let Some(primitives::Geometry::Path(shapes)) = Arc::get_mut(&mut v.0) {
                shapes[0].circle = circle;
            }
            if index < 128 && path.len() <= 256 {
                if index < r.cache.len() {
                    r.cache[index] = v.clone()
                } else if r.cache.len() == index {
                    r.cache.push(v.clone())
                }
            }
            v
        };
        r.edges += v.shapes()[0].edges.len();
        if r.edges > 65536 {
            self.resources.fallback(CanvasFallback::RecordingLimit);
            return false;
        }
        self.resources.invalidate();
        r.packet.0.push((v, Matrix::identity()));
        true
    }
}
