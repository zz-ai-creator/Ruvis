use super::*;
use std::collections::HashMap;

/// An output as enumerated by the window system at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    /// Identity within this event loop, independent of enumeration order.
    pub id: u64,
    /// Physical work area edges (left, top, right, bottom), when available.
    pub work_area: Option<[i32; 4]>,
    /// Optional platform name.
    pub name: Option<String>,
    /// Physical desktop origin, possibly negative.
    pub position: [i32; 2],
    /// Physical pixel dimensions.
    pub size: [u32; 2],
    /// System scale factor.
    pub scale: f64,
    /// Matches the primary monitor reported by the platform.
    pub primary: bool,
}

/// Observed native state. Indices into monitors apply only to this snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowState {
    /// Stable index of this window in the current loop.
    pub index: usize,
    /// Parent window index.
    pub owner: Option<usize>,
    /// Whether the window blocks its owner.
    pub modal: bool,
    /// Whether a modal child currently blocks input.
    pub blocked: bool,
    /// Native keyboard focus.
    pub focused: bool,
    /// Native maximization state.
    pub maximized: bool,
    /// Fullscreen mode is active.
    pub fullscreen: bool,
    /// Platform visibility, when available.
    pub visible: Option<bool>,
    /// Minimized state, when available.
    pub minimized: Option<bool>,
    /// Observed title on supported systems.
    pub title: Option<String>,
    /// Native resize policy.
    pub resizable: Option<bool>,
    /// Observed native topmost flag.
    pub topmost: Option<bool>,
    /// Dark window theme, if known.
    pub dark: Option<bool>,
    /// Outer frame origin in physical desktop pixels, where supported.
    pub position: Option<[i32; 2]>,
    /// Physical outer frame dimensions, including decorations.
    pub outer_size: [u32; 2],
    /// Physical client origin if known.
    pub client_position: Option<[i32; 2]>,
    /// Pointer sampled at observation time when supported.
    pub cursor: Option<[i32; 2]>,
    /// Client size in physical pixels.
    pub size: [u32; 2],
    /// Native system scale.
    pub scale: f64,
    /// Index into monitors, if the current output could be identified.
    pub current_monitor: Option<usize>,
    /// Same enumeration order as WindowCommand::Monitor at the time of observation.
    pub monitors: Vec<MonitorInfo>,
}

/// Response to a native or application close request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseDecision {
    /// Close the window and its owned descendants.
    Allow,
    /// Keep the window open.
    Cancel,
    /// Wait for Wake::resolve_close without blocking the event loop.
    Defer,
}

/// Window-local events delivered on the UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum DesktopEvent {
    /// First native state after creation.
    Opened(WindowState),
    /// A native event or command changed observed state.
    Changed(WindowState),
    /// Explicit response to Wake::query_window, even if unchanged.
    Snapshot(WindowState),
    /// Unique request number for an optional deferred response.
    CloseRequested(u64),
    /// Released after owned descendants and pending surface leases.
    Closed,
    /// Native popup or notification-area interaction.
    Shell(ShellEvent),
}

type Handler = Box<dyn FnMut(&Wake, DesktopEvent) -> CloseDecision>;
#[derive(Default)]
pub(super) struct Events {
    pub(super) handler: Option<Handler>,
    states: HashMap<usize, WindowState>,
    pending: HashMap<usize, u64>,
    serial: u64,
    outputs: std::collections::BTreeMap<winit::monitor::MonitorHandle, u64>,
    next_output: u64,
}
impl Events {
    pub(super) fn new(handler: impl FnMut(&Wake, DesktopEvent) -> CloseDecision + 'static) -> Self {
        Self {
            handler: Some(Box::new(handler)),
            ..Default::default()
        }
    }
    pub(super) fn resolve(&mut self, i: usize, id: u64) -> bool {
        if self.pending.get(&i) != Some(&id) {
            return false;
        }
        self.pending.remove(&i);
        true
    }
    pub(super) fn closed(&mut self, i: usize, wake: &Wake) {
        self.pending.remove(&i);
        self.states.remove(&i);
        if let Some(f) = self.handler.as_mut() {
            f(wake, DesktopEvent::Closed);
        }
    }
}

impl Windows {
    pub(super) fn intercept(&mut self, i: usize) {
        let Some(c) = self.clients.get(i).and_then(Option::as_ref) else {
            return;
        };
        #[cfg(windows)]
        if c.targets.closing {
            return;
        }
        let events = &mut self.events;
        if events.pending.contains_key(&i) {
            return;
        }
        if let Some(f) = events.handler.as_mut() {
            let Some(id) = events.serial.checked_add(1) else {
                return;
            };
            events.serial = id;
            match f(&c.wake, DesktopEvent::CloseRequested(id)) {
                CloseDecision::Allow => {}
                CloseDecision::Cancel => return,
                CloseDecision::Defer => {
                    events.pending.insert(i, id);
                    return;
                }
            }
        }
        self.close(i);
    }

    pub(super) fn observe(&mut self, i: usize, query: bool) {
        if self.events.handler.is_none() {
            return;
        }
        let Some(c) = self.clients.get(i).and_then(Option::as_ref) else {
            return;
        };
        let Some(w) = c.window.as_ref() else { return };
        let current = w.current_monitor();
        let primary = w.primary_monitor();
        let mut current_monitor = None;
        let mut previous = std::mem::take(&mut self.events.outputs);
        let monitors = w
            .available_monitors()
            .enumerate()
            .map(|(index, m)| {
                if current.as_ref() == Some(&m) {
                    current_monitor = Some(index);
                }
                let id = previous.remove(&m).unwrap_or_else(|| {
                    self.events.next_output += 1;
                    self.events.next_output
                });
                self.events.outputs.insert(m.clone(), id);
                MonitorInfo {
                    id,
                    #[cfg(windows)]
                    work_area: ruvis_surface_win::monitor_work_area(m.position().into()),
                    #[cfg(not(windows))]
                    work_area: None,
                    name: m.name(),
                    position: m.position().into(),
                    size: m.size().into(),
                    scale: m.scale_factor(),
                    primary: primary.as_ref() == Some(&m),
                }
            })
            .collect();
        let state = WindowState {
            index: i,
            owner: c.owner,
            modal: c.modal,
            blocked: self.blocked(i),
            focused: w.has_focus(),
            maximized: w.is_maximized(),
            fullscreen: w.fullscreen().is_some(),
            visible: w.is_visible(),
            minimized: w.is_minimized(),
            title: capabilities().properties.then(|| w.title()),
            resizable: capabilities().properties.then(|| w.is_resizable()),
            #[cfg(windows)]
            topmost: ruvis_surface_win::is_topmost(w.as_ref()),
            #[cfg(not(windows))]
            topmost: None,
            dark: w.theme().map(|t| t == winit::window::Theme::Dark),
            position: w.outer_position().ok().map(Into::into),
            outer_size: w.outer_size().into(),
            client_position: w.inner_position().ok().map(Into::into),
            #[cfg(windows)]
            cursor: ruvis_surface_win::cursor_position(),
            #[cfg(not(windows))]
            cursor: None,
            size: w.inner_size().into(),
            scale: w.scale_factor(),
            current_monitor,
            monitors,
        };
        // Pointer motion alone must not turn a state check into a Changed event.
        if let Some(old) = self.events.states.get_mut(&i) {
            old.cursor = state.cursor;
        }
        let old = self.events.states.get(&i);
        let event = if query {
            DesktopEvent::Snapshot(state.clone())
        } else if old.is_none() {
            DesktopEvent::Opened(state.clone())
        } else if old == Some(&state) {
            return;
        } else {
            DesktopEvent::Changed(state.clone())
        };
        self.events.states.insert(i, state);
        if let Some(f) = self.events.handler.as_mut() {
            f(&c.wake, event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_close_is_window_local_and_single_use() {
        let mut events = Events::default();
        events.pending.insert(0, 11);
        events.pending.insert(1, 12);
        assert!(!events.resolve(0, 12));
        assert!(!events.resolve(2, 11));
        assert!(events.resolve(1, 12));
        assert!(!events.resolve(1, 12));
        assert!(events.resolve(0, 11));
        events.pending.insert(0, 13);
        assert!(!events.resolve(0, 11));
        assert!(events.resolve(0, 13));
    }
}
