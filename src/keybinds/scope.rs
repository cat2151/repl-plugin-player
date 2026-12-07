//! Where keybinding commands listen and which scopes can share keys.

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
