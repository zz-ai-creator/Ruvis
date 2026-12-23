use std::string::String;
/// Text editing commands. Movement is by extended grapheme cluster.
#[derive(Clone, Debug)]
pub enum Edit {
    /// Insert ordinary keyboard text, grouping consecutive edits for undo.
    Type(String),
    /// Insert text or commit the current composition as one independent step.
    Commit(String),
    /// Insert clipboard text as an independent undo step.
    Paste(String),
    /// Remove the selection after a successful clipboard copy.
    Cut,
    /// Clear the entire search field as a single undoable command.
    ClearSearch,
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
    /// Move up a visual row.
    Up(bool),
    /// Move down a visual row.
    Down(bool),
    /// Undo one committed edit.
    Undo,
    /// Restore an undone edit.
    Redo,
}
