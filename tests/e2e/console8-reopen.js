// `console8-reopen`: the archives `console8` saved, loaded in a new session. Each must bring
// back what `console8`'s `save the song` cell read before saving: the wiring by the names of
// its ends, each Console 8 stage's processor and label, and the tracks' volume; scripts/e2e.py
// compares the two values. Console 8 taken off and put on again comes back the same, and the
// song with it still sounds. Run `console8` first.

// %% helpers
{
    const timeline = uapmd.timeline;
    const lib = include('builtin/lib/console8.js');
    // As `console8` gives `lib/console8.js`: Synth on track 0, Drum on track 1.
    const options = {format:'CLAP', plugin:'Airwindows Consolidated', tracks:[0, 1],
        stages:{channelIn:'Console8ChannelIn', channelOut:'Console8ChannelOut', subIn:'Console8SubIn',
            subOut:'Console8SubOut', bussIn:'Console8BussIn', bussOut:'Console8BussOut'},
        unity:{'Input Level':0.5011872, 'Output Level':0.5011872, Fader:0.5}};
    const dir = getGeneratedMidiPath().replace(/[\\/][^\\/]*$/, '');
    const archives = {on:`${dir}/console8-e2e-on.uapmdz`, off:`${dir}/console8-e2e-off.uapmdz`};
    const processor = id => {
        const hex = repl.test.pluginState(id);
        let text = '';
        for (let i = 0; i + 1 < hex.length; i += 2) {
            const code = parseInt(hex.substr(i, 2), 16);
            text += code >= 32 && code < 127 ? String.fromCharCode(code) : ' ';
        }
        return (/\bcurrentProcessorName="([^"]*)"/.exec(text) || [])[1];
    };
    const edges = trackId => {
        const graph = timeline.getTrackGraphConnections(trackId);
        e2e.assert(graph.success, `${trackId}: ${graph.error}`);
        return graph.connections;
    };
    // The same reading as `restorable` in console8.js.
    const restorable = () => {
        const plan = lib.plan(options);
        const names = new Map(uapmd.sequencer.getTrackInfos().flatMap(t => t.nodes.map(n => [n.instanceId, n.displayName])));
        const nameOf = end => end.type !== 'plugin' ? end.type
            : end.nodeId === 'engine-output-analyser' ? 'analyser' : processor(end.instanceId) ?? names.get(end.instanceId);
        const plain = name => name.replace(/#\d+$/, '');
        return {ready:plan.ready, reasons:plan.reasons, volumes:options.tracks.map(t => Math.round(repl.track.volume(t) * 1e5) / 1e5),
            stageIssues:plan.unity.issues.filter(i => !/^track /.test(i)).map(i => i.replace(/#\d+/, '')),
            places:plan.places.map(p => ({master:p.master === true, current:p.current.map(plain), planned:p.planned.map(plain),
                stages:Object.fromEntries(Object.entries(p.present).map(([role, ids]) =>
                    [role, ids.map(id => ({processor:processor(id), label:__replSignalPatches.get(id)?.selection?.label}))])),
                edges:edges(p.trackId).map(e => `${e.busType} ${nameOf(e.source)}:${e.source.busIndex}>${nameOf(e.target)}:${e.target.busIndex}`).sort()}))};
    };
    globalThis.console8Reopen = {archives, restorable, lib, options};
    'helpers';
}

// %% the saved song reopened
{
    const {archives, restorable} = globalThis.console8Reopen;
    e2e.assert(repl.file.list(archives.on.replace(/[\\/][^\\/]*$/, '')).some(f => archives.on.endsWith(f.name)),
        `No ${archives.on}: run the console8 case first`);
    repl.project.load(archives.off);
    const off = restorable();
    repl.project.load(archives.on);
    const on = restorable();
    ({on, off});
}

// %% the reopened song takes console 8 off and on
{
    // Loaded plugins keep the nodeIds they were saved with; wiring them again must find them.
    const {restorable, lib, options} = globalThis.console8Reopen;
    const loaded = restorable();
    const removed = lib.remove(options);
    e2e.assert(removed.ready && removed.places.every(p => Object.keys(p.present).length === 0), `remove ${JSON.stringify(removed)}`);
    lib.apply(options);
    const applied = restorable();
    e2e.assert(e2e.same(applied, loaded), `applied ${JSON.stringify(applied)}, loaded ${JSON.stringify(loaded)}`);
    'off and on';
}

// %% the reopened song sounds
{
    uapmd.sequencer.jumpPlayback(0);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
    const path = 'debug-buffers/console8-reopened.wav';
    repl.test.recordWav(path);
    e2e.wait(2500);
    repl.test.stopWav();
    const blocks = repl.test.wavLevels(path, Math.round(uapmd.sequencer.getSampleRate() / 10));
    const pass = blocks.slice(5);
    const rms = Math.sqrt(pass.reduce((sum, level) => sum + level * level, 0) / Math.max(pass.length, 1));
    e2e.assert(pass.length >= 15 && rms > 1e-3, `The reopened song is silent: ${rms} over ${pass.length} blocks`);
    uapmd.sequencer.stopPlayback();
    ({dB:20 * Math.log10(rms)});
}
