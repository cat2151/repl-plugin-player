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
    // failed(error) runs. A render cancelled for an edit runs cancelled() instead.
    const task = 'breakbeat.render';
    function render(options, then, {timeoutSeconds = 60, failed, cancelled} = {}) {
        const id = repl.render.start(options);
        const deadline = Date.now() + timeoutSeconds * 1000;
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

    // The WAV file `path` as the track's only clip, at 0; returns the clip. A clip put here
    // before is replaced outside the undo history, so undo after an edit takes back the edit
    // and not the result made from it. The removal of any other clip can be undone.
    const placed = globalThis.breakbeatClips ??= new Set();
    function put(trackId, path) {
        const timeline = uapmd.timeline;
        for (const {clipId, filepath} of timeline.getClips(trackId)) {
            // A clip of a project loaded since may have the clipId of one put here.
            if (placed.delete(clipId) && filepath === path) __replCall('timeline.removePreviewClip', {clipId});
            else if (!timeline.removeClip(clipId)) throw new Error('Could not remove clip ' + clipId);
        }
        repl.timeline.addAudioClip(trackId, path, 0, {history:false});
        const [clip] = timeline.getClips(trackId);
        placed.add(clip.clipId);
        return clip;
    }

    // Runs build(done, cutOff) for the latest ask, with repl.buffers.making() true until
    // done(): an ask while a build runs waits for its done(), and of the asks that waited only
    // the last one builds. cutOff(again) is done() for a build whose render was cancelled:
    // again() runs unless an ask waits, which builds anyway. The wait is one task for every snippet run, so an ask of the snippet picked
    // again waits for the build of the run before; it builds from that task, so a build
    // failing in a task does not end the next one with it. ask.withdraw() takes back an ask
    // that waits.
    function latest(build) {
        const next = 'breakbeat.latest';
        const asked = globalThis.breakbeatAsked ??= {waiting:false};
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

    return {division, phrase, seconds, smf, sfz, bytesOf, render, put, whenMade, latest};
})();
