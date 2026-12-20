// Plays the performance pads from the events of their surface. Loading only defines functions.
(() => {
    const sequencer = uapmd.sequencer;
    const patch = include('builtin/lib/patch.js');
    const plugins = include('builtin/lib/plugins.js');
    const transport = include('builtin/lib/transport.js');
    const noteRepeat = include('builtin/lib/note-repeat.js');
    const phrases = include('builtin/lib/performance-pads-phrase.js');

    const attempts = 8;

    // Other patches for the pads. A pad plays its old patch until the files of the new one
    // are read; `loading(pad)` runs just before it is loaded, and `loaded(pad)` after.
    function rerolls(loading, loaded) {
        const drawn = new Map();
        function draw(pad, candidates, redraws) {
            if (redraws === attempts || !candidates.length) return;
            const [entry] = candidates.splice(Math.floor(Math.random() * candidates.length), 1);
            drawn.set(pad, {entry, candidates, redraws, since:Date.now(), reading:patch.readAhead(entry)});
        }
        function drop(pad) {
            drawn.get(pad)?.reading.release();
            drawn.delete(pad);
        }
        function load(pad, {entry, candidates, redraws, since}) {
            loading(pad);
            try {
                __replPatchSelect('pad', {plugin:pad.plugin, patch:entry.patch, redraws, readAheadMs:Date.now() - since}, () => {
                    plugins.loadPatch(pad.instance, false, entry, entry.patch);
                    pad.patch = entry.patch;
                    // A Note On in the audio block that takes the patch is lost. The engine may be off.
                    if (uapmd.audio.isEngineEnabled()) transport.nextBlock();
                });
            } catch (error) {
                console.log(pad.plugin + ' / ' + entry.patch + ': ' + error.message);
                draw(pad, candidates, redraws + 1);
                return;
            }
            loaded(pad);
        }
        return {
            // Again while one is read: that one is given up for another.
            start(pad) {
                drop(pad);
                draw(pad, pad.candidates.filter(entry => entry.patch !== pad.patch), 0);
            },
            step() {
                for (const [pad, reroll] of drawn) {
                    if (!reroll.reading.ready()) continue;
                    drawn.delete(pad);
                    load(pad, reroll);
                }
            },
            end() { for (const pad of [...drawn.keys()]) drop(pad); }
        };
    }

    // `pads` holds the pad of region i + 1 at i, and nothing where it can't play yet.
    // `perPlugin` maps a pluginId to how its pads play: {octave} shifts all notes, {yParameter}
    // names the parameter that y of the XY pad sets in place of the controller, and
    // {repeat:{bpm, beats, gate}} repeats a note held on the pads. `keyboard` is {rows, scale}:
    // the keys of one octave each from the lowest, and the notes of the first row. They play the
    // pad played last, or else the first one. With `phrase`, {bpm, bars, stop}, what they play
    // first repeats, the pads only choose its sound, and the key `stop` discards it.
    // `select(pad)` runs when the XY pad and the keys
    // take over the sound of a pad, `sounded(pad)` at each onset of its notes, and
    // `loaded(pad)` when a pad got another patch.
    function play({xy, pads, instrumentCount, instrumentNote, chordNotes, perPlugin = {},
        keyboard:{rows, scale} = {rows:[], scale:[]}, phrase:phraseOptions, select, sounded, loaded}) {
        const repetition = noteRepeat.create();
        let held;
        let cc;
        let lastPad;
        let chordMode = false;
        const keyNotes = new Map(rows.flatMap((keys, octave) =>
            [...keys].map((key, i) => [key, scale[i] + 12 * octave])));
        const heldKeys = new Map(); // Of each key that sounds, {pad, note}.
        const phrase = phraseOptions && phrases.create(phraseOptions, {repetition, tuned, sounded, carried:endKey});
        const others = rerolls(pad => {
                if (held?.instance === pad.instance) release();
                releaseKeys(pad);
            },
            pad => {
                loaded(pad);
                if (pad === lastPad) select(pad);
            });
        function release() {
            if (!held) return;
            if (held.repeat) repetition.stop();
            else for (const note of held.notes) endNote(held.instance, note);
            held = undefined;
        }
        // A pad and a key may hold the same note: the last to let go ends it. It ends before it
        // starts again, as some plugins need a Note Off for each Note On.
        const holders = new Map();
        function startNote(instance, note) {
            const id = instance + '/' + note;
            const before = holders.get(id) ?? 0;
            holders.set(id, before + 1);
            if (before) sequencer.sendNoteOff(instance, note);
            sequencer.sendNoteOn(instance, note);
        }
        function endNote(instance, note) {
            const id = instance + '/' + note;
            const left = holders.get(id) - 1;
            if (left) holders.set(id, left);
            else {
                holders.delete(id);
                sequencer.sendNoteOff(instance, note);
            }
        }
        function tuned(pad, note) { return note + 12 * (perPlugin[pad.pluginId]?.octave ?? 0); }
        const yParameters = new Map(); // Of each instance, the id of its `yParameter`.
        function sendY({instance, pluginId}, value) {
            const name = perPlugin[pluginId]?.yParameter;
            if (!name) { repl.midi.controlChange(instance, xy.controller, value); return; }
            const plugin = uapmd.instance(instance);
            if (!yParameters.has(instance)) {
                const parameter = plugin.getParameters().find(p => p.name === name);
                if (!parameter) throw new Error(pluginId + ' has no parameter ' + name);
                yParameters.set(instance, parameter.id);
            }
            plugin.setParameterValue(yParameters.get(instance), value / 127);
        }
        function noteOn(pad, notes, instrumentPad) {
            const {instance, pluginId} = pad;
            // There is one repetition, and the phrase has it.
            const repeat = phrase?.running() ? undefined : perPlugin[pluginId]?.repeat;
            held = {pad, instance, notes:notes.map(note => tuned(pad, note)), instrumentPad, repeat};
            if (repeat) repetition.start(instance, [held.notes], repeat);
            else {
                for (const note of held.notes) startNote(instance, note);
                sounded(pad);
            }
        }
        function playInstrument(pad) {
            noteOn(pad, chordMode ? chordNotes : [instrumentNote], pad);
        }
        function endKey(key) {
            const sounding = heldKeys.get(key);
            if (!sounding) return;
            heldKeys.delete(key);
            endNote(sounding.pad.instance, sounding.note);
        }
        function releaseKey(key) {
            phrase?.release(key);
            endKey(key);
        }
        function releaseKeys(pad) {
            for (const [key, sounding] of heldKeys) if (sounding.pad === pad) releaseKey(key);
        }
        function pressKey(key) {
            if (key === phraseOptions?.stop) { phrase.stop(); return; }
            if (!keyNotes.has(key)) return;
            if (!lastPad) {
                if (!pads[0]) return;
                lastPad = pads[0];
                select(lastPad);
            }
            if (phrase) {
                if (held?.repeat) release();
                phrase.press(lastPad, key, keyNotes.get(key));
            }
            const note = tuned(lastPad, keyNotes.get(key));
            heldKeys.set(key, {pad:lastPad, note});
            startNote(lastPad.instance, note);
            sounded(lastPad);
        }
        // Takes an event of the surface.
        function input({kind, region, x, y, key}) {
            if (kind === 'keydown') { pressKey(key); return; }
            if (kind === 'keyup') { releaseKey(key); return; }
            if (kind === 'wheel') {
                if (region < 1 || region > instrumentCount) return;
                chordMode = !chordMode;
                const pad = held?.instrumentPad;
                if (pad) {
                    release();
                    playInstrument(pad);
                }
                return;
            }
            if (kind === 'secondary') {
                const pad = region === 0 ? lastPad : pads[region - 1];
                if (!pad?.candidates || pad.candidates.length < 2) return;
                others.start(pad);
                return;
            }
            if (kind === 'up') { release(); return; }
            if (region !== 0) {
                if (kind === 'down' && pads[region - 1]) {
                    release();
                    if (lastPad !== pads[region - 1]) releaseKeys(lastPad);
                    lastPad = pads[region - 1];
                    if (phrase?.running()) phrase.move(lastPad);
                    else if (region <= instrumentCount) playInstrument(lastPad);
                    else noteOn(lastPad, [lastPad.note]);
                    select(lastPad);
                }
                return;
            }
            if (!lastPad) return;
            const {instance} = lastPad;
            const noteIndex = Math.min(Math.floor(x * xy.notes.length), xy.notes.length - 1);
            const note = xy.notes[noteIndex];
            const value = Math.round((1 - y) * 127);
            const changed = kind === 'down' || held?.notes[0] !== tuned(lastPad, note);
            const keepsTime = changed && kind !== 'down' && held?.repeat && held.instance === instance;
            if (changed && !keepsTime) release();
            if (kind === 'down' || cc !== value) {
                sendY(lastPad, value);
                cc = value;
            }
            if (keepsTime) {
                held.notes = [tuned(lastPad, note)];
                repetition.change({steps:[held.notes]});
            } else if (changed) noteOn(lastPad, [note]);
        }
        function step() {
            phrase?.step();
            if (held?.repeat && repetition.step() > 0) sounded(held.pad);
            others.step();
        }
        function end() {
            release();
            phrase?.stop();
            [...heldKeys.keys()].forEach(releaseKey);
            others.end();
        }
        return {input, step, end, lastPad:() => lastPad};
    }

    return {play};
})();
