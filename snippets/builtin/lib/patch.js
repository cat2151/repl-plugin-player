// Select a plugin by the name the user reads and a patch by its path in the player's catalog,
// or take patches from the player's browser. Loading only defines functions.
(() => {
    const plugins = include('builtin/lib/plugins.js');
    const loadState = plugins.loadState;
    const tracks = include('builtin/lib/tracks.js');
    const pluginEnd = instanceId => plugins.pluginEnd(instanceId);

    // Wires `next` where `previous` was: the track's input reaches it, and it
    // feeds what `previous` fed (the track's effects, or the output). Every
    // connection is laid again, because a plugin created on the track joins
    // the chain behind its effects. Other connections stay as `before` had them.
    function wireInstead(trackIndex, previous, next, before) {
        const trackId = tracks.idOf(trackIndex);
        for (const c of plugins.connectionsOf(trackIndex)) {
            const result = uapmd.timeline.disconnectTrackGraphConnection(trackId, c.id);
            if (!result.success) throw new Error(result.error);
        }
        const wanted = new Map();
        const end = e => e.type === 'plugin' && e.instanceId === previous ? pluginEnd(next)
            : {type:e.type, instanceId:e.instanceId, nodeId:e.nodeId || '', busIndex:e.busIndex};
        const add = (busType, source, target) =>
            wanted.set(JSON.stringify([busType, source, target]), [busType, source, target]);
        add('event', end({type:'graphInput', instanceId:-1, busIndex:0}), pluginEnd(next));
        add('audio', end({type:'graphInput', instanceId:-1, busIndex:0}), pluginEnd(next));
        // Only the main output of `previous` carries over; `next` may lack its other buses.
        const carried = before.filter(c => !(c.source.instanceId === previous && c.source.busIndex !== 0));
        for (const c of carried) add(c.busType, end(c.source), end(c.target));
        if (!before.some(c => c.busType === 'audio' && c.source.instanceId === previous))
            add('audio', pluginEnd(next), end({type:'graphOutput', instanceId:-1, busIndex:0}));
        for (const [busType, source, target] of wanted.values()) {
            const result = uapmd.timeline.connectTrackGraph(trackId, busType, source, target);
            if (!result.success) throw new Error(result.error);
        }
    }

    // Whether the track's instrument `previous` is of the plugin `entry`.
    function reusable(trackIndex, previous, entry) {
        const node = tracks.info(trackIndex).nodes.find(n => n.instanceId === previous);
        return node !== undefined && node.format === entry.format && node.pluginId === entry.pluginId;
    }

    function instrumentFor(trackIndex, entry, reuseOnly = false) {
        const before = plugins.connectionsOf(trackIndex);
        const previous = plugins.instrumentOn(trackIndex);
        if (reusable(trackIndex, previous, entry)) return previous;
        if (reuseOnly) throw new Error('Prepared plugin instance is missing: ' + entry.pluginId);
        const next = uapmd.instancing.create(entry.format, entry.pluginId, tracks.idOf(trackIndex));
        if (next < 0) throw new Error(repl.text('snippet_02'));
        wireInstead(trackIndex, previous, next, before);
        if (previous >= 0 && repl.scope.target() === previous) repl.scope.setTarget(next);
        if (previous >= 0) {
            uapmd.instance(previous).dispose();
        }
        return next;
    }

    // options.wholeFor, the name of the snippet: a sforzando patch reads its samples whole
    // before it plays, for a render faster than realtime, and they stay read until another
    // snippet is picked. useSelected takes it too.
    const use = options => __replPatchSelect('use', {plugin:options.plugin ?? options.pluginId, patch:options.patch},
        () => put(options));

    function put(options) {
        const trackIndex = options.track;
        if (!Number.isInteger(trackIndex)) throw new Error(repl.text('patch_use_02'));
        tracks.info(trackIndex);
        const entry = options.pluginId === undefined ? plugins.catalogEntry(options.format, options.plugin)
            : Array.from({length:uapmd.catalog.getCount()}, (_, i) => uapmd.catalog.getPluginAt(i))
                .find(p => p.format === options.format && p.pluginId === options.pluginId);
        if (!entry) throw new Error('Catalog plugin is not installed: ' + options.pluginId);
        const previous = plugins.instrumentOn(trackIndex);
        // A patch that cannot be restored fails before an instance is created.
        if (options.patch !== undefined && !reusable(trackIndex, previous, entry)) plugins.checkPatch(entry, options.patch);
        const instanceId = instrumentFor(trackIndex, entry, options.reuseOnly);
        if (options.patch !== undefined) plugins.loadPatch(instanceId, instanceId !== previous, entry, options.patch, options.wholeFor);
        uapmd.sequencer.setPluginBypassed(instanceId, false);
        return {instanceId, trackIndex};
    }

    // Reads the files of a patch ({format, pluginId, patch}) on other threads, so that
    // loading it then holds the UI only for the plugin's own work. ready() tells whether that
    // is done, also for a patch that can't be read: loading it tells the error. release()
    // gives up.
    function readAhead({format, pluginId, patch}) {
        const job = (name, args) => __replCall('patchJob.' + name, args);
        let jobId;
        try { jobId = job('start', {format, pluginId, patch}); } catch {}
        function release() {
            if (jobId !== undefined) job('release', {jobId});
            jobId = undefined;
        }
        function ready() {
            if (jobId !== undefined && job('get', {jobId}).state === 'pending') return false;
            release();
            return true;
        }
        return {ready, release};
    }

    // Waits for the files of the browser's selection; the periodic tasks go on meanwhile.
    const awaitFiles = event => __replPatchSelect.part('readAhead', () => {
        const reading = readAhead(event);
        try { while (!reading.ready()) repl.processEvents(); }
        finally { reading.release(); }
    });

    // Auto gain for a patch chosen by ear, measured anew for each choice. It stays on after the
    // browser closes: ending it would make the sound jump. The latest 16 instances have it.
    function level(instanceId) {
        const live = uapmd.sequencer.getInstanceIds();
        const others = (globalThis.leveledPatches ?? []).filter(id => id !== instanceId && live.includes(id)).slice(-15);
        repl.audio.setPatchAutoGain(others);
        globalThis.leveledPatches = [...others, instanceId];
        repl.audio.setPatchAutoGain(globalThis.leveledPatches);
    }

    // The sound being auditioned: one instance, added to the browsed track.
    const audition = (trackIndex, preview, event) => __replPatchSelect('audition', {plugin:event.pluginId, patch:event.patch},
        () => putAudition(trackIndex, preview, event));

    function putAudition(trackIndex, preview, event) {
        awaitFiles(event);
        if (preview.instanceId === undefined || preview.format !== event.format || preview.pluginId !== event.pluginId) {
            const id = uapmd.instancing.create(event.format, event.pluginId, tracks.idOf(trackIndex));
            if (id < 0) throw new Error(repl.text('snippet_02'));
            plugins.joinAlone(trackIndex, id);
            if (preview.instanceId !== undefined) uapmd.instance(preview.instanceId).dispose();
            Object.assign(preview, {instanceId:id, format:event.format, pluginId:event.pluginId});
        }
        loadState(preview.instanceId, event.stateFile, event.patch);
        level(preview.instanceId);
        uapmd.sequencer.setPluginBypassed(preview.instanceId, false);
    }

    // Auditions each patch chosen in the player's browser on the track while it
    // keeps playing; closing the browser brings back the track's own sound.
    function browse(options) {
        const trackIndex = options.track;
        tracks.info(trackIndex);
        // The track's instrument stays untouched, only bypassed.
        const instrument = plugins.instrumentOn(trackIndex);
        var bypassed = instrument >= 0 && uapmd.sequencer.isPluginBypassed(instrument);
        var preview = {};
        try {
            include('builtin/lib/browser.js').run({track:trackIndex}, event => {
                if (instrument >= 0) uapmd.sequencer.setPluginBypassed(instrument, true);
                audition(trackIndex, preview, event);
            });
        } finally {
            if (preview.instanceId !== undefined) uapmd.instance(preview.instanceId).dispose();
            if (instrument >= 0) uapmd.sequencer.setPluginBypassed(instrument, bypassed);
        }
    }

    // A patch or drum kit chosen in the player's browser as the track's instrument.
    // options: {format, pluginId, patch, stateFile} of the browser's selection, and track.
    const useSelected = options => __replPatchSelect('browser', {plugin:options.pluginId, patch:options.patch},
        () => putSelected(options));

    function putSelected(options) {
        const trackIndex = options.track;
        tracks.info(trackIndex);
        awaitFiles(options);
        const instanceId = instrumentFor(trackIndex, {format:options.format, pluginId:options.pluginId});
        loadState(instanceId, plugins.wholeState(options, options.stateFile, options.wholeFor), options.patch);
        uapmd.sequencer.setPluginBypassed(instanceId, false);
        return {instanceId, trackIndex};
    }

    // Each patch chosen in the player's browser becomes the track's instrument
    // at once and stays after the browser closes. options: {track, cell};
    // `cell:false` writes no cell for the last patch.
    function change(options) {
        const trackIndex = options.track;
        tracks.info(trackIndex);
        include('builtin/lib/browser.js').run({track:trackIndex, cell:options.cell},
            event => level(useSelected({...event, track:trackIndex}).instanceId));
    }

    const random = options => __replPatchSelect('random', {}, () => putRandom(options));

    function putRandom({tracks: targets, role, kind, attempts = 8, exclude = [], instruments, load = use}) {
        if (!Number.isInteger(attempts) || attempts < 1) throw new Error('Invalid patch selection attempts');
        if (new Set(targets).size !== targets.length) throw new Error('Expected distinct tracks');
        targets.forEach(track => tracks.info(track));
        const installed = Array.from({length:uapmd.catalog.getCount()}, (_, i) => uapmd.catalog.getPluginAt(i));
        const candidates = repl.patchCatalog({role, kind}).filter(p => installed.some(
            plugin => plugin.format === p.format && plugin.pluginId === p.pluginId)
            && (!instruments || instruments.some(plugin => plugin.format === p.format && plugin.pluginId === p.pluginId)));
        const key = p => JSON.stringify([p.format,p.pluginId,p.patch]);
        const excluded = new Set(exclude.map(key));
        const unique = [...new Map(candidates.filter(p => !excluded.has(key(p))).map(p => [key(p),p])).values()];
        if (unique.length < targets.length) throw new Error('Not enough distinct catalog patches for ' + role + ' / ' + kind);
        return targets.map(track => randomFrom(unique, track, role + ' / ' + kind, {attempts, load}));
    }

    // Draw without replacement so an unavailable patch doesn't block other candidates.
    const randomFrom = (candidates, track, description, options) => __replPatchSelect('random', {},
        () => putRandomFrom(candidates, track, description, options));

    function putRandomFrom(candidates, track, description, {attempts = 8, load = use} = {}) {
        const failures = [];
        for (let attempt = 0; attempt < attempts && candidates.length; ++attempt) {
            const selected = candidates.splice(Math.floor(Math.random() * candidates.length), 1)[0];
            __replPatchSelect.note({plugin:selected.plugin, patch:selected.patch, redraws:attempt});
            try { return {...selected, ...load({...selected, track})}; }
            catch (error) {
                const failure = selected.plugin + ' / ' + selected.patch + ': ' + error.message;
                failures.push(failure);
                console.log(failure);
            }
        }
        throw new Error('Could not load ' + description + ':\n' + failures.join('\n'));
    }

    return {use, useSelected, browse, change, random, randomFrom, readAhead};
})();
