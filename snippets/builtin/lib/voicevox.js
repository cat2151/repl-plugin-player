(() => {
    // cat-smf-editor separates the text before calling the permissive MML parser.
    const isMelody = text => /[a-g]/i.test(text)
        && /^(?:\s|[a-gr][+-]?\d*\.*|[ol]\d+\.*|[<>])+$/i.test(text);
    const smallKana = 'ゃゅょぁぃぅぇぉゎャュョァィゥェォヮ';
    const leadFrames = 15;
    const framesPerSecond = 24000 / 256;

    function split(input) {
        const candidates = [];
        for (let at = 1; at < input.length; at++) {
            const before = input[at - 1];
            const after = input[at];
            if (!/\s/.test(before + after) && /[\x00-\x7f]/.test(before) === /[\x00-\x7f]/.test(after))
                continue;
            const left = input.slice(0, at).trim();
            const right = input.slice(at).trim();
            if (!left || !right) continue;
            if (isMelody(left)) candidates.push([left, right]);
            if (isMelody(right)) candidates.push([right, left]);
        }
        candidates.sort(([a], [b]) => b.length - a.length);
        const best = candidates[0];
        if (!best || isMelody(best[1])) throw new Error('Enter a melody and its lyrics');
        return best;
    }

    function moras(text) {
        const result = [];
        for (const word of text.split(/\s+/)) {
            let joinable = false;
            for (const kana of word) {
                if (joinable && smallKana.includes(kana)) result[result.length - 1] += kana;
                else result.push(kana);
                joinable = true;
            }
        }
        return result;
    }

    function score(input, measure, sampleRate) {
        const [melody, lyrics] = split(input);
        const tokens = mmlabc_to_smf.pass1_parser.parse_mml(melody, {strict:true});
        const ast = mmlabc_to_smf.pass2_ast.tokens_to_ast(tokens);
        if (ast.notes.some(note => note.length === 0)) throw new Error('MML note length must be positive');
        // The converter drops trailing rests unless another event marks the end of the phrase.
        ast.notes.push({type:'program_change', pitch:0, name:''});
        const events = mmlabc_to_smf.pass3_events.ast_to_events(ast, false);
        const endMarker = events.pop();
        const syllables = moras(lyrics);
        if (endMarker?.type !== 'program_change' || events.length !== syllables.length * 2)
            throw new Error('The melody needs one note per mora');
        const view = __replCall('timeline.tempoMap', {});
        const beatOffsets = [...events, endMarker].map(event => event.time / 480);
        const timing = __replCall('timeline.measureTiming', {
            measure, beatOffsets, snapshot: {state:uapmd.timeline.getState(), view, sampleRate}
        });
        const seconds = timing.offsetSeconds.pop();
        const positionSamples = Math.round(timing.startSeconds * sampleRate);
        const durationSamples = Math.round((timing.startSeconds + seconds) * sampleRate) - positionSamples;
        if (durationSamples <= 0) throw new Error('The phrase is too short');
        const lastFrame = leadFrames
            + Math.ceil(Math.max(seconds, durationSamples / sampleRate) * framesPerSecond);
        const frame = offset => leadFrames + Math.round(offset * framesPerSecond);
        const rest = length => ({key:null, frame_length:length, lyric:''});
        const notes = [];
        let cursor = 0;
        for (let i = 0; i < syllables.length; i++) {
            const on = events[i * 2];
            const off = events[i * 2 + 1];
            const start = frame(timing.offsetSeconds[i * 2]);
            const end = off.time === endMarker.time ? lastFrame : frame(timing.offsetSeconds[i * 2 + 1]);
            if (on.type !== 'note_on' || off.type !== 'note_off' || end <= start || start < cursor)
                throw new Error('Expected a monophonic melody with audible notes');
            if (start > cursor) notes.push(rest(start - cursor));
            notes.push({key:on.note, frame_length:end - start, lyric:syllables[i]});
            cursor = end;
        }
        if (lastFrame > cursor) notes.push(rest(lastFrame - cursor));
        return {notes, positionSamples, durationSamples};
    }

    // Place a rendered phrase without changing playback. `replace` removes overlapping audio.
    function place(notes, {trackId, positionSamples, durationSamples, leadFrames,
        querySpeaker, character, style, replace = false, done}) {
        const task = 'VOICEVOX singing';
        const sequencer = uapmd.sequencer;
        const sampleRate = sequencer.getSampleRate();
        const project = repl.project.loads;
        __replCall('voicevox.start', {notes, querySpeaker, character, style, sampleRate, leadFrames, durationSamples});
        function addClip(filepath) {
            if (sequencer.getSampleRate() !== sampleRate) throw new Error('Sample rate changed during synthesis');
            const end = positionSamples + durationSamples;
            let existing = false;
            for (const clip of uapmd.timeline.getClips(trackId)) {
                if (clip.clipType !== 'audio') continue;
                if (clip.positionSamples === positionSamples && clip.filepath === filepath) existing = true;
                else if (replace && clip.positionSamples < end
                    && positionSamples < clip.positionSamples + clip.durationSamples
                    && !uapmd.timeline.removeClip(clip.clipId))
                    throw new Error(`VOICEVOX: could not remove clip ${clip.clipId}`);
            }
            if (!existing) __replCall('timeline.addAudioClip', {trackId, filepath, positionSamples});
        }
        function finish() {
            repl.tasks.cancel(task);
            __replCall('voicevox.finish', {});
        }
        repl.tasks.every(task, 25, () => {
            if (project !== repl.project.loads) {
                finish();
                return;
            }
            try {
                const filepath = __replCall('voicevox.poll', {});
                if (!filepath) return;
                addClip(filepath);
            } catch (error) {
                finish();
                throw error;
            }
            finish();
            done?.();
        });
    }

    function play(input, {track, measure, querySpeaker, character, style, loop = false, replace = false}) {
        const sequencer = uapmd.sequencer;
        const trackId = include('builtin/lib/tracks.js').ensure(track);
        const sampleRate = sequencer.getSampleRate();
        const project = repl.project.loads;
        const {notes, positionSamples, durationSamples} = score(input, measure, sampleRate);
        place(notes, {trackId, positionSamples, durationSamples, leadFrames, querySpeaker,
            character, style, replace, done() {
                if (loop) repl.timeline.setLoop(positionSamples, positionSamples + durationSamples);
                else repl.timeline.clearLoop();
                uapmd.audio.setEngineEnabled(true);
                if (uapmd.timeline.getState().isPlaying) sequencer.pausePlayback();
                sequencer.jumpPlayback(positionSamples / sampleRate);
                const task = 'VOICEVOX seek';
                const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
                const seekBlock = blocks();
                const deadline = Date.now() + 1000;
                repl.tasks.every(task, 25, () => {
                    if (project !== repl.project.loads) {
                        repl.tasks.cancel(task);
                    } else if (blocks() !== seekBlock) {
                        repl.tasks.cancel(task);
                        sequencer.resumePlayback();
                    } else if (Date.now() >= deadline) {
                        throw new Error('VOICEVOX: no audio block after seek');
                    }
                });
            }});
    }

    return {score, place, play};
})();
