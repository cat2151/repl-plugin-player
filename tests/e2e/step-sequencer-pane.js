// `step-sequencer-pane`: the built-in `try-step-sequencer` opens its pane in the dock and a
// key in the pane places a note (Rust: `src/gui/clip_panes/step_sequencer_regression.rs`, which
// runs these cells by title). The snippet's notes and plugin are not asserted.

// %% trace the plugin input
// The trace starts with the audio stopped; the snippet's loop then plays again.
{
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.scope.setTarget(e2e.instrument());
    repl.test.loopTrace(true);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
    e2e.instrument();
}

// %% state
{
    const state = repl.stepSequencer.state('steps');
    ({trackId: state.trackId, measure: state.measure, steps: state.steps, rows: state.rows.length,
        cellRows: state.cells.length, cursor: state.cursor, rowSet: state.rowSet,
        error: state.error ?? 'none'});
}

// %% track 0
e2e.trackId(0)

// %% C4 note-ons
e2e.trace().events.filter(e => e.on && e.note === 60 && e.instance === e2e.instrument()).length

// %% transport
{
    const state = uapmd.timeline.getState();
    ({playing: state.isPlaying, state});
}

// %% play again
{
    uapmd.audio.setEngineEnabled(true);
    if (!uapmd.timeline.getState().isPlaying) uapmd.sequencer.startPlayback();
    e2e.waitFor(() => uapmd.timeline.getState().isPlaying, 2000);
    uapmd.timeline.getState().isPlaying;
}

// %% startup keys
// The app's own startup, which binds the keys of `[scripts]` (`Ctrl+P` runs play-loop.js).
include('builtin/init.js')
