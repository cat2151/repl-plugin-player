// The easy layer: functions for global names; play and playLoop always start at
// track 0. The caller passes what a track without an instrument gets and the tempo.
// Loading only defines functions.
(() => {
    const plugins = include('builtin/lib/plugins.js');
    const tracks = include('builtin/lib/tracks.js');

    function clearClips(trackId) {
        for (const clip of uapmd.timeline.getClips(trackId)) {
            if (!uapmd.timeline.removeClip(clip.clipId))
                throw new Error(repl.text('snippet_14', {clipId:clip.clipId}));
        }
    }

    // Stops playback and loops, and removes the clips of every track not in `keep`.
    function silence(keep) {
        include('builtin/lib/tutorial.js').stop();
        repl.timeline.clearLoop();
        // Discard script references to the previous clips.
        delete globalThis.loopParts;
        uapmd.sequencer.getTrackInfos().forEach((track, index) => {
            if (keep.includes(index)) return;
            clearClips(track.trackId);
        });
    }

    // An instrument's audio input may be silent at its output, as with Surge XT's Init Saw.
    function routeAudio(track, trackId) {
        if (plugins.connectionsOf(track).some(c => c.busType === 'audio'
            && c.source.type === 'graphInput' && c.target.type === 'graphOutput'
            && c.source.busIndex === 0 && c.target.busIndex === 0))
            return;
        const result = uapmd.timeline.connectTrackGraph(trackId, 'audio',
            {type:'graphInput', instanceId:-1, busIndex:0}, {type:'graphOutput', instanceId:-1, busIndex:0});
        if (!result.success) throw new Error(result.error);
    }

    // Options supply the default instrument, tempo, and singer.
    function create(options) {
        // The i-th input goes to track i.
        function parts(inputs, prepare) {
            if (inputs.length === 0) throw new Error(repl.text('easy_00'));
            return inputs.map((input, track) => prepare({track, trackId:tracks.idOf(track), input}));
        }

        // Plays once; only the given tracks sound.
        function play(...inputs) {
            include('builtin/lib/evolve-mode.js').end();
            const demo = include('builtin/lib/tutorial.js');
            const voicevox = include('builtin/lib/voicevox.js');
            voicevox.cancel();
            const list = parts(inputs, part => {
                const phrase = voicevox.phrase(part.input);
                return phrase?.isSinging ? {...part, phrase}
                    : {...part, instrument:plugins.ensureInstrument(part.track, options)};
            });
            const selected = list.map(p => p.track);
            silence(selected);
            const startMeasure = 1;
            const sampleRate = uapmd.sequencer.getSampleRate();
            const vocals = [];
            for (const {track, trackId, input, phrase, instrument} of list) {
                if (!phrase?.isSinging) {
                    demo.replaceMml(track, cmrt_chord.resolve_chord_or_mml(input).mml, options.bpm);
                    uapmd.sequencer.setPluginBypassed(instrument, false);
                    continue;
                }
                uapmd.timeline.setTempo(options.bpm);
                const score = voicevox.scorePhrase(phrase, startMeasure, sampleRate);
                clearClips(trackId);
                routeAudio(track, trackId);
                vocals.push({trackId, ...score});
            }
            if (vocals.length > 0) repl.sequence.clear();
            // startPlayback owns position zero and preroll (see tutorial.js play).
            function start() {
                uapmd.audio.setEngineEnabled(true);
                uapmd.sequencer.startPlayback();
            }
            // The existing VOICEVOX worker renders one phrase at a time.
            function renderNext() {
                const vocal = vocals.shift();
                if (!vocal) {
                    start();
                    return;
                }
                voicevox.place(vocal.notes, {...vocal, leadFrames:voicevox.leadFrames,
                    ...options.singer, done:renderNext});
            }
            renderNext();
            return selected;
        }

        // Loops; only the given tracks sound.
        function playLoop(...inputs) {
            include('builtin/lib/evolve-mode.js').end();
            const loop = include('builtin/lib/loop.js');
            include('builtin/lib/voicevox.js').cancel();
            const list = parts(inputs, part => {
                plugins.ensureInstrument(part.track, options);
                return part;
            });
            const next = {};
            for (const p of list) next['track' + p.track] = loop.prepareLoopPart(p.track, p.input);
            loop.playLoopParts(next, options.bpm);
            return list.map(p => p.track);
        }

        // The start of the easy layer: silent, no clips, no plugins.
        // Tracks stay, so track numbers keep their meaning.
        function reset() {
            include('builtin/lib/voicevox.js').cancel();
            include('builtin/lib/evolve-mode.js').end();
            silence([]);
            for (const track of uapmd.sequencer.getTrackInfos()) {
                for (const node of track.nodes.filter(n => n.instanceId >= 0))
                    uapmd.instance(node.instanceId).dispose();
            }
            // The next created instrument goes on the scope (plugins.js ensureInstrument).
            repl.scope.setTarget(-1);
            // A disposed instance leaves its track only when the host's queued tasks run;
            // a play in the same cell must already find the tracks empty.
            repl.processEvents();
        }

        function changePatch(track) {
            tracks.info(track);
            include('builtin/lib/patch.js').change({track, cell:false});
        }

        function changeEffect(track) {
            tracks.info(track);
            include('builtin/lib/effect.js').change({track, cell:false});
        }

        return {play, playLoop, reset, changePatch, changeEffect};
    }

    return {create};
})();
