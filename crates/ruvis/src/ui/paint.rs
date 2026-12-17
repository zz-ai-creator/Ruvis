use super::*;
use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use resvg::tiny_skia::{self as sk, Transform};
use std::{collections::VecDeque, rc::Rc};
fn solid(ink: Ink, accent: u32) -> u32 {
    (match ink {
        Ink::Rgb(c) => c,
        Ink::Rgba(c) => c >> 8,
        Ink::Accent => accent,
    }) & 0xffffff
}
fn alpha(ink: Ink) -> u8 {
    if let Ink::Rgba(v) = ink { v as u8 } else { 255 }
}
pub(super) fn mix_ink(a: Ink, b: Ink, t: f32, accent: u32) -> Ink {
    let t = t.clamp(0., 1.);
    let x = alpha(a) as f32 * (1. - t);
    let y = alpha(b) as f32 * t;
    let total = x + y;
    if total == 0. {
        return Ink::Rgba(0);
    }
    let (a, b) = (solid(a, accent), solid(b, accent));
    let c = |shift: u32| {
        ((((a >> shift) & 255) as f32 * x + ((b >> shift) & 255) as f32 * y) / total).round() as u32
    };
    Ink::Rgba(c(16) << 24 | c(8) << 16 | c(0) << 8 | total.round() as u32)
}
impl LinearGradient {
    fn sample(self, rect: Rect, x: f32, y: f32, accent: u32) -> Ink {
        let [l, t, r, b] = rect.edges().map(|v| v as f32);
        let (w, h) = (r - l, b - t);
        let (dx, dy) = (
            (self.end[0] - self.start[0]) * w,
            (self.end[1] - self.start[1]) * h,
        );
        let u = ((x - l - self.start[0] * w) * dx + (y - t - self.start[1] * h) * dy)
            / (dx * dx + dy * dy);
        if alpha(self.from) == 255 && alpha(self.to) == 255 {
            let a = solid(self.from, accent);
            let b = solid(self.to, accent);
            let t = u.clamp(0., 1.);
            let channel = |shift: u32| {
                let from = ((a >> shift) & 255) as f32;
                let to = ((b >> shift) & 255) as f32;
                (from + (to - from) * t + 0.5) as u32
            };
            return Ink::Rgb(channel(16) << 16 | channel(8) << 8 | channel(0));
        }
        mix_ink(self.from, self.to, u, accent)
    }
}
struct Group {
    end: usize,
    focus: bool,
    backdrop: Option<(Rect, Vec<u32>, f32)>,
}
fn blend(dst: &mut u32, ink: Ink, accent: u32, coverage: f32) {
    if coverage == 1. && alpha(ink) == 255 {
        *dst = solid(ink, accent);
        return;
    }
    let a = (alpha(ink) as f32 * coverage).round() as u32;
    if a == 0 {
        return;
    }
    let c = solid(ink, accent);
    let ch =
        |shift: u32| (((c >> shift) & 255) * a + ((*dst >> shift) & 255) * (255 - a) + 127) / 255;
    *dst = (ch(16) << 16) | (ch(8) << 8) | ch(0);
}
// Signed distance to a rounded box, evaluated at pixel centers.
fn distance(b: Rect, radii: [f32; 4], x: f32, y: f32) -> f32 {
    let [l, t, r, d] = b.edges().map(|v| v as f32);
    let (w, h) = ((r - l) * 0.5, (d - t) * 0.5);
    let (x, y) = (x - l - w, y - t - h);
    let radius = radii[match (x < 0., y < 0.) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        _ => 3,
    }]
    .min(w)
    .min(h);
    let (a, b) = (x.abs() - w + radius, y.abs() - h + radius);
    a.max(b).min(0.) + (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() - radius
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
    style: TextStyle,
    width: Option<f32>,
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
        self.styled(text, size, weight, &TextStyle::default(), None)
    }
    fn styled(
        &mut self,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Rc<Buffer> {
        if let Some(hit) = self.shapes.iter().rev().find(|s| {
            s.size == size
                && s.weight == weight
                && s.text == text
                && s.style == *style
                && s.width == width
        }) {
            return Rc::clone(&hit.buffer);
        }
        #[cfg(feature = "desktop")]
        if let Some(job) = self.pending.take() {
            self.system = job.join().ok();
        }
        let system = self.system.get_or_insert_with(FontSystem::new);
        use cosmic_text::{Align, Family};
        use unicode_segmentation::UnicodeSegmentation;
        let family = style
            .families
            .iter()
            .find_map(|name| {
                Some(match name.as_str() {
                    "sans-serif" => Family::SansSerif,
                    "serif" => Family::Serif,
                    "monospace" => Family::Monospace,
                    _ => {
                        system
                            .db()
                            .faces()
                            .flat_map(|f| f.families.iter())
                            .find(|(n, _)| n == name)?;
                        return Some(Family::Name(name));
                    }
                })
            })
            .unwrap_or(Family::SansSerif);
        let attrs = Attrs::new().weight(Weight(weight)).family(family);
        let mut build = |value: &str| {
            let mut b = Buffer::new(
                system,
                Metrics::new(size, style.line_height.unwrap_or(size * 1.4)),
            );
            b.set_wrap(
                system,
                if style.wrap {
                    Wrap::WordOrGlyph
                } else {
                    Wrap::None
                },
            );
            b.set_size(system, width, None);
            let align = match style.align {
                TextAlign::Left => Align::Left,
                TextAlign::Center => Align::Center,
                TextAlign::Right => Align::Right,
            };
            b.set_text(
                system,
                value,
                &attrs,
                Shaping::Advanced,
                width.map(|_| align),
            );
            b.shape_until_scroll(system, false);
            b
        };
        let line = if style.ellipsis {
            text.lines().next().unwrap_or("")
        } else {
            text
        };
        let mut buffer = build(line);
        if let Some(limit) = width.filter(|_| style.ellipsis) {
            let fits = |b: &Buffer| b.layout_runs().all(|r| r.line_w <= limit);
            if !fits(&buffer) {
                let ends: Vec<_> = line.grapheme_indices(true).map(|(i, _)| i).collect();
                let candidate = |i: usize| format!("{}…", &line[..i]);
                let count = ends.partition_point(|&i| fits(&build(&candidate(i))));
                buffer = if count == 0 {
                    build("")
                } else {
                    build(&candidate(ends[count - 1]))
                };
            }
        }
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
                style: style.clone(),
                width,
            });
        }
        buffer
    }
    pub(super) fn measure_text(
        &mut self,
        text: &str,
        size: f32,
        weight: u16,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Size<f32> {
        let buffer = self.styled(text, size, weight, style, width);
        let mut m = Size::<f32>::ZERO;
        for line in buffer.layout_runs() {
            m.width = m.width.max(line.line_w);
            m.height += line.line_height;
        }
        m.map(f32::ceil)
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
        node: &Node,
        width: u32,
        height: u32,
        scale: f32,
        accent: u32,
    ) -> Result<Pixmap, Error> {
        if u64::from(width) * u64::from(height) > 32_000_000 {
            return Err(Error::Surface);
        }
        let v = &node.visual;
        let mut layer = Pixmap::new(width, height).ok_or(Error::Surface)?;
        let rgb = |ink: &Ink| {
            let c = match ink {
                Ink::Rgb(c) => *c,
                Ink::Rgba(c) => c >> 8,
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
                p.set_color_rgba8(red, green, blue, alpha(*ink));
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
                let mut style = node.text_style.clone();
                style.line_height = style.line_height.map(|v| v * scale);
                let limit = (style != TextStyle::default()).then_some(w);
                let buffer = self.styled(text, size * scale, *weight, &style, limit);
                let mut p = sk::Paint {
                    anti_alias: false,
                    ..Default::default()
                };
                buffer.draw(
                    self.system.as_mut().unwrap(),
                    &mut self.cache,
                    Color::rgb(r, g, b),
                    |x, y, w, h, c| {
                        // Apply ink opacity to both glyph masks and color glyphs.
                        let a = ((u16::from(c.a()) * u16::from(alpha(*ink)) + 127) / 255) as u8;
                        let c = Color::rgba(c.r(), c.g(), c.b(), a);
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
                if alpha(ink) == 255
                    && self.nodes[&self.root].gradient.is_none()
                    && self.nodes[&self.root].opacity == 1.
                    && !self.nodes[&self.root].transformed
                    && self.nodes[&self.root].decoration == Decoration::default()
                    && self.nodes[&self.root].editor.is_none()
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
        let mut ancestors = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        let mut bytes = 0;
        for index in 0..=self.list.len() {
            while groups
                .last()
                .is_some_and(|g| g.end <= index || index == self.list.len())
            {
                let g = groups.pop().unwrap();
                if g.focus {
                    self.paint_focus(area)
                }
                if let Some((rect, back, opacity)) = g.backdrop {
                    let [l, t, r, b] = rect.edges();
                    bytes -= back.len() * 4;
                    let mut old = back.into_iter();
                    for j in t..b {
                        let row = j as usize * stride;
                        for dst in &mut self.pixels[row + l as usize..row + r as usize] {
                            let foreground = *dst;
                            *dst = old.next().unwrap();
                            blend(dst, Ink::Rgb(foreground), self.accent, opacity);
                        }
                    }
                }
            }
            let Some(&cmd) = self.list.get(index) else {
                break;
            };
            let node = &self.nodes[&cmd.node.1];
            let local = node.local.unwrap();
            let transformed = node.transformed;
            let focus = focused == Some(cmd.node);
            if focus || node.opacity < 1. {
                let region = node
                    .shadow_clip
                    .map_or(cmd.clip, |r| r.bounding_box(cmd.clip));
                let backdrop = if node.opacity < 1.
                    && let Some(rect) = region.intersection(area)
                {
                    let [l, t, r, b] = rect.edges();
                    let count = (r - l) as usize * (b - t) as usize;
                    bytes += count * 4;
                    if bytes > 128_000_000 {
                        return Err(Error::Surface);
                    }
                    stats.composition_bytes = stats.composition_bytes.max(bytes);
                    let mut back = Vec::with_capacity(count);
                    for j in t..b {
                        let row = j as usize * stride;
                        back.extend_from_slice(&self.pixels[row + l as usize..row + r as usize]);
                    }
                    Some((rect, back, node.opacity))
                } else {
                    None
                };
                groups.push(Group {
                    end: node.end,
                    focus,
                    backdrop,
                });
            }
            ancestors.clear();
            if transformed {
                let mut parent = self.layout.parent(cmd.node.1);
                while let Some(id) = parent {
                    let a = &self.nodes[&id];
                    if !a.transformed {
                        break;
                    }
                    ancestors.push((a.inverse, a.local.unwrap().edges().map(|x| x as f32)));
                    parent = self.layout.parent(id)
                }
            }
            let inverse = node.inverse;
            let [ll, tt, rr, bb] = local.edges().map(|x| x as f32);
            let sample = |x: i32, y: i32, shadow: bool| {
                let world = sk::Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
                if !transformed {
                    return Some(world);
                }
                let mut p = world;
                inverse.map_point(&mut p);
                if !shadow && (!(ll..rr).contains(&p.x) || !(tt..bb).contains(&p.y)) {
                    return None;
                }
                for &(matrix, [l, t, r, b]) in &ancestors {
                    let mut q = world;
                    matrix.map_point(&mut q);
                    if !(l..r).contains(&q.x) || !(t..b).contains(&q.y) {
                        return None;
                    }
                }
                Some(p)
            };
            if let Some(sh) = node.decoration.shadow
                && let Some(region) = node.shadow_clip.and_then(|r| r.intersection(area))
            {
                let radii = node.decoration.radii.map(|v| v * self.scale);
                let [l, t, r, b] = region.edges();
                for y in t..b {
                    for x in l..r {
                        let Some(p) = sample(x, y, true) else {
                            continue;
                        };
                        let (px, py) = (p.x, p.y);
                        if distance(local, radii, px, py) < 0. {
                            continue;
                        }
                        let d =
                            distance(local, radii, px - sh.x * self.scale, py - sh.y * self.scale)
                                - sh.spread * self.scale;
                        let a = (0.5 - d / (2. * sh.blur * self.scale).max(1.)).clamp(0., 1.);
                        blend(
                            &mut self.pixels[y as usize * stride + x as usize],
                            sh.color,
                            self.accent,
                            a * a * (3. - 2. * a),
                        );
                    }
                }
            }
            let Some(clip) = cmd.clip.intersection(area) else {
                continue;
            };
            let n = node;
            if matches!(n.visual, Visual::Empty) && n.editor.is_none() {
                continue;
            }
            if let Visual::Panel(ink, radius) = n.visual
                && n.editor.is_none()
                && (n.decoration != Decoration::default()
                    || alpha(ink) != 255
                    || transformed
                    || n.gradient.is_some())
            {
                let [l, t, r, b] = clip.edges();
                let radii = if n.decoration.radii == [0.; 4] {
                    [radius * self.scale; 4]
                } else {
                    n.decoration.radii.map(|v| v * self.scale)
                };
                let stroke = self.layout.layout(cmd.node.1).unwrap().border.left * self.scale;
                for y in t..b {
                    for x in l..r {
                        let Some(p) = sample(x, y, false) else {
                            continue;
                        };
                        let ink = n
                            .gradient
                            .map_or(ink, |g| g.sample(local, p.x, p.y, self.accent));
                        if radii == [0.; 4] && n.decoration.border.is_none() {
                            blend(
                                &mut self.pixels[y as usize * stride + x as usize],
                                ink,
                                self.accent,
                                1.,
                            );
                            continue;
                        }
                        let d = distance(local, radii, p.x, p.y);
                        let dst = &mut self.pixels[y as usize * stride + x as usize];
                        blend(dst, ink, self.accent, (0.5 - d).clamp(0., 1.));
                        if let Some(color) = n.decoration.border
                            && stroke > 0.
                        {
                            blend(
                                dst,
                                color,
                                self.accent,
                                (0.5 - d).clamp(0., 1.) - (0.5 - d - stroke).clamp(0., 1.),
                            );
                        }
                    }
                }
                stats.painted += 1;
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
            let n = self.nodes.get_mut(&cmd.node.1).unwrap();
            let [x, y, right, bottom] = local.edges();
            let w = right.abs_diff(x);
            let h = bottom.abs_diff(y);
            // A fractional translation can change outward-rounded dimensions
            // by one pixel. Unwrapped text is independent of the clip extent.
            let text = n.text_style == TextStyle::default()
                && n.editor.is_none()
                && matches!(n.visual, Visual::Text(..));
            if n.layer.as_ref().is_none_or(|p| {
                if text {
                    p.width() < w || p.height() < h || p.width() - w > 2 || p.height() - h > 2
                } else {
                    p.width() != w || p.height() != h
                }
            }) {
                let pad = u32::from(text && (u64::from(w) + 1) * (u64::from(h) + 1) <= 32_000_000);
                n.layer = Some(
                    self.fonts
                        .raster(n, w + pad, h + pad, self.scale, self.accent)?,
                );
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
            let pixmap = self.nodes[&cmd.node.1].layer.as_ref().unwrap();
            let w = pixmap.width();
            let layer = pixmap.pixels();
            let [left, top, right, bottom] = clip.edges();
            if transformed {
                for j in top..bottom {
                    for i in left..right {
                        let Some(p) = sample(i, j, false) else {
                            continue;
                        };
                        let offset = (p.y.floor() as i32).abs_diff(y) as usize * w as usize
                            + (p.x.floor() as i32).abs_diff(x) as usize;
                        let c = layer[offset].demultiply();
                        let ink = Ink::Rgba(u32::from_be_bytes([
                            c.red(),
                            c.green(),
                            c.blue(),
                            c.alpha(),
                        ]));
                        blend(
                            &mut self.pixels[j as usize * stride + i as usize],
                            ink,
                            self.accent,
                            1.,
                        );
                    }
                }
                continue;
            }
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
