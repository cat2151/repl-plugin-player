// builtin/lib/arpeggiator.js plays its notes as a looping clip on track 0 and keeps the
// onsets on the grid while every setting changes during playback. This script owns its
// settings; it reads no snippet.

// %% fixture
globalThis.arpPlay = (() => {
    const lib = include('builtin/lib/arpeggiator.js');
    const track = 0;
    const sr = uapmd.sequencer.getSampleRate();
    const instance = e2e.instrument();
    const samplesOf = (ticks, bpm) => ticks / 480 * 60 / bpm * sr;
    const tolerance = 2;
    // Waits `ms` in short steps, so the frame monitor sees no stall.
    const listen = ms => {
        for (const end = Date.now() + ms; Date.now() < end;) e2e.wait(20);
    };
    const maxActive = events => e2e.maxActive(events, instance);

    // The slot of `ons[0]` in the pattern of `settings` such that every onset has the
    // pattern's pitch and lies on its grid (median-corrected, ±tolerance), or undefined.
    function fit(ons, settings) {
        const {notes, loopTicks} = lib.notes(settings);
        const n = notes.length;
        const loop = Math.round(samplesOf(loopTicks, settings.bpm));
        const at = k => Math.floor(k / n) * loop + samplesOf(notes[k % n].tick, settings.bpm);
        return e2e.patternFit(ons, n, k => notes[k % n].pitch, at, tolerance);
    }

    const state = {settings:{key:0, base:'majorPentatonic', type:'up', octaves:1, offset:0,
        noteValue:120, velocity:100, bpm:120, progression:'I-IIIm', loop:'arpeggio'}, measured:[]};

    // Applies `changes` while playing and checks the onsets that follow. `sameGrid` asks the
    // first new onset to come one grid step after the last old one.
    function change(changes, what, sameGrid) {
        const previous = state.settings;
        const settings = state.settings = {...previous, ...changes};
        const oldStep = samplesOf(previous.noteValue, previous.bpm);
        const newStep = samplesOf(settings.noteValue, settings.bpm);
        const before = e2e.trace().events.length;
        state.player.update(settings);
        listen(Math.max(1500, 10 * newStep / sr * 1000));
        e2e.assert(uapmd.timeline.getState().isPlaying, `${what}: transport stopped`);
        const held = repl.test.notes();
        e2e.assert(held.length <= 1, `${what}: notes left held ${JSON.stringify(held)}`);
        const events = e2e.trace().events;
        const old = e2e.ons(events.slice(0, before), instance);
        const after = e2e.ons(events.slice(before), instance);
        e2e.assert(after.length >= 6, `${what}: too few onsets ${JSON.stringify(after)}`);
        // One old onset may arrive between the trace read and the update.
        let dropped = 0, found;
        for (; dropped <= 1 && !(found = fit(after.slice(dropped), settings)); dropped++);
        e2e.assert(found, `${what}: onsets off the new pattern or grid ${JSON.stringify(after)}`);
        const last = dropped ? after[dropped - 1] : old[old.length - 1];
        const gap = after[dropped][0] - last[0];
        if (sameGrid)
            e2e.assert(Math.abs(gap - newStep) <= tolerance, `${what}: transition ${gap}, grid ${newStep}`);
        else
            e2e.assert(gap > 0 && gap <= oldStep + newStep + tolerance,
                `${what}: transition ${gap} outside 0..${oldStep + newStep}`);
        const active = maxActive(events);
        e2e.assert(active <= 1, `${what}: ${active} notes held at once`);
        const clips = e2e.clips(track);
        e2e.assert(clips.length === 1 && clips[0].clipId === state.player.clipId(),
            `${what}: clips ${JSON.stringify(clips.map(c => c.clipId))}`);
        const loop = Math.round(samplesOf(lib.notes(settings).loopTicks, settings.bpm));
        e2e.assert(uapmd.timeline.getState().loopEndSamples === loop, `${what}: loop range`);
        state.measured.push({what, onsets:after.length - dropped, worst:found.worst, gap, dropped});
        return found;
    }

    return {lib, track, instance, listen, samplesOf, maxActive, fit, change, state, tolerance};
})();

// %% start the loop
{
    const t = arpPlay;
    repl.test.loopTrace(true);
    t.state.player = t.lib.play(t.track, t.state.settings);
    t.listen(1500);
    const ons = e2e.ons(e2e.trace().events, t.instance);
    e2e.assert(ons.length >= 8, `Too few onsets: ${JSON.stringify(ons)}`);
    const found = t.fit(ons, t.state.settings);
    e2e.assert(found && found.slot === 0, `Initial onsets off the grid: ${JSON.stringify(ons)}`);
    e2e.assert(t.maxActive(e2e.trace().events) <= 1, 'Notes overlap');
    const peak = e2e.observe(200).peak;
    e2e.assert(peak > 0.001, `Arpeggio is silent: ${peak}`);
    const clips = e2e.clips(t.track);
    e2e.assert(clips.length === 1 && clips[0].positionSamples === 0, 'Clip is not one clip at 0');
    ({onsets:ons.length, worst:found.worst});
}

// %% change key, base, type and octave offset in place
{
    const t = arpPlay;
    t.change({key:2}, 'key', true);
    t.change({base:'major'}, 'base', true);
    t.change({type:'down'}, 'type down', true);
    t.change({type:'updown'}, 'type updown', true);
    t.change({type:'updownTop'}, 'type updownTop', true);
    t.change({octaves:2}, 'octaves', true);
    t.change({offset:-1}, 'offset', true);
    // The loop shrinks from 30 to 5 steps; the playhead may lie past the new end.
    t.change({octaves:1, type:'up', base:'majorPentatonic'}, 'shorter loop', false);
    t.state.measured;
}

// %% velocity reaches the clip's Note Ons
{
    const t = arpPlay;
    for (const velocity of [127, 100]) {
        t.change({velocity}, `velocity ${velocity}`, true);
        const ons = e2e.clips(t.track)[0].midi.events.filter(({words:[word]}) => (word >>> 20 & 15) === 9);
        e2e.assert(ons.length && ons.every(({words:[word]}) => (word & 127) === velocity),
            `Clip velocity is not ${velocity}`);
    }
    'ok';
}

// %% note value and tempo build new grids
{
    const t = arpPlay;
    t.change({noteValue:80}, 'note value 24th', false);
    t.change({noteValue:160}, 'note value 12th', false);
    t.change({bpm:150}, 'bpm 150', false);
    t.change({bpm:97, noteValue:120}, 'bpm 97', false);
    e2e.assert(Math.abs(uapmd.timeline.getState().tempo - 97) < 0.001, 'Tempo state was not set');
    t.state.measured.slice(-4);
}

// %% a progression repeats a pitch across a chord boundary without a gap
{
    const t = arpPlay;
    const settings = {base:'progression', type:'updown', octaves:1, offset:0, key:0, noteValue:240, bpm:120};
    const before = e2e.trace().events.length;
    t.change(settings, 'progression', false);
    const {notes} = t.lib.notes(t.state.settings);
    const repeats = notes.slice(1).filter((note, i) => note.pitch === notes[i].pitch);
    e2e.assert(repeats.length, 'The progression has no repeated pitch');
    // In the clip the Note Off of the boundary tick precedes the Note On.
    for (const {tick, pitch} of repeats) {
        const at = e2e.clips(t.track)[0].midi.events.filter(e => e.tick === tick && (e.words[0] >>> 8 & 127) === pitch);
        e2e.assert(at.length === 2 && (at[0].words[0] >>> 20 & 15) === 8 && (at[1].words[0] >>> 20 & 15) === 9,
            `Boundary events out of order at ${tick}: ${JSON.stringify(at)}`);
    }
    t.listen(2200);
    const events = e2e.trace().events.slice(before).filter(e => e.instance === t.instance);
    const pitch = repeats[0].pitch;
    const joins = events.filter((e, i) => e.on && e.note === pitch && i > 0 &&
        !events[i - 1].on && events[i - 1].note === pitch && events[i - 1].frame === e.frame);
    e2e.assert(joins.length >= 1, `No Note Off -> Note On of ${pitch} in one frame`);
    e2e.assert(t.maxActive(e2e.trace().events) <= 1, 'Repeated pitch overlapped');
    ({pitch, joins:joins.length});
}

// %% stop and clean up
{
    const t = arpPlay;
    e2e.assert(repl.test.notes().length <= 1, 'Notes held before stop');
    t.state.player.stop();
    e2e.stopped();
    e2e.assert(e2e.clips(t.track).length === 0, 'Clip left on the track');
    t.state.measured;
}
