// The user's evolve flow: try-evolving-sequencer plays and switches sounds, and
// try-end-evolve leaves nothing behind. Snippet music is not asserted, nor silences
// on the way (ADR 0043); the snippet's own plugins are narrowed, only to force a
// switch kind.
// %% helpers
{
    const silentPeak = 1e-4;
    const runSnippet = name => {
        const source = __replCall('snippet.source', {name:'builtin/' + name + '.js'});
        for (const cell of source.split(/^\/\/ %%.*$/m).filter(c => c.trim())) (0, eval)(cell);
    };
    const run = {
        silentPeak, runSnippet,
        switches:[], seen:new Set(), attached:[], engaged:[], states:[],
        // The scatter's fully heard slot and its changes, as {from, to} slots and plugins.
        scatter:{heard:undefined, switches:[]},
        startedAt:undefined, samples:0,
        // Samples the master output and the slots until `done()` or `ms` passes.
        watch(done, ms) {
            const end = Date.now() + ms;
            while (!done() && Date.now() < end) {
                const now = Date.now();
                const {peak, finite} = repl.test.observe();
                e2e.assert(finite, 'Non-finite master output');
                ++run.samples;
                if (peak > silentPeak && run.startedAt === undefined) run.startedAt = now;
                const status = __replCall('evolve.status', {});
                status.forEach(slot => { if (slot.instanceId >= 0) run.seen.add(slot.instanceId); });
                const scatter = globalThis.evolvePool.groups[1].buffers.map(b => b.slot);
                const heard = scatter.find(index => status[index].state === 3 && status[index].gain === 1);
                if (heard !== undefined && heard !== run.scatter.heard) {
                    if (run.scatter.heard !== undefined) run.scatter.switches.push({from:run.scatter.heard, to:heard,
                        fromPlugin:status[run.scatter.heard].pluginId, toPlugin:status[heard].pluginId});
                    run.scatter.heard = heard;
                }
                globalThis.evolvePool.buffers.forEach(({slot:index}) => {
                    const slot = status[index];
                    // A slot is engaged: Ready (or a state the poll missed) becomes Active.
                    if (slot.state === 3 && run.states[index] !== 3 && run.states[index] !== 4)
                        run.engaged[index] = {slot:index, pluginId:slot.pluginId, instance:slot.instance, at:now,
                            previous:run.attached[index]};
                    // It switches only once fully heard; a slot retired for a deadline miss never is.
                    // The kind is compared with what the slot held before this load, heard or not,
                    // because that is what decides between reusing the instance and a spare.
                    const next = run.engaged[index];
                    if (next && slot.state === 3 && slot.gain === 1) {
                        const {previous, ...engaged} = next;
                        if (previous) run.switches.push({...engaged, sameKind:previous.pluginId === next.pluginId,
                            sameInstance:previous.instance === next.instance, from:previous.pluginId});
                        run.engaged[index] = undefined;
                    }
                    // Outside Ready and Active the slot still holds the instance it last loaded.
                    if (slot.state !== 2 && slot.state !== 3 && slot.pluginId)
                        run.attached[index] = {pluginId:slot.pluginId, instance:slot.instance};
                    run.states[index] = slot.state;
                });
                e2e.wait(25);
            }
            return done();
        },
        // Every later request draws only the patches of `plugins`; the snippet stays as written.
        only(plugins) {
            const entries = plugins.map(plugin => include('builtin/lib/plugins.js').catalogEntry('CLAP', plugin));
            const catalog = run.catalog || (run.catalog = repl.patchCatalog);
            repl.patchCatalog = options => catalog(options)
                .filter(p => entries.some(e => p.format === e.format && p.pluginId === e.pluginId));
            return entries.map(e => e.pluginId);
        },
        restoreCatalog() { if (run.catalog) repl.patchCatalog = run.catalog; delete run.catalog; },
        // Switches since switch number `from` into one of `pluginIds`, of the same kind or another.
        count: (from, pluginIds, same) => run.switches.slice(from)
            .filter(s => pluginIds.includes(s.pluginId) && s.sameKind === same).length,
        summary: () => ({switches:run.switches.map(s => ({slot:s.slot, from:s.from, to:s.pluginId, sameInstance:s.sameInstance})),
            scatter:run.scatter.switches, samples:run.samples, sounded:run.startedAt !== undefined,
            status:__replCall('evolve.status', {}),
            buffers:globalThis.evolvePool && globalThis.evolvePool.groups.flatMap(g => g.buffers).map(b => ({slot:b.slot, status:b.status,
                sound:b.sound && b.sound.patch, request:b.request, remaining:b.remaining}))})
    };
    globalThis.evolveRun = run;
}

// %% try-evolving-sequencer sounds and switches twice
{
    const run = evolveRun;
    run.instancesBefore = repl.test.instances();
    run.runSnippet('try-evolving-sequencer');
    run.trackIds = [...globalThis.evolveMode.trackIds];
    // The snippet's plugins as the user wrote them; the switch cells split these, not fixed names.
    run.plugins = JSON.parse(globalThis.evolveMode.slots).map(s => s.plugin);
    e2e.assert(run.watch(() => run.switches.length >= 2, 60000), 'try-evolving-sequencer did not switch twice: ' + JSON.stringify(run.summary()));
    e2e.assert(run.startedAt !== undefined, 'try-evolving-sequencer never sounded');
    const held = repl.test.instances();
    e2e.assert([...run.seen].every(id => held.includes(id)), 'The host does not list the evolve instances');
    run.summary()
}

// %% the scatter switches its sound through evolve and the Timeline names it
{
    const run = evolveRun;
    e2e.assert(run.watch(() => run.scatter.switches.length >= 1, 60000), 'The scatter did not switch: ' + JSON.stringify(run.summary()));
    const source = String.fromCharCode(...repl.file.read(repl.sourceRoot() + '/src/timeline-read.js'));
    const shown = (0, eval)(source).evolve;
    const tracks = globalThis.evolvePool.groups[1].buffers.map(b => b.track);
    const named = shown.filter(s => tracks.includes(s.track) && s.plugin && s.patch);
    e2e.assert(named.length >= 1, 'The Timeline does not name a scatter sound: ' + JSON.stringify(shown));
    ({scatter:run.scatter.switches, shown})
}

// %% the same kind reloads state on its own instance
{
    const run = evolveRun;
    const from = run.switches.length;
    const first = run.only([run.plugins[0]]);
    try { e2e.assert(run.watch(() => run.count(from, first, true) >= 1, 60000), 'No same-kind switch: ' + JSON.stringify(run.summary())); }
    finally { run.restoreCatalog(); }
    run.summary()
}

// %% another kind swaps the instance
{
    const run = evolveRun;
    const from = run.switches.length;
    // All but the previous cell's plugin, so that a slot skipped for a deadline miss can move on.
    e2e.assert(run.plugins.length >= 2, 'try-evolving-sequencer has one plugin, so no other kind: ' + JSON.stringify(run.plugins));
    const others = run.only(run.plugins.slice(1));
    try { e2e.assert(run.watch(() => run.count(from, others, false) >= 1, 60000), 'No kind change: ' + JSON.stringify(run.summary())); }
    finally { run.restoreCatalog(); }
    for (const s of run.switches) e2e.assert(s.sameKind === s.sameInstance,
        'A same-kind switch replaced its instance, or another kind kept it: ' + JSON.stringify(s));
    run.summary()
}

// %% try-end-evolve leaves no dedicated track or instance
{
    const run = evolveRun;
    run.runSnippet('try-end-evolve');
    e2e.assert(!globalThis.evolveMode, 'evolve mode is still on');
    const left = uapmd.sequencer.getTrackInfos().filter(t => run.trackIds.includes(t.trackId));
    e2e.assert(left.length === 0, 'Dedicated tracks remain: ' + JSON.stringify(left));
    let closed = false;
    try { __replCall('evolve.status', {}); } catch (error) { closed = true; }
    e2e.assert(closed, 'evolve is still open');
    const remaining = () => repl.test.instances().filter(id => run.seen.has(id));
    e2e.assert(e2e.waitFor(() => remaining().length === 0, 5000), 'evolve instances remain: ' + JSON.stringify(remaining()));
    delete globalThis.evolveRun;
    ({seen:[...run.seen], before:run.instancesBefore, after:repl.test.instances()})
}
