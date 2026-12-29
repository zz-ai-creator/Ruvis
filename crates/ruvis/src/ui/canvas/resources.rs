//! Canvas-local diagnostics and bounded software replay storage.
use super::*;
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

/// Reason a recording needs software pixels. This describes the canvas,
/// independently of the scene's presentation backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CanvasFallback {
    /// A command requires immediate access to backing pixels.
    PixelAccess,
    /// The operation cannot be represented by the active recorder.
    UnsupportedOperation,
    /// The backing source is not a bitmap.
    UnsupportedImage,
    /// One bitmap exceeds the packed image limit.
    ImageLimit,
    /// The encoded records exceed the program budget.
    ProgramLimit,
    /// The recording exceeded its command or geometry budget.
    RecordingLimit,
}

/// Cumulative activity since canvas creation plus current submission details.
/// Byte counters describe logical payloads, not process memory or driver allocations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasStats {
    /// Immediate solid operations dispatched directly to Skia.
    #[cfg(all(windows, feature = "skia-renderer"))]
    pub skia_paths: u64,
    /// Immediate path operations requiring the compatibility raster.
    #[cfg(all(windows, feature = "skia-renderer"))]
    pub legacy_paths: u64,
    /// Current software fallback, if known. An immediate canvas has no fallback.
    pub fallback: Option<CanvasFallback>,
    /// Padded size of the currently compiled GPU program.
    pub program_bytes: usize,
    /// Raw image bytes omitted through identity reuse in this program.
    pub shared_image_bytes: usize,
    /// Times an immutable backing snapshot was built.
    pub snapshots: u64,
    /// Successful reuse of a snapshot or a previously read rectangle.
    pub cache_hits: u64,
    /// Small reads replayed without a full backing allocation.
    pub local_replays: u64,
    /// Software replays covering the full backing store.
    pub full_replays: u64,
    /// Bytes newly allocated for snapshots, local read buffers and reusable scratch.
    pub buffer_bytes: u64,
    /// Number of scratch buffers reused after clearing or overwriting.
    pub buffer_reuses: u64,
}
#[derive(Default)]
pub(super) struct Resources {
    pub snapshot: OnceLock<Image>,
    pub region: RefCell<Option<([i32; 2], Pixmap)>>,
    pub stats: Cell<CanvasStats>,
    pub layer: Option<Pixmap>,
    pub mask: Option<sk::Mask>,
    pub previous: Vec<u8>,
}
impl Resources {
    pub fn update(&self, f: impl FnOnce(&mut CanvasStats)) {
        let mut stats = self.stats.get();
        f(&mut stats);
        self.stats.set(stats);
    }
    pub fn charge_scratch(&self, work: CanvasStats) {
        self.update(|s| {
            s.buffer_reuses += work.buffer_reuses;
            s.buffer_bytes += work.buffer_bytes;
        })
    }
    pub fn invalidate(&mut self) {
        self.snapshot.take();
        self.region.get_mut().take();
    }
    pub fn fallback(&self, reason: CanvasFallback) {
        self.update(|s| s.fallback = Some(reason));
    }
}
impl Canvas2D {
    /// Inspect the current recording and cumulative replay counters without
    /// forcing a compilation, readback, or submission.
    pub fn stats(&self) -> CanvasStats {
        let mut stats = self.resources.stats.get();
        if let Some(program) = self.recording.as_ref().and_then(|r| r.compiled.get()) {
            match program {
                Err(reason) => stats.fallback = Some(*reason),
                Ok(v) => {
                    if let primitives::Geometry::Canvas(p) = v.0.as_ref() {
                        stats.program_bytes = p.bytes.len();
                        stats.shared_image_bytes = p.saved_image_bytes;
                    }
                }
            }
        }
        stats
    }
    pub(super) fn cached_snapshot(&self) -> &Image {
        if self.resources.snapshot.get().is_some() {
            self.resources.update(|s| s.cache_hits += 1);
        }
        self.resources.snapshot.get_or_init(|| {
            let mut dst = self.pixels.clone();
            self.resources.update(|s| {
                s.snapshots += 1;
                s.buffer_bytes += dst.data().len() as u64;
            });
            if let Some(r) = &self.recording
                && !r.raster
            {
                self.resources.update(|s| s.full_replays += 1);
                r.packet.paint(&mut dst, self.state.accent);
                self.resources
                    .charge_scratch(program::replay(&r.ops, &mut dst));
            }
            Image(Arc::new(Source::Bitmap(dst)))
        })
    }
}

impl Canvas2D {
    // A local replay is safe only when both coverage and blending are
    // translation invariant. Keep the full path for clips, nonlocal filters,
    // fractional edges, destination operators and device-space brushes.
    pub(super) fn read_region(&self, at: [i32; 2], size: [u32; 2], out: &mut [u8]) -> bool {
        let Some(r) = &self.recording else {
            return false;
        };
        if r.raster || self.resources.snapshot.get().is_some() || out.len() > 64 * 64 * 4 {
            return false;
        }
        let [x, y] = at;
        let [w, h] = size;
        let [cw, ch] = self.size();
        if x as i64 + w as i64 <= 0 || y as i64 + h as i64 <= 0 || x >= cw as i32 || y >= ch as i32
        {
            return true;
        }
        let mut region = self.resources.region.borrow_mut();
        if region
            .as_ref()
            .is_some_and(|(origin, p)| *origin == at && [p.width(), p.height()] == size)
        {
            self.resources.update(|s| s.cache_hits += 1);
        } else {
            let Some(p) = self.local_pixels(r, at, size) else {
                return false;
            };
            self.resources.update(|s| {
                s.local_replays += 1;
                s.buffer_bytes += p.data().len() as u64;
            });
            *region = Some((at, p));
        }
        let pixels = region.as_ref().unwrap().1.pixels();
        transfer(at, size, self.size(), |i, _| {
            let p = pixels[i / 4].demultiply();
            out[i..i + 4].copy_from_slice(&[p.red(), p.green(), p.blue(), p.alpha()]);
        });
        true
    }

    fn local_pixels(
        &self,
        r: &recording::Recording,
        [x, y]: [i32; 2],
        [w, h]: [u32; 2],
    ) -> Option<Pixmap> {
        if x.abs() > 32768 || y.abs() > 32768 {
            return None;
        }
        let mut tile = Canvas2D::new(w, h).ok()?;
        let mut draw = |v: &Vector, color: Option<Rgba>, alpha: f32| {
            let [shape] = v.shapes() else { return None };
            let [l, t, right, bottom] = primitives::effects::axis_rect(&shape.path)?;
            if ![l, t, right, bottom]
                .iter()
                .all(|v| v.fract() == 0. && v.abs() <= 16384.)
            {
                return None;
            }
            let rgba = match (color, shape.ink) {
                (Some(c), _) => c,
                (None, Ink::Rgba(c)) => c.to_be_bytes(),
                _ => return None,
            };
            tile.state.fill = Brush::Solid(rgba);
            tile.state.alpha = alpha;
            tile.fill_rect([l - x as f32, t - y as f32, right - l, bottom - t]);
            Some(())
        };
        for (v, m) in &r.packet.0 {
            if !m.is_identity() {
                return None;
            }
            draw(v, None, 1.)?;
        }
        for op in &r.ops {
            let s = &op.state;
            if op.image.is_some()
                || op.boundary.is_some()
                || s.clip.is_some()
                || s.shadow.is_some()
                || !s.filters.is_empty()
                || s.composite != BlendMode::SourceOver
                || !s.transform.is_identity()
            {
                return None;
            }
            let Brush::Solid(c) = s.fill else { return None };
            draw(&op.shape, Some(c), s.alpha)?;
        }
        self.resources.charge_scratch(tile.stats());
        Some(tile.pixels)
    }
}

// Keep at most one 4K-class allocation of each kind per canvas.
pub(super) const RETAIN_PIXELS: usize = 8 * 1024 * 1024;
impl Resources {
    pub fn layer(&mut self, mask: &sk::Mask) -> Option<Pixmap> {
        self.empty_layer([mask.width(), mask.height()])
    }
    pub fn empty_layer(&mut self, [w, h]: [u32; 2]) -> Option<Pixmap> {
        if let Some(mut old) = self
            .layer
            .take()
            .filter(|p| p.width() == w && p.height() == h)
        {
            old.data_mut().fill(0);
            self.update(|s| s.buffer_reuses += 1);
            return Some(old);
        }
        let layer = Pixmap::new(w, h)?;
        self.update(|s| s.buffer_bytes += layer.data().len() as u64);
        Some(layer)
    }
    pub fn coverage(
        &mut self,
        size: [u32; 2],
        path: Option<&Path>,
        rule: FillRule,
        pad: u32,
    ) -> sk::Mask {
        let [w, h] = size.map(|d| d + 2 * pad);
        let mut mask = if let Some(mut m) = self
            .mask
            .take()
            .filter(|m| m.width() == w && m.height() == h)
        {
            m.clear();
            self.update(|s| s.buffer_reuses += 1);
            m
        } else {
            self.update(|s| s.buffer_bytes += w as u64 * h as u64);
            sk::Mask::new(w, h).unwrap()
        };
        if let Some(p) = path {
            mask.fill_path(
                p,
                rule,
                true,
                Matrix::from_translate(pad as f32, pad as f32),
            );
        }
        mask
    }
    pub fn recycle_mask(&mut self, mask: sk::Mask) {
        if mask.data().len() <= RETAIN_PIXELS {
            self.mask = Some(mask)
        }
    }
}
impl Canvas2D {
    /// Drop cached software snapshots, local reads and scratch buffers.
    /// Existing scene images and pending commands remain valid.
    pub fn release_buffers(&mut self) {
        self.resources.invalidate();
        self.resources.mask = None;
        self.resources.layer = None;
        self.resources.previous = Vec::new();
    }
}
