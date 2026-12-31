//! Immutable Skia text runs. Placement is relative to the label, so integer
//! movement and a change of solid ink do not recreate the glyph geometry.
use super::{edging, sk};
use std::{
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    vec::Vec,
};

const SHORT_RUN: usize = 256;
const MAX_LCD_LAYERS: usize = 8;

/// A run retains its full geometry for damage and decoration queries.
/// Additional blobs only partition the draw when LCD masks can intersect.
#[derive(Clone)]
pub(super) struct Strike {
    whole: sk::TextBlob,
    layers: Option<std::sync::Arc<[sk::TextBlob]>>,
    #[cfg(windows)]
    gray: bool,
}
impl Strike {
    pub(super) fn bounds(&self) -> &sk::Rect {
        self.whole.bounds()
    }
    pub(super) fn get_intercepts(&self, bounds: [f32; 2], paint: Option<&sk::Paint>) -> Vec<f32> {
        self.whole.get_intercepts(bounds, paint)
    }
    pub(super) fn extra_bytes(&self, count: usize) -> usize {
        self.layers.as_ref().map_or(0, |b| {
            b.len() * (std::mem::size_of::<sk::Font>() + std::mem::size_of::<sk::TextBlob>())
                + count * (2 + std::mem::size_of::<sk::Point>())
        })
    }
    pub(super) fn draw(
        &self,
        canvas: &sk::Canvas,
        origin: (f32, f32),
        ink: sk::Color,
        local_lcd_backdrop: bool,
    ) {
        // A neutral layer drops display geometry, so Skia reduces the stripe
        // samples to A8 before applying the Windows text transfer. Translucent
        // runs already draw into such a layer in draw_run.
        #[cfg(windows)]
        if self.gray && ink.a() == 255 {
            let bounds = self.whole.bounds().with_offset(origin);
            let mark = canvas.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&bounds));
            // Make the transparent backing explicit. A picture recorder can
            // fold a single-draw layer away and reintroduce display stripes.
            canvas.clear(sk::Color::TRANSPARENT);
            draw_run(canvas, &self.whole, origin, ink, false);
            canvas.restore_to_count(mark);
            return;
        }
        if ink.a() == 255
            && let Some(layers) = &self.layers
        {
            draw_layers(canvas, layers, origin, ink, local_lcd_backdrop);
        } else {
            draw_run(canvas, &self.whole, origin, ink, local_lcd_backdrop);
        }
    }
}

pub(super) fn draw_layers(
    canvas: &sk::Canvas,
    layers: &[sk::TextBlob],
    origin: (f32, f32),
    ink: sk::Color,
    local_lcd_backdrop: bool,
) {
    // At channel endpoints the black-matte term is zero or the full
    // coverage. Intermediate inks incur two separate roundings in the
    // matte path, even over their own color. Let Skia composite those
    // strikes directly unless a selection requires a local backdrop.
    let endpoints = [ink.r(), ink.g(), ink.b()]
        .into_iter()
        .all(|v| v == 0 || v == 255);
    for (i, blob) in layers.iter().enumerate() {
        draw_run(
            canvas,
            blob,
            origin,
            ink,
            local_lcd_backdrop || (i != 0 && endpoints),
        );
    }
}

// Resolve contacts in label-local device pixels after applying the glyph
// phase. A later mask overlapping a prior one needs a separate source-over
// step. Disjoint glyphs can share a draw. Keep the ordering at each pixel.
pub(super) fn lcd_layers(
    font: &sk::Font,
    ids: &[u16],
    pos: &[sk::Point],
) -> Option<std::sync::Arc<[sk::TextBlob]>> {
    // Only decompose short strikes. Bound both pair tests and the number
    // of intermediate surfaces on heavily overprinted or untrusted runs.
    if !(2..=SHORT_RUN).contains(&ids.len()) {
        return None;
    }
    let mut bounds = std::vec![sk::Rect::default(); ids.len()];
    font.get_bounds(ids, &mut bounds, None);
    let mut levels = Vec::with_capacity(ids.len());
    let mut layers: Vec<Vec<usize>> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    for (i, xy) in pos.iter().enumerate() {
        let empty = bounds[i].is_empty();
        let r = bounds[i].with_offset(*xy);
        let r = sk::Rect::new(
            r.left.floor(),
            r.top.floor(),
            r.right.ceil(),
            r.bottom.ceil(),
        );
        bounds[i] = r;
        let mut depth = 0;
        if !empty {
            for &j in &active {
                let prev = bounds[j];
                if prev.left < r.right
                    && prev.right > r.left
                    && prev.top < r.bottom
                    && prev.bottom > r.top
                {
                    depth = depth.max(levels[j] + 1);
                }
            }
            active.push(i);
        }
        if depth >= MAX_LCD_LAYERS {
            return None;
        }
        levels.push(depth);
        if layers.len() == depth {
            layers.push(Vec::new());
        }
        layers[depth].push(i);
    }
    if layers.len() <= 1 {
        return None;
    }
    let mut output = Vec::with_capacity(layers.len());
    for group in layers {
        let mut builder = sk::TextBlobBuilder::new();
        let (glyphs, points) = builder.alloc_run_pos(font, group.len(), None);
        for (i, j) in group.into_iter().enumerate() {
            glyphs[i] = ids[j];
            points[i] = pos[j];
        }
        output.push(builder.make()?);
    }
    Some(output.into())
}

struct Run {
    face: super::text::FontKey,
    size: u32,
    lcd: bool,
    glyphs: Vec<u16>,
    pos: Vec<sk::Point>,
    blob: Strike,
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
    ) -> Option<Strike> {
        if glyphs.is_empty() || glyphs.len() != pos.len() || glyphs.len() > i32::MAX as usize {
            return None;
        }
        let id = face.key;
        // A miss must not walk every stored glyph vector. Verify the complete
        // geometry on a hit, including positions. A collision only skips caching.
        let mut cacheable = self.limit != 0 && glyphs.len() <= SHORT_RUN;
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
        // DirectWrite's native grayscale strike has a different contrast
        // curve. Keep the spatial samples for both Windows label modes.
        font.set_subpixel(true)
            .set_edging(edging(lcd || cfg!(windows)));
        let mut builder = sk::TextBlobBuilder::new();
        let (ids, xy) = builder.alloc_run_pos(&font, glyphs.len(), None);
        ids.copy_from_slice(&glyphs);
        xy.copy_from_slice(&pos);
        let blob = Strike {
            whole: builder.make()?,
            #[cfg(windows)]
            gray: !lcd,
            layers: if cfg!(windows) && lcd {
                lcd_layers(&font, &glyphs, &pos)
            } else {
                None
            },
        };
        self.builds = self.builds.wrapping_add(1);
        // Count key storage and the blob's copy of the positioned glyphs.
        // Skia's strike cache and shared typefaces are process-owned.
        let cost = std::mem::size_of::<Run>()
            + blob.extra_bytes(glyphs.len())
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

/// Keep colour and subpixel coverage separate until Skia blends the strike.
/// A constant shader goes through the raster pipeline on raster surfaces,
/// avoiding the reduced-precision solid LCD blitter.
pub(super) fn opaque_strike(ink: sk::Color) -> sk::Paint {
    let mut fill = sk::Paint::default();
    fill.set_anti_alias(true)
        .set_shader(sk::shaders::color(ink.with_a(255)));
    fill
}

pub(super) fn draw_run(
    canvas: &sk::Canvas,
    blob: &sk::TextBlob,
    origin: (f32, f32),
    ink: sk::Color,
    local_lcd_backdrop: bool,
) {
    let mut fill = opaque_strike(ink);
    if ink.a() == 255 {
        if local_lcd_backdrop {
            lcd_over_background(canvas, blob, origin, &fill);
        } else {
            canvas.draw_text_blob(blob, origin, &fill);
        }
    } else if ink.a() != 0 {
        // Apply the run's opacity to the complete strike. This keeps the
        // coverage mask independent of its ink alpha and avoids darkening
        // intersections between adjacent glyphs in the same run.
        if cfg!(windows) {
            full_precision(&mut fill);
        }
        let bounds = blob.bounds().with_offset(origin);
        let mark = canvas.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&bounds));
        canvas.draw_text_blob(blob, origin, &fill);
        canvas.draw_color(ink, sk::BlendMode::DstIn);
        canvas.restore_to_count(mark);
    }
}

// The identity color matrix requests the floating-point pipeline before
// Skia quantizes premultiplied channels. It does not alter the ink.
fn full_precision(paint: &mut sk::Paint) {
    paint.set_color_filter(sk::color_filters::matrix(&sk::ColorMatrix::default(), None));
}

/// A selection or inline highlight can cut through a glyph. Keep the LCD
/// coverage in the same 8-bit domain as the backing pixels on both devices.
/// With the same strike on white and black, W - B is the transmittance
/// per channel, and B is the premultiplied foreground. Skia can therefore
/// composite D * (W - B) + B without collapsing subpixel coverage to A8.
fn lcd_over_background(
    canvas: &sk::Canvas,
    blob: &sk::TextBlob,
    origin: (f32, f32),
    fill: &sk::Paint,
) {
    use sk::canvas::{SaveLayerFlags, SaveLayerRec};
    let bounds = blob.bounds().with_offset(origin);
    let strike = |matte, blend| {
        let mut restore = sk::Paint::default();
        restore.set_blend_mode(blend);
        if cfg!(windows) && blend == sk::BlendMode::Modulate {
            full_precision(&mut restore);
        }
        let mark = canvas.save_layer(
            &SaveLayerRec::default()
                .bounds(&bounds)
                .paint(&restore)
                .flags(SaveLayerFlags::PRESERVE_LCD_TEXT),
        );
        canvas.clear(matte);
        canvas.draw_text_blob(blob, origin, fill);
        mark
    };
    let mark = strike(sk::Color::WHITE, sk::BlendMode::Modulate);
    strike(sk::Color::BLACK, sk::BlendMode::Difference);
    canvas.restore_to_count(mark);
    let mark = strike(sk::Color::TRANSPARENT, sk::BlendMode::Plus);
    canvas.restore_to_count(mark);
}

/// On Windows a translucent subpixel field still needs the spatial samples
/// of the LCD strike, but must not tint its backdrop. Unknown pixel geometry
/// tells Skia to reduce the stripe samples to A8 *before* the sRGB transfer.
/// Request the same maximum-contrast sRGB transfer as the web field contract.
#[cfg(all(windows, feature = "text-input"))]
pub(super) fn translucent_field_run(
    canvas: &sk::Canvas,
    ids: &[u16],
    points: &[sk::Point],
    font: &sk::Font,
    paint: &sk::Paint,
) -> bool {
    let Some(clip) = canvas.local_clip_bounds() else {
        return true;
    };
    let clip: sk::IRect = sk::RoundOut::round_out(&clip);
    let props = sk::SurfaceProps::new_with_text_properties(
        Default::default(),
        sk::PixelGeometry::Unknown,
        sk::SurfaceProps::MAX_CONTRAST_INCLUSIVE,
        0.,
    );
    let info = sk::ImageInfo::new_n32_premul((clip.width(), clip.height()), None);
    let Some(mut surface) = canvas.new_surface(&info, Some(&props)) else {
        return false;
    };
    let (x, y) = (clip.left as f32, clip.top as f32);
    let mut strike = font.clone();
    strike.set_edging(edging(true));
    let ink = surface.canvas();
    ink.clear(sk::Color::TRANSPARENT);
    ink.draw_glyphs_at(ids, points, (-x, -y), &strike, paint);
    canvas.draw_image(surface.image_snapshot(), (x, y), None);
    true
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
