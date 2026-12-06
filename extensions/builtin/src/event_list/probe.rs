//! Functions only the app's checks call, so the checks of this DLL live in the app.
use super::describe;
use repl_extension_api::clips::Event;

/// The Notes mode row text of `words`.
#[no_mangle]
pub fn repl_event_list_text(words: &[u32]) -> String {
    describe::text(words)
}

/// The Notes mode row text of `events` folded into one row.
#[no_mangle]
pub fn repl_event_list_folded(events: &[Event]) -> String {
    describe::folded(events.iter())
}
