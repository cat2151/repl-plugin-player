// %% fixture
globalThis.snapCase = (() => {
    const inputTrack = 0;
    const outputTrack = 1;
    const output = include('builtin/lib/patch.js').use({track:outputTrack, format:'CLAP', plugin:'Surge XT',
        patch:'patches_factory/Templates/Init Saw.fxp'}).instanceId;
    const inputId = e2e.trackId(inputTrack);
    const outputId = e2e.trackId(outputTrack);
    const mix = (trackId, values = {}) => __replCall('timeline.trackMix', {trackId, ...values});
    const sr = uapmd.sequencer.getSampleRate();
    const clip = uapmd.timeline.createEmptyMidiClip(inputId, sr, 480, 120);
    for (const [tick, words] of [
        [0, [0x40904700, 0x73450000]],
        [480, [0x40804700, 0x12340000]],
        [720, [0x20903d63]],
        [1440, [0x20903d00]],
        [1680, [0x40904700, 0x73450000]],
        [1920, [0x40804700, 0x12340000]]
    ]) e2e.assert(uapmd.timeline.addUmpEvent(clip, tick, words), 'Could not add fixture event');
    mix(inputId, {solo:true});
    mix(outputId, {muted:true, gain:0});
    repl.timeline.setLoop(0, sr * 4);
    uapmd.sequencer.jumpPlayback(0.25);
    const options = {inputTrack, outputTrack, root:9, scale:0, scales:[
        {intervals:[0, 3, 5, 7, 10]}, {intervals:[0, 2, 4, 5, 7, 9, 11]}
    ]};
    const lib = include('builtin/lib/scale-snap.js');
    const notes = () => e2e.notes(e2e.clips(outputTrack)[0].midi.events).map(note => note.pitch);
    const source = JSON.stringify(e2e.clips(inputTrack));
    const initialMix = [mix(inputId), mix(outputId)];
    const initial = uapmd.timeline.getState();
    const initialPosition = uapmd.sequencer.getPlaybackPosition();
    const initialHistory = uapmd.sequencer.getHistoryState().currentStateId;
    return {inputTrack, outputTrack, output, inputId, outputId, mix, sr, options, lib, notes,
        source, initialMix, initial, initialPosition, initialHistory};
})();

// %% start and inspect the transformed UMP
{
    const t = snapCase;
    repl.test.loopTrace(true);
    t.preview = t.lib.start(t.options);
    e2e.assert(t.preview.outputId === t.outputId, 'Did not use the configured empty output track');
    const [copy] = e2e.clips(t.outputTrack);
    const [source] = e2e.clips(t.inputTrack);
    e2e.assert(copy.positionSamples === source.positionSamples && copy.durationSamples === source.durationSamples, 'Clip range moved');
    e2e.assert(e2e.same(t.notes(), [72, 60, 72]), `Unexpected minor-pentatonic pitches: ${t.notes()}`);
    e2e.assert(e2e.same(copy.midi.events.map(({tick, words}) => [tick, words[0] & ~0x7f00, ...words.slice(1)]),
        source.midi.events.map(({tick, words}) => [tick, words[0] & ~0x7f00, ...words.slice(1)])), 'Non-pitch data changed');
    const transport = uapmd.timeline.getState();
    e2e.assert(transport.loopStartSamples === t.sr && transport.loopEndSamples === t.sr + source.durationSamples,
        'Loop did not follow the source clip');
    e2e.assert(!t.mix(t.inputId).solo && t.mix(t.outputId).solo && !t.mix(t.outputId).muted, 'Output is not soloed');
    e2e.assert(e2e.waitFor(() => e2e.ons(e2e.trace().events,t.output).some(([, pitch]) => pitch === 72), 700),
        'The initial transformed note did not play at the loop start');
    const peak = e2e.observe(150).peak;
    e2e.assert(peak > 0.001, `Soloed output is silent: ${peak}, ${JSON.stringify(e2e.trace().events.slice(0, 12))}`);
}

// %% switch the scale while the first note is held
{
    const t = snapCase;
    const before = uapmd.timeline.getState().playheadSamples;
    const eventIndex = e2e.trace().events.length;
    t.preview.update(0, 1, false);
    const after = uapmd.timeline.getState();
    e2e.assert(after.isPlaying && after.playheadSamples >= before && after.playheadSamples < before + t.sr / 4,
        'Changing the scale moved or stopped the transport');
    e2e.assert(e2e.same(t.notes(), [71, 60, 71]), 'Scale change was computed from the last preview');
    e2e.assert(e2e.waitFor(() => e2e.trace().events.slice(eventIndex)
        .some(e => e.instance === t.output && e.note === 72 && !e.on), 500), 'Previous pitch was left held');
    e2e.assert(e2e.waitFor(() => e2e.ons(e2e.trace().events.slice(eventIndex), t.output)
        .some(([, pitch]) => pitch === 60), 1200), 'The next note did not use the new preview');
    t.preview.update(0, 1, true);
    e2e.assert(e2e.same(t.notes(), [71, 61, 71]), 'Original audition did not restore the source pitches');
    e2e.assert(e2e.waitFor(() => e2e.ons(e2e.trace().events.slice(eventIndex), t.output)
        .filter(([, pitch]) => pitch === 71).length >= 2, 2800), 'Original audition did not repeat');
}

// %% cancel then apply
{
    const t = snapCase;
    t.preview.finish(false);
    const restored = uapmd.timeline.getState();
    e2e.assert(e2e.clips(t.outputTrack).length === 0 && JSON.stringify(e2e.clips(t.inputTrack)) === t.source,
        'Cancel changed the input or kept a preview clip');
    e2e.assert(e2e.same([t.mix(t.inputId), t.mix(t.outputId)], t.initialMix), 'Cancel did not restore the mixer');
    e2e.assert(!restored.isPlaying && restored.loopStartSamples === t.initial.loopStartSamples &&
        restored.loopEndSamples === t.initial.loopEndSamples, 'Cancel did not restore the stopped transport and loop');
    const position = uapmd.sequencer.getPlaybackPosition();
    e2e.assert(position === t.initialPosition, `Cancel restored playhead to ${position}, expected ${t.initialPosition}`);
    e2e.assert(uapmd.sequencer.getHistoryState().currentStateId === t.initialHistory, 'Cancel created an undo entry');
    const preview = t.lib.start(t.options);
    preview.finish(true);
    e2e.assert(e2e.clips(t.outputTrack).length === 1 && e2e.same(t.notes(), [72, 60, 72]), 'Apply did not retain one snapped copy');
    e2e.assert(JSON.stringify(e2e.clips(t.inputTrack)) === t.source, 'Apply modified the original clip');
    const occupied = JSON.stringify(e2e.clips(t.outputTrack));
    const fallback = t.lib.start(t.options);
    e2e.assert(fallback.outputId !== t.outputId && JSON.stringify(e2e.clips(t.outputTrack)) === occupied,
        'An occupied destination was overwritten');
    fallback.finish(false);
}

// %% multiple clips are applied and undone together
{
    const t = snapCase;
    const waitJob = ({jobId}) => {
        const done = e2e.waitFor(() => {
            const job = uapmd.mutations.getJob(jobId);
            return job.state !== 'running' && job;
        }, 2000);
        e2e.assert(done && done.state === 'completed', 'Could not undo applied clips');
        uapmd.mutations.clearJob(jobId);
    };
    waitJob(uapmd.sequencer.undo());
    const extra = uapmd.timeline.createEmptyMidiClip(t.inputId, 4 * t.sr, 960, 120);
    e2e.assert(uapmd.timeline.addUmpEvent(extra, 0, [0x40904600, 0x7fff0000]) &&
        uapmd.timeline.addUmpEvent(extra, 960, [0x40804600, 0]), 'Could not create second clip');
    const before = e2e.clips(t.inputTrack);
    const preview = t.lib.start(t.options);
    const read = () => e2e.clips(t.outputTrack).sort((a, b) => a.positionSamples - b.positionSamples);
    e2e.assert(read().length === 2 && read()[1].positionSamples === 4 * t.sr &&
        read()[1].midi.tickResolution === before.find(clip => clip.clipId === extra).midi.tickResolution,
        `Second clip lost its position or resolution: ${JSON.stringify(read().map(c => [c.positionSamples, c.midi.tickResolution]))}`);
    preview.update(0, 1, false);
    e2e.assert(e2e.notes(read()[1].midi.events)[0].pitch === 69, 'Second clip did not switch scales');
    preview.finish(true);
    e2e.assert(read().length === 2 && e2e.same(e2e.clips(t.inputTrack), before), 'Apply changed the source or duplicated the previews');
    waitJob(uapmd.sequencer.undo());
    e2e.assert(read().length === 0 && e2e.same(e2e.clips(t.inputTrack), before), 'Undo did not remove only the applied copies');
}

// %% missing or unconfigured output gets a copy of the input track
{
    const t = snapCase;
    const sequencer = uapmd.sequencer;
    const list = () => sequencer.getTrackInfos();
    const find = id => list().find(track => track.trackId === id);
    const plugins = track => track.nodes.filter(node => node.isPlugin);
    const params = id => {
        const plugin = uapmd.instance(id);
        return plugin.getParameters().map(p => [p.id, plugin.getParameterValue(p.id)]);
    };
    const fixture = include('builtin/lib/patch.js').use({track:t.inputTrack, format:'CLAP', plugin:'Surge XT',
        patch:'patches_factory/Templates/Init Saw.fxp'});
    const source = find(t.inputId);
    const sourceParams = params(fixture.instanceId);
    const jobs = ({jobId, state, result:initialResult}) => {
        if (state === 'running') e2e.assert(initialResult == null, 'Running job returned a result before completion');
        const result = e2e.waitFor(() => {
            const job = uapmd.mutations.getJob(jobId);
            return job.state !== 'running' && job;
        }, 4000);
        e2e.assert(result?.state === 'completed', result?.error || 'Mutation timed out');
        uapmd.mutations.clearJob(jobId);
        return result.result;
    };
    const {trackId:emptyId} = jobs(sequencer.addTrack());
    const empty = list().findIndex(track => track.trackId === emptyId);
    const sourceClips = JSON.stringify(e2e.clips(t.inputTrack));
    const history = sequencer.getHistoryState().currentStateId;
    const before = list().map(track => track.trackId);
    const missing = t.lib.start({...t.options, outputTrack:list().length});
    e2e.assert(!before.includes(missing.outputId), 'Missing destination did not create a new track');
    missing.finish(false);
    e2e.assert(e2e.same(list().map(track => track.trackId), before) &&
        sequencer.getHistoryState().currentStateId === history, 'Cancel kept the new track or an undo entry');

    const preview = t.lib.start({...t.options, outputTrack:empty});
    const copy = find(preview.outputId);
    const [instrument] = plugins(copy);
    e2e.assert(!before.includes(copy.trackId) && plugins(find(emptyId)).length === 0 &&
        uapmd.timeline.getClips(emptyId).length === 0, 'Unconfigured destination was modified');
    e2e.assert(instrument.instanceId !== fixture.instanceId &&
        instrument.pluginId === plugins(source)[0].pluginId && e2e.same(params(instrument.instanceId), sourceParams),
        'The copied track did not inherit the input instrument and settings');
    e2e.assert(e2e.waitFor(() => e2e.ons(e2e.trace().events, instrument.instanceId)
        .some(([, pitch]) => pitch === 72), 1500), 'The copied instrument did not play snapped notes');
    e2e.assert(e2e.observe(150).peak > 0.001, 'The copied instrument did not reach the audio output');
    t.fallback = {preview, copy, before, sourceClips, list, find, plugins, params, sourceParams, jobs};
    void 0;
}

// %% apply the new output track
{
    const t = snapCase;
    const {preview, copy, list} = t.fallback;
    preview.finish(true);
    const outputIndex = list().findIndex(track => track.trackId === copy.trackId);
    e2e.assert(e2e.same(e2e.clips(outputIndex).map(clip => e2e.notes(clip.midi.events).map(note => note.pitch)),
        [[72, 60, 72], [69]]) && e2e.same(t.mix(copy.trackId), t.mix(t.inputId)),
        'Apply did not keep one copy of each snapped clip and the original mixer settings');
}

// %% undo the new output track
{
    const {jobs, list, before} = snapCase.fallback;
    jobs(uapmd.sequencer.undo());
    e2e.assert(e2e.same(list().map(track => track.trackId), before), 'Undo did not remove only the copied track');
}

// %% redo the new output track
{
    const t = snapCase;
    const {jobs, find, copy, list, params, plugins, sourceParams, sourceClips} = t.fallback;
    jobs(uapmd.sequencer.redo());
    const restored = find(copy.trackId);
    const outputIndex = list().findIndex(track => track.trackId === copy.trackId);
    e2e.assert(restored && e2e.same(params(plugins(restored)[0].instanceId), sourceParams) &&
        e2e.same(e2e.clips(outputIndex).map(clip => e2e.notes(clip.midi.events).map(note => note.pitch)),
            [[72, 60, 72], [69]]) &&
        JSON.stringify(e2e.clips(t.inputTrack)) === sourceClips, 'Redo did not restore the copy or changed the input');
}
