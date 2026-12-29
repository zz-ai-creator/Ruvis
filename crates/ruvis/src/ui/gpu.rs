//! Desktop host adapter. The software path remains available on every frame.
#[cfg(any(windows, target_arch = "wasm32"))]
use super::text::{CacheKey, Color, GlyphCache};
use super::*;
use backend::{Frame, RenderBackend};
mod effects;
use ruvis_gles::{Driver, Instance, SIDE};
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

    fn texture_node(&self, h: Handle) -> bool {
        #[cfg(all(windows, feature = "texture-d3d11"))]
        {
            self.textures.contains_key(&h)
        }
        #[cfg(not(all(windows, feature = "texture-d3d11")))]
        {
            let _ = h;
            false
        }
    }
    fn effect_tile(&self, h: Handle) -> bool {
        let n = &self.nodes[&h.1];
        self.effects.contains_key(&h)
            || self.has_fields(h)
            || (n.outer_outline.is_some() && n.outline_pattern != OutlinePattern::Solid)
            || n.inset_shadows
                .iter()
                .any(|s| s.blur != 0. || s.x != 0. || s.y != 0. || s.spread < 0.)
    }
    fn unsupported_transform(&self, d: &Draw) -> bool {
        let style = &self.nodes[&d.node.1];
        if style.background_image.is_some() || style.border_pattern != OutlinePattern::Solid {
            return true;
        }
        if self.effect_tile(d.node) {
            return self.texture_node(d.node);
        }
        let n = &self.nodes[&d.node.1];
        // A solid leaf needs only the inverse map and its local shape.
        if n.transformed
            && matches!(n.visual, Visual::Panel(..))
            && self.layout.children(d.node.1).is_ok_and(|c| c.is_empty())
            && n.gradient.is_none()
            && n.decoration.border.is_none()
            && n.border_colors.is_none()
            && !n.has_editor()
            && !n.native
            && n.indicator.is_none()
            && n.inset_outline.is_none()
            && n.outer_outline.is_none()
            && !self.draws_focus_ring(d.node)
            && n.radial_mask.is_none()
            && n.clip_radius == 0.
            && n.shadows().is_empty()
            && n.inset_shadows.is_empty()
            && !self.scrolls.contains_key(&d.node)
            && !self.texture_node(d.node)
        {
            return false;
        }
        // Translation keeps the text raster at device density. Reserve a
        // padded row and column so the filtered quad fits one atlas entry.
        if n.transformed
            && n.world.is_translate()
            && matches!(n.visual, Visual::Text(..))
            && n.local.is_some_and(|r| {
                let [l, t, r, b] = r.edges();
                r.abs_diff(l).max(b.abs_diff(t)) < self.gpu_budget.atlas_side as u32
            })
            && !n.has_editor()
            && n.opacity == 1.
            && !n.native
            && n.inset_outline.is_none()
            && n.outer_outline.is_none()
            && !self.draws_focus_ring(d.node)
            && n.radial_mask.is_none()
            && n.clip_radius == 0.
            && !n.clip_children
            && n.shadows().is_empty()
            && n.inset_shadows.is_empty()
            && n.indicator.is_none()
            && n.visible_axes == [false; 2]
        {
            return false;
        }
        n.transformed
            && !(matches!(&n.visual, Visual::Vector(v) if !matches!(v.0.as_ref(),primitives::Geometry::Mixed(_)))
                && n.radial_mask.is_none()
                && n.shadows().is_empty()
                && n.outer_outline.is_none()
                && n.inset_shadows.is_empty()
                && !n.has_editor()
                && n.clip_radius == 0.
                && n.opacity == 1.)
            && !(self.texture_node(d.node)
                && n.radial_mask.is_none()
                && matches!(n.visual, Visual::Empty))
    }

    /// Prefer an ANGLE desktop surface for this scene. Headless render()
    /// produces software pixels unless an active texture requires hardware.
    /// See Stats for the active path.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prefer_angle(&mut self, enabled: bool) {
        self.angle = enabled
    }
    /// Prepare ANGLE concurrently with initial Windows desktop window creation.
    /// Enabled by default for scenes preferring ANGLE. Set before entering the
    /// desktop loop. Disable when managing device preparation externally.
    #[cfg(windows)]
    pub fn set_angle_prewarm(&mut self, enabled: bool) {
        self.angle_prewarm = enabled;
    }
    #[cfg(windows)]
    pub(crate) fn startup_angle(&self) -> Option<(Option<u64>, bool, bool)> {
        (self.angle && !self.defer_angle()).then_some((
            self.angle_adapter,
            self.native_effects,
            self.angle_prewarm,
        ))
    }
    /// Defer initial ANGLE startup for this many successful software presents.
    /// Configure before launch. No additional redraw is scheduled.
    #[cfg(windows)]
    pub fn set_angle_start_delay(&mut self, frames: u32) {
        self.angle_delay = frames;
    }
    #[cfg(windows)]
    pub(crate) fn defer_angle(&self) -> bool {
        #[cfg(feature = "texture-d3d11")]
        if !self.textures.is_empty() {
            return false;
        }
        self.angle && self.angle_delay != 0
    }
    #[cfg(windows)]
    pub(crate) fn presented_angle_delay(&mut self) {
        self.angle_delay = self.angle_delay.saturating_sub(1);
    }
    /// Keep a display between windows in run_windows. Default zero, capped at 30s.
    #[cfg(windows)]
    pub fn set_angle_retention(&mut self, duration: std::time::Duration) {
        self.angle_retention = duration.min(std::time::Duration::from_secs(30));
    }
    /// Discard a failed or stale desktop context before the next redraw.
    /// The host must schedule a redraw. Does not change backend preference.
    #[cfg(windows)]
    pub fn request_angle_reset(&mut self) {
        self.angle_reset = true;
        self.redraw_all();
    }
    /// Request interval-zero swaps on Windows. May tear or be clamped by EGL.
    /// Default synchronized presentation resumes on the next draw when disabled.
    #[cfg(windows)]
    pub fn set_immediate_present(&mut self, enabled: bool) {
        self.immediate = enabled;
    }

    /// Prefer an interactive software first frame during ANGLE preparation and
    /// when opening a new window while the event loop has no active display.
    /// Off by default. Hardware texture registrations always wait for ANGLE.
    #[cfg(windows)]
    pub fn set_progressive_start(&mut self, enabled: bool) {
        self.progressive = enabled;
    }
    #[cfg(windows)]
    pub(crate) fn software_start_allowed(&self) -> bool {
        #[cfg(feature = "texture-d3d11")]
        if !self.textures.is_empty() {
            return false;
        }
        self.progressive
    }
    /// Select a DXGI adapter by its current 64-bit LUID. None uses the ANGLE default.
    /// Re-query the identifier after reboot. This does not enable GPU rendering.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_angle_adapter(&mut self, luid: Option<u64>) {
        self.angle_adapter = luid
    }
    /// Copy each presented GLES frame into pixels() for diagnostics.
    /// Disabled by default because this synchronizes CPU and GPU.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_angle_readback(&mut self, enabled: bool) {
        self.readback = enabled
    }
    /// Render a complete offscreen GLES frame into pixels(). This diagnostic
    /// creates a fresh ANGLE context and synchronously reads back its canvas.
    /// No software fallback is attempted.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_angle(&mut self) -> Result<Stats, String> {
        AngleRenderer::new(self.angle_adapter)?.render(self, true)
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
    // window closes. The new window must still create its own GL context.
    #[cfg(windows)]
    pub(crate) fn share_display(&self, adapter: Option<u64>) -> Option<ruvis_gles::DisplayLease> {
        if self.adapter != adapter {
            return None;
        }
        Some(self.gpu.as_ref()?.driver.display_lease())
    }

    #[cfg(windows)]
    pub(crate) fn retain_display(
        &self,
        scene: &Scene,
    ) -> Option<(std::time::Instant, Option<u64>, ruvis_gles::DisplayLease)> {
        if scene.angle_retention.is_zero()
            || scene.angle_reset
            || !scene.angle
            || self.adapter != scene.angle_adapter
        {
            return None;
        }
        Some((
            std::time::Instant::now() + scene.angle_retention,
            self.adapter,
            self.gpu.as_ref()?.driver.display_lease(),
        ))
    }
    pub(crate) fn reclaim(&mut self, scene: &mut Scene) {
        #[cfg(all(windows, feature = "texture-d3d11"))]
        if !scene.textures.is_empty() {
            return;
        }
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
        if std::mem::take(&mut scene.angle_reset) {
            *self = Self::default();
            scene.redraw_all();
        }
        if self.adapter != scene.angle_adapter {
            *self = Self {
                adapter: scene.angle_adapter,
                ..Default::default()
            };
            scene.redraw_all();
        }
        if !scene.angle {
            if self.gpu.take().is_some() {
                scene.redraw_all()
            }
            self.disabled = None;
            return None;
        }
        if self.disabled.is_some() {
            return self.disabled.clone();
        }
        if self.software
            && scene
                .nodes
                .values()
                .any(|n| n.draw.is_some() && (n.affine != Affine::default() || n.matrix.is_some()))
        {
            return Some("Transformed subtree".into());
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
        // Unsupported effects must fall back as a whole before any GPU submission.
        let mut unsupported = false;
        for attempt in 0..2 {
            let gpu = self.gpu.as_mut().unwrap();
            if self.software {
                scene.redraw_all()
            }
            let result = gpu
                .driver
                .begin([scene.width as i32, scene.height as i32])
                .and_then(|_| {
                    #[cfg(all(feature = "texture-d3d11", windows))]
                    scene.sync_textures(&mut gpu.driver)?;
                    #[cfg(windows)]
                    gpu.driver.set_immediate(scene.immediate)?;
                    let (timing, previous) = if scene.render_timing {
                        gpu.driver.start_timer()
                    } else {
                        (false, None)
                    };
                    let result = scene
                        .render_to(|s, parts, stats| {
                            unsupported = s.list.iter().any(|d| s.unsupported_transform(d));
                            if unsupported {
                                return Err(Error::Surface);
                            }
                            s.dispatch_frame(gpu, parts, stats)
                        })
                        .map_err(|_| "Unsupported scene or GPU resource limit".to_string());
                    if timing {
                        // Include the final queued instance batch. The blit and
                        // compositor wait remain outside the device sample.
                        if result.is_ok() {
                            gpu.driver.flush();
                        }
                        gpu.driver.end_timer();
                    }
                    let mut stats = result?;
                    stats.device_ns = previous;
                    let readback = scene.readback;
                    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
                    let readback = readback || scene.inspect_capture_pending();
                    if readback {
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
                    stats.egl_time = gpu.driver.present_timed()?;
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
                    stats.gpu_open_time = opening;
                    stats.gpu_retries = attempt;
                    *output = Some(stats);
                    self.software = false;
                    return None;
                }
                Err(reason) => {
                    scene.redraw_all();
                    self.software = true;
                    if unsupported {
                        self.gpu = None;
                        return Some("Transformed subtree".into());
                    }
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

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Resource {
    #[cfg(any(windows, target_arch = "wasm32"))]
    Glyph(CacheKey, u32),
    #[cfg(windows)]
    Lcd(CacheKey, u32),
    Layer(Handle),
    Tile(Handle, i32, i32),
    EffectTile(i32, i32),
    Vector(u64),
    Boundary(u64, [u32; 6]),
    ScaledEdges(u64, u32, bool),
    Isolated(u64),
    Canvas(u64),
    Chevron(u32, u32),
    BorderCorner(u32, u32, [u8; 4], usize),
}
#[derive(Clone, Copy)]
struct Entry {
    used: u64,
    pos: [i32; 2],
    size: [i32; 2],
    offset: [i32; 2],
}

#[derive(Default)]
struct Atlas {
    budget: GpuBudget,
    mirrors: Mirrors,
    frame: u64,
    idle_frames: u8,
    programs: std::collections::VecDeque<(Resource, Arc<Vec<u8>>)>,
    side: i32,
    slots: HashMap<Resource, Entry>,
    x: i32,
    y: i32,
    row: i32,
}
impl Atlas {
    // Count actual submissions only. Keep active shelves intact and never
    // retire storage while the current batch can still reference it.
    fn retire_idle(&mut self) -> bool {
        if self.side <= 512 {
            return false;
        }
        self.idle_frames += 1;
        self.idle_frames > 120
    }
    fn lookup(&mut self, key: &Resource) -> Option<&Entry> {
        let entry = self.slots.get_mut(key)?;
        self.idle_frames = 0;
        entry.used = self.frame;
        Some(entry)
    }
    fn forget(&mut self, key: Resource) -> Option<Entry> {
        let entry = self.slots.remove(&key)?;
        if matches!(key, Resource::Canvas(_)) {
            self.programs.retain(|(k, _)| *k != key);
        }
        Some(entry)
    }
    // On pressure, replace only an exact fit from an earlier frame.
    // Current-frame entries may still be referenced by queued instances.
    fn evict(&mut self, size: [i32; 2]) -> Option<Entry> {
        let (&key, _) = self
            .slots
            .iter()
            .filter(|(_, e)| e.used != self.frame && e.size == size)
            .min_by_key(|(_, e)| e.used)?;
        self.forget(key)
    }
    fn program_key(&self, id: u64, bytes: &[u8]) -> Resource {
        let key = Resource::Canvas(id);
        if self.slots.contains_key(&key) {
            return key;
        }
        self.programs
            .iter()
            .rev()
            .find(|(_, v)| v.as_slice() == bytes)
            .map_or(key, |(k, _)| *k)
    }
    fn remember(&mut self, key: Resource, bytes: Arc<Vec<u8>>) {
        self.programs.push_back((key, bytes));
        while self.programs.len() > 8
            || self.programs.iter().map(|(_, v)| v.len()).sum::<usize>() > 4 * 1024 * 1024
        {
            self.programs.pop_front();
        }
    }

    fn place(&mut self, [w, h]: [i32; 2]) -> Option<[i32; 2]> {
        if w > self.side || h > self.side || w <= 0 || h <= 0 {
            return None;
        }
        if self.x + w > self.side {
            self.y += self.row;
            self.x = 0;
            self.row = 0
        }
        if self.y + h > self.side {
            return None;
        }
        let origin = [self.x, self.y];
        self.x += w;
        self.row = self.row.max(h);
        Some(origin)
    }
}
#[derive(Default)]
struct Mirrors {
    entries: std::collections::VecDeque<(Resource, Vec<u8>)>,
    bytes: usize,
}
impl Mirrors {
    fn take(&mut self, key: Resource) -> Option<Vec<u8>> {
        let i = self.entries.iter().position(|(k, _)| *k == key)?;
        let (_, data) = self.entries.remove(i)?;
        self.bytes -= data.len();
        Some(data)
    }
    fn put(&mut self, key: Resource, data: Vec<u8>, limit: usize) {
        if data.len() > limit {
            return;
        }
        self.take(key);
        while self.entries.len() >= 256 || self.bytes > limit - data.len() {
            self.bytes -= self.entries.pop_front().unwrap().1.len();
        }
        self.bytes += data.len();
        self.entries.push_back((key, data));
    }
}
#[cfg(any(windows, target_arch = "wasm32"))]
type FieldOp = (Option<super::text::PhysicalGlyph>, [i32; 4], Color);
struct Graphics {
    #[cfg(any(windows, target_arch = "wasm32"))]
    field_ops: Vec<FieldOp>,
    inset_key: Option<(Instance, Instance, f32, bool)>,
    multiscale: bool,
    effect_pixels: Vec<u32>,
    #[cfg(target_arch = "wasm32")]
    transparent: bool,
    live_bytes: usize,
    driver: Driver,
    atlas: Atlas,
}
fn edges(r: Rect) -> [f32; 4] {
    r.edges().map(|i| i as f32)
}
fn rgba(ink: Ink, accent: u32) -> [f32; 4] {
    let c = paint::solid(ink, accent);
    let a = paint::alpha(ink) as f32 / 255.;
    let ch = |s: u32| ((c >> s) & 255) as f32 * a / 255.;
    [ch(16), ch(8), ch(0), a]
}
fn quad(local: Rect, clip: Rect, kind: f32, opacity: f32) -> Instance {
    let mut q = [[0.; 4]; 9];
    q[0] = edges(clip);
    q[1] = edges(local);
    // Match software alpha quantization before the driver rounds UNORM ties.
    q[7] = [kind, (opacity * 255.).round() / 255., 0., 0.];
    q
}
// Each horizontal header (y0 == y1) bounds a contiguous run of edges.
// Horizontal geometry cannot affect winding and is omitted by the builder.
// The shader jumps over entire runs outside the sample footprint.
fn vector_records(edges: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let mut sorted = edges.to_vec();
    sorted.sort_unstable_by(|a, b| (a[1] + a[3]).total_cmp(&(b[1] + b[3])));
    let mut records = Vec::with_capacity(edges.len() + edges.len().div_ceil(16));
    for chunk in sorted.chunks(16) {
        if edges.len() > 16 {
            let (lo, hi) = chunk
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), e| {
                    (lo.min(e[1]).min(e[3]), hi.max(e[1]).max(e[3]))
                });
            records.push([lo, hi, chunk.len() as f32, hi]);
        }
        records.extend_from_slice(chunk);
    }
    records
}
impl Graphics {
    #[cfg(not(target_arch = "wasm32"))]
    fn open(window: Arc<Window>, adapter: Option<u64>) -> Result<Self, String> {
        Ok(Self {
            driver: Driver::open(window, adapter)?,
            atlas: Atlas::default(),
            live_bytes: 0,
            inset_key: None,
            multiscale: false,
            #[cfg(any(windows, target_arch = "wasm32"))]
            field_ops: Vec::new(),
            effect_pixels: Vec::new(),
        })
    }
    fn upload(
        &mut self,
        key: Resource,
        size: [i32; 2],
        offset: [i32; 2],
        data: &[u8],
        stats: &mut Stats,
    ) -> Result<Entry, Error> {
        let limit = self.atlas.budget.mirror_bytes;
        let layer = matches!(
            key,
            Resource::Layer(_) | Resource::Tile(..) | Resource::EffectTile(..)
        );
        if layer && data.len() <= limit {
            let mut mirror = self.atlas.mirrors.take(key).unwrap_or_default();
            if let Some(&e) = self.atlas.slots.get(&key)
                && e.size == size
                && e.offset == offset
                && mirror.len() == data.len()
            {
                let w = size[0] as usize;
                let mut n = 0;
                if let Some([l, t, r, b]) = primitives::images::delta(&mirror, data, w) {
                    n = (r - l) * (b - t) * 4;
                    let packed: Vec<u8>;
                    let bytes = if r - l == w {
                        &data[t * w * 4..b * w * 4]
                    } else {
                        packed = (t..b)
                            .flat_map(|y| data[(y * w + l) * 4..(y * w + r) * 4].iter().copied())
                            .collect();
                        &packed
                    };
                    if e.used == self.atlas.frame {
                        self.driver.flush()
                    }
                    self.driver
                        .upload(
                            [e.pos[0] + l as i32, e.pos[1] + t as i32],
                            [(r - l) as i32, (b - t) as i32],
                            bytes,
                        )
                        .map_err(|_| Error::Surface)?;
                    stats.gpu_uploads += 1;
                    stats.gpu_layer_bytes += n;
                    stats.gpu_upload_bytes += n;
                    stats.gpu_partial_uploads += usize::from(n < data.len());
                    mirror.copy_from_slice(data);
                }
                stats.gpu_saved_bytes += data.len() - n;
                self.atlas.mirrors.put(key, mirror, limit);
                return Ok(*self.atlas.lookup(&key).unwrap());
            }
        }
        let old = self.atlas.forget(key);
        let pos = if let Some(old) = old.filter(|entry| entry.size == size) {
            if old.used == self.atlas.frame {
                self.driver.flush();
            }
            stats.gpu_atlas_replacements += 1;
            old.pos
        } else if let Some(pos) = self.atlas.place(size) {
            pos
        } else if let Some(old) = self.atlas.evict(size) {
            stats.gpu_atlas_replacements += 1;
            old.pos
        } else {
            if self.atlas.side > 0 {
                stats.gpu_atlas_resets += 1;
            }
            // A rewind cannot overwrite bytes referenced by queued instances.
            let max = self.atlas.budget.atlas_side;
            if size[0].max(size[1]) > max {
                return Err(Error::Surface);
            }
            let mut side = (self.atlas.side * 2).clamp(512, max);
            while side < max && side < size[0].max(size[1]) {
                side *= 2
            }
            self.driver.reset_atlas(side);
            self.atlas = Atlas {
                frame: self.atlas.frame,
                budget: self.atlas.budget,
                mirrors: core::mem::take(&mut self.atlas.mirrors),
                side,
                ..Default::default()
            };
            self.atlas.place(size).ok_or(Error::Surface)?
        };
        self.driver
            .upload(pos, size, data)
            .map_err(|_| Error::Surface)?;
        let entry = Entry {
            used: self.atlas.frame,
            pos,
            size,
            offset,
        };
        self.atlas.idle_frames = 0;
        self.atlas.slots.insert(key, entry);
        stats.gpu_uploads += 1;
        stats.gpu_upload_bytes += data.len();
        if matches!(key, Resource::Isolated(_)) {
            stats.gpu_layer_bytes += data.len();
        }
        if matches!(
            key,
            Resource::Layer(_) | Resource::Tile(..) | Resource::EffectTile(..)
        ) {
            stats.gpu_layer_bytes += data.len();
            if data.len() <= limit {
                self.atlas.mirrors.put(key, data.to_vec(), limit);
            }
        }
        Ok(entry)
    }
    fn sprite(&mut self, e: Entry, x: i32, y: i32, clip: Rect, opacity: f32) {
        let l = x + e.offset[0];
        let t = y + e.offset[1];
        if let Some(bounds) = Rect::new(l, t, l + e.size[0], t + e.size[1])
            && let Some(region) = bounds.intersection(clip)
        {
            let mut q = quad(bounds, region, 1., opacity);
            q[8] = [e.pos[0] as f32, e.pos[1] as f32, 0., 0.];
            self.driver.add(q)
        }
    }
    #[cfg(any(windows, target_arch = "wasm32"))]
    fn glyph(
        &mut self,
        fonts: &mut paint::Fonts,
        key: CacheKey,
        ink: u32,
        stats: &mut Stats,
    ) -> Result<Option<Entry>, Error> {
        let id = Resource::Glyph(key, ink);
        if let Some(entry) = self.atlas.lookup(&id) {
            return Ok(Some(*entry));
        }
        let system = fonts.system.as_mut().unwrap();
        let Some(img) = fonts.cache.get_image(system, key) else {
            return Ok(None);
        };
        let p = img.placement;
        let (w, h) = (p.width as i32, p.height as i32);
        if w == 0 || h == 0 {
            return Ok(None);
        }
        if w > SIDE || h > SIDE {
            return Err(Error::Surface);
        }
        let mut data = std::vec![0u8;(w*h*4)as usize];
        let [r, g, b, a] = ink.to_be_bytes();
        fonts
            .cache
            .with_pixels(system, key, Color::rgba(r, g, b, a), None, |x, y, c| {
                let i = (((y + p.top) * w + x - p.left) * 4) as usize;
                let a = c.a();
                let premul = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
                data[i..i + 4].copy_from_slice(&[premul(c.r()), premul(c.g()), premul(c.b()), a]);
            });
        if fonts.cache.image_cache.len() > 1024 {
            fonts.cache = GlyphCache::new()
        }
        stats.rasterized += 1;
        self.upload(id, [w, h], [p.left, -p.top], &data, stats)
            .map(Some)
    }
    fn paths(
        &mut self,
        s: &Scene,
        n: &Node,
        v: &Vector,
        clip: Rect,
        opacity: f32,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let local = n.local.unwrap();
        let [x, y, _, _] = local.edges();
        for (shape, placement) in v.instances() {
            if shape.edges.is_empty() || paint::alpha(shape.ink) == 0 {
                continue;
            }
            let Some(region) = shape
                .screen_bounds(n, s.scale, placement)
                .and_then(|bounds| bounds.intersection(clip))
            else {
                continue;
            };
            let device = placement.post_scale(s.scale, s.scale);
            let boundary = shape.device_boundary(device);
            // Flatten in device units at each uniform magnification, before
            // tile translation. Panning can reuse the same atlas entry.
            let uniform =
                device.sx == device.sy && device.sx > 0. && device.kx == 0. && device.ky == 0.;
            let key = if boundary.is_some() {
                Resource::Boundary(
                    shape.id,
                    [
                        device.sx, device.kx, device.tx, device.ky, device.sy, device.ty,
                    ]
                    .map(f32::to_bits),
                )
            } else if uniform {
                Resource::ScaledEdges(
                    shape.id,
                    device.sx.to_bits(),
                    device.tx.fract() == 0. && device.ty.fract() == 0.,
                )
            } else {
                Resource::Vector(shape.id)
            };
            // One RGBA8 texel per IEEE-754 component. Reuse immutable
            // geometry across placements, themes and damage rectangles.
            let entry = if let Some(&e) = self.atlas.lookup(&key) {
                e
            } else {
                let strips = if matches!(key, Resource::ScaledEdges(_, _, true)) {
                    shape
                        .path
                        .clone()
                        .transform(Matrix::from_scale(device.sx, device.sy))
                        .and_then(|p| {
                            primitives::strips::rect_mesh(&p)
                                .or_else(|| primitives::strips::strips(&p, shape.rule))
                        })
                } else {
                    None
                };
                let strip_mesh = strips.is_some();
                let implicit = boundary.map(primitives::Boundary::records).or(strips);
                let scaled =
                    if !strip_mesh && device.sx != 1. && matches!(key, Resource::ScaledEdges(..)) {
                        shape
                            .path
                            .clone()
                            .transform(Matrix::from_scale(device.sx, device.sy))
                            .and_then(|path| vector::flattened(&path).ok())
                            .and_then(|mut edges| {
                                edges.retain(|e| e[1] != e[3]);
                                (!edges.is_empty() && edges.len() <= 4096).then_some(edges)
                            })
                    } else {
                        None
                    };
                let edges = scaled.as_deref().unwrap_or(&shape.edges);
                let count = if let Some(records) = &implicit {
                    records.len()
                } else {
                    edges.len()
                        + if edges.len() > 16 {
                            edges.len().div_ceil(16)
                        } else {
                            0
                        }
                };
                let width = count.min(128);
                let height = count.div_ceil(width);
                let bytes = if let Some(bytes) = self.atlas.mirrors.take(key) {
                    stats.gpu_geometry_hits += 1;
                    bytes
                } else {
                    let records = implicit.unwrap_or_else(|| vector_records(edges));
                    let mut bytes = Vec::with_capacity(width * height * 16);
                    for number in records.iter().flatten() {
                        bytes.extend_from_slice(&number.to_le_bytes());
                    }
                    bytes.resize(width * height * 16, 0);
                    bytes
                };
                let entry = self.upload(
                    key,
                    [(width * 4) as i32, height as i32],
                    [
                        count as i32,
                        if strip_mesh {
                            2
                        } else {
                            i32::from(scaled.is_some())
                        },
                    ],
                    &bytes,
                    stats,
                )?;
                if count > 16 {
                    self.atlas
                        .mirrors
                        .put(key, bytes, self.atlas.budget.mirror_bytes);
                }
                entry
            };
            #[cfg(not(target_arch = "wasm32"))]
            self.driver.enable_paths().map_err(|_| Error::Surface)?;
            let mut q = quad(local, region, 8., opacity);
            q[2] = rgba(shape.ink, s.accent);
            if boundary.is_some() || entry.offset[1] == 2 {
                q[2] = q[2].map(|v| (v * 255.).round() / 255.);
            }
            let m = n.inverse;
            q[3] = [m.sx, m.kx, m.tx - n.shift_phase() - x as f32, 0.];
            q[4] = [m.ky, m.sy, m.ty - y as f32, 0.];
            let Some(inv) = placement.invert() else {
                continue;
            };
            q[5] = [inv.sx, inv.kx, inv.tx, 0.];
            q[6] = [inv.ky, inv.sy, inv.ty, 0.];
            stats.gpu_paths += 1;
            if boundary.is_some() {
                q[3][3] = 1.;
                q[4][3] = f32::from(n.vector_fringe().is_some());
            }
            q[7][2] = s.scale;
            if uniform && entry.offset[1] == 2 && device.tx.fract() == 0. && device.ty.fract() == 0.
            {
                q[3][3] = 2.;
            }
            if uniform && (device.sx == 1. || entry.offset[1] != 0) {
                q[5] = [1., 0., -device.tx, 0.];
                q[6] = [0., 1., -device.ty, 0.];
                q[7][2] = 1.;
            }
            q[7][3] = if matches!(shape.rule, tiny_skia::FillRule::EvenOdd) {
                1.
            } else {
                0.
            };
            q[8] = [
                entry.pos[0] as f32,
                entry.pos[1] as f32,
                entry.size[0] as f32,
                entry.offset[0] as f32,
            ];
            self.driver.add(q);
        }

        Ok(())
    }
    fn visual(
        &mut self,
        s: &mut Scene,
        cmd: Draw,
        clip: Rect,
        opacity: f32,
        single: bool,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let n = &s.nodes[&cmd.node.1];
        let local = n.local.unwrap();
        let [x, y, _, _] = local.edges();
        let color = |i| {
            if single {
                paint::premultiplied(i, s.accent, opacity).map(|c| c as f32 / 255.)
            } else {
                rgba(i, s.accent)
            }
        };
        if n.transformed
            && let Visual::Panel(ink, radius) = n.visual
        {
            let m = n.inverse;
            let mut q = quad(local, clip, 9., n.opacity);
            q[1] = n.paint_edges();
            q[2] = rgba(ink, s.accent);
            q[3] = [m.sx, m.kx, m.tx, 0.];
            q[4] = [m.ky, m.sy, m.ty, 0.];
            q[5] = if n.decoration.radii == [0.; 4] {
                [radius * s.scale; 4]
            } else {
                n.decoration.radii.map(|v| v * s.scale)
            };
            if q[5] == [0.; 4]
                && (m.kx.abs() > 0.0001
                    || m.ky.abs() > 0.0001
                    || coverage::Quad::fractional_translation(m))
            {
                let footprint = [m.sx.hypot(m.kx).max(0.001), m.ky.hypot(m.sy).max(0.001)];
                if let Some(strip) = coverage::Quad::new(n.world, q[1], footprint) {
                    q[7][2] = 1.;
                    q[3..7].copy_from_slice(&strip.vertices());
                } else {
                    q[8] = [footprint[0], footprint[1], 0., 0.];
                }
            }
            self.driver.add(q);
            return Ok(());
        }
        let translated_text = n.transformed && matches!(n.visual, Visual::Text(..));
        let translation = [n.world.tx, n.world.ty];
        let mut panel = |ink: &Ink, radius: &f32| -> Result<(), Error> {
            let mut q = quad(local, clip, 0., if single { 1. } else { opacity });
            q[1] = n.paint_edges();
            if translated_text {
                for (i, v) in q[1].iter_mut().enumerate() {
                    *v += translation[i % 2];
                }
            }
            if let Some(GradientFill::Linear(g)) = n.gradient {
                q[2] = color(g.from);
                q[3] = color(g.to);
                q[4] = [g.start[0], g.start[1], g.end[0], g.end[1]];
            } else {
                q[2] = color(*ink);
                q[3] = q[2]
            }
            q[5] = if n.decoration.radii == [0.; 4] {
                [*radius * s.scale; 4]
            } else {
                n.decoration.radii.map(|v| v * s.scale)
            };
            if let Some(GradientFill::Background(g)) = n.gradient {
                let mut fill = q;
                fill[7][0] = 7.;
                [fill[2], fill[3], fill[6]] = g.colors(*ink, s.accent).map(|c| c.map(|v| v / 255.));
                fill[4] = [g.start[0], g.start[1], g.end[0], g.end[1]];
                fill[8] = [
                    g.stops[0].0,
                    g.stops[1].0,
                    g.stops[2].0,
                    f32::from(n.gradient_dither),
                ];
                self.driver.add(fill);
                if n.border_colors.is_none() && n.decoration.border.is_none() {
                    return Ok(());
                }
                q[2] = [0.; 4];
                q[3] = [0.; 4];
            }
            if let Some(colors) = n.border_colors {
                let widths = paint::widths(s.layout.layout(cmd.node.1).unwrap().border, s.scale);
                self.driver.add(q);
                if widths != [0.; 4] {
                    // A border-only pass reuses the gradient attributes for four inks.
                    [q[2], q[3], q[4], q[6]] = colors.map(color);
                    q[8] = widths;
                    q[7][2] = widths.into_iter().fold(0., f32::max);
                    q[7][3] = 1.;
                    self.driver.add(q);
                }
                return Ok(());
            }
            if let Some(edge) = n.decoration.border
                && (n.gradient.is_some() || edge != *ink || paint::alpha(edge) != 255)
            {
                q[6] = color(edge);
                let widths = paint::widths(s.layout.layout(cmd.node.1).unwrap().border, s.scale);
                q[7][2] = widths.into_iter().fold(0., f32::max);
                if widths != [q[7][2]; 4] {
                    q[8] = widths;
                }
            }
            // A mixed-radius stroke has a tessellated fringe. Cache only
            // its small corner masks, leaving straight runs on the GPU.
            if q[7][2] >= 1.
                && q[8] == [0.; 4]
                && q[5] != [q[5][0]; 4]
                && n.gradient.is_none()
                && paint::alpha(*ink) == 0
                && !single
                && q[1] == edges(local)
                && let Some(edge) = n.decoration.border
            {
                let radii = paint::normalize_corners(q[1], q[5]);
                let [l, t, r, b] = local.edges();
                let width = q[7][2];
                let rgba = paint::premultiplied(edge, s.accent, 1.);
                let mut remaining = vec![clip];
                for (i, radius) in radii.into_iter().enumerate() {
                    if radius <= width + 1. || radius > 128. || radius.fract() != 0. {
                        continue;
                    }
                    let d = radius as i32;
                    let x = if i == 0 || i == 3 { l } else { r - d };
                    let y = if i < 2 { t } else { b - d };
                    let Some(corner) =
                        Rect::new(x, y, x + d, y + d).and_then(|rect| rect.intersection(clip))
                    else {
                        continue;
                    };
                    let key = Resource::BorderCorner(radius.to_bits(), width.to_bits(), rgba, i);
                    let e = if let Some(e) = self.atlas.lookup(&key) {
                        *e
                    } else {
                        let ring = coverage::corner::Ring::new(q[1], radii, width);
                        let mut data = Vec::with_capacity((d * d * 4) as usize);
                        for row in y..y + d {
                            for col in x..x + d {
                                let a = ring
                                    .sample(col as f32 + 0.5, row as f32 + 0.5)
                                    .unwrap_or(0.);
                                data.extend_from_slice(&paint::mesh_source(rgba, a));
                            }
                        }
                        self.upload(key, [d, d], [0, 0], &data, stats)?
                    };
                    self.sprite(e, x, y, corner, opacity);
                    let mut next = Vec::new();
                    for part in remaining {
                        if let Some(cut) = part.intersection(corner) {
                            next.extend(outside(part, cut));
                        } else {
                            next.push(part);
                        }
                    }
                    remaining = next;
                }
                for part in remaining {
                    q[0] = edges(part);
                    self.driver.add(q);
                }
            } else {
                self.driver.add(q);
            }
            Ok(())
        };
        if n.text_border() && !n.native {
            panel(&n.text_background.unwrap_or(Ink::Rgba(0)), &0.)?;
        }
        match &n.visual {
            // A raster-only packet must blend in its transparent tile before
            // presentation. Blending each edge against the scene rounds twice.
            Visual::Vector(v)
                if !n.has_editor()
                    && !matches!(v.0.as_ref(), primitives::Geometry::Mixed(parts)
                    if parts.iter().all(|part| matches!(part, primitives::Segment::Layer(..)))) =>
            {
                if let primitives::Geometry::Canvas(program) = v.0.as_ref() {
                    let key = self.atlas.program_key(program.id, &program.bytes);
                    let e = if let Some(entry) = self.atlas.lookup(&key) {
                        *entry
                    } else {
                        let entry = self.upload(
                            key,
                            [
                                program.width as i32,
                                (program.bytes.len() / (program.width * 4)) as i32,
                            ],
                            [0; 2],
                            &program.bytes,
                            stats,
                        )?;
                        self.atlas.remember(key, program.bytes.clone());
                        stats.gpu_canvas_upload_bytes += program.bytes.len();
                        entry
                    };
                    let mut q = quad(local, clip, 9., opacity);
                    let m = n.inverse;
                    q[3] = [m.sx, m.kx, m.tx - n.shift_phase() - x as f32, 0.];
                    q[4] = [m.ky, m.sy, m.ty - y as f32, 0.];
                    q[8] = [
                        e.pos[0] as f32,
                        e.pos[1] as f32,
                        e.size[0] as f32,
                        program.count as f32,
                    ];
                    self.driver.canvas(q).map_err(|_| Error::Surface)?;
                    stats.gpu_paths += program.count;
                    stats.painted += 1;
                    return Ok(());
                }
                if let primitives::Geometry::Mixed(parts) = v.0.as_ref() {
                    use primitives::Segment;
                    for part in parts {
                        match part {
                            Segment::Layer(layer, dx, dy, a) => {
                                let key = Resource::Isolated(layer.id);
                                let p = &layer.pixels;
                                let entry = if let Some(e) = self.atlas.lookup(&key) {
                                    *e
                                } else {
                                    self.upload(
                                        key,
                                        [p.width() as i32, p.height() as i32],
                                        [0; 2],
                                        p.data(),
                                        stats,
                                    )?
                                };
                                self.sprite(entry, x + dx, y + dy, clip, opacity * a);
                            }
                            Segment::Paths(paths, a, _, _, scissor) => {
                                let clip = if let Some(area) = scissor {
                                    let [l, t, r, b] = area.edges();
                                    let Some(visible) = Rect::new(x + l, y + t, x + r, y + b)
                                        .and_then(|v| v.intersection(clip))
                                    else {
                                        continue;
                                    };
                                    visible
                                } else {
                                    clip
                                };
                                if *a == 1. {
                                    self.paths(s, n, paths, clip, opacity, stats)?;
                                    continue;
                                }
                                let Some(region) = paths
                                    .instances()
                                    .filter_map(|(shape, m)| {
                                        shape.screen_bounds(n, s.scale, m)?.intersection(clip)
                                    })
                                    .reduce(Rect::bounding_box)
                                else {
                                    continue;
                                };
                                let [l, t, r, b] = region.edges();
                                let bytes = (r - l) as usize * (b - t) as usize * 4;
                                if self.live_bytes + bytes > s.gpu_budget.isolation_bytes {
                                    return Err(Error::Surface);
                                }
                                self.driver
                                    .save(region.edges())
                                    .map_err(|_| Error::Surface)?;
                                stats.gpu_isolations += 1;
                                let result = self.paths(s, n, paths, region, opacity, stats);
                                let mut q = quad(region, region, 3., *a);
                                q[8] = [l as f32, t as f32, (b - t) as f32, 0.];
                                self.driver.restore(q);
                                result?;
                            }
                        }
                    }
                } else {
                    self.paths(s, n, v, clip, opacity, stats)?;
                }
                stats.painted += 1;
                return Ok(());
            }
            Visual::Empty if !n.native && !n.has_editor() => return Ok(()),
            Visual::Panel(ink, radius) if !n.native => panel(ink, radius)?,
            #[cfg(target_arch = "wasm32")]
            Visual::Text(_, _, _, ink)
                if !translated_text
                    && !n.has_editor()
                    && n.selected_text.is_none()
                    && n.text_shadows.is_none() =>
            {
                let [left, top, _] = n.text_insets.map(|v| (v * s.scale).round() as i32);
                let buffer = n.label_buffer(&mut s.fonts, s.scale, n.label_width(s.scale));
                for run in paint::aligned_runs(&buffer, s.scale) {
                    let origin = n.text_origin(run.line_i, s.scale, run.line_y);
                    for glyph in &run.glyphs {
                        let color = glyph.ink.as_ref().unwrap_or(ink);
                        let rgba =
                            (paint::solid(*color, s.accent) << 8) | u32::from(paint::alpha(*color));
                        let g = glyph.physical(origin);
                        if let Some(entry) = self.glyph(&mut s.fonts, g.cache_key, rgba, stats)? {
                            self.sprite(entry, x + left + g.x, y + top + g.y, clip, opacity)
                        }
                    }
                }
                return Ok(());
            }
            #[cfg(windows)]
            Visual::Text(_, _, _, ink)
                if !translated_text
                    && !n.has_editor()
                    && n.selected_text.is_none()
                    && n.text_shadows.is_none() =>
            {
                let [left, top, _] = n.text_insets.map(|v| (v * s.scale).round() as i32);
                let width = n.label_width(s.scale);
                let (x, y) = (x + left, y + top);
                let buffer = n.label_buffer(&mut s.fonts, s.scale, width);
                let offset = n.lcd_offset(s.scale);
                for run in paint::aligned_runs(&buffer, s.scale) {
                    let mut origin = n.text_origin(run.line_i, s.scale, run.baseline);
                    origin.0 += offset[0];
                    origin.1 = (origin.1 + offset[1]).round();
                    for rule in &run.underlines {
                        for ([l, t, r, b], a) in lcd::underline(
                            rule,
                            &run,
                            origin,
                            &mut s.fonts.lcd,
                            s.fonts.system.as_ref().unwrap(),
                        ) {
                            if let Some(bounds) = Rect::new(x + l, y + t, x + r, y + b)
                                && let Some(region) = bounds.intersection(clip)
                            {
                                let mut q = quad(bounds, region, 0., opacity);
                                q[2] = lcd::rule_color(rule.ink, s.accent, a)
                                    .map(|v| f32::from(v) / 255.);
                                q[3] = q[2];
                                self.driver.add(q);
                            }
                        }
                    }
                    for glyph in &run.glyphs {
                        let ink = glyph.ink.as_ref().unwrap_or(ink);
                        let c = (paint::solid(*ink, s.accent) << 8) | paint::alpha(*ink) as u32;
                        let g = glyph.physical(origin);
                        if paint::alpha(*ink) == 255
                            && let Some(glyph) = s
                                .fonts
                                .lcd
                                .glyph(s.fonts.system.as_ref().unwrap(), glyph.physical(origin))
                        {
                            let mask = &glyph.mask;
                            if mask.width == 0 || mask.height == 0 {
                                continue;
                            }
                            let id = Resource::Lcd(glyph.key, c);
                            let entry = if let Some(e) = self.atlas.lookup(&id) {
                                *e
                            } else {
                                let coverage = s.fonts.lcd.coverage(c >> 8);
                                let pixels: Vec<_> = mask
                                    .pixels
                                    .as_chunks::<3>()
                                    .0
                                    .iter()
                                    .flat_map(|p| {
                                        let [r, g, b] = coverage
                                            .rgb(p, f32::from_bits(glyph.key.font_size_bits));
                                        [r, g, b, 255]
                                    })
                                    .collect();
                                stats.rasterized += 1;
                                self.upload(
                                    id,
                                    [mask.width as i32, mask.height as i32],
                                    [0, 0],
                                    &pixels,
                                    stats,
                                )?
                            };
                            let (l, t) = (x + glyph.x, y + glyph.y);
                            if let Some(bounds) =
                                Rect::new(l, t, l + entry.size[0], t + entry.size[1])
                                && let Some(region) = bounds.intersection(clip)
                            {
                                let mut q = quad(bounds, region, 4., opacity);
                                q[2] = color(*ink);
                                q[8] = [entry.pos[0] as f32, entry.pos[1] as f32, 0., 0.];
                                self.driver.add(q);
                            }
                        } else if let Some(e) = self.glyph(&mut s.fonts, g.cache_key, c, stats)? {
                            self.sprite(e, x + g.x, y + g.y, clip, opacity)
                        }
                    }
                }
            }
            _ => {}
        }
        // The panel (if any) has already been submitted. Keep group and LCD
        // compositing on the retained path until those targets can blend safely.
        #[cfg(any(windows, target_arch = "wasm32"))]
        if !n.native
            && !n.transformed
            && opacity == 1.
            && matches!(n.visual, Visual::Panel(..) | Visual::Empty)
            && n.editor.as_ref().is_some_and(|e| {
                !e.subpixel
                    // Selection and preedit can overlap antialiased ink. Preserve
                    // the software layer's single quantization before compositing.
                    && e.selected().is_empty()
                    && !e.composing()
                    && !e.is_password()
                    && e.resize == ResizeMode::None
                    && e.font().0 * s.scale <= 128.
            })
        {
            let focused = s.focused() == Some(cmd.node);
            let border = s.layout.layout(cmd.node.1).unwrap().border;
            let mut ops = std::mem::take(&mut self.field_ops);
            s.fonts.field(
                s.nodes.get_mut(&cmd.node.1).unwrap(),
                s.scale,
                focused,
                s.accent,
                border,
                Some(&mut |glyph, bounds, c| ops.push((glyph, bounds, c))),
            );
            for (glyph, [l, t, r, b], c) in ops.drain(..) {
                let Some(area) =
                    Rect::new(x + l, y + t, x + r, y + b).and_then(|r| r.intersection(clip))
                else {
                    continue;
                };
                let channels = [c.r(), c.g(), c.b(), c.a()];
                if let Some(g) = glyph {
                    if let Some(entry) = self.glyph(
                        &mut s.fonts,
                        g.cache_key,
                        u32::from_be_bytes(channels),
                        stats,
                    )? {
                        self.sprite(entry, x + g.x, y + g.y, area, 1.);
                    }
                } else {
                    let mut q = quad(area, area, 0., 1.);
                    q[2] = rgba(Ink::Rgba(u32::from_be_bytes(channels)), s.accent);
                    q[3] = q[2];
                    self.driver.add(q);
                }
            }
            if ops.capacity() <= 16384 {
                self.field_ops = ops;
            }
            return Ok(());
        }
        if translated_text
            || n.native
            || n.has_editor()
            || n.text_shadows.is_some()
            || n.selected_text.is_some()
            || (!cfg!(windows) && matches!(n.visual, Visual::Text(..)))
            || !matches!(n.visual, Visual::Panel(..) | Visual::Text(..))
        {
            let key = Resource::Layer(cmd.node);
            let before = stats.rasterized;
            s.prepare_layer(cmd, local, translated_text, s.focused(), stats, false)?;
            let p = s.nodes[&cmd.node.1].layer.as_ref().unwrap();
            if p.width().max(p.height()) > self.atlas.budget.atlas_side as u32 {
                // Tile oversized layers without allocating a second full-size image.
                // Always compare visible tiles. A previously clipped tile can be stale.
                let w = p.width() as i32;
                let h = p.height() as i32;
                let mut packed = Vec::new();
                for top in (0..h).step_by(512) {
                    for left in (0..w).step_by(512) {
                        let tw = (w - left).min(512);
                        let th = (h - top).min(512);
                        let Some(area) = Rect::new(x + left, y + top, x + left + tw, y + top + th)
                            .and_then(|r| r.intersection(clip))
                        else {
                            continue;
                        };
                        packed.clear();
                        for row in top..top + th {
                            let start = (row as usize * w as usize + left as usize) * 4;
                            packed.extend_from_slice(&p.data()[start..start + tw as usize * 4]);
                        }
                        let tile = self.upload(
                            Resource::Tile(cmd.node, left, top),
                            [tw, th],
                            [0; 2],
                            &packed,
                            stats,
                        )?;
                        self.sprite(tile, x + left, y + top, area, opacity);
                    }
                }
                // A later shrink must not reuse an old single-slot representation.
                self.atlas.forget(key);
                stats.painted += 1;
                return Ok(());
            }
            let entry = if before == stats.rasterized
                && let Some(e) = self.atlas.lookup(&key)
            {
                *e
            } else {
                let pixmap = s.nodes[&cmd.node.1].layer.as_ref().unwrap();
                // Text layers may retain a padded row and column for fractional movement.
                self.upload(
                    key,
                    [pixmap.width() as i32, pixmap.height() as i32],
                    [0, 0],
                    pixmap.data(),
                    stats,
                )?
            };
            if translated_text {
                let mut q = quad(local, clip, 1., opacity);
                for (i, v) in q[1].iter_mut().enumerate() {
                    *v += translation[i % 2];
                }
                q[8] = [
                    entry.pos[0] as f32,
                    entry.pos[1] as f32,
                    entry.size[0] as f32,
                    entry.size[1] as f32,
                ];
                self.driver.add(q);
            } else {
                self.sprite(entry, x, y, clip, opacity)
            }
        }
        stats.painted += 1;
        Ok(())
    }
}
struct Group {
    effect: Option<(Handle, Rect)>,
    end: usize,
    restore: Option<Instance>,
    bars: Vec<Rect>,
    focus: Option<Instance>,
    outer: Option<Instance>,
    bytes: usize,
}
// The four disjoint strips preserve the parent gradient's local coordinates.
// Only the inner rectangle needs to flatten overlapping descendants.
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

impl RenderBackend for Graphics {
    fn submit(&mut self, frame: Frame<'_>, s: &mut Scene, stats: &mut Stats) -> Result<(), Error> {
        self.driver.scratch_limit(s.gpu_budget.isolation_bytes);
        self.multiscale = s.multiscale;
        if self.atlas.budget != s.gpu_budget || self.atlas.retire_idle() {
            self.atlas = Atlas {
                budget: s.gpu_budget,
                ..Default::default()
            };
            self.driver.reset_atlas(1);
        }
        self.atlas.frame = self.atlas.frame.wrapping_add(1);
        // Resolve destination-dependent effects in client space. Replay only the
        // affected rectangle, including later siblings, without reading GPU pixels.
        #[cfg(not(target_arch = "wasm32"))]
        let mut direct_effects = false;
        let patch = frame
            .commands
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                if !s.effect_tile(d.node) {
                    return false;
                }
                if s.direct_fx(d.node) {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        direct_effects = true;
                    }
                    return false;
                }
                true
            })
            .map(|(i, _)| s.paint_region(frame.commands, i))
            .reduce(|a, b| a.bounding_box(b));
        if patch.is_some() {
            #[cfg(target_arch = "wasm32")]
            if self.transparent {
                return Err(Error::Surface);
            }
            if frame.commands.iter().any(|d| s.texture_node(d.node)) {
                return Err(Error::Surface);
            }
        }
        // ANGLE can link while the first frame prepares and draws its backdrop.
        #[cfg(not(target_arch = "wasm32"))]
        if direct_effects {
            self.driver.queue_effects().map_err(|_| Error::Surface)?;
        }
        for &area in frame.regions {
            let root = &s.nodes[&s.root];
            let base = if let Visual::Panel(ink, 0.) = root.visual
                && paint::alpha(ink) == 255
                && root.border_colors.is_none()
                && root.gradient.is_none()
                && root.opacity == 1.
                && root.clip_radius == 0.
                && root.radial_mask.is_none()
                && root.decoration == Decoration::default()
                && !root.has_editor()
                && root
                    .draw
                    .is_some_and(|d| d.clip.intersection(area) == Some(area))
            {
                Some(rgba(ink, s.accent))
            } else {
                None
            };
            let background = [1.; 4];
            #[cfg(target_arch = "wasm32")]
            let background = if self.transparent {
                [0.; 4]
            } else {
                background
            };
            self.driver.clear(area.edges(), base.unwrap_or(background));
            let mut groups: Vec<Group> = Vec::new();
            let mut bytes = 0;
            let mut pending: Option<(Rect, paint::GroupMask, usize)> = None;
            for index in 0..=frame.commands.len() {
                while groups
                    .last()
                    .is_some_and(|g| index >= g.end || index == frame.commands.len())
                {
                    let group = groups.pop().unwrap();
                    for bar in group.bars {
                        let mut q = quad(bar, bar, 0., 1.);
                        q[2] = rgba(Ink::Accent, s.accent);
                        q[3] = q[2];
                        self.driver.add(q);
                    }
                    if let Some(q) = group.focus {
                        self.driver.add(q)
                    }
                    if let Some(q) = group.outer {
                        self.driver.add(q);
                    }
                    if let Some(q) = group.restore {
                        self.driver.restore(q)
                    }
                    if let Some((h, rect)) = group.effect {
                        self.end_fx(s, h, rect, stats)?;
                    }
                    bytes -= group.bytes;
                }
                let Some(&cmd) = frame.commands.get(index) else {
                    break;
                };
                if let Some((rect, mask, end)) = pending.take() {
                    if end == index + 1
                        && !s.effect_tile(cmd.node)
                        && !s.texture_node(cmd.node)
                        && let Some((ink, radii)) = s.clipped_fill(cmd.node)
                    {
                        if let Some(region) = cmd.clip.intersection(rect) {
                            let mut q = quad(s.nodes[&cmd.node.1].local.unwrap(), region, 6., 1.);
                            q[2] = rgba(ink, s.accent);
                            q[1] = s.nodes[&cmd.node.1].paint_edges();
                            q[3] = mask.edges;
                            q[4] = mask.radii;
                            q[5] = radii;
                            self.driver.add(q);
                        }
                        continue;
                    }
                    let [x, y, r, b] = rect.edges();
                    let size = (r - x) as usize * (b - y) as usize * 4;
                    stats.gpu_isolations += 1;
                    #[cfg(all(
                        feature = "inspector-live",
                        feature = "gles",
                        not(target_arch = "wasm32")
                    ))]
                    if let Some(l) = s.live.as_mut().filter(|l| l.active) {
                        l.depth.isolation(cmd.node, "mask", rect);
                    }
                    bytes += size;
                    if bytes > s.gpu_budget.isolation_bytes {
                        return Err(Error::Surface);
                    }
                    stats.composition_bytes = stats.composition_bytes.max(bytes);
                    self.driver.save(rect.edges()).map_err(|_| Error::Surface)?;
                    let mut q = quad(rect, rect, 3., 1.);
                    q[1] = mask.edges;
                    q[5] = mask.radii;
                    q[7][3] = 1.;
                    q[8] = [x as f32, y as f32, (b - y) as f32, 0.];
                    groups.push(Group {
                        effect: None,
                        end,
                        restore: Some(q),
                        bars: Vec::new(),
                        focus: None,
                        outer: None,
                        bytes: size,
                    });
                }
                let n = &s.nodes[&cmd.node.1];
                if n.clip_children
                    && n.end > index + 1
                    && let Some(rect) = cmd.clip.intersection(area)
                    && let Some(mask) = s.child_mask(cmd.node)
                {
                    pending = Some((rect, mask, n.end));
                }
                let local = n.local.unwrap();
                let region = s.paint_region(frame.commands, index);
                let Some(region) = region.intersection(area) else {
                    continue;
                };
                let mut strips = Vec::new();
                let clip = n
                    .vector_fringe()
                    .and_then(|r| r.intersection(n.shadow_clip?))
                    .map_or(cmd.clip, |r| r.bounding_box(cmd.clip))
                    .intersection(area)
                    .and_then(|clip| s.table_background_clip(cmd.node.1, clip, &mut strips));
                let [l, t, _, _] = local.edges();
                let bars: Vec<_> = s
                    .scrollbars(cmd.node)
                    .into_iter()
                    .flatten()
                    .filter_map(|bar| {
                        let [x, y, r, b] = bar.edges();
                        Rect::new(x + l, y + t, r + l, b + t)?.intersection(clip?)
                    })
                    .collect();
                let focus = clip
                    .filter(|_| {
                        n.inset_outline.is_some()
                            || (s.draws_focus_ring(cmd.node) && !s.native_focus(cmd.node))
                    })
                    .map(|c| {
                        let mut q = quad(local, c, 0., 1.);
                        let (width, ink, radii) = s.inset_outline(cmd.node).unwrap_or((
                            (2. * s.scale).round().max(1.),
                            Ink::Accent,
                            [0.; 4],
                        ));
                        q[5] = radii;
                        q[6] = rgba(ink, s.accent);
                        q[7][2] = width;
                        q
                    });
                let outer = s.outer_outline(cmd.node, area).map(|outline| {
                    let mut q = quad(local, outline.clip, 0., 1.);
                    q[1] = outline.edges;
                    q[5] = outline.radii;
                    q[6] = rgba(outline.ink, s.accent);
                    q[7][2] = outline.width;
                    q[8] = [outline.width; 4];
                    if n.outline_pattern != OutlinePattern::Solid && s.direct_fx(cmd.node) {
                        q[7][0] = 24.;
                        q[7][3] = f32::from(n.outline_pattern == OutlinePattern::Dotted);
                    }
                    q
                });
                let direct = s.direct_fx(cmd.node);
                let simple = !direct
                    && n.inset_shadows.is_empty()
                    && !s.texture_node(cmd.node)
                    && !n.native
                    && n.indicator.is_none()
                    && n.visible_axes == [false; 2]
                    && n.border_colors.is_none()
                    && n.clip_radius == 0.
                    && n.radial_mask.is_none()
                    && bars.is_empty()
                    && focus.is_none()
                    && outer.is_none()
                    && n.shadows().is_empty()
                    && n.decoration == Decoration::default()
                    && matches!(n.visual, Visual::Panel(_, 0.))
                    && !n.has_editor();

                let single = !direct
                    && !s.texture_node(cmd.node)
                    && n.indicator.is_none()
                    && n.opacity < 1.
                    && n.end == index + 1
                    && n.clip_radius == 0.
                    && n.radial_mask.is_none()
                    && bars.is_empty()
                    && focus.is_none()
                    && outer.is_none()
                    && paint::single_panel(n, s.layout.layout(cmd.node.1).unwrap().border);
                let mut leaf = single || (simple && n.end == index + 1);
                let mut region = region;
                let mut clip = clip;
                if simple
                    && !leaf
                    && n.opacity < 1.
                    && let Some(outer) = clip
                {
                    let overlap = frame.commands[index + 1..n.end.min(frame.commands.len())]
                        .iter()
                        .filter_map(|d| {
                            let node = &s.nodes[&d.node.1];
                            node.shadow_clip
                                .map_or(d.clip, |r| r.bounding_box(d.clip))
                                .intersection(outer)
                        })
                        .reduce(Rect::bounding_box);
                    if let Some(inner) = overlap {
                        if inner != outer {
                            let opacity = n.opacity;
                            for strip in outside(outer, inner) {
                                self.visual(s, cmd, strip, opacity, false, stats)?;
                            }
                            region = inner;
                            clip = Some(inner);
                        }
                    } else {
                        leaf = true
                    }
                }
                let n = &s.nodes[&cmd.node.1];
                let mut group = Group {
                    effect: None,
                    end: n.end,
                    bars,
                    focus,
                    outer,
                    restore: None,
                    bytes: 0,
                };
                if direct {
                    let [l, t, r, b] = region.edges();
                    let snapshot = (r - l) as usize * (b - t) as usize * 4;
                    group.bytes = snapshot * (1 + usize::from(n.opacity < 1.));
                    let peak = bytes + group.bytes + 2 * snapshot;
                    if peak > s.gpu_budget.isolation_bytes {
                        return Err(Error::Surface);
                    }
                    bytes += group.bytes;
                    stats.composition_bytes = stats.composition_bytes.max(peak);
                    stats.gpu_isolations += 1;
                    #[cfg(all(
                        feature = "inspector-live",
                        feature = "gles",
                        not(target_arch = "wasm32")
                    ))]
                    if let Some(l) = s.live.as_mut().filter(|l| l.active) {
                        l.depth.isolation(cmd.node, "effect", region);
                    }
                    self.begin_fx(s, cmd.node, region, stats)?;
                    group.effect = Some((cmd.node, region));
                } else if !n.transformed
                    && !leaf
                    && (n.opacity < 1. || n.clip_radius > 0. || n.radial_mask.is_some())
                {
                    let [x, y, r, b] = region.edges();
                    group.bytes = (r - x) as usize * (b - y) as usize * 4;
                    stats.gpu_isolations += 1;
                    #[cfg(all(
                        feature = "inspector-live",
                        feature = "gles",
                        not(target_arch = "wasm32")
                    ))]
                    if let Some(l) = s.live.as_mut().filter(|l| l.active) {
                        l.depth.isolation(cmd.node, "group", region);
                    }
                    bytes += group.bytes;
                    if bytes > s.gpu_budget.isolation_bytes {
                        return Err(Error::Surface);
                    }
                    stats.composition_bytes = stats.composition_bytes.max(bytes);
                    self.driver
                        .save(region.edges())
                        .map_err(|_| Error::Surface)?;
                    let mut q = quad(local, region, 3., n.opacity);
                    q[1] = n.paint_edges();
                    q[5] = [n.clip_radius * s.scale; 4];
                    q[7][3] = n.clip_radius;
                    q[8] = [x as f32, y as f32, (b - y) as f32, 0.];
                    if let Some(mask) = n.radial_mask {
                        let m = mask.resolve(n.paint_edges(), s.scale);
                        q[2] = [m.center[0], m.center[1], m.radii[0], m.radii[1]];
                        q[3] = [m.alpha[0], m.alpha[1], 0., 0.];
                        q[7][2] = 1.;
                    }
                    group.restore = Some(q);
                }
                if group.outer.is_some()
                    && group.restore.is_none()
                    && group.effect.is_none()
                    && group.focus.is_none()
                    && group.bars.is_empty()
                {
                    group.end = s.table_outline_end(
                        cmd.node.1,
                        groups.last().map_or(frame.commands.len(), |g| g.end),
                        frame.commands,
                        index,
                    );
                }
                if group.effect.is_some()
                    || group.restore.is_some()
                    || !group.bars.is_empty()
                    || group.focus.is_some()
                    || group.outer.is_some()
                {
                    groups.push(group)
                }
                if let Some(c) = n.shadow_clip.and_then(|r| r.intersection(area)) {
                    for sh in n.shadows().iter().rev() {
                        let mut q = quad(local, c, 2., 1.);
                        q[2] = rgba(sh.color, s.accent);
                        q[5] = n.decoration.radii.map(|v| v * s.scale);
                        q[8] = [sh.x, sh.y, sh.blur, sh.spread].map(|v| v * s.scale);
                        self.driver.add(q)
                    }
                }
                let opacity = if leaf { n.opacity } else { 1. };
                for strip in strips {
                    self.visual(s, cmd, strip, opacity, single, stats)?;
                }
                if let Some(clip) = clip
                    && (direct || base.is_none() || cmd.node.1 != s.root)
                {
                    self.live_bytes = bytes;
                    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
                    let before = stats.gpu_upload_bytes;
                    self.visual(s, cmd, clip, opacity, single, stats)?;
                    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
                    if stats.gpu_upload_bytes > before
                        && let Some(l) = s.live.as_mut().filter(|l| l.active)
                    {
                        l.depth.work(cmd.node, 0, stats.gpu_upload_bytes - before);
                    }
                    #[cfg(all(windows, feature = "texture-d3d11"))]
                    if let Some(t) = s.textures.get(&cmd.node)
                        && let Some(layout) = s.surface_layout(cmd.node)
                        && layout.visible
                    {
                        let n = &s.nodes[&cmd.node.1];
                        // Match the bitmap rasterizer: fit inside the snapped physical
                        // content box, without rounding the logical layout snapshot.
                        let [x, y, r, b] = edges(local);
                        let l = s.layout.layout(cmd.node.1).unwrap();
                        let [left, top, right, bottom] =
                            paint::widths(l.border + l.padding, 1.).map(|v| (v * s.scale).round());
                        let (cw, ch) = (r - x - left - right, b - y - top - bottom);
                        if cw <= 0. || ch <= 0. {
                            continue;
                        }
                        let [iw, ih] = layout.intrinsic;
                        let fit = n.fit.mapping(cw, ch, [iw, ih], s.scale, n.image_position);
                        let mut q =
                            quad(local, clip, 5., if n.transformed { n.opacity } else { 1. });
                        let m = n.inverse;
                        q[7][2] = if n.transformed { 1. } else { 0. };
                        q[2] = [m.sx, m.kx, m.tx, 0.];
                        q[3] = [m.ky, m.sy, m.ty, 0.];
                        q[4] = [fit.tx, fit.ty, fit.sx * iw, fit.sy * ih];
                        q[6] = [x + left, y + top, cw, ch];
                        if n.transformed {
                            q[5] = [n.clip_radius * s.scale; 4];
                        }
                        self.driver.draw_stream(t.id, q);
                    }
                    let layers = &s.nodes[&cmd.node.1].inset_shadows;
                    if direct && !layers.is_empty() {
                        self.inset_fx(s, cmd.node, region, stats)?;
                    } else if !layers.is_empty()
                        && let Some(mask) = s.padding_mask(cmd.node)
                        && mask.edges[0] < mask.edges[2]
                        && mask.edges[1] < mask.edges[3]
                    {
                        let mut shadow = quad(local, clip, 0., 1.);
                        shadow[1] = mask.edges;
                        shadow[5] = mask.radii;
                        for &Shadow {
                            spread, color: ink, ..
                        } in layers.iter().rev()
                        {
                            shadow[6] = rgba(ink, s.accent);
                            shadow[7][2] = spread * s.scale;
                            shadow[8] = [spread * s.scale; 4];
                            self.driver.add(shadow);
                        }
                    }
                    if let Some((ink, x, y, side)) = s.indicator_geometry(cmd.node) {
                        let rgb = paint::solid(ink, s.accent);
                        let alpha = paint::alpha(ink);
                        let key = Resource::Chevron(side, (rgb << 8) | alpha as u32);
                        let entry = if let Some(e) = self.atlas.lookup(&key) {
                            *e
                        } else {
                            let mask = forms::chevron(side, rgb, alpha).ok_or(Error::Surface)?;
                            self.upload(key, [side as i32; 2], [0; 2], mask.data(), stats)?
                        };
                        self.sprite(entry, x, y, clip, 1.);
                    }
                }
            }
            if let Some(rect) = patch.and_then(|v| v.intersection(area)) {
                let [l, t, r, b] = rect.edges();
                stats.gpu_effect_fallback_pixels += (r - l) as usize * (b - t) as usize;
                let stride = s.width as usize;
                let len = stride.checked_mul(b as usize).ok_or(Error::Surface)?;
                self.effect_pixels
                    .try_reserve(len.saturating_sub(self.effect_pixels.len()))
                    .map_err(|_| Error::Surface)?;
                self.effect_pixels.resize(len, 0);
                std::mem::swap(&mut self.effect_pixels, &mut s.pixels);
                let result = s.paint(
                    frame.commands,
                    rect,
                    stats,
                    &mut backend::Software::default(),
                );
                std::mem::swap(&mut self.effect_pixels, &mut s.pixels);
                result?;
                for y in (t..b).step_by(512) {
                    for x in (l..r).step_by(512) {
                        let (w, h) = ((r - x).min(512), (b - y).min(512));
                        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
                        for j in y..y + h {
                            let start = j as usize * stride + x as usize;
                            for c in &self.effect_pixels[start..start + w as usize] {
                                let [_, red, green, blue] = c.to_be_bytes();
                                bytes.extend([red, green, blue, 255]);
                            }
                        }
                        let entry =
                            self.upload(Resource::EffectTile(x, y), [w, h], [0; 2], &bytes, stats)?;
                        self.sprite(entry, x, y, rect, 1.);
                    }
                }
            }
        }
        stats.gpu_resident_bytes = self.atlas.mirrors.bytes
            + self
                .atlas
                .programs
                .iter()
                .map(|(_, p)| p.len())
                .sum::<usize>()
            + 4 * (self.atlas.side as usize).pow(2);
        stats.gpu_scratch_bytes = self.driver.scratch_bytes();
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    static EVENT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use super::*;
    #[test]
    #[ignore = "requires Windows ANGLE D3D11"]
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
            let stats = scene.render_angle().unwrap();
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
            scene.render_angle().unwrap();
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
        scene.prefer_angle(true);
        scene.set_angle_readback(true);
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
                            .set_inset_outline(b, (step == 17).then_some((2., Ink::Rgb(0xff00ff))))
                            .unwrap();
                    }
                    _ => {}
                }
            }
            cpu.render().unwrap();
            let mut frame = None;
            assert_eq!(host.draw(&mut gpu, &window, &mut frame), None);
            let stats = frame.unwrap();
            assert_eq!(stats.gpu_atlas_bytes, 4);
            if step < 4 {
                assert_eq!(stats.composition_bytes, 60 * 28 * 4);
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
                    [0, 8, 16].map(|shift| ((a >> shift) & 255u32).abs_diff((b >> shift) & 255u32))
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
            assert!(frame.unwrap().gpu_atlas_bytes > 4);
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
                    [0, 8, 16].map(|shift| ((a >> shift) & 255u32).abs_diff((b >> shift) & 255u32))
                })
                .max()
                .unwrap();
            eprintln!("Rounded border and text, opacity {alpha}, peak channel delta {peak}");
            assert!(peak <= 3);
        }
        let mut editor = Scene::new(840, 480, 1.).unwrap();
        editor.prefer_angle(true);
        editor.set_angle_readback(true);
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
    fn atlas_shelves_reserve_the_tallest_item_and_reject_overflow() {
        let mut atlas = Atlas {
            side: SIDE,
            ..Default::default()
        };
        assert_eq!(atlas.place([0, 1]), None);
        assert_eq!(atlas.place([SIDE + 1, 1]), None);
        assert_eq!(atlas.place([1, 10]), Some([0, 0]));
        assert_eq!(atlas.place([SIDE - 1, 2]), Some([1, 0]));
        assert_eq!(atlas.place([SIDE, SIDE - 10]), Some([0, 10]));
        assert_eq!(atlas.place([1, 1]), None);
    }

    #[test]
    fn translucent_color_is_premultiplied_and_accent_is_resolved() {
        assert_eq!(rgba(Ink::Accent, 0x00ff00), [0., 1., 0., 1.]);
        assert_eq!(
            rgba(Ink::Rgba(0xff000080), 0),
            [128. / 255., 0., 0., 128. / 255.]
        );
        assert_eq!(rgba(Ink::Rgba(0x12345600), 0), [0.; 4]);
    }

    #[test]
    #[ignore = "Requires an interactive Windows desktop and ANGLE DLLs beside the test executable"]
    #[allow(deprecated)]
    fn swap_failure_replays_then_falls_back() {
        let _event = EVENT.lock().unwrap();
        use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
        let events = EventLoop::builder().with_any_thread(true).build().unwrap();
        verify_partial_frames(&events);
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_inner_size(winit::dpi::PhysicalSize::new(180, 90)),
                )
                .unwrap(),
        );
        let mut s = Scene::new(180, 90, 1.).unwrap();
        s.prefer_angle(true);
        s.set_angle_readback(true);
        let adapter = std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|id| id.parse().unwrap());
        s.set_angle_adapter(adapter);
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
        assert!(replay.gpu_renderer.is_some());
        assert_eq!(replay.gpu_retries, 1);
        assert!(replay.program_memory_hits <= replay.program_hits);
        assert!(s.pixels().iter().all(|&v| v == 0xff0000));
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
        s.request_angle_reset();
        assert!(host.draw(&mut s, &window, &mut frame).is_none());
        assert!(frame.take().unwrap().gpu_renderer.is_some());
        assert!(s.pixels().iter().all(|&v| v == 0x0000ff));
        s.set_angle_retention(std::time::Duration::from_secs(100));
        let (expiry, _, lease) = host.retain_display(&s).unwrap();
        assert!(expiry <= std::time::Instant::now() + std::time::Duration::from_secs(30));
        drop(lease);
        let bridge = host.share_display(adapter).unwrap();
        assert!(
            host.share_display(Some(adapter.unwrap_or_default().wrapping_add(1)))
                .is_none()
        );
        s.prefer_angle(false);
        assert!(host.draw(&mut s, &window, &mut frame).is_none());
        s.prefer_angle(true);
        assert!(host.draw(&mut s, &window, &mut frame).is_none());
        let reopened = frame.take().unwrap();
        assert!(reopened.gpu_renderer.is_some());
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
        second_scene.prefer_angle(true);
        second_scene.set_angle_adapter(adapter);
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
            s.set_angle_adapter(Some(other.parse().unwrap()));
            assert_eq!(host.draw(&mut s, &window, &mut frame), None);
            let switched = frame.take().unwrap().gpu_renderer.unwrap();
            assert_ne!(switched, original);
            assert!(s.pixels().iter().all(|&v| v == 0x0000ff));
            s.set_angle_adapter(adapter);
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

        let label = s
            .append(
                s.root(),
                Style::default(),
                Visual::Text("Atlas".into(), 16., 400, Ink::Rgb(0xffffff)),
            )
            .unwrap();
        assert!(host.draw(&mut s, &window, &mut frame).is_none());
        let first = frame.take().unwrap();
        assert!(first.gpu_uploads > 0);
        assert_eq!(first.gpu_atlas_bytes, 512 * 512 * 4);
        s.set_opacity(label, 0.5).unwrap();
        assert!(host.draw(&mut s, &window, &mut frame).is_none());
        assert_eq!(frame.take().unwrap().gpu_uploads, 0);
    }
}

/// Retained WebGL2 instance stream for a single scene and browser context.
#[cfg(target_arch = "wasm32")]
pub struct WebGlRenderer(Graphics, Option<u64>);
#[cfg(target_arch = "wasm32")]
impl WebGlRenderer {
    /// Start with an empty atlas. Recreate after a context loss.
    pub fn new() -> Result<Self, Error> {
        Ok(Self(
            Graphics {
                transparent: false,
                driver: Driver::offscreen(None).map_err(|_| Error::Surface)?,
                atlas: Atlas::default(),
                live_bytes: 0,
                inset_key: None,
                multiscale: false,
                #[cfg(any(windows, target_arch = "wasm32"))]
                field_ops: Vec::new(),
                effect_pixels: Vec::new(),
            },
            None,
        ))
    }
    /// Clear uncovered regions of the offscreen RGBA target to transparent
    /// black. The default is opaque white. Changing this invalidates the target.
    pub fn set_transparent(&mut self, enabled: bool) {
        if self.0.transparent != enabled {
            self.0.transparent = enabled;
            self.1 = None;
        }
    }
    /// Call after the host has rebuilt its WebGL2 objects on context restoration.
    pub fn context_restored(&mut self) -> Result<(), Error> {
        let transparent = self.0.transparent;
        *self = Self::new()?;
        self.set_transparent(transparent);
        Ok(())
    }
    /// Invalidate the retained target before switching to software.
    pub fn detach(self, scene: &mut Scene) {
        scene.redraw_all();
    }
    /// Submit dirty regions without reading back the canvas.
    pub fn render(&mut self, s: &mut Scene) -> Result<Stats, Error> {
        if self.1 != Some(s.id) {
            self.0.atlas = Atlas::default();
            s.redraw_all();
            self.1 = Some(s.id);
        }
        self.0
            .driver
            .begin([s.width as i32, s.height as i32])
            .map_err(|_| Error::Surface)?;
        let result = s.render_to(|scene, parts, stats| {
            if scene.list.iter().any(|d| scene.unsupported_transform(d)) {
                return Err(Error::Surface);
            }
            scene.dispatch_frame(&mut self.0, parts, stats)
        });
        self.0.driver.flush();
        if result.is_err() {
            self.1 = None;
            s.redraw_all();
        }
        result.map(|mut stats| {
            stats.gpu_batches = self.0.driver.calls;
            stats.gpu_atlas_bytes = (self.0.atlas.side as usize).pow(2) * 4;
            stats
        })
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
/// Persistent offscreen GLES renderer. Frames keep GPU resources and pixels
/// between calls. Keep it on the creating thread and request readback only
/// when a CPU snapshot of the entire framebuffer is required.
#[cfg(not(target_arch = "wasm32"))]
pub struct AngleRenderer {
    gpu: Graphics,
    token: u64,
    scene: Option<u64>,
}
#[cfg(not(target_arch = "wasm32"))]
impl AngleRenderer {
    /// Create a retained offscreen context, optionally selecting a DXGI adapter.
    pub fn new(adapter: Option<u64>) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            gpu: Graphics {
                driver: Driver::offscreen(adapter)?,
                atlas: Atlas::default(),
                live_bytes: 0,
                inset_key: None,
                multiscale: false,
                #[cfg(any(windows, target_arch = "wasm32"))]
                field_ops: Vec::new(),
                effect_pixels: Vec::new(),
            },
            token: NEXT.fetch_add(1, Ordering::Relaxed),
            scene: None,
        })
    }
    /// Pin this Windows display across a planned gap between offscreen renderers.
    /// Drop the lease on the same thread after opening the replacement, or
    /// immediately on memory pressure or device loss. No GL objects are shared.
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
        self.gpu.inset_key = None;
        Ok(())
    }
    /// Prepare the Windows device and program cache before any ANGLE window.
    /// Poll the task, join when ready and call `attach()` on the event thread.
    /// Keep the lease until the first renderer opens with the same adapter.
    #[cfg(windows)]
    pub fn prepare_device(
        adapter: Option<u64>,
    ) -> std::thread::JoinHandle<Result<(super::PreparedDisplay, [usize; 2]), String>> {
        ruvis_gles::prepare_display(adapter)
    }
    /// Spawn before any ANGLE windows open. Poll is_finished before joining.
    /// The worker drops its own context before handing back the binary cache counts.
    pub fn prewarm(adapter: Option<u64>) -> std::thread::JoinHandle<Result<[usize; 2], String>> {
        std::thread::spawn(move || {
            let mut driver = Driver::offscreen(adapter)?;
            driver.begin([1, 1])?;
            driver.enable_effects()?;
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
    /// Render dirty regions without software fallback. When readback is false,
    /// Scene::pixels continues to hold the last CPU-visible image.
    pub fn render(&mut self, s: &mut Scene, readback: bool) -> Result<Stats, String> {
        let gpu = &mut self.gpu;
        if self.scene != Some(s.id) {
            gpu.atlas = Atlas::default();
            self.scene = Some(s.id);
            s.redraw_all()
        }
        gpu.driver.begin([s.width as i32, s.height as i32])?;
        #[cfg(all(feature = "texture-d3d11", windows))]
        s.sync_textures(&mut gpu.driver)?;
        if s.offscreen_frame == self.token {
            s.offscreen_frame = 0
        } else {
            gpu.atlas.slots.retain(|key, _| {
                !matches!(
                    key,
                    Resource::Layer(_) | Resource::Tile(..) | Resource::EffectTile(..)
                )
            });
            s.redraw_all()
        }
        let frame = s.render_to(|s, parts, stats| {
            if s.list.iter().any(|d| s.unsupported_transform(d)) {
                return Err(Error::Surface);
            }
            s.dispatch_frame(gpu, parts, stats)
        });
        s.offscreen_frame = self.token;
        let mut stats = frame.map_err(|e| {
            self.scene = None;
            s.redraw_all();
            format!("Offscreen rendering failed: {e:?}")
        })?;
        gpu.driver.flush();
        if readback {
            gpu.driver.read_rgb(&mut s.pixels)?;
            stats.gpu_readback_bytes = s.pixels.len() * 4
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
#[test]
fn atlas_eviction_preserves_live_entries_and_invalidates_program_aliases() {
    let mut a = Atlas {
        frame: 2,
        ..Default::default()
    };
    for id in 1..=2 {
        let k = Resource::Canvas(id);
        a.slots.insert(
            k,
            Entry {
                used: 1,
                pos: [id as i32, 0],
                size: [4, 1],
                offset: [0, 0],
            },
        );
        a.remember(k, Arc::new(std::vec![id as u8]));
    }
    a.lookup(&Resource::Canvas(1)).unwrap();
    assert!(a.evict([3, 1]).is_none());
    assert!(a.program_key(3, &[2]) == Resource::Canvas(2));
    assert_eq!(a.evict([4, 1]).unwrap().pos, [2, 0]);
    assert!(a.program_key(3, &[2]) == Resource::Canvas(3));
    assert!(a.evict([4, 1]).is_none());
    assert!(a.program_key(3, &[1]) == Resource::Canvas(1));
}

#[test]
fn idle_atlas_keeps_small_shelves_and_respects_recent_use() {
    let mut atlas = Atlas {
        side: 1024,
        ..Default::default()
    };
    let key = Resource::Canvas(9);
    atlas.slots.insert(
        key,
        Entry {
            used: 0,
            pos: [0; 2],
            size: [1; 2],
            offset: [0; 2],
        },
    );
    for _ in 0..120 {
        assert!(!atlas.retire_idle());
    }
    assert!(atlas.lookup(&key).is_some());
    for _ in 0..120 {
        assert!(!atlas.retire_idle());
    }
    assert!(atlas.retire_idle());
    atlas.side = 512;
    for _ in 0..300 {
        assert!(!atlas.retire_idle());
    }
}
