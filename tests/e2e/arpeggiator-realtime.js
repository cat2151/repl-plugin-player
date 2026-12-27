// builtin/lib/arpeggiator.js with the 'realtime' player: the notes sound on the audio clock
// without a clip, and no change of a setting leaves a gap in the master output. The default
// patch of the instrument the E2E init creates holds its level, and every pitch is C5 or
// higher, as `e2e.gaps` needs. This script owns its settings; it reads no snippet.

// %% fixture
globalThis.arpLive = (() => {
    const lib = include('builtin/lib/arpeggiator.js');
    const track = 0;
    const sr = uapmd.sequencer.getSampleRate();
    const tolerance = 3;
    // Blocks between what a script reads of the transport and what the audio thread does next.
    const slack = 4096;
    const perTick = bpm => 60 / bpm / 480 * sr;
    const stepMs = ({noteValue, bpm}) => noteValue * perTick(bpm) / sr * 1000;
    const playhead = () => uapmd.timeline.getState().playheadSamples;
    const listen = ms => {
        for (const end = Date.now() + ms; Date.now() < end;) e2e.wait(20);
    };
    const initial = {key:0, base:'majorPentatonic', type:'up', octaves:1, offset:1,
        noteValue:240, velocity:100, bpm:120, progression:'IV-I'};
    const state = {instance:e2e.instrument(), settings:initial, measured:[]};

    const events = (from = 0) => e2e.trace().events.slice(from)
        .filter(e => e.instance === state.instance && !state.others?.includes(e.note));
    // `origin` {frame, tick} is an onset, from which the ticks of the others are counted.
    const tickOf = frame => Math.round(state.origin.tick + (frame - state.origin.frame) / perTick(state.origin.bpm));
    const frameOf = tick => state.origin.frame + (tick - state.origin.tick) * perTick(state.origin.bpm);

    // Whether `ons` are all the onsets of `settings` from the first of them on, each on its frame.
    function fits(ons, settings) {
        const {notes, loopTicks} = lib.notes(settings);
        const n = notes.length;
        const first = tickOf(ons[0][0]);
        const slot = notes.findIndex(note => note.tick === first % loopTicks);
        if (slot < 0) return false;
        const cycle = Math.floor(first / loopTicks);
        return ons.every(([frame, pitch], i) => {
            const note = notes[(slot + i) % n];
            const tick = (cycle + Math.floor((slot + i) / n)) * loopTicks + note.tick;
            return pitch === note.pitch && Math.abs(frame - frameOf(tick)) <= tolerance;
        });
    }

    // One note sounds at a time, and it ends on the frame where the next begins.
    function joined(list, what) {
        list.forEach((e, i) => {
            const next = list[i + 1];
            if (next) e2e.assert(e.on !== next.on && (e.on ? e.note === next.note : e.frame === next.frame),
                `${what}: not one joined voice: ${JSON.stringify(list.slice(Math.max(0, i - 2), i + 4))}`);
        });
    }

    function start(settings, player = 'realtime') {
        uapmd.sequencer.jumpPlayback(0);
        state.settings = settings;
        state.player = lib.play(track, settings, player);
    }

    // The onsets so far, once there are some, starting at tick 0 of the notes.
    function begin(settings) {
        repl.test.loopTrace(true);
        start(settings);
        listen(1000);
        const ons = e2e.ons(events());
        e2e.assert(ons.length >= 3, `Too few onsets: ${JSON.stringify(ons)}`);
        state.origin = {frame:ons[0][0], tick:0, bpm:settings.bpm};
        e2e.assert(fits(ons, settings), `Not the notes from their beginning: ${JSON.stringify(ons)}`);
        return ons;
    }

    // Applies `changes` at `part` of a step while the master is recorded. The new notes begin at
    // their first line after it, at the place the progression or the scale has then.
    function change(changes, part) {
        const previous = state.settings;
        const settings = state.settings = {...previous, ...changes};
        e2e.assert(lib.notes(settings).notes.every(({pitch}) => pitch >= 72), `${JSON.stringify(changes)}: too low`);
        const what = JSON.stringify(changes);
        const mark = e2e.trace().events.length;
        let before, after;
        const recorded = e2e.gaps('arpeggiator-realtime', () => {
            listen(stepMs(previous));
            const step = previous.noteValue * perTick(previous.bpm);
            for (const end = Date.now() + 3000; !(Math.abs((playhead() % step) / step - part) < 0.1);) {
                e2e.assert(Date.now() < end, 'The playhead never came to the place of the change');
                repl.processEvents();
            }
            before = playhead();
            state.player.update(settings);
            after = playhead();
            listen(Math.max(800, 3 * stepMs(settings)));
        });
        e2e.assert(recorded.gaps.length === 0, `${what}: gaps ${JSON.stringify(recorded)}`);
        const list = events(mark);
        joined(list, what);
        const ons = e2e.ons(list);
        const velocities = list.filter(e => e.on).map(e => e.velocity);
        // `at` is the first onset of the new notes. A line that has the same pitch in both may
        // count as either, so the one that comes in time is taken.
        let at;
        if (settings.bpm === previous.bpm) {
            const splits = ons.map((_, i) => i).filter(i => (i === 0 || fits(ons.slice(0, i), previous))
                && fits(ons.slice(i), settings)
                && velocities.every((v, k) => v === (k < i ? previous : settings).velocity));
            e2e.assert(splits.length, `${what}: onsets off the notes: ${JSON.stringify([ons, velocities])}`);
            // The playhead counts from the first onset until the tempo first changes.
            const step = settings.noteValue * perTick(settings.bpm);
            at = splits.find(i => state.zero === undefined || (ons[i][0] - state.zero >= before - slack
                && ons[i][0] - state.zero <= after + step + slack));
            e2e.assert(at !== undefined, `${what}: changed at ${before}..${after}, heard at `
                + splits.map(i => ons[i][0] - state.zero));
        } else {
            at = ons.findIndex((_, i) => !fits(ons.slice(0, i + 1), previous));
            e2e.assert(at > 0, `${what}: the tempo did not change: ${JSON.stringify(ons)}`);
            state.origin = {frame:ons[at][0], tick:tickOf(ons[at - 1][0]) + previous.noteValue, bpm:settings.bpm};
            state.zero = undefined;
            e2e.assert(fits(ons.slice(at), settings), `${what}: onsets off the notes: ${JSON.stringify(ons)}`);
        }
        e2e.assert(ons.length - at >= 3, `${what}: too few onsets: ${JSON.stringify(ons)}`);
        e2e.assert(repl.test.notes().length <= 1, `${what}: notes left held`);
        state.measured.push([what, Math.round(recorded.lowest / recorded.median * 100) / 100]);
    }

    // A song of quarter notes below the arpeggio's pitches on its track; `tempos` are
    // [beat, bpm] from beat 0 on. `at(beat)` is its frame in the song, `end` where it ends.
    function addSong(names, tempos) {
        const midi = include('builtin/lib/midi.js');
        const mml = 'o1 l4 ' + [...names].map((name, beat) => {
            const tempo = tempos.find(([from]) => from === beat);
            return (tempo ? `t${tempo[1]} ` : '') + name;
        }).join(' ');
        const {clipId} = midi.addFile(track, midi.writeMml(mml));
        const at = beat => tempos.reduce((frames, [from, bpm], i) => {
            const to = Math.min(beat, tempos[i + 1]?.[0] ?? beat);
            return frames + Math.max(0, to - from) * 480 * perTick(bpm);
        }, 0);
        state.others = e2e.phrase(mml).pitches;
        return {clipId, at, pitches:state.others, end:Math.ceil(include('builtin/lib/song.js').end())};
    }
    function removeSong({clipId}) {
        state.others = undefined;
        uapmd.timeline.removeClip(clipId);
        for (const clip of uapmd.timeline.getClips(uapmd.timeline.getMasterTrackId()))
            uapmd.timeline.removeClip(clip.clipId);
    }
    const clipIds = () => [uapmd.timeline.getMasterTrackId(), e2e.trackId(track)]
        .map(id => uapmd.timeline.getClips(id).map(clip => clip.clipId));

    // The onsets since `mark` are all those of `settings` on the song's beat, whose notes sound
    // in time too, with the song's loop: off a note of the song on the same beat by no more than
    // 2 samples. Returns how many times the loop came round, and the largest difference.
    function onBeat(song, settings, mark = 0) {
        const all = e2e.trace().events.filter(e => e.instance === state.instance);
        const heard = e2e.ons(all.filter(e => song.pitches.includes(e.note)));
        const n = song.pitches.length;
        const frame = k => Math.floor(k / n) * song.end + song.at(k % n);
        const fit = e2e.patternFit(heard, n, k => song.pitches[k % n], frame, 2);
        e2e.assert(heard.length >= 3 && fit, `The song's notes are off its beat: ${JSON.stringify(heard)}`);
        // The median, as each note is on its frame only to the timestamps' resolution.
        const zero = heard.map(([at], i) => at - frame(fit.slot + i)).sort((a, b) => a - b)[heard.length >> 1];
        const {notes, loopTicks} = lib.notes(settings);
        const list = events(mark);
        joined(list, 'beside a song');
        const ons = e2e.ons(list);
        const lines = [];
        for (let tick = 0; song.at(tick / 480) < song.end - 1; tick += settings.noteValue)
            lines.push([song.at(tick / 480), notes.find(note => note.tick === tick % loopTicks).pitch]);
        const line = i => Math.floor(i / lines.length) * song.end + lines[i % lines.length][0];
        let first = 0;
        while (line(first) < ons[0][0] - zero - 2) first++;
        ons.forEach(([frame, pitch], i) => e2e.assert(
            Math.abs(frame - zero - line(first + i)) <= tolerance && pitch === lines[(first + i) % lines.length][1],
            `Onset ${i} at ${frame - zero} (${pitch}) is not ${line(first + i)} (${lines[(first + i) % lines.length]})`));
        e2e.assert(ons.length >= 3, `Too few onsets: ${JSON.stringify(ons)}`);
        // Each note value used here has a line on every quarter note.
        const off = heard.filter(([at]) => at >= ons[0][0] - tolerance && at <= ons[ons.length - 1][0] + tolerance)
            .map(([at]) => Math.min(...ons.map(([frame]) => Math.abs(frame - at))));
        e2e.assert(off.length && Math.max(...off) <= 2, `Off the song's notes by ${off}`);
        return {passes:Math.floor((first + ons.length - 1) / lines.length), off:Math.max(...off)};
    }

    // Audio off, as a new trace needs, with the transport at the beginning.
    function rest() {
        uapmd.audio.setEngineEnabled(false);
        e2e.assert(e2e.waitFor(() => !repl.test.observe().dispatcherPlaying, 2000), 'The audio did not stop');
        uapmd.sequencer.jumpPlayback(0);
    }

    // Starts `settings` while a song plays, and stops them after the loop came round 3 times.
    function withSong(names, tempos, settings) {
        if (state.player?.stopped?.() === false) state.player.stop();
        rest();
        repl.timeline.clearLoop();
        const song = addSong(names, tempos);
        const before = clipIds();
        repl.test.loopTrace(true);
        uapmd.audio.setEngineEnabled(true);
        uapmd.sequencer.startPlayback();
        listen(700);
        state.settings = settings;
        state.player = lib.play(track, settings, 'realtime');
        const {loopEnabled, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
        e2e.assert(loopEnabled && loopStartSamples === 0 && loopEndSamples === song.end,
            `Loop ${loopStartSamples}..${loopEndSamples}, the song ends at ${song.end}`);
        listen(3.3 * song.end / sr * 1000);
        const found = onBeat(song, settings);
        e2e.assert(found.passes >= 3, `The loop came round ${found.passes} times`);
        // The song's tempo holds, whatever the pane's is.
        const next = {...settings, key:5, noteValue:80, bpm:settings.bpm + 30};
        state.player.update(next);
        listen(stepMs(settings) * 2);
        const mark = e2e.trace().events.length;
        listen(1500);
        onBeat(song, next, mark + events(mark).findIndex(e => e.on));
        state.player.stop();
        const after = uapmd.timeline.getState();
        e2e.assert(!after.isPlaying && !after.loopEnabled, `Transport or loop left: ${JSON.stringify(after)}`);
        e2e.assert(e2e.same(clipIds(), before), `Clips changed: ${JSON.stringify([before, clipIds()])}`);
        e2e.assert(e2e.waitFor(() => repl.test.notes().length === 0, 1000), 'A note hangs');
        removeSong(song);
        return found;
    }

    // Opens the pane on `settings` for `run(controller, closed)`. Nobody touches it, as repl.ui
    // needs the GUI; `pane.open = false` is the user closing it.
    function withPane(settings, run) {
        const real = {show:repl.ui.show, poll:repl.ui.poll, close:repl.ui.close};
        const pane = {open:true, closed:0};
        repl.ui.show = ({widgets}) => { pane.values = Object.fromEntries(widgets.map(({id, value}) => [id, value])); };
        repl.ui.poll = () => ({open:pane.open, values:pane.values});
        repl.ui.close = () => { pane.closed++; };
        const controller = lib.open(track, {...settings, loop:'arpeggio'}, 'realtime');
        listen(500);
        e2e.assert(globalThis.arpeggiator === controller, 'The pane did not stay open');
        run(pane);
        e2e.assert(e2e.waitFor(() => !globalThis.arpeggiator && pane.closed === 1, 1000), 'The pane stayed open');
        Object.assign(repl.ui, real);
    }
    return {lib, track, sr, initial, state, listen, playhead, stepMs, perTick, events, fits, joined, start, begin, change,
        addSong, removeSong, clipIds, onBeat, rest, withSong, withPane};
})();

// %% the notes begin with the transport, without a clip or a loop range
{
    const t = arpLive;
    const ons = t.begin(t.initial);
    t.state.zero = ons[0][0];
    const {isPlaying, loopEnabled, tempo} = uapmd.timeline.getState();
    e2e.assert(isPlaying && !loopEnabled && tempo === t.initial.bpm, 'Wrong transport state');
    e2e.assert(e2e.clips(t.track).length === 0, 'A clip was made');
    ons.length;
}

// %% changes of the notes leave no gap
{
    const t = arpLive;
    for (const [i, changes] of [{key:1}, {key:7}, {key:0}, {base:'major'}, {base:'minorPentatonic'},
        {base:'majorPentatonic'}, {type:'down'}, {type:'updown'}, {type:'updownTop'}, {type:'up'},
        {octaves:2}, {offset:2}, {octaves:3}, {octaves:1}, {offset:1}].entries())
        t.change(changes, 0.1 + 0.2 * (i % 5));
    t.state.measured;
}

// %% changes of the note value and the progression leave no gap
{
    const t = arpLive;
    t.state.measured = [];
    for (const [i, changes] of [{base:'progression'}, {noteValue:480}, {noteValue:120}, {noteValue:320},
        {noteValue:160}, {noteValue:80}, {progression:'I-IV'}, {noteValue:240}, {progression:'IV-I'},
        {base:'majorPentatonic'}].entries())
        t.change(changes, 0.1 + 0.2 * (i % 5));
    t.state.measured;
}

// %% changes of the velocity and the tempo leave no gap
{
    const t = arpLive;
    t.state.measured = [];
    for (const [i, changes] of [{velocity:127}, {velocity:100}, {bpm:150}, {bpm:95}, {bpm:180}, {bpm:120}].entries())
        t.change(changes, 0.1 + 0.2 * (i % 5));
    e2e.assert(uapmd.timeline.getState().tempo === 120, 'The tempo state was not set');
    t.state.measured;
}

// %% twenty changes 50 ms apart
{
    const t = arpLive;
    const values = {key:[3, 5, 0], noteValue:[120, 80, 480, 240], type:['down', 'updown', 'up'],
        base:['major', 'progression', 'majorPentatonic'], octaves:[2, 1]};
    const ids = Object.keys(values);
    const mark = e2e.trace().events.length;
    const recorded = e2e.gaps('arpeggiator-realtime-fast', () => {
        t.listen(300);
        for (let i = 0; i < 20; i++) {
            const id = ids[i % ids.length];
            t.state.settings = {...t.state.settings, [id]:values[id][Math.floor(i / ids.length) % values[id].length]};
            t.state.player.update(t.state.settings);
            e2e.wait(50);
        }
        t.state.last = e2e.trace().events.length;
        t.listen(2000);
    });
    e2e.assert(recorded.gaps.length === 0, `Gaps: ${JSON.stringify(recorded)}`);
    t.joined(t.events(mark), 'fast changes');
    const ons = e2e.ons(t.events(t.state.last)).slice(1);
    e2e.assert(ons.length >= 3 && t.fits(ons, t.state.settings), `Not the last settings: ${JSON.stringify(ons)}`);
    e2e.assert(repl.test.notes().length <= 1, 'Notes left held');
    ({settings:t.state.settings, onsets:ons.length});
}

// %% block JavaScript for two seconds
{
    const t = arpLive;
    t.state.player.update(t.state.settings = {...t.initial, noteValue:80});
    t.listen(500);
    const mark = e2e.trace().events.length;
    for (const until = Date.now() + 2000; Date.now() < until;) {}
    const ons = e2e.ons(t.events(mark));
    e2e.assert(ons.length >= 22 && t.fits(ons, t.state.settings), `The notes stalled with JS: ${JSON.stringify(ons)}`);
    ons.length;
}

// %% beside a plugin with latency the notes keep the beat and their beginning
// Before the instrument is replaced: UAPMD leaves out the latency of an effect put after Dexed.
{
    const t = arpLive;
    const effect = include('builtin/lib/plugins.js').catalogEntry('CLAP', 'Surge XT Effects');
    const id = uapmd.instancing.create(effect.format, effect.pluginId, e2e.trackId(t.track));
    e2e.assert(id >= 0, 'No effect');
    include('builtin/lib/effect.js').joinBeforeOutput(t.track, id);
    t.listen(300);
    e2e.assert(__remidy_instance_get_latency_in_samples(id) > 0, 'The effect has no latency');
    const found = t.withSong('cdefg', [[0, 137]], t.initial);
    t.rest();
    const clip = uapmd.timeline.createEmptyMidiClip(e2e.trackId(t.track), 0, 480, 120);
    uapmd.timeline.addUmpEvent(clip, 0, [0x20900000 | 40 << 8 | 90]);
    uapmd.timeline.addUmpEvent(clip, 60, [0x20800000 | 40 << 8]);
    t.state.others = [40];
    const ons = t.begin(t.initial);
    const first = e2e.ons(e2e.trace().events.filter(e => e.note === 40), t.state.instance);
    // A preroll comes before the start only with latency.
    e2e.assert(first.length === 1 && first[0][0] > 4096 && Math.abs(first[0][0] - ons[0][0]) <= 2,
        `The clip begins at ${JSON.stringify(first)}, the notes at ${ons[0]}`);
    t.state.player.stop();
    uapmd.timeline.removeClip(clip);
    t.state.others = undefined;
    uapmd.instance(id).dispose();
    e2e.assert(e2e.waitFor(() => !uapmd.sequencer.getTrackInfos()[t.track].nodes
        .some(n => n.instanceId === id), 2000), 'The effect stayed');
    // Playing on, for the instrument to be replaced under the notes.
    t.rest();
    t.begin({...t.initial, noteValue:80});
    found;
}

// %% another instrument plays on from the next note
{
    const t = arpLive;
    const before = t.state.instance;
    const {instanceId} = include('builtin/lib/patch.js').use({format:'CLAP', plugin:'Dexed', track:t.track});
    e2e.assert(instanceId !== before, 'The instrument is the same one');
    t.state.instance = instanceId;
    // The removal of the old instrument lets the events through to the new one.
    t.listen(1500);
    const ons = e2e.ons(t.events());
    const {notes, loopTicks} = t.lib.notes(t.state.settings);
    const at = k => (Math.floor(k / notes.length) * loopTicks + notes[k % notes.length].tick) * t.perTick(120);
    e2e.assert(ons.length >= 10 && e2e.patternFit(ons, notes.length, k => notes[k % notes.length].pitch, at, 3),
        `The new instrument gets other notes: ${JSON.stringify(ons)}`);
    e2e.assert(e2e.observe(300).peak > 0.001, 'The new instrument is silent');
    e2e.assert(repl.test.notes().length <= 1, 'Notes left held');
    ons.length;
}

// %% stop
{
    const t = arpLive;
    t.state.player.stop();
    e2e.assert(e2e.waitFor(() => repl.test.notes().length === 0, 1000), 'A note hangs');
    e2e.assert(!uapmd.timeline.getState().isPlaying && e2e.clips(t.track).length === 0, 'Not stopped');
}

// %% notes of a clip on the same track sound too, in time
{
    const t = arpLive;
    uapmd.audio.setEngineEnabled(false);
    uapmd.sequencer.jumpPlayback(0);
    const clip = uapmd.timeline.createEmptyMidiClip(e2e.trackId(t.track), 0, 480, 120);
    const low = 40;
    const ticks = [0, 100, 333, 480, 700, 1000, 1200];
    for (const tick of ticks) {
        uapmd.timeline.addUmpEvent(clip, tick, [0x20900000 | low << 8 | 90]);
        uapmd.timeline.addUmpEvent(clip, tick + 60, [0x20800000 | low << 8]);
    }
    t.state.others = [low];
    const ons = t.begin({...t.initial, noteValue:80});
    t.listen(1000);
    const all = e2e.trace().events.filter(e => e.instance === t.state.instance);
    e2e.assert(all.every((e, i) => !i || all[i - 1].frame <= e.frame), `Out of order: ${JSON.stringify(all)}`);
    const heard = all.filter(e => e.note === low);
    e2e.assert(heard.length === 2 * ticks.length && ticks.every((tick, i) => [0, 60].every((length, off) => {
        const {frame, on} = heard[2 * i + off];
        return on === !off && Math.abs(frame - ons[0][0] - (tick + length) * t.perTick(120)) <= 3;
    })), `The clip's notes changed: ${JSON.stringify(heard)}`);
    t.joined(t.events(), 'beside a clip');
    t.state.player.stop();
    uapmd.timeline.removeClip(clip);
    t.state.others = undefined;
}

// %% other performances end the notes and keep the transport
{
    const t = arpLive;
    const heardAfter = () => {
        t.listen(100);
        const mark = e2e.trace().events.length;
        t.listen(900);
        return [...new Set(e2e.ons(t.events(mark)).map(([, pitch]) => pitch))];
    };
    const loop = include('builtin/lib/loop.js');
    // The loop comes last, since its clips stay.
    const others = {
        clear:() => repl.sequence.clear(),
        sequence:() => repl.sequence.set({track:t.track, steps:[[40]], bpm:120, beats:0.5, gate:0.5, velocity:20000}),
        loop:() => loop.playLoopParts({test:loop.prepareLoopPart(t.track, 'o3 l8 eeee')}, 120)
    };
    const result = {};
    for (const [name, begin] of Object.entries(others)) {
        t.start(t.initial);
        t.listen(600);
        e2e.assert(!t.state.player.stopped(), `${name}: stopped too early`);
        begin();
        e2e.assert(t.state.player.stopped(), `${name}: the arpeggio was not told`);
        t.state.player.stop();
        const pitches = result[name] = heardAfter();
        e2e.assert(uapmd.timeline.getState().isPlaying, `${name}: the transport stopped`);
        e2e.assert(pitches.length === (name === 'clear' ? 0 : 1) && pitches.every(pitch => pitch < 72),
            `${name}: heard ${pitches}`);
    }
    uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
    result;
}

// %% the pane closes when another performance starts
{
    const t = arpLive;
    t.withPane(t.initial, () =>
        repl.sequence.set({track:t.track, steps:[[40]], bpm:120, beats:0.5, gate:0.5, velocity:20000}));
    e2e.assert(uapmd.timeline.getState().isPlaying, 'Closing the pane stopped the other performance');
    repl.sequence.clear();
    uapmd.sequencer.stopPlayback();
    e2e.assert(e2e.waitFor(() => repl.test.notes().length === 0, 1000), 'A note hangs');
}

// %% the notes join a song on the same track and stay on its beat as it loops
{
    // The loop part of the cells above is a song too.
    for (const id of arpLive.clipIds().flat()) uapmd.timeline.removeClip(id);
    arpLive.withSong('cdefg', [[0, 137]], arpLive.initial);
}

// %% the notes follow the tempo changes of a song
arpLive.withSong('cdefga', [[0, 120], [2, 90], [4, 150]], {...arpLive.initial, noteValue:160, base:'progression'});

// %% a song that comes while the notes play takes them along
{
    const t = arpLive;
    t.rest();
    repl.test.loopTrace(true);
    t.start(t.initial);
    t.listen(500);
    const song = t.addSong('cdefgab', [[0, 137]]);
    t.listen(300);
    const mark = e2e.trace().events.length;
    t.listen(1500);
    // Without a loop, the beat goes on past the song's end.
    t.onBeat({...song, end:song.at(64)}, t.initial, mark + t.events(mark).findIndex(e => e.on));
    e2e.assert(!uapmd.timeline.getState().loopEnabled, 'A loop was set');
    t.state.player.stop();
    t.removeSong(song);
}

// %% closing the pane takes its loop away, but no other
{
    const t = arpLive;
    const song = t.addSong('cdefg', [[0, 137]]);
    const before = t.clipIds();
    const loop = () => {
        const {loopEnabled, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
        return loopEnabled ? [loopStartSamples, loopEndSamples] : null;
    };
    for (const own of [null, [1000, 90000]]) {
        t.withPane(t.initial, pane => {
            e2e.assert(e2e.same(loop(), [0, song.end]), `Not the song's loop: ${loop()}`);
            if (own) repl.timeline.setLoop(...own);
            pane.open = false;
        });
        e2e.assert(e2e.same(loop(), own), `The loop is ${loop()}, not ${own}`);
        e2e.assert(!uapmd.timeline.getState().isPlaying, 'The transport plays on');
        e2e.assert(e2e.waitFor(() => repl.test.notes().length === 0, 1000), 'A note hangs');
        e2e.assert(e2e.same(t.clipIds(), before), 'Clips changed');
    }
    repl.timeline.clearLoop();
    // Another performance does not inherit the loop.
    t.withPane(t.initial, () => repl.sequence.clear());
    e2e.assert(loop() === null, `The loop was left: ${loop()}`);
    uapmd.sequencer.stopPlayback();
    t.removeSong(song);
}
