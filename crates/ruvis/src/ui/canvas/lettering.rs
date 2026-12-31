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
/// Single-line Skia font selection.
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
impl Canvas2D {
    /// Register font data with this context, including on browser targets.
    pub fn register_font(&mut self, family: &str, face: &crate::ui::Typeface) -> Result<(), Error> {
        self.fonts
            .get_or_insert_with(text::FontSystem::new)
            .register(family, face)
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
        if paint
            && t.sx == 1.
            && t.sy == 1.
            && t.kx == 0.
            && t.ky == 0.
            && f.size <= 96.
            && self.state.alpha == 1.
            && self.state.clip_paths.is_empty()
            && self.state.filters.is_empty()
            && self.state.shadow.is_none()
            && self.state.composite == BlendMode::SourceOver
            && self
                .recording
                .as_ref()
                .is_none_or(|r| r.advanced || r.raster)
            && let Brush::Solid(color) = if fill {
                &self.state.fill
            } else {
                &self.state.stroke
            }
            && color[3] == 255
            && let Some(run) = skia_cpu::CanvasGlyphs::build(
                fs,
                line,
                [dx + t.tx, dy + t.ty],
                *color,
                (!fill).then_some(&self.state.line),
            )
            && let Some(rect) = run.bounds()
        {
            let bounds = PathBuilder::from_rect(rect);
            if self.state.text_masks {
                let placement = Matrix::from_translate(rect.left(), rect.top());
                if let Some(mut pix) = Pixmap::new(rect.width() as u32, rect.height() as u32)
                    && skia_cpu::on_pixmap(&mut pix, |c| {
                        c.translate((-rect.left(), -rect.top()));
                        run.draw(c);
                    })
                {
                    let image = Image(Arc::new(Source::Bitmap(pix)));
                    if self.record_image(&bounds, &image, placement)
                        || self.image_layer(&bounds, &image, placement).is_ok()
                    {
                        return (m, None);
                    }
                }
            }
            if !self.record_glyphs(&bounds, &run) {
                self.materialize();
                if skia_cpu::on_pixmap(&mut self.pixels, |c| run.draw(c)) {
                    self.resources.update(|s| s.skia_paths += 1);
                }
            }
            return (m, None);
        }
        let mut path = PathBuilder::new();
        for run in line.glyphs.chunk_by(|a, b| a.font_id == b.font_id) {
            let face = &fs.faces[run[0].font_id];
            let font = skia_cpu::outline_font(face, f.size);
            for g in run {
                let (mut u, mut v) = (dx + g.x, dy + g.y);
                // Quantize glyph origins in backing space, never the pen advance
                // or the untransformed ink bounds returned by measure_text.
                let t = self.state.transform;
                if paint && t.sx == 1. && t.sy == 1. && t.kx == 0. && t.ky == 0. {
                    u = text::strike_x(u + t.tx) - t.tx;
                    v = (v + t.ty + 0.5).floor() - t.ty;
                }
                if let Some(outline) = skia_cpu::glyph_path(&font, g.glyph_id, u, v) {
                    path.push_path(&outline);
                }
            }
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
                    r.left() - x - support,
                    r.top() - y,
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
