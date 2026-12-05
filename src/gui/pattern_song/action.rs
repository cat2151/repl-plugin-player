//! What the app does for each action the Pattern list and Song panes ask for.
use super::{first_note, CONTAINER, STAGE};
use crate::gui::Editor;
use eframe::egui;
use pattern_song::Error;
use repl_extension_api::pattern_song as api;
use serde_json::{json, Value};

impl Editor {
    pub(super) fn pattern_song_action(&mut self, ctx: &egui::Context, action: api::Action) {
        let collection = &mut self.pattern_song.collection;
        match action {
            api::Action::Create { track_id } => {
                let pattern = collection.create_pattern(&track_id);
                let _ = collection.set_events(pattern, first_note());
                self.open_pattern(pattern);
            }
            api::Action::Audition(pattern) => self.open_pattern(pattern),
            api::Action::AddLane => {
                collection.add_lane();
            }
            api::Action::Place {
                pattern,
                lane,
                measure,
            } => {
                // An overlapping drop places nothing.
                let placed = collection.place(lane, measure, pattern);
                if self.song_result(placed.map(|_| true), Edit::Place) {
                    self.rewrite_song();
                }
            }
            api::Action::Remove(placement) => {
                let removed = collection.remove(placement);
                if self.song_result(removed.map(|()| true), Edit::Remove) {
                    self.rewrite_song();
                }
            }
            api::Action::ToggleComment(placement) => {
                if collection.toggle_comment(placement).is_ok() {
                    self.rewrite_song();
                }
            }
            api::Action::Move {
                placement,
                lane,
                measure,
            } => {
                // A move onto another placement, or where it is, moves nothing.
                let moved = collection.move_placement(placement, lane, measure);
                if self.song_result(moved, Edit::Move) {
                    self.rewrite_song();
                }
            }
            api::Action::DeletePattern(pattern) => {
                if collection.delete_pattern(pattern).is_ok() {
                    let audition = self.pattern_song.audition.as_ref();
                    if audition.is_some_and(|a| a.pattern == pattern) {
                        self.end_audition();
                    }
                    self.rewrite_song();
                }
            }
            api::Action::PlaySong { measure, show } => {
                self.play_song(measure);
                if let Some(pattern) = show {
                    self.show_in_event_lists(pattern, measure);
                }
            }
            api::Action::SetRepeat { a, b } => {
                self.pattern_song.repeat = Some((a.max(1), b.max(a).max(1)));
                self.play_song(a);
            }
            api::Action::ClearRepeat => {
                self.pattern_song.repeat = None;
                self.loop_whole_song();
            }
            api::Action::StopSong => {
                self.stop_playback(super::song::STAGE);
                self.refresh_timeline();
            }
            api::Action::CreateContainer(kind) => {
                self.eval_container("create", json!({"kind": container_kind(kind)}))
            }
            api::Action::RemoveContainer { track_id } => {
                self.eval_container("remove", json!({"trackId": track_id}))
            }
            api::Action::FocusPatternList => {
                (self.pattern_song).focus_pane(ctx, crate::extension::PATTERN_LIST)
            }
            api::Action::FocusSong => (self.pattern_song).focus_pane(ctx, crate::extension::SONG),
        }
    }

    /// Keeps why a Song edit failed for the Song pane to show, or forgets it when one
    /// succeeds. Whether the edit changed the Song.
    fn song_result(&mut self, result: Result<bool, Error>, edit: Edit) -> bool {
        self.pattern_song.error = result.as_ref().err().map(|&error| error_key(edit, error));
        result == Ok(true)
    }

    /// Calls the function `name` of `pattern-container.js` with `args`.
    fn eval_container(&mut self, name: &str, args: Value) {
        let result = (self.control.as_mut())
            .ok_or_else(|| crate::i18n::t("m061").to_owned())
            .and_then(|control| {
                let script = CONTAINER.text()?;
                control.eval(&format!("({script}).{name}({args})"), STAGE)
            });
        if let Err(error) = result {
            self.error(STAGE, error);
        }
        self.refresh_timeline();
    }
}

/// A Song edit whose failure the Song pane shows.
#[derive(Clone, Copy)]
enum Edit {
    Place,
    Move,
    Remove,
}

/// The locale key of why `edit` failed, worded as cat-smf-editor words it.
fn error_key(edit: Edit, error: Error) -> &'static str {
    match (edit, error) {
        (Edit::Move, Error::Overlap) => "song_error_destination_used",
        (_, Error::Overlap) => "song_error_overlap",
        (_, Error::UnknownPattern) => "song_error_missing_pattern",
        (_, Error::UnknownPlacement) => "song_error_missing_placement",
        (Edit::Move, Error::UnknownLane) => "song_error_destination_lane",
        (_, Error::UnknownLane | Error::InvalidMeasure) => "song_error_lane_or_measure",
    }
}

/// The name `pattern-container.js` knows the kind by.
fn container_kind(kind: api::ContainerKind) -> &'static str {
    match kind {
        api::ContainerKind::InitSaw => "initSaw",
        api::ContainerKind::DrumKit => "drumKit",
    }
}
