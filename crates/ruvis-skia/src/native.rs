//! Retained Ganesh target. Only the platform driver owns Vulkan handles.
#[path = "device.rs"]
mod device;
#[path = "present.rs"]
mod present;
#[cfg(all(windows, test))]
#[path = "tests.rs"]
mod tests;
#[path = "timer.rs"]
mod timer;
use device::Vulkan;
#[cfg(windows)]
pub use device::{DisplayLease, PreparedDisplay};
use skia_safe::{self as sk, gpu};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use winit::{raw_window_handle::HasDisplayHandle, window::Window};

/// Legacy atlas budget default, retained for existing budget settings.
pub const SIDE: i32 = 2048;
type Size = [i32; 2];

#[cfg(windows)]
pub fn prepare_display(
    adapter: Option<u64>,
) -> std::thread::JoinHandle<Result<(PreparedDisplay, [usize; 2]), String>> {
    std::thread::spawn(move || PreparedDisplay::create(adapter).map(|p| (p, [0, 0])))
}
#[cfg(windows)]
pub fn prepare_window_display(
    adapter: Option<u64>,
    _effects: bool,
    ready: impl FnOnce(Option<PreparedDisplay>) + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("ruvis-skia".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(|| PreparedDisplay::create(adapter));
            ready(result.ok().and_then(Result::ok))
        })
        .map(drop)
}

/// Ganesh controls shader caching, there is no separate program cache.
pub fn trim_program_cache() {}

struct Read {
    size: Size,
    result: mpsc::Receiver<Option<Vec<u8>>>,
}
fn rgba(size: Size) -> sk::ImageInfo {
    sk::ImageInfo::new(
        (size[0], size[1]),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    )
}

/// Drop order matters. The GPU device must outlive all of its Skia objects.
pub struct Driver {
    presenter: Option<present::Presenter>,
    pending: Option<Read>,
    target: Option<sk::Surface>,
    timers: Option<timer::Timers>,
    context: gpu::DirectContext,
    vk: Arc<Vulkan>,
    pub renderer: String,
    pub calls: usize,
    size: Size,
    immediate: bool,
    reused: bool,
}

impl Driver {
    pub fn open(window: Arc<Window>, adapter: Option<u64>) -> Result<Self, String> {
        Self::create(Some(window), adapter)
    }
    pub fn offscreen(adapter: Option<u64>) -> Result<Self, String> {
        Self::create(None, adapter)
    }
    fn create(window: Option<Arc<Window>>, adapter: Option<u64>) -> Result<Self, String> {
        let trace = std::env::var_os("RUVIS_SKIA_GPU_TRACE").is_some();
        let start = Instant::now();
        let (vk, reused) = Vulkan::open(adapter)?;
        if trace {
            eprintln!(
                "skia_gpu {} {} us",
                if reused { "reuse" } else { "initialize" },
                start.elapsed().as_micros()
            );
        }
        let presenter = window
            .map(|win| {
                let display = win.display_handle().map_err(|err| err.to_string())?;
                if !vk.supports_window(display.as_raw()) {
                    return Err("Vulkan presentation extensions unavailable".into());
                }
                present::Presenter::new(vk.clone(), win)
            })
            .transpose()?;
        let start = Instant::now();
        let context = vk.context()?;
        if trace {
            eprintln!("skia_gpu create-context {} us", start.elapsed().as_micros());
        }
        Ok(Self {
            presenter,
            context,
            renderer: vk.renderer.clone(),
            vk,
            reused,
            pending: None,
            timers: None,
            target: None,
            size: [0, 0],
            calls: 0,
            immediate: false,
        })
    }
    #[cfg(windows)]
    pub fn display_lease(&self) -> DisplayLease {
        DisplayLease {
            _vk: self.vk.clone(),
            _thread: Default::default(),
        }
    }
    pub fn reused_display(&self) -> bool {
        self.reused
    }
    pub fn program_counts(&self) -> [usize; 2] {
        [0, 0]
    }
    pub fn memory_hits(&self) -> usize {
        0
    }
    pub fn atlas_bytes(&self) -> usize {
        0
    }
    pub fn partial(&self) -> bool {
        false
    }
    pub fn scratch_bytes(&self) -> usize {
        self.context.resource_cache_usage().resource_bytes
    }
    pub fn scratch_limit(&mut self, bytes: usize) {
        self.context.set_resource_cache_limit(bytes);
    }
    pub fn trim_effects(&mut self) -> Result<(), String> {
        self.context.free_gpu_resources();
        self.check()
    }
    fn check(&mut self) -> Result<(), String> {
        if self.context.is_device_lost() {
            Err("Skia Vulkan device lost".into())
        } else {
            Ok(())
        }
    }
    pub fn begin(&mut self, size: Size) -> Result<(), String> {
        if size.iter().any(|&n| n <= 0)
            || size[0]
                .checked_mul(size[1])
                .and_then(|n| n.checked_mul(4))
                .is_none()
        {
            return Err("Invalid canvas".into());
        }
        self.check()?;
        self.calls = 0;
        if self.size != size {
            // Ganesh reuses glyph strikes within a context. Match the Windows
            // raster target from the first surface, including after resize.
            let props = if cfg!(windows) {
                sk::SurfaceProps::new_with_text_properties(
                    Default::default(),
                    sk::PixelGeometry::RGBH,
                    sk::SurfaceProps::MAX_CONTRAST_INCLUSIVE,
                    0.,
                )
            } else {
                sk::SurfaceProps::new(Default::default(), sk::PixelGeometry::RGBH)
            };
            let target = gpu::surfaces::render_target(
                &mut self.context,
                gpu::Budgeted::No,
                &rgba(size),
                None,
                gpu::SurfaceOrigin::TopLeft,
                Some(&props),
                false,
                false,
            )
            .ok_or("Skia Vulkan render target unavailable")?;
            self.target = Some(target);
            self.size = size;
        }
        Ok(())
    }
    fn canvas(&mut self) -> Result<&sk::Canvas, String> {
        self.target
            .as_mut()
            .map(|s| s.canvas())
            .ok_or_else(|| "No active canvas".into())
    }
    pub fn submit<T>(&mut self, paint: impl FnOnce(&sk::Canvas) -> T) -> Result<T, String> {
        let result = paint(self.canvas()?);
        self.flush()?;
        self.calls += 1;
        Ok(result)
    }
    pub fn flush(&mut self) -> Result<(), String> {
        self.context
            .flush_and_submit()
            .map_err(|e| format!("Skia Vulkan flush: {e:?}"))?;
        self.check()
    }
    pub fn finish(&mut self) -> Result<(), String> {
        self.flush()?;
        if !self.context.submit(gpu::SyncCpu::Yes) {
            return Err("Skia Vulkan sync failed".into());
        }
        self.check()
    }
    pub fn clear(&mut self, [l, t, r, b]: [i32; 4], color: [f32; 4]) {
        if let Ok(canvas) = self.canvas() {
            let saved = canvas.save();
            canvas.clip_rect(
                sk::Rect::new(l as f32, t as f32, r as f32, b as f32),
                None,
                false,
            );
            canvas.clear(sk::Color4f::new(color[0], color[1], color[2], color[3]));
            canvas.restore_to_count(saved);
        }
    }
    pub fn read_rgb(&mut self, target: &mut [u32]) -> Result<(), String> {
        let [w, h] = self.size.map(|n| n as usize);
        if w == 0 || h == 0 || w * h != target.len() {
            return Err("Invalid snapshot size".into());
        }
        // Read straight into the caller's XRGB words. Preserve premultiplication
        // through the transfer. The public high byte must be zero, not alpha.
        let info = rgba(self.size).with_color_type(sk::ColorType::BGRA8888);
        if !self.target.as_mut().ok_or("No frame")?.read_pixels(
            &info,
            bytemuck::cast_slice_mut(target),
            w * 4,
            (0, 0),
        ) {
            return Err("Skia Vulkan readback failed".into());
        }
        for pixel in target {
            *pixel = u32::from_le(*pixel) & 0x00ff_ffff;
        }
        Ok(())
    }
    pub fn request_pixels(&mut self) -> Result<usize, String> {
        if self.pending.is_some() || self.presenter.is_some() {
            return Err("Offscreen read unavailable or busy".into());
        }
        let size = self.size;
        let [w, h] = size;
        let pitch = w as usize * 4;
        let len = pitch * h as usize;
        let (tx, result) = mpsc::channel();
        self.target
            .as_mut()
            .ok_or("No frame")?
            .async_rescale_and_read_pixels(
                &rgba(size),
                sk::IRect::from_wh(w, h),
                sk::surface::RescaleGamma::Src,
                sk::surface::RescaleMode::Nearest,
                move |read| {
                    let pixels = read.and_then(|data| {
                        if data.count() != 1 {
                            return None;
                        }
                        let ptr = data.data(0).cast::<u8>();
                        let stride = data.row_bytes(0);
                        if ptr.is_null() || stride < pitch {
                            return None;
                        }
                        let mut output = Vec::with_capacity(len);
                        for row in 0..h as usize {
                            // SAFETY: a successful packed RGBA8 result contains h rows
                            // with at least pitch readable bytes, valid during callback.
                            output.extend_from_slice(unsafe {
                                std::slice::from_raw_parts(ptr.add(row * stride), pitch)
                            });
                        }
                        Some(output)
                    });
                    let _ = tx.send(pixels);
                },
            );
        self.flush()?;
        self.pending = Some(Read { size, result });
        Ok(len)
    }
    pub fn poll_pixels(&mut self) -> Result<Option<(Size, Vec<u8>)>, String> {
        self.context.check_async_work_completion();
        self.check()?;
        let Some(pending) = &self.pending else {
            return Ok(None);
        };
        let result = match pending.result.try_recv() {
            Ok(Some(bytes)) => Ok(Some((pending.size, bytes))),
            Err(mpsc::TryRecvError::Empty) => return Ok(None),
            _ => Err("Skia Vulkan transfer failed".into()),
        };
        self.pending = None;
        result
    }
    pub fn start_timer(&mut self) -> (bool, Option<u32>) {
        if self.timers.is_none() {
            self.timers = timer::Timers::new(self.vk.clone());
        }
        self.timers
            .as_mut()
            .map_or((false, None), timer::Timers::start)
    }
    pub fn end_timer(&mut self) {
        if let Some(t) = &mut self.timers {
            t.end()
        }
    }
    pub fn set_immediate(&mut self, enabled: bool) -> Result<(), String> {
        self.immediate = enabled;
        Ok(())
    }
    pub fn present(&mut self) -> Result<(), String> {
        self.present_timed().map(drop)
    }
    pub fn present_timed(&mut self) -> Result<Duration, String> {
        let start = Instant::now();
        let target = self.target.as_mut().ok_or("No frame")?;
        self.presenter
            .as_mut()
            .ok_or("Window unavailable")?
            .present(&mut self.context, target, self.immediate)?;
        Ok(start.elapsed())
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        if !self.context.is_device_lost() {
            let _ = self.finish();
        }
        self.presenter = None;
        self.target = None;
        self.context.release_resources_and_abandon();
    }
}
