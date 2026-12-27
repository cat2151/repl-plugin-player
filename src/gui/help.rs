//! The keybind overlay: toggled by the `help` key of `keybinds.toml`, also closed by
//! `Escape`. The Snippets window, the event list, the step sequencer and the Pattern
//! Sequencer have their own pages; the step sequencer's `step_sequencer_help` key also
//! toggles the page of either sequencer.
mod event_list;
mod pattern_sequencer;
mod step_sequencer;

use crate::keybinds::Command;
use eframe::egui::{self, Color32};
use event_list::EVENT_LIST;
use pattern_sequencer::PATTERN_SEQUENCER;
use step_sequencer::STEP_SEQUENCER;

const RUN: Color32 = Color32::from_rgb(110, 200, 120);
const MOVE: Color32 = Color32::from_rgb(110, 170, 240);
const SNIPPETS: Color32 = Color32::from_rgb(230, 170, 90);
const SCREEN: Color32 = Color32::from_rgb(200, 140, 230);

/// A key from `keybinds.toml`, or a pair of them shown as `A / B`.
#[derive(Debug, PartialEq)]
enum Keys {
    Bound(Command),
    Pair(Command, Command),
}

impl Keys {
    fn text(&self) -> String {
        match self {
            Self::Bound(command) => crate::keybinds::text(*command).into(),
            Self::Pair(first, second) => format!(
                "{} / {}",
                crate::keybinds::text(*first),
                crate::keybinds::text(*second)
            ),
        }
    }
}

type Page = &'static [(Color32, Keys, &'static str)];

/// Keys share their group's color; the words beside them come from the locale.
const EDITOR: Page = &[
    (RUN, Keys::Bound(Command::RunCell), "help_run_cell"),
    (RUN, Keys::Bound(Command::RunLine), "help_run_line"),
    (
        MOVE,
        Keys::Bound(Command::PreviousCell),
        "help_previous_cell",
    ),
    (MOVE, Keys::Bound(Command::NextCell), "help_next_cell"),
    (
        MOVE,
        Keys::Pair(Command::PageUp, Command::PageDown),
        "help_page",
    ),
    (MOVE, Keys::Bound(Command::Fold), "help_fold"),
    (MOVE, Keys::Bound(Command::FocusEditor), "help_focus_editor"),
    (SCREEN, Keys::Bound(Command::FoldPane), "pane_fold"),
    (
        MOVE,
        Keys::Pair(Command::FocusNextPane, Command::FocusPreviousPane),
        "pane_focus_cycle",
    ),
    (
        MOVE,
        Keys::Pair(Command::NextTab, Command::PreviousTab),
        "pane_tab_cycle",
    ),
    (SCREEN, Keys::Bound(Command::FindPaneFold), "pane_find_fold"),
    (
        SCREEN,
        Keys::Bound(Command::CloseWindow),
        "help_close_window",
    ),
    (SNIPPETS, Keys::Bound(Command::Snippets), "help_snippets"),
    (SCREEN, Keys::Bound(Command::Settings), "help_settings"),
    (SCREEN, Keys::Bound(Command::Help), "help_help"),
];

/// Shown instead of `EDITOR` while the Snippets window is open.
const SNIPPET_WINDOW: Page = &[
    (
        SNIPPETS,
        Keys::Bound(Command::SnippetFilter),
        "help_snippet_filter",
    ),
    (
        MOVE,
        Keys::Pair(Command::SnippetUp, Command::SnippetDown),
        "help_snippet_select",
    ),
    (
        MOVE,
        Keys::Pair(Command::SnippetPageUp, Command::SnippetPageDown),
        "help_page",
    ),
    (RUN, Keys::Bound(Command::SnippetRun), "help_snippet_run"),
    (
        SCREEN,
        Keys::Bound(Command::SnippetClose),
        "help_snippet_close",
    ),
    (SCREEN, Keys::Bound(Command::Help), "help_help"),
];

/// What has the user's attention when the help key is pressed.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Focus {
    Editor,
    Snippets,
    EventList,
    StepSequencer,
    PatternSequencer,
}

#[derive(Default)]
pub(super) struct Help {
    open: Option<Page>,
}

impl Help {
    /// The page is chosen when the key opens it, from the window that has the user's attention.
    pub fn shortcut(&mut self, ctx: &egui::Context, focus: Focus) {
        use crate::keybinds::{consume, consume_or_shifted};
        let step_page = matches!(focus, Focus::StepSequencer | Focus::PatternSequencer)
            || self.open == Some(STEP_SEQUENCER)
            || self.open == Some(PATTERN_SEQUENCER);
        let pressed = ctx.input_mut(|input| {
            consume(input, Command::Help)
                || (step_page && consume_or_shifted(input, Command::StepHelp))
        });
        if pressed {
            self.open = match (self.open, focus) {
                (Some(_), _) => None,
                (None, Focus::Snippets) => Some(SNIPPET_WINDOW),
                (None, Focus::EventList) => Some(EVENT_LIST),
                (None, Focus::StepSequencer) => Some(STEP_SEQUENCER),
                (None, Focus::PatternSequencer) => Some(PATTERN_SEQUENCER),
                (None, Focus::Editor) => Some(EDITOR),
            };
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let Some(page) = self.open else {
            return;
        };
        let response = egui::Modal::new(egui::Id::unique("help_overlay")).show(ctx, |ui| {
            egui::Grid::new("help_keys")
                .num_columns(2)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for (color, keys, word) in page {
                        ui.label(egui::RichText::new(keys.text()).monospace().color(*color));
                        ui.label(crate::i18n::t(word));
                        ui.end_row();
                    }
                });
        });
        if response.should_close() {
            self.open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, Pos2, Rect};

    fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]
    }

    fn frame(ctx: &egui::Context, help: &mut Help, events: Vec<Event>, focus: Focus) {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1250.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| {
                help.shortcut(ui.ctx(), focus);
                help.show(ui.ctx());
            },
        )
        .drop_without_applying_deltas();
    }

    #[test]
    fn f1_opens_the_page_of_the_open_window_and_escape_closes() {
        let ctx = egui::Context::default();
        let mut help = Help::default();
        let f1 = || press(Key::F1, Modifiers::NONE);
        frame(&ctx, &mut help, f1(), Focus::Editor);
        assert_eq!(help.open, Some(EDITOR));
        frame(&ctx, &mut help, f1(), Focus::Editor);
        assert_eq!(help.open, None);
        frame(&ctx, &mut help, f1(), Focus::EventList);
        assert_eq!(help.open, Some(EVENT_LIST));
        frame(&ctx, &mut help, f1(), Focus::EventList);
        frame(&ctx, &mut help, f1(), Focus::StepSequencer);
        assert_eq!(help.open, Some(STEP_SEQUENCER));
        frame(&ctx, &mut help, f1(), Focus::StepSequencer);
        frame(&ctx, &mut help, f1(), Focus::PatternSequencer);
        assert_eq!(help.open, Some(PATTERN_SEQUENCER));
        frame(&ctx, &mut help, f1(), Focus::PatternSequencer);
        frame(&ctx, &mut help, f1(), Focus::Snippets);
        assert_eq!(help.open, Some(SNIPPET_WINDOW));
        frame(&ctx, &mut help, Vec::new(), Focus::Snippets);
        let escape = press(Key::Escape, Modifiers::NONE);
        frame(&ctx, &mut help, escape, Focus::Snippets);
        assert_eq!(help.open, None);
    }

    /// `?` as egui on Windows sends it: the key with Shift, and the text it types.
    fn question() -> Vec<Event> {
        let mut events = press(Key::Questionmark, Modifiers::SHIFT);
        events.push(Event::Text("?".into()));
        events
    }

    #[test]
    fn question_mark_toggles_the_step_sequencer_page_only() {
        let ctx = egui::Context::default();
        let mut help = Help::default();
        frame(&ctx, &mut help, question(), Focus::Editor);
        assert_eq!(help.open, None);
        frame(&ctx, &mut help, question(), Focus::StepSequencer);
        assert_eq!(help.open, Some(STEP_SEQUENCER));
        // The page closes with `?` even when the modal has taken the pane's focus.
        frame(&ctx, &mut help, question(), Focus::Editor);
        assert_eq!(help.open, None);
        frame(&ctx, &mut help, question(), Focus::PatternSequencer);
        assert_eq!(help.open, Some(PATTERN_SEQUENCER));
        frame(&ctx, &mut help, question(), Focus::Editor);
        assert_eq!(help.open, None);
    }

    #[test]
    fn question_mark_is_taken_with_the_text_it_types() {
        let ctx = egui::Context::default();
        let mut help = Help::default();
        let mut left = Vec::new();
        ctx.run_ui(
            egui::RawInput {
                events: question(),
                ..Default::default()
            },
            |ui| {
                help.shortcut(ui.ctx(), Focus::StepSequencer);
                left = ui.input(|input| input.events.clone());
            },
        )
        .drop_without_applying_deltas();
        assert_eq!(left, []);
    }

    #[test]
    fn every_word_is_in_the_catalog() {
        let pages = EDITOR.iter().chain(SNIPPET_WINDOW).chain(EVENT_LIST);
        for (_, _, word) in pages.chain(STEP_SEQUENCER).chain(PATTERN_SEQUENCER) {
            crate::i18n::text(word).unwrap();
        }
    }
}
