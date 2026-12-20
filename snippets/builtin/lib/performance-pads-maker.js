// Makes the tracks and instruments of the performance pads. Loading only defines functions.
(() => {
    const sequencer = uapmd.sequencer;
    const patch = include('builtin/lib/patch.js');
    const plugins = include('builtin/lib/plugins.js');

    function waitFor(ready) {
        const deadline = Date.now() + 10000;
        while (!ready()) {
            if (Date.now() >= deadline) throw new Error('Performance pad track change timed out');
            // Without the tasks: one of them may start a render, which would hold the change.
            __replCall('control.processEvents', {});
        }
    }

    function mutation(job) {
        let result;
        waitFor(() => (result = uapmd.mutations.getJob(job.jobId)).state !== 'pending');
        uapmd.mutations.clearJob(job.jobId);
        if (result.state === 'failed') throw new Error(result.error);
        return result.result;
    }

    function addTrack(trackIds) {
        const {trackId} = mutation(sequencer.addTrack());
        trackIds.push(trackId);
        const index = sequencer.getTrackInfos().findIndex(t => t.trackId === trackId);
        if (index < 0) throw new Error('Performance pad track was not added');
        sequencer.setTrackFreezePolicy(trackId, 'off');
        return index;
    }

    const instancesOn = trackIds => sequencer.getTrackInfos().filter(t => trackIds.includes(t.trackId))
        .flatMap(t => t.nodes).map(n => n.instanceId).filter(id => id >= 0);

    // A track render holds an open history step, in which the track would stay (ADR 0076).
    function removeTrack(trackId) {
        repl.render.cancel();
        for (const id of instancesOn([trackId])) uapmd.instance(id).dispose();
        waitFor(() => !instancesOn([trackId]).length);
        if (sequencer.getTrackInfos().some(t => t.trackId === trackId)) mutation(sequencer.removeTrack(trackId));
    }

    // What `load` makes on a new track that joins `trackIds`, or nothing if it fails.
    function onNewTrack(trackIds, load) {
        const track = addTrack(trackIds);
        try { return load(track); }
        catch (error) {
            console.log(error.message);
            removeTrack(trackIds.pop());
        }
    }

    // patch.use for a pad made while others play. sforzando may block the audio thread while it
    // loads, which silences every track, so the instance is bypassed for that long.
    function useBypassed({patch:name, ...options}) {
        const entry = options.pluginId === undefined ? plugins.catalogEntry(options.format, options.plugin) : options;
        plugins.checkPatch(entry, name);
        const previous = plugins.instrumentOn(options.track);
        const used = patch.use(options);
        sequencer.setPluginBypassed(used.instanceId, true);
        plugins.loadPatch(used.instanceId, used.instanceId !== previous, entry, name);
        sequencer.setPluginBypassed(used.instanceId, false);
        return used;
    }

    // What repl.ui.surface.update takes as the image of a pad.
    const imageOf = ({format, pluginId}) => ({format, pluginId});

    function shuffle(items) {
        for (let i = items.length - 1; i > 0; --i) {
            const j = Math.floor(Math.random() * (i + 1));
            [items[i], items[j]] = [items[j], items[i]];
        }
        return items;
    }

    // The instruments of `count` pads: `first`'s plugin, then the others of the catalog at
    // random, each once while the pads last. Each pad gets a new track that joins `trackIds`.
    // `makeFirst()` makes the first at once and returns it in a list, which is empty when no
    // patch is left to try. `making(i)` makes pad i a step() at a time, without holding the UI
    // while the patch's files are read: the step that ends it returns such a list; release()
    // gives up. `others()` numbers the pads after the first: those to make `soon`, and the
    // `late` ones, whose plugins are in `last` and get no second pad.
    function instruments(count, {first, last = []}, trackIds) {
        const key = p => p.format + '\n' + p.pluginId;
        const installed = new Set(Array.from({length:uapmd.catalog.getCount()}, (_, i) => key(uapmd.catalog.getPluginAt(i))));
        const catalog = options => repl.catalogInstruments(options).filter(entry => installed.has(key(entry)));
        const start = catalog({plugin:first.plugin}).find(group => group.format === first.format) ?? shuffle(catalog())[0];
        if (!start) throw new Error('The catalog has no instruments for the pads');
        const groups = [start], order = [start];
        let numbered;

        // Only once the first pad plays: the whole catalog takes a quarter of the time until then.
        function number() {
            const rest = shuffle(catalog().filter(group => key(group) !== key(start)));
            const free = Array(Math.max(0, count - 1 - rest.length)).fill(undefined);
            groups.push(...rest);
            order.push(...shuffle([...rest.slice(0, count - 1), ...free]));
            const numbers = Array.from({length:count - 1}, (_, i) => i + 1);
            const isLate = i => last.includes(order[i]?.pluginId);
            return {soon:numbers.filter(i => !isLate(i)), late:numbers.filter(isLate)};
        }
        const others = () => numbered ??= number();

        // Only for a plugin that gets a pad, for the same reason.
        function listCandidates(group) {
            const {patches, ...entry} = group;
            group.candidates = [...new Set(patches)].map(name => ({...entry, patch:name}));
            group.remaining = [...group.candidates];
        }

        // Gives the patch to try for pad i with its plugin's group, and at each further call
        // another one; nothing when none is left.
        function drawer(i) {
            const available = group => (!group.remaining || group.remaining.length > 0) && !last.includes(group.pluginId);
            let group = order[i], attempts = 8;
            return () => {
                for (;; group = undefined) {
                    if (!group) {
                        others();
                        group = shuffle(groups.filter(available))[0];
                        attempts = 8;
                    }
                    if (!group) return;
                    if (!group.remaining) listCandidates(group);
                    const {remaining} = group;
                    const wanted = group === start && i === 0 && first.patch !== undefined;
                    const at = wanted ? remaining.findIndex(entry => entry.patch === first.patch)
                        : Math.floor(Math.random() * remaining.length);
                    if (attempts-- > 0 && at >= 0 && at < remaining.length) return {group, entry:remaining.splice(at, 1)[0]};
                    // A plugin that fails this often is not tried for another pad.
                    group.remaining = [];
                }
            };
        }

        function load({group, entry}, options) {
            const chosen = onNewTrack(trackIds, track => patch.randomFrom([entry], track, group.plugin, options));
            return chosen && [{...chosen, candidates:group.candidates, instance:chosen.instanceId, image:imageOf(group)}];
        }

        function makeFirst() {
            const next = drawer(0);
            for (let drawn; (drawn = next());) {
                const made = load(drawn);
                if (made) return made;
            }
            return [];
        }

        function making(i) {
            const next = drawer(i);
            let drawn, reading;
            function draw() {
                drawn = next();
                reading = drawn && patch.readAhead(drawn.entry);
            }
            draw();
            return {
                step() {
                    if (!drawn) return [];
                    if (!reading.ready()) return;
                    const made = load(drawn, {load:useBypassed});
                    if (!made) draw();
                    return made;
                },
                release() { reading?.release(); }
            };
        }
        return {makeFirst, making, others};
    }

    // As `making`, for the one instance of the kit, which the pads of all `notes` play; no
    // pads if the kit fails.
    function makingDrums(drums, notes, trackIds) {
        const installed = Array.from({length:uapmd.catalog.getCount()}, (_, i) => uapmd.catalog.getPluginAt(i))
            .find(p => p.format === drums.format && p.displayName.toLowerCase() === drums.plugin.toLowerCase());
        const reading = patch.readAhead({...drums, pluginId:installed?.pluginId});
        return {
            step() {
                if (!reading.ready()) return;
                const kit = onNewTrack(trackIds, track => useBypassed({...drums, track}));
                return kit ? notes.map(note => ({...drums, instance:kit.instanceId, note, image:imageOf(installed)})) : [];
            },
            release:reading.release
        };
    }

    return {instruments, makingDrums, instancesOn, removeTrack};
})();
