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
                    3. * (r * scale).floor() + (x.abs().max(y.abs()) * scale).ceil()
                }
                Effect::ColorMatrix(_) => 0.,
            }
        }
        if pad > 2048. {
            return Err(Error::Surface);
        }
        Ok(pad as u32)
    }
    fn paint(
        &self,
        dest: &mut Pixmap,
        world: Matrix,
        accent: u32,
        bounds: Box2,
        cache: &mut LayerCache,
        id: u64,
    ) -> Result<(), Error> {
        if self.opacity == 0. {
            return Ok(());
        }
        let scale = world.sx;
        let pad = self.halo(scale)?;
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
                dest.width() + 2 * pad,
                dest.height() + 2 * pad,
            )
        };
        if w as u64 * h as u64 > 8_000_000 {
            return Err(Error::Surface);
        }
        let style = sk::PixmapPaint {
            opacity: self.opacity,
            blend_mode: self.blend,
            ..Default::default()
        };
        if compact && let Some(layer) = cache.layers.get(&id) {
            cache.hits += 1;
            dest.draw_pixmap(x, y, layer.as_ref(), &style, Matrix::identity(), None);
            return Ok(());
        }
        let t = world
            .pre_concat(self.transform)
            .post_translate(-(x as f32), -(y as f32));
        let mut group = Pixmap::new(w, h).ok_or(Error::Surface)?;
        for part in &self.parts {
            part.paint_at(&mut group, t, accent);
        }
        for fx in &self.effects {
            apply(&mut group, fx, scale, accent)
        }
        if let Some(((first, rule), tail)) = self.clips.split_first() {
            let mut mask = sk::Mask::new(w, h).ok_or(Error::Surface)?;
            mask.fill_path(first, *rule, true, t);
            for (path, rule) in tail {
                mask.intersect_path(path, *rule, true, t)
            }
            group.apply_mask(&mask);
        }
        dest.draw_pixmap(x, y, group.as_ref(), &style, Matrix::identity(), None);
        if compact && cache.bytes + group.data().len() <= 16 * 1024 * 1024 {
            cache.bytes += group.data().len();
            cache.layers.insert(id, group);
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct LayerCache {
    layers: HashMap<u64, Pixmap>,
    pub(super) bytes: usize,
    pub(super) hits: usize,
}
impl LayerCache {
    pub(super) fn forget(&mut self, id: u64) {
        if let Some(layer) = self.layers.remove(&id) {
            self.bytes -= layer.data().len();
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
        for id in ids {
            let item = &self.items[id];
            item.g
                .paint(&mut target, view, accent, item.bounds, cache, *id)?
        }
        Ok((target, ids.len()))
    }
}
