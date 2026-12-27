// repl.buffers, repl.render, repl.audio.slice and repl.sfzState on the real engine:
// a drum kit through TONE3000 and a slice played by sforzando each render into a
// buffer that is not silent, while the user's tracks, clips, plugin instances and undo
// history stay as they were. Test-owned material; needs sforzando's CR-909 and TONE3000.

// %% helpers
globalThis.bufferRender = (() => {
    const {assert, same} = e2e;
    const patch = include('builtin/lib/patch.js');
    const effect = include('builtin/lib/effect.js');

    function snapshot() {
        const tracks = uapmd.sequencer.getTrackInfos();
        return {tracks, clips:tracks.map(t => uapmd.timeline.getClips(t.trackId)),
            history:uapmd.sequencer.getHistoryState(), instances:repl.test.instances()};
    }

    // RMS in dBFS of a 32-bit float WAV's samples.
    function rmsDb(bytes) {
        const view = new DataView(Uint8Array.from(bytes).buffer);
        let at = 12;
        while (String.fromCharCode(...bytes.slice(at, at + 4)) !== 'data') at += 8 + view.getUint32(at + 4, true);
        const count = view.getUint32(at + 4, true) / 4;
        let sum = 0;
        for (let i = 0; i < count; ++i) sum += view.getFloat32(at + 8 + i * 4, true) ** 2;
        return 10 * Math.log10(sum / count);
    }

    // Starts the render and waits for it within 40 s.
    function render(options) {
        const id = repl.render.start(options);
        const end = Date.now() + 40000;
        let job;
        while ((job = repl.render.poll(id)).state === 'running') {
            assert(Date.now() < end, 'The render took over 40 s');
            e2e.wait(20);
        }
        assert(job.state === 'completed', 'Render failed: ' + job.error);
        return job.result;
    }

    // The render must not leave anything behind it.
    function unchanged(before, what) {
        repl.processEvents();
        const after = snapshot();
        for (const key of Object.keys(before))
            assert(same(before[key], after[key]), `${what} changed ${key}: ${JSON.stringify(before[key])} -> ${JSON.stringify(after[key])}`);
    }

    const kit = {format:'CLAP', plugin:'sforzando', patch:'Free Sounds/Programs/Analog Industries/CR-909/main.sfz'};
    const amp = {format:'CLAP', plugin:'TONE3000', preset:'Factory/Ampeg Bass Drive.t3kpreset', value:'Ampeg Bass Drive'};
    return {assert, snapshot, rmsDb, render, unchanged, kit, amp, patch, effect};
})();
'ok';

// %% put writes the buffer's file
{
    const {assert, same} = e2e;
    const bytes = mmlabc_to_smf.mml_to_smf_bytes('o3 l16 c r f+ r d r f+ r c c f+ r d r f+ f+');
    const path = repl.buffers.put('e2e-drum.mid', bytes);
    assert(/[\\/]repl-plugin-player[\\/]debug-buffers[\\/]e2e-drum\.mid$/.test(path), 'Unexpected path ' + path);
    assert(same(repl.file.read(path), bytes) && same(repl.buffers.get('e2e-drum.mid'), bytes), 'File differs from buffer');
    assert(repl.buffers.path('e2e-drum.mid') === path, 'path() differs from put()');
    assert(repl.buffers.list().some(b => b.name === 'e2e-drum.mid' && b.size === bytes.length), 'Not listed');
    path;
}

// %% the kit through TONE3000 renders and leaves no trace
(() => {
    const {assert, snapshot, rmsDb, render, unchanged, kit, amp, patch, effect} = bufferRender;
    const before = snapshot();
    const rate = uapmd.sequencer.getSampleRate();
    const result = render({midi:'e2e-drum.mid', output:'e2e-drum.wav', endSample:2 * rate, waitAudible:true,
        setup(track) {
            patch.use({...kit, track});
            effect.use({...amp, track});
        }});
    assert(result.frames === 2 * rate && result.channels === 2, 'Unexpected render ' + JSON.stringify(result));
    const db = rmsDb(repl.buffers.get('e2e-drum.wav'));
    assert(db > -60, `Render is silent: ${db} dBFS`);
    unchanged(before, 'The kit render');
    return {db, ...result};
})();

// %% a kit read whole is held by one instance off the tracks and the history
(() => {
    const {assert, snapshot, render, unchanged, kit, patch} = bufferRender;
    const before = snapshot();
    const holds = [];
    const {hold} = repl.heldInstance;
    repl.heldInstance.hold = options => { const read = hold(options); holds.push(read); return read; };
    const held = [];
    try {
        for (let i = 0; i < 2; ++i) {
            render({midi:'e2e-drum.mid', output:'e2e-whole.wav', endSample:uapmd.sequencer.getSampleRate(),
                waitAudible:true, setup(track) { patch.use({...kit, track, wholeFor:'e2e'}); }});
            const {instances, ...others} = snapshot();
            unchanged({...others, tracks:before.tracks, clips:before.clips, history:before.history}, 'The kit held');
            held.push(instances.filter(id => !before.instances.includes(id)));
        }
    } finally { repl.heldInstance.hold = hold; }
    assert(e2e.same(holds, [true, false]), 'Holds that read the samples: ' + holds);
    assert(held[0].length === 1 && e2e.same(held[0], held[1]), 'Held: ' + JSON.stringify(held));
    repl.heldInstance.release();
    unchanged(before, 'The kit let go');
    return {holds, held};
})();

// %% a slice played by sforzando renders and leaves no trace
(() => {
    const {assert, snapshot, rmsDb, render, unchanged, patch} = bufferRender;
    const slices = repl.audio.slice('e2e-drum.wav', 'e2e-drum.mid', 'e2e-slice-');
    assert(slices.length === 10 && slices[0] === 'e2e-slice-00.wav', 'Unexpected slices ' + slices);
    repl.buffers.put('e2e.sfz', [...'<region> sample=e2e-slice-00.wav pitch_keytrack=0 transpose=3 tune=16\n']
        .map(c => c.charCodeAt(0)));
    repl.buffers.put('e2e-one.mid', mmlabc_to_smf.mml_to_smf_bytes('c'));
    const before = snapshot();
    const rate = uapmd.sequencer.getSampleRate();
    const result = render({midi:'e2e-one.mid', output:'e2e-one.wav', endSample:rate / 2, waitAudible:true,
        setup(track) {
            const {instanceId} = patch.use({format:'CLAP', plugin:'sforzando', track});
            const loaded = uapmd.instance(instanceId).loadState(repl.sfzState({instanceId, sfz:'e2e.sfz'}));
            assert(loaded.success, 'sfz state: ' + loaded.error);
        }});
    const db = rmsDb(repl.buffers.get('e2e-one.wav'));
    assert(db > -60, `Sampler render is silent: ${db} dBFS`);
    unchanged(before, 'The sampler render');
    return {db, slices:slices.length, ...result};
})();

// %% next renders on the same track with its instrument, the effects off the signal
(() => {
    const {assert, snapshot, rmsDb, render, unchanged, kit, amp, patch, effect} = bufferRender;
    const before = snapshot();
    const rate = uapmd.sequencer.getSampleRate();
    const seen = {};
    const result = render({midi:'e2e-drum.mid', output:'e2e-next-drum.wav', endSample:rate, waitAudible:true,
        setup(track) {
            seen.kit = patch.use({...kit, track}).instanceId;
            seen.amp = effect.use({...amp, track}).instanceId;
        },
        next(first) {
            seen.first = first;
            return {midi:'e2e-one.mid', output:'e2e-next-one.wav', endSample:rate / 2, waitAudible:true,
                setup(track) {
                    const info = uapmd.sequencer.getTrackInfos()[track];
                    seen.effects = include('builtin/lib/plugins.js').effectsOn(track);
                    seen.clips = uapmd.timeline.getClips(info.trackId).length;
                    seen.ampKept = info.nodes.some(n => n.instanceId === seen.amp);
                    const {instanceId} = patch.use({format:'CLAP', plugin:'sforzando', track});
                    seen.sampler = instanceId;
                    const loaded = uapmd.instance(instanceId).loadState(repl.sfzState({instanceId, sfz:'e2e.sfz'}));
                    assert(loaded.success, 'sfz state: ' + loaded.error);
                }};
        }});
    assert(seen.first?.frames === rate, 'The first render: ' + JSON.stringify(seen.first));
    assert(result.frames === rate / 2, 'The last render is not the result: ' + JSON.stringify(result));
    assert(seen.sampler === seen.kit, `The sampler ${seen.sampler} is not the kit's instance ${seen.kit}`);
    assert(seen.effects.length === 0 && seen.ampKept && seen.clips === 0,
        'The track for next: ' + JSON.stringify(seen));
    for (const name of ['e2e-next-drum.wav', 'e2e-next-one.wav']) {
        const db = rmsDb(repl.buffers.get(name));
        assert(db > -60, `${name} is silent: ${db} dBFS`);
    }
    unchanged(before, 'The renders with next');
    return seen;
})();

// %% the tempos of a render leave the other tracks' clips and measures
// Two 4/4 measures at 120 that end with their last event, in a clip made here (the timeline has
// no tempo) and then in an imported one (it brings the timeline its tempo): the clip, the tempo
// map and the grid of the last measure are the same at every look while an SMF at 150 renders.
(() => {
    const {assert, unchanged, snapshot} = bufferRender;
    const trackId = e2e.trackId(0);
    const rate = uapmd.sequencer.getSampleRate();
    const made = () => {
        const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
        for (const [tick, word] of [[0, 0x20903c64], [480, 0x20803c00], [3360, 0x20903b64], [3840, 0x20803b00]])
            assert(uapmd.timeline.addUmpEvent(clipId, tick, [word]), 'Event rejected at ' + tick);
    };
    const imported = () => {
        repl.buffers.put('e2e-two.mid', mmlabc_to_smf.mml_to_smf_bytes('t120 c1 d1'));
        const added = uapmd.timeline.addMidiClip(trackId, 0, repl.buffers.path('e2e-two.mid'));
        assert(added.success, added.error);
    };
    repl.buffers.put('e2e-fast.mid', mmlabc_to_smf.mml_to_smf_bytes('t150 c d e f'));
    const look = () => {
        const {error, rows, cells} = repl.stepSequencer.state('e2e-render');
        return JSON.stringify({error, rows, cells, clips:uapmd.timeline.getClips(trackId),
            view:__replCall('timeline.tempoMap', {})});
    };
    const seen = [];
    for (const fill of [made, imported]) {
        fill();
        repl.stepSequencer.select('e2e-render', {trackId, measure:2});
        const before = snapshot(), shown = look();
        assert(JSON.parse(shown).error === null, 'Before the render: ' + shown);
        let looks = 0, rendering = 0;
        const id = repl.render.start({midi:'e2e-fast.mid', output:'e2e-fast.wav', endSample:60 * rate, setup() {}});
        const end = Date.now() + 40000;
        let job;
        while ((job = repl.render.poll(id)).state === 'running') {
            assert(Date.now() < end, 'The render took over 40 s');
            repl.processEvents();
            ++looks;
            if (uapmd.sequencer.getTrackInfos().length > before.tracks.length) ++rendering;
            const now = look();
            assert(now === shown, `While rendering: ${shown} -> ${now}`);
        }
        assert(job.state === 'completed' && rendering > 0, `${job.error}, ${rendering} looks while rendering`);
        assert(look() === shown, 'After the render: ' + look());
        unchanged(before, 'The render at another tempo');
        seen.push({looks, rendering});
        for (const clip of uapmd.timeline.getClips(trackId)) uapmd.timeline.removeClip(clip.clipId);
    }
    return seen;
})();

// %% a failing setup takes the track back and reports why
(() => {
    const {assert, snapshot, unchanged} = bufferRender;
    const before = snapshot();
    const id = repl.render.start({midi:'e2e-one.mid', output:'e2e-fail.wav', endSample:1000,
        setup() { throw new Error('e2e setup failure'); }});
    const end = Date.now() + 10000;
    let job;
    while ((job = repl.render.poll(id)).state === 'running') {
        assert(Date.now() < end, 'The failing render did not end');
        e2e.wait(20);
    }
    assert(job.state === 'error' && job.error.includes('e2e setup failure'), 'Unexpected ' + JSON.stringify(job));
    unchanged(before, 'The failed render');
    return job.error;
})();

// %% a cancelled render takes the track back at once
(() => {
    const {assert, snapshot, unchanged} = bufferRender;
    const before = snapshot();
    const start = () => repl.render.start({midi:'e2e-one.mid', output:'e2e-cancel.wav',
        endSample:120 * uapmd.sequencer.getSampleRate(),
        setup(track) { bufferRender.patch.use({...bufferRender.kit, track}); }});
    const ended = id => {
        repl.render.cancel();
        const job = repl.render.poll(id);
        assert(job.state === 'cancelled' && job.error === null, 'Unexpected ' + JSON.stringify(job));
        unchanged(before, 'The cancelled render');
    };
    // Before its history step is open, then while it renders.
    ended(start());
    const id = start();
    const end = Date.now() + 10000;
    while (!(repl.render.poll(id).progress > 0)) {
        assert(Date.now() < end, 'The render made no progress');
        repl.processEvents();
    }
    const {progress} = repl.render.poll(id);
    const at = Date.now();
    ended(id);
    const ms = Date.now() - at;
    assert(!repl.buffers.list().some(b => b.name === 'e2e-cancel.wav'), 'The cancelled render made its buffer');
    repl.render.cancel();
    return {progress, ms};
})();

// %% clear removes the buffers and their files
(() => {
    const {assert} = e2e;
    const path = repl.buffers.path('e2e-one.wav');
    repl.buffers.clear();
    assert(repl.buffers.list().length === 0, 'Buffers remain');
    assert(!repl.file.list(path.replace(/[\\/][^\\/]+$/, '')).some(f => f.name.startsWith('e2e')), 'Files remain');
    return 'cleared';
})();

// %% a render left running does not keep the app from closing
// The case ends here, so the app closes with the history step open and the render on, and an
// exit handler that removes a track before the render's, as the performance pads do.
(() => {
    const {assert, patch, kit} = bufferRender;
    const {sequencer} = uapmd;
    const before = include('builtin/lib/tracks.js').ensure(sequencer.getTrackInfos().length);
    repl.app.onExit('e2e-track', () => {
        const job = sequencer.removeTrack(before);
        const end = Date.now() + 10000;
        while (uapmd.mutations.getJob(job.jobId).state === 'pending') {
            assert(Date.now() < end, 'The track was not removed');
            repl.processEvents();
        }
        for (const until = Date.now() + 200; Date.now() < until;) repl.processEvents();
        assert(!sequencer.getTrackInfos().some(track => track.trackId === before), 'The track is still there');
    });
    const id = repl.render.start({output:'e2e-left.wav', endSample:120 * uapmd.sequencer.getSampleRate(),
        setup(track) { patch.use({...kit, track}); }});
    const end = Date.now() + 10000;
    while (!(repl.render.poll(id).progress > 0)) {
        assert(Date.now() < end, 'The render made no progress');
        repl.processEvents();
    }
    assert(repl.render.poll(id).state === 'running', 'The render ended too soon');
    repl.tasks.every('e2e-left', 10, () => {
        const {state, error} = repl.render.poll(id);
        assert(state === 'running', `The render left running: ${state}, ${error}`);
    });
    return 'left running';
})();
