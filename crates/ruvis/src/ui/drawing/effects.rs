//! Isolated premultiplied layers. Halo pixels come from the full source geometry.
use super::super::primitives::apply;
use super::*;
impl Graphic {
    fn halo(&self, scale: f32) -> Result<u32, Error> {
        let mut pad = 2.;
        for f in &self.effects {
            pad += match *f {
                Effect::Blur(r) => 3. * (r * scale).floor(),
                Effect::Shadow([x, y], r, _) => {
                    (3. * r * scale).ceil() + (x.abs().max(y.abs()) * scale).ceil()
                }
                Effect::ColorMatrix(_) | Effect::ComponentTransfer(..) => 0.,
                Effect::GaussianBlur(s) => (3. * s * scale).ceil(),
            }
        }
        if pad > 2048. {
            return Err(Error::Surface);
        }
        Ok(pad as u32)
    }
    // Device-aligned rectangles have binary coverage. Other clips keep their A8 masks.
    fn scissor(&self, world: Matrix, size: [u32; 2]) -> Option<Option<Rect>> {
        if !self.effects.is_empty() {
            return None;
        }
        let mut region = Rect::new(0, 0, size[0] as i32, size[1] as i32);
        for (path, _) in &self.clips {
            let device = path.clone().transform(world.pre_concat(self.transform))?;
            let b = primitives::effects::axis_rect(&device)?;
            if b.iter().any(|v| v.fract() != 0.) {
                return None;
            }
            let [l, t, r, b] = b.map(|v| v as i32);
            region = region.and_then(|a| a.intersection(Rect::new(l, t, r, b)?));
        }
        Some(region)
    }
    fn layer_space(
        &self,
        bounds: Box2,
        world: Matrix,
        [width, height]: [u32; 2],
        pad: u32,
    ) -> (i32, i32, u32, u32, bool) {
        // Small objects keep one local raster origin across all target tiles.
        // Large objects only need the tile and the filter support around it.
        let [l, t, r, b] = bounds.mapped(world).expand(self.fringe() + 1.).0;
        let [left, top, right, bottom] = [l.floor(), t.floor(), r.ceil(), b.ceil()];
        let compact = right - left <= 512. && bottom - top <= 512.;
        let (x, y, w, h) = if compact {
            (
                left as i32,
                top as i32,
                (right - left) as u32,
                (bottom - top) as u32,
            )
        } else {
            (
                -(pad as i32),
                -(pad as i32),
                width + 2 * pad,
                height + 2 * pad,
            )
        };
        (x, y, w, h, compact)
    }
    fn isolate(
        &self,
        [width, height]: [u32; 2],
        world: Matrix,
        accent: u32,
        bounds: Box2,
        cache: &mut LayerCache,
        id: u64,
    ) -> Result<(i32, i32, Arc<primitives::RasterLayer>), Error> {
        let scale = world.sx;
        let pad = self.halo(scale)?;
        let (x, y, w, h, compact) = self.layer_space(bounds, world, [width, height], pad);
        if w as u64 * h as u64 > 8_000_000 {
            return Err(Error::Surface);
        }
        if compact && let Some(layer) = cache.layers.get(&id) {
            cache.hits += 1;
            return Ok((x, y, layer.clone()));
        }
        let t = world
            .pre_concat(self.transform)
            .post_translate(-(x as f32), -(y as f32));
        let mut group = Pixmap::new(w, h).ok_or(Error::Surface)?;
        for part in &self.parts {
            cache.paint_part(&mut group, part, t, accent);
        }
        let mut rect = match (self.effects.first(), self.parts.as_slice()) {
            (Some(Effect::Shadow(..)), [part]) => match part.shapes() {
                [shape] if paint::alpha(shape.ink) == 255 => shape
                    .path
                    .clone()
                    .transform(t)
                    .and_then(|p| primitives::effects::axis_rect(&p)),
                _ => None,
            },
            _ => None,
        };
        for fx in &self.effects {
            apply(&mut group, fx, scale, accent, rect.take())
        }
        if let Some(((first, rule), tail)) = self.clips.split_first() {
            let mut mask = sk::Mask::new(w, h).ok_or(Error::Surface)?;
            mask.fill_path(first, *rule, true, t);
            for (path, rule) in tail {
                mask.intersect_path(path, *rule, true, t)
            }
            group.apply_mask(&mask);
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let layer = Arc::new(primitives::RasterLayer {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            pixels: group,
        });
        let bytes = layer.pixels.data().len();
        if compact && cache.bytes + bytes <= 16 * 1024 * 1024 {
            cache.bytes += bytes;
            cache.layers.insert(id, layer.clone());
        }
        Ok((x, y, layer))
    }
}
#[derive(Default)]
pub(super) struct LayerCache {
    #[cfg(all(windows, feature = "skia-renderer"))]
    pub(super) skia_renderer: bool,
    layers: HashMap<u64, Arc<primitives::RasterLayer>>,
    pub(super) bytes: usize,
    pub(super) hits: usize,
}
impl LayerCache {
    fn paint_part(&self, target: &mut Pixmap, part: &Vector, device: Matrix, accent: u32) {
        #[cfg(all(windows, feature = "skia-renderer"))]
        if self.skia_renderer && skia_cpu::vector_tile(target, part, device, accent) {
            return;
        }
        part.paint_at(target, device, accent);
    }
    pub(super) fn forget(&mut self, id: u64) {
        if let Some(layer) = self.layers.remove(&id) {
            self.bytes -= layer.pixels.data().len();
        }
    }
}
impl Drawing {
    pub(super) fn tile_ids(&self, view: Matrix, [w, h]: [u32; 2]) -> Result<Vec<u64>, Error> {
        let region = Box2([0., 0., w as f32, h as f32])
            .expand(1. + MAX_EFFECTS as f32 * 0.5)
            .mapped(view.invert().ok_or(Error::Invalid)?);
        let mut ids = self.candidates(region);
        let tile = Box2([0., 0., w as f32, h as f32]);
        ids.retain(|id| {
            let item = &self.items[id];
            item.g.opacity > 0.
                && item
                    .bounds
                    .mapped(view)
                    .expand(item.g.fringe())
                    .intersects(tile)
        });
        if !self.global.is_empty() {
            ids.extend(self.global.iter().copied());
            ids.sort_unstable_by_key(|id| (self.items[id].g.z, *id));
            ids.dedup();
        }
        Ok(ids)
    }
    pub(super) fn render_tile(
        &self,
        view: Matrix,
        size: [u32; 2],
        accent: u32,
        cache: &mut LayerCache,
    ) -> Result<(Pixmap, usize), Error> {
        let ids = self.tile_ids(view, size)?;
        if self.uses_paint_batch(&ids, view) {
            let tile = self.paint_tile(view, size, accent, &ids, false, cache)?;
            return Ok((tile.pixels, ids.len()));
        }
        self.render_ids(view, size, accent, cache, &ids)
    }
    pub(super) fn render_ids(
        &self,
        view: Matrix,
        [w, h]: [u32; 2],
        accent: u32,
        cache: &mut LayerCache,
        ids: &[u64],
    ) -> Result<(Pixmap, usize), Error> {
        let mut target = Pixmap::new(w, h).ok_or(Error::Surface)?;
        self.composite_ids(&mut target, view, accent, cache, ids)?;
        Ok((target, ids.len()))
    }
    pub(super) fn composite_ids(
        &self,
        target: &mut Pixmap,
        view: Matrix,
        accent: u32,
        cache: &mut LayerCache,
        ids: &[u64],
    ) -> Result<(), Error> {
        let (w, h) = (target.width(), target.height());
        for id in ids {
            let item = &self.items[id];
            // A single source-over boundary without group operations can
            // rasterize directly in the destination tile. Building a compact
            // intermediate changes the origin before vertex quantization
            // and adds an unnecessary bitmap sampling step at tile seams.
            let g = &item.g;
            let device = view.pre_concat(g.transform);
            if g.blend == BlendMode::SourceOver
                && g.opacity == 1.
                && g.clips.is_empty()
                && g.effects.is_empty()
                && let [part] = g.parts.as_slice()
                && let [shape] = part.shapes()
                && shape.device_boundary(device).is_some()
            {
                cache.paint_part(target, part, device, accent);
                continue;
            }
            let (x, y, layer) = item
                .g
                .isolate([w, h], view, accent, item.bounds, cache, *id)?;
            target.draw_pixmap(
                x,
                y,
                layer.pixels.as_ref(),
                &sk::PixmapPaint {
                    opacity: item.g.opacity,
                    blend_mode: item.g.blend,
                    ..Default::default()
                },
                Matrix::identity(),
                None,
            );
        }
        Ok(())
    }
}

impl Drawing {
    pub(super) fn segments(
        &self,
        view: Matrix,
        size: [u32; 2],
        scale: f32,
        accent: u32,
        ids: &[u64],
        cache: &mut LayerCache,
    ) -> Result<Option<Visual>, Error> {
        use primitives::{Geometry, Packet, Segment};
        if ids.len() > 4096
            || ids
                .iter()
                .any(|id| self.items[id].g.blend != BlendMode::SourceOver)
            || !ids.iter().any(|id| {
                let g = &self.items[id].g;
                g.scissor(view, size).is_some()
            })
        {
            return Ok(None);
        }
        let mut parts = Vec::new();
        let mut retained = 0usize;
        for id in ids {
            let item = &self.items[id];
            let g = &item.g;
            // Keep fractional silhouettes on the same coverage grid as the
            // isolated layers. Rounding their extents would move the artwork.
            if item.bounds.mapped(view).0.iter().all(|v| v.fract() == 0.)
                && let Some(scissor) = g.scissor(view, size)
            {
                let Some(scissor) = scissor else { continue };
                let raw = view.pre_concat(g.transform);
                let t = raw.post_scale(1. / scale, 1. / scale);
                let (x, y, w, h, _) = g.layer_space(item.bounds, view, size, g.halo(view.sx)?);
                let packet = Packet(g.parts.iter().map(|v| (v.clone(), t)).collect());
                parts.push(Segment::Paths(
                    Vector(Arc::new(Geometry::Packet(packet))),
                    g.opacity,
                    [x, y, w as i32, h as i32],
                    raw.post_translate(-(x as f32), -(y as f32)),
                    (!g.clips.is_empty()).then_some(scissor),
                ));
            } else {
                let (x, y, raster) = g.isolate(size, view, accent, item.bounds, cache, *id)?;
                retained += raster.pixels.data().len();
                if retained > size[0] as usize * size[1] as usize * 8
                    || raster.pixels.width().max(raster.pixels.height()) > 512
                {
                    return Ok(None);
                }
                parts.push(Segment::Layer(raster, x, y, g.opacity));
            }
        }

        Ok(Some(Visual::Vector(Vector(Arc::new(Geometry::Mixed(
            parts,
        ))))))
    }
}
