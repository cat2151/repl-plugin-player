// `track-overview`: a song made as `try-track-overview` makes one, three tracks of eight
// measures looping at 120 BPM, in a `builtin/track-overview` pane. The Rust case
// (`src/gui/track_overview/track_overview_regression.rs`) clicks the pane and reads what
// track 0's instrument receives.
//
// Each measure of the melody on track 0 is a head note and three F4s; the heads differ, so the
// first note heard tells the measure playback started at.

// %% prepare song
{
    const melodyTrack = 0;
    const padTrack = 1;
    const bassTrack = 2;
    globalThis.trackOverviewMelody = 'l4 cfff dfff efff gfff afff bfff <c>fff <d>fff';
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    include('builtin/lib/tracks.js').ensure(bassTrack);
    const {prepareLoopPart, publishLoopParts} = include('builtin/lib/loop.js');
    publishLoopParts({
        melody: prepareLoopPart(melodyTrack, globalThis.trackOverviewMelody),
        pad: prepareLoopPart(padTrack, 'l1 eabe eabe'),
        bass: prepareLoopPart(bassTrack, '>l1 cfgc cfgc')
    }, 120, true);
    uapmd.sequencer.jumpPlayback(0);
    repl.ui.openExtension('builtin/track-overview', 'overview');
}

// The cell below gives the pitch each measure of the melody starts with.
// %% measure heads
e2e.phrase(globalThis.trackOverviewMelody).pitches.filter((_, i) => i % 4 === 0)

// %% start trace
// The stopped transport, with the trace of track 0's instrument's input from here.
{
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    repl.scope.setTarget(e2e.instrument());
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    uapmd.audio.setEngineEnabled(true);
}

// The cell below gives the Note Ons track 0's instrument received since `start trace`, in
// order.
// %% melody notes
e2e.trace().events.filter(e => e.on && e.instance === e2e.instrument()).map(e => e.note)

// %% transport
({state:uapmd.timeline.getState(), rate:uapmd.sequencer.getSampleRate()})

// %% stop playing
uapmd.sequencer.stopPlayback();

// The cells below change the song while the pane stays open (`changes.rs`).

// %% song of patterns
// Tracks 0 to 2 without clips, and a Song of two one-measure patterns: C4 on track 0 at
// measure 1 and E4 on track 1 at measure 2. `play song` writes it to the timeline.
() => {
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    uapmd.timeline.setTempo(120);
    for (const track of [0, 1, 2]) {
        for (const clip of uapmd.timeline.getClips(e2e.trackId(track)))
            e2e.assert(uapmd.timeline.removeClip(clip.clipId), `Could not remove ${clip.clipId}`);
    }
    const note = (pitch) => [{tick:0, words:[(0x20900000 | pitch << 8 | 100) >>> 0]},
        {tick:480, words:[(0x20800000 | pitch << 8) >>> 0]}];
    repl.patternSong.replace({
        patterns: [{trackId:e2e.trackId(0), events:note(60)}, {trackId:e2e.trackId(1), events:note(64)}],
        placements: [{pattern:0, lane:0, measure:1}, {pattern:1, lane:1, measure:2}],
    });
}

// %% play song
() => repl.patternSong.play()

// %% edit pattern
// G4 on the ninth step of the measure on track 1 at `measure`, in the step sequencer.
({measure}) => {
    repl.stepSequencer.select('track-overview-e2e', {trackId: e2e.trackId(1), measure});
    repl.stepSequencer.do('track-overview-e2e', {click: {pitch: 67, step: 8}});
    return repl.stepSequencer.state('track-overview-e2e').error ?? 'none';
}

// %% undo
() => {
    e2e.assert(uapmd.sequencer.getHistoryState().canUndo, 'Nothing to undo');
    return trackOverviewJob(uapmd.sequencer.undo());
}

// %% add track
() => trackOverviewJob(uapmd.sequencer.addTrack()).trackId

// %% save
({path}) => repl.project.saveArchive(path)

// %% load
({path}) => repl.project.load(path)

// %% track count
() => uapmd.sequencer.getTrackInfos().length

// %% jobs
// The result of the mutation job `jobId` once it completed.
globalThis.trackOverviewJob = ({jobId}) => {
    const job = e2e.waitFor(() => {
        const job = uapmd.mutations.getJob(jobId);
        return job.state !== 'pending' && job.state !== 'running' && job;
    }, 4000);
    e2e.assert(job?.state === 'completed', job?.error || 'Mutation timed out');
    uapmd.mutations.clearJob(jobId);
    return job.result;
};
