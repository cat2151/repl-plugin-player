// Thin bindings: original crate/function names, JSON byte arrays, JS exceptions.
function __replCall(api, args) {
    var reply = JSON.parse(__repl_host_call(JSON.stringify(Object.assign({api: api}, args))));
    if (!reply.ok) throw new Error(api + ': ' + reply.error);
    return reply.value;
}

// Explicit builtin/... or user/... paths; reread and evaluate on every call.
// Global evaluation keeps included scripts independent of the caller's locals.
// Libraries can end in an IIFE returning their public functions.
globalThis.include = function(name) {
    try {
        return (0, eval)(__replCall('snippet.source', {name:name}));
    } catch (error) {
        if (!(error instanceof Error)) error = new Error(String(error));
        error.message = 'include(' + JSON.stringify(name) + '): ' + error.message;
        throw error;
    }
};
globalThis.cmrt_chord = {
    note_progression: function(input) { return __replCall('cmrt_chord.note_progression', {input:input}); },
    resolve_chord_or_mml: function(input) {
        return __replCall('cmrt_chord.resolve_chord_or_mml', {input: input});
    }
};
globalThis.mmlabc_to_smf = {
    mml_to_smf_bytes: function(mml) {
        return __replCall('mmlabc_to_smf.mml_to_smf_bytes', {mml: mml});
    },
    mml_preprocessor: {extract_embedded_json: function(mml) {
        return __replCall('mmlabc_to_smf.mml_preprocessor.extract_embedded_json', {mml:mml});
    }},
    pass1_parser: {parse_mml: function(mml, {strict = false} = {}) {
        return __replCall('mmlabc_to_smf.pass1_parser.parse_mml', {mml, strict});
    }},
    pass2_ast: {tokens_to_ast: function(tokens) {
        return __replCall('mmlabc_to_smf.pass2_ast.tokens_to_ast', {tokens:tokens});
    }},
    pass3_events: {ast_to_events: function(ast, use_drum_channel_for_128) {
        return __replCall('mmlabc_to_smf.pass3_events.ast_to_events',
            {ast:ast, use_drum_channel_for_128:use_drum_channel_for_128});
    }},
    pass4_midi: {
        save_midi_file: function(bytes, filepath) {
            __replCall('mmlabc_to_smf.pass4_midi.save_midi_file', {bytes: bytes, filepath: filepath});
        }
    }
};
// Reserves no file. GUI startup cleanup deletes generated MIDI files once
// they were last modified more than 24 hours ago.
function getGeneratedMidiPath() {
    return __replCall('generatedMidiPath', {});
}

globalThis.repl = {text: function(key, values) { return __replCall('text', {key:key, values:values}); }};

// Names attached to the live instance. Only explicit selections are written back.
const __replSignalPatches = new Map();
const __replSignalPresetJobs = new Map();
function __replCancelSignalPreset(instanceId) {
    repl.tasks.cancel('signal-preset:' + instanceId);
    __replSignalPresetJobs.delete(instanceId);
}
function __replFinishSignalPreset(instanceId) {
    const pending = __replSignalPresetJobs.get(instanceId);
    const job = uapmd.mutations.getJob(pending.jobId);
    if (job?.state === 'pending') return;
    __replCancelSignalPreset(instanceId);
    if (job?.state !== 'completed') return;
    const preset = pending.instance.getPresets().find(preset => preset.index === pending.index);
    if (preset?.name) __replSignalPatches.set(instanceId, {selection:{label:preset.name}});
    else __replSignalPatches.delete(instanceId);
}
// __replPatchSelect(operation, fields, run): runs `run` as the selection of a patch, which
// writes one `patch_select` line to the session log with its time by part
// (src/patch_timing.rs). `fields` ({plugin, patch}) name the patch. A selection within
// another is a part of the outer one, whose line gets its fields. note(fields) adds fields.
globalThis.__replPatchSelect = (() => {
    let current;
    function select(operation, fields, run) {
        if (current) {
            Object.assign(current, fields);
            return run();
        }
        const startMs = Date.now();
        current = {operation, ...fields, startMs, parts:{}};
        __replCall('patchTiming.begin', {});
        try { return run(); }
        catch (error) { current.error = String(error); throw error; }
        finally {
            const selection = {...current, ms:Date.now() - startMs};
            current = undefined;
            __replCall('patchTiming.end', {selection});
        }
    }
    select.note = fields => { if (current) Object.assign(current, fields); };
    select.part = (name, run) => {
        const parts = current?.parts, start = Date.now();
        try { return run(); }
        finally { if (parts) parts[name] = (parts[name] || 0) + Date.now() - start; }
    };
    return select;
})();
(() => {
    const create = uapmd.instancing.create;
    uapmd.instancing.create = (...args) => __replPatchSelect.part('create', () => create.apply(uapmd.instancing, args));
    const prototype = Object.getPrototypeOf(uapmd.instance(-1));
    for (const method of ['loadState', 'dispose']) {
        const original = prototype[method];
        prototype[method] = function(...args) {
            const result = __replPatchSelect.part(method, () => original.apply(this, args));
            if (result?.success !== false) {
                __replCancelSignalPreset(this.instanceId);
                __replSignalPatches.delete(this.instanceId);
            }
            return result;
        };
    }
    const loadPreset = prototype.loadPreset;
    prototype.loadPreset = function(index) {
        const result = loadPreset.call(this, index);
        if (result?.jobId === undefined) return result;
        const instanceId = this.instanceId;
        __replSignalPresetJobs.set(instanceId, {jobId:result.jobId, instance:this, index});
        repl.tasks.every('signal-preset:' + instanceId, 25, () => __replFinishSignalPreset(instanceId));
        return result;
    };
})();

repl.processEvents = function() {
    const result = __replCall('control.processEvents', {});
    const errors = __replTick();
    if (errors.length) throw new Error(errors.join('\n'));
    return result;
};
// Control-thread updates only. Missed periods coalesce; audio has its own clock.
(() => {
    const tasks = new Map();
    let ticking = false;
    repl.tasks = {
        every(id, milliseconds, callback) {
            if (!Number.isFinite(milliseconds) || milliseconds < 10 || typeof callback !== 'function')
                throw new Error('Expected a callback and period >= 10ms');
            tasks.set(id, {milliseconds, callback, next:Date.now() + milliseconds});
        },
        cancel(id) { tasks.delete(id); }
    };
    globalThis.__replEndTasks = () => tasks.clear();
    globalThis.__replTick = () => {
        if (ticking) return [];
        ticking = true;
        const errors = [];
        try {
            const now = Date.now();
            for (const [id, task] of [...tasks]) {
                if (tasks.get(id) !== task || now < task.next) continue;
                task.next = now + task.milliseconds;
                try { task.callback(); }
                catch (error) { tasks.delete(id); errors.push(id + ': ' + String(error)); }
            }
        } finally { ticking = false; }
        return errors;
    };
})();
repl.audio = {
    isProcessing: function() { return __replCall('audio.isProcessing', {}); },
    // Auto gain for these live pad instances. One that was on already keeps its gain, and an
    // empty list turns it off.
    setPadAutoGain: function(instances) { return __replCall('audio.setPadAutoGain', {instances}); },
    // The same for the instances of browsed patches, a list of its own. They are raised or
    // lowered by the loudest sound since they joined, so their notes keep their balance.
    setPatchAutoGain: function(instances) { return __replCall('audio.setPatchAutoGain', {instances}); }
};
(() => {
    const task = 'microphone recording';
    let latest = null;
    let pending = null;
    function clear() {
        pending = null;
        repl.tasks.cancel(task);
    }
    repl.recording = {
        start() {
            if (pending) throw new Error('A microphone recording is already in progress');
            const startSeconds = uapmd.timeline.getState().playheadSamples / uapmd.sequencer.getSampleRate();
            const {filepath: takePath} = __replCall('recording.start', {});
            pending = {startSeconds, takePath};
            let filepath, jobId;
            repl.tasks.every(task, 25, () => {
                try {
                    if (!jobId) {
                        const take = __replCall('recording.poll', {});
                        if (!take) return;
                        if (!take.filepath) { clear(); return; }
                        pending = {...take, startSeconds};
                        filepath = take.filepath;
                        jobId = uapmd.sequencer.addTrack().jobId;
                    }
                    const job = uapmd.mutations.getJob(jobId);
                    if (job.state === 'pending') return;
                    uapmd.mutations.clearJob(jobId);
                    if (job.state !== 'completed') throw new Error(job.error || 'Could not add a recording track');
                    const {trackId} = job.result;
                    try {
                        __replCall('timeline.addAudioClip', {trackId, filepath,
                            positionSamples: Math.round(startSeconds * uapmd.sequencer.getSampleRate())});
                        latest = {trackId, filepath};
                    } catch (error) {
                        uapmd.sequencer.removeTrack(trackId);
                        throw error;
                    }
                    clear();
                } catch (error) {
                    clear();
                    if (filepath) throw new Error(String(error) + '\n' + filepath);
                    throw error;
                }
            });
        },
        latest() { return latest; },
        pending() { return pending; },
        showMonitor() { __replCall('ui.recordingMonitor.show', {}); },
        stop() { if (pending) __replCall('recording.stop', {}); },
        cancel() {
            latest = null;
            if (!pending) return;
            __replCall('recording.cancel', {});
            clear();
        }
    };
})();
const __replRestoreSingingTask = 'Restore project singing';
function __replRestoreProjectSinging(source) {
    if (source.status !== 'current' || !source.singers.length) return;
    const project = repl.project.loads;
    const voicevox = include('builtin/lib/voicevox.js');
    const tracks = include('builtin/lib/tracks.js');
    const sampleRate = uapmd.sequencer.getSampleRate();
    // Frame timing and query speaker follow cat-smf-editor's playback score.
    const padding = 15;
    const samples = frame => Math.round((frame - padding) * 256 * sampleRate / 24000);
    let index = 0;
    function schedule() {
        if (project !== repl.project.loads || index >= source.singers.length) return;
        repl.tasks.every(__replRestoreSingingTask, 25, () => {
            repl.tasks.cancel(__replRestoreSingingTask);
            if (project !== repl.project.loads) return;
            const track = source.source_track_count + index;
            const {notes, character, style} = source.singers[index++];
            let frame = 0;
            let leadFrames, endFrame;
            for (const note of notes) {
                if (note.key != null) {
                    leadFrames ??= frame;
                    endFrame = frame + note.frame_length;
                }
                frame += note.frame_length;
            }
            if (leadFrames === undefined) {
                schedule();
                return;
            }
            const positionSamples = samples(leadFrames);
            const durationSamples = samples(endFrame) - positionSamples;
            const trackId = tracks.ensure(track);
            if (project !== repl.project.loads) return;
            voicevox.place(notes, {trackId, positionSamples, durationSamples, leadFrames,
                querySpeaker:6000, character, style, done:schedule});
        });
    }
    schedule();
}

// UAPMD archive with MIDI and plugin states. Recordings reference external WAVs.
repl.project = {
    directory: function() { return __replCall('projectsDirectory', {}); },
    saveArchive: function(filepath) {
        for (const instance of __replSignalPresetJobs.keys()) __replFinishSignalPreset(instance);
        const patches = Object.fromEntries([...__replSignalPatches]
            .filter(([instance, patch]) => patch.selection && !__replSignalPresetJobs.has(instance))
            .map(([instance, patch]) => [instance, patch.selection]));
        const saved = __replCall('project.saveArchive', {filepath, patches});
        repl.project.archive = filepath;
        return saved;
    },
    // The archive last loaded or saved; '' before either.
    archive: '',
    // {status: 'none' | 'current' | 'stale', smf_sha256?, song?, song_error?}: the editing
    // SMF that cat-smf-editor bundled in `archive`, checked against the timeline's MIDI clips;
    // `song` is its patterns and Song for `repl.patternSong.restore`.
    catSmfEditorSource: function() {
        const tracks = uapmd.sequencer.getTrackInfos();
        const clips = tracks.flatMap((track, index) =>
            uapmd.timeline.getClips(track.trackId).filter(clip => clip.clipType === 'midi').map(clip => {
                const midi = uapmd.timeline.getClipUmpEvents(clip.clipId);
                return {track:index, position_samples:Math.round(clip.positionSamples),
                    tick_resolution:midi.tickResolution,
                    events:midi.events.map(event => [event.tick, ...event.words])};
            }));
        return __replCall('project.catSmfEditorSource', {filepath:repl.project.archive, clips,
            tracks:tracks.map(track => track.trackId)});
    },
    // How many loads were started; the panes take their inputs from their places after one.
    loads: 0,
    // Returns after UAPMD has restored the timeline and plugin states.
    load: function(filepath) {
        repl.project.loads++;
        repl.tasks.cancel(__replRestoreSingingTask);
        globalThis.performancePadSession?.();
        include('builtin/lib/evolve-mode.js').end();
        repl.sequence.clear();
        // UAPMD takes every instance of the host for one of the project.
        repl.heldInstance.release();
        const previousId = repl.scope.target();
        const previousTracks = uapmd.sequencer.getTrackInfos();
        const previousTrack = previousId < 0 ? undefined
            : previousTracks.find(track => track.nodes.some(node => node.instanceId === previousId));
        const previousNode = previousTrack
            && previousTrack.nodes.find(node => node.instanceId === previousId);
        const loaded = __replCall('project.load', {filepath:filepath});
        repl.project.archive = filepath;
        for (const instance of __replSignalPresetJobs.keys()) __replCancelSignalPreset(instance);
        __replSignalPatches.clear();
        for (const [instance, patch] of Object.entries(loaded.patches || {})) {
            __replSignalPatches.set(Number(instance), patch);
        }
        repl.recording.cancel();
        delete globalThis.loopParts;
        // Instances are recreated, but document track/node identities survive a load.
        const tracks = uapmd.sequencer.getTrackInfos();
        const track = previousTrack && tracks.find(track => track.trackId === previousTrack.trackId);
        const node = track && track.nodes.find(node => node.nodeId === previousNode.nodeId && node.instanceId >= 0);
        let target = node ? node.instanceId : -1;
        if (target < 0) {
            const plugins = include('builtin/lib/plugins.js');
            for (let track = 0; track < tracks.length && target < 0; ++track)
                target = plugins.instrumentOn(track);
        }
        repl.scope.setTarget(target);
        // After the timeline and plugins are restored, so a stale source leaves them.
        const source = repl.project.catSmfEditorSource();
        repl.patternSong.restore(source);
        __replRestoreProjectSinging(source);
        return loaded.path;
    }
};
// read: the whole file as byte numbers. list: one directory level as [{name, directory}] in name order.
repl.file = {
    read: function(filepath) { return __replCall('file.read', {filepath:filepath}); },
    list: function(directory) { return __replCall('file.list', {directory:directory}); }
};
// Inflates the zlib stream at the start of `bytes`; bytes after the stream's end are ignored.
repl.zlib = {decompress: function(bytes) { return __replCall('zlib.decompress', {bytes:bytes}); }};
// The repository this exe was built in, or null when the exe runs outside one.
repl.sourceRoot = function() { return __replCall('sourceRoot', {}); };
// Windows' "minimum processor state" (AC and DC) of the active power scheme, in percent.
repl.power = {setMinProcessorState: function(percent) {
    __replCall('power.setMinProcessorState', {percent:percent});
}};
// onExit(name, fn) runs fn once when the app ends normally (not after a crash or a kill);
// a later call with the same name replaces it, and fn null removes it. In the GUI the
// window closes after the dialogs that fn shows are closed.
(() => {
    const handlers = new Map();
    repl.app = {onExit: function(name, fn) {
        if (fn === null) handlers.delete(name);
        else if (typeof fn === 'function') handlers.set(name, fn);
        else throw new Error('repl.app.onExit: fn must be a function or null');
    },
    // Close normally, including onExit handlers and dialogs, then relaunch the GUI.
    restart: function() { return __replCall('app.restart', {}); },
    // Whether the GUI starts while another one runs, from the next launch on; returns allow.
    allowMultipleInstances: function(allow) {
        return __replCall('app.allowMultipleInstances', {allow});
    }};
    // The host calls this when the app is ending; a second call finds nothing to run. A track
    // render goes first: it fails when a handler removes a track before its own, and UAPMD's
    // cleanup does not return while it runs. The tasks go with it, as one could start another.
    globalThis.__replRunExitHandlers = function() {
        __replEndTasks();
        const pending = [() => repl.render?.cancel(), ...handlers.values()];
        handlers.clear();
        const errors = [];
        for (const fn of pending) {
            try { fn(); } catch (error) { errors.push(error instanceof Error ? error.message : String(error)); }
        }
        if (errors.length > 0) throw new Error(errors.join('\n'));
    };
})();
// bind(key, fn): pressing key (written as in keybinds.toml) calls fn wherever the focus
// is, as a run whose result and error the console shows; binding the key again replaces
// fn. A key that a command of keybinds.toml uses is an error.
// config(): keybinds.toml as read at startup: each table's command keys
// (config().global.snippets), and scripts ([scripts]).
(() => {
    const handlers = new Map();
    repl.keys = {
        bind: function(key, fn) {
            if (typeof fn !== 'function') throw new Error('repl.keys.bind: fn must be a function');
            handlers.set(__replCall('keys.bind', {key:key}), fn);
        },
        config: function() { return __replCall('keys.config', {}); }
    };
    // The host calls this with the name keys.bind returned, when that key is pressed.
    globalThis.__replRunKey = function(name) {
        const fn = handlers.get(name);
        if (!fn) throw new Error('repl.keys: ' + name + ' is not bound');
        return fn();
    };
})();
// The track's volume as a linear gain (1 keeps the level, 0 silences it), as uapmd's track slider sets it.
// setVolume also takes decibels as a string such as '-3dB'.
// Both return the volume the track now has, as a linear gain.
repl.track = {
    volume: function(trackIndex) { return __replCall('track.volume', {trackIndex:trackIndex}); },
    setVolume: function(trackIndex, volume) {
        if (typeof volume === 'string') {
            const decibels = /^\s*([+-]?(?:\d+\.?\d*|\.\d+))\s*dB\s*$/i.exec(volume);
            if (!decibels) throw new Error('Invalid track volume: ' + volume);
            volume = Math.pow(10, Number(decibels[1]) / 20);
        }
        if (!(Number.isFinite(volume) && volume >= 0)) throw new Error('Invalid track volume');
        return __replCall('track.setVolume', {trackIndex:trackIndex, volume:volume});
    }
};
// The instance whose output the player's Oscilloscope shows; -1 for none.
repl.scope = {
    target: function() { return __replCall('scope.target', {}); },
    setTarget: function(instanceId) { return __replCall('scope.setTarget', {instanceId:instanceId}); }
};
// Native observations for test scripts. observe(): the master output's latest
// 256 samples as {finite, peak, rms} with {blocks, engineEnabled, dispatcherPlaying}.
// notes(): pitches the Oscilloscope target's plugin input holds now.
// loopTrace(start): {events:[{frame, note, on, velocity, channel, group, instance}], overflow,
// programChanges, timing} of plugin input since the last loopTrace(true), velocity in 7 bits;
// start needs a stopped device.
// pluginState(instanceId): the instance's whole state as a hex string, within five seconds.
// instances(): the ids of every plugin instance the host holds, unpublished graphs' included.
repl.test = {
    observe: function() { return __replCall('test.observe', {}); },
    notes: function() { return __replCall('test.notes', {}); },
    loopTrace: function(start) { return __replCall('test.loopTrace', {start:start === true}); },
    pluginState: function(instanceId) { return __replCall('test.pluginState', {instanceId:instanceId}); },
    instances: function() { return __replCall('test.instances', {}); },
    // recordWav(path): writes the final master mix to a WAV file (32-bit float stereo) until
    // stopWav(), which returns {path, frames}. A relative path is under %LOCALAPPDATA%\repl-plugin-player.
    // The scope shows the master while it records.
    recordWav(path) {
        repl.scope.setTarget(-2);
        return __replCall('test.recordWav', {path});
    },
    stopWav() { return __replCall('test.stopWav', {}); },
    // wavLevels(path, frames): the RMS over both channels of each `frames` frames of a WAV that
    // recordWav wrote, in order; frames left over at the end are dropped.
    wavLevels(path, frames) { return __replCall('test.wavLevels', {path, frames}); }
};
// The player's catalog patch `patch` (its display path) for `pluginId`. Given `instance`
// (a track instance of the plugin; `created:true` when it is new), the patch goes into
// it: null when it went in directly (finishing after the call returns), else a state
// file to load into the instance. Without `instance`, a state file, for which a new
// instance may be made and discarded; fails for Altitude, Apricot, Dexed, Floe and JC303,
// whose patches take the live instance.
repl.patchState = function(options) {
    return __replCall('patchState', {format:options.format, pluginId:options.pluginId, patch:options.patch,
        instance:options.instance, created:options.created === true});
};
// A state file like `stateFile` with which sforzando reads every sample whole before it plays
// (`streaming="0"`), as a render faster than realtime needs; `stateFile` itself when it is not
// sforzando's. An instance of the same sfz that streams makes the others stream too.
repl.wholeSamples = function(stateFile) { return __replCall('wholeSamples', {stateFile}); };
// One sforzando instance that no track holds: while it lives, others of the same sfz share the
// samples it read (ADR 0088). hold({format, pluginId, stateFile, snippet}) loads the state into
// a new one in place of the one held; one with the same sfz stays, returning false. release()
// lets it go, as do the run of a picked snippet other than `snippet`, a project load and the
// app's end.
repl.heldInstance = {
    hold({format, pluginId, stateFile, snippet}) {
        return __replCall('heldInstance.hold', {format, pluginId, stateFile, snippet});
    },
    release() { __replCall('heldInstance.release', {}); }
};
// Fails on a patch ({format, pluginId, patch}) or effect preset ({format, pluginId,
// preset, value}) that repl.patchState or repl.effectState could not read.
repl.patchCheck = function(options) {
    return __replCall('patchCheck', {format:options.format, pluginId:options.pluginId, patch:options.patch,
        preset:options.preset, value:options.value});
};
// cat-plugin-player's shared catalog and Role / Kind classifier. Selection stays in JS.
repl.patchCatalog = function(options) {
    return __replCall('patchCatalog', {role:options.role, kind:options.kind});
};
// Reads the catalog again in the background; the next patchCatalog waits for it.
repl.reloadPatchCatalog = function() { return __replCall('patchCatalog.reload', {}); };
// Every patch of each instrument plugin; given `plugin`, of the one with that name only,
// without the tens of ms that the whole catalog takes to reach the script.
repl.catalogInstruments = function(options) {
    return __replCall('patchCatalog.instruments', {plugin:options?.plugin});
};
// Drum kits in catalog order: [{format, pluginId, plugin, patch, notes:[[pitch, name|null], ...]}].
repl.catalogDrumKits = function() { return __replCall('patchCatalog.drumKits', {}); };
// cat-plugin-player's effect presets: [{format, pluginId, plugin, preset, value, name, category, kind}],
// each ready for effect.use({format, plugin, preset, value, track}).
repl.catalogEffects = function() { return __replCall('effectCatalog', {}); };
// False while the patch or effect catalog is read on another thread (at startup, after a
// reload), when the catalog calls above would hold the UI until the read ends.
repl.catalogsReady = function() { return __replCall('catalogs.ready', {}); };
// note({instanceId, note, velocity, on, channel?, group?}) sends a Note On (or with `on`
// false a Note Off) now; velocity is 0..127, channel and group default to 0.
repl.midi = {
    controlChange: function(instanceId, controller, value) {
        return __replCall('midi.controlChange', {instanceId, controller, value});
    },
    note: function(options) {
        return __replCall('midi.note', {instanceId:options.instanceId, note:options.note,
            velocity:options.velocity, channel:options.channel ?? 0, group:options.group ?? 0,
            on:options.on === true});
    }
};
// The effect preset file `preset` (relative to the plugin's root) with the player's
// selector `value` inside it, for `pluginId`. `instance` and `created` are as in
// repl.patchState.
repl.effectState = function(options) {
    return __replCall('effectState', {format:options.format, pluginId:options.pluginId, preset:options.preset,
        value:options.value, instance:options.instance, created:options.created === true});
};

// cat-plugin-player's patch, effect or drum kit browser. poll() returns what arrived since the last call:
// {kind:'selected', format, pluginId, plugin, patch, stateFile} or {kind:'closed', error}.
// answer(error) replies to the last selected; the player offers the next one after it.
// open({track, kind, cell, current}) names the browsed track, which the cell of the chosen preset
// sets; kind is 'patch' (the default), 'effect' or 'kit'; cell:false writes no cell. `current`,
// {format, pluginId, plugin, preset, value}, is the sound to open on: `preset` a patch or a kit
// (a selection's `patch`), or an effect preset file with the selector `value` in it.
repl.patchBrowser = {
    open: function(options) {
        return __replCall('patchBrowser.open', {track:options.track, kind:options.kind,
            cell:options.cell, current:options.current});
    },
    poll: function() { return __replCall('patchBrowser.poll', {}); },
    answer: function(error) { return __replCall('patchBrowser.answer', {error:error === undefined ? null : error}); }
};

// Replace the Pattern list and the Song (in memory) at the GUI's next frame; the clips the
// ones before had on the timeline go, and the Song's ▶ writes the new one. patterns: [{trackId, events:[{tick, words}]}]
// (one 4/4 measure, 480 ticks a beat, UMP words); placements: [{pattern, lane, measure}],
// pattern and lane as indexes (lane 0 by default) and measure from 1.
repl.patternSong = {
    replace(song) { __replCall('patternSong.replace', song); },
    // The patterns and Song of `repl.project.catSmfEditorSource()`, in place of the ones
    // before, the project's MIDI clips staying until the first audition or ▶. A stale source
    // empties them and throws. Without the GUI it does nothing.
    restore(source) {
        const clipIds = uapmd.sequencer.getTrackInfos().flatMap(track =>
            uapmd.timeline.getClips(track.trackId).filter(clip => clip.clipType === 'midi')
                .map(clip => clip.clipId));
        __replCall('patternSong.restore', {source, clipIds});
    },
    // The Song pane's ▶ at the GUI's next frame, after a replace in the same cell.
    play() { __replCall('patternSong.play', {}); }
};

repl.editor = {
    // Puts `text` in the place of `old` in the script editor, as one undo step at the GUI's
    // next frame. `old`, or one of them when it is an array, has to be exactly once in the
    // code run last, or else in the whole editor. The focus and the caret stay.
    replace(old, text) { __replCall('editor.replace', {old:[old].flat(), new:text}); }
};

repl.ui = {
    showLayoutHistory() { __replCall('ui.layoutHistory.show', {}); },
    // Choose from the layouts of layout-presets.toml, each shown in place while selected.
    showLayoutPresets() { __replCall('ui.layoutPresets.show', {}); },
    // Bring a pane to the front by its layout view ('editor', 'main', 'timeline', 'console',
    // 'scope', 'log', 'reference' or an enabled extension's view such as 'builtin/keyboard'),
    // docking it if no tree has it (a closed pane opens again). Without the GUI it does nothing.
    showPane(name) { __replCall('ui.showPane', {name}); },
    // Close every pane, editor and repl.ui windows included, as their tabs' × would.
    closeAllPanes() { __replCall('ui.closeAllPanes', {}); },
    // Replace the dock layout with a config-style root tree. A named extension view can
    // include its input (as in openExtension). Auto-save mode archives the previous layout.
    replaceLayout(root) { __replCall('ui.replaceLayout', {root}); },
    // Widgets: label, slider and checkbox with binding:{instanceId, parameterId}, and
    // choice with options:[text...], value (index) and segmented (buttons in a row),
    // and text with value (string, submitted by pressing Enter).
    show: function(definition) { return __replCall('ui.show', {definition:definition}); },
    // {open, values}: values maps widget ids to selected indices and submitted strings.
    poll: function(id) { return __replCall('ui.poll', {id:id}); },
    // Set the error border for the submitted text, provided it still matches value.
    setTextInvalid(id, widget, value, invalid) { return __replCall('ui.setTextInvalid', {id, widget, value, invalid}); },
    close: function(id) { return __replCall('ui.close', {id:id}); },
    // Turn an extension view on at once (the rest of the cell can open it) and keep it on
    // at the next startup. It docks no pane.
    enableExtension(view) { __replCall('ui.enableExtension', {view}); },
    // Open a named instance of an enabled DLL view in the current layout.
    // The same view and instance keep their existing pane. Auto layout saves the pane.
    // For builtin/scope, input can select {trackId, nodeId, direction:'input'|'output', bus}.
    // builtin/scope input: {trackId, nodeId, direction, bus, midiNodeId?}.
    // Omit nodeId for a track's main output (direction:'output', bus:0).
    // midiNodeId reads the last Note On from that node's MIDI input on the same track.
    // builtin/note-flow input: {trackId}, the track whose MIDI clips it shows.
    // builtin/event-list input: {trackId}, the track whose MIDI clip events it lists.
    // builtin/spectrum, builtin/lissajous and builtin/spectrogram input: as builtin/scope.
    // Spectrum Overlay, Spectrum Delta, Lissajous Overlay and Gain Delta input:
    // {pre, post}, each a scope endpoint ({trackId, nodeId, direction, bus}).
    openExtension: function(view, instance, input) { return __replCall('ui.openExtension', {view, instance, input}); },
    // Extension panes in the current dock and floating windows, as {view, instance, closable}.
    // Unnamed panes have instance: null.
    listExtensionPanes() { return __replCall('ui.listExtensionPanes', {}); },
    // Close the pane identified by instance (null for an unnamed pane) if closable and present.
    closeExtension(view, instance) { __replCall('ui.closeExtension', {view, instance}); },
    // One central modal. Poll returns selected option indices and an apply/cancel action.
    choices: {
        open: function(fields) { return __replCall('ui.choices.open', {fields}); },
        poll: function() { return __replCall('ui.choices.poll', {}); },
        close: function() { return __replCall('ui.choices.close', {}); }
    },
    // A viewport of colored hit regions and an optional {title, checkbox, checked, button} header.
    // Poll returns {open, events} and, with a header, checked;
    // `button` is the text of a button whose click emits {kind:'button'}.
    // Primary capture emits down/move/up; right presses and vertical mouse wheel events
    // emit secondary and wheel for the hovered region.
    // While the pane has the focus, keys without modifiers emit {kind:'keydown'|'keyup', key}, with
    // the names of keybinds.toml. Losing the focus emits the keyup of the held ones.
    // Coordinates are normalized to the event's region.
    surface: {
        show: function(definition) { return __replCall('ui.surface.show', {definition}); },
        poll: function(id) { return __replCall('ui.surface.poll', {id}); },
        // Changes the look of shown regions, {<region number>: {enabled, label, image, pulse}};
        // what is left out stays. A region that is not enabled is dark; its events still arrive.
        // `label` is a list of lines for its top left; where they don't all fit, the first and the
        // last stay. `image` is {format, pluginId}: cat-plugin-player's image of that plugin, if it has
        // one, is drawn pale behind the label. `pulse:true` lights the region once, and it fades.
        update: function(id, regions) { return __replCall('ui.surface.update', {id, regions}); },
        setTitle: function(id, title, padGainInstance) {
            return __replCall('ui.surface.setTitle', {id, title, padGainInstance});
        }
    },
    // A modal with an OK button; several wait in the order given.
    dialog: function(title, text) { return __replCall('ui.dialog', {title:title, text:text}); }
};

// Session-only UAPMD transport state; samples use the engine's current sample rate.
repl.timeline = {
    setLoop: function(startSamples, endSamples) {
        if (!(Number.isSafeInteger(startSamples) && startSamples >= 0 &&
              Number.isSafeInteger(endSamples) && endSamples > startSamples))
            throw new Error('Invalid loop range');
        return __replCall('timeline.setLoop', {startSamples:startSamples, endSamples:endSamples});
    },
    clearLoop: function() { return __replCall('timeline.clearLoop', {}); },
    // The WAV file `filepath` as an audio clip on the track at `positionSamples`; with
    // `history:false` outside the undo history, for a clip that no undo is to take away.
    addAudioClip: function(trackId, filepath, positionSamples, {history = true} = {}) {
        return __replCall('timeline.addAudioClip', {trackId, filepath, positionSamples, history});
    }
};

// Experimental session-only native source. Owns the selected track's MIDI input.
// set({track, steps:[[MIDI pitches]], bpm, beats, gate:(0,1], velocity:1..65535}); `[]` rests.
// `tracks:[...]` sends the pattern to up to eight distinct tracks instead of `track`.
// replaces the complete pattern at the next step; initial set starts at step 0. With another
// `track` it ends the notes it holds there, and goes on in time on the new one.
// Rust evolve.dll uses the audio sample clock; gate:1 ties common notes.
// C++ only adapts UAPMD callbacks and UMP JR timestamps.
// It plays with the transport; with `free:true` also while that stands.
// Stop stops playback; clear also removes the pattern. Not part of project save.
repl.sequence = {
    pending: function() { return __replCall('sequence.pending', {}); },
    // How many steps have begun since clear(); those of an evolving loop don't count.
    steps: function() { return __replCall('sequence.steps', {}); },
    set: function(plan) {
        if (repl.arpeggio.view) repl.arpeggio.clear();
        const result = __replCall('sequence.set', plan);
        repl.sequence.view = JSON.parse(JSON.stringify(plan));
        return result;
    },
    clear: function() {
        if (globalThis.evolveLoop) globalThis.evolveLoop.stop();
        if (repl.arpeggio.view) repl.arpeggio.clear();
        const result = __replCall('sequence.clear', {});
        delete repl.sequence.view;
        return result;
    },
    choose: function(candidates, previous, maxLeap, pin = null) {
        return __replCall('sequence.choose', {candidates, previous, maxLeap, pin});
    }
};

// One voice on a track beside its clips, on the audio clock while the transport plays. Not part
// of project save. repl.sequence's set and clear end it.
// set({track, notes:[{tick, length, pitch, velocity:1..127}], loopTicks, bpm}) loops the notes
// (480 ticks a beat, in order, one at a tick). When the master track holds the tempos of a song,
// they and the transport's position decide the speed and the place instead of `bpm`; `songEnd`
// (samples) then loops the transport from 0 to there.
// While it plays, set goes on from the same place: the sounding note lasts until the first of
// the new notes begins, without a gap.
// clear() ends the sounding note, and the loop of `songEnd` unless another range replaced it;
// the next set starts from the beginning.
// view: a copy of what plays, or undefined.
// place(): {sample, tick}, the tick of the notes at the track's timeline sample where the last
// block that played them ended; null before one did.
repl.arpeggio = (() => {
    function endLoop() {
        const {loopEnabled, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
        if (loopEnabled && loopStartSamples === 0 && loopEndSamples === repl.arpeggio.view?.songEnd)
            repl.timeline.clearLoop();
    }
    function set({track, notes, loopTicks, bpm, songEnd}) {
        __replCall('arpeggio.set', {track, notes, loopTicks, bpm});
        if (songEnd !== repl.arpeggio.view?.songEnd) {
            endLoop();
            if (songEnd !== undefined) repl.timeline.setLoop(0, songEnd);
        }
        repl.arpeggio.view = JSON.parse(JSON.stringify({track, notes, loopTicks, bpm, songEnd}));
    }
    function clear() {
        endLoop();
        delete repl.arpeggio.view;
        __replCall('arpeggio.clear', {});
    }
    const place = () => __replCall('arpeggio.place', {});
    return {set, clear, place};
})();

// Notes of the clip `clipId` (a uapmd.timeline clip id), named by getClipNotes' noteId.
// cut returns how many notes it cut; paste puts the clipboard's first note at `tick`
// and returns the pasted notes' noteIds. Both save the clip.
repl.pianoRoll = {
    revoice: function(clipId, pitches) { return __replCall('pianoRoll.revoice', {clipId, pitches}); },
    cut: function(clipId, noteIds) {
        if (!Array.isArray(noteIds) || !noteIds.every(id => typeof id === 'string')) throw new Error('Invalid note ids');
        return __replCall('pianoRoll.cut', {clipId:clipId, noteIds:noteIds});
    },
    paste: function(clipId, tick) {
        if (!(Number.isInteger(tick) && tick >= 0)) throw new Error('Invalid paste tick');
        return __replCall('pianoRoll.paste', {clipId:clipId, tick:tick});
    }
};

// Step sequencer panes by instance name (the openExtension instance; headless needs no pane).
// select(instance, {trackId?, measure?, notes?}), do(instance, action) and state(instance) return
// {trackId, clipId, measure, steps, rows:[pitch, highest first], labels:[by row], rowSet,
//  cells:[row][step] {kind:'empty'|'head'|'continuation', aligned}, outside:[row][step],
//  cursor:{pitch, step}, playing:step|null, tonic, a, b, loop, solo, zoom, error}.
// `notes`:[[pitch, name|null], ...] lists the rows in place of the row set's, beside the pitches
// the clip holds; it stays until the pane shows another track or `notes:[]`.
// action: 'row-next'|'row-prev'|'step-next'|'step-prev'|'octave-up'|'octave-down'|'toggle'|
//  'extend'|'shorten'|'page-next'|'page-prev'|'filter'|'a-prev'|'a-next'|'b-prev'|'b-next'|
//  'loop'|'solo'|'stop'|'undo'|'cancel', or {click:{pitch, step}}, {listen:pitch},
//  {rows:'chromatic'|'scale'|'penta'|'chord'}, {draw:[{pitch, step}, ...]},
//  {resize:{pitch, step, toStep}}, {zoom:number},
//  {harmony:{key:'C'|'F#'|'Bb'|0..11, scale:'major'|'minor', chords:[{measure, beat?, chord}]}}.
// Steps count from 0. An edit is one undo step of uapmd's history. An edit or 'undo' while
// repl.render runs cancels the render, whose open history step would refuse it (ADR 0076).
(() => {
    const auditionTask = 'stepSequencer.audition';
    let sounding = null;
    const note = (target, on) => repl.midi.note({...target, velocity: on ? 100 : 0, on});
    function silence() {
        repl.tasks.cancel(auditionTask);
        if (sounding) note(sounding, false);
        sounding = null;
    }
    function read(instance, trackId) {
        const tracks = uapmd.sequencer.getTrackInfos();
        trackId ??= __replCall('stepSequencer.trackId', {instance}) ?? tracks[0]?.trackId;
        const trackIndex = tracks.findIndex(track => track.trackId === trackId);
        if (trackIndex < 0) throw new Error(`stepSequencer: no track ${trackId}`);
        const clips = uapmd.timeline.getClips(trackId);
        const events = Object.fromEntries(clips.filter(clip => clip.clipType === 'midi')
            .map(clip => [clip.clipId, uapmd.timeline.getClipUmpEvents(clip.clipId).events]));
        const {tempos, signatures} = __replCall('timeline.tempoMap', {});
        return {trackId, trackIndex, events, snapshot: {state: uapmd.timeline.getState(),
            sampleRate: uapmd.sequencer.getSampleRate(), view: {tempos, signatures},
            tracks: [{trackIndex, trackId, clips}]}};
    }
    function finished(jobId) {
        const deadline = Date.now() + 1000;
        let job = uapmd.mutations.getJob(jobId);
        while (job.state === 'pending' || job.state === 'running') {
            if (Date.now() >= deadline) throw new Error('stepSequencer: the edit took over 1 s');
            // Without the tasks: one of them may open a history step, as a render does.
            __replCall('control.processEvents', {});
            job = uapmd.mutations.getJob(jobId);
        }
        if (job.state !== 'completed') throw new Error(`stepSequencer: ${JSON.stringify(job)}`);
    }
    function write({clipId, remove, add}) {
        const {sequencer, timeline} = uapmd;
        const begun = sequencer.beginCompound('step-sequencer');
        if (!begun.success) throw new Error(`stepSequencer: ${begun.error}`);
        let failed = null;
        // `remove` runs from the highest index, so the indices still to remove stay put.
        for (const index of remove)
            if (!failed && !timeline.removeUmpEvent(clipId, index)) failed = `event ${index} was not removed`;
        for (const {tick, words} of add)
            if (!failed && !timeline.addUmpEvent(clipId, tick, words)) failed = `${words} at ${tick} was not added`;
        finished((failed ? sequencer.cancelCompound() : sequencer.endCompound()).jobId);
        if (failed) throw new Error(`stepSequencer: ${failed} to ${clipId}`);
    }
    // A stop or seek takes effect in the next audio block.
    function nextBlock() {
        const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
        const before = blocks();
        const deadline = Date.now() + 1000;
        while (blocks() === before) {
            if (Date.now() >= deadline) throw new Error('stepSequencer: no audio block in 1 s');
            repl.processEvents();
        }
    }
    function play({startSamples, endSamples, startSeconds}) {
        const sequencer = uapmd.sequencer;
        uapmd.audio.setEngineEnabled(true);
        if (startSamples !== undefined) repl.timeline.setLoop(startSamples, endSamples);
        // `startPlayback` plays from 0; a stopped transport resumes at the jumped position.
        if (uapmd.timeline.getState().isPlaying) {
            sequencer.stopPlayback();
            nextBlock();
        }
        sequencer.jumpPlayback(startSeconds);
        nextBlock();
        sequencer.resumePlayback();
    }
    function perform(context, effects) {
        if (effects.write) write(effects.write);
        const instanceId = include('builtin/lib/plugins.js').instrumentOn(context.trackIndex);
        if (instanceId >= 0)
            for (const {pitch, channel, group} of effects.noteOffs)
                note({instanceId, note: pitch, channel, group}, false);
        if (effects.undo && uapmd.sequencer.getHistoryState().canUndo) finished(uapmd.sequencer.undo().jobId);
        if (effects.stopAudition || effects.audition) silence();
        if (effects.audition && instanceId >= 0) {
            const {pitch, channel, group} = effects.audition;
            sounding = {instanceId, note: pitch, channel, group};
            note(sounding, true);
            repl.tasks.every(auditionTask, 350, silence);
        }
        for (const {trackId, solo} of effects.solo) __replCall('timeline.trackMix', {trackId, solo});
        if (effects.play) play(effects.play);
        if (effects.stop && uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
        if (effects.clearLoop) repl.timeline.clearLoop();
    }
    const state = instance => __replCall('stepSequencer.state', {instance, context: read(instance)});
    function call(api, instance, args, trackId) {
        // Before the clip is read: taking back the render's track puts the timeline back too.
        if (args.action !== undefined && __replCall('stepSequencer.edits', {instance, action:args.action}))
            repl.render.cancel();
        const context = read(instance, trackId);
        perform(context, __replCall(api, {instance, context, ...args}));
        return state(instance);
    }
    repl.stepSequencer = {
        select: (instance, target = {}) => call('stepSequencer.select', instance, {target}, target.trackId),
        do: (instance, action) => call('stepSequencer.do', instance, {action}),
        state
    };
})();
