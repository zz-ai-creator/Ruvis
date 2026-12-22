//! Selection on opt-in text leaves. Offsets address UTF-8 grapheme boundaries.
use super::*;
use std::{collections::HashSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
#[derive(Default)]
pub(super) struct Selection {
    pub(super) enabled: HashSet<Handle>,
    selected: Vec<Handle>,
    snapshot: Option<SelectionSnapshot>,
    observer: Option<Box<Observer>>,
    pub anchor: Option<(Handle, usize)>,
    last: Option<(Handle, clock::Instant, [i32; 2], u8)>,
}
pub(super) fn boundary(s: &str, i: usize) -> bool {
    s.is_char_boundary(i)
        && unicode_segmentation::GraphemeCursor::new(i, s.len(), true)
            .is_boundary(s, 0)
            .unwrap_or(false)
}
impl Scene {
    /// Whether a pointer is extending a plain-text selection.
    pub fn selecting_text(&self) -> bool {
        self.devices.selection.anchor.is_some()
    }
    /// Enable selection on a text leaf. Editing controls keep their independent selection.
    pub fn set_selectable(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled {
            if !matches!(self.nodes[&h.1].visual, Visual::Text(..)) || self.has_editor(h) {
                return Err(Error::Invalid);
            }
            self.devices.selection.enabled.insert(h);
        } else {
            self.clear_text_owner(h)
        }
        Ok(())
    }
    pub(super) fn clear_text_owner(&mut self, h: Handle) {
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
        if !self.devices.selection.selected.is_empty() {
            self.dirty = true
        }
        for h in std::mem::take(&mut self.devices.selection.selected) {
            self.nodes.get_mut(&h.1).unwrap().selected_text = None;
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
        let order: Vec<_> = self
            .list
            .iter()
            .map(|d| d.node)
            .filter(|&h| self.selectable_text(h).is_some())
            .collect();
        let index = |h| order.iter().position(|&k| k == h).ok_or(Error::Invalid);
        let (mut i, mut j) = (index(a.0)?, index(b.0)?);
        if (i, a.1) > (j, b.1) {
            std::mem::swap(&mut i, &mut j);
            std::mem::swap(&mut a, &mut b)
        }
        self.reset_ranges();
        for &h in &order[i..=j] {
            let start = if h == a.0 { a.1 } else { 0 };
            let end = if h == b.0 {
                b.1
            } else {
                self.selectable_text(h).unwrap().len()
            };
            if start < end {
                self.nodes.get_mut(&h.1).unwrap().selected_text = Some(start..end);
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
        let [x, y] = self.local_point(h, p[0], p[1])?;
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
    pub(super) fn selection_press(
        &mut self,
        hit: Option<Handle>,
        p: [i32; 2],
        now: clock::Instant,
    ) {
        let Some(h) = hit.filter(|&h| self.devices.selection.enabled.contains(&h)) else {
            self.devices.selection.last = None;
            self.clear_text_selection();
            return;
        };
        let Some((i, line)) = self.text_point(h, p) else {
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
        if let Some(anchor) = self.devices.selection.anchor
            && let Some(h) = self.device_hit(p)
            && let Some((i, _)) = self.text_point(h, p)
        {
            let _ = self.select_text(anchor, (h, i));
        }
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
