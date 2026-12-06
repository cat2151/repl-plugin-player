//! What the app gives the VOICEVOX singer pane: the script cell the caret is in, and a slot
//! for that cell rewritten to name the singer the pane's user clicks.
use std::cell::Cell;

pub struct VoicePane<'a> {
    /// The text of the caret's script cell.
    pub cell: &'a str,
    /// The caret, as a character offset into `cell`.
    pub caret: usize,
    /// The pane sets the cell rewritten; the app puts it in place of the cell and runs it.
    pub edit: &'a Cell<Option<Edit>>,
}

/// The caret's cell rewritten, with the caret moved along with its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub cell: String,
    /// A character offset into `cell`.
    pub caret: usize,
}
