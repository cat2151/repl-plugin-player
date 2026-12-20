// Test-owned inputs for the load meter's timing telemetry.
// %% setup
{
    const plugins = include('builtin/lib/plugins.js');
    const tracks = include('builtin/lib/tracks.js');
    const lightTrack = 0;
    const heavyTrack = 1;
    tracks.ensure(heavyTrack);
    plugins.ensureInstrument(lightTrack, {format:'CLAP', plugin:'Surge XT'});
    plugins.ensureInstrument(heavyTrack, {format:'CLAP', plugin:'Six Sines'});
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
}
// %% observe
repl.test.observe()
// %% trackCount
uapmd.sequencer.getTrackInfos().length
// %% addEffects
// Effects in series, which cost the same whether or not notes sound.
(track, count) => {
    const trackId = include('builtin/lib/tracks.js').idOf(track);
    for (let i = 0; i < count; i++) {
        const effect = uapmd.instancing.create('CLAP', 'michaelwillis.dragonfly.hall', trackId);
        if (effect < 0) throw new Error('effect creation failed');
        include('builtin/lib/effect.js').joinBeforeOutput(track, effect);
    }
}
// %% stop
include('builtin/lib/tutorial.js').stop();
