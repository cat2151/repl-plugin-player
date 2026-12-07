//! The page shown while a step sequencer pane has focus.
use super::{Keys, Page, MOVE, RUN, SCREEN, SNIPPETS as EDIT};
use crate::keybinds::Command::*;

pub(super) const STEP_SEQUENCER: Page = &[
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
    (
        MOVE,
        Keys::Pair(StepPagePrev, StepPageNext),
        "help_event_measure",
    ),
    (EDIT, Keys::Bound(StepToggle), "help_step_toggle"),
    (
        EDIT,
        Keys::Pair(StepShorten, StepExtend),
        "help_step_length",
    ),
    (EDIT, Keys::Bound(StepUndo), "help_event_undo"),
    (SCREEN, Keys::Bound(StepFilter), "help_step_rows"),
    (RUN, Keys::Pair(StepAPrev, StepANext), "help_step_a"),
    (RUN, Keys::Pair(StepBPrev, StepBNext), "help_step_b"),
    (RUN, Keys::Bound(StepLoop), "help_step_loop"),
    (RUN, Keys::Bound(StepSolo), "help_step_solo"),
    (RUN, Keys::Pair(StepPlay, StepStop), "help_event_play"),
    (RUN, Keys::Bound(StepCancel), "help_step_cancel"),
    (SCREEN, Keys::Pair(Help, StepHelp), "help_help"),
];
