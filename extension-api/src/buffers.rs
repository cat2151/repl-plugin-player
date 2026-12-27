//! What the app gives a pane of `repl.buffers`: every buffer's bytes as the script put
//! them, which the pane reads itself, and slots for what a click asks the script for.
use std::{cell::Cell, sync::Arc};

pub struct BuffersPane<'a> {
    /// Changes whenever a buffer is put or removed, so the pane reads them again only then.
    pub generation: u64,
    /// Every buffer, by name in name order.
    pub buffers: &'a [(String, Arc<Vec<u8>>)],
    /// The WAV buffer being previewed now.
    pub previewing: Option<&'a str>,
    /// While the script makes the buffers again (`repl.buffers.setMaking`), the names of the
    /// buffers it has not put again since it began; `None` while it does not.
    pub making: Option<&'a [String]>,
    /// The pane sets the name of the WAV buffer to preview; the app plays it to the master.
    pub preview: &'a Cell<Option<String>>,
    /// The pane sets what to ask for (such as `kit` to browse for); the app hands it to the script's
    /// `repl.buffers.onBrowse` handler.
    pub browse: &'a Cell<Option<String>>,
}
