//! The page shown while an event list pane has focus.
use super::{Keys, Page, MOVE, RUN, SCREEN, SNIPPETS as EDIT};
use crate::keybinds::Command::*;

pub(super) const EVENT_LIST: Page = &[
    (SCREEN, Keys::Bound(EventMode), "help_event_mode"),
    (
        MOVE,
        Keys::Pair(EventRowPrev, EventRowNext),
        "help_event_row",
    ),
    (MOVE, Keys::Pair(EventPagePrev, EventPageNext), "help_page"),
    (MOVE, Keys::Pair(EventFirst, EventLast), "help_event_ends"),
    (
        MOVE,
        Keys::Pair(EventMeasurePrev, EventMeasureNext),
        "help_event_measure",
    ),
    (
        MOVE,
        Keys::Pair(EventBeatPrev, EventBeatNext),
        "help_event_beat",
    ),
    (
        MOVE,
        Keys::Pair(EventTrackPrev, EventTrackNext),
        "help_event_track",
    ),
    (RUN, Keys::Pair(EventPlay, EventStop), "help_event_play"),
    (
        RUN,
        Keys::Pair(EventRepeat, EventClearRepeat),
        "help_event_repeat",
    ),
    (
        MOVE,
        Keys::Pair(EventSelect, EventClearSelection),
        "help_event_select",
    ),
    (EDIT, Keys::Bound(EventDelete), "help_event_delete"),
    (EDIT, Keys::Bound(EventCrop), "help_event_crop"),
    (EDIT, Keys::Bound(EventQuantize), "help_event_quantize"),
    (EDIT, Keys::Bound(EventDuplicate), "help_event_duplicate"),
    (EDIT, Keys::Bound(EventInsertBefore), "help_event_insert"),
    (EDIT, Keys::Bound(EventPitch), "help_event_pitch"),
    (EDIT, Keys::Bound(EventVelocity), "help_event_velocity"),
    (EDIT, Keys::Bound(EventDuration), "help_event_duration"),
    (EDIT, Keys::Bound(EventMbt), "help_event_mbt"),
    (EDIT, Keys::Bound(EventRaw), "help_event_raw"),
    (EDIT, Keys::Bound(EventDelta), "help_event_delta"),
    (EDIT, Keys::Bound(EventAgain), "help_event_again"),
    (EDIT, Keys::Bound(EventUndo), "help_event_undo"),
    (SCREEN, Keys::Bound(Help), "help_help"),
];
