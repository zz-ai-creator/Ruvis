//! Inline text shares a single shaping, bidi and line-breaking context.
use super::*;

/// One contiguous span of a text label. Sizes are logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// Text including any explicit line breaks.
    pub text: String,
    /// Logical font size.
    pub size: f32,
    /// Font weight from 1 through 1000.
    pub weight: u16,
    /// Span foreground.
    pub ink: Ink,
    /// Request an italic face.
    pub italic: bool,
    /// Draw the font underline.
    pub underline: bool,
}

impl Scene {
    /// Set inline spans on a text label. Nonempty spans replace the label's
    /// text. An empty list restores uniform styling on the current text.
    pub fn set_text_runs(&mut self, h: Handle, runs: Vec<TextRun>) -> Result<(), Error> {
        self.check(h)?;
        let n = &self.nodes[&h.1];
        if !matches!(n.visual, Visual::Text(..))
            || n.has_editor()
            || runs.iter().any(|r| {
                !r.size.is_finite()
                    || r.size <= 0.
                    || r.size > 512.
                    || !(1..=1000).contains(&r.weight)
            })
        {
            return Err(Error::Invalid);
        }
        if n.runs == runs {
            return Ok(());
        }
        self.update_shaping(h, |s| {
            s.spans.clear();
            s.per_run.clear();
            s.breaks.clear()
        })?;
        self.invalidate_style(h);
        let n = self.nodes.get_mut(&h.1).unwrap();
        if !runs.is_empty()
            && let Visual::Text(text, ..) = &mut n.visual
        {
            *text = runs.iter().map(|r| r.text.as_str()).collect();
        }
        n.runs = runs;
        n.flow = None;
        n.intrinsic = crate::ui::Intrinsic::Empty;
        self.layout.mark_dirty(h.1).unwrap();
        self.record(Event::Visual(h));
        Ok(())
    }
}
