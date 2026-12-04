//! What the app gives the VOICEVOX singer pane: the engine's singers, the names the
//! caret's script cell sings with, and a slot for the style the pane's user clicks.
use std::cell::Cell;
pub use voicevox_voices::Voice;

/// The engine's singers as far as the app has fetched them.
pub enum Voices<'a> {
    Loading,
    Ready(&'a [Voice]),
    /// Why the last fetch failed. The app fetches again while the pane is shown.
    Failed(&'a str),
}

pub struct VoicePane<'a> {
    pub voices: Voices<'a>,
    /// The `character` the caret's cell names, as written.
    pub character: Option<&'a str>,
    /// The `style` the caret's cell names, as written.
    pub style: Option<&'a str>,
    /// The singers the mascot has a look of; the others are shown as the fallback look.
    /// Empty while the mascot's looks are unknown.
    pub with_look: &'a [&'a str],
    /// The pane sets the style id clicked; the app writes that singer's names into the cell.
    pub clicked: &'a Cell<Option<u32>>,
}
