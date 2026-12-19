//! Retained paint commands. World geometry is indexed once, then the dirty
//! tiles are encoded independently in backing coordinates.
use super::*;
use canvas::{FillRule, Path, PathBuilder, State};

/// A retained source in local coordinates. Fill and stroke brushes live in the state.
#[derive(Clone)]
pub enum PaintSource {
    /// Fill a path with the current solid, gradient or pattern brush.
    Fill(Path, FillRule),
    /// Stroke a path with the current pen.
    Stroke(Path),
    /// Draw a bitmap or SVG. The optional crop and destination use x, y, width, height.
    Image(Image, Option<[f32; 4]>, [f32; 4]),
    /// Shape a line at the supplied anchor. True selects the stroke brush.
    Text(String, [f32; 2], bool),
    /// Erase pixels inside the transformed rectangle and clip.
    Clear([f32; 4]),
}

/// An editable paint operation in the same ID and depth order as ordinary graphics.
#[derive(Clone)]
pub struct Paint {
    /// Geometry or resource to draw.
    pub source: PaintSource,
    /// Local paint properties. Supply clips separately in local coordinates.
    pub state: State,
    /// Intersection of local paths, applied to the final composite.
    pub clips: Vec<(Path, FillRule)>,
    /// Larger depths draw later. Equal depths sort by ID.
    pub z: i32,
}

fn rect([x, y, w, h]: [f32; 4]) -> Result<Path, Error> {
    let r =
        sk::Rect::from_xywh(x.min(x + w), y.min(y + h), w.abs(), h.abs()).ok_or(Error::Invalid)?;
    Ok(PathBuilder::from_rect(r))
}
impl Paint {
    /// Retain a source with default source-over paint.
    pub fn new(source: PaintSource) -> Self {
        Self {
            source,
            state: State::default(),
            clips: Vec::new(),
            z: 0,
        }
    }
    /// Replace the destination inside an integer-aligned RGBA8 patch, including
    /// transparent pixels. Camera transforms still apply to the patch.
    pub fn pixels([x, y]: [i32; 2], [w, h]: [u32; 2], rgba: &[u8]) -> Result<Self, Error> {
        let image = Image::from_rgba8(w, h, rgba)?;
        let target = [x as f32, y as f32, w as f32, h as f32];
        let mut p = Self::new(PaintSource::Image(image, None, target));
        p.state.composite = BlendMode::Source;
        p.state.smoothing = false;
        p.clips.push((rect(target)?, FillRule::Winding));
        Ok(p)
    }
    fn global(&self) -> bool {
        use BlendMode::*;
        !matches!(self.source, PaintSource::Clear(_))
            && matches!(
                self.state.composite,
                Source | SourceIn | SourceOut | DestinationIn | DestinationAtop | Clear | Modulate
            )
    }
}

#[derive(Default)]
pub(super) struct FontCache {
    fonts: Option<text::FontSystem>,
    strikes: [Option<Box<text::GlyphCache>>; 2],
}
impl FontCache {
    fn swap(&mut self, c: &mut Canvas2D) {
        core::mem::swap(&mut self.fonts, &mut c.fonts);
        core::mem::swap(&mut self.strikes, &mut c.strikes);
    }
}

impl Graphic {
    // A binary-coverage shape needs no intermediate group. Group opacity
    // cannot be moved ahead of filters or fractional clip coverage.
    pub(super) fn can_batch(&self, view: Matrix) -> bool {
        let [part] = self.parts.as_slice() else {
            return false;
        };
        let [shape] = part.shapes() else { return false };
        let m = view.pre_concat(self.transform);
        if (self.effects.is_empty()
            || (self.opacity == 1. && matches!(self.effects.as_slice(), [Effect::Shadow(..)])))
            && self.clips.is_empty()
            && self.blend == BlendMode::SourceOver
            && shape.path.len() <= 6
            && shape
                .path
                .clone()
                .transform(m)
                .is_some_and(|p| primitives::effects::axis_rect(&p).is_some())
        {
            return true;
        }
        let binary = |path: &Path| {
            path.len() <= 6
                && path
                    .clone()
                    .transform(m)
                    .and_then(|p| primitives::effects::axis_rect(&p))
                    .is_some_and(|edges| edges.iter().all(|v| v.fract() == 0.))
        };
        self.opacity == 1.
            && paint::alpha(shape.ink) == 255
            && binary(&shape.path)
            && self.effects.iter().all(|fx| !matches!(fx, Effect::Blur(_)))
            && self.clips.iter().all(|(p, _)| binary(p))
    }
    fn as_paint(&self, accent: u32) -> Paint {
        let shape = &self.parts[0].shapes()[0];
        let color = paint::solid(shape.ink, accent);
        let mut p = Paint::new(PaintSource::Fill(shape.path.clone(), shape.rule));
        p.state.fill = canvas::Brush::Solid([
            (color >> 16) as u8,
            (color >> 8) as u8,
            color as u8,
            paint::alpha(shape.ink),
        ]);
        p.state.transform = self.transform;
        p.state.composite = self.blend;
        p.state.alpha = self.opacity;
        p.state.filters.clone_from(&self.effects);
        p.clips.clone_from(&self.clips);
        p
    }
}
impl Drawing {
    /// Register a font before retaining text. Changing fonts while text is
    /// indexed would invalidate the stored outline and selection bounds.
    pub fn register_font(&mut self, family: &str, bytes: Vec<u8>) -> Result<(), Error> {
        if self.items.values().any(|i| {
            matches!(
                i.paint.as_deref().map(|p| &p.source),
                Some(PaintSource::Text(..))
            )
        }) {
            return Err(Error::Invalid);
        }
        let cache = self.fonts.get_mut().map_err(|_| Error::Invalid)?;
        cache.strikes = Default::default();
        cache
            .fonts
            .get_or_insert_with(text::FontSystem::new)
            .register(family, bytes)
    }
    /// Measure a line with the same font collection used to index text.
    pub fn measure_text(&self, font: &canvas::Font, value: &str) -> Result<canvas::Metrics, Error> {
        let mut c = Canvas2D::new(1, 1)?;
        c.state.font = font.clone();
        let mut cache = self.fonts.lock().map_err(|_| Error::Invalid)?;
        cache.swap(&mut c);
        let metrics = c.measure_text(value);
        cache.swap(&mut c);
        Ok(metrics)
    }
    /// Retrieve a retained paint operation for cloning or inspection.
    pub fn get_paint(&self, id: u64) -> Option<&Paint> {
        self.items.get(&id)?.paint.as_deref()
    }
    /// Insert or replace an operation, validating geometry before changing the index.
    /// Images use their destination for selection. Text uses its unhinted outline.
    pub fn set_paint(&mut self, id: u64, mut p: Paint) -> Result<(), Error> {
        // A state copied from a live context may contain a backing-sized mask.
        p.state.clip = None;
        p.state.clip_paths.clear();
        let (path, rule, stroke) = match &p.source {
            PaintSource::Fill(path, rule) => (path.clone(), *rule, false),
            PaintSource::Stroke(path) => (path.clone(), FillRule::Winding, true),
            PaintSource::Image(_, src, dst) => {
                if let Some(src) = src {
                    rect(*src)?;
                }
                (rect(*dst)?, FillRule::Winding, false)
            }
            PaintSource::Clear(dst) => (rect(*dst)?, FillRule::Winding, false),
            PaintSource::Text(value, at, stroke) => {
                let mut c = Canvas2D::new(1, 1)?;
                c.state.font = p.state.font.clone();
                let cache = self.fonts.get_mut().map_err(|_| Error::Invalid)?;
                cache.swap(&mut c);
                let path = c.text_path(value, *at);
                cache.swap(&mut c);
                (path.ok_or(Error::Invalid)?, FillRule::Winding, *stroke)
            }
        };
        let v = Vector::path(
            path,
            (!stroke).then_some((Ink::Rgb(0), rule)),
            stroke.then(|| (Ink::Rgb(0), p.state.line.clone())),
        )?;
        let mut g = Graphic::new(v);
        g.transform = p.state.transform;
        g.clips.clone_from(&p.clips);
        g.z = p.z;
        if !matches!(p.source, PaintSource::Clear(_)) {
            g.opacity = p.state.alpha;
            g.effects.clone_from(&p.state.filters);
            if let Some((off, r, ink)) = p.state.shadow {
                g.effects.push(Effect::Shadow(off, r, ink));
            }
        }
        let mut item = Item::new(g)?;
        let global = p.global();
        item.paint = Some(Box::new(p));
        self.remove(id);
        self.index.insert(id, item.bounds);
        if global {
            self.global.insert(id);
            self.damage_all()
        } else {
            self.damage(item.bounds, item.g.fringe())
        }
        self.items.insert(id, item);
        Ok(())
    }
    pub(super) fn damage_all(&mut self) {
        if let Some(v) = &mut self.view {
            v.mark([0., 0., v.size[0] as f32, v.size[1] as f32]);
        }
    }
    pub(super) fn uses_paint_batch(&self, ids: &[u64], view: Matrix) -> bool {
        ids.iter().any(|id| self.items[id].paint.is_some())
            || (ids.iter().any(|id| {
                let g = &self.items[id].g;
                g.opacity != 1.
                    || !g.effects.is_empty()
                    || g.blend != BlendMode::SourceOver
                    || g.parts
                        .iter()
                        .any(|v| v.shapes().iter().any(|s| paint::alpha(s.ink) != 255))
            }) && ids.iter().all(|id| self.items[id].g.can_batch(view)))
    }
    pub(super) fn paint_tile(
        &self,
        m: Matrix,
        [w, h]: [u32; 2],
        accent: u32,
        ids: &[u64],
        direct: bool,
        cache: &mut effects::LayerCache,
    ) -> Result<Canvas2D, Error> {
        let mut c = if direct {
            Canvas2D::accelerated(w, h)?
        } else {
            Canvas2D::new(w, h)?
        };
        for &id in ids {
            let graphic = &self.items[&id].g;
            let converted;
            let p = if let Some(p) = self.get_paint(id) {
                p
            } else if graphic.can_batch(m) {
                converted = graphic.as_paint(accent);
                &converted
            } else {
                // A multi-part graphic is isolated before group blending.
                c.materialize();
                self.composite_ids(&mut c.pixels, m, accent, cache, &[id])?;
                continue;
            };
            c.state = p.state.clone();
            c.state.transform = m.pre_concat(p.state.transform);
            c.state.accent = accent;
            for (path, rule) in &p.clips {
                c.clip_path(path, *rule);
            }
            let scale = m.sx;
            for fx in &mut c.state.filters {
                match fx {
                    Effect::GaussianBlur(r) | Effect::Blur(r) => *r *= scale,
                    Effect::Shadow([x, y], r, _) => {
                        *x *= scale;
                        *y *= scale;
                        *r *= scale;
                    }
                    _ => {}
                }
            }
            if let Some(([x, y], r, _)) = &mut c.state.shadow {
                *x *= scale;
                *y *= scale;
                *r *= scale;
            }
            match &p.source {
                PaintSource::Fill(path, rule) => c.fill_path(path, *rule),
                PaintSource::Stroke(path) => c.stroke_path(path),
                PaintSource::Clear(dst) => c.clear_rect(*dst),
                PaintSource::Image(image, src, dst) => c.draw_image(image, *src, *dst)?,
                PaintSource::Text(value, at, stroke) => {
                    let mut fonts = self.fonts.lock().map_err(|_| Error::Invalid)?;
                    fonts.swap(&mut c);
                    if *stroke {
                        c.stroke_text(value, *at)
                    } else {
                        c.fill_text(value, *at)
                    }
                    fonts.swap(&mut c);
                }
            }
        }
        Ok(c)
    }
}
