//! What the app does for each action the Pattern list and Song panes ask for.
use super::{CONTAINER, STAGE};
use crate::gui::Editor;
use eframe::egui;
use pattern_song::{Edit, first_note};
use repl_extension_api::pattern_song as api;
use serde_json::{Value, json};

impl Editor {
    pub(in crate::gui) fn pattern_song_action(&mut self, ctx: &egui::Context, action: api::Action) {
        let collection = &mut self.pattern_song.state.collection;
        match action {
            api::Action::Create { track_id } => self.create_pattern(&track_id),
            api::Action::Audition(pattern) => self.open_pattern(pattern),
            api::Action::AuditionScene(scene) => self.play_scene(scene),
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
                if self
                    .pattern_song
                    .state
                    .song_result(placed.map(|_| true), Edit::Place)
                {
                    self.rewrite_song();
                }
            }
            api::Action::Remove(placement) => {
                let removed = collection.remove(placement);
                if self
                    .pattern_song
                    .state
                    .song_result(removed.map(|()| true), Edit::Remove)
                {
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
                if self.pattern_song.state.song_result(moved, Edit::Move) {
                    self.rewrite_song();
                }
            }
            api::Action::DeletePattern(pattern) => {
                if collection.delete_pattern(pattern).is_ok() {
                    let audition = self.pattern_song.state.audition.as_ref();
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
                self.pattern_song.state.repeat = Some((a.max(1), b.max(a).max(1)));
                self.play_song(a);
            }
            api::Action::ClearRepeat => {
                self.pattern_song.state.repeat = None;
                self.loop_whole_song();
            }
            api::Action::StopSong => {
                self.stop_playback(super::song::STAGE);
                self.refresh_timeline();
            }
            api::Action::CreateContainer(kind) => {
                let created = self.eval_container("create", json!({"kind": container_kind(kind)}));
                if let Some(track_id) = created {
                    self.create_pattern(&track_id);
                }
            }
            api::Action::RemoveContainer { track_id } => {
                self.eval_container("remove", json!({"trackId": track_id}));
            }
            api::Action::FocusPatternList => {
                (self.pattern_song).focus_pane(ctx, crate::extension::PATTERN_LIST)
            }
            api::Action::FocusSong => (self.pattern_song).focus_pane(ctx, crate::extension::SONG),
        }
    }

    /// Makes a pattern holding C4 on the track `track_id` and auditions it.
    fn create_pattern(&mut self, track_id: &str) {
        let collection = &mut self.pattern_song.state.collection;
        let pattern = collection.create_pattern(track_id);
        let _ = collection.set_events(pattern, first_note());
        self.open_pattern(pattern);
    }

    /// Calls the function `name` of `pattern-container.js` with `args` and returns the track
    /// id it returns, or `None` when it failed.
    fn eval_container(&mut self, name: &str, args: Value) -> Option<String> {
        let result = (self.control.as_mut())
            .ok_or_else(|| crate::i18n::t("m061").to_owned())
            .and_then(|control| {
                let script = CONTAINER.text()?;
                control.eval(&format!("({script}).{name}({args})"), STAGE)
            });
        let returned = match result {
            Ok(output) => Some(match serde_json::from_str(&output) {
                Ok(Value::String(id)) => id,
                _ => output,
            }),
            Err(error) => {
                self.error(STAGE, error);
                None
            }
        };
        self.refresh_timeline();
        returned
    }
}

/// The name `pattern-container.js` knows the kind by.
fn container_kind(kind: api::ContainerKind) -> &'static str {
    match kind {
        api::ContainerKind::InitSaw => "initSaw",
        api::ContainerKind::DrumKit => "drumKit",
    }
}

#[cfg(test)]
mod tests {
    use crate::gui::dock::harness::Harness;
    use eframe::egui;
    use repl_extension_api::pattern_song as api;

    #[test]
    fn a_container_not_made_makes_no_pattern() {
        let mut harness = Harness::with_extensions(&[]);
        let create = api::Action::CreateContainer(api::ContainerKind::InitSaw);
        (harness.editor).pattern_song_action(&egui::Context::default(), create);
        let state = &harness.editor.pattern_song.state;
        assert!(state.collection.patterns.is_empty());
        assert!(state.audition.is_none());
    }
}
