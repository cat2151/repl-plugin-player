//! The page shown while a Pattern Sequencer pane has focus: the step sequencer's keys that
//! act in it.
use super::{Keys, MOVE, Page, RUN, SCREEN, SNIPPETS as EDIT};
use crate::keybinds::Command::*;

pub(super) const PATTERN_SEQUENCER: Page = &[
    (MOVE, Keys::Pair(StepRowPrev, StepRowNext), "help_step_row"),
    (
        MOVE,
        Keys::Pair(StepStepPrev, StepStepNext),
        "help_step_step",
    ),
    (
        MOVE,
        Keys::Pair(StepOctaveDown, StepOctaveUp),
        "help_step_octave",
    ),
    (EDIT, Keys::Bound(StepToggle), "help_step_toggle"),
    (
        EDIT,
        Keys::Pair(StepShorten, StepExtend),
        "help_step_length",
    ),
    (EDIT, Keys::Bound(StepUndo), "help_event_undo"),
    (SCREEN, Keys::Bound(StepFilter), "help_step_rows"),
    (RUN, Keys::Pair(StepPlay, StepStop), "help_event_play"),
    (RUN, Keys::Bound(StepCancel), "help_step_cancel"),
    (SCREEN, Keys::Pair(Help, StepHelp), "help_help"),
];
