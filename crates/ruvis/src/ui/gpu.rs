//! Native Ganesh adapter. The desktop driver owns Vulkan and presentation.
use super::*;
use backend::{Frame, RenderBackend};

use ruvis_skia::{Driver, SIDE};
#[cfg(not(target_arch = "wasm32"))]
use winit::window::Window;

/// Resource limits per active renderer. Framebuffers and driver allocations are separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuBudget {
    /// Maximum square atlas side in texels (512, 1024 or 2048).
    pub atlas_side: i32,
    /// CPU bytes for layer comparison and packed geometry.
    pub mirror_bytes: usize,
    /// Maximum live backdrop bytes during group composition.
    pub isolation_bytes: usize,
}
impl Default for GpuBudget {
    fn default() -> Self {
        Self {
            atlas_side: SIDE,
            mirror_bytes: 16 * 1024 * 1024,
            isolation_bytes: 128_000_000,
        }
    }
}
impl Scene {
    /// Apply limits at the next submission. A resource exceeding the atlas limit fails explicitly.
    pub fn set_gpu_budget(&mut self, budget: GpuBudget) -> Result<(), Error> {
        if !matches!(budget.atlas_side, 512 | 1024 | 2048) || budget.isolation_bytes > 128_000_000 {
            return Err(Error::Invalid);
        }
        if self.gpu_budget != budget {
            self.gpu_budget = budget;
            self.redraw_all();
        }
        Ok(())
    }
    /// Current per-renderer limits.
    pub fn gpu_budget(&self) -> GpuBudget {
        self.gpu_budget
    }

    /// Prefer a Skia GPU desktop surface for this scene. Headless render()
    /// produces software pixels.
    /// See Stats for the active path.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prefer_skia_gpu(&mut self, enabled: bool) {
        self.skia_gpu = enabled
    }
    /// Prepare Skia GPU concurrently with initial Windows desktop window creation.
    /// Enabled by default for scenes preferring Skia GPU. Set before entering the
    /// desktop loop. Disable when managing device preparation externally.
    #[cfg(windows)]
    pub fn set_skia_gpu_prewarm(&mut self, enabled: bool) {
        self.skia_gpu_prewarm = enabled;
    }
    #[cfg(windows)]
    pub(crate) fn startup_skia_gpu(&self) -> Option<(Option<u64>, bool, bool)> {
        (self.skia_gpu && !self.defer_skia_gpu()).then_some((
            self.skia_gpu_adapter,
            self.native_effects,
            self.skia_gpu_prewarm,
        ))
    }
    /// Defer initial Skia GPU startup for this many successful software presents.
    /// Configure before launch. No additional redraw is scheduled.
    #[cfg(windows)]
    pub fn set_skia_gpu_start_delay(&mut self, frames: u32) {
        self.skia_gpu_delay = frames;
    }
    #[cfg(windows)]
    pub(crate) fn defer_skia_gpu(&self) -> bool {
        self.skia_gpu && self.skia_gpu_delay != 0
    }
    #[cfg(windows)]
    pub(crate) fn presented_skia_gpu_delay(&mut self) {
        self.skia_gpu_delay = self.skia_gpu_delay.saturating_sub(1);
    }
    /// Keep a display between windows in run_windows. Default zero, capped at 30s.
    #[cfg(windows)]
    pub fn set_skia_gpu_retention(&mut self, duration: std::time::Duration) {
        self.skia_gpu_retention = duration.min(std::time::Duration::from_secs(30));
    }
    /// Discard a failed or stale desktop context before the next redraw.
    /// The host must schedule a redraw. Does not change backend preference.
    #[cfg(windows)]
    pub fn request_skia_gpu_reset(&mut self) {
        self.skia_gpu_reset = true;
        self.redraw_all();
    }
    /// Request interval-zero swaps on Windows. May tear or be clamped by Vulkan.
    /// Default synchronized presentation resumes on the next draw when disabled.
    #[cfg(windows)]
    pub fn set_immediate_present(&mut self, enabled: bool) {
        self.immediate = enabled;
    }

    /// Prefer an interactive software first frame during Skia GPU preparation and
    /// when opening a new window while the event loop has no active display.
    /// Off by default.
    #[cfg(windows)]
    pub fn set_progressive_start(&mut self, enabled: bool) {
        self.progressive = enabled;
    }
    #[cfg(windows)]
    pub(crate) fn software_start_allowed(&self) -> bool {
        self.progressive
    }
    /// Select a DXGI adapter by its current 64-bit LUID. None uses the Skia GPU default.
    /// Re-query the identifier after reboot. This does not enable GPU rendering.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_skia_gpu_adapter(&mut self, luid: Option<u64>) {
        self.skia_gpu_adapter = luid
    }
    /// Copy each presented Skia GPU frame into pixels() for diagnostics.
    /// Disabled by default because this synchronizes CPU and GPU.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_skia_gpu_readback(&mut self, enabled: bool) {
        self.readback = enabled
    }
    /// Render a complete offscreen Skia GPU frame into pixels(). This diagnostic
    /// creates a fresh Skia GPU context and synchronously reads back its canvas.
    /// No software fallback is attempted.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_skia_gpu(&mut self) -> Result<Stats, String> {
        SkiaGpuRenderer::new(self.skia_gpu_adapter)?.render(self, true)
    }
    pub(super) fn redraw_all(&mut self) {
        self.damage
            .reset(Rect::new(0, 0, self.width as i32, self.height as i32).unwrap());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct Slot {
    gpu: Option<Graphics>,
    disabled: Option<String>,
    software: bool,
    adapter: Option<u64>,
    #[cfg(test)]
    fail_swaps: u8,
}
#[cfg(not(target_arch = "wasm32"))]
impl Slot {
    #[cfg(windows)]
    pub(crate) fn has_display(&self) -> bool {
        self.gpu.is_some()
    }

    // Bridge the gap between child creation and its first draw if the source
    // window closes. The new window must still create its own Ganesh context.
    #[cfg(windows)]
    pub(crate) fn share_display(&self, adapter: Option<u64>) -> Option<ruvis_skia::DisplayLease> {
        if self.adapter != adapter {
            return None;
        }
        Some(self.gpu.as_ref()?.driver.display_lease())
    }

    #[cfg(windows)]
    pub(crate) fn retain_display(
        &self,
        scene: &Scene,
    ) -> Option<(std::time::Instant, Option<u64>, ruvis_skia::DisplayLease)> {
        if scene.skia_gpu_retention.is_zero()
            || scene.skia_gpu_reset
            || !scene.skia_gpu
            || self.adapter != scene.skia_gpu_adapter
        {
            return None;
        }
        Some((
            std::time::Instant::now() + scene.skia_gpu_retention,
            self.adapter,
            self.gpu.as_ref()?.driver.display_lease(),
        ))
    }
    pub(crate) fn reclaim(&mut self, scene: &mut Scene) {
        if self.gpu.take().is_some() {
            scene.redraw_all();
        }
    }
    pub(crate) fn draw(
        &mut self,
        scene: &mut Scene,
        window: &Arc<Window>,
        output: &mut Option<Stats>,
    ) -> Option<String> {
        #[cfg(windows)]
        if std::mem::take(&mut scene.skia_gpu_reset) {
            *self = Self::default();
            scene.redraw_all();
        }
        if self.adapter != scene.skia_gpu_adapter {
            *self = Self {
                adapter: scene.skia_gpu_adapter,
                ..Default::default()
            };
            scene.redraw_all();
        }
        if !scene.skia_gpu {
            if self.gpu.take().is_some() {
                scene.redraw_all()
            }
            self.disabled = None;
            return None;
        }
        if self.disabled.is_some() {
            return self.disabled.clone();
        }
        let mut opening = std::time::Duration::ZERO;
        let mut open = |adapter| {
            let start = std::time::Instant::now();
            let result = Graphics::open(window.clone(), adapter);
            opening += start.elapsed();
            result
        };
        if self.gpu.is_none() {
            match open(self.adapter) {
                Ok(g) => {
                    self.gpu = Some(g);
                    scene.redraw_all()
                }
                Err(reason) => {
                    self.disabled = Some(reason.clone());
                    return Some(reason);
                }
            }
        }

        for attempt in 0..2 {
            let gpu = self.gpu.as_mut().unwrap();
            if self.software {
                scene.redraw_all()
            }
            let result = gpu
                .driver
                .begin([scene.width as i32, scene.height as i32])
                .and_then(|_| {
                    #[cfg(windows)]
                    gpu.driver.set_immediate(scene.immediate)?;
                    let (timing, previous) = if scene.render_timing {
                        gpu.driver.start_timer()
                    } else {
                        (false, None)
                    };
                    let result = scene
                        .render_to(|s, parts, stats| s.dispatch_frame(gpu, parts, stats))
                        .map_err(|_| "Unsupported scene or GPU resource limit".to_string());
                    if timing {
                        // Include the final queued instance batch. The blit and
                        // compositor wait remain outside the device sample.
                        let submitted = if result.is_ok() {
                            gpu.driver.flush()
                        } else {
                            Ok(())
                        };
                        gpu.driver.end_timer();
                        submitted?;
                    }
                    let mut stats = result?;
                    stats.device_ns = previous;
                    if scene.needs_frame_pixels() {
                        scene.resize_backing();
                        gpu.driver.read_rgb(&mut scene.pixels)?;
                        stats.gpu_readback_bytes = scene.pixels.len() * 4;
                    }
                    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
                    if let Some(edges) = scene.inspect_outline() {
                        for edge in edges {
                            gpu.driver.clear(edge, [0., 202. / 255., 1., 1.]);
                        }
                    }
                    #[cfg(test)]
                    if self.fail_swaps > 0 {
                        self.fail_swaps -= 1;
                        return Err("Injected swap failure".into());
                    }
                    let swap = std::time::Instant::now();
                    stats.vk_present_time = gpu.driver.present_timed()?;
                    stats.swap_time = swap.elapsed();
                    stats.gpu_display_reused = gpu.driver.reused_display();
                    stats.program_memory_hits = gpu.driver.memory_hits();
                    [stats.program_hits, stats.program_links] = gpu.driver.program_counts();
                    stats.gpu_renderer = Some(gpu.driver.renderer.clone());
                    stats.gpu_batches = gpu.driver.calls;
                    stats.gpu_atlas_bytes = gpu.driver.atlas_bytes();
                    stats.gpu_partial = gpu.driver.partial();
                    Ok(stats)
                });
            match result {
                Ok(mut stats) => {
                    // A successful window frame supersedes any old CPU snapshot.
                    // Keep the separate offscreen renderer's last-image contract.
                    if stats.gpu_readback_bytes == 0 {
                        scene.pixels = Vec::new();
                    }
                    stats.gpu_open_time = opening;
                    stats.gpu_retries = attempt;
                    *output = Some(stats);
                    self.software = false;
                    return None;
                }
                Err(reason) => {
                    scene.redraw_all();
                    self.software = true;
                    self.gpu = None;
                    if attempt == 0
                        && let Ok(g) = open(self.adapter)
                    {
                        self.gpu = Some(g);
                        continue;
                    }
                    self.disabled = Some(reason.clone());
                    return Some(reason);
                }
            }
        }
        None
    }
}

struct Graphics {
    driver: Driver,
}
impl Graphics {
    fn open(window: Arc<Window>, adapter: Option<u64>) -> Result<Self, String> {
        Ok(Self {
            driver: Driver::open(window, adapter)?,
        })
    }
}
impl RenderBackend for Graphics {
    fn submit(&mut self, frame: Frame<'_>, s: &mut Scene, stats: &mut Stats) -> Result<(), Error> {
        self.driver.scratch_limit(s.gpu_budget.isolation_bytes);
        s.paint_error = None;
        // The driver retains the target between presents. A backdrop filter
        // is a non-local reader and needs pixels outside the dirty rectangles.
        let viewport = Rect::new(0, 0, s.width as i32, s.height as i32).ok_or(Error::Surface)?;
        let mut parts = Vec::with_capacity(frame.regions.len() + 1);
        let mut covered = 0;
        if s.effects.values().any(|f| f.backdrop_blur > 0.) {
            parts.push(viewport);
        } else if let Some(area) = frame.regions.iter().copied().reduce(Rect::bounding_box)
            && cfg!(windows)
            && area != viewport
            && frame.commands.iter().enumerate().any(|(i, d)| {
                if i < covered {
                    return false;
                }
                let n = &s.nodes[&d.node.1];
                if n.opacity >= 1. || n.visible_axes == [false; 2] {
                    return false;
                }
                // paint_region includes all overflow descendants for square
                // groups. Avoid visiting nested subtrees a second time.
                if n.clip_radius == 0. && !s.effects.contains_key(&d.node) {
                    covered = n.end;
                }
                let region = s.paint_region(frame.commands, i);
                frame
                    .regions
                    .iter()
                    .any(|r| region.intersection(*r).is_some())
            })
        {
            // A translated Skia saveLayer can round antialiased coverage
            // differently from the same group on the full target. Preserve
            // the device origin when replaying translucent overflow.
            // A single disjoint device pixel keeps the same clip origin
            // without replaying the entire bridge to the damaged region.
            let [l, t, _, _] = area.edges();
            let origin = Rect::new(0, 0, 1, 1).unwrap();
            let anchor = l > 0 || t > 0;
            // The scene has already expanded damage. An isolated fringe or
            // a filtered pixel cannot be introduced after that pass.
            if anchor
                && (s
                    .disk_damage
                    .iter()
                    .any(|r| r.intersection(origin).is_some())
                    || frame.commands.iter().enumerate().any(|(i, d)| {
                        let n = &s.nodes[&d.node.1];
                        if s.effects.contains_key(&d.node)
                            || s.has_fields(d.node)
                            || !n.shadows().is_empty()
                            || !n.inset_shadows.is_empty()
                        {
                            return s
                                .paint_region(frame.commands, i)
                                .intersection(origin)
                                .is_some();
                        }
                        if d.clip.intersection(origin).is_none() {
                            return false;
                        }
                        if matches!(n.visual, Visual::Text(..)) {
                            return skia_cpu::ink_damage(n, *d, &mut s.fonts, s.scale)
                                .intersection(origin)
                                .is_some();
                        }
                        d.bounds.intersection(origin).is_some()
                            && (n.transformed
                                || n.clip_radius != 0.
                                || n.gradient.is_some()
                                || n.decoration.border.is_some()
                                || n.decoration.radii != [0.; 4]
                                || n.side_frame.is_some()
                                || !matches!(n.visual, Visual::Empty | Visual::Panel(_, 0.)))
                    }))
            {
                parts.push(viewport);
            } else {
                if anchor {
                    parts.push(origin);
                }
                parts.extend_from_slice(frame.regions);
            }
        } else {
            parts.extend_from_slice(frame.regions);
        }
        self.driver
            .submit(|canvas| {
                let mark = canvas.save();
                skia_cpu::retained::clip_damage(canvas, &parts);
                let result =
                    skia_cpu::retained::composite::render(s, frame.commands, canvas, stats);
                canvas.restore_to_count(mark);
                result
            })
            .map_err(|_| Error::Surface)??;
        stats.gpu_scratch_bytes = self.driver.scratch_bytes();
        stats.damage = parts.iter().copied().reduce(Rect::bounding_box);
        stats.regions = parts;
        Ok(())
    }
}
/// A completed asynchronous offscreen transfer.
#[cfg(not(target_arch = "wasm32"))]
pub struct Readback {
    /// Physical dimensions when queued.
    pub size: [u32; 2],
    /// Opaque RGBA8, top row first.
    pub rgba: Vec<u8>,
}
/// Persistent offscreen Skia GPU renderer. Frames keep GPU resources and pixels
/// between calls. Keep it on the creating thread and request readback only
/// when a CPU snapshot of the entire framebuffer is required.
#[cfg(not(target_arch = "wasm32"))]
pub struct SkiaGpuRenderer {
    gpu: Graphics,
    token: u64,
    scene: Option<u64>,
}
#[cfg(not(target_arch = "wasm32"))]
impl SkiaGpuRenderer {
    /// Create a retained offscreen context, optionally selecting a DXGI adapter.
    pub fn new(adapter: Option<u64>) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            gpu: Graphics {
                driver: Driver::offscreen(adapter)?,
            },
            token: NEXT.fetch_add(1, Ordering::Relaxed),
            scene: None,
        })
    }
    /// Name of the current Vulkan renderer and selected adapter.
    pub fn renderer(&self) -> &str {
        &self.gpu.driver.renderer
    }
    /// Pin this Windows display across a planned gap between offscreen renderers.
    /// Drop the lease on the same thread after opening the replacement, or
    /// immediately on memory pressure or device loss. No Skia objects are shared.
    #[cfg(windows)]
    pub fn display_lease(&self) -> super::DisplayLease {
        self.gpu.driver.display_lease()
    }
    /// Recreate the context after device loss. The next submission replays the full scene.
    pub fn recreate(&mut self, adapter: Option<u64>) -> Result<(), String> {
        *self = Self::new(adapter)?;
        Ok(())
    }
    /// Allocated scratch and retained intermediate bytes in the current context.
    pub fn effect_bytes(&self) -> usize {
        self.gpu.driver.scratch_bytes()
    }
    /// Release inactive scratch and filtered intermediates between frames.
    pub fn trim_effects(&mut self) -> Result<(), String> {
        self.gpu.driver.trim_effects()?;
        Ok(())
    }
    /// Prepare the Windows device and program cache before any Skia GPU window.
    /// Poll the task, join when ready and call `attach()` on the event thread.
    /// Keep the lease until the first renderer opens with the same adapter.
    #[cfg(windows)]
    pub fn prepare_device(
        adapter: Option<u64>,
    ) -> std::thread::JoinHandle<Result<(super::PreparedDisplay, [usize; 2]), String>> {
        ruvis_skia::prepare_display(adapter)
    }
    /// Spawn before any Skia GPU windows open. Poll is_finished before joining.
    /// The worker drops its own context before handing back the binary cache counts.
    pub fn prewarm(adapter: Option<u64>) -> std::thread::JoinHandle<Result<[usize; 2], String>> {
        std::thread::spawn(move || {
            let mut driver = Driver::offscreen(adapter)?;
            driver.begin([1, 1])?;
            Ok(driver.program_counts())
        })
    }
    /// Number of binary hits and source links for this renderer.
    pub fn program_counts(&self) -> [usize; 2] {
        self.gpu.driver.program_counts()
    }
    /// Wait for completion after rendering. Intended only for measurement.
    pub fn finish(&mut self) -> Result<(), String> {
        self.gpu.driver.finish()
    }
    /// Enqueue one RGBA8 framebuffer transfer and return its byte count.
    /// A second request before completion returns an error.
    pub fn request_readback(&mut self) -> Result<usize, String> {
        self.gpu.driver.request_pixels()
    }
    /// Poll the pending transfer without waiting. Output is top-down RGBA8.
    pub fn poll_readback(&mut self) -> Result<Option<Readback>, String> {
        Ok(self.gpu.driver.poll_pixels()?.map(|(size, rgba)| Readback {
            size: size.map(|v| v as u32),
            rgba,
        }))
    }
    /// Replay the scene on damage, without software fallback. When readback is false,
    /// Scene::pixels continues to hold the last CPU-visible image.
    pub fn render(&mut self, s: &mut Scene, readback: bool) -> Result<Stats, String> {
        s.run_frames();
        let gpu = &mut self.gpu;
        if self.scene != Some(s.id) {
            self.scene = Some(s.id);
            s.redraw_all()
        }
        gpu.driver.begin([s.width as i32, s.height as i32])?;
        if s.offscreen_frame == self.token {
            s.offscreen_frame = 0
        } else {
            s.redraw_all()
        }
        let frame = s.render_to(|s, parts, stats| s.dispatch_frame(gpu, parts, stats));
        s.offscreen_frame = self.token;
        let mut stats = frame.map_err(|e| {
            self.scene = None;
            s.redraw_all();
            format!("Offscreen rendering failed: {e:?}")
        })?;
        if let Err(error) = gpu.driver.flush().and_then(|_| {
            if readback {
                s.resize_backing();
                gpu.driver.read_rgb(&mut s.pixels)?;
                stats.gpu_readback_bytes = s.pixels.len() * 4;
            }
            Ok(())
        }) {
            self.scene = None;
            s.redraw_all();
            return Err(error);
        }
        stats.gpu_display_reused = gpu.driver.reused_display();
        stats.program_memory_hits = gpu.driver.memory_hits();
        [stats.program_hits, stats.program_links] = gpu.driver.program_counts();
        stats.gpu_renderer = Some(gpu.driver.renderer.clone());
        stats.gpu_batches = gpu.driver.calls;
        stats.gpu_atlas_bytes = gpu.driver.atlas_bytes();
        Ok(stats)
    }
}

#[cfg(test)]
mod ganesh {
    use super::*;
    fn outside(outer: Rect, inner: Rect) -> impl Iterator<Item = Rect> {
        let [l, t, r, b] = outer.edges();
        let [x, y, u, v] = inner.edges();
        [
            Rect::new(l, t, r, y),
            Rect::new(l, v, r, b),
            Rect::new(l, y, x, v),
            Rect::new(u, y, r, v),
        ]
        .into_iter()
        .flatten()
    }
    #[cfg(all(test, windows))]
    mod tests {
        static EVENT: std::sync::Mutex<()> = std::sync::Mutex::new(());
        use super::*;
        #[test]
        #[ignore = "requires Windows Vulkan"]
        fn offscreen_border_mesh() {
            let _event = EVENT.lock().unwrap();
            use taffy::prelude::*;
            for k in [1, 2] {
                let mut scene = Scene::new(240 * k, 120 * k, k as f32).unwrap();
                for x in [16., 128.] {
                    let node = scene
                        .append(
                            scene.root(),
                            Style {
                                position: Position::Absolute,
                                inset: taffy::Rect {
                                    left: length(x),
                                    top: length(16.),
                                    right: auto(),
                                    bottom: auto(),
                                },
                                size: Size {
                                    width: length(64.),
                                    height: length(64.),
                                },
                                border: taffy::Rect::length(4.),
                                ..Default::default()
                            },
                            Visual::Panel(Ink::Rgb(0xffffff), 0.),
                        )
                        .unwrap();
                    scene
                        .set_border_colors(
                            node,
                            Some([0xff0000, 0x008000, 0x0000ff, 0xff00ff].map(Ink::Rgb)),
                        )
                        .unwrap();
                }
                scene.render().unwrap();
                let software = scene.pixels().to_vec();
                let stats = scene.render_skia_gpu().unwrap();
                assert!(stats.gpu_renderer.is_some());
                assert_eq!(scene.snapshot().unwrap().size, [240 * k, 120 * k]);
                let px = |x: u32, y: u32| scene.pixels()[(y * 240 * k + x) as usize];
                for x in [16, 128] {
                    assert_eq!(px((x + 32) * k, 17 * k), 0xff0000);
                    assert_eq!(px((x + 62) * k, 48 * k), 0x008000);
                    assert_eq!(px((x + 32) * k, 78 * k), 0x0000ff);
                    assert_eq!(px((x + 1) * k, 48 * k), 0xff00ff);
                    eprintln!(
                        "{k} {x} {:?}",
                        (1..=4 * k)
                            .map(|i| px((x + 64) * k - i, 80 * k - i) & 255)
                            .collect::<Vec<_>>()
                    );
                }
                let gpu = scene.pixels().to_vec();
                scene.render().unwrap();
                assert_eq!(scene.pixels(), software);
                scene.render_skia_gpu().unwrap();
                assert_eq!(scene.pixels(), gpu);
            }
        }
        #[test]
        fn partition_covers_every_pixel_once_even_at_clipped_edges() {
            let outer = Rect::new(3, 7, 11, 12).unwrap();
            for x in 3..11 {
                for y in 7..12 {
                    for r in x + 1..=11 {
                        for b in y + 1..=12 {
                            let inner = Rect::new(x, y, r, b).unwrap();
                            let mut coverage = [0; 40];
                            for part in outside(outer, inner).chain(std::iter::once(inner)) {
                                let [left, top, right, bottom] = part.edges();
                                assert_eq!(part.intersection(outer), Some(part));
                                for row in top..bottom {
                                    for col in left..right {
                                        coverage[((row - 7) * 8 + col - 3) as usize] += 1;
                                    }
                                }
                            }
                            assert_eq!(coverage, [1; 40]);
                        }
                    }
                }
            }
        }

        fn opacity_scene() -> (Scene, Handle, Handle) {
            use taffy::prelude::{Position, Size, auto, length};
            let style = |left: f32, top: f32, width: f32, height: f32| Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(left),
                    top: length(top),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(width),
                    height: length(height),
                },
                ..Default::default()
            };
            let mut scene = Scene::new(840, 480, 1.).unwrap();
            scene.prefer_skia_gpu(true);
            scene.set_skia_gpu_readback(true);
            let parent = scene
                .append(
                    scene.root(),
                    style(10., 10., 820., 460.),
                    Visual::Panel(Ink::Rgb(0), 0.),
                )
                .unwrap();
            scene
                .set_gradient(
                    parent,
                    Some(LinearGradient {
                        from: Ink::Rgb(0x2233aa),
                        to: Ink::Rgb(0xee7733),
                        start: [0.1, 0.2],
                        end: [0.7, 0.9],
                    }),
                )
                .unwrap();
            scene.set_opacity(parent, 0.6).unwrap();
            let child = scene
                .append(
                    parent,
                    style(42., 32., 60., 28.),
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            (scene, parent, child)
        }

        #[allow(deprecated)]
        fn verify_partial_frames(events: &winit::event_loop::EventLoop<()>) {
            let window = Arc::new(
                events
                    .create_window(
                        Window::default_attributes()
                            .with_inner_size(winit::dpi::PhysicalSize::new(840, 480)),
                    )
                    .unwrap(),
            );
            let (mut gpu, parent, child) = opacity_scene();
            let (mut cpu, reference, other) = opacity_scene();
            let mut host = Slot::default();
            for step in 0..20 {
                for (scene, a, b) in [(&mut gpu, parent, child), (&mut cpu, reference, other)] {
                    match step {
                        1 => scene
                            .apply(std::vec![Change::Visual(
                                b,
                                Visual::Panel(Ink::Rgb(0x009030), 0.)
                            )])
                            .unwrap(),
                        2 => scene.set_opacity(a, 0.35).unwrap(),
                        3 => scene.set_opacity(b, 0.4).unwrap(),
                        4 => {
                            scene.control(b, "Action", Role::Button).unwrap();
                            scene.dispatch(Input::Down(54, 44));
                        }
                        5 => {
                            scene.dispatch(Input::Up(54, 44));
                            scene.dispatch(Input::Focus(b));
                        }
                        6 => scene.set_focus_ring(b, false).unwrap(),
                        7 => scene.set_focus_ring(b, true).unwrap(),
                        8 => {
                            scene.dispatch(Input::Down(54, 44));
                        }
                        9..=16 | 19 => {
                            let (bg, color) = if step >= 13 {
                                (0, 0x3ff23f)
                            } else if step % 2 == 1 {
                                (0x292929, 0x424242)
                            } else {
                                (0xffffff, 0xe0e0e0)
                            };
                            scene.set_disabled(b, true).unwrap();
                            scene.set_gradient(a, None).unwrap();
                            let group = matches!(step, 11 | 12 | 14);
                            scene.set_opacity(a, if group { 0.7 } else { 1. }).unwrap();
                            scene.set_opacity(b, if group { 1. } else { 0.7 }).unwrap();
                            let fill = if group { Ink::Rgba(0) } else { Ink::Rgb(bg) };
                            scene
                                .apply(vec![
                                    Change::Visual(scene.root(), Visual::Panel(Ink::Rgb(bg), 0.)),
                                    Change::Visual(a, Visual::Panel(fill, 0.)),
                                    Change::Visual(b, Visual::Panel(Ink::Rgb(color), 0.)),
                                ])
                                .unwrap();
                            if step >= 15 {
                                let mut layout = scene.properties(b).unwrap().1.clone();
                                layout.border = if step == 19 {
                                    taffy::Rect {
                                        left: taffy::prelude::length(0.),
                                        top: taffy::prelude::length(2.),
                                        right: taffy::prelude::length(3.),
                                        bottom: taffy::prelude::length(4.),
                                    }
                                } else {
                                    taffy::Rect::length(1.)
                                };
                                scene
                                    .set_decoration(
                                        b,
                                        Decoration {
                                            border: Some(Ink::Rgb(color)),
                                            ..Default::default()
                                        },
                                    )
                                    .unwrap();
                                scene
                                    .apply(vec![
                                        Change::Layout(b, Box::new(layout)),
                                        Change::Visual(
                                            b,
                                            Visual::Panel(
                                                if matches!(step, 15 | 19) {
                                                    Ink::Rgba(0)
                                                } else {
                                                    Ink::Rgb(color)
                                                },
                                                0.,
                                            ),
                                        ),
                                    ])
                                    .unwrap();
                            }
                        }
                        17 | 18 => {
                            scene.set_opacity(b, 1.).unwrap();
                            scene
                                .set_decoration(
                                    b,
                                    Decoration {
                                        radii: [5.; 4],
                                        ..Default::default()
                                    },
                                )
                                .unwrap();
                            scene
                                .set_inset_outline(
                                    b,
                                    (step == 17).then_some((2., Ink::Rgb(0xff00ff))),
                                )
                                .unwrap();
                        }
                        _ => {}
                    }
                }
                cpu.render().unwrap();
                let mut frame = None;
                assert_eq!(host.draw(&mut gpu, &window, &mut frame), None);
                let stats = frame.unwrap();
                // Ganesh owns glyph and shader caches. No Ruvis atlas is allocated.
                assert_eq!(stats.gpu_atlas_bytes, 0);
                assert!(stats.gpu_renderer.is_some() && stats.gpu_fallback.is_none());
                if step < 4 {
                    // Skia retains the full parent group, plus any nested isolation.
                    let child = if step == 3 { 60 * 28 } else { 0 };
                    assert_eq!(stats.composition_bytes, (820 * 460 + child) * 4);
                }
                if matches!(step, 17 | 18) {
                    for scene in [&gpu, &cpu] {
                        for y in 42..45 {
                            assert_eq!(
                                scene.pixels()[y * 840 + 70],
                                if step == 17 && y < 44 {
                                    0xff00ff
                                } else {
                                    0x3ff23f
                                }
                            );
                        }
                    }
                }
                if matches!(step, 9..=16 | 19) {
                    let color = if matches!(step, 13 | 15 | 19) {
                        0x2ca92c
                    } else if step >= 14 {
                        0x2caa2c
                    } else if step % 2 == 1 {
                        0x3a3a3a
                    } else {
                        0xe9e9e9
                    };
                    for scene in [&gpu, &cpu] {
                        if step == 19 {
                            assert_eq!(scene.pixels()[43 * 840 + 60], color);
                            assert_eq!(scene.pixels()[44 * 840 + 60], 0);
                            assert_eq!(scene.pixels()[50 * 840 + 52], 0);
                        }
                        assert_eq!(scene.pixels()[42 * 840 + 60], color, "step {step}");
                        assert_eq!(
                            scene.pixels()[50 * 840 + 60],
                            if matches!(step, 15 | 19) { 0 } else { color },
                            "step {step}"
                        );
                    }
                }
                if step == 1 {
                    assert_eq!(stats.damage, Rect::new(52, 42, 112, 70))
                }
                let peak = gpu
                    .pixels()
                    .iter()
                    .zip(cpu.pixels())
                    .flat_map(|(&a, &b)| {
                        [0, 8, 16]
                            .map(|shift| ((a >> shift) & 255u32).abs_diff((b >> shift) & 255u32))
                    })
                    .max()
                    .unwrap();
                assert!(peak <= 3, "step {step} peak {peak}");
            }
            // Compare the complete frame, including antialiased corners and glyph edges.
            let mut samples = Vec::new();
            for scene in [&mut gpu, &mut cpu] {
                use taffy::prelude::*;
                let container = scene
                    .append(
                        scene.root(),
                        Style {
                            position: Position::Absolute,
                            inset: taffy::Rect {
                                left: length(200.),
                                top: length(100.),
                                right: auto(),
                                bottom: auto(),
                            },
                            size: Size {
                                width: length(40.),
                                height: length(80.),
                            },
                            ..Default::default()
                        },
                        Visual::Empty,
                    )
                    .unwrap();
                scene.set_overflow_visible(container, true, false).unwrap();
                let tile = scene
                    .append(
                        container,
                        Style {
                            position: Position::Absolute,
                            size: Size {
                                width: length(100.),
                                height: length(60.),
                            },
                            border: taffy::Rect::length(4.),
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0x202020), 12.),
                    )
                    .unwrap();
                scene
                    .set_border_colors(
                        tile,
                        Some([0xff0000, 0x00ff00, 0x0000ff, 0xffffff].map(Ink::Rgb)),
                    )
                    .unwrap();
                scene
                    .append(
                        tile,
                        Style {
                            padding: taffy::Rect::length(6.),
                            ..Default::default()
                        },
                        Visual::Text("Hg".into(), 18., 400, Ink::Rgb(0xffffff)),
                    )
                    .unwrap();
                let flow = scene
                    .append(
                        scene.root(),
                        Style {
                            position: Position::Absolute,
                            display: Display::Block,
                            inset: taffy::Rect {
                                left: length(350.),
                                top: length(100.),
                                right: auto(),
                                bottom: auto(),
                            },
                            size: Size {
                                width: length(200.),
                                height: length(140.),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0xffffff), 0.),
                    )
                    .unwrap();
                scene
                    .append(
                        flow,
                        Style {
                            float: taffy::Float::Left,
                            display: Display::Block,
                            size: Size {
                                width: length(60.),
                                height: length(40.),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0x7799cc), 0.),
                    )
                    .unwrap();
                let copy=scene.append(flow,Style{display:Display::Block,..Default::default()},
                Visual::Text("Lines start beside the float and extend to the full width after the floating margin box ends.".into(),14.,400,Ink::Rgb(0))).unwrap();
                scene
                    .set_text_style(
                        copy,
                        TextStyle {
                            wrap: true,
                            line_height: Some(20.),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                samples.push(container);
            }
            for alpha in [1., 0.5] {
                gpu.set_opacity(samples[0], alpha).unwrap();
                cpu.set_opacity(samples[1], alpha).unwrap();
                cpu.render().unwrap();
                let mut frame = None;
                assert_eq!(host.draw(&mut gpu, &window, &mut frame), None);
                let stats = frame.unwrap();
                assert_eq!(stats.gpu_atlas_bytes, 0);
                assert!(stats.gpu_batches > 0 && !stats.skia_fallback);
                for row in 100..240 {
                    let span = row * 840 + 350..row * 840 + 550;
                    assert_eq!(
                        &cpu.pixels()[span.clone()],
                        &gpu.pixels()[span],
                        "flow row {row}"
                    );
                }
                if alpha == 1. {
                    for (x, y, c) in [
                        (250, 102, 0xff0000),
                        (298, 130, 0x00ff00),
                        (250, 158, 0x0000ff),
                        (202, 130, 0xffffff),
                    ] {
                        assert_eq!(gpu.pixels()[y * 840 + x], c);
                        assert_eq!(cpu.pixels()[y * 840 + x], c);
                    }
                }
                if alpha == 0.5 {
                    assert_ne!(gpu.pixels()[130 * 840 + 298], 0x00ff00);
                }
                let peak = gpu
                    .pixels()
                    .iter()
                    .zip(cpu.pixels())
                    .flat_map(|(&a, &b)| {
                        [0, 8, 16]
                            .map(|shift| ((a >> shift) & 255u32).abs_diff((b >> shift) & 255u32))
                    })
                    .max()
                    .unwrap();
                eprintln!("Rounded border and text, opacity {alpha}, peak channel delta {peak}");
                assert!(peak <= 3);
            }
            let mut editor = Scene::new(840, 480, 1.).unwrap();
            editor.prefer_skia_gpu(true);
            editor.set_skia_gpu_readback(true);
            let h = editor
                .append(
                    editor.root(),
                    Style {
                        size: taffy::Size {
                            width: taffy::style_helpers::length(200.),
                            height: taffy::style_helpers::length(32.),
                        },
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgba(0), 0.),
                )
                .unwrap();
            editor.text_field(h, "Value", "Alex").unwrap();
            editor
                .set_text_style(
                    h,
                    TextStyle {
                        line_height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap();
            editor.set_editor_font(h, 14., 400).unwrap();
            let mut frame = None;
            assert_eq!(host.draw(&mut editor, &window, &mut frame), None);
            editor.dispatch(Input::Tab(false));
            for (bg, expected) in [(0xffffff, 0x3367d1), (0x292929, 0x083ca6), (0, 0x00349e)] {
                editor
                    .apply(vec![Change::Visual(
                        editor.root(),
                        Visual::Panel(Ink::Rgb(bg), 0.),
                    )])
                    .unwrap();
                assert_eq!(host.draw(&mut editor, &window, &mut frame), None);
                assert!(frame.take().unwrap().gpu_renderer.is_some());
                assert_eq!(editor.pixels()[7 * 840 + 12], expected);
            }
        }
        #[test]
        fn translucent_color_is_premultiplied_and_accent_is_resolved() {
            let rgba = |ink, accent| {
                let mut pixel = Pixmap::new(1, 1).unwrap();
                assert!(skia_cpu::on_pixmap(&mut pixel, |c| {
                    c.clear(skia_cpu::color(ink, accent));
                }));
                std::array::from_fn(|i| f32::from(pixel.data()[i]) / 255.)
            };
            assert_eq!(rgba(Ink::Accent, 0x00ff00), [0., 1., 0., 1.]);
            assert_eq!(
                rgba(Ink::Rgba(0xff000080), 0),
                [128. / 255., 0., 0., 128. / 255.]
            );
            assert_eq!(rgba(Ink::Rgba(0x12345600), 0), [0.; 4]);
        }

        // Keep driver recovery observable even when the historical atlas
        // allocation probes fail before the first injected swap.
        #[test]
        #[ignore = "Requires an interactive Windows desktop and a Vulkan driver"]
        fn ganesh_recovers_after_swap_failure_and_window_reopen() {
            let _event = EVENT.lock().unwrap();
            use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
            let events = EventLoop::builder().with_any_thread(true).build().unwrap();
            let (_scene, _host, _window) = verify_swap_recovery(&events);
        }

        #[allow(deprecated)]
        fn verify_swap_recovery(
            events: &winit::event_loop::EventLoop<()>,
        ) -> (Scene, Slot, Arc<Window>) {
            let window = Arc::new(
                events
                    .create_window(
                        Window::default_attributes()
                            .with_inner_size(winit::dpi::PhysicalSize::new(180, 90)),
                    )
                    .unwrap(),
            );
            let mut s = Scene::new(180, 90, 1.).unwrap();
            s.prefer_skia_gpu(true);
            s.set_skia_gpu_readback(true);
            let adapter = std::env::var("RUVIS_TEST_LUID")
                .ok()
                .map(|id| id.parse().unwrap());
            s.set_skia_gpu_adapter(adapter);
            let mut host = Slot {
                adapter,
                fail_swaps: 1,
                ..Default::default()
            };
            let fill = |c| Change::Visual(s.root(), Visual::Panel(Ink::Rgb(c), 0.));
            let red = fill(0xff0000);
            let blue = fill(0x0000ff);
            s.apply(std::vec![red]).unwrap();
            let mut frame = None;
            assert_eq!(host.draw(&mut s, &window, &mut frame), None);
            let replay = frame.take().unwrap();
            assert!(replay.gpu_renderer.is_some() && !replay.skia_fallback);
            assert_eq!(replay.gpu_retries, 1);
            assert_eq!(replay.damage, Rect::new(0, 0, 180, 90));
            assert!(replay.program_memory_hits <= replay.program_hits);
            assert_eq!(s.pixels().len(), 180 * 90);
            assert!(s.pixels().iter().all(|&v| v == 0xff0000));
            s.set_skia_gpu_readback(false);
            assert_eq!(host.draw(&mut s, &window, &mut frame), None);
            assert_eq!(frame.take().unwrap().gpu_readback_bytes, 0);
            assert!(s.pixels().is_empty());
            s.request_frame_pixels();
            assert_eq!(host.draw(&mut s, &window, &mut frame), None);
            assert_eq!(frame.take().unwrap().gpu_readback_bytes, 180 * 90 * 4);
            assert_eq!(s.pixels().len(), 180 * 90);
            assert!(s.pixels().iter().all(|&v| v == 0xff0000));
            s.capture_next = false;
            s.set_skia_gpu_readback(true);
            host.fail_swaps = 2;
            s.apply(std::vec![blue]).unwrap();
            assert_eq!(
                host.draw(&mut s, &window, &mut frame).as_deref(),
                Some("Injected swap failure")
            );
            assert!(frame.is_none());
            assert_eq!(s.render().unwrap().damage, Rect::new(0, 0, 180, 90));
            assert!(s.pixels().iter().all(|&v| v == 0x0000ff));
            // Recover from two consecutive failed presents without toggling
            // the application preference or requiring another user edit.
            s.request_skia_gpu_reset();
            assert!(host.draw(&mut s, &window, &mut frame).is_none());
            assert!(frame.take().unwrap().gpu_renderer.is_some());
            assert!(s.pixels().iter().all(|&v| v == 0x0000ff));
            s.set_skia_gpu_retention(std::time::Duration::from_secs(100));
            let (expiry, _, lease) = host.retain_display(&s).unwrap();
            assert!(expiry <= std::time::Instant::now() + std::time::Duration::from_secs(30));
            drop(lease);
            let bridge = host.share_display(adapter).unwrap();
            assert!(
                host.share_display(Some(adapter.unwrap_or_default().wrapping_add(1)))
                    .is_none()
            );
            s.prefer_skia_gpu(false);
            assert!(host.draw(&mut s, &window, &mut frame).is_none());
            s.prefer_skia_gpu(true);
            assert!(host.draw(&mut s, &window, &mut frame).is_none());
            let reopened = frame.take().unwrap();
            assert!(reopened.gpu_renderer.is_some() && !reopened.skia_fallback);
            assert!(reopened.gpu_display_reused);
            drop(bridge);

            // A second window sharing the display must not destroy the first
            // context or leave the wrong framebuffer bound after it retires.
            let second = Arc::new(
                events
                    .create_window(
                        Window::default_attributes()
                            .with_inner_size(winit::dpi::PhysicalSize::new(180, 90)),
                    )
                    .unwrap(),
            );
            let mut second_scene = Scene::new(180, 90, 1.).unwrap();
            second_scene.prefer_skia_gpu(true);
            second_scene.set_skia_gpu_adapter(adapter);
            let mut second_host = Slot::default();
            assert!(
                second_host
                    .draw(&mut second_scene, &second, &mut frame)
                    .is_none()
            );
            assert!(frame.take().unwrap().gpu_renderer.is_some());
            let original = host.gpu.as_ref().unwrap().driver.renderer.clone();
            assert_eq!(second_host.gpu.as_ref().unwrap().driver.renderer, original);
            if adapter.is_some()
                && let Ok(other) = std::env::var("RUVIS_OTHER_LUID")
            {
                s.set_skia_gpu_adapter(Some(other.parse().unwrap()));
                assert_eq!(host.draw(&mut s, &window, &mut frame), None);
                let switched = frame.take().unwrap().gpu_renderer.unwrap();
                assert_ne!(switched, original);
                assert!(s.pixels().iter().all(|&v| v == 0x0000ff));
                s.set_skia_gpu_adapter(adapter);
                assert!(host.draw(&mut s, &window, &mut frame).is_none());
                assert_eq!(frame.take().unwrap().gpu_renderer.unwrap(), original);
                assert!(s.pixels().iter().all(|&v| v == 0x0000ff));
                std::eprintln!("recovered {original} -> {switched} -> {original}");
            }
            drop(second_host);
            s.redraw_all();
            assert!(host.draw(&mut s, &window, &mut frame).is_none());
            assert!(frame.take().unwrap().gpu_renderer.is_some());
            assert!(s.pixels().iter().all(|&v| v == 0x0000ff));

            (s, host, window)
        }

        #[test]
        #[ignore = "Requires an interactive Windows desktop and a Vulkan driver"]
        #[allow(deprecated)]
        fn swap_failure_replays_then_falls_back() {
            let _event = EVENT.lock().unwrap();
            use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
            let events = EventLoop::builder().with_any_thread(true).build().unwrap();
            verify_partial_frames(&events);
            let (mut s, mut host, window) = verify_swap_recovery(&events);
            let mut frame = None;
            let label = s
                .append(
                    s.root(),
                    Style::default(),
                    Visual::Text("Atlas".into(), 16., 400, Ink::Rgb(0xffffff)),
                )
                .unwrap();
            assert!(host.draw(&mut s, &window, &mut frame).is_none());
            let first = frame.take().unwrap();
            assert_eq!((first.gpu_uploads, first.gpu_atlas_bytes), (0, 0));
            assert!(first.gpu_batches > 0 && first.gpu_fallback.is_none());
            s.set_opacity(label, 0.5).unwrap();
            assert!(host.draw(&mut s, &window, &mut frame).is_none());
            assert_eq!(frame.take().unwrap().gpu_uploads, 0);
        }
    }
}
