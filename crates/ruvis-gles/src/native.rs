//! Window-bound OpenGL ES 3 driver for the Ruvis desktop host.
//! EGL resources and all GLES calls stay on the creating thread.
#![cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[path = "egl.rs"]
mod egl;
#[cfg(windows)]
pub use egl::{DisplayLease, PreparedDisplay};
#[cfg(windows)]
/// Prepare an exclusive ANGLE display without transferring a GL context.
pub fn prepare_display(
    adapter: Option<u64>,
) -> std::thread::JoinHandle<Result<(PreparedDisplay, [usize; 2]), String>> {
    std::thread::spawn(move || egl::prepare_display(adapter, true))
}

/// Prepare the display on a private thread and notify a waiting event loop.
/// Failure (including a worker panic) allows the ordinary foreground open.
#[cfg(windows)]
pub fn prepare_window_display(
    adapter: Option<u64>,
    effects: bool,
    ready: impl FnOnce(Option<PreparedDisplay>) + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("ruvis-angle".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(|| egl::prepare_display(adapter, effects));
            ready(result.ok().and_then(Result::ok).map(|v| v.0));
        })
        .map(drop)
}
#[path = "mesh.rs"]
mod mesh;
#[path = "program_cache.rs"]
mod program_cache;
#[cfg(all(windows, feature = "texture-d3d11"))]
#[path = "texture.rs"]
pub mod texture;
use glow::{self as gl, HasContext, PixelUnpackData as Data};
use std::sync::Arc;
use winit::window::Window;

/// Side length of the RGBA8 shelf atlas in physical pixels.
pub const SIDE: i32 = 2048;
/// Attribute order matches quad.vert: clip, local bounds, two premultiplied
/// colors, gradient axis, radii, stroke, mode parameters and auxiliary data.
pub type Instance = [[f32; 4]; 9];
type Texture = gl::NativeTexture;
type Size = [i32; 2];

/// An event-thread renderer. Call begin before drawing each window, and
/// finish presenting that window before switching to another context.
pub struct Driver {
    timers: std::collections::VecDeque<gl::NativeQuery>,
    cache: program_cache::Cache,
    gl: gl::Context,
    egl: egl::Context,
    #[cfg(all(windows, feature = "texture-d3d11"))]
    streams: std::collections::HashMap<u64, texture::Stream>,
    pub renderer: String,
    program: gl::NativeProgram,
    paths_program: Option<gl::NativeProgram>,
    detail_program: Option<gl::NativeProgram>,
    effects_program: Option<gl::NativeProgram>,
    effects_size: Option<Size>,
    pending_effects: Option<(program_cache::Pending, StartupTrace)>,
    canvas_program: Option<gl::NativeProgram>,
    fill: gl::NativeProgram,
    mesh: gl::NativeProgram,
    filling: bool,
    atlas: Texture,
    atlas_side: i32,
    damage: Option<[i32; 4]>,
    canvas: Texture,
    fbo: gl::NativeFramebuffer,
    size: Size,
    pool: Vec<(Texture, Size)>,
    retained: Option<(Texture, Size)>,
    limit: i64,
    idle: u32,
    depth: usize,
    batch: Vec<Instance>,
    pub calls: usize,
    pending_read: Option<(gl::NativeBuffer, gl::Fence, Size, i32)>,
}

/// Drop CPU program binaries on memory pressure. Live GL objects are unaffected.
pub fn trim_program_cache() {
    program_cache::trim();
}
struct StartupTrace(Option<std::time::Instant>);
impl StartupTrace {
    fn start() -> Self {
        Self(
            std::env::var_os("RUVIS_ANGLE_TRACE")
                .is_some()
                .then(std::time::Instant::now),
        )
    }
    fn mark(&mut self, label: &str) {
        if let Some(time) = &mut self.0 {
            eprintln!("angle {label} {} us", time.elapsed().as_micros());
            *time = std::time::Instant::now();
        }
    }
}
fn quad_shader(effects: bool) -> &'static str {
    static SOURCES: [std::sync::OnceLock<String>; 2] = [const { std::sync::OnceLock::new() }; 2];
    SOURCES[effects as usize].get_or_init(|| build_quad_shader(effects))
}
fn build_quad_shader(effects: bool) -> String {
    let texture = if cfg!(all(windows, feature = "texture-d3d11")) {
        "#define RUVIS_TEXTURE\n"
    } else {
        ""
    };
    let mode = if effects {
        "#define RUVIS_EFFECTS\n"
    } else {
        ""
    };
    include_str!("quad.frag").replacen(
        "#version 300 es",
        &format!("#version 300 es\n{texture}{mode}"),
        1,
    )
}

fn storage(g: &gl::Context, tex: Texture, [w, h]: Size) {
    // SAFETY: current context owns this texture, no client pointer is supplied.
    unsafe {
        g.bind_texture(gl::TEXTURE_2D, Some(tex));
        for f in [gl::TEXTURE_MIN_FILTER, gl::TEXTURE_MAG_FILTER] {
            g.tex_parameter_i32(gl::TEXTURE_2D, f, gl::NEAREST as i32);
        }
        g.tex_image_2d(
            gl::TEXTURE_2D,
            0,
            gl::RGBA8 as i32,
            w,
            h,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            Data::Slice(None),
        );
    }
}
struct Programs {
    renderer: String,
    cache: program_cache::Cache,
    program: gl::NativeProgram,
    effects_program: Option<gl::NativeProgram>,
    mesh: gl::NativeProgram,
    fill: gl::NativeProgram,
}
impl Programs {
    fn load(
        g: &gl::Context,
        adapter: Option<u64>,
        effects: bool,
        trace: &mut StartupTrace,
    ) -> Result<Self, String> {
        // SAFETY: both callers own the current ES 3 context and discard it on failure.
        unsafe {
            let renderer = g.get_parameter_string(gl::RENDERER);
            if !renderer.contains("ANGLE") {
                return Err(format!("Expected ANGLE, received {renderer}"));
            }
            let identity = renderer.to_ascii_lowercase();
            // A dedicated debug build can require Mesa CPU Vulkan for CI.
            // Never accept this device in the regular hardware job.
            let lavapipe = cfg!(all(target_os = "linux", debug_assertions))
                && option_env!("RUVIS_PROBE_LAVAPIPE") == Some("1");
            if lavapipe {
                if !identity.contains("llvmpipe") && !identity.contains("lavapipe") {
                    return Err(format!("Expected CPU Vulkan, received {renderer}"));
                }
            } else if [
                "swiftshader",
                "llvmpipe",
                "lavapipe",
                "softpipe",
                "software rasterizer",
                "microsoft basic render",
                "warp rasterizer",
            ]
            .iter()
            .any(|name| identity.contains(name))
            {
                return Err(format!("Software adapter rejected: {renderer}"));
            }
            #[cfg(target_os = "linux")]
            if !renderer.contains("Vulkan") {
                return Err(format!("Expected ANGLE Vulkan, received {renderer}"));
            }
            #[cfg(target_os = "macos")]
            if !renderer.contains("Metal") {
                return Err(format!("Expected ANGLE Metal, received {renderer}"));
            }
            #[cfg(windows)]
            if !renderer.contains("Direct3D11") || renderer.contains("Microsoft Basic Render") {
                return Err(format!("Expected hardware D3D11, received {renderer}"));
            }
            let mut cache = program_cache::Cache::new(g, &renderer, adapter);
            // Do not serialize independent links on the first status query.
            // ANGLE schedules backend work if parallel compilation is available.
            let quad = cache.begin(g, include_str!("quad.vert"), quad_shader(false))?;
            let fx = effects
                .then(|| cache.begin(g, include_str!("quad.vert"), quad_shader(true)))
                .transpose()?;
            let mesh = cache.begin(g, include_str!("mesh.vert"), include_str!("mesh.frag"))?;
            let fill = cache.begin(g, include_str!("fill.vert"), include_str!("fill.frag"))?;
            trace.mark("submit-links");
            let program = cache.finish(g, quad)?;
            trace.mark("quad");
            let effects_program = fx.map(|pending| cache.finish(g, pending)).transpose()?;
            if effects {
                trace.mark("effects");
            }
            let mesh = cache.finish(g, mesh)?;
            trace.mark("mesh");
            let fill = cache.finish(g, fill)?;
            trace.mark("fill");
            Ok(Self {
                renderer,
                cache,
                program,
                effects_program,
                mesh,
                fill,
            })
        }
    }
}
impl Driver {
    /// Retain the display on this thread without keeping the window or context.
    #[cfg(windows)]
    pub fn display_lease(&self) -> DisplayLease {
        self.egl.lease()
    }
    pub fn open(window: Arc<Window>, adapter: Option<u64>) -> Result<Self, String> {
        Self::create(Some(window), adapter, false)
    }
    /// Create a surfaceless ANGLE context with a retained offscreen framebuffer.
    pub fn offscreen(adapter: Option<u64>) -> Result<Self, String> {
        Self::create(None, adapter, false)
    }
    fn create(
        window: Option<Arc<Window>>,
        adapter: Option<u64>,
        effects: bool,
    ) -> Result<Self, String> {
        let mut trace = StartupTrace::start();
        let (egl, g) = egl::Context::open(window, adapter)?;
        trace.mark("context");
        // SAFETY: the new ES 3 context is current. Context destruction releases
        // all its GL objects, including partially initialized shader resources.
        unsafe {
            let Programs {
                renderer,
                cache,
                program,
                effects_program,
                mesh,
                fill,
            } = Programs::load(&g, adapter, effects, &mut trace)?;
            g.use_program(Some(program));
            let vao = g.create_vertex_array()?;
            g.bind_vertex_array(Some(vao));
            let buf = g.create_buffer()?;
            g.bind_buffer(gl::ARRAY_BUFFER, Some(buf));
            for i in 0..9 {
                g.enable_vertex_attrib_array(i);
                g.vertex_attrib_pointer_f32(
                    i,
                    4,
                    gl::FLOAT,
                    false,
                    size_of::<Instance>() as i32,
                    (i * 16) as i32,
                );
                g.vertex_attrib_divisor(i, 1);
            }
            let atlas = g.create_texture()?;
            storage(&g, atlas, [1, 1]);
            let canvas = g.create_texture()?;
            let fbo = g.create_framebuffer()?;
            g.enable(gl::BLEND);
            g.blend_func(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
            g.disable(gl::DITHER);
            Ok(Self {
                timers: Default::default(),
                egl,
                gl: g,
                cache,
                #[cfg(all(windows, feature = "texture-d3d11"))]
                streams: Default::default(),
                renderer,
                program,
                paths_program: None,
                detail_program: None,
                effects_program,
                effects_size: None,
                pending_effects: None,
                canvas_program: None,
                fill,
                mesh,
                filling: false,
                atlas,
                atlas_side: 1,
                damage: None,
                canvas,
                fbo,
                size: [0; 2],
                pool: vec![],
                retained: None,
                limit: 32_000_000,
                idle: 0,
                depth: 0,
                batch: Vec::new(),
                calls: 0,
                pending_read: None,
            })
        }
    }
    pub fn begin(&mut self, size: Size) -> Result<(), String> {
        if size.iter().any(|&v| v <= 0) {
            return Err("Invalid canvas".into());
        }
        self.egl.bind(size)?;
        self.calls = 0;
        self.depth = 0;
        self.batch.clear();
        let g = &self.gl;
        // SAFETY: bind made this driver's context current.
        unsafe {
            self.damage = None;
            g.bind_framebuffer(gl::FRAMEBUFFER, (!self.egl.partial).then_some(self.fbo));
            if self.size != size && !self.egl.partial {
                storage(g, self.canvas, size);
                g.framebuffer_texture_2d(
                    gl::FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_2D,
                    Some(self.canvas),
                    0,
                );
                if g.check_framebuffer_status(gl::FRAMEBUFFER) != gl::FRAMEBUFFER_COMPLETE {
                    return Err("Incomplete canvas".into());
                }
            }
            if self.size != size {
                self.size = size;
                g.viewport(0, 0, size[0], size[1]);
                for program in [self.mesh, self.fill, self.program] {
                    g.use_program(Some(program));
                    g.uniform_2_f32(
                        g.get_uniform_location(program, "viewport").as_ref(),
                        size[0] as f32,
                        if self.egl.partial {
                            size[1] as f32
                        } else {
                            -(size[1] as f32)
                        },
                    );
                }
                self.filling = false;
            }
        }
        Ok(())
    }
    pub fn clear(&mut self, [l, t, r, b]: [i32; 4], color: [f32; 4]) {
        self.mark_damage([l, t, r, b]);
        self.flush();
        unsafe {
            self.gl.enable(gl::SCISSOR_TEST);
            self.gl.scissor(
                l,
                if self.egl.partial {
                    self.size[1] - b
                } else {
                    t
                },
                r - l,
                b - t,
            );
            self.gl.clear_color(color[0], color[1], color[2], color[3]);
            self.gl.clear(gl::COLOR_BUFFER_BIT);
            self.gl.disable(gl::SCISSOR_TEST);
        }
    }
    fn mark_damage(&mut self, [l, t, r, b]: [i32; 4]) {
        self.damage = Some(match self.damage {
            Some([x, y, r0, b0]) => [x.min(l), y.min(t), r0.max(r), b0.max(b)],
            None => [l, t, r, b],
        });
    }
    pub fn add(&mut self, q: Instance) {
        if q[7][0] == 0. && q[7][3] > 0. && mesh::eligible(&q) {
            self.flush();
            mesh::draw(self, q);
            return;
        }
        // Large rectangular fills use a separate pipeline. Small instances
        // stay together to avoid a shader change for each UI primitive.
        let [l, t, r, b] = q[0];
        let fill =
            q[7][0] == 0. && q[7][2] == 0. && q[5] == [0.; 4] && (r - l) * (b - t) >= 131_072.;
        if self.filling != fill {
            self.flush();
            self.filling = fill;
            unsafe {
                self.gl
                    .use_program(Some(if fill { self.fill } else { self.program }));
            }
        }
        if self.batch.first().is_some_and(|first| {
            matches!(q[7][0], 24. | 26.) != matches!(first[7][0], 24. | 26.)
                || (q[7][0] >= 10.) != (first[7][0] >= 10.)
                || (q[7][0] == 8.) != (first[7][0] == 8.)
        }) {
            self.flush();
        }
        if q[7][0] == 14. || self.batch.first().is_some_and(|q| q[7][0] == 14.) {
            self.flush();
        }
        // LCD masks use one constant source color per batch.
        if self.batch.first().is_some_and(|first| {
            (first[7][0] == 4. || q[7][0] == 4.) && (first[7][0] != q[7][0] || first[2] != q[2])
        }) {
            self.flush();
        }
        self.batch.push(q);
        if self.batch.len() == 4096 {
            self.flush()
        }
    }
    /// Successful binary restores from process memory in this context.
    pub fn memory_hits(&self) -> usize {
        self.cache.memory_hits
    }
    /// Whether this context acquired an already initialized display.
    pub fn reused_display(&self) -> bool {
        self.egl.reused
    }
    /// Binary hits and source links in this context.
    pub fn program_counts(&self) -> [usize; 2] {
        [self.cache.hits, self.cache.links]
    }
    /// Prepare path coverage only for scenes with analytic vector commands.
    pub fn enable_paths(&mut self) -> Result<(), String> {
        if self.paths_program.is_none() {
            let frag = include_str!("quad.frag").replacen(
                "#version 300 es",
                "#version 300 es\n#define RUVIS_PATHS",
                1,
            );
            self.paths_program = Some(self.cache.link(
                &self.gl,
                include_str!("quad.vert"),
                &frag,
            )?);
        }
        Ok(())
    }
    /// Lazily link patterned outlines and fractional shadow sampling.
    pub fn enable_detail_effects(&mut self) -> Result<(), String> {
        if self.detail_program.is_none() {
            let frag = include_str!("quad.frag").replacen(
                "#version 300 es",
                "#version 300 es\n#define RUVIS_DETAIL",
                1,
            );
            self.detail_program = Some(self.cache.link(
                &self.gl,
                include_str!("quad.vert"),
                &frag,
            )?);
        }
        Ok(())
    }
    /// Submit the effect link on the current context before independent draws.
    /// A pending GL program belongs to this context until consumed or destroyed.
    pub fn queue_effects(&mut self) -> Result<(), String> {
        if self.effects_program.is_none() && self.pending_effects.is_none() {
            let trace = StartupTrace::start();
            let pending =
                self.cache
                    .begin(&self.gl, include_str!("quad.vert"), quad_shader(true))?;
            self.pending_effects = Some((pending, trace));
        }
        Ok(())
    }
    /// Validate and install the separate pipeline before the first effect draw.
    pub fn enable_effects(&mut self) -> Result<(), String> {
        self.queue_effects()?;
        if let Some((pending, mut trace)) = self.pending_effects.take() {
            // Submit any ordinary backdrop batch before waiting for this
            // link. This only issues draws, it does not synchronize the GPU.
            self.flush();
            self.effects_program = Some(self.cache.finish(&self.gl, pending)?);
            trace.mark("effects");
        }
        Ok(())
    }
    /// Synchronize for diagnostics only.
    pub fn finish(&mut self) -> Result<(), String> {
        self.egl.bind(self.size)?;
        self.flush();
        // SAFETY: bind made the driver's own context current.
        unsafe { self.gl.finish() };
        Ok(())
    }
    pub fn flush(&mut self) {
        self.flush_with(self.atlas)
    }
    fn flush_with(&mut self, tex: Texture) {
        self.draw_batch(tex, false);
    }
    fn draw_batch(&mut self, tex: Texture, replace: bool) {
        if self.batch.is_empty() {
            return;
        }
        // SAFETY: arrays of f32 contain no padding. GL copies the bounded
        // instance slice before it is cleared and all attributes have divisor 1.
        unsafe {
            let g = &self.gl;
            let bytes = std::slice::from_raw_parts(
                self.batch.as_ptr().cast::<u8>(),
                std::mem::size_of_val(self.batch.as_slice()),
            );
            g.bind_texture(gl::TEXTURE_2D, Some(tex));
            g.buffer_data_u8_slice(gl::ARRAY_BUFFER, bytes, gl::STREAM_DRAW);
            let lcd = self.batch[0][7][0] == 4.;
            let operation = self.batch[0][7][0];
            if operation >= 10. || operation == 8. {
                let p = if operation == 8. {
                    self.paths_program
                } else if matches!(operation, 24. | 26.) {
                    self.detail_program
                } else {
                    self.effects_program
                }
                .expect("pipeline must be prepared before submission");
                g.use_program(Some(p));
                let [w, h] = self.size;
                let viewport = [w, if self.egl.partial { h } else { -h }];
                // Uniform state survives program switches within a context.
                if Some(p) != self.effects_program || self.effects_size != Some(viewport) {
                    g.uniform_2_f32(
                        g.get_uniform_location(p, "viewport").as_ref(),
                        w as f32,
                        viewport[1] as f32,
                    );
                    if Some(p) == self.effects_program {
                        self.effects_size = Some(viewport);
                    }
                }
            }
            if operation == 20. {
                g.blend_color(0., 0., 0., self.batch[0][7][1]);
                g.blend_func(gl::ONE_MINUS_CONSTANT_ALPHA, gl::CONSTANT_ALPHA);
            }
            if replace || operation == 19. {
                g.blend_func(gl::ONE, gl::ZERO);
            }
            if operation == 25. {
                g.blend_func(gl::ONE, gl::ONE_MINUS_SRC_COLOR);
            }
            if operation == 10. {
                g.blend_func(gl::ONE_MINUS_DST_ALPHA, gl::ONE);
            }
            if operation == 14. {
                match self.batch[0][6][2] as u8 {
                    1 => g.blend_func(gl::ONE, gl::ONE_MINUS_SRC_ALPHA),
                    2 => g.blend_func(gl::ONE_MINUS_DST_ALPHA, gl::ZERO),
                    3 => g.blend_func(gl::ONE_MINUS_DST_ALPHA, gl::ONE_MINUS_SRC_ALPHA),
                    _ => g.blend_func(gl::ZERO, gl::SRC_ALPHA),
                }
            }
            if operation == 23. {
                g.blend_func(gl::DST_ALPHA, gl::ZERO);
            }
            if lcd {
                let [r, gc, b, _] = self.batch[0][2];
                g.blend_color(r, gc, b, 1.);
                g.blend_func(gl::CONSTANT_COLOR, gl::ONE_MINUS_SRC_COLOR);
            }
            g.draw_arrays_instanced(gl::TRIANGLE_STRIP, 0, 4, self.batch.len() as i32);
            if operation >= 10. || operation == 8. {
                g.use_program(Some(self.program));
            }
            if lcd
                || replace
                || operation == 25.
                || operation == 23.
                || operation == 20.
                || operation == 19.
                || operation == 10.
                || operation == 14.
            {
                g.blend_func(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
            }
        }
        self.batch.clear();
        self.calls += 1;
    }
    /// Reallocate only after flushing all users of the previous atlas.
    pub fn reset_atlas(&mut self, side: i32) {
        assert!((1..=SIDE).contains(&side));
        self.flush();
        if self.atlas_side != side {
            storage(&self.gl, self.atlas, [side, side]);
            self.atlas_side = side;
        }
    }
    pub fn atlas_bytes(&self) -> usize {
        (self.atlas_side * self.atlas_side * 4) as usize
    }
    pub fn partial(&self) -> bool {
        self.egl.partial
    }
    pub fn upload(&mut self, [x, y]: Size, [w, h]: Size, rgba: &[u8]) -> Result<(), String> {
        if !(1..=SIDE).contains(&w)
            || !(1..=SIDE).contains(&h)
            || !(0..=self.atlas_side - w).contains(&x)
            || !(0..=self.atlas_side - h).contains(&y)
            || rgba.len() != (w * h * 4) as usize
        {
            return Err("Invalid atlas upload".into());
        }
        // SAFETY: tightly packed RGBA8, checked dimensions and slice length.
        unsafe {
            self.gl.bind_texture(gl::TEXTURE_2D, Some(self.atlas));
            self.gl.tex_sub_image_2d(
                gl::TEXTURE_2D,
                0,
                x,
                y,
                w,
                h,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                Data::Slice(Some(rgba)),
            );
        }
        Ok(())
    }
    /// Reclaim scratch when the host is idle or under memory pressure.
    pub fn trim_effects(&mut self) -> Result<(), String> {
        if self.depth != 0 {
            return Err("Active effect stack".into());
        }
        self.egl.bind(self.size)?;
        self.scratch_limit(0);
        Ok(())
    }
    /// Actual allocated RGBA scratch and retained intermediate bytes.
    pub fn scratch_bytes(&self) -> usize {
        self.pool
            .iter()
            .chain(self.retained.iter())
            .map(|(_, s)| s[0] as usize * s[1] as usize * 4)
            .sum()
    }
    fn discard_retained(&mut self) {
        if let Some((t, _)) = self.retained.take() {
            // SAFETY: driver owns the current context and the idle snapshot.
            unsafe { self.gl.delete_texture(t) }
        }
    }
    /// Called at frame start before any snapshots are live.
    pub fn scratch_limit(&mut self, bytes: usize) {
        self.limit = (bytes / 4).min(32_000_000) as i64;
        self.idle = self.idle.saturating_add(1);
        if self.idle >= 120 || self.scratch_bytes() > bytes {
            self.discard_retained();
            // SAFETY: begin discarded all previous stack references.
            for (tex, _) in self.pool.drain(self.depth..) {
                unsafe { self.gl.delete_texture(tex) }
            }
            self.idle = 0;
        }
    }
    /// Retain an independent intermediate in place of the last cached one.
    pub fn remember_box(&mut self, b: [i32; 4]) -> Result<(), String> {
        self.discard_retained();
        self.save(b)?;
        self.depth -= 1;
        self.retained = Some(self.pool.swap_remove(self.depth));
        Ok(())
    }
    pub fn reuse_box(&mut self, q: Instance) -> bool {
        let Some((texture, _)) = self.retained else {
            return false;
        };
        self.flush();
        self.add(q);
        self.flush_with(texture);
        true
    }
    pub fn save(&mut self, [l, t, r, b]: [i32; 4]) -> Result<(), String> {
        if l < 0 || t < 0 || l >= r || t >= b || r > self.size[0] || b > self.size[1] {
            return Err("Invalid backdrop bounds".into());
        }
        self.flush();
        self.idle = 0;
        let size = [r - l, b - t];
        if self.retained.is_some()
            && self.scratch_bytes() as i64 / 4 + i64::from(size[0]) * i64::from(size[1])
                > self.limit
        {
            self.discard_retained();
        }
        let retained = self
            .retained
            .map_or(0, |(_, s)| i64::from(s[0]) * i64::from(s[1]));
        let g = &self.gl;
        // SAFETY: copy between the current canvas and a distinct scratch texture.
        unsafe {
            // Snapshots at different nesting depths can peak in different
            // frames. Reclaim idle storage before growing the stack.
            let pixels = |[w, h]: Size| i64::from(w) * i64::from(h);
            let total: i64 = self.pool.iter().map(|(_, cap)| pixels(*cap)).sum();
            let old = self.pool.get(self.depth).map_or(0, |(_, cap)| pixels(*cap));
            if total - old + pixels(size) + retained > self.limit {
                for (texture, _) in self.pool.drain(self.depth..) {
                    g.delete_texture(texture);
                }
                let live: i64 = self.pool.iter().map(|(_, cap)| pixels(*cap)).sum();
                if live + pixels(size) + retained > self.limit {
                    return Err("Backdrop budget exceeded".into());
                }
            }
            if self.depth == self.pool.len() {
                self.pool.push((g.create_texture()?, [0, 0]))
            }
            let (tex, cap) = &mut self.pool[self.depth];
            if cap[0] < size[0] || cap[1] < size[1] {
                storage(g, *tex, size);
                *cap = size;
            }
            g.bind_texture(gl::TEXTURE_2D, Some(*tex));
            g.copy_tex_sub_image_2d(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                l,
                if self.egl.partial {
                    self.size[1] - b
                } else {
                    t
                },
                size[0],
                size[1],
            );
            self.depth += 1;
        }
        Ok(())
    }
    /// Replace the complete saved rectangle with a non-discarding filter.
    /// This avoids clearing the destination before writing every pixel.
    pub fn restore_filter(&mut self, bounds: [i32; 4], q: Instance) {
        debug_assert_eq!(q[0], bounds.map(|x| x as f32));
        debug_assert!(matches!(q[7][0], 11. | 12. | 13. | 17. | 26.));
        self.flush();
        self.mark_damage(bounds);
        self.depth -= 1;
        self.add(q);
        self.draw_batch(self.pool[self.depth].0, true);
    }
    pub fn restore(&mut self, q: Instance) {
        self.flush();
        self.depth -= 1;
        self.add(q);
        self.flush_with(self.pool[self.depth].0);
    }
    /// Queue a read from the offscreen framebuffer. Keep at most one PBO live.
    pub fn request_pixels(&mut self) -> Result<usize, String> {
        let [w, h] = self.size;
        if self.egl.partial || w <= 0 || h <= 0 || self.pending_read.is_some() {
            return Err("Offscreen read unavailable or busy".into());
        }
        let bytes = w
            .checked_mul(h)
            .and_then(|n| n.checked_mul(4))
            .ok_or("Read size overflow")?;
        self.egl.bind(self.size)?;
        let g = &self.gl;
        // SAFETY: the owner context is current. Allocate exactly four bytes per
        // pixel and restore the pack binding before any client-memory reads.
        unsafe {
            let pbo = g.create_buffer()?;
            g.bind_framebuffer(gl::FRAMEBUFFER, Some(self.fbo));
            g.bind_buffer(gl::PIXEL_PACK_BUFFER, Some(pbo));
            g.buffer_data_size(gl::PIXEL_PACK_BUFFER, bytes, gl::STREAM_READ);
            g.read_pixels(
                0,
                0,
                w,
                h,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                gl::PixelPackData::BufferOffset(0),
            );
            g.bind_buffer(gl::PIXEL_PACK_BUFFER, None);
            if g.get_error() != gl::NO_ERROR {
                g.delete_buffer(pbo);
                return Err("Pixel transfer failed".into());
            }
            let fence = g
                .fence_sync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0)
                .inspect_err(|_| g.delete_buffer(pbo))?;
            g.flush();
            self.pending_read = Some((pbo, fence, self.size, bytes));
        }
        Ok(bytes as usize)
    }
    /// Poll once with a zero timeout. Results retain the submitted frame size.
    pub fn poll_pixels(&mut self) -> Result<Option<(Size, Vec<u8>)>, String> {
        let Some((pbo, fence, size, bytes)) = self.pending_read else {
            return Ok(None);
        };
        self.egl.bind(self.size)?;
        let g = &self.gl;
        // SAFETY: the fence protects this context's immutable pack allocation.
        // Copy only after successful mapping and release it before returning.
        unsafe {
            let status = g.client_wait_sync(fence, 0, 0);
            if status == gl::TIMEOUT_EXPIRED {
                return Ok(None);
            }
            self.pending_read = None;
            g.delete_sync(fence);
            if status != gl::ALREADY_SIGNALED && status != gl::CONDITION_SATISFIED {
                g.delete_buffer(pbo);
                return Err("Transfer fence failed".into());
            }
            g.bind_buffer(gl::PIXEL_PACK_BUFFER, Some(pbo));
            let ptr = g.map_buffer_range(gl::PIXEL_PACK_BUFFER, 0, bytes, gl::MAP_READ_BIT);
            let result = if ptr.is_null() {
                Err("Pixel mapping failed".into())
            } else {
                let data = std::slice::from_raw_parts(ptr, bytes as usize).to_vec();
                g.unmap_buffer(gl::PIXEL_PACK_BUFFER);
                Ok(Some((size, data)))
            };
            g.bind_buffer(gl::PIXEL_PACK_BUFFER, None);
            g.delete_buffer(pbo);
            result
        }
    }
    /// Synchronous diagnostics only. The retained canvas uses top-down rows, window surfaces bottom-up.
    pub fn read_rgb(&mut self, target: &mut [u32]) -> Result<(), String> {
        self.flush();
        let [w, h] = self.size;
        let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 || w.checked_mul(h) != Some(target.len()) {
            return Err("Invalid readback size".into());
        }
        let mut data = vec![0u8; target.len().checked_mul(4).ok_or("Readback overflow")?];
        // SAFETY: no pixel pack buffer is bound. The output is four bytes
        // per pixel and the default pack alignment is four.
        unsafe {
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                gl::PixelPackData::Slice(Some(&mut data)),
            );
        }
        for (index, row) in target.chunks_exact_mut(w).enumerate() {
            let y = if self.egl.partial {
                h - 1 - index
            } else {
                index
            };
            let src = &data[y * w * 4..(y + 1) * w * 4];
            for (pixel, p) in row.iter_mut().zip(src.as_chunks::<4>().0) {
                *pixel = u32::from_be_bytes([0, p[0], p[1], p[2]]);
            }
        }
        Ok(())
    }
    /// Start an optional non-blocking device timer on the current context.
    /// Pair an active query with end_timer before changing contexts.
    pub fn start_timer(&mut self) -> (bool, Option<u32>) {
        if !self
            .gl
            .supported_extensions()
            .contains("GL_EXT_disjoint_timer_query")
        {
            return (false, None);
        }
        let mut sample = None;
        // SAFETY: ES3 query entry points on the context made current by begin.
        unsafe {
            let g = &self.gl;
            if g.get_parameter_i32(0x8FBB) != 0 {
                // GPU_DISJOINT_EXT
                for q in self.timers.drain(..) {
                    g.delete_query(q);
                }
            }
            while let Some(&q) = self.timers.front() {
                if g.get_query_parameter_u32(q, gl::QUERY_RESULT_AVAILABLE) == 0 {
                    break;
                }
                let ns = g.get_query_parameter_u32(q, gl::QUERY_RESULT);
                if ns != u32::MAX {
                    sample = Some(ns);
                }
                g.delete_query(q);
                self.timers.pop_front();
            }
            if self.timers.len() < 4
                && let Ok(q) = g.create_query()
            {
                g.begin_query(gl::TIME_ELAPSED, q);
                self.timers.push_back(q);
                return (true, sample);
            }
        }
        (false, sample)
    }
    /// Finish the active timer without reading it back on this frame.
    pub fn end_timer(&self) {
        // SAFETY: paired with start_timer on the same current context.
        unsafe { self.gl.end_query(gl::TIME_ELAPSED) }
    }
    /// Request interval zero or restore interval one on the current surface.
    /// EGL may clamp the request.
    pub fn set_immediate(&mut self, enabled: bool) -> Result<(), String> {
        self.egl.interval(enabled)
    }
    pub fn present(&mut self) -> Result<(), String> {
        self.present_timed().map(|_| ())
    }
    /// Return wall time inside EGL separately from the framebuffer blit.
    pub fn present_timed(&mut self) -> Result<std::time::Duration, String> {
        self.flush();
        let [w, h] = self.size;
        // SAFETY: both targets use the same extent and the default surface
        // is current. Never rely on preserved swap-chain contents.
        unsafe {
            let g = &self.gl;
            if !self.egl.partial {
                g.bind_framebuffer(gl::DRAW_FRAMEBUFFER, None);
                g.blit_framebuffer(0, 0, w, h, 0, h, w, 0, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            }
            let err = g.get_error();
            if err != gl::NO_ERROR {
                return Err(format!("GLES error {err:#x}"));
            }
        }
        let now = std::time::Instant::now();
        self.egl.swap(self.damage)?;
        Ok(now.elapsed())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Requires Windows ANGLE and RUVIS_TEST_LUID"]
    fn prepared_display_ownership() {
        let adapter = Some(std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap());
        let prepare = || prepare_display(adapter).join().unwrap().unwrap().0;
        let prepared = prepare();
        assert!(Driver::offscreen(adapter).is_err());
        // Abandoning a completed request releases its reservation.
        drop(prepared);
        let lease = prepare().attach();
        let mut driver = Driver::offscreen(adapter).unwrap();
        drop(lease);
        assert!(prepare_display(adapter).join().unwrap().is_err());
        driver.begin([2, 2]).unwrap();
        driver.enable_effects().unwrap();
        assert_eq!(driver.program_counts(), [4, 0]);
        drop(driver);
        drop(prepare());
    }

    #[test]
    #[ignore = "Requires Windows ANGLE and RUVIS_TEST_LUID"]
    fn failed_link_does_not_cache_or_block_other_pending_programs() {
        let adapter = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
        let mut driver = Driver::offscreen(Some(adapter)).unwrap();
        driver.queue_effects().unwrap();
        let counts = driver.program_counts();
        driver.queue_effects().unwrap();
        assert!(driver.pending_effects.is_some() && driver.effects_program.is_none());
        driver.enable_effects().unwrap();
        driver.enable_effects().unwrap();
        assert!(driver.pending_effects.is_none() && driver.effects_program.is_some());
        assert_eq!(driver.program_counts(), counts);
        let cache = &mut driver.cache;
        let gl = &driver.gl;
        let vert = "#version 300 es\nout vec2 v; void main(){v=vec2(1.);gl_Position=vec4(0.);}";
        let bad = "#version 300 es\nin highp vec3 v;out highp vec4 c;void main(){c=vec4(v,1.);}";
        let good =
            "#version 300 es\nin highp vec2 v;out highp vec4 c;void main(){c=vec4(v,0.,1.);}";
        let rejected = cache.begin(gl, vert, bad).unwrap();
        let other = cache.begin(gl, vert, good).unwrap();
        assert!(cache.finish(gl, rejected).is_err());
        let program = cache.finish(gl, other).unwrap();
        // SAFETY: the offscreen context remains current throughout the test.
        unsafe { gl.delete_program(program) };
        let links = cache.links;
        assert!(cache.link(gl, vert, bad).is_err());
        assert_eq!(cache.links, links + 1);
    }

    // Exercise the complete-copy path on the same device as partial posts.
    #[test]
    #[ignore = "Requires a Windows desktop with ANGLE next to the test binary"]
    #[allow(deprecated)]
    fn preserve_pixels_between_posts() {
        use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
        let events = EventLoop::builder().with_any_thread(true).build().unwrap();
        for force_blit in [false, true] {
            let window = Arc::new(
                events
                    .create_window(
                        Window::default_attributes()
                            .with_inner_size(winit::dpi::PhysicalSize::new(160, 90)),
                    )
                    .unwrap(),
            );
            let mut driver = Driver::open(window, None).unwrap();
            let error = std::thread::spawn(|| Driver::offscreen(None).err())
                .join()
                .unwrap();
            assert_eq!(
                error.as_deref(),
                Some("ANGLE is active on another event thread")
            );
            if force_blit {
                driver.egl.partial = false;
            }
            driver.begin([160, 90]).unwrap();
            let path = driver.partial();
            if force_blit {
                assert!(!path)
            }
            driver.clear([0, 0, 160, 90], [1., 0., 0., 1.]);
            driver.present().unwrap();
            driver.begin([160, 90]).unwrap();
            driver.clear([7, 9, 20, 18], [0., 1., 0., 1.]);
            driver.clear([42, 34, 68, 62], [0., 0., 1., 1.]);
            assert_eq!(driver.damage, Some([7, 9, 68, 62]));
            driver.present().unwrap();
            driver.begin([160, 90]).unwrap();
            let mut pixels = vec![0; 160 * 90];
            driver.read_rgb(&mut pixels).unwrap();
            for (i, pixel) in pixels.iter().enumerate() {
                let expected = match (i % 160, i / 160) {
                    (7..20, 9..18) => 0x00ff00,
                    (42..68, 34..62) => 0x0000ff,
                    _ => 0xff0000,
                };
                assert_eq!(*pixel, expected, "partial={path}, pixel={i}");
            }
            driver.present().unwrap();
        }
    }
}

fn link_program(
    g: &gl::Context,
    vert: &str,
    frag: &str,
    cache: bool,
) -> Result<gl::NativeProgram, String> {
    // SAFETY: the caller has made this context current on the rendering thread.
    unsafe {
        let program = g.create_program()?;
        for (kind, src) in [(gl::VERTEX_SHADER, vert), (gl::FRAGMENT_SHADER, frag)] {
            let shader = g.create_shader(kind)?;
            g.shader_source(shader, src);
            g.compile_shader(shader);
            if !g.get_shader_compile_status(shader) {
                return Err(g.get_shader_info_log(shader));
            }
            g.attach_shader(program, shader);
            g.delete_shader(shader);
        }
        if cache {
            g.program_binary_retrievable_hint(program, true);
        }
        g.link_program(program);
        Ok(program)
    }
}
impl Driver {
    /// Compile the isolated paint pipeline only on first use.
    pub fn canvas(&mut self, q: Instance) -> Result<(), String> {
        self.flush();
        let p = if let Some(p) = self.canvas_program {
            p
        } else {
            let frag = include_str!("quad.frag").replacen(
                "#version 300 es",
                "#version 300 es\n#define RUVIS_CANVAS",
                1,
            );
            let p = self
                .cache
                .link(&self.gl, include_str!("quad.vert"), &frag)?;
            self.canvas_program = Some(p);
            p
        };
        // SAFETY: both programs share the instance layout and current context.
        unsafe {
            self.gl.use_program(Some(p));
            let [w, h] = self.size;
            self.gl.uniform_2_f32(
                self.gl.get_uniform_location(p, "viewport").as_ref(),
                w as f32,
                if self.egl.partial { h } else { -h } as f32,
            );
            self.batch.push(q);
            self.flush();
            self.gl.use_program(Some(if self.filling {
                self.fill
            } else {
                self.program
            }));
        }
        Ok(())
    }
}
