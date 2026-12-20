// %% @text name_try_amen_break
// @search amen break breakbeat drum slice chop sampler render high pass ブレイクビーツ ドラム スライス 逆順 サンプラー
{
    const resultTrack = 0;
    const patternTrack = 1;
    const params = {
        mml: 'o3 l16 c r f+ r d r f+ r c c f+ r d r f+ f+',
        kit: 'Free Sounds/Programs/Analog Industries/CR-909/main.sfz',
        effect: {plugin:'TONE3000', preset:'Factory/Ampeg Bass Drive.t3kpreset', value:'Ampeg Bass Drive'},
        order: count => [...Array(count).keys()].reverse(),
        tempoScale: 1.2,
        sampler: {format:'CLAP', plugin:'sforzando'},
        firstKey: 48,
        lowCut: {format:'CLAP', plugin:'Surge XT Effects', preset:'Mid-Side Tool/M-S EQ.srgfx',
            parameters:['Mid Filter Low Cut', 'Side Filter Low Cut'], hz:150}
    };
    const breakbeat = include('builtin/lib/breakbeat.js');
    const patch = include('builtin/lib/patch.js');
    const effect = include('builtin/lib/effect.js');
    const tracks = include('builtin/lib/tracks.js');
    const rate = uapmd.sequencer.getSampleRate();
    let phrase = breakbeat.phrase(params.mml);

    // The renders run while frames are drawn: each step starts from the end of the render
    // before it, and the Breakbeat pane shows each buffer as it is made. A kit or an effect
    // picked in the player's browser, opened with the pane's drum kit or effect button or a
    // right click on its drum.mid or drum.wav, makes them all again; done() ends a making.
    // The pane's drum pattern button shows the phrase in the Step Sequencer, whose edits are
    // written to `mml:` above in the editor, play the measure shown once, without the effect,
    // and then make everything again. A run of this cell goes on with the pattern shown, put
    // anew when `mml:` was changed by hand.

    // 3. One slice per Note On.
    // 4. The slices in a new order, raised in pitch so the phrase lasts 1 / tempoScale: the
    // options of its render.
    const chop = () => {
        const slices = repl.audio.slice('drum.wav', 'drum.mid', 'slice-');
        if (slices.length !== phrase.onsets.length)
            throw new Error(`${slices.length} slices for ${phrase.onsets.length} Note On times`);
        const order = params.order(slices.length);
        const onsets = phrase.onsets;
        repl.buffers.put('chop.mid', breakbeat.smf({end:phrase.end,
            tempos:phrase.tempos.map(t => ({tick:t.tick, microseconds:Math.round(t.microseconds / params.tempoScale)})),
            notes:onsets.map((tick, i) => ({tick, length:(onsets[i + 1] ?? phrase.end) - tick,
                key:params.firstKey + order[i], velocity:127}))}));
        repl.buffers.put('chop.sfz', breakbeat.bytesOf(breakbeat.sfz(slices,
            {firstKey:params.firstKey, cents:1200 * Math.log2(params.tempoScale)})));
        const cut = params.lowCut;
        return {midi:'chop.mid', output:'result.wav', waitAudible:true,
            endSample:Math.round(breakbeat.seconds(phrase.end, phrase.tempos) / params.tempoScale * rate),
            setup(track) {
                const {instanceId} = patch.use({...params.sampler, track});
                const loaded = uapmd.instance(instanceId).loadState(repl.sfzState({instanceId, sfz:'chop.sfz'}));
                if (!loaded.success) throw new Error('sfz state: ' + loaded.error);
                const filter = uapmd.instance(effect.use({...cut, value:cut.preset, track}).instanceId);
                const controls = filter.getParameters();
                for (const name of cut.parameters) {
                    const control = controls.find(c => c.name === name);
                    if (!control) throw new Error(`${cut.plugin} has no parameter '${name}'`);
                    // Surge's frequency: semitones from 440 Hz in -60..70.
                    filter.setParameterValue(control.id, (12 * Math.log2(cut.hz / 440) + 60) / 130);
                }
            }};
    };

    // 5. The result in place of the track's clips and plugins (an instrument on the track would
    // take the place of the audio clip's sound), played in a loop.
    let result = null;
    const loop = () => {
        repl.timeline.setLoop(0, result.durationSamples);
        uapmd.audio.setEngineEnabled(true);
        repl.buffers.stopPreview();
        uapmd.sequencer.startPlayback();
    };
    const place = done => {
        const trackId = tracks.ensure(resultTrack);
        const plugins = () => tracks.info(resultTrack).nodes.filter(node => node.instanceId >= 0);
        if (plugins().some(node => node.instanceId === repl.scope.target())) repl.scope.setTarget(-1);
        for (const node of plugins()) uapmd.instance(node.instanceId).dispose();
        const deadline = Date.now() + 10000;
        while (plugins().length > 0) {
            if (Date.now() >= deadline) throw new Error('Could not remove the plugins of track ' + resultTrack);
            repl.processEvents();
        }
        result = breakbeat.put(trackId, repl.buffers.path('result.wav'));
        loop();
        done();
    };

    const patternTask = 'try-amen-break.pattern';
    const editsTask = 'try-amen-break.edits';
    const heardTask = 'try-amen-break.heard';

    // Right after startup the catalogs are still read; the rest waits for them in a task, so
    // frames are drawn meanwhile.
    const start = () => {
        // The kit and the effect in use, each put on a track: those of `params` at first.
        const kit = repl.catalogDrumKits().find(k => k.patch === params.kit);
        if (!kit) throw new Error(`No drum kit '${params.kit}' in the patch catalog`);
        const fx = repl.catalogEffects().find(
            e => ['plugin', 'preset', 'value'].every(name => e[name] === params.effect[name]));
        if (!fx) throw new Error(`No effect ${JSON.stringify(params.effect)} in the effect catalog`);
        const use = {
            kit: track => patch.use({format:kit.format, pluginId:kit.pluginId, patch:kit.patch, track}),
            effect: track => effect.use({format:fx.format, plugin:fx.plugin, preset:fx.preset, value:fx.value, track})
        };
        let kitPlugin = kit;
        // The notes it plays with their names, which the Step Sequencer lists as its rows.
        let kitNotes = kit.notes;
        // Equal only for the same kit, in another run of this cell too.
        let kitUsed = JSON.stringify(kit);

        // The phrase on a track of its own with the kit in use, made when first asked for:
        // its clip, beside which `kit` is the kit on the track, `source` what it was made from
        // and `mml` its notes when last read.
        const patternClip = include('builtin/lib/pattern-clip.js');
        const patternOnTrack = () => uapmd.sequencer.getTrackInfos().length > patternTrack
            ? patternClip.on(tracks.idOf(patternTrack)) : null;
        const source = () => JSON.stringify([params.mml, params.tempoScale]);
        // The one whose edits this run reads.
        let pattern = null;
        const writeMml = include('builtin/lib/cell-literal.js').of(params.mml);
        // Without a note there is nothing to slice: the result before plays on.
        let empty = false;
        // Whether the pattern was edited since the last call, or undo brought back the clip
        // that a changed `mml:` had replaced.
        const readEdits = () => {
            const clip = pattern && patternOnTrack();
            if (!clip) return false;
            const read = patternClip.mml(clip, phrase);
            if (clip === pattern && read.mml === clip.mml) return false;
            pattern = clip;
            params.mml = clip.mml = read.mml;
            clip.source = source();
            empty = read.empty;
            writeMml(read.mml);
            return true;
        };
        const stepSequencer = 'drum-pattern';
        // While an edited measure plays, after which everything is made.
        let hearing = false;
        const endHearing = () => {
            repl.tasks.cancel(heardTask);
            hearing = false;
        };
        const hear = () => {
            // What is being made, or was asked for meanwhile, is of the pattern before.
            makeAll.withdraw();
            repl.render.cancel();
            if (empty) {
                const loops = uapmd.timeline.getState().isPlaying && !hearing;
                endHearing();
                if (result && !loops) loop();
                return;
            }
            hearing = true;
            try {
                // The click's own note: its Note Off would end the same note of the measure.
                const {measure} = repl.stepSequencer.do(stepSequencer, 'cancel');
                include('builtin/lib/transport.js').playOnce(heardTask, patternClip.range(pattern, measure), make);
            } catch (error) {
                // The task that reads the edits goes on.
                repl.tasks.every('try-amen-break.unheard', 10, () => { throw error; });
                make();
            }
        };
        const takeEdits = () => {
            if (readEdits()) hear();
        };
        // After an edit cancelled a render, which had stopped the loop. The edit need not be of
        // this pattern.
        const remake = () => {
            if (readEdits() || empty) hear();
            else if (!hearing) make();
        };
        const placePattern = kit => {
            // Past the drum render too, when that is longer than the loop: the clip's tempo holds
            // from its start on, for a render as well.
            const longest = ticks => breakbeat.seconds(ticks, phrase.tempos) / Math.min(1, params.tempoScale);
            pattern = patternClip.place({trackId:tracks.idOf(patternTrack), mml:params.mml,
                ticks:phrase.end, seconds:longest});
            pattern.kit = kit;
            pattern.source = source();
            pattern.mml = patternClip.mml(pattern, phrase).mml;
        };
        const openPattern = () => {
            if (!patternOnTrack()) {
                tracks.ensure(patternTrack);
                use.kit(patternTrack);
                placePattern(kitUsed);
            }
            repl.tasks.every(editsTask, 10, takeEdits);
            const view = 'builtin/step-sequencer';
            repl.ui.enableExtension(view);
            repl.ui.openExtension(view, stepSequencer,
                {trackId:tracks.idOf(patternTrack), measure:patternOnTrack().measure, notes:kitNotes});
        };
        // Goes on with the pattern of the run before. `mml:` is what the user sees run, so it
        // wins over a pattern it no longer is.
        const takeOverPattern = () => {
            const clip = patternOnTrack();
            if (pattern || !clip) return;
            if (clip.source === source()) pattern = clip;
            else {
                placePattern(clip.kit);
                repl.stepSequencer.select(stepSequencer,
                    {trackId:tracks.idOf(patternTrack), measure:pattern.measure});
            }
            repl.tasks.every(editsTask, 10, takeEdits);
        };
        const finish = done => {
            const clip = patternOnTrack();
            if (clip && clip.kit !== kitUsed) {
                use.kit(patternTrack);
                clip.kit = kitUsed;
                // Not when the pane shows another track by now.
                const trackId = tracks.idOf(patternTrack);
                if (__replCall('stepSequencer.trackId', {instance:stepSequencer}) === trackId)
                    repl.stepSequencer.select(stepSequencer, {trackId, notes:kitNotes});
            }
            place(done);
        };
        const sampler = include('builtin/lib/plugins.js').catalogEntry(params.sampler.format, params.sampler.plugin);

        const makeAll = breakbeat.latest((done, cutOff) => {
            const otherwise = {failed:done, cancelled:() => cutOff(remake)};
            // An edit made as a render ended, too late to cancel it, is heard first.
            const unlessHeard = then => () => hearing ? done() : then();
            // 1. The drum phrase.
            phrase = breakbeat.phrase(params.mml);
            takeOverPattern();
            repl.buffers.put('drum.mid', mmlabc_to_smf.mml_to_smf_bytes(params.mml));

            // 2. The drum kit through the effect, on a virtual track. A kit of the sampler's
            // plugin plays the slices too, in the render that follows on its track.
            const drum = {midi:'drum.mid', output:'drum.wav', waitAudible:true,
                endSample:Math.round(breakbeat.seconds(phrase.end, phrase.tempos) * rate),
                setup(track) {
                    use.kit(track);
                    use.effect(track);
                }};
            if (kitPlugin.format === sampler.format && kitPlugin.pluginId === sampler.pluginId)
                breakbeat.render({...drum, next:chop}, unlessHeard(() => finish(done)), otherwise);
            else
                breakbeat.render(drum, unlessHeard(() =>
                    breakbeat.render(chop(), unlessHeard(() => finish(done)), otherwise)), otherwise);
        });
        const make = () => {
            endHearing();
            makeAll();
        };
        // The browser writes each selection's state to one file, so the state is kept in a
        // buffer of its own for the makings after it.
        repl.tasks.cancel(patternTask);
        repl.tasks.cancel(editsTask);
        repl.tasks.cancel(heardTask);
        repl.buffers.onBrowse(key => {
            if (key === 'pattern') {
                breakbeat.whenMade(patternTask, openPattern);
                return;
            }
            if (!Object.prototype.hasOwnProperty.call(use, key)) throw new Error('Nothing to browse for ' + key);
            const lib = key === 'kit' ? patch : effect;
            include('builtin/lib/browser.js').start({track:resultTrack, kind:key, cell:false}, event => {
                const state = key + '.state';
                repl.buffers.put(state, repl.file.read(event.stateFile));
                use[key] = track => lib.useSelected({...event, stateFile:repl.buffers.path(state), track});
                if (key === 'kit') {
                    kitPlugin = kitUsed = event;
                    // One the catalog does not list keeps the Step Sequencer's own rows.
                    kitNotes = repl.catalogDrumKits().find(
                        k => k.pluginId === event.pluginId && k.patch === event.patch)?.notes ?? [];
                }
                make();
            });
        });
        make();
    };
    const catalogs = 'try-amen-break.catalogs';
    repl.tasks.cancel(catalogs);
    if (repl.catalogsReady()) start();
    else repl.tasks.every(catalogs, 10, () => {
        if (!repl.catalogsReady()) return;
        repl.tasks.cancel(catalogs);
        start();
    });
}
// %%
{
    const pane = 'builtin/breakbeat';
    repl.ui.enableExtension(pane);
    repl.ui.showPane(pane);
}
