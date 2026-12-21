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
