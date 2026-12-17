//! Keep Windows UIA actions on the owning window event loop.
use super::{ActiveEventLoop, EventLoopProxy, Message, Window, WindowId};
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::{HWND, SubclassingAdapter};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) enum WindowEvent {
    InitialTreeRequested,
    ActionRequested(ActionRequest),
}

pub(super) struct Event {
    pub window_id: WindowId,
    pub window_event: WindowEvent,
}

#[derive(Clone)]
struct Sender(WindowId, EventLoopProxy<Message>);
impl Sender {
    fn send(&self, window_event: WindowEvent) {
        let _ = self.1.send_event(Message::Access(Event {
            window_id: self.0,
            window_event,
        }));
    }
}
impl ActivationHandler for Sender {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.send(WindowEvent::InitialTreeRequested);
        None
    }
}
impl ActionHandler for Sender {
    fn do_action(&mut self, request: ActionRequest) {
        self.send(WindowEvent::ActionRequested(request));
    }
}

pub(super) struct Adapter(SubclassingAdapter);
impl Adapter {
    pub fn with_event_loop_proxy(
        _: &ActiveEventLoop,
        window: &Window,
        proxy: EventLoopProxy<Message>,
    ) -> Self {
        let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else {
            unreachable!()
        };
        let sender = Sender(window.id(), proxy);
        Self(SubclassingAdapter::new(
            HWND(handle.hwnd.get() as *mut _),
            sender.clone(),
            sender,
        ))
    }
    pub fn update_if_active(&mut self, build: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.0.update_if_active(build) {
            events.raise();
        }
    }
}
