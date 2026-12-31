//! Selection on opt-in text leaves. Offsets address UTF-8 grapheme boundaries.
use super::*;
use std::{collections::HashSet, ops::Range};
use taffy::TraversePartialTree;
use unicode_segmentation::UnicodeSegmentation;
/// How a selectable leaf participates in document range selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentText {
    /// Text in an element with a layout box.
    Element,
    /// A direct text child of a flex container has no element of its own.
    Anonymous,
    /// A control label participates in an extended range but cannot initiate it.
    Control,
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) enabled: HashSet<Handle>,
    selected: Vec<Handle>,
    snapshot: Option<SelectionSnapshot>,
    observer: Option<Box<Observer>>,
    pub anchor: Option<(Handle, usize)>,
    // A click inside a document selection clears on release. A drag keeps
    // the range and must not start a fresh text selection.
    pub(super) pending_collapse: Option<[i32; 2]>,
    last: Option<(Handle, clock::Instant, [i32; 2], u8)>,
}
pub(super) fn boundary(s: &str, i: usize) -> bool {
    s.is_char_boundary(i)
        && unicode_segmentation::GraphemeCursor::new(i, s.len(), true)
            .is_boundary(s, 0)
            .unwrap_or(false)
}
impl Scene {
    /// Enable document hit testing and selection colors for this text. Passing
    /// `None` disables selection. Native opt-in leaves keep their original behavior.
    pub fn set_document_text(
        &mut self,
        h: Handle,
        mode: Option<DocumentText>,
    ) -> Result<(), Error> {
        self.configure_selection(h, mode.is_some(), mode)
    }
    /// Whether a pointer is extending a plain-text selection.
    pub fn selecting_text(&self) -> bool {
        self.devices.selection.anchor.is_some()
    }
    /// Enable selection on a text leaf. Editing controls keep their independent selection.
    pub fn set_selectable(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.configure_selection(h, enabled, None)
    }
    fn configure_selection(
        &mut self,
        h: Handle,
        enabled: bool,
        mode: Option<DocumentText>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if enabled {
            if !matches!(self.nodes[&h.1].visual, Visual::Text(..)) || self.has_editor(h) {
                return Err(Error::Invalid);
            }
            if self.nodes[&h.1].document_text != mode {
                self.clear_text_owner(h);
                self.nodes.get_mut(&h.1).unwrap().document_text = mode;
            }
            self.devices.selection.enabled.insert(h);
        } else {
            self.clear_text_owner(h)
        }
        Ok(())
    }
    pub(super) fn clear_text_owner(&mut self, h: Handle) {
        if let Some(n) = self.nodes.get_mut(&h.1) {
            n.document_text = None;
        }
        self.devices.selection.enabled.remove(&h);
        if self.devices.selection.endpoint(h)
            || self.devices.selection.selected.contains(&h)
            || self.devices.selection.anchor.is_some_and(|v| v.0 == h)
        {
            self.clear_text_selection()
        }
        if self.devices.selection.last.is_some_and(|v| v.0 == h) {
            self.devices.selection.last = None
        }
    }
    /// Clear plain-text selection and invalidate only affected leaves.
    pub fn clear_text_selection(&mut self) {
        self.devices.selection.anchor = None;
        self.reset_ranges();
        self.publish_text(None);
    }
    fn reset_ranges(&mut self) {
        self.devices.selection.pending_collapse = None;
        if !self.devices.selection.selected.is_empty() {
            self.dirty.invalidate()
        }
        for h in std::mem::take(&mut self.devices.selection.selected) {
            let n = self.nodes.get_mut(&h.1).unwrap();
            n.selected_text = None;
            n.selected_break = false;
            self.invalidate_paint(h);
        }
    }
    fn selectable_text(&self, h: Handle) -> Option<&str> {
        if !self.devices.selection.enabled.contains(&h) || !self.input_scope(h) || self.hidden(h) {
            return None;
        }
        let n = self.nodes.get(&h.1)?;
        if n.disabled || n.has_editor() {
            return None;
        }
        if let Visual::Text(s, ..) = &n.visual {
            Some(s)
        } else {
            None
        }
    }
    /// Select a range in display order. Reverse drags and grapheme boundaries are supported.
    pub fn select_text(
        &mut self,
        mut a: (Handle, usize),
        mut b: (Handle, usize),
    ) -> Result<(), Error> {
        for (h, i) in [a, b] {
            if !self.selectable_text(h).is_some_and(|s| boundary(s, i)) {
                return Err(Error::Invalid);
            }
        }
        let next = SelectionSnapshot {
            anchor: a,
            caret: b,
            composing: false,
        };
        let index = |h| {
            self.list
                .iter()
                .position(|d| d.node == h)
                .ok_or(Error::Invalid)
        };
        let (mut i, mut j) = (index(a.0)?, index(b.0)?);
        if (i, a.1) > (j, b.1) {
            std::mem::swap(&mut i, &mut j);
            std::mem::swap(&mut a, &mut b)
        }
        self.reset_ranges();
        // A range ending at offset zero has no ink in its final leaf.
        // Paint a trailing separator only when the range continues through
        // more content. A visible replaced box counts, an empty wrapper does not.
        let last = if b.1 == 0 {
            (i..j)
                .rfind(|&k| {
                    let h = self.list[k].node;
                    self.selectable_text(h).is_some_and(|s| !s.is_empty())
                        || matches!(
                            self.nodes[&h.1].visual,
                            Visual::Picture(_) | Visual::Vector(_)
                        ) && !self.hidden(h)
                            && self.input_scope(h)
                })
                .unwrap_or(i)
        } else {
            j
        };
        for k in i..=j {
            let h = self.list[k].node;
            let Some(text) = self.selectable_text(h) else {
                continue;
            };
            let start = if h == a.0 { a.1 } else { 0 };
            let end = if h == b.0 { b.1 } else { text.len() };
            if start < end {
                let n = self.nodes.get_mut(&h.1).unwrap();
                n.selected_text = Some(start..end);
                n.selected_break = n.document_text.is_some() && k < last;
                if n.selected_break {
                    self.dirty.invalidate();
                }
                self.devices.selection.selected.push(h);
                self.invalidate_paint(h);
            }
        }
        self.publish_text(Some(next));
        Ok(())
    }
    /// Retrieve selected plain text, joining leaf boundaries with the supplied separator.
    pub fn selected_text(&self, separator: &str) -> String {
        self.devices
            .selection
            .selected
            .iter()
            .filter_map(|&h| {
                self.selectable_text(h)?
                    .get(self.nodes[&h.1].selected_text.clone()?)
            })
            .collect::<Vec<_>>()
            .join(separator)
    }
    fn text_point(&mut self, h: Handle, p: [i32; 2]) -> Option<(usize, Range<usize>)> {
        let [x, y] = self.local_point(h, p[0], p[1]).or_else(|| {
            let n = &self.nodes[&h.1];
            n.document_text?;
            let [l, t, _, _] = n.local?.edges();
            let q = self.unmap_pixel(h, p[0], p[1]);
            Some([q.x - l as f32, q.y - t as f32])
        })?;
        self.selectable_text(h)?;
        let n = &self.nodes[&h.1];
        let [left, top, _] = n.text_insets.map(|v| (v * self.scale).round());
        let buf = n.label_buffer(&mut self.fonts, self.scale, n.label_width(self.scale));
        let line = buf.lines.iter().min_by(|a, b| {
            let d = |l: &text::Line| {
                (n.text_origin(l.line_i, self.scale, l.line_top).1 + l.line_height * 0.5 + top - y)
                    .abs()
            };
            d(a).total_cmp(&d(b))
        })?;
        let x = x - left - n.text_origin(line.line_i, self.scale, 0.).0;
        let c = line.clusters.iter().min_by(|a, b| {
            let d = |c: &text::Cluster| (c.x + c.w * 0.5 - x).abs();
            d(a).total_cmp(&d(b))
        })?;
        let i = if (x >= c.x + c.w * 0.5) ^ c.rtl {
            c.end
        } else {
            c.start
        };
        let start = line.clusters.iter().map(|c| c.start).min()?;
        let end = line.clusters.iter().map(|c| c.end).max()?;
        let base = n.source_line_start(line.line_i);
        Some((base + i, base + start..base + end))
    }
    /// Resolve the selection default for a primary press, including blank space
    /// beside an in-flow text descendant. Does not change the original event target.
    pub fn document_selection_target(&self, hit: Handle, p: [i32; 2]) -> Option<Handle> {
        let n = self.nodes.get(&hit.1)?;
        if hit.0 != self.id
            || n.disabled
            || n.has_editor()
            || n.document_text == Some(DocumentText::Control)
        {
            return None;
        }
        if self.selectable_text(hit).is_some() {
            return Some(hit);
        }
        self.line_text(hit.1, p).map(|(_, h)| h)
    }

    // An inline label can have several structural boxes between the hit row
    // and the actual text. Only follow boxes intersecting the pressed line.
    fn line_text(&self, parent: NodeId, p: [i32; 2]) -> Option<(u32, Handle)> {
        self.layout
            .child_ids(parent)
            .filter_map(|id| {
                let n = &self.nodes[&id];
                let draw = n.draw?;
                // Overflow can extend the paint clip across other lines. Keep
                // wrappers traversable, but project only onto visible label boxes.
                let area = if n.document_text.is_some() {
                    draw.bounds.intersection(draw.clip)?
                } else {
                    draw.clip
                };
                let [l, t, r, b] = area.edges();
                if !(t..b).contains(&p[1]) || n.disabled || n.has_editor() {
                    return None;
                }
                let h = Handle(self.id, id);
                if let Some(mode) = n.document_text {
                    let x = p[0].clamp(l, r - 1);
                    return (mode != DocumentText::Control
                        && !n.pointer_excluded
                        && !self.selectable_text(h)?.is_empty()
                        && self.contains_pixel(h, x, p[1]))
                    .then_some((p[0].abs_diff(x), h));
                }
                if self.layout.style(id).ok()?.position == taffy::Position::Absolute {
                    return None;
                }
                self.line_text(id, p)
            })
            .min_by_key(|a| a.0)
    }

    // A drag can run through the whitespace outside text leaves. Project the
    // pointer to the closest painted document text without changing hit testing.
    fn drag_text(&self, p: [i32; 2]) -> Option<Handle> {
        self.list
            .iter()
            .filter_map(|d| {
                let h = d.node;
                self.nodes[&h.1].document_text?;
                if self.selectable_text(h)?.is_empty() {
                    return None;
                }
                let [l, t, r, b] = d.bounds.intersection(d.clip)?.edges();
                let x = p[0].abs_diff(p[0].clamp(l, r - 1)) as u64;
                let y = p[1].abs_diff(p[1].clamp(t, b - 1)) as u64;
                Some(((x * x).saturating_add(y * y), h))
            })
            .min_by_key(|a| a.0)
            .map(|a| a.1)
    }
    fn passive_label(&self, hit: Handle) -> bool {
        if self.nodes[&hit.1].document_text == Some(DocumentText::Control) {
            return true;
        }
        // A control's padding can take the hit instead of its passive text.
        // An ordinary ancestor of the same label remains a blank-page click.
        matches!(self.input.controls.get(&hit), Some((_, Role::Button)))
            && self.devices.selection.selected.iter().any(|h| {
                self.nodes[&h.1].document_text == Some(DocumentText::Control)
                    && std::iter::successors(self.node_parent(*h), |&p| self.node_parent(p))
                        .any(|p| p == hit)
            })
    }

    pub(super) fn selection_press(
        &mut self,
        hit: Option<Handle>,
        p: [i32; 2],
        now: clock::Instant,
    ) {
        self.devices.selection.pending_collapse = None;
        let Some(h) = hit.and_then(|h| self.document_selection_target(h, p)) else {
            self.devices.selection.last = None;
            if hit.is_some_and(|h| self.passive_label(h)) {
                return;
            }
            self.clear_text_selection();
            return;
        };
        let Some((mut i, line)) = self.text_point(h, p) else {
            self.clear_text_selection();
            return;
        };
        let count = self
            .devices
            .selection
            .last
            .filter(|&(k, t, v, n)| {
                k == h
                    && n < 3
                    && clock::since(now, t).as_millis() <= 500
                    && (0..2).all(|j| p[j].abs_diff(v[j]) <= 4)
            })
            .map_or(1, |v| v.3 + 1);
        let n = &self.nodes[&h.1];
        if count == 1
            && n.document_text.is_some()
            && n.selected_text.as_ref().is_some_and(|r| {
                r.contains(&i)
                    || (i == r.end && self.selectable_text(h).is_some_and(|s| i == s.len()))
            })
        {
            self.devices.selection.last = None;
            self.devices.selection.anchor = None;
            self.devices.selection.pending_collapse = Some(p);
            return;
        }
        // In a row with a leading item the fallback caret belongs to the
        // start of the anonymous run. A solitary text item uses its own hit.
        if hit.is_some_and(|owner| {
            owner != h
                && self.nodes[&h.1].document_text == Some(DocumentText::Anonymous)
                && self
                    .layout
                    .child_ids(self.layout.parent(h.1).unwrap_or(owner.1))
                    .take_while(|&id| id != h.1)
                    .any(|id| self.nodes[&id].draw.is_some())
        }) {
            i = line.start;
        }
        self.devices.selection.last = Some((h, now, p, count));
        let s = self.selectable_text(h).unwrap();
        let r = match count {
            2 => s
                .split_word_bound_indices()
                .find(|(start, w)| *start + w.len() > i.min(s.len().saturating_sub(1)))
                .map_or(i..i, |(start, w)| start..start + w.len()),
            3 => line,
            _ => i..i,
        };
        self.devices.selection.anchor = Some((h, r.start));
        let _ = self.select_text((h, r.start), (h, r.end));
    }
    pub(super) fn selection_motion(&mut self, p: [i32; 2]) {
        if let Some(anchor @ (leaf, _)) = self.devices.selection.anchor
            && let Some(h) = self
                .device_hit(p)
                .filter(|&h| self.selectable_text(h).is_some())
                .or_else(|| {
                    self.nodes[&leaf.1]
                        .document_text
                        .and_then(|_| self.drag_text(p))
                })
            && let Some((i, _)) = self.text_point(h, p)
        {
            let _ = self.select_text(anchor, (h, i));
        }
    }
}

impl Node {
    // The selected line separator can extend by a space advance beyond
    // the leaf. Keep one em in the damage envelope, never in hit testing.
    pub(super) fn selection_overflow(&self, scale: f32) -> Option<Rect> {
        if !self.selected_break {
            return None;
        }
        let Visual::Text(_, size, ..) = self.visual else {
            return None;
        };
        let [l, t, r, b] = self.local?.edges();
        let pad = (size * scale).ceil() as i32;
        Rect::new(l.saturating_sub(pad), t, r.saturating_add(pad), b)
    }
}

/// Directed endpoints in UTF-8 bytes of the committed text. Contains no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionSnapshot {
    /// Fixed end, including its owning leaf.
    pub anchor: (Handle, usize),
    /// Moving end, possibly in another plain text leaf.
    pub caret: (Handle, usize),
    /// An IME owns provisional text outside the committed offsets.
    pub composing: bool,
}
/// Synchronous notification after a distinct selection state has been installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionChange {
    /// Editor changed or was detached (None).
    Editor(Handle, Option<SelectionSnapshot>),
    /// Document selection changed or was cleared (None).
    Text(Option<SelectionSnapshot>),
}
type Notify = Box<dyn FnMut(&Scene, SelectionChange)>;
struct Observer {
    callback: Notify,
    detaching: Option<Handle>,
    editors: std::collections::HashMap<Handle, SelectionSnapshot>,
}
impl Selection {
    pub(super) fn endpoint(&self, h: Handle) -> bool {
        self.snapshot
            .is_some_and(|s| s.anchor.0 == h || s.caret.0 == h)
    }
}
impl Scene {
    /// Read a field selection, including when unfocused.
    #[cfg(feature = "text-input")]
    pub fn editor_selection(&self, h: Handle) -> Option<SelectionSnapshot> {
        let e = self.editor(h)?;
        let [a, b] = e.selection_offsets();
        Some(SelectionSnapshot {
            anchor: (h, a),
            caret: (h, b),
            composing: e.composing(),
        })
    }
    /// Read the directed document selection. A collapsed caret is still present.
    pub fn text_selection(&self) -> Option<SelectionSnapshot> {
        self.devices.selection.snapshot
    }
    /// Replace the observer without replaying existing or newly mounted fields.
    /// Editing changes are visible before the edit result callback.
    pub fn on_selection_change(&mut self, f: impl FnMut(&Scene, SelectionChange) + 'static) {
        #[cfg(not(feature = "text-input"))]
        let editors = Default::default();
        #[cfg(feature = "text-input")]
        let editors = self
            .nodes
            .keys()
            .filter_map(|&id| {
                let h = Handle(self.id, id);
                Some((h, self.editor_selection(h)?))
            })
            .collect();
        self.devices.selection.observer = Some(Box::new(Observer {
            callback: Box::new(f),
            detaching: None,
            editors,
        }));
    }
    /// Stop observing without disturbing selection.
    pub fn clear_selection_change(&mut self) {
        self.devices.selection.observer = None;
    }
    // Focus recovery may cancel an IME on the retiring field. Only emit detach.
    pub(super) fn retiring_field(&mut self, h: Handle) {
        if let Some(o) = &mut self.devices.selection.observer {
            o.detaching = Some(h);
        }
    }
    pub(super) fn sync_selection(&mut self, h: Handle) {
        let Some(mut o) = self.devices.selection.observer.take() else {
            return;
        };
        #[cfg(not(feature = "text-input"))]
        let next = None;
        #[cfg(feature = "text-input")]
        let next = self.editor_selection(h);
        let old = match next {
            Some(s) => o.editors.insert(h, s),
            None => o.editors.remove(&h),
        };
        if o.detaching == Some(h) && next.is_none() {
            o.detaching = None;
        }
        if o.detaching != Some(h) && old.is_some() && old != next {
            (o.callback)(self, SelectionChange::Editor(h, next));
        }
        self.devices.selection.observer = Some(o);
    }
    fn publish_text(&mut self, next: Option<SelectionSnapshot>) {
        if self.text_selection() == next {
            return;
        }
        self.devices.selection.snapshot = next;
        if let Some(mut o) = self.devices.selection.observer.take() {
            (o.callback)(self, SelectionChange::Text(next));
            self.devices.selection.observer = Some(o);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taffy::prelude::{Position, Size, auto, length};

    fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
        Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(h),
            },
            ..Default::default()
        }
    }

    #[cfg(windows)]
    #[test]
    fn document_break_uses_space_advance_and_ancestor_clip() {
        // Chrome 159, Segoe UI at 14px. "Planning" spans 53.765625 CSS px,
        // and the selected block separator adds one space before snapping.
        for z in [1, 2] {
            for clipped in [false, true] {
                let mut s = Scene::new(180 * z, 90 * z, z as f32).unwrap();
                let body = s
                    .append(
                        s.root(),
                        at(0., 0., 180., 90.),
                        Visual::Panel(Ink::Rgb(0xfff8f0), 0.),
                    )
                    .unwrap();
                let parent = s
                    .append(body, at(12., 8., 55., 32.), Visual::Empty)
                    .unwrap();
                s.set_overflow_visible(parent, !clipped, !clipped).unwrap();
                let mut label = |h, x, y, t: &str| {
                    let a = s
                        .append(
                            h,
                            at(x, y, 53.765625, 20.),
                            Visual::Text(t.into(), 14., 400, Ink::Rgb(0x502800)),
                        )
                        .unwrap();
                    s.set_document_text(a, Some(DocumentText::Element)).unwrap();
                    s.set_text_style(
                        a,
                        TextStyle {
                            line_height: Some(20.),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    a
                };
                let a = label(parent, 0., 6., "Planning");
                let b = label(body, 12., 52., "Review");
                s.render().unwrap();
                let before = s.pixels().to_vec();
                s.select_text((a, 0), (b, 2)).unwrap();
                s.render().unwrap();
                let expected = (if clipped { 55 } else { 58 }) * z;
                let pos = ((14 * z * 180 * z) + 12 * z) as usize;
                assert_eq!(
                    s.pixels()[pos..]
                        .iter()
                        .take_while(|v| **v & 0xffffff == 0x3366ce)
                        .count(),
                    expected as usize,
                    "scale {z} clip {clipped} first {:x}",
                    s.pixels()[pos]
                );
                let painted = s.pixels().to_vec();
                s.damage
                    .invalidate(Rect::new(0, 0, (180 * z) as i32, (90 * z) as i32).unwrap());
                s.render().unwrap();
                assert!(painted == s.pixels());
                s.clear_text_selection();
                s.render().unwrap();
                assert!(before == s.pixels());
            }
        }
    }

    #[test]
    fn controls_are_passive_and_native_selection_stays_opt_in() {
        let mut s = Scene::new(220, 128, 1.).unwrap();
        let group = s
            .append(s.root(), at(5., 8., 200., 90.), Visual::Empty)
            .unwrap();
        let mut label = |top| {
            s.append(
                group,
                at(4., top, 70., 20.),
                Visual::Text("Start".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap()
        };
        let control = label(2.);
        let text = label(35.);
        let native = label(64.);
        s.set_document_text(control, Some(DocumentText::Control))
            .unwrap();
        s.set_document_text(text, Some(DocumentText::Element))
            .unwrap();
        s.set_selectable(native, true).unwrap();
        s.render().unwrap();
        assert_eq!(s.document_selection_target(control, [20, 14]), None);
        assert_eq!(s.document_selection_target(group, [170, 14]), None);
        assert_eq!(s.document_selection_target(group, [170, 80]), None);
        assert_eq!(s.document_selection_target(group, [170, 50]), Some(text));
        s.select_text((control, 0), (text, 2)).unwrap();
        s.dispatch(Input::Down(18, 14));
        s.dispatch(Input::Up(18, 14));
        assert_eq!(s.selected_text("|"), "Start|St");
        s.set_document_text(text, None).unwrap();
        assert!(s.text_selection().is_none());
        assert_eq!(s.document_selection_target(group, [170, 50]), None);
        assert_eq!(s.document_selection_target(native, [20, 80]), Some(native));
    }

    #[test]
    fn zero_offset_end_includes_only_visible_replaced_content() {
        for picture in [false, true] {
            let mut s = Scene::new(300, 160, 1.).unwrap();
            let label = |v: &str| Visual::Text(v.into(), 14., 400, Ink::Rgb(0x242424));
            let a = s
                .append(s.root(), at(10., 5., 100., 20.), label("First"))
                .unwrap();
            let visual = if picture {
                Visual::Picture(Image::from_rgba8(1, 1, &[25, 25, 25, 255]).unwrap())
            } else {
                Visual::Empty
            };
            s.append(s.root(), at(10., 30., 16., 16.), visual).unwrap();
            let b = s
                .append(s.root(), at(30., 30., 80., 20.), label("Second"))
                .unwrap();
            for h in [a, b] {
                s.set_document_text(h, Some(DocumentText::Anonymous))
                    .unwrap();
            }
            s.render().unwrap();
            s.select_text((b, 0), (a, 0)).unwrap();
            assert_eq!(s.nodes[&a.1].selected_break, picture);
            s.select_text((a, 0), (b, 1)).unwrap();
            assert!(s.nodes[&a.1].selected_break);
        }
    }

    #[test]
    fn document_drag_leaves_a_scroll_box_during_layout() {
        for z in [1, 2] {
            let mut s = Scene::new(300 * z, 160 * z, z as f32).unwrap();
            let label = |v: &str| Visual::Text(v.into(), 14., 400, Ink::Rgb(0x242424));
            let first = s
                .append(s.root(), at(20., 12., 100., 20.), label("Start"))
                .unwrap();
            s.set_document_text(first, Some(DocumentText::Control))
                .unwrap();
            let scroller = s
                .append(s.root(), at(16., 48., 220., 84.), Visual::Empty)
                .unwrap();
            s.set_scroll_axes(scroller, false, true, false).unwrap();
            for (i, v) in ["Middle", "End"].into_iter().enumerate() {
                let row = s
                    .append(
                        scroller,
                        at(4., 4. + 36. * i as f32, 200., 32.),
                        Visual::Empty,
                    )
                    .unwrap();
                s.append(row, at(0., 4., 4., 16.), Visual::Empty).unwrap();
                let text = s.append(row, at(4., 6., 80., 20.), label(v)).unwrap();
                s.set_document_text(text, Some(DocumentText::Anonymous))
                    .unwrap();
            }
            s.render().unwrap();
            let a = z as i32;
            s.dispatch(Input::Down(160 * a, 104 * a));
            s.pointer_move(4 * a, 4 * a);
            assert_eq!(s.selected_text("|"), "Start|Middle");
            s.render().unwrap();
            assert_eq!(s.selected_text("|"), "Start|Middle");
            s.dispatch(Input::Up(4 * a, 4 * a));
            assert_eq!(s.text_selection().unwrap().caret, (first, 0));
        }
    }

    #[test]
    fn document_press_defers_collapse_and_keeps_control_labels_passive() {
        for z in [1, 2] {
            let a = z as i32;
            let mut s = Scene::new(384 * z, 440 * z, z as f32).unwrap();
            let body = s
                .append(
                    s.root(),
                    at(0., 0., 384., 440.),
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            let button = s
                .append(
                    body,
                    at(32., 16., 112., 32.),
                    Visual::Panel(Ink::Rgb(0xf0f0f0), 0.),
                )
                .unwrap();
            s.control(button, "Theme", Role::Button).unwrap();
            let mut label = |owner, rect, word: &str, kind| {
                let h = s
                    .append(
                        owner,
                        rect,
                        Visual::Text(word.into(), 14., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                s.set_document_text(h, Some(kind)).unwrap();
                h
            };
            label(
                button,
                at(35., 8., 42., 15.),
                "Theme",
                DocumentText::Control,
            );
            label(
                body,
                at(44., 316., 296., 20.),
                "Clear",
                DocumentText::Anonymous,
            );
            label(
                body,
                at(58., 370., 46., 20.),
                "Archive",
                DocumentText::Element,
            );
            s.render().unwrap();
            s.dispatch(Input::Down(102 * a, 380 * a));
            s.pointer_move(a, a);
            s.dispatch(Input::Up(a, a));
            assert_eq!(s.selected_text("|"), "Theme|Clear|Archive");
            let selected = s.text_selection().unwrap();
            s.render().unwrap();
            let painted = s.pixels().to_vec();
            for press in [[192, 326], [54, 326]] {
                s.dispatch(Input::Down(press[0] * a, press[1] * a));
                assert_eq!(s.text_selection(), Some(selected));
                s.pointer_move(a, a);
                s.dispatch(Input::Up(a, a));
                assert_eq!(s.text_selection(), Some(selected));
            }
            for x in [64, 90] {
                s.dispatch(Input::Down(x * a, 32 * a));
                s.dispatch(Input::Up(x * a, 32 * a));
                assert_eq!(s.text_selection(), Some(selected));
            }
            s.dispatch(Input::Down(54 * a, 326 * a));
            s.dispatch(Input::Cancel);
            s.dispatch(Input::Up(54 * a, 326 * a));
            s.render().unwrap();
            assert_eq!(s.text_selection(), Some(selected));
            assert!(s.pixels() == painted);
            s.dispatch(Input::Down(54 * a, 326 * a));
            s.dispatch(Input::Up(54 * a, 326 * a));
            assert!(s.selected_text("|").is_empty());
            s.select_text(selected.anchor, selected.caret).unwrap();
            s.dispatch(Input::Down(a, a));
            assert!(s.selected_text("|").is_empty());
        }
    }

    #[test]
    fn press_beside_nested_document_text_uses_its_own_line() {
        for z in [1, 2] {
            let mut s = Scene::new(320 * z, 140 * z, z as f32).unwrap();
            let first = s
                .append(
                    s.root(),
                    at(24., 14., 80., 24.),
                    Visual::Text("Start".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            let row = s
                .append(
                    s.root(),
                    at(20., 70., 264., 36.),
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            s.set_document_text(first, Some(DocumentText::Element))
                .unwrap();
            let inline = |w| Style {
                size: Size {
                    width: length(w),
                    height: length(24.),
                },
                ..Default::default()
            };
            let group = s.append(row, inline(80.), Visual::Empty).unwrap();
            let leaf = s
                .append(
                    group,
                    inline(75.),
                    Visual::Text("Final".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_document_text(leaf, Some(DocumentText::Anonymous))
                .unwrap();
            s.render().unwrap();
            let a = z as i32;
            let press = [180 * a, 80 * a];
            assert_eq!(s.device_hit(press), Some(row));
            assert_eq!(s.document_selection_target(row, press), Some(leaf));
            assert_eq!(s.document_selection_target(row, [180 * a, 101 * a]), None);
            s.dispatch(Input::Down(press[0], press[1]));
            s.pointer_move(a, a);
            s.dispatch(Input::Up(a, a));
            let snap = s.text_selection().unwrap();
            assert_eq!(snap.anchor, (leaf, 5));
            assert_eq!(snap.caret, (first, 0));
            assert_eq!(s.selected_text("|"), "Start|Final");
            s.render().unwrap();
            let incremental = s.pixels().to_vec();
            s.damage
                .invalidate(Rect::new(0, 0, 320 * a, 140 * a).unwrap());
            s.render().unwrap();
            assert!(s.pixels() == incremental);
            // Visible overflow enlarges the paint clip, not the label's line box.
            s.set_overflow_visible(leaf, true, true).unwrap();
            s.render().unwrap();
            assert_eq!(s.drag_text([a, a]), Some(first));
            assert_eq!(s.document_selection_target(row, press), Some(leaf));
            assert_eq!(s.document_selection_target(row, [180 * a, 101 * a]), None);
            s.set_pointer_events(leaf, false).unwrap();
            assert_eq!(s.document_selection_target(row, press), None);
            s.set_pointer_events(leaf, true).unwrap();
            s.set_disabled(group, true).unwrap();
            assert_eq!(s.document_selection_target(row, press), None);
            s.set_disabled(group, false).unwrap();
            s.set_visibility(group, Some(false)).unwrap();
            s.render().unwrap();
            assert_eq!(s.document_selection_target(row, press), None);
            s.set_visibility(group, None).unwrap();
            s.render().unwrap();
            assert_eq!(s.document_selection_target(row, press), Some(leaf));
            s.set_document_text(leaf, Some(DocumentText::Control))
                .unwrap();
            assert_eq!(s.document_selection_target(row, press), None);
            s.set_document_text(leaf, None).unwrap();
            assert_eq!(s.document_selection_target(row, press), None);
        }
    }

    #[test]
    fn drag_from_flex_whitespace_across_lines() {
        for z in [1, 2] {
            for anonymous in [true, false] {
                let mut s = Scene::new(300 * z, 160 * z, z as f32).unwrap();
                let body = s
                    .append(
                        s.root(),
                        at(0., 0., 300., 160.),
                        Visual::Panel(Ink::Rgb(0xffffff), 0.),
                    )
                    .unwrap();
                let mut leaves = Vec::new();
                for (i, t) in ["Start", "Middle", "End"].into_iter().enumerate() {
                    let row = s
                        .append(
                            body,
                            at(15., 15. + i as f32 * 40., 230., 32.),
                            Visual::Empty,
                        )
                        .unwrap();
                    if anonymous {
                        s.append(row, at(0., 6., 8., 16.), Visual::Empty).unwrap();
                    }
                    let h = s
                        .append(
                            row,
                            at(8., 6., 64., 20.),
                            Visual::Text(t.into(), 14., 400, Ink::Rgb(0x242424)),
                        )
                        .unwrap();
                    s.set_document_text(
                        h,
                        Some(if anonymous {
                            DocumentText::Anonymous
                        } else {
                            DocumentText::Element
                        }),
                    )
                    .unwrap();
                    leaves.push(h);
                }
                s.render().unwrap();
                let before = s.pixels().to_vec();
                let a = z as i32;
                s.dispatch(Input::Down(165 * a, 110 * a));
                s.pointer_move(3 * a, 3 * a);
                s.dispatch(Input::Up(3 * a, 3 * a));
                assert_eq!(
                    s.selected_text("|"),
                    if anonymous {
                        "Start|Middle"
                    } else {
                        "Start|Middle|End"
                    }
                );
                let selected = s.text_selection().unwrap();
                assert_eq!(selected.caret, (leaves[0], 0));
                assert_eq!(selected.anchor, (leaves[2], if anonymous { 0 } else { 3 }));
                s.render().unwrap();
                assert!(s.pixels() != before);
                s.clear_text_selection();
                s.render().unwrap();
                assert!(s.pixels() == before);
            }
        }
    }
}
