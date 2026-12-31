//! Host-neutral input and transfer protocols. Coordinates are physical client pixels.
use super::*;
use std::{path::PathBuf, time::Duration};

/// Owned transfer data. RGBA uses straight alpha and tightly packed rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// Unicode plain text.
    Text(String),
    /// Width, height and RGBA8 bytes.
    Image(u32, u32, Arc<[u8]>),
    /// Native paths, preserved without UTF-8 conversion.
    Files(Vec<PathBuf>),
    /// Application-defined format and opaque bytes.
    Custom(String, Arc<[u8]>),
}
impl Transfer {
    /// Validate before accepting data from another host.
    pub fn validate(&self) -> Result<(), Error> {
        let valid = match self {
            Self::Image(w, h, b) => {
                *w > 0
                    && *h > 0
                    && (*w as usize)
                        .checked_mul(*h as usize)
                        .and_then(|n| n.checked_mul(4))
                        == Some(b.len())
            }
            Self::Custom(f, _) => {
                !matches!(
                    f.as_str(),
                    "text/plain" | "image/rgba8" | "application/x-file-list"
                ) && !f.trim().is_empty()
                    && !f.contains('\0')
            }
            Self::Files(f) => !f.is_empty() && f.iter().all(|p| !p.as_os_str().is_empty()),
            Self::Text(_) => true,
        };
        if valid { Ok(()) } else { Err(Error::Invalid) }
    }
}
/// A clipboard adapter for embedded hosts and private formats.
pub trait Clipboard {
    /// Replace the current contents atomically on success.
    fn write(&mut self, data: Transfer) -> Result<(), String>;
    /// Read a format such as text/plain, image/rgba8 or application/x-file-list.
    fn read(&mut self, format: &str) -> Result<Transfer, String>;
}
impl Transfer {
    /// Clipboard format identifier.
    pub fn format(&self) -> &str {
        match self {
            Self::Text(_) => "text/plain",
            Self::Image(..) => "image/rgba8",
            Self::Files(_) => "application/x-file-list",
            Self::Custom(f, _) => f,
        }
    }
}
/// Process-local clipboard. Clones of images and opaque bytes share storage.
#[derive(Default)]
pub struct MemoryClipboard(Option<Transfer>);
impl Clipboard for MemoryClipboard {
    fn write(&mut self, d: Transfer) -> Result<(), String> {
        d.validate().map_err(|_| String::from("invalid transfer"))?;
        self.0 = Some(d);
        Ok(())
    }
    fn read(&mut self, f: &str) -> Result<Transfer, String> {
        self.0
            .as_ref()
            .filter(|d| d.format() == f)
            .cloned()
            .ok_or_else(|| "format unavailable".into())
    }
}
/// Pointer device class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerDevice {
    /// Mouse button stream.
    Mouse,
    /// Touchscreen finger.
    Touch,
    /// Stylus or eraser.
    Pen,
}
/// End and Cancel release only this contact's capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    /// Initial press.
    Start,
    /// Position or pressure changed.
    Move,
    /// Released normally.
    End,
    /// Capture lost.
    Cancel,
}
/// Independent contact. Pressure is normalized and tilt uses degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// Host contact ID, unique while active.
    pub id: u64,
    /// Source class.
    pub device: PointerDevice,
    /// Lifecycle edge.
    pub phase: PointerPhase,
    /// Physical client point.
    pub position: [f64; 2],
    /// Normalized force, if reported.
    pub pressure: Option<f32>,
    /// Horizontal and vertical tilt in degrees.
    pub tilt: Option<[f32; 2]>,
}
/// Pointer icon inherited by descendants. Custom hotspots are in image pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// Platform arrow.
    Default,
    /// Link pointer.
    Pointer,
    /// Text insertion.
    Text,
    /// Ready to pan.
    Grab,
    /// Pan in progress.
    Grabbing,
    /// Precise aiming.
    Crosshair,
    /// Move in two dimensions.
    Move,
    /// Resize columns.
    Horizontal,
    /// Resize rows.
    Vertical,
    /// Rejected drop.
    Forbidden,
    /// Hide until the next cursor change.
    Hidden,
    /// Custom image up to 256 pixels per side.
    Custom {
        /// Pixel width.
        width: u16,
        /// Pixel height.
        height: u16,
        /// Straight RGBA8 pixels.
        rgba: Arc<[u8]>,
        /// Hotspot inside the image.
        hotspot: [u16; 2],
    },
}
/// Drag lifecycle. A target accepts Enter/Over by returning true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPhase {
    /// First sample on this target.
    Enter,
    /// Subsequent sample.
    Over,
    /// Exited or cancelled.
    Leave,
    /// Commit accepted data.
    Drop,
}
/// Window-independent drag payload. A preview is an optional RGBA image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragOffer {
    /// Shared transfer payload.
    pub(crate) data: Arc<Option<Transfer>>,
    pub(super) extra: Option<Arc<[Transfer]>>,
    pub(super) allowed: Option<DragEffects>,
    /// Optional drag image.
    pub(crate) preview: Option<Arc<Transfer>>,
}
impl DragOffer {
    /// The immutable payload shared between drag events.
    ///
    /// # Panics
    /// An empty offer has no payload. Use [Self::primary] for arbitrary offers.
    pub fn data(&self) -> &Transfer {
        self.primary().expect("drag offer has no formats")
    }
    /// First payload, if the source supplied one.
    pub fn primary(&self) -> Option<&Transfer> {
        self.data.as_ref().as_ref()
    }
    /// Start a drag without advertising any formats.
    pub fn empty() -> Self {
        Self {
            data: Arc::new(None),
            extra: None,
            allowed: None,
            preview: None,
        }
    }
    /// Optional image used for visual feedback.
    pub fn preview(&self) -> Option<&Transfer> {
        self.preview.as_deref()
    }
    /// Prepare a transferable offer without retaining a scene or platform handles.
    pub fn new(data: Transfer, preview: Option<Transfer>) -> Result<Self, Error> {
        data.validate()?;
        if let Some(v) = &preview {
            v.validate()?;
            if !matches!(v, Transfer::Image(..)) {
                return Err(Error::Invalid);
            }
        }
        Ok(Self {
            data: Arc::new(Some(data)),
            extra: None,
            allowed: None,
            preview: preview.map(Arc::new),
        })
    }
}
/// Shortcut identity. Physical names follow the host's key codes, e.g. KeyQ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyMatch {
    /// Logical character or named key.
    Logical(String),
    /// Physical location code.
    Physical(String),
}
/// Exact modifier chord scoped to a node and its descendants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// Primary key.
    pub key: KeyMatch,
    /// Require Control.
    pub ctrl: bool,
    /// Require Alt.
    pub alt: bool,
    /// Require Shift.
    pub shift: bool,
    /// Require the system modifier.
    pub meta: bool,
    /// Fire again on repeated key presses.
    pub repeat: bool,
}
/// Opaque identity of one scene listener. Copying or dropping it has no side effects.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ListenerId {
    pub(super) owner: Handle,
    pub(super) serial: u64,
}

#[derive(Clone, Copy)]
struct ContactRoute {
    target: Option<Handle>,
    pointer: bool,
    touch: bool,
}

type Command = Box<dyn FnMut(Handle)>;
type DragStart = Box<dyn FnMut(Handle, [i32; 2], &mut DragOffer, ActivationModifiers) -> bool>;
type DragMove = Box<dyn FnMut(Handle, [i32; 2], ActivationModifiers) -> bool>;
type DragEnd = Box<dyn FnMut(Handle, [i32; 2], Option<DragEffect>, ActivationModifiers)>;
type Receiver = Box<dyn FnMut(DropPhase, [i32; 2], DragView<'_>) -> Option<DragEffect>>;
struct Arena {
    id: ListenerId,
    input: TouchArena,
    origin: clock::Instant,
    emit: Box<dyn FnMut(TouchAction)>,
}
type ContactHandler = Box<dyn FnMut(Contact)>;
#[derive(Default)]
pub(super) struct Devices {
    serial: u64,
    shortcuts: HashMap<Handle, Vec<(Shortcut, ListenerId, Command)>>,
    cursors: HashMap<Handle, Cursor>,
    pointers: HashMap<Handle, (ListenerId, ContactHandler)>,
    arenas: HashMap<Handle, Arena>,
    active: HashMap<u64, (Contact, ContactRoute)>,
    primary: Option<u64>,
    sources: HashMap<Handle, (ListenerId, DragOffer)>,
    receivers: HashMap<Handle, (ListenerId, Receiver)>,
    pending: Option<(Handle, [i32; 2])>,
    dragging: Option<(Handle, DragOffer, [i32; 2])>,
    start: Option<DragStart>,
    movement: Option<DragMove>,
    // A target in another window must leave before the source ends.
    remote_veto: Option<bool>,
    end: Option<DragEnd>,
    target: Option<(Handle, DragOffer, [i32; 2])>,
    source_modifiers: ActivationModifiers,
    modifiers: ActivationModifiers,
    generation: u64,
    edge: Option<(Handle, [i32; 2], clock::Instant)>,
    pub(super) selection: selection::Selection,
    pub(crate) announcement: Option<(String, bool, u64)>,
}
impl Scene {
    pub(super) fn retire_devices(&mut self, h: Handle) {
        self.clear_text_owner(h);
        self.remove_source(h);
        self.remove_receiver(h);
        let d = &mut self.devices;
        if d.edge.is_some_and(|v| v.0 == h) {
            d.edge = None
        }
        d.shortcuts.remove(&h);
        d.cursors.remove(&h);
        self.remove_contact(h);
        self.remove_arena(h);
    }

    pub(super) fn next_listener(&mut self, h: Handle) -> Result<ListenerId, Error> {
        self.check(h)?;
        let serial = self.devices.serial.checked_add(1).ok_or(Error::Invalid)?;
        self.devices.serial = serial;
        Ok(ListenerId { owner: h, serial })
    }

    /// Remove exactly this registration. Stale, foreign and already removed IDs return false.
    /// An active receiver gets Leave and captured contacts get Cancel before release.
    pub fn unlisten(&mut self, id: ListenerId) -> bool {
        let h = id.owner;
        if h.0 != self.id {
            return false;
        }
        if self.callbacks.unsubscribe(id) {
            return true;
        }
        let d = &mut self.devices;
        if let Some(list) = d.shortcuts.get_mut(&h)
            && let Some(i) = list.iter().position(|v| v.1 == id)
        {
            drop(list.remove(i));
            if list.is_empty() {
                d.shortcuts.remove(&h);
            }
            return true;
        }
        if d.pointers.get(&h).is_some_and(|v| v.0 == id) {
            self.remove_contact(h);
        } else if d.arenas.get(&h).is_some_and(|v| v.id == id) {
            self.remove_arena(h);
        } else if d.receivers.get(&h).is_some_and(|v| v.0 == id) {
            self.remove_receiver(h);
        } else if d.sources.get(&h).is_some_and(|v| v.0 == id) {
            self.remove_source(h);
        } else {
            return self.remove_route_listener(id);
        }
        true
    }

    fn remove_contact(&mut self, h: Handle) {
        let d = &mut self.devices;
        let Some((_, mut f)) = d.pointers.remove(&h) else {
            return;
        };
        d.active.retain(|_, (c, route)| {
            if route.target != Some(h) || !route.pointer {
                return true;
            }
            route.pointer = false;
            f(Contact {
                phase: PointerPhase::Cancel,
                ..*c
            });
            route.touch
        });
    }

    fn remove_arena(&mut self, h: Handle) {
        let d = &mut self.devices;
        let Some(mut arena) = d.arenas.remove(&h) else {
            return;
        };
        d.active.retain(|_, (_, route)| {
            if route.target != Some(h) || !route.touch {
                return true;
            }
            route.touch = false;
            route.pointer
        });
        if arena.input.claimed() {
            (arena.emit)(TouchAction::Cancel);
        }
    }

    fn remove_receiver(&mut self, h: Handle) {
        if self.devices.target.as_ref().is_some_and(|v| v.0 == h) {
            self.drag_leave();
        }
        self.devices.receivers.remove(&h);
    }

    fn remove_source(&mut self, h: Handle) {
        self.devices.sources.remove(&h);
        if self.devices.pending.is_some_and(|v| v.0 == h) {
            self.devices.pending = None;
        }
        if self.devices.dragging.as_ref().is_some_and(|v| v.0 == h) {
            self.cancel_drag();
        }
    }
    pub(super) fn device_hit(&self, p: [i32; 2]) -> Option<Handle> {
        self.hit_where(p[0], p[1], |h| self.input_scope(h) && !self.hidden(h))
    }
    fn ancestor_device(&self, mut h: Handle, accept: impl Fn(Handle) -> bool) -> Option<Handle> {
        loop {
            if !self.input_scope(h) || self.nodes[&h.1].disabled {
                return None;
            }
            if accept(h) {
                return Some(h);
            }
            h = Handle(self.id, self.layout.parent(h.1)?)
        }
    }
    /// Install or replace a chord. Focused listeners take precedence in the same scope.
    pub fn on_shortcut(
        &mut self,
        h: Handle,
        chord: Shortcut,
        f: impl FnMut(Handle) + 'static,
    ) -> Result<(), Error> {
        self.listen_shortcut(h, chord, f).map(|_| ())
    }
    /// Like [`Self::on_shortcut`], returning a token for [`Self::unlisten`].
    pub fn listen_shortcut(
        &mut self,
        h: Handle,
        chord: Shortcut,
        f: impl FnMut(Handle) + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        let a = self.devices.shortcuts.entry(h).or_default();
        a.retain(|(c, _, _)| c != &chord);
        a.push((chord, id, Box::new(f)));
        Ok(id)
    }
    /// Remove all shortcuts owned by a scope.
    pub fn clear_shortcuts(&mut self, h: Handle) {
        self.devices.shortcuts.remove(&h);
    }
    pub(super) fn shortcut(
        &mut self,
        h: Handle,
        target: Handle,
        e: &KeyInput,
        code: Option<&str>,
    ) -> bool {
        if !e.pressed {
            return false;
        }
        if let Some(list) = self.devices.shortcuts.get_mut(&h) {
            for (c, _, f) in list {
                if (c.ctrl, c.alt, c.shift, c.meta) != (e.ctrl, e.alt, e.shift, e.meta) {
                    continue;
                }
                if match &c.key {
                    KeyMatch::Logical(k) => k.eq_ignore_ascii_case(&e.key),
                    KeyMatch::Physical(k) => Some(k.as_str()) == code,
                } {
                    if !e.repeat || c.repeat {
                        f(target)
                    }
                    return true;
                }
            }
        }
        false
    }
    /// Register a contact handler. Contacts stay with their initial handler until release.
    pub fn on_contact(&mut self, h: Handle, f: impl FnMut(Contact) + 'static) -> Result<(), Error> {
        self.listen_contact(h, f).map(|_| ())
    }
    /// Like [`Self::on_contact`], returning a token for [`Self::unlisten`].
    pub fn listen_contact(
        &mut self,
        h: Handle,
        f: impl FnMut(Contact) + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        self.remove_contact(h);
        self.devices.pointers.insert(h, (id, Box::new(f)));
        Ok(id)
    }
    #[cfg(feature = "window")]
    pub(crate) fn desktop_mouse(&mut self, phase: PointerPhase, x: i32, y: i32) -> bool {
        let id = u64::MAX;
        if phase == PointerPhase::Start {
            if self.devices.pointers.is_empty()
                || self
                    .device_hit([x, y])
                    .and_then(|h| {
                        self.ancestor_device(h, |a| self.devices.pointers.contains_key(&a))
                    })
                    .is_none()
            {
                return false;
            }
        } else if !self
            .contact(id)
            .is_some_and(|v| v.device == PointerDevice::Mouse)
        {
            return false;
        }
        self.dispatch_contact(Contact {
            id,
            device: PointerDevice::Mouse,
            phase,
            position: [x as f64, y as f64],
            pressure: None,
            tilt: None,
        })
        .is_ok()
    }
    /// Capture touch contacts for one local recognizer. The callback can queue model updates.
    pub fn on_touch_gesture(
        &mut self,
        h: Handle,
        arena: TouchArena,
        emit: impl FnMut(TouchAction) + 'static,
    ) -> Result<(), Error> {
        self.listen_touch_gesture(h, arena, emit).map(|_| ())
    }
    /// Like [`Self::on_touch_gesture`], returning a token for [`Self::unlisten`].
    pub fn listen_touch_gesture(
        &mut self,
        h: Handle,
        arena: TouchArena,
        emit: impl FnMut(TouchAction) + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        let origin = self.clock_now();
        self.remove_arena(h);
        self.devices.arenas.insert(
            h,
            Arena {
                id,
                input: arena,
                origin,
                emit: Box::new(emit),
            },
        );
        Ok(id)
    }
    pub(super) fn gesture_deadline(&self) -> Option<clock::Instant> {
        self.devices
            .arenas
            .values()
            .filter_map(|a| a.origin.checked_add(a.input.deadline()?))
            .min()
    }
    pub(super) fn tick_gestures(&mut self, now: clock::Instant) -> usize {
        let mut n = 0;
        for a in self.devices.arenas.values_mut() {
            if let Some(event) = a.input.tick(clock::since(now, a.origin)) {
                (a.emit)(event);
                n += 1;
            }
        }
        n
    }
    /// Last sample for a live contact.
    pub fn contact(&self, id: u64) -> Option<Contact> {
        self.devices.active.get(&id).map(|v| v.0)
    }
    /// Deliver a contact. Unclaimed primary contacts follow the ordinary click path.
    pub fn dispatch_contact(&mut self, c: Contact) -> Result<Option<Handle>, Error> {
        use PointerPhase::*;
        if !c.position.iter().all(|v| v.is_finite())
            || c.pressure.is_some_and(|v| !(0.0..=1.).contains(&v))
            || c.tilt
                .is_some_and(|a| a.iter().any(|v| !(-90.0..=90.).contains(v)))
        {
            return Err(Error::Invalid);
        }
        let [x, y] = c.position.map(|v| v.floor() as i32);
        let route = if c.phase == Start {
            if self.contact(c.id).is_some() {
                return Err(Error::Invalid);
            }
            let t = self.device_hit([x, y]).and_then(|h| {
                self.ancestor_device(h, |a| {
                    self.devices.pointers.contains_key(&a)
                        || (c.device == PointerDevice::Touch
                            && self.devices.arenas.contains_key(&a))
                })
            });
            if t.is_none() && self.devices.active.is_empty() {
                self.devices.primary = Some(c.id)
            }
            ContactRoute {
                target: t,
                pointer: t.is_some_and(|h| self.devices.pointers.contains_key(&h)),
                touch: c.device == PointerDevice::Touch
                    && t.is_some_and(|h| self.devices.arenas.contains_key(&h)),
            }
        } else {
            let (old, t) = self.devices.active.get(&c.id).ok_or(Error::Invalid)?;
            if old.device != c.device {
                return Err(Error::Invalid);
            }
            *t
        };
        let primary = self.devices.primary == Some(c.id);
        if matches!(c.phase, End | Cancel) {
            self.devices.active.remove(&c.id);
            if primary {
                self.devices.primary = None
            }
        } else {
            self.devices.active.insert(c.id, (c, route));
        }
        if route.touch
            && let Some(h) = route.target
        {
            let now = self.clock_now();
            if let Some(a) = self.devices.arenas.get_mut(&h)
                && let Some(event) = a.input.feed(c, clock::since(now, a.origin))
            {
                (a.emit)(event);
            }
        }
        if route.pointer
            && let Some((_, f)) = route.target.and_then(|h| self.devices.pointers.get_mut(&h))
        {
            f(c)
        }
        Ok(if primary {
            match c.phase {
                Start => self.dispatch(Input::Down(x, y)),
                Move => {
                    self.pointer_move(x, y);
                    None
                }
                End => self.dispatch(Input::Up(x, y)),
                Cancel => {
                    self.cancel_pointer_action();
                    None
                }
            }
        } else {
            None
        })
    }
    /// Assign a cursor or inherit from the parent.
    pub fn set_cursor(&mut self, h: Handle, c: Option<Cursor>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(Cursor::Custom {
            width: w,
            height: t,
            rgba,
            hotspot: [x, y],
        }) = &c
            && (*w > 256
                || *t > 256
                || x >= w
                || y >= t
                || rgba.len() != *w as usize * *t as usize * 4)
        {
            return Err(Error::Invalid);
        }
        if let Some(c) = c {
            self.devices.cursors.insert(h, c);
        } else {
            self.devices.cursors.remove(&h);
        }
        Ok(())
    }
    pub(super) fn reconcile_devices(&mut self) {
        let invalid =
            |h: Handle| self.hidden(h) || !self.input_scope(h) || self.nodes[&h.1].disabled;
        if self.devices.pending.is_some_and(|v| invalid(v.0))
            || self.devices.dragging.as_ref().is_some_and(|v| invalid(v.0))
        {
            self.cancel_drag()
        } else if self.devices.target.as_ref().is_some_and(|v| invalid(v.0)) {
            self.drag_leave()
        }
    }
    /// Resolve cursor inheritance, locking the source during a drag.
    pub fn cursor(&self) -> Cursor {
        if self.devices.cursors.is_empty() && self.devices.dragging.is_none() {
            return Cursor::Default;
        }
        self.devices
            .dragging
            .as_ref()
            .map(|v| v.0)
            .or_else(|| self.captured())
            .or_else(|| self.hovered_node())
            .and_then(|h| self.ancestor_device(h, |a| self.devices.cursors.contains_key(&a)))
            .map(|h| self.devices.cursors[&h].clone())
            .unwrap_or(if self.drag_offer().is_some() {
                Cursor::Grabbing
            } else {
                Cursor::Default
            })
    }
    /// Publish a live announcement. Repeated messages have distinct sequence numbers.
    pub fn announce(&mut self, text: impl Into<String>, assertive: bool) {
        let seq = self
            .devices
            .announcement
            .as_ref()
            .map_or(1, |v| v.2.wrapping_add(1));
        self.devices.announcement = Some((text.into(), assertive, seq));
        self.dirty.invalidate();
    }
    /// Latest message, urgency and sequence number.
    pub fn announcement(&self) -> Option<(&str, bool, u64)> {
        self.devices
            .announcement
            .as_ref()
            .map(|v| (v.0.as_str(), v.1, v.2))
    }
}
impl Scene {
    /// Arm a source for primary-pointer drags. Remove it with None.
    pub fn set_drag_source(&mut self, h: Handle, offer: Option<DragOffer>) -> Result<(), Error> {
        if let Some(o) = offer {
            self.listen_drag_source(h, o)?;
        } else {
            self.check(h)?;
            self.remove_source(h);
        }
        Ok(())
    }
    /// Arm a drag source and return a token for [`Self::unlisten`].
    pub fn listen_drag_source(&mut self, h: Handle, offer: DragOffer) -> Result<ListenerId, Error> {
        if let Some(value) = offer.primary() {
            value.validate()?;
        }
        let id = self.next_listener(h)?;
        self.remove_source(h);
        self.devices.sources.insert(h, (id, offer));
        Ok(id)
    }
    /// Receive physical client points. Rejecting an offer prevents Drop.
    pub fn on_drop(
        &mut self,
        h: Handle,
        f: impl FnMut(DropPhase, [i32; 2], &Transfer) -> bool + 'static,
    ) -> Result<(), Error> {
        self.listen_drop(h, f).map(|_| ())
    }
    /// Like [`Self::on_drop`], returning a token for [`Self::unlisten`].
    pub fn listen_drop(
        &mut self,
        h: Handle,
        f: impl FnMut(DropPhase, [i32; 2], &Transfer) -> bool + 'static,
    ) -> Result<ListenerId, Error> {
        let mut f = f;
        self.listen_drop_effect(h, move |phase, p, v| {
            f(phase, p, v.offer.primary()?).then_some(DragEffect::Copy)
        })
    }
    /// Replace the receiver. During Drop return the negotiated effect to commit.
    pub fn listen_drop_effect(
        &mut self,
        h: Handle,
        f: impl FnMut(DropPhase, [i32; 2], DragView<'_>) -> Option<DragEffect> + 'static,
    ) -> Result<ListenerId, Error> {
        let id = self.next_listener(h)?;
        self.remove_receiver(h);
        self.devices.receivers.insert(h, (id, Box::new(f)));
        Ok(id)
    }
    /// Current outbound offer. A second window can consume a clone.
    pub fn drag_offer(&self) -> Option<&DragOffer> {
        self.devices.dragging.as_ref().map(|v| &v.1)
    }
    /// End hover in this window, retaining the source session.
    pub fn drag_leave(&mut self) {
        if let Some((h, o, p)) = self.devices.target.take() {
            if let Some((_, f)) = self.devices.receivers.get_mut(&h) {
                f(
                    DropPhase::Leave,
                    p,
                    DragView {
                        allowed: o.effective(),
                        modifiers: self.devices.modifiers,
                        suggested: None,
                        offer: &o,
                        readable: false,
                    },
                );
            }
            self.dirty.invalidate();
        }
        self.devices.edge = None;
    }
    /// Resolve the deepest registered target within the active scope.
    pub fn drag_over(&mut self, o: &DragOffer, p: [i32; 2]) -> bool {
        self.drag_over_effect(o, p).is_some()
    }
    /// Set current drag modifiers before a movement or release sample.
    pub fn set_drag_modifiers(&mut self, modifiers: ActivationModifiers) {
        self.devices.modifiers = modifiers;
    }
    /// Probe the deepest receiver and filter its response through source policy.
    pub fn drag_over_effect(&mut self, o: &DragOffer, p: [i32; 2]) -> Option<DragEffect> {
        let hit = self.device_hit(p);
        let dest =
            hit.and_then(|h| self.ancestor_device(h, |a| self.devices.receivers.contains_key(&a)));
        let same = self.devices.target.as_ref().is_some_and(|v| {
            Some(v.0) == dest
                && Arc::ptr_eq(&v.1.data, &o.data)
                && v.1.allowed == o.allowed
                && match (&v.1.extra, &o.extra) {
                    (None, None) => true,
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    _ => false,
                }
        });
        if !same {
            self.drag_leave()
        }
        self.track_edge(hit, p);
        let h = dest?;
        let ok = (self.devices.receivers.get_mut(&h).unwrap().1)(
            if same {
                DropPhase::Over
            } else {
                DropPhase::Enter
            },
            p,
            DragView {
                allowed: o.effective(),
                modifiers: self.devices.modifiers,
                suggested: o.effective().suggest(self.devices.modifiers),
                offer: o,
                readable: false,
            },
        );
        self.devices.target = Some((h, o.clone(), p));
        self.dirty.invalidate();
        ok.filter(|&effect| o.effective().allows(effect))
    }
    /// Recheck the release position and deliver at most one Drop.
    pub fn drop_offer(&mut self, o: &DragOffer, p: [i32; 2]) -> bool {
        self.drop_offer_effect(o, p).is_some()
    }
    /// Re-probe at release. A mismatch or rejection at Drop returns None.
    pub fn drop_offer_effect(&mut self, o: &DragOffer, p: [i32; 2]) -> Option<DragEffect> {
        let Some(effect) = self.drag_over_effect(o, p) else {
            self.drag_leave();
            return None;
        };
        let (h, _, _) = self.devices.target.take()?;
        self.devices.edge = None;
        (self.devices.receivers.get_mut(&h)?.1)(
            DropPhase::Drop,
            p,
            DragView {
                allowed: o.effective(),
                modifiers: self.devices.modifiers,
                suggested: Some(effect),
                offer: o,
                readable: true,
            },
        )
        .filter(|&v| v == effect)
    }
    /// Before the first target probe, replace the session offer or return true to veto.
    /// A veto consumes the press without a click or an end notification.
    pub fn on_drag_start(
        &mut self,
        f: impl FnMut(Handle, [i32; 2], &mut DragOffer) -> bool + 'static,
    ) {
        let mut f = f;
        self.on_drag_start_with_modifiers(move |h, p, o, _| f(h, p, o));
    }
    /// Replace the start hook. Modifiers are sampled when the drag crosses its threshold.
    pub fn on_drag_start_with_modifiers(
        &mut self,
        f: impl FnMut(Handle, [i32; 2], &mut DragOffer, ActivationModifiers) -> bool + 'static,
    ) {
        self.devices.start = Some(Box::new(f));
    }
    /// Remove the start hook.
    pub fn clear_drag_start(&mut self) {
        self.devices.start = None;
    }
    /// Observe subsequent probes, including release, in source client physical pixels.
    pub fn on_drag_move(&mut self, f: impl FnMut(Handle, [i32; 2]) + 'static) {
        let mut f = f;
        self.on_drag_move_with_modifiers(move |h, p, _| f(h, p));
    }
    /// Replace the movement hook with a modifier-aware source callback.
    pub fn on_drag_move_with_modifiers(
        &mut self,
        f: impl FnMut(Handle, [i32; 2], ActivationModifiers) + 'static,
    ) {
        let mut f = f;
        self.on_drag_move_preview(move |h, p, m| {
            f(h, p, m);
            false
        });
    }
    /// Replace the source movement hook, including any non-cancelable observer.
    /// Return true to cancel before probing the target. Coordinates are physical
    /// source-client pixels. The threshold crossing calls only the start hook.
    /// Subsequent moves and the final release sample can veto the drag.
    pub fn on_drag_move_preview(
        &mut self,
        f: impl FnMut(Handle, [i32; 2], ActivationModifiers) -> bool + 'static,
    ) {
        self.devices.movement = Some(Box::new(f));
    }
    /// Clear the shared source movement slot.
    pub fn clear_drag_move_preview(&mut self) {
        self.clear_drag_move();
    }
    /// Remove the movement hook.
    pub fn clear_drag_move(&mut self) {
        self.devices.movement = None;
    }
    /// Observe completion with the last source point and the receiver's Drop result.
    /// Cancellation reports false. External offers have no local source.
    pub fn on_drag_end(&mut self, f: impl FnMut(Handle, [i32; 2], bool) + 'static) {
        let mut f = f;
        self.on_drag_end_effect(move |h, p, e| f(h, p, e.is_some()));
    }
    /// Replace the boolean end hook with an operation-aware callback.
    pub fn on_drag_end_effect(
        &mut self,
        f: impl FnMut(Handle, [i32; 2], Option<DragEffect>) + 'static,
    ) {
        let mut f = f;
        self.on_drag_end_with_modifiers(move |h, p, e, _| f(h, p, e));
    }
    /// Replace the end hook. Cancellation uses the last sampled source modifiers.
    pub fn on_drag_end_with_modifiers(
        &mut self,
        f: impl FnMut(Handle, [i32; 2], Option<DragEffect>, ActivationModifiers) + 'static,
    ) {
        self.devices.end = Some(Box::new(f));
    }
    /// Clear the shared end hook.
    pub fn clear_drag_end_effect(&mut self) {
        self.clear_drag_end();
    }
    #[cfg(feature = "window")]
    pub(crate) fn drag_generation(&self) -> u64 {
        self.devices.generation
    }
    /// Remove the end hook.
    pub fn clear_drag_end(&mut self) {
        self.devices.end = None;
    }
    #[cfg(feature = "window")]
    pub(crate) fn begin_remote_motion(&mut self) {
        self.devices.remote_veto = Some(false);
    }
    #[cfg(feature = "window")]
    pub(crate) fn take_remote_veto(&mut self) -> bool {
        self.devices.remote_veto.take().unwrap_or(false)
    }
    pub(crate) fn move_drag_source(
        &mut self,
        point: Option<[i32; 2]>,
        modifiers: ActivationModifiers,
    ) -> bool {
        if let Some((h, _, p)) = &mut self.devices.dragging {
            if let Some(point) = point {
                *p = point;
            }
            self.devices.source_modifiers = modifiers;
            if let Some(f) = &mut self.devices.movement {
                return !f(*h, *p, modifiers);
            }
        }
        true
    }
    pub(crate) fn finish_drag_source(&mut self, accepted: Option<DragEffect>) {
        if let Some((h, _, p)) = self.devices.dragging.take() {
            self.dirty.invalidate();
            if let Some(f) = &mut self.devices.end {
                f(h, p, accepted, self.devices.source_modifiers);
            }
        }
    }
    /// End a source session without synthesizing an activation.
    pub fn cancel_drag(&mut self) {
        self.drag_leave();
        self.devices.pending = None;
        self.finish_drag_source(None);
    }
    pub(super) fn device_edge(&mut self, e: Input, now: clock::Instant) -> bool {
        match e {
            Input::Blur | Input::Cancel | Input::Tab(_) => {
                self.devices.selection.pending_collapse = None;
                let consumed = self.drag_offer().is_some() && e == Input::Cancel;
                self.cancel_drag();
                self.devices.selection.anchor = None;
                if e == Input::Blur {
                    for (_, (mut c, t)) in self.devices.active.drain() {
                        c.phase = PointerPhase::Cancel;
                        if t.touch
                            && let Some(a) = t.target.and_then(|h| self.devices.arenas.get_mut(&h))
                            && let Some(event) = a.input.feed(c, clock::since(now, a.origin))
                        {
                            (a.emit)(event);
                        }
                        if t.pointer
                            && let Some((_, f)) =
                                t.target.and_then(|h| self.devices.pointers.get_mut(&h))
                        {
                            f(c)
                        }
                    }
                    self.devices.primary = None;
                }
                return consumed;
            }
            Input::Down(x, y) => {
                if self.drag_offer().is_some() {
                    self.cancel_drag();
                }
                let p = [x, y];
                let hit = if self.devices.sources.is_empty()
                    && self.devices.selection.enabled.is_empty()
                {
                    None
                } else {
                    self.device_hit(p)
                };
                self.devices.pending = hit
                    .and_then(|h| {
                        self.ancestor_device(h, |a| self.devices.sources.contains_key(&a))
                    })
                    .map(|h| (h, p));
                self.selection_press(hit, p, now);
            }
            Input::Up(x, y) => {
                if self.devices.selection.pending_collapse.take() == Some([x, y]) {
                    self.clear_text_selection();
                }
                self.devices.pending = None;
                self.devices.edge = None;
                self.devices.selection.anchor = None;
                if let Some(offer) = self.drag_offer().cloned() {
                    if !self.move_drag_source(Some([x, y]), self.devices.modifiers) {
                        self.cancel_drag();
                        return true;
                    }
                    let accepted = self.drop_offer_effect(&offer, [x, y]);
                    self.finish_drag_source(accepted);
                    return true;
                }
            }
            _ => {}
        }
        false
    }
    pub(super) fn devices_move(&mut self, p: [i32; 2]) -> bool {
        if self
            .devices
            .selection
            .pending_collapse
            .is_some_and(|start| start != p)
        {
            self.devices.selection.pending_collapse = None;
        }
        if let Some((h, start)) = self.devices.pending
            && (0..2).any(|i| p[i].abs_diff(start[i]) as f32 >= 4. * self.scale)
            && let Some((_, mut o)) = self.devices.sources.get(&h).cloned()
        {
            self.devices.pending = None;
            self.cancel_pointer_press();
            self.clear_text_selection();
            self.dirty.invalidate();
            self.devices.source_modifiers = self.devices.modifiers;
            if self
                .devices
                .start
                .as_mut()
                .is_some_and(|f| f(h, p, &mut o, self.devices.source_modifiers))
            {
                return true;
            }
            self.devices.generation = self.devices.generation.wrapping_add(1);
            self.devices.dragging = Some((h, o, p));
        } else if !self.move_drag_source(Some(p), self.devices.modifiers) {
            if let Some(veto) = &mut self.devices.remote_veto {
                *veto = true;
            } else {
                self.cancel_drag();
            }
            return true;
        }
        if let Some(o) = self.drag_offer().cloned() {
            self.drag_over(&o, p);
            return true;
        }
        if let Some((h, _)) = self.devices.selection.anchor {
            self.track_edge(Some(h), p);
            self.selection_motion(p);
        } else if let Some(h) = self.grid_select_owner() {
            self.track_edge(Some(h), p);
        } else {
            #[cfg(feature = "text-input")]
            if let Some(h) = self.captured().filter(|&h| {
                self.focused() == Some(h) && self.editor(h).is_some_and(Editor::is_selectable)
            }) {
                let axis = usize::from(self.editor(h).unwrap().is_multiline());
                let prev = self.devices.edge.filter(|v| v.0 == h);
                self.devices.edge = self
                    .edge_speed(h, p)
                    .filter(|v| v[axis] != 0.)
                    .map(|_| (h, p, prev.map_or_else(|| self.clock_now(), |v| v.2)));
            }
        }
        false
    }
    fn track_edge(&mut self, hit: Option<Handle>, p: [i32; 2]) {
        let owner = hit.and_then(|h| self.ancestor_device(h, |a| self.scrolls.contains_key(&a)));
        self.devices.edge = owner.and_then(|h| {
            let v = self.edge_speed(h, p)?;
            if v == [0., 0.] {
                return None;
            }
            let time = self
                .devices
                .edge
                .filter(|v| v.0 == h)
                .map_or_else(|| self.clock_now(), |v| v.2);
            Some((h, p, time))
        })
    }
    fn edge_speed(&self, h: Handle, p: [i32; 2]) -> Option<[f64; 2]> {
        if self.hidden(h) || !self.input_scope(h) {
            return None;
        }
        let r = self.nodes.get(&h.1)?.draw?.clip.edges();
        let mut v = [0.; 2];
        for i in 0..2 {
            let margin = (24. * self.scale as f64).min((r[i + 2] as f64 - r[i] as f64) / 2.);
            if margin <= 0. {
                continue;
            }
            let a = p[i] as f64 - r[i] as f64;
            let b = r[i + 2] as f64 - p[i] as f64;
            v[i] = ((margin - b).max(0.) - (margin - a).max(0.)).clamp(-margin, margin) * 960.
                / margin;
        }
        Some(v)
    }
    /// Scroll an edge zone by elapsed time. Speed is in logical pixels per second.
    pub fn auto_scroll(
        &mut self,
        h: Handle,
        p: [i32; 2],
        elapsed: Duration,
    ) -> Result<bool, Error> {
        self.check(h)?;
        let (x, _) = self.horizontal_range(h).ok_or(Error::Invalid)?;
        let (y, _) = self.scroll_range(h).ok_or(Error::Invalid)?;
        let Some([vx, vy]) = self.edge_speed(h, p) else {
            return Ok(false);
        };
        let dt = elapsed.as_secs_f64().min(0.1);
        self.scroll_xy(h, x + vx * dt, y + vy * dt)
    }
    pub(super) fn refresh_edge_selection(&mut self) {
        let Some((h, [x, y], _)) = self.devices.edge else {
            return;
        };
        let Some(d) = self.nodes.get(&h.1).and_then(|n| n.draw) else {
            self.devices.edge = None;
            return;
        };
        let [l, t, r, b] = d.clip.edges();
        let p = [x.clamp(l, r - 1), y.clamp(t, b - 1)];
        if self.grid_select_owner() == Some(h) {
            self.grid_motion(p[0], p[1])
        } else if let Some((anchor, _)) = self.devices.selection.anchor {
            // A document drag can cross the scroller's boundary. Reproject
            // from the real pointer after layout, just as on pointer motion.
            // Local native ranges retain their clamped auto-scroll endpoint.
            let document = self.nodes[&anchor.1].document_text.is_some();
            self.selection_motion(if document { [x, y] } else { p })
        }
    }
    pub(super) fn edge_deadline(&self) -> Option<clock::Instant> {
        self.devices.edge?.2.checked_add(Duration::from_millis(16))
    }
    pub(super) fn tick_edge(&mut self, now: clock::Instant) -> bool {
        let Some((h, p, t)) = self.devices.edge else {
            return false;
        };
        if self.edge_deadline().is_none_or(|v| now < v) {
            return false;
        }
        #[cfg(feature = "text-input")]
        if let Some(e) = self.editor(h)
            && self.drag_offer().is_none()
        {
            let axis = usize::from(e.is_multiline());
            if self.captured() != Some(h)
                || self.focused() != Some(h)
                || !e.is_selectable()
                || e.composing()
            {
                self.devices.edge = None;
                return false;
            }
            let old = e.position();
            let mut target = p;
            let speed = self.edge_speed(h, p).map_or(0., |s| s[axis]);
            if speed == 0. {
                self.devices.edge = None;
                return false;
            }
            let delta =
                (speed * clock::since(now, t).as_secs_f64().min(0.1) * f64::from(self.scale))
                    .round() as i32;
            let bounds = self.nodes[&h.1].draw.unwrap().clip.edges();
            target[axis] = (if speed > 0. {
                bounds[axis + 2]
            } else {
                bounds[axis]
            })
            .saturating_add(delta);
            self.place_caret_at(target[0], target[1], true);
            let moved = self.editor(h).is_some_and(|e| e.position() != old);
            self.devices.edge = moved.then_some((h, p, now));
            return moved;
        }
        if !self
            .auto_scroll(h, p, clock::since(now, t))
            .unwrap_or(false)
        {
            self.devices.edge = None;
            return false;
        }
        self.devices.edge = Some((h, p, now));
        true
    }
}

// Scene teardown can bypass explicit source removal. Do not call user code
// while unwinding a panic from an event handler.
impl Drop for Devices {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Some((h, _, point)) = self.dragging.take()
            && let Some(end) = &mut self.end
        {
            end(h, point, None, self.source_modifiers);
        }
    }
}
