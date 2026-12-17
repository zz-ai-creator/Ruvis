use super::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Single-line editing commands. Movement is by extended grapheme cluster.
#[derive(Debug)]
pub enum Edit {
    /// Insert text or commit the current composition.
    Commit(String),
    /// Temporary composition and optional UTF-8 cursor range.
    Preedit(String, Option<(usize, usize)>),
    /// Discard the composition without modifying the backing text.
    Cancel,
    /// Delete backward.
    Backspace,
    /// Delete forward.
    Delete,
    /// Move to previous cluster, optionally extending the selection.
    Left(bool),
    /// Move to next cluster, optionally extending the selection.
    Right(bool),
    /// Move to the start, optionally extending the selection.
    Home(bool),
    /// Move to the end, optionally extending the selection.
    End(bool),
    /// Select all committed text.
    All,
    /// Undo one committed edit.
    Undo,
    /// Restore an undone edit.
    Redo,
}
#[derive(Default, Clone)]
struct State {
    text: String,
    anchor: usize,
    pos: usize,
}
impl State {
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.pos)..self.anchor.max(self.pos)
    }
    fn previous(&self) -> usize {
        self.text[..self.pos]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.pos
            + self.text[self.pos..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    fn mov(&mut self, i: usize, extend: bool) {
        self.pos = i;
        if !extend {
            self.anchor = i
        }
    }
}
/// Single-line value, selection, composition and bounded undo history.
#[derive(Default)]
pub struct Editor {
    state: State,
    undo: Vec<State>,
    redo: Vec<State>,
    composition: Option<(String, Option<(usize, usize)>)>,
    pub(super) scroll: f32,
    pub(super) caret: [i32; 3],
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}'))
        .collect()
}
impl Editor {
    /// Create an editor with an empty history.
    pub fn new(value: &str) -> Self {
        let text = clean(value);
        let pos = text.len();
        Self {
            state: State {
                text,
                pos,
                anchor: pos,
            },
            ..Default::default()
        }
    }
    /// Committed value, excluding the active composition.
    pub fn text(&self) -> &str {
        &self.state.text
    }
    /// Selected committed text.
    pub fn selected(&self) -> &str {
        &self.state.text[self.state.range()]
    }
    /// Whether the input method owns a provisional string.
    pub fn composing(&self) -> bool {
        self.composition.is_some()
    }
    /// Visible text with any composition substituted for the selection.
    pub fn display(&self) -> String {
        let mut s = self.state.text.clone();
        if let Some((v, _)) = &self.composition {
            s.replace_range(self.state.range(), v)
        }
        s
    }
    pub(super) fn geometry(&self) -> (Option<usize>, Range<usize>, Range<usize>) {
        let range = self.state.range();
        if let Some((v, c)) = &self.composition {
            let start = range.start;
            let (a, b) = c.unwrap_or_default();
            (
                c.map(|_| start + a),
                start + a.min(b)..start + a.max(b),
                start..start + v.len(),
            )
        } else {
            (Some(self.state.pos), range, 0..0)
        }
    }
    pub(super) fn place(&mut self, i: usize, extend: bool) {
        self.composition = None;
        let at = self
            .text()
            .grapheme_indices(true)
            .map(|(j, _)| j)
            .chain([self.text().len()])
            .take_while(|j| *j <= i)
            .last()
            .unwrap_or(0);
        self.state.mov(at, extend)
    }
    fn replace(&mut self, range: Range<usize>, v: &str) {
        if range.is_empty() && v.is_empty() {
            return;
        }
        if self.undo.len() == 100 {
            self.undo.remove(0);
        }
        self.undo.push(self.state.clone());
        self.redo.clear();
        let pos = range.start + v.len();
        self.state.text.replace_range(range, v);
        let pos = self
            .text()
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i >= pos)
            .unwrap_or(self.text().len());
        self.state.mov(pos, false)
    }
    /// Apply one command. Preedit updates do not consume undo entries.
    pub fn apply(&mut self, cmd: Edit) {
        use Edit::*;
        self.composition = None;
        let s = &mut self.state;
        let r = s.range();
        match cmd {
            Cancel => {}
            Preedit(v, c) if !v.is_empty() && clean(&v) == v => {
                let cursor = c.filter(|(a, b)| v.is_char_boundary(*a) && v.is_char_boundary(*b));
                self.composition = Some((v, cursor));
            }
            Preedit(..) => {}
            Commit(v) => {
                let v = clean(&v);
                if !v.is_empty() {
                    self.replace(r, &v)
                }
            }
            Backspace | Delete => {
                let r = if !r.is_empty() {
                    r
                } else if matches!(cmd, Backspace) {
                    s.previous()..s.pos
                } else {
                    s.pos..s.next()
                };
                self.replace(r, "")
            }
            Left(e) => s.mov(
                if !e && !r.is_empty() {
                    r.start
                } else {
                    s.previous()
                },
                e,
            ),
            Right(e) => s.mov(if !e && !r.is_empty() { r.end } else { s.next() }, e),
            Home(e) => s.mov(0, e),
            End(e) => s.mov(s.text.len(), e),
            All => {
                s.anchor = 0;
                s.pos = s.text.len();
            }
            Undo => {
                if let Some(prev) = self.undo.pop() {
                    self.redo.push(std::mem::replace(s, prev))
                }
            }
            Redo => {
                if let Some(next) = self.redo.pop() {
                    self.undo.push(std::mem::replace(s, next))
                }
            }
        }
    }
}
impl Scene {
    /// Attach a single-line editor to a panel. The editor owns the panel contents.
    pub fn text_field(&mut self, h: Handle, label: &str, value: &str) -> Result<(), Error> {
        self.control(h, label, Role::TextInput)?;
        self.nodes.get_mut(&h.1).unwrap().editor = Some(Editor::new(value));
        self.record(Event::SetText(h));
        self.refresh_field(h);
        Ok(())
    }
    /// Read the state of a mounted editor.
    pub fn editor(&self, h: Handle) -> Option<&Editor> {
        self.check(h).ok()?;
        self.nodes[&h.1].editor.as_ref()
    }
    pub(super) fn refresh_field(&mut self, h: Handle) {
        if let Some(n) = self.nodes.get_mut(&h.1) {
            n.layer = None;
            self.invalidate_control(Some(h));
        }
    }
    /// Apply an editing command to the focused field.
    pub fn edit(&mut self, cmd: Edit) -> bool {
        let Some(h) = self.focused() else {
            return false;
        };
        let tracing = self.tracing();
        let Some(e) = self.nodes.get_mut(&h.1).and_then(|n| n.editor.as_mut()) else {
            return false;
        };
        let before = tracing.then(|| e.text().to_owned());
        e.apply(cmd);
        if before.is_some_and(|v| v != e.text()) {
            self.record(Event::Edited(h));
        }
        self.refresh_field(h);
        true
    }
    /// Place the caret from a physical point, including transformed fields.
    pub fn place_caret_at(&mut self, x: i32, y: i32, extend: bool) {
        let Some(h) = self.focused() else { return };
        let Some(d) = self.nodes[&h.1].draw else {
            return;
        };
        let p = self.unmap_pixel(h, x, y);
        let l = self.nodes[&h.1].local.unwrap().edges()[0];
        self.place_caret(
            (p.x - l as f32 + d.bounds.edges()[0] as f32).floor() as i32,
            extend,
        )
    }
    /// Place or extend the selection from a physical client x coordinate.
    pub fn place_caret(&mut self, x: i32, extend: bool) {
        let Some(h) = self.focused() else { return };
        let n = self.nodes.get_mut(&h.1).unwrap();
        let (Some(e), Some(d)) = (&mut n.editor, n.draw) else {
            return;
        };
        let x = x as f32 - d.bounds.edges()[0] as f32 - 10. * self.scale + e.scroll;
        let buf = self.fonts.shape(e.text(), 16. * self.scale, 400);
        let index = buf.hit(x, 1.).map_or(e.text().len(), |c| c.index);
        e.place(index, extend);
        self.refresh_field(h);
    }
    /// Physical IME anchor of the focused editor after rendering.
    pub fn caret_area(&self) -> Option<[i32; 3]> {
        let h = self.focused()?;
        let [x, y, height] = self.editor(h)?.caret;
        let [l, t, r, b] = self.nodes[&h.1].draw?.clip.edges();
        let n = &self.nodes[&h.1];
        let [left, top, _, _] = n.local?.edges();
        let [x, y, _, bottom] = composition::mapped(
            n.world,
            Rect::new(left + x, top + y, left + x + 1, top + y + height)?,
        )?
        .edges();
        Some([x.clamp(l, r - 1), y.clamp(t, b - 1), bottom - y])
    }
}
