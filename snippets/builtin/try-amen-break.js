// %% @text name_try_amen_break
// @search amen break breakbeat drum slice chop sampler render high pass ブレイクビーツ ドラム スライス 逆順 サンプラー
{
    const resultTrack = 0;
    const patternTrack = 1;
    const params = {
        mml: "t130 o3 l16 'c<d+' r 'c<d+' r 'd<d+' r <d+ v6 >d v15 <d+ v6 >d v15 'c<d+' c 'd<d+' r <d+ v6 >d v15 'c<d+' r 'c<d+' r 'd<d+' r <d+ v6 >d v15 <d+ v6 >d v15 'c<d+' c 'd<d+' r <d+ v6 >d v15 'c<d+' r 'c<d+' r 'd<d+' r <d+ v6 >d v15 <d+ v6 >d v15 'c<d+' r <d+ r >'d<d+' r <d+ v6 >d v15 'c<d+' c 'd<d+' r <d+ v6 >d v15 <d+ v6 >d v15 'c<c+' r <d+ r >'d<d+' r",
        kit: 'sfz/Virtuosity_Drums_v0.925/Programs/01-basic-kit.sfz',
        // Controllers of that kit alone, each [number, value in 0..127], sent once it is loaded.
        // 72, Kick tune: 63.5 is as recorded, each 5.3 below it a semitone lower. 71, Kick
        // dampen: 0 is as recorded, and only above some 100 does it shorten the kick.
        kitControls: [[72, 37], [71, 110]],
        // Names in `tones`, in the order the sound passes them: ['vinyl'], ['ironOxide', 'vinyl'], []...
        effects: ['room', 'toTape', 'ironOxide', 'vinyl'],
        // `parameters`: set by name after the preset, each in 0..1.
        tones: {
            // The room the drums stand in. Output Mix: how much of it is heard, in place of as
            // much of the drums. Reverb Decay Time: how long it lasts, twice as long each 0.1
            // up. Reverb Size: how late its first echo comes.
            room: {plugin:'Surge XT Effects', preset:'Reverb 1/Room.srgfx', value:'Reverb 1/Room.srgfx',
                parameters:{'Output Mix':0.15, 'Reverb Decay Time':0.3, 'Reverb Size':0.1, 'Pre-Delay Pre-Delay':0}},
            ironOxide: {plugin:'Surge XT Effects', preset:'Airwindows/Tape/Iron Oxide.srgfx', value:'Airwindows/Tape/Iron Oxide.srgfx'},
            toTape: {plugin:'Surge XT Effects', preset:'Airwindows/Tape/To Tape.srgfx', value:'Airwindows/Tape/To Tape.srgfx'},
            vinyl: {plugin:'Surge XT Effects', preset:'Airwindows/Lo-Fi/To Vinyl.srgfx', value:'Airwindows/Lo-Fi/To Vinyl.srgfx'},
            drumSlam: {plugin:'Surge XT Effects', preset:'Airwindows/Dynamics/Drum Slam.srgfx', value:'Airwindows/Dynamics/Drum Slam.srgfx'},
            pressure: {plugin:'Surge XT Effects', preset:'Airwindows/Dynamics/Pressure.srgfx', value:'Airwindows/Dynamics/Pressure.srgfx'}
        },
        // The slices pass `tones` too, before the low cut: the lows drive the compressors.
        // `drive`: dB the slices are raised by before them; the higher, the more they are crushed.
        crush: ['drumSlam', 'pressure'],
        drive: 24,
        // A name in `orders`: which sixteenth of the phrase (0 is its head) each slice played is
        // from, and `:` how many sixteenths it lasts, 1 without. The phrase above has four
        // measures, from 0, 16, 32 and 48. Counted from the head of its measure:
        //   1 and 2: snares 4 12, kicks 0 2 10 11, ghost snares 7 9 15
        //   3:       snares 4 14, kicks 0 2 10,    ghost snares 7 9
        //   4:       snares 4 14, kicks 2 3 10,    ghost snares 1 7 9, a crash at 10
        order: 'late',
        orders: {
            backbeat: '0:2 10 11 4:2 6 7 8 9 0:2 12:2 14 15  0:2 11 10 4:2 6 15 10 11 2 7 12:2 12 15',
            roll: '0:2 10 11 4:2 6 7 8 9 0:2 12:2 14 15  0:2 0 11 4:2 7 9 10 4 11 9 4 4 4:.5 4:.5 4:.5 4:.5',
            late: '0:2 2:2 4:2 6 7 8 9 10 10 8 9 12:2  8 9 10 11 4:2 6 7 8 4 9 10 6 9 12:2',
            reverse: '15:2 14:2 12:2 11 10 9 8 7 6 4:2 2 0'
        },
        // How much faster the result is than the phrase, its tempo rounded to a whole number.
        tempoScale: 1.35,
        sampler: {format:'CLAP', plugin:'sforzando'},
        firstKey: 48,
        lowCut: {format:'CLAP', plugin:'Surge XT Effects', preset:'Mid-Side Tool/M-S EQ.srgfx',
            // `level`: dB, which keeps the crushed sound under full scale.
            parameters:['Mid Filter Low Cut', 'Side Filter Low Cut'], hz:100,
            levels:['Output Mid Gain', 'Output Side Gain'], level:-6}
    };
    const breakbeat = include('builtin/lib/breakbeat.js');
    const patch = include('builtin/lib/patch.js');
    const effect = include('builtin/lib/effect.js');
    const tracks = include('builtin/lib/tracks.js');
    const rate = uapmd.sequencer.getSampleRate();
    let phrase = breakbeat.phrase(params.mml);
    // The result's tempo, whole so that an MML can have the same, and how much faster than the
    // phrase that is.
    const phraseTempo = () => 60e6 / phrase.tempos[0].microseconds;
    const tempo = () => Math.max(1, Math.round(phraseTempo() * params.tempoScale));
    const tempoScale = () => tempo() / phraseTempo();

    // Sets the parameters of an instance by name: {name: value in 0..1}.
    const setParameters = (instanceId, plugin, values) => {
        const instance = uapmd.instance(instanceId);
        const controls = instance.getParameters();
        for (const [name, value] of Object.entries(values)) {
            const control = controls.find(c => c.name === name);
            if (!control) throw new Error(`${plugin} has no parameter '${name}'`);
            instance.setParameterValue(control.id, value);
        }
    };

    // The tones named, in order: {name, current, put}, `name` for the pane, `current` what the
    // player's effect browser opens on and put(track) puts it after the effects of the track.
    const shortName = name => name.split(/: |\//).pop();
    const tonesOf = names => names.map(name => {
        const wanted = params.tones[name];
        if (!wanted) throw new Error(`No tone '${name}': ${Object.keys(params.tones).join(', ')}`);
        const fx = repl.catalogEffects().find(
            e => ['plugin', 'preset', 'value'].every(key => e[key] === wanted[key]));
        if (!fx) throw new Error(`No effect ${JSON.stringify(wanted)} in the effect catalog`);
        return {name:shortName(fx.name), current:fx, put(track) {
            const {instanceId} = effect.use({format:fx.format, plugin:fx.plugin, preset:fx.preset, value:fx.value, track, append:true});
            setParameters(instanceId, fx.plugin, wanted.parameters ?? {});
        }};
    });

    // The renders run while frames are drawn: each step starts from the end of the render
    // before it, and the Breakbeat pane shows each buffer as it is made. A kit or an effect
    // picked in the player's browser makes them all again; done() ends a making. The pane's
    // drum kit button or a right click on its drum.mid opens the browser on the kit in use. Its
    // button of an effect opens it on that one, which the pick takes the place of; `+` adds the
    // pick at the end, a right click on the button takes the effect out, and one on drum.wav is
    // a click on the last.
    // The pane's drum pattern button shows the phrase in the Step Sequencer, whose edits are
    // written to `mml:` above in the editor, play the measure shown once, without the effect,
    // and then make everything again. A run of this cell goes on with the pattern shown, put
    // anew when `mml:` was changed by hand.
    // The pane's drum-dry.wav is the drums without the effects, to compare with. A click on it
    // makes it, not the making of the others, as a render stops the loop.
    // The pane's to timeline button puts the result on a track of its own, repeated to the end
    // of the song, and loops the whole song. Made again, the new result loops in place of that
    // one until the button is clicked again.

    // The order as [{step, tick, length}], and the tick it ends at.
    const sixteenth = breakbeat.division / 4;
    const orderNotes = (() => {
        const order = params.orders[params.order];
        if (!order) throw new Error(`No order '${params.order}': ${Object.keys(params.orders).join(', ')}`);
        let tick = 0;
        return order.trim().split(/\s+/).map(part => {
            const [step, steps = 1] = part.split(':').map(Number);
            const length = Math.round(steps * sixteenth);
            if (!(step >= 0) || !(length > 0)) throw new Error(`Order '${params.order}': '${part}'`);
            tick += length;
            return {step, tick:tick - length, length};
        });
    })();
    const orderEnd = orderNotes.reduce((end, note) => end + note.length, 0);

    // 3. One slice per Note On.
    // 4. The slices in a new order, raised in pitch so the phrase lasts 1 / tempoScale(): the
    // options of its render.
    const chop = () => {
        const slices = repl.audio.slice('drum.wav', 'drum.mid', 'slice-');
        if (slices.length !== phrase.onsets.length)
            throw new Error(`${slices.length} slices for ${phrase.onsets.length} Note On times`);
        // The slice sounding at a sixteenth of the phrase, whatever notes it has by now.
        const sliceAt = step => Math.max(0, phrase.onsets.filter(tick => tick <= step * sixteenth).length - 1);
        repl.buffers.put('chop.mid', breakbeat.smf({end:orderEnd,
            tempos:phrase.tempos.map(t => ({tick:t.tick, microseconds:Math.round(t.microseconds / tempoScale())})),
            notes:orderNotes.map(({step, tick, length}) => ({tick, length,
                key:params.firstKey + sliceAt(step), velocity:127}))}));
        repl.buffers.put('chop.sfz', breakbeat.bytesOf(breakbeat.sfz(slices,
            {firstKey:params.firstKey, cents:1200 * Math.log2(tempoScale()), opcodes:`volume=${params.drive}`})));
        const crush = tonesOf(params.crush);
        const cut = params.lowCut;
        return {midi:'chop.mid', output:'result.wav', waitAudible:true,
            endSample:Math.round(breakbeat.seconds(orderEnd, phrase.tempos) / tempoScale() * rate),
            setup(track) {
                const {instanceId} = patch.use({...params.sampler, track});
                const loaded = uapmd.instance(instanceId).loadState(repl.sfzState({instanceId, sfz:'chop.sfz'}));
                if (!loaded.success) throw new Error('sfz state: ' + loaded.error);
                crush.forEach(tone => tone.put(track));
                const {instanceId:filter} = effect.use({...cut, value:cut.preset, track, append:true});
                const all = (names, value) => Object.fromEntries(names.map(name => [name, value]));
                // Surge's frequency: semitones from 440 Hz in -60..70; its level: dB in -48..12.
                setParameters(filter, cut.plugin, {...all(cut.parameters, (12 * Math.log2(cut.hz / 440) + 60) / 130),
                    ...all(cut.levels, (cut.level + 48) / 60)});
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
    const removePlugins = track => {
        const plugins = () => tracks.info(track).nodes.filter(node => node.instanceId >= 0);
        if (plugins().some(node => node.instanceId === repl.scope.target())) repl.scope.setTarget(-1);
        for (const node of plugins()) uapmd.instance(node.instanceId).dispose();
        const deadline = Date.now() + 10000;
        while (plugins().length > 0) {
            if (Date.now() >= deadline) throw new Error('Could not remove the plugins of track ' + track);
            repl.processEvents();
        }
    };
    const place = done => {
        const trackId = tracks.ensure(resultTrack);
        removePlugins(resultTrack);
        result = breakbeat.put(trackId, repl.buffers.path('result.wav'));
        breakbeat.muteArranged(true);
        loop();
        done();
    };

    const patternTask = 'try-amen-break.pattern';
    const editsTask = 'try-amen-break.edits';
    const heardTask = 'try-amen-break.heard';
    const arrangeTask = 'try-amen-break.arrange';

    // Right after startup the catalogs are still read; the rest waits for them in a task, so
    // frames are drawn meanwhile.
    const start = () => {
        // The kit and the effects in use, each put on a track: those of `params` at first.
        const kit = repl.catalogDrumKits().find(k => k.patch === params.kit);
        if (!kit) throw new Error(`No drum kit '${params.kit}' in the patch catalog`);
        const effects = tonesOf(params.effects);
        // The kit of `params` picked in the browser gets its controls too; another has its own.
        // Returns whether they were sent, which use.kit() gives back.
        const control = ({instanceId}, {pluginId, patch}) => {
            if (pluginId !== kit.pluginId || patch !== kit.patch) return false;
            for (const [number, value] of params.kitControls) repl.midi.controlChange(instanceId, number, value);
            return params.kitControls.length > 0;
        };
        // The renders outrun the disk: the kit's samples are read whole, once for this snippet.
        const wholeFor = 'try-amen-break';
        const use = {
            kit: track => control(patch.use({format:kit.format, pluginId:kit.pluginId, patch:kit.patch, track, wholeFor}), kit),
            effect: track => effects.forEach(tone => tone.put(track))
        };
        let kitPlugin = kit;
        const nameEffects = () => repl.buffers.put('effects.json',
            breakbeat.bytesOf(JSON.stringify(effects.map(tone => tone.name))));
        // The notes it plays with their names, which the Step Sequencer lists as its rows.
        let kitNotes = kit.notes;
        // Equal only for the same kit and controls, in another run of this cell too.
        let kitUsed = JSON.stringify([kit, params.kitControls]);

        // The phrase on a track of its own with the kit in use, made when first asked for:
        // its clip, beside which `kit` is the kit on the track, `controlled` whether the
        // instance was sent controls, `source` what it was made from and `mml` its notes when
        // last read.
        const patternClip = include('builtin/lib/pattern-clip.js');
        const patternOnTrack = () => uapmd.sequencer.getTrackInfos().length > patternTrack
            ? patternClip.on(tracks.idOf(patternTrack)) : null;
        const source = () => JSON.stringify([params.mml, params.tempoScale, orderEnd]);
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
        const placePattern = ({kit, controlled}) => {
            // Past the song, and past the drum render, when that is longer: the clip's tempo
            // holds from its start on, for a render as well.
            const song = include('builtin/lib/song.js').end() / rate;
            const longest = ticks => Math.max(breakbeat.seconds(ticks, phrase.tempos), song,
                breakbeat.seconds(orderEnd, phrase.tempos) / tempoScale());
            pattern = patternClip.place({trackId:tracks.idOf(patternTrack), mml:params.mml,
                ticks:phrase.end, seconds:longest});
            Object.assign(pattern, {kit, controlled});
            pattern.source = source();
            pattern.mml = patternClip.mml(pattern, phrase).mml;
        };
        const openPattern = () => {
            if (!patternOnTrack()) {
                tracks.ensure(patternTrack);
                placePattern({kit:kitUsed, controlled:use.kit(patternTrack)});
            }
            repl.tasks.every(editsTask, 10, takeEdits);
            const view = 'builtin/step-sequencer';
            repl.ui.enableExtension(view);
            repl.ui.openExtension(view, stepSequencer,
                {trackId:tracks.idOf(patternTrack), measure:patternOnTrack().measure, notes:kitNotes});
        };
        const replacePattern = clip => {
            placePattern(clip);
            repl.stepSequencer.select(stepSequencer,
                {trackId:tracks.idOf(patternTrack), measure:pattern.measure});
        };
        const arrange = () => {
            if (!result) return;
            const end = breakbeat.arrange('result.wav', tracks.idOf(resultTrack));
            const clip = patternOnTrack();
            // The song may reach the pattern now, and its tempos move the measures.
            if (clip) replacePattern(clip);
            // The tempos of the song's MIDI files win over this one.
            else if (uapmd.timeline.getClips(uapmd.timeline.getMasterTrackId()).length === 0)
                uapmd.timeline.setTempo(tempo());
            include('builtin/lib/transport.js').loop(end);
        };
        const arrangeWhenMade = () => repl.tasks.every(arrangeTask, 10, () => {
            if (repl.buffers.making() || hearing) return;
            repl.tasks.cancel(arrangeTask);
            arrange();
        });
        // Goes on with the pattern of the run before. `mml:` is what the user sees run, so it
        // wins over a pattern it no longer is.
        const takeOverPattern = () => {
            const clip = patternOnTrack();
            if (pattern || !clip) return;
            if (clip.source === source()) pattern = clip;
            else replacePattern(clip);
            repl.tasks.every(editsTask, 10, takeEdits);
        };
        const finish = done => {
            const clip = patternOnTrack();
            if (clip && clip.kit !== kitUsed) {
                // The controls sent to an instance stay when it loads another kit. A new one
                // stops the UI for a second longer.
                if (clip.controlled) removePlugins(patternTrack);
                clip.controlled = use.kit(patternTrack);
                clip.kit = kitUsed;
                // Not when the pane shows another track by now.
                const trackId = tracks.idOf(patternTrack);
                if (__replCall('stepSequencer.trackId', {instance:stepSequencer}) === trackId)
                    repl.stepSequencer.select(stepSequencer, {trackId, notes:kitNotes});
            }
            place(done);
        };
        const dryWav = 'drum-dry.wav';
        // The phrase and the kit that the buffer `dryWav`, if any, is of.
        let dryOf = null;
        const drum = () => ({midi:'drum.mid', waitAudible:true,
            endSample:Math.round(breakbeat.seconds(phrase.end, phrase.tempos) * rate)});
        const playDry = () => {
            if (hearing) return;
            breakbeat.aside({...drum(), output:dryWav, setup(track) { use.kit(track); }},
                () => { if (!hearing) repl.buffers.preview(dryWav); });
        };
        const sampler = include('builtin/lib/plugins.js').catalogEntry(params.sampler.format, params.sampler.plugin);

        const makeAll = breakbeat.latest((done, cutOff) => {
            const otherwise = {failed:done, cancelled:() => cutOff(remake)};
            // An edit made as a render ended, too late to cancel it, is heard first.
            const unlessHeard = then => () => hearing ? done() : then();
            // 1. The drum phrase.
            phrase = breakbeat.phrase(params.mml);
            takeOverPattern();
            const made = JSON.stringify([params.mml, kitUsed]);
            if (dryOf !== made) repl.buffers.remove(dryWav);
            dryOf = made;
            repl.buffers.put('drum.mid', mmlabc_to_smf.mml_to_smf_bytes(params.mml));

            // 2. The drum kit through the effects, on a virtual track. A kit of the sampler's
            // plugin plays the slices too, in the render that follows on its track.
            const wet = {...drum(), output:'drum.wav', setup(track) {
                use.kit(track);
                use.effect(track);
            }};
            if (kitPlugin.format === sampler.format && kitPlugin.pluginId === sampler.pluginId)
                breakbeat.render({...wet, next:chop}, unlessHeard(() => finish(done)), otherwise);
            else
                breakbeat.render(wet, unlessHeard(() =>
                    breakbeat.render(chop(), unlessHeard(() => finish(done)), otherwise)), otherwise);
        });
        const make = () => {
            endHearing();
            makeAll();
        };
        // Opens the player's browser of `kind` on `current` (none: where it was left). `pick`
        // gets each selection, `keep` puts its state in the buffer named for the makings after
        // it, as the browser writes every state to one file, and then everything is made again.
        const browse = (kind, current, pick) =>
            include('builtin/lib/browser.js').start({track:resultTrack, kind, cell:false, current}, event => {
                const keep = name => {
                    const stateFile = repl.buffers.put(name, repl.file.read(event.stateFile));
                    return track => ({...event, stateFile, track});
                };
                pick(event, keep);
                make();
            });
        const browseKit = () => browse('kit', {...kitPlugin, preset:kitPlugin.patch}, (event, keep) => {
            const selected = keep('kit.state');
            use.kit = track => control(patch.useSelected({...selected(track), wholeFor}), event);
            kitPlugin = kitUsed = event;
            // The same kit may come with another state.
            dryOf = null;
            // One the catalog does not list keeps the Step Sequencer's own rows.
            kitNotes = repl.catalogDrumKits().find(
                k => k.pluginId === event.pluginId && k.patch === event.patch)?.notes ?? [];
        });
        const browseEffect = index => {
            // What the next pick takes the place of: after the first, the one picked before.
            let replaced = effects[index];
            browse('effect', replaced?.current, (event, keep) => {
                const kept = effects.filter(tone => tone !== replaced).map(tone => tone.state);
                let n = 0;
                while (kept.includes(`effect-${n}.state`)) ++n;
                const state = `effect-${n}.state`;
                const selected = keep(state);
                const picked = {name:shortName(event.patch), current:{...event, preset:event.patch}, state,
                    put(track) { effect.useSelected({...selected(track), append:true}); }};
                const at = effects.indexOf(replaced);
                effects.splice(at < 0 ? effects.length : at, 1, picked);
                replaced = picked;
                nameEffects();
            });
        };
        nameEffects();
        repl.tasks.cancel(patternTask);
        repl.tasks.cancel(editsTask);
        repl.tasks.cancel(heardTask);
        repl.tasks.cancel(arrangeTask);
        repl.buffers.onBrowse(key => {
            const [what, index = effects.length - 1] = key.split(':');
            if (what === 'pattern') breakbeat.whenMade(patternTask, openPattern);
            else if (what === 'dry') playDry();
            else if (what === 'arrange') arrangeWhenMade();
            else if (what === 'kit') browseKit();
            else if (what === 'effect') browseEffect(Number(index));
            else if (what === 'effect-off') {
                effects.splice(Number(index), 1);
                nameEffects();
                make();
            } else throw new Error('Nothing to browse for ' + key);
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
