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
    /// One bitmap exceeds the recording image limit.
    ImageLimit,
    /// The recorded operations exceed the program budget.
    ProgramLimit,
    /// The recording exceeded its command or geometry budget.
    RecordingLimit,
}

/// Cumulative activity since canvas creation plus current submission details.
/// Byte counters describe logical payloads, not process memory or driver allocations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasStats {
    /// Immediate solid operations dispatched directly to Skia.
    pub skia_paths: u64,
    /// Reserved for older diagnostics. Skia has no alternate path rasterizer.
    pub legacy_paths: u64,
    /// Current software fallback, if known. An immediate canvas has no fallback.
    pub fallback: Option<CanvasFallback>,
    /// Logical recording budget in bytes, including alignment and unique bitmap sources.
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
    pub(super) submitted: RefCell<Submission>,
}

// A weak identity cannot keep pixels alive or be confused by pointer reuse.
// Only proven, backing-aligned writes keep this hint. All other operations
// drop it and retain the ordinary full comparison.
#[derive(Default)]
pub(super) struct Submission {
    pub image: std::sync::Weak<Source>,
    pub bounds: Vec<[usize; 4]>,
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
        self.submitted.get_mut().image = Default::default();
        self.submitted.get_mut().bounds.clear();
        self.invalidate_reads();
    }
    pub(super) fn changed(&mut self, rect: skia_safe::Rect, [w, h]: [u32; 2]) {
        self.invalidate_reads();
        let last = self.submitted.get_mut();
        if last.image.strong_count() == 0 {
            return;
        }
        let l = (rect.left as usize).min(w as usize);
        let t = (rect.top as usize).min(h as usize);
        let r = (rect.right as usize).min(w as usize);
        let b = (rect.bottom as usize).min(h as usize);
        if l >= r || t >= b {
            return;
        }
        if last
            .bounds
            .iter()
            .any(|a| a[0] <= l && a[1] <= t && a[2] >= r && a[3] >= b)
        {
            return;
        }
        last.bounds
            .retain(|a| !(l <= a[0] && t <= a[1] && r >= a[2] && b >= a[3]));
        if last.bounds.len() < 8 {
            last.bounds.push([l, t, r, b]);
        } else {
            let a = &mut last.bounds[7];
            *a = [l.min(a[0]), t.min(a[1]), r.max(a[2]), b.max(a[3])];
        }
    }
    fn invalidate_reads(&mut self) {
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
                        stats.program_bytes = p.logical_bytes;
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
        skia_cpu::read_rgba(&region.as_ref().unwrap().1, [0, 0], size, out).is_ok()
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
        let [cw, ch] = self.size();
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
            let l = l.max(0.);
            let t = t.max(0.);
            let right = right.min(cw as f32);
            let bottom = bottom.min(ch as f32);
            if right > l && bottom > t {
                tile.fill_rect([l - x as f32, t - y as f32, right - l, bottom - t]);
            }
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
            if op.glyphs.is_some()
                || op.image.is_some()
                || op.boundary.is_some()
                || !s.clip_paths.is_empty()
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

impl Canvas2D {
    /// Drop cached software snapshots and local reads.
    /// Existing scene images and pending commands remain valid.
    pub fn release_buffers(&mut self) {
        self.resources.invalidate();
    }
}
