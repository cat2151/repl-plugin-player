// Named in-memory buffers, each also written under its name to
// %LOCALAPPDATA%\repl-plugin-player\debug-buffers. put(name, bytes) returns that file's
// path; path(name) gives it for a buffer that exists; list() is [{name, size}].
// preview(name) plays the WAV buffer `name` added to the master output in place of the
// preview playing before, and stops the transport, so one source sounds at a time (ADR
// 0073). The master hook that adds it runs only while the engine runs, so it starts the
// engine. stopPreview() ends it; a script starting the transport calls it first.
// making() is true between setMaking(true) and setMaking(false), which a script calls around
// making the buffers again; the pane does not preview meanwhile. setMaking(true, names) is for
// making those alone: the pane goes on showing the others. remove(name) takes a buffer and its
// file away; a missing one is no error.
// onBrowse(handler): handler(key) runs when a pane asks for `key` (the Breakbeat pane's: ADR
// 0074), in place of the handler before; browse(key) is the pane's entry.
repl.buffers = (() => {
    let browser = null;
    return {
        onBrowse(handler) {
            if (typeof handler !== 'function') throw new Error('Expected handler(key)');
            browser = handler;
        },
        browse(key) {
            if (!browser) throw new Error('No repl.buffers.onBrowse handler');
            browser(key);
        },
        preview(name) {
            if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
            uapmd.audio.setEngineEnabled(true);
            __replCall('buffers.preview', {name});
        },
        stopPreview() { __replCall('buffers.stopPreview', {}); },
        making() { return __replCall('buffers.making', {}); },
        setMaking(on, names) { __replCall('buffers.setMaking', {on:on === true, names}); },
        put(name, bytes) { return __replCall('buffers.put', {name, bytes}); },
        get(name) { return __replCall('buffers.get', {name}); },
        path(name) { return __replCall('buffers.path', {name}); },
        remove(name) { __replCall('buffers.remove', {name}); },
        list() { return __replCall('buffers.list', {}); },
        clear() { __replCall('buffers.clear', {}); }
    };
})();
// The flag lives in the process, so a making cut off with the runtime before is not left on.
repl.buffers.setMaking(false);
// The WAV buffer `wav` cut at each Note On of the SMF buffer `midi` into buffers
// `<prefix>00.wav`, `<prefix>01.wav`, ... (the last to the WAV's end); returns their names.
repl.audio.slice = function(wav, midi, prefix) { return __replCall('audio.slice', {wav, midi, prefix}); };
// A state file for the sforzando instance `instanceId` that plays the sfz buffer `sfz`
// (whose `sample=` paths are relative to the buffers' directory), for its loadState.
repl.sfzState = function({instanceId, sfz}) {
    return __replCall('sfzState', {state:repl.test.pluginState(instanceId), sfz});
};

// Renders one track of a virtual timeline into a buffer, leaving the user's tracks,
// clips, plugin instances and undo history as they were (ADR 0072). A playing
// transport is stopped first. One render runs at a time. Meanwhile the tempo map is read as
// before the render and times the other tracks, whatever the tempos of `midi`.
// start({setup, midi, startSample, endSample, tail, output, waitAudible, next}) returns a job
// id: setup(trackIndex) puts the instrument and effects on the new track; the SMF buffer
// `midi` becomes its clip at 0; the WAV of startSample..endSample (plus the plugins'
// tail with `tail`) goes into the buffer `output`. With waitAudible, a render silent
// for 20 ms from the first Note On stops there and starts again, for up to 20 s, while a
// plugin still loads its model.
// next(result), once `output` holds the render, returns the options of another render on the
// same track (or nothing to end), so that its setup can use the plugins already there: its
// `midi` replaces the clip, and its setup(trackIndex) finds the instrument playing straight
// to the output and the effects off the signal. A plugin removed on the track would be made
// again when the track is taken back, so the effects stay unconnected rather than removed.
// cancel() ends the render that runs, if any, its track taken back and its history step closed
// on return; an edit that cannot wait for the step calls it (ADR 0076).
// poll(id): {state:'running'|'completed'|'cancelled'|'error', progress (0..1), error,
// result:{frames, channels, sampleRate, renders (how many times it was rendered)}}, the
// result being the last render's.
(() => {
    const task = 'repl.render';
    const audibleSeconds = 20;
    // Render steps per tick: the frame between two ticks waits, so a longer tick renders
    // faster and a shorter one keeps the frames closer.
    const stepMilliseconds = 50;
    const jobs = new Map();
    let nextId = 1;
    let active = null;
    const call = (api, args = {}) => __replCall(api, args);

    function begin(job) {
        call('render.begin', {trackId:job.trackId, startSample:job.options.startSample ?? 0,
            endSample:job.options.endSample, tail:job.options.tail === true});
        job.rendering = true;
        job.heard = !job.options.waitAudible;
        job.renders = (job.renders ?? 0) + 1;
    }

    function again(job) {
        if (Date.now() - job.started > audibleSeconds * 1000)
            throw new Error(`The render stayed silent at the first note for ${audibleSeconds} s`);
        begin(job);
    }

    function prepare(job) {
        const sequencer = uapmd.sequencer;
        if (uapmd.timeline.getState().isPlaying) {
            if (!job.stopping) sequencer.stopPlayback();
            job.stopping = true;
            return;
        }
        const begun = sequencer.beginCompound('render');
        if (!begun.success) throw new Error(begun.error);
        job.compound = true;
        call('render.holdTempo');
        job.trackIndex = sequencer.getTrackInfos().length;
        job.trackId = include('builtin/lib/tracks.js').ensure(job.trackIndex);
        job.instances = [];
        setUp(job);
    }

    function setUp(job) {
        job.options.setup(job.trackIndex);
        if (job.options.midi !== undefined) {
            const added = uapmd.timeline.addMidiClip(job.trackId, 0, repl.buffers.path(job.options.midi));
            if (!added.success) throw new Error(added.error);
        }
        const track = uapmd.sequencer.getTrackInfos().find(t => t.trackId === job.trackId);
        const ids = track.nodes.map(node => node.instanceId).filter(id => id >= 0);
        job.instances = [...new Set([...job.instances, ...ids])];
        job.started = Date.now();
        job.renders = 0;
        begin(job);
        job.phase = 'render';
    }

    // The track of the render before, for the next one: no clip, and the effects off the signal.
    function follow(job) {
        for (const clip of uapmd.timeline.getClips(job.trackId)) {
            if (!uapmd.timeline.removeClip(clip.clipId)) throw new Error('Could not remove clip ' + clip.clipId);
        }
        const plugins = include('builtin/lib/plugins.js');
        const instrument = plugins.instrumentOn(job.trackIndex);
        const ok = result => { if (!result.success) throw new Error(result.error); };
        const effect = end => end.type === 'plugin' && end.instanceId !== instrument;
        let output = false;
        const detached = new Set();
        for (const c of plugins.connectionsOf(job.trackIndex)) {
            if (effect(c.source) || effect(c.target)) {
                ok(uapmd.timeline.disconnectTrackGraphConnection(job.trackId, c.id));
                for (const end of [c.source, c.target]) if (effect(end)) detached.add(end.instanceId);
            } else if (c.busType === 'audio' && c.target.type === 'graphOutput') output = true;
        }
        // An unconnected plugin is still processed.
        for (const id of detached) uapmd.sequencer.setPluginBypassed(id, true);
        if (instrument >= 0 && !output)
            ok(uapmd.timeline.connectTrackGraph(job.trackId, 'audio', plugins.pluginEnd(instrument),
                {type:'graphOutput', instanceId:-1, nodeId:'', busIndex:0}));
        setUp(job);
    }

    function render(job) {
        const deadline = Date.now() + stepMilliseconds;
        do {
            const step = call('render.step');
            job.progress = step.progress;
            if (step.state === 'error') throw new Error(step.error || 'Track render failed');
            if (!job.heard) {
                const heard = call('render.heard', {midi:job.options.midi});
                if (heard === false) {
                    job.rendering = false;
                    call('render.finish', {canceled:true});
                    again(job);
                    return;
                }
                job.heard = heard === true;
            }
            if (step.state !== 'complete') continue;
            job.rendering = false;
            call('render.finish');
            const taken = call('render.take', {output:job.options.output,
                midi:job.options.waitAudible ? job.options.midi : undefined});
            if (taken.audible) {
                job.result = {frames:taken.frames, channels:taken.channels, sampleRate:taken.sampleRate,
                    renders:job.renders};
                const next = job.options.next?.(job.result);
                if (next === undefined || next === null) {
                    job.phase = 'cancel';
                } else {
                    check(next);
                    job.options = next;
                    job.phase = 'follow';
                }
            } else {
                again(job);
            }
            return;
        } while (Date.now() < deadline);
    }

    function settle(job) {
        job.state = job.error ? 'error' : job.cancelled ? 'cancelled' : 'completed';
        active = null;
        repl.tasks.cancel(task);
        call('render.releaseTempo');
    }

    // Takes back the track and everything on it, as one cancelled history step.
    function takeBack(job) {
        if (job.cancelJob === undefined) {
            job.cancelJob = uapmd.sequencer.cancelCompound().jobId;
            job.compound = false;
        }
        const state = uapmd.mutations.getJob(job.cancelJob).state;
        if (state === 'pending' || state === 'running') return;
        uapmd.mutations.clearJob(job.cancelJob);
        for (const id of job.instances ?? []) {
            __replCancelSignalPreset(id);
            __replSignalPatches.delete(id);
        }
        if (state !== 'completed' && !job.error) job.error = 'Could not take back the render track';
        settle(job);
    }

    // Ends the rendering; the track, when there is one, is taken back next.
    function stop(job) {
        if (job.rendering) {
            job.rendering = false;
            try { call('render.finish', {canceled:true}); } catch (_) { /* why it stops is what to report */ }
        }
        if (job.compound) job.phase = 'cancel';
        else settle(job);
    }

    function fail(job, error) {
        job.error = error instanceof Error ? error.message : String(error);
        stop(job);
    }

    function tick() {
        const job = active;
        try {
            if (job.phase === 'prepare') prepare(job);
            else if (job.phase === 'follow') follow(job);
            else if (job.phase === 'render') render(job);
            if (job.phase === 'cancel') takeBack(job);
        } catch (error) {
            if (job.phase === 'cancel') {
                job.error ??= error instanceof Error ? error.message : String(error);
                settle(job);
                throw error;
            }
            fail(job, error);
            if (job.phase === 'cancel') takeBack(job);
        }
    }

    function cancel() {
        const job = active;
        if (!job) return;
        // A render past its last step has its result and is only being taken back.
        if (job.phase !== 'cancel') {
            job.cancelled = true;
            stop(job);
        }
        const deadline = Date.now() + 10000;
        while (active === job) {
            tick();
            if (active !== job) break;
            if (Date.now() >= deadline) throw new Error('Taking back the render track took over 10 s');
            // Without the other tasks: one seeing the render end could start the next.
            call('control.processEvents');
        }
    }

    function check(options) {
        if (typeof options?.setup !== 'function') throw new Error('Expected setup(trackIndex)');
        if (typeof options.output !== 'string') throw new Error('Expected an output buffer name');
        const end = options.endSample, start = options.startSample ?? 0;
        if (!(Number.isSafeInteger(start) && start >= 0 && Number.isSafeInteger(end) && end > start))
            throw new Error('Invalid render range');
        if (options.waitAudible && options.midi === undefined) throw new Error('waitAudible needs midi');
        if (options.next !== undefined && typeof options.next !== 'function') throw new Error('Expected next(result)');
    }

    repl.render = {
        start(options) {
            if (active) throw new Error('A render is already running');
            check(options);
            const id = nextId++;
            active = {id, options, phase:'prepare', state:'running', progress:0};
            jobs.set(id, active);
            repl.tasks.every(task, 10, tick);
            return id;
        },
        cancel,
        poll(id) {
            const job = jobs.get(id);
            if (!job) throw new Error('No render job ' + id);
            return {state:job.state, progress:job.progress, error:job.error ?? null, result:job.result ?? null};
        }
    };
})();
