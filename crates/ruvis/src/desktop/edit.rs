use super::*;
use crate::ui::Edit;
use winit::event::{Ime, KeyEvent};
impl<F: FnMut(&Scene, &Stats, &Wake), G: FnMut(&mut Scene, Handle)> Host<F, G> {
    pub(super) fn editing(&self) -> bool {
        self.scene
            .focused()
            .and_then(|h| self.scene.editor(h))
            .is_some()
    }
    pub(super) fn sync_ime(&mut self) {
        let enabled = self.editing();
        if let Some(w) = &self.window {
            if enabled != self.ime_allowed {
                w.set_ime_allowed(enabled);
                self.ime_allowed = enabled;
            }
            if let Some([x, y, h]) = self.scene.caret_area() {
                w.set_ime_cursor_area(
                    winit::dpi::PhysicalPosition::new(x, y),
                    winit::dpi::PhysicalSize::new(1u32, h as u32),
                );
            }
        }
    }
    fn edit(&mut self, cmd: Edit) {
        if self.scene.edit(cmd) {
            self.window.as_ref().unwrap().request_redraw()
        }
    }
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
        if self.shortcut
            && let Key::Character(c) = key
            && self.scene.gesture(
                self.scene.focused().unwrap_or(self.scene.root()),
                crate::ui::Gesture::Shortcut(c.to_lowercase(), self.shift),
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
                    Key::Named(NamedKey::Tab) => self.route(Input::Tab(self.shift)),
                    Key::Named(NamedKey::Escape) => self.route(Input::Cancel),
                    Key::Named(NamedKey::Enter | NamedKey::Space) => self.route(Input::Activate),
                    _ => {}
                }
            }
            return;
        }
        let editor = self.scene.editor(self.scene.focused().unwrap()).unwrap();
        if editor.composing() {
            if matches!(key, Key::Named(NamedKey::Escape)) {
                self.edit(Edit::Cancel)
            }
            return;
        }
        if self.shortcut {
            if let Key::Character(c) = key {
                match c.to_ascii_lowercase().as_str() {
                    "a" => self.edit(Edit::All),
                    "z" if !self.shift => self.edit(Edit::Undo),
                    "z" | "y" => self.edit(Edit::Redo),
                    "c" | "x" if !editor.selected().is_empty() => {
                        let selected = editor.selected().to_string();
                        if self.clipboard.is_none() {
                            self.clipboard = arboard::Clipboard::new().ok();
                        }
                        if let Some(cb) = &mut self.clipboard {
                            if cb.set_text(selected).is_ok() && c.eq_ignore_ascii_case("x") {
                                self.edit(Edit::Delete)
                            }
                        }
                    }
                    "v" => {
                        if self.clipboard.is_none() {
                            self.clipboard = arboard::Clipboard::new().ok();
                        }
                        if let Some(text) = self.clipboard.as_mut().and_then(|c| c.get_text().ok())
                        {
                            self.edit(Edit::Commit(text))
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        match key {
            Key::Named(NamedKey::Tab) => self.route(Input::Tab(self.shift)),
            Key::Named(NamedKey::Escape) => self.route(Input::Cancel),
            Key::Named(NamedKey::ArrowUp) if editor.is_multiline() => {
                self.edit(Edit::Up(self.shift))
            }
            Key::Named(NamedKey::ArrowDown) if editor.is_multiline() => {
                self.edit(Edit::Down(self.shift))
            }
            Key::Named(NamedKey::Enter) if editor.is_multiline() => {
                self.edit(Edit::Commit("\n".into()))
            }
            Key::Named(NamedKey::ArrowLeft) => self.edit(Edit::Left(self.shift)),
            Key::Named(NamedKey::ArrowRight) => self.edit(Edit::Right(self.shift)),
            Key::Named(NamedKey::Home) => self.edit(Edit::Home(self.shift)),
            Key::Named(NamedKey::End) => self.edit(Edit::End(self.shift)),
            Key::Named(NamedKey::Backspace) => self.edit(Edit::Backspace),
            Key::Named(NamedKey::Delete) => self.edit(Edit::Delete),
            _ => {
                if let Some(text) = event.text {
                    self.edit(Edit::Commit(text.to_string()))
                }
            }
        }
    }
}
