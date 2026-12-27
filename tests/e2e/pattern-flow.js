// `pattern-flow`: the user's way from the built-in `show-pattern-song` through containers made
// with `+ Init Saw` and `+ Drum kit`, edited in the Pattern Sequencer, to the Song played and
// edited (Rust: `src/gui/pattern_song/sequencer_flow_regression.rs`, which runs these cells by
// title).

// %% stop
{
    uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    uapmd.timeline.setTempo(120);
    'stopped';
}

// %% open views
repl.ui.listExtensionPanes().map(pane => pane.view)

// %% track ids
uapmd.sequencer.getTrackInfos().map(t => t.trackId)

// %% instrument of
({track}) => include('builtin/lib/plugins.js').instrumentOn(track)

// %% trace the plugin input
{
    // The trace starts with the audio stopped; the next audition or Song plays again.
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    'tracing';
}

// %% note-ons of
({instance, pitch}) => e2e.trace().events.filter(e => e.on && e.note === pitch && e.instance === instance).length

// %% playing
uapmd.timeline.getState().isPlaying
