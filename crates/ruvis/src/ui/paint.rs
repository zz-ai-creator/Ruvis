use super::*;
use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use resvg::tiny_skia::{self as sk, Transform};
impl Default for Fonts {
    fn default() -> Self {
        Self {
            system: None,
            cache: SwashCache::new(),
        }
    }
}
pub(super) struct Fonts {
    system: Option<FontSystem>,
    cache: SwashCache,
}
impl Fonts {
    pub(super) fn shape(&mut self, text: &str, size: f32, weight: u16) -> Buffer {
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
    pub(super) fn paint(&mut self, area: Rect, stats: &mut Stats) -> Result<(), Error> {
        let focused = self.focused();
        let stride = self.width as usize;
        let [left, top, right, bottom] = area.edges();
        for y in top..bottom {
            let row = y as usize * stride;
            self.pixels[row + left as usize..row + right as usize].fill(0xffffff);
        }
        for cmd in &self.list {
            let Some(clip) = cmd.clip.intersection(area) else {
                continue;
            };
            let n = self.nodes.get_mut(&cmd.node.1).unwrap();
            if matches!(n.visual, Visual::Empty) && n.editor.is_none() {
                continue;
            }
            let [x, y, right, bottom] = cmd.bounds.edges();
            let w = right.abs_diff(x);
            let h = bottom.abs_diff(y);
            if n.layer
                .as_ref()
                .is_none_or(|p| p.width() != w || p.height() != h)
            {
                n.layer = Some(
                    self.fonts
                        .raster(&n.visual, w, h, self.scale, self.accent)?,
                );
                if let Some(e) = &mut n.editor {
                    self.fonts.field(
                        n.layer.as_mut().unwrap(),
                        e,
                        self.scale,
                        focused == Some(cmd.node),
                    );
                }
                stats.rasterized += 1;
            }
            stats.painted += 1;
            let layer = n.layer.as_ref().unwrap().pixels();
            let [left, top, right, bottom] = clip.edges();
            for j in top..bottom {
                let start = j.abs_diff(y) as usize * w as usize + left.abs_diff(x) as usize;
                let offset = j as usize * stride;
                let dst = &mut self.pixels[offset + left as usize..offset + right as usize];
                for (to, p) in dst.iter_mut().zip(&layer[start..]) {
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
