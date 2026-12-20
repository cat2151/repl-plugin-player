// `amen-break`: the built-in `try-amen-break` picked the user's way returns at once and renders
// its buffers while frames are drawn, the Breakbeat pane showing each one as it is made; the
// result goes on the timeline and loops. With the transport and the engine stopped again (as
// the app is at Ready), a click on the pane's `result.wav` row previews it to the master
// (Rust: `src/gui/breakbeat/breakbeat_regression.rs`, which runs these cells by title). The
// snippet's notes, kit and effects are not asserted: the drum pattern shown is compared with
// the `drum.mid` the snippet made (Rust: `breakbeat_regression/pattern.rs`). `placed` gives the audio clips on the
// first track and whether the transport plays from 0 on, as the result's loop does and an
// edited measure does not.

// %% record
// Records the master to `path`, leaving the engine as it is: while it is stopped nothing is
// written.
({path}) => {
    repl.test.recordWav(path);
}

// %% stop recording
repl.test.stopWav()

// %% placed
{
    const track = uapmd.sequencer.getTrackInfos()[0];
    const {isPlaying, loopStartSamples} = uapmd.timeline.getState();
    ({clips: track ? uapmd.timeline.getClips(track.trackId).filter(c => c.clipType !== 'midi').length : 0,
        playing: isPlaying && loopStartSamples === 0});
}

// %% measure heard
// Seconds from the head of the measure the Step Sequencer shows to the playhead in it, or null
// while the transport does not play there.
{
    const clip = include('builtin/lib/pattern-clip.js');
    const {trackId, measure} = repl.stepSequencer.state('drum-pattern');
    const {startSamples, endSamples} = clip.range(clip.on(trackId), measure);
    const {isPlaying, playheadSamples:at} = uapmd.timeline.getState();
    isPlaying && at >= startSamples && at < endSamples
        ? (at - startSamples) / uapmd.sequencer.getSampleRate() : null;
}

// %% pattern
// What the Step Sequencer opened by the `drum pattern` button shows: the (step, pitch) of each
// note's head in order, the kit on its track, and the loop beside the end of the result's clip.
{
    const shown = repl.stepSequencer.state('drum-pattern');
    const heads = shown.rows.flatMap((pitch, row) => (shown.cells[row] ?? [])
        .map((cell, step) => cell.kind === 'head' ? [step, pitch] : null).filter(head => head !== null));
    heads.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    const track = uapmd.sequencer.getTrackInfos().findIndex(t => t.trackId === shown.trackId);
    const kit = __replSignalPatches.get(include('builtin/lib/plugins.js').instrumentOn(track));
    const {isPlaying, loopEnabled, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
    const result = uapmd.timeline.getClips(e2e.trackId(0))[0];
    ({heads, clipId:shown.clipId, measure:shown.measure, error:shown.error ?? 'none', track,
        kit:kit ? kit.selection.label : '',
        loop:{playing:isPlaying, enabled:loopEnabled && loopStartSamples === 0, end:loopEndSamples,
            resultEnd:result.positionSamples + result.durationSamples,
            seconds:loopEndSamples / uapmd.sequencer.getSampleRate()}});
}

// %% grid
// The Step Sequencer's rows and error now, and the timeline's tempo points.
{
    const {rows, error} = repl.stepSequencer.state('drum-pattern');
    ({rows:rows.length, error:error ?? 'none', tempos:__replCall('timeline.tempoMap', {}).tempos});
}

// %% kit rows
// The Step Sequencer's rows with their labels, and the pitches the pattern holds.
{
    const {rows, labels, trackId} = repl.stepSequencer.state('drum-pattern');
    const clip = include('builtin/lib/pattern-clip.js').on(trackId);
    const notes = include('builtin/lib/notes-mml.js').read(uapmd.timeline.getClipUmpEvents(clip.clipId));
    ({rows:rows.map((pitch, row) => [pitch, labels[row]]), held:notes.map(note => note.key)});
}

// %% history step open
// A render holds one open.
uapmd.sequencer.getHistoryState().compoundOpen

// %% empty cells
// The cells of the Step Sequencer's grid without a note, by step, pitch and the row's label.
{
    const {rows, labels, cells} = repl.stepSequencer.state('drum-pattern');
    rows.flatMap((pitch, row) => cells[row].map((cell, step) => cell.kind === 'empty'
        ? {step, pitch, label:labels[row]} : null))
        .filter(cell => cell !== null);
}

// %% round trip
// Test-owned phrases from MML into a clip and back: steps, a chord, voices that overlap, notes
// off the sixteenths, rests at the end, velocities, and tempos at and after the start.
{
    const notes = include('builtin/lib/notes-mml.js');
    const {phrase} = include('builtin/lib/breakbeat.js');
    const trackId = e2e.trackId(0);
    const written = mml => {
        const {tempos, end} = phrase(mml);
        const path = repl.buffers.put('round-trip.mid', mmlabc_to_smf.mml_to_smf_bytes(mml));
        const added = uapmd.timeline.addMidiClip(trackId, 0, path);
        if (!added.success) throw new Error(added.error);
        const read = notes.read(uapmd.timeline.getClipUmpEvents(added.clipId));
        if (!uapmd.timeline.removeClip(added.clipId)) throw new Error('Could not remove the clip');
        return notes.write({notes:read, tempos, end, base:16});
    };
    ['o3 l16 c r f+ r d r f+ r c c f+ r d r f+ f+', "o3 l16 'cf+' r 'd>b<g' 'c<c' r4",
        'o3 l8 c1;o4 l16 r d8 d8 r2', 'o3 l16 c r7 d17 r96. e5 f...', 'o3 l16 c r r r', 'l16 r r o5 c r8. r2',
        'o3 l16 v12 c v15 d v12 e v3 f r', 't140 o3 l16 c d e f', 'o3 l4 c d t90 e f t200 g'].map(mml => {
        const once = written(mml);
        return {mml, written:once, end:phrase(mml).end, writtenEnd:phrase(once).end, again:written(once)};
    });
}

// %% mute the result
__replCall('timeline.trackMix', {trackId:e2e.trackId(0), muted:true}).muted

// %% unmute the result
__replCall('timeline.trackMix', {trackId:e2e.trackId(0), muted:false}).muted

// %% audition the first note
{
    const {rows, cells} = repl.stepSequencer.state('drum-pattern');
    const row = cells.findIndex(steps => steps.some(cell => cell.kind === 'head'));
    repl.stepSequencer.do('drum-pattern', {listen:rows[row]}).error ?? 'none';
}

// %% clear the loop
repl.timeline.clearLoop()

// %% stop playback
uapmd.sequencer.stopPlayback()

// %% stop engine
uapmd.audio.setEngineEnabled(false)

// %% state
{
    const trackId = e2e.trackId(0);
    ({playing: uapmd.timeline.getState().isPlaying,
        engine: uapmd.audio.isEngineEnabled(),
        buffers: repl.buffers.list().map(b => b.name),
        clips: uapmd.timeline.getClips(trackId).length,
        result: repl.buffers.path('result.wav')});
}

// %% watch renders
// `amen-break-overlap`: every `repl.render.start` of the snippet, and the starts it refused,
// kept for `sample`.
{
    if (!globalThis.__e2eRenders) {
        globalThis.__e2eRenders = {ids: [], refused: []};
        const start = repl.render.start;
        repl.render.start = options => {
            try {
                const id = start(options);
                __e2eRenders.ids.push(id);
                return id;
            } catch (error) {
                __e2eRenders.refused.push(String(error));
                throw error;
            }
        };
    }
}

// %% sample
{
    const {ids, refused} = globalThis.__e2eRenders;
    const last = ids.length ? repl.render.poll(ids[ids.length - 1]) : null;
    ({playing: uapmd.timeline.getState().isPlaying, engine: uapmd.audio.isEngineEnabled(),
        renders: ids.length, render: last ? last.state : 'none', renderError: last ? last.error : null,
        refused: refused.length, tracks: uapmd.sequencer.getTrackInfos().length,
        making: repl.buffers.making()});
}

// %% startup keys
// The keys of `[scripts]` bound as the app's startup does (`Ctrl+P` runs play-loop.js).
{
    const scripts = repl.keys.config().scripts;
    for (const key of Object.keys(scripts)) repl.keys.bind(key, () => include(scripts[key]));
    Object.keys(scripts).filter(key => scripts[key] === 'builtin/play-loop.js');
}
