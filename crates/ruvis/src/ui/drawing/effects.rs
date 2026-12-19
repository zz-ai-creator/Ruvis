//! Isolated premultiplied layers. Halo pixels come from the full source geometry.
use super::*;
fn pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, vertical: bool) {
    let (lines, len, step, stride) = if vertical {
        (w, h, w * 4, 4)
    } else {
        (h, w, 4, w * 4)
    };
    let count = (2 * r + 1) as u32;
    for line in 0..lines {
        let start = line * stride;
        let mut sum = [0u32; 4];
        for i in 0..r.min(len) {
            for k in 0..4 {
                sum[k] += src[start + i * step + k] as u32;
            }
        }
        for i in 0..len {
            for k in 0..4 {
                if i + r < len {
                    sum[k] += src[start + (i + r) * step + k] as u32
                }
                if i > r {
                    sum[k] -= src[start + (i - r - 1) * step + k] as u32
                }
                dst[start + i * step + k] = ((sum[k] + count / 2) / count) as u8;
            }
        }
    }
}
fn blur(layer: &mut Pixmap, r: usize) {
    if r == 0 {
        return;
    }
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let mut tmp = std::vec![0;layer.data().len()];
    for _ in 0..3 {
        pass(layer.data(), &mut tmp, w, h, r, false);
        pass(&tmp, layer.data_mut(), w, h, r, true);
    }
}
fn rgba(ink: Ink, accent: u32) -> [u8; 4] {
    let c = paint::solid(ink, accent);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, paint::alpha(ink)]
}
fn matrix(layer: &mut Pixmap, m: &[f32; 20]) {
    for pixel in layer.data_mut().as_chunks_mut::<4>().0 {
        if pixel[3] == 0 {
            continue;
        }
        let a = pixel[3] as f32;
        let input = [
            pixel[0] as f32 / a,
            pixel[1] as f32 / a,
            pixel[2] as f32 / a,
            a / 255.,
            1.,
        ];
        let component = |row: usize| {
            m[5 * row..5 * row + 5]
                .iter()
                .zip(input)
                .map(|(x, y)| x * y)
                .sum::<f32>()
                .clamp(0., 1.)
        };
        pixel[3] = (component(3) * 255.).round() as u8;
        for i in 0..3 {
            pixel[i] = (component(i) * pixel[3] as f32).round() as u8
        }
    }
}
pub(in crate::ui) fn apply(layer: &mut Pixmap, fx: &Effect, scale: f32, accent: u32) {
    match *fx {
        Effect::Blur(r) => blur(layer, (r * scale) as usize),
        Effect::ColorMatrix(ref m) => matrix(layer, m),
        Effect::Shadow([x, y], r, ink) => {
            let original = layer.clone();
            let color = rgba(ink, accent);
            let w = layer.width() as i32;
            let h = layer.height() as i32;
            let dx = (x * scale).round() as i32;
            let dy = (y * scale).round() as i32;
            layer.data_mut().fill(0);
            for (i, pixel) in layer
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let x = i as i32 % w - dx;
                let y = i as i32 / w - dy;
                if (0..w).contains(&x) && (0..h).contains(&y) {
                    let a = (original.data()[4 * (y * w + x) as usize + 3] as u32
                        * color[3] as u32
                        + 127)
                        / 255;
                    for k in 0..3 {
                        pixel[k] = ((a * color[k] as u32 + 127) / 255) as u8
                    }
                    pixel[3] = a as u8
                }
            }
            blur(layer, (r * scale) as usize);
            layer.draw_pixmap(
                0,
                0,
                original.as_ref(),
                &Default::default(),
                Matrix::identity(),
                None,
            )
        }
    }
}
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
            dest.draw_pixmap(x, y, layer.as_ref(), &style, Matrix::identity(), None);
            return Ok(());
        }
        let t = world
            .pre_concat(self.transform)
            .post_translate(-(x as f32), -(y as f32));
        let mut group = Pixmap::new(w, h).ok_or(Error::Surface)?;
        for part in &self.parts {
            for shape in part.shapes() {
                let [r, g, b, a] = rgba(shape.ink, accent);
                let mut ink = sk::Paint::default();
                ink.set_color_rgba8(r, g, b, a);
                group.fill_path(&shape.path, &ink, shape.rule, t, None);
            }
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
    bytes: usize,
}
impl Drawing {
    pub(super) fn render_tile(
        &self,
        view: Matrix,
        size: [u32; 2],
        accent: u32,
        cache: &mut LayerCache,
    ) -> Result<(Pixmap, usize), Error> {
        let [w, h] = size;
        let mut target = Pixmap::new(w, h).ok_or(Error::Surface)?;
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
        for id in &ids {
            let item = &self.items[id];
            item.g
                .paint(&mut target, view, accent, item.bounds, cache, *id)?
        }
        Ok((target, ids.len()))
    }
}
