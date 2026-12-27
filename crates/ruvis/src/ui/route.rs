use super::clock::Instant;
use super::*;
/// Higher-level actions delivered to the target then ancestors.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    /// Secondary pointer press.
    Context(i32, i32),
    /// Two presses on the same control.
    Double(i32, i32),
    /// Captured pointer offset from press in physical pixels. Return true
    /// to claim the drag and suppress activation on release.
    Drag(i32, i32),
    /// Release after dragging.
    Drop(i32, i32),
    /// Cancelled drag.
    Cancel,
    /// Platform command key with character and shift modifier.
    Shortcut(String, bool),
}
/// Logical keyboard event delivered before built-in desktop actions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyInput {
    /// Logical character or named key such as ArrowDown, Space or Escape.
    pub key: String,
    /// True on key down, false on key up.
    pub pressed: bool,
    /// True for auto-repeated presses.
    pub repeat: bool,
    /// Shift modifier.
    pub shift: bool,
    /// Control modifier.
    pub ctrl: bool,
    /// Alt or Option modifier.
    pub alt: bool,
    /// Windows or Command modifier.
    pub meta: bool,
}
type KeyListener = Box<dyn FnMut(Handle, &KeyInput, Option<&str>) -> bool>;
type Listener = Box<dyn FnMut(Handle, &Gesture) -> bool>;
#[derive(Default)]
pub(super) struct Router {
    clicks: Option<DoubleClickSettings>,
    pub(super) extent: u8,
    third: Option<(Handle, Instant, i32, i32)>,
    #[cfg(feature = "text-input")]
    resizing: Option<resize::Drag>,
    listeners: HashMap<Handle, (ListenerId, Listener)>,
    keys: HashMap<Handle, (ListenerId, KeyListener)>,
    last: Option<(Handle, Instant, i32, i32)>,
    press: Option<(Handle, i32, i32, Option<Handle>)>,
    bar: Option<(Handle, usize, f32, f64)>,
}
impl Scene {
    /// Override platform settings, or pass None to resume platform defaults.
    pub fn set_double_click_settings(&mut self, settings: Option<DoubleClickSettings>) {
        if self.router.clicks != settings {
            self.router.last = None;
            self.router.third = None;
            self.router.clicks = settings;
        }
    }
    /// Effective mouse thresholds in physical pixels and elapsed time.
    pub fn double_click_settings(&self) -> DoubleClickSettings {
        self.router
            .clicks
            .unwrap_or_else(DoubleClickSettings::system)
    }

    /// Replace a keyboard listener. Return true to consume the event before
    /// built-in editing, shortcuts, scrolling and activation.
    pub fn on_key(
        &mut self,
        h: Handle,
        f: impl FnMut(Handle, &KeyInput) -> bool + 'static,
    ) -> Result<(), Error> {
        self.listen_key(h, f).map(|_| ())
    }
    /// Like [`Self::on_key`], returning a token for [`Self::unlisten`].
    pub fn listen_key(
        &mut self,
        h: Handle,
        mut f: impl FnMut(Handle, &KeyInput) -> bool + 'static,
    ) -> Result<ListenerId, Error> {
        self.listen_physical_key(h, move |target, event, _| f(target, event))
    }
    /// Replace the same listener as [Self::on_key], including the optional host
    /// physical code. Logical-only dispatch supplies None.
    pub fn on_physical_key(
        &mut self,
        h: Handle,
        f: impl FnMut(Handle, &KeyInput, Option<&str>) -> bool + 'static,
    ) -> Result<(), Error> {
        self.listen_physical_key(h, f).map(|_| ())
    }
    /// Like [Self::on_physical_key], with a token for [Self::unlisten].
    pub fn listen_physical_key(
        &mut self,
        h: Handle,
        f: impl FnMut(Handle, &KeyInput, Option<&str>) -> bool + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        self.router.keys.insert(h, (id, Box::new(f)));
        Ok(id)
    }
    /// Observe logical key edges received during IME preedit via [Self::on_raw_input].
    /// Disabled by default. [Self::route_key] and [Self::route_physical_key] still return false.
    /// Hosts must leave these keys to the IME instead of running ordinary defaults.
    pub fn set_composing_key_preview(&mut self, enabled: bool) {
        self.preview.composing_keys = enabled;
    }
    /// Preview an IME-owned key once. Returns None outside composition.
    /// Some reports only prevent_default, never propagation. In either Some
    /// case do not route the key again or apply ordinary keyboard defaults.
    /// Before canceling on an unprevented Escape, verify that the original
    /// editor is still focused and composing after any explicit value writes.
    pub fn route_composing_key(&mut self, event: &KeyInput, code: Option<&str>) -> Option<bool> {
        if self.preview.routing_composition {
            return Some(true);
        }
        let target = self.focused()?;
        if !self.editor_composing(target) {
            return None;
        }
        Some(
            self.preview.composing_keys
                && self.eligible(target)
                && self.preview_composing_key(target, event, code),
        )
    }
    /// Offer an event to the focused target and its ancestors. Returns whether
    /// consumed. IME composition keeps ownership of its keys. The caller runs
    /// any platform defaults for unconsumed presses.
    pub fn route_key(&mut self, event: &KeyInput) -> bool {
        self.route_physical_key(event, None)
    }
    /// Route a logical key with an optional physical code, preserving IME ownership.
    pub fn route_physical_key(&mut self, event: &KeyInput, code: Option<&str>) -> bool {
        let target = self.focused().unwrap_or(self.root());
        if target != self.root() && !self.eligible(target) {
            return false;
        }
        if self.route_composing_key(event, code).is_some() {
            return false;
        }
        // Input origin is observable during preview even when the default is canceled.
        if event.pressed
            && !event.ctrl
            && !event.meta
            && !event.alt
            && !matches!(
                event.key.as_str(),
                "" | "Shift" | "Control" | "Meta" | "Alt" | "AltGraph"
            )
        {
            self.use_keyboard();
        }
        if self.preview_key(target, event, code) {
            if !event.pressed && matches!(event.key.as_str(), "Space" | " ") {
                self.cancel_space();
            }
            return true;
        }
        if event.key == "Escape" {
            if event.pressed && self.drag_offer().is_some() {
                self.cancel_drag();
                return true;
            }
            if self.hint_escape && (!event.pressed || event.repeat) {
                self.hint_escape = event.pressed;
                return true;
            }
            self.hint_escape = event.pressed && self.dismiss_hint();
            if self.hint_escape {
                return true;
            }
        }
        let mut id = Some(target.1);
        while let Some(k) = id {
            let h = Handle(self.id, k);
            if !self.input_scope(h) {
                break;
            }
            if let Some((_, f)) = self.router.keys.get_mut(&h)
                && f(target, event, code)
            {
                if matches!(event.key.as_str(), "Space" | " ") && !event.pressed {
                    self.cancel_space();
                }
                return true;
            }
            if self.shortcut(h, target, event, code) {
                return true;
            }
            id = self.layout.parent(k);
        }
        #[cfg(feature = "text-input")]
        if event.pressed && event.key == "Escape" && self.edit(super::Edit::ClearSearch) {
            return true;
        }
        self.grid_key(target, event)
    }
    /// Replace an action listener. Return true to stop propagation.
    pub fn on_gesture(
        &mut self,
        h: Handle,
        f: impl FnMut(Handle, &Gesture) -> bool + 'static,
    ) -> Result<(), Error> {
        self.listen_gesture(h, f).map(|_| ())
    }
    /// Like [`Self::on_gesture`], returning a token for [`Self::unlisten`].
    pub fn listen_gesture(
        &mut self,
        h: Handle,
        f: impl FnMut(Handle, &Gesture) -> bool + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        self.remove_gesture(h);
        self.router.listeners.insert(h, (id, Box::new(f)));
        Ok(id)
    }
    /// Bubble an action through the current modal scope.
    pub fn gesture(&mut self, target: Handle, event: Gesture) -> bool {
        self.gesture_owner(target, event).is_some()
    }
    fn gesture_owner(&mut self, target: Handle, event: Gesture) -> Option<Handle> {
        let group = matches!(
            event,
            Gesture::Double(..)
                | Gesture::Context(..)
                | Gesture::Drag(..)
                | Gesture::Drop(..)
                | Gesture::Cancel
        ) && self.activatable(target);
        if target != self.root()
            && (!(group || self.eligible(target)) || self.nodes[&target.1].disabled)
        {
            return None;
        }
        let mut id = Some(target.1);
        while let Some(k) = id {
            let h = Handle(self.id, k);
            if !self.input_scope(h) {
                break;
            }
            if let Some((_, listener)) = self.router.listeners.get_mut(&h)
                && listener(target, &event)
            {
                return Some(h);
            }
            id = self.layout.parent(k);
        }
        None
    }
    fn remove_gesture(&mut self, h: Handle) {
        if let Some((_, mut listener)) = self.router.listeners.remove(&h)
            && let Some((target, _, _, Some(owner))) = self.router.press
            && owner == h
        {
            self.router.press = None;
            self.cancel_pointer_press();
            listener(target, &Gesture::Cancel);
        }
    }
    pub(super) fn remove_route_listener(&mut self, id: ListenerId) -> bool {
        let h = id.owner;
        if self.router.keys.get(&h).is_some_and(|v| v.0 == id) {
            self.router.keys.remove(&h);
        } else if self.router.listeners.get(&h).is_some_and(|v| v.0 == id) {
            self.remove_gesture(h);
        } else {
            return false;
        }
        true
    }
    pub(super) fn clear_route(&mut self, h: Handle) {
        #[cfg(feature = "text-input")]
        if self.router.resizing.is_some_and(|drag| drag.node == h) {
            self.router.resizing = None;
        }
        self.remove_gesture(h);
        self.router.keys.remove(&h);
        if self.router.third.is_some_and(|v| v.0 == h) {
            self.router.third = None;
        }
        if self.router.last.is_some_and(|v| v.0 == h) {
            self.router.last = None
        }
        if self.router.press.is_some_and(|v| v.0 == h) {
            self.router.press = None
        }
        if self.router.bar.is_some_and(|v| v.0 == h) {
            self.router.bar = None
        }
    }
    pub(super) fn motion(&mut self, x: i32, y: i32) -> bool {
        #[cfg(feature = "text-input")]
        if let Some(drag) = self.router.resizing {
            self.drag_resize(drag, x, y);
            return true;
        }
        if let Some((h, axis, start, offset)) = self.router.bar {
            let Some(rect) = self.scrollbars(h)[axis] else {
                return false;
            };
            let Some(local) = self.nodes[&h.1].local else {
                return false;
            };
            let p = self.unmap_pixel(h, x, y);
            let pos = [p.x, p.y][axis];
            let b = local.edges();
            let t = rect.edges();
            let travel = (b[axis + 2] - b[axis] - (t[axis + 2] - t[axis])).max(1);
            let Some((left, mx)) = self.horizontal_range(h) else {
                return false;
            };
            let (top, my) = self.scroll_range(h).unwrap();
            let v = offset + f64::from((pos - start) / travel as f32) * [mx, my][axis];
            return if axis == 0 {
                self.scroll_xy(h, v, top)
            } else {
                self.scroll_xy(h, left, v)
            }
            .unwrap_or(false);
        }
        if let Some((h, a, b, drag)) = self.router.press
            && self.captured() == Some(h)
        {
            let dx = x.saturating_sub(a);
            let dy = y.saturating_sub(b);
            if drag.is_some() || dx.unsigned_abs().max(dy.unsigned_abs()) >= 4 {
                let handled = self.gesture_owner(h, Gesture::Drag(dx, dy));
                if let Some(owner) = handled.or(drag) {
                    self.router.press = Some((h, a, b, Some(owner)));
                    self.router.last = None;
                    return true;
                }
            }
        }
        false
    }
    // Escape must still cancel an accepted gesture or a selection drag.
    pub(super) fn ordinary_press(&self) -> bool {
        if self.grid_drag.is_some()
            || self.router.bar.is_some()
            || self.devices.selection.anchor.is_some()
        {
            return false;
        }
        #[cfg(feature = "text-input")]
        if self.router.resizing.is_some()
            || self
                .captured()
                .and_then(|h| self.editor(h))
                .is_some_and(|e| !e.selected().is_empty())
        {
            return false;
        }
        match self.router.press {
            Some((h, _, _, None)) => self.captured() == Some(h) && self.pressed_node().is_some(),
            None => self.captured().is_none() && self.input.preview_press.is_some(),
            _ => false,
        }
    }
    pub(super) fn route_gesture(&mut self, event: Input, now: Instant) -> bool {
        if self.grid_drag.is_some() {
            match event {
                Input::Up(x, y) => {
                    self.grid_motion(x, y);
                    self.grid_drag = None;
                    return true;
                }
                Input::Cancel | Input::Blur | Input::Down(..) | Input::Tab(_) => self.cancel_grid(),
                _ => {}
            }
        }
        match event {
            Input::Down(x, y) => {
                self.router.extent = 1;
                let third = self.router.third.take();
                #[cfg(feature = "text-input")]
                {
                    self.router.resizing = self.start_resize(x, y);
                }
                #[cfg(feature = "text-input")]
                if self.router.resizing.is_some() {
                    self.router.last = None;
                    self.router.press = None;
                    return true;
                }
                for d in self.list.iter().rev().filter(|d| self.input_scope(d.node)) {
                    for (axis, bar) in self.scrollbars(d.node).into_iter().enumerate() {
                        if let Some(bar) = bar
                            && let Some([u, v]) = self.local_point(d.node, x, y)
                        {
                            let [a, b, c, e] = bar.edges();
                            if (a..c).contains(&(u as i32)) && (b..e).contains(&(v as i32)) {
                                let h = d.node;
                                let p = self.unmap_pixel(h, x, y);
                                self.router.bar = Some((
                                    h,
                                    axis,
                                    [p.x, p.y][axis],
                                    [
                                        self.horizontal_range(h).unwrap().0,
                                        self.scroll_range(h).unwrap().0,
                                    ][axis],
                                ));
                                return true;
                            }
                        }
                    }
                }
                if let Some(h) = self.hit_test(x, y) {
                    if self.grids.contains_key(&h) && self.grid_down(h, x, y) {
                        self.router.press = None;
                        return true;
                    }
                    self.router.press = Some((h, x, y, None));
                    if third.is_some_and(|(last, time, a, b)| {
                        let settings = self.double_click_settings();
                        last == h
                            && clock::since(now, time) <= settings.interval
                            && x.abs_diff(a) <= settings.radius[0]
                            && y.abs_diff(b) <= settings.radius[1]
                    }) {
                        self.router.extent = 3;
                    } else if self.router.last.is_some_and(|(last, time, a, b)| {
                        let settings = self.double_click_settings();
                        last == h
                            && clock::since(now, time) <= settings.interval
                            && x.abs_diff(a) <= settings.radius[0]
                            && y.abs_diff(b) <= settings.radius[1]
                    }) {
                        self.router.last = None;
                        if !self.gesture(h, Gesture::Double(x, y)) && self.has_editor(h) {
                            self.router.extent = 2;
                            self.router.third = Some((h, now, x, y));
                        }
                    } else {
                        self.router.last = Some((h, now, x, y))
                    }
                }
            }
            Input::Up(x, y) => {
                #[cfg(feature = "text-input")]
                if let Some(drag) = self.router.resizing.take() {
                    self.drag_resize(drag, x, y);
                    return true;
                }
                if self.router.bar.take().is_some() {
                    return true;
                }
                if let Some((h, _, _, Some(_))) = self.router.press.take()
                    && self.captured() == Some(h)
                {
                    self.capture_control(None);
                    self.gesture(h, Gesture::Drop(x, y));
                    return true;
                }
            }
            Input::Cancel | Input::Blur | Input::Tab(_) => {
                #[cfg(feature = "text-input")]
                {
                    self.router.resizing = None;
                }
                self.router.bar = None;
                self.router.third = None;
                self.router.last = None;
                if let Some((h, _, _, Some(_))) = self.router.press.take() {
                    self.gesture(h, Gesture::Cancel);
                }
            }
            _ => {}
        }
        false
    }
}
