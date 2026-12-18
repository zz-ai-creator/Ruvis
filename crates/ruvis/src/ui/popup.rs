use super::*;
use taffy::{Position, style_helpers::length};
pub(super) struct Popup {
    pub root: Handle,
    pub owner: Handle,
    restore: Option<Handle>,
    pub modal: bool,
    side: bool,
    anchored_height: Option<f32>,
    independent: Option<[f32; 3]>,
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
    /// Open a modeless list matching the rendered trigger width. Pointer
    /// presses inside the list keep keyboard focus on its trigger. The host
    /// decides whether a trigger or option activation closes the list.
    pub fn anchored_popup(
        &mut self,
        owner: Handle,
        height: f32,
        visual: Visual,
    ) -> Result<Handle, Error> {
        if !self.eligible(owner) {
            return Err(Error::Invalid);
        }
        let [l, _, r, _] = self.bounds(owner)?.ok_or(Error::Invalid)?.edges();
        let root = self.overlay(
            owner,
            r.abs_diff(l) as f32 / self.scale,
            height,
            visual,
            false,
            false,
        )?;
        let p = self.popup.last_mut().unwrap();
        p.anchored_height = Some(height);
        p.restore = Some(owner);
        self.focus_control(Some(owner));
        Ok(root)
    }
    /// Independent logical width, height and anchor gap. Prefer below or,
    /// for side placement, right. Focus returns when the overlay closes.
    #[allow(clippy::too_many_arguments)]
    pub fn anchored_overlay(
        &mut self,
        owner: Handle,
        width: f32,
        height: f32,
        gap: f32,
        visual: Visual,
        modal: bool,
        side: bool,
    ) -> Result<Handle, Error> {
        if gap < 0. || !gap.is_finite() {
            return Err(Error::Invalid);
        }
        let root = self.overlay(owner, width, height, visual, modal, side)?;
        self.popup.last_mut().unwrap().independent = Some([width, height, gap]);
        Ok(root)
    }
    /// Change the requested logical height of an open anchored popup or overlay.
    /// Pass the returned popup root. Layout applies viewport limits and placement
    /// without replacing the subtree or transferring focus.
    pub fn set_anchored_height(&mut self, h: Handle, height: f32) -> Result<(), Error> {
        self.check(h)?;
        if !height.is_finite() || height <= 0. {
            return Err(Error::Invalid);
        }
        let limit = self.logical_size()[1];
        let popup = self
            .popup
            .iter_mut()
            .find(|p| p.root == h)
            .ok_or(Error::Invalid)?;
        let requested = if let Some([_, stored, _]) = &mut popup.independent {
            stored
        } else {
            popup.anchored_height.as_mut().ok_or(Error::Invalid)?
        };
        if *requested != height {
            *requested = height;
            // Make the new viewport available to the first scroll layout pass.
            let mut style = self.layout.style(h.1).unwrap().clone();
            style.size.height = length(height.min(limit));
            self.layout.set_style(h.1, style).unwrap();
            self.dirty = true;
        }
        Ok(())
    }
    /// Enclosing overlay of the top anchor, independent of stacking order.
    pub fn popup_parent(&self) -> Option<Handle> {
        let mut id = Some(self.popup.last()?.owner.1);
        while let Some(node) = id {
            if let Some(p) = self.popup.iter().find(|p| p.root.1 == node) {
                return Some(p.root);
            }
            id = self.layout.parent(node);
        }
        None
    }
    /// Close the top overlay and its contiguous independent ancestors.
    pub fn dismiss_chain(&mut self) -> usize {
        let mut count = 0;
        loop {
            let parent = self.popup_parent();
            if !self.dismiss() {
                break;
            }
            count += 1;
            if parent.is_none() || self.active_popup() != parent || !self.dismiss_on_tab() {
                break;
            }
        }
        count
    }
    pub(super) fn dismiss_on_tab(&self) -> bool {
        self.popup.last().is_some_and(|p| p.independent.is_some())
    }
    pub(super) fn sync_anchored_popups(&mut self) -> bool {
        let [w, h] = self.logical_size();
        let mut changed = false;
        for p in &self.popup {
            let Some(owner) = self.nodes[&p.owner.1].draw else {
                continue;
            };
            let [l, _, r, _] = owner.bounds.edges();
            let (width, height) = if let Some([width, height, _]) = p.independent {
                (width, height)
            } else if let Some(height) = p.anchored_height {
                (r.abs_diff(l) as f32 / self.scale, height)
            } else {
                continue;
            };
            let mut style = self.layout.style(p.root.1).unwrap().clone();
            let size = Size {
                width: length(width.min(w)),
                height: length(height.min(h)),
            };
            if style.size != size {
                style.size = size;
                self.layout.set_style(p.root.1, style).unwrap();
                changed = true;
            }
        }
        changed
    }
    pub(super) fn anchored_trigger(&self, x: i32, y: i32) -> Option<Handle> {
        let p = self.popup.last()?;
        p.anchored_height?;
        self.contains_pixel(p.root, x, y).then_some(p.owner)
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
            anchored_height: None,
            independent: None,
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
        if let Some([_, _, gap]) = p.independent {
            let [l, t, r, b] = [l, t, r, b].map(|x| x as f32 / self.scale);
            let place = |a: f32, b: f32, size: f32, limit: f32| {
                let after = limit - b - gap;
                let before = a - gap;
                let start = if after >= size || after >= before {
                    b + gap
                } else {
                    before - size
                };
                start.clamp(0., (limit - size).max(0.))
            };
            return Some(if p.side {
                (place(l, r, width, w), t.clamp(0., (h - height).max(0.)))
            } else {
                (l.clamp(0., (w - width).max(0.)), place(t, b, height, h))
            });
        }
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
        if self.popup.iter().any(|p| p.root == h) {
            while let Some(child) = self
                .popup
                .iter()
                .rev()
                .find(|p| {
                    let mut node = Some(p.owner.1);
                    while let Some(id) = node {
                        if id == h.1 {
                            return true;
                        }
                        node = self.layout.parent(id);
                    }
                    false
                })
                .map(|p| p.root)
            {
                self.remove(child).unwrap();
            }
        }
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
        let Some(p) = self.popup.last() else {
            return false;
        };
        !self.contains_pixel(p.root, x, y)
            && !(p.anchored_height.is_some() && self.hit_test(x, y) == Some(p.owner))
            && !(p.independent.is_some() && !p.modal && self.contains_pixel(p.owner, x, y))
    }
}
