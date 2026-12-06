// `song`: two patterns made in the Pattern list pane, dropped on two lanes of the Song pane
// and played (Rust: `src/gui/pattern_song/song_regression.rs`, which runs these cells by title).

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

// %% put a clip of the user
{
    // A clip the Song did not write, at measure 5 of track 0, the way a snippet puts one.
    const trackId = e2e.trackId(0), rate = uapmd.sequencer.getSampleRate();
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 8 * rate, 480, 120);
    __replCall('timeline.replaceMidiClip', {trackId, clipId, durationSamples: 2 * rate,
        removeClipIds: [], events: [{tick: 0, words: [0x20903e64]}, {tick: 240, words: [0x20803e00]}]});
    clipId;
}

// %% track 0 clip ids
uapmd.timeline.getClips(e2e.trackId(0)).map(clip => clip.clipId)

// %% C4 to E4
{
    // A pattern made with `+` holds C4 on the first step.
    repl.stepSequencer.select('song-e2e', {trackId: e2e.trackId(0), measure: 1});
    repl.stepSequencer.do('song-e2e', {click: {pitch: 60, step: 0}});
    repl.stepSequencer.do('song-e2e', {click: {pitch: 64, step: 0}});
    repl.stepSequencer.state('song-e2e').error ?? 'none';
}

// %% place G4
{
    repl.stepSequencer.select('song-e2e', {trackId: e2e.trackId(0), measure: 1});
    repl.stepSequencer.do('song-e2e', {click: {pitch: 67, step: 8}});
    repl.stepSequencer.state('song-e2e').error ?? 'none';
}

// %% open steps on track 1
{
    // A step sequencer pane away from track 0, where the Song's `E` is to bring it.
    repl.ui.enableExtension('builtin/step-sequencer');
    repl.ui.openExtension('builtin/step-sequencer', 'song-steps', {trackId: e2e.trackId(1), measure: 1});
    e2e.trackId(1);
}

// %% song-steps track
{
    // The index of the track the pane `song-steps` shows, or -1.
    const shown = repl.stepSequencer.state('song-steps').trackId;
    [0, 1].findIndex(track => e2e.trackId(track) === shown);
}

// %% close steps
{
    repl.ui.closeExtension('builtin/step-sequencer', 'song-steps');
    'closed';
}

// %% trace the plugin input
{
    // The trace starts with the audio stopped; the Song's play starts it again.
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    e2e.instrument();
}

// %% note-ons
{
    // Note Ons at the instrument by pitch.
    const counts = {};
    for (const e of e2e.trace().events)
        if (e.on && e.instance === e2e.instrument()) counts[e.note] = (counts[e.note] ?? 0) + 1;
    counts;
}

// %% user clip at measure 1
{
    // A clip of the user over measure 1 of track 0, put before the next audition.
    const trackId = e2e.trackId(0), rate = uapmd.sequencer.getSampleRate();
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
    __replCall('timeline.replaceMidiClip', {trackId, clipId, durationSamples: 2 * rate,
        removeClipIds: [], events: [{tick: 1920, words: [0]}]});
    clipId;
}

// %% edit beside the user clip
{
    // Logged, not asserted: which clip the step sequencer edits when the user's clip also
    // covers measure 1 of the audition's track.
    const trackId = e2e.trackId(0);
    repl.stepSequencer.select('song-e2e', {trackId, measure: 1});
    repl.stepSequencer.do('song-e2e', {click: {pitch: 64, step: 12}});
    const edited = e2e.clips(0).filter(clip => clip.midi && e2e.notes(clip.midi.events)
        .some(note => note.pitch === 64 && note.start > 0)).map(clip => clip.clipId);
    ({clips: uapmd.timeline.getClips(trackId).map(clip => clip.clipId), edited,
        error: repl.stepSequencer.state('song-e2e').error ?? 'none'});
}

// %% track 1 after +
{
    // Whether the snippet's step sequencer shows track 1, and the Note Ons of C4 at the
    // instrument of track 1.
    const instrument = include('builtin/lib/plugins.js').instrumentOn(1);
    ({steps: repl.stepSequencer.state('steps').trackId === e2e.trackId(1), instrument,
        ons: e2e.trace().events.filter(e => e.on && e.note === 60 && e.instance === instrument).length});
}

// %% hold C4 on track 0
{
    // The snippet's pattern, auditioned, holds C4 through the measure in its step sequencer.
    repl.scope.setTarget(e2e.instrument());
    repl.stepSequencer.do('steps', {resize: {pitch: 60, step: 0, toStep: 15}});
    e2e.heldNotes([60]);
}

// %% track 0 released
{
    // Track 0's instrument holds nothing after the audition moved to track 1, and stays so.
    e2e.heldNotes([]);
    e2e.wait(1000);
    const held = repl.test.notes();
    e2e.assert(held.length === 0, `Track 0 holds ${JSON.stringify(held)} again`);
    held;
}

// %% playhead seconds
uapmd.timeline.getState().playheadSamples / uapmd.sequencer.getSampleRate()

// %% is playing
uapmd.timeline.getState().isPlaying

// %% loop state
{
    const {isPlaying, loopEnabled, loopStartSamples, loopEndSamples, playheadSamples, tempo} =
        uapmd.timeline.getState();
    ({isPlaying, loopEnabled, loopStartSamples, loopEndSamples, playheadSamples, tempo,
        rate: uapmd.sequencer.getSampleRate()});
}

// %% tempo 150
{
    uapmd.timeline.setTempo(150);
    uapmd.timeline.getState().tempo;
}

// %% tempo 120
{
    uapmd.timeline.setTempo(120);
    uapmd.timeline.getState().tempo;
}

// %% note-on seconds
{
    // `[seconds since the trace started, pitch]` of each Note On at the instrument.
    const rate = uapmd.sequencer.getSampleRate();
    e2e.trace().events.filter(e => e.on && e.instance === e2e.instrument())
        .map(e => [e.frame / rate, e.note]);
}

// %% track 0 clip pitches
{
    // `{clipId: [pitch of each note]}` of track 0's MIDI clips.
    Object.fromEntries(e2e.clips(0).filter(clip => clip.midi)
        .map(clip => [clip.clipId, e2e.notes(clip.midi.events).map(note => note.pitch)]));
}
