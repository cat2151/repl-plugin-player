// `event-list`: a track imported from an SMF whose meter turns 3/4 after the first measure,
// shown in a `builtin/event-list` pane. The Rust case (`src/gui/clip_panes/event_list_regression.rs`)
// reads the drawn rows.
//
// Music track (480 ticks per quarter): program change and CC7 at tick 0; C4 D4 E4 F4 on the
// beats of measure 1 (4/4); measure 2 (3/4) is empty; G4 and A4 on the first two beats of
// measure 3. Every note is 240 ticks long with velocity 100.

// %% prepare track
{
    const vlq = value => {
        const bytes = [value & 0x7f];
        while ((value >>= 7) > 0) bytes.unshift((value & 0x7f) | 0x80);
        return bytes;
    };
    const chunk = (name, body) => [...name].map(c => c.charCodeAt(0)).concat(
        [24, 16, 8, 0].map(shift => (body.length >> shift) & 0xff), body);
    // [tick, bytes] in any order; ends with end of track.
    const track = events => {
        let last = 0;
        const body = [];
        for (const [tick, bytes] of events.sort((a, b) => a[0] - b[0])) {
            body.push(...vlq(tick - last), ...bytes);
            last = tick;
        }
        return chunk('MTrk', body.concat([0, 0xff, 0x2f, 0]));
    };
    const conductor = track([
        [0, [0xff, 0x51, 3, 0x07, 0xa1, 0x20]],
        [0, [0xff, 0x58, 4, 4, 2, 24, 8]],
        [1920, [0xff, 0x58, 4, 3, 2, 24, 8]],
    ]);
    const notes = [[0, 60], [480, 62], [960, 64], [1440, 65], [3360, 67], [3840, 69]];
    const music = track([
        [0, [0xc0, 5]],
        [0, [0xb0, 7, 100]],
        ...notes.flatMap(([tick, key]) => [[tick, [0x90, key, 100]], [tick + 240, [0x80, key, 0]]]),
    ]);
    const header = chunk('MThd', [0, 1, 0, 2, 0x01, 0xe0]);
    const path = getGeneratedMidiPath();
    mmlabc_to_smf.pass4_midi.save_midi_file(header.concat(conductor, music), path);
    const {jobId} = uapmd.timeline.importMidiTracks(path);
    const job = e2e.waitFor(() => {
        const job = uapmd.mutations.getJob(jobId);
        return job.state !== 'pending' && job;
    }, 10000);
    if (job?.state !== 'completed') throw new Error(`Import failed: ${JSON.stringify(job)}`);
    const hasEvents = ({trackId}) => uapmd.timeline.getClips(trackId)
        .some(clip => uapmd.timeline.getClipUmpEvents(clip.clipId).events.length > 0);
    const listed = job.result.importedTracks.find(hasEvents);
    if (!listed) throw new Error(`No imported track has events: ${JSON.stringify(job.result)}`);
    globalThis.eventListTrack = listed.trackId;
}

// %% open pane
repl.ui.openExtension('builtin/event-list', 'events', {trackId:globalThis.eventListTrack});

// %% listed track
globalThis.eventListTrack

// %% play a long track
// Track 0 gets 64 sixteenths (128 rows, more than the pane shows) in the same pane, and a
// loop over them plays.
{
    const longTrack = 0;
    const tracks = include('builtin/lib/tracks.js');
    const trackId = tracks.idOf(longTrack);
    if (trackId === globalThis.eventListTrack) throw new Error('Track 0 is the imported track');
    const midi = include('builtin/lib/midi.js');
    midi.addFile(longTrack, midi.writeMml('l16' + 'cdeg'.repeat(16)));
    repl.ui.openExtension('builtin/event-list', 'events', {trackId});
    repl.timeline.setLoop(0, uapmd.sequencer.getSampleRate() * 8);
    uapmd.sequencer.jumpPlayback(0);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
    globalThis.eventListLongTrack = trackId;
}

// %% long track
globalThis.eventListLongTrack

// %% stop playing
uapmd.sequencer.stopPlayback();

// %% audition notes
// Track 0 gets one clip in the same pane: C4 (velocity 30), E4 (120) and G4 (100) at tick 0,
// CC7 a sixteenth later and D4 (64, channel 3) on the second beat, each note an eighth long.
// The Oscilloscope reads its instrument's input, so `held notes` shows what an audition
// sounds; the plugin-input trace starts here for `auditioned notes`.
{
    const auditionTrack = 0;
    const trackId = e2e.trackId(auditionTrack);
    // Stopping a stopped transport would drop the next NoteOn, the first audition's.
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    for (const clip of uapmd.timeline.getClips(trackId)) {
        if (clip.clipType === 'midi' && !uapmd.timeline.removeClip(clip.clipId))
            throw new Error(`Could not remove clip ${clip.clipId}`);
    }
    const clip = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
    if (!clip) throw new Error('Clip creation failed');
    const tpqn = uapmd.timeline.getClipUmpEvents(clip).tickResolution;
    // MIDI 2.0 words; the velocity is 7 bits at the top of the second word.
    const on = (key, velocity, channel = 0) =>
        [0x40900000 + channel * 65536 + key * 256, velocity * 2 ** 25];
    const off = (key, channel = 0) => [0x40800000 + channel * 65536 + key * 256, 0];
    const events = [[0, on(60, 30)], [0, on(64, 120)], [0, on(67, 100)],
        [tpqn / 4, [0x40b00700, 0xc8000000]],
        [tpqn / 2, off(60)], [tpqn / 2, off(64)], [tpqn / 2, off(67)],
        [tpqn, on(62, 64, 3)], [tpqn * 3 / 2, off(62, 3)]];
    for (const [tick, words] of events) {
        if (!uapmd.timeline.addUmpEvent(clip, tick, words))
            throw new Error(`Event ${words} at ${tick} rejected`);
    }
    repl.ui.openExtension('builtin/event-list', 'events', {trackId});
    repl.scope.setTarget(e2e.instrument());
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    uapmd.audio.setEngineEnabled(true);
    globalThis.eventListAuditionTrack = trackId;
}

// %% audition track
globalThis.eventListAuditionTrack

// %% held notes
repl.test.notes()

// The cell below gives the Note Ons the audition track's instrument received since `audition
// notes`, in order, as [note, velocity, channel].
// %% auditioned notes
e2e.trace().events.filter(e => e.on && e.instance === e2e.instrument())
    .map(e => [e.note, e.velocity, e.channel])

// %% playing
uapmd.timeline.getState().isPlaying

// %% play from rows
// The imported track again in the same pane, stopped and without a loop, so the pane's keys
// start playback and set the loop from its rows.
{
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    repl.ui.openExtension('builtin/event-list', 'events', {trackId:globalThis.eventListTrack});
    uapmd.audio.setEngineEnabled(true);
}

// %% transport
({state:uapmd.timeline.getState(), rate:uapmd.sequencer.getSampleRate()})

// %% edit rows
// The imported track again, stopped and without a loop, for the pane's edit keys.
{
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    repl.ui.openExtension('builtin/event-list', 'events', {trackId:globalThis.eventListTrack});
}

// The cell below gives the imported track's stored events as [tick, words], in each clip's
// order (a comment inside a cell that gives a value makes it give `undefined`).
// %% stored events
uapmd.timeline.getClips(globalThis.eventListTrack)
    .flatMap(clip => uapmd.timeline.getClipUmpEvents(clip.clipId).events)
    .map(({tick, words}) => [tick, words])

// The cell below gives the project's undo history position.
// %% history state
uapmd.sequencer.getHistoryState().currentStateId

// %% add an off-grid note
// B4 from tick 130 to 370 in the imported track's clip that has events.
{
    const clip = uapmd.timeline.getClips(globalThis.eventListTrack)
        .find(clip => uapmd.timeline.getClipUmpEvents(clip.clipId).events.length > 0);
    if (!clip) throw new Error('The imported track has no events');
    for (const [tick, words] of [[130, [0x40904700, 0xc8000000]], [370, [0x40804700, 0]]]) {
        if (!uapmd.timeline.addUmpEvent(clip.clipId, tick, words))
            throw new Error(`Event ${words} at ${tick} rejected`);
    }
}

// The cell below gives the imported track's clip lengths in samples.
// %% clip durations
uapmd.timeline.getClips(globalThis.eventListTrack).map(clip => clip.durationSamples)
