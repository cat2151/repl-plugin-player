// `step-sequencer`: repl.stepSequencer edits track 0's MIDI clip with the transport looping,
// as the timeline shows it (Rust: `src/step_sequencer/e2e.rs`, which runs these cells by
// title) and as the plugin hears it (these cells). Test-owned notes: no snippet is read.

// %% a looping clip on track 0
{
    const synthTrack = 0;
    const trackId = e2e.trackId(synthTrack);
    const rate = uapmd.sequencer.getSampleRate();
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.timeline.clearLoop();
    uapmd.timeline.setTempo(120);
    for (const clip of uapmd.timeline.getClips(trackId))
        e2e.assert(uapmd.timeline.removeClip(clip.clipId), `Could not remove clip ${clip.clipId}`);
    // Four measures, kept by a NOOP at the end.
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
    e2e.assert(clipId && uapmd.timeline.addUmpEvent(clipId, 7680, [0]), 'No four-measure clip');
    repl.scope.setTarget(e2e.instrument());
    globalThis.stepSequencer = {trackId, clipId, rate};
    repl.test.loopTrace(true);
    uapmd.audio.setEngineEnabled(true);
    repl.timeline.setLoop(2 * rate, 4 * rate);
    uapmd.sequencer.startPlayback();
    clipId;
}

// %% select measure 2
{
    const state = repl.stepSequencer.select('e2e', {trackId: stepSequencer.trackId, measure: 2});
    e2e.assert(state.measure === 2 && state.steps === 16 && state.clipId === stepSequencer.clipId
        && state.error === null, `Selected: ${JSON.stringify({...state, cells: undefined})}`);
    e2e.assert(e2e.same(state.cursor, {pitch: 60, step: 0}), `Cursor: ${JSON.stringify(state.cursor)}`);
    ({measure: state.measure, steps: state.steps, rows: state.rows.length});
}

// %% toggle places C4
{
    const state = repl.stepSequencer.do('e2e', 'toggle');
    const c4 = state.rows.indexOf(60);
    e2e.assert(state.cells[c4][0].kind === 'head', `Toggle: ${state.error}`);
    state.error ?? 'ok';
}

// %% the placed note reaches the plugin
{
    // The audition is the first Note On; the loop plays the note again.
    const ons = () => e2e.trace().events.filter(e => e.on && e.note === 60 && e.instance === e2e.instrument());
    e2e.assert(e2e.waitFor(() => ons().length >= 2, 5000), `C4 at the plugin input: ${JSON.stringify(ons())}`);
    ons().length;
}

// %% extend
repl.stepSequencer.do('e2e', 'extend').error ?? 'ok';

// %% shorten
repl.stepSequencer.do('e2e', 'shorten').error ?? 'ok';

// %% resize C4 to step 4
repl.stepSequencer.do('e2e', {resize: {pitch: 60, step: 0, toStep: 3}}).error ?? 'ok';

// %% draw from D4 to E4
repl.stepSequencer.do('e2e', {draw: [{pitch: 62, step: 4}, {pitch: 64, step: 6}]}).error ?? 'ok';

// %% undo the drawing
repl.stepSequencer.do('e2e', 'undo').error ?? 'ok';

// %% loop and solo measures 2 to 3
{
    const {trackId, rate} = stepSequencer;
    const solo = () => __replCall('timeline.trackMix', {trackId}).solo;
    let state = repl.stepSequencer.do('e2e', 'b-next');
    e2e.assert(state.a === 2 && state.b === 3 && state.error === null, `A-B: ${state.a}-${state.b}`);
    state = repl.stepSequencer.do('e2e', 'loop');
    const looping = uapmd.timeline.getState();
    e2e.assert(state.loop && looping.loopEnabled && looping.isPlaying && looping.loopStartSamples === 2 * rate
        && looping.loopEndSamples === 6 * rate, `Loop: ${JSON.stringify(looping)}`);
    e2e.assert(state.solo && solo() === true, 'The loop does not solo the track');
    state = repl.stepSequencer.do('e2e', 'solo');
    e2e.assert(!state.solo && solo() === false, 'Solo off left the track soloed');
    state = repl.stepSequencer.do('e2e', 'solo');
    e2e.assert(state.solo && solo() === true, 'Solo on did not solo the track');
    state = repl.stepSequencer.do('e2e', 'loop');
    const ended = uapmd.timeline.getState();
    e2e.assert(!state.loop && !ended.loopEnabled && !ended.isPlaying && solo() === false,
        `Loop off: ${JSON.stringify(ended)}, solo ${solo()}`);
    looping;
}

// %% page outside the clip fails and stays
{
    repl.stepSequencer.select('e2e', {measure: 4});
    const state = repl.stepSequencer.do('e2e', 'page-next');
    e2e.assert(state.measure === 4 && /outside the clip/.test(state.error),
        `Page past the clip: ${state.measure} ${state.error}`);
    const back = repl.stepSequencer.select('e2e', {measure: 2});
    e2e.assert(back.error === null && back.a === 2 && back.b === 2, `Back: ${back.error}`);
    state.error;
}

// %% notes cut while sounding go silent
{
    const pitch = 72;
    const whole = [{pitch, step: 0}, {pitch, step: 15}];
    const state = repl.stepSequencer.do('e2e', 'loop');
    e2e.assert(state.loop && uapmd.timeline.getState().isPlaying, 'The measure 2 loop did not start');
    const silentWithin = () => {
        const start = Date.now();
        e2e.waitFor(() => !repl.test.notes().includes(pitch), 1000);
        return Date.now() - start;
    };
    const step = () => {
        const {playheadSamples} = uapmd.timeline.getState();
        return Math.floor((playheadSamples / stepSequencer.rate - 2) / 0.125);
    };
    e2e.assert(repl.stepSequencer.do('e2e', {draw: whole}).error === null, 'Could not draw C5');
    e2e.assert(e2e.waitFor(() => repl.test.notes().includes(pitch), 3000), 'C5 never sounded');
    repl.stepSequencer.do('e2e', {click: {pitch, step: 0}});
    const removed = silentWithin();
    e2e.assert(removed <= 200, `C5 sounded ${removed} ms after it was removed`);
    e2e.assert(repl.stepSequencer.do('e2e', {draw: whole}).error === null, 'Could not draw C5 again');
    e2e.assert(e2e.waitFor(() => repl.test.notes().includes(pitch) && step() >= 3 && step() <= 12, 4000),
        'C5 did not sound past step 3');
    repl.stepSequencer.do('e2e', {resize: {pitch, step: 0, toStep: 0}});
    const shortened = silentWithin();
    e2e.assert(shortened <= 200, `C5 sounded ${shortened} ms after it ended before the playhead`);
    repl.stepSequencer.do('e2e', {click: {pitch, step: 0}});
    ({removed, shortened});
}

// %% notes cut just before their head stay silent
{
    const pitch = 74;
    const {rate} = stepSequencer;
    // Step 9 of measure 2 starts one second into the loop.
    const head = 3 * rate;
    const trials = [];
    for (let trial = 0; trial < 10; trial++) {
        e2e.assert(repl.stepSequencer.do('e2e', {draw: [{pitch, step: 8}]}).error === null, 'Could not draw D5');
        const before = () => {
            const at = uapmd.timeline.getState().playheadSamples;
            return at >= head - 0.03 * rate && at < head && at;
        };
        let at = false;
        const deadline = Date.now() + 6000;
        while (!(at = before()) && Date.now() < deadline) repl.processEvents();
        e2e.assert(at, `The playhead never came within 30 ms before D5 (trial ${trial})`);
        repl.stepSequencer.do('e2e', {click: {pitch, step: 8}});
        e2e.wait(400);
        const held = repl.test.notes().includes(pitch);
        const ms = Math.round((head - at) / rate * 1000);
        trials.push({ms, held});
        e2e.assert(!held, `D5 stayed held after it was removed ${ms} ms before its head`);
    }
    trials;
}

// %% adjacent notes of one pitch
{
    const pitch = 76;
    const {clipId} = stepSequencer;
    for (const step of [10, 11])
        e2e.assert(repl.stepSequencer.do('e2e', {click: {pitch, step}}).error === null, `Could not place E5 at ${step}`);
    // Step 12 of measure 2: tick 1920 + 11 * 120.
    const at = uapmd.timeline.getClipUmpEvents(clipId).events
        .filter(e => e.tick === 3240 && ((e.words[0] >>> 8) & 127) === pitch)
        .map(e => (e.words[0] >>> 20) & 15);
    e2e.assert(e2e.same(at, [8, 9]), `E5 at tick 3240: statuses ${JSON.stringify(at)}`);
    // Past the auditions, one loop pass plays E5 twice.
    e2e.wait(400);
    const from = e2e.trace().events.length;
    const ons = () => e2e.trace().events.slice(from)
        .filter(e => e.on && e.note === pitch && e.instance === e2e.instrument()).map(e => e.frame);
    e2e.assert(e2e.waitFor(() => ons().length >= 2, 4000), `E5 Note Ons: ${JSON.stringify(ons())}`);
    const [first, second] = ons();
    e2e.assert(Math.abs(second - first - 0.125 * stepSequencer.rate) < 0.02 * stepSequencer.rate,
        `E5 Note Ons ${first} and ${second} are not a step apart`);
    [first, second];
}

// %% removing the last note keeps the clip length
{
    const {trackId, clipId, rate} = stepSequencer;
    const length = id => uapmd.timeline.getClips(trackId).find(clip => clip.clipId === id).durationSamples;
    const before = length(clipId);
    repl.stepSequencer.do('e2e', {click: {pitch: 76, step: 11}});
    e2e.assert(length(clipId) === before, `The clip went from ${before} to ${length(clipId)} samples`);
    // A clip without a NOOP gets one with its first edit: measure 9, one measure long.
    const fresh = uapmd.timeline.createEmptyMidiClip(trackId, 16 * rate, 480, 120);
    const freshLength = length(fresh);
    e2e.assert(repl.stepSequencer.select('e2e', {measure: 9}).clipId === fresh, 'Measure 9 is not the new clip');
    repl.stepSequencer.do('e2e', 'toggle');
    const state = repl.stepSequencer.do('e2e', 'toggle');
    // The NOOP at the end tick can add one sample.
    e2e.assert(state.error === null && Math.abs(length(fresh) - freshLength) <= 1,
        `The new clip went from ${freshLength} to ${length(fresh)} samples`);
    repl.stepSequencer.do('e2e', 'stop');
    ({before, freshLength});
}

// %% steps sound on the timeline beats
// `tempos` makes a master tempo map from an imported SMF; the clip on track 0 has `bpm`.
({bpm, tempo}) => {
    const {trackId, rate} = stepSequencer;
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    for (const clip of uapmd.timeline.getClips(trackId))
        e2e.assert(uapmd.timeline.removeClip(clip.clipId), `Could not remove clip ${clip.clipId}`);
    if (tempo) {
        // Format 0: a tempo and one note.
        const vlq = n => n < 128 ? [n] : [0x80 | (n >> 7), n & 127];
        const micro = Math.round(60e6 / tempo);
        const events = [0, 0xff, 0x51, 3, micro >> 16, (micro >> 8) & 255, micro & 255,
            0, 0x90, 48, 100, ...vlq(480), 0x80, 48, 0, 0, 0xff, 0x2f, 0];
        const length = [events.length >> 24, (events.length >> 16) & 255, (events.length >> 8) & 255, events.length & 255];
        const bytes = [0x4d, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, 1, 0xe0,
            0x4d, 0x54, 0x72, 0x6b, ...length, ...events];
        const path = getGeneratedMidiPath();
        mmlabc_to_smf.pass4_midi.save_midi_file(bytes, path);
        const {jobId} = uapmd.timeline.importMidiTracks(path);
        const job = e2e.waitFor(() => {
            const job = uapmd.mutations.getJob(jobId);
            return job.state !== 'pending' && job.state !== 'running' && job;
        }, 10000);
        e2e.assert(job?.state === 'completed', `Import failed: ${JSON.stringify(job)}`);
        e2e.assert(__replCall('timeline.tempoMap', {}).tempos.length > 0, 'The import made no master tempo');
    }
    // Two timeline measures: at the master tempo with a map, else at the clip's own tempo.
    const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, bpm);
    const ticks = tempo ? 8 * 480 : 8 * 480 * bpm / 120;
    e2e.assert(clipId && uapmd.timeline.addUmpEvent(clipId, ticks, [0]), 'No two-measure clip');
    const pitch = 67;
    for (const measure of [1, 2]) {
        const state = repl.stepSequencer.select('e2e', {measure});
        e2e.assert(state.clipId === clipId, `Measure ${measure}: ${state.error}`);
        e2e.assert(repl.stepSequencer.do('e2e', {click: {pitch, step: 0}}).error === null, `No G4 in ${measure}`);
    }
    e2e.wait(400);
    uapmd.audio.setEngineEnabled(false);
    e2e.waitFor(() => !repl.audio.isProcessing(), 2000);
    repl.test.loopTrace(true);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
    const ons = () => e2e.trace().events.filter(e => e.on && e.note === pitch && e.instance === e2e.instrument())
        .map(e => e.frame);
    const seconds = 4 * 60 / (tempo || 120);
    e2e.assert(e2e.waitFor(() => ons().length >= 2, seconds * 1000 + 2000), `G4 Note Ons: ${JSON.stringify(ons())}`);
    uapmd.sequencer.stopPlayback();
    const [first, second] = ons();
    const apart = (second - first) / rate;
    e2e.assert(Math.abs(apart - seconds) < 0.03, `Measures 1 and 2 sounded ${apart} s apart, not ${seconds}`);
    // A script naming the SMF import returns undefined to the runner; the next cell reads this.
    (stepSequencer.apart ||= []).push({bpm, tempo, apart});
}

// %% measured measure lengths
stepSequencer.apart;
