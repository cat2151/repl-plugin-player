// `timeline-refresh`: changes the panes must show right after them: a note added, the tempo
// changed, an edit undone, a file with a tempo imported and taken back, a track with a clip added and removed, and a saved project opened
// again. The run is Rust
// (`src/gui/dock/timeline_refresh_regression.rs`); it calls these function cells by title.

// %% jobs
// The result of the mutation job `job` once it completed.
globalThis.timelineRefreshJob = ({jobId}) => {
    const job = e2e.waitFor(() => {
        const job = uapmd.mutations.getJob(jobId);
        return job.state !== 'pending' && job.state !== 'running' && job;
    }, 4000);
    e2e.assert(job?.state === 'completed', job?.error || 'Mutation timed out');
    uapmd.mutations.clearJob(jobId);
    return job.result;
};

// %% prepare
// Track 0 holds only one MIDI clip at 120 BPM: two 4/4 measures with C4 on the first beat
// and B3 on the last. An added event shortens a clip to its last event, so B3 keeps both
// measures in the clip.
() => {
    const trackId = e2e.trackId(0);
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.timeline.setTempo(120);
    for (const clip of uapmd.timeline.getClips(trackId)) {
        if (!uapmd.timeline.removeClip(clip.clipId)) throw new Error(`Could not remove ${clip.clipId}`);
    }
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
    e2e.assert(clipId, 'Clip creation failed');
    const samples = Math.round(uapmd.sequencer.getSampleRate() * 4);
    __replCall('timeline.replaceMidiClip', {trackId, clipId, durationSamples:samples, removeClipIds:[],
        events:[{tick:0, words:[0x20903c64]}, {tick:480, words:[0x20803c00]},
            {tick:3360, words:[0x20903b64]}, {tick:3840, words:[0x20803b00]}]});
    globalThis.timelineRefresh = {trackId, clipId};
}

// %% add note
// `pitch` for a beat from `tick`.
({pitch, tick}) => {
    const {clipId} = globalThis.timelineRefresh;
    e2e.assert(uapmd.timeline.addUmpEvent(clipId, tick, [(0x40900000 | pitch << 8) >>> 0, 0x7fff0000])
        && uapmd.timeline.addUmpEvent(clipId, tick + 480, [(0x40800000 | pitch << 8) >>> 0, 0]),
        'Note events rejected');
}

// %% tempo
({bpm}) => uapmd.timeline.setTempo(bpm)

// %% save
({path}) => repl.project.saveArchive(path)

// %% load
({path}) => repl.project.load(path)

// %% undo
// Takes back the last edit. uapmd sends it as the clip removed and added again.
() => {
    e2e.assert(uapmd.sequencer.getHistoryState().canUndo, 'Nothing to undo');
    timelineRefreshJob(uapmd.sequencer.undo());
}

// %% import
// An SMF at 150 after the clip on track 0; taking it back removes clips and adds none.
() => {
    const {trackId} = globalThis.timelineRefresh;
    const path = include('builtin/lib/midi.js').writeMml('t150 c');
    const added = uapmd.timeline.addMidiClip(trackId, uapmd.sequencer.getSampleRate() * 8, path);
    e2e.assert(added.success, added.error);
}

// %% tempos
// The tempo points of the timeline as UAPMD has them.
() => __replCall('timeline.tempoMap', {}).tempos

// %% add track
// A track after track 0 holding one MIDI clip with D4.
() => {
    const {trackId} = timelineRefreshJob(uapmd.sequencer.addTrack());
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
    e2e.assert(clipId && uapmd.timeline.addUmpEvent(clipId, 0, [0x40903e00, 0x7fff0000])
        && uapmd.timeline.addUmpEvent(clipId, 480, [0x40803e00, 0]), 'The added track has no note');
    globalThis.timelineRefresh.addedTrackId = trackId;
}

// %% remove track
// Removes the track `add track` added, with its clip.
() => timelineRefreshJob(uapmd.sequencer.removeTrack(globalThis.timelineRefresh.addedTrackId))
