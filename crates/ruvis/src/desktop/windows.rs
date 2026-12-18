use super::*;
use winit::window::WindowAttributes;
/// Native operation dispatched on the event loop.
pub enum WindowCommand {
    /// Begin a system drag during a pointer press.
    Drag,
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
}
impl WindowCommand {
    pub(super) fn apply(self, w: &Window) {
        match self {
            Self::Drag => {
                let _ = w.drag_window();
            }
            Self::Title(s) => w.set_title(&s),
            Self::Decorations(b) => w.set_decorations(b),
            Self::Minimize(b) => w.set_minimized(b),
            Self::Maximize(b) => w.set_maximized(b),
            Self::Focus => w.focus_window(),
            Self::Visible(b) => w.set_visible(b),
        }
    }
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
            decorated: true,
            transparent: false,
            activate: Box::new(|_, _| {}),
            before_render: Box::new(|_| {}),
            presented: Box::new(|_, _, _| {}),
        }
    }
}
struct Windows {
    clients: Vec<Option<Client>>,
    error: Option<String>,
}
impl Windows {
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
    fn close(&mut self, i: usize) {
        for k in i + 1..self.clients.len() {
            if self.clients[k].as_ref().is_some_and(|c| c.owner == Some(i)) {
                self.close(k)
            }
        }
        #[cfg(windows)]
        if let Some(c) = self.clients[i].as_mut() {
            c.targets.close();
            if !c.targets.ready() || self.clients.iter().flatten().any(|p| p.owner == Some(i)) {
                return;
            }
        }
        if let Some(c) = self.clients[i].take() {
            let parent = c.owner;
            drop(c);
            self.modality();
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
        for i in 0..self.clients.len() {
            let (parents, tail) = self.clients.split_at_mut(i);
            if let Some(c) = &mut tail[0]
                && c.window.is_none()
            {
                let owner = c.owner.and_then(|p| parents[p].as_ref()?.window.as_deref());
                if let Err(err) = c.open(e, owner) {
                    self.error = Some(err);
                    e.exit();
                    return;
                }
            }
        }
        self.modality()
    }
    fn suspended(&mut self, e: &ActiveEventLoop) {
        for c in self.clients.iter_mut().rev().flatten() {
            c.suspended(e)
        }
    }
    fn user_event(&mut self, e: &ActiveEventLoop, m: Message) {
        let (i, msg) = match m {
            Message::Target(i, m) => (i, *m),
            Message::Access(a) => {
                let Some(i) = self.index(a.window_id) else {
                    return;
                };
                (i, Message::Access(a))
            }
            _ => return,
        };
        if matches!(msg, Message::Close) {
            self.close(i);
            return;
        }
        if self.blocked(i)
            && matches!(
                msg,
                Message::Input(..)
                    | Message::Access(platform_access::Event {
                        window_event: platform_access::WindowEvent::ActionRequested(_),
                        ..
                    })
            )
        {
            return;
        }
        if let Some(c) = &mut self.clients[i] {
            c.user_event(e, msg)
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.index(id) else { return };
        if self.blocked(i)
            && matches!(
                event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::Ime(_)
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::CloseRequested
            )
        {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
            self.close(i);
            return;
        }
        if let Some(c) = &mut self.clients[i] {
            c.window_event(e, id, event);
            if c.error.is_some() {
                self.error = c.error.take()
            }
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
            e.exit();
            return;
        }
        let mut deadline = None;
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
/// Run a fixed set of independent and owned windows on the main thread.
pub fn run_windows(specs: Vec<WindowSpec>) -> Result<(), String> {
    if specs.is_empty()
        || specs
            .iter()
            .enumerate()
            .any(|(i, s)| s.owner.is_some_and(|p| p >= i) || (s.modal && s.owner.is_none()))
    {
        return Err("Expected windows in owner-first order".into());
    }
    let events = EventLoop::<Message>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    let clients = specs
        .into_iter()
        .enumerate()
        .map(|(i, mut s)| {
            s.scene.warm_fonts();
            Some(Host {
                fixed_scale: None,
                decorated: s.decorated,
                transparent: s.transparent,
                owner: s.owner,
                modal: s.modal,
                queued: None,
                gate: Default::default(),
                adapter: None,
                activate: s.activate,
                cursor: None,
                modifiers: Default::default(),
                clipboard: None,
                ime_allowed: false,
                title: s.title,
                scene: s.scene,
                #[cfg(all(
                    feature = "gles",
                    any(windows, target_os = "macos", target_os = "linux")
                ))]
                gpu: Default::default(),
                #[cfg(windows)]
                targets: Default::default(),
                surface: None,
                window: None,
                wake: Wake(events.create_proxy(), Some(i)),
                before_render: s.before_render,
                callback: s.presented,
                error: None,
            })
        })
        .collect();
    let mut windows = Windows {
        clients,
        error: None,
    };
    events.run_app(&mut windows).map_err(|e| e.to_string())?;
    windows.error.map_or(Ok(()), Err)
}
