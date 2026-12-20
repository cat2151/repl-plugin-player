// %% @text name_play_loop
// While the buffers are made again their renders stop the transport and would fail in a
// loop started meanwhile, so the key does nothing then.
if (!repl.buffers.making()) {
    include('builtin/lib/evolve-mode.js').end();
    const endSamples = include('builtin/lib/song.js').end();
    const emptyTimelineSamples = Math.round(
        uapmd.sequencer.getSampleRate() * 60 / uapmd.timeline.getState().tempo * 4);
    repl.timeline.setLoop(0, Math.max(1, Math.ceil(endSamples || emptyTimelineSamples)));
    uapmd.audio.setEngineEnabled(true);
    if (uapmd.timeline.getState().isPlaying) {
        // A note starting right after the flush is silenced (ADR 0033), so the restart waits
        // for one audio block after the stop.
        uapmd.sequencer.stopPlayback();
        include('builtin/lib/transport.js').nextBlock();
    }
    repl.buffers.stopPreview();
    uapmd.sequencer.startPlayback();
}
