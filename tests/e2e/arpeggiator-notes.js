// The note lists of builtin/lib/arpeggiator.js. This script owns its settings and progressions;
// it reads no snippet.

// %% fixture
globalThis.arpCase = (() => {
    const lib = include('builtin/lib/arpeggiator.js');
    const base = {key:0, base:'major', type:'up', octaves:1, offset:0, noteValue:120, velocity:100};
    const run = changes => lib.notes({...base, ...changes});
    const pitches = changes => run(changes).notes.map(note => note.pitch);
    const expect = (actual, expected, what) =>
        e2e.assert(e2e.same(actual, expected), `${what}: ${JSON.stringify(actual)} != ${JSON.stringify(expected)}`);
    // Asserts the onsets are `noteValue` apart from 0 and each note lasts to the next onset
    // (gate 100%), the last one to the loop end; returns the onsets.
    function grid({notes, loopTicks}, noteValue, what) {
        notes.forEach((note, index) => {
            e2e.assert(note.tick === index * noteValue,
                `${what}: note ${index} is not at ${index * noteValue}: ${JSON.stringify(note)}`);
            const end = index + 1 < notes.length ? notes[index + 1].tick : loopTicks;
            e2e.assert(note.length === end - note.tick && note.length > 0,
                `${what}: note ${index} does not last to the next onset: ${JSON.stringify(note)}`);
        });
        return notes.map(note => note.tick);
    }
    return {lib, run, pitches, expect, grid};
})();

// %% scale bases in C at octave offset 0
{
    const t = arpCase;
    t.expect(t.pitches({base:'major'}), [60, 62, 64, 65, 67, 69, 71], 'major');
    t.expect(t.pitches({base:'minor'}), [60, 62, 63, 65, 67, 68, 70], 'minor');
    t.expect(t.pitches({base:'majorPentatonic'}), [60, 62, 64, 67, 69], 'major pentatonic');
    t.expect(t.pitches({base:'minorPentatonic'}), [60, 63, 65, 67, 70], 'minor pentatonic');
    t.expect(t.lib.bases, ['major', 'minor', 'majorPentatonic', 'minorPentatonic', 'progression'], 'bases');
    t.expect(t.lib.types, ['up', 'down', 'updown', 'updownTop'], 'types');
    'ok';
}

// %% key and octave offset move the root
{
    const t = arpCase;
    for (let key = 0; key < 12; key++)
        for (let offset = -2; offset <= 2; offset++)
            t.expect(t.pitches({key, offset, base:'majorPentatonic'}).map(p => p - key - 12 * offset),
                [60, 62, 64, 67, 69], `key ${key} offset ${offset}`);
    t.expect(t.pitches({key:9, base:'minor', offset:-1}), [57, 59, 60, 62, 64, 65, 67], 'A minor one octave down');
    'ok';
}

// %% types, with neither end repeated
{
    const t = arpCase;
    const pentatonic = {base:'majorPentatonic'};
    t.expect(t.pitches({...pentatonic, type:'down'}), [69, 67, 64, 62, 60], 'down');
    t.expect(t.pitches({...pentatonic, type:'updown'}), [60, 62, 64, 67, 69, 67, 64, 62], 'updown');
    t.expect(t.pitches({...pentatonic, type:'updownTop'}), [60, 62, 64, 67, 69, 72, 69, 67, 64, 62], 'updownTop');
    'ok';
}

// %% octaves widen the range, 3 and 4 from an octave lower, and updownTop turns above the highest octave
{
    const t = arpCase;
    const pentatonic = [0, 2, 4, 7, 9];
    for (let octaves = 1; octaves <= 4; octaves++) {
        const low = octaves >= 3 ? 48 : 60;
        const up = Array.from({length:octaves}, (_, o) => pentatonic.map(s => low + 12 * o + s)).flat();
        t.expect(t.pitches({base:'majorPentatonic', octaves}), up, `up over ${octaves} octaves`);
        t.expect(t.pitches({base:'majorPentatonic', octaves, type:'down'}), up.slice().reverse(), `down over ${octaves}`);
        t.expect(t.pitches({base:'majorPentatonic', octaves, type:'updown'}),
            [...up, ...up.slice(1, -1).reverse()], `updown over ${octaves}`);
        const rising = [...up, low + 12 * octaves];
        t.expect(t.pitches({base:'majorPentatonic', octaves, type:'updownTop'}),
            [...rising, ...rising.slice(1, -1).reverse()], `updownTop over ${octaves}`);
    }
    'ok';
}

// %% a progression over 3 and 4 octaves also starts an octave lower
{
    const t = arpCase;
    const progression = 'Isus4-I';
    const chords = cmrt_chord.note_progression(progression).map(c => [...new Set(c)].sort((a, b) => a - b));
    for (let octaves = 1; octaves <= 4; octaves++) {
        const low = octaves >= 3 ? -12 : 0;
        const first = Array.from({length:octaves}, (_, o) => chords[0].map(p => p + low + 12 * o)).flat();
        const {notes} = t.run({base:'progression', progression, octaves, noteValue:120});
        t.expect(notes.slice(0, first.length).map(n => n.pitch), first, `progression over ${octaves} octaves`);
    }
    'ok';
}

// %% note values set the onsets and a scale loop is one cycle
{
    const t = arpCase;
    for (const noteValue of [480, 240, 120, 320, 160, 80]) {
        const result = t.run({type:'updown', noteValue});
        t.expect(t.grid(result, noteValue, `note value ${noteValue}`),
            Array.from({length:12}, (_, i) => i * noteValue), `onsets of note value ${noteValue}`);
        t.expect(result.loopTicks, 12 * noteValue, `loop of note value ${noteValue}`);
    }
    t.expect([...new Set(t.run({velocity:127}).notes.map(n => n.velocity))], [127], 'velocity 127');
    t.expect([...new Set(t.run({velocity:100}).notes.map(n => n.velocity))], [100], 'velocity 100');
    'ok';
}

// %% a progression arpeggiates each chord over its own length
{
    const t = arpCase;
    const progression = 'Isus4-I';
    const chords = cmrt_chord.note_progression(progression).map(c => [...new Set(c)].sort((a, b) => a - b));
    const result = t.run({base:'progression', progression, type:'updown', noteValue:240});
    const ticks = t.grid(result, 240, progression);
    const perChord = result.loopTicks / chords.length;
    e2e.assert(Number.isInteger(perChord) && perChord % 240 === 0, `Uneven chord length ${result.loopTicks}`);
    t.expect(ticks, Array.from({length:result.loopTicks / 240}, (_, i) => i * 240), 'progression onsets');
    const expected = chords.flatMap(tones => {
        const cycle = [...tones, ...tones.slice(1, -1).reverse()];
        return Array.from({length:perChord / 240}, (_, i) => cycle[i % cycle.length]);
    });
    t.expect(result.notes.map(n => n.pitch), expected, 'progression pitches restart at each chord');
    const moved = t.run({base:'progression', progression, key:2, offset:1, octaves:2, noteValue:240});
    e2e.assert(moved.loopTicks === result.loopTicks, 'Octaves changed the progression length');
    const firstChord = [...chords[0], ...chords[0].map(p => p + 12)].map(p => p + 2 + 12);
    t.expect(moved.notes.slice(0, firstChord.length).map(n => n.pitch), firstChord, 'progression key, offset and octaves');
    ({chords, loopTicks:result.loopTicks});
}

// %% a progression with the same pitch across a chord boundary
{
    const t = arpCase;
    // Search the test's own candidates for a gate-100% repeat at the boundary.
    const found = ['I-IIIm', 'I-VIm', 'IV-IIm', 'V-IIIm'].flatMap(progression => {
        const {notes} = t.run({base:'progression', progression, type:'updown'});
        return notes.slice(1).filter((note, i) => note.pitch === notes[i].pitch)
            .map(note => ({progression, tick:note.tick, pitch:note.pitch}));
    });
    e2e.assert(found.length, 'No candidate repeats a pitch across a chord boundary');
    const {progression, tick} = found[0];
    const {notes} = t.run({base:'progression', progression, type:'updown'});
    const index = notes.findIndex(note => note.tick === tick);
    e2e.assert(notes[index - 1].tick + notes[index - 1].length === tick,
        'The repeated pitch does not end exactly at the next onset');
    found[0];
}

// %% a cycle repeated over a whole multiple of its length
{
    const t = arpCase;
    for (const changes of [{type:'updown'}, {base:'progression', progression:'I-IIIm', noteValue:160}]) {
        const cycle = t.run(changes);
        const filled = t.lib.repeat(cycle, 3 * cycle.loopTicks);
        t.expect(filled.loopTicks, 3 * cycle.loopTicks, `${JSON.stringify(changes)} length`);
        const expected = [0, 1, 2].flatMap(k =>
            cycle.notes.map(note => ({...note, tick:note.tick + k * cycle.loopTicks})));
        t.expect(filled.notes, expected, `${JSON.stringify(changes)} three cycles`);
    }
    'ok';
}

// %% a fraction of a cycle cuts the last cycle at the end
{
    const t = arpCase;
    const cycle = t.run({type:'up', noteValue:120});
    // 2 cycles, 3 notes and half a note.
    const end = 2 * cycle.loopTicks + 3 * 120 + 60;
    const filled = t.lib.repeat(cycle, end);
    t.expect(filled.loopTicks, end, 'length');
    t.expect(filled.notes.length, 2 * cycle.notes.length + 4, 'note count');
    e2e.assert(filled.notes.every(note => note.tick < end && note.tick + note.length <= end),
        `A note past the end: ${JSON.stringify(filled.notes.slice(-2))}`);
    const last = filled.notes[filled.notes.length - 1];
    t.expect(last, {...cycle.notes[3], tick:end - 60, length:60}, 'the last note is cut to the end');
    t.expect(filled.notes.slice(0, -1).map(note => note.length),
        filled.notes.slice(0, -1).map(() => 120), 'the other notes keep their length');
    // Shorter than one cycle, and none at all.
    t.expect(t.lib.repeat(cycle, 200).notes, [cycle.notes[0], {...cycle.notes[1], length:80}], 'part of a cycle');
    t.expect(t.lib.repeat(cycle, 0).notes, [], 'no length');
    'ok';
}

// %% pitches outside MIDI are dropped and invalid settings throw
{
    const t = arpCase;
    const high = t.pitches({key:11, offset:2, octaves:4});
    e2e.assert(high.length && high.every(p => p <= 127) && high[0] === 83 && high.length < 28,
        `High range: ${high}`);
    for (const bad of [{key:12}, {base:'dorian'}, {type:'random'}, {octaves:0}, {noteValue:0},
        {velocity:0}, {velocity:128}, {base:'progression', progression:''}]) {
        let threw = false;
        try { t.run(bad); } catch (error) { threw = /arpeggiator:/.test(error.message); }
        e2e.assert(threw, `Did not reject ${JSON.stringify(bad)}`);
    }
    'ok';
}
