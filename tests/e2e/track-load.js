// `track-load`: the load bars of two playing tracks, one of them heavy. The run is Rust
// (`src/gui/performance/regression.rs`); it calls these cells by title.

// %% tracks
// Dragonfly Halls in series on each track: each costs about 2% of the buffer length.
({light:{track:0, effects:0}, heavy:{track:1, effects:12}})

// %% play
// Both tracks hold one note for a minute; the effects cost the same whether or not it sounds.
({light, heavy}) => {
    const plugins = include('builtin/lib/plugins.js');
    const tracks = include('builtin/lib/tracks.js');
    const effect = include('builtin/lib/effect.js');
    tracks.ensure(heavy.track);
    plugins.ensureInstrument(heavy.track, {format:'CLAP', plugin:'Six Sines'});
    for (const {track, effects} of [light, heavy]) {
        const trackId = tracks.idOf(track);
        for (let i = 0; i < effects; i++) {
            const id = uapmd.instancing.create('CLAP', 'michaelwillis.dragonfly.hall', trackId);
            e2e.assert(id >= 0, 'Effect creation failed');
            effect.joinBeforeOutput(track, id);
        }
        const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
        e2e.assert(clipId, 'Clip creation failed');
        __replCall('timeline.replaceMidiClip', {trackId, clipId, removeClipIds:[],
            durationSamples:uapmd.sequencer.getSampleRate() * 60,
            events:[{tick:0, words:[0x20903c64]}, {tick:57120, words:[0x20803c00]}]});
    }
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
}

// %% remove effects
({track}) => {
    const effects = include('builtin/lib/plugins.js').effectsOn(track);
    for (const id of effects) uapmd.instance(id).dispose();
    return effects.length;
}
