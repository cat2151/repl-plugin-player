(() => {
    const id = 'scale-snap';
    const roots = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
    const ui = repl.ui.choices;
    const native = (api, args) => __replCall('timeline.' + api, args);

    function resumeAt(positionSamples, sampleRate) {
        uapmd.sequencer.jumpPlayback(positionSamples / sampleRate);
        const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
        const before = blocks();
        const deadline = Date.now() + 1000;
        // A seek flushes held notes. Let that block finish before the first onset.
        while (blocks() === before) {
            if (Date.now() >= deadline) throw new Error(repl.text('scale_audio_timeout'));
            repl.processEvents();
        }
        uapmd.sequencer.resumePlayback();
    }

    function pitchMap(root, intervals) {
        if (!Number.isInteger(root) || root < 0 || root >= 12 ||
            !Array.isArray(intervals) || !intervals.length ||
            intervals.some(step => !Number.isInteger(step) || step < 0 || step >= 12))
            throw new Error(repl.text('scale_invalid'));
        const allowed = pitch => intervals.includes((pitch - root + 12) % 12);
        return Array.from({length:128}, (_, pitch) => {
            for (let distance = 0; distance < 12; distance++) {
                if (pitch >= distance && allowed(pitch - distance)) return pitch - distance;
                if (pitch + distance < 128 && allowed(pitch + distance)) return pitch + distance;
            }
        });
    }

    function hasNoteNumber(word) {
        const kind = word >>> 28;
        const status = (word >>> 20) & 15;
        return ((kind === 2 || kind === 4) && [8, 9, 10].includes(status)) ||
            (kind === 4 && [0, 1, 6, 15].includes(status));
    }

    function wordsFor(events, map) {
        return events.flatMap(({words}) => {
            const word = words[0];
            if (!map || !hasNoteNumber(word)) return words;
            const pitch = (word >>> 8) & 127;
            return [((word & ~0x7f00) | (map[pitch] << 8)) >>> 0, ...words.slice(1)];
        });
    }

    function prepare(inputTrack) {
        const tracks = include('builtin/lib/tracks.js');
        const inputId = tracks.idOf(inputTrack);
        const clips = uapmd.timeline.getClips(inputId)
            .filter(clip => clip.clipType === 'midi')
            .map(clip => ({...clip, events:uapmd.timeline.getClipUmpEvents(clip.clipId).events}));
        if (!clips.some(clip => clip.events.some(({words:[word, velocity]}) => {
            const kind = word >>> 28;
            return ((word >>> 20) & 15) === 9 &&
                (kind === 2 && (word & 127) > 0 || kind === 4 && (velocity >>> 16) > 0);
        }))) throw new Error(repl.text('scale_no_notes'));
        return {clips, inputId};
    }

    function start({inputTrack, outputTrack, root, scales, scale}) {
        const {clips, inputId} = prepare(inputTrack);
        const initial = uapmd.timeline.getState();
        const initialPosition = uapmd.sequencer.getPlaybackPosition();
        const engine = uapmd.audio.isEngineEnabled();
        const sampleRate = uapmd.sequencer.getSampleRate();
        const mixes = uapmd.sequencer.getTrackInfos().map(({trackId}) =>
            ({trackId, ...native('trackMix', {trackId})}));
        const copies = [];
        const destination = uapmd.sequencer.getTrackInfos()[outputTrack];
        const reuse = destination && destination.trackId !== inputId &&
            uapmd.timeline.getClips(destination.trackId).length === 0 &&
            uapmd.sequencer.getTrackFreezeState(destination.trackId).policy !== 'on' &&
            destination.nodes.some(node => node.isPlugin && !uapmd.sequencer.isPluginBypassed(node.instanceId));
        let outputId = reuse ? destination.trackId : undefined;
        let outputMix;
        let transportChanged = false;
        let finished = false;
        let detectedPlaying = false;

        function update(nextRoot, nextScale, original) {
            const map = original ? null : pitchMap(nextRoot, scales[nextScale].intervals);
            const clips = copies.map(({clipId, source}) => ({clipId, events:wordsFor(source.events, map)}));
            native('updatePreviewMidi', {trackId:outputId, clips});
        }

        function finish(apply) {
            if (finished) return;
            finished = true;
            const failures = [];
            const cleanup = fn => {
                try { fn(); } catch (error) { failures.push(error); }
            };
            if (transportChanged) cleanup(() => uapmd.sequencer.stopPlayback());
            let committed = false;
            if (apply) cleanup(() => {
                native('trackMix', {trackId:outputId, ...outputMix});
                const sequencer = uapmd.sequencer;
                const begin = sequencer.beginCompound(repl.text('name_try_scale_snap').replace(/^\d+\s+/, ''));
                if (!begin.success) throw new Error(begin.error || repl.text('scale_commit'));
                try {
                    if (reuse) {
                        for (const {clipId} of copies) native('commitMidiCopy', {clipId});
                    } else {
                        native('commitPreviewTrack', {trackId:outputId});
                    }
                    const {jobId} = sequencer.endCompound();
                    const result = uapmd.mutations.getJob(jobId);
                    uapmd.mutations.clearJob(jobId);
                    if (result.state !== 'completed') throw new Error(result.error || repl.text('scale_commit'));
                    committed = true;
                } catch (error) {
                    const {jobId} = sequencer.cancelCompound();
                    uapmd.mutations.clearJob(jobId);
                    throw error;
                }
            });
            if (reuse) {
                for (const {clipId} of copies) cleanup(() => native('removePreviewClip', {clipId}));
            } else if (outputId && !committed) {
                cleanup(() => native('removePreviewTrack', {trackId:outputId}));
            }
            if (transportChanged) {
                const existing = new Set(uapmd.sequencer.getTrackInfos().map(track => track.trackId));
                for (const mix of mixes) {
                    if (existing.has(mix.trackId)) cleanup(() => native('trackMix', mix));
                }
                cleanup(() => {
                    if (initial.loopEnabled) repl.timeline.setLoop(initial.loopStartSamples, initial.loopEndSamples);
                    else repl.timeline.clearLoop();
                    if (!engine) uapmd.audio.setEngineEnabled(false);
                    if (initial.isPlaying && engine) resumeAt(initialPosition, sampleRate);
                    else uapmd.sequencer.jumpPlayback(initialPosition / sampleRate);
                });
            }
            if (failures.length) throw new Error(failures.map(String).join('\n'));
        }

        try {
            transportChanged = true;
            if (initial.isPlaying) uapmd.sequencer.pausePlayback();
            if (!reuse) outputId = native('copyPreviewTrack', {trackId:inputId});
            outputMix = native('trackMix', {trackId:outputId});
            for (const source of clips) {
                const clipId = native('copyPreviewMidi', {clipId:source.clipId, trackId:outputId});
                copies.push({clipId, source});
            }
            update(root, scale, false);
            for (const mix of mixes) {
                if (mix.trackId !== outputId) native('trackMix', {trackId:mix.trackId, solo:false});
            }
            native('trackMix', {trackId:outputId, solo:true, muted:false, gain:outputMix.gain || 1});
            const first = Math.min(...clips.map(clip => clip.positionSamples));
            const end = Math.max(...clips.map(clip => clip.positionSamples + clip.durationSamples));
            repl.timeline.setLoop(first, end);
            uapmd.audio.setEngineEnabled(true);
            resumeAt(first, sampleRate);
        } catch (error) {
            finish(false);
            throw error;
        }
        return {
            outputId, update, finish,
            stopped() {
                const playing = uapmd.timeline.getState().isPlaying;
                detectedPlaying ||= playing;
                return detectedPlaying && !playing;
            }
        };
    }

    function open(options) {
        const {root, scales, scale} = options;
        for (const entry of scales) pitchMap(root, entry.intervals);
        ui.open([
            {label:repl.text('scale_root'), options:roots, value:root},
            {label:repl.text('scale_type'), options:scales.map(entry => entry.label), value:scale},
            {label:repl.text('scale_listen'), options:[repl.text('scale_original'), repl.text('scale_snapped')],
                value:1, segmented:true}
        ]);
        let preview;
        function finish(apply) {
            try { preview?.finish(apply); }
            finally {
                ui.close();
                repl.tasks.cancel(id);
                repl.app.onExit(id, null);
            }
        }

        try {
            preview = start(options);
            repl.app.onExit(id, () => finish(false));
        } catch (error) {
            finish(false);
            throw error;
        }

        let current = [root, scale, 1];
        repl.tasks.every(id, 16, () => {
            try {
                const selection = ui.poll();
                if (!selection || selection.action === 'cancel' || preview.stopped()) return finish(false);
                const [root, scale, audition] = selection.values;
                if (selection.action === 'apply') {
                    if (current[0] !== root || current[1] !== scale || current[2] !== 1)
                        preview.update(root, scale, false);
                    return finish(true);
                }
                if (selection.values.some((value, i) => value !== current[i])) {
                    preview.update(root, scale, audition === 0);
                    current = selection.values;
                }
            } catch (error) {
                finish(false);
                throw error;
            }
        });
    }

    return {open, start};
})();
