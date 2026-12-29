//! Immutable Skia text runs. Placement is relative to the label, so integer
//! movement and a change of solid ink do not recreate the glyph geometry.
use super::{edging, sk};
use std::{
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    vec::Vec,
};

struct Run {
    face: super::text::FontKey,
    size: u32,
    lcd: bool,
    glyphs: Vec<u16>,
    pos: Vec<sk::Point>,
    blob: sk::TextBlob,
    cost: usize,
}

pub(in crate::ui) struct GlyphRuns {
    runs: HashMap<u64, Run>,
    recent: VecDeque<u64>,
    limit: usize,
    bytes: usize,
    pub(super) builds: usize,
}
impl Default for GlyphRuns {
    fn default() -> Self {
        Self {
            runs: HashMap::new(),
            recent: VecDeque::new(),
            limit: 512 * 1024,
            bytes: 0,
            builds: 0,
        }
    }
}

impl GlyphRuns {
    pub(super) fn enabled(&self) -> bool {
        self.limit != 0
    }

    pub(in crate::ui) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(in crate::ui) fn glyphs(&self) -> usize {
        self.runs.values().map(|run| run.glyphs.len()).sum()
    }

    pub(in crate::ui) fn set_budget(&mut self, limit: usize) {
        self.limit = limit;
        self.trim(limit);
    }

    pub(in crate::ui) fn clear(&mut self) {
        self.runs = HashMap::new();
        self.recent = VecDeque::new();
        self.bytes = 0;
    }

    fn trim(&mut self, limit: usize) {
        while self.bytes > limit {
            let key = self.recent.pop_back().unwrap();
            let last = self.runs.remove(&key).unwrap();
            self.bytes -= last.cost;
        }
        if self.runs.is_empty() {
            self.runs.shrink_to_fit();
            self.recent.shrink_to_fit();
        }
    }

    pub(super) fn blob(
        &mut self,
        face: &super::text::Face,
        size: u32,
        lcd: bool,
        glyphs: Vec<u16>,
        pos: Vec<sk::Point>,
    ) -> Option<sk::TextBlob> {
        if glyphs.is_empty() || glyphs.len() != pos.len() || glyphs.len() > i32::MAX as usize {
            return None;
        }
        let id = face.key;
        // A miss must not walk every stored glyph vector. Verify the complete
        // geometry on a hit, including positions. A collision only skips caching.
        let mut cacheable = self.limit != 0 && glyphs.len() <= 256;
        let mut key = 0;
        if cacheable {
            let mut hasher = DefaultHasher::new();
            (id, size, lcd, &glyphs).hash(&mut hasher);
            for point in &pos {
                point.x.to_bits().hash(&mut hasher);
                point.y.to_bits().hash(&mut hasher);
            }
            key = hasher.finish();
            if let Some(run) = self.runs.get(&key) {
                if run.face == id
                    && run.size == size
                    && run.lcd == lcd
                    && run.glyphs == glyphs
                    && run.pos == pos
                {
                    let i = self.recent.iter().position(|&k| k == key).unwrap();
                    self.recent.remove(i);
                    self.recent.push_front(key);
                    return Some(run.blob.clone());
                }
                cacheable = false;
            }
        }
        let mut font = face.font(f32::from_bits(size));
        font.set_subpixel(true).set_edging(edging(lcd));
        let mut builder = sk::TextBlobBuilder::new();
        let (ids, xy) = builder.alloc_run_pos(&font, glyphs.len(), None);
        ids.copy_from_slice(&glyphs);
        xy.copy_from_slice(&pos);
        let blob = builder.make()?;
        self.builds = self.builds.wrapping_add(1);
        // Count key storage and the blob's copy of the positioned glyphs.
        // Skia's strike cache and shared typefaces are process-owned.
        let cost = std::mem::size_of::<Run>()
            + 2 * std::mem::size_of::<u64>()
            + (glyphs.capacity() + glyphs.len()) * 2
            + (pos.capacity() + pos.len()) * std::mem::size_of::<sk::Point>();
        if cacheable && cost <= self.limit {
            self.trim(self.limit - cost);
            self.recent.push_front(key);
            self.runs.insert(
                key,
                Run {
                    face: id,
                    size,
                    lcd,
                    glyphs,
                    pos,
                    blob: blob.clone(),
                    cost,
                },
            );
            self.bytes += cost;
        }
        Some(blob)
    }
}

/// A device-space run for Canvas. Both recording and explicit bitmap text
/// use these same positions, paints and Skia glyph strikes.
#[derive(Clone)]
pub(in crate::ui) struct CanvasGlyphs {
    blob: sk::TextBlob,
    ink: sk::Color,
    stroke: Option<(f32, f32, sk::PaintJoin)>,
    count: usize,
}

pub(in crate::ui) fn outline_font(face: &super::text::Face, size: f32) -> sk::Font {
    let mut font = face.font(size);
    font.set_subpixel(true)
        .set_edging(edging(false))
        .set_hinting(sk::FontHinting::None)
        .set_linear_metrics(true);
    font
}

pub(in crate::ui) fn glyph_path(
    font: &sk::Font,
    glyph: u16,
    x: f32,
    y: f32,
) -> Option<crate::ui::graphics::Path> {
    let outline = font.get_path(glyph)?;
    super::outline_path(&outline.with_offset((x, y)), font.size())
}

impl CanvasGlyphs {
    pub(in crate::ui) fn build(
        fonts: &super::text::FontSystem,
        line: &super::text::Line,
        [x, y]: [f32; 2],
        [r, g, b, a]: [u8; 4],
        stroke: Option<&super::resources::Stroke>,
    ) -> Option<Self> {
        let count = line.glyphs.len();
        if count == 0 || count > 256 || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let stroke = if let Some(style) = stroke {
            use crate::ui::graphics::LineJoin;
            if style.dash.is_some()
                || !(0.0 < style.width && style.width <= 32.)
                || !style.miter_limit.is_finite()
                || !(0.0..=64.).contains(&style.miter_limit)
            {
                return None;
            }
            let join = match style.line_join {
                LineJoin::Miter => sk::PaintJoin::Miter,
                LineJoin::Round => sk::PaintJoin::Round,
                LineJoin::Bevel => sk::PaintJoin::Bevel,
                LineJoin::MiterClip => return None,
            };
            Some((style.width, style.miter_limit, join))
        } else {
            None
        };
        let mut builder = sk::TextBlobBuilder::new();
        for run in line.glyphs.chunk_by(|a, b| a.font_id == b.font_id) {
            let f = &fonts.faces[run[0].font_id];
            let size = run[0].physical((0., 0.)).cache_key.font_size_bits;
            let font = outline_font(f, f32::from_bits(size));
            let (ids, pos) = builder.alloc_run_pos(&font, run.len(), None);
            for (i, g) in run.iter().enumerate() {
                if g.physical((0., 0.)).cache_key.font_size_bits != size {
                    return None;
                }
                ids[i] = g.glyph_id;
                pos[i] = sk::Point::new(super::text::strike_x(x + g.x), (y + g.y + 0.5).floor());
            }
        }
        Some(Self {
            blob: builder.make()?,
            ink: sk::Color::from_argb(a, r, g, b),
            stroke,
            count,
        })
    }

    pub(in crate::ui) fn count(&self) -> usize {
        self.count
    }

    pub(in crate::ui) fn bounds(&self) -> Option<crate::ui::graphics::Rect> {
        let pad = self
            .stroke
            .map_or(2., |(width, miter, _)| 2. + width * miter.max(1.));
        let b = self.blob.bounds().with_outset((pad, pad));
        let rect = crate::ui::graphics::Rect::from_ltrb(
            b.left.floor(),
            b.top.floor(),
            b.right.ceil(),
            b.bottom.ceil(),
        )?;
        (rect.width() * rect.height() <= 256. * 1024.
            && rect.width() <= 8192.
            && rect.height() <= 8192.)
            .then_some(rect)
    }

    pub(in crate::ui) fn draw(&self, target: &sk::Canvas) {
        let mut p = sk::Paint::default();
        p.set_color(self.ink).set_anti_alias(true);
        if let Some((width, miter, join)) = self.stroke {
            p.set_style(sk::PaintStyle::Stroke)
                .set_stroke_width(width)
                .set_stroke_miter(miter)
                .set_stroke_join(join);
        }
        target.draw_text_blob(&self.blob, (0., 0.), &p);
    }
}
