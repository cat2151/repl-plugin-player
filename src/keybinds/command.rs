//! The commands `keybinds.toml` binds, and where each one listens.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    RunCell,
    RunLine,
    PreviousCell,
    NextCell,
    Fold,
    Snippets,
    Settings,
    Help,
    SnippetFilter,
    SnippetUp,
    SnippetDown,
    SnippetPageUp,
    SnippetPageDown,
    SnippetRun,
    SnippetClose,
    FocusEditor,
    PageUp,
    PageDown,
    CloseWindow,
    FoldPane,
    FocusNextPane,
    FocusPreviousPane,
    FindPaneFold,
    StepRowNext,
    StepRowPrev,
    StepStepNext,
    StepStepPrev,
    StepOctaveUp,
    StepOctaveDown,
    StepToggle,
    StepExtend,
    StepShorten,
    StepFilter,
    StepPageNext,
    StepPagePrev,
    StepAPrev,
    StepANext,
    StepBPrev,
    StepBNext,
    StepLoop,
    StepSolo,
    StepStop,
    StepCancel,
    StepUndo,
    StepHelp,
    EventRowNext,
    EventRowPrev,
    EventPageNext,
    EventPagePrev,
    EventFirst,
    EventLast,
    EventMeasureNext,
    EventMeasurePrev,
    EventBeatNext,
    EventBeatPrev,
    EventTrackNext,
    EventTrackPrev,
    EventPlay,
    EventStop,
    EventSelect,
    EventClearSelection,
    EventRepeat,
    EventClearRepeat,
    EventDelete,
    EventCrop,
    EventQuantize,
    EventDuplicate,
    EventInsertBefore,
    EventMode,
    EventPitch,
    EventVelocity,
    EventDuration,
    EventMbt,
    EventRaw,
    EventDelta,
    EventAgain,
    EventUndo,
    SongMeasureNext,
    SongMeasurePrev,
    SongLaneNext,
    SongLanePrev,
    SongPlace,
    SongMoveRight,
    SongMoveLeft,
    SongMoveDown,
    SongMoveUp,
    SongRemove,
    SongComment,
    SongEdit,
    SongCandidates,
    PatternListNext,
    PatternListPrev,
    PatternListToSong,
}

/// Where a command's key is listened for. Two commands may share a key only when
/// they never listen at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// Listened for whatever has focus.
    Everywhere,
    /// While the code editor has focus.
    Editor,
    /// While the Snippets window is open.
    SnippetWindow,
    /// In the main window while the code editor does not have focus.
    OutsideEditor,
    /// While a `repl.ui` window of its own has focus.
    ScriptWindow,
    /// While a step sequencer pane has focus.
    StepSequencer,
    /// While an event list pane has focus.
    EventList,
    /// While the Song pane has focus.
    Song,
    /// While the Pattern list pane has focus.
    PatternList,
}

impl Scope {
    /// The table of `keybinds.toml` that holds the commands of this scope.
    pub(super) fn table(self) -> &'static str {
        match self {
            Self::Everywhere => "global",
            Self::Editor | Self::OutsideEditor => "editor",
            Self::SnippetWindow => "snippets",
            Self::ScriptWindow => "script_window",
            Self::StepSequencer => "step_sequencer",
            Self::EventList => "event_list",
            Self::Song => "song",
            Self::PatternList => "pattern_list",
        }
    }

    pub(super) const TABLES: [&'static str; 8] = [
        "global",
        "editor",
        "snippets",
        "script_window",
        "step_sequencer",
        "event_list",
        "song",
        "pattern_list",
    ];

    pub(super) fn overlaps(self, other: Self) -> bool {
        let outside = |a, b| a == Self::OutsideEditor && b == Self::SnippetWindow;
        // A pane with keys of its own is outside the editor.
        let pane = |a, b| {
            matches!(
                a,
                Self::StepSequencer | Self::EventList | Self::Song | Self::PatternList
            ) && b == Self::OutsideEditor
        };
        self == other
            || self == Self::Everywhere
            || other == Self::Everywhere
            || outside(self, other)
            || outside(other, self)
            || pane(self, other)
            || pane(other, self)
    }
}

impl Command {
    pub(super) const ALL: [Self; 93] = [
        Self::RunCell,
        Self::RunLine,
        Self::PreviousCell,
        Self::NextCell,
        Self::Fold,
        Self::Snippets,
        Self::Settings,
        Self::Help,
        Self::SnippetFilter,
        Self::SnippetUp,
        Self::SnippetDown,
        Self::SnippetPageUp,
        Self::SnippetPageDown,
        Self::SnippetRun,
        Self::SnippetClose,
        Self::FocusEditor,
        Self::PageUp,
        Self::PageDown,
        Self::CloseWindow,
        Self::FoldPane,
        Self::FocusNextPane,
        Self::FocusPreviousPane,
        Self::FindPaneFold,
        Self::StepRowNext,
        Self::StepRowPrev,
        Self::StepStepNext,
        Self::StepStepPrev,
        Self::StepOctaveUp,
        Self::StepOctaveDown,
        Self::StepToggle,
        Self::StepExtend,
        Self::StepShorten,
        Self::StepFilter,
        Self::StepPageNext,
        Self::StepPagePrev,
        Self::StepAPrev,
        Self::StepANext,
        Self::StepBPrev,
        Self::StepBNext,
        Self::StepLoop,
        Self::StepSolo,
        Self::StepStop,
        Self::StepCancel,
        Self::StepUndo,
        Self::StepHelp,
        Self::EventRowNext,
        Self::EventRowPrev,
        Self::EventPageNext,
        Self::EventPagePrev,
        Self::EventFirst,
        Self::EventLast,
        Self::EventMeasureNext,
        Self::EventMeasurePrev,
        Self::EventBeatNext,
        Self::EventBeatPrev,
        Self::EventTrackNext,
        Self::EventTrackPrev,
        Self::EventPlay,
        Self::EventStop,
        Self::EventSelect,
        Self::EventClearSelection,
        Self::EventRepeat,
        Self::EventClearRepeat,
        Self::EventDelete,
        Self::EventCrop,
        Self::EventQuantize,
        Self::EventDuplicate,
        Self::EventInsertBefore,
        Self::EventMode,
        Self::EventPitch,
        Self::EventVelocity,
        Self::EventDuration,
        Self::EventMbt,
        Self::EventRaw,
        Self::EventDelta,
        Self::EventAgain,
        Self::EventUndo,
        Self::SongMeasureNext,
        Self::SongMeasurePrev,
        Self::SongLaneNext,
        Self::SongLanePrev,
        Self::SongPlace,
        Self::SongMoveRight,
        Self::SongMoveLeft,
        Self::SongMoveDown,
        Self::SongMoveUp,
        Self::SongRemove,
        Self::SongComment,
        Self::SongEdit,
        Self::SongCandidates,
        Self::PatternListNext,
        Self::PatternListPrev,
        Self::PatternListToSong,
    ];

    /// The step sequencer's commands, which listen while its pane has focus.
    pub const STEP_SEQUENCER: [Self; 21] = [
        Self::StepRowNext,
        Self::StepRowPrev,
        Self::StepStepNext,
        Self::StepStepPrev,
        Self::StepOctaveUp,
        Self::StepOctaveDown,
        Self::StepToggle,
        Self::StepExtend,
        Self::StepShorten,
        Self::StepFilter,
        Self::StepPageNext,
        Self::StepPagePrev,
        Self::StepAPrev,
        Self::StepANext,
        Self::StepBPrev,
        Self::StepBNext,
        Self::StepLoop,
        Self::StepSolo,
        Self::StepStop,
        Self::StepCancel,
        Self::StepUndo,
    ];

    /// The Song pane's commands, which listen while its pane has focus.
    pub const SONG: [Self; 13] = [
        Self::SongMeasureNext,
        Self::SongMeasurePrev,
        Self::SongLaneNext,
        Self::SongLanePrev,
        Self::SongPlace,
        Self::SongMoveRight,
        Self::SongMoveLeft,
        Self::SongMoveDown,
        Self::SongMoveUp,
        Self::SongRemove,
        Self::SongComment,
        Self::SongEdit,
        Self::SongCandidates,
    ];

    /// The Pattern list pane's commands, which listen while its pane has focus.
    pub const PATTERN_LIST: [Self; 3] = [
        Self::PatternListNext,
        Self::PatternListPrev,
        Self::PatternListToSong,
    ];

    pub(super) fn scope(self) -> Scope {
        match self {
            Self::RunCell
            | Self::RunLine
            | Self::PreviousCell
            | Self::NextCell
            | Self::Fold
            | Self::PageUp
            | Self::PageDown => Scope::Editor,
            Self::Snippets
            | Self::Settings
            | Self::Help
            | Self::FoldPane
            | Self::FocusNextPane
            | Self::FocusPreviousPane
            | Self::FindPaneFold => Scope::Everywhere,
            Self::SnippetFilter
            | Self::SnippetUp
            | Self::SnippetDown
            | Self::SnippetPageUp
            | Self::SnippetPageDown
            | Self::SnippetRun
            | Self::SnippetClose => Scope::SnippetWindow,
            Self::FocusEditor => Scope::OutsideEditor,
            Self::CloseWindow => Scope::ScriptWindow,
            // Taken with `help`, before the pane's own keys.
            Self::StepHelp => Scope::StepSequencer,
            _ if Self::STEP_SEQUENCER.contains(&self) => Scope::StepSequencer,
            _ if Self::SONG.contains(&self) => Scope::Song,
            _ if Self::PATTERN_LIST.contains(&self) => Scope::PatternList,
            _ => Scope::EventList,
        }
    }

    /// The key of this command in its table of `keybinds.toml` ([`Scope::table`]).
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::RunCell => "run_cell",
            Self::RunLine => "run_line",
            Self::PreviousCell => "previous_cell",
            Self::NextCell => "next_cell",
            Self::Fold => "fold",
            Self::Snippets => "snippets",
            Self::Settings => "settings",
            Self::Help => "help",
            Self::SnippetFilter => "snippet_filter",
            Self::SnippetUp => "snippet_up",
            Self::SnippetDown => "snippet_down",
            Self::SnippetPageUp => "snippet_page_up",
            Self::SnippetPageDown => "snippet_page_down",
            Self::SnippetRun => "snippet_run",
            Self::SnippetClose => "snippet_close",
            Self::FocusEditor => "focus_editor",
            Self::PageUp => "page_up",
            Self::PageDown => "page_down",
            Self::CloseWindow => "close_window",
            Self::FoldPane => "fold_pane",
            Self::FocusNextPane => "focus_next_pane",
            Self::FocusPreviousPane => "focus_previous_pane",
            Self::FindPaneFold => "find_pane_fold",
            Self::StepRowNext => "step_sequencer_row_next",
            Self::StepRowPrev => "step_sequencer_row_prev",
            Self::StepStepNext => "step_sequencer_step_next",
            Self::StepStepPrev => "step_sequencer_step_prev",
            Self::StepOctaveUp => "step_sequencer_octave_up",
            Self::StepOctaveDown => "step_sequencer_octave_down",
            Self::StepToggle => "step_sequencer_toggle",
            Self::StepExtend => "step_sequencer_extend",
            Self::StepShorten => "step_sequencer_shorten",
            Self::StepFilter => "step_sequencer_filter",
            Self::StepPageNext => "step_sequencer_page_next",
            Self::StepPagePrev => "step_sequencer_page_prev",
            Self::StepAPrev => "step_sequencer_a_prev",
            Self::StepANext => "step_sequencer_a_next",
            Self::StepBPrev => "step_sequencer_b_prev",
            Self::StepBNext => "step_sequencer_b_next",
            Self::StepLoop => "step_sequencer_loop",
            Self::StepSolo => "step_sequencer_solo",
            Self::StepStop => "step_sequencer_stop",
            Self::StepCancel => "step_sequencer_cancel",
            Self::StepUndo => "step_sequencer_undo",
            Self::StepHelp => "step_sequencer_help",
            Self::EventRowNext => "event_list_row_next",
            Self::EventRowPrev => "event_list_row_prev",
            Self::EventPageNext => "event_list_page_next",
            Self::EventPagePrev => "event_list_page_prev",
            Self::EventFirst => "event_list_first",
            Self::EventLast => "event_list_last",
            Self::EventMeasureNext => "event_list_measure_next",
            Self::EventMeasurePrev => "event_list_measure_prev",
            Self::EventBeatNext => "event_list_beat_next",
            Self::EventBeatPrev => "event_list_beat_prev",
            Self::EventTrackNext => "event_list_track_next",
            Self::EventTrackPrev => "event_list_track_prev",
            Self::EventPlay => "event_list_play",
            Self::EventStop => "event_list_stop",
            Self::EventSelect => "event_list_select",
            Self::EventClearSelection => "event_list_clear_selection",
            Self::EventRepeat => "event_list_repeat",
            Self::EventClearRepeat => "event_list_clear_repeat",
            Self::EventDelete => "event_list_delete",
            Self::EventCrop => "event_list_crop",
            Self::EventQuantize => "event_list_quantize",
            Self::EventDuplicate => "event_list_duplicate",
            Self::EventInsertBefore => "event_list_insert_before",
            Self::EventMode => "event_list_mode",
            Self::EventPitch => "event_list_pitch",
            Self::EventVelocity => "event_list_velocity",
            Self::EventDuration => "event_list_duration",
            Self::EventMbt => "event_list_mbt",
            Self::EventRaw => "event_list_raw",
            Self::EventDelta => "event_list_delta",
            Self::EventAgain => "event_list_again",
            Self::EventUndo => "event_list_undo",
            Self::SongMeasureNext => "song_measure_next",
            Self::SongMeasurePrev => "song_measure_prev",
            Self::SongLaneNext => "song_lane_next",
            Self::SongLanePrev => "song_lane_prev",
            Self::SongPlace => "song_place",
            Self::SongMoveRight => "song_move_right",
            Self::SongMoveLeft => "song_move_left",
            Self::SongMoveDown => "song_move_down",
            Self::SongMoveUp => "song_move_up",
            Self::SongRemove => "song_remove",
            Self::SongComment => "song_comment",
            Self::SongEdit => "song_edit",
            Self::SongCandidates => "song_candidates",
            Self::PatternListNext => "pattern_list_next",
            Self::PatternListPrev => "pattern_list_prev",
            Self::PatternListToSong => "pattern_list_to_song",
        }
    }
}
