//! `repl.patternSong.*`, called on the script's thread after `script_ui` found the GUI there.
//! `replace` and `restore` build a whole set of patterns and Song placements (ADR 0062) here,
//! so a bad request fails in its cell; the GUI takes the requests at its next frame.
use pattern_song::Collection;
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(Default)]
struct Requested {
    collection: Option<Collection>,
    /// The patterns restored from a loaded project, and its clips they replace.
    restored: Option<(Collection, Vec<String>)>,
    play: bool,
}
thread_local! { static REQUESTED: RefCell<Requested> = RefCell::default(); }

pub(crate) fn replace(input: &Value) -> Result<Value, String> {
    let collection = pattern_song::request::collection(input)?;
    REQUESTED.with_borrow_mut(|requested| requested.collection = Some(collection));
    Ok(Value::Null)
}

/// `input.source` is `repl.project.catSmfEditorSource()`; `input.clipIds` are the project's
/// MIDI clips. A stale source, or one whose patterns cannot be read, leaves no pattern.
pub(crate) fn restore(input: &Value) -> Result<Value, String> {
    let source = &input["source"];
    let restored = match source["status"].as_str() {
        Some("current") => match source["song_error"].as_str() {
            None => Ok(pattern_song::request::collection(&source["song"])?),
            Some(error) => Err(error.to_owned()),
        },
        Some("stale") => Err(crate::i18n::t("pattern_song_source_stale").to_owned()),
        _ => return Ok(Value::Null),
    };
    let (collection, clips) = match &restored {
        Ok(collection) => {
            let clips = serde_json::from_value(input["clipIds"].clone())
                .map_err(|e| format!("patternSong.restore: clipIds: {e}"))?;
            (collection.clone(), clips)
        }
        Err(_) => (
            pattern_song::request::collection(&json!({"patterns": []}))?,
            Vec::new(),
        ),
    };
    REQUESTED.with_borrow_mut(|requested| requested.restored = Some((collection, clips)));
    restored.map(|_| Value::Null)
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

pub(super) fn take_restored() -> Option<(Collection, Vec<String>)> {
    REQUESTED.with_borrow_mut(|requested| requested.restored.take())
}

pub(super) fn take_play() -> bool {
    REQUESTED.with_borrow_mut(|requested| std::mem::take(&mut requested.play))
}
