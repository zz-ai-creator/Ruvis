//! Selection on opt-in text leaves. Offsets address UTF-8 grapheme boundaries.
use super::*;
use std::{collections::HashSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
#[derive(Default)]
pub(super) struct Selection {
    pub(super) enabled: HashSet<Handle>,
    selected: Vec<Handle>,
    pub anchor: Option<(Handle, usize)>,
    last: Option<(Handle, clock::Instant, [i32; 2], u8)>,
}
pub(super) fn boundary(s: &str, i: usize) -> bool {
    i == s.len() || s.grapheme_indices(true).any(|(k, _)| k == i)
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
            if !matches!(self.nodes[&h.1].visual, Visual::Text(..)) || self.editor(h).is_some() {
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
        if self.devices.selection.selected.contains(&h)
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
        if n.disabled || n.editor.is_some() {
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
        let anchor = self.devices.selection.anchor;
        self.clear_text_selection();
        self.devices.selection.anchor = anchor;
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
        Some((i, start..end))
    }
    pub(super) fn selection_press(
        &mut self,
        hit: Option<Handle>,
        p: [i32; 2],
        now: clock::Instant,
    ) {
        self.clear_text_selection();
        let Some(h) = hit.filter(|&h| self.devices.selection.enabled.contains(&h)) else {
            self.devices.selection.last = None;
            return;
        };
        let Some((i, line)) = self.text_point(h, p) else {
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
