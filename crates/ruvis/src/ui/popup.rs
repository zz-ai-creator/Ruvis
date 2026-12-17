use super::*;
use taffy::{Position, style_helpers::length};
pub(super) struct Popup {
    pub root: Handle,
    pub owner: Handle,
    restore: Option<Handle>,
    pub modal: bool,
    side: bool,
}
impl Scene {
    /// Open a modal overlay below the anchor, flipping above it if needed.
    /// Append controls to the returned panel. Closing it disposes the subtree.
    pub fn popup(
        &mut self,
        owner: Handle,
        width: f32,
        height: f32,
        visual: Visual,
    ) -> Result<Handle, Error> {
        self.overlay(owner, width, height, visual, true, false)
    }
    /// Open a modal or modeless overlay. Side placement prefers the right of the anchor.
    pub fn overlay(
        &mut self,
        owner: Handle,
        width: f32,
        height: f32,
        visual: Visual,
        modal: bool,
        side: bool,
    ) -> Result<Handle, Error> {
        self.bounds(owner)?.ok_or(Error::Invalid)?;
        if !self.in_scope(owner)
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.
            || height <= 0.
        {
            return Err(Error::Invalid);
        }
        let [w, h] = self.logical_size();
        let width = width.min(w);
        let height = height.min(h);
        let style = Style {
            position: Position::Absolute,
            flex_direction: taffy::FlexDirection::Column,
            size: Size {
                width: length(width),
                height: length(height),
            },
            ..Default::default()
        };
        let root = self.append(self.root(), style, visual)?;
        self.popup.push(Popup {
            modal,
            side,
            root,
            owner,
            restore: self.focused(),
        });
        self.capture_control(None);
        if modal {
            self.focus_control(None);
        }
        Ok(root)
    }
    pub(super) fn popup_position(
        &self,
        key: NodeId,
        width: f32,
        height: f32,
    ) -> Option<(f32, f32)> {
        let p = self.popup.iter().find(|p| p.root.1 == key)?;
        if key != p.root.1 {
            return None;
        }
        let [l, t, r, b] = self.nodes[&p.owner.1].draw?.clip.edges();
        let [w, h] = self.logical_size();
        if p.side {
            let right = r as f32 / self.scale;
            let x = if right + width <= w {
                right
            } else {
                (l as f32 / self.scale - width).max(0.)
            };
            return Some((x, (t as f32 / self.scale).min(h - height).max(0.)));
        }
        let below = b as f32 / self.scale + 4.;
        let y = if below + height <= h {
            below
        } else {
            (t as f32 / self.scale - height - 4.).max(0.)
        };
        Some(((l as f32 / self.scale).min(w - width).max(0.), y))
    }
    /// Topmost overlay.
    pub fn active_popup(&self) -> Option<Handle> {
        self.popup.last().map(|p| p.root)
    }
    /// Dismiss the overlay and recover keyboard focus.
    pub fn dismiss(&mut self) -> bool {
        if let Some(h) = self.active_popup() {
            self.remove(h).is_ok()
        } else {
            false
        }
    }
    pub(crate) fn in_scope(&self, h: Handle) -> bool {
        let Some(index) = self.popup.iter().rposition(|p| p.modal) else {
            return true;
        };
        if self.check(h).is_err() {
            return false;
        }
        let mut k = Some(h.1);
        while let Some(id) = k {
            if self.popup[index..].iter().any(|p| p.root.1 == id) {
                return true;
            }
            k = self.layout.parent(id);
        }
        false
    }
    pub(super) fn close_scope(&mut self, h: Handle) {
        while let Some(p) = self.popup.iter().find(|p| p.owner == h) {
            let root = p.root;
            self.remove(root).unwrap();
        }
        if let Some(i) = self.popup.iter().position(|p| p.root == h) {
            let p = self.popup.remove(i);
            if i != self.popup.len() {
                return;
            }
            self.capture_control(None);
            let focus = p
                .restore
                .filter(|h| self.eligible(*h))
                .or_else(|| self.eligible(p.owner).then_some(p.owner));
            self.focus_control(focus)
        }
    }
    pub(super) fn outside(&self, x: i32, y: i32) -> bool {
        let Some(h) = self.active_popup() else {
            return false;
        };
        !self.contains_pixel(h, x, y)
    }
}
