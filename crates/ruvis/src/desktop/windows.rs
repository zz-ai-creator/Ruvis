use super::*;
use winit::window::WindowAttributes;
/// Native operation dispatched on the event loop.
pub enum WindowCommand {
    /// Begin a system drag during a pointer press.
    Drag,
    /// Physical outer frame origin and/or dimensions. Windows only.
    Frame(Option<[i32; 2]>, Option<[u32; 2]>),
    /// Change the window title.
    Title(String),
    /// Toggle decorations.
    Decorations(bool),
    /// Request minimization or restoration.
    Minimize(bool),
    /// Request maximization or restoration.
    Maximize(bool),
    /// Request keyboard focus.
    Focus,
    /// Show or hide.
    Visible(bool),
    /// Switch borderless fullscreen on the current monitor.
    Fullscreen(bool),
    /// Place the outer frame on a monitor by enumeration index and logical offset.
    Monitor(usize, [i32; 2]),
    /// Set logical client size constraints. Invalid or inverted limits are ignored.
    Limits(Option<[u32; 2]>, Option<[u32; 2]>),
    /// Enable native interactive resizing.
    Resizable(bool),
    /// Logical outer frame constraints (minimum, maximum).
    FrameLimits([Option<[u32; 2]>; 2]),
    /// Toggle native topmost level.
    Topmost(bool),
    /// Toggle taskbar exclusion.
    SkipTaskbar(bool),
    /// 32x32 straight RGBA8.
    Icon(Vec<u8>),
}
impl WindowCommand {
    pub(super) fn supported(&self) -> bool {
        let c = capabilities();
        match self {
            Self::Frame(..) => c.frame,
            Self::FrameLimits([min, max]) => {
                c.frame
                    && min.iter().chain(max).all(|s| !s.contains(&0))
                    && min
                        .zip(*max)
                        .is_none_or(|(a, b)| a[0] <= b[0] && a[1] <= b[1])
            }
            Self::Topmost(_) => c.topmost,
            Self::SkipTaskbar(_) => c.taskbar,
            Self::Icon(p) => c.icon && p.len() == 4096,
            _ => true,
        }
    }
    pub(super) fn apply(self, w: &Window) {
        match self {
            Self::Topmost(on) => {
                use winit::window::WindowLevel;
                w.set_window_level(if on {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                });
            }
            #[cfg(windows)]
            Self::SkipTaskbar(on) => {
                use winit::platform::windows::WindowExtWindows;
                w.set_skip_taskbar(on);
            }
            #[cfg(not(windows))]
            Self::SkipTaskbar(_) => {}
            Self::Icon(p) => {
                if let Ok(icon) = winit::window::Icon::from_rgba(p, 32, 32) {
                    w.set_window_icon(Some(icon));
                }
            }
            Self::FrameLimits(pair) => apply_frame_limits(w, pair),
            Self::Drag => {
                let _ = w.drag_window();
            }
            #[cfg(windows)]
            Self::Frame(p, s) => ruvis_surface_win::set_frame(w, p, s),
            #[cfg(not(windows))]
            Self::Frame(..) => unreachable!("rejected by Wake::command"),
            Self::Title(s) => w.set_title(&s),
            Self::Decorations(b) => w.set_decorations(b),
            Self::Minimize(b) => w.set_minimized(b),
            Self::Maximize(b) => w.set_maximized(b),
            Self::Focus => w.focus_window(),
            Self::Visible(b) => w.set_visible(b),
            Self::Fullscreen(on) => w.set_fullscreen(
                on.then(|| winit::window::Fullscreen::Borderless(w.current_monitor())),
            ),
            Self::Resizable(on) => w.set_resizable(on),
            Self::Monitor(index, [x, y]) => {
                if let Some(m) = w.available_monitors().nth(index) {
                    let p = m.position();
                    let k = m.scale_factor();
                    w.set_outer_position(winit::dpi::PhysicalPosition::new(
                        p.x.saturating_add((x as f64 * k).round() as i32),
                        p.y.saturating_add((y as f64 * k).round() as i32),
                    ));
                }
            }
            Self::Limits(min, max) => {
                if min.into_iter().chain(max).flatten().any(|v| v == 0)
                    || min
                        .zip(max)
                        .is_some_and(|(a, b)| a[0] > b[0] || a[1] > b[1])
                {
                    return;
                }
                let size = |[w, h]: [u32; 2]| LogicalSize::new(w, h);
                w.set_min_inner_size(None::<LogicalSize<u32>>);
                w.set_max_inner_size(max.map(size));
                w.set_min_inner_size(min.map(size));
            }
        }
    }
}
fn client_limit(size: [u32; 2], scale: f64, outer: [u32; 2], inner: [u32; 2]) -> [u32; 2] {
    std::array::from_fn(|i| {
        ((f64::from(size[i]) * scale).round() as u32)
            .saturating_sub(outer[i].saturating_sub(inner[i]))
            .max(1)
    })
}
pub(super) fn apply_frame_limits(w: &Window, pair: [Option<[u32; 2]>; 2]) {
    use winit::dpi::PhysicalSize;
    #[cfg(windows)]
    let insets = ruvis_surface_win::frame_insets(w, w.is_decorated());
    #[cfg(not(windows))]
    let insets: Option<[u32; 2]> = None;
    let (outer, inner) = insets
        .map(|v| (v, [0; 2]))
        .unwrap_or_else(|| (w.outer_size().into(), w.inner_size().into()));
    let [min, max] = pair.map(|size| {
        size.map(|s| PhysicalSize::<u32>::from(client_limit(s, w.scale_factor(), outer, inner)))
    });
    w.set_min_inner_size(None::<PhysicalSize<u32>>);
    w.set_max_inner_size(max);
    w.set_min_inner_size(min);
}
#[cfg(windows)]
#[test]
#[ignore = "Requires an interactive Windows desktop and a dedicated event loop"]
#[allow(deprecated)]
fn native_frame_controls() {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    let events = EventLoop::builder().with_any_thread(true).build().unwrap();
    let w = events
        .create_window(WindowAttributes::default().with_visible(false))
        .unwrap();
    WindowCommand::Title("Window 测试".into()).apply(&w);
    assert_eq!(w.title(), "Window 测试");
    for flag in [false, true] {
        WindowCommand::Resizable(flag).apply(&w);
        assert_eq!(w.is_resizable(), flag);
        WindowCommand::Topmost(flag).apply(&w);
        assert_eq!(ruvis_surface_win::is_topmost(&w), Some(flag));
        assert!(ruvis_surface_win::frame_insets(&w, true).is_some());
        WindowCommand::FrameLimits([Some([300, 200]), Some([900, 600])]).apply(&w);
        WindowCommand::SkipTaskbar(flag).apply(&w);
    }
    WindowCommand::Icon(vec![255; 4096]).apply(&w);
    WindowCommand::FrameLimits([None; 2]).apply(&w);
}
#[test]
fn frame_constraints_follow_dpi_and_decorations() {
    assert_eq!(
        client_limit([400, 300], 1.5, [620, 490], [600, 450]),
        [580, 410]
    );
    assert_eq!(
        client_limit([400, 300], 2., [820, 640], [800, 600]),
        [780, 560]
    );
    assert_eq!(client_limit([1, 1], 1., [20, 30], [10, 10]), [1, 1]);
}
pub(super) fn owned(attrs: WindowAttributes, parent: Option<&Window>) -> WindowAttributes {
    #[cfg(target_os = "windows")]
    if let Some(p) = parent {
        use winit::{
            platform::windows::WindowAttributesExtWindows,
            raw_window_handle::{HasWindowHandle, RawWindowHandle},
        };
        if let Ok(raw) = p.window_handle()
            && let RawWindowHandle::Win32(handle) = raw.as_raw()
        {
            return attrs.with_owner_window(handle.hwnd.get());
        }
    }
    let _ = parent;
    attrs
}
type Present = Box<dyn FnMut(&Scene, &Stats, &Wake)>;
type Action = Box<dyn FnMut(&mut Scene, Handle)>;
type Client = Host<Present, Action>;
/// Independently owned scene and callbacks on a shared desktop loop.
pub struct WindowSpec {
    /// Window caption.
    pub title: String,
    /// Initial scene and logical client size.
    pub scene: Scene,
    /// Earlier window index. Closing an owner closes its descendants.
    pub owner: Option<usize>,
    /// Block interaction with the owner.
    pub modal: bool,
    /// Native title bar and border.
    pub decorated: bool,
    /// Show on creation. Hidden windows still receive their first presentation.
    pub initially_visible: bool,
    /// Request a transparent native window. The software buffer still supplies RGB.
    pub transparent: bool,
    /// Synchronous activation handler.
    pub activate: Action,
    /// Apply changes before drawing.
    pub before_render: Box<dyn FnMut(&mut Scene)>,
    /// Successful presentation and window-specific wake handle.
    pub presented: Present,
}
impl WindowSpec {
    /// Create a decorated independent window.
    pub fn new(title: impl Into<String>, scene: Scene) -> Self {
        Self {
            title: title.into(),
            scene,
            owner: None,
            modal: false,
            initially_visible: true,
            decorated: true,
            transparent: false,
            activate: Box::new(|_, _| {}),
            before_render: Box::new(|_| {}),
            presented: Box::new(|_, _, _| {}),
        }
    }
}
mod events;
pub use events::{CloseDecision, DesktopEvent, MonitorInfo, WindowState};
struct Windows {
    #[cfg(all(windows, feature = "vulkan"))]
    startup: startup::Startup,
    #[cfg(all(windows, feature = "vulkan"))]
    spare: startup::Idle<ruvis_skia::DisplayLease>,
    events: events::Events,
    // Source, destination and the last destination-local physical point.
    transfer: Option<(usize, usize, [i32; 2], u64)>,
    clients: Vec<Option<Client>>,
    error: Option<String>,
}
#[cfg(windows)]
impl Drop for Windows {
    fn drop(&mut self) {
        for w in self
            .clients
            .iter()
            .flatten()
            .filter_map(|c| c.window.as_ref())
        {
            ruvis_surface_win::shell::detach(w.as_ref());
        }
    }
}
impl Windows {
    /// A software controller can open its first GPU window long after launch.
    /// Prefer a live display over a worker. Skia GPU reserves the whole event thread,
    /// so siblings that switch backend during preparation must also see pending.
    #[cfg(all(windows, feature = "vulkan"))]
    fn prepare_child(&mut self, scene: &Scene, proxy: &EventLoopProxy<Message>) {
        if !scene.software_start_allowed()
            || !matches!(scene.startup_skia_gpu(), Some((_, _, true)))
            || self.startup.pending()
        {
            return;
        }
        if self.spare.expire(Instant::now()).is_some()
            || self.clients.iter().flatten().any(|c| {
                c.gpu.has_display()
                    || c.startup.lease.is_some()
                    || c.scene.startup_skia_gpu().is_some()
            })
        {
            return;
        }
        if let Some(prep) = startup::Preparation::begin([scene]) {
            self.startup = prep.attach(proxy.clone());
            for c in self.clients.iter_mut().flatten() {
                c.startup = self.startup.clone();
            }
        }
    }

    fn blocked(&self, i: usize) -> bool {
        self.clients
            .iter()
            .flatten()
            .any(|c| c.modal && c.owner == Some(i))
    }
    fn modality(&self) {
        #[cfg(target_os = "windows")]
        for (i, c) in self.clients.iter().enumerate() {
            use winit::platform::windows::WindowExtWindows;
            if let Some(w) = c.as_ref().and_then(|c| c.window.as_ref()) {
                w.set_enable(!self.blocked(i))
            }
        }
    }
    fn clear_transfer(&mut self) {
        if let Some((_, dest, _, _)) = self.transfer.take()
            && let Some(c) = &mut self.clients[dest]
        {
            c.scene.drag_leave();
            if let Some(w) = &c.window {
                w.request_redraw()
            }
        }
    }
    fn forward_drag(&mut self, i: usize, position: winit::dpi::PhysicalPosition<f64>) {
        let Some(src) = self
            .clients
            .iter()
            .position(|c| c.as_ref().is_some_and(|c| c.scene.drag_offer().is_some()))
        else {
            if self.transfer.is_some() {
                self.clear_transfer()
            }
            return;
        };
        let offer = self.clients[src]
            .as_ref()
            .unwrap()
            .scene
            .drag_offer()
            .unwrap()
            .clone();
        {
            let p = [position.x.floor() as i32, position.y.floor() as i32];
            let destination = if src != i {
                Some((i, p))
            } else {
                self.clients[i]
                    .as_ref()
                    .and_then(|c| c.window.as_ref())
                    .and_then(|w| {
                        let size = w.inner_size();
                        if (0..size.width as i32).contains(&p[0])
                            && (0..size.height as i32).contains(&p[1])
                        {
                            return None;
                        }
                        let origin = w.inner_position().ok()?;
                        self.clients.iter().enumerate().rev().find_map(|(k, c)| {
                            if k == src || self.blocked(k) {
                                return None;
                            }
                            let win = c.as_ref()?.window.as_ref()?;
                            if win.is_visible() == Some(false) || win.is_minimized() == Some(true) {
                                return None;
                            }
                            let o = win.inner_position().ok()?;
                            let sz = win.inner_size();
                            let x = p[0] as i64 + origin.x as i64 - o.x as i64;
                            let y = p[1] as i64 + origin.y as i64 - o.y as i64;
                            ((0..sz.width as i64).contains(&x)
                                && (0..sz.height as i64).contains(&y))
                            .then_some((k, [x as i32, y as i32]))
                        })
                    })
            };
            let generation = self.clients[src].as_ref().unwrap().scene.drag_generation();
            if self.transfer.map(|t| (t.0, t.1, t.3)) != destination.map(|v| (src, v.0, generation))
            {
                self.clear_transfer()
            }
            if let Some((k, point)) = destination {
                let modifiers = self.clients[i].as_ref().unwrap().input_modifiers();
                if i != src {
                    let origin = |k: usize| {
                        self.clients[k]
                            .as_ref()?
                            .window
                            .as_ref()?
                            .inner_position()
                            .ok()
                    };
                    let source_point = origin(i).zip(origin(src)).map(|(from, to)| {
                        [
                            p[0].saturating_add(from.x).saturating_sub(to.x),
                            p[1].saturating_add(from.y).saturating_sub(to.y),
                        ]
                    });
                    if !self.clients[src]
                        .as_mut()
                        .unwrap()
                        .scene
                        .move_drag_source(source_point, modifiers)
                    {
                        self.clear_transfer();
                        let c = self.clients[src].as_mut().unwrap();
                        c.scene.cancel_drag();
                        if let Some(w) = &c.window {
                            w.request_redraw();
                        }
                        return;
                    }
                }
                self.clients[src].as_mut().unwrap().scene.drag_leave();
                let c = self.clients[k].as_mut().unwrap();
                c.scene.set_drag_modifiers(modifiers);
                c.scene.drag_over(&offer, point);
                c.scene.set_drag_modifiers(c.input_modifiers());
                if let Some(w) = &c.window {
                    w.request_redraw()
                }
                self.transfer = Some((src, k, point, generation));
            }
        }
    }
    fn close(&mut self, i: usize) {
        if self.transfer.is_some_and(|(a, b, _, _)| a == i || b == i) {
            self.clear_transfer()
        }
        for k in i + 1..self.clients.len() {
            if self.clients[k].as_ref().is_some_and(|c| c.owner == Some(i)) {
                self.close(k)
            }
        }
        #[cfg(windows)]
        if let Some(c) = self.clients[i].as_mut() {
            if let Some(w) = c.window.as_ref() {
                ruvis_surface_win::shell::detach(w.as_ref());
            }
            c.targets.close();
            if !c.targets.ready() || self.clients.iter().flatten().any(|p| p.owner == Some(i)) {
                return;
            }
        }
        if let Some(mut c) = self.clients[i].take() {
            c.scene.cancel_drag();
            #[cfg(all(windows, feature = "vulkan"))]
            if let Some(lease) = c.gpu.retain_display(&c.scene) {
                self.spare.insert(lease);
            }
            let parent = c.owner;
            let wake = c.wake.clone();
            drop(c);
            self.events.closed(i, &wake);
            self.modality();
            if let Some(k) = parent {
                self.observe(k, false);
            }
            if let Some(k) = parent
                && !self.blocked(k)
                && let Some(w) = self.clients[k].as_ref().and_then(|p| p.window.as_ref())
            {
                w.focus_window()
            }
        }
    }
    fn index(&self, id: WindowId) -> Option<usize> {
        self.clients.iter().position(|c| {
            c.as_ref()
                .and_then(|h| h.window.as_ref())
                .is_some_and(|w| w.id() == id)
        })
    }
}
impl ApplicationHandler<Message> for Windows {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        let mut hidden = Vec::new();
        for i in 0..self.clients.len() {
            let (parents, tail) = self.clients.split_at_mut(i);
            if let Some(c) = &mut tail[0]
                && c.window.is_none()
            {
                let owner = c.owner.and_then(|p| parents[p].as_ref()?.window.as_deref());
                if !c.initially_visible {
                    if !capabilities().hidden_frame || c.modal {
                        self.error = Some("unsupported hidden window configuration".into());
                        e.exit();
                        return;
                    }
                    hidden.push(i);
                }
                if let Err(err) = c.open(e, owner) {
                    self.error = Some(err);
                    e.exit();
                    return;
                }
            }
        }
        self.modality();
        if self.events.handler.is_some() {
            for i in 0..self.clients.len() {
                self.observe(i, false);
            }
        }
        // Hidden HWNDs need not receive WM_PAINT. Deliver Opened first, then
        // use the normal presentation path exactly once without showing them.
        for i in hidden {
            if let Some(c) = &mut self.clients[i]
                && let Err(err) = c.draw()
            {
                self.error = Some(err);
                e.exit();
                return;
            }
        }
    }
    fn suspended(&mut self, e: &ActiveEventLoop) {
        #[cfg(all(windows, feature = "vulkan"))]
        {
            self.spare.0.clear();
        }
        for c in self.clients.iter_mut().rev().flatten() {
            c.suspended(e)
        }
    }
    fn user_event(&mut self, e: &ActiveEventLoop, m: Message) {
        let (i, msg) = match m {
            #[cfg(all(windows, feature = "vulkan"))]
            Message::SkiaGpuReady(prepared) => {
                self.startup = Default::default();
                let lease = prepared.map(|d| std::rc::Rc::new(d.attach()));
                for c in self.clients.iter_mut().flatten() {
                    c.startup.ready(&c.scene, lease.clone());
                    if !c.initially_visible && c.gate.last.is_none() && c.window.is_some() {
                        if let Err(err) = c.draw() {
                            self.error = Some(err);
                            e.exit();
                            return;
                        }
                        continue;
                    }
                    if c.scene.startup_skia_gpu().is_some()
                        && let Some(w) = &c.window
                    {
                        w.request_redraw();
                    }
                }
                return;
            }
            Message::Target(i, m) => (i, *m),
            #[cfg(feature = "accessibility")]
            Message::Access(a) => {
                let Some(i) = self.index(a.window_id) else {
                    return;
                };
                (i, Message::Access(a))
            }
            _ => return,
        };
        if let Message::Open(make, owned, modal) = msg {
            let Some(sender) = self.clients.get(i).and_then(Option::as_ref) else {
                return;
            };
            #[cfg(windows)]
            if sender.targets.closing {
                return;
            }
            let proxy = sender.wake.0.clone();
            let mut spec = make();
            spec.owner = owned.then_some(i);
            spec.modal = modal;
            #[cfg(all(windows, feature = "vulkan"))]
            self.prepare_child(&spec.scene, &proxy);
            #[cfg(all(windows, feature = "vulkan"))]
            let startup = {
                let mut startup = self.startup.clone();
                if !startup.pending()
                    && !spec.scene.skia_gpu_reset
                    && let Some((adapter, _, _)) = spec.scene.startup_skia_gpu()
                {
                    startup.lease = self
                        .clients
                        .iter()
                        .flatten()
                        .filter(|c| !c.scene.skia_gpu_reset)
                        .find_map(|c| c.gpu.share_display(adapter))
                        .map(std::rc::Rc::new);
                    startup.retained = startup.lease.as_ref().map(|_| adapter);
                }
                startup
            };
            let id = self.clients.len();
            self.clients.push(Some(make_client(
                id,
                spec,
                proxy,
                #[cfg(all(windows, feature = "vulkan"))]
                startup,
            )));
            self.resumed(e);
            return;
        }
        match msg {
            Message::Close => {
                self.close(i);
                return;
            }
            Message::RequestClose => {
                if !self.blocked(i) {
                    self.intercept(i);
                }
                return;
            }
            Message::ResolveClose(request, allow) => {
                if self.events.resolve(i, request) && allow {
                    self.close(i);
                }
                return;
            }
            #[cfg(windows)]
            Message::Shell(cmd) => {
                if let Some(client) = &self.clients[i]
                    && !client.targets.closing
                    && let Some(w) = client.window.as_ref()
                {
                    let wake = client.wake.clone();
                    let post = std::sync::Arc::new(move |ev| {
                        wake.send(Message::ShellReply(ev));
                    });
                    if self.blocked(i) && matches!(cmd, ShellCommand::Popup(_)) {
                        post(ShellEvent::PopupFailed(None));
                    } else {
                        ruvis_surface_win::shell::apply(w.as_ref(), cmd, post);
                    }
                }
                return;
            }
            #[cfg(windows)]
            Message::ShellReply(ev) => {
                if self.blocked(i) && matches!(ev, ShellEvent::Click(_)) {
                    return;
                }
                if let Some(client) = &self.clients[i]
                    && !client.targets.closing
                    && let Some(handler) = self.events.handler.as_mut()
                {
                    handler(&client.wake, DesktopEvent::Shell(ev));
                }
                return;
            }
            Message::QueryWindow => {
                self.observe(i, true);
                return;
            }
            _ => {}
        }
        let observe = matches!(msg, Message::Command(_) | Message::Resize(..));
        if self.blocked(i) {
            if let Message::Pick(job) = msg {
                return job.fail("owner blocked");
            }
            if is_blocked_input(&msg) {
                return;
            }
        }
        if let Some(c) = &mut self.clients[i] {
            c.user_event(e, msg)
        }
        if observe {
            self.observe(i, false)
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.index(id) else { return };
        if self.blocked(i)
            && matches!(
                event,
                WindowEvent::Touch(..)
                    | WindowEvent::DroppedFile(..)
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::Ime(_)
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::CloseRequested
            )
        {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested) {
            self.intercept(i);
            return;
        }
        if matches!(event, WindowEvent::Destroyed) {
            self.close(i);
            return;
        }
        if matches!(
            event,
            WindowEvent::MouseInput {
                button: winit::event::MouseButton::Left,
                state: winit::event::ElementState::Released,
                ..
            }
        ) && let Some((src, dest, p, generation)) = self.transfer.take()
        {
            if self.clients[src]
                .as_ref()
                .is_none_or(|c| c.scene.drag_generation() != generation)
            {
                if let Some(dest) = self.clients[dest].as_mut() {
                    dest.scene.drag_leave();
                }
                return;
            }
            let modifiers = self.clients[i].as_ref().unwrap().input_modifiers();
            let offer = self.clients[src]
                .as_ref()
                .and_then(|c| c.scene.drag_offer().cloned());
            let allowed = self.clients[src]
                .as_mut()
                .is_some_and(|c| c.scene.move_drag_source(None, modifiers));
            let mut accepted = None;
            if allowed
                && !self.blocked(dest)
                && let Some(o) = offer
                && let Some(c) = self.clients[dest].as_mut()
            {
                c.scene.set_drag_modifiers(modifiers);
                accepted = c.scene.drop_offer_effect(&o, p);
                c.scene.set_drag_modifiers(c.input_modifiers());
                if let Some(w) = &c.window {
                    w.request_redraw()
                }
            } else if let Some(c) = self.clients[dest].as_mut() {
                c.scene.drag_leave();
                if let Some(w) = &c.window {
                    w.request_redraw();
                }
            }
            if let Some(c) = &mut self.clients[src] {
                c.scene.finish_drag_source(accepted);
                c.update_cursor(e);
                if let Some(w) = &c.window {
                    w.request_redraw()
                }
            }
            return;
        }
        let observe = matches!(
            event,
            WindowEvent::Moved(..)
                | WindowEvent::Resized(..)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(_)
                | WindowEvent::ThemeChanged(_)
                | WindowEvent::Occluded(_)
        );
        let movement = match &event {
            WindowEvent::CursorMoved { position, .. } => Some(*position),
            _ => None,
        };
        if let Some(position) = movement
            && self.clients[i]
                .as_ref()
                .is_some_and(|c| c.scene.drag_offer().is_none())
        {
            self.forward_drag(i, position)
        }
        if let Some(c) = &mut self.clients[i] {
            #[cfg(all(windows, feature = "vulkan"))]
            let key = if matches!(event, WindowEvent::RedrawRequested) {
                self.spare.expire(Instant::now());
                let key = c.scene.startup_skia_gpu().map(|v| v.0);
                if c.gate.last.is_none() && c.startup.lease.is_none() {
                    c.startup.retained = key.filter(|id| self.spare.0.iter().any(|e| e.1 == *id));
                }
                if c.scene.skia_gpu_reset {
                    if let Some(id) = key {
                        self.spare.remove(id);
                    }
                }
                key
            } else {
                None
            };
            let remote =
                movement.is_some() && self.transfer.is_some_and(|(source, _, _, _)| source == i);
            if remote {
                c.scene.begin_remote_motion();
            }
            c.window_event(e, id, event);
            if remote && c.scene.take_remote_veto() {
                self.clear_transfer();
                if let Some(source) = self.clients[i].as_mut() {
                    source.scene.cancel_drag();
                    source.update_cursor(e);
                    if let Some(w) = &source.window {
                        w.request_redraw();
                    }
                }
                return;
            }
            // A deferred or occluded redraw must not consume a live device.
            #[cfg(all(windows, feature = "vulkan"))]
            if let Some(id) = key
                && c.gpu.has_display()
            {
                self.spare.remove(id);
            }
            if c.error.is_some() {
                self.error = c.error.take()
            }
        }
        if let Some(position) = movement
            && self.clients[i]
                .as_ref()
                .is_some_and(|c| c.scene.drag_offer().is_some())
        {
            self.forward_drag(i, position);
        } else if self.transfer.is_some_and(|(src, _, _, _)| {
            self.clients[src]
                .as_ref()
                .is_none_or(|c| c.scene.drag_offer().is_none())
        }) {
            self.clear_transfer()
        }
        if observe {
            self.observe(i, false)
        }
    }
    fn memory_warning(&mut self, e: &ActiveEventLoop) {
        #[cfg(all(windows, feature = "vulkan"))]
        {
            self.spare.0.clear();
        }
        for client in self.clients.iter_mut().flatten() {
            client.memory_warning(e);
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        #[cfg(windows)]
        for i in (0..self.clients.len()).rev() {
            if self.clients[i].as_ref().is_some_and(|c| c.targets.closing) {
                self.close(i)
            }
        }
        if self.clients.iter().all(Option::is_none) {
            exit_before_wait(e);
            return;
        }
        #[cfg(not(all(windows, feature = "vulkan")))]
        let mut deadline = None;
        #[cfg(all(windows, feature = "vulkan"))]
        let mut deadline = self.spare.expire(Instant::now());
        for c in self.clients.iter_mut().flatten() {
            c.about_to_wait(e);
            #[cfg(windows)]
            if c.targets.closing && c.targets.ready() {
                deadline = Some(Instant::now());
            }
            if let ControlFlow::WaitUntil(t) = e.control_flow() {
                deadline = deadline.into_iter().chain([t]).min()
            }
        }
        e.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil))
    }
}
fn make_client(
    i: usize,
    mut s: WindowSpec,
    proxy: EventLoopProxy<Message>,
    #[cfg(all(windows, feature = "vulkan"))] startup: startup::Startup,
) -> Client {
    s.scene.warm_fonts();
    Host {
        #[cfg(all(windows, feature = "vulkan"))]
        startup,
        fixed_scale: None,
        initially_visible: s.initially_visible,
        decorated: s.decorated,
        transparent: s.transparent,
        owner: s.owner,
        modal: s.modal,
        queued: None,
        gate: Default::default(),
        #[cfg(feature = "accessibility")]
        adapter: None,
        activate: s.activate,
        last_cursor: None,
        cursor: None,
        cursor_exact: None,
        modifiers: Default::default(),
        #[cfg(feature = "clipboard")]
        clipboard: None,
        ime_allowed: false,
        title: s.title,
        scene: s.scene,
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        gpu: Default::default(),
        #[cfg(windows)]
        targets: Default::default(),
        visibility: Default::default(),
        presentation: Default::default(),
        surface: None,
        frame_limits: [None; 2],
        window: None,
        wake: Wake(proxy, Some(i)),
        picker_busy: Default::default(),
        before_render: s.before_render,
        callback: s.presented,
        error: None,
    }
}
/// Run an initial set of independent and owned windows on the main thread.
pub fn run_windows(specs: Vec<WindowSpec>) -> Result<(), String> {
    run(specs, Default::default())
}
/// Run desktop windows with event-loop state notifications and close interception.
/// Only the return value for CloseRequested is used. Window indices are run-local.
pub fn run_windows_with_events(
    specs: Vec<WindowSpec>,
    handler: impl FnMut(&Wake, DesktopEvent) -> CloseDecision + 'static,
) -> Result<(), String> {
    run(specs, events::Events::new(handler))
}
fn run(specs: Vec<WindowSpec>, observer: events::Events) -> Result<(), String> {
    if specs.is_empty()
        || specs
            .iter()
            .enumerate()
            .any(|(i, s)| s.owner.is_some_and(|p| p >= i) || (s.modal && s.owner.is_none()))
    {
        return Err("Expected windows in owner-first order".into());
    }
    #[cfg(all(windows, feature = "vulkan"))]
    let preparation = startup::Preparation::begin(specs.iter().map(|s| &s.scene));
    let events = EventLoop::<Message>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    #[cfg(all(windows, feature = "vulkan"))]
    let startup = preparation
        .map(|p| p.attach(events.create_proxy()))
        .unwrap_or_default();
    let clients = specs
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            Some(make_client(
                i,
                s,
                events.create_proxy(),
                #[cfg(all(windows, feature = "vulkan"))]
                startup.clone(),
            ))
        })
        .collect();
    let mut windows = Windows {
        #[cfg(all(windows, feature = "vulkan"))]
        startup,
        #[cfg(all(windows, feature = "vulkan"))]
        spare: startup::Idle(Vec::new()),
        events: observer,
        transfer: None,
        clients,
        error: None,
    };
    events.run_app(&mut windows).map_err(|e| e.to_string())?;
    windows.error.take().map_or(Ok(()), Err)
}

fn is_blocked_input(message: &Message) -> bool {
    #[cfg(feature = "accessibility")]
    if matches!(
        message,
        Message::Access(platform_access::Event {
            window_event: platform_access::WindowEvent::ActionRequested(_),
            ..
        })
    ) {
        return true;
    }
    matches!(message, Message::Input(..) | Message::Wheel(..))
}

#[test]
fn modal_blocks_synthetic_wheel_but_allows_snapshots() {
    assert!(is_blocked_input(&Message::Wheel(
        Instant::now(),
        [4, 6],
        [0., 120.]
    )));
    assert!(!is_blocked_input(&Message::QueryWindow));
}
