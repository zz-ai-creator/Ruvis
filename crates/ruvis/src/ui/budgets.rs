//! Host-controlled budgets and bounded, opt-in frame sampling.
use super::*;

/// Call at a safe frame boundary. No limits are installed automatically.
#[derive(Clone, Copy, Debug)]
pub struct ResourceBudget {
    /// Retained decoded image bytes in the supplied cache.
    pub images: usize,
    /// Retained gradient and backdrop bytes.
    pub software: usize,
    /// Combined shape, measurement and glyph entry high-water mark.
    pub text_entries: usize,
    /// Estimated subtree charge per keyed viewport. Root count limits still apply.
    pub per_list: usize,
    #[cfg(any(
        all(feature = "webgl2", target_arch = "wasm32"),
        all(
            feature = "gles",
            any(windows, target_os = "macos", target_os = "linux")
        )
    ))]
    /// Renderer limits for the next submission.
    pub gpu: GpuBudget,
}
/// Snapshot of distinct resource classes. These values are not additive.
#[derive(Clone, Copy, Debug, Default)]
pub struct ResourceUsage {
    /// Owned XRGB memory. A borrowed presentation buffer is excluded.
    pub framebuffer: usize,
    /// Static backdrop tiles and their index.
    pub underlay: usize,
    /// Estimated drawing record bytes. Skia native arena overhead is excluded.
    pub recordings: usize,
    /// Reusable software scratch (a subset of software).
    pub scratch: usize,
    /// Mounted node count, including the scene root.
    pub mounted: usize,
    /// Capacity of the mounted-node map, in entries.
    pub node_capacity: usize,
    /// Retained decoded cache payload.
    pub images: usize,
    /// Software scratch retained for reuse.
    pub software: usize,
    /// Frame storage including software scratch and retained node rasters.
    pub pixels: usize,
    /// Layout, metric and glyph cache entries.
    pub text_entries: usize,
    /// Estimated index payload across lists.
    pub indices: usize,
    /// Parked node payload at last layout.
    pub parked: usize,
    /// Nodes created and destroyed since scene creation.
    pub lifecycle: [u64; 2],
    /// Renderer-reported residency for the supplied frame.
    pub gpu: usize,
}
impl Scene {
    /// Apply before submission or after a frame. Reapply at subsequent checkpoints
    /// to enforce the text watermark. Parked roots are retired at layout.
    pub fn apply_resource_budget(
        &mut self,
        images: &mut ImageCache,
        b: ResourceBudget,
    ) -> Result<(), Error> {
        #[cfg(any(
            all(feature = "webgl2", target_arch = "wasm32"),
            all(
                feature = "gles",
                any(windows, target_os = "macos", target_os = "linux")
            )
        ))]
        self.set_gpu_budget(b.gpu)?;
        images.set_budget(b.images);
        self.set_render_cache_budget(b.software);
        self.trim_text_entries(b.text_entries);
        for h in self.rows.keys().copied().collect::<Vec<_>>() {
            self.set_row_cache_bytes(h, b.per_list)?;
        }
        Ok(())
    }
    /// Explicit diagnostic scan. Includes a traversal of nodes for layer sizes.
    pub fn resource_usage(&self, images: &ImageCache, frame: &Stats) -> ResourceUsage {
        #[cfg(not(any(feature = "gles", feature = "webgl2")))]
        let _ = frame;
        let mut usage = ResourceUsage {
            framebuffer: self.pixels.capacity() * 4,
            scratch: self.software.scratch_bytes(),
            mounted: self.nodes.len(),
            node_capacity: self.nodes.capacity(),
            #[cfg(all(windows, feature = "skia-renderer"))]
            underlay: self.retained.underlay_bytes(),
            #[cfg(all(windows, feature = "skia-renderer"))]
            recordings: self.retained.bytes() - self.retained.underlay_bytes(),
            images: images.bytes(),
            software: self.render_cache_bytes(),
            pixels: self.pixel_bytes(),
            text_entries: self.text_entries(),
            lifecycle: self.lifecycle_counts(),
            #[cfg(any(feature = "gles", feature = "webgl2"))]
            gpu: frame.gpu_resident_bytes,
            ..Default::default()
        };
        for &h in self.rows.keys() {
            let r = self.row_stats(h).unwrap();
            usage.indices += r.index_payload_bytes;
            usage.parked += r.parked_bytes;
        }
        usage
    }
}
/// Sliding duration window in nanoseconds. Recording never allocates after creation.
pub struct FrameWindow {
    times: Vec<u64>,
    next: usize,
    limit: usize,
}
impl FrameWindow {
    /// Keep 1 to 65536 frame measurements.
    pub fn new(limit: usize) -> Result<Self, Error> {
        if !(1..=65536).contains(&limit) {
            return Err(Error::Invalid);
        }
        Ok(Self {
            times: Vec::with_capacity(limit),
            next: 0,
            limit,
        })
    }
    /// Record one host-measured interval with a consistent timing boundary.
    pub fn push(&mut self, d: std::time::Duration) {
        let n = d.as_nanos().min(u64::MAX as u128) as u64;
        if self.times.len() < self.limit {
            self.times.push(n)
        } else {
            self.times[self.next] = n;
        }
        self.next = (self.next + 1) % self.limit;
    }
    /// Nearest-rank P50, P90, P99 and maximum nanoseconds. Sorts a temporary copy.
    pub fn percentiles(&self) -> Option<[u64; 4]> {
        if self.times.is_empty() {
            return None;
        }
        let mut t = self.times.clone();
        t.sort_unstable();
        Some([50, 90, 99, 100].map(|p| t[(t.len() * p).div_ceil(100) - 1]))
    }
}

/// Distinct immutable source payloads referenced by the supplied scenes and
/// bitmap cache. These are logical byte counts, not resident pages or VRAM.
#[derive(Default, Debug, Clone, Copy)]
pub struct SharedSources {
    /// Number of distinct bitmap allocations.
    pub bitmaps: usize,
    /// Total decoded bitmap byte length.
    pub bitmap_bytes: usize,
    /// Distinct font data blobs, including multiple faces sharing one file.
    pub fonts: usize,
    /// Total font file lengths. Mapped files need not be fully resident.
    pub font_bytes: usize,
}
impl ImageCache {
    /// Scan mounted image sources, cached bitmaps and loaded font files once
    /// across windows. No handles are retained beyond this diagnostic call.
    pub fn shared_sources(&self, scenes: &[&Scene]) -> SharedSources {
        let mut seen = std::collections::HashSet::new();
        let mut fonts = std::collections::HashSet::new();
        let mut out = SharedSources::default();
        let mut image = |img: &Image| {
            if let Some(b) = img.0.bitmap()
                && seen.insert(b.data().as_ptr())
            {
                out.bitmap_bytes += b.data().len();
                out.bitmaps += 1;
            }
        };
        self.visit_bitmaps(&mut image);
        for s in scenes {
            for n in s.nodes.values() {
                if let Visual::Picture(img) = &n.visual {
                    image(img);
                }
                if let Some((img, _, _)) = n.background_image.as_deref() {
                    image(img);
                }
                if let Some(Visual::Picture(img)) = n.surface_base.as_deref() {
                    image(img);
                }
            }
            if let Some(sys) = &s.fonts.system {
                for face in &sys.faces {
                    let b = face.data.data.data();
                    if fonts.insert(b.as_ptr()) {
                        out.fonts += 1;
                        out.font_bytes += b.len();
                    }
                }
            }
        }
        out
    }
}
