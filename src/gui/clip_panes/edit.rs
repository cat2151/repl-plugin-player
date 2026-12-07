//! Changes a pane asks for to its track's events, made in the project as one undoable step,
//! and the undo of the project's last step.
use super::super::Editor;
use crate::resources::Source;
use repl_extension_api::clips::Change;
use serde_json::{json, Value};
use timeline_view::projection::View;

static EDIT: Source = Source::new(
    "src/event-list-edit.js",
    include_str!("../../event-list-edit.js"),
);

impl Editor {
    /// Makes `changes` to the events of the track `track_id`, as rows of `view`, then reads
    /// the timeline again. Changes naming a row without a stored event are dropped.
    pub(super) fn edit(&mut self, view: &View, track_id: &str, changes: Vec<Change>) {
        let Some(args) = event_list::plan(view, track_id, &changes) else {
            return;
        };
        self.run_edit(args);
    }

    /// Undoes the project's last step, if any, then reads the timeline again.
    pub(super) fn undo(&mut self) {
        self.run_edit(json!({"undo": true}));
    }

    fn run_edit(&mut self, args: Value) {
        let result = match (self.control.as_mut(), EDIT.text()) {
            (None, _) => Err(crate::i18n::t("m061").to_owned()),
            (_, Err(error)) => Err(error),
            (Some(control), Ok(script)) => {
                control.eval(&format!("({script})({args})"), "Event List edit")
            }
        };
        if let Err(error) = result {
            self.error(crate::i18n::t("pane_event_list"), error);
        }
        self.refresh_timeline();
    }
}
