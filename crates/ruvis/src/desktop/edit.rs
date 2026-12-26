use super::*;
#[cfg(feature = "text-input")]
use crate::ui::Edit;
#[cfg(feature = "text-input")]
use winit::event::Ime;
use winit::event::KeyEvent;
#[cfg(feature = "text-input")]
fn vertical_edit(editor: &crate::ui::Editor, down: bool, extend: bool) -> Edit {
    if editor.is_multiline() {
        return if down {
            Edit::Down(extend)
        } else {
            Edit::Up(extend)
        };
    }
    // A read-only field collapses to the start in either direction.
    // Extending the selection still uses the requested endpoint.
    if down && (extend || !editor.is_read_only()) {
        Edit::End(extend)
    } else {
        Edit::Home(extend)
    }
}

impl<F: FnMut(&Scene, &Stats, &Wake), G: FnMut(&mut Scene, Handle)> Host<F, G> {
    #[cfg(not(feature = "text-input"))]
    pub(super) fn editing(&self) -> bool {
        false
    }
    #[cfg(not(feature = "text-input"))]
    pub(super) fn sync_ime(&mut self) {}
    #[cfg(feature = "text-input")]
    pub(super) fn editing(&self) -> bool {
        self.scene
            .focused()
            .and_then(|h| self.scene.editor(h))
            .is_some()
    }
    #[cfg(feature = "text-input")]
    pub(super) fn sync_ime(&mut self) {
        let editor = self.scene.focused().and_then(|h| self.scene.editor(h));
        let enabled = editor.is_some_and(|e| !e.is_read_only());
        if let Some(w) = &self.window {
            if enabled {
                w.set_ime_purpose(if editor.is_some_and(|e| e.is_password()) {
                    winit::window::ImePurpose::Password
                } else {
                    winit::window::ImePurpose::Normal
                });
            }
            if enabled != self.ime_allowed {
                w.set_ime_allowed(enabled);
                self.ime_allowed = enabled;
            }
            if enabled && let Some(rect) = self.scene.ime_anchor() {
                let [x, y, r, b] = rect.edges();
                w.set_ime_cursor_area(
                    winit::dpi::PhysicalPosition::new(x, y),
                    winit::dpi::PhysicalSize::new((r - x) as u32, (b - y) as u32),
                );
            } else if enabled && let Some([x, y, h]) = self.scene.caret_area() {
                w.set_ime_cursor_area(
                    winit::dpi::PhysicalPosition::new(x, y),
                    winit::dpi::PhysicalSize::new(1u32, h as u32),
                );
            }
        }
    }
    #[cfg(feature = "clipboard")]
    fn clipboard_action(&mut self, cmd: crate::ui::ClipboardCommand) -> bool {
        if matches!(
            self.scene.dispatch_clipboard(cmd, &mut self.clipboard),
            Ok(false)
        ) {
            return false;
        }
        self.window.as_ref().unwrap().request_redraw();
        true
    }
    #[cfg(feature = "text-input")]
    fn edit(&mut self, cmd: Edit) {
        if self.scene.edit(cmd) {
            self.window.as_ref().unwrap().request_redraw()
        }
    }
    #[cfg(feature = "text-input")]
    pub(super) fn ime(&mut self, event: Ime) {
        match event {
            Ime::Enabled => {}
            Ime::Disabled => self.edit(Edit::Cancel),
            Ime::Preedit(text, range) => self.edit(Edit::Preedit(text, range)),
            Ime::Commit(text) => self.edit(Edit::Commit(text)),
        }
    }
    pub(super) fn key(&mut self, event: KeyEvent) {
        let key = &event.logical_key;
        let pressed = event.state == ElementState::Pressed;
        #[cfg(feature = "text-input")]
        let composing = self
            .scene
            .focused()
            .and_then(|h| self.scene.editor(h))
            .is_some_and(|e| e.composing());
        let m = self.modifiers;
        let shift = m.shift_key();
        let shortcut = if cfg!(target_os = "macos") {
            m.super_key()
        } else {
            m.control_key() && !m.alt_key()
        };
        let logical = match key {
            Key::Named(named) => Some(format!("{named:?}")),
            Key::Character(text) => Some(text.to_string()),
            _ => None,
        };
        if let Some(key) = logical {
            let edge = crate::ui::KeyInput {
                key,
                pressed,
                repeat: event.repeat,
                shift,
                ctrl: m.control_key(),
                alt: m.alt_key(),
                meta: m.super_key(),
            };
            let before = self.scene.last_input_modality();
            let code = match event.physical_key {
                winit::keyboard::PhysicalKey::Code(c) => Some(std::format!("{c:?}")),
                _ => None,
            };
            #[cfg(feature = "text-input")]
            if composing {
                let target = self.scene.focused();
                if self.scene.route_composing_key(&edge, code.as_deref()) == Some(false)
                    && edge.pressed
                    && edge.key == "Escape"
                    && self.scene.focused() == target
                    && target
                        .and_then(|h| self.scene.editor(h))
                        .is_some_and(|e| e.composing())
                {
                    self.edit(Edit::Cancel);
                } else if edge.pressed && edge.key == "Escape" {
                    self.window.as_ref().unwrap().request_redraw();
                }
                return;
            }
            let handled = self.scene.route_physical_key(&edge, code.as_deref());
            if handled || before != self.scene.last_input_modality() {
                self.window.as_ref().unwrap().request_redraw();
            }
            if handled {
                return;
            }
            if let Some(activate) = self.scene.button_key(&edge) {
                if activate {
                    self.route_native(Input::Activate);
                }
                self.window.as_ref().unwrap().request_redraw();
                return;
            }
        }
        #[cfg(feature = "text-input")]
        if composing {
            return;
        }
        if !pressed {
            return;
        }

        #[cfg(feature = "clipboard")]
        if shortcut
            && !self.editing()
            && let Key::Character(c) = key
            && c.eq_ignore_ascii_case("c")
            && self.clipboard_action(crate::ui::ClipboardCommand::Copy)
        {
            return;
        }
        if shortcut
            && let Key::Character(c) = key
            && self.scene.gesture(
                self.scene.focused().unwrap_or(self.scene.root()),
                crate::ui::Gesture::Shortcut(c.to_lowercase(), shift),
            )
        {
            self.window.as_ref().unwrap().request_redraw();
            return;
        }
        if let Some(h) = self
            .scene
            .focused()
            .filter(|h| self.scene.scroll_range(*h).is_some())
        {
            use crate::ui::ScrollKey;
            let movement = match key {
                Key::Named(NamedKey::PageUp) => Some(ScrollKey::Page(-1)),
                Key::Named(NamedKey::PageDown) => Some(ScrollKey::Page(1)),
                Key::Named(NamedKey::ArrowDown) => Some(ScrollKey::Line(1)),
                Key::Named(NamedKey::ArrowUp) => Some(ScrollKey::Line(-1)),
                Key::Named(NamedKey::Home) => Some(ScrollKey::Start),
                Key::Named(NamedKey::End) => Some(ScrollKey::End),
                _ => None,
            };
            if let Some(m) = movement {
                if self.scene.scroll_key(h, m) {
                    self.window.as_ref().unwrap().request_redraw();
                }
                return;
            }
        }
        if !self.editing() {
            if !event.repeat {
                match key {
                    Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown)
                        if self.scene.active_popup().is_some() =>
                    {
                        self.route(Input::Tab(matches!(key, Key::Named(NamedKey::ArrowUp))))
                    }
                    Key::Named(NamedKey::Tab) => self.route(Input::Tab(shift)),
                    Key::Named(NamedKey::Escape) => self.route(Input::Cancel),
                    Key::Named(NamedKey::Enter | NamedKey::Space) => {
                        self.route_native(Input::Activate)
                    }
                    _ => {}
                }
            }
            #[cfg(feature = "text-input")]
            return;
        }
        #[cfg(feature = "text-input")]
        {
            let editor = self.scene.editor(self.scene.focused().unwrap()).unwrap();
            if shortcut {
                if let Key::Character(c) = key {
                    match c.to_ascii_lowercase().as_str() {
                        "a" => self.edit(Edit::All),
                        "x" | "v" if editor.is_read_only() => {}
                        "z" if !shift => self.edit(Edit::Undo),
                        "z" | "y" => self.edit(Edit::Redo),
                        #[cfg(feature = "clipboard")]
                        "c" | "x" | "v" => {
                            use crate::ui::ClipboardCommand::*;
                            self.clipboard_action(match c.to_ascii_lowercase().as_str() {
                                "c" => Copy,
                                "x" => Cut,
                                _ => Paste,
                            });
                        }
                        _ => {}
                    }
                }
                return;
            }
            match key {
                Key::Named(NamedKey::Tab) => self.route(Input::Tab(shift)),
                Key::Named(NamedKey::Escape) => self.route(Input::Cancel),
                Key::Named(direction @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => self.edit(
                    vertical_edit(editor, *direction == NamedKey::ArrowDown, shift),
                ),
                Key::Named(NamedKey::Enter) if editor.is_multiline() => {
                    self.edit(Edit::Type("\n".into()))
                }
                Key::Named(NamedKey::ArrowLeft) => self.edit(Edit::Left(shift)),
                Key::Named(NamedKey::ArrowRight) => self.edit(Edit::Right(shift)),
                Key::Named(NamedKey::Home) => self.edit(Edit::Home(shift)),
                Key::Named(NamedKey::End) => self.edit(Edit::End(shift)),
                Key::Named(NamedKey::Backspace) => self.edit(Edit::Backspace),
                Key::Named(NamedKey::Delete) => self.edit(Edit::Delete),
                _ => {
                    if let Some(text) = event.text {
                        self.edit(Edit::Type(text.to_string()))
                    }
                }
            }
        }
    }
}

#[cfg(all(test, feature = "text-input"))]
#[test]
fn single_line_vertical_keys_keep_the_selection_anchor_when_extended() {
    for readonly in [false, true] {
        let mut scene = Scene::new(160, 48, 1.).unwrap();
        let h = scene
            .append(scene.root(), Default::default(), crate::ui::Visual::Empty)
            .unwrap();
        scene.text_field(h, "Field", "a中b").unwrap();
        scene.set_editor_read_only(h, readonly).unwrap();
        scene.render().unwrap();
        scene.dispatch(Input::Tab(false));
        assert_eq!(scene.focused(), Some(h));
        for (down, extend, expected) in [
            (false, false, [0, 0]),
            (true, false, if readonly { [0, 0] } else { [5, 5] }),
            (true, true, [4, 5]),
            (false, true, [4, 0]),
        ] {
            assert!(scene.edit(Edit::End(false)));
            assert!(scene.edit(Edit::Left(false)));
            assert!(scene.edit(Edit::Left(true)));
            assert_eq!(scene.editor(h).unwrap().selection_offsets(), [4, 1]);
            let command = vertical_edit(scene.editor(h).unwrap(), down, extend);
            assert!(scene.edit(command));
            assert_eq!(scene.editor(h).unwrap().selection_offsets(), expected);
            assert_eq!(scene.editor(h).unwrap().text(), "a中b");
            assert_eq!(scene.focused(), Some(h));
        }
    }
}
