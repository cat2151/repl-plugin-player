// The pads of a plugin with `repeat` and `octave`: the notes at the plugins' inputs.
// %% initialize the probes
globalThis.padRepeat = (() => {
    const id = 'E2E pad repeat';
    const format = 'CLAP';
    const surge = {format, plugin:'Surge XT', pluginId:'org.surge-synth-team.surge-xt',
        patches:['patches_factory/Templates/Init Saw.fxp']};
    const pluginId = 'co.midilab.JC303';
    const repeating = repl.catalogInstruments().find(group => group.format === format && group.pluginId === pluginId);
    if (!repeating || !Array.from({length:uapmd.catalog.getCount()}, (_, i) => uapmd.catalog.getPluginAt(i))
        .some(p => p.format === format && p.pluginId === pluginId)) {
        console.log('pad-repeat: skipped, because JC-303 is not installed');
        return;
    }
    const padCount = 16, instrumentCount = 2, note = 60, keyNote = 55;
    const xyNotes = [62, 67, 69, 74];
    const repeat = {bpm:128, beats:0.25, gate:0.5}, octave = -1, yParameter = 'Cutoff';
    const {sequencer} = uapmd;
    const {poll, update} = repl.ui.surface;
    const {catalogInstruments} = repl;
    const pending = [], enabled = new Set(), pulses = [];

    // Opens the pads: Surge XT in region 1, JC-303 in region 2. The trace begins with them.
    function open() {
        uapmd.audio.setEngineEnabled(false);
        e2e.assert(e2e.waitFor(() => !repl.test.observe().dispatcherPlaying, 5000), 'The audio did not stop');
        repl.test.loopTrace(true);
        enabled.clear();
        repl.catalogInstruments = options => [surge, repeating]
            .filter(group => !options || group.plugin === options.plugin).map(group => ({...group}));
        repl.ui.surface.poll = surfaceId => {
            const frame = poll(surfaceId);
            if (surfaceId === id) frame.events.push(...pending.splice(0));
            return frame;
        };
        repl.ui.surface.update = (surfaceId, regions) => {
            update(surfaceId, regions);
            for (const [region, look] of Object.entries(regions)) {
                if (look.enabled) enabled.add(Number(region));
                if (look.pulse) pulses.push(Number(region));
            }
        };
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:xyNotes, controller:1, color:[45, 56, 76]},
            first:{format, plugin:surge.plugin}, instrumentNote:note, instrumentChord:'bIIIM7',
            perPlugin:{[pluginId]:{octave, yParameter, repeat}}, keyboard:{rows:['A'], scale:[keyNote]},
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin:surge.plugin, patch:surge.patches[0],
                notes:Array.from({length:padCount - instrumentCount - 1}, (_, i) => 36 + i), percussion:[49]}
        });
        e2e.assert(e2e.waitFor(() => enabled.size === padCount, 20000), `Only pads ${[...enabled]} were enabled`);
    }
    function close() {
        globalThis.performancePadSession?.();
        Object.assign(repl.ui.surface, {poll, update});
        repl.catalogInstruments = catalogInstruments;
    }
    // Events of one poll: [kind, region, x, y], or [kind] of the one key.
    function send(...events) {
        pending.push(...events.map(([kind, region, x = 0.5, y = 0.5]) => ({kind, region, x, y, key:'A'})));
        e2e.assert(e2e.waitFor(() => !pending.length, 3000), 'The pads did not poll');
    }
    // What reaches the plugins while `play` runs and 200 ms later, and that nothing does after that.
    function record(play) {
        const from = e2e.trace().events.length;
        play();
        e2e.wait(200);
        const events = e2e.trace().events.slice(from);
        e2e.wait(400);
        e2e.assert(e2e.trace().events.length === from + events.length, 'Notes went on 200 ms after the release');
        const held = new Map();
        for (const {instance, note, on} of events) held.set(instance + '/' + note, (held.get(instance + '/' + note) || 0) + (on ? 1 : -1));
        e2e.assert([...held.values()].every(count => count === 0), `Notes hang: ${JSON.stringify([...held])}`);
        return events;
    }
    const ms = frames => frames * 1000 / sequencer.getSampleRate();
    const step = 60000 / repeat.bpm * repeat.beats;
    // The pitches of each onset, whose onsets are one step apart.
    function steps(events) {
        const onsets = [];
        for (const [frame, pitch] of e2e.ons(events)) {
            if (onsets[onsets.length - 1]?.frame !== frame) onsets.push({frame, pitches:[]});
            onsets[onsets.length - 1].pitches.push(pitch);
        }
        const intervals = onsets.slice(1).map(({frame}, i) => ms(frame - onsets[i].frame));
        e2e.assert(intervals.length >= 5 && intervals.every(interval => Math.abs(interval - step) <= 1),
            `Not every ${step} ms: ${intervals}`);
        return onsets.map(({pitches}) => pitches);
    }
    return {open, close, send, record, steps, pulses, note, keyNote, xyNotes, octave, pluginId, yParameter, repeatingRegion:2, otherRegion:1};
})();

// %% repeat the held note, chord and XY notes of one plugin only
if (globalThis.padRepeat) {
    const {open, close, send, record, steps, pulses, note, keyNote, xyNotes, octave, pluginId, yParameter, repeatingRegion, otherRegion} = padRepeat;
    // One light for each onset. The last note may start as the pad is released.
    const lit = (region, onsets) => {
        const got = pulses.splice(0);
        e2e.assert(got.every(pulse => pulse === region) && got.length <= onsets && got.length >= onsets - 1,
            `${onsets} onsets of region ${region} lit ${got}`);
    };
    const lower = pitch => pitch + 12 * octave;
    const hold = 1200;
    const x = i => (i + 0.5) / xyNotes.length;
    const {controlChange} = repl.midi;
    try {
        open();
        const playing = () => uapmd.timeline.getState().isPlaying;
        e2e.assert(!playing(), 'The transport was running');

        const pad = steps(record(() => { send(['down', repeatingRegion]); e2e.wait(hold); send(['up', repeatingRegion]); }));
        e2e.assert(pad.every(pitches => e2e.same(pitches, [lower(note)])), `Pad: ${JSON.stringify(pad)}`);
        lit(repeatingRegion, pad.length);

        const [chord] = cmrt_chord.note_progression('bIIIM7');
        const chords = steps(record(() => {
            send(['wheel', repeatingRegion], ['down', repeatingRegion]);
            e2e.wait(hold);
            send(['up', repeatingRegion], ['wheel', repeatingRegion]);
        }));
        e2e.assert(chords.every(pitches => e2e.same(pitches, chord.map(lower))), `Chord: ${JSON.stringify(chords)}`);
        lit(repeatingRegion, chords.length);

        // The notes follow x in time, also when one poll has more changes than the sequence
        // can queue, and y sets the parameter alone.
        const sent = [];
        repl.midi.controlChange = (...args) => { sent.push(args); return controlChange(...args); };
        const jc = uapmd.instance(uapmd.sequencer.getTrackInfos().flatMap(track => track.nodes)
            .find(node => node.pluginId === pluginId).instanceId);
        const cutoff = jc.getParameters().find(p => p.name === yParameter);
        const cutoffs = [];
        const readCutoff = () => cutoffs.push(jc.getParameterValue(cutoff.id));
        const xy = steps(record(() => {
            send(['down', 0, x(0), 0.5]);
            e2e.wait(hold);
            readCutoff();
            send(['move', 0, x(1), 0.5]);
            e2e.wait(hold / 2);
            send(['move', 0, x(1), 0]);
            e2e.wait(hold / 2);
            readCutoff();
            send(...Array.from({length:12}, (_, i) => ['move', 0, x(i % 3), 0]), ['move', 0, x(3), 0]);
            e2e.wait(hold);
            send(['up', 0, x(3), 0]);
        })).map(pitches => pitches.join());
        e2e.assert(e2e.same([...new Set(xy)].filter(pitch => pitch !== String(lower(xyNotes[2]))), [0, 1, 3].map(i => String(lower(xyNotes[i])))),
            `XY: ${xy}`);
        lit(repeatingRegion, xy.length);
        e2e.assert(!sent.length, `XY controller: ${JSON.stringify(sent)}`);
        e2e.assert(Math.abs(cutoffs[0] - 64 / 127) < 0.01 && Math.abs(cutoffs[1] - 1) < 0.01, `XY parameter: ${cutoffs}`);

        // A key holds its note, also beside the repetition.
        const pitches = events => e2e.ons(events).map(([, pitch]) => pitch);
        const key = pitches(record(() => { send(['keydown']); e2e.wait(hold); send(['keyup']); }));
        e2e.assert(e2e.same(key, [lower(keyNote)]), `Key: ${key}`);
        lit(repeatingRegion, key.length);
        const both = pitches(record(() => {
            send(['down', repeatingRegion]);
            e2e.wait(hold / 2);
            send(['keydown']);
            e2e.wait(hold / 2);
            send(['keyup'], ['up', repeatingRegion]);
        }));
        e2e.assert(both.filter(pitch => pitch === lower(keyNote)).length === 1 && both.filter(pitch => pitch === lower(note)).length >= 8,
            `Key and pad: ${both}`);
        lit(repeatingRegion, both.length);

        const others = [['down', otherRegion], ['down', 0, x(0)]].map(press => e2e.ons(record(() => {
            send(press);
            e2e.wait(hold);
            send(['up', press[1]]);
        })).map(([, pitch]) => pitch));
        e2e.assert(e2e.same(sent.map(([, controller, value]) => [controller, value]), [[1, 64]]), `Another plugin's controller: ${JSON.stringify(sent)}`);
        e2e.assert(e2e.same(others, [[note], [xyNotes[0]]]), `Another plugin: ${JSON.stringify(others)}`);
        lit(otherRegion, others.length);
        e2e.assert(!playing(), 'The pads started the transport');
        ({pad:pad.length, chords:chords.length, xy});
    } finally {
        repl.midi.controlChange = controlChange;
        close();
    }
}

// %% repeat while evolve plays its own tracks
if (globalThis.padRepeat) {
    const {open, close, send, xyNotes, octave, repeatingRegion} = padRepeat;
    const mode = include('builtin/lib/evolve-mode.js');
    try {
        const pool = mode.enter(Array.from({length:2}, () => ({format:'CLAP', plugin:'Surge XT'})));
        open();
        include('builtin/lib/evolve-loop.js').start({mode:'sequence', pool,
            sounds:{role:'chord', kind:'pad'}, crossfade:{holdMs:5000, fadeMs:1000, everyMs:25},
            progression:'CM7-FM7', inversions:[0, 1, 2, 3], octaves:[-1, 0, 1], maxLeap:7,
            range:{min:41, max:91, low:60, high:71}, bpm:120, beats:4, velocity:18000, everyMs:250});
        const jc = uapmd.sequencer.getTrackInfos().flatMap(track => track.nodes)
            .find(node => node.pluginId === 'co.midilab.JC303').instanceId;
        const from = e2e.trace().events.length;
        // The loop's next chord waits for seconds, which must not hold back the notes of the pad.
        e2e.assert(e2e.waitFor(() => repl.sequence.pending(), 5000), 'The loop published no chord');
        const pattern = globalThis.evolveLoop.pattern;
        send(['down', repeatingRegion], ['up', repeatingRegion], ['down', 0, 0, 0.5]);
        for (let i = 0; i < 12; ++i) {
            e2e.wait(150);
            send(['move', 0, i % 2 ? 0 : 0.99, 0.5]);
        }
        e2e.wait(300);
        const expected = xyNotes[0] + 12 * octave;
        const played = e2e.trace().events.slice(from).filter(event => event.instance === jc);
        send(['up', 0, 0, 0.5]);
        e2e.assert(e2e.ons(played).slice(-2).every(([, pitch]) => pitch === expected), `XY: ${JSON.stringify(e2e.ons(played))}`);
        e2e.assert(e2e.waitFor(() => globalThis.evolveLoop?.pattern !== pattern, 10000), 'The evolving loop stopped');
        ({notes:e2e.ons(played).length});
    } finally {
        close();
        mode.end();
    }
}
