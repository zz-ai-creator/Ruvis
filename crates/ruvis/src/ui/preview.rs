//! Synchronous host preview. All points are physical client pixels.
use super::*;

/// Notification before legacy routing. Capture notifications are informational.
#[derive(Clone, Debug)]
pub enum RawInput {
    /// Logical key edge and optional physical key name.
    Key {
        /// Effective scene target.
        target: Handle,
        /// Key state and modifiers.
        event: KeyInput,
        /// Physical key name when available.
        code: Option<String>,
    },
    /// Effective delivery target, actual hit and changed button (-1 for motion).
    Pointer {
        /// Effective scene target.
        target: Option<Handle>,
        /// Physical hit before capture.
        hit: Option<Handle>,
        /// Pointer sample in client pixels.
        contact: Contact,
        /// Changed button, or minus one for motion.
        button: i16,
        /// Pressed buttons after this edge (primary 1, secondary 2, middle 4).
        buttons: u16,
        /// First active pointer of the device class.
        is_primary: bool,
        /// Current modifiers.
        modifiers: ActivationModifiers,
    },
    /// Positive right/down, in physical pixels or lines.
    Wheel {
        /// Effective scene target.
        target: Option<Handle>,
        /// Physical client coordinates.
        position: [f64; 2],
        /// Signed horizontal and vertical movement.
        delta: [f64; 2],
        /// True for line units, false for pixels.
        lines: bool,
        /// Current modifiers.
        modifiers: ActivationModifiers,
    },
    /// Logical pointer capture changed, independently of button activation.
    Capture {
        /// Host pointer identifier.
        id: u64,
        /// Effective scene target.
        target: Handle,
        /// True on acquisition, false on loss.
        gained: bool,
    },
}
/// The host owns propagation. Cancellation only controls the native default.
#[derive(Default, Clone, Copy, Debug)]
pub struct RawReply {
    /// Consume this input before native action dispatch.
    pub prevent_default: bool,
    /// Leave unchanged, release, or retarget this active pointer.
    pub capture: Option<Option<Handle>>,
}
struct ActivePointer {
    contact: Contact,
    capture: Option<Handle>,
    buttons: u16,
    primary: bool,
}
type ActivationHook = Box<dyn FnMut(&Scene, Handle, Input, ActivationModifiers) -> bool>;
type ComposingRoute = Box<dyn FnMut(&mut Scene, Handle, &KeyInput, Option<&str>) -> bool>;
type Hook = Box<dyn FnMut(&Scene, &RawInput) -> RawReply>;
#[derive(Default)]
pub(super) struct Preview {
    pub(super) composing_keys: bool,
    pub(super) routing_composition: bool,
    composing_route: Option<ComposingRoute>,
    route_changed: bool,
    screen_origin: Option<[i32; 2]>,
    hook: Option<Hook>,
    activation: Option<ActivationHook>,
    clipboard: Option<ClipboardHook>,
    clipboard_error: Option<ClipboardErrorHook>,
    #[cfg(feature = "text-input")]
    key_value: Option<KeyValueRequest>,
    #[cfg(feature = "text-input")]
    pub(super) composition_start: Option<CompositionStart>,
    #[cfg(feature = "text-input")]
    pub(super) composition_transfer: Option<CompositionTransfer>,
    #[cfg(feature = "text-input")]
    pub(super) before: Option<Before>,
    #[cfg(feature = "text-input")]
    pub(super) after: Option<After>,
    active: HashMap<u64, ActivePointer>,
}
impl Scene {
    /// Physical screen position of the client origin during synchronous desktop
    /// input dispatch. Absent outside dispatch and on unsupported platforms.
    pub fn event_screen_origin(&self) -> Option<[i32; 2]> {
        self.preview.screen_origin
    }
    #[cfg(feature = "window")]
    pub(crate) fn set_event_screen_origin(&mut self, value: Option<[i32; 2]>) {
        self.preview.screen_origin = value;
    }
    /// Scale from scene logical units to physical client pixels.
    pub fn scale_factor(&self) -> f32 {
        self.scale
    }

    /// Veto an eligible activation before tracing and delivery to the application.
    /// Returning true does not undo preceding pointer, focus or key state changes.
    /// Read modifiers from the argument, not the last successful activation.
    pub fn on_activation_preview(
        &mut self,
        f: impl FnMut(&Scene, Handle, Input, ActivationModifiers) -> bool + 'static,
    ) {
        self.preview.activation = Some(Box::new(f));
    }
    /// Remove the activation hook independently of raw event preview.
    pub fn clear_activation_preview(&mut self) {
        self.preview.activation = None;
    }
    pub(super) fn veto_activation(
        &mut self,
        h: Handle,
        event: Input,
        modifiers: ActivationModifiers,
    ) -> bool {
        let Some(mut f) = self.preview.activation.take() else {
            return false;
        };
        let veto = f(self, h, event, modifiers);
        self.preview.activation = Some(f);
        veto
    }
    /// Install a single synchronous host bridge. Replacement releases prior captures.
    pub fn on_raw_input(&mut self, f: impl FnMut(&Scene, &RawInput) -> RawReply + 'static) {
        self.clear_raw_input();
        self.preview.hook = Some(Box::new(f));
    }
    /// Disconnect the bridge after cancelling its active pointers.
    pub fn clear_raw_input(&mut self) {
        self.cancel_raw_pointers();
        self.preview.hook = None;
    }
    pub(crate) fn has_raw_input(&self) -> bool {
        self.preview.hook.is_some()
    }
    fn emit_raw(&mut self, event: RawInput) -> RawReply {
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        if let RawInput::Capture { id, target, gained } = &event {
            self.live_event(|_|serde_json::json!({"kind":"pointerCapture","node":super::inspector::id(*target),"pointer":id.to_string(),"gained":gained}));
        }
        let Some(mut hook) = self.preview.hook.take() else {
            return RawReply::default();
        };
        let reply = hook(self, &event);
        self.preview.hook = Some(hook);
        reply
    }
    /// Replace raw key preview only during enabled composing-key preview.
    /// Return true for preventDefault. Finish any nested focus changes before
    /// resuming propagation. Remaining writes are polled for the original editor.
    /// Recursive key routing during the callback is suppressed.
    pub fn on_composing_key_route(
        &mut self,
        f: impl FnMut(&mut Scene, Handle, &KeyInput, Option<&str>) -> bool + 'static,
    ) {
        self.preview.composing_route = Some(Box::new(f));
        self.preview.route_changed = true;
    }
    /// Restore the raw key preview for subsequent composing keys.
    pub fn clear_composing_key_route(&mut self) {
        self.preview.composing_route = None;
        self.preview.route_changed = true;
    }
    pub(super) fn preview_composing_key(
        &mut self,
        target: Handle,
        event: &KeyInput,
        code: Option<&str>,
    ) -> bool {
        let Some(mut route) = self.preview.composing_route.take() else {
            return self.preview_key(target, event, code);
        };
        self.preview.routing_composition = true;
        self.preview.route_changed = false;
        let prevented = route(self, target, event, code);
        self.preview.routing_composition = false;
        if !self.preview.route_changed {
            self.preview.composing_route = Some(route);
        }
        #[cfg(feature = "text-input")]
        self.apply_key_writes(target);
        prevented
    }
    pub(super) fn preview_key(
        &mut self,
        target: Handle,
        event: &KeyInput,
        code: Option<&str>,
    ) -> bool {
        if !self.has_raw_input() {
            return false;
        }
        let prevented = self
            .emit_raw(RawInput::Key {
                target,
                event: event.clone(),
                code: code.map(String::from),
            })
            .prevent_default;
        #[cfg(feature = "text-input")]
        self.apply_key_writes(target);
        prevented
    }
    #[cfg(feature = "text-input")]
    fn apply_key_writes(&mut self, target: Handle) {
        if self.preview.key_value.is_some()
            && self.editor(target).is_some_and(|e| !e.is_password())
            && let Some(mut request) = self.preview.key_value.take()
        {
            let values = request(self, target);
            self.preview.key_value = Some(request);
            for value in values {
                // The immutable callback cannot remove or protect the checked editor.
                self.set_editor_value(target, &value)
                    .expect("validated key target");
            }
        }
    }
    /// Current explicit capture for the preview stream, not OS mouse capture.
    pub fn pointer_capture(&self, id: u64) -> Option<Handle> {
        self.preview.active.get(&id)?.capture
    }
    /// Transfer or release an active preview pointer. Lost precedes gained.
    pub fn set_pointer_capture(&mut self, id: u64, target: Option<Handle>) -> Result<(), Error> {
        if let Some(h) = target {
            self.check(h)?;
            if !self.input_scope(h) || self.hidden(h) {
                return Err(Error::Invalid);
            }
        }
        let slot = &mut self
            .preview
            .active
            .get_mut(&id)
            .ok_or(Error::Invalid)?
            .capture;
        if *slot == target {
            return Ok(());
        }
        if let Some(target) = slot.take() {
            self.emit_raw(RawInput::Capture {
                id,
                target,
                gained: false,
            });
        }
        if let Some(target) = target {
            self.preview.active.get_mut(&id).unwrap().capture = Some(target);
            self.emit_raw(RawInput::Capture {
                id,
                target,
                gained: true,
            });
        }
        Ok(())
    }
    pub(super) fn raw_owner(&self, h: Handle) -> bool {
        self.preview.active.values().any(|v| v.capture == Some(h))
    }
    pub(super) fn release_inert_captures(&mut self) {
        while let Some(h) = self
            .preview
            .active
            .values()
            .filter_map(|v| v.capture)
            .find(|&h| self.inert_subtree(h))
        {
            self.release_raw_owner(h);
        }
    }
    pub(super) fn release_raw_owner(&mut self, h: Handle) {
        while let Some((&id, _)) = self
            .preview
            .active
            .iter()
            .find(|(_, v)| v.capture == Some(h))
        {
            let _ = self.set_pointer_capture(id, None);
        }
    }
    /// End preview streams on loss of host focus.
    pub fn cancel_raw_pointers(&mut self) {
        while let Some(mut c) = self.preview.active.values().next().map(|p| p.contact) {
            c.phase = PointerPhase::Cancel;
            self.preview_pointer(c, -1, Default::default());
        }
    }
    #[cfg(feature = "inspector")]
    pub(super) fn inspect_captures(&self) -> Vec<(u64, Handle)> {
        let mut captures: Vec<_> = self
            .preview
            .active
            .iter()
            .filter_map(|(&id, pointer)| pointer.capture.map(|h| (id, h)))
            .collect();
        captures.sort_unstable_by_key(|entry| entry.0);
        captures
    }

    pub(super) fn raw_hit(&self, [x, y]: [f64; 2]) -> Option<Handle> {
        self.hit_where(x.floor() as i32, y.floor() as i32, |h| {
            self.input_scope(h) && !self.hidden(h)
        })
    }
    /// Call once before the embedded host's native pointer action. True suppresses
    /// that action. Terminal edges always release explicit capture after delivery.
    pub fn preview_pointer(
        &mut self,
        contact: Contact,
        button: i16,
        modifiers: ActivationModifiers,
    ) -> bool {
        if !self.has_raw_input() {
            return false;
        }
        let id = contact.id;
        if !contact.position.iter().all(|v| v.is_finite()) {
            return true;
        }
        let mut buttons = 0;
        let mut is_primary = contact.device == PointerDevice::Mouse
            || !self
                .preview
                .active
                .values()
                .any(|p| p.contact.device == contact.device);
        if contact.phase == PointerPhase::Start {
            self.preview.active.entry(id).or_insert(ActivePointer {
                contact,
                capture: None,
                buttons: 0,
                primary: is_primary,
            });
        }
        if let Some(v) = self.preview.active.get_mut(&id) {
            if v.contact.device != contact.device {
                return true;
            }
            let bit = match button {
                1 => 4,
                2 => 2,
                0..=15 => 1u16 << button,
                _ if contact.device != PointerDevice::Mouse => 1,
                _ => 0,
            };
            v.buttons = match contact.phase {
                PointerPhase::Start => v.buttons | bit,
                PointerPhase::End => v.buttons & !bit,
                PointerPhase::Cancel => 0,
                PointerPhase::Move => v.buttons,
            };
            buttons = v.buttons;
            is_primary = v.primary;
            v.contact = contact;
        }
        if self
            .pointer_capture(id)
            .is_some_and(|h| !self.input_scope(h) || self.hidden(h))
        {
            let _ = self.set_pointer_capture(id, None);
        }
        // Hover may enter a hint, while actions and wheel routing pass through it.
        let hit = if contact.phase == PointerPhase::Move
            && self.hint.is_some()
            && self.pointer_capture(id).is_none()
            && buttons == 0
        {
            let [x, y] = contact.position.map(|v| v.floor() as i32);
            self.hit_where(x, y, |h| self.in_scope(h) && !self.hidden(h))
        } else {
            self.raw_hit(contact.position)
        };
        let target = self.pointer_capture(id).or(hit);
        let reply = self.emit_raw(RawInput::Pointer {
            target,
            hit,
            contact,
            button,
            buttons,
            is_primary,
            modifiers,
        });
        if contact.device == PointerDevice::Mouse {
            match contact.phase {
                PointerPhase::Start if button == 0 => {
                    // Veto skips Input::Down, but the physical navigation source
                    // still changes. Leave focus visibility and capture independent.
                    if is_primary && reply.prevent_default {
                        self.note_pointer_source();
                    }
                    self.input.preview_press =
                        hit.filter(|_| reply.prevent_default).map(|h| (id, h));
                }
                PointerPhase::End | PointerPhase::Cancel
                    if buttons & 1 == 0
                        && self
                            .input
                            .preview_press
                            .is_some_and(|(owner, _)| owner == id) =>
                {
                    self.input.preview_press = None;
                }
                _ => {}
            }
        }
        if matches!(contact.phase, PointerPhase::End | PointerPhase::Cancel) && buttons == 0 {
            let _ = self.set_pointer_capture(id, None);
            self.preview.active.remove(&id);
        } else if let Some(h) = reply.capture {
            let _ = self.set_pointer_capture(id, h);
        }
        reply.prevent_default
    }
    /// Preview a wheel input before applying native scrolling.
    pub fn preview_wheel(
        &mut self,
        position: [f64; 2],
        delta: [f64; 2],
        lines: bool,
        modifiers: ActivationModifiers,
    ) -> bool {
        self.has_raw_input()
            && self
                .emit_raw(RawInput::Wheel {
                    target: self.raw_hit(position),
                    position,
                    delta,
                    lines,
                    modifiers,
                })
                .prevent_default
    }
}

/// Effect on the committed text at the end of a scene edit, before model reconciliation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOutcome {
    /// Vetoed by the synchronous host.
    Prevented,
    /// The editor disallows this command.
    ReadOnly,
    /// No committed change, including composition and selection updates.
    Unchanged,
    /// Committed text differs from the previous value.
    Changed,
}
#[cfg(feature = "text-input")]
type CompositionTransfer = Box<dyn FnMut(&Scene, Handle, &str, bool, &str)>;
#[cfg(feature = "text-input")]
type CompositionStart = Box<dyn FnMut(&Scene, Handle) -> bool>;
#[cfg(feature = "text-input")]
type Before = Box<dyn FnMut(&Scene, Handle, &Edit) -> bool>;
#[cfg(feature = "text-input")]
type KeyValueRequest = Box<dyn FnMut(&Scene, Handle) -> Vec<String>>;
#[cfg(feature = "text-input")]
type After = Box<dyn FnMut(&Scene, Handle, &Edit, EditOutcome)>;
#[cfg(feature = "text-input")]
impl Scene {
    /// Opt into committing live preedit on an explicit focus transfer to
    /// another eligible control. Runs with the original focus after commit,
    /// instead of ordinary edit callbacks. Receives the preedit text and
    /// whether committed text changed, then the old committed text.
    /// Never exposes password fields.
    /// Pointer defaults, Tab, window blur and focus removal are unaffected.
    pub fn on_composition_focus_transfer(
        &mut self,
        f: impl FnMut(&Scene, Handle, &str, bool, &str) + 'static,
    ) {
        self.preview.composition_transfer = Some(Box::new(f));
    }
    /// Restore ordinary cancellation on explicit focus transfer.
    pub fn clear_composition_focus_transfer(&mut self) {
        self.preview.composition_transfer = None;
    }
    /// Drain an explicit assignment to the unprotected editor targeted by a raw
    /// key preview. Runs after key down or up, even if canceled, before defaults.
    /// An IME-owned key stays IME-owned if the write clears its preedit.
    pub fn on_key_value_request(
        &mut self,
        mut f: impl FnMut(&Scene, Handle) -> Option<String> + 'static,
    ) {
        self.on_key_value_requests(move |scene, h| f(scene, h).into_iter().collect());
    }
    /// Replace the single or batch key assignment hook. Apply every value
    /// in order before defaults: even a round trip can end a composition
    /// or move a selection. An empty vector leaves the editor untouched.
    pub fn on_key_value_requests(
        &mut self,
        f: impl FnMut(&Scene, Handle) -> Vec<String> + 'static,
    ) {
        self.preview.key_value = Some(Box::new(f));
    }
    /// Stop taking editor assignments from the key preview stream.
    pub fn clear_key_value_request(&mut self) {
        self.preview.key_value = None;
    }
    /// Preview the first nonempty preedit before the ordinary edit hook.
    /// True suppresses the session through commit or cancellation. An empty
    /// preedit before commit does not release a veto. A new nonempty preedit
    /// after that empty marker starts a fresh session. Direct commits bypass
    /// this hook. This affects editor state, not the platform candidate UI.
    pub fn on_composition_start(&mut self, f: impl FnMut(&Scene, Handle) -> bool + 'static) {
        self.preview.composition_start = Some(Box::new(f));
    }
    /// Remove the start hook without revoking a pending veto.
    pub fn clear_composition_start(&mut self) {
        self.preview.composition_start = None;
    }
    /// Install a trusted host observer. True vetoes commands except preedit and cancellation.
    /// Treat edit payloads as sensitive, including paste and password input.
    pub fn on_edit_preview(&mut self, f: impl FnMut(&Scene, Handle, &Edit) -> bool + 'static) {
        self.preview.before = Some(Box::new(f))
    }
    /// Detach the pre-edit callback.
    pub fn clear_edit_preview(&mut self) {
        self.preview.before = None
    }
    /// Inspect the result of a command addressed to a focused editor.
    pub fn on_edit_result(&mut self, f: impl FnMut(&Scene, Handle, &Edit, EditOutcome) + 'static) {
        self.preview.after = Some(Box::new(f))
    }
    /// Detach the post-edit callback.
    pub fn clear_edit_result(&mut self) {
        self.preview.after = None
    }
}

/// User-initiated text clipboard actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardCommand {
    /// Copy selected text.
    Copy,
    /// Copy before requesting deletion.
    Cut,
    /// Read text before requesting insertion.
    Paste,
}
/// Synchronous response to a clipboard command.
#[derive(Default, Debug, PartialEq, Eq)]
pub enum ClipboardReply {
    /// Continue the native action.
    #[default]
    Default,
    /// Consume without writing or editing.
    Cancel,
    /// Replace copy/cut with a text write only. Cancels paste without writing.
    Write(String),
}
type ClipboardHook = Box<dyn FnMut(Handle, ClipboardCommand, Option<&str>) -> ClipboardReply>;
type ClipboardErrorHook = Box<dyn FnMut(Handle, ClipboardCommand, &str)>;
impl Scene {
    /// Only paste exposes text, after a successful host read.
    pub fn on_clipboard_preview(
        &mut self,
        f: impl FnMut(Handle, ClipboardCommand, Option<&str>) -> ClipboardReply + 'static,
    ) {
        self.preview.clipboard = Some(Box::new(f))
    }
    /// Unregister clipboard preview.
    pub fn clear_clipboard_preview(&mut self) {
        self.preview.clipboard = None;
    }
    /// Observe failures reported by the host adapter.
    pub fn on_clipboard_error(&mut self, f: impl FnMut(Handle, ClipboardCommand, &str) + 'static) {
        self.preview.clipboard_error = Some(Box::new(f))
    }
    /// Unregister clipboard error reporting.
    pub fn clear_clipboard_error(&mut self) {
        self.preview.clipboard_error = None;
    }
    /// Dispatch a trusted shortcut or menu command. Returns true when consumed
    /// (including cancellation), false when unavailable, or the adapter error.
    pub fn dispatch_clipboard(
        &mut self,
        cmd: ClipboardCommand,
        cb: &mut dyn Clipboard,
    ) -> Result<bool, String> {
        use ClipboardCommand::*;
        let h = self.focused().unwrap_or(self.root());
        #[cfg(feature = "text-input")]
        let selection = if let Some(e) = self.editor(h) {
            if e.composing()
                || (cmd != Copy && e.is_read_only())
                || (cmd != Paste && e.is_password())
            {
                return Ok(false);
            }
            e.clipboard_text()
                .filter(|_| cmd != Paste)
                .map(str::to_owned)
        } else if cmd == Copy {
            let text = self.selected_text("\n");
            if text.is_empty() {
                return Ok(false);
            }
            Some(text)
        } else {
            return Ok(false);
        };
        #[cfg(not(feature = "text-input"))]
        let selection = if cmd == Copy {
            let text = self.selected_text("\n");
            if text.is_empty() {
                return Ok(false);
            }
            Some(text)
        } else {
            return Ok(false);
        };
        let result = (|| {
            let data = if cmd == Paste {
                let Transfer::Text(s) = cb.read("text/plain")? else {
                    return Err(String::from("expected text/plain"));
                };
                Some(s)
            } else {
                None
            };
            match self
                .preview
                .clipboard
                .as_mut()
                .map(|f| f(h, cmd, data.as_deref()))
                .unwrap_or_default()
            {
                ClipboardReply::Cancel => return Ok(true),
                ClipboardReply::Write(text) => {
                    if cmd != Paste {
                        cb.write(Transfer::Text(text))?;
                    }
                    return Ok(true);
                }
                ClipboardReply::Default => {}
            }
            if let Some(text) = data {
                #[cfg(feature = "text-input")]
                self.edit(Edit::Paste(text));
                #[cfg(not(feature = "text-input"))]
                let _ = text;
            } else if let Some(text) = selection {
                cb.write(Transfer::Text(text))?;
                #[cfg(feature = "text-input")]
                if cmd == Cut {
                    self.edit(Edit::Cut);
                }
            } else {
                return Ok(false);
            }
            Ok(true)
        })();
        if let (Err(e), Some(f)) = (&result, &mut self.preview.clipboard_error) {
            f(h, cmd, e);
        }
        result
    }
}
