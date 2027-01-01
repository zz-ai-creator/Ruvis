//! Wait-driven desktop host. Only owned updates cross the event queue.
#[cfg(feature = "accessibility")]
mod access;
#[cfg(windows)]
#[cfg(feature = "accessibility")]
mod win_access;
#[cfg(not(windows))]
#[cfg(feature = "accessibility")]
use accesskit_winit as platform_access;
#[cfg(windows)]
#[cfg(feature = "accessibility")]
use win_access as platform_access;
#[cfg(windows)]
mod targets;
mod windows;
/// Target capabilities for a native multi-window loop. Individual observations may
/// still be absent, and accepted requests can fail asynchronously.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopCapabilities {
    /// Native context menu at the pointer.
    pub popup: bool,
    /// Notification area icons.
    pub tray: bool,
    /// Physical outer frame placement.
    pub frame: bool,
    /// Global cursor observations.
    pub cursor: bool,
    /// Monitor work area observations.
    pub work_area: bool,
    /// Reliable window title and resize policy observations.
    pub properties: bool,
    /// Native topmost readback and window level changes.
    pub topmost: bool,
    /// Per-window RGBA icon.
    pub icon: bool,
    /// Per-window taskbar exclusion.
    pub taskbar: bool,
    /// Can deliver a first frame before the window becomes visible.
    pub hidden_frame: bool,
}
/// Capabilities of the selected window driver.
pub const fn capabilities() -> DesktopCapabilities {
    DesktopCapabilities {
        popup: cfg!(windows),
        tray: cfg!(windows),
        frame: cfg!(windows),
        cursor: cfg!(windows),
        work_area: cfg!(windows),
        properties: cfg!(windows) || cfg!(target_os = "macos"),
        topmost: cfg!(windows),
        icon: cfg!(windows),
        taskbar: cfg!(windows),
        hidden_frame: cfg!(windows),
    }
}
pub use ruvis_surface_win::messages::{Command as ShellCommand, Event as ShellEvent};
pub use windows::{
    CloseDecision, DesktopEvent, MonitorInfo, WindowCommand, WindowSpec, WindowState, run_windows,
    run_windows_with_events,
};
mod picker;
pub use picker::{FilePickRequest, FilePickResult};
mod devices;
mod edit;
use crate::ui::{Change, Handle, Input, Scene, Stats};
#[cfg(feature = "clipboard")]
pub use devices::SystemClipboard;
use softbuffer::{Context, Surface};
use std::time::{Duration, Instant};
use std::{format, num::NonZeroU32, prelude::rust_2021::*, sync::Arc};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};
use winit::{
    event::{ElementState, MouseButton},
    keyboard::{Key, NamedKey},
};

#[cfg(feature = "accessibility")]
impl From<platform_access::Event> for Message {
    fn from(e: platform_access::Event) -> Self {
        Self::Access(e)
    }
}
#[cfg(all(windows, feature = "vulkan"))]
mod startup;
enum Message {
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    Inspect(Box<dyn FnOnce(&mut Scene) -> bool + Send>),
    #[cfg(all(windows, feature = "vulkan"))]
    SkiaGpuReady(Option<crate::ui::PreparedDisplay>),
    Pick(picker::Job),
    RequestRedraw,
    Open(Box<dyn FnOnce() -> WindowSpec + Send>, bool, bool),
    Target(usize, Box<Message>),
    Command(WindowCommand),
    #[cfg(windows)]
    Shell(ShellCommand),
    #[cfg(windows)]
    ShellReply(ShellEvent),
    QueryWindow,
    RequestClose,
    ResolveClose(u64, bool),
    Input(Instant, Input),
    Wheel(Instant, [i32; 2], [f64; 2]),
    #[cfg(feature = "accessibility")]
    Access(platform_access::Event),
    Update(Box<dyn FnOnce() -> Vec<Change> + Send>),
    Resize(u32, u32),
    Pace(Duration),
    #[cfg(windows)]
    SurfaceReleased,
    Close,
}
/// Sendable event-loop proxy. No native window handles cross threads.
#[derive(Clone)]
pub struct Wake(EventLoopProxy<Message>, Option<usize>);
impl Wake {
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    pub(crate) fn inspect(
        &self,
        request: impl FnOnce(&mut Scene) -> bool + Send + 'static,
    ) -> bool {
        self.send(Message::Inspect(Box::new(request)))
    }
    /// Schedule a redraw so the frame callback can drain external updates.
    pub fn request_redraw(&self) -> bool {
        self.send(Message::RequestRedraw)
    }
    /// Queue a physical client wheel event ahead of paced background updates.
    /// Positive deltas increase scroll offsets. Returns whether delivery was queued.
    pub fn wheel(&self, point: [i32; 2], delta: [f64; 2]) -> bool {
        delta.iter().all(|v| v.is_finite())
            && self.send(Message::Wheel(Instant::now(), point, delta))
    }
    /// Request a native shell operation for a window in a multi-window loop.
    pub fn shell(&self, command: ShellCommand) -> bool {
        #[cfg(windows)]
        {
            self.1.is_some() && self.send(Message::Shell(command))
        }
        #[cfg(not(windows))]
        {
            let _ = command;
            false
        }
    }
    fn send(&self, m: Message) -> bool {
        self.0
            .send_event(if let Some(id) = self.1 {
                Message::Target(id, Box::new(m))
            } else {
                m
            })
            .is_ok()
    }
    /// Queue a window factory on the multi-window UI thread. Owned windows close
    /// with this window. A modal child must be owned. The factory owner is overridden.
    pub fn open_window(
        &self,
        owned: bool,
        modal: bool,
        make: impl FnOnce() -> WindowSpec + Send + 'static,
    ) -> bool {
        self.1.is_some()
            && (owned || !modal)
            && self.send(Message::Open(Box::new(make), owned, modal))
    }
    /// Stable index in the multi-window loop, never reused during this run.
    pub fn window_index(&self) -> Option<usize> {
        self.1
    }
    /// Queue a physical state snapshot for the event-aware multi-window loop.
    pub fn query_window(&self) -> bool {
        self.1.is_some() && self.send(Message::QueryWindow)
    }
    /// Ask the multi-window host to close, allowing interception like a native close request.
    pub fn request_close(&self) -> bool {
        self.1.is_some() && self.send(Message::RequestClose)
    }
    /// Reply to a deferred request. Stale and foreign replies are ignored.
    /// The result only acknowledges enqueueing.
    pub fn resolve_close(&self, request: u64, allow: bool) -> bool {
        self.1.is_some() && self.send(Message::ResolveClose(request, allow))
    }
    /// Request a native window operation.
    pub fn command(&self, op: WindowCommand) -> bool {
        if !op.supported() {
            return false;
        }
        self.send(Message::Command(op))
    }
    /// Queue synthetic input through the same router used by native input.
    pub fn input(&self, event: Input) -> bool {
        self.send(Message::Input(Instant::now(), event))
    }
    /// Queue a short UI-thread batch constructor and wake a sleeping event loop. False indicates shutdown.
    pub fn update(&self, batch: impl FnOnce() -> Vec<Change> + Send + 'static) -> bool {
        self.send(Message::Update(Box::new(batch)))
    }
    /// Ask the window manager for a logical client size.
    pub fn resize(&self, width: u32, height: u32) -> bool {
        width > 0 && height > 0 && self.send(Message::Resize(width, height))
    }
    /// Limit background update presentations to one per interval. The default
    /// is zero. Input, resize and exposure can present pending work sooner.
    pub fn set_update_interval(&self, interval: Duration) -> bool {
        self.send(Message::Pace(interval))
    }
    /// Directly close this window and its owned descendants without close interception.
    pub fn close(&self) -> bool {
        self.send(Message::Close)
    }
}
#[derive(Default)]
struct FrameGate {
    interval: Duration,
    last: Option<Instant>,
    pending: bool,
    requested: bool,
}
impl FrameGate {
    fn poll(&mut self, now: Instant) -> (bool, Option<Instant>) {
        if !self.pending || self.requested {
            return (false, None);
        }
        if let Some(deadline) = self.last.and_then(|t| t.checked_add(self.interval))
            && deadline > now
        {
            return (false, Some(deadline));
        }
        self.requested = true;
        (true, None)
    }
    fn presented(&mut self, now: Instant) {
        self.pending = false;
        self.requested = false;
        self.last = Some(now);
    }
}
// On Windows winit 0.30 waits after AboutToWait before checking the exit
// flag. The final client may already be gone, with no more messages to wake it.
fn exit_before_wait(e: &ActiveEventLoop) {
    #[cfg(windows)]
    e.set_control_flow(ControlFlow::Poll);
    e.exit();
}
fn client_size(w: f32, h: f32, scale: Option<f32>) -> winit::dpi::Size {
    let logical = LogicalSize::new(w, h);
    match scale {
        Some(value) => logical.to_physical::<u32>(value as f64).into(),
        None => logical.into(),
    }
}
// Buffer age describes the backing store, not the window's visible contents.
// A restored window may retain an age-one buffer but lose its entire client area.
#[derive(Default)]
struct SoftwarePresentation {
    visible_copy_valid: bool,
}
impl SoftwarePresentation {
    fn invalidate(&mut self) {
        self.visible_copy_valid = false;
    }
    fn partial(&self, age: u8, has_damage: bool) -> bool {
        self.visible_copy_valid && age == 1 && has_damage
    }
    fn presented(&mut self) {
        self.visible_copy_valid = true;
    }
}
#[derive(Default)]
struct Visibility {
    minimized: Option<Instant>,
    occluded: bool,
    released: bool,
    trimmed: bool,
    resample: bool,
}
impl Visibility {
    const BUFFER: Duration = Duration::from_secs(30);
    const CACHES: Duration = Duration::from_secs(300);
    fn hidden(&self) -> bool {
        self.occluded || self.minimized.is_some()
    }
    fn minimize(&mut self, hidden: bool, now: Instant) {
        if hidden {
            self.minimized.get_or_insert(now);
        } else if self.minimized.take().is_some() {
            self.released = false;
            self.trimmed = false;
            self.resample = true;
        }
    }
    fn deadline(&self) -> Option<Instant> {
        if self.trimmed {
            return None;
        }
        self.minimized?.checked_add(if self.released {
            Self::CACHES
        } else {
            Self::BUFFER
        })
    }
    fn reclaim(&mut self, now: Instant, pressure: bool) -> (bool, bool) {
        let Some(start) = self.minimized else {
            return (false, false);
        };
        let age = now.saturating_duration_since(start);
        let release = !self.released && (pressure || age >= Self::BUFFER);
        let trim = !self.trimmed && (pressure || age >= Self::CACHES);
        self.released |= release;
        self.trimmed |= trim;
        (release, trim)
    }
}
struct Host<F, G> {
    #[cfg(all(windows, feature = "vulkan"))]
    startup: startup::Startup,
    visibility: Visibility,
    presentation: SoftwarePresentation,
    fixed_scale: Option<f32>,
    decorated: bool,
    transparent: bool,
    owner: Option<usize>,
    modal: bool,
    gate: FrameGate,
    queued: Option<Instant>,
    #[cfg(feature = "accessibility")]
    adapter: Option<platform_access::Adapter>,
    activate: G,
    last_cursor: Option<crate::ui::Cursor>,
    cursor: Option<(i32, i32)>,
    cursor_exact: Option<[f64; 2]>,
    modifiers: winit::keyboard::ModifiersState,
    #[cfg(feature = "clipboard")]
    clipboard: Option<SystemClipboard>,
    ime_allowed: bool,
    title: String,
    scene: Scene,
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    gpu: crate::ui::gpu::Slot,
    #[cfg(windows)]
    targets: targets::Targets,
    surface: Option<Surface<Arc<Window>, Arc<Window>>>,
    initially_visible: bool,
    frame_limits: [Option<[u32; 2]>; 2],
    window: Option<Arc<Window>>,
    wake: Wake,
    picker_busy: std::sync::Weak<()>,
    before_render: Box<dyn FnMut(&mut Scene)>,
    callback: F,
    error: Option<String>,
}
impl<F: FnMut(&Scene, &Stats, &Wake), G: FnMut(&mut Scene, Handle)> Host<F, G> {
    fn input_modifiers(&self) -> crate::ui::ActivationModifiers {
        let m = self.modifiers;
        crate::ui::ActivationModifiers {
            shift: m.shift_key(),
            ctrl: m.control_key(),
            alt: m.alt_key(),
            meta: m.super_key(),
        }
    }
    fn preview_mouse(&mut self, event: &WindowEvent) -> bool {
        use crate::ui::{Contact, PointerDevice, PointerPhase};
        let modifiers = self.input_modifiers();
        let (x, y) = self.cursor.unwrap_or((-1, -1));
        let point = self.cursor_exact.unwrap_or([x as f64, y as f64]);
        let (position, phase, button) = match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some((position.x.floor() as i32, position.y.floor() as i32));
                ([position.x, position.y], PointerPhase::Move, -1)
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let phase = if *state == ElementState::Pressed {
                    PointerPhase::Start
                } else {
                    PointerPhase::End
                };
                let b = match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    MouseButton::Other(n) => i16::try_from(*n).unwrap_or(i16::MAX),
                };
                (point, phase, b)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                use winit::event::MouseScrollDelta::*;
                let (delta, lines) = match delta {
                    LineDelta(x, y) => ([-f64::from(*x), -f64::from(*y)], true),
                    PixelDelta(p) => ([-p.x, -p.y], false),
                };
                return self.scene.preview_wheel(point, delta, lines, modifiers);
            }
            _ => return false,
        };
        let prevent = self.scene.preview_pointer(
            Contact {
                id: u64::MAX,
                position,
                phase,
                device: PointerDevice::Mouse,
                pressure: None,
                tilt: None,
            },
            button,
            modifiers,
        );
        if prevent
            && button == 0
            && phase == PointerPhase::End
            && !self.scene.desktop_mouse(PointerPhase::Cancel, x, y)
        {
            self.scene.cancel_pointer_action();
        }
        prevent
    }
    fn route_native(&mut self, input: Input) {
        let m = self.modifiers;
        self.route_modified(
            input,
            crate::ui::ActivationModifiers {
                shift: m.shift_key(),
                ctrl: m.control_key(),
                alt: m.alt_key(),
                meta: m.super_key(),
            },
        );
    }
    fn route(&mut self, input: Input) {
        self.route_modified(input, Default::default());
    }
    fn route_modified(&mut self, input: Input, modifiers: crate::ui::ActivationModifiers) {
        let before = (
            self.scene.focused(),
            self.scene.captured(),
            self.scene.active_popup(),
            self.scene.interaction_flags(),
        );
        // Desktop routes Cancel only from the unconsumed Escape key.
        let action = if input == Input::Cancel {
            self.scene.dispatch_escape()
        } else {
            self.scene.dispatch_with_modifiers(input, modifiers)
        };
        if let Some(h) = action.filter(|h| !self.scene.has_editor(*h)) {
            (self.activate)(&mut self.scene, h)
        }
        self.sync_ime();
        if self.editing()
            || self.scene.redraw_pending()
            || self.scene.selecting_text()
            || action.is_some()
            || before
                != (
                    self.scene.focused(),
                    self.scene.captured(),
                    self.scene.active_popup(),
                    self.scene.interaction_flags(),
                )
        {
            if let Some(w) = &self.window {
                w.request_redraw()
            }
        }
    }
    fn open(&mut self, events: &ActiveEventLoop, parent: Option<&Window>) -> Result<(), String> {
        let [w, h] = self.scene.logical_size();
        let attrs = Window::default_attributes()
            .with_decorations(self.decorated)
            .with_transparent(self.transparent)
            .with_visible(false)
            .with_title(&self.title)
            .with_inner_size(client_size(w, h, self.fixed_scale));
        let attrs = windows::owned(attrs, parent);
        let window = Arc::new(events.create_window(attrs).map_err(|e| e.to_string())?);
        #[cfg(feature = "accessibility")]
        {
            self.adapter = Some(platform_access::Adapter::with_event_loop_proxy(
                events,
                &window,
                self.wake.0.clone(),
            ));
        }
        #[cfg(windows)]
        {
            ruvis_surface_win::watch_environment(window.as_ref());
            self.scene.refresh_environment(true);
        }
        if self.initially_visible {
            window.set_visible(true);
        }
        // Allocate a software surface only on the first actual software draw.
        self.surface = None;
        self.scene.set_appearance(appearance(
            window.theme().unwrap_or(winit::window::Theme::Light),
        ));
        window.request_redraw();
        self.window = Some(window);
        Ok(())
    }
    fn request_close(&mut self, e: &ActiveEventLoop) {
        #[cfg(windows)]
        {
            self.targets.close();
            if !self.targets.ready() {
                return;
            }
        }
        e.exit();
    }
    fn reclaim(&mut self, now: Instant, pressure: bool) {
        let (release, trim) = self.visibility.reclaim(now, pressure);
        if release {
            self.surface = None;
            self.presentation.invalidate();
        }
        if trim {
            #[cfg(all(windows, feature = "vulkan"))]
            {
                self.startup.lease = None;
            }
            self.scene.trim_window_caches();
            #[cfg(all(
                feature = "vulkan",
                any(windows, target_os = "linux", target_os = "macos")
            ))]
            self.gpu.reclaim(&mut self.scene);
        }
    }
    fn draw(&mut self) -> Result<(), String> {
        #[cfg(windows)]
        if self.targets.closing {
            return Ok(());
        }
        let started = Instant::now();
        if self.visibility.hidden() {
            return Ok(());
        }
        let Some(window) = &self.window else {
            return Ok(());
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            #[cfg(windows)]
            self.targets.hide();
            self.presentation.invalidate();
            return Ok(());
        };
        let scale = self
            .fixed_scale
            .unwrap_or_else(|| window.scale_factor() as f32);
        self.scene
            .resize(w.get(), h.get(), scale)
            .map_err(|e| format!("{e:?}"))?;
        if core::mem::take(&mut self.visibility.resample) {
            self.scene.tick(started);
        }
        #[cfg(windows)]
        self.scene.refresh_environment(false);
        #[cfg(all(windows, feature = "vulkan"))]
        if self.startup.waiting(&self.scene) && !self.scene.software_start_allowed() {
            return Ok(());
        }
        (self.before_render)(&mut self.scene);
        // Callbacks may request capture or change the CPU/GPU policy. Run them
        // once before choosing a target, including when submission is retried.
        self.scene.run_frames();
        // The native client area remains authoritative for this presentation.
        self.scene
            .resize(w.get(), h.get(), scale)
            .map_err(|e| format!("{e:?}"))?;
        #[cfg(all(windows, feature = "vulkan"))]
        let (lease, provisional) = {
            // A callback can switch a software window to Skia GPU.
            let waiting = self.startup.waiting(&self.scene);
            if waiting && !self.scene.software_start_allowed() {
                return Ok(());
            }
            // A prepared display still needs a window context, surface and
            // first GPU draw. In progressive mode keep that work off the first
            // presentation even if preparation raced ahead of the first redraw.
            if self.scene.skia_gpu_reset {
                self.startup.lease = None;
            }
            let handoff = self.gate.last.is_none() && self.startup.handoff(&self.scene);
            if handoff {
                (None, true)
            } else {
                (
                    self.startup.lease.take(),
                    waiting || self.scene.defer_skia_gpu(),
                )
            }
        };
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        let mut hardware: Option<Stats> = None;
        #[cfg(not(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        )))]
        let hardware: Option<Stats> = None;
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        let reason = {
            #[cfg(not(windows))]
            let provisional = false;
            if provisional {
                None
            } else {
                self.gpu.draw(&mut self.scene, window, &mut hardware)
            }
        };
        #[cfg(all(windows, feature = "vulkan"))]
        drop(lease);
        let mut stats = if let Some(stats) = hardware {
            self.presentation.invalidate();
            stats
        } else {
            let direct = self.scene.direct_cpu_frame();
            if self.surface.is_none() {
                let ctx = Context::new(window.clone()).map_err(|e| e.to_string())?;
                self.surface = Some(Surface::new(&ctx, window.clone()).map_err(|e| e.to_string())?);
            }
            let surface = self.surface.as_mut().unwrap();
            surface.resize(w, h).map_err(|e| e.to_string())?;
            let mut buffer = surface.buffer_mut().map_err(|e| e.to_string())?;
            let mut stats = if direct {
                let valid = self.presentation.partial(buffer.age(), true);
                self.scene.render_borrowed(&mut buffer, valid)
            } else {
                self.scene.render_owned()
            }
            .map_err(|e| format!("{e:?}"))?;
            window.pre_present_notify();
            let swap = Instant::now();
            let post;
            #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
            let outline = self.scene.inspect_outline();
            #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
            if outline.is_some() {
                self.presentation.invalidate();
            }
            let result = if self
                .presentation
                .partial(buffer.age(), !stats.regions.is_empty())
            {
                let mut rects = Vec::with_capacity(stats.regions.len());
                for d in &stats.regions {
                    let [l, t, r, b] = d.edges();
                    let stride = w.get() as usize;
                    if !direct {
                        for j in t..b {
                            let row = j as usize * stride;
                            let span = row + l as usize..row + r as usize;
                            buffer[span.clone()].copy_from_slice(&self.scene.pixels()[span]);
                        }
                    }
                    rects.push(softbuffer::Rect {
                        x: l as u32,
                        y: t as u32,
                        width: r.abs_diff(l).try_into().unwrap(),
                        height: b.abs_diff(t).try_into().unwrap(),
                    });
                }
                // Some window systems pay a separate blit cost per rectangle.
                // The reused buffer already contains the unchanged gaps.
                if rects.len() > 4
                    && let Some(area) = stats.damage
                {
                    let [l, t, r, b] = area.edges();
                    rects.truncate(1);
                    rects[0] = softbuffer::Rect {
                        x: l as u32,
                        y: t as u32,
                        width: r.abs_diff(l).try_into().unwrap(),
                        height: b.abs_diff(t).try_into().unwrap(),
                    };
                }
                post = Instant::now();
                buffer.present_with_damage(&rects)
            } else {
                if !direct {
                    buffer.copy_from_slice(self.scene.pixels());
                }
                #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
                if let Some(edges) = outline {
                    for [left, top, right, bottom] in edges {
                        for y in top..bottom {
                            let start = y as usize * w.get() as usize;
                            buffer[start + left as usize..start + right as usize].fill(0x00caff);
                        }
                    }
                }
                post = Instant::now();
                buffer.present()
            };
            if let Err(e) = result {
                self.presentation.invalidate();
                return Err(e.to_string());
            }
            stats.swap_time = swap.elapsed();
            stats.copy_time = post.duration_since(swap);
            stats.post_time = stats.swap_time.saturating_sub(stats.copy_time);
            #[cfg(all(windows, feature = "vulkan"))]
            {
                stats.provisional = provisional;
                if provisional && !self.startup.pending() && !self.scene.defer_skia_gpu() {
                    // No worker notification remains. Schedule one handoff.
                    window.request_redraw();
                }
                if self.scene.defer_skia_gpu() {
                    self.scene.presented_skia_gpu_delay();
                }
            }
            self.presentation.presented();
            #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
            if outline.is_some() {
                self.presentation.invalidate();
            }
            stats
        };
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        {
            stats.gpu_fallback = reason;
        }
        let end = Instant::now();
        self.gate.presented(end);
        stats.queue_time = self.queued.map(|t| started.saturating_duration_since(t));
        stats.present_time = Some(end - started);
        stats.queued_latency = self.queued.take().map(|t| end.saturating_duration_since(t));
        #[cfg(feature = "accessibility")]
        if let Some(a) = &mut self.adapter {
            a.update_if_active(|| access::tree(&self.scene, &self.title));
        }
        #[cfg(windows)]
        self.targets.sync(&self.scene, window, &self.wake)?;
        self.sync_ime();
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        self.scene.inspect_presented(&stats, &self.wake, end);
        self.scene.capture_next = false;
        (self.callback)(&self.scene, &stats, &self.wake);
        Ok(())
    }
}
impl<F: FnMut(&Scene, &Stats, &Wake), G: FnMut(&mut Scene, Handle)> ApplicationHandler<Message>
    for Host<F, G>
{
    fn memory_warning(&mut self, _: &ActiveEventLoop) {
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "linux", target_os = "macos")
        ))]
        ruvis_skia::trim_program_cache();
        #[cfg(all(windows, feature = "vulkan"))]
        {
            self.startup.lease = None;
        }
        self.reclaim(Instant::now(), true);
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        let now = Instant::now();
        self.reclaim(now, false);
        if let Some(w) = &self.window {
            #[cfg(windows)]
            let pending = self.targets.poll(w);
            #[cfg(not(windows))]
            let pending: Option<Instant> = None;
            #[cfg(windows)]
            if self.targets.closing {
                if self.targets.ready() && self.wake.1.is_none() {
                    exit_before_wait(e);
                    return;
                }
                if let Some(t) = pending {
                    e.set_control_flow(ControlFlow::WaitUntil(t));
                }
                return;
            }
            if self.visibility.hidden() {
                self.scene.tick_timers(now);
                let next = self
                    .scene
                    .timer_deadline()
                    .into_iter()
                    .chain(self.visibility.deadline())
                    .chain(pending)
                    .min();
                e.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
                return;
            }
            let ticked = self.scene.tick(now) > 0;
            self.gate.pending |= self.scene.frame_pending();
            let (request, next) = self.gate.poll(now);
            if ticked || request {
                w.request_redraw();
            }
            let deadline = self
                .scene
                .deadline()
                .into_iter()
                .chain(next)
                .chain(pending)
                .min();
            e.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
        } else {
            e.set_control_flow(ControlFlow::Wait)
        }
    }
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(err) = self.open(e, None) {
                self.error = Some(err);
                e.exit()
            }
        }
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.visibility = Default::default();
        #[cfg(all(windows, feature = "vulkan"))]
        {
            self.startup.lease = None;
            self.scene.request_skia_gpu_reset();
        }
        #[cfg(feature = "accessibility")]
        {
            self.adapter = None;
        }
        self.ime_allowed = false;
        self.scene.dispatch(Input::Blur);
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        {
            self.gpu = Default::default();
        }
        self.surface = None;
        self.window = None;
    }
    fn user_event(&mut self, e: &ActiveEventLoop, msg: Message) {
        match msg {
            #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
            Message::Inspect(request) => {
                if request(&mut self.scene)
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            #[cfg(all(windows, feature = "vulkan"))]
            Message::SkiaGpuReady(prepared) => {
                self.startup
                    .ready(&self.scene, prepared.map(|d| std::rc::Rc::new(d.attach())));
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            #[cfg(feature = "accessibility")]
            Message::Access(event) => {
                if self.window.as_ref().map(|w| w.id()) != Some(event.window_id) {
                    return;
                }
                match event.window_event {
                    platform_access::WindowEvent::InitialTreeRequested => {
                        self.window.as_ref().unwrap().request_redraw()
                    }
                    platform_access::WindowEvent::ActionRequested(req) => {
                        if access::range_action(&mut self.scene, &req) {
                            self.sync_ime();
                            self.window.as_ref().unwrap().request_redraw();
                        } else if let Some(ev) = access::input(&self.scene, req) {
                            self.route(ev)
                        }
                    }
                    #[cfg(not(windows))]
                    _ => {}
                }
            }
            Message::Wheel(start, [x, y], [dx, dy]) => {
                if !self.scene.preview_wheel(
                    [x.into(), y.into()],
                    [dx, dy],
                    false,
                    self.input_modifiers(),
                ) && self.scene.wheel_pixels(x, y, dx, dy)
                {
                    self.queued = Some(self.queued.map_or(start, |old| old.min(start)));
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            Message::Input(start, event) => {
                self.queued = Some(self.queued.map_or(start, |old| old.min(start)));
                self.route(event);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            #[cfg(windows)]
            Message::Shell(_) | Message::ShellReply(_) => {}
            Message::Target(..)
            | Message::Open(..)
            | Message::QueryWindow
            | Message::RequestClose
            | Message::ResolveClose(..) => {}
            Message::Command(op) => {
                if let Some(w) = &self.window {
                    #[cfg(windows)]
                    let visibility =
                        matches!(op, WindowCommand::Visible(_) | WindowCommand::Minimize(_));
                    match &op {
                        WindowCommand::FrameLimits(pair) => self.frame_limits = *pair,
                        WindowCommand::Limits(..) => self.frame_limits = [None; 2],
                        _ => {}
                    }
                    let refresh = matches!(
                        op,
                        WindowCommand::Decorations(_)
                            | WindowCommand::Fullscreen(_)
                            | WindowCommand::Resizable(_)
                    );
                    op.apply(w);
                    if refresh && self.frame_limits != [None; 2] {
                        windows::apply_frame_limits(w, self.frame_limits);
                    }
                    #[cfg(windows)]
                    if visibility {
                        if w.is_visible() == Some(false) || w.is_minimized() == Some(true) {
                            self.targets.hide();
                        } else {
                            w.request_redraw();
                        }
                    }
                }
            }
            #[cfg(windows)]
            Message::SurfaceReleased => {
                if let Some(w) = &self.window {
                    self.targets.poll(w);
                    if self.targets.closing && self.targets.ready() && self.wake.1.is_none() {
                        e.exit();
                    }
                }
            }
            Message::Pick(job) => job.start(self.window.as_ref(), &mut self.picker_busy),
            Message::RequestRedraw => {
                if let Some(window) = &self.window {
                    window.request_redraw()
                }
            }
            Message::Close => self.request_close(e),
            Message::Resize(w, h) => {
                if let Some(window) = &self.window {
                    let _ = window.request_inner_size(client_size(
                        w as f32,
                        h as f32,
                        self.fixed_scale,
                    ));
                    window.request_redraw();
                }
            }
            Message::Pace(interval) => self.gate.interval = interval,
            Message::Update(batch) => match self.scene.apply(batch()) {
                Ok(()) => {
                    self.gate.pending = true;
                    if let Some(w) = &self.window
                        && self.gate.poll(Instant::now()).0
                    {
                        w.request_redraw()
                    }
                }
                Err(reason) => std::eprintln!("Ruvis rejected update: {reason:?}"),
            },
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().map(|w| w.id()) != Some(id) {
            return;
        }
        match &event {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_exact = Some([position.x, position.y])
            }
            WindowEvent::CursorLeft { .. } => self.cursor_exact = None,
            _ => {}
        }
        let origin = match &event {
            WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::KeyboardInput { .. }
            | WindowEvent::ModifiersChanged(_)
            | WindowEvent::Focused(_)
            | WindowEvent::Ime(_) => self
                .window
                .as_ref()
                .and_then(|w| w.inner_position().ok())
                .map(|p| [p.x, p.y]),
            _ => None,
        };
        self.scene.set_event_screen_origin(origin);
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        if matches!(
            event,
            WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. }
        ) && self.scene.inspect_motion(self.cursor_exact)
            && let Some(w) = &self.window
        {
            w.request_redraw();
        }
        self.dispatch_event(e, event);
        self.scene.set_event_screen_origin(None);
    }
}
impl<F: FnMut(&Scene, &Stats, &Wake), G: FnMut(&mut Scene, Handle)> Host<F, G> {
    fn dispatch_event(&mut self, e: &ActiveEventLoop, event: WindowEvent) {
        #[cfg(not(windows))]
        #[cfg(feature = "accessibility")]
        if let Some(a) = &mut self.adapter {
            a.process_event(self.window.as_ref().unwrap(), &event);
        }
        if self.scene.has_raw_input() && self.preview_mouse(&event) {
            self.window.as_ref().unwrap().request_redraw();
            return;
        }
        match event {
            WindowEvent::ThemeChanged(theme) => {
                self.scene.set_appearance(appearance(theme));
                self.window.as_ref().unwrap().request_redraw();
            }
            WindowEvent::Focused(false) => {
                self.modifiers = Default::default();
                self.scene.set_drag_modifiers(Default::default());
                self.route(Input::Blur);
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.scene.desktop_mouse(
                    crate::ui::PointerPhase::Move,
                    position.x.floor() as i32,
                    position.y.floor() as i32,
                ) {
                    self.cursor = Some((position.x.floor() as i32, position.y.floor() as i32));
                    self.window.as_ref().unwrap().request_redraw();
                    return;
                }
                let old = self.scene.interaction_flags().0;
                self.scene
                    .pointer_move(position.x.floor() as i32, position.y.floor() as i32);
                if self.scene.redraw_pending()
                    || self.scene.captured().is_some()
                    || self.scene.selecting_text()
                {
                    self.window.as_ref().unwrap().request_redraw();
                }
                if old
                    != self
                        .scene
                        .hit_test(position.x.floor() as i32, position.y.floor() as i32)
                {
                    self.window.as_ref().unwrap().request_redraw();
                }
                self.cursor = Some((position.x.floor() as i32, position.y.floor() as i32));
                #[cfg(feature = "text-input")]
                if self.scene.captured().is_some()
                    && self.scene.captured() == self.scene.focused()
                    && self.editing()
                {
                    self.scene.place_caret_at(
                        position.x.floor() as i32,
                        position.y.floor() as i32,
                        true,
                    );
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::Touch(t) => {
                use crate::ui::{Contact, PointerDevice, PointerPhase};
                use winit::event::TouchPhase;
                let phase = match t.phase {
                    TouchPhase::Started => PointerPhase::Start,
                    TouchPhase::Moved => PointerPhase::Move,
                    TouchPhase::Ended => PointerPhase::End,
                    TouchPhase::Cancelled => PointerPhase::Cancel,
                };
                let sample = Contact {
                    id: t.id,
                    device: PointerDevice::Touch,
                    phase,
                    position: [t.location.x, t.location.y],
                    pressure: t.force.map(|f| f.normalized().clamp(0., 1.) as f32),
                    tilt: None,
                };
                if self.scene.preview_pointer(
                    sample,
                    if phase == PointerPhase::Move { -1 } else { 0 },
                    self.input_modifiers(),
                ) {
                    if matches!(phase, PointerPhase::End | PointerPhase::Cancel)
                        && self.scene.contact(sample.id).is_some()
                    {
                        let _ = self.scene.dispatch_contact(Contact {
                            phase: PointerPhase::Cancel,
                            ..sample
                        });
                    }
                    self.window.as_ref().unwrap().request_redraw();
                    return;
                }
                if let Ok(Some(h)) = self.scene.dispatch_contact(sample)
                    && !self.scene.has_editor(h)
                {
                    (self.activate)(&mut self.scene, h)
                }
                self.sync_ime();
                self.window.as_ref().unwrap().request_redraw()
            }
            WindowEvent::DroppedFile(path) => {
                if let Some((x, y)) = self.cursor
                    && let Ok(o) =
                        crate::ui::DragOffer::new(crate::ui::Transfer::Files(std::vec![path]), None)
                {
                    self.scene.drop_offer(&o, [x, y]);
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let (Some((x, y)), Some(w)) = (self.cursor, &self.window) {
                    let moved = match delta {
                        winit::event::MouseScrollDelta::LineDelta(dx, dy) => {
                            self.scene
                                .wheel_xy(x, y, -f64::from(dx) * 36., -f64::from(dy) * 36.)
                        }
                        winit::event::MouseScrollDelta::PixelDelta(p) => {
                            self.scene.wheel_pixels(x, y, -p.x, -p.y)
                        }
                    };
                    if moved {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                self.scene.pointer_leave();
                self.window.as_ref().unwrap().request_redraw();
            }
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state: ElementState::Pressed,
                ..
            } => {
                if let Some((x, y)) = self.cursor
                    && let Some(h) = self.scene.hit_test(x, y)
                {
                    self.scene.gesture(h, crate::ui::Gesture::Context(x, y));
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let (x, y) = self.cursor.unwrap_or((-1, -1));
                if self.scene.desktop_mouse(
                    if state == ElementState::Pressed {
                        crate::ui::PointerPhase::Start
                    } else {
                        crate::ui::PointerPhase::End
                    },
                    x,
                    y,
                ) {
                    self.window.as_ref().unwrap().request_redraw();
                    return;
                }
                self.route_native(if state == ElementState::Pressed {
                    Input::Down(x, y)
                } else {
                    Input::Up(x, y)
                });
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
                self.scene.set_drag_modifiers(self.input_modifiers());
            }
            #[cfg(feature = "text-input")]
            WindowEvent::Ime(event) => self.ime(event),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => self.key(event),
            WindowEvent::CloseRequested => self.request_close(e),
            WindowEvent::Occluded(hidden) => {
                self.visibility.occluded = hidden;
                self.visibility.resample |= !hidden;
                self.visibility.minimize(
                    self.window.as_ref().unwrap().is_minimized() == Some(true),
                    Instant::now(),
                );
                self.presentation.invalidate();
                if hidden {
                    #[cfg(windows)]
                    self.targets.hide();
                } else {
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if matches!(event, WindowEvent::ScaleFactorChanged { .. })
                    && self.frame_limits != [None; 2]
                {
                    windows::apply_frame_limits(self.window.as_ref().unwrap(), self.frame_limits);
                }
                self.presentation.invalidate();
                let w = self.window.as_ref().unwrap();
                let size = w.inner_size();
                let minimized =
                    size.width == 0 || size.height == 0 || w.is_minimized() == Some(true);
                self.visibility.minimize(minimized, Instant::now());
                #[cfg(windows)]
                if minimized {
                    self.targets.hide();
                }
                self.window.as_ref().unwrap().request_redraw()
            }
            WindowEvent::RedrawRequested => {
                if let Err(err) = self.draw() {
                    self.error = Some(err);
                    self.request_close(e)
                }
            }
            _ => {}
        }
        self.update_cursor(e);
    }
}
/// Optional Windows prewarm started before constructing the first scene.
/// Consume on the event thread. Do not open another Skia GPU renderer while
/// preparation is outstanding. Dropping the ticket abandons the result,
/// but cannot interrupt an in-flight driver call.
#[cfg(all(windows, feature = "vulkan"))]
#[must_use]
#[derive(Default)]
pub struct SkiaGpuStartup(Option<startup::Preparation>);

#[cfg(all(windows, feature = "vulkan"))]
impl SkiaGpuStartup {
    /// Start a worker for the requested adapter and optional effect pipeline.
    /// If thread creation fails, normal desktop startup remains available.
    pub fn begin(adapter: Option<u64>, effects: bool) -> Self {
        Self(startup::Preparation::start(adapter, effects))
    }

    /// Run the window. The scene still selects the backend and adapter.
    /// An unmatched display is discarded before a different adapter opens.
    pub fn run_interactive(
        self,
        title: &str,
        scene: Scene,
        activate: impl FnMut(&mut Scene, Handle),
        on_present: impl FnMut(&Scene, &Stats, &Wake),
    ) -> Result<(), String> {
        run_frame_loop(title, scene, None, activate, |_| {}, on_present, self.0)
    }
}

/// Run one native window on the main thread. The callback follows a successful presentation.
pub fn run(
    title: &str,
    scene: Scene,
    on_present: impl FnMut(&Scene, &Stats, &Wake),
) -> Result<(), String> {
    run_interactive(title, scene, |_, _| {}, on_present)
}
/// Run a native window and handle activations synchronously on the UI thread.
pub fn run_interactive(
    title: &str,
    scene: Scene,
    activate: impl FnMut(&mut Scene, Handle),
    on_present: impl FnMut(&Scene, &Stats, &Wake),
) -> Result<(), String> {
    run_with_frame(title, scene, activate, |_| {}, on_present)
}

/// Run a native window with a UI-thread callback after resizing and before
/// rendering each requested frame. The callback may inspect committed input
/// and update the scene. It does not schedule further frames on its own.
pub fn run_with_frame(
    title: &str,
    scene: Scene,
    activate: impl FnMut(&mut Scene, Handle),
    before_render: impl FnMut(&mut Scene) + 'static,
    on_present: impl FnMut(&Scene, &Stats, &Wake),
) -> Result<(), String> {
    run_frame_loop(
        title,
        scene,
        None,
        activate,
        before_render,
        on_present,
        #[cfg(all(windows, feature = "vulkan"))]
        None,
    )
}
/// Run a single window at a fixed number of physical pixels per logical unit.
/// The client size and pixel wheel deltas use this scale independently of
/// monitor DPI. Use run_with_frame to follow the system automatically.
pub fn run_with_frame_at_scale(
    title: &str,
    scene: Scene,
    scale: f32,
    activate: impl FnMut(&mut Scene, Handle),
    before_render: impl FnMut(&mut Scene) + 'static,
    on_present: impl FnMut(&Scene, &Stats, &Wake),
) -> Result<(), String> {
    if !(0.1..=16.).contains(&scale) {
        return Err("Invalid content scale".into());
    }
    run_frame_loop(
        title,
        scene,
        Some(scale),
        activate,
        before_render,
        on_present,
        #[cfg(all(windows, feature = "vulkan"))]
        None,
    )
}
fn run_frame_loop(
    title: &str,
    scene: Scene,
    fixed_scale: Option<f32>,
    activate: impl FnMut(&mut Scene, Handle),
    before_render: impl FnMut(&mut Scene) + 'static,
    on_present: impl FnMut(&Scene, &Stats, &Wake),
    #[cfg(all(windows, feature = "vulkan"))] early: Option<startup::Preparation>,
) -> Result<(), String> {
    let mut scene = scene;
    #[cfg(all(windows, feature = "vulkan"))]
    let preparation = early.or_else(|| startup::Preparation::begin([&scene]));
    scene.warm_fonts();
    let mut builder = EventLoop::<Message>::with_user_event();
    #[cfg(all(windows, test))]
    winit::platform::windows::EventLoopBuilderExtWindows::with_any_thread(&mut builder, true);
    let events = builder.build().map_err(|e| e.to_string())?;
    events.set_control_flow(ControlFlow::Wait);
    let mut host = Host {
        #[cfg(all(windows, feature = "vulkan"))]
        startup: preparation
            .map(|p| p.attach(events.create_proxy()))
            .unwrap_or_default(),
        fixed_scale,
        decorated: true,
        transparent: false,
        owner: None,
        modal: false,
        queued: None,
        gate: Default::default(),
        #[cfg(feature = "accessibility")]
        adapter: None,
        activate,
        last_cursor: None,
        cursor: None,
        cursor_exact: None,
        modifiers: Default::default(),
        #[cfg(feature = "clipboard")]
        clipboard: None,
        ime_allowed: false,
        title: title.into(),
        scene,
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        gpu: Default::default(),
        #[cfg(windows)]
        targets: Default::default(),
        visibility: Default::default(),
        presentation: SoftwarePresentation::default(),
        surface: None,
        initially_visible: true,
        frame_limits: [None; 2],
        window: None,
        wake: Wake(events.create_proxy(), None),
        picker_busy: Default::default(),
        before_render: Box::new(before_render),
        callback: on_present,
        error: None,
    };
    events.run_app(&mut host).map_err(|e| e.to_string())?;
    host.error.map_or(Ok(()), Err)
}

fn appearance(t: winit::window::Theme) -> crate::ui::Appearance {
    match t {
        winit::window::Theme::Light => crate::ui::Appearance::Light,
        winit::window::Theme::Dark => crate::ui::Appearance::Dark,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_selection_schedules_paint_without_a_focus_or_layout_change() {
        use crate::ui::{GridRange, VirtualGrid, Visual, taffy::prelude::*};

        for scale in [1., 1.25, 2.] {
            let point = |v: usize| (v as f32 * scale) as i32;
            let width = point(600) as u32;
            let height = point(192) as u32;
            let mut scene = Scene::new(width, height, scale).unwrap();
            let grid = scene
                .append(
                    scene.root(),
                    Style {
                        size: Size {
                            width: percent(1.),
                            height: percent(1.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            let mut config = VirtualGrid::new(1_000_000, 100, 32., 120.).unwrap();
            config.headers = [1, 1];
            config.frozen = [1, 1];
            scene
                .virtual_grid(grid, "Grid", config, |[r, c]| format!("{r}/{c}"))
                .unwrap();
            scene.render().unwrap();
            let [a, b, c, y] = [185, 305, 425, 48].map(point);
            let pixel = |s: &Scene, x: i32| s.pixels()[y as usize * width as usize + x as usize];
            scene.pointer_move(a, y);
            scene.dispatch(Input::Down(a, y));
            scene.dispatch(Input::Up(a, y));
            scene.render().unwrap();
            assert_eq!(pixel(&scene, a), 0xcfe6ff);
            let flags = scene.interaction_flags();
            scene.pointer_move(b, y);
            assert!(!scene.redraw_pending());
            scene.dispatch(Input::Down(b, y));
            assert_eq!(scene.focused(), Some(grid));
            assert_eq!(scene.interaction_flags(), flags);
            assert!(scene.captured().is_none());
            assert_eq!(scene.grid_selection(grid).unwrap().start, [1, 2]);
            assert!(!scene.dirty.pending());
            assert!(scene.redraw_pending(), "a second press needs a frame");
            let frame = scene.render().unwrap();
            assert_eq!(frame.layout_passes, 0);
            let [left, _, right, _] = frame.damage.unwrap().edges();
            assert!(right - left < width as i32);
            assert_eq!(pixel(&scene, a), 0xffffff);
            assert_eq!(pixel(&scene, b), 0xcfe6ff);
            assert!(!scene.redraw_pending());
            scene.pointer_move(c, y);
            assert!(
                scene.redraw_pending(),
                "dragging within one grid needs a frame"
            );
            assert_eq!(scene.render().unwrap().layout_passes, 0);
            assert_eq!(pixel(&scene, c), 0xcfe6ff);
            scene.dispatch(Input::Up(c, y));
            assert_eq!(
                scene.grid_selection(grid),
                Some(GridRange {
                    start: [1, 2],
                    end: [2, 4]
                })
            );
            assert!(!scene.redraw_pending());
            let partial = scene.pixels().to_vec();
            // Recreate the backing damage at the same final size.
            scene.resize(width + 1, height, scale).unwrap();
            scene.resize(width, height, scale).unwrap();
            assert_eq!(
                scene.render().unwrap().damage.unwrap().edges(),
                [0, 0, width as i32, height as i32]
            );
            assert!(scene.pixels() == partial);
        }
    }

    #[test]
    fn retention_deadlines_are_local_and_cancel_on_restore() {
        let mut a = Visibility::default();
        let mut b = Visibility::default();
        let start = Instant::now();
        a.occluded = true;
        assert!(a.hidden());
        assert_eq!(a.deadline(), None);
        assert_eq!(a.reclaim(start, true), (false, false));
        a.occluded = false;
        a.minimize(true, start);
        a.minimize(true, start + Duration::from_secs(2));
        let release = start + Visibility::BUFFER;
        assert_eq!(a.deadline(), Some(release));
        assert_eq!(
            a.reclaim(release - Duration::from_nanos(1), false),
            (false, false)
        );
        assert_eq!(a.reclaim(release, false), (true, false));
        assert_eq!(a.deadline(), Some(start + Visibility::CACHES));
        assert_eq!(b.deadline(), None);
        a.minimize(false, release);
        assert_eq!(a.reclaim(start + Visibility::CACHES, false), (false, false));
        assert!(a.resample && !a.hidden());
        b.minimize(true, start);
        assert_eq!(b.reclaim(start + Visibility::CACHES, false), (true, true));
        assert_eq!(b.deadline(), None);
        assert_eq!(b.reclaim(start + Visibility::CACHES, true), (false, false));
        a.minimize(true, release);
        assert_eq!(a.reclaim(release, true), (true, true));
        assert_eq!(a.deadline(), None);
    }
    #[test]
    fn background_timers_survive_without_animation_wakes() {
        use std::{cell::Cell, rc::Rc};
        let mut scene = Scene::new(300, 200, 1.).unwrap();
        let start = Instant::now();
        scene.set_clock_time(Some(start));
        let elapsed = Rc::new(Cell::new(0.));
        let out = elapsed.clone();
        scene
            .animate(scene.root(), Duration::from_secs(2), move |_, _, p| {
                out.set(p)
            })
            .unwrap();
        let fired = Rc::new(Cell::new(false));
        let mark = fired.clone();
        scene
            .timer(scene.root(), Duration::from_secs(1), false, move |_, _| {
                mark.set(true)
            })
            .unwrap();
        let due = start + Duration::from_secs(1);
        assert_eq!(scene.timer_deadline(), Some(due));
        scene.tick_timers(due);
        assert!(fired.get());
        assert_eq!(elapsed.get(), 0.);
        assert_eq!(scene.timer_deadline(), None);
        scene.tick(due);
        assert_eq!(elapsed.get(), 0.5);
    }
    #[test]
    fn restored_surface_requires_one_successful_full_present() {
        let mut presentation = SoftwarePresentation::default();
        assert!(!presentation.partial(1, true));
        for _ in 0..8 {
            presentation.presented();
            assert!(presentation.partial(1, true));
            assert!(!presentation.partial(0, true));
            assert!(!presentation.partial(2, true));
            assert!(!presentation.partial(1, false));
            presentation.invalidate();
            // Minimized, skipped and failed frames cannot clear the invalidation.
            assert!(!presentation.partial(1, true));
            assert!(!presentation.partial(1, true));
        }
    }
    #[test]
    fn content_scale_is_independent_of_monitor_scale() {
        let size = |scale| client_size(800., 600., scale).to_physical::<u32>(1.25);
        assert_eq!(size(None), winit::dpi::PhysicalSize::new(1000, 750));
        assert_eq!(size(Some(1.)), winit::dpi::PhysicalSize::new(800, 600));
        assert_eq!(size(Some(1.5)), winit::dpi::PhysicalSize::new(1200, 900));
        for invalid in [0., -1., f32::NAN, f32::INFINITY, 17.] {
            let result = run_with_frame_at_scale(
                "Scale",
                Scene::new(10, 10, 1.).unwrap(),
                invalid,
                |_, _| {},
                |_| {},
                |_, _, _| {},
            );
            assert!(result.is_err());
        }
    }
    #[test]
    fn burst_updates_share_a_request_and_stop_waking_when_idle() {
        let mut gate = FrameGate::default();
        let start = Instant::now();
        assert_eq!(gate.poll(start), (false, None));
        gate.pending = true;
        assert_eq!(gate.poll(start), (true, None));
        gate.pending = true;
        assert_eq!(gate.poll(start), (false, None));
        gate.presented(start);
        gate.interval = Duration::from_millis(20);
        gate.pending = true;
        let deadline = start + gate.interval;
        assert_eq!(gate.poll(start), (false, Some(deadline)));
        assert_eq!(gate.poll(deadline), (true, None));
        gate.presented(deadline);
        assert_eq!(gate.poll(deadline), (false, None));
        gate.pending = true;
        gate.presented(deadline);
        assert_eq!(gate.poll(deadline), (false, None));
    }
}
