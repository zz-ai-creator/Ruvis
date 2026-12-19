use super::*;
/// Vertical reference for a line of text.
#[derive(Clone, Copy, Default)]
pub enum Baseline {
    /// Font ascent.
    Top,
    /// Halfway between ascent and descent.
    Middle,
    /// Alphabetic baseline.
    #[default]
    Alphabetic,
    /// Font descent.
    Bottom,
}
/// Single-line Parley font selection.
#[derive(Clone)]
pub struct Font {
    /// Font size in user units.
    pub size: f32,
    /// Numeric weight.
    pub weight: u16,
    /// Ordered fallback families.
    pub families: Vec<String>,
    /// Horizontal anchor.
    pub align: TextAlign,
    /// Vertical anchor.
    pub baseline: Baseline,
}
impl Default for Font {
    fn default() -> Self {
        Self {
            size: 10.,
            weight: 400,
            families: Vec::new(),
            align: TextAlign::Left,
            baseline: Baseline::Alphabetic,
        }
    }
}
/// Untransformed text measurements.
#[derive(Clone, Copy, Default, Debug)]
pub struct Metrics {
    /// Shaped advance.
    pub width: f32,
    /// Maximum font ascent.
    pub ascent: f32,
    /// Maximum font descent.
    pub descent: f32,
    /// Ink bounds relative to the supplied anchor, as x, y, width, height.
    /// Includes horizontal reconstruction support at unit scale. Use
    /// `text_path` for the exact geometric bounds without filtering.
    pub ink: Option<Box4>,
}
fn strike_cache<'a>(
    slot: &'a mut Option<Box<text::GlyphCache>>,
    line: Option<&Stroke>,
) -> Option<&'a mut text::GlyphCache> {
    let cache = slot.get_or_insert_with(|| {
        let mut cache = Box::new(text::GlyphCache::new());
        cache.unhinted = true;
        cache
    });
    if let Some(line) = line {
        use swash::zeno::{Join, Stroke};
        if line.dash.is_some()
            || !(0. < line.width
                && line.width <= 16.
                && line.miter_limit > 0.
                && line.miter_limit <= 16.)
        {
            return None;
        }
        let join = match line.line_join {
            LineJoin::Round => Join::Round,
            LineJoin::Bevel => Join::Bevel,
            LineJoin::Miter => Join::Miter,
            _ => return None,
        };
        let mut style = Stroke::new(line.width);
        style.join(join).miter_limit(line.miter_limit);
        if !cache.stroke.is_some_and(|s| {
            s.width == style.width && s.join == style.join && s.miter_limit == style.miter_limit
        }) {
            cache.image_cache.clear();
            cache.stroke = Some(style);
        }
    }
    Some(cache)
}
impl Canvas2D {
    /// Register font data with this context, including on browser targets.
    pub fn register_font(&mut self, family: &str, bytes: Vec<u8>) -> Result<(), Error> {
        self.fonts
            .get_or_insert_with(text::FontSystem::new)
            .register(family, bytes)
    }
    fn lettering(
        &mut self,
        value: &str,
        [x, y]: P,
        paint: bool,
        fill: bool,
    ) -> (Metrics, Option<Path>) {
        let f = &self.state.font;
        let mut m = Metrics::default();
        if !(0. < f.size && f.size <= 65536.) || value.is_empty() {
            return (m, None);
        }
        let fs = self.fonts.get_or_insert_with(text::FontSystem::new);
        fs.optical_sizing = true;
        let buffer = fs.shape(
            &value.replace(['\n', '\r', '\t', '\u{c}'], " "),
            f.size,
            f.weight,
            &TextStyle {
                families: f.families.clone(),
                ..Default::default()
            },
            None,
        );
        let Some(line) = buffer.lines.first() else {
            return (m, None);
        };
        m.width = line.line_w;
        m.ascent = line.max_ascent;
        m.descent = line.max_descent;
        let dx = x - match f.align {
            TextAlign::Left => 0.,
            TextAlign::Center => m.width / 2.,
            TextAlign::Right => m.width,
        };
        let dy = y + match f.baseline {
            Baseline::Top => m.ascent,
            Baseline::Middle => (m.ascent - m.descent) / 2.,
            Baseline::Alphabetic => 0.,
            Baseline::Bottom => -m.descent,
        };
        let t = self.state.transform;
        let stroke = if fill { None } else { Some(&self.state.line) };
        if paint
            && self.state.text_masks
            && self
                .recording
                .as_ref()
                .is_none_or(|r| r.advanced || r.raster)
            && t.sx == 1.
            && t.sy == 1.
            && t.kx == 0.
            && t.ky == 0.
            && f.size <= 96.
            && line.glyphs.len() <= 256
            && let Brush::Solid(color) = (if fill {
                &self.state.fill
            } else {
                &self.state.stroke
            })
            && color[3] == 255
            && let Some(cache) = strike_cache(&mut self.strikes[usize::from(!fill)], stroke)
            && let Some((pix, [left, top])) =
                cache.solid_run(fs, line, [dx + t.tx, dy + t.ty], *color)
        {
            let image = Image(Arc::new(Source::Bitmap(pix)));
            let [w, h] = image.intrinsic_size();
            let rect = sk::Rect::from_xywh(left, top, w, h).expect("bounded glyph run");
            let path = PathBuilder::from_rect(rect);
            let transform = Matrix::from_translate(left, top);
            if !self.record_image(&path, &image, transform) {
                self.image_layer(&path, &image, transform)
                    .expect("valid glyph bitmap");
            }
            return (m, None);
        }
        let mut run = coverage::StrikeRun::default();
        if paint
            && (fill
                || (self.state.line.dash.is_none()
                    && self.state.line.width > 0.
                    && self.state.line.width <= 16.
                    && self.state.line.miter_limit > 0.
                    && self.state.line.miter_limit <= 16.))
            && !self.state.text_masks
            && self
                .recording
                .as_ref()
                .is_none_or(|r| r.advanced || r.raster)
            && t.sx == 1.
            && t.sy == 1.
            && t.kx == 0.
            && t.ky == 0.
            && f.size <= 96.
            && line.glyphs.len() <= 256
            && self.state.alpha == 1.
            && self.state.composite == BlendMode::SourceOver
            && self.state.shadow.is_none()
            && self.state.clip.is_none()
            && self.state.filters.is_empty()
            && let Brush::Solid(color) = (if fill {
                &self.state.fill
            } else {
                &self.state.stroke
            })
            && color[3] == 255
            && let Some(path) = line
                .glyphs
                .iter()
                .try_fold(PathBuilder::new(), |mut builder, g| {
                    let face = &fs.faces[g.font_id];
                    let outline = text::design::instance(
                        face.data.data.data(),
                        face.data.index,
                        g.glyph_id,
                        &face.coords,
                        f.size,
                        fill,
                    )?;
                    let outline = if fill {
                        outline
                    } else {
                        outline.stroke(&self.state.line, 1.)?
                    };
                    let x = text::strike_x(dx + t.tx + g.x);
                    let y = (dy + t.ty - g.y + 0.5).floor();
                    // Keep the integer offset out of glyph quantization.
                    let base = x.floor();
                    let phase = x - base;
                    let offset = if fill {
                        text::fill_phase((phase * 4.) as u8)
                    } else {
                        phase
                    };
                    let local = outline.transform(Matrix::from_translate(offset, 0.))?;
                    run.push(&local, [base as i32, y as i32], *color, !fill)?;
                    builder.push_path(&local.transform(Matrix::from_translate(base, y))?);
                    Some(builder)
                })
                .and_then(PathBuilder::finish)
        {
            self.draw_strike(&path, run, *color);
            return (m, None);
        }
        let mut path = PathBuilder::new();
        let mut context = swash::scale::ScaleContext::new();
        for g in &line.glyphs {
            let face = &fs.faces[g.font_id];
            let mut scaler = context
                .builder(face.font())
                .size(f.size)
                .normalized_coords(&face.coords)
                .build();
            let Some(outline) = scaler.scale_outline(g.glyph_id) else {
                continue;
            };
            let (mut u, mut v) = (dx + g.x, dy - g.y);
            // Quantize glyph origins in backing space, never the pen advance
            // or the untransformed ink bounds returned by measure_text.
            let t = self.state.transform;
            if paint && t.sx == 1. && t.sy == 1. && t.kx == 0. && t.ky == 0. {
                u = text::strike_x(u + t.tx) - t.tx;
                v = (v + t.ty + 0.5).floor() - t.ty;
            }
            text::append_outline(&mut path, &outline, [u, v], -1.);
        }
        let path = path.finish();
        m.ink = path
            .as_ref()
            .and_then(|p| p.compute_tight_bounds())
            .map(|r| {
                // The outer windows reach two samples beyond the pixel cell.
                // This extent is independent of the current backing transform.
                let support = if f.size <= 96. && line.glyphs.len() <= 256 {
                    2. / 6.
                } else {
                    0.
                };
                [
                    r.x() - x - support,
                    r.y() - y,
                    r.width() + 2. * support,
                    r.height(),
                ]
            });
        (m, path)
    }
    /// Measure shaped text without changing pixels or the current path.
    pub fn measure_text(&mut self, value: &str) -> Metrics {
        self.lettering(value, [0., 0.], false, false).0
    }
    /// Return the shaped outline in user coordinates for reuse with
    /// [Vector::path] or retained drawing. The current transform and
    /// raster strike phase do not affect the returned geometry.
    pub fn text_path(&mut self, value: &str, at: [f32; 2]) -> Option<Path> {
        self.lettering(value, at, false, false).1
    }
    /// Fill glyphs with the current brush.
    pub fn fill_text(&mut self, value: &str, at: P) {
        if let Some(path) = self.lettering(value, at, true, true).1 {
            self.fill_path(&path, FillRule::Winding)
        }
    }
    /// Stroke glyph outlines using the active line style.
    pub fn stroke_text(&mut self, value: &str, at: P) {
        if let Some(path) = self.lettering(value, at, true, false).1 {
            self.stroke_path(&path)
        }
    }
}
