// Parts for cutting a rendered phrase into slices and playing them again: the
// phrase's timing from MML, an SMF of chosen notes, an sfz of the slices and a
// render continued from a task. Loading only defines functions.
(() => {
    const division = 480;

    // {onsets: distinct Note On ticks in order, tempos: [{tick, microseconds}] (per quarter),
    // end: the tick its longest voice ends at, rests included}. Without a tempo the phrase is
    // at 120.
    function phrase(mml) {
        // Rests make no event: a program change put at the end of each voice marks its tick.
        const marked = mml.split(';').map(voice => voice + ' @0').join(';');
        const tokens = mmlabc_to_smf.pass1_parser.parse_mml(marked);
        const events = mmlabc_to_smf.pass3_events.ast_to_events(mmlabc_to_smf.pass2_ast.tokens_to_ast(tokens), true);
        const onsets = [...new Set(events.filter(e => e.type === 'note_on' && e.velocity > 0).map(e => e.time))]
            .sort((a, b) => a - b);
        const tempos = events.filter(e => e.type === 'tempo_set').map(e => ({tick:e.time, microseconds:e.tempo}));
        if (!tempos.some(t => t.tick === 0)) tempos.unshift({tick:0, microseconds:500000});
        tempos.sort((a, b) => a.tick - b.tick);
        const end = events.reduce((last, e) => Math.max(last, e.time), 0);
        if (onsets.length === 0 || !(end > 0)) throw new Error('The phrase has no notes');
        return {onsets, tempos, end};
    }

    function seconds(tick, tempos) {
        let total = 0;
        for (let i = 0; i < tempos.length && tempos[i].tick < tick; ++i) {
            const until = Math.min(tick, tempos[i + 1]?.tick ?? tick);
            total += (until - tempos[i].tick) / division * tempos[i].microseconds / 1e6;
        }
        return total;
    }

    function variableLength(value) {
        const bytes = [value & 0x7f];
        while ((value >>= 7) > 0) bytes.unshift((value & 0x7f) | 0x80);
        return bytes;
    }

    // A format-0 SMF: notes [{tick, length, key, velocity}] on channel 1, ending at `end`.
    function smf({tempos, notes, end}) {
        const events = [];
        for (const {tick, microseconds} of tempos)
            events.push({tick, order:0, bytes:[0xff, 0x51, 3, (microseconds >> 16) & 255, (microseconds >> 8) & 255, microseconds & 255]});
        for (const {tick, length, key, velocity} of notes) {
            events.push({tick:tick + length, order:1, bytes:[0x80, key, 0]});
            events.push({tick, order:2, bytes:[0x90, key, velocity]});
        }
        events.sort((a, b) => a.tick - b.tick || a.order - b.order);
        const track = [];
        let at = 0;
        for (const {tick, bytes} of events) {
            track.push(...variableLength(tick - at), ...bytes);
            at = tick;
        }
        track.push(...variableLength(Math.max(0, end - at)), 0xff, 0x2f, 0);
        const u32 = n => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
        return [...'MThd'].map(c => c.charCodeAt(0)).concat(u32(6), [0, 0, 0, 1, division >> 8, division & 255],
            [...'MTrk'].map(c => c.charCodeAt(0)), u32(track.length), track);
    }

    // One region per slice buffer, slice i on key `firstKey + i`, every key raised by `cents`.
    function sfz(slices, {firstKey, cents, opcodes = ''}) {
        const transpose = Math.trunc(cents / 100);
        const tune = Math.round(cents - transpose * 100);
        return slices.map((name, i) => `<region> sample=${name} key=${firstKey + i} pitch_keytrack=0 `
            + `transpose=${transpose} tune=${tune} ${opcodes}`.trimEnd()).join('\n') + '\n';
    }

    // UTF-8 bytes of `text`.
    const bytesOf = text => [...unescape(encodeURIComponent(text))].map(c => c.charCodeAt(0));

    // repl.render.start with `options`; then(result) runs from a task once the render has
    // completed, so the cell returns at once and frames keep being drawn meanwhile. A failed
    // or timed-out render, and an error in `then`, are reported as the task's error, after
    // failed(error) runs. A render cancelled for an edit runs cancelled() instead. The timeout
    // counts from the end of `setup`, which waits for the disk as long as the samples take.
    const task = 'breakbeat.render';
    function render(options, then, {timeoutSeconds = 60, failed, cancelled} = {}) {
        let deadline = Infinity;
        const id = repl.render.start({...options, setup(track) {
            options.setup(track);
            deadline = Date.now() + timeoutSeconds * 1000;
        }});
        repl.tasks.every(task, 10, () => {
            try {
                const job = repl.render.poll(id);
                if (job.state === 'running') {
                    if (Date.now() < deadline) return;
                    repl.tasks.cancel(task);
                    throw new Error(`The render of ${options.output} took over ${timeoutSeconds} s`);
                }
                repl.tasks.cancel(task);
                if (job.state === 'cancelled') {
                    cancelled?.();
                    return;
                }
                if (job.state !== 'completed') throw new Error(`The render of ${options.output} failed: ${job.error}`);
                then(job.result);
            } catch (error) {
                failed?.(error);
                throw error;
            }
        });
    }

    // Runs `then` from the task `task` once repl.buffers.making() is false. A render holds an
    // open history step that takes back what is changed meanwhile, so a change to the tracks
    // that is to stay waits for it.
    function whenMade(task, then) {
        repl.tasks.every(task, 10, () => {
            if (repl.buffers.making()) return;
            repl.tasks.cancel(task);
            then();
        });
    }

    // The file of each clip put here, by its clipId. These clips come and go outside the undo
    // history, so undo after an edit takes back the edit and not the result made from it. The
    // removal of any other clip can be undone.
    const placed = globalThis.breakbeatFiles ??= new Map();
    // A clip of a project loaded since may have the clipId of one put here.
    const isPlaced = ({clipId, filepath}) => placed.get(clipId) === filepath;
    function remove(clip) {
        const {clipId} = clip;
        if (isPlaced(clip)) __replCall('timeline.removePreviewClip', {clipId});
        else if (!uapmd.timeline.removeClip(clipId)) throw new Error('Could not remove clip ' + clipId);
        placed.delete(clipId);
    }
    function add(trackId, path, positionSamples) {
        const clips = () => uapmd.timeline.getClips(trackId);
        const before = clips().map(clip => clip.clipId);
        repl.timeline.addAudioClip(trackId, path, positionSamples, {history:false});
        const clip = clips().find(clip => !before.includes(clip.clipId));
        placed.set(clip.clipId, clip.filepath);
        return clip;
    }

    // The WAV file `path` as the track's only clip, at 0; returns the clip.
    function put(trackId, path) {
        uapmd.timeline.getClips(trackId).forEach(remove);
        return add(trackId, path, 0);
    }

    // What `arrange` put on the timeline: {trackId, clips}, or null. Known by the file, as an
    // audio clip has no name.
    const beatFile = 'placed-beat-';
    function arranged() {
        for (const {trackId} of uapmd.sequencer.getTrackInfos()) {
            const clips = uapmd.timeline.getClips(trackId).filter(clip => clip.filepath?.includes(beatFile));
            if (clips.length > 0) return {trackId, clips};
        }
        return null;
    }

    // Whether what `arrange` put sounds; nothing when there is none.
    function muteArranged(muted) {
        const beat = arranged();
        if (beat) __replCall('timeline.trackMix', {trackId:beat.trackId, muted});
    }

    // Puts the WAV buffer `wav` on a track of its own, again and again up to the end of the
    // song, in place of the one put before and of the clip `put` left on the track
    // `resultTrackId`, which would sound twice. Returns where the last one ends, in samples.
    // The clips play a copy: the buffer's file is written over when it is made again. The
    // track is a new last one, as a script may put an instrument on an empty track, which
    // takes the place of an audio clip's sound.
    function arrange(wav, resultTrackId) {
        const before = arranged();
        const path = repl.buffers.put(beatFile + Date.now() + '.wav', repl.buffers.get(wav));
        const trackId = before?.trackId
            ?? include('builtin/lib/tracks.js').ensure(uapmd.sequencer.getTrackInfos().length);
        uapmd.timeline.getClips(resultTrackId).filter(isPlaced).forEach(remove);
        before?.clips.forEach(remove);
        const song = include('builtin/lib/song.js').end();
        const {durationSamples} = add(trackId, path, 0);
        // The end of a MIDI clip of the same measures may be some samples later.
        const count = Math.max(1, Math.ceil(song / durationSamples - 0.01));
        for (let i = 1; i < count; ++i) add(trackId, path, i * durationSamples);
        muteArranged(false);
        return count * durationSamples;
    }

    // What latest() and aside() of every snippet run share.
    const asked = globalThis.breakbeatAsked ??= {waiting:false, aside:false};

    // Runs build(done, cutOff) for the latest ask, with repl.buffers.making() true until
    // done(): an ask while a build runs waits for its done(), and of the asks that waited only
    // the last one builds. cutOff(again) is done() for a build whose render was cancelled:
    // again() runs unless an ask waits, which builds anyway. The wait is one task for every snippet run, so an ask of the snippet picked
    // again waits for the build of the run before; it builds from that task, so a build
    // failing in a task does not end the next one with it. ask.withdraw() takes back an ask
    // that waits.
    function latest(build) {
        const next = 'breakbeat.latest';
        function run() {
            asked.waiting = false;
            let finished = false;
            const done = () => {
                if (finished) return;
                finished = true;
                repl.buffers.setMaking(false);
            };
            const cutOff = again => {
                done();
                if (!asked.waiting) again();
            };
            repl.buffers.setMaking(true);
            try { build(done, cutOff); }
            catch (error) { done(); throw error; }
        }
        function ask() {
            repl.tasks.cancel(next);
            if (asked.aside) repl.render.cancel();
            asked.waiting = repl.buffers.making();
            if (asked.waiting) whenMade(next, run);
            else run();
        }
        ask.withdraw = () => {
            repl.tasks.cancel(next);
            asked.waiting = false;
        };
        return ask;
    }

    // Renders `options` into a buffer that no build of latest() makes, repl.buffers.making()
    // being true for that one alone, and runs then(). Nothing while buffers are made already.
    // An ask of latest() or an edit cancels it: the buffer is not made and then() does not run.
    function aside(options, then) {
        if (repl.buffers.making()) return;
        const done = () => {
            asked.aside = false;
            repl.buffers.setMaking(false);
        };
        const made = () => {
            done();
            if (!asked.waiting) then();
        };
        asked.aside = true;
        repl.buffers.setMaking(true, [options.output]);
        try { render(options, made, {failed:done, cancelled:done}); }
        catch (error) { done(); throw error; }
    }

    return {division, phrase, seconds, smf, sfz, bytesOf, render, put, arrange, muteArranged, whenMade, latest, aside};
})();
