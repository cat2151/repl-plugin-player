//! `repl.patternSong.*`, called on the script's thread after `script_ui` found the GUI there.
//! `replace` builds a whole set of patterns and Song placements (ADR 0062) here, so a bad
//! request fails in its cell; the GUI takes both requests at its next frame.
use pattern_song::Collection;
use serde_json::Value;
use std::cell::RefCell;

#[derive(Default)]
struct Requested {
    collection: Option<Collection>,
    play: bool,
}
thread_local! { static REQUESTED: RefCell<Requested> = RefCell::default(); }

pub(crate) fn replace(input: &Value) -> Result<Value, String> {
    let collection = pattern_song::request::collection(input)?;
    REQUESTED.with_borrow_mut(|requested| requested.collection = Some(collection));
    Ok(Value::Null)
}

pub(crate) fn play() -> Result<Value, String> {
    REQUESTED.with_borrow_mut(|requested| requested.play = true);
    Ok(Value::Null)
}

/// What a run left unread does not reach the next one.
pub(crate) fn clear() {
    REQUESTED.take();
}

pub(super) fn take_collection() -> Option<Collection> {
    REQUESTED.with_borrow_mut(|requested| requested.collection.take())
}

pub(super) fn take_play() -> bool {
    REQUESTED.with_borrow_mut(|requested| std::mem::take(&mut requested.play))
}
