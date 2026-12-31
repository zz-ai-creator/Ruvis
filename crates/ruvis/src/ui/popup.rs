use super::*;
use taffy::{Position, style_helpers::length};
/// Preferred anchor edge and cross-axis alignment before viewport collision handling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayPlacement {
    /// Above the anchor, centered horizontally.
    TopCenter,
    /// Above the anchor, aligned to its inline start.
    TopStart,
    /// Below the anchor, aligned to its inline start.
    #[default]
    BottomStart,
    /// To the right of the anchor, aligned to its top.
    RightStart,
    /// To the left of the anchor, aligned to its top.
    LeftStart,
    /// Below the anchor, aligned to its physical left edge regardless of text direction.
    BottomLeft,
    /// Below the anchor, aligned to its physical right edge regardless of text direction.
    BottomRight,
}

/// Physical edge of the anchor, independent of the local writing direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlaySide {
    /// Above the anchor.
    Top,
    /// To the right.
    Right,
    /// Below the anchor.
    Bottom,
    /// To the left.
    Left,
}

/// Geometry used to place an anchored surface, in logical viewport coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayGeometry {
    /// Physical side chosen before any viewport adjustment.
    pub side: OverlaySide,
    /// Effective anchor [x, y, width, height]. A point has zero extent.
    pub anchor: [f32; 4],
    /// Surface [x, y, width, height] after shifting and before pixel snapping.
    pub bounds: [f32; 4],
}

/// Alignment along an anchor edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayAlign {
    /// Align left edges for a vertical placement, top edges for a horizontal one.
    Min,
    /// Center along the edge.
    Center,
    /// Align right or bottom edges.
    Max,
}

/// One ordered alternative for an anchored overlay or hint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayCandidate {
    /// Preferred physical side.
    pub side: OverlaySide,
    /// Physical alignment on the perpendicular axis.
    pub align: OverlayAlign,
}

/// Viewport adjustment after choosing an overlay candidate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayShift {
    /// Slide parallel to the chosen edge only. Main-axis overflow is allowed.
    #[default]
    CrossAxis,
    /// Also allow overlap, without detaching from the anchor on the main axis.
    Tethered,
    /// Clamp both coordinates to the viewport even if the anchor is outside it.
    Free,
}

#[derive(Default)]
struct Candidates {
    order: Vec<OverlayCandidate>,
    shift: OverlayShift,
    selected: Option<usize>,
    geometry: Option<OverlayGeometry>,
}

impl OverlaySide {
    fn axis(self) -> usize {
        usize::from(matches!(self, Self::Top | Self::Bottom))
    }

    fn before(self) -> bool {
        matches!(self, Self::Top | Self::Left)
    }
}

impl Candidates {
    // Work entirely in unsnapped logical coordinates. Clamping a trial position
    // would hide its overflow and change the winner when switching axes.
    fn resolve(
        &mut self,
        anchor: [f32; 4],
        size: [f32; 2],
        viewport: [f32; 2],
        gap: f32,
        offset: f32,
    ) -> Option<[f32; 2]> {
        let mut best = None;
        for (index, &OverlayCandidate { side, align }) in self.order.iter().enumerate() {
            let axis = side.axis();
            let cross = 1 - axis;
            let span = anchor[cross + 2] - anchor[cross];
            let mut pos = [0.; 2];
            pos[axis] = if side.before() {
                anchor[axis] - gap - size[axis]
            } else {
                anchor[axis + 2] + gap
            };
            pos[cross] = offset
                + match align {
                    OverlayAlign::Min => anchor[cross],
                    OverlayAlign::Center => anchor[cross] + (span - size[cross]) * 0.5,
                    OverlayAlign::Max => anchor[cross + 2] - size[cross],
                };
            let main = if side.before() {
                -pos[axis]
            } else {
                pos[axis] + size[axis] - viewport[axis]
            };
            let low = -pos[cross];
            let high = pos[cross] + size[cross] - viewport[cross];
            // The primary cross edge is opposite the alignment edge. Reverse
            // it when the anchor extends farther than the floating box.
            let high_first = (align == OverlayAlign::Min) != (span > size[cross]);
            let score = if main <= 0. && low <= 0. && high <= 0. {
                (0, 0.)
            } else if main <= 0. {
                (1, if high_first { high } else { low })
            } else {
                (2, main + low.max(0.) + high.max(0.))
            };
            if best.is_none_or(|(previous, _, _)| score < previous) {
                best = Some((score, index, pos));
            }
            if score.0 == 0 {
                break;
            }
        }
        let (_, index, mut pos) = best?;
        self.selected = Some(index);
        let side = self.order[index].side;
        let axis = side.axis();
        let cross = 1 - axis;
        let clamp = |v: f32, i: usize| v.clamp(0., (viewport[i] - size[i]).max(0.));
        pos[cross] = clamp(pos[cross], cross);
        if self.shift != OverlayShift::CrossAxis {
            let shifted = clamp(pos[axis], axis);
            pos[axis] = if self.shift == OverlayShift::Tethered {
                let min = anchor[axis] - size[axis] - if side.before() { gap } else { 0. };
                let max = anchor[axis + 2] + if side.before() { 0. } else { gap };
                shifted.clamp(min, max)
            } else {
                shifted
            };
        }
        Some(pos)
    }
}

/// Geometry and dismissal behavior for an anchored overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayOptions {
    /// Logical width, or intrinsic content width if omitted.
    pub width: Option<f32>,
    /// Logical height, or intrinsic content height if omitted.
    pub height: Option<f32>,
    /// Non-negative logical distance from the anchor.
    pub gap: f32,
    /// Restrict input to the overlay while open.
    pub modal: bool,
    /// Preferred position, defaulting to below the anchor.
    pub placement: OverlayPlacement,
    /// Restore the prior focus before routing an outside press.
    /// Modeless overlays default to letting the press choose focus directly.
    pub restore_on_outside: bool,
}

/// Non-interactive floating content. Omitted axes use intrinsic dimensions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HintOptions {
    /// Logical width or intrinsic width.
    pub width: Option<f32>,
    /// Logical height or intrinsic height.
    pub height: Option<f32>,
    /// Logical separation from the anchor.
    pub gap: f32,
    /// Preferred placement before collision handling.
    pub placement: OverlayPlacement,
}
impl Default for HintOptions {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            gap: 0.,
            placement: OverlayPlacement::TopCenter,
        }
    }
}

pub(super) struct Popup {
    pub root: Handle,
    pub owner: Handle,
    restore: Option<Handle>,
    restore_focus: bool,
    pub modal: bool,
    pub viewport: bool,
    side: bool,
    anchored_height: Option<f32>,
    pub(super) manual: bool,
    pub(super) pixel_snap: bool,
    tab_anchor: bool,
    trap_focus: bool,
    candidates: Candidates,
    cross_offset: f32,
    dismiss_tab: bool,
    independent: Option<OverlayOptions>,
    point: Option<[f32; 2]>,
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
        self.anchored_overlay_with(
            owner,
            visual,
            OverlayOptions {
                width: Some(width),
                height: Some(height),
                gap,
                modal,
                placement: if side {
                    OverlayPlacement::RightStart
                } else {
                    OverlayPlacement::BottomStart
                },
                restore_on_outside: true,
            },
        )
    }
    /// Open an anchored overlay. Each unspecified axis follows its in-flow children.
    pub fn anchored_overlay_with(
        &mut self,
        owner: Handle,
        visual: Visual,
        options: OverlayOptions,
    ) -> Result<Handle, Error> {
        if !options.gap.is_finite() || options.gap < 0. {
            return Err(Error::Invalid);
        }
        let [w, h] = self.logical_size();
        let previous = self.focused();
        let root = self.overlay(
            owner,
            options.width.unwrap_or(w),
            options.height.unwrap_or(h),
            visual,
            options.modal,
            false,
        )?;
        let popup = self.popup.last_mut().unwrap();
        popup.independent = Some(options);
        if !options.modal {
            popup.restore = previous;
        }
        self.sync_anchored_popups();
        Ok(root)
    }
    /// Reposition an open independent overlay or hint without rebuilding its contents.
    pub fn set_overlay_placement(
        &mut self,
        h: Handle,
        placement: OverlayPlacement,
    ) -> Result<(), Error> {
        let options = self.overlay_options_mut(h)?;
        if options.placement != placement {
            options.placement = placement;
            self.dirty.invalidate();
        }
        Ok(())
    }
    /// Set the complete ordered list of physical placements for a modeless
    /// independent overlay or hint. An empty list restores the single placement.
    /// The first fit wins. Otherwise prefer main-axis fits by signed overflow
    /// on their primary cross edge, then least total positive overflow. Ties
    /// preserve input order. Shift and pixel snapping follow the selection.
    pub fn set_overlay_candidates(
        &mut self,
        root: Handle,
        candidates: &[OverlayCandidate],
        shift: OverlayShift,
    ) -> Result<(), Error> {
        self.check(root)?;
        let p = self
            .popup
            .iter_mut()
            .chain(&mut self.hint)
            .find(|p| p.root == root && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        let state = &mut p.candidates;
        if state.order != candidates || state.shift != shift {
            state.order.clear();
            state.order.extend_from_slice(candidates);
            state.shift = shift;
            state.selected = None;
            state.geometry = None;
            self.dirty.invalidate();
        }
        Ok(())
    }

    /// Zero-based index and physical placement from the last visible layout,
    /// before shifting and snapping. Returns None without a candidate list or
    /// before a changed list has participated in layout. Does not run layout.
    pub fn selected_overlay_candidate(
        &self,
        root: Handle,
    ) -> Result<Option<(usize, OverlayCandidate)>, Error> {
        self.check(root)?;
        let p = self
            .popup
            .iter()
            .chain(&self.hint)
            .find(|p| p.root == root && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        Ok(self.nodes[&root.1]
            .draw
            .and(p.candidates.selected)
            .map(|index| (index, p.candidates.order[index])))
    }

    /// Last visible placement of an independent modeless overlay or hint.
    /// Works with a single preferred placement and with ordered candidates.
    /// Reading does not trigger layout. Changing the candidate list clears
    /// both the selection and geometry until layout has run again.
    pub fn overlay_geometry(&self, root: Handle) -> Result<Option<OverlayGeometry>, Error> {
        self.check(root)?;
        let p = self
            .popup
            .iter()
            .chain(&self.hint)
            .find(|p| p.root == root && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        Ok(self.nodes[&root.1].draw.and(p.candidates.geometry))
    }
    /// Snap the final client origin of an independent modeless overlay or
    /// hint to the nearest physical pixel. An axis that fits before snapping
    /// stays inside the viewport. If snapping would cause overflow, layout
    /// stops at the constraint and only the paint origin snaps. The logical
    /// size and the outcome of candidate selection are unchanged.
    pub fn set_overlay_pixel_snap(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let popup = self
            .popup
            .iter_mut()
            .chain(&mut self.hint)
            .find(|p| p.root == h && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        if popup.pixel_snap != enabled {
            popup.pixel_snap = enabled;
            self.dirty.invalidate();
        }
        Ok(())
    }
    /// Shift an independent overlay or hint before collision handling and snapping.
    /// Positive logical pixels move right for vertical placements and down for side placements.
    pub fn set_overlay_cross_offset(&mut self, h: Handle, offset: f32) -> Result<(), Error> {
        self.check(h)?;
        if !offset.is_finite() {
            return Err(Error::Invalid);
        }
        let p = self
            .popup
            .iter_mut()
            .chain(&mut self.hint)
            .find(|p| p.root == h && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        if p.cross_offset != offset {
            p.cross_offset = offset;
            self.dirty.invalidate();
        }
        Ok(())
    }
    /// Insert a modeless overlay's navigation sequence after its anchor subtree.
    /// By default the overlay retains its position at the end of the scene.
    pub fn set_overlay_tab_anchor(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let p = self
            .popup
            .iter_mut()
            .find(|p| p.root == h && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        if p.tab_anchor != enabled {
            p.tab_anchor = enabled;
            self.dirty.invalidate();
        }
        Ok(())
    }
    pub(super) fn order_overlay_navigation(&mut self) {
        // Parent overlays precede nested overlays. Move each contiguous source
        // range once, leaving the paint list and hit testing untouched.
        for p in self.popup.iter().filter(|p| p.tab_anchor) {
            let Some(anchor) = self.navigation.iter().position(|&h| h == p.owner) else {
                continue;
            };
            let Some(start) = self.navigation.iter().position(|&h| h == p.root) else {
                continue;
            };
            if start <= anchor {
                continue;
            }
            let insert = anchor
                + 1
                + self.navigation[anchor + 1..start]
                    .iter()
                    .take_while(|&&h| self.popup_contains(p.owner, h))
                    .count();
            let len = self.navigation[start..]
                .iter()
                .take_while(|&&h| self.popup_contains(p.root, h))
                .count();
            if insert < start {
                self.navigation[insert..start + len].rotate_right(len);
            }
        }
    }
    /// Update the nonnegative gap in logical pixels without remounting an overlay or hint.
    pub fn set_overlay_gap(&mut self, h: Handle, gap: f32) -> Result<(), Error> {
        if !gap.is_finite() || gap < 0. {
            return Err(Error::Invalid);
        }
        let options = self.overlay_options_mut(h)?;
        if options.gap != gap {
            options.gap = gap;
            self.dirty.invalidate();
        }
        Ok(())
    }
    fn overlay_options_mut(&mut self, h: Handle) -> Result<&mut OverlayOptions, Error> {
        self.check(h)?;
        self.popup
            .iter_mut()
            .chain(&mut self.hint)
            .find(|p| p.root == h)
            .and_then(|p| p.independent.as_mut())
            .ok_or(Error::Invalid)
    }
    /// Choose whether Tab and Shift+Tab dismiss a modeless anchored overlay.
    /// The default is true. When false, normal scene navigation and the
    /// configured tab boundary apply, including when focus leaves the overlay.
    /// Escape, outside presses and explicit dismissal are unchanged.
    pub fn set_overlay_dismiss_on_tab(&mut self, h: Handle, dismiss: bool) -> Result<(), Error> {
        self.check(h)?;
        let p = self
            .popup
            .iter_mut()
            .find(|p| p.root == h && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        p.dismiss_tab = dismiss;
        Ok(())
    }
    /// Cycle sequential focus inside an independent modeless overlay while
    /// it owns focus. Pointer and programmatic focus can still leave it.
    /// Disabled by default. Does not change the saved Tab dismissal policy.
    pub fn set_overlay_trap_focus(&mut self, root: Handle, enabled: bool) -> Result<(), Error> {
        self.check(root)?;
        let overlay = self
            .popup
            .iter_mut()
            .find(|p| p.root == root && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        overlay.trap_focus = enabled;
        Ok(())
    }
    pub(super) fn overlay_tab_scope(&self) -> Option<Handle> {
        let focus = self.focused()?;
        self.popup
            .iter()
            .rev()
            .find(|p| p.trap_focus && self.popup_contains(p.root, focus))
            .map(|p| p.root)
    }
    /// Let the host own dismissal of a modeless independent overlay.
    /// Outside presses, Escape, Tab and blur retain the subtree. Explicit
    /// dismissal and owner removal still apply. The Tab preference is retained.
    pub fn set_overlay_manual(&mut self, h: Handle, manual: bool) -> Result<(), Error> {
        self.check(h)?;
        let p = self
            .popup
            .iter_mut()
            .find(|p| p.root == h && p.independent.is_some() && !p.modal)
            .ok_or(Error::Invalid)?;
        p.manual = manual;
        Ok(())
    }
    /// Position an independent overlay or hint at a logical client point.
    /// None restores owner geometry. Ownership and focus are unchanged.
    pub fn set_overlay_point(&mut self, h: Handle, point: Option<[f32; 2]>) -> Result<(), Error> {
        self.check(h)?;
        if point.is_some_and(|[x, y]| !x.is_finite() || !y.is_finite()) {
            return Err(Error::Invalid);
        }
        let p = self
            .popup
            .iter_mut()
            .chain(&mut self.hint)
            .find(|p| p.root == h && p.independent.is_some())
            .ok_or(Error::Invalid)?;
        if p.point != point {
            p.point = point;
            self.dirty.invalidate();
        }
        Ok(())
    }
    /// Change the requested logical height of an open anchored popup, overlay or hint.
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
            .chain(&mut self.hint)
            .find(|p| p.root == h)
            .ok_or(Error::Invalid)?;
        let requested = if let Some(options) = &mut popup.independent {
            &mut options.height
        } else if popup.anchored_height.is_some() {
            &mut popup.anchored_height
        } else {
            return Err(Error::Invalid);
        };
        if *requested != Some(height) {
            let was_intrinsic = requested.is_none();
            *requested = Some(height);
            // Make the new viewport available to the first scroll layout pass.
            let mut style = self.layout.style(h.1).unwrap().clone();
            if was_intrinsic {
                style.max_size.height = taffy::style_helpers::auto();
            }
            style.size.height = length(height.min(limit));
            self.layout.set_style(h.1, style).unwrap();
            self.dirty.invalidate();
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
        self.dismiss_chain_with(PopupCloseReason::Dismiss)
    }
    pub(super) fn dismiss_chain_with(&mut self, reason: PopupCloseReason) -> usize {
        let mut count = 0;
        loop {
            let parent = self.popup_parent();
            if !self.dismiss_with(reason) {
                break;
            }
            count += 1;
            if parent.is_none()
                || self.active_popup() != parent
                || !self.independent_popup()
                || (reason == PopupCloseReason::Tab && !self.dismiss_on_tab())
            {
                break;
            }
        }
        count
    }
    pub(super) fn dismiss_on_tab(&self) -> bool {
        self.popup.last().is_some_and(|p| {
            p.independent.is_some()
                && !p.manual
                && p.dismiss_tab
                && !(p.trap_focus
                    && self
                        .focused()
                        .is_some_and(|h| self.popup_contains(p.root, h)))
        })
    }
    pub(super) fn independent_popup(&self) -> bool {
        self.popup.last().is_some_and(|p| p.independent.is_some())
    }
    pub(super) fn sync_anchored_popups(&mut self) -> bool {
        let [w, h] = self.logical_size();
        let mut changed = false;
        for p in self.popup.iter().chain(&self.hint) {
            let (width, height) = if p.viewport {
                (Some(w), Some(h))
            } else if let Some(options) = p.independent {
                (options.width, options.height)
            } else if let Some(height) = p.anchored_height {
                let Some(owner) = self.nodes[&p.owner.1].draw else {
                    continue;
                };
                let [l, _, r, _] = owner.bounds.edges();
                (Some(r.abs_diff(l) as f32 / self.scale), Some(height))
            } else {
                continue;
            };
            let mut style = self.layout.style(p.root.1).unwrap().clone();
            let axis = |v: Option<f32>, limit: f32| {
                v.map_or_else(taffy::style_helpers::auto, |v| length(v.min(limit)))
            };
            let size = Size {
                width: axis(width, w),
                height: axis(height, h),
            };
            let mut max_size = style.max_size;
            if width.is_none() {
                max_size.width = length(w);
            }
            if height.is_none() {
                max_size.height = length(h);
            }
            if style.size != size || style.max_size != max_size {
                style.size = size;
                style.max_size = max_size;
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
    /// Choose whether closing this viewport modal restores its previous focus.
    /// Enabled by default. Disabling clears focus directly on close, including
    /// inside another modal. It does not change the sequential navigation origin.
    pub fn set_modal_restore_focus(&mut self, root: Handle, enabled: bool) -> Result<(), Error> {
        self.check(root)?;
        let popup = self
            .popup
            .iter_mut()
            .find(|p| p.root == root && p.viewport && p.modal)
            .ok_or(Error::Invalid)?;
        popup.restore_focus = enabled;
        Ok(())
    }

    /// Cover the logical viewport and confine focus until the layer closes.
    /// The owner controls lifetime and fallback focus, not geometry.
    pub fn modal_layer(&mut self, owner: Handle, visual: Visual) -> Result<Handle, Error> {
        self.check(owner)?;
        if !self.input_scope(owner) {
            return Err(Error::Invalid);
        }
        let [w, h] = self.logical_size();
        let root = self.append(
            self.root(),
            Style {
                position: Position::Absolute,
                flex_direction: taffy::FlexDirection::Column,
                size: Size {
                    width: length(w),
                    height: length(h),
                },
                ..Default::default()
            },
            visual,
        )?;
        self.dismiss_hint();
        self.popup.push(Popup {
            root,
            owner,
            restore_focus: true,
            restore: Some(self.focused().unwrap_or(owner)),
            modal: true,
            viewport: true,
            side: false,
            point: None,
            anchored_height: None,
            pixel_snap: false,
            tab_anchor: false,
            trap_focus: false,
            candidates: Candidates::default(),
            cross_offset: 0.,
            manual: false,
            dismiss_tab: true,
            independent: None,
        });
        self.capture_control(None);
        self.focus_control(None);
        Ok(root)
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
        let root = self.floating_root(owner, width, height, visual)?;
        if modal {
            self.dismiss_hint();
        }
        self.popup.push(Popup {
            viewport: false,
            modal,
            side,
            root,
            owner,
            restore_focus: true,
            restore: Some(self.focused().unwrap_or(owner)),
            point: None,
            anchored_height: None,
            pixel_snap: false,
            tab_anchor: false,
            trap_focus: false,
            candidates: Candidates::default(),
            cross_offset: 0.,
            manual: false,
            dismiss_tab: true,
            independent: None,
        });
        self.capture_control(None);
        if modal {
            self.focus_control(None);
        }
        Ok(root)
    }
    fn floating_root(
        &mut self,
        owner: Handle,
        width: f32,
        height: f32,
        visual: Visual,
    ) -> Result<Handle, Error> {
        // Both hints and overlays may mount before the anchor's first frame.
        if self.bounds(owner)?.is_none() && self.dirty.pending() {
            self.resolve_layout(&mut Stats::default())?;
        }
        self.bounds(owner)?.ok_or(Error::Invalid)?;
        if !self.input_scope(owner)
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
        self.append(self.root(), style, visual)
    }
    /// Replace the current hint only after the new anchor and dimensions validate.
    pub fn anchored_hint(
        &mut self,
        owner: Handle,
        visual: Visual,
        options: HintOptions,
    ) -> Result<Handle, Error> {
        if !options.gap.is_finite() || options.gap < 0. {
            return Err(Error::Invalid);
        }
        let [w, h] = self.logical_size();
        let root = self.floating_root(
            owner,
            options.width.unwrap_or(w),
            options.height.unwrap_or(h),
            visual,
        )?;
        self.dismiss_hint();
        self.hint = Some(Popup {
            viewport: false,
            root,
            owner,
            restore_focus: true,
            restore: None,
            modal: false,
            side: false,
            point: None,
            anchored_height: None,
            pixel_snap: false,
            tab_anchor: false,
            trap_focus: false,
            candidates: Candidates::default(),
            cross_offset: 0.,
            manual: false,
            dismiss_tab: true,
            independent: Some(OverlayOptions {
                width: options.width,
                height: options.height,
                gap: options.gap,
                placement: options.placement,
                ..Default::default()
            }),
        });
        self.sync_anchored_popups();
        Ok(root)
    }
    /// Current hint root, independent of the popup stack.
    pub fn active_hint(&self) -> Option<Handle> {
        self.hint.as_ref().map(|p| p.root)
    }
    /// Remove the hint without changing focus or pointer capture.
    pub fn dismiss_hint(&mut self) -> bool {
        self.active_hint().is_some_and(|h| self.remove(h).is_ok())
    }
    /// Replace the listener notified once after each hint root is disposed.
    pub fn on_hint_closed(&mut self, callback: impl FnMut(Handle) + 'static) {
        self.hint_closed = Some(Box::new(callback));
    }
    pub(crate) fn in_hint(&self, h: Handle) -> bool {
        let Some(root) = self.active_hint() else {
            return false;
        };
        if self.check(h).is_err() {
            return false;
        }
        let mut node = Some(h.1);
        while let Some(id) = node {
            if id == root.1 {
                return true;
            }
            node = self.layout.parent(id);
        }
        false
    }
    pub(crate) fn input_scope(&self, h: Handle) -> bool {
        !self.in_hint(h) && self.in_scope(h)
    }
    pub(super) fn popup_position(
        &mut self,
        key: NodeId,
        width: f32,
        height: f32,
    ) -> Option<(f32, f32)> {
        let [w, h] = self.logical_size();
        let p = self
            .popup
            .iter_mut()
            .chain(&mut self.hint)
            .find(|p| p.root.1 == key)?;
        p.candidates.selected = None;
        p.candidates.geometry = None;
        if p.viewport {
            return Some((0., 0.));
        }
        let [l, t, r, b] = self.nodes[&p.owner.1].draw?.clip.edges();
        if let Some(options) = p.independent {
            let [l, t, r, b] = p.point.map_or_else(
                || {
                    let owner = &self.nodes[&p.owner.1];
                    let draw = owner.draw.unwrap();
                    // Snap once after placement. The painted box may already
                    // have lost a fractional edge on the logical pixel grid.
                    if (p.pixel_snap
                        || !p.candidates.order.is_empty()
                        || options.placement == OverlayPlacement::TopStart
                        || p.cross_offset != 0.)
                        && !owner.transformed
                        && draw.clip == draw.bounds
                    {
                        let [x, y, width, height] = owner.layout_bounds;
                        [x, y, x + width, y + height]
                    } else {
                        [l, t, r, b].map(|x| x as f32 / self.scale)
                    }
                },
                |[x, y]| [x, y, x, y],
            );
            let gap = options.gap;
            let snap = |v: f32, limit: f32| {
                if !p.pixel_snap {
                    return v;
                }
                let pixel = (v * self.scale).round();
                let snapped = pixel / self.scale;
                // Do not undo collision handling at a fractional far edge.
                // Deliberate overflow (e.g. an unshifted main axis) stays legal.
                if v >= 0. && v <= limit && snapped > limit {
                    limit
                } else {
                    snapped
                }
            };
            let finish = |state: &mut Candidates, side, x, y| {
                state.geometry = Some(OverlayGeometry {
                    side,
                    anchor: [l, t, r - l, b - t],
                    bounds: [x, y, width, height],
                });
                Some((snap(x, w - width), snap(y, h - height)))
            };
            if let Some([x, y]) =
                p.candidates
                    .resolve([l, t, r, b], [width, height], [w, h], gap, p.cross_offset)
            {
                let side = p.candidates.order[p.candidates.selected?].side;
                return finish(&mut p.candidates, side, x, y);
            }
            let place = |a: f32, b: f32, size: f32, limit: f32, prefer_before: bool| {
                let after = limit - b - gap;
                let before = a - gap;
                let use_before = if prefer_before {
                    before >= size || before >= after
                } else {
                    after < size && before > after
                };
                let start = if use_before { before - size } else { b + gap };
                (start.clamp(0., (limit - size).max(0.)), use_before)
            };
            let max_x = (w - width).max(0.);
            let (side, x, y) = match options.placement {
                OverlayPlacement::RightStart | OverlayPlacement::LeftStart => {
                    let (x, before) = place(
                        l,
                        r,
                        width,
                        w,
                        options.placement == OverlayPlacement::LeftStart,
                    );
                    let side = if before {
                        OverlaySide::Left
                    } else {
                        OverlaySide::Right
                    };
                    (
                        side,
                        x,
                        (t + p.cross_offset).clamp(0., (h - height).max(0.)),
                    )
                }
                OverlayPlacement::TopCenter
                | OverlayPlacement::TopStart
                | OverlayPlacement::BottomStart
                | OverlayPlacement::BottomLeft
                | OverlayPlacement::BottomRight => {
                    let x = match options.placement {
                        OverlayPlacement::TopCenter => (l + r - width) * 0.5,
                        OverlayPlacement::BottomLeft => l,
                        OverlayPlacement::BottomRight => r - width,
                        _ if self.layout.style(p.owner.1).ok()?.direction.is_rtl() => r - width,
                        _ => l,
                    };
                    let (y, before) = place(
                        t,
                        b,
                        height,
                        h,
                        matches!(
                            options.placement,
                            OverlayPlacement::TopStart | OverlayPlacement::TopCenter
                        ),
                    );
                    let side = if before {
                        OverlaySide::Top
                    } else {
                        OverlaySide::Bottom
                    };
                    (side, (x + p.cross_offset).clamp(0., max_x), y)
                }
            };
            return finish(&mut p.candidates, side, x, y);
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
    pub(super) fn dismiss_outside(&mut self) -> bool {
        let Some(p) = self.popup.last_mut() else {
            return false;
        };
        let restore = p.modal || p.independent.is_none_or(|o| o.restore_on_outside);
        if !restore {
            p.restore = None;
        }
        self.dismiss_with(PopupCloseReason::Outside);
        restore
    }
    /// Topmost overlay.
    pub fn active_popup(&self) -> Option<Handle> {
        self.popup.last().map(|p| p.root)
    }
    /// Dismiss the overlay and recover keyboard focus.
    pub fn dismiss(&mut self) -> bool {
        self.dismiss_with(PopupCloseReason::Dismiss)
    }
    pub(super) fn dismiss_with(&mut self, reason: PopupCloseReason) -> bool {
        if let Some(h) = self.active_popup() {
            self.remove_with_reason(h, reason).is_ok()
        } else {
            false
        }
    }
    // Limit only the platform accessibility projection. A manual overlay
    // must still accept outside pointer presses and preserve their focus.
    #[cfg(feature = "accessibility")]
    pub(crate) fn manual_access_scope(&self) -> Option<usize> {
        let index = self
            .popup
            .iter()
            .rposition(|p| p.manual && p.trap_focus && !p.modal)?;
        let root = self.popup[index].root;
        let inside = |h| {
            self.popup[index..]
                .iter()
                .any(|p| self.popup_contains(p.root, h))
        };
        if self.focused().is_some_and(|h| !inside(h)) {
            return None;
        }
        self.semantic_order()
            .any(|h| {
                self.popup_contains(root, h)
                    && self.aria_modal(h) == Some(true)
                    && matches!(
                        self.semantics(h),
                        Some((_, crate::ui::Role::Dialog | crate::ui::Role::AlertDialog))
                    )
                    && !self.accessibility_hidden(h)
                    && self.in_scope(h)
            })
            .then_some(index)
    }
    #[cfg(feature = "accessibility")]
    pub(crate) fn in_manual_access_scope(&self, h: Handle, scope: Option<usize>) -> bool {
        scope.is_none_or(|index| {
            self.popup[index..]
                .iter()
                .any(|p| self.popup_contains(p.root, h))
        })
    }
    pub(crate) fn in_scope(&self, h: Handle) -> bool {
        if self.inert_subtree(h) {
            return false;
        }
        if self.in_hint(h) {
            return true;
        }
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
    pub(super) fn popup_contains(&self, root: Handle, target: Handle) -> bool {
        let mut node = Some(target.1);
        while let Some(id) = node {
            if id == root.1 {
                return true;
            }
            node = self.layout.parent(id);
        }
        false
    }
    pub(super) fn close_scope(&mut self, h: Handle) -> bool {
        if self.hint.as_ref().is_some_and(|p| p.owner == h) {
            self.dismiss_hint();
        }
        if self.popup.iter().any(|p| p.root == h) {
            while let Some(child) = self
                .popup
                .iter()
                .rev()
                .find(|p| self.popup_contains(h, p.owner))
                .map(|p| p.root)
            {
                self.remove_with_reason(child, PopupCloseReason::OwnerRemoved)
                    .unwrap();
            }
        }
        while let Some(p) = self.popup.iter().find(|p| p.owner == h) {
            let root = p.root;
            self.remove_with_reason(root, PopupCloseReason::OwnerRemoved)
                .unwrap();
        }
        if let Some(i) = self.popup.iter().position(|p| p.root == h) {
            let p = self.popup.remove(i);
            if i != self.popup.len() {
                return true;
            }
            // An outside press can move focus and synchronously dismiss a
            // modeless overlay before the matching release reaches its target.
            if p.modal
                || self
                    .captured()
                    .is_some_and(|c| self.popup_contains(h, c) || !self.input_scope(c))
            {
                self.capture_control(None);
            }
            // A delayed nonmodal dismissal must not undo a newer focus transfer.
            if !p.modal
                && self
                    .focused()
                    .is_some_and(|f| self.focus_eligible(f) && !self.popup_contains(h, f))
            {
                return true;
            }
            let dismiss = if p.restore_focus {
                self.clear_on_dismiss
            } else {
                // Use the same direct clear as a nested backdrop, for every close cause.
                Some((h, true))
            };
            let restore = match dismiss {
                Some((root, within)) if root == h => {
                    let outer = self.popup.iter().rev().find(|p| p.modal).map(|p| p.root);
                    if within || outer.is_none() {
                        self.input.unfocused_modal = outer;
                        None
                    } else {
                        p.restore
                    }
                }
                _ => p.restore,
            };
            let focus = restore.and_then(|h| {
                self.eligible(h)
                    .then_some(h)
                    .or_else(|| self.eligible(p.owner).then_some(p.owner))
            });
            self.focus_control(focus);
            return true;
        }
        false
    }
    pub(super) fn outside(&self, x: i32, y: i32) -> bool {
        let Some(p) = self.popup.last() else {
            return false;
        };
        !p.manual
            && !p.viewport
            && !self.contains_pixel(p.root, x, y)
            && !(p.anchored_height.is_some() && self.hit_test(x, y) == Some(p.owner))
            && !(p.independent.is_some() && !p.modal && self.contains_pixel(p.owner, x, y))
    }
}

/// Cause of a completed popup disposal. Hints have their own lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupCloseReason {
    /// An unconsumed cancel command reached the topmost popup.
    Cancel,
    /// Explicit dismiss or dismiss_chain.
    Dismiss,
    /// Direct removal of the popup root.
    Removed,
    /// Disposal of an owner or enclosing popup.
    OwnerRemoved,
    /// Pointer press outside an anchored popup.
    Outside,
    /// Sequential focus navigation closed the overlay.
    Tab,
    /// Focus loss dismissed a non-viewport overlay.
    Blur,
}
type CancelRequest = Box<dyn FnMut(&Scene, Handle) -> bool>;
#[derive(Default)]
pub(super) struct PopupEvents {
    request: Option<CancelRequest>,
    pub(super) closed: Option<Box<dyn FnMut(Handle, PopupCloseReason)>>,
}
impl Scene {
    /// Observe the topmost popup before the default Input::Cancel dismissal.
    /// Return true to consume the request and keep the popup open.
    pub fn on_popup_cancel_request(&mut self, f: impl FnMut(&Scene, Handle) -> bool + 'static) {
        self.popup_events.request = Some(Box::new(f));
    }
    /// Remove the cancel observer without changing the close observer.
    pub fn clear_popup_cancel_request(&mut self) {
        self.popup_events.request = None;
    }
    /// Observe each retired popup root after disposal. Dependent popups notify first.
    /// The handle is an identity token only and is no longer live.
    pub fn on_popup_closed(&mut self, f: impl FnMut(Handle, PopupCloseReason) + 'static) {
        self.popup_events.closed = Some(Box::new(f));
    }
    /// Remove the close observer without changing cancel handling.
    pub fn clear_popup_closed(&mut self) {
        self.popup_events.closed = None;
    }
    pub(super) fn request_popup_cancel(&mut self) {
        let Some(h) = self.active_popup() else { return };
        if let Some(mut f) = self.popup_events.request.take() {
            let prevent = f(self, h);
            self.popup_events.request = Some(f);
            if prevent {
                return;
            }
        }
        self.dismiss_with(PopupCloseReason::Cancel);
    }
}

#[cfg(test)]
mod candidate_tests {
    use super::{Candidates, OverlayAlign::*, OverlayCandidate, OverlayShift, OverlaySide::*};
    use std::vec;

    #[test]
    fn candidate_scoring_uses_signed_cross_overflow_and_strict_anchor_comparison() {
        let mut c = Candidates {
            order: [Min, Center, Max]
                .map(|align| OverlayCandidate { side: Right, align })
                .to_vec(),
            ..Default::default()
        };
        let mut resolve = |y: f32, h: f32| {
            let xy = c.resolve([407., y, 535., y + h], [300., 110.], [900., 100.], 0., 0.);
            assert_eq!(xy, Some([535., 0.]));
            c.selected.unwrap()
        };
        assert_eq!(resolve(67., 32.), 1);
        assert_eq!(resolve(180., 110.), 1);
        assert_eq!(resolve(180., 111.), 0);
    }

    #[test]
    fn candidate_ties_keep_input_order_and_tethering_preserves_contact() {
        let mut c = Candidates {
            order: vec![
                OverlayCandidate {
                    side: Left,
                    align: Min,
                },
                OverlayCandidate {
                    side: Top,
                    align: Center,
                },
            ],
            ..Default::default()
        };
        for (w, x, i, xy) in [
            (683., 298.5, 1, [212.5, -1.]),
            (684., 299., 0, [-1., 109.]),
            (685., 299.5, 0, [-0.5, 109.]),
            (686., 300., 0, [0., 109.]),
        ] {
            assert_eq!(
                c.resolve([x, 109., x + 128., 141.], [300., 110.], [w, 360.], 0., 0.),
                Some(xy)
            );
            assert_eq!(c.selected, Some(i));
        }
        c.order = vec![OverlayCandidate {
            side: Right,
            align: Min,
        }];
        for (shift, x) in [
            (OverlayShift::CrossAxis, -7.),
            (OverlayShift::Tethered, -7.),
            (OverlayShift::Free, 0.),
        ] {
            c.shift = shift;
            assert_eq!(
                c.resolve([-135., 109., -7., 141.], [300., 110.], [100., 360.], 0., 0.),
                Some([x, 109.])
            );
        }
    }
}
