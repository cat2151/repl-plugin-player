// `patch-select-time`: each way to select a patch, by title. `src/patch_select_e2e.rs` runs
// the cells and times them.
// Test-owned script: editable snippet contents are never expectations.

// %% watch the reading
// How long the files of the last patch were read ahead, and the longest time between two
// looks at it, for which the UI was held meanwhile.
(() => {
    const call = globalThis.__replCall;
    globalThis.patchReading = {};
    globalThis.__replCall = (api, args) => {
        const now = Date.now(), reading = patchReading;
        if (api === 'patchJob.start') Object.assign(reading, {start:now, last:now, ms:0, longest:0});
        if (api === 'patchJob.get') {
            reading.longest = Math.max(reading.longest, now - reading.last);
            Object.assign(reading, {last:now, ms:now - reading.start});
        }
        return call(api, args);
    };
})()

// %% forget the reading
globalThis.patchReading = {}

// %% reading
(({ms, longest}) => ({ms, longest}))(patchReading)

// %% instrument
include('builtin/lib/plugins.js').instrumentOn(0)

// %% plugin id
(() => {
    const instrument = include('builtin/lib/plugins.js').instrumentOn(0);
    return uapmd.sequencer.getTrackInfos()[0].nodes.find(node => node.instanceId === instrument).pluginId;
})()

// %% track id
include('builtin/lib/tracks.js').idOf(0)

// %% catalogs ready
repl.catalogsReady()

// %% use
({pluginId, patch}) => { include('builtin/lib/patch.js').use({track:0, format:'CLAP', pluginId, patch}); }

// %% change
() => { include('builtin/lib/patch.js').change({track:0}); }

// %% easy
() => { include('builtin/lib/easy.js').create({format:'CLAP', plugin:'Surge XT', bpm:120}).changePatch(0); }

// %% random
// `patch` is the one candidate, but the whole catalog is asked for, as by patch.js `random`.
({pluginId, patch}) => {
    __replPatchSelect('random', {}, () => {
        const group = repl.catalogInstruments().find(entry => entry.pluginId === pluginId);
        if (!group) throw new Error('The catalog has no ' + pluginId);
        include('builtin/lib/patch.js').randomFrom([{...group, patch}], 0, group.plugin);
    });
}

// %% open pads
// One instrument pad, which holds another patch than `patch`; a click draws `patch`.
({plugin, pluginId, patch}) => {
    const id = 'E2E patch select';
    const format = 'CLAP';
    const pads = globalThis.patchSelect ??= (() => {
        const {poll} = repl.ui.surface;
        const {catalogInstruments, patchState} = repl;
        const state = {clicking:false, answered:false};
        return {
            state,
            watch() {
                repl.ui.surface.poll = surface => {
                    const frame = poll(surface);
                    if (surface === id && state.clicking) {
                        state.clicking = false;
                        frame.events.push({kind:'secondary', region:1, x:0.5, y:0.5});
                        state.clicked = true;
                    } else if (state.clicked && state.loaded) state.answered = true;
                    return frame;
                };
                repl.patchState = options => {
                    const made = patchState(options);
                    state.loaded = true;
                    return made;
                };
            },
            unwatch() { Object.assign(repl, {catalogInstruments, patchState}); repl.ui.surface.poll = poll; },
            click() { Object.assign(state, {clicking:true, clicked:false, loaded:false, answered:false}); }
        };
    })();
    pads.unwatch();
    const other = repl.catalogInstruments({plugin}).find(entry => entry.pluginId === pluginId)
        .patches.find(name => name !== patch);
    const {catalogInstruments} = repl;
    repl.catalogInstruments = () => [{format, plugin, pluginId, patches:[other, patch]}];
    let enabled = false;
    const {update} = repl.ui.surface;
    repl.ui.surface.update = (surface, regions) => {
        update(surface, regions);
        enabled ||= regions[1]?.enabled === true;
    };
    try {
        include('builtin/lib/performance-pads.js').open({
            id, width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
            first:{format, plugin, patch:other}, instrumentNote:60, instrumentChord:'bIIIM7',
            colors:Array.from({length:16}, () => [90, 150, 210]),
            // No such kit: its pads stay dark.
            drums:{format, plugin, patch:'E2E/no such patch', notes:Array.from({length:14}, (_, i) => 36 + i), percussion:[60]}
        });
        const until = Date.now() + 60000;
        while (!enabled) {
            if (Date.now() > until) throw new Error('The pad was not made');
            repl.processEvents();
        }
        for (const end = Date.now() + 300; Date.now() < end;) repl.processEvents();
    } finally {
        repl.ui.surface.update = update;
        repl.catalogInstruments = catalogInstruments;
    }
    pads.watch();
}

// %% pad answered
(() => {
    const until = Date.now() + 60000;
    while (!patchSelect.state.answered) {
        if (Date.now() > until) throw new Error('The pad did not take the click');
        repl.processEvents();
    }
})()

// %% close pads
(() => {
    globalThis.performancePadSession?.();
    globalThis.patchSelect?.unwatch();
})()
