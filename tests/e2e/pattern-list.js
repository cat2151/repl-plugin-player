// `pattern-list`: patterns made with `+` in the Pattern list pane, auditioned by a click and
// edited with the step sequencer (Rust: `src/gui/dock/pattern_list_regression.rs`, which
// runs these cells by title).

// %% clear track 0
{
    // Track 0 without clips, so the step sequencer edits the audition clip.
    const trackId = e2e.trackId(0);
    uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    uapmd.timeline.setTempo(120);
    for (const clip of uapmd.timeline.getClips(trackId))
        e2e.assert(uapmd.timeline.removeClip(clip.clipId), `could not remove ${clip.clipId}`);
    trackId;
}

// %% track 0 clips
{
    // Each clip of track 0 with its notes in ticks.
    e2e.clips(0).map(clip => ({clipId: clip.clipId, positionSamples: clip.positionSamples,
        notes: clip.midi ? e2e.notes(clip.midi.events) : null}));
}

// %% step sequencer pane on measure 3
{
    // Away from where `+` puts the audition clip, so following it shows.
    repl.stepSequencer.select('builtin/step-sequencer', {trackId: e2e.trackId(0), measure: 3});
    repl.stepSequencer.state('builtin/step-sequencer').measure;
}

// %% step sequencer pane
{
    const {trackId, measure, clipId} = repl.stepSequencer.state('builtin/step-sequencer');
    ({track0: trackId === e2e.trackId(0), measure, clipId});
}

// %% place E4
{
    repl.stepSequencer.select('pattern-e2e', {trackId: e2e.trackId(0), measure: 1});
    repl.stepSequencer.do('pattern-e2e', {click: {pitch: 64, step: 4}});
    repl.stepSequencer.state('pattern-e2e').error ?? 'none';
}

// %% place G4
{
    repl.stepSequencer.do('pattern-e2e', {click: {pitch: 67, step: 8}});
    repl.stepSequencer.state('pattern-e2e').error ?? 'none';
}

// %% undo
{
    repl.stepSequencer.do('pattern-e2e', 'undo');
    repl.stepSequencer.state('pattern-e2e').error ?? 'none';
}

// %% undo past the audition
{
    // The undo after the edits of this audition clip; what it reaches is logged, not asserted.
    let error = 'none';
    try {
        repl.stepSequencer.do('pattern-e2e', 'undo');
    } catch (e) {
        error = String(e);
    }
    error;
}

// %% trace the plugin input
{
    // The trace starts with the audio stopped; the next audition plays again.
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    e2e.instrument();
}

// %% C4 note-ons
e2e.trace().events.filter(e => e.on && e.note === 60 && e.instance === e2e.instrument()).length
