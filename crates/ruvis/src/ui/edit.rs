use super::*;
use std::ops::Range;
use std::sync::Arc as Shared;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default, Clone)]
struct State {
    text: Shared<String>,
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Typing {
    Insert,
    Backward,
    Forward,
}

// Only a controlled field with an outstanding edit owns a checkpoint.
// History entries are immutable and shared, including any evicted oldest entry.
struct Checkpoint {
    state: State,
    typing: Option<Typing>,
    undo: Vec<Shared<State>>,
    redo: Vec<Shared<State>>,
}

// Preserve positions by grapheme ordinal in the changed span and by distance
// from the end in an unchanged suffix. Never form an interior UTF-8 offset.
fn map_position(old: &str, new: &str, at: usize) -> usize {
    let before = old[..at].graphemes(true).count();
    let after = old[at..].graphemes(true).count();
    let count = new.graphemes(true).count();
    let suffix = old
        .graphemes(true)
        .rev()
        .zip(new.graphemes(true).rev())
        .take_while(|(a, b)| a == b)
        .count();
    let index = if before == 0 {
        0
    } else if after <= suffix {
        count - after
    } else {
        before.min(count - suffix)
    };
    new.grapheme_indices(true)
        .nth(index)
        .map_or(new.len(), |(i, _)| i)
}

/// Optional overrides for the editor insertion point and active selection.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct EditorColors {
    /// Insertion caret. None follows the field.
    pub caret: Option<Ink>,
    /// Highlight background.
    pub highlight: Option<Ink>,
    /// Selected text.
    pub selected: Option<Ink>,
}
impl Scene {
    /// Change editor colors without altering composition or undo history.
    pub fn set_editor_colors(&mut self, h: Handle, colors: EditorColors) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if e.colors != colors {
            e.colors = colors;
            self.invalidate_paint(h);
        }
        Ok(())
    }
}
// LF positions either side of an edit gap. Suffix distances are measured
// backwards from EOF, so typing without crossing a line never shifts the tail.
#[cfg(feature = "large-editor")]
#[derive(Default)]
pub(super) struct RowIndex {
    pub(super) wraps: paint::WrapIndex,
    ready: bool,
    pub(super) first: usize,
    before: Vec<usize>,
    after: Vec<usize>,
}
#[cfg(feature = "large-editor")]
impl RowIndex {
    fn patch(&mut self, len: usize, r: Range<usize>, v: &str) {
        self.wraps.invalidate(r.start, v);
        if !self.ready {
            return;
        }
        while let Some(&p) = self.before.last().filter(|&&p| p >= r.start) {
            self.after.push(len - p);
            self.before.pop();
        }
        while let Some(&d) = self.after.last().filter(|&&d| len - d < r.start) {
            self.before.push(len - d);
            self.after.pop();
        }
        while self.after.last().is_some_and(|d| len - d < r.end) {
            self.after.pop();
        }
        self.before
            .extend(v.match_indices('\n').map(|(i, _)| i + r.start));
    }
    pub(super) fn single(&self) -> bool {
        self.before.is_empty() && self.after.is_empty()
    }
    fn around(&mut self, text: &str, focus: Range<usize>, n: usize) -> Range<usize> {
        let len = text.len();
        if !self.ready {
            for (p, _) in text.match_indices('\n') {
                if p < focus.start {
                    self.before.push(p)
                } else {
                    self.after.push(len - p)
                }
            }
            self.after.reverse();
            self.ready = true;
        }
        let rank = |p| {
            self.before.partition_point(|&i| i < p) + self.after.len()
                - self.after.partition_point(|&d| len - d >= p)
        };
        let at = |i| {
            self.before.get(i).copied().or_else(|| {
                self.after
                    .get((self.after.len() + self.before.len()).checked_sub(i + 1)?)
                    .map(|d| len - d)
            })
        };
        self.first = rank(focus.start).saturating_sub(n);
        let start = rank(focus.start)
            .checked_sub(n + 1)
            .and_then(at)
            .map_or(0, |p| p + 1);
        let end = at(rank(focus.end) + n).unwrap_or(len);
        start..end
    }
}
#[derive(Default, PartialEq)]
enum ImeVeto {
    #[default]
    None,
    Suppressed,
    AwaitCommit,
}
struct PreeditState {
    text: String,
    cursor: Option<(usize, usize)>,
    // Display coordinates can extend beyond the IME span. The committed
    // State keeps the directed replacement range for commit and undo.
    pointer: Option<[usize; 2]>,
}
/// Editor value, selection, composition and bounded undo history.
#[derive(Default)]
pub struct Editor {
    ime_veto: ImeVeto,
    #[cfg(feature = "large-editor")]
    pub(super) window: Option<Box<RowIndex>>,
    pub(super) painted: Range<usize>,
    pub(super) colors: EditorColors,
    pub(super) ink: Option<Ink>,
    font: Option<(f32, u16)>,
    pub(super) columns: Option<u16>,
    pub(super) web_rows: Option<(u16, bool, bool)>,
    pub(super) placeholder: Option<(String, Ink)>,
    read_only: bool,
    no_selection: bool,
    password: bool,
    pub(super) subpixel: bool,
    #[cfg(windows)]
    pub(super) deferred_lcd: bool,
    #[cfg(windows)]
    pub(super) grayscale_layer: bool,
    pub(super) layout_padding: bool,
    /// Natural advance of the last displayed single line, in logical pixels.
    pub(super) line_width: f32,
    pub(super) stretched: bool,
    // Preserve a non-auto CSS height even when layout yields the same box.
    pub(super) declared_height: Option<taffy::Dimension>,
    pub(super) phase: [f32; 2],
    pub(super) insets: [f32; 4],
    pub(super) multi: bool,
    pub(super) resize: ResizeMode,
    pub(super) user_size: resize::UserSize,
    pub(crate) row_offsets: Vec<usize>,
    #[cfg(feature = "accessibility")]
    pub(crate) extra_rows: Vec<u64>,
    pub(super) cells: Vec<(usize, [f32; 3])>,
    pub(super) stops: Vec<(usize, f32, f32)>,
    pub(super) origin: [f32; 2],
    pub(super) painted_line_height: f32,

    state: State,
    revision: u64,
    typing: Option<Typing>,
    undo: Vec<Shared<State>>,
    redo: Vec<Shared<State>>,
    controlled: bool,
    pending: Option<Box<Checkpoint>>,
    composition: Option<PreeditState>,
    pub(super) scroll: f32,
    /// Last typed tail in physical pixels: available width, text width, pan.
    pub(super) revealed_tail: Option<[f32; 3]>,
    pub(super) caret: [i32; 3],
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}'))
        .collect()
}
fn lines(v: &str) -> String {
    if !v
        .chars()
        .any(|c| (c.is_control() && c != '\n') || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return v.to_owned();
    }
    v.replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect()
}
const MASK: &str = "•";

fn masked_len(text: &str) -> usize {
    text.graphemes(true).count() * MASK.len()
}

impl Editor {
    pub(super) fn view(
        &mut self,
        #[cfg(feature = "large-editor")] count: usize,
    ) -> (Shared<String>, Range<usize>) {
        if self.password {
            let text = self.display();
            let end = text.len();
            return (Shared::new(text), 0..end);
        }
        let text = &self.state.text;
        let focus = if self.composing() {
            self.state.range()
        } else {
            self.position()..self.position()
        };
        #[cfg(feature = "large-editor")]
        let range = self.window.as_mut().map_or(0..text.len(), |rows| {
            rows.around(text, focus.clone(), count)
        });
        #[cfg(not(feature = "large-editor"))]
        let range = 0..text.len();
        if let Some(PreeditState { text: v, .. }) = &self.composition {
            let mut result = String::from(&text[range.start..focus.start]);
            result.push_str(v);
            result.push_str(&text[focus.end..range.end]);
            let end = result.len();
            return (Shared::new(result), range.start..range.start + end);
        }
        (text.clone(), range)
    }
    /// Whether display, clipboard and accessibility are protected.
    pub fn is_password(&self) -> bool {
        self.password
    }
    // Shaping and hit testing use mask bytes. Navigation and editing use
    // committed UTF-8 byte offsets, including after a composition is canceled.
    fn committed_offset(&self, offset: usize) -> usize {
        if !self.password {
            return offset;
        }
        let mut index = offset / MASK.len();
        if let Some(PreeditState { text: pre, .. }) = &self.composition {
            let range = self.state.range();
            let start = self.text()[..range.start].graphemes(true).count();
            let end = start + pre.graphemes(true).count();
            if index > start {
                index = start + self.selected().graphemes(true).count() + index.saturating_sub(end);
            }
        }
        self.text()
            .grapheme_indices(true)
            .nth(index)
            .map_or(self.text().len(), |(i, _)| i)
    }
    /// Hint for an empty field, independent of committed text.
    pub fn placeholder(&self) -> Option<&str> {
        self.placeholder.as_ref().map(|(s, _)| s.as_str())
    }
    /// Read-only editors remain focusable and selectable.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }
    /// Whether ranges may be selected. Caret motion remains available.
    pub fn is_selectable(&self) -> bool {
        !self.no_selection
    }
    pub(super) fn font(&self) -> (f32, u16) {
        self.font.unwrap_or((16., 400))
    }
    pub(super) fn padding(&self, scale: f32) -> [f32; 4] {
        if self.layout_padding {
            let [l, t, r, b] = self.insets;
            [
                (l + self.phase[0]) * scale,
                t * scale,
                (r - self.phase[1]) * scale,
                b * scale,
            ]
        } else if self.multi {
            [10. * scale; 4]
        } else {
            [10. * scale, 0., 10. * scale, 0.]
        }
    }
    /// Reveal the trailing insertion caret on the physical pixel grid.
    /// Keep the fractional shaping, scroll extent and selection state intact.
    pub(super) fn typed_tail_scroll(
        &self,
        left: f32,
        available: f32,
        width: f32,
        scale: f32,
    ) -> Option<f32> {
        if self.typing != Some(Typing::Insert)
            || self.web_rows.is_none()
            || !self.layout_padding
            || self.multi
            || self.password
            || self.composing()
            || self.selection_offsets() != [self.text().len(); 2]
            || width <= available
        {
            return None;
        }
        // Layout uses 1/64 of a device pixel. The trailing caret starts at
        // the last full caret width inside the text. Enclose its right edge
        // before taking the nearest integer scroll needed to reveal it.
        let layout = |x: f32| (x * 64.).round() / 64.;
        let start = layout(left);
        let span = layout(available);
        let end = layout(width);
        let caret_right = (end - scale).floor() + (start + scale).ceil();
        let reveal = (caret_right - (start + span)).round();
        let limit = end.round() - span.round();
        Some(reveal.min(limit).max(0.))
    }
    pub(super) fn offset(&self, align: TextAlign, available: f32, width: f32, grid: f32) -> f32 {
        self.line_offset(align, available, width, grid, false)
    }
    pub(super) fn line_offset(
        &self,
        align: TextAlign,
        available: f32,
        width: f32,
        grid: f32,
        rtl_placeholder: bool,
    ) -> f32 {
        // Web fields align the whole line on the layout grid before
        // glyph phases are selected. Keep individual advances and scroll
        // extents unquantized, including when the content overflows.
        if self.web_rows.is_some() && !self.multi {
            let unit = grid / 64.;
            let spare = available / unit - (width / unit).ceil();
            // An overflowing placeholder has no scroll position. Keep its
            // paragraph start visible independently of the empty caret.
            if spare <= 0. {
                return if rtl_placeholder { spare * unit } else { 0. };
            }
            return match align {
                TextAlign::Left => 0.,
                TextAlign::Right => spare * unit,
                TextAlign::Center => (spare * 0.5).floor() * unit,
            };
        }
        let free = (available - width).max(0.);
        match align {
            TextAlign::Left => 0.,
            TextAlign::Right => free,
            TextAlign::Center => free * 0.5,
        }
    }
    /// Create a multiline editor with normalized line endings.
    pub fn multiline(value: &str) -> Self {
        let mut e = Self {
            multi: true,
            resize: ResizeMode::Both,
            ..Default::default()
        };
        e.state.text = Shared::new(lines(value));
        e.state.mov(e.state.text.len(), false);
        e
    }
    /// Whether line breaks are accepted.
    pub fn is_multiline(&self) -> bool {
        self.multi
    }
    /// Active byte offset in committed text.
    pub fn position(&self) -> usize {
        self.state.pos
    }
    pub(super) fn nearest(&self, x: f32, y: f32) -> Option<usize> {
        // Stops are in visual (y,x) order. Keep both rows on a vertical tie.
        let split = self.stops.partition_point(|v| v.2 < y);
        let lo = self.stops.get(split.saturating_sub(1))?.2;
        let hi = self.stops.get(split).map_or(lo, |v| v.2);
        self.stops
            [self.stops.partition_point(|v| v.2 < lo)..self.stops.partition_point(|v| v.2 <= hi)]
            .iter()
            .min_by(|(_, a, b), (_, c, d)| {
                (y - b)
                    .abs()
                    .total_cmp(&(y - d).abs())
                    .then_with(|| (x - a).abs().total_cmp(&(x - c).abs()))
            })
            .map(|t| self.committed_offset(t.0))
    }
    fn navigate(&mut self, cmd: &Edit) -> bool {
        let Some(i) = self.stops.iter().position(|v| v.0 == self.state.pos) else {
            return false;
        };
        let (_, x, y) = self.stops[i];
        let (at, extend) = match *cmd {
            Edit::Up(e) | Edit::Down(e) => {
                let next = self
                    .stops
                    .iter()
                    .filter(|v| {
                        if matches!(cmd, Edit::Up(_)) {
                            v.2 < y
                        } else {
                            v.2 > y
                        }
                    })
                    .min_by(|a, b| (a.2 - y).abs().total_cmp(&(b.2 - y).abs()))
                    .map_or(y, |v| v.2);
                (self.nearest(x, next).unwrap(), e)
            }
            Edit::Left(e) if e || self.selected().is_empty() => {
                (self.stops[i.saturating_sub(1)].0, e)
            }
            Edit::Right(e) if e || self.selected().is_empty() => {
                (self.stops[(i + 1).min(self.stops.len() - 1)].0, e)
            }
            Edit::Home(e) => (self.stops.iter().find(|v| v.2 == y).unwrap().0, e),
            Edit::End(e) => (self.stops.iter().rev().find(|v| v.2 == y).unwrap().0, e),
            _ => return false,
        };
        self.state.mov(at, extend);
        true
    }
    /// Create an editor with an empty history.
    pub fn new(value: &str) -> Self {
        let text = clean(value);
        let pos = text.len();
        Self {
            state: State {
                text: Shared::new(text),
                pos,
                anchor: pos,
            },
            ..Default::default()
        }
    }
    /// Committed value for the application, including plaintext passwords.
    pub fn text(&self) -> &str {
        &self.state.text
    }
    /// Directed anchor and caret offsets in UTF-8 bytes.
    pub fn selection_offsets(&self) -> [usize; 2] {
        [self.state.anchor, self.state.pos]
    }
    /// Selected committed text for the application, including plaintext passwords.
    pub fn selected(&self) -> &str {
        &self.state.text[self.state.range()]
    }
    /// Current selection eligible for copying. Protected and empty selections
    /// never replace clipboard contents.
    pub fn clipboard_text(&self) -> Option<&str> {
        (!self.password && !self.selected().is_empty()).then(|| self.selected())
    }
    /// Whether the input method owns a provisional string.
    pub fn composing(&self) -> bool {
        self.composition.is_some()
    }
    /// Return the half-open preedit range and optional directed IME cursor.
    /// Both pairs are UTF-8 byte offsets from the start of [Self::display_text].
    /// Pointer placement overrides the cursor and may extend outside the span.
    /// Otherwise a missing or invalid cursor stays absent. Protected editors and editors
    /// without a composition return `None`.
    pub fn preedit_offsets(&self) -> Option<([usize; 2], Option<[usize; 2]>)> {
        if self.password {
            return None;
        }
        let PreeditState {
            text,
            cursor,
            pointer,
        } = self.composition.as_ref()?;
        let start = self.state.range().start;
        Some((
            [start, start + text.len()],
            pointer.or_else(|| cursor.map(|(a, b)| [start + a, start + b])),
        ))
    }
    /// Display-safe text including any active composition.
    pub fn display_text(&self) -> String {
        self.display()
    }
    /// Visible text with any composition substituted for the selection.
    pub fn display(&self) -> String {
        if self.password {
            let count = self.text().graphemes(true).count();
            let visible = match &self.composition {
                Some(PreeditState { text: pre, .. }) => {
                    count - self.selected().graphemes(true).count() + pre.graphemes(true).count()
                }
                None => count,
            };
            return MASK.repeat(visible);
        }
        let mut s = self.text().to_owned();
        if let Some(PreeditState { text: v, .. }) = &self.composition {
            s.replace_range(self.state.range(), v)
        }
        s
    }
    pub(super) fn geometry(&self) -> (Option<usize>, Range<usize>, Range<usize>) {
        let range = self.state.range();
        if self.password {
            let start = masked_len(&self.text()[..range.start]);
            if let Some(PreeditState {
                text: pre, cursor, ..
            }) = &self.composition
            {
                let (a, b) = cursor.unwrap_or_default();
                let a = start + masked_len(&pre[..a]);
                let b = start + masked_len(&pre[..b]);
                return (
                    cursor.map(|_| a),
                    a.min(b)..a.max(b),
                    start..start + masked_len(pre),
                );
            }
            let end = start + masked_len(self.selected());
            let pos = if self.state.pos == range.start {
                start
            } else {
                end
            };
            return (Some(pos), start..end, 0..0);
        }
        if let Some(PreeditState {
            text: v,
            cursor: c,
            pointer,
        }) = &self.composition
        {
            if let Some([anchor, caret]) = *pointer {
                return (
                    Some(caret),
                    anchor.min(caret)..anchor.max(caret),
                    range.start..range.start + v.len(),
                );
            }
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
        self.revealed_tail = None;
        if let Some((span, cursor)) = self.preedit_offsets() {
            let anchor = if extend && !self.no_selection {
                cursor.map_or(span[1], |pair| pair[0])
            } else {
                i
            };
            // Both hit-test paths supply display offsets from the shaped text.
            if let Some(pre) = self.composition.as_mut() {
                pre.pointer = Some([anchor, i]);
            }
            return;
        }
        if self.composition.take().is_some() {
            self.stops.clear();
        }
        let text = self.text();
        let i = text.floor_char_boundary(i.min(text.len()));
        let at = if selection::boundary(text, i) {
            i
        } else {
            unicode_segmentation::GraphemeCursor::new(i, text.len(), true)
                .prev_boundary(text, 0)
                .ok()
                .flatten()
                .unwrap_or(0)
        };
        self.typing = None;
        self.state.mov(at, extend && !self.no_selection)
    }
    fn replace(&mut self, range: Range<usize>, v: &str, next: Option<Typing>) {
        if range.is_empty() && v.is_empty() {
            return;
        }
        // Deleting and typing a replacement form one edit. Starting a
        // deletion after insertion preserves the just-typed text for undo.
        let extend = matches!(
            (self.typing, next),
            (Some(_), Some(Typing::Insert))
                | (
                    Some(Typing::Backward),
                    Some(Typing::Backward | Typing::Forward)
                )
                | (Some(Typing::Forward), Some(Typing::Forward))
        );
        if !extend {
            if self.undo.len() == 100 {
                self.undo.remove(0);
            }
            self.undo.push(Shared::new(self.state.clone()));
        }
        self.typing = next;
        self.redo.clear();
        let pos = range.start + v.len();
        #[cfg(feature = "large-editor")]
        if let Some(rows) = &mut self.window {
            rows.patch(self.state.text.len(), range.clone(), v);
        }
        if &self.text()[range.clone()] != v {
            self.revision = self.revision.wrapping_add(1);
        }
        Shared::make_mut(&mut self.state.text).replace_range(range, v);
        let text = self.text();
        let pos = if selection::boundary(text, pos) {
            pos
        } else {
            unicode_segmentation::GraphemeCursor::new(pos, text.len(), true)
                .next_boundary(text, 0)
                .ok()
                .flatten()
                .unwrap_or(text.len())
        };
        self.state.mov(pos, false)
    }
    fn blocks(&self, cmd: &Edit) -> bool {
        use Edit::*;
        (matches!(cmd, ClearSearch)
            && (self.composing() || self.multi || self.password || self.state.text.is_empty()))
            || (self.no_selection && matches!(cmd, All | Cut))
            || self.read_only
                && matches!(
                    cmd,
                    Type(..)
                        | Commit(..)
                        | Paste(..)
                        | Cut
                        | ClearSearch
                        | Preedit(..)
                        | Backspace
                        | Delete
                        | Undo
                        | Redo
                )
    }
    /// Apply one command. Preedit updates do not consume undo entries.
    pub fn apply(&mut self, cmd: Edit) {
        use Edit::*;
        if self.blocks(&cmd) {
            return;
        }
        // Select All changes the range without requesting a new scroll to
        // the end. Keep the last displayed origin of a typed single line.
        if !matches!(cmd, All) {
            self.revealed_tail = None;
        }
        if self.composition.take().is_some() {
            self.stops.clear()
        }
        if !matches!(
            cmd,
            Left(_) | Right(_) | Home(_) | End(_) | Up(_) | Down(_) | All
        ) {
            let checkpoint =
                self.controlled && self.pending.is_none() && !matches!(cmd, Preedit(..) | Cancel);
            self.mutate(checkpoint, |e| e.apply_command(cmd));
            return;
        }
        let before = (self.state.anchor, self.state.pos);
        if self.password || !self.navigate(&cmd) {
            self.apply_command(cmd);
        }
        if self.no_selection {
            self.state.anchor = self.state.pos;
        }
        if before != (self.state.anchor, self.state.pos) {
            self.typing = None;
        }
    }
    fn mutate(&mut self, checkpoint: bool, op: impl FnOnce(&mut Self)) {
        if checkpoint {
            self.pending = Some(Box::new(Checkpoint {
                state: self.state.clone(),
                typing: self.typing,
                undo: self.undo.clone(),
                redo: self.redo.clone(),
            }));
        }
        op(self);
        if self.no_selection {
            self.state.anchor = self.state.pos;
        }
        if checkpoint
            && self
                .pending
                .as_ref()
                .is_some_and(|v| v.state.text == self.state.text)
        {
            self.pending = None;
        }
    }
    fn apply_command(&mut self, cmd: Edit) {
        use Edit::*;
        let typing = matches!(cmd, Type(_));
        if matches!(
            cmd,
            Preedit(..) | Cancel | Commit(_) | Paste(_) | Cut | ClearSearch | Undo | Redo
        ) {
            self.typing = None;
        }
        if !matches!(cmd, Edit::Cancel | Edit::All) {
            self.stops.clear()
        }
        #[cfg(feature = "large-editor")]
        if matches!(cmd, Undo | Redo) && self.window.is_some() {
            self.window = Some(Default::default());
        }
        let s = &mut self.state;
        let r = s.range();
        match cmd {
            Cancel => {}
            Preedit(v, c) if !v.is_empty() && clean(&v) == v => {
                let cursor = c.filter(|(a, b)| v.is_char_boundary(*a) && v.is_char_boundary(*b));
                self.composition = Some(PreeditState {
                    text: v,
                    cursor,
                    pointer: None,
                });
            }
            Preedit(..) => {}
            Type(v) | Commit(v) | Paste(v) => {
                let v = if self.multi { lines(&v) } else { clean(&v) };
                if !v.is_empty() {
                    self.replace(r, &v, typing.then_some(Typing::Insert))
                }
            }
            ClearSearch => {
                let end = s.text.len();
                self.replace(0..end, "", None);
            }
            Cut => {
                if !self.password {
                    self.replace(r, "", None);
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
                self.replace(
                    r,
                    "",
                    Some(if matches!(cmd, Backspace) {
                        Typing::Backward
                    } else {
                        Typing::Forward
                    }),
                )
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
            Up(e) | Down(e) => {
                let row = s.text[..s.pos].rfind('\n').map_or(0, |v| v + 1);
                let col = s.text[row..s.pos].graphemes(true).count();
                let start = if matches!(cmd, Up(_)) {
                    s.text[..row.saturating_sub(1)]
                        .rfind('\n')
                        .map_or(0, |v| v + 1)
                } else {
                    s.text[s.pos..].find('\n').map_or(row, |v| s.pos + v + 1)
                };
                let line = s.text[start..].split('\n').next().unwrap();
                s.mov(
                    start
                        + line
                            .grapheme_indices(true)
                            .nth(col)
                            .map_or(line.len(), |v| v.0),
                    e,
                );
            }
            Home(e) => s.mov(s.text[..s.pos].rfind('\n').map_or(0, |v| v + 1), e),
            End(e) => s.mov(
                s.text[s.pos..]
                    .find('\n')
                    .map_or(s.text.len(), |v| s.pos + v),
                e,
            ),
            All => {
                s.anchor = 0;
                s.pos = s.text.len();
            }
            Undo => {
                if let Some(prev) = self.undo.pop() {
                    if s.text != prev.text {
                        self.revision = self.revision.wrapping_add(1);
                    }
                    self.redo.push(Shared::new(std::mem::replace(
                        s,
                        Shared::unwrap_or_clone(prev),
                    )))
                }
            }
            Redo => {
                if let Some(next) = self.redo.pop() {
                    if s.text != next.text {
                        self.revision = self.revision.wrapping_add(1);
                    }
                    self.undo.push(Shared::new(std::mem::replace(
                        s,
                        Shared::unwrap_or_clone(next),
                    )))
                }
            }
        }
    }
    fn reconcile(&mut self, value: &str) -> bool {
        let pending = self.pending.take();
        if self.text() == value {
            return false;
        }
        let value = if self.multi {
            lines(value)
        } else {
            clean(value)
        };
        if self.text() == value {
            return false;
        }
        self.revealed_tail = None;
        self.stops.clear();
        #[cfg(feature = "large-editor")]
        if self.window.is_some() {
            self.window = Some(Default::default());
        }
        match pending {
            Some(old) if *old.state.text == value => {
                self.state = old.state;
                self.typing = old.typing;
                self.undo = old.undo;
                self.redo = old.redo;
            }
            Some(_) => {
                self.state.anchor = map_position(self.text(), &value, self.state.anchor);
                self.state.pos = map_position(self.text(), &value, self.state.pos);
                self.state.text = Shared::new(value);
            }
            None => {
                self.state.mov(value.len(), false);
                self.state.text = Shared::new(value);
                self.typing = None;
                self.undo.clear();
                self.redo.clear();
                self.composition = None;
            }
        }
        true
    }
}
impl Scene {
    /// Opt a field into reversible local edits. Resolve each batch, including
    /// unchanged acknowledgements, before applying the next authoritative value.
    pub fn set_editor_controlled(&mut self, h: Handle, controlled: bool) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        e.controlled = controlled;
        if !controlled {
            e.pending = None;
        }
        Ok(())
    }
    /// Confirm or correct the outstanding local batch without a new edit event.
    /// Returning the previous value restores selection and both history stacks.
    /// A different value without a pending edit starts a fresh history.
    pub fn reconcile_editor(&mut self, h: Handle, value: &str) -> Result<bool, Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        let changed = e.reconcile(value);
        if changed {
            self.refresh_field(h);
        }
        Ok(changed)
    }
    /// Explicit programmatic value assignment, without edit notifications.
    /// Echoing the visible value preserves the IME session and pending batch.
    /// An actual replacement ends preedit and collapses selection at the end.
    /// Protected editors reject even equality checks. Use reconcile_editor
    /// for model acknowledgements instead of this explicit assignment.
    pub fn set_editor_value(&mut self, h: Handle, value: &str) -> Result<bool, Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .and_then(|n| n.editor.as_mut())
            .filter(|e| !e.is_password())
            .ok_or(Error::Invalid)?;
        let value = if e.multi { lines(value) } else { clean(value) };
        let unchanged = if e.composing() {
            e.display_text() == value
        } else {
            e.text() == value
        };
        if unchanged {
            return Ok(false);
        }
        e.composition = None;
        e.reconcile(&value);
        e.state.mov(value.len(), false);
        e.typing = None;
        e.stops.clear();
        self.refresh_field(h);
        Ok(true)
    }

    /// Mount a wrapping editor with independent history.
    pub fn text_area(&mut self, h: Handle, label: &str, value: &str) -> Result<(), Error> {
        self.mount_editor(h, label, Editor::multiline(value))
    }
    /// Attach a single-line editor to a panel. The editor owns the panel contents.
    pub fn text_field(&mut self, h: Handle, label: &str, value: &str) -> Result<(), Error> {
        self.mount_editor(h, label, Editor::new(value))
    }
    fn mount_editor(&mut self, h: Handle, label: &str, editor: Editor) -> Result<(), Error> {
        self.control(h, label, Role::TextInput)?;
        self.wake_branch(h.1);
        if self
            .editor(h)
            .is_some_and(|e| e.columns.is_some() || e.web_rows.is_some())
        {
            self.invalidate_style(h);
            self.layout.mark_dirty(h.1).unwrap();
        }
        self.nodes.get_mut(&h.1).unwrap().editor = Some(Box::new(editor));
        self.record(Event::SetText(h));
        self.refresh_field(h);
        Ok(())
    }
    /// Protect a single-line field. Apply before the first render. Application
    /// accessors and undo history still hold the original text in memory.
    pub fn set_password(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled
            && (self.spin_value(h).is_some()
                || matches!(
                    self.input.controls.get(&h),
                    Some((_, Role::SearchBox | Role::EditableComboBox))
                ))
        {
            return Err(Error::Invalid);
        }
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if enabled && e.multi {
            return Err(Error::Invalid);
        }
        if e.password != enabled {
            e.password = enabled;
            e.stops.clear();
            e.scroll = 0.;
            if enabled {
                self.set_accessible_value(h, None)?;
            }
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Set a separately colored hint. None removes it without editing the value.
    pub fn set_editor_placeholder(
        &mut self,
        h: Handle,
        text: Option<String>,
        ink: Ink,
    ) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        let hint = text.map(|text| (if e.multi { lines(&text) } else { clean(&text) }, ink));
        if e.placeholder != hint {
            e.placeholder = hint;
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Disable ranges independently of focus and editing. Collapse at the active endpoint.
    pub fn set_editor_selectable(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .and_then(|n| n.editor.as_mut())
            .ok_or(Error::Invalid)?;
        if e.is_selectable() != enabled {
            e.no_selection = !enabled;
            if !enabled {
                if e.state.anchor != e.state.pos {
                    e.composition = None;
                }
                e.state.anchor = e.state.pos;
                if let Some(p) = &mut e.pending {
                    p.state.anchor = p.state.pos;
                }
                e.typing = None;
            }
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Toggle read-only mode, retaining selection and history. Cancel stale preedit.
    pub fn set_editor_read_only(&mut self, h: Handle, read_only: bool) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if e.read_only != read_only {
            if read_only {
                e.apply(Edit::Cancel);
            }
            e.read_only = read_only;
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Opt in to device-pixel CSS line and column measurements.
    /// Rows and columns describe the content box. An auto scrollbar gutter
    /// is reserved only for multiline fields with scrolling enabled.
    pub fn set_editor_metrics(
        &mut self,
        h: Handle,
        columns: Option<u16>,
        rows: u16,
        gutter: bool,
        native_frame: bool,
    ) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if columns == Some(0) || rows == 0 || (!e.multi && (rows != 1 || gutter)) {
            return Err(Error::Invalid);
        }
        if e.columns != columns || e.web_rows != Some((rows, gutter, native_frame)) {
            e.columns = columns;
            e.web_rows = Some((rows, gutter, native_frame));
            self.invalidate_style(h);
            self.layout.mark_dirty(h.1).unwrap();
        }
        Ok(())
    }
    /// Supply the intrinsic column count of a single-line editor. This is a
    /// content measurement, not a definite width. None restores normal sizing.
    pub fn set_input_columns(&mut self, h: Handle, columns: Option<u16>) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if columns == Some(0) || (columns.is_some() && e.multi) {
            return Err(Error::Invalid);
        }
        if e.columns != columns || e.web_rows.is_some() {
            e.web_rows = None;
            e.columns = columns;
            self.invalidate_style(h);
            self.layout.mark_dirty(h.1).unwrap();
        }
        Ok(())
    }
    /// Set the editor font size in logical pixels and weight without resetting history.
    pub fn set_editor_font(&mut self, h: Handle, size: f32, weight: u16) -> Result<(), Error> {
        self.check(h)?;
        if !size.is_finite() || size <= 0. || size > 512. || !(1..=1000).contains(&weight) {
            return Err(Error::Invalid);
        }
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if e.font() != (size, weight) {
            e.font = Some((size, weight));
            e.stops.clear();
            if e.columns.is_some() || e.web_rows.is_some() {
                self.invalidate_style(h);
                self.layout.mark_dirty(h.1).unwrap();
            }
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Request LCD glyphs on opaque, untransformed RGB editor surfaces.
    /// Software rendering can also resolve transparent editors against the
    /// current RGB destination when no intermediate effects are required.
    /// Password masks request this automatically. Unsupported surfaces use grayscale.
    pub fn set_editor_subpixel(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if e.subpixel != enabled {
            e.subpixel = enabled;
            self.refresh_field(h);
        }
        Ok(())
    }

    /// Use resolved layout padding and border instead of the default editor inset.
    pub fn set_editor_layout_padding(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if e.layout_padding != enabled {
            e.layout_padding = enabled;
            self.dirty.invalidate();
            e.stops.clear();
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Set the text and caret color without replacing editor state or history.
    pub fn set_editor_color(&mut self, h: Handle, ink: Ink) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .ok_or(Error::Invalid)?;
        if e.ink != Some(ink) {
            e.ink = Some(ink);
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Opt a multiline field into viewport-only line geometry. The committed
    /// string and selection keep global UTF-8 offsets. Disabling restores full layout.
    #[cfg(feature = "large-editor")]
    pub fn set_editor_window(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .and_then(|n| n.editor.as_mut())
            .filter(|e| e.multi)
            .ok_or(Error::Invalid)?;
        if e.window.is_some() != enabled {
            e.window = enabled.then(Default::default);
            e.stops.clear();
            e.painted = 0..0;
            e.scroll = 0.;
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Read the state of a mounted editor.
    pub fn editor(&self, h: Handle) -> Option<&Editor> {
        self.check(h).ok()?;
        self.nodes[&h.1].editor.as_deref()
    }
    pub(super) fn refresh_field(&mut self, h: Handle) {
        if let Some(n) = self.nodes.get_mut(&h.1) {
            if let Some(e) = n.editor.as_mut() {
                e.cells.clear();
                e.row_offsets.clear();
            }
            n.clear_layer();
            self.invalidate_control(Some(h));
            self.sync_selection(h);
        }
    }
    // A collapsed caret moving within a measured multiline row cannot
    // reflow text or change vertical scrolling. Damage its complete band.
    fn caret_band(&self, h: Handle, at: usize) -> Option<crate::Rect> {
        let n = self.nodes.get(&h.1)?;
        let e = n.editor.as_ref()?;
        if n.transformed
            || n.native
            || !e.multi
            || e.composing()
            || e.is_password()
            || !e.selected().is_empty()
            || e.row_offsets.is_empty()
        {
            return None;
        }
        let y = e.stops.iter().find(|v| v.0 == at)?.2;
        if !e.stops.iter().any(|v| v.0 == e.position() && v.2 == y) {
            return None;
        }
        let [l, t, r, _] = n.local?.edges();
        let top = e.origin[1] + y;
        crate::Rect::new(
            l,
            t + top.floor() as i32,
            r,
            t + (top + e.painted_line_height).ceil() as i32,
        )?
        .intersection(n.draw?.clip)
    }
    /// Set a directed selection at grapheme boundaries. Provisional IME text owns its range.
    pub fn set_editor_selection(
        &mut self,
        h: Handle,
        anchor: usize,
        caret: usize,
    ) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .and_then(|n| n.editor.as_mut())
            .ok_or(Error::Invalid)?;
        if (e.no_selection && anchor != caret)
            || e.composing()
            || ![anchor, caret]
                .into_iter()
                .all(|i| selection::boundary(e.text(), i))
        {
            return Err(Error::Invalid);
        }
        let band = if anchor == caret {
            self.caret_band(h, caret)
        } else {
            None
        };
        let n = self.nodes.get_mut(&h.1).unwrap();
        let e = n.editor.as_mut().unwrap();
        e.typing = None;
        e.revealed_tail = None;
        e.state.anchor = anchor;
        e.state.pos = caret;
        if let Some(band) = band {
            e.cells.clear();
            e.row_offsets.clear();
            n.clear_layer();
            self.damage.invalidate(band);
            self.sync_selection(h);
        } else {
            self.refresh_field(h);
        }
        Ok(())
    }
    /// Apply an editing command to the focused field.
    pub fn edit(&mut self, cmd: Edit) -> bool {
        if matches!(cmd, Edit::ClearSearch)
            && !self.focused().is_some_and(|h| self.can_clear_search(h))
        {
            return false;
        }
        let Some(h) = self.focused() else {
            return false;
        };
        if self.editor(h).is_none() {
            return false;
        }
        self.edit_at(h, cmd, Editor::apply);
        true
    }
    /// Settle a live preedit before an explicit focus transfer, without
    /// requesting focus. Requires [Self::on_composition_focus_transfer].
    /// True means the composition was committed and its callback ran.
    /// Process nested requests, then revalidate the intended target before
    /// applying focus. False does not imply that the target is invalid.
    pub fn finish_composition_before_focus(&mut self, target: Handle) -> bool {
        let Some(owner) = self.focused() else {
            return false;
        };
        if owner == target
            || self.preview.composition_transfer.is_none()
            || !self.editor_composing(owner)
            || self.check(target).is_err()
        {
            return false;
        }
        self.resolve_layout(&mut Stats::default()).is_ok()
            && self.focused() == Some(owner)
            && self.check(target).is_ok()
            && self.eligible(target)
            && self.finish_focus_composition()
    }
    pub(super) fn finish_focus_composition(&mut self) -> bool {
        let Some(h) = self.focused() else {
            return false;
        };
        if self.preview.composition_transfer.is_none() || !self.eligible(h) {
            return false;
        }
        let Some(e) = self.nodes.get_mut(&h.1).and_then(|n| n.editor.as_mut()) else {
            return false;
        };
        if e.password || e.read_only || e.ime_veto != ImeVeto::None {
            return false;
        }
        let Some(pre) = e.composition.as_ref() else {
            return false;
        };
        let prior = e.state.text.clone();
        let text = pre.text.clone();
        let pointer = pre.pointer;
        let before = e.revision;
        e.apply(Edit::Commit(text.clone()));
        if let Some([a, b]) = pointer
            && !e.no_selection
            && selection::boundary(e.text(), a)
            && selection::boundary(e.text(), b)
        {
            e.state.anchor = a;
            e.state.pos = b;
        }
        let changed = e.revision != before;
        if changed && self.tracing() {
            self.record(Event::Edited(h));
        }
        self.refresh_field(h);
        if let Some(mut f) = self.preview.composition_transfer.take() {
            f(self, h, &text, changed, &prior);
            self.preview.composition_transfer = Some(f);
        }
        true
    }
    /// Explicitly cancel an IME replacement, deleting the committed selection
    /// underneath a live preedit as one undoable change. Only use for a known
    /// cancellation, never for focus loss or an empty preedit before commit.
    /// The preview and result hooks receive [Edit::Cancel]. As with [Scene::edit],
    /// returns whether a focused editor received the command.
    pub fn cancel_composition_replacement(&mut self) -> bool {
        let Some(h) = self.focused() else {
            return false;
        };
        let Some(e) = self.editor(h) else {
            return false;
        };
        let delete = e.composing()
            && e.ime_veto == ImeVeto::None
            && !e.password
            && !e.read_only
            && !e.selected().is_empty();
        self.edit_at(h, Edit::Cancel, |e, cmd| {
            e.apply(cmd);
            if delete {
                let checkpoint = e.controlled && e.pending.is_none();
                e.mutate(checkpoint, |e| e.replace(e.state.range(), "", None));
            }
        });
        true
    }
    /// Whether the focused search editor can consume an Escape press.
    pub fn can_clear_search(&self, h: Handle) -> bool {
        self.focused() == Some(h)
            && matches!(self.semantics(h), Some((_, Role::SearchBox)))
            && self.eligible(h)
            && !self.nodes[&h.1].disabled
            && self
                .editor(h)
                .is_some_and(|e| !e.blocks(&Edit::ClearSearch))
    }
    fn composition_veto(&mut self, h: Handle, cmd: &Edit, blocked: bool) -> bool {
        let e = self.nodes.get_mut(&h.1).unwrap().editor.as_mut().unwrap();
        match cmd {
            Edit::Cancel => e.ime_veto = ImeVeto::None,
            Edit::Commit(_) => return std::mem::take(&mut e.ime_veto) != ImeVeto::None,
            Edit::Preedit(text, _) if text.is_empty() => {
                if e.ime_veto != ImeVeto::None {
                    e.ime_veto = ImeVeto::AwaitCommit;
                    return true;
                }
            }
            Edit::Preedit(..) if e.ime_veto == ImeVeto::Suppressed => return true,
            Edit::Preedit(..) if !blocked && !e.composing() => {
                e.ime_veto = ImeVeto::None;
                if let Some(mut hook) = self.preview.composition_start.take() {
                    let veto = hook(self, h);
                    self.preview.composition_start = Some(hook);
                    if veto {
                        self.nodes
                            .get_mut(&h.1)
                            .unwrap()
                            .editor
                            .as_mut()
                            .unwrap()
                            .ime_veto = ImeVeto::Suppressed;
                        return true;
                    }
                }
            }
            _ => {}
        }
        false
    }
    fn edit_at(&mut self, h: Handle, cmd: Edit, apply: impl FnOnce(&mut Editor, Edit)) -> bool {
        let blocked = self.editor(h).unwrap().blocks(&cmd);
        let mut prevented = self.composition_veto(h, &cmd, blocked);
        if !prevented && let Some(mut preview) = self.preview.before.take() {
            prevented = preview(self, h, &cmd) && !matches!(cmd, Edit::Preedit(..) | Edit::Cancel);
            self.preview.before = Some(preview);
        }
        let mut after = self.preview.after.take();
        let snapshot = after.as_ref().map(|_| cmd.clone());
        let outcome = if blocked {
            EditOutcome::ReadOnly
        } else if prevented {
            if matches!(cmd, Edit::Commit(_)) && self.editor(h).unwrap().composing() {
                self.nodes
                    .get_mut(&h.1)
                    .unwrap()
                    .editor
                    .as_mut()
                    .unwrap()
                    .apply(Edit::Cancel);
                self.refresh_field(h);
            }
            EditOutcome::Prevented
        } else {
            let compare = after.is_some() || self.tracing();
            let e = self.nodes.get_mut(&h.1).unwrap().editor.as_mut().unwrap();
            let before = e.revision;
            apply(e, cmd);
            let changed = compare && e.revision != before;
            if changed && self.tracing() {
                self.record(Event::Edited(h));
            }
            self.refresh_field(h);
            if changed {
                EditOutcome::Changed
            } else {
                EditOutcome::Unchanged
            }
        };
        if let (Some(f), Some(cmd)) = (&mut after, snapshot) {
            f(self, h, &cmd, outcome);
        }
        self.preview.after = after;
        !blocked && !prevented
    }
    #[cfg(feature = "accessibility")]
    pub(crate) fn set_accessible_editor_value(&mut self, h: Handle, value: &str) -> bool {
        let Some(e) = self.editor(h) else {
            return false;
        };
        if e.read_only || e.password || e.composing() {
            return false;
        }
        let text = if e.is_multiline() {
            lines(value)
        } else {
            clean(value)
        };
        if e.text() == text {
            return true;
        }
        // Preserve the original selection for veto and undo. No temporary Select All.
        self.edit_at(h, Edit::Commit(text), |e, cmd| {
            let Edit::Commit(text) = cmd else {
                unreachable!()
            };
            e.mutate(e.controlled && e.pending.is_none(), |e| {
                e.replace(0..e.text().len(), &text, None)
            });
        })
    }
    pub(super) fn expand_editor_click(&mut self, h: Handle, paragraph: bool) {
        let Some(e) = self
            .editor(h)
            .filter(|e| e.is_selectable() && !e.composing())
        else {
            return;
        };
        let at = e.position();
        let t = e.text();
        let (a, b) = if e.is_password() {
            (0, t.len())
        } else if paragraph {
            (
                t[..at].rfind('\n').map_or(0, |i| i + 1),
                t[at..].find('\n').map_or(t.len(), |i| at + i + 1),
            )
        } else if let Some((i, word)) = t
            .split_word_bound_indices()
            .find(|(i, w)| i + w.len() > at || i + w.len() == t.len())
        {
            (i, i + word.len())
        } else {
            return;
        };
        let _ = self.set_editor_selection(h, a, b);
    }
    /// Place the caret from a physical point, including transformed fields.
    pub fn place_caret_at(&mut self, x: i32, y: i32, extend: bool) {
        self.place_pointer_caret(x, y, extend, false);
    }
    pub(super) fn take_pending_caret(&mut self, h: Handle) -> Option<usize> {
        let (owner, at, selection) = self.input.pending_caret.take()?;
        let e = self.editor(h)?;
        (owner == h && !e.composing() && e.selection_offsets() == selection).then_some(at)
    }
    // A press on selected text may start a drag. Keep the selection visible
    // until release, or use the original hit as the anchor on first extension.
    fn begin_caret_move(&mut self, h: Handle, extend: bool) {
        if let Some(at) = self.take_pending_caret(h)
            && extend
        {
            self.nodes
                .get_mut(&h.1)
                .unwrap()
                .editor
                .as_mut()
                .unwrap()
                .place(at, false);
        }
    }
    pub(super) fn place_pointer_caret(&mut self, x: i32, y: i32, extend: bool, defer: bool) {
        let Some(h) = self.focused() else { return };
        self.begin_caret_move(h, extend);
        let Some(d) = self.nodes[&h.1].draw else {
            return;
        };
        let p = self.unmap_pixel(h, x, y);
        let [l, t, _, _] = self.nodes[&h.1].local.unwrap().edges();
        let node = self.nodes.get_mut(&h.1).unwrap();
        if let Some(e) = node.editor.as_mut()
            && let Some(at) = e.nearest(
                p.x - l as f32 - e.origin[0],
                p.y - t as f32 - e.origin[1] - e.painted_line_height * 0.5,
            )
        {
            if defer && !e.composing() {
                let range = e.state.range();
                if !range.is_empty() && (range.start..=range.end).contains(&at) {
                    self.input.pending_caret = Some((h, at, e.selection_offsets()));
                    return;
                }
            }
            e.place(at, extend);
            self.refresh_field(h);
            return;
        }
        self.place_caret(
            (p.x - l as f32 + d.bounds.edges()[0] as f32).floor() as i32,
            extend,
        )
    }
    /// Place or extend the selection from a physical client x coordinate.
    pub fn place_caret(&mut self, x: i32, extend: bool) {
        let Some(h) = self.focused() else { return };
        self.begin_caret_move(h, extend);
        let n = self.nodes.get_mut(&h.1).unwrap();
        let (Some(e), Some(d)) = (&mut n.editor, n.draw) else {
            return;
        };
        let [l, _, r, _] = d.bounds.edges();
        let x = x as f32 - l as f32;
        if !e.multi
            && let Some(at) = e.nearest(x - e.origin[0], 0.)
        {
            e.place(at, extend);
            self.refresh_field(h);
            return;
        }
        let [left, _, right, _] = e.padding(self.scale);
        let (size, weight) = e.font();
        let display = (e.is_password() || e.composing()).then(|| e.display());
        let buf = self.fonts.field_runs(
            &n.typography,
            display.as_deref().unwrap_or_else(|| e.text()),
            size * self.scale,
            weight,
            &TextStyle {
                families: n.text_style.families.clone(),
                line_height: n.text_style.line_height.map(|v| v * self.scale),
                ..Default::default()
            },
            None,
            e,
            self.scale,
        );
        let width = buf.layout_runs().next().map_or(0., |r| r.line_w);
        let x = x - left + e.scroll
            - e.offset(
                n.text_style.align,
                (r - l) as f32 - left - right,
                width,
                self.fonts.layout_grid(self.scale),
            );
        let index = buf
            .layout_runs()
            .next()
            .and_then(|line| {
                line.clusters
                    .iter()
                    .flat_map(|c| {
                        let (a, b) = if c.rtl {
                            (c.end, c.start)
                        } else {
                            (c.start, c.end)
                        };
                        [(a, c.x), (b, c.x + c.w)]
                    })
                    .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            })
            .map_or(0, |v| v.0);
        e.place(e.committed_offset(index), extend);
        self.refresh_field(h);
    }
    /// Committed visual line ranges in UTF-8 bytes from the last paint.
    /// Window mode returns only materialized lines, including overscan.
    /// Hard breaks belong to the preceding line. Suppressed during composition.
    pub fn editor_lines(&self, h: Handle) -> Option<Vec<Range<usize>>> {
        let e = self.editor(h)?;
        if e.is_password()
            || e.composing()
            || e.row_offsets.is_empty()
            || self.hidden(h)
            || self.accessibility_hidden(h)
            || !self.in_scope(h)
        {
            return None;
        }
        Some(
            e.row_offsets
                .iter()
                .enumerate()
                .map(|(i, &start)| {
                    start..e.row_offsets.get(i + 1).copied().unwrap_or(e.painted.end)
                })
                .collect(),
        )
    }
    /// Return the visible portion of the candidate anchor in physical client coordinates.
    pub fn ime_anchor(&self) -> Option<Rect> {
        let h = self.focused()?;
        let n = &self.nodes[&h.1];
        let [x, y, height] = self.editor(h)?.caret;
        let [l, t, _, _] = n.local?.edges();
        composition::mapped(n.world, Rect::new(l + x, t + y, l + x + 1, t + y + height)?)?
            .intersection(n.draw?.clip)
    }
    /// Physical IME anchor of the focused editor after rendering.
    pub fn caret_area(&self) -> Option<[i32; 3]> {
        let h = self.focused()?;
        if let Some(r) = self.ime_anchor() {
            let [x, y, _, bottom] = r.edges();
            return Some([x, y, bottom - y]);
        }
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

#[cfg(all(test, windows))]
#[test]
fn overflowing_web_hint_keeps_the_paragraph_start_and_empty_caret() {
    use taffy::prelude::*;
    for scale in [1, 2] {
        for rtl in [false, true] {
            let paint = |width, align| {
                let mut scene =
                    Scene::with_page_grid(width * scale, 32 * scale, scale as f32).unwrap();
                let h = scene
                    .append(
                        scene.root(),
                        Style {
                            size: Size {
                                width: length(width as f32),
                                height: length(32.),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0xffffff), 0.),
                    )
                    .unwrap();
                scene.text_field(h, "Search", "").unwrap();
                scene.set_editor_layout_padding(h, true).unwrap();
                scene
                    .set_editor_metrics(h, Some(20), 1, false, false)
                    .unwrap();
                scene
                    .set_paragraph_direction(
                        h,
                        Some(if rtl {
                            taffy::Direction::Rtl
                        } else {
                            taffy::Direction::Ltr
                        }),
                    )
                    .unwrap();
                scene
                    .set_text_style(
                        h,
                        TextStyle {
                            align,
                            line_height: Some(20.),
                            families: vec!["Segoe UI".into()],
                            ..Default::default()
                        },
                    )
                    .unwrap();
                scene.set_editor_font(h, 14., 400).unwrap();
                scene.render().unwrap();
                let geometry = |s: &Scene| {
                    let e = s.editor(h).unwrap();
                    (e.origin, e.caret, e.line_width, e.scroll)
                };
                let empty = geometry(&scene);
                scene
                    .set_editor_placeholder(h, Some("Search here".into()), Ink::Rgb(0x333333))
                    .unwrap();
                scene.render().unwrap();
                assert_eq!(empty, geometry(&scene));
                scene.pixels().to_vec()
            };
            let full = paint(
                128,
                if rtl {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                },
            );
            let start = if rtl { 80 * scale as usize } else { 0 };
            let expected: Vec<_> = full
                .chunks_exact(128 * scale as usize)
                .flat_map(|row| row[start..start + 48 * scale as usize].iter().copied())
                .collect();
            assert!(expected.iter().any(|p| *p != expected[0]));
            for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
                assert!(
                    paint(48, align) == expected,
                    "scale {scale}, RTL {rtl}, {align:?}"
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
fn web_typing_reveals_the_end_caret_on_the_device_grid() {
    let mut field = Editor::new("");
    field.web_rows = Some((1, false, false));
    field.layout_padding = true;
    field.apply(Edit::Type("w".repeat(39)));
    // Physical origins and inline advances from typed single lines. The
    // fractional caret and right-edge phases both affect the reveal.
    for (scale, left, available, width, pan) in [
        (1., 37., 306., 394.570_3, 88.),
        (1., 37.25, 306., 394.570_3, 89.),
        (1., 37.25, 306.5, 394.570_3, 88.),
        (1.25, 40., 380., 493.212_9, 113.),
        (1.5, 48., 456., 591.855_47, 136.),
        (1.75, 56., 532., 690.498_05, 158.),
        (2., 74., 612., 789.140_6, 177.),
    ] {
        assert_eq!(
            field.typed_tail_scroll(left, available, width, scale),
            Some(pan)
        );
    }
    assert_eq!(field.typed_tail_scroll(0., 400., 394.570_3, 1.), None);
    assert_eq!(field.selection_offsets(), [39, 39]);

    let input = || {
        let mut field = Editor::new("");
        field.web_rows = Some((1, false, false));
        field.layout_padding = true;
        field.apply(Edit::Type("long value".into()));
        field
    };
    let pan = |e: &Editor| e.typed_tail_scroll(0., 50., 100.75, 1.);
    assert_eq!(pan(&input()), Some(50.));
    for command in [
        Edit::All,
        Edit::Left(false),
        Edit::Paste("x".into()),
        Edit::Commit("x".into()),
        Edit::Preedit("x".into(), Some((1, 1))),
    ] {
        let mut field = input();
        field.apply(command);
        assert_eq!(pan(&field), None);
    }
    let mut field = input();
    field.place(field.text().len(), false);
    assert_eq!(pan(&field), None);
    field.apply(Edit::Home(false));
    field.apply(Edit::Type("x".into()));
    assert_eq!(pan(&field), None);
    let mut field = input();
    field.multi = true;
    assert_eq!(pan(&field), None);
    field.multi = false;
    field.password = true;
    assert_eq!(pan(&field), None);
    field.password = false;
    field.web_rows = None;
    assert_eq!(pan(&field), None);
}

#[cfg(test)]
#[test]
fn single_line_alignment_uses_physical_layout_units_only_for_web_metrics() {
    let mut field = Editor::new("");
    let w = 15. + 1. / 256.;
    assert_eq!(field.offset(TextAlign::Right, 24., w, 1.), 24. - w);
    field.web_rows = Some((1, false, false));
    assert_eq!(field.offset(TextAlign::Left, 24., w, 1.), 0.);
    assert_eq!(field.offset(TextAlign::Right, 24., w, 1.), 9. - 1. / 64.);
    assert_eq!(field.offset(TextAlign::Center, 24., w, 1.), 4.5 - 1. / 64.);
    assert_eq!(field.offset(TextAlign::Right, 24., 15., 1.), 9.);
    assert_eq!(field.offset(TextAlign::Right, 12., w, 1.), 0.);
    assert_eq!(field.offset(TextAlign::Right, 24., w, 2.), 9. - 2. / 64.);
    assert_eq!(field.offset(TextAlign::Center, 24., w, 2.), 4.5 - 2. / 64.);
    field.multi = true;
    assert_eq!(field.offset(TextAlign::Center, 24., w, 1.), (24. - w) * 0.5);
}

#[cfg(all(test, windows))]
#[test]
fn rtl_field_preserves_word_origins_across_trailing_punctuation() {
    use taffy::prelude::*;
    let mut scene = Scene::new(512, 80, 2.).unwrap();
    let field = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(256.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    scene.text_field(field, "Number", "Morning").unwrap();
    scene.set_editor_layout_padding(field, true).unwrap();
    scene
        .set_editor_metrics(field, Some(20), 1, false, false)
        .unwrap();
    scene
        .set_paragraph_direction(field, Some(taffy::Direction::Rtl))
        .unwrap();
    scene
        .set_text_style(
            field,
            TextStyle {
                align: TextAlign::Right,
                line_height: Some(20.),
                families: vec!["Segoe UI".into()],
                ..Default::default()
            },
        )
        .unwrap();
    scene.set_editor_font(field, 14., 400).unwrap();
    scene.render().unwrap();
    scene.dispatch(Input::Focus(field));
    let origins = |scene: &Scene| {
        let e = scene.editor(field).unwrap();
        e.cells
            .iter()
            .filter(|(i, _)| *i < 7)
            .map(|(i, [x, _, _])| (*i, e.origin[0] + x))
            .collect::<Vec<_>>()
    };
    scene.render().unwrap();
    let word = origins(&scene);
    assert_eq!(word.len(), 7);
    for mark in ["!", "?", "..."] {
        scene.edit(Edit::Preedit(mark.into(), Some((0, mark.len()))));
        scene.render().unwrap();
        assert_eq!(
            scene.editor(field).unwrap().preedit_offsets(),
            Some(([7, 7 + mark.len()], Some([7, 7 + mark.len()])))
        );
        assert!(scene.accessible_text_boxes(field).is_none());
        assert!(scene.ime_anchor().is_some());
        scene.edit(Edit::Commit(mark.into()));
        scene.render().unwrap();
        assert_eq!(origins(&scene), word);
        scene.edit(Edit::Undo);
        scene.render().unwrap();
        assert_eq!(scene.editor(field).unwrap().text(), "Morning");
        assert_eq!(origins(&scene), word);
    }
}

#[cfg(all(test, windows))]
#[test]
fn selection_and_ime_do_not_use_the_typed_reveal() {
    use taffy::prelude::*;
    for (scale, pan) in [(1., 88.), (2., 177.)] {
        let mut scene = Scene::new(720, 96, scale).unwrap();
        let field = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(306.),
                        height: length(32.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        scene.text_field(field, "Line", "").unwrap();
        scene.set_editor_layout_padding(field, true).unwrap();
        scene
            .set_editor_metrics(field, Some(20), 1, false, false)
            .unwrap();
        scene
            .set_text_style(
                field,
                TextStyle {
                    align: TextAlign::Left,
                    line_height: Some(20.),
                    families: vec!["Segoe UI".into()],
                    ..Default::default()
                },
            )
            .unwrap();
        scene.set_editor_font(field, 14., 400).unwrap();
        scene.render().unwrap();
        scene.dispatch(Input::Focus(field));
        for _ in 0..39 {
            assert!(scene.edit(Edit::Type("w".into())));
            scene.render().unwrap();
        }
        let e = scene.editor(field).unwrap();
        assert_eq!(e.origin[0], -pan);
        assert_eq!(e.selection_offsets(), [39, 39]);
        let width = e.line_width;
        scene.set_editor_selection(field, 39, 39).unwrap();
        scene.render().unwrap();
        let ordinary = |scene: &Scene| {
            let e = scene.editor(field).unwrap();
            assert_eq!(e.origin[0], -e.scroll);
        };
        ordinary(&scene);
        assert_eq!(scene.editor(field).unwrap().line_width, width);
        scene.edit(Edit::Type("w".into()));
        scene.edit(Edit::Preedit("x".into(), Some((1, 1))));
        scene.render().unwrap();
        ordinary(&scene);
        assert!(scene.ime_anchor().is_some());
        scene.edit(Edit::Commit("x".into()));
        scene.render().unwrap();
        ordinary(&scene);
        assert_eq!(scene.editor(field).unwrap().selection_offsets(), [41, 41]);
    }
}
