// `console8`: Airwindows Consolidated's Console 8 as one shared submix in the Master. A Drum
// track (sforzando kit) and a Synth track (Surge XT, track 0 from the startup cell), each with
// one effect, go Channel In -> effect -> Channel Out; the Master takes them as Sub In -> Sub Out
// -> Buss In -> Buss Out. The six are picked by their names in the effect catalog and told apart
// by the state each instance reads back. The master's RMS over one loop pass is measured with
// and without each stage. The kit, the effects and the notes are the test's own.
// Then `lib/console8.js` plans, applies and removes the same wiring with the test's own stage
// names: its plan changes nothing, applying matches the plan and doubles nothing, and a failed
// apply leaves nothing behind. Its `match` measures the master with and without Console 8, and
// the volume it gives the tracks without Console 8 keeps the level within 1 dB, also against a
// Console 8 made louder. The song is saved with and without Console 8, and loading it brings
// back the wiring, the stages' processors and the tracks' volume (`console8-reopen` loads the
// same archives in a new session). Last, the built-in `try-console8` runs twice without an error.

// %% make the song
{
    const synthTrack = 0, drumTrack = 1;
    e2e.assert(e2e.waitFor(() => repl.catalogsReady(), 60000), 'The catalogs were not read');
    const patch = include('builtin/lib/patch.js');
    const effect = include('builtin/lib/effect.js');
    const tracks = include('builtin/lib/tracks.js');
    const kit = repl.catalogDrumKits().find(k => k.patch === 'Free Sounds/Programs/Analog Industries/CR-909/main.sfz');
    e2e.assert(kit, 'No CR-909 kit in the patch catalog');
    tracks.ensure(drumTrack);
    patch.use({format:kit.format, pluginId:kit.pluginId, patch:kit.patch, track:drumTrack});
    const eq = preset => ({format:'CLAP', plugin:'Surge XT Effects', preset, value:preset});
    const synthFx = effect.use({...eq('EQ/Warm.srgfx'), track:synthTrack}).instanceId;
    const drumFx = effect.use({...eq('EQ/Punch.srgfx'), track:drumTrack}).instanceId;
    // One clip of 4 beats on each track: [beat, pitch, beats].
    const clip = (track, notes) => {
        const clipId = uapmd.timeline.createEmptyMidiClip(tracks.idOf(track), 0, 480, 120);
        e2e.assert(clipId, 'Clip creation failed');
        const tpqn = uapmd.timeline.getClipUmpEvents(clipId).tickResolution;
        for (const [beat, pitch, beats] of notes) {
            e2e.assert(uapmd.timeline.addUmpEvent(clipId, Math.round(tpqn * beat), [0x40900000 + pitch * 0x100, 0x60000000])
                && uapmd.timeline.addUmpEvent(clipId, Math.round(tpqn * (beat + beats)), [0x40800000 + pitch * 0x100, 0]),
                'Note events rejected');
        }
        return clipId;
    };
    clip(drumTrack, [[0, 36, 0.25], [1, 38, 0.25], [2, 36, 0.25], [2.5, 36, 0.25], [3, 38, 0.25],
        ...[0, 0.5, 1, 1.5, 2, 2.5, 3, 3.5].map(beat => [beat, 42, 0.25])]);
    clip(synthTrack, [[0, 48, 1], [1, 55, 1], [2, 52, 1], [3, 55, 1]]);
    const rate = uapmd.sequencer.getSampleRate();
    uapmd.timeline.setTempo(120);
    repl.timeline.setLoop(0, 2 * rate);
    uapmd.sequencer.jumpPlayback(0);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
    globalThis.console8 = {synthTrack, drumTrack, synthFx, drumFx};
    ({synthFx, drumFx, kit:kit.patch});
}

// %% helpers
{
    const c = globalThis.console8;
    const plugins = include('builtin/lib/plugins.js');
    const timeline = uapmd.timeline;
    const check = result => { e2e.assert(result.success, result.error); return result; };
    const endKey = end => [end.type, end.nodeId || String(end.instanceId), end.busIndex];
    const edgeKey = edge => JSON.stringify([edge.busType, endKey(edge.source), endKey(edge.target)]);
    const input = bus => ({type:'graphInput', instanceId:-1, nodeId:'', busIndex:bus});
    const output = bus => ({type:'graphOutput', instanceId:-1, nodeId:'', busIndex:bus});
    const analyser = {type:'plugin', instanceId:-1, nodeId:'engine-output-analyser', busIndex:0};
    c.master = timeline.getMasterTrackId();
    c.edges = trackId => check(timeline.getTrackGraphConnections(trackId)).connections;
    c.edgeKey = edgeKey;
    // The track's connections become `wanted` exactly.
    c.sync = (trackId, wanted) => {
        const want = new Set(wanted.map(edgeKey));
        const current = c.edges(trackId);
        const have = new Set(current.map(edgeKey));
        for (const edge of current)
            if (!want.has(edgeKey(edge))) check(timeline.disconnectTrackGraphConnection(trackId, edge.id));
        for (const edge of wanted)
            if (!have.has(edgeKey(edge))) check(timeline.connectTrackGraph(trackId, edge.busType, edge.source, edge.target));
    };
    // Bus 0 audio from `from` through `chain` (instance ids) to `to`.
    const series = (from, chain, to) => {
        const ends = [from, ...chain.map(id => plugins.pluginEnd(id)), to];
        return ends.slice(1).map((target, i) => ({busType:'audio', source:ends[i], target}));
    };
    // The track's instrument bus 0 through `chain` to the track's output bus 0; the event edges
    // and the instrument's other buses as they were when the track was made.
    c.trackKept = {};
    c.wireTrack = (track, chain) => {
        const trackId = e2e.trackId(track);
        const instrument = plugins.instrumentOn(track);
        if (!c.trackKept[track]) {
            c.trackKept[track] = c.edges(trackId).filter(edge => edge.busType === 'event'
                || (edge.target.type === 'plugin' && edge.target.instanceId === instrument)
                || (edge.source.type === 'plugin' && edge.source.instanceId === instrument
                    && edge.source.busIndex !== 0 && edge.target.type === 'graphOutput'));
        }
        c.sync(trackId, [...c.trackKept[track], ...series(plugins.pluginEnd(instrument), chain, output(0))]);
    };
    // The Master's input bus 0 through `chain` to the analyser, which feeds the output.
    c.wireMaster = chain => {
        timeline.ensureDagGraph(c.master);
        const kept = c.edges(c.master).filter(edge => edge.busType === 'event'
            || (edge.source.nodeId === 'engine-output-analyser'));
        c.sync(c.master, [...kept, ...series(input(0), chain, analyser)]);
    };
    // A Console 8 stage picked by its name in the effect catalog, on `trackId`, outside the
    // track's signal until wired.
    c.create = (trackId, name) => {
        const fx = repl.catalogEffects().find(e => e.plugin === 'Airwindows Consolidated' && e.value === name);
        e2e.assert(fx, `No ${name} in the effect catalog`);
        e2e.assert(timeline.ensureDagGraph(trackId), `${trackId} cannot take edited connections`);
        const before = c.edges(trackId);
        const id = uapmd.instancing.create(fx.format, fx.pluginId, trackId);
        e2e.assert(id >= 0, `Could not create ${name}`);
        // A plugin created on a DAG track may join its tail by itself.
        c.sync(trackId, before);
        // Consolidated faults when it loads a state while it is processed (as in lib/console8.js).
        uapmd.sequencer.setPluginBypassed(id, true);
        const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
        const until = blocks() + 2;
        e2e.assert(e2e.waitFor(() => blocks() >= until, 1000), 'No audio block');
        const file = repl.effectState({format:fx.format, pluginId:fx.pluginId, preset:fx.preset, value:fx.value, instance:id, created:true});
        if (file !== null) plugins.loadState(id, file, name);
        uapmd.sequencer.setPluginBypassed(id, false);
        return id;
    };
    // What the instance's Consolidated state holds: its processor and input / output levels.
    c.state = id => {
        const hex = repl.test.pluginState(id);
        let text = '';
        for (let i = 0; i + 1 < hex.length; i += 2) {
            const code = parseInt(hex.substr(i, 2), 16);
            text += code >= 32 && code < 127 ? String.fromCharCode(code) : ' ';
        }
        const attribute = name => (new RegExp(`\\b${name}="([^"]*)"`).exec(text) || [])[1];
        return {processor:attribute('currentProcessorName'), inlev:attribute('inlev'), outlev:attribute('outlev')};
    };
    c.parameters = id => {
        const instance = uapmd.instance(id);
        return Object.fromEntries(instance.getParameters().filter(p => !/^-$/.test(p.name))
            .map(p => [p.name, instance.getParameterValue(p.id)]));
    };
    // The master's RMS in dB over one loop pass (2 s), half a second after the call.
    c.level = name => {
        const rate = uapmd.sequencer.getSampleRate();
        const path = `debug-buffers/console8-${name}.wav`;
        repl.test.recordWav(path);
        // 0.5 s past the 2.5 s used: the recording can start a few blocks late.
        e2e.wait(3000);
        repl.test.stopWav();
        const blocks = repl.test.wavLevels(path, Math.round(rate / 10));
        e2e.assert(blocks.length >= 25, `${name}: ${blocks.length} blocks recorded`);
        const pass = blocks.slice(5, 25);
        const rms = Math.sqrt(pass.reduce((sum, level) => sum + level * level, 0) / pass.length);
        return {rms, dB:20 * Math.log10(Math.max(rms, 1e-12))};
    };
    c.mute = (track, muted) => __replCall('timeline.trackMix', {trackId:e2e.trackId(track), muted});
    'helpers';
}

// %% lib helpers
{
    const c = globalThis.console8;
    c.lib = include('builtin/lib/console8.js');
    c.options = {format:'CLAP', plugin:'Airwindows Consolidated', tracks:[c.synthTrack, c.drumTrack],
        stages:{channelIn:'Console8ChannelIn', channelOut:'Console8ChannelOut', subIn:'Console8SubIn',
            subOut:'Console8SubOut', bussIn:'Console8BussIn', bussOut:'Console8BussOut'},
        unity:{'Input Level':0.5011872, 'Output Level':0.5011872, Fader:0.5}};
    c.places = () => [e2e.trackId(c.synthTrack), e2e.trackId(c.drumTrack), c.master];
    // Every instance the host holds and each place's connections.
    c.snapshot = () => ({instances:repl.test.instances().slice().sort((a, b) => a - b),
        graphs:c.places().map(id => {
            const graph = uapmd.timeline.getTrackGraphConnections(id);
            return graph.success ? graph.connections.map(c.edgeKey).sort() : 'not a DAG';
        })});
    c.sameSnapshot = (a, b, what) => e2e.assert(e2e.same(a, b), `${what}: ${JSON.stringify(a)} became ${JSON.stringify(b)}`);
    // The plan's places read back as planned, each Console 8 stage once.
    c.asPlanned = (result, what) => {
        e2e.assert(result.ready, `${what}: ${result.reasons}`);
        for (const place of result.places)
            e2e.assert(e2e.same(place.current, place.planned), `${what}: ${JSON.stringify(place)}`);
    };
    c.stages = result => result.places.flatMap(place => Object.values(place.present).flat());
    // Applies `options`, which must fail with `pattern`; nothing may be left of it.
    c.failingApply = (options, pattern) => {
        const before = c.snapshot();
        let error = null;
        try { c.lib.apply(options); }
        catch (thrown) { error = thrown.message; }
        e2e.assert(error && pattern.test(error) && !/rollback/.test(error), `apply did not fail as set up: ${error}`);
        c.sameSnapshot(before, c.snapshot(), 'failed apply');
        return error;
    };
    // A unity no Out stage meets: they fail the check after the In stages were made.
    c.failing = {...c.options, unity:{...c.options.unity, Fader:0.25}};
    'lib helpers';
}

// %% a failed apply on a Master that is not a DAG
{
    const c = globalThis.console8;
    const before = c.snapshot();
    e2e.assert(before.graphs[2] === 'not a DAG', `The Master is already a DAG: ${before.graphs[2]}`);
    const plan = c.lib.plan(c.options);
    c.sameSnapshot(before, c.snapshot(), 'plan');
    const master = plan.places[2];
    e2e.assert(plan.ready && !master.dag && master.current.length === 0 && master.planned.length === 4
        && e2e.same(plan.changes.dag, [c.master]), `plan ${JSON.stringify(plan)}`);
    ({error:c.failingApply(c.failing, /Fader/), planned:master.planned});
}

// %% pick the six stages
{
    const c = globalThis.console8;
    const synth = e2e.trackId(c.synthTrack), drum = e2e.trackId(c.drumTrack);
    c.ids = {
        synthIn:c.create(synth, 'Console8ChannelIn'), synthOut:c.create(synth, 'Console8ChannelOut'),
        drumIn:c.create(drum, 'Console8ChannelIn'), drumOut:c.create(drum, 'Console8ChannelOut'),
        subIn:c.create(c.master, 'Console8SubIn'), subOut:c.create(c.master, 'Console8SubOut'),
        bussIn:c.create(c.master, 'Console8BussIn'), bussOut:c.create(c.master, 'Console8BussOut')
    };
    const expected = {synthIn:'Console8ChannelIn', synthOut:'Console8ChannelOut', drumIn:'Console8ChannelIn',
        drumOut:'Console8ChannelOut', subIn:'Console8SubIn', subOut:'Console8SubOut',
        bussIn:'Console8BussIn', bussOut:'Console8BussOut'};
    const states = Object.fromEntries(Object.entries(c.ids).map(([role, id]) => [role, c.state(id)]));
    for (const [role, state] of Object.entries(states))
        e2e.assert(state.processor === expected[role], `${role} reads back ${JSON.stringify(state)}`);
    const parameters = Object.fromEntries(Object.entries(c.ids).map(([role, id]) => [role, c.parameters(id)]));
    for (const role of ['synthOut', 'drumOut', 'subOut', 'bussOut'])
        e2e.assert(parameters[role].Fader === 0.5, `${role} Fader ${parameters[role].Fader}`);
    const levels = Object.values(parameters).flatMap(p => [p['Input Level'], p['Output Level']]);
    e2e.assert(new Set(levels).size === 1, `Consolidated levels differ: ${JSON.stringify(levels)}`);
    c.consolidatedLevel = levels[0];
    ({states, parameters});
}

// %% without console 8
{
    const c = globalThis.console8;
    c.wireTrack(c.synthTrack, [c.synthFx]);
    c.wireTrack(c.drumTrack, [c.drumFx]);
    c.wireMaster([]);
    c.off = c.level('off');
    c.off;
}

// %% channel stages only
{
    const c = globalThis.console8;
    c.wireTrack(c.synthTrack, [c.ids.synthIn, c.synthFx, c.ids.synthOut]);
    c.wireTrack(c.drumTrack, [c.ids.drumIn, c.drumFx, c.ids.drumOut]);
    c.channel = c.level('channel');
    c.channel;
}

// %% channel and sub stages
{
    const c = globalThis.console8;
    c.wireMaster([c.ids.subIn, c.ids.subOut]);
    c.sub = c.level('sub');
    c.sub;
}

// %% the whole console 8
{
    const c = globalThis.console8;
    c.wireMaster([c.ids.subIn, c.ids.subOut, c.ids.bussIn, c.ids.bussOut]);
    c.on = c.level('on');
    c.on;
}

// %% each track alone
{
    const c = globalThis.console8;
    c.mute(c.synthTrack, true);
    c.drumAlone = c.level('drum-alone');
    c.mute(c.synthTrack, false);
    c.mute(c.drumTrack, true);
    c.synthAlone = c.level('synth-alone');
    c.mute(c.drumTrack, false);
    for (const [name, level] of Object.entries({off:c.off, channel:c.channel, sub:c.sub, on:c.on,
        drumAlone:c.drumAlone, synthAlone:c.synthAlone}))
        e2e.assert(level.rms > 1e-3, `${name}: the master is silent: ${level.rms}`);
    ({drumAlone:c.drumAlone, synthAlone:c.synthAlone});
}

// %% wiring read back
{
    const c = globalThis.console8;
    const plugins = include('builtin/lib/plugins.js');
    const end = e => e.type === 'plugin' ? (e.nodeId === 'engine-output-analyser' ? 'analyser'
        : Object.keys(c.ids).find(role => c.ids[role] === e.instanceId)
            ?? (e.instanceId === c.synthFx || e.instanceId === c.drumFx ? 'fx' : 'instrument')) : e.type;
    const audio = trackId => c.edges(trackId).filter(e => e.busType === 'audio')
        .map(e => `${end(e.source)}:${e.source.busIndex}>${end(e.target)}:${e.target.busIndex}`).sort();
    const events = trackId => c.edges(trackId).filter(e => e.busType === 'event')
        .map(e => `${end(e.source)}>${end(e.target)}`).sort();
    const read = {synth:audio(e2e.trackId(c.synthTrack)), drum:audio(e2e.trackId(c.drumTrack)), master:audio(c.master),
        events:{synth:events(e2e.trackId(c.synthTrack)), drum:events(e2e.trackId(c.drumTrack)), master:events(c.master)}};
    const chain = role => [`instrument:0>${role}In:0`, `${role}In:0>fx:0`, `fx:0>${role}Out:0`, `${role}Out:0>graphOutput:0`];
    // An instrument's other output buses keep their own edges to the track output.
    const extra = list => list.filter(e => /^instrument:[1-9]/.test(e) || e === 'graphInput:0>instrument:0');
    const want = {
        synth:[...chain('synth'), ...extra(read.synth)].sort(),
        drum:[...chain('drum'), ...extra(read.drum)].sort(),
        master:['graphInput:0>subIn:0', 'subIn:0>subOut:0', 'subOut:0>bussIn:0', 'bussIn:0>bussOut:0', 'bussOut:0>analyser:0', 'analyser:0>graphOutput:0'].sort()
    };
    for (const key of ['synth', 'drum', 'master'])
        e2e.assert(e2e.same(read[key], want[key]), `${key} audio ${JSON.stringify(read[key])}`);
    // Only bus 0 of each track output feeds the Master chain; nothing else reaches the Master's output.
    e2e.assert(read.master.filter(e => /^graphInput/.test(e)).length === 1, 'A second Master input path');
    for (const key of ['synth', 'drum', 'master'])
        e2e.assert(read.events[key].every(e => !e.split('>').some(end => end in c.ids)),
            `${key}: an event edge touches Console 8: ${read.events[key]}`);
    const ports = id => __replCall('signalGraph.nodePorts', {instanceId:id});
    const bypassed = Object.keys(c.ids).filter(role => ports(c.ids[role]).bypassed);
    e2e.assert(bypassed.length === 0, `Bypassed: ${bypassed}`);
    const mix = track => __replCall('timeline.trackMix', {trackId:e2e.trackId(track)});
    const host = {synth:{volume:repl.track.volume(c.synthTrack), ...mix(c.synthTrack)},
        drum:{volume:repl.track.volume(c.drumTrack), ...mix(c.drumTrack)}};
    for (const track of Object.values(host))
        e2e.assert(track.volume === 1 && track.gain === 1 && !track.muted && !track.solo, `Host gain ${JSON.stringify(host)}`);
    globalThis.console8.read = read;
    ({read, host, instrument:{synth:plugins.instrumentOn(c.synthTrack), drum:plugins.instrumentOn(c.drumTrack)}});
}

// %% stage levels
{
    const c = globalThis.console8;
    const dB = x => Math.round(x * 100) / 100;
    // The same wiring measured again: how far two passes differ by themselves.
    const repeat = dB(c.level('on-again').dB - c.on.dB);
    const stages = {channel:dB(c.channel.dB - c.off.dB), sub:dB(c.sub.dB - c.channel.dB),
        buss:dB(c.on.dB - c.sub.dB), whole:dB(c.on.dB - c.off.dB)};
    // Each pair is unity for a signal this far below full scale; a doubled or missing path is 6 dB or more.
    for (const [stage, delta] of Object.entries(stages))
        e2e.assert(Math.abs(delta) < 3, `Console 8 ${stage} changes the level by ${delta} dB`);
    ({stages, repeat, off:dB(c.off.dB), on:dB(c.on.dB), drumAlone:dB(c.drumAlone.dB), synthAlone:dB(c.synthAlone.dB),
        consolidatedLevel:c.consolidatedLevel, hostGain:1});
}

// %% plan changes nothing
{
    const c = globalThis.console8;
    const before = c.snapshot();
    const plan = c.lib.plan(c.options);
    const off = c.lib.plan(c.options, false);
    c.sameSnapshot(before, c.snapshot(), 'plan');
    // The stages wired above are found where they are and in their roles.
    c.asPlanned(plan, 'plan of the wiring above');
    e2e.assert(plan.changes.create.length === 0 && plan.changes.dispose.length === 0, `changes ${JSON.stringify(plan.changes)}`);
    e2e.assert(e2e.same(c.stages(plan).sort((a, b) => a - b), Object.values(c.ids).sort((a, b) => a - b)), `stages ${c.stages(plan)}`);
    e2e.assert(plan.unity.issues.length === 0, `unity ${plan.unity.issues}`);
    e2e.assert(off.places.every(place => place.planned.every(name => !/^Console8/.test(name))), `off ${JSON.stringify(off.places)}`);
    ({planned:plan.places.map(p => p.planned), off:off.places.map(p => p.planned), unity:plan.unity});
}

// %% apply over the same stages changes nothing
{
    const c = globalThis.console8;
    const before = c.snapshot();
    c.asPlanned(c.lib.apply(c.options), 'apply');
    c.sameSnapshot(before, c.snapshot(), 'apply over applied stages');
    'unchanged';
}

// %% remove
{
    const c = globalThis.console8;
    const result = c.lib.remove(c.options);
    c.asPlanned(result, 'remove');
    e2e.assert(c.stages(result).length === 0, `stages left ${c.stages(result)}`);
    const held = new Set(repl.test.instances());
    e2e.assert(Object.values(c.ids).every(id => !held.has(id)), 'A stage instance is still held');
    e2e.assert(result.places.every(place => place.current.length === (place.master ? 0 : 1)), JSON.stringify(result.places));
    uapmd.sequencer.jumpPlayback(0);
    uapmd.sequencer.startPlayback();
    const level = c.level('removed');
    e2e.assert(level.rms > 1e-3, `Silent without Console 8: ${level.rms}`);
    ({places:result.places.map(p => p.current), dB:level.dB});
}

// %% apply matches the plan
{
    const c = globalThis.console8;
    const before = c.snapshot();
    const plan = c.lib.plan(c.options);
    c.sameSnapshot(before, c.snapshot(), 'plan');
    e2e.assert(plan.ready && plan.changes.create.length === 8, `plan ${JSON.stringify(plan.changes)}`);
    const result = c.lib.apply(c.options);
    c.asPlanned(result, 'apply');
    result.places.forEach((place, i) => e2e.assert(e2e.same(place.current, plan.places[i].planned),
        `${place.trackId}: ${JSON.stringify(place.current)}, planned ${JSON.stringify(plan.places[i].planned)}`));
    const stages = c.stages(result);
    e2e.assert(stages.length === 8 && repl.test.instances().length === before.instances.length + 8, `stages ${stages}`);
    // The Signal Flow names each stage by its role.
    for (const place of result.places)
        for (const [role, [id]] of Object.entries(place.present))
            e2e.assert(__replSignalPatches.get(id)?.selection?.label === c.options.stages[role], `${role}#${id} label`);
    const level = c.level('applied');
    e2e.assert(level.rms > 1e-3, `Silent with Console 8: ${level.rms}`);
    ({places:result.places.map(p => p.current), dB:level.dB});
}

// %% apply twice
{
    const c = globalThis.console8;
    const before = c.snapshot();
    c.asPlanned(c.lib.apply(c.options), 'apply again');
    c.sameSnapshot(before, c.snapshot(), 'apply twice');
    'unchanged';
}

// %% remove and apply again
{
    const c = globalThis.console8;
    const first = c.lib.plan(c.options);
    c.asPlanned(c.lib.remove(c.options), 'remove');
    const result = c.lib.apply(c.options);
    c.asPlanned(result, 'apply after remove');
    e2e.assert(c.stages(result).length === 8, `stages ${c.stages(result)}`);
    e2e.assert(e2e.same(result.places.map(p => p.current), first.places.map(p => p.current)), JSON.stringify(result.places));
    'reapplied';
}

// %% a failed apply leaves nothing
{
    const c = globalThis.console8;
    c.asPlanned(c.lib.remove(c.options), 'remove');
    const error = c.failingApply(c.failing, /Fader/);
    c.asPlanned(c.lib.apply(c.options), 'apply after the failure');
    ({error});
}

// %% the level matched without console 8
{
    const c = globalThis.console8;
    const volumes = () => c.options.tracks.map(track => repl.track.volume(track));
    const result = c.lib.match(c.options, 1);
    c.asPlanned(result, 'match');
    e2e.assert(volumes().every(v => v === 1) && result.unity.issues.length === 0, `on: ${volumes()} ${result.unity.issues}`);
    // Off with the volume measured, then on again: each recorded after the switch.
    c.asPlanned(c.lib.remove(c.options, result.level.dB), 'remove matched');
    const gain = Math.pow(10, result.level.dB / 20);
    e2e.assert(volumes().every(v => Math.abs(v - gain) < 1e-6), `off: ${volumes()}, not ${gain}`);
    const off = c.level('matched-off');
    c.asPlanned(c.lib.apply(c.options), 'apply matched');
    e2e.assert(volumes().every(v => v === 1), `on again: ${volumes()}`);
    const on = c.level('matched-on');
    e2e.assert(Math.abs(on.dB - off.dB) <= 1, `on ${on.dB} dB, off ${off.dB} dB`);
    ({measured:result.level, off:off.dB, on:on.dB, gain});
}

// %% the level matched against a louder console 8
{
    // Buss Out's fader above unity makes Console 8 louder than the song without it; the volume
    // that `match` measures must make up for that. Applying again leaves new stages at unity.
    const c = globalThis.console8;
    const [bussOut] = c.lib.plan(c.options).places[2].present.bussOut;
    const instance = uapmd.instance(bussOut);
    instance.setParameterValue(instance.getParameters().find(p => p.name === 'Fader').id, 0.8);
    const result = c.lib.match(c.options, 1);
    e2e.assert(result.level.dB > 2, `Console 8 with Fader 0.8: ${JSON.stringify(result.level)}`);
    c.lib.remove(c.options, result.level.dB);
    const off = c.level('louder-off');
    e2e.assert(Math.abs(result.level.on - off.dB) <= 1, `on ${result.level.on} dB, off ${off.dB} dB`);
    const applied = c.lib.apply(c.options);
    c.asPlanned(applied, 'apply after the louder one');
    e2e.assert(applied.unity.issues.length === 0, `unity ${applied.unity.issues}`);
    ({measured:result.level, off:off.dB});
}

// %% restorable helpers
{
    // What a saved project must bring back, without instance ids (a load makes new ones): each
    // place's signal and Console 8 stages by role, the processor each stage reads back, the
    // label the Signal Flow shows, every connection by the names of its ends, the tracks' volume.
    // `console8-reopen.js` reads the same in a new session.
    const c = globalThis.console8;
    c.offDb = -3;
    const dir = getGeneratedMidiPath().replace(/[\\/][^\\/]*$/, '');
    c.archives = {on:`${dir}/console8-e2e-on.uapmdz`, off:`${dir}/console8-e2e-off.uapmdz`};
    c.restorable = () => {
        const plan = c.lib.plan(c.options);
        const names = new Map(uapmd.sequencer.getTrackInfos().flatMap(t => t.nodes.map(n => [n.instanceId, n.displayName])));
        const nameOf = end => end.type !== 'plugin' ? end.type
            : end.nodeId === 'engine-output-analyser' ? 'analyser' : c.state(end.instanceId).processor ?? names.get(end.instanceId);
        const plain = name => name.replace(/#\d+$/, '');
        return {ready:plan.ready, reasons:plan.reasons, volumes:c.options.tracks.map(t => Math.round(repl.track.volume(t) * 1e5) / 1e5),
            stageIssues:plan.unity.issues.filter(i => !/^track /.test(i)).map(i => i.replace(/#\d+/, '')),
            places:plan.places.map(p => ({master:p.master === true, current:p.current.map(plain), planned:p.planned.map(plain),
                stages:Object.fromEntries(Object.entries(p.present).map(([role, ids]) =>
                    [role, ids.map(id => ({processor:c.state(id).processor, label:__replSignalPatches.get(id)?.selection?.label}))])),
                edges:(c.edges(p.trackId)).map(e => `${e.busType} ${nameOf(e.source)}:${e.source.busIndex}>${nameOf(e.target)}:${e.target.busIndex}`).sort()}))};
    };
    'restorable helpers';
}

// %% save the song
{
    // With Console 8 at unity, and without it at a volume that is not unity; loading the first
    // in this session must bring it back as it was saved.
    const c = globalThis.console8;
    const on = c.restorable();
    e2e.assert(on.ready && on.places.every(p => e2e.same(p.current, p.planned) && Object.keys(p.stages).length === (p.master ? 4 : 2)),
        `on ${JSON.stringify(on)}`);
    repl.project.saveArchive(c.archives.on);
    c.lib.remove(c.options, c.offDb);
    const off = c.restorable();
    e2e.assert(off.places.every(p => Object.keys(p.stages).length === 0) && off.volumes.every(v => v !== 1), `off ${JSON.stringify(off)}`);
    repl.project.saveArchive(c.archives.off);
    repl.project.load(c.archives.on);
    const loaded = c.restorable();
    e2e.assert(e2e.same(loaded, on), `loaded ${JSON.stringify(loaded)}, saved ${JSON.stringify(on)}`);
    // `console8-reopen` compares a new session's load with this value.
    ({on, off});
}

// %% the snippet runs
{
    const c = globalThis.console8;
    include('builtin/try-console8.js');
    const first = repl.test.instances().slice().sort((a, b) => a - b);
    include('builtin/try-console8.js');
    const second = repl.test.instances().slice().sort((a, b) => a - b);
    // Measuring the level takes Console 8 off and puts new stages on: the number stays.
    e2e.assert(first.length === second.length, `A second run changed the instances: ${first} ${second}`);
    // Whatever the snippet puts on its tracks, its last cell leaves them as its plan says.
    c.asPlanned(c.lib.plan(globalThis.tryConsole8), 'the snippet');
    uapmd.sequencer.stopPlayback();
    'ran twice';
}
