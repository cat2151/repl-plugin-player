// %% @text name_play_loop
// While the buffers are made again their renders stop the transport and would fail in a
// loop started meanwhile, so the key does nothing then.
if (!repl.buffers.making()) {
    include('builtin/lib/evolve-mode.js').end();
    const endSamples = include('builtin/lib/song.js').end();
    const emptyTimelineSamples = Math.round(
        uapmd.sequencer.getSampleRate() * 60 / uapmd.timeline.getState().tempo * 4);
    include('builtin/lib/transport.js').loop(Math.max(1, Math.ceil(endSamples || emptyTimelineSamples)));
}
