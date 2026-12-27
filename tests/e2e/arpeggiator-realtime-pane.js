// `arpeggiator-realtime-pane`: the user's way through the built-in `try-arpeggiator-realtime`.
// Each choice picked in its pane changes the notes reaching its instrument, with no gap in
// the master output; with a song it plays on the song's beat; choosing it and
// `try-arpeggiator` in turn leaves one arpeggio sounding at a time. The run is Rust
// (`src/gui/arpeggiator/arpeggiator_realtime_regression.rs`); it calls these function cells by
// title. The snippet's track, plugin and settings are not expected values: the run picks the
// range and types the progression the gaps are measured on, whose notes are C5 or higher.

// %% start
// The trace starts here, since it starts only while audio is stopped.
() => {
    uapmd.audio.setEngineEnabled(false);
    e2e.assert(e2e.waitFor(() => !repl.test.observe().dispatcherPlaying, 2000), 'The audio did not stop');
    repl.test.loopTrace(true);
    const lib = include('builtin/lib/arpeggiator.js');
    const sr = uapmd.sequencer.getSampleRate();
    const t = globalThis.arpRealtime = {lib, sr, songPitches:new Set()};
    t.clipIds = () => [uapmd.timeline.getMasterTrackId(), e2e.trackId(t.track)]
        .map(id => uapmd.timeline.getClips(id).map(clip => clip.clipId));
    t.events = mark => e2e.trace().events.slice(mark).filter(e => e.instance === t.instance);
    t.arpEvents = mark => t.events(mark).filter(e => !t.songPitches.has(e.note));
    t.signature = settings => JSON.stringify([lib.notes(settings), settings.bpm, settings.velocity]);
    t.lowest = settings => Math.min(...lib.notes(settings).notes.map(({pitch}) => pitch));
    // The pitches whose last event is a Note On.
    t.held = () => {
        const last = new Map();
        for (const e of t.events(0)) last.set(e.note, e.on);
        return [...last].filter(([, on]) => on).map(([note]) => note);
    };
    // Onsets since `mark` on the notes of `settings` (one cycle at `bpm`, or with a song the cycle
    // repeated over the loop at the song's tempo), after at most 3 earlier ones, all at the
    // settings' velocity; null while there are too few.
    t.heard = (mark, settings) => {
        const song = t.song && repl.arpeggio.view?.songEnd !== undefined ? t.song : undefined;
        const cycle = lib.notes(settings);
        const perTick = 60 / (song ? song.tempo : settings.bpm) / 480 * sr;
        const loop = song ? song.end : cycle.loopTicks * perTick;
        const {notes} = song ? lib.repeat(cycle, Math.floor(song.end / perTick)) : cycle;
        const n = notes.length;
        const at = k => Math.floor(k / n) * loop + notes[k % n].tick * perTick;
        const list = t.arpEvents(mark);
        const ons = e2e.ons(list);
        if (ons.length < 10) return null;
        const velocities = list.filter(e => e.on).map(e => e.velocity);
        for (let dropped = 0; dropped <= 3; dropped++) {
            const found = e2e.patternFit(ons.slice(dropped), n, k => notes[k % n].pitch, at, 3);
            if (found && velocities.slice(dropped).every(v => v === settings.velocity))
                return {...found, dropped, onsets:ons.length - dropped};
        }
        throw new Error(`Onsets off the notes or grid of ${JSON.stringify(settings)}: ${JSON.stringify(ons)}`);
    };
    return 'tracing';
}

// %% opened
// The arpeggio plays without a clip or a loop; returns its progression as the pane shows it.
() => {
    const t = arpRealtime;
    const state = globalThis.arpeggiator;
    e2e.assert(state, 'The snippet started no arpeggiator');
    e2e.assert(repl.arpeggio.view?.track === state.track && state.clipId === undefined,
        'Not the realtime arpeggio');
    t.track = state.track;
    t.instance = include('builtin/lib/plugins.js').instrumentOn(state.track);
    t.before = t.clipIds();
    e2e.assert(t.before[1].length === 0, `Clips on the track: ${JSON.stringify(t.before)}`);
    const {isPlaying, loopEnabled} = uapmd.timeline.getState();
    e2e.assert(isPlaying && !loopEnabled, `Transport ${isPlaying}, loop ${loopEnabled}`);
    t.previous = state.settings();
    return {track:state.track, instance:t.instance, progression:t.previous.progression};
}

// %% mark
// The trace's length, from where `check` reads; the master is recorded from here.
() => {
    const t = arpRealtime;
    if (t.stopRecording) t.stopRecording();
    t.stopRecording = e2e.recordGaps('arpeggiator-realtime-pane');
    return e2e.trace().events.length;
}

// %% check
// `widget` null checks the notes of the settings as they are; otherwise the pick of `index` in
// `widget`, whose notes must be new and, when `measure`, leave no gap.
({widget, index, mark, measure}) => {
    const t = arpRealtime;
    const state = globalThis.arpeggiator;
    e2e.assert(state, 'The arpeggiator stopped');
    const polled = repl.ui.poll(state.id);
    const settings = state.settings();
    if (widget !== null) {
        e2e.assert(polled.open && polled.values[widget] === index, `Polled ${JSON.stringify(polled)}`);
        const changed = Object.keys(settings).filter(key => settings[key] !== t.previous[key]);
        if (!changed.length) return {pending:'the settings did not change'};
        e2e.assert(e2e.same(changed, [widget]), `${widget} changed ${JSON.stringify(changed)}`);
        e2e.assert(t.signature(settings) !== t.signature(t.previous), `${widget} kept the same notes`);
    }
    const found = t.heard(mark, settings);
    if (!found) return {pending:'too few onsets'};
    const active = e2e.maxActive(t.arpEvents(mark), t.instance);
    e2e.assert(active <= 1, `${active} notes held at once`);
    const stop = t.stopRecording;
    t.stopRecording = undefined;
    const recorded = stop?.();
    const measured = recorded && Math.min(t.lowest(t.previous), t.lowest(settings)) >= 72;
    e2e.assert(!measure || measured, `${widget}: not recorded, or the notes go below C5, where gaps are not measured`);
    if (measured) e2e.assert(recorded.gaps.length === 0, `${widget}: gaps ${JSON.stringify(recorded)}`);
    t.previous = settings;
    return {widget, index, ...found, lowest:measured ? Math.round(recorded.lowest / recorded.median * 100) / 100 : null};
}

// %% sounding
// The pitch of the arpeggio that sounds now, or null.
() => {
    const t = arpRealtime;
    const list = t.arpEvents(0);
    const last = list[list.length - 1];
    return last?.on ? last.note : null;
}

// %% closed
// Nothing of the arpeggio is left: no transport, loop, clip or held note.
() => {
    const t = arpRealtime;
    if (t.stopRecording) t.stopRecording();
    t.stopRecording = undefined;
    e2e.assert(!globalThis.arpeggiator && !repl.arpeggio.view, 'Closing the pane left the arpeggiator running');
    const timeline = uapmd.timeline.getState();
    e2e.assert(!timeline.isPlaying && !timeline.loopEnabled, `Transport or loop left: ${JSON.stringify(timeline)}`);
    e2e.assert(e2e.same(t.clipIds(), t.before), `Clips changed: ${JSON.stringify([t.before, t.clipIds()])}`);
    e2e.assert(e2e.waitFor(() => t.held().length === 0, 1000), `Notes left held: ${t.held()}`);
    return 'closed';
}

// %% add song
// A song several cycles long on the arpeggio's track, in pitches below every arpeggio pitch.
() => {
    const t = arpRealtime;
    const mml = 'o1 l4 cdefgabcdefgabcd';
    const midi = include('builtin/lib/midi.js');
    midi.addFile(t.track, midi.writeMml(mml));
    const end = Math.ceil(include('builtin/lib/song.js').end());
    const phrase = e2e.phrase(mml);
    t.song = {mml, end, tempo:120, phrase};
    t.songPitches = new Set(phrase.pitches);
    t.before = t.clipIds();
    return {end};
}

// %% song check
// The arpeggio plays on the song's beat with the song's loop, and the song plays too.
({mark}) => {
    const t = arpRealtime;
    const state = globalThis.arpeggiator;
    e2e.assert(state && repl.arpeggio.view, 'The realtime arpeggio is not playing');
    const {loopEnabled, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
    e2e.assert(loopEnabled && loopStartSamples === 0 && loopEndSamples === t.song.end,
        `Loop ${loopStartSamples}..${loopEndSamples}, the song ends at ${t.song.end}`);
    const settings = state.settings();
    t.previous = settings;
    const found = t.heard(mark, settings);
    if (!found) return {pending:'too few onsets'};
    const phrase = t.song.phrase;
    const ons = e2e.ons(t.events(mark).filter(e => t.songPitches.has(e.note)));
    if (ons.length < 6) return {pending:'too few song onsets'};
    for (let dropped = 0; dropped <= 3; dropped++) {
        const song = e2e.patternFit(ons.slice(dropped), phrase.pitches.length, phrase.pitch,
            k => phrase.at(k, t.song.end), 2);
        if (song) return {...found, song:{...song, dropped}};
    }
    throw new Error(`Song onsets off the song's frames: ${JSON.stringify(ons)}`);
}

// %% switched
// After choosing the snippet of `player`, only its arpeggio sounds, with its own clip or none.
({player, mark}) => {
    const t = arpRealtime;
    const state = globalThis.arpeggiator;
    e2e.assert(state, `The ${player} snippet started no arpeggiator`);
    const [master, track] = t.clipIds();
    e2e.assert(e2e.same(master, t.before[0]), 'The master clips changed');
    if (player === 'realtime') {
        e2e.assert(repl.arpeggio.view && state.clipId === undefined, 'Not the realtime arpeggio');
        e2e.assert(e2e.same(track, t.before[1]), `A clip was left: ${JSON.stringify([t.before, track])}`);
    } else {
        e2e.assert(!repl.arpeggio.view && state.clipId() !== undefined, 'Not the timeline arpeggio');
        e2e.assert(e2e.same(track, [...t.before[1], state.clipId()]),
            `Not the song's clips and the arpeggio's: ${JSON.stringify([t.before, track])}`);
    }
    const ons = e2e.ons(t.arpEvents(mark));
    if (ons.length < 6) return {pending:'too few onsets'};
    const active = e2e.maxActive(t.arpEvents(mark), t.instance);
    e2e.assert(active <= 1, `${active} notes held at once`);
    return {player, onsets:ons.length};
}
