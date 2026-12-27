// Airwindows Console 8 as one shared submix: on each of `options.tracks` the Channel stages
// around the track's effects, and in the Master the Sub stages where the tracks meet and the
// Buss stages around the Master's effects. Loading only defines functions.
// options: {format, plugin, tracks:[track numbers], stages:{channelIn, channelOut, subIn,
// subOut, bussIn, bussOut} (names in the effect catalog), unity:{parameter name: value at
// which a stage passes its signal at 0 dB}}.
(() => {
    const plugins = include('builtin/lib/plugins.js');
    const tracks = include('builtin/lib/tracks.js');
    const timeline = uapmd.timeline;
    const sequencer = uapmd.sequencer;
    const roles = ['channelIn', 'channelOut', 'subIn', 'subOut', 'bussIn', 'bussOut'];
    const trackRoles = ['channelIn', 'channelOut'];
    const masterRoles = ['subIn', 'subOut', 'bussIn', 'bussOut'];
    const analyserNode = 'engine-output-analyser';
    const input = bus => ({type:'graphInput', instanceId:-1, nodeId:'', busIndex:bus});
    const output = bus => ({type:'graphOutput', instanceId:-1, nodeId:'', busIndex:bus});
    const analyser = {type:'plugin', instanceId:-1, nodeId:analyserNode, busIndex:0};
    // A loaded project names the graph's own ends (`graph:input`), which a new one leaves empty.
    const endKey = end => [end.type, end.type === 'plugin' ? end.nodeId || String(end.instanceId) : '', end.busIndex].join(':');
    const edgeKey = edge => JSON.stringify([edge.busType, endKey(edge.source), endKey(edge.target)]);
    const edgeText = edge => `${endKey(edge.source)}>${endKey(edge.target)}`;
    const check = result => {
        if (!result.success) throw new Error(result.error);
        return result;
    };

    // The track's connections, or null while it is not a DAG (reading one would convert it).
    function edgesOf(trackId) {
        const graph = timeline.getTrackGraphConnections(trackId);
        return graph.success ? graph.connections : null;
    }

    function sync(trackId, wanted) {
        const want = new Set(wanted.map(edgeKey));
        const current = check(timeline.getTrackGraphConnections(trackId)).connections;
        const have = new Set(current.map(edgeKey));
        for (const edge of current)
            if (!want.has(edgeKey(edge))) check(timeline.disconnectTrackGraphConnection(trackId, edge.id));
        for (const edge of wanted)
            if (!have.has(edgeKey(edge))) check(timeline.connectTrackGraph(trackId, edge.busType, edge.source, edge.target));
    }

    // Bus 0 audio from `from` through `chain` (instance ids) to `to`.
    function series(from, chain, to) {
        const ends = [from, ...chain.map(id => plugins.pluginEnd(id)), to];
        return ends.slice(1).map((target, i) => ({busType:'audio', source:ends[i], target}));
    }

    // The processor a Consolidated instance runs, from its saved state; undefined for others.
    function processorOf(instanceId) {
        const hex = repl.test.pluginState(instanceId);
        let text = '';
        for (let i = 0; i + 1 < hex.length; i += 2) {
            const code = parseInt(hex.substr(i, 2), 16);
            text += code >= 32 && code < 127 ? String.fromCharCode(code) : ' ';
        }
        return (/\bcurrentProcessorName="([^"]*)"/.exec(text) || [])[1];
    }

    // The instances the host holds outside every track: the Master's, in the order they were made.
    function masterInstances() {
        const onTracks = new Set(sequencer.getTrackInfos().flatMap(t => t.nodes.map(n => n.instanceId)));
        return repl.test.instances().filter(id => !onTracks.has(id)).sort((a, b) => a - b);
    }

    // Bus 0 audio followed from `start` while one connection leads on, until `stop(end)`.
    // {chain, edges, end, problem}: the plugins passed, the connections taken, where it ended.
    function walk(edges, start, stop) {
        const audio = edges.filter(e => e.busType === 'audio');
        const chain = [], taken = [];
        for (let at = start; ;) {
            const next = audio.filter(e => endKey(e.source) === endKey(at));
            if (next.length !== 1) return {chain, edges:taken, problem:`${next.length} audio connections leave ${endKey(at)}`};
            const target = next[0].target;
            taken.push(next[0]);
            if (stop(target)) return {chain, edges:taken, end:target};
            if (target.type !== 'plugin' || target.busIndex !== 0 || chain.includes(target.instanceId))
                return {chain, edges:taken, problem:`the signal reaches ${endKey(target)}`};
            chain.push(target.instanceId);
            at = target;
        }
    }

    const nameOf = (id, nodes) => `${nodes.find(n => n.instanceId === id)?.displayName ?? 'plugin'}#${id}`;

    // One place Console 8 goes: a track (its Channel stages) or the Master (Sub and Buss).
    // `chain` is its bus 0 signal in order, `effects` that without Console 8, `present` the
    // Console 8 instances on it by role, `kept` its connections that stay as they are, `tail`
    // where its chain ends.
    function readPlace(place, options, entry, reasons) {
        const master = place.master === true;
        const where = master ? 'the Master' : `track ${place.track}`;
        const trackId = master ? timeline.getMasterTrackId() : tracks.idOf(place.track);
        const nodes = master ? [] : tracks.info(place.track).nodes;
        const edges = edgesOf(trackId);
        const candidates = master ? masterInstances() : nodes.filter(n => n.instanceId >= 0
            && n.format === entry?.format && n.pluginId === entry?.pluginId).map(n => n.instanceId);
        const present = {};
        for (const id of candidates) {
            const role = roles.find(r => options.stages[r] === processorOf(id));
            if (!role) continue;
            if ((master ? masterRoles : trackRoles).includes(role)) (present[role] ??= []).push(id);
            else reasons.push(`${options.stages[role]}#${id} is on ${where}`);
        }
        const console8 = new Set(Object.values(present).flat());
        let chain = [], instrument = -1, kept = [], tail = output(0), side = [];
        // Audio off the chain: into another input of a plugin on it (a side chain, which stays
        // as it is), or a path that would pass Console 8 by.
        const stray = (taken, allowed) => {
            const keys = new Set(taken.map(edgeKey));
            const other = edges.filter(e => e.busType === 'audio' && !keys.has(edgeKey(e)) && !allowed(e));
            const into = e => e.target.type === 'plugin' && e.target.busIndex !== 0 && chain.includes(e.target.instanceId)
                && (e.source.type !== 'plugin' || e.source.instanceId === instrument || chain.includes(e.source.instanceId));
            side = other.filter(into).map(edgeText);
            const bypass = other.filter(e => !into(e));
            if (bypass.length) reasons.push(`${where}: other audio paths ${bypass.map(edgeText).join(', ')}`);
        };
        if (edges === null) {
            // A graph that is not a DAG plays its plugins in order; converting it keeps that.
            const ids = master ? candidates : nodes.filter(n => n.isPlugin && n.instanceId >= 0).map(n => n.instanceId);
            if (!master) instrument = ids.shift() ?? -1;
            chain = ids;
        } else if (master) {
            const read = walk(edges, input(0), end => end.nodeId === analyserNode || end.type === 'graphOutput');
            chain = read.chain;
            let after = [];
            if (read.problem) reasons.push(`${where}: ${read.problem}`);
            else if (read.end.nodeId === analyserNode) {
                tail = analyser;
                after = edges.filter(e => e.busType === 'audio' && e.source.nodeId === analyserNode);
                if (after.length !== 1 || after[0].target.type !== 'graphOutput' || after[0].target.busIndex !== 0)
                    reasons.push(`${where}: the analyser does not feed output 0 alone`);
            } else if (read.end.busIndex !== 0) reasons.push(`${where}: the signal reaches output ${read.end.busIndex}`);
            stray([...read.edges, ...after], () => false);
            const taken = new Set(read.edges.map(edgeKey));
            kept = edges.filter(e => !taken.has(edgeKey(e)));
        } else {
            const from = edges.find(e => e.busType === 'event' && e.source.type === 'graphInput' && e.target.type === 'plugin')
                || edges.find(e => e.busType === 'audio' && e.source.type === 'graphInput' && e.target.type === 'plugin');
            instrument = from ? from.target.instanceId : -1;
            if (instrument < 0) reasons.push(`${where} has no instrument`);
            else {
                const read = walk(edges, plugins.pluginEnd(instrument), end => end.type === 'graphOutput');
                chain = read.chain;
                if (read.problem) reasons.push(`${where}: ${read.problem}`);
                else if (read.end.busIndex !== 0) reasons.push(`${where}: the signal reaches output ${read.end.busIndex}`);
                // The instrument's own input stays; any other audio would pass Console 8 by.
                stray(read.edges, e => e.target.type === 'plugin' && e.target.instanceId === instrument);
                const taken = new Set(read.edges.map(edgeKey));
                kept = edges.filter(e => !taken.has(edgeKey(e)));
            }
        }
        const roleOf = id => roles.find(r => present[r]?.includes(id));
        return {...place, master, where, trackId, dag:edges !== null, nodes, instrument, chain,
            effects:chain.filter(id => !console8.has(id)), present, kept, tail, side,
            current:chain.map(id => console8.has(id) ? options.stages[roleOf(id)] : nameOf(id, nodes))};
    }

    // The signal `apply` (`on`) or `remove` makes of the place, Console 8 stages by name.
    function planned(place, names, on) {
        const effects = place.effects.map(id => nameOf(id, place.nodes));
        if (!on) return effects;
        return place.master ? [names.subIn, names.subOut, names.bussIn, ...effects, names.bussOut]
            : [names.channelIn, ...effects, names.channelOut];
    }

    function read(options, on) {
        if (!Array.isArray(options.tracks) || options.tracks.length === 0 || new Set(options.tracks).size !== options.tracks.length)
            throw new Error('Console 8 needs distinct track numbers');
        options.tracks.forEach(track => tracks.info(track));
        const reasons = [];
        const names = Object.fromEntries(roles.map(r => [r, options.stages[r]]));
        let entry = null;
        try { entry = plugins.catalogEntry(options.format, options.plugin); }
        catch (error) { reasons.push(error.message); }
        const effects = repl.catalogEffects();
        const catalog = {};
        for (const role of roles) {
            catalog[role] = effects.find(e => e.format === options.format && e.plugin === options.plugin && e.value === names[role]);
            if (!catalog[role]) reasons.push(`No ${names[role]} of ${options.plugin} in the effect catalog`);
        }
        const places = [...options.tracks.map(track => ({track})), {master:true}]
            .map(place => readPlace(place, options, entry, reasons));
        for (const place of places) place.planned = planned(place, names, on);
        return {reasons, names, catalog, places};
    }

    // Where a stage's parameters differ from `unity`.
    function offUnity(id, unity) {
        const instance = uapmd.instance(id);
        const parameters = instance.getParameters();
        return Object.entries(unity).flatMap(([name, value]) => {
            const found = parameters.find(p => p.name === name);
            const actual = found && instance.getParameterValue(found.id);
            return found && Math.abs(actual - value) > 1e-4 ? [`${name} ${actual}, not ${value}`] : [];
        });
    }

    // The plan, without changing anything: each place's signal now (`current`) and as Console 8
    // on (or off, `on` false) would make it (`planned`), the unity conditions with what breaks
    // them, the instances that would come and go, and why it cannot be made (`reasons`).
    function plan(options, on = true) {
        const state = read(options, on);
        const host = state.places.filter(p => !p.master).map(p => {
            const mix = __replCall('timeline.trackMix', {trackId:p.trackId});
            return {track:p.track, volume:repl.track.volume(p.track), gain:mix.gain, muted:mix.muted, solo:mix.solo};
        });
        const issues = host.filter(h => h.volume !== 1 || h.gain !== 1 || h.muted || h.solo)
            .map(h => `track ${h.track}: ${JSON.stringify(h)}`);
        const stages = state.places.flatMap(p => Object.entries(p.present)
            .flatMap(([role, ids]) => ids.map(id => ({id, name:state.names[role]}))));
        for (const {id, name} of stages) {
            if (__replCall('signalGraph.nodePorts', {instanceId:id})?.bypassed) issues.push(`${name}#${id} is bypassed; apply turns it on`);
            for (const off of offUnity(id, options.unity)) issues.push(`${name}#${id}: ${off}`);
        }
        const missing = p => (p.master ? masterRoles : trackRoles).filter(r => !p.present[r]?.length)
            .map(r => `${p.where}: ${state.names[r]}`);
        return {ready:state.reasons.length === 0, reasons:state.reasons, console8:on,
            places:state.places.map(p => ({
                ...(p.master ? {master:true} : {track:p.track, instrument:nameOf(p.instrument, p.nodes)}),
                trackId:p.trackId, dag:p.dag, effects:p.effects.map(id => nameOf(id, p.nodes)),
                present:p.present, current:p.current, planned:p.planned, sideInputs:p.side})),
            unity:{parameters:{...options.unity}, host, issues},
            changes:{create:on ? state.places.flatMap(missing) : [],
                dispose:on ? state.places.flatMap(p => Object.values(p.present).flatMap(ids => ids.slice(1)))
                    : stages.map(s => s.id),
                dag:state.places.filter(p => !p.dag && touched(p, on)).map(p => p.trackId)}};
    }

    // Whether apply (`on`) or remove changes the place: remove leaves one without stages alone.
    const touched = (place, on) => on || Object.keys(place.present).length > 0;

    function wait(read, done) {
        const deadline = Date.now() + 10000;
        for (let result = read(); ; result = read()) {
            if (done(result)) return result;
            if (Date.now() >= deadline) throw new Error('Console 8: the graph did not settle');
            repl.processEvents();
        }
    }
    const settled = () => wait(() => __replCall('signalGraph.pendingPluginMutations', {}), busy => !busy);
    function finish(job) {
        const result = wait(() => uapmd.mutations.getJob(job.jobId), r => r.state !== 'running' && r.state !== 'pending');
        uapmd.mutations.clearJob(job.jobId);
        if (result.state !== 'completed' || result.result?.success === false)
            throw new Error(result.error || result.result?.error || 'Console 8: the change did not complete');
    }

    // Changes the places in one undo step; a failure takes every change back.
    function change(description, state, body) {
        const before = state.places.map(p => ({trackId:p.trackId, graph:timeline.getTrackGraphConnections(p.trackId)}));
        check(sequencer.beginCompound(description));
        try {
            body();
            settled();
            finish(sequencer.endCompound());
        } catch (error) {
            try {
                settled();
                finish(sequencer.cancelCompound());
                // Edits of a DAG made outside the undo history come back by hand.
                for (const {trackId, graph} of before) if (graph.success) sync(trackId, graph.connections);
            } catch (rollback) {
                throw new Error(error.message + '\nConsole 8 rollback: ' + rollback.message);
            }
            throw error;
        }
    }

    // The places `on` changes, each a DAG now and read again: its effects must be as planned.
    function convert(options, state, on) {
        const places = state.places.filter(p => touched(p, on));
        for (const place of places) {
            if (!place.dag && !timeline.ensureDagGraph(place.trackId))
                throw new Error(`${place.trackId} cannot take edited connections`);
        }
        const fresh = read(options, on);
        if (fresh.reasons.length) throw new Error('Console 8: ' + fresh.reasons.join('\n'));
        return fresh.places.filter(p => places.some(q => q.trackId === p.trackId)).map(place => {
            const planned = state.places.find(p => p.trackId === place.trackId).planned;
            if (JSON.stringify(place.planned) !== JSON.stringify(planned))
                throw new Error(`${place.where} changed: ${JSON.stringify(place.planned)}, planned ${JSON.stringify(planned)}`);
            return place;
        });
    }

    // The place's signal through `stages` (by role) and its effects.
    function wire(place, stages) {
        const chain = place.master ? [stages.subIn, stages.subOut, stages.bussIn, ...place.effects, stages.bussOut]
            : [stages.channelIn, ...place.effects, stages.channelOut];
        const head = place.master ? input(0) : plugins.pluginEnd(place.instrument);
        sync(place.trackId, [...place.kept, ...series(head, chain.filter(id => id !== undefined), place.tail)]);
    }

    function verify(options, state, on) {
        const after = read(options, on);
        if (after.reasons.length) throw new Error('Console 8: ' + after.reasons.join('\n'));
        after.places.forEach((place, i) => {
            const planned = state.places[i].planned;
            if (JSON.stringify(place.current) !== JSON.stringify(planned))
                throw new Error(`Console 8: ${place.where} reads back ${JSON.stringify(place.current)}, planned ${JSON.stringify(planned)}`);
        });
    }

    // A stage picked by its name in the catalog, outside the place's signal until wired; it
    // must run its processor at unity.
    function create(place, fx, unity) {
        const before = check(timeline.getTrackGraphConnections(place.trackId)).connections;
        const id = uapmd.instancing.create(fx.format, fx.pluginId, place.trackId);
        if (id < 0) throw new Error(`Could not create ${fx.value}`);
        // A plugin created on a DAG may join its tail by itself.
        sync(place.trackId, before);
        // Consolidated swaps its processor on loading a state while the audio thread may be in
        // it, and faults: the stage is left out of processing (bypassed) until `apply` turns it on.
        sequencer.setPluginBypassed(id, true);
        plugins.audioBlocks(2)();
        const file = repl.effectState({format:fx.format, pluginId:fx.pluginId, preset:fx.preset, value:fx.value, instance:id, created:true});
        if (file !== null) plugins.loadState(id, file, fx.value);
        else plugins.rememberPatch(id, fx.value);
        const processor = processorOf(id);
        if (processor !== fx.value) throw new Error(`${fx.value}#${id} runs ${processor}`);
        const off = offUnity(id, unity);
        if (off.length) throw new Error(`${fx.value}#${id}: ${off.join(', ')}`);
        return id;
    }

    // The tracks' volume as the linear gain of `dB`.
    function setVolumes(options, dB) {
        for (const track of options.tracks) repl.track.setVolume(track, Math.pow(10, dB / 20));
    }

    // Console 8 on the places as `plan` shows it, the tracks' volume back at unity. The stages
    // already there are kept as they are (`plan` lists where they are off unity), one of each;
    // nothing is doubled.
    function apply(options) {
        const state = read(options, true);
        if (state.reasons.length) throw new Error('Console 8 cannot be applied:\n' + state.reasons.join('\n'));
        change('Apply Console 8', state, () => {
            for (const place of convert(options, state, true)) {
                const stages = {};
                for (const role of place.master ? masterRoles : trackRoles) {
                    const [id, ...extra] = place.present[role] ?? [];
                    for (const other of extra) uapmd.instance(other).dispose();
                    stages[role] = id ?? create(place, state.catalog[role], options.unity);
                    // The Signal Flow names the stage by its role.
                    if (id !== undefined) plugins.rememberPatch(id, state.names[role]);
                    sequencer.setPluginBypassed(stages[role], false);
                }
                settled();
                wire(place, stages);
            }
            verify(options, state, true);
        });
        setVolumes(options, 0);
        return plan(options, true);
    }

    // Console 8 taken off the places: each signal as it was without the stages, the tracks'
    // volume at `dB` (what `match` measured, to sound as loud as with Console 8).
    function remove(options, dB = 0) {
        if (!Number.isFinite(dB)) throw new Error(`Console 8: a volume of ${dB} dB`);
        const state = read(options, false);
        if (state.reasons.length) throw new Error('Console 8 cannot be removed:\n' + state.reasons.join('\n'));
        if (state.places.some(p => touched(p, false))) {
            change('Remove Console 8', state, () => {
                for (const place of convert(options, state, false)) {
                    wire(place, {});
                    for (const id of Object.values(place.present).flat()) uapmd.instance(id).dispose();
                    settled();
                    // Removing a plugin may chain its neighbours again by itself.
                    wire(place, {});
                }
                verify(options, state, false);
            });
        }
        setVolumes(options, dB);
        return plan(options, false);
    }

    // The master's RMS in dB over `passes` passes of the playing loop, recorded from now on;
    // the first half second is left out, where a change of the graph and the recording settle.
    function level(name, passes) {
        const {isPlaying, loopEnabled, loopStartSamples, loopEndSamples} = timeline.getState();
        if (!isPlaying || !loopEnabled) throw new Error('Console 8: play a loop to measure its level');
        const rate = sequencer.getSampleRate();
        const block = Math.round((loopEndSamples - loopStartSamples) / 20);
        const skip = Math.ceil(rate / 2 / block), count = 20 * passes;
        const path = `debug-buffers/console8-${name}.wav`;
        repl.test.recordWav(path);
        try {
            // Half a second more: the recording can start a few blocks late.
            const until = Date.now() + ((skip + count) * block / rate + 0.5) * 1000;
            while (Date.now() < until) repl.processEvents();
        } finally {
            repl.test.stopWav();
        }
        const blocks = repl.test.wavLevels(path, block);
        if (blocks.length < skip + count) throw new Error(`Console 8: ${blocks.length} blocks of ${name} recorded`);
        const pass = blocks.slice(skip, skip + count);
        const rms = Math.sqrt(pass.reduce((sum, value) => sum + value * value, 0) / pass.length);
        if (!(rms > 1e-4)) throw new Error(`Console 8: the master is silent (${name})`);
        return 20 * Math.log10(rms);
    }

    // Console 8 applied, its level measured once against Console 8 off over the same `passes`
    // of the playing loop. `dB` is the volume `remove(options, dB)` gives the tracks to sound
    // as loud as with Console 8; the value stays fixed while the loop plays.
    function match(options, passes) {
        if (!(Number.isInteger(passes) && passes > 0)) throw new Error('Console 8: measure whole passes of the loop');
        apply(options);
        const on = level('on', passes);
        remove(options);
        const off = level('off', passes);
        const result = apply(options);
        return {...result, level:{on, off, dB:on - off}};
    }

    return {plan, apply, remove, match};
})();
