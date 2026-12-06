//! Step sequencer panes by instance name: what each shows of its track's MIDI clip and what
//! an action changes. `repl.stepSequencer` reads the track for every call and does the
//! effects an action returns, so the clip is written through UAPMD's history (ADR 0051).
//! Keys, the mouse and the JS API all reach [`action::apply`].
mod action;
mod context;
mod cut;
pub(crate) mod e2e;
mod pane;
mod reply;
pub mod view;

use serde_json::{json, Value};
use std::{cell::RefCell, collections::HashMap};

thread_local! {
    static PANES: RefCell<HashMap<String, pane::Pane>> = RefCell::new(HashMap::new());
}

pub fn dispatch(api: &str, input: &Value) -> Result<Value, String> {
    let instance = input["instance"]
        .as_str()
        .ok_or("stepSequencer: instance must be a string")?
        .to_owned();
    PANES.with_borrow_mut(|panes| {
        let pane = panes.entry(instance).or_default();
        if api == "stepSequencer.trackId" {
            return Ok(json!(pane.track_id));
        }
        let context = context::Context::read(&input["context"])?;
        pane.track_id = Some(context.track_id.clone());
        match api {
            "stepSequencer.select" => action::select(pane, &context, &input["target"]),
            "stepSequencer.do" => Ok(action::apply(
                pane,
                &context,
                action::Action::parse(&input["action"])?,
            )),
            "stepSequencer.state" => Ok(reply::state(pane, &context)),
            other => Err(format!("Unknown API: {other}")),
        }
    })
}

#[cfg(test)]
mod tests;
