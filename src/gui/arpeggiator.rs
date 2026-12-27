//! The arpeggiator pane: a `repl.ui` window drawn by `snippets/builtin/lib/arpeggiator.js`,
//! so the app holds only its E2E here.
//! The rest of the app calls in only through thin entries (ADR 0067).
pub(crate) mod arpeggiator_realtime_regression;
pub(crate) mod arpeggiator_regression;
pub(crate) mod arpeggiator_visualizer_regression;
