// A phrase played on the keys of the performance pads repeats: the notes at the plugins' inputs.
// %% initialize the probes
globalThis.padPhrase = (() => {
    const id = 'E2E pad phrase', format = 'CLAP';
    const surge = {format, plugin:'Surge XT', pluginId:'org.surge-synth-team.surge-xt',
        patches:['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp']};
    const padCount = 16, padNote = 84, xyNote = 86, bpm = 128;
    const pitches = {A:48, S:51, D:53, F:55, G:58, Q:60, W:63};
    const {sequencer} = uapmd;
    const {poll, update} = repl.ui.surface;
    const {catalogInstruments, patchState} = repl;
    const pending = [], enabled = new Set(), pulses = [], loads = [];

    // Opens the pads of `groups`, whose instances `loads` lists. The trace begins with them.
    function open({groups = [surge], instrumentCount = 2, perPlugin} = {}) {
        if (!globalThis.performancePadSession) {
            uapmd.audio.setEngineEnabled(false);
            e2e.assert(e2e.waitFor(() => !repl.test.observe().dispatcherPlaying, 5000), 'The audio did not stop');
            repl.test.loopTrace(true);
        }
        enabled.clear();
        loads.length = 0;
        repl.catalogInstruments = options => groups
            .filter(group => !options || group.plugin === options.plugin).map(group => ({...group}));
        repl.patchState = options => {
            const result = patchState(options);
            loads.push(options.instance);
            return result;
        };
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
            id, width:960, height:512, xy:{notes:[xyNote], controller:1, color:[45, 56, 76]},
            first:{format, plugin:surge.plugin}, instrumentNote:padNote, instrumentChord:'bIIIM7', perPlugin,
            keyboard:{rows:['ASDFG', 'QWERT'], scale:[48, 51, 53, 55, 58]}, phrase:{bpm, bars:1, stop:'Space'},
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin:surge.plugin, patch:surge.patches[0],
                notes:Array.from({length:padCount - instrumentCount - 1}, (_, i) => 36 + i), percussion:[49]}
        });
    }
    const filled = () => e2e.assert(e2e.waitFor(() => enabled.size === padCount, 20000), `Only pads ${[...enabled]} were enabled`);
    function close() {
        globalThis.performancePadSession?.();
        Object.assign(repl.ui.surface, {poll, update});
        Object.assign(repl, {catalogInstruments, patchState});
    }
    // '+A' presses a key and '-A' releases it; a number presses and releases that pad.
    function send(...events) {
        pending.push(...events.flatMap(event => typeof event === 'string'
            ? [{kind:event[0] === '+' ? 'keydown' : 'keyup', key:event.slice(1)}]
            : ['down', 'up'].map(kind => ({kind, region:event, x:0.5, y:0.5}))));
        e2e.assert(e2e.waitFor(() => !pending.length, 3000), 'The pads did not poll');
    }
    function reroll(region) {
        const loaded = loads.length;
        pending.push({kind:'secondary', region, x:0.5, y:0.5});
        e2e.assert(e2e.waitFor(() => loads.length > loaded, 5000), 'The pad took no other patch');
    }
    function hold(region, time) {
        pending.push({kind:'down', region, x:0.5, y:0.5});
        e2e.wait(time);
        pending.push({kind:'up', region, x:0.5, y:0.5});
    }
    const sixteenth = 60000 / bpm / 4;
    const ms = frames => frames * 1000 / sequencer.getSampleRate();
    // Sends each [16ths since the first, event] in time.
    function perform(...timed) {
        const from = Date.now();
        for (const [at, event] of timed) {
            while (Date.now() - from < at * sixteenth) repl.processEvents();
            pending.push({kind:event[0] === '+' ? 'keydown' : 'keyup', key:event.slice(1)});
        }
        send();
    }
    const mark = () => e2e.trace().events.length;
    const since = from => e2e.trace().events.slice(from);
    const bars = count => e2e.wait(count * 16 * sixteenth);
    // Nothing sounds, at any plugin, of what was played from `from` on.
    function silent(from) {
        const held = new Map();
        for (const {instance, note, on} of since(from)) held.set(instance + '/' + note, (held.get(instance + '/' + note) || 0) + (on ? 1 : -1));
        e2e.assert([...held.values()].every(count => count === 0), `Notes hang: ${JSON.stringify([...held])}`);
    }
    // Sends the key that discards the phrase: 200 ms later nothing plays.
    function discard(from) {
        send('+Space', '-Space');
        e2e.wait(200);
        const end = mark();
        e2e.wait(1000);
        e2e.assert(mark() === end, `Notes after the phrase was discarded: ${JSON.stringify(since(end))}`);
        silent(from);
    }
    // Asserts that the onsets `ons` are those of `phrase`, [[16th, pitch], ...], bar after bar
    // within 2 ms, from the first one on. Returns how many bars they are.
    function repeats(ons, phrase) {
        e2e.assert(ons.length, 'The phrase does not play');
        const [origin] = ons[0];
        ons.forEach(([frame, pitch], i) => {
            const [at, expected] = phrase[i % phrase.length];
            const wanted = (Math.floor(i / phrase.length) * 16 + at - phrase[0][0]) * sixteenth;
            e2e.assert(pitch === expected && Math.abs(ms(frame - origin) - wanted) <= 2,
                `Onset ${i} is ${pitch} at ${ms(frame - origin)} ms, not ${expected} at ${wanted} ms: ${JSON.stringify(ons)}`);
        });
        return ons.length / phrase.length;
    }
    return {open, filled, close, send, perform, mark, since, bars, silent, discard, repeats, reroll, hold, pulses, loads, enabled,
        pitches, padNote, xyNote, surge, sixteenth, ms};
})();

// %% repeat five keys at the nearest 16ths, change the pad, and discard them
{
    const {open, filled, close, send, perform, mark, since, bars, discard, repeats, reroll, pulses, loads, pitches, padNote, sixteenth, ms} = padPhrase;
    const block = 2048 * 1000 / 48000; // Two audio blocks, the live notes' own latency.
    try {
        open();
        filled();
        const [first, second] = loads;
        const from = mark();
        pulses.length = 0;
        // Early and late by up to a third of a 16th.
        perform([0, '+A'], [1.1, '-A'], [2.1, '+S'], [2.9, '-S'], [4.75, '+D'], [6.9, '-D'], [8.15, '+F'], [8.4, '-F'], [11.8, '+G'], [13, '-G']);
        const live = e2e.ons(since(from), first);
        e2e.assert(e2e.same(live.map(([, pitch]) => pitch), [48, 51, 53, 55, 58]), `Live: ${JSON.stringify(live)}`);
        bars(4);
        const phrase = [[0, pitches.A], [2, pitches.S], [5, pitches.D], [8, pitches.F], [12, pitches.G]];
        const ons = e2e.ons(since(from), first);
        const looped = ons.slice(5);
        const count = repeats(looped, phrase);
        e2e.assert(count >= 3, `Only ${count} bars: ${JSON.stringify(ons)}`);
        const late = ms(looped[0][0] - live[0][0]) - 16 * sixteenth;
        e2e.assert(Math.abs(late) <= block, `The second bar begins ${late} ms off`);
        // Each note lasts its 16ths but for the last half.
        const offs = since(from).filter(event => !event.on && event.frame > looped[0][0]);
        const lengths = looped.slice(0, 5).map(([frame, pitch]) =>
            Math.round(ms(offs.find(off => off.note === pitch && off.frame > frame).frame - frame) / sixteenth * 2) / 2);
        e2e.assert(e2e.same(lengths, [0.5, 0.5, 1.5, 0.5, 0.5]), `Lengths in 16ths: ${lengths}`);
        e2e.assert(pulses.every(region => region === 1) && Math.abs(pulses.length - ons.length) <= 1, `${ons.length} onsets lit ${pulses}`);

        // Another pad takes the phrase over in time, and is not heard by itself. Each instance
        // counts its own frames: only the way back tells that neither change moved the steps.
        const changes = [];
        for (const [region, instance, other] of [[2, second, first], [1, first, second]]) {
            const before = mark();
            send(region);
            bars(2);
            const events = since(before);
            const moved = e2e.ons(events, instance);
            const [at] = moved[0];
            e2e.assert(e2e.ons(events).every(([, pitch]) => pitch !== padNote), 'The pad was auditioned');
            e2e.assert(events.every(event => event.instance !== other || !event.on || event.frame <= at), 'Both pads play');
            e2e.assert(e2e.ons(events, other).length <= 1, 'The other pad went on');
            changes.push({onsets:moved.length, off:moved.map(([frame]) => {
                const steps = ms(frame - (instance === first ? looped[0][0] : at)) / (sixteenth / 2);
                return (steps - Math.round(steps)) * sixteenth / 2;
            }).reduce((a, b) => Math.abs(a) > Math.abs(b) ? a : b)});
            e2e.assert(moved.length >= 9, JSON.stringify(changes));
        }
        e2e.assert(changes.every(({off}) => Math.abs(off) <= 2), JSON.stringify(changes));

        // A key plays over the phrase and does not join it, nor does another patch end it.
        const over = mark();
        send('+Q');
        e2e.wait(300);
        send('-Q');
        reroll(1);
        bars(2);
        const both = e2e.ons(since(over), first).map(([, pitch]) => pitch);
        e2e.assert(both.filter(pitch => pitch === pitches.Q).length === 1 && both.length >= 10, `Over the phrase: ${both}`);
        discard(from);
        e2e.assert(e2e.waitFor(() => repl.test.observe().peak < 0.0001, 8000), 'A note is still heard');

        // The next key begins another: one ahead of the next bar is its first 16th, and one
        // still held after a bar lasts the whole bar.
        const again = mark();
        perform([0, '+W'], [4, '+S'], [5, '-S'], [15.65, '+F'], [16.3, '-F']);
        bars(3);
        send('-W');
        const next = e2e.ons(since(again), first);
        const tops = next.slice(3).filter(([, pitch]) => pitch === pitches.W);
        e2e.assert(repeats(tops, [[0, pitches.W]]) >= 2, `Held: ${JSON.stringify(next)}`);
        const fs = next.slice(3).filter(([, pitch]) => pitch === pitches.F);
        e2e.assert(fs.length >= 1 && fs.every(([frame]) => tops.some(([top]) => top === frame)), `Ahead of the bar: ${JSON.stringify(next)}`);
        e2e.assert(next.every(([, pitch]) => [pitches.W, pitches.S, pitches.F].includes(pitch)), `The old phrase is back: ${JSON.stringify(next)}`);

        // The repetition took the held note over, rather than starting it again beside it.
        const whole = since(again).filter(({instance, note}) => instance === first && note === pitches.W);
        e2e.assert(whole.every(({on}, i) => on === (i % 2 === 0)), `Held twice: ${JSON.stringify(whole)}`);
        // It sounds nearly all the time, so it sounds as another pad takes over.
        const left = mark();
        send(2);
        bars(1);
        const ended = since(left).filter(({instance}) => instance === first);
        e2e.assert(ended.length && ended.every(({on}) => !on), `The pad before sent ${JSON.stringify(ended)}`);

        // The end of the pads ends it too.
        globalThis.performancePadSession();
        e2e.wait(200);
        const end = mark();
        e2e.wait(1000);
        e2e.assert(mark() === end && repl.test.observe().peak < 0.0001, 'The closed pads play on');
        ({bars:count, late, changes});
    } finally { close(); }
}

// %% keep the phrase while a track before its own is removed
{
    const {open, filled, close, perform, mark, since, bars, discard, repeats, loads, pitches} = padPhrase;
    const {sequencer} = uapmd;
    const done = job => {
        const state = () => uapmd.mutations.getJob(job.jobId);
        e2e.assert(e2e.waitFor(() => state().state === 'completed', 5000), `The tracks did not change: ${JSON.stringify(state())}`);
        return state().result;
    };
    const {trackId} = done(sequencer.addTrack());
    const trackOf = instance => include('builtin/lib/plugins.js').trackFor(instance);
    try {
        open();
        filled();
        const [first] = loads;
        const from = mark();
        perform([0, '+A'], [1, '-A'], [8, '+G'], [9, '-G']);
        const before = trackOf(first);
        done(sequencer.removeTrack(trackId));
        e2e.assert(trackOf(first) === before - 1, `The pad went from track ${before} to ${trackOf(first)}`);
        bars(1);
        const last = mark();
        bars(3);
        const ons = e2e.ons(since(last));
        e2e.assert(e2e.ons(since(last), first).length === ons.length, `Another pad plays: ${JSON.stringify(ons)}`);
        const start = ons.findIndex(([, pitch]) => pitch === pitches.A);
        e2e.assert(repeats(ons.slice(start), [[0, pitches.A], [8, pitches.G]]) >= 2, `The phrase went: ${JSON.stringify(ons)}`);
        // The pads still change its sound by the numbers the tracks have now.
        padPhrase.send(2);
        const moved = mark();
        bars(1);
        e2e.assert(e2e.ons(since(moved), loads[1]).length >= 1, 'The second pad does not play');
        discard(from);
    } finally { close(); }
}

// %% play the phrase, not the repeated note, on a pad with both
{
    const {open, filled, close, send, perform, mark, since, bars, silent, discard, repeats, hold, surge, pitches, xyNote} = padPhrase;
    const pluginId = 'co.midilab.JC303';
    const repeating = repl.catalogInstruments().find(group => group.format === 'CLAP' && group.pluginId === pluginId);
    if (!repeating) console.log('pad-phrase: skipped, because JC-303 is not installed');
    else try {
        open({groups:[{...surge, patches:surge.patches.slice(0, 1)}, repeating],
            perPlugin:{[pluginId]:{octave:-1, repeat:{bpm:128, beats:0.25, gate:0.5}}}});
        filled();
        const jc = uapmd.sequencer.getTrackInfos().flatMap(track => track.nodes).find(node => node.pluginId === pluginId).instanceId;
        const from = mark();
        perform([0, '+A'], [1, '-A'], [6, '+D'], [7, '-D']);
        bars(1);
        send(2);
        const moved = mark();
        bars(3);
        const ons = e2e.ons(since(moved), jc);
        const phrase = [[0, pitches.A - 12], [6, pitches.D - 12]];
        const start = ons.findIndex(([, pitch]) => pitch === pitches.A - 12);
        e2e.assert(repeats(ons.slice(start), phrase) >= 2, `JC-303: ${JSON.stringify(ons)}`);
        // The XY pad plays one long note over the phrase.
        const over = mark();
        hold(0, 800);
        bars(1);
        const both = e2e.ons(since(over), jc).map(([, pitch]) => pitch);
        e2e.assert(both.filter(pitch => pitch === xyNote - 12).length === 1 && both.length >= 3, `XY over the phrase: ${both}`);
        discard(from);
        // Without a phrase the pad repeats its note again.
        const alone = mark();
        hold(2, 800);
        e2e.wait(200);
        e2e.assert(e2e.ons(since(alone), jc).length >= 6, 'The pad no longer repeats');
        silent(alone);
    } finally { close(); }
}
