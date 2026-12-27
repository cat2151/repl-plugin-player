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

// %% watch the kits
// From now on keeps how each buffer's track was set up, by the buffer: the states loaded, the
// controllers sent and the `streaming` of its instrument; and whether each hold read the samples.
{
    const watched = globalThis.__e2eKits = {made:{}, taken:[], holds:[], streaming:id => streaming(id)};
    const proto = Object.getPrototypeOf(uapmd.instance(-1));
    const streaming = id => {
        const hex = repl.test.pluginState(id);
        const bytes = Array.from({length:hex.length / 2}, (_, i) => parseInt(hex.slice(i * 2, i * 2 + 2), 16));
        if (String.fromCharCode(...bytes.slice(0, 4)) !== 'CEGP') return null;
        const xml = repl.zlib.decompress(bytes.slice(8)).map(c => String.fromCharCode(c)).join('');
        return xml.match(/streaming="(\d+)"/)[1];
    };
    const start = repl.render.start;
    repl.render.start = options => start({...options, setup(track) {
        const made = {states:[], controls:[], endSample:options.endSample};
        const load = proto.loadState, controlChange = repl.midi.controlChange;
        proto.loadState = function(file) { made.states.push(repl.file.read(file)); return load.call(this, file); };
        repl.midi.controlChange = (id, ...sent) => { made.controls.push(sent); return controlChange(id, ...sent); };
        try { options.setup(track); }
        finally { proto.loadState = load; repl.midi.controlChange = controlChange; }
        const id = include('builtin/lib/plugins.js').instrumentOn(track);
        made.streaming = id < 0 ? null : streaming(id);
        watched.made[options.output] = made;
    }});
    const hold = repl.heldInstance.hold;
    repl.heldInstance.hold = options => {
        const read = hold(options);
        watched.holds.push(read);
        return read;
    };
}

// %% take the kit
// Keeps the setup of the buffer `output` with its notes, for `reference`. `onTracks`:
// the `streaming` of the tracks' sforzandos, as the first one to read a sample decides for all.
({output}) => {
    const {made, taken, holds, streaming} = globalThis.__e2eKits;
    taken.push({...made[output], midi:repl.buffers.get('drum.mid')});
    return {streaming:made[output].streaming, reads:holds.filter(read => read).length,
        onTracks:uapmd.sequencer.getTrackInfos().flatMap(track => track.nodes.map(node => node.instanceId))
            .filter(id => id >= 0).map(streaming).filter(value => value !== null)};
}

// %% loop again
{
    repl.buffers.stopPreview();
    uapmd.sequencer.startPlayback();
}

// %% release the kit held
// The next making reads it again.
{
    repl.heldInstance.release();
    globalThis.__e2eKits.holds.length = 0;
}

// %% instances off the tracks
{
    const onTracks = uapmd.sequencer.getTrackInfos().flatMap(track => track.nodes.map(node => node.instanceId));
    repl.test.instances().filter(id => !onTracks.includes(id)).length;
}

// %% leave no instance
// So that the next one reads its samples itself, sharing none that another read in part.
{
    repl.heldInstance.release();
    for (const track of uapmd.sequencer.getTrackInfos())
        for (const {instanceId} of track.nodes) if (instanceId >= 0) uapmd.instance(instanceId).dispose();
}

// %% instances
repl.test.instances().length

// %% reference
// Renders what was taken as `index` with its first state's samples read whole.
({index}) => {
    const {states, controls, endSample, midi} = globalThis.__e2eKits.taken[index];
    repl.buffers.put('e2e-whole.mid', midi);
    const file = repl.buffers.put('e2e-whole.state', states[0]);
    globalThis.__e2eReference = repl.render.start({midi:'e2e-whole.mid', output:'e2e-whole.wav', endSample,
        waitAudible:true, setup(track) {
            const {instanceId} = include('builtin/lib/patch.js').use({format:'CLAP', plugin:'sforzando', track});
            const loaded = uapmd.instance(instanceId).loadState(repl.wholeSamples(file));
            if (!loaded.success) throw new Error(loaded.error);
            for (const [number, value] of controls) repl.midi.controlChange(instanceId, number, value);
        }});
}

// %% reference made
repl.render.poll(globalThis.__e2eReference)

// %% drop the reference
for (const name of ['e2e-whole.mid', 'e2e-whole.state', 'e2e-whole.wav']) repl.buffers.remove(name);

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

// %% playhead
// Where the transport plays: the pattern's measure (0 is its first) and the seconds into it, or
// null for the measure while it plays elsewhere or not at all.
{
    const clip = include('builtin/lib/pattern-clip.js');
    const pattern = clip.on(repl.stepSequencer.state('drum-pattern').trackId);
    const {isPlaying, playheadSamples:at} = uapmd.timeline.getState();
    const ranges = Array.from({length:pattern.end / 1920}, (_, i) => clip.range(pattern, pattern.measure + i));
    const measure = ranges.findIndex(({startSamples, endSamples}) => isPlaying && at >= startSamples && at < endSamples);
    ({measure:measure < 0 ? null : measure,
        seconds:measure < 0 ? 0 : (at - ranges[measure].startSamples) / uapmd.sequencer.getSampleRate()});
}

// %% pattern
// What the Step Sequencer opened by the `drum pattern` button shows: the (step, pitch) of each
// note's head in order, the measure as `page` (0 is the pattern's first), the kit on its track,
// and the loop beside the end of the result's clip.
{
    const shown = repl.stepSequencer.state('drum-pattern');
    const heads = shown.rows.flatMap((pitch, row) => (shown.cells[row] ?? [])
        .map((cell, step) => cell.kind === 'head' ? [step, pitch] : null).filter(head => head !== null));
    heads.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    const track = uapmd.sequencer.getTrackInfos().findIndex(t => t.trackId === shown.trackId);
    const placed = include('builtin/lib/pattern-clip.js').on(shown.trackId);
    const kit = __replSignalPatches.get(include('builtin/lib/plugins.js').instrumentOn(track));
    const {isPlaying, loopEnabled, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
    const result = uapmd.timeline.getClips(e2e.trackId(0))[0];
    ({heads, clipId:shown.clipId, measure:shown.measure, page:placed ? shown.measure - placed.measure : null, error:shown.error ?? 'none', track,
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
// off the sixteenths, rests at the end, velocities, and tempos at and after the start. All in a
// history step taken back at the end: a clip removed leaves its tempos on the timeline.
{
    const {sequencer, mutations} = uapmd;
    const begun = sequencer.beginCompound('round trip');
    if (!begun.success) throw new Error(begun.error);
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
    let phrases;
    try {
        phrases = ['o3 l16 c r f+ r d r f+ r c c f+ r d r f+ f+', "o3 l16 'cf+' r 'd>b<g' 'c<c' r4",
            'o3 l8 c1;o4 l16 r d8 d8 r2', 'o3 l16 c r7 d17 r96. e5 f...', 'o3 l16 c r r r', 'l16 r r o5 c r8. r2',
            'o3 l16 v12 c v15 d v12 e v3 f r', 't140 o3 l16 c d e f', 'o3 l4 c d t90 e f t200 g'].map(mml => {
            const once = written(mml);
            return {mml, written:once, end:phrase(mml).end, writtenEnd:phrase(once).end, again:written(once)};
        });
    } finally {
        const {jobId} = sequencer.cancelCompound();
        const deadline = Date.now() + 10000;
        let state;
        while (['pending', 'running'].includes(state = mutations.getJob(jobId).state)) {
            if (Date.now() >= deadline) throw new Error('The round trip was not taken back in 10 s');
            __replCall('control.processEvents', {});
        }
        mutations.clearJob(jobId);
        if (state !== 'completed') throw new Error('The round trip was not taken back: ' + state);
    }
    phrases;
}

// %% add a song
// `amen-break-arrange`: a test-owned song of five measures from the timeline's start, on the
// first track the snippet does not use, at a tempo that no result has.
{
    const track = 2;
    include('builtin/lib/tracks.js').ensure(track);
    include('builtin/lib/plugins.js').ensureInstrument(track, {format:'CLAP', plugin:'Surge XT'});
    const midi = include('builtin/lib/midi.js');
    midi.addFile(track, midi.writeMml('t97 l1 cdefg'));
}

// %% arranged
// The clips on the first track, those `to timeline` put as [start, end] with their file and
// whether their track is muted, the end of the song's own clip, the drum pattern's start, the
// loop and the changes of tempo in it.
{
    const clips = id => uapmd.timeline.getClips(id);
    const spans = list => list.map(c => [c.positionSamples, c.positionSamples + c.durationSamples])
        .sort((a, b) => a[0] - b[0]);
    const infos = uapmd.sequencer.getTrackInfos();
    const beat = infos.find(t => clips(t.trackId).some(c => c.filepath?.includes('placed-beat-')));
    const {isPlaying, playheadSamples, loopStartSamples, loopEndSamples} = uapmd.timeline.getState();
    const rate = uapmd.sequencer.getSampleRate();
    ({results:clips(infos[0].trackId).length, track:beat ? infos.indexOf(beat) : null,
        files:beat ? [...new Set(clips(beat.trackId).map(c => c.filepath))] : [],
        spans:beat ? spans(clips(beat.trackId)) : [],
        muted:beat ? __replCall('timeline.trackMix', {trackId:beat.trackId}).muted : null,
        song:spans(clips(infos[2].trackId)), pattern:spans(clips(infos[1].trackId)),
        playing:isPlaying, playhead:playheadSamples, loop:[loopStartSamples, loopEndSamples],
        tempos:__replCall('timeline.tempoMap', {}).tempos
            .filter(t => t.seconds > 0 && t.seconds * rate < loopEndSamples),
        grid:repl.stepSequencer.state('drum-pattern').error ?? 'none'});
}

// %% mute the song
__replCall('timeline.trackMix', {trackId:e2e.trackId(2), muted:true}).muted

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
