// `arpeggiator-pane`: after a project holding a song is saved and loaded, the built-in
// `try-arpeggiator` plays the loaded track's own instrument, and each choice picked in its
// docked pane changes the notes reaching that instrument, on their grid; the song loop
// plays the song through, the arpeggio loop one cycle. The run is Rust
// (`src/gui/arpeggiator/arpeggiator_regression.rs`); it calls these function cells by title.
// The snippet's track, plugin and settings are not expected values.

// %% song
// A song several cycles long on the only track, in pitches below every arpeggio pitch.
// Its tempo map holds the MML's default tempo, which the arpeggio then plays at.
() => {
    const songTrack = 0;
    const mml = 'o1 l4 cdefgabcdefgabcd';
    const midi = include('builtin/lib/midi.js');
    midi.addFile(songTrack, midi.writeMml(mml));
    const end = Math.ceil(include('builtin/lib/song.js').end());
    globalThis.arpSong = {mml, end, tempo:120};
    return {end};
}

// %% save and load project
({path}) => {
    repl.project.saveArchive(path);
    repl.project.load(path);
}

// %% plugins
// The trace starts here, since it starts only while audio is stopped.
() => {
    repl.test.loopTrace(true);
    return uapmd.sequencer.getTrackInfos().map(track =>
        track.nodes.filter(node => node.isPlugin).map(node => node.instanceId));
}

// %% existing instrument
({before}) => {
    const state = globalThis.arpeggiator;
    e2e.assert(state, 'The snippet started no arpeggiator');
    const plugins = uapmd.sequencer.getTrackInfos().map(track =>
        track.nodes.filter(node => node.isPlugin).map(node => node.instanceId));
    e2e.assert(e2e.same(plugins, before), `Tracks or plugins changed: ${JSON.stringify([before, plugins])}`);
    const instance = include('builtin/lib/plugins.js').instrumentOn(state.track);
    e2e.assert(before[state.track]?.includes(instance), `Not the loaded instrument: ${instance}`);
    const song = globalThis.arpSong;
    e2e.assert(song, 'The song cell did not run');
    const songEnd = Math.ceil(include('builtin/lib/song.js').end([state.clipId()]));
    e2e.assert(songEnd === song.end, `The loaded song ends at ${songEnd}, not ${song.end}`);
    const phrase = e2e.phrase(song.mml);
    const songPitches = new Set(phrase.pitches);
    const lib = include('builtin/lib/arpeggiator.js');
    const sampleRate = uapmd.sequencer.getSampleRate();
    const cycleSamples = settings =>
        Math.round(lib.notes(settings).loopTicks / 480 * 60 / song.tempo * sampleRate);
    const since = mark => e2e.trace().events.slice(mark).filter(e => e.instance === instance);
    const arpEvents = mark => since(mark).filter(e => !songPitches.has(e.note));
    // Onsets since `mark` on the notes of `settings` at the song's tempo over the transport's
    // loop range, after at most 3 of the earlier ones. A range longer than one cycle holds
    // the cycle repeated up to its last whole tick.
    function heard(mark, settings) {
        const cycle = lib.notes(settings);
        const frames = ticks => ticks / 480 * 60 / song.tempo * sampleRate;
        const loop = uapmd.timeline.getState().loopEndSamples;
        const {notes} = loop === cycleSamples(settings) ? cycle
            : lib.repeat(cycle, Math.floor(loop / sampleRate * song.tempo / 60 * 480));
        const n = notes.length;
        const at = k => Math.floor(k / n) * loop + frames(notes[k % n].tick);
        const ons = e2e.ons(arpEvents(mark), instance);
        if (ons.length < 10) return null;
        for (let dropped = 0; dropped <= 3; dropped++) {
            const found = e2e.patternFit(ons.slice(dropped), n, k => notes[k % n].pitch, at, 2);
            if (found) return {...found, dropped, onsets:ons.length - dropped};
        }
        throw new Error(`Onsets off the notes or grid of ${JSON.stringify(settings)}: ${JSON.stringify(ons)}`);
    }
    // The song's onsets since `mark`, on the song's own frames with its loop at the song's
    // end, once they span more than one cycle of `settings` (or the whole song).
    function songHeard(mark, settings) {
        const ons = e2e.ons(since(mark).filter(e => songPitches.has(e.note)), instance);
        const span = ons.length ? ons[ons.length - 1][0] - ons[0][0] : 0;
        if (ons.length < 6 || span <= Math.min(cycleSamples(settings), songEnd)) return null;
        const n = phrase.pitches.length;
        for (let dropped = 0; dropped <= 3; dropped++) {
            const found = e2e.patternFit(ons.slice(dropped), n, phrase.pitch, k => phrase.at(k, songEnd), 2);
            if (found) return {...found, dropped, onsets:ons.length - dropped, span};
        }
        throw new Error(`Song onsets off the song's frames: ${JSON.stringify(ons)}`);
    }
    globalThis.arpPane = {instance, heard, songHeard, cycleSamples, songEnd, arpEvents,
        songPitches, previous:state.settings(),
        signature:settings => JSON.stringify([lib.notes(settings), settings.bpm])};
    return {track:state.track, instance, songEnd};
}

// %% mark
() => e2e.trace().events.length

// %% check
// `widget` null checks the first notes; otherwise the pick of `index` in `widget`.
({widget, index, mark}) => {
    const t = arpPane;
    const state = globalThis.arpeggiator;
    e2e.assert(state, 'The arpeggiator stopped');
    const polled = repl.ui.poll(state.id);
    const settings = state.settings();
    if (widget !== null) {
        e2e.assert(polled.open && polled.values[widget] === index, `Polled ${JSON.stringify(polled)}`);
        const changed = Object.keys(settings).filter(key => settings[key] !== t.previous[key]);
        if (!changed.length) return {pending:'the settings did not change'};
        e2e.assert(e2e.same(changed, [widget]), `${widget} changed ${JSON.stringify(changed)}`);
        if (widget !== 'loop')
            e2e.assert(t.signature(settings) !== t.signature(t.previous), `${widget} kept the same notes`);
    }
    const loop = uapmd.timeline.getState().loopEndSamples;
    const expected = settings.loop === 'song' ? t.songEnd : t.cycleSamples(settings);
    e2e.assert(loop === expected, `Loop ${settings.loop} ends at ${loop}, not ${expected}`);
    const found = t.heard(mark, settings);
    if (!found) return {pending:'too few onsets'};
    const song = settings.loop === 'song' ? t.songHeard(mark, settings) : undefined;
    if (song === null) return {pending:'too few song onsets'};
    const held = repl.test.notes().filter(pitch => !t.songPitches.has(pitch));
    e2e.assert(held.length <= 1, `Notes left held ${JSON.stringify(held)}`);
    const active = e2e.maxActive(t.arpEvents(mark), t.instance);
    e2e.assert(active <= 1, `${active} notes held at once`);
    const clip = e2e.clips(state.track).find(clip => clip.clipId === state.clipId());
    e2e.assert(clip, 'The arpeggio clip is not on its track');
    const velocities = clip.midi.events.filter(({words:[word]}) => (word >>> 20 & 15) === 9)
        .map(({words:[word]}) => word & 127);
    e2e.assert(velocities.length && velocities.every(v => v === settings.velocity),
        `Clip velocities ${JSON.stringify(velocities)}, not ${settings.velocity}`);
    t.previous = settings;
    t.clipId = state.clipId();
    t.track = state.track;
    return {widget, index, loop:settings.loop, loopEnd:loop, ...found, ...(song ? {song} : {})};
}

// %% start input test
({chord}) => {
    const track = arpeggiator.track;
    const lib = include('builtin/lib/arpeggiator.js');
    const state = lib.open(track, {key:0, base:'major', type:'up', octaves:1, offset:0,
        bpm:120, noteValue:240, velocity:100, progression:chord, loop:'arpeggio'});
    const clip = () => e2e.clips(track).find(clip => clip.clipId === state.clipId());
    arpPane.inputTest = {state, clip, chord, scaleEvents:clip().midi.events};
    arpPane.clipId = state.clipId();
}

// %% check input
({stage, value}) => {
    const test = arpPane.inputTest;
    const {state, clip, chord, scaleEvents} = test;
    const polled = repl.ui.poll(state.id);
    e2e.assert(polled.open && polled.values.progression === value, `Unexpected progression: ${JSON.stringify(polled)}`);
    e2e.assert(uapmd.timeline.getState().isPlaying, 'Playback stopped during text entry');
    const {base, progression} = state.settings();
    const events = clip().midi.events;
    if (stage === 'draft' || stage === 'scale') {
        e2e.assert(base === 'major' && progression === value, 'The scale settings changed unexpectedly');
        e2e.assert(e2e.same(events, scaleEvents), 'The scale clip changed during text entry');
    } else if (stage === 'mml') {
        const pitches = events.filter(({words:[word]}) => (word >>> 20 & 15) === 9)
            .map(({words:[word]}) => word >>> 8 & 127);
        e2e.assert(base === 'progression' && progression === value, 'The submitted MML did not become active');
        e2e.assert(e2e.same(pitches, [48, 55, 60, 67]), `Unexpected MML pitches: ${pitches}`);
        test.mml = progression;
        test.mmlEvents = events;
    } else if (stage === 'invalid') {
        e2e.assert(progression === test.mml && e2e.same(events, test.mmlEvents),
            'An invalid draft changed the playing progression');
    } else {
        e2e.assert(progression === chord && !e2e.same(events, test.mmlEvents),
            'A valid chord progression did not replace the MML');
    }
}

// %% closed
() => {
    const t = arpPane;
    e2e.assert(!globalThis.arpeggiator, 'Closing the pane left the arpeggiator running');
    const timeline = uapmd.timeline.getState();
    e2e.assert(!timeline.isPlaying && !timeline.loopEnabled, `Transport or loop left: ${JSON.stringify(timeline)}`);
    e2e.assert(!e2e.clips(t.track).some(clip => clip.clipId === t.clipId), 'The arpeggio clip was left');
    e2e.assert(e2e.waitFor(() => repl.test.notes().length === 0, 1000), 'Notes left held');
    return 'closed';
}
