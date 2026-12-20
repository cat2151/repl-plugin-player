// Device sizes changed between plays: the track contexts must stay usable by the plugins.
// %% setup
{
    const tracks = include('builtin/lib/tracks.js');
    tracks.ensure(1);
    globalThis.resizeFixture = {
        wait: ms => { const end = Date.now() + ms; while (Date.now() < end) repl.processEvents(); },
        sizes: [256, 1024, 256, 1024, 2048, 512],
    };
    include('builtin/lib/plugins.js').ensureInstrument(1, {format: 'CLAP', plugin: 'Six Sines'});
}
// %% round
{
    const fixture = resizeFixture;
    const frames = fixture.sizes.shift();
    uapmd.sequencer.reconfigureAudioDevice(-1, -1, 0, frames);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
    fixture.wait(400);
    const timings = repl.test.observe().processingTimings;
    uapmd.sequencer.stopPlayback();
    uapmd.audio.setEngineEnabled(false);
    const end = Date.now() + 5000;
    while (repl.audio.isProcessing() && Date.now() < end) repl.processEvents();
    ({requested: frames, rendered: timings.length ? timings[timings.length - 1].frames : 0, left: fixture.sizes.length});
}
