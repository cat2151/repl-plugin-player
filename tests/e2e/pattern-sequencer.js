// `pattern-sequencer`: a pattern made with `+` and edited in the Pattern Sequencer pane while
// it loops (Rust: `src/gui/pattern_song/sequencer_regression.rs`, which runs these cells by
// title).

// %% clear track 0
{
    const trackId = e2e.trackId(0);
    uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    uapmd.timeline.setTempo(120);
    for (const clip of uapmd.timeline.getClips(trackId))
        e2e.assert(uapmd.timeline.removeClip(clip.clipId), `could not remove ${clip.clipId}`);
    trackId;
}

// %% a clip at the head of track 0
{
    // A4 on the first step of a one-measure clip, where the audition clip goes too.
    const trackId = e2e.trackId(0);
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
    e2e.assert(clipId, 'could not put a clip on track 0');
    const pitch = 69 << 8;
    e2e.assert(uapmd.timeline.addUmpEvent(clipId, 0, [0x40900000 | pitch, 0xc8000000]), 'no Note On');
    e2e.assert(uapmd.timeline.addUmpEvent(clipId, 120, [0x40800000 | pitch, 0]), 'no Note Off');
    clipId;
}

// %% notes of
({clipId}) => e2e.notes(uapmd.timeline.getClipUmpEvents(clipId).events)

// %% trace the plugin input
{
    // The trace starts with the audio stopped; the next edit auditions the pattern again.
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    e2e.instrument();
}

// %% note-ons of
({pitch}) => e2e.trace().events.filter(e => e.on && e.note === pitch && e.instance === e2e.instrument()).length

// %% held
({pitch}) => {
    // The instrument's Note Ons of `pitch` without a Note Off after them.
    const events = e2e.trace().events.filter(e => e.note === pitch && e.instance === e2e.instrument());
    return events.reduce((held, e) => Math.max(0, held + (e.on ? 1 : -1)), 0);
}

// %% playing
uapmd.timeline.getState().isPlaying
