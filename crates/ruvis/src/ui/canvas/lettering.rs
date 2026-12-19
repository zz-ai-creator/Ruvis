use super::*;
use swash::zeno::{Command, PathData};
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
    /// Outline bounds relative to the supplied anchor, as x, y, width, height.
    pub ink: Option<Box4>,
}
impl Canvas2D {
    /// Register font data with this context, including on browser targets.
    pub fn register_font(&mut self, family: &str, bytes: Vec<u8>) -> Result<(), Error> {
        self.fonts
            .get_or_insert_with(text::FontSystem::new)
            .register(family, bytes)
    }
    fn lettering(&mut self, value: &str, [x, y]: P) -> (Metrics, Option<Path>) {
        let f = &self.state.font;
        let mut m = Metrics::default();
        if !(0. < f.size && f.size <= 65536.) || value.is_empty() {
            return (m, None);
        }
        let fs = self.fonts.get_or_insert_with(text::FontSystem::new);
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
            let (u, v) = (dx + g.x, dy - g.y);
            for command in outline.path().commands() {
                match command {
                    Command::MoveTo(p) => path.move_to(u + p.x, v - p.y),
                    Command::LineTo(p) => path.line_to(u + p.x, v - p.y),
                    Command::QuadTo(a, b) => path.quad_to(u + a.x, v - a.y, u + b.x, v - b.y),
                    Command::CurveTo(a, b, c) => {
                        path.cubic_to(u + a.x, v - a.y, u + b.x, v - b.y, u + c.x, v - c.y)
                    }
                    Command::Close => path.close(),
                }
            }
        }
        let path = path.finish();
        m.ink = path
            .as_ref()
            .and_then(|p| p.compute_tight_bounds())
            .map(|r| [r.x() - x, r.y() - y, r.width(), r.height()]);
        (m, path)
    }
    /// Measure shaped text without changing pixels or the current path.
    pub fn measure_text(&mut self, value: &str) -> Metrics {
        self.lettering(value, [0., 0.]).0
    }
    /// Fill glyph outlines with the current brush.
    pub fn fill_text(&mut self, value: &str, at: P) {
        if let Some(path) = self.lettering(value, at).1 {
            self.fill_path(&path, FillRule::Winding)
        }
    }
    /// Stroke glyph outlines using the active line style.
    pub fn stroke_text(&mut self, value: &str, at: P) {
        if let Some(path) = self.lettering(value, at).1 {
            self.stroke_path(&path)
        }
    }
}
