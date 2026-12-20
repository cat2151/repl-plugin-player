// Repeats a phrase played on the keys of the performance pads. Loading only defines functions.
(() => {
    const maxPitches = 8; // Those repl.sequence takes in one step.

    // The phrase is `bars` (1 or 2) bars of 16ths from its first key on. Each key joins the
    // repetition once it was heard, at the 16ths nearest to its press and release. The sequence
    // runs from the first key on, with rests until then, so that its clock alone times the keys.
    // Its steps are half a 16th: which half a key falls in tells the nearest 16th, and a rest
    // in the last half parts a note from the next one of its pitch.
    //
    // `repetition` is one of note-repeat.js, `tuned(pad, note)` the pitch of a note on a pad.
    // `sounded(pad)` runs at each onset of the repetition, and `carried(key)` when it takes over
    // the note of a key that is still held.
    function create({bpm, bars}, {repetition, tuned, sounded, carried}) {
        const length = 16 * bars, steps = 2 * length;
        let pad, notes, step;

        const nearest = () => Math.floor((Math.max(step, 0) + 1) / 2);
        const lastStep = ({end}) => 2 * end - 2;

        function pattern() {
            const pitches = Array.from({length:steps}, () => []);
            for (const note of notes) {
                if (note.joined === undefined) continue;
                const pitch = tuned(pad, note.note);
                for (let i = 2 * note.start; i <= lastStep(note); ++i) {
                    const at = pitches[i % steps];
                    if (at.length < maxPitches && !at.includes(pitch)) at.push(pitch);
                }
            }
            return pitches;
        }
        // Follows the sequence to its present step.
        function advance() {
            if (!pad) return;
            const began = repetition.step();
            // Another script cleared the sequence, which may be playing its own by now.
            if (began < 0) { pad = undefined; return; }
            for (let i = 0; i < began; ++i) {
                ++step;
                if (notes.some(({start, joined}) => joined < step && (step - 2 * start) % steps === 0)) sounded(pad);
            }
            let changed = false;
            for (const note of notes) {
                if (note.end === undefined && step >= lastStep({end:note.start + length})) {
                    note.end = note.start + length;
                    carried(note.key);
                }
                // Sooner, it would start again while it is heard.
                if (note.joined !== undefined || note.end === undefined || step < lastStep(note)) continue;
                note.joined = step;
                changed = true;
            }
            if (changed) repetition.change({steps:pattern()});
        }
        return {
            running:() => pad !== undefined,
            // A key begins a phrase on `on`, or is recorded while the first bars last.
            press(on, key, note) {
                advance();
                if (!pad) {
                    pad = on;
                    notes = [];
                    step = -1;
                    repetition.start(pad.instance, pattern(), {bpm, beats:0.125, gate:1});
                }
                if (step < steps) notes.push({key, note, start:nearest()});
            },
            release(key) {
                advance();
                if (!pad) return;
                const note = notes.find(note => note.key === key && note.end === undefined);
                if (note) note.end = Math.max(nearest(), note.start + 1);
            },
            // Plays on with the sound of another pad.
            move(to) {
                pad = to;
                repetition.change({instance:pad.instance, steps:pattern()});
            },
            step:advance,
            stop() {
                if (pad) repetition.stop();
                pad = undefined;
            }
        };
    }

    return {create};
})();
