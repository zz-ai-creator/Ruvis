use super::*;
use taffy::{Position, style_helpers::length};
pub(super) struct Popup {
    pub root: Handle,
    pub owner: Handle,
    restore: Option<Handle>,
}
impl Scene {
    /// Open one modal overlay below the anchor, flipping above it if needed.
    /// Append controls to the returned panel. Closing it disposes the subtree.
    pub fn popup(
        &mut self,
        owner: Handle,
        width: f32,
        height: f32,
        visual: Visual,
    ) -> Result<Handle, Error> {
        self.bounds(owner)?.ok_or(Error::Invalid)?;
        if self.popup.is_some()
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
        self.popup = Some(Popup {
            root,
            owner,
            restore: self.focused(),
        });
        self.capture_control(None);
        self.focus_control(None);
        Ok(root)
    }
    pub(super) fn popup_position(
        &self,
        key: NodeId,
        width: f32,
        height: f32,
    ) -> Option<(f32, f32)> {
        let p = self.popup.as_ref()?;
        if key != p.root.1 {
            return None;
        }
        let [l, t, _, b] = self.nodes[&p.owner.1].draw?.clip.edges();
        let [w, h] = self.logical_size();
        let below = b as f32 / self.scale + 4.;
        let y = if below + height <= h {
            below
        } else {
            (t as f32 / self.scale - height - 4.).max(0.)
        };
        Some(((l as f32 / self.scale).min(w - width).max(0.), y))
    }
    /// Active modal overlay.
    pub fn active_popup(&self) -> Option<Handle> {
        self.popup.as_ref().map(|p| p.root)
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
        let Some(root) = self.active_popup() else {
            return true;
        };
        if self.check(h).is_err() {
            return false;
        }
        let mut k = Some(h.1);
        while let Some(id) = k {
            if id == root.1 {
                return true;
            }
            k = self.layout.parent(id);
        }
        false
    }
    pub(super) fn close_scope(&mut self, h: Handle) {
        if self.popup.as_ref().is_some_and(|p| p.owner == h) {
            self.dismiss();
        }
        if self.active_popup() == Some(h) {
            let p = self.popup.take().unwrap();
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
        self.nodes[&h.1].draw.is_none_or(|d| {
            let [l, t, r, b] = d.clip.edges();
            !(l..r).contains(&x) || !(t..b).contains(&y)
        })
    }
}
