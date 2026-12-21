//! Window-bound OpenGL ES 3 driver for the Ruvis desktop host.
//! EGL resources and all GLES calls stay on the creating thread.
#![cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[path = "egl.rs"]
mod egl;
#[path = "mesh.rs"]
mod mesh;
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
    gl: gl::Context,
    egl: egl::Context,
    #[cfg(all(windows, feature = "texture-d3d11"))]
    streams: std::collections::HashMap<u64, texture::Stream>,
    pub renderer: String,
    program: gl::NativeProgram,
    effects_enabled: bool,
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
    depth: usize,
    batch: Vec<Instance>,
    pub calls: usize,
    pending_read: Option<(gl::NativeBuffer, gl::Fence, Size, i32)>,
}

fn quad_shader(effects: bool) -> String {
    let texture = if cfg!(all(windows, feature = "texture-d3d11")) {
        "#define RUVIS_TEXTURE\n"
    } else {
        ""
    };
    let mode = if effects {
        ""
    } else {
        "#define RUVIS_NO_EFFECTS\n"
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
impl Driver {
    pub fn open(window: Arc<Window>, adapter: Option<u64>) -> Result<Self, String> {
        Self::create(Some(window), adapter)
    }
    /// Create a surfaceless ANGLE context with a retained offscreen framebuffer.
    pub fn offscreen(adapter: Option<u64>) -> Result<Self, String> {
        Self::create(None, adapter)
    }
    fn create(window: Option<Arc<Window>>, adapter: Option<u64>) -> Result<Self, String> {
        let (egl, g) = egl::Context::open(window, adapter)?;
        // SAFETY: the new ES 3 context is current. Context destruction releases
        // all its GL objects, including partially initialized shader resources.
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
            let link = |v: &str, f: &str| link_program(&g, v, f);
            let program = link(include_str!("quad.vert"), &quad_shader(false))?;
            let mesh = link(include_str!("mesh.vert"), include_str!("mesh.frag"))?;
            let fill = link(include_str!("fill.vert"), include_str!("fill.frag"))?;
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
                egl,
                gl: g,
                #[cfg(all(windows, feature = "texture-d3d11"))]
                streams: Default::default(),
                renderer,
                program,
                effects_enabled: false,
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
        self.damage = Some(match self.damage {
            Some([x, y, r0, b0]) => [x.min(l), y.min(t), r0.max(r), b0.max(b)],
            None => [l, t, r, b],
        });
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
    /// Upgrade the current quad program only when a layer needs effect passes.
    pub fn enable_effects(&mut self) -> Result<(), String> {
        if self.effects_enabled {
            return Ok(());
        }
        self.flush();
        let g = &self.gl;
        let program = link_program(g, include_str!("quad.vert"), &quad_shader(true))?;
        let [w, h] = self.size;
        // SAFETY: the current frame owns the context. The replacement program
        // uses the same vertex layout and sampler units as the ordinary quads.
        unsafe {
            g.use_program(Some(program));
            g.uniform_2_f32(
                g.get_uniform_location(program, "viewport").as_ref(),
                w as f32,
                if self.egl.partial { h } else { -h } as f32,
            );
            g.delete_program(self.program);
        }
        self.program = program;
        self.filling = false;
        self.effects_enabled = true;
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
            if operation == 20. {
                g.blend_color(0., 0., 0., self.batch[0][7][1]);
                g.blend_func(gl::ONE_MINUS_CONSTANT_ALPHA, gl::CONSTANT_ALPHA);
            }
            if operation == 19. {
                g.blend_func(gl::ONE, gl::ZERO);
            }
            if operation == 10. {
                g.blend_func(gl::ONE_MINUS_DST_ALPHA, gl::ONE);
            }
            if operation == 14. {
                g.blend_func(gl::ZERO, gl::SRC_ALPHA);
            }
            if lcd {
                let [r, gc, b, _] = self.batch[0][2];
                g.blend_color(r, gc, b, 1.);
                g.blend_func(gl::CONSTANT_COLOR, gl::ONE_MINUS_SRC_COLOR);
            }
            g.draw_arrays_instanced(gl::TRIANGLE_STRIP, 0, 4, self.batch.len() as i32);
            if lcd || operation == 20. || operation == 19. || operation == 10. || operation == 14. {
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
    pub fn save(&mut self, [l, t, r, b]: [i32; 4]) -> Result<(), String> {
        if l < 0 || t < 0 || l >= r || t >= b || r > self.size[0] || b > self.size[1] {
            return Err("Invalid backdrop bounds".into());
        }
        self.flush();
        let size = [r - l, b - t];
        let g = &self.gl;
        // SAFETY: copy between the current canvas and a distinct scratch texture.
        unsafe {
            // Snapshots at different nesting depths can peak in different
            // frames. Reclaim idle storage before growing the stack.
            let pixels = |[w, h]: Size| i64::from(w) * i64::from(h);
            let total: i64 = self.pool.iter().map(|(_, cap)| pixels(*cap)).sum();
            let old = self.pool.get(self.depth).map_or(0, |(_, cap)| pixels(*cap));
            if total - old + pixels(size) > 32_000_000 {
                for (texture, _) in self.pool.drain(self.depth..) {
                    g.delete_texture(texture);
                }
                let live: i64 = self.pool.iter().map(|(_, cap)| pixels(*cap)).sum();
                if live + pixels(size) > 32_000_000 {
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
    pub fn present(&mut self) -> Result<(), String> {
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
        self.egl.swap(self.damage)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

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

fn link_program(g: &gl::Context, vert: &str, frag: &str) -> Result<gl::NativeProgram, String> {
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
        g.link_program(program);
        if !g.get_program_link_status(program) {
            return Err(g.get_program_info_log(program));
        }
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
            let p = link_program(&self.gl, include_str!("quad.vert"), &frag)?;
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
