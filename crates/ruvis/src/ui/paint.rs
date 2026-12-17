use super::*;
use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use resvg::tiny_skia::{self as sk, Transform};
use std::{collections::VecDeque, rc::Rc};
fn solid(ink: Ink, accent: u32) -> u32 {
    (match ink {
        Ink::Rgb(c) => c,
        Ink::Accent => accent,
    }) & 0xffffff
}
impl Default for Fonts {
    fn default() -> Self {
        Self {
            system: None,
            #[cfg(feature = "desktop")]
            pending: None,
            shapes: VecDeque::new(),
            cache: SwashCache::new(),
        }
    }
}
struct Shaped {
    text: String,
    size: f32,
    weight: u16,
    buffer: Rc<Buffer>,
}
pub(super) struct Fonts {
    #[cfg(feature = "desktop")]
    pending: Option<std::thread::JoinHandle<FontSystem>>,
    shapes: VecDeque<Shaped>,
    system: Option<FontSystem>,
    cache: SwashCache,
}
impl Fonts {
    pub(super) fn shape(&mut self, text: &str, size: f32, weight: u16) -> Rc<Buffer> {
        if let Some(hit) = self
            .shapes
            .iter()
            .rev()
            .find(|s| s.size == size && s.weight == weight && s.text == text)
        {
            return Rc::clone(&hit.buffer);
        }
        #[cfg(feature = "desktop")]
        if let Some(job) = self.pending.take() {
            self.system = job.join().ok();
        }
        let system = self.system.get_or_insert_with(FontSystem::new);
        let mut buffer = Buffer::new(system, Metrics::new(size, size * 1.4));
        buffer.set_wrap(system, Wrap::None);
        buffer.set_text(
            system,
            text,
            &Attrs::new().weight(Weight(weight)),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(system, false);
        let buffer = Rc::new(buffer);
        if text.len() <= 256 {
            if self.shapes.len() == 32 {
                self.shapes.pop_front();
            }
            self.shapes.push_back(Shaped {
                text: text.to_owned(),
                size,
                weight,
                buffer: Rc::clone(&buffer),
            });
        }
        buffer
    }
    pub(super) fn measure(&mut self, v: &Visual) -> Size<f32> {
        match v {
            Visual::Text(text, size, w, _) => {
                let buffer = self.shape(text, *size, *w);
                let mut width = 0f32;
                let mut height = 0f32;
                for line in buffer.layout_runs() {
                    width = width.max(line.line_w);
                    height += line.line_height;
                }
                Size {
                    width: width.ceil(),
                    height: height.ceil(),
                }
            }
            Visual::Picture(image) => match image.0.as_ref() {
                Source::Bitmap(p) => Size {
                    width: p.width() as f32,
                    height: p.height() as f32,
                },
                Source::Vector(t) => Size {
                    width: t.size().width(),
                    height: t.size().height(),
                },
            },
            _ => Size::ZERO,
        }
    }
    fn raster(
        &mut self,
        v: &Visual,
        width: u32,
        height: u32,
        scale: f32,
        accent: u32,
    ) -> Result<Pixmap, Error> {
        if u64::from(width) * u64::from(height) > 32_000_000 {
            return Err(Error::Surface);
        }
        let mut layer = Pixmap::new(width, height).ok_or(Error::Surface)?;
        let rgb = |ink: &Ink| {
            let c = match ink {
                Ink::Rgb(c) => *c,
                Ink::Accent => accent,
            };
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        };
        let w = width as f32;
        let h = height as f32;
        match v {
            Visual::Empty => {}
            Visual::Panel(ink, r) => {
                let [red, green, blue] = rgb(ink);
                let mut p = sk::Paint::default();
                p.set_color_rgba8(red, green, blue, 255);
                let r = (r * scale).min(w / 2.).min(h / 2.);
                let mut path = sk::PathBuilder::new();
                path.move_to(r, 0.);
                path.line_to(w - r, 0.);
                let k = r * 0.447715;
                path.cubic_to(w - k, 0., w, k, w, r);
                path.line_to(w, h - r);
                path.cubic_to(w, h - k, w - k, h, w - r, h);
                path.line_to(r, h);
                path.cubic_to(k, h, 0., h - k, 0., h - r);
                path.line_to(0., r);
                path.cubic_to(0., k, k, 0., r, 0.);
                path.close();
                layer.fill_path(
                    &path.finish().ok_or(Error::Surface)?,
                    &p,
                    sk::FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            Visual::Text(text, size, weight, ink) => {
                let [r, g, b] = rgb(ink);
                let buffer = self.shape(text, size * scale, *weight);
                let mut p = sk::Paint {
                    anti_alias: false,
                    ..Default::default()
                };
                buffer.draw(
                    self.system.as_mut().unwrap(),
                    &mut self.cache,
                    Color::rgb(r, g, b),
                    |x, y, w, h, c| {
                        // Swash usually emits one coverage pixel at a time. Avoid
                        // constructing a fill pipeline unless glyphs overlap.
                        if w == 1 && h == 1 && (x as u32) < width && (y as u32) < height {
                            let dst =
                                &mut layer.pixels_mut()[y as usize * width as usize + x as usize];
                            if dst.alpha() == 0 || c.a() == 255 {
                                *dst = sk::ColorU8::from_rgba(c.r(), c.g(), c.b(), c.a())
                                    .premultiply();
                                return;
                            }
                        }
                        p.set_color_rgba8(c.r(), c.g(), c.b(), c.a());
                        if let Some(rect) =
                            sk::Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)
                        {
                            layer.fill_rect(rect, &p, Transform::identity(), None);
                        }
                    },
                );
            }
            Visual::Picture(image) => match image.0.as_ref() {
                Source::Bitmap(p) => layer.draw_pixmap(
                    0,
                    0,
                    p.as_ref(),
                    &sk::PixmapPaint::default(),
                    Transform::from_scale(w / p.width() as f32, h / p.height() as f32),
                    None,
                ),
                Source::Vector(t) => resvg::render(
                    t,
                    Transform::from_scale(w / t.size().width(), h / t.size().height()),
                    &mut layer.as_mut(),
                ),
            },
        }
        Ok(layer)
    }
}
impl Scene {
    /// Start discovery while the native host is opening. Empty windows stay lazy.
    #[cfg(feature = "desktop")]
    pub(crate) fn warm_fonts(&mut self) {
        if self.fonts.system.is_none()
            && self.fonts.pending.is_none()
            && self
                .nodes
                .values()
                .any(|n| matches!(n.visual, Visual::Text(..)) || n.editor.is_some())
        {
            self.fonts.pending = std::thread::Builder::new()
                .name("ruvis-fonts".into())
                .spawn(FontSystem::new)
                .ok();
        }
    }
    /// Count of cached short text layouts and glyph images.
    pub fn text_cache_entries(&self) -> (usize, usize) {
        (self.fonts.shapes.len(), self.fonts.cache.image_cache.len())
    }
    pub(super) fn paint(&mut self, area: Rect, stats: &mut Stats) -> Result<(), Error> {
        let focused = self.focused();
        let stride = self.width as usize;
        let [left, top, right, bottom] = area.edges();
        let base = match self.nodes[&self.root].visual {
            Visual::Panel(ink, 0.)
                if self.nodes[&self.root].editor.is_none()
                    && self.nodes[&self.root]
                        .draw
                        .is_some_and(|d| d.clip.intersection(area) == Some(area)) =>
            {
                Some(solid(ink, self.accent))
            }
            _ => None,
        };
        for y in top..bottom {
            let row = y as usize * stride;
            self.pixels[row + left as usize..row + right as usize].fill(base.unwrap_or(0xffffff));
        }
        for cmd in &self.list {
            let Some(clip) = cmd.clip.intersection(area) else {
                continue;
            };
            let n = self.nodes.get_mut(&cmd.node.1).unwrap();
            if matches!(n.visual, Visual::Empty) && n.editor.is_none() {
                continue;
            }
            if let Visual::Panel(ink, 0.) = n.visual
                && n.editor.is_none()
            {
                if cmd.node.1 != self.root || base.is_none() {
                    let rgb = solid(ink, self.accent);
                    let [l, t, r, b] = clip.edges();
                    for j in t..b {
                        let row = j as usize * stride;
                        self.pixels[row + l as usize..row + r as usize].fill(rgb);
                    }
                }
                stats.painted += 1;
                continue;
            }
            let [x, y, right, bottom] = cmd.bounds.edges();
            let w = right.abs_diff(x);
            let h = bottom.abs_diff(y);
            // A fractional translation can change outward-rounded dimensions
            // by one pixel. Unwrapped text is independent of the clip extent.
            let text = n.editor.is_none() && matches!(n.visual, Visual::Text(..));
            if n.layer.as_ref().is_none_or(|p| {
                if text {
                    p.width() < w || p.height() < h || p.width() - w > 2 || p.height() - h > 2
                } else {
                    p.width() != w || p.height() != h
                }
            }) {
                let pad = u32::from(text && (u64::from(w) + 1) * (u64::from(h) + 1) <= 32_000_000);
                n.layer = Some(self.fonts.raster(
                    &n.visual,
                    w + pad,
                    h + pad,
                    self.scale,
                    self.accent,
                )?);
                if let Some(e) = &mut n.editor {
                    self.fonts.field(
                        n.layer.as_mut().unwrap(),
                        e,
                        self.scale,
                        focused == Some(cmd.node),
                    );
                }
                if self.fonts.cache.image_cache.len() > 1024
                    || matches!(n.visual,Visual::Text(_,size,_,_) if size*self.scale>128.)
                {
                    self.fonts.cache = SwashCache::new();
                }
                stats.rasterized += 1;
            }
            stats.painted += 1;
            let pixmap = n.layer.as_ref().unwrap();
            let w = pixmap.width();
            let layer = pixmap.pixels();
            let [left, top, right, bottom] = clip.edges();
            for j in top..bottom {
                let start = j.abs_diff(y) as usize * w as usize + left.abs_diff(x) as usize;
                let offset = j as usize * stride;
                let dst = &mut self.pixels[offset + left as usize..offset + right as usize];
                for (to, p) in dst.iter_mut().zip(&layer[start..]) {
                    if p.alpha() == 0 {
                        continue;
                    }
                    if p.alpha() == 255 {
                        *to = (u32::from(p.red()) << 16)
                            | (u32::from(p.green()) << 8)
                            | u32::from(p.blue());
                        continue;
                    }
                    let a = 255 - u32::from(p.alpha());
                    let mix =
                        |c: u8, shift: u32| u32::from(c) + (((*to >> shift) & 255) * a + 127) / 255;
                    *to = (mix(p.red(), 16) << 16) | (mix(p.green(), 8) << 8) | mix(p.blue(), 0);
                }
            }
        }
        Ok(())
    }
}

impl Fonts {
    fn field(&mut self, layer: &mut Pixmap, e: &mut Editor, scale: f32, focused: bool) {
        let text = e.display();
        let buf = self.shape(&text, 16. * scale, 400);
        let (caret, selection, pre) = e.geometry();
        let Some(run) = buf.layout_runs().next() else {
            return;
        };
        let at = |i: usize| {
            for g in run.glyphs {
                if i >= g.start && i <= g.end {
                    let count = text[g.start..g.end].chars().count().max(1);
                    let f = text[g.start..i].chars().count() as f32 / count as f32;
                    return g.x + g.w * if g.level.is_rtl() { 1. - f } else { f };
                }
            }
            run.line_w
        };
        let x = at(caret.unwrap_or(pre.end));
        let w = layer.width() as f32;
        let h = layer.height() as f32;
        let pad = 10. * scale;
        let avail = (w - 2. * pad).max(1.);
        e.scroll = e
            .scroll
            .min((run.line_w - avail).max(0.))
            .max(x - avail)
            .min(x)
            .max(0.);
        let left = pad - e.scroll;
        let top = ((h - run.line_height) * 0.5).round();
        e.caret = [
            (left + x).round() as i32,
            top as i32,
            run.line_height.ceil() as i32,
        ];
        let mut paint = sk::Paint {
            anti_alias: false,
            ..Default::default()
        };
        let mut rect = |x: f32, y: f32, w: f32, h: f32, color: Color| {
            if let Some(r) = sk::Rect::from_xywh(x, y, w, h) {
                paint.set_color_rgba8(color.r(), color.g(), color.b(), color.a());
                layer.fill_rect(r, &paint, Transform::identity(), None);
            }
        };
        if focused && !selection.is_empty() {
            let (a, b) = (at(selection.start), at(selection.end));
            rect(
                left + a.min(b),
                top,
                (a - b).abs(),
                run.line_height,
                Color::rgb(193, 210, 255),
            );
        }
        buf.draw(
            self.system.as_mut().unwrap(),
            &mut self.cache,
            Color::rgb(32, 33, 57),
            |x, y, w, h, c| {
                rect(
                    left.round() + x as f32,
                    top + y as f32,
                    w as f32,
                    h as f32,
                    c,
                )
            },
        );
        let ink = Color::rgb(74, 53, 185);
        if !pre.is_empty() {
            let (a, b) = (at(pre.start), at(pre.end));
            rect(
                left + a.min(b),
                top + run.line_height - 2.,
                (a - b).abs(),
                scale.max(1.),
                ink,
            );
        }
        if focused && caret.is_some() {
            rect(left + x, top, scale.max(1.), run.line_height, ink);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn baseline_and_system_fallback() {
        let mut fonts = Fonts::default();
        for size in [16., 32.] {
            let buf = fonts.shape("Hg\u{4e2d}\u{6587}", size, 400);
            let line = buf.layout_runs().next().unwrap();
            assert!(line.line_y > 0. && line.line_y < line.line_height);
            assert!(line.glyphs.len() >= 4);
            let has_cjk = fonts
                .system
                .as_ref()
                .unwrap()
                .db()
                .faces()
                .any(|f| f.families.iter().any(|(name, _)| name == "Microsoft YaHei"));
            if has_cjk {
                assert!(line.glyphs.iter().all(|g| g.glyph_id != 0));
            }
        }
    }
}
