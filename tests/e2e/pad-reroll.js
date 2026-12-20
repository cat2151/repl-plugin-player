// %% reroll patches and switch instrument pads between a note and a chord
{
    const id = 'E2E pad reroll';
    const format = 'CLAP';
    const plugin = 'Surge XT';
    const pluginId = 'org.surge-synth-team.surge-xt';
    const patches = ['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp'];
    const catalog = repl.catalogInstruments;
    const patchState = repl.patchState;
    const {poll, update, setTitle} = repl.ui.surface;
    const padCount = 16, instrumentCount = 2;
    const sequencer = uapmd.sequencer;
    const noteOn = sequencer.sendNoteOn;
    const noteOff = sequencer.sendNoteOff;
    const pending = [];
    const loads = [];
    const enabled = new Set();
    const labels = {};
    const images = {};
    let title;
    const instanceIds = () => [...uapmd.sequencer.getInstanceIds()].sort((a, b) => a - b);
    function send(...events) {
        pending.push(...events.map(([kind, region]) => ({kind, region, x:0.5, y:0.5})));
        e2e.assert(e2e.waitFor(() => pending.length === 0, 3000), 'The pad task did not poll');
    }
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches}];
    repl.patchState = options => {
        const result = patchState(options);
        loads.push(options);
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
            if (look.label) labels[region] = look.label;
            if (look.image) images[region] = look.image;
        }
    };
    repl.ui.surface.setTitle = (surfaceId, text, instance) => {
        setTitle(surfaceId, text, instance);
        title = text;
    };
    const labelOf = patch => [plugin, patch.split('/').pop().replace('.fxp', '')];
    try {
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512,
            xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first:{format, plugin}, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin, patch:patches[0],
                notes:Array.from({length:padCount - instrumentCount - 1}, (_, i) => 36 + i), percussion:[49]}
        });
        // Nothing can play until an audio block has passed, and a press of such a pad does nothing.
        const early = [];
        sequencer.sendNoteOn = (...note) => early.push(note);
        send(['down', padCount], ['up', padCount], ['down', 0], ['up', 0], ['secondary', padCount]);
        sequencer.sendNoteOn = noteOn;
        e2e.assert(early.length === 0, `A pad that was not made played: ${JSON.stringify(early)}`);
        e2e.assert(e2e.waitFor(() => enabled.size === padCount, 10000), `Only pads ${[...enabled]} were enabled`);
        const [first, second, drum] = loads.splice(0);
        e2e.assert(first.instance !== second.instance, 'The grid pads must have independent instances');
        const originalIds = instanceIds();
        const kit = Array(padCount - instrumentCount).fill(labelOf(patches[0]));
        e2e.assert(e2e.same(Object.values(labels), [labelOf(first.patch), labelOf(second.patch), ...kit]),
            `Unexpected labels: ${JSON.stringify(labels)}`);
        e2e.assert(e2e.same(Object.values(images), Array(padCount).fill({format, pluginId})),
            `Unexpected images: ${JSON.stringify(images)}`);
        send(['secondary', 0], ['secondary', 3]);
        e2e.assert(loads.length === 0, 'An unassigned XY pad or fixed drum kit loaded a patch');
        const reroll = region => {
            const before = loads.length;
            send(['secondary', region]);
            e2e.assert(e2e.waitFor(() => loads.length > before, 5000), `Region ${region} took no other patch`);
            // Region 0 rerolls the pad played last, which is the first one in this cell.
            const label = labelOf(loads[loads.length - 1].patch);
            const labelled = () => e2e.same(labels[region || 1], label) && (region === 2 || title === label.join(' / '));
            e2e.assert(e2e.waitFor(labelled, 1000), `${JSON.stringify({labels, title})} do not name ${label}`);
        };
        send(['down', 1], ['up', 1]);
        [2, 0, 2, 0].forEach(reroll);
        const expected = [
            [second.instance, first.patch], [first.instance, second.patch],
            [second.instance, second.patch], [first.instance, first.patch]
        ];
        e2e.assert(e2e.same(loads.map(entry => [entry.instance, entry.patch]), expected),
            `Unexpected reroll targets or patches: ${JSON.stringify(loads)}`);
        e2e.assert(loads.every(entry => entry.created === false) && e2e.same(instanceIds(), originalIds),
            'Rerolling replaced an instance');

        // A pad plays the patch it was just given, with no wait in between.
        for (let i = 0; i < 4; ++i) {
            e2e.assert(e2e.waitFor(() => repl.test.observe().peak < 0.0001, 8000), 'The master does not go quiet');
            reroll(1);
            send(['down', 1]);
            const {peak} = e2e.observe(400);
            send(['up', 1]);
            e2e.assert(peak > 0.001, `The pad is silent after reroll ${i + 1}`);
        }

        // Until the files of its other patch are read, a pad plays the one it has.
        const replCall = globalThis.__replCall;
        let reading = true;
        const released = [];
        globalThis.__replCall = (api, args) => {
            if (api === 'patchJob.release') released.push(args.jobId);
            return api === 'patchJob.get' && reading ? {state:'pending'} : replCall(api, args);
        };
        try {
            e2e.assert(e2e.waitFor(() => repl.test.observe().peak < 0.0001, 8000), 'The master does not go quiet');
            const before = loads.length;
            send(['secondary', 1], ['down', 1]);
            const {peak} = e2e.observe(400);
            send(['up', 1]);
            e2e.assert(peak > 0.001 && loads.length === before, `Peak ${peak}, ${loads.length - before} loads while the files are read`);
            // A second click gives up the first one's patch.
            send(['secondary', 1]);
            e2e.assert(released.length === 1 && loads.length === before, 'The first reroll was not given up');
            reading = false;
            e2e.assert(e2e.waitFor(() => loads.length > before, 5000), 'The other patch was not loaded');
            e2e.wait(200);
            e2e.assert(loads.length === before + 1, `${loads.length - before} patches were loaded for two clicks`);
        } finally { globalThis.__replCall = replCall; }

        const midi = [];
        sequencer.sendNoteOn = (instance, note) => { midi.push(['on', instance, note]); noteOn(instance, note); };
        sequencer.sendNoteOff = (instance, note) => { midi.push(['off', instance, note]); noteOff(instance, note); };
        const [chord] = cmrt_chord.note_progression('bIIIM7');
        e2e.assert(chord.length === 4, 'Expected four notes from bIIIM7');
        send(['down', 1], ['wheel', 1], ['up', 1], ['down', 2], ['wheel', 2], ['up', 2]);
        e2e.assert(e2e.same(midi, [
            ['on', first.instance, 60], ['off', first.instance, 60],
            ...chord.map(note => ['on', first.instance, note]),
            ...chord.map(note => ['off', first.instance, note]),
            ...chord.map(note => ['on', second.instance, note]),
            ...chord.map(note => ['off', second.instance, note]),
            ['on', second.instance, 60], ['off', second.instance, 60]
        ]), `Unexpected MIDI during wheel toggle: ${JSON.stringify(midi)}`);
        midi.length = 0;
        send(['wheel', 1], ['wheel', 3], ['wheel', 0], ['down', 3], ['up', 3], ['down', 0], ['up', 0], ['down', 1], ['up', 1]);
        e2e.assert(e2e.same(midi, [
            ['on', drum.instance, 36], ['off', drum.instance, 36],
            ['on', drum.instance, 60], ['off', drum.instance, 60],
            ...chord.map(note => ['on', first.instance, note]),
            ...chord.map(note => ['off', first.instance, note])
        ]), `Unexpected drum, XY, or instrument MIDI: ${JSON.stringify(midi)}`);
    } finally {
        sequencer.sendNoteOn = noteOn;
        sequencer.sendNoteOff = noteOff;
        repl.catalogInstruments = catalog;
        repl.patchState = patchState;
        Object.assign(repl.ui.surface, {poll, update, setTitle});
        globalThis.performancePadSession?.();
    }
}

// %% replace the pads that fail, and leave dark what can't be replaced
{
    const id = 'E2E pad failure';
    const format = 'CLAP', plugin = 'Surge XT';
    const pluginId = 'org.surge-synth-team.surge-xt';
    const patches = ['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp'];
    const padCount = 16, instrumentCount = 12;
    const {sequencer} = uapmd;
    const {update} = repl.ui.surface;
    const {patchState, patchCheck, catalogInstruments} = repl;
    const counts = () => [sequencer.getInstanceIds().length, sequencer.getTrackInfos().length];
    const before = counts();
    const other = Array.from({length:uapmd.catalog.getCount()}, (_, i) => uapmd.catalog.getPluginAt(i))
        .find(p => p.format === format && p.pluginId !== pluginId);
    e2e.assert(other, 'This case needs a second plugin');
    const broken = {format, plugin:other.displayName, pluginId:other.pluginId, patches:['a', 'b', 'c']};
    const surge = {format, plugin, pluginId, patches};
    let enabled;
    repl.ui.surface.update = (surfaceId, regions) => {
        update(surfaceId, regions);
        for (const [region, look] of Object.entries(regions)) if (look.enabled) enabled.push(Number(region));
    };
    // Opens the pads, and returns what could play once nothing more is made.
    function fill(catalog, first, kitPatch) {
        enabled = [];
        repl.catalogInstruments = options => catalog.filter(group => !options || group.plugin === options.plugin);
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin, patch:kitPatch, notes:[36, 37, 38], percussion:[49]}
        });
        const settled = () => {
            const count = enabled.length;
            e2e.wait(1000);
            return count === enabled.length;
        };
        e2e.assert(e2e.waitFor(settled, 20000), 'The pads did not settle');
        return enabled.sort((a, b) => a - b);
    }
    const end = () => {
        globalThis.performancePadSession();
        e2e.assert(e2e.same(counts(), before), `The closed pads left ${counts()}, not ${before}`);
    };
    const regions = (from, to) => Array.from({length:to - from + 1}, (_, i) => from + i);
    const brokenFails = call => options => {
        if (options.pluginId === broken.pluginId) throw new Error('E2E: this patch fails');
        return call(options);
    };
    // One plugin's patches all fail, before its instance is made or after.
    const runs = [];
    try {
        for (const step of ['patchCheck', 'patchState']) {
            if (step === 'patchState') repl.patchCheck = options => options.pluginId === broken.pluginId || patchCheck(options);
            repl[step] = brokenFails({patchCheck, patchState}[step]);
            const many = {...surge, patches:[...patches, ...catalogInstruments({plugin})
                .find(group => group.format === format).patches.slice(0, 2 * padCount)]};
            for (const first of [surge, broken]) {
                const made = fill([many, broken], {format, plugin:first.plugin}, patches[0]);
                e2e.assert(e2e.same(made, regions(1, padCount)), `${step}: only pads ${made} can play`);
                // The failed attempts leave no track: one for each instrument pad and the kit.
                const expected = before.map(count => count + instrumentCount + 1);
                e2e.assert(e2e.same(counts(), expected), `${step}: ${counts()} instances and tracks, not ${expected}`);
                runs.push(made.length);
                end();
            }
        }
        // Nothing replaces the kit, nor a pad once the patches run out.
        const made = fill([surge], {format, plugin}, 'E2E/no such patch.fxp');
        e2e.assert(e2e.same(made, regions(1, patches.length)), `Pads ${made} can play`);
        end();
    } finally {
        repl.ui.surface.update = update;
        Object.assign(repl, {patchState, patchCheck, catalogInstruments});
        globalThis.performancePadSession?.();
    }
    ({runs});
}

// %% name the pads by plugin, folders and patch
{
    const id = 'E2E pad names';
    const format = 'CLAP', plugin = 'Surge XT', pluginId = 'org.surge-synth-team.surge-xt';
    const real = 'patches_factory/Templates/Init Saw.fxp';
    const named = {
        'Free/Kits/CR-1/main.sfz':['Free', 'Kits', 'CR-1'],
        'main.sfz':['main'],
        'Free/Bass/Slap.ariax':['Free', 'Bass', 'Slap'],
        'Factory/Pads/Swell.h2p:z':['Swell'],
        'Cart/ROM.SYX/25 CHOR.PIANO':['25 CHOR.PIANO']
    };
    const patches = Object.keys(named);
    const {update} = repl.ui.surface;
    const {patchState, patchCheck, catalogInstruments} = repl;
    const labels = {};
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches}];
    repl.patchCheck = () => true;
    repl.patchState = options => patchState({...options, patch:real});
    repl.ui.surface.update = (surfaceId, regions) => {
        update(surfaceId, regions);
        for (const [region, look] of Object.entries(regions)) if (look.label) labels[region] = look.label;
    };
    try {
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first:{format, plugin}, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:16}, () => [90, 150, 210]),
            drums:{format, plugin, patch:patches[0], percussion:[49],
                notes:Array.from({length:15 - patches.length}, (_, i) => 36 + i)}
        });
        e2e.assert(e2e.waitFor(() => Object.keys(labels).length === 16, 20000), `Labels: ${JSON.stringify(labels)}`);
        const got = Object.values(labels).map(label => JSON.stringify(label)).sort();
        const kit = Array(16 - patches.length).fill(patches[0]);
        const expected = [...patches, ...kit].map(patch => JSON.stringify([plugin, ...named[patch]])).sort();
        e2e.assert(e2e.same(got, expected), `Labels: ${got}`);
    } finally {
        repl.ui.surface.update = update;
        Object.assign(repl, {patchState, patchCheck, catalogInstruments});
        globalThis.performancePadSession?.();
    }
}

// %% light the pad whose sound is heard, once for each onset
{
    const id = 'E2E pad light';
    const format = 'CLAP', plugin = 'Surge XT', pluginId = 'org.surge-synth-team.surge-xt';
    const patches = ['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp'];
    const xyNotes = [60, 62, 64, 65], padCount = 16, drum = 3;
    const {poll, update} = repl.ui.surface;
    const {catalogInstruments} = repl;
    const pending = [], enabled = new Set(), pulses = [];
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches}];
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
    // The regions lit by the events [kind, region, x, y].
    function lit(...events) {
        pulses.length = 0;
        pending.push(...events.map(([kind, region, x = 0.5, y = 0.5]) => ({kind, region, x, y})));
        e2e.assert(e2e.waitFor(() => !pending.length, 3000), 'The pads did not poll');
        e2e.wait(100);
        return [...pulses];
    }
    const x = i => (i + 0.5) / xyNotes.length;
    try {
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:xyNotes, controller:1, color:[45, 56, 76]},
            first:{format, plugin}, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin, patch:patches[0], percussion:[49],
                notes:Array.from({length:padCount - drum}, (_, i) => 36 + i)}
        });
        e2e.assert(e2e.waitFor(() => enabled.size === padCount, 20000), `Only pads ${[...enabled]} were enabled`);
        const runs = [
            [[], ['down', 0, x(0)], ['up', 0]], // No pad was played yet.
            [[1], ['down', 1], ['up', 1]],
            [[1, 1, 1], ['down', 0, x(0)], ['move', 0, x(1)], ['move', 0, x(2)]],
            [[], ['move', 0, x(2), 0.1], ['move', 0, x(2), 0.9], ['up', 0]], // y keeps the note.
            [[2], ['down', 2], ['up', 2]],
            [[2, 2], ['down', 0, x(0)], ['move', 0, x(3)], ['up', 0]],
            [[padCount], ['down', padCount], ['up', padCount]],
            [[padCount, padCount], ['down', 0, x(0)], ['move', 0, x(1)], ['up', 0]]
        ];
        for (const [expected, ...events] of runs) {
            const got = lit(...events);
            e2e.assert(e2e.same(got, expected), `${JSON.stringify(events)} lit ${got}, not ${expected}`);
        }
    } finally {
        Object.assign(repl.ui.surface, {poll, update});
        repl.catalogInstruments = catalogInstruments;
        globalThis.performancePadSession?.();
    }
}

// %% show the UI of the pad played last, once for each click
{
    const id = 'E2E pad UI';
    const format = 'CLAP', plugin = 'Surge XT', pluginId = 'org.surge-synth-team.surge-xt';
    const patches = ['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp'];
    const padCount = 16, instrumentCount = 2;
    const {poll, update, show} = repl.ui.surface;
    const {catalogInstruments} = repl;
    const {instance} = uapmd;
    const {sequencer} = uapmd;
    const {sendNoteOn} = sequencer;
    const pending = [], enabled = new Set(), shown = [], played = [];
    let button, fails = false;
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches}];
    repl.ui.surface.show = definition => { button = definition.header.button; show(definition); };
    repl.ui.surface.poll = surfaceId => {
        const frame = poll(surfaceId);
        if (surfaceId === id) frame.events.push(...pending.splice(0));
        return frame;
    };
    repl.ui.surface.update = (surfaceId, regions) => {
        update(surfaceId, regions);
        for (const [region, look] of Object.entries(regions)) if (look.enabled) enabled.add(Number(region));
    };
    sequencer.sendNoteOn = (target, note) => { played.push(target); sendNoteOn(target, note); };
    // Opens no window.
    uapmd.instance = target => Object.assign(Object.create(instance(target)), {showUI() {
        shown.push(target);
        if (fails) throw new Error('E2E: this plugin has no UI');
    }});
    function send(...events) {
        shown.length = played.length = 0;
        pending.push(...events.map(([kind, region]) => region === undefined ? {kind} : {kind, region, x:0.5, y:0.5}));
        e2e.assert(e2e.waitFor(() => !pending.length, 3000), 'The pads did not poll');
        e2e.wait(50);
    }
    const click = ['button'];
    const press = region => [['down', region], ['up', region]];
    try {
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first:{format, plugin}, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin, patch:patches[0], percussion:[49],
                notes:Array.from({length:padCount - instrumentCount - 1}, (_, i) => 36 + i)}
        });
        e2e.assert(button, 'The pads have no button');
        e2e.assert(e2e.waitFor(() => enabled.size === padCount, 20000), `Only pads ${[...enabled]} were enabled`);
        send(click);
        const before = [...shown];
        send(...press(1));
        e2e.assert(shown.length === 0 && e2e.same(before, played), `${before} was shown before any pad, not ${played}`);
        const instances = [];
        for (const region of [2, padCount, 1]) {
            send(...press(region), click);
            e2e.assert(played.length === 1 && e2e.same(shown, played), `Pad ${region} played ${played} and showed ${shown}`);
            instances.push(...shown);
        }
        e2e.assert(new Set(instances).size === 3, `The pads share instances: ${instances}`);
        // The button neither ends a held note nor, where the plugin has no UI, the pads.
        fails = true;
        send(['down', 2], click);
        e2e.assert(shown.length === 1 && globalThis.performancePadSession, 'A plugin without a UI closed the pads');
        e2e.assert(e2e.observe(300).peak > 0.001, 'The held pad went silent');
        send(['up', 2], ...press(1), click);
        e2e.assert(e2e.same(shown, played.slice(-1)), `Pad 1 played ${played} and showed ${shown}`);
    } finally {
        uapmd.instance = instance;
        sequencer.sendNoteOn = sendNoteOn;
        Object.assign(repl.ui.surface, {poll, update, show});
        repl.catalogInstruments = catalogInstruments;
        globalThis.performancePadSession?.();
    }
}

// %% play the pad played last with the keys of the surface
{
    const id = 'E2E pad keys';
    const format = 'CLAP', plugin = 'Surge XT', pluginId = 'org.surge-synth-team.surge-xt';
    const patches = ['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp'];
    const padCount = 16, instrumentCount = 2, padNote = 60;
    const rows = ['ZXCVB', 'ASDFG', 'QWERT', '12345'];
    const pitches = {Z:36, X:39, C:41, V:43, B:46, A:48, S:51, D:53, F:55, G:58,
        Q:60, W:63, E:65, R:67, T:70, 1:72, 2:75, 3:77, 4:79, 5:82};
    const {poll, update, setTitle} = repl.ui.surface;
    const {catalogInstruments, patchState} = repl;
    const {sequencer} = uapmd;
    const {sendNoteOn, sendNoteOff} = sequencer;
    const pending = [], enabled = new Set(), pulses = [], midi = [], loads = [];
    let title;
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches}];
    repl.patchState = options => {
        const result = patchState(options);
        loads.push(options.instance);
        midi.push('load');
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
    repl.ui.surface.setTitle = (surfaceId, text, instance) => { setTitle(surfaceId, text, instance); title = text; };
    sequencer.sendNoteOn = (instance, note) => { midi.push(`on ${instance} ${note}`); sendNoteOn(instance, note); };
    sequencer.sendNoteOff = (instance, note) => { midi.push(`off ${instance} ${note}`); sendNoteOff(instance, note); };
    // '+A' presses a key and '-A' releases it; '+1' is the key, and ['down', 1] the pad.
    function send(...events) {
        midi.length = pulses.length = 0;
        pending.push(...events.map(event => typeof event === 'string'
            ? {kind:event[0] === '+' ? 'keydown' : 'keyup', key:event.slice(1)}
            : {kind:event[0], region:event[1], x:0.5, y:0.5}));
        e2e.assert(e2e.waitFor(() => !pending.length, 3000), 'The pads did not poll');
        e2e.wait(50);
        return [...midi];
    }
    function expect(events, expected, lit) {
        const got = send(...events);
        e2e.assert(e2e.same(got, expected), `${JSON.stringify(events)} sent ${JSON.stringify(got)}, not ${JSON.stringify(expected)}`);
        e2e.assert(e2e.same(pulses, lit), `${JSON.stringify(events)} lit ${pulses}, not ${lit}`);
    }
    try {
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first:{format, plugin}, instrumentNote:padNote, instrumentChord:'bIIIM7',
            keyboard:{rows, scale:[36, 39, 41, 43, 46]},
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin, patch:patches[0], percussion:[49],
                notes:Array.from({length:padCount - instrumentCount - 1}, (_, i) => 36 + i)}
        });
        const early = send('+A', '-A').filter(event => event !== 'load');
        e2e.assert(early.length === 0, `A pad that was not made played: ${early}`);
        e2e.assert(e2e.waitFor(() => enabled.size === padCount, 20000), `Only pads ${[...enabled]} were enabled`);
        const [first, second] = loads;
        const on = (instance, note) => `on ${instance} ${note}`;
        const off = (instance, note) => `off ${instance} ${note}`;

        // The first pad plays before any was pressed.
        e2e.assert(!title, `The title is ${title}`);
        for (const key of rows.join('')) {
            expect(['+' + key, '-' + key], [on(first, pitches[key]), off(first, pitches[key])], [1]);
        }
        e2e.assert(title?.startsWith(plugin), `The title is ${title}`);
        expect(['+P', '-P'], [], []);

        // Each key of a chord ends its own note.
        expect(['+A', '+D', '+G'], [on(first, 48), on(first, 53), on(first, 58)], [1, 1, 1]);
        e2e.assert(e2e.observe(300).peak > 0.001, 'The chord is silent');
        expect(['-D', '-A'], [off(first, 53), off(first, 48)], []);
        // Another pad ends the notes of the held keys, and the next ones are its own.
        expect([['down', 2]], [off(first, 58), on(second, padNote)], [2]);
        expect([['up', 2], '-G', '+G', '-G'], [off(second, padNote), on(second, 58), off(second, 58)], [2]);

        // A pad and a key on the same note: the last to let go ends it.
        expect(['+Q', ['down', 2], ['up', 2]],
            [on(second, padNote), off(second, padNote), on(second, padNote)], [2, 2]);
        expect(['-Q'], [off(second, padNote)], []);

        // Another patch, and the end of the pads, leave no note behind.
        expect(['+A'], [on(second, 48)], [2]);
        midi.length = 0;
        pending.push({kind:'secondary', region:2, x:0.5, y:0.5});
        e2e.assert(e2e.waitFor(() => midi.includes('load'), 5000), 'The pad took no other patch');
        e2e.assert(e2e.same(midi, [off(second, 48), 'load']), `The reroll sent ${midi}`);
        expect(['-A'], [], []);
        e2e.assert(e2e.waitFor(() => repl.test.observe().peak < 0.0001, 8000), 'A note hangs');
        expect(['+A', '+S'], [on(second, 48), on(second, 51)], [2, 2]);
        midi.length = 0;
        globalThis.performancePadSession();
        e2e.assert(e2e.same(midi, [off(second, 48), off(second, 51)]), `The end of the pads sent ${midi}`);
    } finally {
        Object.assign(sequencer, {sendNoteOn, sendNoteOff});
        Object.assign(repl.ui.surface, {poll, update, setTitle});
        Object.assign(repl, {catalogInstruments, patchState});
        globalThis.performancePadSession?.();
    }
}

// %% close the pads while a track renders
// The render gives way: while its history step is open, no track can be removed.
(() => {
    const format = 'CLAP', plugin = 'Surge XT', pluginId = 'org.surge-synth-team.surge-xt';
    const patches = ['patches_factory/Templates/Init Saw.fxp', 'patches_factory/Basses/Attacky.fxp'];
    const [patch] = patches;
    const {catalogInstruments} = repl;
    const {sequencer} = uapmd;
    const counts = () => [sequencer.getTrackInfos().length, sequencer.getInstanceIds().length];
    const before = counts();
    const padCount = 16, instrumentCount = 2;
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches}];
    try {
        include('builtin/lib/performance-pads.js').open({
            id:'E2E pad close', width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first:{format, plugin}, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:padCount}, () => [90, 150, 210]),
            drums:{format, plugin, patch, percussion:[49],
                notes:Array.from({length:padCount - instrumentCount - 1}, (_, i) => 36 + i)}
        });
        const pads = [before[0] + instrumentCount + 1, before[1] + instrumentCount + 1];
        e2e.assert(e2e.waitFor(() => e2e.same(counts(), pads), 20000), `The pads made ${counts()}, not ${pads}`);
        const render = repl.render.start({output:'zz-pad-close.wav', endSample:120 * sequencer.getSampleRate(),
            setup(track) { include('builtin/lib/patch.js').use({format, plugin, patch, track}); }});
        e2e.assert(e2e.waitFor(() => repl.render.poll(render).progress > 0, 10000), 'The render made no progress');
        const at = Date.now();
        globalThis.performancePadSession();
        const ms = Date.now() - at;
        e2e.assert(e2e.same(counts(), before), `The pads left ${counts()}, not ${before}`);
        e2e.assert(repl.render.poll(render).state === 'cancelled', JSON.stringify(repl.render.poll(render)));
        return {ms};
    } finally {
        repl.catalogInstruments = catalogInstruments;
        repl.render.cancel();
        globalThis.performancePadSession?.();
    }
})();
