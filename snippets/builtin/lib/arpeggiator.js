(() => {
    // Semitones above the key's root of each scale base.
    const scales = {
        major: [0, 2, 4, 5, 7, 9, 11],
        minor: [0, 2, 3, 5, 7, 8, 10],
        majorPentatonic: [0, 2, 4, 7, 9],
        minorPentatonic: [0, 3, 5, 7, 10]
    };
    const types = ['up', 'down', 'updown', 'updownTop'];
    // MML `o5 c`, the pitch of the key C root at octave offset 0.
    const middle = 60;

    function check(condition, message) {
        if (!condition) throw new Error('arpeggiator: ' + message);
    }

    // One cycle of `type` over the ascending `tones`; neither end repeats.
    function cycle(tones, type, top) {
        if (type === 'up') return tones;
        if (type === 'down') return tones.slice().reverse();
        const rising = type === 'updownTop' ? [...tones, top] : tones;
        return [...rising, ...rising.slice(1, -1).reverse()];
    }

    // `tones` and their copies in the `octaves - 1` octaves above.
    function spread(tones, octaves) {
        return Array.from({length:octaves}, (_, octave) => tones.map(pitch => pitch + 12 * octave)).flat();
    }

    const audible = pitch => pitch >= 0 && pitch <= 127;

    // Chords of `progression` in key C, with their tick ranges.
    function chords(progression, strict = false) {
        check(typeof progression === 'string' && progression.trim(), 'progression is required');
        const resolved = cmrt_chord.resolve_chord_or_mml(progression);
        const source = mmlabc_to_smf.mml_preprocessor.extract_embedded_json(resolved.mml);
        const ast = mmlabc_to_smf.pass2_ast.tokens_to_ast(
            mmlabc_to_smf.pass1_parser.parse_mml(source.remaining_mml,
                {strict:strict && !resolved.from_chord}));
        const events = mmlabc_to_smf.pass3_events.ast_to_events(ast, true);
        const starts = new Map();
        let end = 0;
        for (const event of events) {
            end = Math.max(end, event.time);
            if (event.type !== 'note_on' || !(event.velocity > 0)) continue;
            if (!starts.has(event.time)) starts.set(event.time, new Set());
            starts.get(event.time).add(event.note);
        }
        const times = [...starts.keys()].sort((a, b) => a - b);
        check(times.length && end > times[times.length - 1], 'progression has no notes: ' + progression);
        return times.map((start, index) => ({
            start,
            end: index + 1 < times.length ? times[index + 1] : end,
            tones: [...starts.get(start)].sort((a, b) => a - b)
        }));
    }

    // Notes of `pattern` from `start`, one per `noteValue`, until `end`. Each lasts to the next onset.
    function fill(pattern, start, end, noteValue, velocity) {
        const notes = [];
        for (let tick = start, step = 0; tick < end; tick += noteValue, step++)
            notes.push({tick, length:Math.min(tick + noteValue, end) - tick,
                pitch:pattern[step % pattern.length], velocity});
        return notes;
    }

    // The notes of one loop, and its length in ticks (480 per beat).
    function notes({key, base, type, octaves, offset, noteValue, velocity, progression}, parts) {
        check(Number.isInteger(key) && key >= 0 && key < 12, 'key must be 0..11');
        check(base === 'progression' || Object.hasOwn(scales, base), 'unknown base: ' + base);
        check(types.includes(type), 'unknown type: ' + type);
        check(Number.isInteger(octaves) && octaves >= 1, 'octaves must be a positive integer');
        check(Number.isInteger(offset), 'offset must be an integer');
        check(Number.isInteger(noteValue) && noteValue > 0, 'noteValue must be positive ticks');
        check(Number.isInteger(velocity) && velocity >= 1 && velocity <= 127, 'velocity must be 1..127');
        // A range of 3 or more octaves starts an octave lower, so that it stays around `middle`.
        const shift = key + 12 * offset - (octaves >= 3 ? 12 : 0);
        const pattern = tones => {
            const top = tones[0] + 12 * octaves;
            const pitches = cycle(spread(tones, octaves), type, top).filter(audible);
            check(pitches.length, 'every pitch is outside 0..127');
            return pitches;
        };
        if (base !== 'progression') {
            const steps = pattern(scales[base].map(step => middle + shift + step));
            const loopTicks = steps.length * noteValue;
            return {notes:fill(steps, 0, loopTicks, noteValue, velocity), loopTicks};
        }
        parts ??= chords(progression);
        return {
            notes: parts.flatMap(({start, end, tones}) =>
                fill(pattern(tones.map(pitch => pitch + shift)), start, end, noteValue, velocity)),
            loopTicks: parts[parts.length - 1].end
        };
    }

    // `cycle` (as `notes` returns it) repeated from 0 until `ticks`; a note reaching past
    // `ticks` is cut there.
    function repeat({notes:list, loopTicks}, ticks) {
        check(Number.isInteger(ticks) && ticks >= 0, 'ticks must be a non-negative integer');
        const repeated = [];
        for (let start = 0; start < ticks; start += loopTicks)
            for (const note of list) {
                const tick = start + note.tick;
                if (tick >= ticks) break;
                repeated.push({...note, tick, length:Math.min(note.length, ticks - tick)});
            }
        return {notes:repeated, loopTicks:ticks};
    }

    // MIDI 1.0 UMP of `notes`, tick ordered; at one tick a Note Off comes before a Note On,
    // since UAPMD delivers events of a tick in the order they are stored.
    function umpEvents(notes) {
        const events = notes.flatMap(({tick, length, pitch, velocity}) => [
            {tick, on:true, words:[(0x20900000 | pitch << 8 | velocity) >>> 0]},
            {tick:tick + length, on:false, words:[(0x20800000 | pitch << 8) >>> 0]}
        ]);
        events.sort((a, b) => a.tick - b.tick || a.on - b.on);
        return events.map(({tick, words}) => ({tick, words}));
    }

    const loops = ['arpeggio', 'song'];

    // A song's master tempo clips, when the project has any, set the timeline's tempo;
    // `setTempo` would last only until UAPMD applies them again.
    const hasSongTempo = () => uapmd.timeline.getClips(uapmd.timeline.getMasterTrackId()).length > 0;

    function startTransport(track) {
        const instrument = include('builtin/lib/plugins.js').instrumentOn(track);
        if (instrument >= 0) uapmd.sequencer.setPluginBypassed(instrument, false);
        uapmd.audio.setEngineEnabled(true);
        if (!uapmd.timeline.getState().isPlaying) uapmd.sequencer.startPlayback();
    }

    // Loops the notes of `settings` (the `notes` settings, `bpm` and `loop`) as one MIDI clip
    // at 0 on track number `track`, which UAPMD's sequencer plays. `loop` 'arpeggio' loops
    // one cycle; 'song' loops to the end of the other clips, the cycle repeated to fill it,
    // or one cycle when there are none. `update` replaces the notes while playing. The clip
    // plays at `bpm`, or at the song's tempo when the project's song has master tempo clips.
    function playTimeline(track, settings) {
        const trackId = include('builtin/lib/tracks.js').idOf(track);
        const sampleRate = uapmd.sequencer.getSampleRate();
        let clipId, clipTempo;

        function update(next, cycle = notes(next)) {
            check(Number.isFinite(next.bpm) && next.bpm > 0, 'bpm must be positive');
            check(loops.includes(next.loop), 'unknown loop: ' + next.loop);
            const songTempo = hasSongTempo();
            if (!songTempo) uapmd.timeline.setTempo(next.bpm);
            const tempo = songTempo ? uapmd.timeline.getState().tempo : next.bpm;
            const song = next.loop === 'song'
                ? Math.ceil(include('builtin/lib/song.js').end(clipId === undefined ? [] : [clipId])) : 0;
            const samples = song || Math.round(cycle.loopTicks / 480 * 60 / tempo * sampleRate);
            const list = song ? repeat(cycle, Math.floor(song / sampleRate * tempo / 60 * 480)).notes
                : cycle.notes;
            const removeClipIds = [];
            if (tempo !== clipTempo) {
                // A new tempo needs a new clip, since a clip keeps its creation tempo. An
                // empty clip is silent until the replacement fills it.
                const created = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, tempo);
                check(created, 'could not create the clip');
                if (clipId !== undefined) removeClipIds.push(clipId);
                clipId = created;
                clipTempo = tempo;
            }
            __replCall('timeline.replaceMidiClip',
                {trackId, clipId, events:umpEvents(list), durationSamples:samples, removeClipIds});
            repl.timeline.setLoop(0, samples);
        }

        // Stops the transport and removes the clip and the loop range.
        function stop() {
            uapmd.sequencer.stopPlayback();
            if (clipId !== undefined) uapmd.timeline.removeClip(clipId);
            repl.timeline.clearLoop();
            clipId = undefined;
        }

        update(settings);
        startTransport(track);
        return {update, stop, clipId:() => clipId};
    }

    // Plays the notes of `settings` (the `notes` settings and `bpm`) on track number `track` on
    // the audio clock, without a clip. With master tempo clips in the project they keep the
    // song's tempo and beat, and the transport loops to the song's end. `update` changes them from the next line of the new note
    // value on, with no silence before it. `stopped` tells whether another performance ended
    // this one, whose transport `stop` then leaves alone.
    function playRealtime(track, settings) {
        const trackId = include('builtin/lib/tracks.js').idOf(track);
        let view;

        function update(next, cycle = notes(next)) {
            check(Number.isFinite(next.bpm) && next.bpm > 0, 'bpm must be positive');
            const index = uapmd.sequencer.getTrackInfos().findIndex(info => info.trackId === trackId);
            check(index >= 0, 'the track was removed');
            const song = hasSongTempo();
            if (!song) uapmd.timeline.setTempo(next.bpm);
            const songEnd = song && Math.ceil(include('builtin/lib/song.js').end()) || undefined;
            repl.arpeggio.set({track:index, notes:cycle.notes, loopTicks:cycle.loopTicks, bpm:next.bpm, songEnd});
            view = repl.arpeggio.view;
        }
        const stopped = () => repl.arpeggio.view !== view;
        function stop() {
            if (stopped()) return;
            repl.arpeggio.clear();
            uapmd.sequencer.stopPlayback();
        }

        const cycle = notes(settings);
        repl.sequence.clear();
        update(settings, cycle);
        startTransport(track);
        return {update, stop, stopped};
    }

    // How the notes sound: 'timeline' as a clip, 'realtime' without a gap at a change.
    const players = {timeline:playTimeline, realtime:playRealtime};
    function play(track, settings, player = 'timeline') {
        check(Object.hasOwn(players, player), 'unknown player: ' + player);
        return players[player](track, settings);
    }

    const bases = [...Object.keys(scales), 'progression'];
    const keyNames = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
    const bpms = Array.from({length:25}, (_, i) => 60 + 5 * i);
    const pane = 'arpeggiator';

    // The pane's choices in order. Each widget id is the setting it sets, to the value
    // at the picked index.
    function controls() {
        return [
            {id:'key', label:repl.text('arp_key'), values:keyNames.map((_, key) => key), options:keyNames},
            {id:'base', label:repl.text('arp_base'), values:bases, options:[repl.text('arp_major'),
                repl.text('arp_minor'), repl.text('arp_major_pentatonic'), repl.text('arp_minor_pentatonic'),
                repl.text('arp_progression')]},
            {id:'type', label:repl.text('arp_type'), values:types, segmented:true, options:[repl.text('arp_up'),
                repl.text('arp_down'), repl.text('arp_updown'), repl.text('arp_updown_top')]},
            {id:'octaves', label:repl.text('arp_octaves'), values:[1, 2, 3, 4], segmented:true,
                options:['1', '2', '3', '4']},
            {id:'offset', label:repl.text('arp_offset'), values:[-2, -1, 0, 1, 2], segmented:true,
                options:['-2', '-1', '0', '+1', '+2']},
            {id:'bpm', label:repl.text('arp_bpm'), values:bpms, options:bpms.map(String)},
            {id:'noteValue', label:repl.text('arp_note_value'), values:[480, 240, 120, 320, 160, 80],
                segmented:true, options:[repl.text('arp_quarter'), repl.text('arp_eighth'),
                    repl.text('arp_sixteenth'), repl.text('arp_quarter_triplet'),
                    repl.text('arp_eighth_triplet'), repl.text('arp_sixteenth_triplet')]},
            {id:'velocity', label:repl.text('arp_velocity'), values:[100, 127], segmented:true,
                options:['100', '127']},
            {id:'loop', label:repl.text('arp_loop'), values:loops, segmented:true,
                options:[repl.text('arp_loop_arpeggio'), repl.text('arp_loop_song')]}
        ];
    }

    // Plays `settings` (as `play` takes them, with `player`) on track number `track` and opens
    // a dockable pane whose choices change them while playing. Closing the pane or the app stops
    // it; opening again replaces the running one, whichever `player` it has. The realtime pane
    // has no `loop` choice, as it puts no clip on the timeline.
    function open(track, settings, player = 'timeline') {
        globalThis.arpeggiator?.close();
        const list = controls().filter(({id}) => player === 'timeline' || id !== 'loop');
        const widgets = list.map(({id, label, values, options, segmented}) => {
            const value = values.indexOf(settings[id]);
            check(value >= 0, `${id} is not one of the pane's choices: ${settings[id]}`);
            return {id, type:'choice', label, options, value, segmented:segmented === true};
        });
        let current = {...settings, progression:settings.progression ?? ''};
        widgets.splice(2, 0, {id:'progression', type:'text',
            label:repl.text('arp_progression_input'), value:current.progression});
        const playing = play(track, current, player);
        let lastValues;
        const controller = {
            id:pane, track, clipId:playing.clipId, settings:() => current,
            close() {
                repl.tasks.cancel(pane);
                repl.app.onExit(pane, null);
                if (globalThis.arpeggiator === controller) delete globalThis.arpeggiator;
                try { playing.stop(); }
                finally { repl.ui.close(pane); }
            }
        };
        globalThis.arpeggiator = controller;
        try {
            const title = repl.text(player === 'realtime' ? 'arp_title_realtime' : 'arp_title');
            repl.ui.show({id:pane, title, widgets});
            repl.app.onExit(pane, controller.close);
        } catch (error) {
            controller.close();
            throw error;
        }
        repl.tasks.every(pane, 16, () => {
            try {
                const {open, values} = repl.ui.poll(pane);
                if (!open || playing.stopped?.()) return controller.close();
                const textChanged = values.progression !== (lastValues?.progression ?? current.progression);
                const choicesChanged = list.some(({id}) => values[id] !== lastValues?.[id]);
                if (!textChanged && !choicesChanged) return;
                lastValues = values;
                const next = {...current};
                for (const {id, values:choices} of list) next[id] = choices[values[id]];

                let cycle;
                if (textChanged) {
                    try {
                        const parts = chords(values.progression, true);
                        if (next.base === 'progression') cycle = notes(next, parts);
                        next.progression = values.progression;
                    } catch (_) {
                        // Keep the previous progression available while the draft is corrected.
                    }
                    repl.ui.setTextInvalid(pane, 'progression', values.progression,
                        next.progression !== values.progression);
                }
                if (list.some(({id}) => next[id] !== current[id])
                    || (next.base === 'progression' && next.progression !== current.progression)) {
                    if (next.base === 'progression' && !cycle) {
                        try { cycle = notes(next); }
                        catch (_) {
                            repl.ui.setTextInvalid(pane, 'progression', values.progression, true);
                            return;
                        }
                    }
                    playing.update(next, cycle);
                }
                current = next;
            } catch (error) {
                controller.close();
                throw error;
            }
        });
        return controller;
    }

    return {notes, repeat, umpEvents, play, open, types, bases, loops};
})();
